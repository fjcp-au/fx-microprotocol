//! The shared writer: many processes, one folder, one `current.log`.
//!
//! - **Each writer** opens the file `current.log` points to, with `O_APPEND`, and writes each line in one `write`
//! - **Before each line** it checks that `current.log` still points to its open file (device and inode) and follows a change
//! - **A new file** starts when the next midnight in the open file's own offset has passed, or the file has reached 10 MiB
//! - **Rotating** is under an `flock` on `.rotate.lock`: the writer reads `current.log` again, and makes a new file only if the open one is still the newest and still due
//! - **The writer that makes a new file** deletes the folder's files older than 30 days, except those the time in `../KEEP-SINCE` keeps

use crate::name::{expired_keeping, file_name, parse_file_name, parse_keep_since, FileStamp, KEEP_SINCE};
use microprotocol_util::clock::LocalTime;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{symlink, DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

/// a file that has reached this many bytes is followed by a new one
pub const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;

/// the link to the newest file
pub const CURRENT: &str = "current.log";

/// the file rotating writers take an `flock` on
pub const LOCK: &str = ".rotate.lock";

struct Open {
    file: File,
    stamp: Option<FileStamp>,
    dev: u64,
    ino: u64,
}

pub struct Writer {
    dir: PathBuf,
    max_bytes: u64,
    open: Option<Open>,
}

impl Writer {
    /// a writer for a program's folder, e.g. `$(user-state)/logs/fx-microharness/`; nothing is made until the first line
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Writer { dir: dir.into(), max_bytes: MAX_FILE_BYTES, open: None }
    }

    /// a smaller size limit, for tests
    pub fn with_max_bytes(mut self, max_bytes: u64) -> Self {
        self.max_bytes = max_bytes;
        self
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Writes one line (a line break is added), starting a new file first when one is due.
    ///
    /// An error is for the caller to drop: a log write that fails is never the program's error.
    pub fn write_line(&mut self, now: &LocalTime, line: &str) -> io::Result<()> {
        self.follow_current();
        if self.due(now) {
            self.rotate(now)?;
        }
        let open = self.open.as_mut().ok_or_else(|| io::Error::other("no log file is open"))?;
        let mut bytes = Vec::with_capacity(line.len() + 1);
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
        open.file.write_all(&bytes)
    }

    /// keeps the open file if `current.log` still points to it, else opens what it points to, else nothing
    fn follow_current(&mut self) {
        let Ok(m) = fs::metadata(self.dir.join(CURRENT)) else {
            self.open = None;
            return;
        };
        let same = self.open.as_ref().is_some_and(|o| o.dev == m.dev() && o.ino == m.ino());
        if !same {
            self.open = open_current(&self.dir);
        }
    }

    /// no file is open, or the open one has passed its midnight or its size
    fn due(&self, now: &LocalTime) -> bool {
        match &self.open {
            None => true,
            Some(o) => {
                let size = o.file.metadata().map(|m| m.len()).unwrap_or(0);
                must_rotate(o.stamp, size, now.epoch, self.max_bytes)
            }
        }
    }

    fn rotate(&mut self, now: &LocalTime) -> io::Result<()> {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.dir)?;
        let _lock = Lock::take(&self.dir.join(LOCK))?;
        // another writer may have rotated while this one waited for the lock
        self.follow_current();
        if !self.due(now) {
            return Ok(());
        }
        let name = file_name(now);
        let path = self.dir.join(&name);
        let file = match OpenOptions::new().append(true).create_new(true).mode(0o600).open(&path) {
            Ok(f) => f,
            // a file of that second exists already: write to it
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => OpenOptions::new().append(true).open(&path)?,
            Err(e) => return Err(e),
        };
        let tmp = self.dir.join(format!(".current.{}.tmp", std::process::id()));
        let _ = fs::remove_file(&tmp);
        symlink(&name, &tmp)?;
        fs::rename(&tmp, self.dir.join(CURRENT))?;
        self.open = Some(opened(file, &name)?);
        self.sweep(now.epoch);
        Ok(())
    }

    /// deletes the log files older than 30 days, except those the time in `../KEEP-SINCE` keeps (read at each sweep,
    /// never cached; a missing or unparseable file is no keep time); a failure leaves them for the next rotation
    fn sweep(&self, now: i64) {
        let Ok(entries) = fs::read_dir(&self.dir) else { return };
        let names: Vec<String> = entries.flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
        let keep_since = self.dir.parent().and_then(|p| fs::read_to_string(p.join(KEEP_SINCE)).ok()).and_then(|t| parse_keep_since(&t));
        for old in expired_keeping(names.iter().map(String::as_str), now, keep_since) {
            let _ = fs::remove_file(self.dir.join(old));
        }
    }
}

/// the file `current.log` points to, opened for appending
fn open_current(dir: &Path) -> Option<Open> {
    let target = fs::read_link(dir.join(CURRENT)).ok()?;
    let name = target.file_name()?.to_str()?.to_string();
    let file = OpenOptions::new().append(true).open(dir.join(&name)).ok()?;
    opened(file, &name).ok()
}

fn opened(file: File, name: &str) -> io::Result<Open> {
    let m = file.metadata()?;
    Ok(Open { file, stamp: parse_file_name(name), dev: m.dev(), ino: m.ino() })
}

/// the open file has passed its midnight (in its own offset) or its size
pub fn must_rotate(stamp: Option<FileStamp>, size: u64, now: i64, max_bytes: u64) -> bool {
    size >= max_bytes || stamp.is_some_and(|s| now >= s.next_midnight())
}

/// an exclusive `flock`, held until it drops
struct Lock {
    _file: File,
}

impl Lock {
    fn take(path: &Path) -> io::Result<Lock> {
        let file = OpenOptions::new().append(true).create(true).mode(0o600).open(path)?;
        loop {
            // SAFETY: flock on a file descriptor this struct owns
            if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } == 0 {
                return Ok(Lock { _file: file });
            }
            let e = io::Error::last_os_error();
            if e.kind() != io::ErrorKind::Interrupted {
                return Err(e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::name::local_time;
    use std::os::unix::fs::PermissionsExt;

    /// the local time of a file-name stamp such as `2026-12-05-000012+0800`
    fn at(stamp: &str) -> LocalTime {
        let s = parse_file_name(&format!("{stamp}.log")).unwrap();
        local_time(s.start, 0, s.offset)
    }

    fn logs(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| parse_file_name(n).is_some())
            .collect();
        v.sort();
        v
    }

    fn lines(dir: &Path, name: &str) -> Vec<String> {
        fs::read_to_string(dir.join(name)).unwrap().lines().map(String::from).collect()
    }

    fn target(dir: &Path) -> String {
        fs::read_link(dir.join(CURRENT)).unwrap().to_str().unwrap().to_string()
    }

    #[test]
    fn the_first_line_makes_the_folder_the_file_and_the_link() {
        let td = tempfile::tempdir().unwrap();
        let dir = td.path().join("logs").join("fx-test");
        let mut w = Writer::new(&dir);
        w.write_line(&at("2026-12-05-000012+0800"), "one").unwrap();
        w.write_line(&at("2026-12-05-000013+0800"), "two").unwrap();
        assert_eq!(logs(&dir), ["2026-12-05-000012+0800.log"]);
        assert_eq!(target(&dir), "2026-12-05-000012+0800.log");
        assert_eq!(lines(&dir, CURRENT), ["one", "two"]);
        assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(fs::metadata(dir.join("2026-12-05-000012+0800.log")).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn a_new_file_starts_at_midnight() {
        let td = tempfile::tempdir().unwrap();
        let dir = td.path().join("logs");
        let mut w = Writer::new(&dir);
        w.write_line(&at("2026-12-04-235900+0800"), "before").unwrap();
        w.write_line(&at("2026-12-04-235959+0800"), "still before").unwrap();
        w.write_line(&at("2026-12-05-000000+0800"), "after").unwrap();
        assert_eq!(logs(&dir), ["2026-12-04-235900+0800.log", "2026-12-05-000000+0800.log"]);
        assert_eq!(lines(&dir, "2026-12-04-235900+0800.log"), ["before", "still before"]);
        assert_eq!(target(&dir), "2026-12-05-000000+0800.log");
        assert_eq!(lines(&dir, CURRENT), ["after"]);
    }

    #[test]
    fn midnight_is_the_files_own_not_the_writers() {
        // a file begun in +1100 at 10:00 runs to 21:00+08:00; a writer in +0800 follows that
        let td = tempfile::tempdir().unwrap();
        let dir = td.path().join("logs");
        Writer::new(&dir).write_line(&at("2026-12-04-100000+1100"), "home").unwrap();
        let mut away = Writer::new(&dir);
        away.write_line(&at("2026-12-04-205959+0800"), "away, same file").unwrap();
        assert_eq!(logs(&dir), ["2026-12-04-100000+1100.log"]);
        away.write_line(&at("2026-12-04-210000+0800"), "away, new file").unwrap();
        assert_eq!(logs(&dir), ["2026-12-04-100000+1100.log", "2026-12-04-210000+0800.log"]);
        assert_eq!(lines(&dir, "2026-12-04-100000+1100.log"), ["home", "away, same file"]);
        assert_eq!(lines(&dir, CURRENT), ["away, new file"]);
    }

    #[test]
    fn a_file_at_its_size_is_followed_by_a_new_one() {
        let td = tempfile::tempdir().unwrap();
        let dir = td.path().join("logs");
        let mut w = Writer::new(&dir).with_max_bytes(30);
        w.write_line(&at("2026-12-05-100000+0800"), "aaaaaaaaaaaaaaaaaaaa").unwrap(); // 21 bytes
        w.write_line(&at("2026-12-05-100001+0800"), "bbbbbbbbbbbbbbbbbbbb").unwrap(); // 42
        w.write_line(&at("2026-12-05-100002+0800"), "cccccccccccccccccccc").unwrap();
        assert_eq!(logs(&dir), ["2026-12-05-100000+0800.log", "2026-12-05-100002+0800.log"]);
        assert_eq!(lines(&dir, CURRENT).len(), 1);
    }

    #[test]
    fn a_writer_follows_another_writers_rotation() {
        let td = tempfile::tempdir().unwrap();
        let dir = td.path().join("logs");
        let (mut a, mut b) = (Writer::new(&dir), Writer::new(&dir));
        a.write_line(&at("2026-12-04-235950+0800"), "a1").unwrap();
        b.write_line(&at("2026-12-04-235951+0800"), "b1").unwrap();
        a.write_line(&at("2026-12-05-000001+0800"), "a2").unwrap();
        b.write_line(&at("2026-12-05-000002+0800"), "b2").unwrap();
        assert_eq!(logs(&dir), ["2026-12-04-235950+0800.log", "2026-12-05-000001+0800.log"]);
        assert_eq!(lines(&dir, "2026-12-04-235950+0800.log"), ["a1", "b1"]);
        assert_eq!(lines(&dir, CURRENT), ["a2", "b2"]);
    }

    #[test]
    fn many_writers_across_midnight_make_one_new_file_and_lose_no_line() {
        let td = tempfile::tempdir().unwrap();
        let dir = td.path().join("logs");
        let base = parse_file_name("2026-12-04-235950+0800.log").unwrap().start;
        std::thread::scope(|s| {
            for t in 0..8 {
                let dir = dir.clone();
                s.spawn(move || {
                    let mut w = Writer::new(&dir);
                    for i in 0..40 {
                        w.write_line(&local_time(base + i, 0, 8 * 3600), &format!("t{t} i{i}")).unwrap();
                    }
                });
            }
        });
        let names = logs(&dir);
        assert_eq!(names.len(), 2, "{names:?}");
        let total: usize = names.iter().map(|n| lines(&dir, n).len()).sum();
        assert_eq!(total, 8 * 40);
    }

    #[test]
    fn a_new_file_deletes_the_files_older_than_thirty_days() {
        let td = tempfile::tempdir().unwrap();
        let dir = td.path().join("logs");
        fs::create_dir_all(&dir).unwrap();
        for n in ["2026-10-01-000000+0800.log", "2026-12-01-000000+0800.log", "notes.txt"] {
            fs::write(dir.join(n), "x\n").unwrap();
        }
        Writer::new(&dir).write_line(&at("2026-12-05-000012+0800"), "new").unwrap();
        assert_eq!(logs(&dir), ["2026-12-01-000000+0800.log", "2026-12-05-000012+0800.log"]);
        assert!(dir.join("notes.txt").exists());
    }

    /// `logs/fx-test/` with old files, `logs/KEEP-SINCE` holding `keep`, and a new line at 2026-12-05: the files left
    fn sweep_with(keep: Option<&str>) -> Vec<String> {
        let td = tempfile::tempdir().unwrap();
        let logs_dir = td.path().join("logs");
        let dir = logs_dir.join("fx-test");
        fs::create_dir_all(&dir).unwrap();
        for n in ["2026-10-01-000000+0800.log", "2026-10-20-120000+0800.log", "2026-12-01-000000+0800.log"] {
            fs::write(dir.join(n), "x\n").unwrap();
        }
        if let Some(k) = keep {
            fs::write(logs_dir.join(KEEP_SINCE), k).unwrap();
        }
        Writer::new(&dir).write_line(&at("2026-12-05-000012+0800"), "new").unwrap();
        logs(&dir)
    }

    #[test]
    fn keep_since_in_the_parent_keeps_the_files_whose_day_ends_after_it() {
        // 2026-10-20 12:00+08:00 ends at 10-21 00:00, after the time: kept; 10-01 ends before it: deleted
        assert_eq!(
            sweep_with(Some("2026-10-10-000000+0800\n")),
            ["2026-10-20-120000+0800.log", "2026-12-01-000000+0800.log", "2026-12-05-000012+0800.log"]
        );
    }

    #[test]
    fn no_keep_since_or_an_unparseable_one_is_the_thirty_day_rule() {
        let rule = ["2026-12-01-000000+0800.log", "2026-12-05-000012+0800.log"];
        assert_eq!(sweep_with(None), rule);
        assert_eq!(sweep_with(Some("soon")), rule);
        assert_eq!(sweep_with(Some("")), rule);
    }

    #[test]
    fn a_removed_link_is_made_again() {
        let td = tempfile::tempdir().unwrap();
        let dir = td.path().join("logs");
        let mut w = Writer::new(&dir);
        w.write_line(&at("2026-12-05-100000+0800"), "one").unwrap();
        fs::remove_file(dir.join(CURRENT)).unwrap();
        w.write_line(&at("2026-12-05-100005+0800"), "two").unwrap();
        assert_eq!(target(&dir), "2026-12-05-100005+0800.log");
        assert_eq!(lines(&dir, CURRENT), ["two"]);
    }

    #[test]
    fn the_rotation_rule() {
        let s = parse_file_name("2026-12-04-231500+0800.log");
        let start = s.unwrap().start;
        assert!(!must_rotate(s, 10, start + 44 * 60, 100));
        assert!(must_rotate(s, 10, start + 45 * 60, 100));
        assert!(must_rotate(s, 100, start, 100));
        assert!(!must_rotate(None, 99, start + 10 * 86_400, 100));
    }
}

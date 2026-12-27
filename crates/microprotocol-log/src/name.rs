//! The file names: `YYYY-MM-DD-HHMMSS+ZZZZ.log`, the local time of the file's first line with its
//! own offset. Everything that depends on a name reads the offset, never compares names as strings:
//! writers in `+0800` and `+1100` share one folder.

use microprotocol_util::clock::{civil_from_days, parse_stamp, LocalTime};

/// files older than this many days are deleted
pub const KEEP_DAYS: i64 = 30;

const DAY: i64 = 86_400;

/// what a file's name says: when its first line was written, and in which offset
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    /// UTC epoch seconds of the first line
    pub start: i64,
    /// seconds east of UTC, as the name writes it
    pub offset: i64,
}

impl FileStamp {
    /// the UTC epoch second of the next midnight in the file's own offset, at which a writer starts a new file
    pub fn next_midnight(&self) -> i64 {
        let local = self.start + self.offset;
        (local.div_euclid(DAY) + 1) * DAY - self.offset
    }

    /// the file is older than `KEEP_DAYS` at `now`
    pub fn is_expired(&self, now: i64) -> bool {
        self.start + KEEP_DAYS * DAY < now
    }
}

/// the local time at a UTC instant in a given offset, whatever zone the machine is in
pub fn local_time(epoch: i64, millis: u32, offset: i64) -> LocalTime {
    let local = epoch + offset;
    let (year, month, day) = civil_from_days(local.div_euclid(DAY));
    let s = local.rem_euclid(DAY);
    LocalTime {
        year,
        month,
        day,
        hour: (s / 3600) as u32,
        minute: (s % 3600 / 60) as u32,
        second: (s % 60) as u32,
        millis,
        offset,
        epoch,
    }
}

/// the name of a file whose first line is written at `time`
pub fn file_name(time: &LocalTime) -> String {
    format!("{}.log", time.stamp())
}

/// the time and offset in a file name; `None` for `current.log` and anything else that isn't a log file's name
pub fn parse_file_name(name: &str) -> Option<FileStamp> {
    let stamp = name.strip_suffix(".log")?;
    let start = parse_stamp(stamp)?;
    let b = stamp.as_bytes();
    let num = |r: std::ops::Range<usize>| stamp.get(r)?.parse::<i64>().ok();
    let sign = if b[17] == b'-' { -1 } else { 1 };
    let offset = sign * (num(18..20)? * 3600 + num(20..22)? * 60);
    Some(FileStamp { start, offset })
}

/// the file that holds the keep-since time, in the folder above a writer's own (`logs/KEEP-SINCE`)
pub const KEEP_SINCE: &str = "KEEP-SINCE";

/// the time in the text of a `KEEP-SINCE` file, as UTC epoch seconds: one line in the form of a log file's
/// name without `.log` (`2026-12-06-000000+0800`), trimmed; `None` for anything else, which counts as no file
pub fn parse_keep_since(text: &str) -> Option<i64> {
    let t = text.trim();
    if t.contains('\n') {
        return None;
    }
    parse_file_name(&format!("{t}.log")).map(|s| s.start)
}

/// the names among `names` that are log files older than `KEEP_DAYS` at `now`; any other name is left alone
pub fn expired<'a>(names: impl IntoIterator<Item = &'a str>, now: i64) -> Vec<&'a str> {
    expired_keeping(names, now, None)
}

/// like `expired`, but a file whose day ends after `keep_since` (UTC epoch seconds) is kept:
/// a file goes only when it is old and its next midnight, in its own offset, is at or before `keep_since`
pub fn expired_keeping<'a>(names: impl IntoIterator<Item = &'a str>, now: i64, keep_since: Option<i64>) -> Vec<&'a str> {
    names
        .into_iter()
        .filter(|n| parse_file_name(n).is_some_and(|s| s.is_expired(now) && keep_since.is_none_or(|k| s.next_midnight() <= k)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_the_first_lines_local_time_and_offset() {
        let t = local_time(1_796_400_012, 0, 8 * 3600);
        assert_eq!((t.year, t.month, t.day, t.hour, t.minute, t.second), (2026, 12, 5, 0, 0, 12));
        assert_eq!(file_name(&t), "2026-12-05-000012+0800.log");
        // the same instant in another offset is another name
        assert_eq!(file_name(&local_time(1_796_400_012, 0, 11 * 3600)), "2026-12-05-030012+1100.log");
        assert_eq!(parse_file_name("2026-12-05-000012+0800.log"), Some(FileStamp { start: 1_796_400_012, offset: 28_800 }));
    }

    #[test]
    fn what_is_not_a_log_files_name_does_not_parse() {
        for n in ["current.log", ".rotate.lock", "notes.txt", "2026-13-99-000000+0800.log", "2026-12-05-000012+0800", "2026-12-05-000012+0800.txt"] {
            assert_eq!(parse_file_name(n), None, "{n}");
        }
    }

    #[test]
    fn midnight_is_in_the_files_own_offset() {
        // first line 2026-12-04 23:15:00+08:00: the next midnight is 2026-12-05 00:00+08:00, 45 minutes on
        let s = parse_file_name("2026-12-04-231500+0800.log").unwrap();
        assert_eq!(s.next_midnight(), s.start + 45 * 60);
        // first line 2026-12-04 10:00:00+11:00: the next midnight is 14 hours on, which is 21:00+08:00
        let s = parse_file_name("2026-12-04-100000+1100.log").unwrap();
        assert_eq!(s.next_midnight(), s.start + 14 * 3600);
        // a first line at exactly midnight lasts the whole day
        let s = parse_file_name("2026-12-05-000000+0800.log").unwrap();
        assert_eq!(s.next_midnight(), s.start + DAY);
        // a negative offset
        let s = parse_file_name("2026-12-04-190000-0500.log").unwrap();
        assert_eq!(s.offset, -5 * 3600);
        assert_eq!(s.next_midnight(), s.start + 5 * 3600);
    }

    #[test]
    fn a_keep_since_is_one_trimmed_stamp_with_its_offset() {
        let t = parse_stamp("2026-12-06-000000+0800").unwrap();
        assert_eq!(parse_keep_since("2026-12-06-000000+0800"), Some(t));
        assert_eq!(parse_keep_since("  2026-12-06-000000+0800\n"), Some(t));
        for bad in ["", "\n", "2026-12-06-000000", "yesterday", "2026-12-06-000000+0800\n2026-12-07-000000+0800", "2026-12-06-000000+0800.log"] {
            assert_eq!(parse_keep_since(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn age_is_read_with_the_offset_not_from_the_string() {
        // now: 2026-12-05T00:12:03+08:00, which is 2026-12-04T16:12:03Z
        let now = parse_stamp("2026-12-05-001203+0800").unwrap();
        let names = [
            "2026-11-04-235959+0800.log", // 15:59:59Z on the 4th: old
            "2026-11-05-000000+0800.log", // 16:00:00Z: old
            "2026-11-05-002000+0800.log", // 16:20:00Z: kept
            "2026-11-05-030000+1100.log", // 16:00:00Z: old, though its name sorts after the +0800 ones above
            "2026-11-05-032000+1100.log", // 16:20:00Z: kept
            "current.log",
            ".rotate.lock",
            "2026-11-01-000000+0800.txt",
        ];
        assert_eq!(
            expired(names, now),
            ["2026-11-04-235959+0800.log", "2026-11-05-000000+0800.log", "2026-11-05-030000+1100.log"]
        );
    }
}

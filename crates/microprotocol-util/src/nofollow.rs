//! The no-follow walk: how the suite's own code, which runs outside the sandbox, touches a path agents can write
//! (since v7.5.0; merged from the harness's `confined` and the toolbox's `builtins/confined`).
//!
//! A sandboxed command can plant a link where a folder or file stood, and code that names that path afterwards
//! follows it to wherever it leads. So this code follows no link, unless the link was declared:
//!
//! - **One open per component:** the walk starts at `/` and opens each component relative to the last handle with
//!   `O_NOFOLLOW`; there is no check of a path followed by an open of it, since that gap is the race
//! - **Relative operations:** every create, rename and removal is `openat`, `renameat` or `unlinkat` on a handle
//! - **A link is refused** with a [`LinkRefused`] naming the link and where it leads, unless it is declared or a
//!   system link
//! - **A declared link** is one named in [`Declared`] by its path and its target: the walk reaches it at that path,
//!   `readlinkat` gives that target, and the walk goes on at the target
//! - **A within link** (since v7.20.0) is declared by its path and a folder: the walk follows it when its target, made
//!   absolute from the link's folder, is a direct child of that folder
//! - **A path-only link** (since v7.18.0) is declared by its path alone: the walk follows it wherever it leads
//! - **A system link** is one no agent can plant: owned by root, in a folder only root can write (macOS's `/tmp`,
//!   `/var` and `/etc`)
//! - **One hop per entry:** a target that is itself a link, or passes through one, is judged again; so is a link
//!   inside a declared folder
//! - **Deleting never follows:** a removal unlinks a link, declared or not, and never enters it
//! - **A start folder** (the microspace, the macrospace, the config folder) is opened with [`Dir::open_root`],
//!   which resolves it once; only what is below it is walked

use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::io::{self, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use rustix::fs::{self, AtFlags, FileType, Mode, OFlags};

#[cfg(test)]
mod tests;

/// how many folders deep a walk goes (one handle each): a folder nested deeper is left alone, and said so
pub const MAX_DEPTH: usize = 128;

/// how many declared or system links one walk follows
pub const MAX_HOPS: usize = 40;

/// what an entry is, as `lstat` says (a link is a link, never the thing it leads to)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Dir,
    Link,
    Other,
}

impl Kind {
    fn of(mode: u32) -> Kind {
        match FileType::from_raw_mode(mode as _) {
            FileType::RegularFile => Kind::File,
            FileType::Directory => Kind::Dir,
            FileType::Symlink => Kind::Link,
            _ => Kind::Other,
        }
    }
}

/// the error of meeting a link that is not declared: where it is, and where it leads
#[derive(Debug)]
pub struct LinkRefused {
    pub path: PathBuf,
    pub target: PathBuf,
}

impl std::fmt::Display for LinkRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // escaped: the target is a string an agent chose, and this is shown on a terminal
        write!(f, "{} is a link to {}: not followed", self.path.display().to_string().escape_debug(), self.target.display().to_string().escape_debug())
    }
}

impl std::error::Error for LinkRefused {}

/// the refusal inside `e`, if `e` is one
pub fn link_refused(e: &io::Error) -> Option<&LinkRefused> {
    e.get_ref().and_then(|inner| inner.downcast_ref::<LinkRefused>())
}

/// the error of reading a file that has other hard links: where it is, and how many names it has
#[derive(Debug)]
pub struct HardLinked {
    pub path: PathBuf,
    pub links: u64,
}

impl std::fmt::Display for HardLinked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} has {} hard links: not read", self.path.display().to_string().escape_debug(), self.links)
    }
}

impl std::error::Error for HardLinked {}

/// the hard-link refusal inside `e`, if `e` is one
pub fn hard_linked(e: &io::Error) -> Option<&HardLinked> {
    e.get_ref().and_then(|inner| inner.downcast_ref::<HardLinked>())
}

/// where a declared link may lead (since v7.20.0 for `Within`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Leads {
    /// to this target only
    To(PathBuf),
    /// anywhere: a path-only entry
    Anywhere,
    /// to a direct child of this folder: the link's target, made absolute from the link's folder, has this folder as its parent
    Within(PathBuf),
}

/// the links a walk may follow: each by its path and where it may lead, all absolute
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Declared {
    entries: Vec<(PathBuf, Leads)>,
}

impl Declared {
    /// no link is declared
    pub fn none() -> Declared {
        Declared::default()
    }

    /// the declared links, as `(path, target)` pairs of absolute paths
    ///
    /// - the folder of each path is resolved now, so a path written through a link higher up (or `/Users` another
    ///   way) still matches the place the walk reaches it
    /// - a trailing `/` on a target, and `.` or `..` in it, are dropped lexically
    /// - a path or a target that is not absolute is left out
    pub fn new(pairs: impl IntoIterator<Item = (PathBuf, PathBuf)>) -> Declared {
        Declared::with_path_only(pairs.into_iter().map(|(path, target)| (path, Some(target))))
    }

    /// as [`Declared::new`], and an entry with no target (since v7.18.0) is declared by its path alone: the
    /// walk follows that link wherever it leads (a relative path, or a relative target, is left out)
    pub fn with_path_only(pairs: impl IntoIterator<Item = (PathBuf, Option<PathBuf>)>) -> Declared {
        Declared::with_leads(pairs.into_iter().map(|(path, target)| (path, target.map_or(Leads::Anywhere, Leads::To))))
    }

    /// as [`Declared::with_path_only`], and an entry may be [`Leads::Within`] (since v7.20.0): the walk follows
    /// that link when its target is a direct child of the folder, and a folder itself
    ///
    /// - the folder is resolved like an entry's own folder, so a `within` written through a link higher up still matches
    /// - a path or a folder that is not absolute is left out
    pub fn with_leads(pairs: impl IntoIterator<Item = (PathBuf, Leads)>) -> Declared {
        let resolve = |path: &Path| -> Option<PathBuf> {
            let path = normalize(path);
            let name = path.file_name()?.to_owned();
            let parent = path.parent().and_then(|p| std::fs::canonicalize(p).ok()).or_else(|| path.parent().map(Path::to_path_buf))?;
            Some(parent.join(name))
        };
        let entries = pairs
            .into_iter()
            .filter(|(path, leads)| {
                path.is_absolute()
                    && match leads {
                        Leads::To(t) | Leads::Within(t) => t.is_absolute(),
                        Leads::Anywhere => true,
                    }
            })
            .filter_map(|(path, leads)| {
                let leads = match leads {
                    Leads::To(t) => Leads::To(normalize(&t)),
                    Leads::Anywhere => Leads::Anywhere,
                    Leads::Within(folder) => Leads::Within(resolve(&folder)?),
                };
                Some((resolve(&path)?, leads))
            })
            .collect();
        Declared { entries }
    }

    /// whether the walk, at the real path `link` and reading `target` (made absolute), may follow it: a
    /// path-only entry matches on the path, a `within` one on the path and the target's parent, any other on the
    /// path and the target; a `within` one also needs the target to be a folder (not a file, not a link)
    fn matches(&self, link: &Path, target: &Path) -> bool {
        self.entries.iter().any(|(p, leads)| {
            p == link
                && match leads {
                    Leads::Anywhere => true,
                    Leads::To(t) => t == target,
                    Leads::Within(folder) => target.parent() == Some(folder.as_path()) && std::fs::symlink_metadata(target).is_ok_and(|m| m.is_dir()),
                }
        })
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// `path` with `.` dropped and `..` taken lexically; `path` is absolute
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::from("/");
    for c in path.components() {
        match c {
            Component::Normal(name) => out.push(name),
            Component::ParentDir => {
                out.pop();
            }
            _ => {}
        }
    }
    out
}

/// a link's target as an absolute path: taken from the link's folder when relative
fn absolute(folder: &Path, target: &Path) -> PathBuf {
    if target.is_absolute() { normalize(target) } else { normalize(&folder.join(target)) }
}

/// where a link leads, as it reads; an error is the caller's to refuse on, never an empty target
fn read_link(dir: &impl AsFd, name: &OsStr) -> io::Result<PathBuf> {
    Ok(fs::readlinkat(dir, name, Vec::new()).map(|c| PathBuf::from(OsString::from_vec(c.into_bytes())))?)
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, what.to_string())
}

/// one name of one component: not empty, not `.` or `..`, no `/` and no NUL
fn check_name(name: &OsStr) -> io::Result<()> {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes == b"." || bytes == b".." || bytes.contains(&b'/') || bytes.contains(&0) {
        return Err(invalid(&format!("'{}' is not a single name", name.to_string_lossy())));
    }
    Ok(())
}

/// whether the link at `name` of `dir` is one no agent can plant: it and its folder are root's, and the folder is
/// not writable by anyone else
fn is_system_link(dir: &impl AsFd, link_uid: u32) -> bool {
    link_uid == 0 && fs::fstat(dir).is_ok_and(|st| st.st_uid == 0 && st.st_mode as u32 & 0o022 == 0)
}

#[cfg(test)]
type Hook = Box<dyn Fn(&Dir, &OsStr)>;

#[cfg(test)]
thread_local! {
    /// the links `log_link_removed` was told of
    static LOGGED: std::cell::RefCell<Links> = const { std::cell::RefCell::new(Vec::new()) };

    /// called between an entry's kind being read and its being acted on: where a test swaps a link in
    static AFTER_KIND: std::cell::RefCell<Option<Hook>> = const { std::cell::RefCell::new(None) };

    /// called before each component of `Dir::open_rel` is opened: where a test swaps a link in
    static BEFORE_OPEN: std::cell::RefCell<Option<Hook>> = const { std::cell::RefCell::new(None) };
}

/// links unlinked by a removal: where each was, and where it led
pub type Links = Vec<(PathBuf, PathBuf)>;

/// say that a link was unlinked: in the session log (in a test, kept for the test to read)
fn log_link_removed(path: &Path, target: &Path) {
    #[cfg(not(test))]
    crate::sessionlog::log("link-removed", serde_json::json!({"path": path.display().to_string(), "target": target.display().to_string()}));
    #[cfg(test)]
    LOGGED.with(|log| log.borrow_mut().push((path.to_path_buf(), target.to_path_buf())));
}

/// what `Dir::remove_contents` did
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Removed {
    /// the entries removed (a link counts once, and its target is untouched)
    pub removed: usize,
    /// the entries that could not be, with why
    pub failed: Vec<(OsString, String)>,
    /// the links among them, unlinked: where each was, and where it led (a sign of a planted one)
    pub links: Links,
}

/// the bytes of an open file, unless it has other hard links: `O_NOFOLLOW` stops a symlink, not a second name for a file the
/// sandbox keeps a command from reading (`ln ~/.ssh/key AGENTS.md`), so a file read as a source of the prompt must be sole
fn sole_bytes(mut file: std::fs::File, path: &Path) -> io::Result<Vec<u8>> {
    use std::io::Read;
    use std::os::unix::fs::MetadataExt;
    let links = file.metadata()?.nlink();
    if links != 1 {
        return Err(io::Error::other(HardLinked { path: path.to_path_buf(), links }));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// a handle opened with `O_NONBLOCK` (so that a FIFO swapped in at the name cannot make the open wait for a writer):
/// refuse what is neither a file nor a folder, then clear `O_NONBLOCK` so reads and writes behave as usual
fn settle(fd: OwnedFd, at: &Path) -> io::Result<OwnedFd> {
    let st = fs::fstat(&fd)?;
    if !matches!(Kind::of(st.st_mode as u32), Kind::File | Kind::Dir) {
        return Err(io::Error::other(format!("{}: not a file or folder", at.display())));
    }
    let flags = fs::fcntl_getfl(&fd)?;
    fs::fcntl_setfl(&fd, flags & !OFlags::NONBLOCK)?;
    Ok(fd)
}

/// walk the absolute `path` from `/`, one `openat` with `O_NOFOLLOW` per component; the last is opened with `last_flags`
/// and `mode`, the rest as folders. A link met on the way is followed only if it is a system link or declared: the walk
/// then goes on at its target. Returns the handle and the real path reached
fn walk(path: &Path, declared: &Declared, last_flags: OFlags, mode: Mode, mut hops: usize) -> io::Result<(OwnedFd, PathBuf)> {
    if !path.is_absolute() {
        return Err(invalid(&format!("'{}' is not an absolute path", path.display())));
    }
    let mut pending: VecDeque<OsString> = VecDeque::new();
    for c in path.components() {
        match c {
            Component::Normal(name) => {
                check_name(name)?;
                pending.push_back(name.to_owned());
            }
            Component::RootDir | Component::CurDir => {}
            _ => return Err(invalid(&format!("'{}' has a '..' in it", path.display()))),
        }
    }
    let open_root = |flags: OFlags| fs::open("/", flags | OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty());
    if pending.is_empty() {
        return Ok((open_root(last_flags & !(OFlags::CREATE | OFlags::EXCL))?, PathBuf::from("/")));
    }
    let (mut fd, mut here) = begin(&mut pending)?;
    while let Some(name) = pending.pop_front() {
        let last = pending.is_empty();
        let flags = if last { last_flags | OFlags::NONBLOCK } else { search_flags() };
        #[cfg(test)]
        BEFORE_WALK.with(|hook| if let Some(f) = hook.borrow().as_ref() { f(&here, &name) });
        match fs::openat(&fd, &name, flags | OFlags::NOFOLLOW | OFlags::CLOEXEC, mode) {
            Ok(opened) => {
                if last {
                    let at = here.join(&name);
                    return Ok((settle(opened, &at)?, at));
                }
                fd = opened;
                here.push(&name);
            }
            Err(errno) => {
                let link = fs::statat(&fd, &name, AtFlags::SYMLINK_NOFOLLOW).ok().filter(|st| Kind::of(st.st_mode as u32) == Kind::Link);
                let Some(st) = link else { return Err(errno.into()) };
                let target = read_link(&fd, &name)?;
                let abs = absolute(&here, &target);
                let at = here.join(&name);
                if !(is_system_link(&fd, st.st_uid) || declared.matches(&at, &abs)) {
                    return Err(io::Error::other(LinkRefused { path: at, target }));
                }
                hops += 1;
                if hops > MAX_HOPS {
                    return Err(io::Error::other(format!("{}: more than {MAX_HOPS} links followed", at.display())));
                }
                // go on at the target, then the rest of the path
                let mut next: VecDeque<OsString> = abs.components().filter_map(|c| if let Component::Normal(n) = c { Some(n.to_owned()) } else { None }).collect();
                next.extend(pending);
                pending = next;
                if pending.is_empty() {
                    // the link led to `/`
                    return Ok((open_root(last_flags & !(OFlags::CREATE | OFlags::EXCL))?, PathBuf::from("/")));
                }
                (fd, here) = begin(&mut pending)?;
            }
        }
    }
    Err(invalid("empty path"))
}

/// where a walk starts: `/`; a test may start it lower (see `ANCHOR`), since the sandbox keeps a test from opening `/`'s folders
fn begin(pending: &mut VecDeque<OsString>) -> io::Result<(OwnedFd, PathBuf)> {
    #[cfg(test)]
    if let Some(anchor) = ANCHOR.with(|a| a.borrow().clone()) {
        let parts: Vec<OsString> = anchor.components().filter_map(|c| if let Component::Normal(n) = c { Some(n.to_owned()) } else { None }).collect();
        if pending.iter().take(parts.len()).eq(parts.iter()) {
            pending.drain(..parts.len());
            let fd = fs::open(&anchor, search_flags() | OFlags::CLOEXEC, Mode::empty())?;
            return Ok((fd, anchor));
        }
    }
    let _ = &pending;
    Ok((fs::open("/", search_flags() | OFlags::CLOEXEC, Mode::empty())?, PathBuf::from("/")))
}

/// how a folder is opened only to pass through it: `O_SEARCH` on macOS, which the sandbox allows where a read open of `/`
/// and the folders above the microspace is refused; elsewhere a read open of a directory
#[cfg(target_os = "macos")]
fn search_flags() -> OFlags {
    OFlags::from_bits_retain(libc::O_SEARCH as _)
}

/// see the macOS form
#[cfg(not(target_os = "macos"))]
fn search_flags() -> OFlags {
    OFlags::RDONLY | OFlags::DIRECTORY
}

/// a test's hook, called before each component of a walk is opened
#[cfg(test)]
type WalkHook = Box<dyn Fn(&Path, &OsStr)>;

#[cfg(test)]
thread_local! {
    /// a real folder a test's walks start in, opened by its path, in place of `/`
    static ANCHOR: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };

    /// called before each component of a walk is opened, with the real path so far: where a test swaps a link in
    static BEFORE_WALK: std::cell::RefCell<Option<WalkHook>> = const { std::cell::RefCell::new(None) };
}

/// open the file at the absolute `path` for reading, walking it as [`walk`] does (a link is refused unless declared)
pub fn open_file(path: &Path, declared: &Declared) -> io::Result<std::fs::File> {
    let (fd, _) = walk(path, declared, OFlags::RDONLY, Mode::empty(), 0)?;
    Ok(std::fs::File::from(fd))
}

/// the bytes of the file at the absolute `path`, read through [`open_file`]
pub fn read_file(path: &Path, declared: &Declared) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    open_file(path, declared)?.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// the bytes of the file at the absolute `path`, unless it has other hard links (a [`HardLinked`] error)
pub fn read_sole(path: &Path, declared: &Declared) -> io::Result<Vec<u8>> {
    sole_bytes(open_file(path, declared)?, path)
}

/// an open directory: every operation is relative to it, and a link below it is refused unless declared
#[derive(Debug)]
pub struct Dir {
    fd: OwnedFd,
    /// where it was reached (a real path), for messages and for matching declared links; never used to open anything
    path: PathBuf,
    declared: Arc<Declared>,
}

impl Dir {
    /// open a start folder (one agents cannot write): its realpath is resolved, since it may be reached through a link
    /// (a microspace opened through a linked path, macOS's own `/tmp`), and opened; links below it are refused
    pub fn open_root(path: &Path) -> io::Result<Dir> {
        Dir::open_root_declaring(path, Declared::none())
    }

    /// [`Dir::open_root`], with links that may be followed below it
    pub fn open_root_declaring(path: &Path, declared: Declared) -> io::Result<Dir> {
        let real = std::fs::canonicalize(path)?;
        let fd = fs::open(&real, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty())?;
        Ok(Dir { fd, path: real, declared: Arc::new(declared) })
    }

    /// open the folder at the absolute `path`, in a place agents may write: walked from `/` as [`walk`] does, so a
    /// link in it is refused unless it is declared or a system link
    pub fn open(path: &Path, declared: &Declared) -> io::Result<Dir> {
        let (fd, real) = walk(path, declared, OFlags::RDONLY | OFlags::DIRECTORY, Mode::empty(), 0)?;
        Ok(Dir { fd, path: real, declared: Arc::new(declared.clone()) })
    }

    /// where this handle was reached, for messages
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `name` in this folder, for messages
    pub fn join(&self, name: impl AsRef<Path>) -> PathBuf {
        self.path.join(name)
    }

    /// another handle on the same folder
    pub fn try_clone(&self) -> io::Result<Dir> {
        Ok(Dir { fd: self.fd.try_clone()?, path: self.path.clone(), declared: self.declared.clone() })
    }

    /// open `name` here with `flags`: a link is followed only if it is declared or a system link, with `follow`;
    /// a deleting walk passes false and never follows
    fn open_entry(&self, name: &OsStr, flags: OFlags, mode: Mode, follow: bool) -> io::Result<(OwnedFd, PathBuf)> {
        check_name(name)?;
        match fs::openat(&self.fd, name, flags | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK, mode) {
            Ok(fd) => {
                let at = self.path.join(name);
                Ok((settle(fd, &at)?, at))
            }
            Err(errno) => {
                let Some(st) = fs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW).ok().filter(|st| Kind::of(st.st_mode as u32) == Kind::Link) else {
                    return Err(errno.into());
                };
                let target = read_link(&self.fd, name)?;
                let abs = absolute(&self.path, &target);
                let at = self.path.join(name);
                if follow && (is_system_link(&self.fd, st.st_uid) || self.declared.matches(&at, &abs)) {
                    return walk(&abs, &self.declared, flags, mode, 1);
                }
                Err(io::Error::other(LinkRefused { path: at, target }))
            }
        }
    }

    /// the sub-folder `name`: a link is refused with a [`LinkRefused`] unless it is declared
    pub fn open_dir(&self, name: &OsStr) -> io::Result<Dir> {
        let (fd, path) = self.open_entry(name, OFlags::RDONLY | OFlags::DIRECTORY, Mode::empty(), true)?;
        Ok(Dir { fd, path, declared: self.declared.clone() })
    }

    /// the sub-folder `name`, never through a link, declared or not
    fn open_dir_strict(&self, name: &OsStr) -> io::Result<Dir> {
        let (fd, path) = self.open_entry(name, OFlags::RDONLY | OFlags::DIRECTORY, Mode::empty(), false)?;
        Ok(Dir { fd, path, declared: self.declared.clone() })
    }

    /// the file `name` in this folder, opened for reading: a link is refused with a [`LinkRefused`] unless it is declared
    pub fn open_file(&self, name: &OsStr) -> io::Result<std::fs::File> {
        let (fd, _) = self.open_entry(name, OFlags::RDONLY, Mode::empty(), true)?;
        Ok(std::fs::File::from(fd))
    }

    /// the bytes of the file `name` in this folder, read through [`Dir::open_file`] unless it has other hard links
    /// (a [`HardLinked`] error): for a source of the prompt
    pub fn read_sole_file(&self, name: &OsStr) -> io::Result<Vec<u8>> {
        sole_bytes(self.open_file(name)?, &self.join(name))
    }

    /// the bytes of the file `name` in this folder, read through [`Dir::open_file`]
    pub fn read_file(&self, name: &OsStr) -> io::Result<Vec<u8>> {
        use std::io::Read;
        let mut bytes = Vec::new();
        self.open_file(name)?.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// the folder at `rel` below this one, each component opened relative to the one before; `rel` holds
    /// plain names only (no `..`, no root), and an empty `rel` is this folder
    pub fn open_rel(&self, rel: &Path) -> io::Result<Dir> {
        let mut dir = self.try_clone()?;
        for component in rel.components() {
            match component {
                Component::Normal(name) => {
                    #[cfg(test)]
                    BEFORE_OPEN.with(|hook| if let Some(f) = hook.borrow().as_ref() { f(&dir, name) });
                    dir = dir.open_dir(name)?;
                }
                Component::CurDir => {}
                _ => return Err(invalid(&format!("'{}' is not a path below the root", rel.display()))),
            }
        }
        Ok(dir)
    }

    /// the folder at `rel` below this one, made where it is missing (one `mkdirat` per component)
    pub fn create_dir_all(&self, rel: &Path) -> io::Result<Dir> {
        let mut dir = self.try_clone()?;
        for component in rel.components() {
            match component {
                Component::Normal(name) => {
                    check_name(name)?;
                    match fs::mkdirat(&dir.fd, name, Mode::from_bits_truncate(0o755)) {
                        Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                        Err(e) => return Err(e.into()),
                    }
                    dir = dir.open_dir(name)?;
                }
                Component::CurDir => {}
                _ => return Err(invalid(&format!("'{}' is not a path below the root", rel.display()))),
            }
        }
        Ok(dir)
    }

    /// what `name` is, by `lstat`
    pub fn kind(&self, name: &OsStr) -> io::Result<Kind> {
        check_name(name)?;
        Ok(Kind::of(fs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW)?.st_mode as u32))
    }

    /// where the link `name` leads, as it reads (not resolved)
    pub fn read_link(&self, name: &OsStr) -> io::Result<PathBuf> {
        check_name(name)?;
        read_link(&self.fd, name)
    }

    /// the entries of this folder with what each is, sorted by name
    pub fn entries(&self) -> io::Result<Vec<(OsString, Kind)>> {
        let mut all = Vec::new();
        for entry in fs::Dir::read_from(&self.fd)? {
            let entry = entry?;
            let bytes = entry.file_name().to_bytes();
            if bytes == b"." || bytes == b".." {
                continue;
            }
            let name = OsString::from_vec(bytes.to_vec());
            let kind = match entry.file_type() {
                FileType::RegularFile => Kind::File,
                FileType::Directory => Kind::Dir,
                FileType::Symlink => Kind::Link,
                FileType::Unknown => self.kind(&name).unwrap_or(Kind::Other),
                _ => Kind::Other,
            };
            all.push((name, kind));
        }
        all.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(all)
    }

    /// the newest modified time of `name` and everything under it, by `lstat` and handles (a link counts as itself)
    pub fn newest(&self, name: &OsStr) -> Option<SystemTime> {
        self.newest_at(name, 0)
    }

    /// `newest` at `depth` levels down: a folder deeper than [`MAX_DEPTH`] counts as itself
    fn newest_at(&self, name: &OsStr, depth: usize) -> Option<SystemTime> {
        check_name(name).ok()?;
        let st = fs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW).ok()?;
        let secs = u64::try_from(st.st_mtime).unwrap_or(0);
        let mut latest = Some(SystemTime::UNIX_EPOCH + Duration::new(secs, u32::try_from(st.st_mtime_nsec).unwrap_or(0).min(999_999_999)));
        if Kind::of(st.st_mode as u32) == Kind::Dir && depth < MAX_DEPTH {
            if let Ok(sub) = self.open_dir_strict(name) {
                for (child, _) in sub.entries().unwrap_or_default() {
                    latest = latest.max(sub.newest_at(&child, depth + 1));
                }
            }
        }
        latest
    }

    /// remove `name`: a file or a link is unlinked (a link's target is not touched, declared or not), a folder is
    /// emptied by handles, then removed
    pub fn remove_entry(&self, name: &OsStr) -> io::Result<()> {
        self.remove_entry_noting(name, &mut Links::new())
    }

    /// `remove_entry`, noting in `links` each link it unlinked (all are also logged)
    pub fn remove_entry_noting(&self, name: &OsStr, links: &mut Links) -> io::Result<()> {
        self.remove_entry_at(name, 0, links)
    }

    /// `remove_entry` at `depth` levels down: a folder deeper than [`MAX_DEPTH`] is left alone, and said so
    fn remove_entry_at(&self, name: &OsStr, depth: usize, links: &mut Links) -> io::Result<()> {
        let kind = self.kind(name)?;
        #[cfg(test)]
        AFTER_KIND.with(|hook| if let Some(f) = hook.borrow().as_ref() { f(self, name) });
        if kind == Kind::Dir {
            if depth >= MAX_DEPTH {
                return Err(io::Error::other(format!("{} is nested deeper than {MAX_DEPTH} folders: left alone", self.join(name).display())));
            }
            // swapped for a link since the kind was read: the strict open refuses it, and nothing is removed
            let sub = self.open_dir_strict(name)?;
            let done = sub.remove_contents_at(&[], depth + 1, links);
            if let Some((child, why)) = done.failed.first() {
                return Err(io::Error::other(format!("{}: {why}", sub.join(child).display())));
            }
            fs::unlinkat(&self.fd, name, AtFlags::REMOVEDIR)?;
        } else {
            let target = (kind == Kind::Link).then(|| read_link(&self.fd, name).unwrap_or_default());
            fs::unlinkat(&self.fd, name, AtFlags::empty())?;
            if let Some(target) = target {
                log_link_removed(&self.join(name), &target);
                links.push((self.join(name), target));
            }
        }
        Ok(())
    }

    /// remove every entry but the names in `keep`, going on past one that fails
    pub fn remove_contents(&self, keep: &[&str]) -> Removed {
        let mut links = Links::new();
        let mut done = self.remove_contents_at(keep, 0, &mut links);
        done.links = links;
        done
    }

    fn remove_contents_at(&self, keep: &[&str], depth: usize, links: &mut Links) -> Removed {
        let mut done = Removed::default();
        let entries = match self.entries() {
            Ok(entries) => entries,
            Err(e) => {
                done.failed.push((OsString::from("."), e.to_string()));
                return done;
            }
        };
        for (name, _) in entries {
            if keep.iter().any(|k| OsStr::new(k) == name) {
                continue;
            }
            match self.remove_entry_at(&name, depth, links) {
                Ok(()) => done.removed += 1,
                Err(e) => done.failed.push((name, e.to_string())),
            }
        }
        done
    }

    /// whether `name` is a regular file with no other hard link, by `lstat`: what may be read by path afterwards
    pub fn is_lone_file(&self, name: &OsStr) -> io::Result<bool> {
        check_name(name)?;
        let st = fs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW)?;
        Ok(Kind::of(st.st_mode as u32) == Kind::File && st.st_nlink == 1)
    }

    /// move `name` of this folder to `dest_name` of `dest` (`renameat`): the entry itself moves, whatever it is
    pub fn rename_into(&self, name: &OsStr, dest: &Dir, dest_name: &OsStr) -> io::Result<()> {
        check_name(name)?;
        check_name(dest_name)?;
        Ok(fs::renameat(&self.fd, name, &dest.fd, dest_name)?)
    }

    /// write a new file `name` here: created with `O_EXCL | O_NOFOLLOW`, so an existing entry or a link is refused
    pub fn write_new(&self, name: &OsStr, bytes: &[u8]) -> io::Result<()> {
        self.write_new_with_mode(name, bytes, 0o644)
    }

    /// [`Dir::write_new`] with the file's permission bits set to `mode & 0o777` exactly (the umask does not narrow them, and no
    /// setuid, setgid or sticky bit is set): for a file that replaces another and must keep its mode. A file that could not be
    /// written whole is removed again
    pub fn write_new_with_mode(&self, name: &OsStr, bytes: &[u8], mode: u32) -> io::Result<()> {
        check_name(name)?;
        let mode = Mode::from_bits_truncate((mode & 0o777) as _);
        let fd = fs::openat(&self.fd, name, OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC, mode)?;
        let mut file = std::fs::File::from(fd);
        let written = fs::fchmod(&file, mode).map_err(io::Error::from).and_then(|()| file.write_all(bytes));
        if written.is_err() {
            let _ = fs::unlinkat(&self.fd, name, AtFlags::empty());
        }
        written
    }
}

//! The audit log: one append-only, hash-chained record of what agents did, in
//! `$(user-state)/audit/YYYY-MM-DD.jsonl` (docs/audit-log.md). Every writer
//! (miha, maha, mito) uses [`append`]; a reader verifies with [`verify_dir`] or
//! a [`Verifier`].
//!
//! - **The files:** named by the UTC day of the moment of writing, plus
//!   `audit/.lock`. [`append`] writes to the newest file only, and opens a new
//!   one only when today's UTC day sorts after the newest file's name
//! - **An entry:** one JSON line: `v`, `seq`, `at`, `kind`, the writer's
//!   `agent`, `conversation`, `microspace` and `host`, the kind's own fields,
//!   `prev` and `hash`. Numbers are integers only
//! - **The chain:** `hash = sha256(prev + "\n" + dumps_sorted(entry without "hash"))`,
//!   with `dumps_sorted` Python's `json.dumps(sort_keys=True)`
//!   ([`crate::pyfmt::dumps_sorted`]); `seq` counts from 1 across all the files
//! - **Verifying** hashes what is stored: each line is a [`serde_json::Value`],
//!   never a typed entry, so a field a newer writer adds stays in the hash
//! - **Tamper-evident, not unalterable:** the same user can change any file; the
//!   chain shows it, and an anchor off the machine (the phone) keeps the heads
//!
//! Logging is best effort for a caller: a failure here must never break a tool
//! call (log it and carry on).

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::clock::{civil_from_days, days_from_civil, LocalTime};
use crate::locations::state_dir;
use crate::pyfmt::dumps_sorted;

/// the entry format's version, in every entry's `v`
pub const VERSION: u64 = 1;

/// the most bytes a whole stored entry (one line, without its newline) may take
pub const ENTRY_MAX: usize = 16 * 1024;

/// how long the harness keeps a day's file, in days
pub const KEEP_DAYS: i64 = 90;

/// the first window of a tail read, in bytes; it doubles until it finds the last complete line
pub const TAIL_START: u64 = 16 * 1024;

/// the file suffix of a day's segment
pub const SEGMENT_SUFFIX: &str = ".jsonl";

/// the keys of an entry that a writer's own fields may not use
pub const RESERVED: &[&str] = &["v", "seq", "at", "kind", "agent", "conversation", "microspace", "host", "truncated", "prev", "hash"];

/// what a trimmed or oversized string ends with
const ELLIPSIS: &str = "\u{2026}";

/// `,"hash":"` + 64 hex digits + `"`: the bytes the stored hash field adds to a line
const HASH_FIELD_LEN: usize = 74;

/// the most characters an argument's value keeps in a `script-run` entry
pub const ARGUMENT_CAP: usize = 200;

/// which tier a script was curated in: the `tier` of a `script-run` entry (docs/reported-scripts.md)
///
/// Moved here from the removed `reports` module in v6.0.0; the wire is unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    /// `run-safe-script`: runs outside the sandbox, with no approval prompt; a run of a safe script is not recorded
    Safe,
    /// `run-unsafe-script`: sandboxed; its `-unsandboxed` twin is not; a run of an unsafe script is not recorded
    Unsafe,
    /// `run-reported-script`: a script in `reported-scripts/`, run on the host with no approval prompt and
    /// no `-unsandboxed` twin, every run recorded
    Reported,
}

/// a call's argument value as an entry keeps it: a string as it is, anything else as compact JSON;
/// past [`ARGUMENT_CAP`] characters, the first `ARGUMENT_CAP - 1` and an ellipsis `…`
pub fn cap_argument(value: &Value) -> String {
    let text = match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    if text.chars().count() <= ARGUMENT_CAP {
        return text;
    }
    let mut capped: String = text.chars().take(ARGUMENT_CAP - 1).collect();
    capped.push('…');
    capped
}

/// a call's arguments as a `script-run` entry keeps them (standard input is not an argument and is never recorded)
pub fn arguments_of(arguments: &Map<String, Value>) -> BTreeMap<String, String> {
    arguments.iter().map(|(name, value)| (name.clone(), cap_argument(value))).collect()
}

/// the exclusive lock of the log, held until it is dropped
pub(crate) struct Lock {
    _file: File,
}

impl Lock {
    pub(crate) fn take(path: &Path) -> io::Result<Lock> {
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        loop {
            // SAFETY: flock takes a descriptor this process owns and touches no memory
            if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } == 0 {
                return Ok(Lock { _file: file });
            }
            let err = io::Error::last_os_error();
            if err.kind() != io::ErrorKind::Interrupted {
                return Err(err);
            }
        }
    }
}


// ---- where it lives ------------------------------------------------------------------------

/// the audit directory: `$(user-state)/audit`
pub fn audit_dir() -> PathBuf {
    state_dir().join("audit")
}

/// the lock file of an audit directory
pub fn lock_path(dir: &Path) -> PathBuf {
    dir.join(".lock")
}

/// the UTC day (`YYYY-MM-DD`) of epoch seconds
pub fn utc_day(epoch: i64) -> String {
    let (year, month, day) = civil_from_days(epoch.div_euclid(86_400));
    format!("{year:04}-{month:02}-{day:02}")
}

/// whether `text` is a valid `YYYY-MM-DD` date
pub fn is_day(text: &str) -> bool {
    let b = text.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let digits = |from: usize, to: usize| b[from..to].iter().all(u8::is_ascii_digit);
    if !(digits(0, 4) && digits(5, 7) && digits(8, 10)) {
        return false;
    }
    let month: u32 = text[5..7].parse().unwrap_or(0);
    let day: u32 = text[8..10].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// a segment's file name for a UTC day
pub fn segment_name(day: &str) -> String {
    format!("{day}{SEGMENT_SUFFIX}")
}

/// a segment's path for a UTC day
pub fn segment_path(dir: &Path, day: &str) -> PathBuf {
    dir.join(segment_name(day))
}

/// the UTC day a segment's file name carries; none for any other name
pub fn day_of(name: &str) -> Option<&str> {
    let day = name.strip_suffix(SEGMENT_SUFFIX)?;
    is_day(day).then_some(day)
}

fn day_of_path(path: &Path) -> Option<&str> {
    day_of(path.file_name()?.to_str()?)
}

/// the segment files of a directory, oldest first (their names are UTC days, so name order is time
/// order); a missing directory has none, and a file of any other name is not one
pub fn segments(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let read = match fs::read_dir(dir) {
        Ok(read) => read,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for entry in read {
        let path = entry?.path();
        let is_segment = day_of_path(&path).is_some();
        if is_segment {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}


// ---- who and when --------------------------------------------------------------------------

/// the moment of a write: UTC epoch seconds (it names the file) and the local, offset-aware time
/// the entry shows (`2026-11-22 21:14:03+08:00`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    pub epoch: i64,
    pub at: String,
}

impl Stamp {
    pub fn now() -> Stamp {
        let t = LocalTime::now();
        Stamp { epoch: t.epoch, at: t.ymd_hms_offset() }
    }
}

/// who is writing: the fields every entry carries
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Who {
    /// the agent's address (`arch/designer-3`), when there is one
    pub agent: Option<String>,
    /// the conversation's id, when there is one
    pub conversation: Option<String>,
    pub microspace: String,
    pub host: String,
}

impl Who {
    /// the writer here: the host is this machine's name
    pub fn new(agent: Option<&str>, conversation: Option<&str>, microspace: &str) -> Who {
        Who { agent: agent.map(str::to_string), conversation: conversation.map(str::to_string), microspace: microspace.to_string(), host: host_name() }
    }
}

/// this machine's name (empty if it can't be had)
pub fn host_name() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: gethostname writes at most buf.len() bytes into the buffer it is given
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
    if rc != 0 {
        return String::new();
    }
    let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

/// the epoch of an entry's `at` (`2026-11-22 21:14:03+08:00`, the space may be a `T`); none if it
/// isn't that shape
pub fn at_epoch(at: &str) -> Option<i64> {
    let b = at.as_bytes();
    let shaped = b.len() == 25
        && b[4] == b'-'
        && b[7] == b'-'
        && (b[10] == b' ' || b[10] == b'T')
        && b[13] == b':'
        && b[16] == b':'
        && (b[19] == b'+' || b[19] == b'-')
        && b[22] == b':';
    if !shaped {
        return None;
    }
    let digits = |from: usize, to: usize| -> Option<i64> {
        if !b[from..to].iter().all(u8::is_ascii_digit) {
            return None;
        }
        at[from..to].parse().ok()
    };
    let (year, month, day) = (digits(0, 4)?, digits(5, 7)?, digits(8, 10)?);
    let (hour, minute, second) = (digits(11, 13)?, digits(14, 16)?, digits(17, 19)?);
    let (off_hour, off_minute) = (digits(20, 22)?, digits(23, 25)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let sign = if b[19] == b'-' { -1 } else { 1 };
    let offset = sign * (off_hour * 3600 + off_minute * 60);
    Some(days_from_civil(year, month as u32, day as u32) * 86_400 + hour * 3600 + minute * 60 + second - offset)
}


// ---- the hash ------------------------------------------------------------------------------

/// lowercase hex sha256 of bytes
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// a reported script's `helpers_sha` (since v6.14.0): the hex sha256 of the `_`-prefixed `.py` files
/// directly in `dir` (the script's directory), over these bytes: the files sorted by base name (bytewise),
/// and for each its name, NUL, its length in decimal, NUL, then its content. Symlinks are followed; a
/// directory is not a helper. `None` when there are no helpers, or when `dir` or any helper cannot be read
/// (as the script's own `sha` is left out when it cannot be read). A file name in `dir` that is not valid
/// UTF-8 also gives `None`, whatever the file is: the name cannot be hashed as bytes the other side would
/// agree on, so the whole directory is left unhashed. docs/reported-scripts.md, "The helpers' hash"
pub fn helpers_sha(dir: &Path) -> Option<String> {
    let mut names: Vec<String> = Vec::new();
    for item in fs::read_dir(dir).ok()? {
        let name = item.ok()?.file_name().into_string().ok()?;
        if name.starts_with('_') && name.ends_with(".py") && dir.join(&name).is_file() {
            names.push(name);
        }
    }
    if names.is_empty() {
        return None;
    }
    names.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    let mut bytes: Vec<u8> = Vec::new();
    for name in &names {
        let content = fs::read(dir.join(name)).ok()?;
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(content.len().to_string().as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(&content);
    }
    Some(sha256_hex(&bytes))
}

/// the chain hash of an entry: `entry` is the whole entry without its `hash` (it holds `prev`)
pub fn entry_hash(prev: &str, entry: &Value) -> String {
    sha256_hex(format!("{prev}\n{}", dumps_sorted(entry)).as_bytes())
}

/// whether a stored entry's `hash` is the hash of the rest of it, as stored
pub fn hash_matches(entry: &Value) -> bool {
    let (Some(prev), Some(hash)) = (entry.get("prev").and_then(Value::as_str), entry.get("hash").and_then(Value::as_str)) else {
        return false;
    };
    let mut body = entry.clone();
    if let Some(object) = body.as_object_mut() {
        object.remove("hash");
    }
    entry_hash(prev, &body) == hash
}


// ---- the head ------------------------------------------------------------------------------

/// the newest entry of the chain: what the next entry links to, and what an anchor stores
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Head {
    pub seq: u64,
    pub hash: String,
    /// the head entry's `at`, as it is in the entry
    #[serde(default)]
    pub at: String,
}

/// the head an entry makes: it needs a `seq` and a `hash`
fn head_of(entry: &Value) -> Option<Head> {
    Some(Head {
        seq: entry.get("seq")?.as_u64()?,
        hash: entry.get("hash")?.as_str()?.to_string(),
        at: entry.get("at").and_then(Value::as_str).unwrap_or("").to_string(),
    })
}

/// a last line that did not end in a newline, and so was not a whole entry
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Torn {
    /// its length in bytes
    pub len: u64,
    /// the sha256 of its bytes
    pub sha256: String,
}

/// the end of one file
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tail {
    /// the last complete, parsable entry line (an unterminated last line counts when it is a whole,
    /// valid entry but for its newline)
    pub head: Option<Head>,
    /// the file ends in bytes that are not a whole entry
    pub torn: Option<Torn>,
    /// the file's last line is a whole entry but for its newline: the next write starts with one
    pub unterminated: bool,
}

/// the head of a file and the state of its end, reading from the end: a window of [`TAIL_START`]
/// bytes that doubles until it holds the last complete line, so any entry size finds it
///
/// - the head is the last line that ends in a newline and parses to an object with a `seq` and a `hash`
/// - bytes after the last newline are torn, unless they are a whole entry whose hash is right
/// - a file with no such line has no head (the caller falls back to the file before)
pub fn read_tail(path: &Path) -> io::Result<Tail> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    if size == 0 {
        return Ok(Tail::default());
    }
    let mut window = TAIL_START;
    loop {
        let take = window.min(size);
        file.seek(SeekFrom::Start(size - take))?;
        let mut buf = vec![0u8; take as usize];
        file.read_exact(&mut buf)?;
        let whole = take == size;
        let last_newline = buf.iter().rposition(|b| *b == b'\n');
        if last_newline.is_none() && !whole {
            window = window.saturating_mul(2);
            continue;
        }
        let (complete, fragment): (&[u8], &[u8]) = match last_newline {
            Some(i) => (&buf[..i], &buf[i + 1..]),
            None => (&buf[..0], &buf[..]),
        };
        // when the window starts mid-file, its first piece may be the end of a longer line
        let usable = if whole { 0 } else { 1 };
        let head = complete
            .split(|b| *b == b'\n')
            .skip(usable)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .find_map(|piece| serde_json::from_slice::<Value>(piece).ok().and_then(|v| head_of(&v)));
        if head.is_none() && !whole {
            window = window.saturating_mul(2);
            continue;
        }
        let mut tail = Tail { head, ..Tail::default() };
        if !fragment.is_empty() {
            let whole_entry = serde_json::from_slice::<Value>(fragment).ok().filter(hash_matches).and_then(|v| head_of(&v));
            match whole_entry {
                Some(head) => {
                    tail.head = Some(head);
                    tail.unterminated = true;
                }
                None => tail.torn = Some(Torn { len: fragment.len() as u64, sha256: sha256_hex(fragment) }),
            }
        }
        return Ok(tail);
    }
}


// ---- writing -------------------------------------------------------------------------------

/// add an entry to the log in [`audit_dir`], now, and protect a new file with `chflags uappnd`;
/// returns the new head
///
/// - `kind` is `tool-call`, `approval`, `script-run`, `agent`, `mail` or `audit` (docs/audit-log.md)
/// - `fields` are the kind's own: no reserved key, and integers only
pub fn append(who: &Who, kind: &str, fields: Map<String, Value>) -> io::Result<Head> {
    append_in(&audit_dir(), &Stamp::now(), who, kind, fields)
}

/// [`append`] to a directory, at a moment; a new file is protected
pub fn append_in(dir: &Path, stamp: &Stamp, who: &Who, kind: &str, fields: Map<String, Value>) -> io::Result<Head> {
    append_to(dir, stamp, who, kind, fields, true)
}

/// [`append_in`] with the file protection as a choice (a test's temporary directory can't be
/// cleaned while a file is append-only: pass `false`, or call [`unprotect`] after)
///
/// Under the directory's lock: the head is found (a torn or unterminated last line is dealt with),
/// then one `O_APPEND` write of one or more whole lines, then `fsync`. Nothing is ever rewritten.
///
/// - the newest file takes the entry, unless today's UTC day sorts after its name: then a new file
/// - the first entry of a new file carries the last hash of the file before
/// - a torn last line (no newline, not a whole entry): a newline is written, then an `audit` `torn`
///   entry with the bytes' length and sha256, then this entry
/// - a last line that is a whole entry but for its newline: only the newline is added
pub fn append_to(dir: &Path, stamp: &Stamp, who: &Who, kind: &str, fields: Map<String, Value>, protect: bool) -> io::Result<Head> {
    check_fields(&fields)?;
    fs::create_dir_all(dir)?;
    let _lock = Lock::take(&lock_path(dir))?;
    let segs = segments(dir)?;
    let today = utc_day(stamp.epoch);
    let newest = segs.last().cloned();
    let newest_tail = match &newest {
        Some(path) => read_tail(path)?,
        None => Tail::default(),
    };
    let rolls = match &newest {
        None => true,
        Some(path) => newest_tail.torn.is_none() && day_of_path(path).is_some_and(|day| today.as_str() > day),
    };
    let target = match (&newest, rolls) {
        (Some(path), false) => path.clone(),
        _ => segment_path(dir, &today),
    };
    let mut head = newest_tail.head.clone();
    if head.is_none() {
        for path in segs.iter().rev().skip(1) {
            if let Some(found) = read_tail(path)?.head {
                head = Some(found);
                break;
            }
        }
    }
    let mut text = String::new();
    if newest_tail.unterminated && rolls {
        if let Some(path) = &newest {
            OpenOptions::new().append(true).open(path)?.write_all(b"\n")?;
        }
    } else if newest_tail.unterminated || newest_tail.torn.is_some() {
        text.push('\n');
    }
    let mut prev = head.as_ref().map(|h| h.hash.clone()).unwrap_or_default();
    let mut seq = head.as_ref().map_or(0, |h| h.seq);
    if let Some(torn) = &newest_tail.torn {
        seq += 1;
        let mut torn_fields = Map::new();
        torn_fields.insert("event".into(), "torn".into());
        torn_fields.insert("file".into(), target.file_name().and_then(|n| n.to_str()).unwrap_or("").into());
        torn_fields.insert("length".into(), torn.len.into());
        torn_fields.insert("sha256".into(), torn.sha256.clone().into());
        let (line, hash) = build_line(seq, stamp, who, "audit", torn_fields, &prev)?;
        text.push_str(&line);
        text.push('\n');
        prev = hash;
    }
    seq += 1;
    let (line, hash) = build_line(seq, stamp, who, kind, fields, &prev)?;
    text.push_str(&line);
    text.push('\n');
    let existed = target.exists();
    let mut file = OpenOptions::new().create(true).append(true).open(&target)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    if protect && !existed {
        // a cheap guard against an accidental rewrite; a file system without it is no loss
        let _ = set_append_only(&target, true);
    }
    Ok(Head { seq, hash, at: stamp.at.clone() })
}

/// a writer's fields: no reserved key, and integers only (so re-serialising a number can't change it)
fn check_fields(fields: &Map<String, Value>) -> io::Result<()> {
    if let Some(key) = fields.keys().find(|k| RESERVED.contains(&k.as_str())) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("audit field `{key}` is reserved")));
    }
    if fields.values().any(has_float) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "audit fields are integers only, no floats"));
    }
    Ok(())
}

fn has_float(value: &Value) -> bool {
    match value {
        Value::Number(n) => n.is_f64(),
        Value::Array(items) => items.iter().any(has_float),
        Value::Object(map) => map.values().any(has_float),
        _ => false,
    }
}

/// the entry without its hash, the keys in the order the doc gives
fn entry_body(seq: u64, stamp: &Stamp, who: &Who, kind: &str, fields: &Map<String, Value>, truncated: bool, prev: &str) -> Value {
    let mut entry = Map::new();
    entry.insert("v".into(), VERSION.into());
    entry.insert("seq".into(), seq.into());
    entry.insert("at".into(), stamp.at.clone().into());
    entry.insert("kind".into(), kind.into());
    if let Some(agent) = &who.agent {
        entry.insert("agent".into(), agent.clone().into());
    }
    if let Some(conversation) = &who.conversation {
        entry.insert("conversation".into(), conversation.clone().into());
    }
    entry.insert("microspace".into(), who.microspace.clone().into());
    entry.insert("host".into(), who.host.clone().into());
    for (key, value) in fields {
        entry.insert(key.clone(), value.clone());
    }
    if truncated {
        entry.insert("truncated".into(), true.into());
    }
    entry.insert("prev".into(), prev.into());
    Value::Object(entry)
}

/// the stored line (no newline) and the hash of an entry, with the longest string values trimmed
/// until the whole line fits [`ENTRY_MAX`] (`"truncated": true` then says so)
fn build_line(seq: u64, stamp: &Stamp, who: &Who, kind: &str, mut fields: Map<String, Value>, prev: &str) -> io::Result<(String, String)> {
    let mut truncated = false;
    loop {
        let body = entry_body(seq, stamp, who, kind, &fields, truncated, prev);
        let size = serde_json::to_string(&body)?.len() + HASH_FIELD_LEN;
        if size <= ENTRY_MAX {
            let hash = entry_hash(prev, &body);
            let mut stored = body;
            if let Some(object) = stored.as_object_mut() {
                object.insert("hash".into(), hash.clone().into());
            }
            return Ok((serde_json::to_string(&stored)?, hash));
        }
        let longest = fields.values().map(longest_string).max().unwrap_or(0);
        if longest <= ELLIPSIS.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "an audit entry that cannot be trimmed to fit"));
        }
        let by = size - ENTRY_MAX;
        let cut = fields.values_mut().any(|value| cut_first_of_length(value, longest, by));
        if !cut {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "an audit entry that cannot be trimmed to fit"));
        }
        truncated = true;
    }
}

/// the byte length of the longest string in a value
fn longest_string(value: &Value) -> usize {
    match value {
        Value::String(s) => s.len(),
        Value::Array(items) => items.iter().map(longest_string).max().unwrap_or(0),
        Value::Object(map) => map.values().map(longest_string).max().unwrap_or(0),
        _ => 0,
    }
}

/// shorten the first string of exactly `length` bytes by `by` bytes, ending it with an ellipsis
fn cut_first_of_length(value: &mut Value, length: usize, by: usize) -> bool {
    match value {
        Value::String(s) => {
            if s.len() != length {
                return false;
            }
            let mut end = s.len().saturating_sub(by + ELLIPSIS.len());
            while !s.is_char_boundary(end) {
                end -= 1;
            }
            s.truncate(end);
            s.push_str(ELLIPSIS);
            true
        }
        Value::Array(items) => items.iter_mut().any(|v| cut_first_of_length(v, length, by)),
        Value::Object(map) => map.values_mut().any(|v| cut_first_of_length(v, length, by)),
        _ => false,
    }
}

/// `chflags uappnd` on (or off): the file can then only be appended to; macOS only, a no-op elsewhere
#[cfg(target_os = "macos")]
fn set_append_only(path: &Path, on: bool) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let flags = if on { libc::UF_APPEND } else { 0 };
    // SAFETY: chflags reads a NUL-terminated path that outlives the call
    if unsafe { libc::chflags(c_path.as_ptr(), flags) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(target_os = "macos"))]
fn set_append_only(_path: &Path, _on: bool) -> io::Result<()> {
    Ok(())
}

/// clear the append-only flag of every segment of a directory (a test's clean-up, or before a delete)
///
/// goes on past a file it can't change, and returns the first error
pub fn unprotect(dir: &Path) -> io::Result<()> {
    let mut first = None;
    for path in segments(dir)? {
        if let Err(e) = set_append_only(&path, false) {
            first.get_or_insert(e);
        }
    }
    first.map_or(Ok(()), Err)
}


// ---- trimming ------------------------------------------------------------------------------

/// a day's file the trim removed
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trimmed {
    pub file: String,
    pub last_seq: u64,
    pub last_hash: String,
}

/// delete the whole files older than `keep_days` before `stamp`'s UTC day (by file name), oldest
/// first, never the newest file; before each deletion write an `audit` `trimmed` entry with the
/// file's last `seq` and hash and the `first_kept` that follows it
///
/// - `first_kept` is `{"seq": last + 1, "prev": last hash, "day": the removed file's UTC day}`
/// - `day` is a hint for a display ("history starts after ..."); it is **not a security check**,
///   because whoever deletes the log can write it too
/// - a file with no entry in it is deleted without one when it is empty, and left when it is not
pub fn trim(dir: &Path, stamp: &Stamp, who: &Who, keep_days: i64, protect: bool) -> io::Result<Vec<Trimmed>> {
    let cutoff = utc_day(stamp.epoch - keep_days * 86_400);
    let segs = segments(dir)?;
    let Some((_newest, older)) = segs.split_last() else {
        return Ok(Vec::new());
    };
    let mut done = Vec::new();
    for path in older {
        let Some(day) = day_of_path(path).filter(|day| *day < cutoff.as_str()).map(str::to_string) else {
            break;
        };
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        match read_tail(path)?.head {
            Some(last) => {
                let mut first_kept = Map::new();
                first_kept.insert("seq".into(), (last.seq + 1).into());
                first_kept.insert("prev".into(), last.hash.clone().into());
                first_kept.insert("day".into(), day.into());
                let mut fields = Map::new();
                fields.insert("event".into(), "trimmed".into());
                fields.insert("file".into(), name.clone().into());
                fields.insert("last_seq".into(), last.seq.into());
                fields.insert("last_hash".into(), last.hash.clone().into());
                fields.insert("first_kept".into(), Value::Object(first_kept));
                append_to(dir, stamp, who, "audit", fields, protect)?;
                let _ = set_append_only(path, false);
                remove_if_there(path)?;
                done.push(Trimmed { file: name, last_seq: last.seq, last_hash: last.hash });
            }
            None if fs::metadata(path)?.len() == 0 => {
                let _ = set_append_only(path, false);
                remove_if_there(path)?;
            }
            None => {}
        }
    }
    Ok(done)
}


/// delete a file; one already gone (a second trimmer got there first) is done
fn remove_if_there(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}


// ---- verifying -----------------------------------------------------------------------------

/// what a verify found wrong at a `seq`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BreakKind {
    /// the stored hash is not the hash of the entry, or `prev` is not the hash before it
    Mismatch,
    /// a line that is not an entry (a torn write, or garbage)
    Torn,
    /// `seq` did not follow the one before it (an entry is missing)
    Gap,
    /// a kind a newer harness added: a client reads a break of a kind it does not know as a failure
    /// only through `Chain::ok`, which the harness computes
    #[serde(other, skip_serializing)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Break {
    pub seq: u64,
    pub kind: BreakKind,
}

/// where the log's history starts: from the newest `trimmed` entry, or seq 1 with an empty `prev`
/// when nothing has been trimmed
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirstKept {
    pub seq: u64,
    /// the hash of the entry before `seq`, which is gone
    pub prev: String,
    /// the UTC day (`YYYY-MM-DD`) of the newest file the trim removed, or empty when none was; a
    /// hint for a display, **not a security check**
    #[serde(default)]
    pub day: String,
}

impl Default for FirstKept {
    fn default() -> FirstKept {
        FirstKept { seq: 1, prev: String::new(), day: String::new() }
    }
}

/// what a verify says of the whole log: the `chain` of the audit session's frames
///
/// `seen` and `unseen` (since v5.19.0) are the shared "new since you last looked" mark and the
/// number of notable entries above it: the harness fills them in (a verify knows neither), and
/// sends them in every frame, 0 when nothing is marked. A frame without them reads as 0 and 0; a
/// client that must tell a harness that serves the mark from one that does not looks for the key
/// `seen` in the JSON (docs/audit-log.md, "Seen")
///
/// `alerts` (since v6.9.0) is the harness's: whether it takes the report of a banner for an alert
///
/// `nano_seq` (since v6.1.0) is the watcher's own: a verify knows none, so `Verifier` and `verify_dir`
/// leave it `None` and the harness sets it per watcher
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chain {
    /// no `mismatch` and no `gap`; a `torn` line is reported but is not a failure
    pub ok: bool,
    /// the newest entry, or null when the log is empty
    #[serde(default)]
    pub head: Option<Head>,
    #[serde(default)]
    pub first_kept: FirstKept,
    #[serde(default)]
    pub breaks: Vec<Break>,
    /// the `seq` the shared mark is at (`seen.json`, [`read_seen`]); 0 when none
    #[serde(default)]
    pub seen: u64,
    /// how many [`is_notable`] entries have a `seq` above `seen`
    #[serde(default)]
    pub unseen: u64,
    /// (since v6.1.0) per watcher: the last `client_seq` written for the watcher's `client_id` (0 when
    /// none yet). Present only on a harness that takes `audit-nano`, and only for a watcher whose attach
    /// gave a `client_id`; absent otherwise (so a phone that finds none sends nothing)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nano_seq: Option<u64>,
    /// (since v6.9.0) true when the harness takes `audit-notified` with `what` `alert` (a front end's
    /// report of the banner it posted for an [`is_alert`] entry). Written only when true, so an older
    /// harness's chain has none and a client reads it as false, and sends no alert report. `Verifier`
    /// and `verify_dir` leave it false; the harness sets it
    #[serde(default, skip_serializing_if = "is_false")]
    pub alerts: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// a verify, entry by entry: feed it the log's lines or entries in order
///
/// - each entry's hash is recomputed from what is stored and compared with its `hash`
/// - its `prev` must be the stored hash of the entry before, and its `seq` that one's plus one; a
///   break is local: the entry after a bad one still links to what the bad one stored
/// - the first entry must be the log's `first_kept`: `seq` 1 with an empty `prev`, or the newest
///   `trimmed` entry's. An older file that a trim has written about but not yet deleted is fine
/// - a `trimmed` entry's `first_kept` is read as it is stored; its `day` is only checked to be a
///   valid `YYYY-MM-DD` or empty
#[derive(Debug, Clone, Default)]
pub struct Verifier {
    prev: Option<String>,
    last_seq: Option<u64>,
    first: Option<(u64, String)>,
    head: Option<Head>,
    first_kept: FirstKept,
    breaks: Vec<Break>,
    /// the entries fed so far that were entries
    pub checked: u64,
}

impl Verifier {
    pub fn new() -> Verifier {
        Verifier::default()
    }

    /// carry on after a head already verified (an incremental verify), with the `first_kept` known
    pub fn resume(head: &Head, first_kept: FirstKept) -> Verifier {
        Verifier { prev: Some(head.hash.clone()), last_seq: Some(head.seq), head: Some(head.clone()), first_kept, ..Verifier::default() }
    }

    fn flag(&mut self, seq: u64, kind: BreakKind) {
        let this = Break { seq, kind };
        if self.breaks.last() != Some(&this) {
            self.breaks.push(this);
        }
    }

    fn torn(&mut self) {
        let seq = self.last_seq.map_or(1, |last| last + 1);
        self.flag(seq, BreakKind::Torn);
    }

    /// feed one stored line (without its newline): a blank line is skipped, and one that is not an
    /// entry is a `torn` break
    pub fn feed_line(&mut self, line: &[u8]) {
        if line.iter().all(u8::is_ascii_whitespace) {
            return;
        }
        match serde_json::from_slice::<Value>(line) {
            Ok(value) if value.is_object() => self.feed(&value),
            _ => self.torn(),
        }
    }

    /// feed one entry, as stored
    pub fn feed(&mut self, entry: &Value) {
        let fields = entry.as_object().and_then(|o| Some((o.get("seq")?.as_u64()?, o.get("prev")?.as_str()?, o.get("hash")?.as_str()?)));
        let Some((seq, prev, hash)) = fields else {
            return self.torn();
        };
        self.checked += 1;
        let mut bad = !hash_matches(entry);
        if let (Some(before), Some(last)) = (self.prev.clone(), self.last_seq) {
            if seq != last + 1 {
                self.flag(seq, BreakKind::Gap);
            }
            if before != prev {
                bad = true;
            }
        } else if self.first.is_none() {
            self.first = Some((seq, prev.to_string()));
        }
        let is_trim = entry.get("kind").and_then(Value::as_str) == Some("audit") && entry.get("event").and_then(Value::as_str) == Some("trimmed");
        if is_trim {
            match first_kept_of(entry) {
                Some(first_kept) => self.first_kept = first_kept,
                None => bad = true,
            }
        }
        if bad {
            self.flag(seq, BreakKind::Mismatch);
        }
        self.prev = Some(hash.to_string());
        self.last_seq = Some(seq);
        self.head = head_of(entry);
    }

    /// the verdict so far
    pub fn chain(&self) -> Chain {
        let mut breaks = self.breaks.clone();
        if let Some((seq, prev)) = &self.first {
            let kept = &self.first_kept;
            if *seq > kept.seq {
                breaks.push(Break { seq: *seq, kind: BreakKind::Gap });
            } else if *seq == kept.seq && *prev != kept.prev {
                breaks.push(Break { seq: *seq, kind: BreakKind::Mismatch });
            }
        }
        let ok = breaks.iter().all(|b| b.kind == BreakKind::Torn);
        Chain { ok, head: self.head.clone(), first_kept: self.first_kept.clone(), breaks, seen: 0, unseen: 0, nano_seq: None, alerts: false }
    }

    pub fn finish(self) -> Chain {
        self.chain()
    }
}

/// a `trimmed` entry's `first_kept`, if it is well formed and agrees with the entry itself
///
/// - a `seq`, a `prev`, and a `day` that is a valid date or empty (absent is empty)
/// - `seq` is the entry's `last_seq` plus one, `prev` is its `last_hash`, and `seq` is not past the
///   entry's own `seq`: `trim` always writes it so, and one that does not agree would quietly turn
///   off the first-entry check and the anchor's rules
fn first_kept_of(entry: &Value) -> Option<FirstKept> {
    let first_kept = entry.get("first_kept")?;
    let day = first_kept.get("day").map_or(Some(""), Value::as_str)?;
    if !day.is_empty() && !is_day(day) {
        return None;
    }
    let kept = FirstKept { seq: first_kept.get("seq")?.as_u64()?, prev: first_kept.get("prev")?.as_str()?.to_string(), day: day.to_string() };
    let agrees = entry.get("last_seq")?.as_u64()?.checked_add(1)? == kept.seq
        && entry.get("last_hash")?.as_str()? == kept.prev
        && kept.seq <= entry.get("seq")?.as_u64()?;
    agrees.then_some(kept)
}

/// verify entries as stored, oldest first, from the start of a log
pub fn verify_range(entries: &[Value]) -> Chain {
    let mut verifier = Verifier::new();
    for entry in entries {
        verifier.feed(entry);
    }
    verifier.finish()
}

/// verify every file of a directory, oldest first; an empty log is a chain with no head and no break
pub fn verify_dir(dir: &Path) -> io::Result<Chain> {
    let mut verifier = Verifier::new();
    for path in segments(dir)? {
        let bytes = fs::read(&path)?;
        for line in bytes.split(|b| *b == b'\n') {
            verifier.feed_line(line);
        }
    }
    Ok(verifier.finish())
}

/// the stored hash of each of the `seqs`, in the order asked, or none for a `seq` no file holds
pub fn hashes(dir: &Path, seqs: &[u64]) -> io::Result<Vec<Option<String>>> {
    let mut found = std::collections::BTreeMap::new();
    for path in segments(dir)? {
        let bytes = fs::read(&path)?;
        for line in bytes.split(|b| *b == b'\n') {
            let Some(head) = serde_json::from_slice::<Value>(line).ok().and_then(|v| head_of(&v)) else {
                continue;
            };
            if seqs.contains(&head.seq) {
                found.insert(head.seq, head.hash);
            }
        }
    }
    Ok(seqs.iter().map(|seq| found.get(seq).cloned()).collect())
}


// ---- seen, notable entries, and an ask's key -----------------------------------------------

/// the entry `kind` of a notification's life (maha writes it)
pub const KIND_NOTIFICATION: &str = "notification";

/// the entry `kind` of the harness's own events (maha writes it)
pub const KIND_HARNESS: &str = "harness";

/// the entry `kind` of a nanoagent's life on the phone (since v6.1.0; maha writes it on the phone's
/// word, docs/audit-log.md, "The `nano` entries"). Never notable
pub const KIND_NANO: &str = "nano";

/// the entry `kind` of a sandbox denial (since v6.9.0; miha writes it, docs/audit-log.md, "The `sandbox`
/// entries"). One `event`, [`EVENT_DENIED`]. Notable only when it touched the audit fence
pub const KIND_SANDBOX: &str = "sandbox";

/// the entry `kind` of a change to what an agent may do (since v6.9.0; miha writes it): one `event`,
/// `rules`. Always notable
pub const KIND_CONFIG: &str = "config";

/// the entry `kind` of remote access to the harness (since v6.9.0; maha writes it): `refused`, `paired`
/// and `forgotten`. Always notable; `refused` is an alert
pub const KIND_ACCESS: &str = "access";

/// the entry `kind` of a scheduled worker's run (since v6.13.0; maha writes it, docs/audit-log.md, "The
/// `worker` entries"): one `event`, [`EVENT_RAN`], with `worker`, `what` and `state`. Neither notable
/// nor routine
pub const KIND_WORKER: &str = "worker";

/// the `worker` entry's one `event`: a scheduled worker ran (and the `schedule` entry's, since v7.18.0)
pub const EVENT_RAN: &str = "ran";

/// the entry `kind` of a scheduled prompt's run (since v7.18.0; maha writes it, docs/audit-log.md, "The
/// `schedule` entries"): the `event` is [`EVENT_RAN`] or [`EVENT_SKIPPED`], with `id` and `label`. It replaces the
/// `worker` `ran` entry for a prompt. Neither notable nor routine
pub const KIND_SCHEDULE: &str = "schedule";

/// the `schedule` entry's `event` for missed runs that were not started (with `count`)
pub const EVENT_SKIPPED: &str = "skipped";

/// the entry `kind` of a reminder's firing (maha writes it, docs/audit-log.md, "The
/// `reminder` entries"): one `event`, [`EVENT_FIRED`], with `id` and `label`. It replaces the `schedule`
/// entries for new reminders; readers still show the old ones. Neither notable nor routine
pub const KIND_REMINDER: &str = "reminder";

/// the `reminder` entry's first `event`: the reminder fired and its turn was queued; fields `id`, `label`,
/// [`FIELD_LATE_SECS`] and, when set, [`FIELD_HOST_SUSPENDED`]
pub const EVENT_FIRED: &str = "fired";

/// the `reminder` entry's second `event` (since v8.35.0): a run was skipped, never fired late,
/// because its agent was inactive; fields `id`, `label` and `why` ([`WHY_INACTIVE`]). Not the `schedule`
/// kind's [`EVENT_SKIPPED`], which has a `count`: this is its own constant
pub const EVENT_REMINDER_SKIPPED: &str = "skipped";

/// the `why` of a `reminder` `skipped` entry: the agent had no session
pub const WHY_INACTIVE: &str = "inactive";

/// a `reminder` `fired` entry's field (since v8.44.0): whole seconds between the `next_due` it fired at
/// and now, 0 when on time; present on every `fired` entry, for `every`, `at` and `calendar` reminders alike
pub const FIELD_LATE_SECS: &str = "late_secs";

/// a `reminder` `fired` entry's field (since v8.44.0): `true` when the pass that fired it found the
/// host had been suspended; absent otherwise
pub const FIELD_HOST_SUSPENDED: &str = "host_suspended";

/// the `harness` entry's `event` for a macro harness chore's run (since v7.15.0; maha writes it, docs/audit-log.md,
/// "The `harness` entries"), with `what` ([`CHORE_TMP_SWEEP`], [`CHORE_AUDIT_TRIM`] or [`CHORE_REPORT_AGE`]), `ok` and
/// `detail`. Routine when `ok` is true, notable when it is false; never an alert
pub const EVENT_CHORE: &str = "chore";

/// a `chore`'s `what`: the tmp sweep
pub const CHORE_TMP_SWEEP: &str = "tmp-sweep";

/// a `chore`'s `what`: the audit trim
pub const CHORE_AUDIT_TRIM: &str = "audit-trim";

/// a `chore`'s `what`: the report age-out
pub const CHORE_REPORT_AGE: &str = "report-age";

/// the entry `kind` of the agent's place (since v6.14.0; maha writes it, docs/audit-log.md, "The
/// `place` entries"): one `event` of `shared`, `changed`, `withdrawn` (with `why`) or `refused` (with
/// the offering device's `source_name`). Never the place itself. Neither notable nor routine
pub const KIND_PLACE: &str = "place";

/// the `sandbox` entry's one `event`
pub const EVENT_DENIED: &str = "denied";

/// the `sandbox` entry's `event` for a request the proxy let through and reported (since v7.6.0): an
/// unlisted web read under `[toolbox] web-reads` of `report` or `notify`. Fields as for `denied`, plus
/// `notify` true in notify mode. Notable, never an alert
pub const EVENT_REPORTED: &str = "reported";

/// a `sandbox` `denied` entry's `detail` (since v7.6.0) for the first refusal in the hour by the read
/// cap: an alert
pub const DETAIL_READ_CAP: &str = "read-cap";

/// a `sandbox` `denied` entry's `detail` (since v7.6.0) for a later refusal by the read cap in the
/// same hour: notable, not an alert
pub const DETAIL_READ_CAP_AGAIN: &str = "read-cap-again";

/// a `sandbox` `denied` entry's `detail` (since v7.6.0) for a refusal by the send cap: notable, not an
/// alert
pub const DETAIL_SEND_CAP: &str = "send-cap";

/// a notification `alerted` entry's `what` (since v7.6.0) for the push of a `notify` web read. Not
/// notable: its `reported` entry is
pub const WHAT_WEB_READ: &str = "web-read";

/// the `access` entry's `event` for a bad or missing bearer token, and the `notification` entry's
/// `event` for a client's answer to an ask that the harness refused (fields `ask`, `answer`, `reason`,
/// `client`): notable, not an alert (docs/approve-five-minutes.md)
pub const EVENT_REFUSED: &str = "refused";

/// the `notification` entry's `event` (since v6.9.0) for a push or banner that answers no ask: an
/// alert, a crash, a reported script with `notify`
pub const EVENT_ALERTED: &str = "alerted";

/// an `alerted` entry's `what` for a reported script's run that was pushed (since v6.14.0 it also
/// carries `script` and `why`, docs/reported-scripts.md, "New and changed scripts"); notable, never an alert
pub const WHAT_SCRIPT: &str = "script";

/// a script-run `alerted`'s `why` (since v6.14.0): no earlier run of that script name in the chain
pub const WHY_NEW: &str = "new";

/// a script-run `alerted`'s `why`: earlier runs of the name, none with this `sha` (the script file changed)
pub const WHY_CHANGED: &str = "changed";

/// a script-run `alerted`'s `why`: the `sha` is known but earlier runs of the name have a `helpers_sha`,
/// none this one (a `_` helper beside the script changed)
pub const WHY_HELPERS_CHANGED: &str = "helpers-changed";

/// a script-run `alerted`'s `why`: the script's front matter has `notify: true`, so every run is pushed
pub const WHY_NOTIFY: &str = "notify";

/// the reported scripts that are routine version control (since v6.14.0): a `script-run` of one is not
/// [`is_notable`], so about four runs in five stop moving the Audit trail's badge. A change to one still
/// pushes (docs/reported-scripts.md, "New and changed scripts"). A named list: any other name, and every
/// name added later, stays notable until it is added here
pub const GIT_SCRIPTS: [&str; 3] = ["git-push", "git-branch-delete", "git-update-branch"];

/// the `audit` entry `event` maha writes when the rate cap dropped some `audit-notified` reports:
/// `client`, `remote`, `count`
pub const EVENT_DROPPED: &str = "dropped";

/// the most characters of a notification's text kept in an entry (`asked`'s `subject` and `text`,
/// `shown`'s `title` and `body`)
pub const TEXT_MAX: usize = 120;

/// the scope of the ask key of Macromail's held mail, which has no conversation
pub const MOVER_SCOPE: &str = "mover";

/// `text` capped at [`TEXT_MAX`] characters: one that is longer is cut to the first
/// `TEXT_MAX - 1` characters and an ellipsis, so the result is `TEXT_MAX` characters at most
pub fn cap_text(text: &str) -> String {
    if text.chars().count() <= TEXT_MAX {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(TEXT_MAX - 1).collect();
    cut.push_str(ELLIPSIS);
    cut
}

/// the file of the shared "new since you last looked" mark, in the audit directory
pub const SEEN_FILE: &str = "seen.json";

/// the path of the seen mark: `audit/seen.json`. It is not a segment (`segments` lists only
/// `YYYY-MM-DD.jsonl`), so neither the chain nor the trim ever sees it; maha is its only writer
pub fn seen_path(dir: &Path) -> PathBuf {
    dir.join(SEEN_FILE)
}

/// the temp file a raise is written to before the rename; not a segment either
fn seen_temp_path(dir: &Path) -> PathBuf {
    dir.join(".seen.json.tmp")
}

/// the mark's `seq`: 0 when there is no file, or one that does not read as `{"seen": N}`
pub fn read_seen(dir: &Path) -> u64 {
    fs::read(seen_path(dir))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|value| value.get("seen")?.as_u64())
        .unwrap_or(0)
}

/// raise the mark to `seq`, and answer the mark now: **the maximum wins**, so a write never
/// lowers it and two writers (the Mac and the phone) can't undo each other
///
/// - under the directory's `.lock`, as an append is, so two raises at once both land
/// - a raise that does not exceed the mark writes nothing
/// - otherwise `{"seen":N}` goes to a temp file, is synced, and renamed over `seen.json`: a reader
///   sees the old file or the new one, never half of either; the directory is not synced, so a crash
///   can bring back the previous mark, which errs low
/// - it takes any `seq`: **the caller clamps it to the chain's head**, or one wrong value (a client bug,
///   `u64::MAX`) would pin the mark for good
pub fn raise_seen(dir: &Path, seq: u64) -> io::Result<u64> {
    fs::create_dir_all(dir)?;
    let _lock = Lock::take(&lock_path(dir))?;
    let current = read_seen(dir);
    if seq <= current {
        return Ok(current);
    }
    let temp = seen_temp_path(dir);
    let mut file = File::create(&temp)?;
    file.write_all(format!("{{\"seen\":{seq}}}\n").as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temp, seen_path(dir))?;
    Ok(seq)
}

fn text_field<'a>(entry: &'a Value, key: &str) -> Option<&'a str> {
    entry.get(key).and_then(Value::as_str)
}

/// whether an entry counts towards `unseen`: what Reports counted, so the badge keeps its meaning
///
/// - every `script-run`, but the [`GIT_SCRIPTS`]'s (below)
/// - a `tool-call` whose `category` is `release` or `install`
/// - an `agent` `started` with a `by` (one agent started another)
/// - a `harness` `resume-queue`
/// - a `mail` with `first_from_other` true
/// - an `audit` `break`
/// - (since v6.9.0) an `agent` `deleted` or `archived`; a `sandbox` `denied` with `fence` true; every
///   `config` and every `access` entry. So every [`is_alert`] entry is notable
/// - (since v7.15.0) a `harness` `chore` whose `ok` is not true
/// - (since v7.17.0) an `agent` `archived` with `by` `auto` (the harness archived a finished helper) is **not** notable; a `deleted`, with any `by` (`sweep` too), still is
/// - (since v6.14.0) a `script-run` of one of [`GIT_SCRIPTS`] is **not** notable, and a `notification`
///   `alerted` with `what` [`WHAT_SCRIPT`] is
/// - a `notification` `refused`: a client's answer the harness refused
/// - (since v7.6.0) a `sandbox` `reported`, and a `sandbox` `denied` with `detail` [`DETAIL_READ_CAP`],
///   [`DETAIL_READ_CAP_AGAIN`] or [`DETAIL_SEND_CAP`]
///
/// Every other kind, and every kind this build does not know, is not notable: so no `nano` entry is,
/// whatever its event (a nanoagent's push, allowed or not, does not move the badge), and an ordinary
/// sandbox denial is not. scki ports this list
pub fn is_notable(entry: &Value) -> bool {
    let event = text_field(entry, "event");
    match text_field(entry, "kind") {
        Some("script-run") => !text_field(entry, "script").is_some_and(|name| GIT_SCRIPTS.contains(&name)),
        Some(KIND_NOTIFICATION) => event == Some(EVENT_REFUSED) || (event == Some(EVENT_ALERTED) && text_field(entry, "what") == Some(WHAT_SCRIPT)),
        Some("tool-call") => matches!(text_field(entry, "category"), Some("release" | "install")),
        Some("agent") => match event {
            Some("started") => text_field(entry, "by").is_some_and(|by| !by.is_empty()),
            Some("archived") => text_field(entry, "by") != Some("auto"),
            Some("deleted") => true,
            _ => false,
        },
        Some(KIND_HARNESS) => event == Some("resume-queue") || is_failed_chore(entry),
        Some("mail") => entry.get("first_from_other").and_then(Value::as_bool) == Some(true),
        Some("audit") => event == Some("break"),
        Some(KIND_CONFIG | KIND_ACCESS) => true,
        Some(KIND_SANDBOX) => is_fence_denial(entry) || event == Some(EVENT_REPORTED) || (event == Some(EVENT_DENIED) && matches!(text_field(entry, "detail"), Some(DETAIL_READ_CAP | DETAIL_READ_CAP_AGAIN | DETAIL_SEND_CAP))),
        _ => false,
    }
}

/// a `harness` `chore` whose `ok` is not the bool `true`: a failure, or a slip, which fails towards showing
fn is_failed_chore(entry: &Value) -> bool {
    text_field(entry, "kind") == Some(KIND_HARNESS) && text_field(entry, "event") == Some(EVENT_CHORE) && entry.get("ok").and_then(Value::as_bool) != Some(true)
}

/// a `sandbox` `denied` entry for a target under the audit fence: `fence` is written only when true, so
/// any other value, and its absence, is not
fn is_fence_denial(entry: &Value) -> bool {
    text_field(entry, "kind") == Some(KIND_SANDBOX) && text_field(entry, "event") == Some(EVENT_DENIED) && entry.get("fence").and_then(Value::as_bool) == Some(true)
}

/// whether an entry is an alert (since v6.9.0): a security event that is rare and never routine, and
/// so is surfaced (a push to the phones, a banner on the Mac) beyond being recorded. Three, and no
/// instruction or agent decides it:
///
/// - an `audit` `break`
/// - an `access` `refused` (a bad or missing bearer token)
/// - a `sandbox` `denied` with `fence` true (a denial at the audit directory)
/// - (since v7.6.0) a `sandbox` `denied` with `detail` [`DETAIL_READ_CAP`]
///
/// Every alert is also [`is_notable`]; an ordinary sandbox denial is neither. Anything else, and a kind
/// this build does not know, is not an alert
pub fn is_alert(entry: &Value) -> bool {
    let event = text_field(entry, "event");
    match text_field(entry, "kind") {
        Some("audit") => event == Some("break"),
        Some(KIND_ACCESS) => event == Some(EVENT_REFUSED),
        Some(KIND_SANDBOX) => is_fence_denial(entry) || (event == Some(EVENT_DENIED) && text_field(entry, "detail") == Some(DETAIL_READ_CAP)),
        _ => false,
    }
}

/// whether an entry is routine (since v6.9.0): what the Audit trail's default preset hides. Every entry
/// stays in the chain and one preset away; routine is a view, never a reason to leave one out
///
/// - a `tool-call` that says it is sandboxed (`sandboxed` is the bool `true`; miha writes it on every
///   call), has no `category`, and ended `ok` or `error`: the reads, edits and sandboxed shell calls an
///   agent makes all day
/// - a `harness` `started`
/// - (since v7.15.0) a `harness` `chore` whose `ok` is true (a chore with no bool `ok` is shown, and notable)
/// - an `audit` `trimmed`, `torn` or `dropped`
///
/// It fails towards showing: a `tool-call` with no `sandboxed`, a `sandboxed` that is not a bool, or an
/// outcome it does not know (a newer writer's) is not routine, so a writer's slip or a hand-written
/// entry is shown in the default view, never hidden. A folded entry (a `script-run`, an `approval`, a
/// `notification`) is not routine either: it shows under its row. No routine entry is notable, and none
/// is an alert
pub fn is_routine(entry: &Value) -> bool {
    let event = text_field(entry, "event");
    match text_field(entry, "kind") {
        Some("tool-call") => {
            entry.get("sandboxed").and_then(Value::as_bool) == Some(true)
                && text_field(entry, "category").is_none_or(str::is_empty)
                && matches!(text_field(entry, "outcome"), Some("ok" | "error"))
        }
        Some(KIND_HARNESS) => event == Some("started") || (event == Some(EVENT_CHORE) && !is_failed_chore(entry)),
        Some("audit") => matches!(event, Some("trimmed" | "torn" | EVENT_DROPPED)),
        _ => false,
    }
}

/// how many of `entries` are [`is_notable`] and have a `seq` above `seen`
pub fn unseen_in(entries: &[Value], seen: u64) -> u64 {
    entries.iter().filter(|e| e.get("seq").and_then(Value::as_u64).is_some_and(|seq| seq > seen) && is_notable(e)).count() as u64
}

/// the key of the ask an entry belongs to: `(scope, ask)`, the scope being the entry's `conversation`
/// (or [`MOVER_SCOPE`] when its `session_kind` is `mover`, or its `ask_kind` is `held`, which `ended`,
/// `dismissed` and `push-failed` carry in its place) and `ask` the gate's serial as a string. Held mail's
/// key is always `("mover", "held")`, so every held episode shares it: fold by order
///
/// Only a `notification` or an `approval` entry that has an `ask` has one; `ask` is unique within a
/// conversation and across harness runs, so the pair names one ask for good. A `shown` with no `ask`
/// (mail waiting, a "couldn't answer" note) has none
pub fn ask_key(entry: &Value) -> Option<(String, String)> {
    if !matches!(text_field(entry, "kind")?, KIND_NOTIFICATION | "approval") {
        return None;
    }
    let ask = text_field(entry, "ask").filter(|ask| !ask.is_empty())?;
    // `ended` and `dismissed` carry `ask_kind` and not `session_kind`: a held ask is always the mover's
    let scope = match (text_field(entry, "session_kind"), text_field(entry, "ask_kind")) {
        (Some("mover"), _) | (_, Some("held")) => MOVER_SCOPE,
        _ => text_field(entry, "conversation")?,
    };
    Some((scope.to_string(), ask.to_string()))
}


// ---- category ------------------------------------------------------------------------------

/// the category of a tool call, for filtering: from the tool's name (`git-commit` is `commit`,
/// `git-push` is `push`, `publish-release` is `release`, `install-release` is `install`,
/// `start-agent` is `agent-start`), and from the command of a `run-shell*` call (`git commit`,
/// `git push`, `fx-macromail send` is `mail-send`, `gh release` is `release`); none for the rest
///
/// A name may carry an MCP prefix (`mcp__mica__git-push`) and an `-unsandboxed` suffix, and a call
/// of a curated script by `run-safe-script` and its kin is the script's own.
pub fn category(tool: &str, args: &Value) -> Option<&'static str> {
    let name = tool.rsplit("__").next().unwrap_or(tool);
    let name = name.strip_suffix("-unsandboxed").unwrap_or(name);
    match name {
        "git-commit" => Some("commit"),
        "git-push" => Some("push"),
        "publish-release" => Some("release"),
        "install-release" => Some("install"),
        "start-agent" => Some("agent-start"),
        "run-shell" => shell_category(args.get("command")?.as_str()?),
        "run-safe-script" | "run-unsafe-script" | "run-reported-script" => {
            let script = args.get("name")?.as_str()?;
            category(script, args.get("arguments").unwrap_or(&Value::Null))
        }
        _ => None,
    }
}

/// the category of the first command in a shell command line that has one
fn shell_category(command: &str) -> Option<&'static str> {
    for part in command.split(['\n', ';', '&', '|', '(', ')', '`', '{', '}']) {
        let words: Vec<&str> = part.split_whitespace().collect();
        let program = words.iter().position(|w| matches!(w.rsplit('/').next(), Some("git" | "fx-macromail" | "gh")));
        let Some(at) = program else { continue };
        let name = words[at].rsplit('/').next().unwrap_or("");
        let found = match (name, subcommand(&words[at + 1..])) {
            ("git", Some("commit")) => Some("commit"),
            ("git", Some("push")) => Some("push"),
            ("fx-macromail", Some("send")) => Some("mail-send"),
            ("gh", Some("release")) => Some("release"),
            _ => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// the first word that is not an option, skipping the value of git's `-C` and `-c`
fn subcommand<'a>(words: &[&'a str]) -> Option<&'a str> {
    let mut iter = words.iter().copied();
    while let Some(word) = iter.next() {
        if matches!(word, "-C" | "-c") {
            iter.next();
            continue;
        }
        if word.starts_with('-') {
            continue;
        }
        return Some(word);
    }
    None
}

#[cfg(test)]
mod tests;

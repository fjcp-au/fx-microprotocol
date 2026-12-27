//! Segment files (docs/segment-format.md): a conversation's record, one JSONL
//! file per stretch between compactions, under `agents/<id>/segments/` (`convos/` while no `agents/` exists). The
//! reader checks the header, drops a torn last line and refuses anything else
//! it cannot trust; the writer is the agent's, the only one.

use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use microprotocol_util::clock::{self, LocalTime};
use microprotocol_util::datacheck::DataFinding;
use crate::entry::Entry;

pub const FORMAT: &str = "mica-conversation-segment";
pub const VERSION: u64 = 1;
/// (since the emergency provider) the version of a segment that carries an `emergency_compaction`
/// or an `emergency_clear` entry, which are in context: raised lazily, at the first such entry (or
/// the first `emergency` mark `on`), by the writer; other segments stay at [`VERSION`]. An older
/// reader refuses it ("update MICA") instead of leaving those entries out of the context
pub const VERSION_EMERGENCY: u64 = 2;
/// the newest segment version this build reads
pub const VERSION_MAX: u64 = VERSION_EMERGENCY;
/// the conversation's subdirectory of segments
pub const SEGMENTS_DIR: &str = "segments";
const SUFFIX: &str = ".jsonl";

/// a segment's first line
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Header {
    pub format: String,
    pub version: u64,
    /// local RFC 3339, with the offset
    pub opened: String,
    /// the segment this one follows; None for the first
    pub previous: Option<String>,
}

impl Header {
    pub fn new(opened: &LocalTime, previous: Option<String>) -> Self {
        Self { format: FORMAT.into(), version: VERSION, opened: opened.iso_seconds(), previous }
    }

    fn to_line(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

pub fn segments_dir(conversation: &Path) -> PathBuf {
    conversation.join(SEGMENTS_DIR)
}

/// `YYYY-MM-DDThhmmssZ.jsonl`, in UTC
pub fn name_at(epoch: i64) -> String {
    format!("{}{SUFFIX}", clock::utc_compact(epoch))
}

/// a segment's name: anything else in `segments/` (a temp file) is skipped
pub fn is_name(name: &str) -> bool {
    let b = name.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    name.len() == 24 && name.ends_with(SUFFIX) && digits(0..4) && b[4] == b'-' && digits(5..7) && b[7] == b'-'
        && digits(8..10) && b[10] == b'T' && digits(11..17) && b[17] == b'Z'
}

/// the conversation's segment names, oldest first
pub fn names(conversation: &Path) -> io::Result<Vec<String>> {
    let mut names: Vec<String> = std::fs::read_dir(segments_dir(conversation))?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| is_name(n))
        .collect();
    names.sort();
    Ok(names)
}

/// why a conversation cannot be opened; the conversation's files are left as they are
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// a header naming a version this build does not read
    Version { id: String, file: String, version: u64 },
    /// a first line that is not a segment header
    NoHeader { id: String, file: String },
    /// a line before the last that does not parse (`line` counts from 1, the header included)
    Damaged { id: String, file: String, line: usize, error: String },
    /// `segments/` holds no segment
    Empty { id: String },
    /// the file (or `segments/`, missing or unlistable) could not be read at all
    Unreadable { id: String, file: String, error: String },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Version { id, file, version } => write!(f,
                "[cannot open conversation {id}: {file} is {FORMAT} version {version}, and this MICA reads versions {VERSION} to {VERSION_MAX} \
                 --- update MICA to open it]"),
            Refusal::NoHeader { id, file } => write!(f,
                "[cannot open conversation {id}: {file} has no format header --- it was not written by MICA]"),
            Refusal::Damaged { id, file, line, error } => write!(f,
                "[cannot open conversation {id}: {file} line {line} is damaged ({error})]"),
            Refusal::Empty { id } => write!(f,
                "[cannot open conversation {id}: {SEGMENTS_DIR}/ holds no segment --- it was not written by MICA]"),
            Refusal::Unreadable { id, file, error } => write!(f, "[cannot open conversation {id}: cannot read {file} ({error})]"),
        }
    }
}

/// a last line a crash left half-written
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Torn {
    /// the file's length up to the end of the last good line
    pub keep: u64,
    /// the dropped bytes, for the session log
    pub dropped: String,
}

/// the current segment, as loaded
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub path: PathBuf,
    pub name: String,
    pub header: Header,
    pub entries: Vec<Entry>,
    pub torn: Option<Torn>,
}

impl Segment {
    /// the notice for a dropped torn line
    pub fn torn_notice(&self) -> Option<String> {
        self.torn.as_ref().map(|_| format!(
            "[dropped an incomplete last entry from {} --- the session before this one ended mid-write]", self.name))
    }

    /// cut a torn last line off the file, so the next append starts clean
    pub fn repair(&mut self) -> io::Result<()> {
        if let Some(torn) = self.torn.take() {
            let file = OpenOptions::new().write(true).open(&self.path)?;
            file.set_len(torn.keep)?;
            file.sync_all()?;
        }
        Ok(())
    }

    /// no entries yet: a new conversation
    pub fn is_fresh(&self) -> bool {
        self.entries.is_empty()
    }
}

fn conversation_id(conversation: &Path) -> String {
    conversation.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// load the conversation's current segment (the last by name). Only the
/// current one is checked: old segments are never read by a session
pub fn load(conversation: &Path) -> Result<Segment, Refusal> {
    let id = conversation_id(conversation);
    let unreadable = |file: String, e: io::Error| Refusal::Unreadable { id: id.clone(), file, error: e.to_string() };
    let name = names(conversation).map_err(|e| unreadable(SEGMENTS_DIR.into(), e))?.pop()
        .ok_or_else(|| Refusal::Empty { id: id.clone() })?;
    let file = format!("{SEGMENTS_DIR}/{name}");
    let path = segments_dir(conversation).join(&name);
    let bytes = std::fs::read(&path).map_err(|e| unreadable(file.clone(), e))?;
    let (header, entries, torn) = parse(&bytes, &id, &file)?;
    Ok(Segment { path, name, header, entries, torn })
}

/// the finding [`load`] would refuse the conversation with, for a program's
/// `--check-data`: none when the current segment loads (a torn last line is
/// not a finding: loading repairs it), else one finding naming that segment
/// (or `segments/`) and why. Read-only, and the same test as the load.
pub fn check_conversation(conversation: &Path) -> Vec<DataFinding> {
    let (file, reason) = match load(conversation) {
        Ok(_) => return Vec::new(),
        Err(Refusal::Version { file, version, .. }) => {
            (file, format!("is {FORMAT} version {version}, and this program reads versions {VERSION} to {VERSION_MAX} only"))
        }
        Err(Refusal::NoHeader { file, .. }) => (file, format!("has no {FORMAT} header (version {VERSION})")),
        Err(Refusal::Damaged { file, line, error, .. }) => (file, format!("line {line} is damaged ({error})")),
        Err(Refusal::Empty { .. }) => (SEGMENTS_DIR.to_string(), "holds no segment".to_string()),
        Err(Refusal::Unreadable { file, error, .. }) => (file, format!("cannot be read ({error})")),
    };
    vec![DataFinding::new(conversation.join(file), reason)]
}

fn parse(bytes: &[u8], id: &str, file: &str) -> Result<(Header, Vec<Entry>, Option<Torn>), Refusal> {
    let no_header = || Refusal::NoHeader { id: id.into(), file: file.into() };
    // (start, line without its `\n`, whether it had one)
    let mut lines = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        let end = bytes[start..].iter().position(|&b| b == b'\n').map(|i| start + i);
        let stop = end.unwrap_or(bytes.len());
        lines.push((start, &bytes[start..stop], end.is_some()));
        start = stop + 1;
    }
    let Some(&(_, first, true)) = lines.first() else { return Err(no_header()) };
    let header: Value = serde_json::from_slice(first).map_err(|_| no_header())?;
    if header.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(no_header());
    }
    let version = header.get("version").and_then(Value::as_u64).ok_or_else(no_header)?;
    if !(VERSION..=VERSION_MAX).contains(&version) {
        return Err(Refusal::Version { id: id.into(), file: file.into(), version });
    }
    let header: Header = serde_json::from_value(header).map_err(|_| no_header())?;
    let mut entries = Vec::new();
    let mut torn = None;
    let last = lines.len() - 1;
    for (i, &(at, line, ended)) in lines.iter().enumerate().skip(1) {
        let parsed = std::str::from_utf8(line).map_err(|e| e.to_string())
            .and_then(|text| Entry::parse(text).map_err(|e| e.to_string()));
        match parsed {
            Ok(entry) if ended => entries.push(entry),
            Ok(_) => torn = Some(Torn { keep: at as u64, dropped: String::from_utf8_lossy(line).into_owned() }),
            Err(_) if i == last => torn = Some(Torn { keep: at as u64, dropped: String::from_utf8_lossy(line).into_owned() }),
            Err(error) => return Err(Refusal::Damaged { id: id.into(), file: file.into(), line: i + 1, error }),
        }
    }
    Ok((header, entries, torn))
}

/// the agent's handle on the current segment: appends whole lines, assigns `seq`
#[derive(Debug)]
pub struct Writer {
    dir: PathBuf,
    name: String,
    file: File,
    next_seq: u64,
}

/// a free segment name at `epoch` or the first second after it
fn free_name(dir: &Path, epoch: i64) -> String {
    (epoch..).map(name_at).find(|n| !dir.join(n).exists()).expect("a free second")
}

/// write `lines` to `dir/name` whole: a temp file, fsynced, then renamed into place
fn write_whole(dir: &Path, name: &str, lines: &[String]) -> io::Result<()> {
    let temp = dir.join(format!(".{name}.tmp"));
    let mut text = lines.join("\n");
    text.push('\n');
    let mut file = File::create(&temp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&temp, dir.join(name))?;
    File::open(dir)?.sync_all()
}

fn append_handle(path: &Path) -> io::Result<File> {
    OpenOptions::new().append(true).open(path)
}

impl Writer {
    /// a new conversation's record: `segments/` and its first segment, the header only
    pub fn create(conversation: &Path, now: &LocalTime) -> io::Result<Self> {
        let dir = segments_dir(conversation);
        std::fs::create_dir_all(&dir)?;
        let name = free_name(&dir, now.epoch);
        write_whole(&dir, &name, &[Header::new(now, None).to_line()])?;
        Ok(Self { file: append_handle(&dir.join(&name))?, dir, name, next_seq: 1 })
    }

    /// carry on in a loaded segment (repaired first, if it was torn)
    pub fn resume(segment: &Segment) -> io::Result<Self> {
        let dir = segment.path.parent().map(Path::to_path_buf).unwrap_or_default();
        let next_seq = segment.entries.iter().filter_map(Entry::seq).max().unwrap_or(0) + 1;
        Ok(Self { file: append_handle(&segment.path)?, dir, name: segment.name.clone(), next_seq })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join(&self.name)
    }

    /// the `seq` the next entry gets
    pub fn next_seq(&self) -> u64 {
        self.next_seq
    }

    /// append one entry, `seq` assigned, in one write of the whole line;
    /// returns the entry as written
    pub fn append(&mut self, entry: &Entry) -> io::Result<Entry> {
        let entry = entry.with_seq(self.next_seq);
        let mut line = entry.to_line();
        line.push('\n');
        self.file.write_all(line.as_bytes())?;
        self.next_seq += 1;
        Ok(entry)
    }

    /// fsync: at the end of a turn, after a `$`/`$$` run, when a segment closes
    pub fn sync(&self) -> io::Result<()> {
        self.file.sync_all()
    }

    /// close this segment and open the next: its header, the `compaction`
    /// entry, then the kept copies (`Entry::as_kept`), written whole before
    /// it becomes current. Returns the entries as written
    pub fn open_next(&mut self, now: &LocalTime, compaction: &Entry, copies: &[Entry]) -> io::Result<Vec<Entry>> {
        self.sync()?;
        let name = free_name(&self.dir, now.epoch.max(self.name_epoch() + 1));
        let written: Vec<Entry> = std::iter::once(compaction).chain(copies).enumerate()
            .map(|(i, e)| e.with_seq(i as u64 + 1)).collect();
        let mut lines = vec![Header::new(now, Some(self.name.clone())).to_line()];
        lines.extend(written.iter().map(Entry::to_line));
        write_whole(&self.dir, &name, &lines)?;
        self.file = append_handle(&self.dir.join(&name))?;
        self.name = name;
        self.next_seq = written.len() as u64 + 1;
        Ok(written)
    }

    /// the epoch of this segment's name, so the next one always sorts after it
    fn name_epoch(&self) -> i64 {
        let n = &self.name;
        let num = |r: std::ops::Range<usize>| n.get(r).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
        clock::days_from_civil(num(0..4), num(5..7) as u32, num(8..10) as u32) * 86_400
            + num(11..13) * 3600 + num(13..15) * 60 + num(15..17)
    }
}

#[cfg(test)]
mod tests;

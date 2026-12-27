//! The Red Alert command's one home: the record and the words of the command (093432)
//!
//! - **The rules and the fixture** are in `docs/red-alert.md`
//! - **The record:** `<home>/.local/state/fx-agents/red-alert.toml`, with `topic`, `started`, `by` and `builds`
//! - **The path:** `<home>` is the password database's, never `HOME` or `XDG_STATE_HOME`: an agent sets its own
//!   shell's environment, and a path from it could name a forged file
//! - **On:** the file parses with a non-empty `topic`; anything else is off
//! - **Writes:** whole file, atomic (temp file, rename), under an exclusive `flock` on `red-alert.lock` beside the
//!   record, from the read to the rename; readers take no lock
//! - **The parser:** [`parse_line`] turns the human's line into a [`Line`]

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use rustix::fs::{flock, FlockOperation};

/// the record's name under `<home>/.local/state/fx-agents/`
pub const FILE_NAME: &str = "red-alert.toml";

/// the writers' lock file, beside the record
pub const LOCK_NAME: &str = "red-alert.lock";

/// the command's names, each with its shortest unique prefix on main: `red-alert` (`red`),
/// `stop-everything` (`sto`) and `big-red-button` (`bi`); miha's guard test checks it against its `COMMANDS`
pub const NAMES: [(&str, &str); 3] = [("red-alert", "red"), ("stop-everything", "sto"), ("big-red-button", "bi")];

/// a Red Alert that is on
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub topic: String,
    pub started: String,
    pub by: String,
    /// the build limit the human set during the alert, written only by `build-queue`
    pub builds: Option<u32>,
}

/// the record's one fixed path, from the password database's home; None when it has none, so a reader reads
/// off and a writer fails clearly, never at `/.local/...`
pub fn record_path() -> Option<PathBuf> {
    Some(microprotocol_util::locations::passwd_home()?.join(".local/state/fx-agents").join(FILE_NAME))
}

/// the alert in the record at `path`, or None when it is missing, unreadable, garbled or has no topic
pub fn read_at(path: &Path) -> Option<Alert> {
    let table: toml::Table = fs::read_to_string(path).ok()?.parse().ok()?;
    let text = |key: &str| table.get(key).and_then(toml::Value::as_str).unwrap_or("").to_string();
    let topic = text("topic");
    let builds = table.get("builds").and_then(toml::Value::as_integer).and_then(|n| u32::try_from(n).ok());
    (!topic.trim().is_empty()).then(|| Alert { topic, started: text("started"), by: text("by"), builds })
}

/// the record's own keys set in `table`, every other key left as it is
fn set_fields(table: &mut toml::Table, alert: &Alert) {
    table.insert("topic".into(), alert.topic.clone().into());
    table.insert("started".into(), alert.started.clone().into());
    table.insert("by".into(), alert.by.clone().into());
    match alert.builds {
        Some(builds) => table.insert("builds".into(), i64::from(builds).into()),
        None => table.remove("builds"),
    };
}

/// the record as TOML text
pub fn to_toml(alert: &Alert) -> String {
    let mut table = toml::Table::new();
    set_fields(&mut table, alert);
    table.to_string()
}

/// write `alert`, keeping every other key the file has now (a newer writer's, say): wire-policy, never drop a field
fn write_at(path: &Path, alert: &Alert) -> io::Result<()> {
    let mut table: toml::Table = fs::read_to_string(path).ok().and_then(|text| text.parse().ok()).unwrap_or_default();
    set_fields(&mut table, alert);
    let temp = path.with_extension("toml.tmp");
    fs::write(&temp, table.to_string())?;
    fs::rename(&temp, path)
}

/// the locked read-modify-write every writer uses: `change` gets the alert as it is now (re-read under the lock)
/// and returns what the record becomes, `None` for off; returns that. Nothing is written when it leaves the
/// record as it was, so a writer keeps every field it does not own by returning the old alert with its own changed
pub fn update_at(path: &Path, change: impl FnOnce(Option<Alert>) -> Option<Alert>) -> io::Result<Option<Alert>> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let lock: File = OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(LOCK_NAME))?;
    flock(&lock, FlockOperation::LockExclusive).map_err(io::Error::from)?;
    let before = read_at(path);
    let after = change(before.clone());
    if after != before {
        match &after {
            Some(alert) => write_at(path, alert)?,
            None => match fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            },
        }
    }
    Ok(after)
    // the lock goes with `lock`
}

/// declare an alert on `topic`; while one is on, the topic is replaced and `started`, `by` and `builds` are kept
pub fn declare_at(path: &Path, topic: &str, by: &str, started: &str) -> io::Result<Alert> {
    let topic = topic.trim().to_string();
    let after = update_at(path, |old| match old {
        Some(a) if !a.started.is_empty() => Some(Alert { topic, ..a }),
        _ => Some(Alert { topic, started: started.to_string(), by: by.to_string(), builds: None }),
    })?;
    Ok(after.expect("declare leaves an alert"))
}

/// end the alert; the alert that was on, if any
pub fn off_at(path: &Path) -> io::Result<Option<Alert>> {
    let mut was = None;
    update_at(path, |old| {
        was = old;
        None
    })?;
    Ok(was)
}

/// `build-queue`'s write: set `builds` while an alert is on; None, and nothing written, when none is
pub fn set_builds_at(path: &Path, builds: u32) -> io::Result<Option<Alert>> {
    update_at(path, |old| old.map(|a| Alert { builds: Some(builds), ..a }))
}

/// the marks that may close a word of the command's name
const PUNCT: [char; 4] = [':', ',', '.', '!'];

/// what a line of the human's says
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// declare (or, while on, retitle) with this topic
    Declare { topic: String },
    Status,
    Off,
}

/// the words of a name: its separate words, and the one word they join to
fn spellings(name: &str) -> (Vec<&str>, String) {
    let words: Vec<&str> = name.split('-').collect();
    let joined = words.concat();
    (words, joined)
}

/// The human's line as the command, or None when it is an ordinary line (docs/red-alert.md, "The words")
///
/// - **With a slash:** the first word is a prefix of a name, at least its shortest unique prefix; `red alert`,
///   `stop everything` and `big red button` as separate words read as the name too; after the name, `status` and
///   `off` are those commands and anything else (or nothing) declares
/// - **Without a slash:** the whole message spells one name, or two names in either order
///
/// The caller passes only lines with no `origin`, the human's own
pub fn parse_line(text: &str) -> Option<Line> {
    let text = text.trim();
    match text.strip_prefix('/') {
        Some(rest) => parse_slash(rest.trim()),
        None => parse_plain(text),
    }
}

fn parse_slash(rest: &str) -> Option<Line> {
    let mut words = rest.split_whitespace();
    // a `:` `,` `.` or `!` closing a word is not part of it: `/red alert: the queue is stuck`
    let first = words.next()?.to_lowercase().trim_end_matches(PUNCT).to_string();
    let after_first = rest[rest.find(char::is_whitespace).unwrap_or(rest.len())..].trim_start();
    for (name, shortest) in NAMES {
        let (parts, joined) = spellings(name);
        // the separate-words form: `red alert`, as `parts` in order
        if parts.len() > 1 && first == parts[0] {
            let mut tail = after_first;
            let mut all = true;
            for part in &parts[1..] {
                let word = tail.split_whitespace().next().unwrap_or("");
                if word.to_lowercase().trim_end_matches(PUNCT) == *part {
                    tail = tail[word.len()..].trim_start();
                } else {
                    all = false;
                    break;
                }
            }
            if all {
                return Some(command_after(tail, rest));
            }
        }
        // the one-word form, hyphenated or joined, from its shortest prefix up
        let hit = |spelling: &str| first.len() >= shortest.len() && spelling.starts_with(&first);
        if hit(name) || hit(&joined) {
            return Some(command_after(after_first, rest));
        }
    }
    None
}

/// `status`, `off` or a topic, from what follows the name; a bare name declares the line as typed
fn command_after(tail: &str, line: &str) -> Line {
    let tail = tail.trim();
    match tail.to_lowercase().as_str() {
        "" => Line::Declare { topic: line.to_string() },
        "status" => Line::Status,
        "off" => Line::Off,
        _ => Line::Declare { topic: tail.to_string() },
    }
}

fn parse_plain(text: &str) -> Option<Line> {
    let kept = text.trim_end_matches(['.', '!']).trim();
    let lower = kept.to_lowercase();
    if lower.is_empty() || !lower.chars().all(|c| c.is_ascii_alphabetic() || matches!(c, ' ' | '-' | ',' | '.')) {
        return None;
    }
    let words: Vec<&str> = lower.split([' ', '-', ',', '.']).filter(|w| !w.is_empty()).collect();
    let mut seen: Vec<usize> = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let (index, used) = name_at(&words[at..])?;
        if seen.contains(&index) {
            return None;
        }
        seen.push(index);
        at += used;
    }
    (!seen.is_empty() && seen.len() <= 2).then(|| Line::Declare { topic: kept.to_string() })
}

/// the name the words start with: its index in `NAMES` and the words it takes
fn name_at(words: &[&str]) -> Option<(usize, usize)> {
    NAMES.iter().enumerate().find_map(|(index, (name, _))| {
        let (parts, joined) = spellings(name);
        if words.len() >= parts.len() && words[..parts.len()] == parts[..] {
            Some((index, parts.len()))
        } else if words.first() == Some(&joined.as_str()) {
            Some((index, 1))
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests;

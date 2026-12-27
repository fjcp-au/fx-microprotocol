//! The `editor` session kind's frames (docs/editor-protocol.md): an editor
//! is a text editor on one file, for the human. A sandboxed process
//! (`fx-microtoolbox --open-file-editor`) holds the text, applies the
//! writer's edits, saves, and watches the file; the macro harness relays the
//! frames both ways and decides which watcher is the writer; a front end
//! draws the text and sends the writer's edits.
//!
//! The same frames are JSON lines on the process's standard output
//! (`Event`) and standard input (`Input`), and ride in the harness
//! protocol's `event` and `input` payloads. Two frames are the harness's own
//! and never reach the process: `editor-role` (down, to each watcher) and
//! `editor-take-over` (up). Nothing here closes an editor: only a front
//! end's `stop` of the session does.
//!
//! Offsets are UTF-16 code units, as Swift's text views count them; the text
//! on the wire is the editor's, with `\n` line ends whatever the file has.

use serde::{Deserialize, Serialize};

pub use crate::viewer::Detail;

/// the harness protocol's session kind
pub const KIND: &str = "editor";

/// how many bytes of UTF-8 one `editor-content`, `editor-merge` or
/// `editor-resolve` frame carries at most: 1 MiB, as a viewer's chunks
pub const CHUNK_BYTES: usize = 1024 * 1024;

/// the size cap: a larger file isn't opened (`too-large`)
pub const SIZE_CAP_BYTES: u64 = 5 * 1024 * 1024;

/// autosave's delay after the last edit (fixed: not a setting)
pub const AUTOSAVE_DELAY_MS: u64 = 1000;

/// the `start` request's `payload` for an editor session
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Start {
    /// the file, relative to the start's `location`, `/`-separated
    pub path: String,
}

/// one edit: the text in `from..to` (UTF-16 offsets into the text as the
/// step's earlier changes left it) replaced with `text`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub from: u64,
    pub to: u64,
    /// the new text, `\n` line ends; empty for a deletion
    #[serde(default)]
    pub text: String,
}

/// a span of one of the merge's two texts, UTF-16 offsets
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub from: u64,
    pub to: u64,
}

/// one difference between the editor's text and the disk's: whole lines
/// (each span starts at a line's start, and ends after a `\n` or at the
/// text's end); an empty span is where the other side's lines would go
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Difference {
    pub yours: Span,
    pub disk: Span,
}

/// one frame down: process (or, for `editor-role`, harness) to front ends
/// (`type`-tagged)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Event {
    /// what the editor can do now. Sent first, on every change of state,
    /// and in answer to an `editor-refresh`; the content follows whenever
    /// the process holds a text (`rev` above 0)
    #[serde(rename = "editor-state")]
    State {
        state: State,
        /// why, for every state but `ok` (omitted when empty)
        #[serde(default, skip_serializing_if = "Detail::is_empty")]
        detail: Detail,
        /// the text's revision: 0 while there is none
        rev: u64,
        /// the revision the file on disk holds; below `rev` while edits
        /// wait to be saved
        saved_rev: u64,
        /// the `editor-refresh`'s that this answers (omitted when empty)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// one chunk of the whole text: on opening, after a merge, and in answer
    /// to an `editor-refresh`. Every chunk of one `rev` carries the same
    /// fields but `chunk` and `data`
    #[serde(rename = "editor-content")]
    Content {
        rev: u64,
        /// the file, relative to the microspace root
        path: String,
        /// its media type, for the front end's highlighting (`text/markdown`)
        media_type: String,
        /// the whole text's length, in UTF-16 code units
        length: u64,
        /// the file on disk as the process last read or wrote it: its size
        /// in bytes, its SHA-256 (lower-case hex) and when it was modified
        /// (RFC 3339, with its offset)
        size: u64,
        sha256: String,
        modified: String,
        /// this chunk's index, from 0, sent in order
        chunk: u64,
        /// how many chunks this `rev` has (1 or more)
        chunks: u64,
        /// the chunk's text, never splitting a character
        data: String,
        /// the `editor-refresh`'s that this answers (omitted when empty)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// one step of edits, from `base_rev` to `rev` (always `base_rev` + 1),
    /// for every watcher: the writer's own come back as its confirmation
    #[serde(rename = "editor-changes")]
    Changes {
        rev: u64,
        base_rev: u64,
        /// applied in order, each against the text the one before left
        changes: Vec<Change>,
        origin: Origin,
    },
    /// the file on disk now holds `rev`'s text: after a save (or an
    /// `editor-save` with nothing to write: nothing waiting, or read only),
    /// after a change from elsewhere was taken in as edits, and alone after
    /// one that only altered the line ends or the byte-order mark
    #[serde(rename = "editor-saved")]
    Saved {
        rev: u64,
        sha256: String,
        modified: String,
        /// the `editor-save`'s that this answers (omitted when empty)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// one chunk of the disk's text while a merge waits, with the
    /// differences. Every chunk of one merge carries the same fields but
    /// `chunk` and `data`
    #[serde(rename = "editor-merge")]
    Merge {
        /// the editor's text the differences were worked out against
        yours_rev: u64,
        /// the disk's text: its file's SHA-256 (as `editor-resolve` names
        /// it), when it was modified, and its length in UTF-16 code units
        sha256: String,
        modified: String,
        length: u64,
        /// in order, never overlapping; at least one
        differences: Vec<Difference>,
        chunk: u64,
        chunks: u64,
        data: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// an `editor-edit` that was not applied; the writer drops what it
    /// hasn't had confirmed and asks for the text again (`editor-refresh`)
    #[serde(rename = "editor-edit-refused")]
    EditRefused {
        reason: Refusal,
        /// the edit's
        base_rev: u64,
        /// the text's revision now
        rev: u64,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// the harness's own, to one watcher: whether it is the writer. Sent on
    /// attaching and whenever its role changes; the process never sends it
    #[serde(rename = "editor-role")]
    Role { role: Role },
    /// the selection, set: by the writer, or by the file's conversation
    /// ("show me"), for every watcher; and, while one is set, last in the
    /// answer to an `editor-refresh` (tagged). `from` = `to` is the cursor.
    /// Edits move it, and every watcher maps it through them itself: it is
    /// sent only when set (docs/file-sessions.md)
    #[serde(rename = "editor-selection")]
    Selection {
        /// the text's revision the offsets are in
        rev: u64,
        selection: Span,
        origin: Origin,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// the file moved, and the process with it (`editor-retarget`): to
    /// every watcher, which shows the new `path` and keeps everything else
    /// (its text, revision, selection, undo). Any edits waiting to be saved
    /// are saved to the new path next (`editor-saved`); a new state follows
    /// if the rules there differ (docs/file-sessions.md)
    #[serde(rename = "editor-retargeted")]
    Retargeted {
        /// the file's old and new paths, relative to the microspace root
        from: String,
        path: String,
        /// the text's revision, unchanged by the move
        rev: u64,
        /// the `editor-retarget`'s (omitted when empty)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// the end of the answer to an `editor-refresh`: sent last, after the
    /// state, the content, a waiting merge and a set selection, to the
    /// watcher that asked (its `tag`), so it knows the answer is whole.
    /// `rev` is the text's, as the answer gave it (since v1.95.0)
    #[serde(rename = "editor-refreshed")]
    Refreshed {
        rev: u64,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// the harness's own, to the file's conversation: its `view-input`
    /// was refused before it reached the process (a frame the view doesn't
    /// take, no view running), so its tool stops waiting. `text` says why;
    /// `tag` is the refused frame's (omitted when empty)
    #[serde(rename = "diagnostic")]
    Diagnostic {
        text: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// a type this build does not know (a newer sender): skipped
    #[serde(other, skip_serializing)]
    Unknown,
}

/// what the editor can do now
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    /// editing, saving and watching as usual
    Ok,
    /// no such file: removed, or never there. With a text held, an
    /// `editor-save` writes it back; `ok` follows if the file returns
    Missing,
    /// the `[toolbox]` rules refuse to let it be read
    Refused,
    /// shown, but the rules don't let the microspace's AI write it
    ReadOnly,
    /// not UTF-8 text (binary, or another encoding)
    NotText,
    /// larger than the cap
    TooLarge,
    /// it changed on disk while edits waited: a merge waits, autosave paused
    Merging,
    /// the last save failed; the edits are kept, and the next edit or
    /// `editor-save` tries again
    SaveFailed,
    /// anything else (last: an unknown state from a newer sender reads as
    /// this)
    #[serde(other)]
    Error,
}

impl State {
    /// whether an `editor-edit` may be applied in this state
    pub fn editable(self) -> bool {
        matches!(self, State::Ok | State::Missing | State::SaveFailed)
    }
}

/// where a step of edits came from
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    /// the writer's `editor-edit`
    Writer,
    /// the file's conversation (MICA in file mode), through the harness:
    /// one undo group in the writer's front end (docs/file-sessions.md)
    Conversation,
    /// a change on disk from elsewhere, taken in as edits (last: an unknown
    /// origin reads as not the writer's)
    #[serde(other)]
    Disk,
}

/// why an `editor-edit` was not applied
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Refusal {
    /// `base_rev` is not the text's revision: a change from elsewhere came
    /// first
    Stale,
    /// a change's offsets fall outside the text or inside a character
    Invalid,
    /// the state allows no edits (`read-only`, `merging`, no text)
    NotEditable,
    /// anything else (last: an unknown reason reads as this)
    #[serde(other)]
    Error,
}

/// a watcher's role in an editor session
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    /// its edits, saves and merges are passed on
    Writer,
    /// it watches, read only, and may take over (last: an unknown role
    /// reads as this)
    #[serde(other)]
    Reader,
}

/// one frame up: front end to harness (to process) (`type`-tagged)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Input {
    /// the writer's edits, against `base_rev`
    #[serde(rename = "editor-edit")]
    Edit {
        base_rev: u64,
        /// applied in order, each against the text the one before left
        changes: Vec<Change>,
        /// whose edit: omitted for the writer's; `conversation` for the
        /// file's conversation, set by the harness alone (it drops the field
        /// from a front end's), and applied whoever is the writer
        #[serde(default, skip_serializing_if = "Option::is_none")]
        origin: Option<Origin>,
        /// echoed on a refusal (omitted when empty)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// set the selection (`from` = `to`: the cursor), in `rev`'s offsets:
    /// the writer's, as it moves, or the conversation's (`origin`, set by
    /// the harness alone, as on `editor-edit`). The process keeps it, maps
    /// it through later edits, and sends it to every watcher as
    /// `editor-selection`; one for an older `rev` is mapped first, and one
    /// that falls outside the text is dropped
    #[serde(rename = "editor-selection")]
    Selection {
        rev: u64,
        selection: Span,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        origin: Option<Origin>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// save now (⌘S, a hand-over, a close); answered by `editor-saved`, or
    /// by `editor-state` `save-failed`, or (while a merge waits, saving
    /// nothing) `merging`. Only this recreates a removed file (autosave never
    /// does), and not with `if_present`
    #[serde(rename = "editor-save")]
    Save {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
        /// (since v4.5.0) save only if the file is still on disk at the
        /// moment of writing; gone, the text is kept, nothing is written and
        /// the answer is `editor-state` `missing`. The harness's own saves
        /// (a front end's stop, a take-over, the writer leaving) set it, so a
        /// file moved to the Bin isn't put back; omitted when false, as
        /// before, so Save Again still writes the file back
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        if_present: bool,
    },
    /// the merged text, in chunks, ending a merge: it becomes the next
    /// revision and is saved
    #[serde(rename = "editor-resolve")]
    Resolve {
        /// the `editor-merge`'s `sha256`: a resolve of an older merge is
        /// dropped
        sha256: String,
        /// this chunk's index, from 0 (omitted when 0)
        #[serde(default, skip_serializing_if = "is_zero")]
        chunk: u64,
        /// how many chunks (omitted when 1)
        #[serde(default = "one", skip_serializing_if = "is_one")]
        chunks: u64,
        data: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// send the state, the content (and a waiting merge, a set selection)
    /// again, then `editor-refreshed`, the answer's end
    #[serde(rename = "editor-refresh")]
    Refresh {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// the harness's own: make this watcher the writer. The harness saves
    /// the old writer's edits first, and never passes it to the process
    #[serde(rename = "editor-take-over")]
    TakeOver {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// the harness's own, to the process: the file moved to `path`
    /// (relative to the microspace root). The process keeps its text,
    /// revision and selection, watches `path` from now on, saves any edits
    /// waiting there, and answers `editor-retargeted` to every watcher. A
    /// front end never sends it (the harness refuses it: `harness_only`)
    #[serde(rename = "editor-retarget")]
    Retarget {
        path: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
}

impl Input {
    /// whether only the writer's frame of this type is passed on (the
    /// harness drops a reader's)
    pub fn writer_only(&self) -> bool {
        match self {
            Input::Edit { origin, .. } | Input::Selection { origin, .. } => *origin != Some(Origin::Conversation),
            Input::Save { .. } | Input::Resolve { .. } => true,
            Input::Refresh { .. } | Input::TakeOver { .. } | Input::Retarget { .. } => false,
        }
    }

    /// whether only the harness sends this frame: refused from a front end
    pub fn harness_only(&self) -> bool {
        matches!(self, Input::Retarget { .. })
    }

    /// the harness's own `origin`, for the file's conversation's frames
    /// (and stripped from a front end's): an `editor-edit` or
    /// `editor-selection` with `origin` set to `conversation`, and any other
    /// frame as it is
    pub fn from_conversation(self) -> Self {
        self.with_origin(Some(Origin::Conversation))
    }

    /// a front end's frame with any `origin` it claimed dropped: only the
    /// harness sets one
    pub fn from_front_end(self) -> Self {
        self.with_origin(None)
    }

    fn with_origin(self, to: Option<Origin>) -> Self {
        match self {
            Input::Edit { base_rev, changes, tag, .. } => Input::Edit { base_rev, changes, origin: to, tag },
            Input::Selection { rev, selection, tag, .. } => Input::Selection { rev, selection, origin: to, tag },
            other => other,
        }
    }
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

fn one() -> u64 {
    1
}

fn is_one(n: &u64) -> bool {
    *n == 1
}

// ---------------------------------------------------------------------------
// offsets and chunks

/// a text's length in UTF-16 code units
pub fn utf16_len(text: &str) -> u64 {
    text.chars().map(|c| c.len_utf16() as u64).sum()
}

/// the byte index of a UTF-16 offset: None past the end, or inside a
/// character (between a surrogate pair's halves)
pub fn byte_index(text: &str, offset: u64) -> Option<usize> {
    let mut units = 0;
    for (index, c) in text.char_indices() {
        if units == offset {
            return Some(index);
        }
        if units > offset {
            return None;
        }
        units += c.len_utf16() as u64;
    }
    (units == offset).then_some(text.len())
}

/// a UTF-16 offset as a 1-based line and column, the column counting
/// characters (Unicode scalar values) from the line's start: as an editor
/// context's positions (docs/editor-context.md) and an agent's line numbers
/// read. None past the end or inside a character
pub fn position_at(text: &str, offset: u64) -> Option<(u32, u32)> {
    let index = byte_index(text, offset)?;
    let before = &text[..index];
    let line_start = before.rfind('\n').map_or(0, |n| n + 1);
    let line = before.matches('\n').count() + 1;
    let column = before[line_start..].chars().count() + 1;
    Some((line as u32, column as u32))
}

/// the UTF-16 offset of a 1-based line and column (as `position_at`
/// counts them). A column past the line's end is its end; None for a line
/// past the last, or a 0
pub fn offset_at(text: &str, line: u32, column: u32) -> Option<u64> {
    if line == 0 || column == 0 {
        return None;
    }
    let mut start = 0;
    for _ in 1..line {
        start += text[start..].find('\n')? + 1;
    }
    let rest = &text[start..];
    let line_text = &rest[..rest.find('\n').unwrap_or(rest.len())];
    let within: String = line_text.chars().take(column as usize - 1).collect();
    Some(utf16_len(&text[..start]) + utf16_len(&within))
}

/// where a span lands after a step of changes, each change moving an
/// offset after it by its difference in length; an offset inside a
/// replaced range goes to the replacement's end. How the process and every
/// watcher keep a selection through edits
pub fn map_span(span: Span, changes: &[Change]) -> Span {
    let map = |offset: u64| {
        changes.iter().fold(offset, |at, c| {
            let new_end = c.from + utf16_len(&c.text);
            if at <= c.from {
                at
            } else if at >= c.to {
                at - (c.to - c.from) + (new_end - c.from)
            } else {
                new_end
            }
        })
    };
    Span { from: map(span.from), to: map(span.to) }
}

/// a step of changes applied to `text`, in order: the reference for what
/// `editor-changes` means. An error names the change that doesn't fit
pub fn apply_changes(text: &str, changes: &[Change]) -> Result<String, String> {
    let mut out = text.to_string();
    for (n, change) in changes.iter().enumerate() {
        let span = byte_index(&out, change.from).zip(byte_index(&out, change.to)).filter(|(from, to)| from <= to);
        let Some((from, to)) = span else {
            return Err(format!("change #{} ({}..{}) does not fit a text of {} UTF-16 units", n + 1, change.from, change.to,
                               utf16_len(&out)));
        };
        out.replace_range(from..to, &change.text);
    }
    Ok(out)
}

/// a text split for `editor-content`, `editor-merge` or `editor-resolve`:
/// up to `CHUNK_BYTES` each, never splitting a character; an empty text is
/// one empty chunk
pub fn chunks(text: &str) -> Vec<&str> {
    chunks_of(text, CHUNK_BYTES)
}

fn chunks_of(text: &str, max: usize) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while rest.len() > max {
        let mut cut = max;
        while !rest.is_char_boundary(cut) {
            cut -= 1;
        }
        if cut == 0 {
            // a character wider than `max`: it goes whole
            cut = rest.chars().next().map_or(rest.len(), char::len_utf8);
        }
        let (head, tail) = rest.split_at(cut);
        out.push(head);
        rest = tail;
    }
    out.push(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(from: u64, to: u64, text: &str) -> Change {
        Change { from, to, text: text.into() }
    }

    #[test]
    fn offsets_count_utf16_units() {
        let text = "aé👋b";
        assert_eq!(utf16_len(text), 5);
        assert_eq!([0, 1, 2, 4, 5].map(|o| byte_index(text, o)), [Some(0), Some(1), Some(3), Some(7), Some(8)]);
        // inside the emoji's surrogate pair, and past the end
        assert_eq!((byte_index(text, 3), byte_index(text, 6)), (None, None));
        assert_eq!((byte_index("", 0), byte_index("", 1)), (Some(0), None));
    }

    #[test]
    fn a_step_applies_in_order_and_refuses_what_doesnt_fit() {
        let step = [change(0, 0, "# "), change(7, 8, ""), change(2, 2, "👋 ")];
        assert_eq!(apply_changes("Hello, world", &step).unwrap(), "# 👋 Hello world");
        assert_eq!(apply_changes("", &[]).unwrap(), "");
        let e = apply_changes("ab", &[change(0, 1, "x"), change(1, 3, "")]).unwrap_err();
        assert_eq!(e, "change #2 (1..3) does not fit a text of 2 UTF-16 units");
        assert!(apply_changes("👋", &[change(1, 2, "")]).is_err(), "inside a character");
        assert!(apply_changes("ab", &[change(2, 1, "")]).is_err(), "backwards");
    }

    #[test]
    fn chunks_never_split_a_character() {
        assert_eq!(chunks(""), [""]);
        assert_eq!(chunks("abc"), ["abc"]);
        assert_eq!(chunks_of("abcdef", 3), ["abc", "def"]);
        assert_eq!(chunks_of("ab👋cd", 3), ["ab", "👋", "cd"]);
        let big = "é".repeat(CHUNK_BYTES);
        let parts = chunks(&big);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts.concat(), big);
    }

    #[test]
    fn the_short_forms_stay_short() {
        for line in [
            r#"{"type":"editor-state","state":"ok","rev":1,"saved_rev":1}"#,
            r#"{"type":"editor-saved","rev":2,"sha256":"ab","modified":"m"}"#,
            r#"{"type":"editor-role","role":"writer"}"#,
        ] {
            let event: Event = serde_json::from_str(line).unwrap();
            assert_eq!(serde_json::to_string(&event).unwrap(), line);
        }
        for line in [
            r#"{"type":"editor-save"}"#,
            r#"{"type":"editor-save","if_present":true}"#,
            r#"{"type":"editor-refresh"}"#,
            r#"{"type":"editor-take-over"}"#,
            r#"{"type":"editor-resolve","sha256":"ab","data":"x"}"#,
        ] {
            let input: Input = serde_json::from_str(line).unwrap();
            assert_eq!(serde_json::to_string(&input).unwrap(), line);
        }
        // a deletion may leave out its text
        let edit: Input = serde_json::from_str(r#"{"type":"editor-edit","base_rev":1,"changes":[{"from":0,"to":1}]}"#).unwrap();
        assert_eq!(edit, Input::Edit { base_rev: 1, changes: vec![change(0, 1, "")], origin: None, tag: String::new() });
    }

    #[test]
    fn positions_count_lines_and_characters_from_one() {
        let text = "ab\naé👋c\n\nz";
        assert_eq!(position_at(text, 0), Some((1, 1)));
        assert_eq!(position_at(text, 3), Some((2, 1)));
        // after the emoji (two UTF-16 units, one character)
        assert_eq!(position_at(text, 7), Some((2, 4)));
        assert_eq!(position_at(text, 9), Some((3, 1)));
        assert_eq!(position_at(text, 11), Some((4, 2)));
        assert_eq!((position_at(text, 6), position_at(text, 12)), (None, None));
        for offset in [0, 1, 3, 5, 7, 8, 9, 10, 11] {
            let (line, column) = position_at(text, offset).unwrap();
            assert_eq!(offset_at(text, line, column), Some(offset), "{offset}");
        }
        // a column past the line's end is its end; a line past the last, or 0, is none
        assert_eq!(offset_at(text, 1, 99), Some(2));
        assert_eq!((offset_at(text, 5, 1), offset_at(text, 0, 1), offset_at(text, 1, 0)), (None, None, None));
        assert_eq!(offset_at("", 1, 1), Some(0));
    }

    #[test]
    fn a_span_follows_the_edits_around_it() {
        let span = Span { from: 10, to: 20 };
        // before it: moved by the difference; after it: unmoved
        assert_eq!(map_span(span, &[change(0, 2, "abcd")]), Span { from: 12, to: 22 });
        assert_eq!(map_span(span, &[change(25, 30, "")]), span);
        // inside it: its end moves; over its start: the start goes to the replacement's end
        assert_eq!(map_span(span, &[change(12, 14, "")]), Span { from: 10, to: 18 });
        assert_eq!(map_span(span, &[change(5, 15, "xy")]), Span { from: 7, to: 12 });
        // a step, in order; an insertion at the cursor leaves it before the text
        assert_eq!(map_span(span, &[change(0, 0, "a"), change(0, 1, "")]), span);
        assert_eq!(map_span(Span { from: 3, to: 3 }, &[change(3, 3, "x")]), Span { from: 3, to: 3 });
    }

    #[test]
    fn the_harness_alone_sets_the_conversations_origin() {
        let edit = Input::Edit { base_rev: 1, changes: vec![], origin: Some(Origin::Conversation), tag: "t".into() };
        // a front end's claim is dropped: a writer's edit again
        assert_eq!(edit.clone().from_front_end(), Input::Edit { base_rev: 1, changes: vec![], origin: None, tag: "t".into() });
        assert!(edit.from_front_end().writer_only());
        let select = Input::Selection { rev: 2, selection: Span { from: 1, to: 1 }, origin: None, tag: String::new() }.from_conversation();
        assert!(matches!(select, Input::Selection { origin: Some(Origin::Conversation), .. }) && !select.writer_only());
        assert_eq!(serde_json::to_value(&select).unwrap(),
                   serde_json::json!({"type": "editor-selection", "rev": 2, "selection": {"from": 1, "to": 1}, "origin": "conversation"}));
        // other frames have no origin
        assert_eq!(Input::Save { tag: String::new(), if_present: false }.from_conversation(), Input::Save { tag: String::new(), if_present: false });
    }

    #[test]
    fn a_newer_senders_lines_are_tolerated() {
        assert_eq!(serde_json::from_str::<Event>(r#"{"type":"editor-cursors","at":[]}"#).unwrap(), Event::Unknown);
        let state: Event = serde_json::from_str(r#"{"type":"editor-state","state":"locked","rev":0,"saved_rev":0,"x":1}"#).unwrap();
        assert!(matches!(state, Event::State { state: State::Error, .. }));
        let role: Event = serde_json::from_str(r#"{"type":"editor-role","role":"co-writer"}"#).unwrap();
        assert_eq!(role, Event::Role { role: Role::Reader });
        let changes: Event =
            serde_json::from_str(r#"{"type":"editor-changes","rev":2,"base_rev":1,"changes":[],"origin":"agent"}"#).unwrap();
        assert!(matches!(changes, Event::Changes { origin: Origin::Disk, .. }));
        let refused: Event =
            serde_json::from_str(r#"{"type":"editor-edit-refused","reason":"busy","base_rev":1,"rev":1}"#).unwrap();
        assert!(matches!(refused, Event::EditRefused { reason: Refusal::Error, .. }));
        // an unknown input is refused, not guessed at
        assert!(serde_json::from_str::<Input>(r#"{"type":"editor-close"}"#).is_err());
    }

    #[test]
    fn a_save_carries_an_optional_if_present_that_is_left_out_when_false() {
        let save: Input = serde_json::from_str(r#"{"type":"editor-save","tag":"h1","if_present":true}"#).unwrap();
        assert_eq!(save, Input::Save { tag: "h1".into(), if_present: true });
        assert!(save.writer_only());
        // an older sender's save reads as false, and false is not sent
        let old: Input = serde_json::from_str(r#"{"type":"editor-save","tag":"s1"}"#).unwrap();
        assert_eq!(old, Input::Save { tag: "s1".into(), if_present: false });
        assert_eq!(serde_json::to_string(&old).unwrap(), r#"{"type":"editor-save","tag":"s1"}"#);
        let explicit: Input = serde_json::from_str(r#"{"type":"editor-save","if_present":false}"#).unwrap();
        assert_eq!(serde_json::to_string(&explicit).unwrap(), r#"{"type":"editor-save"}"#);
    }

    #[test]
    fn which_states_take_edits_and_which_inputs_are_the_writers() {
        let editable: Vec<State> = [State::Ok, State::Missing, State::Refused, State::ReadOnly, State::NotText, State::TooLarge,
                                    State::Merging, State::SaveFailed, State::Error]
            .into_iter().filter(|s| s.editable()).collect();
        assert_eq!(editable, [State::Ok, State::Missing, State::SaveFailed]);
        let tag = String::new;
        assert!(Input::Edit { base_rev: 1, changes: vec![], origin: None, tag: tag() }.writer_only());
        assert!(Input::Selection { rev: 1, selection: Span { from: 0, to: 0 }, origin: Some(Origin::Writer), tag: tag() }.writer_only());
        assert!(Input::Save { tag: tag(), if_present: false }.writer_only());
        assert!(Input::Resolve { sha256: tag(), chunk: 0, chunks: 1, data: tag(), tag: tag() }.writer_only());
        assert!(!Input::Refresh { tag: tag() }.writer_only());
        assert!(!Input::TakeOver { tag: tag() }.writer_only());
    }
}

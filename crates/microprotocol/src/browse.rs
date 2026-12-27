//! Browsing a window's disk from a front end that has none (docs/browse.md):
//! the phone reads nothing on the Mac, so the macro harness lists a folder
//! (`list-dir`) and pages an asleep conversation's record
//! (`conversation-history`) for it. The frames between a front end and the
//! macro harness, for both sides, as `scratch`'s are. Additive: new requests
//! and their answers only.

use serde::{Deserialize, Serialize};

use crate::entry::Entry;

/// the entries of one folder: `{"type":"list-dir","microspace":LOC,
/// "path":P,"dot_files":B,"heads":B}`. Answered `dir-listing`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "list-dir")]
pub struct ListDir {
    /// the base: a location as `microspaces` items carry it (relative to the
    /// macrospace's root, absolute for a scratch or anonymous one), or `.`
    /// for the macrospace's own root. It need not hold a `.microspace/`:
    /// every folder of the tree is a base
    pub microspace: String,
    /// the folder, relative to the base, in `microprotocol_util::workdir` form (absent:
    /// the base itself)
    #[serde(default = "root", skip_serializing_if = "is_root")]
    pub path: String,
    /// names starting with `.` are left out unless true
    #[serde(default, skip_serializing_if = "is_false")]
    pub dot_files: bool,
    /// each file entry carries its `head` (the first [`HEAD_BYTES`] of the
    /// file); a client that titles files by their text asks for it
    #[serde(default, skip_serializing_if = "is_false")]
    pub heads: bool,
}

/// how many bytes of a file a `head` is read from
pub const HEAD_BYTES: usize = 1024;

/// a file's `head`, from its first bytes (at most [`HEAD_BYTES`] of them):
/// decoded as UTF-8, bad bytes read as U+FFFD as `String::from_utf8_lossy`
/// does; `whole` says the bytes are the whole file (the caller read fewer than
/// [`HEAD_BYTES`], or the file is no longer), so a character cut short at the
/// end is bad too, else it is a character the read split and is dropped. Bytes
/// beyond [`HEAD_BYTES`] are cut, and then the read is never whole. `None` for
/// an empty file. The one decode, so every front end titles a file alike
pub fn head_of(bytes: &[u8], whole: bool) -> Option<String> {
    let whole = whole && bytes.len() <= HEAD_BYTES;
    let bytes = &bytes[..bytes.len().min(HEAD_BYTES)];
    let mut out = String::new();
    let mut chunks = bytes.utf8_chunks().peekable();
    while let Some(chunk) = chunks.next() {
        out.push_str(chunk.valid());
        let bad = chunk.invalid();
        let split = chunks.peek().is_none() && !whole && std::str::from_utf8(bad).err().is_some_and(|e| e.error_len().is_none());
        if !bad.is_empty() && !split {
            out.push('\u{FFFD}');
        }
    }
    (!out.is_empty()).then_some(out)
}

fn root() -> String {
    microprotocol_util::workdir::ROOT.into()
}

fn is_root(path: &String) -> bool {
    path == microprotocol_util::workdir::ROOT
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// one page of an asleep conversation's record: `{"type":
/// "conversation-history","conversation":C,"microspace":LOC,"before":CURSOR,
/// "limit":N}`. Answered `history-page`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "conversation-history")]
pub struct ConversationHistory {
    /// the conversation's directory name under `agents/` (`convos/` while no `agents/` exists), as
    /// `conversations` items and `conversation-changed` give it
    pub conversation: String,
    /// the microspace whose `agents/` (else `convos/`) holds it, a location as in `list-dir`;
    /// absent: the one the window's session of that name serves, else the
    /// first the harness finds it in
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub microspace: Option<String>,
    /// the previous page's `before`; absent: the newest page
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// entries wanted; 0 or absent: `[agent] replay-entries`
    #[serde(default, skip_serializing_if = "is_zero")]
    pub limit: u64,
}

/// what a directory entry is
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// a folder that is not a microspace
    Folder,
    /// a folder holding a `.microspace/`
    Microspace,
    /// anything else: a file, or a link to one
    File,
    /// a kind this build does not know: draw it as a file
    #[serde(other)]
    Other,
}

/// one entry of a listing
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirEntry {
    pub name: String,
    pub kind: Kind,
    /// a file's bytes; 0 for a folder
    #[serde(default)]
    pub size: u64,
    /// its modification time, offset-aware (`2026-11-14T21:20:05+11:00`);
    /// empty when the harness could not read it
    #[serde(default)]
    pub modified: String,
    /// a file's first [`HEAD_BYTES`], decoded by [`head_of`]; only when the
    /// request set `heads`, and not for a folder or an empty file
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
}

/// the answers, to the requester only (each with its request's `req`)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Reply {
    /// the folder's entries: folders and microspaces first, then files, each
    /// group by name (case-insensitive); `microspace` and `path` echo the
    /// request, `path` normalised
    DirListing {
        microspace: String,
        path: String,
        entries: Vec<DirEntry>,
    },
    /// one page of a conversation's current segment, oldest entry first, each
    /// entry as a replay's `history` carries it (capped, `native` left out).
    /// Pages come newest first: `before` is the cursor for the next, older
    /// page (opaque; absent when `more` is false)
    HistoryPage {
        conversation: String,
        entries: Vec<Entry>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<String>,
        #[serde(default)]
        more: bool,
    },
    /// refused: nothing was read
    BrowseRefused { reason: Refusal, message: String },
}

/// why a browse request was refused
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Refusal {
    /// the folder (or the conversation's microspace) is outside the window's
    /// bounds: its macrospace, or in a "(no macrospace)" window, its folders
    Outside,
    /// no such folder, or no such conversation
    NotFound,
    /// `path` names a file
    NotAFolder,
    /// a `path` not in `microprotocol_util::workdir` form (absolute, or climbing out)
    BadPath,
    /// `before` is not a cursor this harness gave for the conversation
    BadCursor,
    /// the disk said no (the `message` says what)
    Failed,
    /// a reason this build doesn't know
    #[serde(other)]
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_request_names_only_what_it_needs() {
        let list: ListDir = serde_json::from_value(json!({"type": "list-dir", "microspace": "."})).unwrap();
        assert_eq!((list.path.as_str(), list.dot_files), (".", false));
        assert_eq!(serde_json::to_value(&list).unwrap(), json!({"type": "list-dir", "microspace": "."}));
        let more = json!({"type": "conversation-history", "conversation": "2026-11-14-060509+1100", "before": "c9", "limit": 50});
        let page: ConversationHistory = serde_json::from_value(more.clone()).unwrap();
        assert_eq!((page.limit, page.microspace.as_deref()), (50, None));
        assert_eq!(serde_json::to_value(&page).unwrap(), more);
    }

    #[test]
    fn a_newer_senders_kinds_and_reasons_read() {
        let entry: DirEntry = serde_json::from_value(json!({"name": "x", "kind": "socket"})).unwrap();
        assert_eq!((entry.kind, entry.size, entry.modified.as_str()), (Kind::Other, 0, ""));
        let refused: Reply = serde_json::from_value(json!({"type": "browse-refused", "reason": "too-big", "message": "m"})).unwrap();
        assert_eq!(refused, Reply::BrowseRefused { reason: Refusal::Other, message: "m".into() });
        assert_eq!(serde_json::to_value(Refusal::NotAFolder).unwrap(), json!("not-a-folder"));
    }

    #[test]
    fn heads_are_asked_for_and_carried_only_when_set() {
        let ask = json!({"type": "list-dir", "microspace": ".", "heads": true});
        let list: ListDir = serde_json::from_value(ask.clone()).unwrap();
        assert!(list.heads);
        assert_eq!(serde_json::to_value(&list).unwrap(), ask);
        let plain: DirEntry = serde_json::from_value(json!({"name": "a.md", "kind": "file"})).unwrap();
        assert_eq!(plain.head, None);
        assert_eq!(serde_json::to_value(&plain).unwrap().get("head"), None);
        let with: DirEntry = serde_json::from_value(json!({"name": "a.md", "kind": "file", "head": "# Hi"})).unwrap();
        assert_eq!(with.head.as_deref(), Some("# Hi"));
    }

    #[test]
    fn a_head_is_the_files_first_bytes_decoded() {
        assert_eq!(head_of(b"", true), None);
        assert_eq!(head_of(b"# Hi\nthere", true).as_deref(), Some("# Hi\nthere"));
        // a bad byte in the middle reads as U+FFFD
        assert_eq!(head_of(b"a\xFFb", true).as_deref(), Some("a\u{FFFD}b"));
        // only the first HEAD_BYTES are read
        assert_eq!(head_of(&vec![b'x'; HEAD_BYTES + 5], false).unwrap().len(), HEAD_BYTES);
    }

    #[test]
    fn a_character_the_read_split_is_dropped_not_replaced() {
        // the euro sign is three bytes; a read that stops after two splits it
        let cut = &"ab\u{20AC}".as_bytes()[..4];
        assert_eq!(head_of(cut, false).as_deref(), Some("ab"));
        // the same bytes as a whole file are a bad tail
        assert_eq!(head_of(cut, true).as_deref(), Some("ab\u{FFFD}"));
        // a bad byte at the end is bad, split or not
        assert_eq!(head_of(b"ab\xFF", false).as_deref(), Some("ab\u{FFFD}"));
        // a read that ends on a whole character keeps it
        assert_eq!(head_of("ab\u{20AC}".as_bytes(), false).as_deref(), Some("ab\u{20AC}"));
    }

    #[test]
    fn a_whole_file_longer_than_the_head_is_cut_not_bad() {
        let mut file = vec![b'x'; HEAD_BYTES - 1];
        file.extend("\u{20AC}".as_bytes());
        let head = head_of(&file, true).unwrap();
        assert_eq!(head, "x".repeat(HEAD_BYTES - 1));
    }
}

//! Agents tied to a file or a folder, and re-paired when it moves (docs/file-sessions.md, "Re-pairing"):
//! what a folder conversation records of its folder (`cwd_id`), and the
//! harness protocol's `repair` request with its refusals. A file
//! conversation's additions (`FileId.volume`, `About.hash`, `About.candidates`)
//! are in `file_session`.
//!
//! The ladders themselves (path, file ID, hash; path, directory ID, names)
//! are the harness's; this module is the shapes it writes and reads.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::file_session::FileId;

/// `cwd_id`'s key in a conversation's `meta.json`, beside `cwd`
pub const META_KEY: &str = "cwd_id";

/// `cwd_proposal`'s key in a conversation's `meta.json`, beside `cwd_id`
pub const META_PROPOSAL_KEY: &str = "cwd_proposal";

/// the most names a folder's record keeps
pub const MAX_CHILDREN: usize = 64;

/// what a folder conversation records of its folder, so that a moved or
/// renamed folder can be found again: its identity, and the names in it.
/// Written by MICA while it holds the conversation, else the harness, and only
/// when `cwd` is not the microspace's root
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CwdId {
    /// the folder's identity, as a file's (`FileId`)
    pub dir_id: FileId,
    /// the names of the folder's immediate entries, sorted, at most
    /// `MAX_CHILDREN` (the first ones when there are more)
    #[serde(default)]
    pub children: Vec<String>,
}

impl CwdId {
    /// the record for a folder with this identity and these entry names:
    /// sorted, without repeats, the first `MAX_CHILDREN`
    pub fn new(dir_id: FileId, names: impl IntoIterator<Item = String>) -> CwdId {
        let mut children: Vec<String> = names.into_iter().collect();
        children.sort();
        children.dedup();
        children.truncate(MAX_CHILDREN);
        CwdId { dir_id, children }
    }

    /// the record for the folder as it is now (no `volume`: see `FileId::of`);
    /// every entry counts, hidden ones too. None when the folder can't be read
    pub fn of(dir: &Path) -> Option<CwdId> {
        let id = FileId::of(dir)?;
        let names = std::fs::read_dir(dir).ok()?.filter_map(|entry| entry.ok()).map(|e| e.file_name().to_string_lossy().into_owned());
        Some(CwdId::new(id, names))
    }

    /// a conversation's `cwd_id`, from its parsed `meta.json`; None when
    /// absent or not in the form
    pub fn of_meta(meta: &Value) -> Option<CwdId> {
        meta.get(META_KEY).and_then(|v| serde_json::from_value(v.clone()).ok())
    }
}

/// a folder the harness found for a folder conversation whose `cwd` is gone,
/// by the names in `cwd_id.children` (rung 3: a guess, which only proposes):
/// `meta.json`'s `cwd_proposal`, `{"path":REL_OR_ABS,"at":RFC3339}`. Written by
/// the harness; removed when the conversation is relinked, or when the folder
/// at `cwd` is back. A front end that accepts it sends the existing `relink`
/// with `path`; there is no frame of its own
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CwdProposal {
    /// the folder: relative to the microspace root, or absolute when it is
    /// outside
    pub path: String,
    /// when it was proposed, time-zone aware
    pub at: String,
}

impl CwdProposal {
    /// a conversation's `cwd_proposal`, from its parsed `meta.json`; None when
    /// absent or not in the form
    pub fn of_meta(meta: &Value) -> Option<CwdProposal> {
        meta.get(META_PROPOSAL_KEY).and_then(|v| serde_json::from_value(v.clone()).ok())
    }
}

/// the harness protocol's request to run the re-pairing ladder now on a
/// conversation ("Look Again"):
/// `{"type":"repair","conversation":STAMP,"location":MS}`. The reply is
/// `relinked` (as for a `relink`, with the path the file was found at), or
/// an `error` ([`RepairRefused`])
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "repair")]
pub struct Repair {
    /// the conversation's stamp
    pub conversation: String,
    /// its microspace, as a session's location
    pub location: String,
}

/// the harness's `error` frame answering a refused `repair`: the shape of
/// `file_session::RelinkRefused`, with this request's codes
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "error")]
pub struct RepairRefused {
    /// the request's id, echoed
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// the words for a person; always there
    pub message: String,
    /// the code a front end acts on; absent from a harness that predates it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<RepairReason>,
}

/// why a `repair` found no file to pair the conversation with, or was not
/// run; a decoder falls back to the `message` for a code it doesn't know
/// (`Other`). A refusal changes nothing, except that a search that found
/// several files has set the orphan's `candidates`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RepairReason {
    /// no such conversation in the microspace
    NotFound,
    /// the conversation is not an orphan: a file conversation whose file is
    /// where it says, or a folder conversation whose `cwd` is there
    NotAnOrphan,
    /// a session the harness does not run holds the conversation
    HeldElsewhere,
    /// the ladder found nothing: the conversation stays an orphan
    NoMatch,
    /// a folder conversation's `cwd` is gone and rung 3 found a folder by its
    /// names: `cwd_proposal` is set, and nothing is changed until a `relink`
    Proposed,
    /// the ladder found several files and could not choose: the orphan's
    /// `about.candidates` lists up to five
    SeveralMatches,
    /// the hash search stopped at its bounds (file size, files hashed, time)
    /// before it had looked everywhere
    SearchLimit,
    /// a code this build doesn't know
    #[serde(other)]
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn id() -> FileId {
        FileId { device: 16777234, inode: 4401, volume: Some("8F2C0B6E-1D54-4C1E-9B7A-3A6E5D0C4F11".into()) }
    }

    #[test]
    fn a_record_has_its_names_sorted_without_repeats_and_no_more_than_the_most() {
        let names = ["b.md", "a.md", "b.md", "c.md"].map(String::from);
        assert_eq!(CwdId::new(id(), names).children, ["a.md", "b.md", "c.md"]);
        let many: Vec<String> = (0..100).rev().map(|i| format!("f{i:03}")).collect();
        let record = CwdId::new(id(), many);
        assert_eq!(record.children.len(), MAX_CHILDREN);
        assert_eq!(record.children[0], "f000");
        assert_eq!(record.children[MAX_CHILDREN - 1], "f063");
    }

    #[test]
    fn a_record_of_a_real_folder_names_its_entries_and_its_identity() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.txt"), "x").unwrap();
        std::fs::write(dir.path().join(".hidden"), "x").unwrap();
        std::fs::create_dir(dir.path().join("a")).unwrap();
        let record = CwdId::of(dir.path()).unwrap();
        assert_eq!(record.children, [".hidden", "a", "b.txt"]);
        assert_eq!(record.dir_id, FileId::of(dir.path()).unwrap());
        assert_eq!(CwdId::of(&dir.path().join("gone")), None);
    }

    #[test]
    fn meta_json_carries_it_beside_cwd_and_an_older_one_has_none() {
        let wire = json!({"dir_id": {"device": 16777234, "inode": 4401, "volume": "8F2C0B6E-1D54-4C1E-9B7A-3A6E5D0C4F11"},
                          "children": ["a.md", "b.md"]});
        let meta = json!({"cwd": "docs", "cwd_id": wire});
        let record = CwdId::of_meta(&meta).unwrap();
        assert_eq!(serde_json::to_value(&record).unwrap(), wire);
        assert_eq!(record.dir_id, id());
        for meta in [json!({"cwd": "docs"}), json!({"cwd_id": 7}), json!({"cwd_id": {"children": []}})] {
            assert_eq!(CwdId::of_meta(&meta), None, "{meta}");
        }
        // names are optional on decode
        let bare: CwdId = serde_json::from_value(json!({"dir_id": {"device": 1, "inode": 2}})).unwrap();
        assert!(bare.children.is_empty());
    }

    #[test]
    fn a_proposal_is_a_path_and_a_time_and_is_read_leniently() {
        let wire = json!({"path": "archive/docs", "at": "2026-11-19T09:00:00+11:00"});
        let meta = json!({"cwd": "docs", "cwd_proposal": wire});
        let proposal = CwdProposal::of_meta(&meta).unwrap();
        assert_eq!(proposal.path, "archive/docs");
        assert_eq!(serde_json::to_value(&proposal).unwrap(), wire);
        for meta in [json!({"cwd": "docs"}), json!({"cwd_proposal": "x"}), json!({"cwd_proposal": {"path": "p"}})] {
            assert_eq!(CwdProposal::of_meta(&meta), None, "{meta}");
        }
    }

    #[test]
    fn a_repair_names_a_conversation_and_where_it_is() {
        let text = r#"{"type":"repair","conversation":"2026-11-13-231500+1100","location":"ms"}"#;
        let repair: Repair = serde_json::from_str(text).unwrap();
        assert_eq!(repair.conversation, "2026-11-13-231500+1100");
        assert_eq!(serde_json::to_string(&repair).unwrap(), text);
    }

    #[test]
    fn a_refusal_has_a_code_and_a_newer_one_reads() {
        let all = [RepairReason::NotFound, RepairReason::NotAnOrphan, RepairReason::HeldElsewhere, RepairReason::NoMatch,
                   RepairReason::Proposed, RepairReason::SeveralMatches, RepairReason::SearchLimit];
        assert_eq!(serde_json::to_value(all).unwrap(),
                   json!(["not-found", "not-an-orphan", "held-elsewhere", "no-match", "proposed", "several-matches", "search-limit"]));
        let plain = json!({"type": "error", "req": "r9", "message": "no"});
        let refused: RepairRefused = serde_json::from_value(plain.clone()).unwrap();
        assert_eq!(refused.reason, None);
        assert_eq!(serde_json::to_value(&refused).unwrap(), plain);
        let newer: RepairRefused = serde_json::from_value(json!({"type": "error", "message": "m", "reason": "volume-offline"})).unwrap();
        assert_eq!(newer.reason, Some(RepairReason::Other));
    }
}

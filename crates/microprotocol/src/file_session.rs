//! File sessions (docs/file-sessions.md): a session about one file, its view
//! (the file's editor or viewer) beside its transcript. Every file has at
//! most one conversation, recorded in the conversation's own `meta.json`
//! (`about`) and indexed by the harness in `agents/files.toml` (`convos/files.toml` while no `agents/` exists); MICA
//! runs on it in file mode (`--file`), as an editor for that file alone.
//!
//! The frames between MICA and the harness are in `ui_events` (`view-input`,
//! `view-event`, `file-moved`), the view's own in `editor`; this module holds
//! what is on disk, the flags, and the harness protocol's additions.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;


/// `about`'s key in a conversation's `meta.json`
pub const META_KEY: &str = "about";

/// MICA's file mode: `fx-microharness --file PATH --view KIND CONVERSATION`,
/// `PATH` relative to the microspace root (MICA runs at the root, as ever)
pub const FILE_FLAG: &str = "--file";

/// the view beside it: `editor` or `viewer` (`View`)
pub const VIEW_FLAG: &str = "--view";

/// a file session's toolbox (fx-microtoolbox, spawned by MICA in file mode):
/// `--file PATH`, the session's file, relative to the microspace root
pub const TOOLBOX_FILE_FLAG: &str = "--file";

/// `--file-made PATH`, repeatable, in order: a file the session made before
/// (`file-create`, `file-duplicate`), still writable after a restart
pub const TOOLBOX_FILE_MADE_FLAG: &str = "--file-made";

/// the toolbox control protocol (its `ready` line's `protocol`) from which
/// file mode is spoken: `--file`, `--file-made`, an exec reply's
/// `file_mode` and `file_moved`, the control line `file_moved`
pub const TOOLBOX_FILE_MODE_PROTOCOL: i64 = 8;

/// a file-mode toolbox's spawn arguments: `--file FILE` then
/// `--file-made M` for each made file, in order
pub fn toolbox_file_args(files: &FileModeFiles) -> Vec<String> {
    let mut args = vec![TOOLBOX_FILE_FLAG.to_string(), files.file.clone()];
    for made in &files.made {
        args.push(TOOLBOX_FILE_MADE_FLAG.to_string());
        args.push(made.clone());
    }
    args
}

/// the files a file-mode toolbox may write: an exec reply's `file_mode`,
/// `{"file": P, "made": [M, ...]}`, after every exec in file mode, so MICA
/// keeps them for the next spawn (`toolbox_file_args`)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileModeFiles {
    /// the session's file, relative to the microspace root
    pub file: String,
    /// the files the session made, in order
    #[serde(default)]
    pub made: Vec<String>,
}

/// a move of the session's file: an exec reply's `file_moved`
/// (`{"from": P, "to": Q}`, after the toolbox's own `file-rename` of it), and
/// the control line MICA sends a serving toolbox when the harness followed
/// the file elsewhere (`ToolboxFileMoved`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileMoved {
    pub from: String,
    pub to: String,
}

/// the control line `{"type":"file_moved","from":P,"to":Q}` to a serving
/// (`--serve`) toolbox: its file is `to` from now on; answered with nothing
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "file_moved")]
pub struct ToolboxFileMoved {
    pub from: String,
    pub to: String,
}

/// what a conversation is about, from its `meta.json`: absent, or any kind
/// this build doesn't know, reads as a folder conversation, whose folder is
/// the conversation's working directory (`cwd`, docs/working-directory.md)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum About {
    /// one file: written by MICA in file mode while it holds the
    /// conversation, else by the harness (a rename, an orphan, a relink)
    File {
        /// the file, relative to the microspace root, `/`-separated
        path: String,
        /// its identity on its volume, so a rename is recognised; None when
        /// not known (the file never seen)
        #[serde(default)]
        file_id: Option<FileId>,
        /// the file is gone and nothing matched it: shown, readable, not
        /// startable, until relinked or deleted (omitted when false)
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        orphaned: bool,
        /// the file's content when last known (`FileHash`): what a search for
        /// a moved file matches; omitted when not known, or by a writer that
        /// predates it
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hash: Option<FileHash>,
        /// only with `orphaned`: the paths the last search found that look
        /// like the file, at most `MAX_CANDIDATES`, the likeliest first
        /// (`About::candidates` reads them); omitted when none
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        candidates: Vec<String>,
    },
    /// a folder: never written today (absent means it)
    #[default]
    #[serde(other)]
    Folder,
}

impl About {
    /// a conversation's `about`, from its parsed `meta.json`: a folder when
    /// absent or unreadable
    pub fn of_meta(meta: &Value) -> About {
        meta.get(META_KEY).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
    }

    /// the file a startable file conversation is about: None for a folder,
    /// and for an orphan
    pub fn live_file(&self) -> Option<&str> {
        match self {
            About::File { path, orphaned: false, .. } => Some(path),
            _ => None,
        }
    }

    /// an orphan's candidates, as many as are allowed (`MAX_CANDIDATES`): none
    /// for a folder and for a file that is not an orphan, whatever a writer
    /// left there
    pub fn candidates(&self) -> &[String] {
        match self {
            About::File { orphaned: true, candidates, .. } => &candidates[..candidates.len().min(MAX_CANDIDATES)],
            _ => &[],
        }
    }
}

/// the most candidates an orphan's `about` lists
pub const MAX_CANDIDATES: usize = 5;

/// a file's identity on its volume: `st_dev` and `st_ino`, and the volume's
/// UUID where the platform has one. `device` is a hint for the volume that was
/// mounted when it was written; `volume` names it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileId {
    pub device: u64,
    pub inode: u64,
    /// the volume's UUID string (macOS: `ATTR_VOL_UUID`); omitted when not
    /// known, and by a writer that predates it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<String>,
}

impl FileId {
    /// the file's (or folder's) identity now, with no `volume` (reading it
    /// takes the platform's own calls, which the harness makes); None when it
    /// can't be read
    pub fn of(path: &Path) -> Option<FileId> {
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::metadata(path).ok()?;
        Some(FileId { device: meta.dev(), inode: meta.ino(), volume: None })
    }

    /// whether both name the same file: `device` and `inode` equal, and the
    /// `volume`s equal when both have one. When either has none, `device` and
    /// `inode` alone decide. Identity checks use this, never `==`, which also
    /// compares the `volume` (a stored id that has one is `!=` a fresh
    /// `FileId::of`, which has none)
    pub fn same_file(&self, other: &FileId) -> bool {
        self.device == other.device
            && self.inode == other.inode
            && match (&self.volume, &other.volume) {
                (Some(a), Some(b)) => a == b,
                _ => true,
            }
    }

    /// the same identity, on the volume with this UUID
    pub fn on_volume(self, volume: impl Into<String>) -> FileId {
        FileId { volume: Some(volume.into()), ..self }
    }
}

/// a file's content, as `about` records it: `{"algorithm":"sha256","value":HEX,"size":N,"at":TIME}`.
/// `size` is beside the digest so a search can rule files out by `stat` alone
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileHash {
    /// `sha256` (`FileHash::SHA256`); a reader that doesn't know another
    /// algorithm can't match on it
    pub algorithm: String,
    /// the digest, lowercase hex
    pub value: String,
    /// the content's length in bytes
    pub size: u64,
    /// the time of the content, RFC 3339 with its offset
    pub at: String,
}

impl FileHash {
    /// the algorithm every writer uses (`editor-saved`'s `sha256` is the same)
    pub const SHA256: &'static str = "sha256";

    pub fn sha256(value: impl Into<String>, size: u64, at: impl Into<String>) -> FileHash {
        FileHash { algorithm: Self::SHA256.into(), value: value.into(), size, at: at.into() }
    }

    /// a hash a search can match on: sha256, and a value of sixty-four
    /// lowercase hex digits
    pub fn is_usable(&self) -> bool {
        self.algorithm == Self::SHA256 && self.value.len() == 64 && self.value.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }
}

/// the view a file session shows, and the `--view` flag's value
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum View {
    /// a text editor: MICA edits through it (`view-input`)
    Editor,
    /// a viewer: MICA writes the file with `write-file`, and the view
    /// re-renders
    Viewer,
}

/// a file session's agent, in its summary (the harness protocol)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Agent {
    /// no MICA yet: the first `line` starts one
    Asleep,
    /// MICA runs on the conversation, until the view is closed
    Awake,
}

/// the top-level fields of an editor or viewer session's
/// summary while its `agent` is `asleep` (docs/starts-with.md): both read from
/// the conversation's `meta.json`, and both left out when absent, so a harness
/// without them, a `meta.json` that won't read, and an orphan send neither.
/// While the agent is awake, `agent_summary` has the live ones. The harness
/// puts these beside `conversation` and `agent`; a reader decodes them from
/// the summary object, which carries other keys too
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsleepFields {
    /// what the agent will start with; with no conversation yet, the
    /// microspace's defaults
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts_with: Option<crate::agents::StartsWith>,
    /// the conversation is starred: sent only when true, as
    /// `agents::SummaryFields::starred` is (docs/star-agents.md)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starred: bool,
}

/// the harness protocol's request to link an orphaned conversation to a
/// file: `{"type":"relink","conversation":STAMP,"location":MS,"path":P}`.
/// A file that has a conversation already is refused, unless `replace`,
/// which orphans that one
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "relink")]
pub struct Relink {
    /// the orphan's stamp
    pub conversation: String,
    /// its microspace, as a session's location
    pub location: String,
    /// the file, relative to the microspace root
    pub path: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub replace: bool,
}

/// the harness's `error` frame answering a refused `relink`: `message` is the
/// words for a person; `reason`, when there is one, is the code a front end
/// acts on (absent from a harness that predates it). Another request's
/// `error` has no `reason`, and reads as this with `reason: None`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "error")]
pub struct RelinkRefused {
    /// the request's id, echoed
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<RelinkReason>,
}

/// why a `relink` was refused (docs/file-sessions.md); a decoder falls back
/// to the `message` for a code it doesn't know (`Other`)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RelinkReason {
    /// the file already has another conversation: offer to open its session
    FileHasConversation,
    /// the file is outside the microspace
    OutsideMicrospace,
    /// the path is not a file (a directory, or nothing there)
    NotAFile,
    /// a session the harness does not run holds the conversation
    HeldElsewhere,
    /// the conversation is a file conversation already, and not an orphan
    AlreadyAFileConversation,
    /// `replace` was set for a folder conversation, which is never replaced over
    ReplaceNotForFolder,
    /// no such conversation in the microspace
    NotFound,
    /// a code this build doesn't know
    #[serde(other)]
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn about_is_a_file_or_else_a_folder() {
        let file = json!({"kind": "file", "path": "docs/notes.md", "file_id": {"device": 16777234, "inode": 9137}});
        let about: About = serde_json::from_value(file.clone()).unwrap();
        assert_eq!(about, About::File { path: "docs/notes.md".into(), file_id: Some(FileId { device: 16777234, inode: 9137, volume: None }),
                                        orphaned: false, hash: None, candidates: vec![] });
        assert_eq!(serde_json::to_value(&about).unwrap(), file, "orphaned omitted when false");
        assert_eq!(about.live_file(), Some("docs/notes.md"));
        let orphan = About::File { path: "a.md".into(), file_id: None, orphaned: true, hash: None, candidates: vec![] };
        assert_eq!(serde_json::to_value(&orphan).unwrap(), json!({"kind": "file", "path": "a.md", "file_id": null, "orphaned": true}));
        assert_eq!(orphan.live_file(), None);
        // from meta.json: absent, a folder, an unknown kind, junk: a folder
        for meta in [json!({}), json!({"about": {"kind": "folder", "path": "docs"}}), json!({"about": {"kind": "scratch"}}),
                     json!({"about": 7})] {
            assert_eq!(About::of_meta(&meta), About::Folder, "{meta}");
        }
        assert_eq!(About::of_meta(&json!({"about": file})), about);
    }

    const DIGEST: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    #[test]
    fn the_re_pairing_fields_are_optional_and_left_out_when_empty() {
        let full = json!({"kind": "file", "path": "notes/a.md",
                          "file_id": {"device": 16777234, "inode": 9137, "volume": "8F2C0B6E-1D54-4C1E-9B7A-3A6E5D0C4F11"},
                          "hash": {"algorithm": "sha256", "value": DIGEST, "size": 1204, "at": "2026-11-19T18:00:00+11:00"},
                          "orphaned": true, "candidates": ["docs/a.md", "old/a.md"]});
        let about: About = serde_json::from_value(full.clone()).unwrap();
        let About::File { file_id: Some(id), hash: Some(hash), .. } = &about else { panic!("{about:?}") };
        assert_eq!(id.volume.as_deref(), Some("8F2C0B6E-1D54-4C1E-9B7A-3A6E5D0C4F11"));
        assert!(hash.is_usable());
        assert_eq!((hash.size, hash.at.as_str()), (1204, "2026-11-19T18:00:00+11:00"));
        assert_eq!(about.candidates(), ["docs/a.md", "old/a.md"]);
        assert_eq!(serde_json::to_value(&about).unwrap(), full);
        // an older record has none of it, and writes none of it
        let old = json!({"kind": "file", "path": "a.md", "file_id": {"device": 1, "inode": 2}});
        let about: About = serde_json::from_value(old.clone()).unwrap();
        assert!(matches!(&about, About::File { hash: None, candidates, .. } if candidates.is_empty()));
        assert_eq!(serde_json::to_value(&about).unwrap(), old);
        // candidates belong to an orphan, and no more than five are read
        let live = About::File { path: "a.md".into(), file_id: None, orphaned: false, hash: None, candidates: vec!["x.md".into()] };
        assert!(live.candidates().is_empty());
        let many = About::File { path: "a.md".into(), file_id: None, orphaned: true, hash: None,
                                 candidates: (0..9).map(|i| format!("{i}.md")).collect() };
        assert_eq!(many.candidates().len(), MAX_CANDIDATES);
        assert_eq!(many.candidates()[0], "0.md");
        assert!(About::Folder.candidates().is_empty());
    }

    #[test]
    fn a_hash_is_usable_only_as_sha256_in_lowercase_hex() {
        assert!(FileHash::sha256(DIGEST, 3, "2026-11-19T18:00:00+11:00").is_usable());
        assert!(!FileHash::sha256(DIGEST.to_uppercase(), 3, "t").is_usable());
        assert!(!FileHash::sha256(&DIGEST[1..], 3, "t").is_usable());
        assert!(!FileHash { algorithm: "blake3".into(), ..FileHash::sha256(DIGEST, 3, "t") }.is_usable());
    }

    #[test]
    fn a_files_identity_is_its_device_and_inode() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::write(&a, "x").unwrap();
        let id = FileId::of(&a).unwrap();
        std::fs::rename(&a, &b).unwrap();
        assert_eq!(FileId::of(&b), Some(id.clone()), "a rename keeps it");
        assert_eq!(id.volume, None);
        let on = id.on_volume("V-1");
        assert_eq!(serde_json::to_value(&on).unwrap()["volume"], "V-1");
        assert_eq!(FileId::of(&a), None);
    }

    #[test]
    fn same_file_ignores_a_volume_only_one_side_has() {
        let bare = FileId { device: 1, inode: 2, volume: None };
        let on_a = bare.clone().on_volume("A");
        assert_ne!(bare, on_a, "== compares the volume");
        assert!(bare.same_file(&on_a) && on_a.same_file(&bare), "one side has none: device and inode decide");
        assert!(on_a.same_file(&on_a.clone()));
        assert!(bare.same_file(&bare));
        assert!(!on_a.same_file(&bare.clone().on_volume("B")), "two volumes that differ");
        let other_inode = FileId { inode: 3, ..on_a.clone() };
        assert!(!on_a.same_file(&other_inode));
        assert!(!bare.same_file(&FileId { device: 9, ..bare.clone() }));
    }

    #[test]
    fn the_harness_protocols_additions() {
        let relink: Relink = serde_json::from_value(json!({"type": "relink", "conversation": "2026-11-13-100000+1100",
                                                            "location": "ms", "path": "docs/new.md"})).unwrap();
        assert!(!relink.replace);
        assert_eq!(serde_json::to_value(Relink { replace: true, ..relink }).unwrap()["replace"], true);
        assert_eq!(serde_json::to_value([Agent::Asleep, Agent::Awake]).unwrap(), json!(["asleep", "awake"]));
        assert_eq!(serde_json::to_value([View::Editor, View::Viewer]).unwrap(), json!(["editor", "viewer"]));
    }

    #[test]
    fn a_refused_relink_may_carry_a_reason_and_an_unknown_one_reads() {
        let plain = json!({"type": "error", "req": "r7", "message": "no"});
        let refused: RelinkRefused = serde_json::from_value(plain.clone()).unwrap();
        assert_eq!(refused.reason, None);
        assert_eq!(refused.session, None);
        assert_eq!(serde_json::to_value(&refused).unwrap(), plain, "no reason, none written");
        let coded = json!({"type": "error", "req": "r7", "session": "s1", "message": "m", "reason": "file-has-conversation"});
        let refused: RelinkRefused = serde_json::from_value(coded.clone()).unwrap();
        assert_eq!(refused.reason, Some(RelinkReason::FileHasConversation));
        assert_eq!(serde_json::to_value(&refused).unwrap(), coded);
        let newer: RelinkRefused = serde_json::from_value(json!({"type": "error", "message": "m", "reason": "disk-full"})).unwrap();
        assert_eq!(newer.reason, Some(RelinkReason::Other), "a newer code falls back to the message");
    }

    #[test]
    fn a_file_mode_toolbox_speaks_mitos_shapes() {
        // an exec reply's fields, as mito's file-rename sends them
        let reply = json!({"ok": true, "result": "renamed", "file_mode": {"file": "docs/meeting-notes.md", "made": []},
                           "file_moved": {"from": "docs/notes.md", "to": "docs/meeting-notes.md"}});
        let files: FileModeFiles = serde_json::from_value(reply["file_mode"].clone()).unwrap();
        assert_eq!(files, FileModeFiles { file: "docs/meeting-notes.md".into(), made: vec![] });
        let moved: FileMoved = serde_json::from_value(reply["file_moved"].clone()).unwrap();
        assert_eq!((moved.from.as_str(), moved.to.as_str()), ("docs/notes.md", "docs/meeting-notes.md"));
        assert_eq!(serde_json::from_value::<FileModeFiles>(json!({"file": "a.md"})).unwrap().made, Vec::<String>::new());
        // the spawn arguments, made files in order
        let files = FileModeFiles { file: "a.md".into(), made: vec!["b.md".into(), "c d.md".into()] };
        assert_eq!(toolbox_file_args(&files), ["--file", "a.md", "--file-made", "b.md", "--file-made", "c d.md"]);
        assert_eq!(toolbox_file_args(&FileModeFiles { file: "a.md".into(), made: vec![] }), ["--file", "a.md"]);
        // the control line, snake_case as mito's other control lines
        let line = ToolboxFileMoved { from: "a.md".into(), to: "b.md".into() };
        assert_eq!(serde_json::to_string(&line).unwrap(), r#"{"type":"file_moved","from":"a.md","to":"b.md"}"#);
        assert_eq!(TOOLBOX_FILE_MODE_PROTOCOL, 8);
    }
}

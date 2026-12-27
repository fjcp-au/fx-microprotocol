//! Agents as packages on disk (docs/agent-packages.md; the design is
//! fx-agents-arch's `docs/2026-11-27-agent-packages-design.md`): an agent is a
//! `<slug>.agent/` folder wherever it works, holding a committed `agent.json`
//! and a git-ignored `conversation/` (its `meta.json`, segments, lock).
//!
//! This module holds what is written to disk and sent on the wire:
//!
//! - [`AgentJson`] (`agent.json`) and [`ConversationMeta`] (the keys of
//!   `conversation/meta.json` that packages add or move), both lenient readers
//! - [`LockRecord`], `mica.lock`'s payload, which gains `host`
//! - [`Rescan`] and [`Rescanned`], the harness protocol's request to scan again
//! - [`NewAgentFromCopy`] and [`NewAgentMade`], the harness protocol's request
//!   to give a copied package a new identity, and its answer
//! - [`AttachAgent`], [`AgentAttached`], [`DetachAgent`], [`AgentDetached`] and [`AttachRefused`], the
//!   harness protocol's requests to attach an agent to a file and to detach it, and their answers
//! - [`ListingFields`], the `stamp` and `slug` of each agent of the listing
//!
//! The path helpers (names, `z_archive`, what a scan skips) are in
//! `microprotocol_util::locations`. Everything is additive: an optional field
//! is left out when absent, a key this build doesn't know is ignored.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use crate::agents::Role;
use crate::file_session::{FileHash, FileId, View};

/// `agent.json`'s `format`
pub const AGENT_FORMAT: &str = "fx-agent";

/// `agent.json`'s `version`
pub const AGENT_VERSION: u32 = 1;

/// the harness protocol feature a harness that scans for packages and answers
/// `rescan` offers in its `hello` (`features`)
pub const HARNESS_FEATURE_PACKAGES: &str = "agent-packages";

/// the harness protocol feature a harness that answers `new-agent-from-copy`
/// offers in its `hello` (`features`)
pub const HARNESS_FEATURE_NEW_AGENT_FROM_COPY: &str = "new-agent-from-copy";

/// (since v8.7.0) the harness protocol feature a harness that answers `attach-agent` and
/// `detach-agent` offers in its `hello` (`features`)
pub const HARNESS_FEATURE_ATTACH_AGENT: &str = "attach-agent";

/// `mica.lock`'s `format`
pub const LOCK_FORMAT: &str = "mica-conversation-lock";

/// `mica.lock`'s `version`
pub const LOCK_VERSION: u32 = 1;

/// a field read as far as it fits: a value of the wrong type (a newer build's `kind`, `"starred":"yes"`)
/// is None rather than an error that would empty the whole object
fn lenient<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned>(d: D) -> Result<Option<T>, D::Error> {
    Ok(T::deserialize(Value::deserialize(d)?).ok())
}

/// [`lenient`] for a flag: false for anything that is not a boolean
fn lenient_flag<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(matches!(Value::deserialize(d)?, Value::Bool(true)))
}

/// `agent.json`: who an agent is. It changes only on a rename or a reattach,
/// so an agent's work never leaves a tracked file modified; everything that
/// changes as it works is in `conversation/meta.json` ([`ConversationMeta`]).
/// A key this build doesn't know (a newer build's) is kept in `extra` and
/// written back, so a rename by an older build loses nothing
/// (docs/agent-packages.md)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentJson {
    /// always [`AGENT_FORMAT`]
    #[serde(default = "agent_format")]
    pub format: String,
    /// [`AGENT_VERSION`]
    #[serde(default = "agent_version")]
    pub version: u32,
    /// the identity, unchanged from today's: `2026-11-27-103000+0800`
    pub stamp: String,
    /// the name as typed; none for an unnamed agent
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// who started it: an agent's address, or the human's marker ([`STARTER_FELIX`](crate::agents::STARTER_FELIX))
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starter: Option<String>,
    /// when it started, `2026-11-27 10:30:00+08:00`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<String>,
    /// a file agent's file: its name relative to the package's folder, which
    /// is where the package sits (`notes.md` for `notes.md.agent`); absent for
    /// a folder agent
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// the keys this build doesn't know, kept as read and written back
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn agent_format() -> String {
    AGENT_FORMAT.to_string()
}

fn agent_version() -> u32 {
    AGENT_VERSION
}

impl AgentJson {
    /// a folder agent's `agent.json`, with only its stamp
    pub fn new(stamp: &str) -> AgentJson {
        AgentJson { format: agent_format(), version: AGENT_VERSION, stamp: stamp.to_string(), name: None, role: None, starter: None, started: None, about: None, extra: Map::new() }
    }

    /// whether it is a file agent's
    pub fn is_file_agent(&self) -> bool {
        self.about.is_some()
    }

    /// whether a build can read it: the format is [`AGENT_FORMAT`] and the
    /// version no newer than [`AGENT_VERSION`]
    pub fn readable(&self) -> bool {
        self.format == AGENT_FORMAT && self.version <= AGENT_VERSION
    }

    /// the name an agent is known by in its microspace and its address: its
    /// `name`, else (no name yet) its stamp
    pub fn display_name(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.stamp)
    }
}

/// the keys of `conversation/meta.json` that packages add or move: a typed,
/// lenient view. Every key is optional and read on its own, so a value of the
/// wrong type (a newer build's `kind`, `"starred":"yes"`) loses that key and
/// no other: the `stamp` is what finds the package. `meta.json` keeps its
/// `format` (`mica-conversation-meta`) and `version` (2): the keys are
/// additive. Every other key (`format`, `version`, `core`, `home`, ...) is kept
/// in `extra` and written back as read, so a writer that reads, edits and
/// writes this type loses none of them
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationMeta {
    /// a copy of `agent.json`'s `stamp`, so a package that lost its
    /// `agent.json` is still known. A `meta.json` from before the packages has
    /// no such key (its stamp is in its folder's name): the migration writes it
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub stamp: Option<String>,
    /// a file agent's view, moved here from `agents/files.toml`; absent for a
    /// folder agent
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub kind: Option<View>,
    /// a file agent's file identity (a save by write-and-rename changes it, so
    /// it is not in the committed `agent.json`)
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub file_id: Option<FileId>,
    /// (since v8.3.0) the attached file's last content hash (`file_session::FileHash`: `algorithm`,
    /// `value`, `size`, `at`), so the repair ladder's hash search works after a relaunch. Absent in a
    /// package written before: the ladder then runs on the identity alone until a poll records one
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub file_hash: Option<FileHash>,
    /// the microspace root the agent last ran in, an absolute path; when it
    /// differs from the root now, the resume note says the agent has moved
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    #[serde(default, rename = "last-active", deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub last_active: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default, deserialize_with = "lenient_flag", skip_serializing_if = "std::ops::Not::not")]
    pub starred: bool,
    /// set by `end-agent`: the agent's job is done. A start or resume clears it
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub ended: Option<Ended>,
    /// set when the agent is archived, in its moved package; a start or resume clears it
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub archived: Option<Archived>,
    /// the other keys, as read
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `meta.json`'s `ended`: `{"at":RFC 3339 with the local offset,"reason":"end-agent"}`. Other keys are kept
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ended {
    pub at: String,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `meta.json`'s `archived`: `{"at":RFC 3339 with the local offset,"by":"felix"|"auto"}`. Other keys are kept
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Archived {
    pub at: String,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl ConversationMeta {
    /// a `meta.json`'s parsed text, empty when it won't read (as the harness
    /// reads a bad one)
    pub fn of_text(text: &str) -> ConversationMeta {
        serde_json::from_str(text).unwrap_or_default()
    }

    /// whether the agent last ran somewhere else: it has a `root`, and it is
    /// not `now`
    pub fn moved_from(&self, now: &str) -> Option<&str> {
        self.root.as_deref().filter(|root| *root != now)
    }
}

/// `mica.lock`'s payload `{format, version, pid, started, host}`. Read only to
/// name the holder, and to tell a stale record from a live one: the `flock` is
/// what counts. `host` (since the packages) is the machine the holder runs
/// on: a record from another host is stale, whatever its pid. A host name can
/// change under a live holder (so `host_name` should be the machine's own
/// name, not the network's), and `host` is consulted only by a clearer that
/// holds the `flock`: never by a reader that does not take it (FXMacroscope,
/// fx-macromail), and never as grounds to take the lock. It is a hint for
/// clearing, not a lock: no exclusion across hosts on a shared filesystem is
/// promised
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockRecord {
    /// always [`LOCK_FORMAT`]
    #[serde(default = "lock_format")]
    pub format: String,
    /// [`LOCK_VERSION`]
    #[serde(default = "lock_version")]
    pub version: u32,
    pub pid: u32,
    /// when the holder started, as written (a number or a string)
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub started: Value,
    /// the holder's host name (`microprotocol_util::audit::host_name`); absent
    /// from a record an older build wrote, which counts as this host
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
}

fn lock_format() -> String {
    LOCK_FORMAT.to_string()
}

fn lock_version() -> u32 {
    LOCK_VERSION
}

impl LockRecord {
    /// a record for the holder `pid`, started at `started`, on `host`
    pub fn new(pid: u32, started: Value, host: Option<String>) -> LockRecord {
        LockRecord { format: lock_format(), version: LOCK_VERSION, pid, started, host }
    }

    /// whether the record can still be a live holder on `this_host`:
    /// not another host's, and its `pid` answers `alive`. Only a clearer that
    /// holds the `flock` acts on `!held`; see the type's note
    pub fn held(&self, this_host: &str, alive: impl Fn(u32) -> bool) -> bool {
        self.host.as_deref().is_none_or(|h| h == this_host) && alive(self.pid)
    }

    /// the opposite of [`LockRecord::held`]: another host's record, or a dead pid's
    pub fn stale(&self, this_host: &str, alive: impl Fn(u32) -> bool) -> bool {
        !self.held(this_host, alive)
    }
}

/// the harness protocol request `{"type":"rescan","location":MS}`: scan the
/// microspace's folders for packages again. A front end sends it when it comes
/// to the front, or on a pull to refresh. The reply is [`Rescanned`] followed
/// by the microspace's refreshed sessions; a refusal is an `error` frame
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "rescan")]
pub struct Rescan {
    /// the microspace, as a session's location
    pub location: String,
    /// echoed in the reply
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<String>,
}

/// the harness's answer to [`Rescan`]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "rescanned")]
pub struct Rescanned {
    pub location: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<String>,
    /// the unarchived agents the scan found
    pub agents: u32,
    /// how many of them are lost, copies or lost a name clash (the rows that
    /// carry a notice)
    #[serde(default)]
    pub notices: u32,
}

/// the harness protocol request `{"type":"new-agent-from-copy","location":MS,"path":P}`:
/// the package at `P` (from the microspace's root) is a copy of another agent's, so
/// give it a new identity. The harness writes a new stamp, drops the copied
/// `claude-session` and lock, then rescans. The reply is [`NewAgentMade`]; a
/// refusal is an `error` frame (`reason` `held-elsewhere` when another session holds the package, `not-found` for a missing or non-package `path`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "new-agent-from-copy")]
pub struct NewAgentFromCopy {
    /// the microspace, as a session's location
    pub location: String,
    /// the copied package, from the microspace's root
    pub path: String,
    /// echoed in the reply
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<String>,
}

/// the harness's answer to [`NewAgentFromCopy`]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "new-agent-made")]
pub struct NewAgentMade {
    pub location: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<String>,
    /// the package, as the request named it
    pub path: String,
    /// the new agent's stamp
    pub conversation: String,
}

/// (since v8.7.0, docs/agent-packages.md "Attach and detach") the harness protocol request
/// `{"type":"attach-agent","location":MS,"agent":STAMP,"path":P}`: attach the agent to the file at
/// `P` (from the microspace's root). The harness renames the package to sit beside the file and
/// sets `about`. An agent already attached may be attached to another file. The reply is
/// [`AgentAttached`]; a refusal is an `error` frame ([`AttachRefused`])
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "attach-agent")]
pub struct AttachAgent {
    /// the microspace, as a session's location
    pub location: String,
    /// the agent's stamp
    pub agent: String,
    /// the file, relative to the microspace root
    pub path: String,
    /// echoed in the reply
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<String>,
}

/// the harness's answer to [`AttachAgent`] (since v8.8.0; 8.7.0 named it `attached`, which the harness's watch frames own)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "agent-attached")]
pub struct AgentAttached {
    pub location: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<String>,
    /// the agent's stamp, as the request named it
    pub agent: String,
    /// the file, as the request named it
    pub path: String,
    /// the agent's package now, from the microspace's root (`docs/notes.md.agent`): the rename
    /// changed its name and its address
    pub package: String,
}

/// (since v8.7.0) the harness protocol request `{"type":"detach-agent","location":MS,"agent":STAMP}`:
/// the agent no longer has a file. The harness renames the package to an `untitled` name in the
/// same folder and clears `about`. The reply is [`AgentDetached`]; a refusal is an `error` frame
/// ([`AttachRefused`])
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "detach-agent")]
pub struct DetachAgent {
    pub location: String,
    /// the agent's stamp
    pub agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<String>,
}

/// the harness's answer to [`DetachAgent`] (since v8.8.0; 8.7.0 named it `detached`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "agent-detached")]
pub struct AgentDetached {
    pub location: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<String>,
    /// the agent's stamp, as the request named it
    pub agent: String,
    /// the agent's package now (`docs/untitled.agent`), from the microspace's root
    pub package: String,
}

/// the harness's `error` frame answering a refused `attach-agent` or `detach-agent`, as
/// `file_session::RelinkRefused` does a `relink`: `message` is the words for a person, `reason`
/// the code a front end acts on. A refusal changes nothing
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "error")]
pub struct AttachRefused {
    /// the request's id, echoed
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<String>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<AttachReason>,
    /// with `file-has-agent`: the stamp of the agent the file has, so the client can offer to
    /// detach it; omitted otherwise
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_agent: Option<String>,
}

/// why an `attach-agent` or a `detach-agent` was refused; a decoder falls back to the `message`
/// for a code it doesn't know (`Other`)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AttachReason {
    /// the file has another agent: the refusal's `file_agent` is its stamp
    FileHasAgent,
    /// the agent is working, or waiting on an approval
    AgentBusy,
    /// the path leaves the microspace root
    OutsideMicrospace,
    /// the path is not a file (a directory, or nothing there)
    NotAFile,
    /// a session the harness does not run holds the agent
    HeldElsewhere,
    /// no such agent in the microspace
    NotFound,
    /// a `detach-agent` for an agent that has no file
    NotAttached,
    /// a code this build doesn't know
    #[serde(other)]
    Other,
}

/// the keys of each agent of the listing (`--list-agents --json`) that
/// say what the agent answers to, and `placed`; the listing's others (`id`,
/// `short`, `name`, `held`, ...) are as they were. `stamp` is the identity. `slug` is the name
/// it answers to (its name, or a file agent's path from the microspace root),
/// null or absent for an unnamed agent and for the agent that loses a name
/// clash, which is reached by its `stamp` alone. `id` stays what it was (the
/// folder's name today; under the packages the package's path from the
/// microspace root (unique and stable), said in
/// docs/agent-packages.md), so no reader's key changes meaning. `placed` is
/// the summary's (`agents::SummaryFields::placed`): why the agent is not where
/// it was started or migrated from, left out when it was not placed
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ListingFields {
    pub stamp: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placed: Option<String>,
    /// (since the emergency provider) the agent runs on the emergency provider now, as the
    /// summary's (`agents::SummaryFields::emergency`): sent only when true
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub emergency: bool,
    /// the microspace's emergency provider, as the summary's; omitted when none is set
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emergency_provider: Option<String>,
}

impl ListingFields {
    /// whether `name` is this agent's: its `stamp`, or its `slug`.
    /// A name resolves to one agent, as no two listed agents share a slug
    pub fn answers_to(&self, name: &str) -> bool {
        self.stamp == name || self.slug.as_deref() == Some(name)
    }
}

// Two packages with one stamp are both copies (since v7.0.0): neither is the original. `CopyCandidate` and
// `original_of`, which chose one, are gone; both are flagged `copy`.

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn agent_json_round_trips_and_a_folder_agent_has_no_about() {
        let json = json!({"format": "fx-agent", "version": 1, "stamp": "2026-11-27-103000+0800", "name": "engineer", "role": "coding", "starter": "felix", "started": "2026-11-27 10:30:00+08:00"});
        let agent: AgentJson = serde_json::from_value(json.clone()).unwrap();
        assert_eq!((agent.display_name(), agent.is_file_agent(), agent.readable()), ("engineer", false, true));
        assert_eq!(agent.role, Some(Role::new("coding")));
        assert_eq!(serde_json::to_value(&agent).unwrap(), json);
        let file: AgentJson = serde_json::from_value(json!({"stamp": "s", "about": "notes.md", "future": 1})).unwrap();
        assert_eq!((file.is_file_agent(), file.about.as_deref(), file.display_name()), (true, Some("notes.md"), "s"));
        // a key a newer build added survives a read and a write
        assert_eq!(serde_json::to_value(&file).unwrap(), json!({"format": "fx-agent", "version": 1, "stamp": "s", "about": "notes.md", "future": 1}));
        assert_eq!(serde_json::to_value(AgentJson::new("s")).unwrap(), json!({"format": "fx-agent", "version": 1, "stamp": "s"}));
    }

    #[test]
    fn agent_json_needs_a_stamp_and_a_newer_version_is_not_readable() {
        assert!(serde_json::from_value::<AgentJson>(json!({"name": "x"})).is_err());
        let newer: AgentJson = serde_json::from_value(json!({"format": "fx-agent", "version": 2, "stamp": "s"})).unwrap();
        assert!(!newer.readable());
        let other: AgentJson = serde_json::from_value(json!({"format": "x", "version": 1, "stamp": "s"})).unwrap();
        assert!(!other.readable());
    }

    #[test]
    fn meta_reads_the_new_keys_keeps_the_others_and_a_bad_file_is_empty() {
        let text = r#"{"format":"mica-conversation-meta","version":2,"stamp":"s","kind":"viewer","file_id":{"device":1,"inode":2},"file_hash":{"algorithm":"sha256","value":"ab","size":3,"at":"t"},"root":"/a","last-active":"t","cwd":"docs","starred":true,"home":"x"}"#;
        let meta = ConversationMeta::of_text(text);
        assert_eq!(meta.stamp.as_deref(), Some("s"));
        assert_eq!(meta.file_hash.as_ref().map(|h| (h.value.as_str(), h.size)), Some(("ab", 3)));
        assert_eq!((meta.kind, meta.file_id.as_ref().map(|f| f.inode), meta.last_active.as_deref(), meta.cwd.as_deref(), meta.starred), (Some(View::Viewer), Some(2), Some("t"), Some("docs"), true));
        assert_eq!((meta.moved_from("/a"), meta.moved_from("/b")), (None, Some("/a")));
        // every other key stays, so the whole file reads and writes back as it was
        assert_eq!(serde_json::to_value(&meta).unwrap(), serde_json::from_str::<Value>(text).unwrap());
        // a file from before the packages has no stamp (it is in the folder's name), and keeps what it has
        let old = ConversationMeta::of_text(r#"{"format":"mica-conversation-meta","version":2,"id":"x","core":"claude"}"#);
        assert_eq!(old.stamp, None);
        assert_eq!(old.extra["core"], "claude");
        assert_eq!(ConversationMeta::of_text("not json"), ConversationMeta::default());
        assert_eq!(ConversationMeta::of_text("[1]"), ConversationMeta::default());
        assert_eq!(serde_json::to_value(ConversationMeta::default()).unwrap(), json!({}));
        assert_eq!(ConversationMeta::of_text(r#"{"stamp":"s2"}"#).moved_from("/a"), None);
    }

    #[test]
    fn one_bad_meta_key_loses_that_key_and_never_the_stamp() {
        // a kind a newer build wrote
        let newer = ConversationMeta::of_text(r#"{"stamp":"s","kind":"diff","cwd":"docs"}"#);
        assert_eq!((newer.stamp.as_deref(), newer.kind, newer.cwd.as_deref()), (Some("s"), None, Some("docs")));
        // a starred that is no boolean, a file_id and a root of the wrong type
        let odd = ConversationMeta::of_text(r#"{"stamp":"s","starred":"yes","file_id":3,"file_hash":"x","root":[1],"last-active":null}"#);
        assert_eq!((odd.stamp.as_deref(), odd.starred, odd.file_id.is_none(), odd.file_hash.is_none(), odd.root, odd.last_active), (Some("s"), false, true, true, None, None));
        // both the old `id` and `stamp`: no duplicate-field error, the stamp is read, the id kept as an unknown key
        let both = ConversationMeta::of_text(r#"{"id":"a","stamp":"b"}"#);
        assert_eq!(both.stamp.as_deref(), Some("b"));
        assert_eq!(both.extra["id"], "a");
        // a stamp of the wrong type is no stamp, and the rest still reads
        let bad = ConversationMeta::of_text(r#"{"stamp":7,"cwd":"docs"}"#);
        assert_eq!((bad.stamp, bad.cwd.as_deref()), (None, Some("docs")));
    }

    #[test]
    fn meta_reads_ended_and_archived_and_a_bad_one_is_none() {
        let text = r#"{"stamp":"s","ended":{"at":"2026-12-02T01:00:00+08:00","reason":"end-agent"},"archived":{"at":"2026-12-02T02:00:00+08:00","by":"auto","new":1}}"#;
        let meta = ConversationMeta::of_text(text);
        let ended = meta.ended.as_ref().unwrap();
        assert_eq!((ended.at.as_str(), ended.reason.as_deref()), ("2026-12-02T01:00:00+08:00", Some("end-agent")));
        let archived = meta.archived.as_ref().unwrap();
        assert_eq!((archived.at.as_str(), archived.by.as_deref(), archived.extra["new"].as_i64()), ("2026-12-02T02:00:00+08:00", Some("auto"), Some(1)));
        assert_eq!(serde_json::to_value(&meta).unwrap(), serde_json::from_str::<Value>(text).unwrap());
        // an older meta has neither; a wrong type or no `at` loses that key only
        let old = ConversationMeta::of_text(r#"{"stamp":"s"}"#);
        assert_eq!((old.ended, old.archived), (None, None));
        let odd = ConversationMeta::of_text(r#"{"stamp":"s","ended":true,"archived":{"by":"felix"}}"#);
        assert_eq!((odd.stamp.as_deref(), odd.ended, odd.archived), (Some("s"), None, None));
        // a reason of the wrong type loses only the reason
        let reason = ConversationMeta::of_text(r#"{"ended":{"at":"t","reason":3}}"#);
        assert_eq!(reason.ended.map(|e| (e.at, e.reason)), Some(("t".to_string(), None)));
    }

    #[test]
    fn a_lock_from_another_host_is_stale_whatever_its_pid() {
        let alive = |_: u32| true;
        let dead = |_: u32| false;
        let mine: LockRecord = serde_json::from_value(json!({"pid": 7, "started": 12.5, "host": "here"})).unwrap();
        assert!(mine.held("here", alive) && mine.stale("here", dead));
        let theirs: LockRecord = serde_json::from_value(json!({"pid": 7, "started": "t", "host": "there"})).unwrap();
        assert!(theirs.stale("here", alive));
        let old: LockRecord = serde_json::from_value(json!({"pid": 7, "started": "t"})).unwrap();
        assert!(old.held("here", alive) && old.stale("here", dead));
        // a write carries the file's format and version, whether or not the record read had them
        let lock = "mica-conversation-lock";
        assert_eq!(serde_json::to_value(&old).unwrap(), json!({"format": lock, "version": 1, "pid": 7, "started": "t"}));
        assert_eq!(serde_json::to_value(&mine).unwrap(), json!({"format": lock, "version": 1, "pid": 7, "started": 12.5, "host": "here"}));
        let bare: LockRecord = serde_json::from_value(json!({"pid": 1})).unwrap();
        assert_eq!(serde_json::to_value(&bare).unwrap(), json!({"format": lock, "version": 1, "pid": 1}));
        let made = LockRecord::new(9, json!("t"), Some("here".into()));
        assert_eq!(serde_json::to_value(&made).unwrap(), json!({"format": lock, "version": 1, "pid": 9, "started": "t", "host": "here"}));
    }

    #[test]
    fn rescan_and_its_answer_round_trip() {
        let up = json!({"type": "rescan", "location": "ms", "req": "r1"});
        let rescan: Rescan = serde_json::from_value(up.clone()).unwrap();
        assert_eq!(serde_json::to_value(&rescan).unwrap(), up);
        let bare: Rescan = serde_json::from_value(json!({"type": "rescan", "location": "ms"})).unwrap();
        assert_eq!(serde_json::to_value(&bare).unwrap(), json!({"type": "rescan", "location": "ms"}));
        assert!(serde_json::from_value::<Rescan>(json!({"type": "rescan"})).is_err(), "a rescan names its microspace");
        let down = json!({"type": "rescanned", "location": "ms", "req": "r1", "agents": 12, "notices": 2});
        let answer: Rescanned = serde_json::from_value(down.clone()).unwrap();
        assert_eq!((answer.agents, answer.notices), (12, 2));
        assert_eq!(serde_json::to_value(&answer).unwrap(), down);
        let older: Rescanned = serde_json::from_value(json!({"type": "rescanned", "location": "ms", "agents": 1})).unwrap();
        assert_eq!(older.notices, 0);
    }

    #[test]
    fn new_agent_from_copy_and_its_answer_round_trip() {
        let up = json!({"type": "new-agent-from-copy", "location": "ms", "path": "docs/Untitled.agent", "req": "r7"});
        let request: NewAgentFromCopy = serde_json::from_value(up.clone()).unwrap();
        assert_eq!((request.path.as_str(), request.req.as_deref()), ("docs/Untitled.agent", Some("r7")));
        assert_eq!(serde_json::to_value(&request).unwrap(), up);
        let bare: NewAgentFromCopy = serde_json::from_value(json!({"type": "new-agent-from-copy", "location": "ms", "path": "a.agent"})).unwrap();
        assert_eq!(bare.req, None);
        assert!(serde_json::from_value::<NewAgentFromCopy>(json!({"type": "new-agent-from-copy", "location": "ms"})).is_err(), "a copy names its package");
        let down = json!({"type": "new-agent-made", "location": "ms", "req": "r7", "path": "docs/Untitled.agent", "conversation": "2026-12-02-170000+0800"});
        let made: NewAgentMade = serde_json::from_value(down.clone()).unwrap();
        assert_eq!(made.conversation, "2026-12-02-170000+0800");
        assert_eq!(serde_json::to_value(&made).unwrap(), down);
        let newer: NewAgentMade = serde_json::from_value(json!({"type": "new-agent-made", "location": "ms", "path": "p.agent", "conversation": "s", "later": 1})).unwrap();
        assert_eq!(newer.req, None, "a key a newer build adds is ignored");
    }

    #[test]
    fn a_name_resolves_by_stamp_or_slug_and_a_clash_loser_has_no_slug() {
        let kept = ListingFields { stamp: "2026-11-27-103000+0800".into(), slug: Some("engineer".into()), placed: None, ..ListingFields::default() };
        let lost = ListingFields { stamp: "2026-11-26-090000+0800".into(), slug: None, placed: None, ..ListingFields::default() };
        assert!(kept.answers_to("engineer") && kept.answers_to("2026-11-27-103000+0800"));
        assert!(!lost.answers_to("engineer") && lost.answers_to("2026-11-26-090000+0800"));
        assert_eq!(serde_json::to_value(&lost).unwrap(), json!({"stamp": "2026-11-26-090000+0800"}));
        // the listing's other keys, `id` among them, are not this type's
        let read: ListingFields = serde_json::from_value(json!({"stamp": "s", "id": "s-folder", "slug": "a/b.md", "name": "other"})).unwrap();
        assert_eq!(read.slug.as_deref(), Some("a/b.md"));
        assert!(!read.answers_to("s-folder"));
        let null_slug: ListingFields = serde_json::from_value(json!({"stamp": "s", "slug": null})).unwrap();
        assert_eq!(null_slug.slug, None);
    }

}

//! The `audit` session kind's frames (docs/audit-log.md): the audit log of
//! what agents did, for a front end that can't read the files itself (a phone,
//! or FXMacroscope's anchor). The harness serves the kind itself, with no
//! process.
//!
//! The frames ride in the harness protocol's `event` and `input` payloads.
//!
//! - an attach is answered with a small [`Snapshot`], the [`Chain`] and no entries
//! - [`Query`] is answered with a [`Page`], newest first; [`Follow`] sets the one live
//!   filter of a watcher (a new one replaces it), and every matching append is an [`Appended`]
//! - [`Verify`] is answered with [`Hashes`]: the stored hash of each `seq` asked, or null
//!
//! An entry rides as a [`serde_json::Value`], exactly as stored, so a field a
//! newer writer adds reaches a client unchanged. The chain's pieces
//! ([`Chain`], [`Head`], [`FirstKept`], [`Break`]) are defined with the log
//! itself, in `microprotocol_util::audit`.

use microprotocol_util::audit::at_epoch;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

pub use microprotocol_util::audit::{
    ask_key, cap_text, is_alert, is_notable, is_routine, Break, BreakKind, Chain, FirstKept, Head, CHORE_AUDIT_TRIM, CHORE_REPORT_AGE, CHORE_TMP_SWEEP, EVENT_ALERTED, EVENT_CHORE,
    EVENT_DENIED, EVENT_REFUSED, KIND_ACCESS, KIND_CONFIG, KIND_NANO, KIND_SANDBOX, TEXT_MAX,
};

/// (since v7.15.0, docs/audit-log.md, "The `harness` entries") the fields of a `harness` `chore` entry, written by
/// maha at the end of each run of a chore: `what` ([`CHORE_TMP_SWEEP`], [`CHORE_AUDIT_TRIM`] or [`CHORE_REPORT_AGE`]),
/// `ok` (true when the run worked) and `detail` (one line: what it did, or why it failed). Routine when `ok`, notable
/// when not, never an alert
pub fn chore_fields(what: &str, ok: bool, detail: &str) -> Map<String, Value> {
    let Value::Object(fields) = json!({"event": EVENT_CHORE, "what": what, "ok": ok, "detail": detail}) else {
        unreachable!("a JSON object literal is an object")
    };
    fields
}

/// (since v8.4.0, docs/audit-log.md, "The `harness` entries") a `harness` entry: the harness started an agent's
/// remembered shells again
pub const EVENT_SHELLS_RESUMED: &str = "shells-resumed";
/// (since v8.4.0) a `harness` entry: an agent was not found where the book says, so its remembered shells were dropped
pub const EVENT_SHELLS_DROPPED: &str = "shells-dropped";

/// (since v8.4.0) the fields of a `harness` `shells-resumed` or `shells-dropped` entry (`event`), written by the harness
/// once per agent: `agent` (its address, else its stamp) and `shells`, a list of `{label, command}`, one for each shell
/// the entry names. Neither is routine nor an alert, so the default view shows it
pub fn shells_fields(event: &str, agent: &str, shells: &[(&str, &str)]) -> Map<String, Value> {
    let shells: Vec<Value> = shells.iter().map(|(label, command)| json!({"label": label, "command": command})).collect();
    let Value::Object(fields) = json!({"event": event, "agent": agent, "shells": shells}) else {
        unreachable!("a JSON object literal is an object")
    };
    fields
}

/// how many `audit-notified` reports one client may send in a minute; beyond it the harness drops
/// the rest and, when the minute ends, writes one `audit` `dropped` entry (`client`, `remote`, `count`)
pub const NOTIFIED_PER_MINUTE: u32 = 30;

/// how many `audit-nano` entries one client may send in a minute (since v6.1.0); a frame that would
/// take it over is refused whole, and the window resets on the first frame that arrives after the
/// minute, not on a timer. Separate from [`NOTIFIED_PER_MINUTE`]
pub const NANO_PER_MINUTE: u32 = 300;

/// the most entries one `audit-nano` frame carries (since v6.1.0)
pub const NANO_ENTRIES_MAX: usize = 50;

/// the harness protocol's session kind
pub const KIND: &str = "audit";

/// the `start` request's `location`: the macrospace root, and nothing else
pub const LOCATION: &str = ".";

/// the page size when a query names none
pub const DEFAULT_LIMIT: u32 = 200;

/// the most entries one page holds, whatever a query asks
pub const MAX_LIMIT: u32 = 1000;

/// which entries a query or a follow wants: every field optional, all ANDed; a list matches any of
/// its values, and an empty list (or an absent field) matches everything
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filter {
    /// the entry's `agent`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<String>,
    /// the entry's `microspace`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub microspaces: Vec<String>,
    /// the entry's `kind`: `tool-call`, `approval`, `script-run`, `agent`, `mail`, `audit`, and (since
    /// v5.19.0) `notification` and `harness`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<String>,
    /// the entry's `category` (a tool call's)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<String>,
    /// the entry's `outcome` (a tool call's)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outcomes: Vec<String>,
    /// the entry's `sandboxed`; an entry with none does not match
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandboxed: Option<bool>,
    /// entries at or after this moment, in the entry's `at` form (`2026-11-22 21:14:03+08:00`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// entries before this moment, in the same form
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    /// text in the entry, anywhere, ignoring case
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// when true, only entries in the notable set (`microprotocol_util::audit::is_notable`) pass,
    /// ANDed with the other fields; absent or false changes nothing. Since v5.19.0: it lets a list
    /// show exactly what the badge's `unseen` counts, which `kinds` and `categories` (ANDed) can't say
    #[serde(default, skip_serializing_if = "is_false")]
    pub notable: bool,
    /// when true, an entry that is routine (`microprotocol_util::audit::is_routine`) does not pass,
    /// ANDed with the other fields; absent or false changes nothing. Since v6.9.0: it is the Actions
    /// preset, the default view, which hides the sandboxed uncategorised tool calls and a few
    /// housekeeping entries, so a page is filled with entries that show. The entries stay in the chain.
    /// An older harness ignores it, so a client sends it only to a harness whose `chain` carries `alerts`
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide_routine: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn field<'a>(entry: &'a Value, key: &str) -> Option<&'a str> {
    entry.get(key).and_then(Value::as_str)
}

fn one_of(wanted: &[String], value: Option<&str>) -> bool {
    wanted.is_empty() || value.is_some_and(|v| wanted.iter().any(|w| w == v))
}

impl Filter {
    /// whether an entry, as stored, passes
    ///
    /// - `since` and `until` compare moments (each `at` in its own offset); an entry whose `at`,
    ///   or a bound that is not in the `at` form, can't be read matches no time bound
    /// - `text` looks through the entry's whole JSON text
    pub fn matches(&self, entry: &Value) -> bool {
        let lists = one_of(&self.agents, field(entry, "agent"))
            && one_of(&self.microspaces, field(entry, "microspace"))
            && one_of(&self.kinds, field(entry, "kind"))
            && one_of(&self.categories, field(entry, "category"))
            && one_of(&self.outcomes, field(entry, "outcome"));
        if !lists || (self.notable && !is_notable(entry)) || (self.hide_routine && is_routine(entry)) {
            return false;
        }
        if self.sandboxed.is_some() && entry.get("sandboxed").and_then(Value::as_bool) != self.sandboxed {
            return false;
        }
        if self.since.is_some() || self.until.is_some() {
            let Some(at) = field(entry, "at").and_then(at_epoch) else {
                return false;
            };
            if let Some(since) = &self.since {
                if !at_epoch(since).is_some_and(|bound| at >= bound) {
                    return false;
                }
            }
            if let Some(until) = &self.until {
                if !at_epoch(until).is_some_and(|bound| at < bound) {
                    return false;
                }
            }
        }
        match self.text.as_deref() {
            Some(text) if !text.is_empty() => entry.to_string().to_lowercase().contains(&text.to_lowercase()),
            _ => true,
        }
    }
}

/// a page of entries, newest first
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Query {
    #[serde(default)]
    pub filter: Filter,
    /// only entries with a `seq` below this: the `next` of the page before
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<u64>,
    /// at most this many; [`DEFAULT_LIMIT`] when absent, and never over [`MAX_LIMIT`]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

impl Query {
    /// the page size to serve: the limit asked, from 1 to [`MAX_LIMIT`]
    pub fn page_size(&self) -> usize {
        self.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT) as usize
    }
}

/// set the watcher's one live filter: every matching append is then sent as [`Appended`]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Follow {
    #[serde(default)]
    pub filter: Filter,
}

/// ask for the stored hash of each `seq` (the anchor's check of the heads it holds)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verify {
    pub seqs: Vec<u64>,
}

/// the answer to an attach: the chain, with no entries
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub chain: Chain,
}

/// the answer to a [`Query`]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    /// newest first, as stored
    pub entries: Vec<Value>,
    /// the `before` to ask for the next older page; absent when there is none
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<u64>,
    pub chain: Chain,
}

/// a live append that passed the watcher's follow filter
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Appended {
    pub entries: Vec<Value>,
    pub chain: Chain,
}

/// one `seq` and the hash stored for it, or null when no entry has that `seq`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeqHash {
    pub seq: u64,
    pub hash: Option<String>,
}

/// the answer to a [`Verify`]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hashes {
    /// one per `seq` asked, in the order asked (JSON has no integer keys)
    pub hashes: Vec<SeqHash>,
    pub chain: Chain,
}

impl Hashes {
    /// the answer for `seqs`, given the hashes found for them in the same order (`microprotocol_util::audit::hashes`)
    pub fn new(seqs: &[u64], found: Vec<Option<String>>, chain: Chain) -> Hashes {
        let hashes = seqs.iter().zip(found).map(|(seq, hash)| SeqHash { seq: *seq, hash }).collect();
        Hashes { hashes, chain }
    }
}

/// what a client says it showed (`audit-notified`'s `what`)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotifiedWhat {
    /// a banner for an ask (an approval or a question): needs `session`, and `ask` should be its open or last ask
    Ask,
    /// a banner for Macromail holding mail: needs `session` (the mover's)
    Held,
    /// a banner for mail waiting in a microspace: needs `location`
    Mail,
    /// the "couldn't answer" note after an Approve or Deny failed: needs `session`
    NotAnswered,
    /// (since v6.9.0) a banner or push for an alert ([`is_alert`]): needs `seq`, the alert entry's own.
    /// Only to a harness whose `chain` has `alerts` true
    Alert,
    /// a value a newer client sends: the harness refuses it with an `audit-error` of kind `notified`,
    /// there being no `other` (every report is tied to something real)
    #[serde(other, skip_serializing)]
    Unknown,
}

/// a client reports a notification it showed (since v5.19.0): the harness writes it into the chain
/// as a `notification` `shown` entry, resolving `agent`, `conversation` and `microspace` itself,
/// and adding `client`, `client_name` and `remote` from the connection
///
/// - `session` (a session id) is required for `ask`, `held` and `not-answered`; `location` (a
///   microspace) for `mail` only; `seq` (since v6.9.0) for `alert` only, in place of a session:
///   [`Notified::shape_error`] says which is missing. The harness checks that the `seq` names an
///   [`is_alert`] entry of the chain, and writes it into the entry's `about`
/// - `ask` is the gate's serial as a string, when the report is an ask's; the harness checks it is
///   the session's open ask or its last one
/// - `title` and `body` are capped at [`TEXT_MAX`] characters when written
/// - `shown_at` is the client's own time, offset-aware (`2026-11-23 22:10:05+08:00`), kept as a
///   field: the entry's `at` is the moment the harness wrote it
/// - at most [`NOTIFIED_PER_MINUTE`] a minute per client; beyond it the report is refused
/// - answered by nothing on success, or an `audit-error` of kind `notified` when it can't be
///   resolved or is over the cap
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notified {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// (since v6.9.0) the `seq` of the alert entry the banner was for; for `what` `alert` only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
    pub what: NotifiedWhat,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown_at: Option<String>,
}

impl Notified {
    /// what is wrong with the report's shape, if anything, for the `audit-error`'s `detail`:
    /// an unknown `what`, a `session` missing where it is required, a `location` missing for `mail`
    /// (an empty string counts as missing), a `seq` missing for `alert` (0 is no entry's `seq`). The harness's own checks of what it names come after
    pub fn shape_error(&self) -> Option<&'static str> {
        let given = |value: &Option<String>| value.as_deref().is_some_and(|v| !v.is_empty());
        match self.what {
            NotifiedWhat::Ask | NotifiedWhat::Held | NotifiedWhat::NotAnswered if !given(&self.session) => Some("a notification of an ask needs a session"),
            NotifiedWhat::Mail if !given(&self.location) => Some("a notification of mail needs a location"),
            NotifiedWhat::Alert if self.seq.is_none_or(|seq| seq == 0) => Some("a notification of an alert needs a seq"),
            NotifiedWhat::Unknown => Some("what is not one of ask, held, mail, not-answered or alert"),
            _ => None,
        }
    }
}

/// move the shared "new since you last looked" mark up to `seq` (since v5.19.0): the newest `seq`
/// the front end showed. The maximum wins, so a lower `seq` changes nothing; every watcher gets the
/// new chain in an `audit-seen` frame ([`Marked`])
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    pub seq: u64,
}

/// the mark moved (or a raise left it as it was): the chain, with `seen` and `unseen`, to every watcher
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marked {
    pub chain: Chain,
}

/// what a nanoagent's entry says happened (`nano` entries' `event`; since v6.1.0)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NanoEvent {
    /// The human sent a message (`send`, `retry`)
    Prompt,
    /// the answer ended
    Answer,
    /// a repo tool ran
    ToolCall,
    /// the push question was shown
    Asked,
    /// the push question was answered
    Ended,
    /// an answer's notification went out
    Shown,
    /// written by maha, never sent by the phone: a gap in `client_seq` (the phone's queue lost entries
    /// before this Mac got them); `count`, `oldest_client_at`
    Dropped,
    /// an event a newer phone sends: the harness refuses the frame, as it knows nothing to check it by
    #[serde(other, skip_serializing)]
    Unknown,
}

impl NanoEvent {
    /// whether the phone may send it (every event but `dropped`, which only maha writes, and one this
    /// build does not know)
    pub fn is_sendable(self) -> bool {
        !matches!(self, NanoEvent::Dropped | NanoEvent::Unknown)
    }
}

/// the `outcome` an `answer` entry may carry
pub const NANO_ANSWER_OUTCOMES: [&str; 4] = ["done", "cut-off", "stopped", "failed"];

/// the `outcome` an `ended` entry (the push question's) may carry
pub const NANO_ENDED_OUTCOMES: [&str; 5] = ["allowed", "cancelled", "stopped", "dismissed", "replaced"];

/// the `mode` a `prompt` entry may carry
pub const NANO_MODES: [&str; 3] = ["chat", "repo", "car"];

/// one nanoagent entry as the phone sends it (docs/audit-log.md, "The `nano` entries"): the entry's
/// own fields, without those maha sets (`client`, `client_name`, `remote`, `microspace`, and
/// `client_id`, which the frame carries once)
///
/// - `client_seq` is the phone's own counter, from 1, rising along the frame; `client_at` is the
///   phone's time when it happened, offset-aware; the stored entry's `at` is the moment maha wrote it
/// - `nano` is the conversation's id and `answer` the answer's number in it: one answer's entries
///   share the pair, so a view folds a prompt, its tool calls, its push question, its notification
///   and its answer. A retry gets a new number, with `retry` true on its `prompt`
/// - **privacy:** prompts and answers are sizes only (`bytes`), never their text; `title` is there only
///   when the human named the conversation (never the first message's line); a notification's body is
///   `body_bytes`. Text kept (`title`, `why`, `message`) is capped at [`TEXT_MAX`] ([`NanoEntry::capped`])
/// - the fields of each `event` are in the docs; every one besides the five common ones is optional
///   here, and what an event needs is [`NanoEntry::shape_error`]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NanoEntry {
    pub event: NanoEvent,
    pub client_seq: u64,
    pub client_at: String,
    pub nano: String,
    pub answer: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    // prompt
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<bool>,
    // prompt, answer, tool-call: sizes
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    // answer, ended
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
    // tool-call
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// a `git_commit`'s message, or an `asked`'s last commit message
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok: Option<bool>,
    /// a commit left waiting on Working Copy
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<bool>,
    // asked, ended
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waited_ms: Option<u64>,
    // shown
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_bytes: Option<u64>,
}

impl NanoEntry {
    /// what is wrong with the entry's shape, if anything, for the `audit-error`'s `detail`
    ///
    /// - an `event` the phone may not send (`dropped`, or one this build does not know)
    /// - a `client_seq` of 0, an empty `nano`, a `client_at` that is no date-time with an offset
    /// - what an event needs: `answer` and `ended` an `outcome` from their lists, `tool-call` a `tool`,
    ///   `asked` and `ended` an `ask`; a `prompt`'s `mode`, when given, one of [`NANO_MODES`]
    ///
    /// The harness checks shape, not truth: it can't see a nanoagent run
    pub fn shape_error(&self) -> Option<&'static str> {
        let given = |value: &Option<String>| value.as_deref().is_some_and(|v| !v.is_empty());
        let one_of = |value: &Option<String>, list: &[&str]| value.as_deref().is_some_and(|v| list.contains(&v));
        if !self.event.is_sendable() {
            return Some("event is not one of prompt, answer, tool-call, asked, ended or shown");
        }
        if self.client_seq == 0 {
            return Some("client_seq starts at 1");
        }
        if self.nano.is_empty() {
            return Some("an entry needs a nano, the conversation's id");
        }
        if at_epoch(&self.client_at).is_none() {
            return Some("client_at is not a date-time with an offset");
        }
        match self.event {
            NanoEvent::Prompt if self.mode.is_some() && !one_of(&self.mode, &NANO_MODES) => Some("mode is not one of chat, repo or car"),
            NanoEvent::Answer if !one_of(&self.outcome, &NANO_ANSWER_OUTCOMES) => Some("an answer's outcome is not one of done, cut-off, stopped or failed"),
            NanoEvent::ToolCall if !given(&self.tool) => Some("a tool-call needs a tool"),
            NanoEvent::Asked if !given(&self.ask) => Some("a push question needs an ask"),
            NanoEvent::Ended if !given(&self.ask) => Some("a push question's end needs an ask"),
            NanoEvent::Ended if !one_of(&self.outcome, &NANO_ENDED_OUTCOMES) => {
                Some("a push question's outcome is not one of allowed, cancelled, stopped, dismissed or replaced")
            }
            _ => None,
        }
    }

    /// the entry with its kept text (`title`, `why`, `message`) capped at [`TEXT_MAX`] characters, as
    /// the harness writes it
    pub fn capped(&self) -> NanoEntry {
        let cap = |text: &Option<String>| text.as_deref().map(cap_text);
        NanoEntry { title: cap(&self.title), why: cap(&self.why), message: cap(&self.message), ..self.clone() }
    }
}

/// the phone reports what its nanoagents did (since v6.1.0): maha writes each entry as a `nano` entry,
/// adding `client` (`phone`), `client_name`, `remote`, `client_id` and `microspace` (the macrospace root)
///
/// - `client_id`: a UUID the phone keeps for its install
/// - `entries`: at most [`NANO_ENTRIES_MAX`], in `client_seq` order (rising; gaps are what a queue that
///   lost entries leaves)
/// - **all or none:** a frame with one entry that fails [`Nano::shape_error`], or that would take the
///   client over [`NANO_PER_MINUTE`], is refused whole and writes nothing, so the resend is clean; the
///   cap counts the entries written (after the skip of those at or below the cursor), so a resend of
///   what is written already costs nothing
/// - **at least once, written once:** the harness skips every entry at or below its cursor for the
///   `client_id`, so a resend, or the same frame to two windows of one Mac, writes each entry once;
///   when the first entry left is above `cursor + 1` it writes a `dropped` entry for the gap first
/// - answered by `audit-nano` down (a [`Marked`]: the chain, whose `nano_seq` is the new cursor), or an
///   `audit-error` of kind `nano`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nano {
    pub client_id: String,
    pub entries: Vec<NanoEntry>,
}

/// whether text is a UUID (8-4-4-4-12 hex digits, either case)
pub fn is_uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.len() == 5
        && groups.iter().zip([8, 4, 4, 4, 12]).all(|(g, n)| g.len() == n && g.bytes().all(|b| b.is_ascii_hexdigit()))
}

impl Nano {
    /// what is wrong with the frame's shape, if anything, for the `audit-error`'s `detail`: a
    /// `client_id` that is no UUID, more than [`NANO_ENTRIES_MAX`] entries, a `client_seq` that does not
    /// rise along the frame, or the first entry that fails [`NanoEntry::shape_error`]. The harness's
    /// own checks (the rate cap) come after
    pub fn shape_error(&self) -> Option<&'static str> {
        if !is_uuid(&self.client_id) {
            return Some("client_id is not a UUID");
        }
        if self.entries.len() > NANO_ENTRIES_MAX {
            return Some("an audit-nano carries at most 50 entries");
        }
        if let Some(error) = self.entries.iter().find_map(NanoEntry::shape_error) {
            return Some(error);
        }
        if self.entries.windows(2).any(|pair| pair[1].client_seq <= pair[0].client_seq) {
            return Some("client_seq does not rise along the frame");
        }
        None
    }
}

/// the `start` request's optional fields for the `audit` session (since v6.1.0; the `start` carries
/// no other payload)
///
/// - `client_id`: the phone's install UUID. With it, the harness answers the attach (and every
///   `audit-nano`) with a `chain` that carries `nano_seq`; without it, the `chain` has none, and a
///   phone that finds none sends no `audit-nano`
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attach {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
}

/// which request a [`Failure`] refuses
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Refused {
    /// an `audit-query`
    Query,
    /// an `audit-follow`
    Follow,
    /// an `audit-verify`
    Verify,
    /// an `audit-notified` (since v5.19.0)
    Notified,
    /// an `audit-seen` (since v5.19.0)
    Seen,
    /// an `audit-nano` (since v6.1.0)
    Nano,
    /// a request a newer harness names: the client treats it as the end of its wait for whatever it asked
    #[serde(other, skip_serializing)]
    Unknown,
}

/// the harness refused an `audit-query`, `audit-follow`, `audit-verify`, `audit-notified` or `audit-seen`
/// (too many `seqs`, a bad filter, the log off, a report it can't resolve or over the rate cap, a mark it
/// can't write): there is no request id on this session, and the answers are asynchronous, so the refusal
/// is a frame of its own. It ends that request's wait
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    /// the kind of request refused
    pub kind: Refused,
    /// the harness's text, for the person; shown as it is
    #[serde(default)]
    pub detail: String,
}

/// one frame down: harness to front end (`type`-tagged)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Event {
    /// sent on attach, to that watcher alone
    #[serde(rename = "audit")]
    Snapshot(Snapshot),
    #[serde(rename = "audit-page")]
    Page(Page),
    #[serde(rename = "audit-appended")]
    Appended(Appended),
    #[serde(rename = "audit-hashes")]
    Hashes(Hashes),
    /// the seen mark moved (v5.19.0), to every watcher
    #[serde(rename = "audit-seen")]
    Seen(Marked),
    /// the phone's entries were written, or skipped as written already (v6.1.0): the chain, with
    /// `nano_seq`, to the sender alone
    #[serde(rename = "audit-nano")]
    Nano(Marked),
    /// a request was refused: the end of its wait (docs/audit-log.md)
    #[serde(rename = "audit-error")]
    Error(Failure),
    /// a type this build does not know (a newer harness): skipped
    #[serde(other, skip_serializing)]
    Unknown,
}

/// one frame up: front end to harness (`type`-tagged). Anything else is refused
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Input {
    #[serde(rename = "audit-query")]
    Query(Query),
    #[serde(rename = "audit-follow")]
    Follow(Follow),
    #[serde(rename = "audit-verify")]
    Verify(Verify),
    /// a notification the client showed (v5.19.0)
    #[serde(rename = "audit-notified")]
    Notified(Notified),
    /// the newest `seq` the client showed (v5.19.0)
    #[serde(rename = "audit-seen")]
    Seen(Seen),
    /// what the phone's nanoagents did (v6.1.0)
    #[serde(rename = "audit-nano")]
    Nano(Nano),
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn entry() -> Value {
        json!({
            "v": 1, "seq": 4, "at": "2026-11-22 21:01:33+08:00", "kind": "tool-call", "agent": "arch/designer-3",
            "microspace": "/ms", "host": "h", "tool": "run-shell", "args": {"command": "git commit -m Wip"},
            "sandboxed": true, "outcome": "ok", "category": "commit", "prev": "", "hash": "x"
        })
    }

    #[test]
    fn an_empty_filter_matches_everything_and_the_fields_are_anded() {
        let e = entry();
        assert!(Filter::default().matches(&e));
        let f = |text: &str| serde_json::from_str::<Filter>(text).unwrap();
        for (text, want) in [
            (r#"{"agents":["arch/designer-3"]}"#, true),
            (r#"{"agents":["other","arch/designer-3"]}"#, true),
            (r#"{"agents":["other"]}"#, false),
            (r#"{"microspaces":["/ms"],"kinds":["tool-call"],"categories":["commit"],"outcomes":["ok"]}"#, true),
            (r#"{"microspaces":["/ms"],"kinds":["mail"]}"#, false),
            (r#"{"outcomes":["declined"]}"#, false),
            (r#"{"sandboxed":true}"#, true),
            (r#"{"sandboxed":false}"#, false),
            (r#"{"text":"WIP"}"#, true),
            (r#"{"text":"nowhere"}"#, false),
            (r#"{"text":""}"#, true),
            (r#"{"since":"2026-11-22 21:01:33+08:00"}"#, true),
            (r#"{"since":"2026-11-22 21:01:34+08:00"}"#, false),
            (r#"{"until":"2026-11-22 21:01:33+08:00"}"#, false),
            (r#"{"until":"2026-11-22 13:01:34+00:00"}"#, true),
            (r#"{"since":"2026-11-22 00:00:00+00:00","until":"2026-11-23 00:00:00+00:00","kinds":["tool-call"]}"#, true),
            (r#"{"since":"not a time"}"#, false),
        ] {
            assert_eq!(f(text).matches(&e), want, "{text}");
        }
        // an entry with no such field matches no list that names one
        let anon = json!({"seq": 1, "kind": "mail", "at": "x"});
        assert!(!f(r#"{"agents":["a"]}"#).matches(&anon));
        assert!(!f(r#"{"sandboxed":true}"#).matches(&anon));
        assert!(!f(r#"{"since":"2026-11-22 00:00:00+00:00"}"#).matches(&anon), "an unreadable at matches no time bound");
    }

    #[test]
    fn notable_narrows_to_the_notable_set_and_is_anded_with_the_rest() {
        let f = |text: &str| serde_json::from_str::<Filter>(text).unwrap();
        let commit = entry();
        let mut release = entry();
        release["category"] = json!("release");
        let run = json!({"seq": 9, "kind": "script-run", "agent": "arch/designer-3", "microspace": "/ms", "at": "2026-11-22 21:02:00+08:00"});
        for (text, want_commit, want_release, want_run) in [
            (r#"{}"#, true, true, true),
            (r#"{"notable":false}"#, true, true, true),
            (r#"{"notable":true}"#, false, true, true),
            (r#"{"notable":true,"kinds":["script-run"]}"#, false, false, true),
            (r#"{"notable":true,"agents":["other"]}"#, false, false, false),
            (r#"{"notable":true,"categories":["release"]}"#, false, true, false),
        ] {
            let filter = f(text);
            assert_eq!(
                (filter.matches(&commit), filter.matches(&release), filter.matches(&run)),
                (want_commit, want_release, want_run),
                "{text}"
            );
        }
        // an old frame without it decodes as false, and false is left out of what is sent
        assert!(!f(r#"{"kinds":["mail"]}"#).notable);
        assert_eq!(serde_json::to_string(&f(r#"{"notable":false}"#)).unwrap(), "{}");
        assert_eq!(serde_json::to_string(&f(r#"{"notable":true}"#)).unwrap(), r#"{"notable":true}"#);
        let line = r#"{"type":"audit-follow","filter":{"kinds":["tool-call"],"notable":true}}"#;
        let input: Input = serde_json::from_str(line).unwrap();
        assert_eq!(serde_json::to_string(&input).unwrap(), line);
    }

    #[test]
    fn the_frames_round_trip_and_leave_out_what_is_empty() {
        for line in [
            r#"{"type":"audit-query","filter":{}}"#,
            r#"{"type":"audit-query","filter":{"kinds":["mail"],"sandboxed":false,"text":"x"},"before":9,"limit":50}"#,
            r#"{"type":"audit-follow","filter":{"agents":["a/b"]}}"#,
            r#"{"type":"audit-verify","seqs":[3,8,99]}"#,
        ] {
            let input: Input = serde_json::from_str(line).unwrap();
            assert_eq!(serde_json::to_string(&input).unwrap(), line);
        }
        // a query with no filter is a query with the empty one
        let input: Input = serde_json::from_str(r#"{"type":"audit-query"}"#).unwrap();
        assert_eq!(input, Input::Query(Query::default()));
        assert_eq!(serde_json::to_string(&input).unwrap(), r#"{"type":"audit-query","filter":{}}"#);
        // a verify with no seqs, an unknown type, and a field a newer front end adds
        assert!(serde_json::from_str::<Input>(r#"{"type":"audit-verify"}"#).is_err());
        assert!(serde_json::from_str::<Input>(r#"{"type":"audit-delete","seqs":[1]}"#).is_err());
        let newer: Input = serde_json::from_str(r#"{"type":"audit-query","filter":{"kinds":["mail"],"flavour":1},"order":"oldest"}"#).unwrap();
        assert_eq!(newer, Input::Query(Query { filter: Filter { kinds: vec!["mail".into()], ..Filter::default() }, before: None, limit: None }));
    }

    #[test]
    fn the_page_size_is_the_limit_clamped() {
        let size = |limit: Option<u32>| Query { limit, ..Query::default() }.page_size();
        assert_eq!(size(None), DEFAULT_LIMIT as usize);
        assert_eq!(size(Some(0)), 1);
        assert_eq!(size(Some(50)), 50);
        assert_eq!(size(Some(u32::MAX)), MAX_LIMIT as usize);
    }

    #[test]
    fn the_chain_reads_with_the_pieces_a_newer_or_older_harness_leaves_out() {
        let full = r#"{"type":"audit","chain":{"ok":true,"head":{"seq":3,"hash":"h","at":"2026-11-22 21:01:33+08:00"},"first_kept":{"seq":1,"prev":"","day":""},"breaks":[],"seen":2,"unseen":1}}"#;
        let event: Event = serde_json::from_str(full).unwrap();
        assert_eq!(serde_json::to_string(&event).unwrap(), full);
        // an empty log: the head is null, and is sent as null; `seen` and `unseen` are always sent
        let empty = r#"{"type":"audit","chain":{"ok":true,"head":null,"first_kept":{"seq":1,"prev":"","day":""},"breaks":[],"seen":0,"unseen":0}}"#;
        let event: Event = serde_json::from_str(empty).unwrap();
        assert_eq!(serde_json::to_string(&event).unwrap(), empty);
        // a chain from a harness that predates the mark has neither key: it reads as 0 and 0
        let before = r#"{"type":"audit","chain":{"ok":true,"head":null,"first_kept":{"seq":1,"prev":"","day":""},"breaks":[]}}"#;
        let Event::Snapshot(Snapshot { chain }) = serde_json::from_str(before).unwrap() else { panic!() };
        assert_eq!((chain.seen, chain.unseen), (0, 0));
        // first_kept with no day (an older writer) is read with an empty one; the rest default
        let older: Event = serde_json::from_str(r#"{"type":"audit","chain":{"ok":false,"head":{"seq":3,"hash":"h"},"first_kept":{"seq":4,"prev":"p"}}}"#).unwrap();
        let Event::Snapshot(Snapshot { chain }) = older else { panic!() };
        assert_eq!(chain.first_kept, FirstKept { seq: 4, prev: "p".into(), day: String::new() });
        assert_eq!(chain.head, Some(Head { seq: 3, hash: "h".into(), at: String::new() }));
        assert!(!chain.ok && chain.breaks.is_empty());
        // a break names its kind in lower case
        let broken = r#"{"ok":false,"head":null,"first_kept":{"seq":1,"prev":"","day":""},"breaks":[{"seq":4,"kind":"mismatch"},{"seq":5,"kind":"torn"},{"seq":6,"kind":"gap"}],"seen":0,"unseen":0}"#;
        let chain: Chain = serde_json::from_str(broken).unwrap();
        assert_eq!(chain.breaks.iter().map(|b| b.kind).collect::<Vec<_>>(), [BreakKind::Mismatch, BreakKind::Torn, BreakKind::Gap]);
        assert_eq!(serde_json::to_string(&chain).unwrap(), broken);
    }

    #[test]
    fn hashes_pair_each_seq_with_what_was_found_and_a_newer_harness_is_tolerated() {
        let chain = Chain { ok: true, ..Chain::default() };
        let hashes = Hashes::new(&[3, 99], vec![Some("h3".into()), None], chain.clone());
        assert_eq!(hashes.hashes, [SeqHash { seq: 3, hash: Some("h3".into()) }, SeqHash { seq: 99, hash: None }]);
        let text = serde_json::to_string(&Event::Hashes(hashes)).unwrap();
        assert!(text.starts_with(r#"{"type":"audit-hashes","hashes":[{"seq":3,"hash":"h3"},{"seq":99,"hash":null}]"#), "{text}");
        assert_eq!(serde_json::from_str::<Event>(r#"{"type":"audit-delta","entries":[]}"#).unwrap(), Event::Unknown);
        // a refusal names the request kind and carries the harness's text; a kind from the future reads as unknown
        let line = r#"{"type":"audit-error","kind":"verify","detail":"too many seqs"}"#;
        let refused: Event = serde_json::from_str(line).unwrap();
        assert_eq!(refused, Event::Error(Failure { kind: Refused::Verify, detail: "too many seqs".into() }));
        assert_eq!(serde_json::to_string(&refused).unwrap(), line);
        let newer: Event = serde_json::from_str(r#"{"type":"audit-error","kind":"export","detail":"d","more":1}"#).unwrap();
        assert_eq!(newer, Event::Error(Failure { kind: Refused::Unknown, detail: "d".into() }));
        let bare: Event = serde_json::from_str(r#"{"type":"audit-error","kind":"query"}"#).unwrap();
        assert_eq!(bare, Event::Error(Failure { kind: Refused::Query, detail: String::new() }));
        assert!(serde_json::from_str::<Event>(r#"{"type":"audit-error","detail":"d"}"#).is_err());
        // a page leaves out `next` when there is none
        let page = Event::Page(Page { entries: vec![], next: None, chain });
        assert!(!serde_json::to_string(&page).unwrap().contains("next"));
    }

    #[test]
    fn a_notification_report_and_a_seen_mark_ride_the_frames() {
        for line in [
            r#"{"type":"audit-notified","session":"s1","what":"ask","ask":"41","title":"Approve?","body":"run-shell","shown_at":"2026-11-23 22:10:05+08:00"}"#,
            r#"{"type":"audit-notified","session":"m1","what":"held","ask":"held","title":"Held","body":"1 message"}"#,
            r#"{"type":"audit-notified","location":"/ms/a","what":"mail","title":"Mail","body":"2 waiting"}"#,
            r#"{"type":"audit-notified","session":"s1","what":"not-answered","ask":"41","title":"Couldn't answer","body":"offline"}"#,
            r#"{"type":"audit-seen","seq":812}"#,
        ] {
            let input: Input = serde_json::from_str(line).unwrap();
            assert_eq!(serde_json::to_string(&input).unwrap(), line);
        }
        // a report with no text still decodes (the text is a default), and `seq` is required
        let bare: Input = serde_json::from_str(r#"{"type":"audit-notified","session":"s1","what":"ask"}"#).unwrap();
        let Input::Notified(bare) = bare else { panic!() };
        assert_eq!((bare.title.as_str(), bare.body.as_str(), bare.ask.as_deref()), ("", "", None));
        assert!(serde_json::from_str::<Input>(r#"{"type":"audit-seen"}"#).is_err());
        assert!(serde_json::from_str::<Input>(r#"{"type":"audit-notified","title":"t"}"#).is_err(), "what is required");
        // the mark moved: the chain, with the mark and the count
        let line = r#"{"type":"audit-seen","chain":{"ok":true,"head":null,"first_kept":{"seq":1,"prev":"","day":""},"breaks":[],"seen":812,"unseen":3}}"#;
        let event: Event = serde_json::from_str(line).unwrap();
        let Event::Seen(Marked { chain }) = &event else { panic!() };
        assert_eq!((chain.seen, chain.unseen), (812, 3));
        assert_eq!(serde_json::to_string(&event).unwrap(), line);
        // the two new refusals name their request, and an older reader's `unknown` still ends the wait
        for (kind, want) in [("notified", Refused::Notified), ("seen", Refused::Seen)] {
            let line = format!(r#"{{"type":"audit-error","kind":"{kind}","detail":"d"}}"#);
            let event: Event = serde_json::from_str(&line).unwrap();
            assert_eq!(event, Event::Error(Failure { kind: want, detail: "d".into() }));
            assert_eq!(serde_json::to_string(&event).unwrap(), line);
        }
        assert_eq!(NOTIFIED_PER_MINUTE, 30);
    }

    #[test]
    fn a_reports_shape_says_what_it_lacks() {
        let report = |text: &str| match serde_json::from_str::<Input>(text).unwrap() {
            Input::Notified(n) => n,
            other => panic!("{other:?}"),
        };
        for (text, want) in [
            (r#"{"type":"audit-notified","session":"s","what":"ask"}"#, None),
            (r#"{"type":"audit-notified","session":"s","what":"held"}"#, None),
            (r#"{"type":"audit-notified","session":"s","what":"not-answered"}"#, None),
            (r#"{"type":"audit-notified","location":"/ms","what":"mail"}"#, None),
            (r#"{"type":"audit-notified","seq":41,"what":"alert","title":"Remote access refused"}"#, None),
            (r#"{"type":"audit-notified","what":"alert"}"#, Some("a notification of an alert needs a seq")),
            (r#"{"type":"audit-notified","seq":0,"what":"alert"}"#, Some("a notification of an alert needs a seq")),
            (r#"{"type":"audit-notified","session":"s","what":"alert"}"#, Some("a notification of an alert needs a seq")),
            (r#"{"type":"audit-notified","what":"ask"}"#, Some("a notification of an ask needs a session")),
            (r#"{"type":"audit-notified","session":"","what":"held"}"#, Some("a notification of an ask needs a session")),
            (r#"{"type":"audit-notified","location":"/ms","what":"not-answered"}"#, Some("a notification of an ask needs a session")),
            (r#"{"type":"audit-notified","session":"s","what":"mail"}"#, Some("a notification of mail needs a location")),
            (r#"{"type":"audit-notified","session":"s","what":"other"}"#, Some("what is not one of ask, held, mail, not-answered or alert")),
        ] {
            assert_eq!(report(text).shape_error(), want, "{text}");
        }
        assert_eq!(report(r#"{"type":"audit-notified","session":"s","what":"other"}"#).what, NotifiedWhat::Unknown);
        // an alert's report round-trips with its seq, and an older kind leaves the key out
        let alert = report(r#"{"type":"audit-notified","seq":41,"what":"alert","title":"t","body":"b"}"#);
        assert_eq!((alert.what, alert.seq), (NotifiedWhat::Alert, Some(41)));
        assert_eq!(serde_json::to_string(&Input::Notified(alert)).unwrap(), r#"{"type":"audit-notified","seq":41,"what":"alert","title":"t","body":"b"}"#);
        let ask = report(r#"{"type":"audit-notified","session":"s","what":"ask"}"#);
        assert!(!serde_json::to_string(&Input::Notified(ask)).unwrap().contains("seq"));
    }

    #[test]
    fn the_chain_says_whether_the_harness_takes_alert_reports() {
        let with = r#"{"type":"audit","chain":{"ok":true,"head":null,"first_kept":{"seq":1,"prev":"","day":""},"breaks":[],"seen":0,"unseen":0,"alerts":true}}"#;
        let event: Event = serde_json::from_str(with).unwrap();
        let Event::Snapshot(Snapshot { chain }) = &event else { panic!() };
        assert!(chain.alerts);
        assert_eq!(serde_json::to_string(&event).unwrap(), with);
        // an older harness's chain has no key, which reads false, and false is left out
        let before = r#"{"type":"audit","chain":{"ok":true,"head":null,"first_kept":{"seq":1,"prev":"","day":""},"breaks":[],"seen":0,"unseen":0}}"#;
        let event: Event = serde_json::from_str(before).unwrap();
        let Event::Snapshot(Snapshot { chain }) = &event else { panic!() };
        assert!(!chain.alerts);
        assert_eq!(serde_json::to_string(&event).unwrap(), before);
    }

    #[test]
    fn hide_routine_drops_the_routine_entries_and_nothing_else() {
        let read = serde_json::json!({"kind": "tool-call", "tool": "read-file", "sandboxed": true, "outcome": "ok"});
        let commit = serde_json::json!({"kind": "tool-call", "tool": "git-commit", "category": "commit", "outcome": "ok"});
        let started = serde_json::json!({"kind": "harness", "event": "started"});
        let refused = serde_json::json!({"kind": "access", "event": "refused"});
        let all = Filter::default();
        let actions = Filter { hide_routine: true, ..Filter::default() };
        for entry in [&read, &commit, &started, &refused] {
            assert!(all.matches(entry), "{entry}");
        }
        assert!(!actions.matches(&read) && !actions.matches(&started));
        assert!(actions.matches(&commit) && actions.matches(&refused));
        // ANDed with the others, and left out of the frame when false
        let narrow = Filter { hide_routine: true, kinds: vec!["access".into()], ..Filter::default() };
        assert!(narrow.matches(&refused) && !narrow.matches(&commit));
        assert_eq!(serde_json::to_string(&all).unwrap(), "{}");
        assert_eq!(serde_json::to_string(&actions).unwrap(), r#"{"hide_routine":true}"#);
        // a filter from an older client has no such key
        assert_eq!(serde_json::from_str::<Filter>(r#"{"notable":true}"#).unwrap(), Filter { notable: true, ..Filter::default() });
    }

    const CLIENT: &str = "7b0e5a52-3c1d-4a8e-9f60-2d4c8e1b7a35";

    fn nano_entry(event: &str, extra: &str) -> NanoEntry {
        let text = format!(r#"{{"event":"{event}","client_seq":4,"client_at":"2026-11-24 14:00:03+11:00","nano":"n1","answer":1{extra}}}"#);
        serde_json::from_str(&text).unwrap()
    }

    #[test]
    fn an_audit_nano_frame_round_trips_and_leaves_out_what_is_empty() {
        let line = format!(
            r#"{{"type":"audit-nano","client_id":"{CLIENT}","entries":[{{"event":"prompt","client_seq":1,"client_at":"2026-11-24 14:00:03+11:00","nano":"n1","answer":1,"provider":"anthropic","model":"m","mode":"chat","bytes":9}},{{"event":"answer","client_seq":2,"client_at":"2026-11-24 14:00:09+11:00","nano":"n1","answer":1,"outcome":"done","tool_calls":0,"ms":6000}}]}}"#
        );
        let input: Input = serde_json::from_str(&line).unwrap();
        assert_eq!(serde_json::to_string(&input).unwrap(), line);
        let Input::Nano(frame) = &input else { panic!() };
        assert_eq!(frame.shape_error(), None);
        assert_eq!(frame.entries.len(), 2);
        // a frame needs its client_id and its entries; a field a newer phone adds is ignored
        assert!(serde_json::from_str::<Input>(r#"{"type":"audit-nano","entries":[]}"#).is_err());
        assert!(serde_json::from_str::<Input>(&format!(r#"{{"type":"audit-nano","client_id":"{CLIENT}"}}"#)).is_err());
        let newer: Input = serde_json::from_str(&format!(r#"{{"type":"audit-nano","client_id":"{CLIENT}","entries":[],"batch":7}}"#)).unwrap();
        assert_eq!(newer, Input::Nano(Nano { client_id: CLIENT.into(), entries: vec![] }));
        // the reply is the chain with the cursor; a chain with no cursor leaves the key out
        let down = r#"{"type":"audit-nano","chain":{"ok":true,"head":null,"first_kept":{"seq":1,"prev":"","day":""},"breaks":[],"seen":0,"unseen":0,"nano_seq":2}}"#;
        let event: Event = serde_json::from_str(down).unwrap();
        let Event::Nano(Marked { chain }) = &event else { panic!() };
        assert_eq!(chain.nano_seq, Some(2));
        assert_eq!(serde_json::to_string(&event).unwrap(), down);
        let before = r#"{"type":"audit","chain":{"ok":true,"head":null,"first_kept":{"seq":1,"prev":"","day":""},"breaks":[],"seen":0,"unseen":0}}"#;
        let Event::Snapshot(Snapshot { chain }) = serde_json::from_str(before).unwrap() else { panic!() };
        assert_eq!(chain.nano_seq, None);
        // the refusal names its request
        let line = r#"{"type":"audit-error","kind":"nano","detail":"d"}"#;
        let event: Event = serde_json::from_str(line).unwrap();
        assert_eq!(event, Event::Error(Failure { kind: Refused::Nano, detail: "d".into() }));
        assert_eq!(serde_json::to_string(&event).unwrap(), line);
    }

    #[test]
    fn the_attach_carries_a_client_id_or_nothing() {
        assert_eq!(serde_json::to_string(&Attach::default()).unwrap(), "{}");
        assert_eq!(serde_json::from_str::<Attach>("{}").unwrap(), Attach::default());
        let line = format!(r#"{{"client_id":"{CLIENT}"}}"#);
        let attach: Attach = serde_json::from_str(&line).unwrap();
        assert_eq!(attach.client_id.as_deref(), Some(CLIENT));
        assert_eq!(serde_json::to_string(&attach).unwrap(), line);
    }

    #[test]
    fn an_entrys_shape_says_what_it_lacks() {
        for (event, extra, want) in [
            ("prompt", "", None),
            ("prompt", r#","mode":"repo","retry":true"#, None),
            ("prompt", r#","mode":"voice""#, Some("mode is not one of chat, repo or car")),
            ("answer", r#","outcome":"done""#, None),
            ("answer", r#","outcome":"cut-off","why":"w""#, None),
            ("answer", "", Some("an answer's outcome is not one of done, cut-off, stopped or failed")),
            ("answer", r#","outcome":"allowed""#, Some("an answer's outcome is not one of done, cut-off, stopped or failed")),
            ("tool-call", r#","tool":"read_file""#, None),
            ("tool-call", "", Some("a tool-call needs a tool")),
            ("tool-call", r#","tool":"""#, Some("a tool-call needs a tool")),
            ("asked", r#","ask":"a1""#, None),
            ("asked", "", Some("a push question needs an ask")),
            ("ended", r#","ask":"a1","outcome":"replaced""#, None),
            ("ended", r#","outcome":"allowed""#, Some("a push question's end needs an ask")),
            ("ended", r#","ask":"a1","outcome":"done""#, Some("a push question's outcome is not one of allowed, cancelled, stopped, dismissed or replaced")),
            ("shown", r#","body_bytes":96"#, None),
            ("dropped", r#","count":2"#, Some("event is not one of prompt, answer, tool-call, asked, ended or shown")),
            ("snoozed", "", Some("event is not one of prompt, answer, tool-call, asked, ended or shown")),
        ] {
            assert_eq!(nano_entry(event, extra).shape_error(), want, "{event}{extra}");
        }
        let mut e = nano_entry("shown", "");
        e.client_seq = 0;
        assert_eq!(e.shape_error(), Some("client_seq starts at 1"));
        e.client_seq = 1;
        e.nano.clear();
        assert_eq!(e.shape_error(), Some("an entry needs a nano, the conversation's id"));
        e.nano = "n1".into();
        e.client_at = "yesterday".into();
        assert_eq!(e.shape_error(), Some("client_at is not a date-time with an offset"));
        e.client_at = "2026-11-24 14:00:03".into();
        assert_eq!(e.shape_error(), Some("client_at is not a date-time with an offset"), "no offset");
        // an event a newer phone sends decodes as unknown, and is not sendable
        assert_eq!(nano_entry("snoozed", "").event, NanoEvent::Unknown);
        assert!(!NanoEvent::Unknown.is_sendable() && !NanoEvent::Dropped.is_sendable() && NanoEvent::Shown.is_sendable());
    }

    #[test]
    fn a_frames_shape_checks_the_id_the_size_the_order_and_every_entry() {
        let frame = |client_id: &str, entries: Vec<NanoEntry>| Nano { client_id: client_id.into(), entries };
        let at = |seq: u64| NanoEntry { client_seq: seq, ..nano_entry("shown", "") };
        assert_eq!(frame(CLIENT, vec![]).shape_error(), None, "an empty frame only asks for the cursor");
        assert_eq!(frame(CLIENT, vec![at(1), at(2), at(9)]).shape_error(), None, "gaps are allowed: they are what a lost queue leaves");
        assert_eq!(frame("not-a-uuid", vec![at(1)]).shape_error(), Some("client_id is not a UUID"));
        assert_eq!(frame(&CLIENT.replace('5', "g"), vec![]).shape_error(), Some("client_id is not a UUID"));
        assert_eq!(frame(&CLIENT.to_uppercase(), vec![]).shape_error(), None, "either case");
        let many: Vec<NanoEntry> = (1..=NANO_ENTRIES_MAX as u64 + 1).map(at).collect();
        assert_eq!(frame(CLIENT, many[..NANO_ENTRIES_MAX].to_vec()).shape_error(), None);
        assert_eq!(frame(CLIENT, many).shape_error(), Some("an audit-nano carries at most 50 entries"));
        assert_eq!(frame(CLIENT, vec![at(2), at(2)]).shape_error(), Some("client_seq does not rise along the frame"));
        assert_eq!(frame(CLIENT, vec![at(3), at(2)]).shape_error(), Some("client_seq does not rise along the frame"));
        // one bad entry refuses the frame, with that entry's own words
        let bad = NanoEntry { event: NanoEvent::Answer, ..at(3) };
        assert_eq!(frame(CLIENT, vec![at(1), at(2), bad]).shape_error(), Some("an answer's outcome is not one of done, cut-off, stopped or failed"));
        assert_eq!(NANO_PER_MINUTE, 300);
    }

    #[test]
    fn the_kept_text_is_capped_and_the_rest_is_left() {
        let long = "x".repeat(300);
        let capped = nano_entry("tool-call", r#","tool":"git_commit","ok":true"#);
        let wide = NanoEntry { title: Some(long.clone()), why: Some(long.clone()), message: Some(long), ..capped.clone() }.capped();
        for text in [&wide.title, &wide.why, &wide.message] {
            assert_eq!(text.as_deref().unwrap().chars().count(), TEXT_MAX);
            assert!(text.as_deref().unwrap().ends_with('…'));
        }
        assert_eq!((wide.tool.as_deref(), wide.ok), (Some("git_commit"), Some(true)));
        assert_eq!(capped.capped(), capped, "a short entry is as it was");
        // multi-byte text is cut on characters
        let wide = NanoEntry { title: Some("é".repeat(200)), ..capped }.capped();
        assert_eq!(wide.title.unwrap().chars().count(), TEXT_MAX);
    }

    #[test]
    fn a_nano_entry_never_counts_towards_the_badge() {
        use serde_json::json;
        for event in ["prompt", "answer", "tool-call", "asked", "ended", "shown", "dropped"] {
            assert!(!is_notable(&json!({"kind": KIND_NANO, "event": event, "outcome": "allowed"})), "{event}");
        }
    }

    #[test]
    fn a_shells_entry_names_each_label_and_command_and_is_shown() {
        for event in [EVENT_SHELLS_RESUMED, EVENT_SHELLS_DROPPED] {
            let mut f = shells_fields(event, "mitp/engineer", &[("now-wave", "sleep 300"), ("b", "make")]);
            assert_eq!((f["event"].as_str(), f["agent"].as_str()), (Some(event), Some("mitp/engineer")));
            assert_eq!(f["shells"], json!([{"label": "now-wave", "command": "sleep 300"}, {"label": "b", "command": "make"}]));
            f.insert("kind".into(), json!("harness"));
            let entry = Value::Object(f);
            assert!(!is_routine(&entry) && !is_alert(&entry));
        }
    }

    #[test]
    fn a_chore_entry_carries_its_fields_and_is_routine_unless_it_failed() {
        let fields = chore_fields(CHORE_TMP_SWEEP, true, "removed 3 folders");
        assert_eq!(fields["event"], "chore");
        assert_eq!((fields["what"].as_str(), fields["ok"].as_bool(), fields["detail"].as_str()), (Some("tmp-sweep"), Some(true), Some("removed 3 folders")));
        let entry = |ok: Value| {
            let mut f = chore_fields(CHORE_AUDIT_TRIM, true, "d");
            f.insert("kind".into(), json!("harness"));
            f.insert("ok".into(), ok);
            Value::Object(f)
        };
        assert!(is_routine(&entry(json!(true))) && !is_notable(&entry(json!(true))));
        for bad in [json!(false), json!("yes"), Value::Null] {
            assert!(is_notable(&entry(bad.clone())) && !is_routine(&entry(bad.clone())), "{bad}");
            assert!(!is_alert(&entry(bad)));
        }
    }
}

//! The `resume` session kind's frames (docs/resume-queue.md): the queue of
//! agents the macro harness brings back after a relaunch, for a front end that
//! shows the "Resuming" strip and its Pause, Resume now and Skip. The harness
//! serves the kind itself, with no process: it sends a whole snapshot of the
//! queue whenever it changes, and takes the three requests below.
//!
//! The frames ride in the harness protocol's `event` and `input` payloads.
//! This module also holds the shape of the remembered agents the harness keeps
//! in `.macrospace/harness.local.json` (`RememberedAgent`) and the shared
//! wording of the resume note (`resumed_note`).

use serde::{Deserialize, Serialize};

use crate::agents::AgentState;

/// the harness protocol's session kind
pub const KIND: &str = "resume";

/// the `start` request's `location`: the macrospace root, and nothing else
pub const LOCATION: &str = ".";

/// what the queue as a whole is doing
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QueueState {
    /// starting entries as the pacing allows
    #[default]
    Running,
    /// The human paused it (`resume-pause`): nothing new starts
    Paused,
    /// nothing starts, for the queue's `reason` (and `resets_at`, for `rejected`)
    Held,
    /// a state this build doesn't know
    #[serde(other)]
    Unknown,
}

/// how the queue is pacing itself, beside its state. It is a note for the
/// strip, not a hold: the queue is still running
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Pace {
    /// the pacer has one free slot (since v6.16.0; before, a usage window was at 80% or
    /// over): one entry starts at a time, so the strip shows fewer entries `starting`
    Single,
    /// (since v6.16.0) the pacer has more than one free slot but fewer than the queue's
    /// `AT_ONCE`: the queue starts that many at a time; sent when `single` doesn't fit.
    /// An older reader reads it as `Other` and shows no note
    Paced,
    /// a pace this build doesn't know
    #[default]
    #[serde(other)]
    Other,
}

/// why an entry is in the queue
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
    /// its remembered state was `working`, `approval` or `waiting`
    #[default]
    MidTurn,
    /// a microspace's config names it a standing agent (started idle)
    Standing,
    /// (since v6.6.0) a usage limit stopped it (`agents::AgentState::Limited`): its
    /// cut turn comes back when the limit lifts. Held with `rejected` and
    /// `resets_at` for a window, or `credit` for credit and a cap. A build
    /// older than this reads it as `other`
    Limited,
    /// (since v8.4.0) it has running shells to bring back (docs/resume-queue.md,
    /// "Running shells"). A build older than this reads it as `other`
    Shells,
    /// (since v8.14.0) it was open when the last harness stopped, idle or asleep, and
    /// comes back open (docs/resume-queue.md). A build older than this reads it as `other`
    Open,
    /// a reason this build doesn't know
    #[serde(other)]
    Other,
}

/// where an entry is
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EntryState {
    #[default]
    Queued,
    /// started, and not yet at the end of its turn, a gate or a failure
    Starting,
    /// kept from starting, for its `reason`; what clears it is under `HoldReason`
    Held,
    /// The human skipped it (`resume-skip`): not resumed, still listed until the queue is done
    Skipped,
    /// MICA could not start it (its words in `detail`): not resumed, still
    /// listed until the queue is done
    Failed,
    /// a state this build doesn't know
    #[serde(other)]
    Unknown,
}

/// why something is held, and what clears it
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HoldReason {
    /// `[harness] resume = "ask"`: everything waits for `resume-go`, which clears it
    Ask,
    /// a usage window is `rejected`: the queue is held until `resets_at`, and
    /// `resume-go` does not clear it
    Rejected,
    /// (since v6.6.0) credit is out, or a spending cap was reached, with no
    /// reset to wait for: held until `resume-go` (Try now, after a top-up) or
    /// a line the human types to the agent. A build older than this reads it
    /// as `other`
    Credit,
    /// the machine's load is over its limit: the queue is held until the load
    /// falls, and `resume-go` does not clear it
    Load,
    /// the microspace's cap of active agents refused it: an entry is held until
    /// there is room or the human opens it himself
    Cap,
    /// its cut is older than the age limit: held until the human opens it himself
    /// or a targeted `resume-go`
    Age,
    /// it was cut off twice running without finishing a turn between (its
    /// `RememberedAgent::cuts`): held, as `age`
    CrashLoop,
    /// another process holds its conversation's lock: held until the lock is
    /// gone or the human opens it himself
    Locked,
    /// (since v6.15.0) a link on the way in a mail folder, which Macromail will
    /// not follow: held until the link is gone. A build older than this reads it
    /// as `other`
    LinkedFolder,
    /// (since v7.18.0) the pacer gives 0 slots and something is queued: held until it frees one.
    /// Sent only as the queue's `reason`, never an entry's; `ask`, `rejected` and `load` win over
    /// it. A build older than this reads it as `other`
    Pacer,
    /// a reason this build doesn't know
    #[default]
    #[serde(other)]
    Other,
}

/// one conversation in the queue
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// the microspace's path relative to the macrospace root (`.` for the
    /// macrospace's own)
    pub microspace: String,
    /// the conversation's stamp: with `microspace`, its identity
    pub stamp: String,
    /// the conversation's display name, for the strip: never empty from v7.0.0 (its name, else its file's path, else
    /// its package's folder name, `packages::unnamed_package_name`); still omitted when empty, which an older sender may send
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// `CODE/NAME`, the macromail address, when it has one (omitted otherwise)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(default)]
    pub why: Why,
    #[serde(default)]
    pub state: EntryState,
    /// with `held`, why (omitted otherwise)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<HoldReason>,
    /// (since v6.6.0) with `held` for `rejected` (a limited agent's window), when
    /// it resets (epoch seconds); omitted otherwise
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
    /// (since v6.22.0) with a `limited` entry, the Claude account its limit was hit on
    /// (`limits::Limit::account`); omitted when not known. An older reader ignores it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// with `failed`, MICA's words for why it did not start (omitted otherwise)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// when the agent was last known to be at work, `2026-11-19 09:09:00+11:00`
    /// (the remembered state's `changed`); omitted when not known
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// (since v8.4.0) with `why` `shells`, the labels of the shells to bring
    /// back; omitted when none. An older reader ignores it
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shells: Vec<String>,
}

/// the most `resumed` entries a snapshot carries: the latest ones (`Event::ResumeQueue::resumed`)
pub const RESUMED_MAX: usize = 50;

/// (since v8.16.0) an agent this relaunch brought back: `Entry`'s identity, name, address and why. It
/// stays in the `resumed` list after it leaves the queue
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resumed {
    pub microspace: String,
    pub stamp: String,
    /// as `Entry::name`; omitted when empty
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// `CODE/NAME`, when it has one (omitted otherwise)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(default)]
    pub why: Why,
}

/// one frame down: harness to front end (`type`-tagged)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Event {
    /// the whole queue: sent on attach (to that watcher alone) and to every
    /// watcher whenever it changes. Never a delta. An empty `entries` means
    /// the queue is done and a front end drops its strip: the harness sends it
    /// once no entry is `queued`, `starting` or `held` (so skipped and failed
    /// entries leave with it). Before that, an entry leaves the list once its
    /// turn ends, it reaches a gate, or the human or mail starts it first
    #[serde(rename = "resume-queue")]
    ResumeQueue {
        #[serde(default)]
        state: QueueState,
        /// with `held`, why: `ask`, `rejected` or `load` (omitted otherwise)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<HoldReason>,
        /// with a `rejected` hold, when the window resets (epoch seconds, as
        /// `ui_events::UsageWindow::resets_at`); omitted otherwise
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resets_at: Option<i64>,
        /// how the queue is pacing itself, when it is not at full pace (omitted otherwise)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pace: Option<Pace>,
        /// the queue in the order it runs; absent reads as empty
        #[serde(default)]
        entries: Vec<Entry>,
        /// (since v8.16.0) the agents this relaunch brought back, oldest first, the latest `RESUMED_MAX`;
        /// kept on every snapshot, the done one included, for the harness's life; omitted when none. An
        /// older reader ignores it. "Nothing to resume" is `entries` and `resumed` both empty
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        resumed: Vec<Resumed>,
    },
    /// a type this build does not know (a newer harness): skipped
    #[serde(other, skip_serializing)]
    Unknown,
}

impl Event {
    /// an empty queue, running
    pub fn empty() -> Event {
        Event::ResumeQueue { state: QueueState::Running, reason: None, resets_at: None, pace: None, entries: Vec::new(), resumed: Vec::new() }
    }
}

/// a conversation, as a request names it: the `microspace` and `stamp` of an `Entry`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub microspace: String,
    pub stamp: String,
}

impl Target {
    pub fn new(microspace: &str, stamp: &str) -> Target {
        Target { microspace: microspace.to_string(), stamp: stamp.to_string() }
    }
}

/// both of `microspace` and `stamp`, or neither; one alone is refused
fn target(microspace: Option<String>, stamp: Option<String>, request: &str) -> Result<Option<Target>, String> {
    match (microspace, stamp) {
        (Some(microspace), Some(stamp)) => Ok(Some(Target { microspace, stamp })),
        (None, None) => Ok(None),
        _ => Err(format!("{request} names a conversation by microspace and stamp")),
    }
}

/// which entries a `resume-skip` skips
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skip {
    /// this conversation
    One(Target),
    /// every entry
    All,
}

/// `Skip` as the wire has it: `{"microspace":…,"stamp":…}` or `{"all":true}`; a field it doesn't know is ignored
#[derive(Serialize, Deserialize)]
struct SkipWire {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    microspace: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stamp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    all: Option<bool>,
}

impl TryFrom<SkipWire> for Skip {
    type Error = String;

    fn try_from(wire: SkipWire) -> Result<Skip, String> {
        let all = wire.all.unwrap_or(false);
        match (target(wire.microspace, wire.stamp, "resume-skip")?, all) {
            (Some(target), false) => Ok(Skip::One(target)),
            (None, true) => Ok(Skip::All),
            (Some(_), true) => Err("resume-skip takes a conversation or all, not both".to_string()),
            (None, false) => Err("resume-skip needs a conversation, or all:true".to_string()),
        }
    }
}

impl From<&Skip> for SkipWire {
    fn from(skip: &Skip) -> SkipWire {
        match skip {
            Skip::One(t) => SkipWire { microspace: Some(t.microspace.clone()), stamp: Some(t.stamp.clone()), all: None },
            Skip::All => SkipWire { microspace: None, stamp: None, all: Some(true) },
        }
    }
}

impl Serialize for Skip {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SkipWire::from(self).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Skip {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Skip, D::Error> {
        Skip::try_from(SkipWire::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

/// what a `resume-go` goes
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Go {
    /// the queue: clears a pause and the `ask` hold (and is Try now for the `limited` entries)
    #[default]
    Queue,
    /// this one entry, whatever it was held for
    One(Target),
    /// (since v8.32.0) every held entry, whatever it was held for (the harness may still refuse one: `cap`, `locked`)
    All,
}

/// `Go` as the wire has it: nothing, `{"microspace":…,"stamp":…}` or `{"all":true}`; a field it doesn't know is ignored
#[derive(Serialize, Deserialize)]
struct GoWire {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    microspace: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stamp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    all: Option<bool>,
}

impl TryFrom<GoWire> for Go {
    type Error = String;

    fn try_from(wire: GoWire) -> Result<Go, String> {
        let all = wire.all.unwrap_or(false);
        match (target(wire.microspace, wire.stamp, "resume-go")?, all) {
            (Some(target), false) => Ok(Go::One(target)),
            (None, true) => Ok(Go::All),
            (None, false) => Ok(Go::Queue),
            (Some(_), true) => Err("resume-go takes a conversation or all, not both".to_string()),
        }
    }
}

impl From<&Go> for GoWire {
    fn from(go: &Go) -> GoWire {
        match go {
            Go::Queue => GoWire { microspace: None, stamp: None, all: None },
            Go::One(t) => GoWire { microspace: Some(t.microspace.clone()), stamp: Some(t.stamp.clone()), all: None },
            Go::All => GoWire { microspace: None, stamp: None, all: Some(true) },
        }
    }
}

impl Serialize for Go {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        GoWire::from(self).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Go {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Go, D::Error> {
        Go::try_from(GoWire::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

/// one frame up: front end to harness (`type`-tagged). Anything else is refused
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Input {
    /// nothing new starts until `resume-go`; what is running carries on
    #[serde(rename = "resume-pause")]
    Pause,
    /// "resume now". With no target it clears a pause and the `ask` hold, and
    /// nothing else: entries held for `cap`, `age`, `crash-loop` or `locked`
    /// stay held, and a queue held for `rejected` or `load` stays held until
    /// the condition clears. With a target it starts that one entry whatever
    /// it was held for (the harness may still refuse: `cap`, `locked`), and
    /// leaves the queue's state alone. With `all` (since v8.32.0) it starts
    /// every held entry that way, one by one, and leaves the queue's state alone
    #[serde(rename = "resume-go")]
    Go(Go),
    /// do not resume this one (or any); it stays listed as skipped
    #[serde(rename = "resume-skip")]
    Skip(Skip),
}

/// an agent session as the harness remembers it, one element of the `agents`
/// list beside `viewers` and `editors` in `.macrospace/harness.local.json`.
/// The list is absent in an older file, which reads as empty
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RememberedAgent {
    /// the microspace's path relative to the macrospace root
    pub microspace: String,
    /// the conversation's stamp
    pub stamp: String,
    /// its last state: `working`, `idle`, `waiting`, `approval` or `paused`
    #[serde(default)]
    pub state: AgentState,
    /// when the state last changed, `2026-11-19 09:09:00+11:00`; omitted when not known
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<String>,
    /// how many times it has been resumed since its last finished turn: the
    /// harness raises it when it resumes the agent and zeroes it when a turn
    /// ends, so the `crash-loop` rule has something to read. Omitted when 0
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cuts: u32,
    /// The human stopped it (Stop, or closed its tab): it is not resumed. Omitted when false
    #[serde(default, skip_serializing_if = "is_false")]
    pub stopped: bool,
    /// the lines the human had queued for the agent while it was busy, in order
    /// (the text of each), so a relaunch sends them too, as his words and
    /// with no origin, ahead of the carry-on. Omitted when none; an older
    /// file reads as none (docs/resume-queue.md)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queued: Vec<String>,
    /// (since v8.4.0) the agent's running shells, to bring back when the macrospace reopens
    /// (docs/resume-queue.md, "Running shells"); omitted when none. An older
    /// harness drops it when it rewrites the file
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shells: Vec<RememberedShell>,
    /// (since v8.32.0) the provider the agent last ran on (the session summary's `provider`,
    /// e.g. `anthropic-opus`); omitted when not known. An older harness drops it when it rewrites the file
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// (since v8.32.0) whether that provider spends the subscription, as `provider-changed.usage_limits`
    /// says; omitted when not known, which counts as on the subscription (docs/resume-queue.md)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_limits: Option<bool>,
}

/// (since v8.4.0) one running shell the harness remembers for an agent: enough to start
/// it again with the same label, in the same directory
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RememberedShell {
    pub label: String,
    /// the directory it ran in (the `shell-run`'s `cwd`)
    pub cwd: String,
    /// the command it was running
    pub command: String,
}

/// (since v8.4.0) how the shells-resumed note starts (docs/turn-context.md)
pub const SHELLS_RESUMED_NOTE_PREFIX: &str = "[shells resumed: ";

/// the shells-resumed note: a line in the next turn's `<turn-context>` for an
/// agent whose shells came back, each as `label (command)`, e.g.
/// `[shells resumed: now-wave (while true; do sleep 300; done)]`
pub fn shells_resumed_note(shells: &[RememberedShell]) -> String {
    let each: Vec<String> = shells.iter().map(|s| format!("{} ({})", s.label, s.command.replace('\n', " "))).collect();
    format!("{SHELLS_RESUMED_NOTE_PREFIX}{}]", each.join("; "))
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// how the resume note starts; a core that adds the note itself, and one that
/// looks for it, use this
pub const RESUMED_NOTE_PREFIX: &str = "[resumed: ";

/// the resume note: a line in the next turn's `<turn-context>` (and the
/// harness's `line` with the origin `harness`) for an agent whose turn was cut
/// off. `what` is what happened (`FXMacroscope was relaunched`), `at` when
/// (`09:09:41+11:00`), `calls` the calls with unknown effect, each as it
/// should read (`git-push`, `fx-macromail send (run-shell)`)
pub fn resumed_note(what: &str, at: &str, calls: &[String]) -> String {
    let calls = if calls.is_empty() {
        "No call was running. Carry on with what you were doing.".to_string()
    } else {
        format!("Calls with unknown effect: {}. Check what they did before repeating them, then carry on with what you were doing.", calls.join(", "))
    };
    format!("{RESUMED_NOTE_PREFIX}{what} at {at}; your turn was cut off. {calls}]")
}

/// how the notices that end a turn on purpose begin, so a reader (the harness's
/// repair of a cut-off turn) tells a turn that ended from one that was cut off.
/// Each core and the harness emit their own; a new core adds its prefix here:
///
/// - fx-microloop (milo): `[interrupted`, `[api error`, `[the model's reply was`,
///   `[the model produced no content`
/// - fx-microclaude (micl): `[interrupted`, `[claude: ` (the error text, and the
///   log-in-again notice), `[claude ended the turn`, `[claude exited`,
///   `[rate limit: rejected`
/// - fx-microharness (miha), for its link to a core: `[core: `
///
/// A prefix is not the whole test: `[claude: ` also begins informational notices,
/// which [`is_turn_ending_notice`] leaves out
pub const ENDING_NOTICE_PREFIXES: &[&str] = &[
    "[interrupted",
    "[api error",
    "[the model's reply was",
    "[the model produced no content",
    CLAUDE_NOTICE_PREFIX,
    "[claude ended the turn",
    "[claude exited",
    "[rate limit: rejected",
    "[core: ",
];

/// how micl's `[claude: …]` notices begin; the ones that end a turn carry
/// claude's error text (`[claude: error_max_turns]`, `[claude: You've hit your
/// session limit]`), the rest are information
pub const CLAUDE_NOTICE_PREFIX: &str = "[claude: ";

/// the `[claude: …]` notices that begin like an ending one but are information:
/// the login's refresh, and a session Claude Code no longer has
pub const INFORMATIONAL_CLAUDE_PREFIXES: &[&str] = &["[claude: the login", "[claude: the refresh failed", "[claude: Claude Code no longer has"];

/// what the `[claude: {why} --- this turn has no tools; …]` warning contains; it
/// begins with a free `why`, so it is told by this middle
pub const CLAUDE_NO_TOOLS_MARKER: &str = " --- this turn has no tools;";

/// whether a notice's text says a turn ended on purpose (an interrupt, an error,
/// a refusal, a core that exited), as opposed to information (a retry, a login
/// refresh, a rate-limit warning, a compaction): a turn cut off after an
/// informational notice is still cut off
pub fn is_turn_ending_notice(text: &str) -> bool {
    if !ENDING_NOTICE_PREFIXES.iter().any(|p| text.starts_with(p)) {
        return false;
    }
    if text.starts_with(CLAUDE_NOTICE_PREFIX) {
        return !INFORMATIONAL_CLAUDE_PREFIXES.iter().any(|p| text.starts_with(p)) && !text.contains(CLAUDE_NO_TOOLS_MARKER);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_queue_reads_and_writes_as_the_docs_have_it() {
        let line = r#"{"type":"resume-queue","state":"held","reason":"rejected","resets_at":1796083200,"entries":[{"microspace":"_common/fx-agents-arch","stamp":"2026-11-07-212931+1100","name":"comms","address":"arch/comms","why":"standing","state":"held","reason":"rejected"},{"microspace":"_common/fx-microprotocol","stamp":"2026-11-19-101500+1100","name":"agent-101500.agent","why":"mid-turn","state":"queued","since":"2026-11-20 09:09:00+11:00"}]}"#;
        let event: Event = serde_json::from_str(line).unwrap();
        let Event::ResumeQueue { state, reason, resets_at, pace, entries, resumed } = &event else { panic!() };
        assert!(resumed.is_empty());
        assert_eq!((*state, *reason, *resets_at, *pace), (QueueState::Held, Some(HoldReason::Rejected), Some(1796083200), None));
        assert_eq!(entries[0].address.as_deref(), Some("arch/comms"));
        assert_eq!((entries[1].name.as_str(), entries[1].address.as_ref(), entries[1].reason), ("agent-101500.agent", None, None));
        assert_eq!(serde_json::to_string(&event).unwrap(), line);
    }

    #[test]
    fn the_resumed_list_stays_after_the_queue_is_done_and_an_older_reader_ignores_it() {
        let line = r#"{"type":"resume-queue","state":"running","entries":[],"resumed":[{"microspace":"_common/fx-agents-arch","stamp":"2026-11-07-212931+1100","name":"comms","address":"arch/comms","why":"open"},{"microspace":"a","stamp":"s","why":"standing"}]}"#;
        let event: Event = serde_json::from_str(line).unwrap();
        let Event::ResumeQueue { entries, resumed, .. } = &event else { panic!() };
        assert!(entries.is_empty());
        assert_eq!((resumed[0].address.as_deref(), resumed[0].why, resumed[1].name.as_str(), resumed[1].address.as_ref()), (Some("arch/comms"), Why::Open, "", None));
        assert_eq!(serde_json::to_string(&event).unwrap(), line);
        // a `why` this build doesn't know reads as other; no `resumed` is none, and none is not sent
        let odd: Event = serde_json::from_str(r#"{"type":"resume-queue","resumed":[{"microspace":"a","stamp":"s","why":"new"}]}"#).unwrap();
        assert!(matches!(&odd, Event::ResumeQueue { resumed, .. } if resumed[0].why == Why::Other));
        assert!(!serde_json::to_string(&Event::empty()).unwrap().contains("resumed"));
        assert_eq!(RESUMED_MAX, 50);
    }

    #[test]
    fn single_file_is_a_pace_and_a_failed_start_says_why() {
        let line = r#"{"type":"resume-queue","state":"running","pace":"single","entries":[{"microspace":"a","stamp":"s","why":"mid-turn","state":"failed","detail":"no such conversation"},{"microspace":"b","stamp":"t","why":"mid-turn","state":"starting"}]}"#;
        let event: Event = serde_json::from_str(line).unwrap();
        let Event::ResumeQueue { pace, entries, .. } = &event else { panic!() };
        assert_eq!(*pace, Some(Pace::Single));
        assert_eq!((entries[0].state, entries[0].detail.as_deref(), entries[1].detail.as_deref()), (EntryState::Failed, Some("no such conversation"), None));
        assert_eq!(serde_json::to_string(&event).unwrap(), line);
        let newer: Event = serde_json::from_str(r#"{"type":"resume-queue","pace":"crawl","entries":[]}"#).unwrap();
        assert!(matches!(newer, Event::ResumeQueue { pace: Some(Pace::Other), .. }));
    }

    #[test]
    fn a_bare_queue_is_running_and_empty_and_what_a_newer_harness_adds_is_tolerated() {
        let line = r#"{"type":"resume-queue","state":"running","entries":[]}"#;
        assert_eq!(serde_json::from_str::<Event>(line).unwrap(), Event::empty());
        assert_eq!(serde_json::to_string(&Event::empty()).unwrap(), line);
        assert_eq!(serde_json::from_str::<Event>(r#"{"type":"resume-queue"}"#).unwrap(), Event::empty());
        assert_eq!(serde_json::from_str::<Event>(r#"{"type":"resume-delta","entries":[]}"#).unwrap(), Event::Unknown);
        // a state, a why, an entry state and a reason this build doesn't know read as the catch-alls
        let newer = r#"{"type":"resume-queue","state":"draining","extra":1,"entries":[{"microspace":"a","stamp":"s","why":"cron","state":"done","reason":"moon"}]}"#;
        let Event::ResumeQueue { state, entries, .. } = serde_json::from_str(newer).unwrap() else { panic!() };
        assert_eq!(state, QueueState::Unknown);
        assert_eq!((entries[0].why, entries[0].state, entries[0].reason), (Why::Other, EntryState::Unknown, Some(HoldReason::Other)));
    }

    #[test]
    fn the_names_are_the_documented_ones() {
        let names = |v: Vec<String>| v.join(" ");
        let s = |x: &dyn erased::Name| x.name();
        assert_eq!((s(&Pace::Single), s(&Pace::Paced)), ("single".to_string(), "paced".to_string()));
        assert_eq!(names([QueueState::Running, QueueState::Paused, QueueState::Held].iter().map(|x| s(x)).collect()), "running paused held");
        assert_eq!(names([Why::MidTurn, Why::Standing, Why::Limited, Why::Shells, Why::Open].iter().map(|x| s(x)).collect()), "mid-turn standing limited shells open");
        let open: Entry = serde_json::from_str(r#"{"microspace":"a","stamp":"s","why":"open"}"#).unwrap();
        assert_eq!(open.why, Why::Open);
        let newer: Entry = serde_json::from_str(r#"{"microspace":"a","stamp":"s","why":"from-the-future"}"#).unwrap();
        assert_eq!(newer.why, Why::Other);
        assert_eq!(names([EntryState::Queued, EntryState::Starting, EntryState::Held, EntryState::Skipped, EntryState::Failed].iter().map(|x| s(x)).collect()), "queued starting held skipped failed");
        let reasons = [HoldReason::Ask, HoldReason::Rejected, HoldReason::Credit, HoldReason::Load, HoldReason::Cap, HoldReason::Age, HoldReason::CrashLoop, HoldReason::Locked, HoldReason::LinkedFolder, HoldReason::Pacer];
        assert_eq!(names(reasons.iter().map(|x| s(x)).collect()), "ask rejected credit load cap age crash-loop locked linked-folder pacer");
    }

    #[test]
    fn a_pacer_hold_decodes_and_an_older_reader_would_read_it_as_other() {
        let line = r#"{"type":"resume-queue","state":"held","reason":"pacer","entries":[{"microspace":"a","stamp":"s","why":"standing","state":"queued"}]}"#;
        match serde_json::from_str::<Event>(line).unwrap() {
            Event::ResumeQueue { state, reason, entries, .. } => {
                assert_eq!((state, reason), (QueueState::Held, Some(HoldReason::Pacer)));
                assert_eq!(entries[0].state, EntryState::Queued);
            }
            other => panic!("{other:?}"),
        }
        // an older build's copy of the enum, with no `pacer`, falls to its catch-all
        #[derive(serde::Deserialize, Debug, PartialEq)]
        #[serde(rename_all = "kebab-case")]
        enum Older {
            Ask,
            #[serde(other)]
            Other,
        }
        assert_eq!(serde_json::from_str::<Older>("\"pacer\"").unwrap(), Older::Other);
        assert_eq!(serde_json::from_str::<Older>("\"ask\"").unwrap(), Older::Ask);
    }

    /// the wire name of a unit variant
    mod erased {
        pub trait Name {
            fn name(&self) -> String;
        }
        impl<T: serde::Serialize> Name for T {
            fn name(&self) -> String {
                serde_json::to_value(self).unwrap().as_str().unwrap().to_string()
            }
        }
    }

    #[test]
    fn the_three_requests_and_what_a_skip_takes() {
        let ok = [
            (r#"{"type":"resume-pause"}"#, Input::Pause),
            (r#"{"type":"resume-go"}"#, Input::Go(Go::Queue)),
            (r#"{"type":"resume-go","microspace":"a","stamp":"s"}"#, Input::Go(Go::One(Target::new("a", "s")))),
            (r#"{"type":"resume-go","all":true}"#, Input::Go(Go::All)),
            (r#"{"type":"resume-skip","all":true}"#, Input::Skip(Skip::All)),
            (r#"{"type":"resume-skip","microspace":"a","stamp":"s"}"#, Input::Skip(Skip::One(Target::new("a", "s")))),
        ];
        for (line, input) in ok {
            assert_eq!(serde_json::from_str::<Input>(line).unwrap(), input, "{line}");
            assert_eq!(serde_json::to_string(&input).unwrap(), line);
        }
        let refused = [
            r#"{"type":"resume-skip"}"#,
            r#"{"type":"resume-skip","all":false}"#,
            r#"{"type":"resume-skip","microspace":"a"}"#,
            r#"{"type":"resume-skip","stamp":"s"}"#,
            r#"{"type":"resume-skip","microspace":"a","stamp":"s","all":true}"#,
            r#"{"type":"resume-skip","all":1}"#,
            r#"{"type":"resume-go","microspace":"a"}"#,
            r#"{"type":"resume-go","stamp":"s"}"#,
            r#"{"type":"resume-go","microspace":"a","stamp":"s","all":true}"#,
            r#"{"type":"resume-go","all":1}"#,
            r#"{"type":"resume-cancel"}"#,
            r#"{"microspace":"a","stamp":"s"}"#,
        ];
        for line in refused {
            assert!(serde_json::from_str::<Input>(line).is_err(), "{line}");
        }
        // an explicit all:false beside a conversation is that conversation; a field a newer front end adds is ignored
        for line in [r#"{"type":"resume-skip","microspace":"a","stamp":"s","all":false}"#, r#"{"type":"resume-skip","microspace":"a","stamp":"s","extra":1}"#, r#"{"type":"resume-go","extra":1}"#] {
            assert!(serde_json::from_str::<Input>(line).is_ok(), "{line}");
        }
        // all:false alone is a bare go, and a go with all:false beside a conversation is that conversation
        assert_eq!(serde_json::from_str::<Input>(r#"{"type":"resume-go","all":false}"#).unwrap(), Input::Go(Go::Queue));
        assert_eq!(serde_json::from_str::<Input>(r#"{"type":"resume-go","microspace":"a","stamp":"s","all":false}"#).unwrap(), Input::Go(Go::One(Target::new("a", "s"))));
    }

    #[test]
    fn a_remembered_agent_reads_leniently_and_leaves_out_what_is_absent() {
        let line = r#"{"microspace":"_common/fx-microprotocol","stamp":"2026-11-19-101500+1100","state":"working","changed":"2026-11-20 09:09:00+11:00"}"#;
        let agent: RememberedAgent = serde_json::from_str(line).unwrap();
        assert_eq!((agent.state, agent.stopped, agent.cuts), (AgentState::Working, false, 0));
        assert_eq!(serde_json::to_string(&agent).unwrap(), line);
        let stopped: RememberedAgent = serde_json::from_str(r#"{"microspace":"a","stamp":"s","stopped":true}"#).unwrap();
        assert_eq!((stopped.state, stopped.changed.as_deref(), stopped.stopped), (AgentState::Unknown, None, true));
        assert!(serde_json::to_string(&stopped).unwrap().contains(r#""stopped":true"#));
        // cuts is counted by the harness, and left out when 0
        let cut: RememberedAgent = serde_json::from_str(r#"{"microspace":"a","stamp":"s","state":"working","cuts":2}"#).unwrap();
        assert_eq!(cut.cuts, 2);
        assert!(serde_json::to_string(&cut).unwrap().ends_with(r#""cuts":2}"#));
        // the lines the human queued ride along, in order, and an older file reads as none
        assert!(agent.queued.is_empty() && !serde_json::to_string(&agent).unwrap().contains("queued"));
        let queued: RememberedAgent = serde_json::from_str(r#"{"microspace":"a","stamp":"s","state":"working","queued":["one","two\nlines"]}"#).unwrap();
        assert_eq!(queued.queued, ["one", "two\nlines"]);
        assert!(serde_json::to_string(&queued).unwrap().ends_with(r#""queued":["one","two\nlines"]}"#));
    }

    #[test]
    fn the_resume_note_reads_as_the_design_has_it() {
        let calls = ["git-push".to_string(), "fx-macromail send (run-shell)".to_string()];
        assert_eq!(
            resumed_note("FXMacroscope was relaunched", "09:09:41+11:00", &calls),
            "[resumed: FXMacroscope was relaunched at 09:09:41+11:00; your turn was cut off. Calls with unknown effect: git-push, fx-macromail send (run-shell). Check what they did before repeating them, then carry on with what you were doing.]"
        );
        let none = resumed_note("the harness was restarted", "09:09:41+11:00", &[]);
        assert_eq!(none, "[resumed: the harness was restarted at 09:09:41+11:00; your turn was cut off. No call was running. Carry on with what you were doing.]");
        assert!(none.starts_with(RESUMED_NOTE_PREFIX));
    }

    #[test]
    fn the_turn_ending_notices_are_told_from_the_informational_ones() {
        for text in [
            "[interrupted]",
            "[api error: 500]",
            "[the model's reply was cut off mid-tool-call (x) --- not saved, retry]",
            "[the model produced no content: empty]",
            "[claude: You've hit your session limit]",
            "[claude: error_max_turns]",
            "[claude: log in again with `claude auth login` in a terminal]",
            "[claude ended the turn without a reply --- send a message to nudge it on]",
            "[claude exited mid-turn]",
            "[rate limit: rejected (five_hour)]",
            "[core: the core failed]",
        ] {
            assert!(is_turn_ending_notice(text), "{text}");
        }
        for text in [
            "[claude: the refresh failed: no network]",
            "[claude: the login is about to expire --- refreshing it outside the sandbox]",
            "[claude: the login expired --- refreshing it outside the sandbox]",
            "[claude: Claude Code no longer has this conversation's session (its working directory moved)]",
            "[claude: it wrote a tool call as text --- this turn has no tools; restart the session if it writes tool calls as text]",
            "[rate limit: allowed_warning (five_hour)]",
            "[no response from the model (m) --- retrying]",
            "[compacted: 1 -> 2 tokens]",
            "[resumed: FXMacroscope was relaunched at 09:09:41+11:00; your turn was cut off.]",
            "Compacting...",
            "",
        ] {
            assert!(!is_turn_ending_notice(text), "{text}");
        }
    }

    #[test]
    fn the_provider_and_its_usage_limits_round_trip_and_stay_off_the_wire_when_unknown() {
        let both = r#"{"microspace":"a","stamp":"s","provider":"anthropic-opus","usage_limits":true}"#;
        let agent: RememberedAgent = serde_json::from_str(both).unwrap();
        assert_eq!((agent.provider.as_deref(), agent.usage_limits), (Some("anthropic-opus"), Some(true)));
        assert_eq!(serde_json::from_str::<RememberedAgent>(&serde_json::to_string(&agent).unwrap()).unwrap(), agent);
        let api: RememberedAgent = serde_json::from_str(r#"{"microspace":"a","stamp":"s","provider":"anthropic2","usage_limits":false}"#).unwrap();
        assert_eq!(api.usage_limits, Some(false));
        // an older file has neither, and neither is written back
        let old: RememberedAgent = serde_json::from_str(r#"{"microspace":"a","stamp":"s"}"#).unwrap();
        assert_eq!((old.provider.clone(), old.usage_limits), (None, None));
        let text = serde_json::to_string(&old).unwrap();
        assert!(!text.contains("provider") && !text.contains("usage_limits"), "{text}");
    }

    #[test]
    fn shells_ride_the_entry_and_the_book_and_stay_off_the_wire_when_empty() {
        let agent: RememberedAgent = serde_json::from_str(r#"{"microspace":"a","stamp":"s"}"#).unwrap();
        assert!(agent.shells.is_empty() && !serde_json::to_string(&agent).unwrap().contains("shells"));
        let wire = r#"{"microspace":"a","stamp":"s","shells":[{"label":"now-wave","cwd":"/w","command":"sleep 9"}]}"#;
        let agent: RememberedAgent = serde_json::from_str(wire).unwrap();
        assert_eq!(agent.shells, vec![RememberedShell { label: "now-wave".into(), cwd: "/w".into(), command: "sleep 9".into() }]);
        assert_eq!(serde_json::from_str::<RememberedAgent>(&serde_json::to_string(&agent).unwrap()).unwrap(), agent);
        let entry: Entry = serde_json::from_str(r#"{"microspace":"a","stamp":"s","why":"shells","shells":["now-wave"]}"#).unwrap();
        assert_eq!((entry.why, entry.shells), (Why::Shells, vec!["now-wave".to_string()]));
        let old: Entry = serde_json::from_str(r#"{"microspace":"a","stamp":"s","why":"later-reason"}"#).unwrap();
        assert_eq!(old.why, Why::Other);
    }

    #[test]
    fn the_shells_note_names_each_label_and_command_and_front_ends_show_it() {
        let shells = [
            RememberedShell { label: "now-wave".into(), cwd: "/w".into(), command: "while true; do\nsleep 300; done".into() },
            RememberedShell { label: "b".into(), cwd: "/w".into(), command: "make".into() },
        ];
        let note = shells_resumed_note(&shells);
        assert_eq!(note, "[shells resumed: now-wave (while true; do sleep 300; done); b (make)]");
        assert_eq!(crate::context::notes(&format!("hi\n{note}\n[cwd: $/]")), vec![note]);
    }
}

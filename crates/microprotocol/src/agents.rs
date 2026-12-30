//! Agents starting agents (docs/agent-starting.md; the design is
//! fx-agents-arch's `docs/agent-starting-design.md`): the vocabulary of the
//! `start-agent` and `list-agents` lines MICA writes to its macro harness and
//! the answers it reads back, matched by `req`; and the fields the harness
//! protocol's agent `start` payload and session summary gain.
//!
//! - the lines themselves are `ui_events::Event::{StartAgent, ListAgents}` and
//!   `ui_events::Request::{AgentStarted, StartRefused, Agents}`
//! - the feature name and the line origin are `ui_events::HARNESS_FEATURE_START_AGENT`
//!   and `ui_events::ORIGIN_AGENT`
//! - everything here is additive: an optional field is left out when absent, a
//!   name this build doesn't know reads as the `Other` or `Unknown` of its type

use serde::{Deserialize, Serialize};

/// the human's marker: the `starter` and `by` value for the human, as against an agent's address
/// (the docs say "the human's marker" and point here)
pub const STARTER_FELIX: &str = "felix";

/// (since v8.20.0) what an agent is for, as its starter says: an open name
/// (`engineer`, `designer`, `leadarch`), the name of a `roles/<role>/` folder at each level
/// - on the wire it is the bare string, as the four fixed values were, so today's lines are unchanged
/// - the old values `coding`, `design` and `review` are names now, with no folder unless one is made
/// - an older build reads a name it doesn't know as `other` (its `Role` was an enum with a catch-all)
/// - the name is not checked here: [`Role::is_folder_name`] says whether it can name a folder
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Role(String);

impl Role {
    /// the name of the catch-all role, and the default
    pub const OTHER: &'static str = "other";

    pub fn new(name: impl Into<String>) -> Role {
        Role(name.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// is it `other`: any other job
    pub fn is_other(&self) -> bool {
        self.0 == Role::OTHER
    }

    /// can it name a `roles/<role>/` folder (`microprotocol_util::roots::is_role_name`)
    pub fn is_folder_name(&self) -> bool {
        microprotocol_util::roots::is_role_name(&self.0)
    }
}

impl Default for Role {
    fn default() -> Role {
        Role::new(Role::OTHER)
    }
}

impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for Role {
    fn from(name: &str) -> Role {
        Role::new(name)
    }
}

impl From<String> for Role {
    fn from(name: String) -> Role {
        Role(name)
    }
}

/// what an agent is doing, as the harness reports it
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AgentState {
    Working,
    Idle,
    /// at a question for the human
    Waiting,
    /// at an approval gate
    Approval,
    Paused,
    /// (since v6.6.0) a usage limit has stopped it (the `limit` event): it is at
    /// its prompt, sends nothing, and waits for the limit to lift. An open
    /// approval or question still decides first. A build older than this reads
    /// it as `unknown`
    Limited,
    /// an agent the harness doesn't run (one in a terminal), and a state this
    /// build doesn't know
    #[default]
    #[serde(other)]
    Unknown,
}

/// (since v7.13.0, docs/agent-status.md) the Level 3 state of an agent, worked out by the harness
/// and sent as `status`: the apps draw it. A token this build doesn't know reads as `Unknown`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AgentStatus {
    Exiting,
    Restarting,
    Starting,
    NeedsApproval,
    HasQuestion,
    StopsAfterTurn,
    /// (since v7.15.0) a compaction runs; the `title` line's `step` says so
    Compacting,
    /// shown as "Tool running": sent while any tool call runs (the token is unchanged)
    WaitingOnWorker,
    WaitingOnAi,
    ActiveElsewhere,
    Failed,
    StoppedHasMail,
    Stopped,
    PausedTillReset,
    PausedForCredit,
    PausedByPacer,
    Asleep,
    Idle,
    Exited,
    Inactive,
    /// a token this build doesn't know
    #[default]
    #[serde(other)]
    Unknown,
}

impl AgentStatus {
    /// the Level 3 name, as scopekit shows it
    pub fn name(self) -> &'static str {
        match self {
            AgentStatus::Exiting => "Exiting",
            AgentStatus::Restarting => "Restarting",
            AgentStatus::Starting => "Starting",
            AgentStatus::NeedsApproval => "Needs approval",
            AgentStatus::HasQuestion => "Has a question",
            AgentStatus::StopsAfterTurn => "Stopping after turn",
            AgentStatus::Compacting => "Compacting",
            AgentStatus::WaitingOnWorker => "Tool running",
            AgentStatus::WaitingOnAi => "Waiting on AI",
            AgentStatus::ActiveElsewhere => "Active elsewhere",
            AgentStatus::Failed => "Failed",
            AgentStatus::StoppedHasMail => "Stopped (has mail)",
            AgentStatus::Stopped => "Stopped",
            AgentStatus::PausedTillReset => "Paused till reset",
            AgentStatus::PausedForCredit => "Paused for credit",
            AgentStatus::PausedByPacer => "Paused by pacer",
            AgentStatus::Asleep => "Asleep",
            AgentStatus::Idle => "Idle",
            AgentStatus::Exited => "Exited",
            AgentStatus::Inactive => "Inactive",
            AgentStatus::Unknown => "Unknown",
        }
    }
}

/// why a `start-agent` was refused (`start-refused`'s `reason`)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StartRefusal {
    /// the microspace has its cap of active agents already: the answer lists
    /// them, so the work can go to one by macromail
    MicrospaceFull,
    /// an agent has that name, or one whose slug is the same
    NameTaken,
    /// the provider didn't resolve; `detail` has MICA's text
    BadProvider,
    /// the model didn't resolve; `detail` has MICA's text
    BadModel,
    /// the microspace is not in the window's macrospace, or the code names none
    UnknownMicrospace,
    /// this harness doesn't offer the start (`harness` line without the
    /// feature), or not to this kind of session
    NotOffered,
    /// (since 093432) a Red Alert is on, so no agent starts (docs/red-alert.md)
    RedAlert,
    /// the config didn't load (a clash, a bad file); `detail` has MICA's text
    BadConfig,
    /// a reason this build doesn't know
    #[serde(other)]
    Other,
}

impl StartRefusal {
    /// the exit code MICA ends with when a start fails for this reason, and `None` for a reason MICA
    /// does not exit with. 78 is `EX_CONFIG` of `sysexits.h`; MICA's own 1 and 2 are left alone
    pub fn exit_code(self) -> Option<i32> {
        match self {
            StartRefusal::BadConfig => Some(78),
            StartRefusal::BadProvider => Some(79),
            StartRefusal::BadModel => Some(80),
            StartRefusal::NameTaken => Some(81),
            _ => None,
        }
    }

    /// the reason an exit code names; `None` for any other code, and the reader falls back to MICA's words
    pub fn from_exit_code(code: i32) -> Option<StartRefusal> {
        [StartRefusal::BadConfig, StartRefusal::BadProvider, StartRefusal::BadModel, StartRefusal::NameTaken]
            .into_iter()
            .find(|reason| reason.exit_code() == Some(code))
    }
}

/// one agent, as `agents` and `start-refused` list it. `agents` lists the agents with no
/// session too: every such entry carries `state` `unknown`, along with an off status
/// (`inactive`, `exited`, `stopped`, `stopped-has-mail`, `failed` or `active-elsewhere`)
/// (docs/agent-starting.md)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentEntry {
    /// the conversation's name
    pub name: String,
    /// `CODE/NAME`, the macromail address
    pub address: String,
    /// who started it: an agent's address, or the human's marker ([`STARTER_FELIX`]). Kept by code and stamp
    /// in `meta.json`, so a rename of the starter shows here as its new name
    #[serde(default)]
    pub starter: String,
    #[serde(default)]
    pub role: Role,
    /// as the session summary's `provider` has it: `<provider>/<model name>`,
    /// or a shorthand (omitted when empty)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub provider: String,
    /// (since v6.8.0) the tier the agent pins, when it pins one (`large`): for
    /// `claude-code/opus (large)`; omitted otherwise (docs/model-tiers.md)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    #[serde(default)]
    pub state: AgentState,
    /// when it started, `2026-11-19 14:30:00+11:00`; known only for the
    /// harness's own sessions, omitted otherwise
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<String>,
    /// set for an active file agent (the MICA behind an open editor or
    /// viewer): the file's path, relative to its microspace. Omitted for a
    /// folder agent. A file agent is listed but not counted towards the cap
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// (since v6.23.0) with the `limited` state, what stopped it and when it lifts, as
    /// `SummaryFields::limit` has it (`kind`, `resets_at`, `account`); omitted when the
    /// agent is not limited, and an older reader ignores it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<crate::limits::LimitSummary>,
    /// (since v7.1.0) a stop after the turn is asked of the agent or has taken hold, as
    /// `SummaryFields::stop` has it; omitted when there is none, and an older reader ignores it
    /// (docs/agent-stop.md)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<Stop>,
    /// (since v7.13.0) the agent's Level 3 state, as `SummaryFields::status` has it; omitted by
    /// an older harness (docs/agent-status.md)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<AgentStatus>,
}

/// (since v7.1.0, docs/agent-stop.md) how far a stop after the turn has got
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StopState {
    /// asked, and the agent's turn is still running
    Pending,
    /// the turn has ended and the agent takes no more lines until a `carry-on`, or a line the human types
    Stopped,
    /// a state this build doesn't know
    #[default]
    #[serde(other)]
    Other,
}

/// (since v7.1.0, docs/agent-stop.md) the stop on an agent: absent when there is none. It is not an
/// `AgentState`, so an older app shows a stopped agent as idle
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stop {
    #[serde(default)]
    pub state: StopState,
    /// who asked: the human's marker ([`STARTER_FELIX`]), or the starter's form `<address>/<stamp>`; the macro harness sets it from
    /// the requesting session, never from a request field
    #[serde(default)]
    pub by: String,
    /// when it was asked, `2026-11-29 15:04:05+11:00`
    #[serde(default)]
    pub at: String,
    /// (since 093432) why: `""` for a stop the human or an agent asked, `red-alert` for one a Red
    /// Alert made; "let all go" lifts only the `red-alert` ones (docs/red-alert.md)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cause: String,
}

/// the `cause` of a stop a Red Alert made
pub const STOP_CAUSE_RED_ALERT: &str = "red-alert";

/// the harness protocol line `{"type":"stop-after-turn","agent":"arch/engineer"}`, a client to the macro
/// harness: stop `agent` once its current tool call ends. It has no answer: the `stop` of the agent's summary
/// follows. A MICA's `ui_events::Event::StopAfterTurn` is answered
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "stop-after-turn")]
pub struct StopAfterTurn {
    pub agent: String,
}

/// the harness protocol line `{"type":"carry-on","agent":"arch/engineer"}`, a client to the macro
/// harness: lift `agent`'s stop. Unanswered, as [`StopAfterTurn`]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "carry-on")]
pub struct CarryOn {
    pub agent: String,
}

/// the inbound `harness` line's `features`: the macro harness takes `stop-after-turn` and `carry-on`
/// from a MICA (`ui_events::Event::{StopAfterTurn, CarryOn}`) and answers them
/// (`ui_events::Request::StopAnswer`); a MICA that was not offered it offers no stop tools
pub const HARNESS_FEATURE_AGENT_STOP: &str = "agent-stop";

/// (since 093432) the inbound `harness` line's `features`: the macro harness takes `red-alert`
/// (`ui_events::Event::RedAlert`, `declare` only) from a MICA and answers it
/// (`ui_events::Request::StopAnswer`); docs/red-alert.md
pub const HARNESS_FEATURE_RED_ALERT: &str = "red-alert";

/// the inbound `harness` line's `features`: the macro harness takes `agent-command` from a MICA
/// (`ui_events::Event::AgentCommand`) and answers it (`ui_events::Request::AgentCommandResult`); a
/// MICA that was not offered it offers no `send-command` tool (docs/agent-command.md)
pub const HARNESS_FEATURE_AGENT_COMMAND: &str = "agent-command";

/// the feature a MICA offers in its own `harness` line when it can be the target of a sent command:
/// its holds let one through, so the macro harness may send it one (docs/agent-command.md)
pub const HARNESS_FEATURE_AGENT_COMMAND_TARGET: &str = "agent-command-target";

/// which slash command a sent [`Command`] is: a small fixed set, so no other text reaches a harness
/// this way
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CommandKind {
    /// `/provider NAME`
    Provider,
    /// `/model NAME`
    Model,
    /// `/tier NAME`
    Tier,
    /// a command this build doesn't know: the macro harness refuses it
    #[default]
    #[serde(other)]
    Other,
}

impl CommandKind {
    /// the slash command's word, `provider`; `None` for `Other`
    pub fn word(self) -> Option<&'static str> {
        match self {
            CommandKind::Provider => Some("provider"),
            CommandKind::Model => Some("model"),
            CommandKind::Tier => Some("tier"),
            CommandKind::Other => None,
        }
    }
}

/// the name that takes the pins off, as typed (`/provider default`)
pub const COMMAND_DEFAULT: &str = "default";

/// a slash command one agent sends another: `{"kind":"provider","name":"anthropic-sonnet"}`
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Command {
    #[serde(default)]
    pub kind: CommandKind,
    /// a provider, model or tier name, or `default`
    #[serde(default)]
    pub name: String,
}

impl Command {
    /// the line a harness runs, `/provider anthropic-sonnet`; `None` for a kind this build doesn't
    /// know, or a name that is empty or has anything but visible ASCII in it (one word, so nothing
    /// else can ride the line, and no invisible character can spoof a notice)
    pub fn line(&self) -> Option<String> {
        let word = self.kind.word()?;
        let ok = !self.name.is_empty() && self.name.chars().all(|c| c.is_ascii_graphic());
        ok.then(|| format!("/{word} {}", self.name))
    }
}

/// what became of one agent in an `agent-command`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CommandOutcome {
    /// the line is held for the agent's next prompt
    Sent,
    /// no session runs the agent: nothing was sent
    NotActive,
    /// another macro harness holds it
    NotHere,
    /// its harness doesn't offer `agent-command-target`: nothing was sent
    TooOld,
    /// refused for this agent; `detail` says why
    Refused,
    /// an outcome this build doesn't know
    #[default]
    #[serde(other)]
    Other,
}

/// one agent's outcome in an `agent-command-result`
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandResult {
    /// the agent's `CODE/NAME` address
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub outcome: CommandOutcome,
    /// a line for a person or the model; left out when empty
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

/// the fields a harness protocol `start` of kind `agent` gains in its
/// `payload`, all optional, left out when absent. maha applies them as launch
/// flags (`--name`, the pin, `--starter`, `--role`) and sends `task` as the
/// new agent's first `line`, with the origin `agent`
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartFields {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// the new conversation's name, and so its `CODE/NAME`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// who started it: an agent's address; absent for the human's own start
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// the first message
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// (since v6.8.0) the tier the new agent pins (docs/model-tiers.md): with it
    /// the harness passes `--tier` and drops `provider` and `model`, so the
    /// agent follows a switch of the default provider; an older harness
    /// ignores it and pins the pair
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    /// (since v6.8.0) the new agent's home, in the form of `cwd`; the harness
    /// passes `--home` and validates it as it validates a `cwd` (inside the
    /// microspace, a directory) (docs/agent-home.md)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
    /// (since v8.9.0, docs/agent-packages.md "Starting on a file") the file the new agent is
    /// attached to, relative to the microspace, `/`-separated; the harness passes `--file`, and
    /// makes a new package beside the file. Sent together with `view` (MICA refuses one alone); an older
    /// harness ignores it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// (since v8.9.0) how the file opens: `editor` or `viewer` (`file_session::View`; `--view`);
    /// sent together with `file`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
}

/// the fields a harness protocol session summary (a folder agent's) gains,
/// both optional and left out when absent
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryFields {
    /// who started the agent: an agent's address, or the human's marker ([`STARTER_FELIX`])
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// (since v6.5.0) the agent is starred: sent only when true, and never
    /// `false` (absent is not starred), as in `meta.json` (docs/star-agents.md)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starred: bool,
    /// (since v6.6.0) with the `limited` state, what stopped it and when it lifts
    /// (the `limit` event, trimmed to what a row needs); omitted otherwise
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<crate::limits::LimitSummary>,
    /// (since v6.8.0) the agent's resolved tier, when it runs one: as
    /// `provider-changed`'s `tier`; omitted otherwise (docs/model-tiers.md)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    /// (since v6.17.0) the Claude account the agent runs on, as `provider-changed`'s
    /// `account` (the name only; docs/claude-accounts.md); omitted when it is on none
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// (since v7.17.0) the provider's name to show, as `provider-changed`'s `display_name`;
    /// omitted when unknown (docs/provider-display-names.md)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_display_name: Option<String>,
    /// (since v7.17.0) the model's whole id, as `provider-changed`'s `model`; omitted when unknown
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// (since v6.8.0) the agent's home, in the form of `cwd`, always sent (the
    /// default too), beside the `cwd` the summary has already; omitted by a
    /// harness older than the home (docs/agent-home.md)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
    /// (docs/agent-packages.md) the agent's package: its path from the
    /// microspace root, `/`-separated (`macs/engineer.agent`); omitted for an
    /// agent still in the old agent store, and by a harness older than the
    /// packages
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// (docs/agent-packages.md) a file agent whose file is gone and found
    /// nowhere: shown, started only as a lost agent, until reattached; sent
    /// only when true
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
    /// (since v8.7.0, docs/agent-packages.md "Attach and detach") the agent has a file attached:
    /// the file's name relative to the package's folder, as `agent.json`'s `about` has it
    /// (`notes.md`); omitted for an agent with no file. An older reader ignores it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// (docs/agent-packages.md) a package whose stamp another already has (a
    /// copy, not a move); sent only when true
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub copy: bool,
    /// (docs/agent-packages.md) the agent lost a name clash and has no slug:
    /// reached by its stamp alone until renamed; sent only when true
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clash: bool,
    /// (docs/agent-packages.md) a note that the agent was placed by a fallback:
    /// its package is not where it was started or migrated from, and this says
    /// from where and why; text, shown as it is (a reader treats it as
    /// untrusted: truncates it and drops control characters); omitted when it
    /// was not
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placed: Option<String>,
    /// (since v6.12.0) the agent stays awake: a sleep (the wire's `away`, shown
    /// as asleep) doesn't take it and "put idle agents to sleep" skips it; sent
    /// only when true, and never `false` (absent is not stay-awake), as in
    /// `meta.json` (docs/star-agents.md). An inactive agent has no flag to show,
    /// so the inactive listing doesn't read it
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stay_awake: bool,
    /// (since v6.13.0) the agent's workers other than its shells (they stay in
    /// `shells`, matched by `ShellInfo.worker`): those that have not ended (scheduled
    /// ones included), then those that ended in the last hour, at most 10 of the
    /// ended; omitted when there are none, and by a harness without `workers`
    /// (docs/workers.md, "The wire")
    #[deprecated(since = "7.15.0", note = "no longer sent; removed in the next major release (docs/workers.md)")]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workers: Vec<crate::worker::Worker>,
    /// (since v6.16.0) on an `idle` agent, or a `limited` one whose window limit has passed and
    /// whose try waits: its next harness-started line waits (`pace`: no free slot); never a new state word, so an older app still shows the row as idle, not ended;
    /// omitted when nothing holds it, and by a harness without the pacer (docs/pacing.md)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<crate::pacing::Held>,
    /// (since the emergency provider) the agent runs on the emergency provider now (it is switched,
    /// docs/emergency-provider.md): sent only when true, never `false`
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub emergency: bool,
    /// (since the emergency provider) the emergency provider the agent's microspace names in its
    /// config (`fireworks`), resolved per microspace; omitted when none is set
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emergency_provider: Option<String>,
    /// (since v7.13.0) the agent's Level 3 state, worked out by the harness; omitted by an
    /// older harness, when an app works it out itself (docs/agent-status.md)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<AgentStatus>,
    /// (since v7.1.0) a stop after the turn is asked of the agent or has taken hold: `state`
    /// `pending` or `stopped`, `by` who asked, `at` when; omitted when there is none, so an older
    /// reader sees an idle agent (docs/agent-stop.md)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<Stop>,
    /// (since v8.43.0) with the summary's `tool: true`, the oldest open tool call, so an app can
    /// name it and open its transcript row; omitted when no call has a valid name and id, and by
    /// an older harness (docs/agent-status.md)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_call: Option<OpenCall>,
}

/// (since v8.43.0) the oldest open tool call of an agent that shows "Tool running"
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenCall {
    /// its tool name, kebab-case (`release-gate`)
    #[serde(default)]
    pub tool: String,
    /// its call id, as the `tool-banner` carried it: the transcript row to reveal
    #[serde(default)]
    pub call: String,
    /// how many other calls are open; omitted when none
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub more: Option<u32>,
}

/// what an agent that isn't running will start with
/// (docs/starts-with.md): the provider and model its start resolves to, as the
/// config chain says today. Resolved by the harness's config code, never by a
/// front end; shown as a dimmed line (`Starts on claude-code (default) · Large (opus)`)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartsWith {
    /// the provider, as `provider-changed`'s: `claude-code`, `anthropic`
    #[serde(default)]
    pub provider: String,
    /// the model's name, as the provider knows it (`opus`)
    #[serde(default)]
    pub model: String,
    /// the tier the start resolves to or pins (`large`), when there is one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    /// the Claude account the start uses, by name only (docs/claude-accounts.md);
    /// omitted when it is on none
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

/// the longest `label` of an agent's progress, in characters (docs/agent-progress.md)
pub const LABEL_MAX: usize = 60;

/// an agent's own progress, as it set it: `done` of `total` steps, with a
/// short `label` (docs/agent-progress.md). MICA keeps it in the conversation
/// and sends it as the `agent-progress` event; the harness copies it, as it
/// is, into the agent's session summary as `progress`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentProgress {
    /// the steps finished
    pub done: u32,
    /// the steps in all (it may grow); absent for a step that can't be
    /// counted: a label only, and no bar
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u32>,
    /// what is being counted, one line, at most `LABEL_MAX` characters
    /// (omitted when empty)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// when it was last set, `2026-11-22 13:20:00+08:00`: the local offset,
    /// as `AgentEntry::started` is written
    pub at: String,
}

impl AgentProgress {
    /// how far along it is, 0 to 1: `done / total`, clamped to 1; none
    /// without a `total`, or with a `total` of 0
    pub fn fraction(&self) -> Option<f64> {
        match self.total {
            Some(total) if total > 0 => Some((f64::from(self.done) / f64::from(total)).min(1.0)),
            _ => None,
        }
    }

    /// whether every counted step is done: `done` has reached a `total` of 1
    /// or more (never with no `total`)
    pub fn finished(&self) -> bool {
        matches!(self.total, Some(total) if total > 0 && self.done >= total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progress(done: u32, total: Option<u32>) -> AgentProgress {
        AgentProgress { done, total, label: String::new(), at: "2026-11-22 13:20:00+08:00".into() }
    }

    #[test]
    fn progress_has_a_fraction_only_with_a_total_and_clamps_it() {
        assert_eq!(progress(3, Some(6)).fraction(), Some(0.5));
        assert_eq!(progress(0, Some(7)).fraction(), Some(0.0));
        assert_eq!(progress(9, Some(7)).fraction(), Some(1.0));
        assert_eq!(progress(3, None).fraction(), None);
        assert_eq!(progress(3, Some(0)).fraction(), None);
    }

    #[test]
    fn progress_is_finished_when_done_reaches_a_total() {
        assert!(progress(7, Some(7)).finished());
        assert!(progress(8, Some(7)).finished());
        assert!(!progress(6, Some(7)).finished());
        assert!(!progress(0, None).finished());
        assert!(!progress(0, Some(0)).finished());
    }

    #[test]
    fn progress_leaves_out_what_is_absent_and_reads_leniently() {
        let full = r#"{"done":3,"total":7,"label":"tests","at":"2026-11-22 13:20:00+08:00"}"#;
        let p: AgentProgress = serde_json::from_str(full).unwrap();
        assert_eq!(p, AgentProgress { done: 3, total: Some(7), label: "tests".into(), at: "2026-11-22 13:20:00+08:00".into() });
        assert_eq!(serde_json::to_string(&p).unwrap(), full);
        let bare = r#"{"done":0,"at":"2026-11-22 13:20:00+08:00"}"#;
        let p: AgentProgress = serde_json::from_str(bare).unwrap();
        assert_eq!(p, progress(0, None));
        assert_eq!(serde_json::to_string(&p).unwrap(), bare);
        // a newer sender's extra field is ignored
        assert!(serde_json::from_str::<AgentProgress>(r#"{"done":1,"at":"x","extra":true}"#).is_ok());
        // `done` and `at` are what it needs
        assert!(serde_json::from_str::<AgentProgress>(r#"{"at":"x"}"#).is_err());
        assert!(serde_json::from_str::<AgentProgress>(r#"{"done":1}"#).is_err());
        assert_eq!(LABEL_MAX, 60);
    }

    #[test]
    fn the_names_are_the_documented_ones() {
        // today's four values keep their lines
        for name in ["coding", "design", "review", "other"] {
            assert_eq!(serde_json::to_string(&Role::new(name)).unwrap(), format!("\"{name}\""));
        }
        for (state, name) in [
            (AgentState::Working, "working"),
            (AgentState::Idle, "idle"),
            (AgentState::Waiting, "waiting"),
            (AgentState::Approval, "approval"),
            (AgentState::Paused, "paused"),
            (AgentState::Limited, "limited"),
            (AgentState::Unknown, "unknown"),
        ] {
            assert_eq!(serde_json::to_string(&state).unwrap(), format!("\"{name}\""));
        }
        for (reason, name) in [
            (StartRefusal::MicrospaceFull, "microspace-full"),
            (StartRefusal::NameTaken, "name-taken"),
            (StartRefusal::BadProvider, "bad-provider"),
            (StartRefusal::BadModel, "bad-model"),
            (StartRefusal::UnknownMicrospace, "unknown-microspace"),
            (StartRefusal::NotOffered, "not-offered"),
            (StartRefusal::RedAlert, "red-alert"),
        ] {
            assert_eq!(serde_json::to_string(&reason).unwrap(), format!("\"{name}\""));
        }
    }

    #[test]
    fn bad_config_serializes_and_reads_back() {
        assert_eq!(serde_json::to_string(&StartRefusal::BadConfig).unwrap(), "\"bad-config\"");
        assert_eq!(serde_json::from_str::<StartRefusal>("\"bad-config\"").unwrap(), StartRefusal::BadConfig);
    }

    #[test]
    fn the_exit_codes_are_one_table_both_ways() {
        let table = [(StartRefusal::BadConfig, 78), (StartRefusal::BadProvider, 79), (StartRefusal::BadModel, 80), (StartRefusal::NameTaken, 81)];
        for (reason, code) in table {
            assert_eq!(reason.exit_code(), Some(code), "{reason:?}");
            assert_eq!(StartRefusal::from_exit_code(code), Some(reason), "{code}");
        }
        // reasons MICA does not exit with, and codes that name none (MICA's own 0, 1 and 2 among them)
        for reason in [StartRefusal::MicrospaceFull, StartRefusal::UnknownMicrospace, StartRefusal::NotOffered, StartRefusal::RedAlert, StartRefusal::Other] {
            assert_eq!(reason.exit_code(), None, "{reason:?}");
        }
        for code in [0, 1, 2, 77, 82, 127, 137, -1] {
            assert_eq!(StartRefusal::from_exit_code(code), None, "{code}");
        }
    }

    #[test]
    fn a_name_a_newer_build_sends_reads_as_the_catch_all() {
        assert_eq!(serde_json::from_str::<AgentState>("\"sleeping\"").unwrap(), AgentState::Unknown);
        assert_eq!(serde_json::from_str::<StartRefusal>("\"rate-limited\"").unwrap(), StartRefusal::Other);
    }

    #[test]
    fn a_role_is_an_open_name() {
        // any name reads and writes back as itself, on a line and in a struct
        for name in ["engineer", "design-reviewer", "leadarch", "planning", "coding", "other"] {
            let role: Role = serde_json::from_str(&format!("\"{name}\"")).unwrap();
            assert_eq!(role, Role::new(name));
            assert_eq!(role.as_str(), name);
            assert_eq!(role.to_string(), name);
            assert_eq!(serde_json::to_string(&role).unwrap(), format!("\"{name}\""));
        }
        assert_eq!(Role::default(), Role::new("other"));
        assert!(Role::default().is_other() && !Role::new("engineer").is_other());
        assert_eq!(Role::from("gate"), Role::from("gate".to_string()));
        // an entry and a start line carry a new name, and an entry with no role is `other`
        let entry: AgentEntry = serde_json::from_str(r#"{"name":"n","address":"mitp/n","role":"code-reviewer"}"#).unwrap();
        assert_eq!(entry.role, Role::new("code-reviewer"));
        let entry: AgentEntry = serde_json::from_str(r#"{"name":"n","address":"mitp/n"}"#).unwrap();
        assert_eq!(entry.role, Role::default());
        let fields: StartFields = serde_json::from_str(r#"{"role":"engineer"}"#).unwrap();
        assert_eq!(fields.role, Some(Role::new("engineer")));
        assert_eq!(serde_json::to_string(&fields).unwrap(), r#"{"role":"engineer"}"#);
        // only a folder name can name a roles/ folder; the wire carries anything
        assert!(Role::new("design-reviewer").is_folder_name());
        for bad in ["", "..", "a/b", "a b"] {
            assert!(!Role::new(bad).is_folder_name(), "{bad:?}");
            assert_eq!(serde_json::from_str::<Role>(&serde_json::to_string(bad).unwrap()).unwrap(), Role::new(bad));
        }
        // a number or null is no name
        assert!(serde_json::from_str::<Role>("3").is_err());
        assert!(serde_json::from_str::<Role>("null").is_err());
    }

    #[test]
    fn an_entry_reads_leniently_and_leaves_out_what_is_absent() {
        let entry: AgentEntry = serde_json::from_str(r#"{"name":"review-carplay","address":"arch/review-carplay","future":1}"#).unwrap();
        assert_eq!(entry.starter, "");
        assert_eq!(entry.role, Role::default());
        assert_eq!(entry.state, AgentState::Unknown);
        assert_eq!(
            serde_json::to_string(&entry).unwrap(),
            r#"{"name":"review-carplay","address":"arch/review-carplay","starter":"","role":"other","state":"unknown"}"#
        );
        let full = AgentEntry {
            name: "review-carplay".into(),
            address: "arch/review-carplay".into(),
            starter: "arch/arch".into(),
            role: Role::new("design-reviewer"),
            provider: "anthropic/sonnet".into(),
            tier: Some("small".into()),
            state: AgentState::Working,
            started: Some("2026-11-19 14:30:00+11:00".into()),
            file: None,
            limit: None,
            stop: None,
            status: Some(AgentStatus::WaitingOnAi),
        };
        let text = serde_json::to_string(&full).unwrap();
        assert_eq!(serde_json::from_str::<AgentEntry>(&text).unwrap(), full);
        assert!(!text.contains("\"file\""), "a folder agent has no file: {text}");
        assert!(!text.contains("\"limit\""), "an agent that is not limited has no limit: {text}");
    }

    #[test]
    fn a_status_is_a_kebab_token_that_falls_back_to_unknown_and_is_left_out_when_absent() {
        let summary: SummaryFields = serde_json::from_str(r#"{"status":"stopped-has-mail"}"#).unwrap();
        assert_eq!(summary.status, Some(AgentStatus::StoppedHasMail));
        assert_eq!(serde_json::to_string(&summary).unwrap(), r#"{"status":"stopped-has-mail"}"#);
        let odd: SummaryFields = serde_json::from_str(r#"{"status":"dozing"}"#).unwrap();
        assert_eq!(odd.status, Some(AgentStatus::Unknown));
        assert_eq!(SummaryFields::default().status, None);
        let entry: AgentEntry = serde_json::from_str(r#"{"name":"a","address":"m/a","status":"needs-approval"}"#).unwrap();
        assert_eq!(entry.status.map(AgentStatus::name), Some("Needs approval"));
        assert_eq!(AgentStatus::default(), AgentStatus::Unknown);
        assert_eq!(serde_json::to_string(&AgentStatus::WaitingOnAi).unwrap(), r#""waiting-on-ai""#);
    }

    #[test]
    fn a_command_is_one_of_a_fixed_set_and_makes_one_word_lines() {
        let cmd: Command = serde_json::from_str(r#"{"kind":"provider","name":"anthropic-sonnet"}"#).unwrap();
        assert_eq!(cmd.line().as_deref(), Some("/provider anthropic-sonnet"));
        assert_eq!(Command { kind: CommandKind::Model, name: COMMAND_DEFAULT.into() }.line().as_deref(), Some("/model default"));
        assert_eq!(Command { kind: CommandKind::Tier, name: "large".into() }.line().as_deref(), Some("/tier large"));
        // a kind this build doesn't know, an empty name, and anything that is not one word make no line
        let odd: Command = serde_json::from_str(r#"{"kind":"emergency-on","name":"x"}"#).unwrap();
        assert_eq!((odd.kind, odd.line()), (CommandKind::Other, None));
        assert_eq!(Command { kind: CommandKind::Tier, name: String::new() }.line(), None);
        for bad in ["a b", "a\nb", "a\tb", "/x y", "a\u{200b}b", "a\u{202e}b", "é"] {
            assert_eq!(Command { kind: CommandKind::Provider, name: bad.into() }.line(), None, "{bad:?}");
        }
        assert_eq!(serde_json::to_string(&Command { kind: CommandKind::Model, name: "m".into() }).unwrap(), r#"{"kind":"model","name":"m"}"#);
    }

    #[test]
    fn a_command_result_reads_leniently_and_leaves_out_an_empty_detail() {
        let result: CommandResult = serde_json::from_str(r#"{"agent":"m/a","outcome":"too-old"}"#).unwrap();
        assert_eq!(result.outcome, CommandOutcome::TooOld);
        assert_eq!(serde_json::to_string(&result).unwrap(), r#"{"agent":"m/a","outcome":"too-old"}"#);
        for (word, outcome) in [("sent", CommandOutcome::Sent), ("not-active", CommandOutcome::NotActive), ("not-here", CommandOutcome::NotHere), ("refused", CommandOutcome::Refused), ("future", CommandOutcome::Other)] {
            let r: CommandResult = serde_json::from_str(&format!(r#"{{"agent":"m/a","outcome":"{word}"}}"#)).unwrap();
            assert_eq!(r.outcome, outcome, "{word}");
        }
    }

    #[test]
    fn a_stops_cause_round_trips_and_an_empty_one_is_left_out() {
        let text = r#"{"state":"stopped","by":"felix","at":"2026-12-22 20:00:00+11:00","cause":"red-alert"}"#;
        let stop: Stop = serde_json::from_str(text).unwrap();
        assert_eq!(stop.cause, STOP_CAUSE_RED_ALERT);
        assert_eq!(serde_json::to_string(&stop).unwrap(), text);
        let old: Stop = serde_json::from_str(r#"{"state":"stopped","by":"felix","at":"x"}"#).unwrap();
        assert_eq!(old.cause, "");
        assert_eq!(serde_json::to_string(&old).unwrap(), r#"{"state":"stopped","by":"felix","at":"x"}"#);
    }

    #[test]
    fn a_stop_is_sent_only_when_there_is_one_and_reads_leniently() {
        assert_eq!(serde_json::to_string(&SummaryFields::default()).unwrap(), "{}");
        let text = r#"{"stop":{"state":"stopped","by":"felix","at":"2026-11-29 15:04:05+11:00"}}"#;
        let summary: SummaryFields = serde_json::from_str(text).unwrap();
        let stop = summary.stop.clone().expect("stop");
        assert_eq!((stop.state, stop.by.as_str()), (StopState::Stopped, "felix"));
        assert_eq!(serde_json::to_string(&summary).unwrap(), text);
        let odd: SummaryFields = serde_json::from_str(r#"{"stop":{"state":"paused-ish","future":1}}"#).unwrap();
        assert_eq!(odd.stop, Some(Stop { state: StopState::Other, by: String::new(), at: String::new(), cause: String::new() }));
        let entry: AgentEntry = serde_json::from_str(r#"{"name":"a","address":"m/a","state":"idle","stop":{"state":"pending","by":"m/b/20261129-1","at":"x"}}"#).unwrap();
        assert_eq!(entry.stop.unwrap().state, StopState::Pending);
        assert_eq!(serde_json::from_str::<StopAfterTurn>(r#"{"type":"stop-after-turn","agent":"m/a"}"#).unwrap().agent, "m/a");
        assert_eq!(serde_json::to_string(&CarryOn { agent: "m/a".into() }).unwrap(), r#"{"type":"carry-on","agent":"m/a"}"#);
    }

    #[test]
    fn a_limited_entry_carries_its_limit_and_an_older_entry_has_none() {
        let text = r#"{"name":"a","address":"m/a","starter":"","role":"other","state":"limited","limit":{"kind":"window","resets_at":1795000000,"account":"work"}}"#;
        let entry: AgentEntry = serde_json::from_str(text).unwrap();
        let limit = entry.limit.as_ref().expect("limit");
        assert_eq!(limit.resets_at, Some(1795000000));
        assert_eq!(limit.account.as_deref(), Some("work"));
        assert_eq!(serde_json::to_string(&entry).unwrap(), text);
        let older: AgentEntry = serde_json::from_str(r#"{"name":"a","address":"m/a"}"#).unwrap();
        assert_eq!(older.limit, None);
    }

    #[test]
    fn a_file_agents_entry_names_its_file_and_an_older_entry_has_none() {
        let text = r#"{"name":"notes","address":"mitp/notes","starter":"","role":"other","state":"idle","file":"docs/notes.md"}"#;
        let entry: AgentEntry = serde_json::from_str(text).unwrap();
        assert_eq!(entry.file.as_deref(), Some("docs/notes.md"));
        assert_eq!(serde_json::to_string(&entry).unwrap(), text);
        let older: AgentEntry = serde_json::from_str(r#"{"name":"a","address":"m/a"}"#).unwrap();
        assert_eq!(older.file, None);
    }

    #[test]
    fn the_start_and_summary_fields_are_optional_and_left_out_when_absent() {
        assert_eq!(serde_json::to_string(&StartFields::default()).unwrap(), "{}");
        assert_eq!(serde_json::to_string(&SummaryFields::default()).unwrap(), "{}");
        let fields = StartFields {
            provider: Some("anthropic".into()),
            model: Some("sonnet".into()),
            name: Some("review-carplay".into()),
            starter: Some("arch/arch".into()),
            role: Some(Role::new("code-reviewer")),
            task: Some("review the CarPlay design".into()),
            tier: Some("large".into()),
            home: Some("tools/fx-x".into()),
            file: Some("docs/notes.md".into()),
            view: Some("viewer".into()),
        };
        let text = serde_json::to_string(&fields).unwrap();
        assert_eq!(serde_json::from_str::<StartFields>(&text).unwrap(), fields);
        assert_eq!(serde_json::from_str::<StartFields>("{}").unwrap(), StartFields::default());
        let summary: SummaryFields = serde_json::from_str(r#"{"starter":"felix","role":"coding","other":true}"#).unwrap();
        assert_eq!(summary, SummaryFields { starter: Some("felix".into()), role: Some(Role::new("coding")), ..SummaryFields::default() });
        // starred is sent only when true, and an older summary without it reads as not starred
        let starred: SummaryFields = serde_json::from_str(r#"{"starred":true}"#).unwrap();
        assert_eq!(serde_json::to_string(&starred).unwrap(), r#"{"starred":true}"#);
        assert!(!serde_json::from_str::<SummaryFields>(r#"{"role":"coding"}"#).unwrap().starred);
        assert_eq!(serde_json::to_string(&SummaryFields { starred: false, ..starred }).unwrap(), "{}");
        // stay_awake is the same: sent only when true, an older summary reads as not set
        let awake: SummaryFields = serde_json::from_str(r#"{"stay_awake":true}"#).unwrap();
        assert!(awake.stay_awake);
        assert_eq!(serde_json::to_string(&awake).unwrap(), r#"{"stay_awake":true}"#);
        assert!(!serde_json::from_str::<SummaryFields>(r#"{"starred":true}"#).unwrap().stay_awake);
        assert_eq!(serde_json::to_string(&SummaryFields { stay_awake: false, ..awake }).unwrap(), "{}");
    }

    #[test]
    fn starts_with_leaves_out_what_it_lacks_and_reads_a_newer_build() {
        let full = StartsWith { provider: "claude-code".into(), model: "opus".into(), tier: Some("large".into()), account: Some("work".into()) };
        let text = serde_json::to_string(&full).unwrap();
        assert_eq!(text, r#"{"provider":"claude-code","model":"opus","tier":"large","account":"work"}"#);
        assert_eq!(serde_json::from_str::<StartsWith>(&text).unwrap(), full);
        let bare = StartsWith { provider: "anthropic".into(), model: "sonnet".into(), ..StartsWith::default() };
        assert_eq!(serde_json::to_string(&bare).unwrap(), r#"{"provider":"anthropic","model":"sonnet"}"#);
        // a key from a newer build is ignored, and a missing one reads as empty
        let newer: StartsWith = serde_json::from_str(r#"{"provider":"p","model":"m","effort":"high"}"#).unwrap();
        assert_eq!(newer, StartsWith { provider: "p".into(), model: "m".into(), ..StartsWith::default() });
        assert_eq!(serde_json::from_str::<StartsWith>("{}").unwrap(), StartsWith::default());
    }
}

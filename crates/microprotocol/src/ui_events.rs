//! The UI protocol's vocabulary: the core's observable events and the human
//! gates, as serde types. Phase 2 of the UI split serialises these one per
//! line (JSONL); phase 3 puts a process boundary under the same lines. The
//! agent crate's `ui::events` converts to/from these at the seam --- the
//! protocol crate owns the wire, the agent crate owns the runtime.

use serde::{Deserialize, Serialize};

use crate::entry::Entry;

/// the protocol's version, announced by `hello`: bumped only for a breaking
/// change (additions never bump it; docs/protocol.md)
pub const PROTOCOL: u32 = 2;

/// the inbound `harness` line's `features`: the harness starts a viewer
/// session for each `open-file-viewer` event (docs/viewer-protocol.md)
pub const HARNESS_FEATURE_VIEWER: &str = "viewer";
/// the inbound `harness` line's `features`: the harness acts on `window` of
/// an `open-file-viewer` event, by telling every app to show the viewer in a
/// new window (docs/viewer-protocol.md)
pub const HARNESS_FEATURE_VIEWER_WINDOW: &str = "viewer-window";
/// the inbound `harness` line's `features`: the harness starts an editor
/// session for each `open-file-editor` event, and sends the `editors` line
/// (docs/editor-protocol.md)
pub const HARNESS_FEATURE_EDITOR: &str = "editor";
/// the inbound `harness` line's `features`: the harness ends the session,
/// with its own end reason, when MICA says its current conversation was
/// deleted (`conversation-deleted`), so MICA exits instead of swapping in a
/// fresh conversation (docs/conversation-deleted.md)
pub const HARNESS_FEATURE_CONVERSATION_DELETED: &str = "conversation-deleted";
/// the inbound `harness` line's `features`: the harness relaunches the
/// session when MICA says it is restarting (`restart-requested`), so MICA
/// exits right after the event instead of re-executing itself
/// (docs/restart-requested.md)
pub const HARNESS_FEATURE_RESTART_REQUESTED: &str = "restart-requested";
/// (since v8.11.0) the inbound `harness` line's `features`: the harness starts a
/// new session on another agent when MICA says it is switching
/// (`switch-requested`), so MICA exits right after the event instead of
/// re-executing itself (docs/switch-requested.md)
pub const HARNESS_FEATURE_SWITCH_REQUESTED: &str = "switch-requested";
/// (since v8.11.0) the environment variable a container that sends no `harness`
/// line (microscope in a terminal) sets to `1`, to offer `switch-requested`: a
/// `harness` line would also turn off MICA's approval audit and its own resume
/// of a limited agent. MICA reads and clears it at its start
/// (docs/switch-requested.md)
pub const SWITCH_REQUESTED_ENV: &str = "MICA_SWITCH_REQUESTED";
/// (since v8.11.0) the inbound `harness` line's `features`: the harness relays the shells
/// MICA's toolbox starts and holds, over the shell link (`shell_link`,
/// docs/agent-shells.md), instead of spawning them. Offered only to a MICA whose `hello`
/// named `HELLO_FEATURE_AGENT_SHELLS`, and only with `shells`. MICA's `shell-run`,
/// `shell-wait` and `shell-interrupt` lines retire behind it, kept for one minor
pub const HARNESS_FEATURE_AGENT_SHELLS: &str = "agent-shells";
/// the inbound `harness` line's `features`: the harness runs the folder
/// session's shells, so MICA's `run-shell` (and its twin) go through it
/// (`shell-run`, `shell-wait`, `shell-interrupt`), and it answers the `shell`
/// gate (`$`, `$$`) itself, in the human's chosen shell (docs/shells.md)
pub const HARNESS_FEATURE_SHELLS: &str = "shells";
/// (since v6.4.0) the inbound `harness` line's `features`: the harness keeps
/// shell labels (docs/shells.md, "Labels"), so MICA may send a `shell-run`'s
/// `label` and a label in `shell`. Offered only together with `shells`. A
/// harness without it drops a `label` silently and refuses a label in
/// `shell` as `no-shell`, so a MICA that was not offered it sends neither
/// (and leaves `run-shell`'s `name` out of the tool)
pub const HARNESS_FEATURE_SHELL_LABELS: &str = "shell-labels";
/// (since v8.4.0) the inbound `harness` line's `features`: the harness brings
/// running shells back when the macrospace reopens, so MICA may send a
/// `shell-run`'s `resume` (and a `run-shell`'s). Offered only together with
/// `shells`. A harness without it drops a `resume` silently, so a MICA that was
/// not offered it refuses one (docs/shells.md, "Resuming shells")
pub const HARNESS_FEATURE_RESUME_SHELLS: &str = "resume-shells";
/// (since v8.33.0) the inbound `harness` line's `features`: the harness acts on
/// `resume-go` with `all: true` (`resume::Go::All`): a bare go that also releases
/// `age`, `crash-loop` and `other` holds and the queue's own `rejected` hold. A
/// harness without it ignores `all` and does a bare go, so a sender that was
/// not offered it never sends `all` (docs/resume-queue.md, "The input")
pub const HARNESS_FEATURE_RESUME_GO_ALL: &str = "resume-go-all";
/// the inbound `harness` line's `features`: the harness starts an agent for
/// each `start-agent` line and answers it and `list-agents` with the `req`
/// they carry (`agent-started`, `start-refused`, `agents`); a MICA that was
/// not offered it has no use for the tools (docs/agent-starting.md)
pub const HARNESS_FEATURE_START_AGENT: &str = "start-agent";
/// the workers features and the `schedule` origin are defined with the workers
/// (docs/workers.md), and named here beside the others: `workers`,
/// `worker-schedules`, the hello feature `worker-due` and the origin
/// `schedule` (since v6.13.0)
pub use crate::worker::{HARNESS_FEATURE_WORKER_APPROVAL, HARNESS_FEATURE_WORKER_SCHEDULES, HARNESS_FEATURE_WORKERS, HELLO_FEATURE_WORKER_DUE, ORIGIN_SCHEDULE};
/// (since v6.16.0) the harness takes `pacing-set` from a MICA (`Event::PacingSet`) and answers it
/// (`Request::PacingAnswer`): the pacing feature, defined with the pacing wire (docs/pacing.md)
pub use crate::pacing::HARNESS_FEATURE_PACING;
/// (since the next release) the harness keeps each agent's reminders: it takes `reminders-changed`
/// from a MICA (`Event::RemindersChanged`), and a client's `reminder-cancel`
/// (`scheduled_prompt::ReminderCancel`) reaches it (docs/scheduled-prompts.md, "Reminders")
pub use crate::scheduled_prompt::HARNESS_FEATURE_REMINDERS;
/// (since v8.35.0) a client may switch a reminder off and on (`reminder-enable`,
/// `scheduled_prompt::ReminderEnable`), and each `scheduled-prompts` entry carries `enabled`
pub use crate::scheduled_prompt::HARNESS_FEATURE_REMINDER_SWITCH;
/// (since v8.35.0) maha takes a client's `prepare-cold` frame (docs/prepare-cold.md)
pub use crate::cold::HARNESS_FEATURE_PREPARE_COLD;
/// (since v7.18.0; deprecated by `reminders`, still read until the next major release) the harness
/// keeps scheduled prompts, so a MICA's `prompt-schedule` and
/// `prompt-cancel` (`Event::PromptSchedule`, `Event::PromptCancel`) go through it and are answered
/// (`Request::PromptScheduled`, `PromptCancelled`, `PromptRefused`; docs/scheduled-prompts.md)
pub use crate::scheduled_prompt::HARNESS_FEATURE_PROMPT_SCHEDULES;
/// (since v7.1.0) the harness takes `stop-after-turn` and `carry-on` from a MICA
/// (`Event::StopAfterTurn`, `Event::CarryOn`) and answers them (`Request::StopAnswer`)
/// (docs/agent-stop.md)
pub use crate::agents::HARNESS_FEATURE_AGENT_STOP;
/// (since 093432) the harness takes `red-alert` from a MICA (`Event::RedAlert`) and answers it
/// (`Request::StopAnswer`) (docs/red-alert.md)
pub use crate::agents::HARNESS_FEATURE_RED_ALERT;
pub use crate::agents::{HARNESS_FEATURE_AGENT_COMMAND, HARNESS_FEATURE_AGENT_COMMAND_TARGET};
/// (since the emergency provider) the harness takes `emergency-on` and `emergency-off` from a MICA
/// (`Event::EmergencyOn`, `Event::EmergencyOff`) and answers them (`Request::EmergencyResult`)
/// (docs/emergency-provider.md)
pub use crate::emergency_provider::HARNESS_FEATURE_EMERGENCY;

/// the `hello` line's `features`: MICA reads a `line`'s `editor_context`
/// and writes it into the human's message; a front end shows its editor
/// chip only for a MICA that names it (docs/editor-context.md)
pub const HELLO_FEATURE_EDITOR_CONTEXT: &str = "editor-context";

/// the `hello` line's `features`: MICA accepts the `pause` reply at its
/// prompt gate and goes away as a blank Enter past its threshold would; a
/// front end offers its pause control only for a MICA that names it, and a
/// harness never sends `pause` to one that does not (an older MICA reads it
/// as a line it cannot decode) (docs/pause.md)
pub const HELLO_FEATURE_PAUSE: &str = "pause";

/// the `hello` line's `features`: MICA accepts the `unpause` reply at its
/// prompt gate and comes back from `away` to idle, starting no turn; a front
/// end offers its Unpause control only for a MICA that names it, and a
/// harness never sends `unpause` to one that does not (an older MICA reads it
/// as a line it cannot decode) (docs/pause.md)
pub const HELLO_FEATURE_UNPAUSE: &str = "unpause";

/// the `hello` line's `features`: MICA takes the inbound `rename-agent`
/// request and answers it with `agent-renamed`; a harness sends the request
/// only to a MICA that names it (an older MICA skips the line, and the
/// request would never be answered) (docs/rename-agent.md)
pub const HELLO_FEATURE_RENAME_AGENT: &str = "rename-agent";

/// the `hello` line's `features` (since the next release): MICA takes the
/// inbound `harness-event` line; a harness sends it only to a MICA that names
/// it (an older MICA skips the line, so nothing is lost but the note)
/// (docs/harness-event.md)
pub const HELLO_FEATURE_HARNESS_EVENT: &str = "harness-event";

/// the `hello` line's `features` (since the next release): MICA takes the
/// inbound `stop-pending` line; a harness sends it only to a MICA that names
/// it (an older MICA skips the line and keeps ending a stopped turn at its
/// end) (docs/agent-stop.md)
pub const HELLO_FEATURE_STOP_PENDING: &str = "stop-pending";

/// the `hello` line's `features` (since v6.12.0): MICA keeps the stay-awake flag
/// (`/stay-awake`, `/allow-sleep`), sends it in `meta-changed` as `stay_awake`,
/// and does not go away (asleep) while it is set; a harness sets `can_stay_awake`
/// in the agent's summary for a MICA that names it, and a front end offers its
/// Stay Awake toggle only then (docs/star-agents.md)
pub const HELLO_FEATURE_STAY_AWAKE: &str = "stay-awake";

/// the `hello` line's `features` (since v6.19.0): MICA always sends `sandboxed`
/// on a `shell-run` (`true` for `run-shell`, `false` for
/// `run-shell-unsandboxed`), so a harness may read an absent `sandboxed` from
/// a MICA that names it as `true`, and refuse a run into shell `!` (fails
/// closed). For a MICA that does not name it, an absent `sandboxed` is
/// unknown and the harness does what it did before (docs/shells.md, "The
/// agent's commands")
pub const HELLO_FEATURE_SHELL_SANDBOXED: &str = "shell-sandboxed";
/// (since v8.4.0) a `hello` `features` name: MICA reads the `shells-resumed`
/// line and adds the `[shells resumed: …]` note to the agent's next turn. A
/// harness sends the line only to a MICA that names it; an older MICA would
/// skip it (docs/shells.md, "Resuming shells")
pub const HELLO_FEATURE_SHELLS_RESUMED: &str = "shells-resumed";

/// (since v8.35.0) MICA answers `prepare-cold` with `prepare-cold-result` (docs/prepare-cold.md)
pub use crate::cold::HELLO_FEATURE_PREPARE_COLD;
/// (since v8.11.0) a `hello` `features` name: MICA can hold its own shells, in its toolbox
/// (docs/agent-shells.md). The harness answers it with `agent-shells` in its `harness` line
pub const HELLO_FEATURE_AGENT_SHELLS: &str = "agent-shells";

/// a `line`'s `origin` (and a `user` entry's): the harness's own nudge about
/// waiting mail, not something the human typed. Absent: typed. A value a
/// client does not know reads as a harness line too (docs/line-origin.md)
pub const ORIGIN_MAIL: &str = "mail";
/// a `line`'s `origin` (and a `user` entry's): the first message a starter
/// gives an agent it started. Never `mail`, and never absent, which reads as
/// the human's (docs/line-origin.md, docs/agent-starting.md)
pub const ORIGIN_AGENT: &str = "agent";
/// a `line`'s `origin` (and a `user` entry's): a line the harness queued for
/// the agent on its own account, none of the others: the `[resumed: …]` note
/// after a relaunch (`resume::resumed_note`; the harness sends it, and MICA
/// takes the first `line` with this origin as the note: miha writes the note
/// alone, and maha's resume `line` is a neutral prompt, so there is never a
/// second one). Never absent, which reads as the human's (docs/line-origin.md,
/// docs/resume-queue.md)
pub const ORIGIN_HARNESS: &str = "harness";

/// (since v8.10.0) a server's `oauth` config as `mcp-token-wanted` carries it: all optional, as in the config
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpOauthWire {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callback_port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_url: Option<String>,
}

/// (since v8.10.0) why MICA wants a token
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpTokenReason {
    /// the session is starting and the server needs one
    Startup,
    /// the server answered 401 to the token it had
    Unauthorized,
    /// the server answered 403 for a missing scope
    InsufficientScope,
    /// a reason this build doesn't know
    #[serde(other)]
    Unknown,
}

/// (since v8.10.0) where a server's token is, on `mcp-token`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpTokenState {
    /// `authorization` holds a current token
    Ok,
    /// no sign-in, or it ended: the human signs in with `/mcp-login` or the MCP Servers row
    NeedsSignIn,
    /// a refresh is under way; a token follows
    Refreshing,
    /// not under FXMacroscope, which holds the sign-ins
    NeedsFxmacroscope,
    /// a state this build doesn't know
    #[serde(other)]
    Unknown,
}

/// one observable thing the core did (one JSON line, `type`-tagged)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Event {
    /// JSONL mode's first line: the protocol's version and the build speaking
    /// it. `features` names additions a client may need to know about before
    /// using them (`HELLO_FEATURE_*`; omitted when empty). `ui` carries the terminal
    /// UI's settings when the client owns this host's terminal (phase 6: the
    /// host handover crosses the wire; skipped while absent)
    Hello {
        protocol: u32,
        version: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        features: Vec<String>,
        /// the terminal UI's settings, for the client that draws on this
        /// host's terminal; other clients skip it
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ui: Option<UiSettings>,
        /// the session proxy's ports, for a harness running shells: the
        /// enforcing `port` for the sandboxed shells, the `open_port` for
        /// shell `!` (as the proxy's `ready` names them). Absent: no proxy
        /// (docs/shells.md; since v1.95.0)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proxy: Option<ProxyPorts>,
        /// (since v8.10.0) the path-only links the session's toolbox fences, each as the
        /// declared path (omitted when empty). A harness takes the latest one as the set it
        /// may follow (docs/nofollow.md, "The fenced set"); an older MICA
        /// leaves it out, and the harness then counts none as fenced
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        fenced_links: Vec<String>,
    },
    /// the model's finished answer, one piece. Its `text` is Markdown (GFM;
    /// docs/markdown.md)
    Answer {
        text: String,
    },
    /// the next piece of the answer while it streams (optional: the whole
    /// `answer` still follows, so a client that skips these loses nothing).
    /// Its `text` is a piece of the same Markdown (docs/markdown.md)
    AnswerDelta {
        text: String,
    },
    /// a replay starts: which conversation it is for (its stamp), and why,
    /// so a client knows whether to clear (`start`, `switch`, `request`) or
    /// prepend (`more`). Only `history` lines follow, up to `history-done`.
    /// `tag` echoes the inbound request's (omitted when empty)
    /// (docs/segment-format.md, "Replay")
    HistoryBegin {
        conversation: String,
        reason: ReplayReason,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// one entry of the current segment, oldest first, inside a replay
    /// (docs/segment-format.md: capped, `native` left out, a cut field
    /// marked `truncated`)
    History {
        entry: Entry,
    },
    /// the replay is over: `omitted` entries of the segment before the first
    /// one sent were left out (0: the replay reached the segment's start).
    /// Ends every replay, and is sent at every session start
    HistoryDone {
        omitted: u64,
    },
    /// an entry just filed into the current segment that no other live
    /// event shows: `user` (the human's submission), `shell` (a `$$`
    /// transcript), `retract`. Capped as `history` is; with its `seq`
    Entry {
        entry: Entry,
    },
    /// one harness-voice line: status, warning, error, notice. Its `text`
    /// is plain text, never rendered as Markdown (docs/markdown.md)
    Notice {
        text: String,
        voice: Voice,
        blank_after: bool,
        /// the drawing owes a separator blank above the line (defaulted and
        /// omitted when false)
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        separate: bool,
        /// how serious the line is (defaulted and omitted when `info`)
        #[serde(default, skip_serializing_if = "Severity::is_info")]
        severity: Severity,
        /// a network report's structure, when the line is one (omitted
        /// otherwise; docs/network-reports.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        net: Option<NetReport>,
    },
    /// one thinking-echo dot (progress, not content)
    ThinkingDot,
    /// the next piece of the model's thinking while it streams (optional: no
    /// whole version follows, so a client that skips these loses only the
    /// model-output view). Its `text` is plain, never Markdown. Live only:
    /// no program writes it to a log, the conversation or a replay
    /// (docs/markdown.md)
    ThinkingDelta {
        text: String,
    },
    /// a tool call's banner: the bracketed name, the shown arguments, and the
    /// icon's meaning (drawing picks the glyph and the colours). `tool` is the
    /// call's canonical name and `arguments` the arguments the harness ran it
    /// with, for a front end that expands the call (both omitted outside a
    /// model's call): the normalised ones, so without `unsandboxed`, which
    /// `sandboxed` says instead. `call` is the call's id, unique in the
    /// session, which its `tool-output` and `tool-result` repeat (omitted when
    /// empty: pair by order; docs/tool-output.md)
    ToolBanner {
        name: String,
        args: String,
        attention: Attention,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tool: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        arguments: Option<serde_json::Value>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        call: String,
        /// where the tool came from, for a front end that shows it ("from
        /// MCP server github"); omitted for a built-in tool and a script, and
        /// a front end that ignores it works as before (docs/mcp-client.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<crate::mcp::ToolSource>,
        /// where the call runs, with the audit's `tool-call` `sandboxed`:
        /// `false` on the host (a tool given `unsandboxed: true`, a
        /// `-unsandboxed` tool, a tool that always runs there), `true` in the
        /// sandbox; omitted outside a model's call and by a MICA before 7.16.0,
        /// which leaves a front end to guess (docs/tool-output.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sandboxed: Option<bool>,
    },
    /// the running call's output as it arrives, for display only: never in
    /// the model's result, never recorded, never in a replay's bracket. A
    /// front end shows it while the call's row is expanded, and drops it at
    /// the call's `tool-result` (docs/tool-output.md)
    ToolOutput {
        /// the banner's `call`
        call: String,
        stream: microprotocol_util::spawn::OutputStream,
        /// the new text since the call's last `tool-output` (ANSI stripped,
        /// `\r` kept), or with `tail` the whole tail
        text: String,
        /// bytes skipped before `text` by a throttle (omitted when none)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dropped: Option<u64>,
        /// the running call's tail, for a watcher that attached mid-call: it
        /// replaces what the front end holds for the call (omitted when false)
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        tail: bool,
    },
    /// the tool call the last banner announced has ended: `ok` and one short
    /// line saying how (never the whole output). `call` as on the banner
    ToolResult {
        tool: String,
        ok: bool,
        summary: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        call: String,
        /// (since v7.18.0) the text the model got for the call, cut as a replay's `tool_result`
        /// content is (`replay::cut`, head and tail); left out when empty
        #[serde(default, skip_serializing_if = "String::is_empty")]
        output: String,
        /// (since v7.18.0) the full length of that text in bytes, when `output` is cut; left out
        /// when it is not
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output_bytes: Option<u64>,
        /// (since v8.1.0) text for the human to read as a card under the call, never cut
        /// (docs/tool-output.md, "The events"); left out when the call shows none, and from an older MICA
        #[serde(default, skip_serializing_if = "Option::is_none")]
        show: Option<Show>,
    },
    /// an in-progress operation's open line ("Compacting... "): the
    /// completion appends on the same line
    Progress {
        text: String,
    },
    /// the open progress line's completion, appended where it left off
    ProgressDone {
        text: String,
        blank_after: bool,
    },
    /// an activity event: the feed-line summary of what a tool call does
    ActivityEvent {
        text: String,
        /// the line only narrates the call its `tool-banner` just announced
        /// (defaulted and omitted when false)
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        narration: bool,
        /// a network report's structure, when the line is one (omitted
        /// otherwise; docs/network-reports.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        net: Option<NetReport>,
    },
    /// the tab title's activity
    Title {
        activity: Activity,
        /// (since v7.15.0) what MICA is doing beyond the activity: `compacting` ([`STEP_COMPACTING`]) while a
        /// compaction runs (docs/agent-status.md); omitted otherwise, and from an older MICA
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<String>,
    },
    /// an eager blank line (after the human's submission, before the model)
    BlankLine,
    /// the current conversation changed: its short ID (empty is valid) and
    /// its stamp, the unique name that survives a rename (omitted when empty)
    ConversationChanged {
        id: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        stamp: String,
    },
    /// a mid-session switch: draw a divider naming the conversation now
    /// current (`fresh`: a new one, with nothing in it yet). The switch's
    /// replay follows (`history-begin` reason `switch`)
    ConversationDivider {
        id: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fresh: bool,
    },
    /// the inference provider in use: sent at startup (after `hello`) and
    /// whenever it changes (`/provider`, a conversation's pin).
    /// `usage_limits` says whether this provider reports account-level usage
    /// figures (the `usage-limits` event): `true` (a subscription), `false`
    /// (an API key: none will come, so a front end says so instead of
    /// "no figures yet"), absent when unknown (an older core), and left out
    /// then. Re-sent with every `provider-changed` (docs/usage-limits.md,
    /// "Whether a provider reports")
    ProviderChanged {
        /// the binding's label: a display string, never a key. A name the
        /// config defines as a pair of provider and model (the old names
        /// such as `claude-code-opus` stay as such shorthands), else
        /// `<provider>/<model name>` (`anthropic/opus`). A front end shows
        /// it as it is and does not parse it
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        usage_limits: Option<bool>,
        /// (since v6.8.0) the agent's resolved tier (`large`, `small`, `tiny`, or a
        /// name the user defined), when it runs one: a display string, never
        /// parsed, shown after the label. Absent for an agent that pins no tier
        /// (a provider or shorthand pin), and from a MICA older than the tier;
        /// a front end that doesn't know it ignores it (docs/model-tiers.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tier: Option<String>,
        /// (since v6.17.0) the Claude account the agent runs on: its name in the
        /// record (docs/claude-accounts.md), never an email, a path or a token; shown
        /// beside the provider. Absent for an agent not on a named account (another
        /// provider, or no account set), and from a MICA older than this; sent with
        /// the new name at the next turn after a switch of account. A front end that
        /// doesn't know it ignores it (docs/claude-accounts.md, "In the status line")
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<String>,
        /// (since the emergency provider) the agent runs on the emergency provider now (it is
        /// switched, docs/emergency-provider.md): sent only when true, never `false`; a front
        /// end shows it beside the label and ignores it when it doesn't know it
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        emergency: bool,
        /// (since the emergency provider) the emergency provider the agent's microspace names in
        /// its config (`fireworks`), resolved by the macro harness through the config crate; absent
        /// when none is set (the feature is off for the agent), and from a MICA older than this
        #[serde(default, skip_serializing_if = "Option::is_none")]
        emergency_provider: Option<String>,
        /// (since v7.17.0) the provider's name as a person reads it (`Claude Code`,
        /// `Anthropic API`, `OpenAI API`, `Fireworks`, `Z.ai`), from the config's
        /// `display-name` or else the protocol. Absent when unknown, and from a MICA
        /// older than this; a front end then guesses from `name`, which stays the
        /// label and is never parsed (docs/provider-display-names.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        display_name: Option<String>,
        /// (since v7.17.0) the model's whole id (`claude-opus-5-5`,
        /// `accounts/fireworks/models/glm-5p3-flash`); a front end shows the last `/`
        /// segment. Absent when unknown, and from a MICA older than this
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
    },
    /// the current conversation's working directory, relative to the
    /// microspace root (`.` at the root, `docs`, `crates/microprotocol`; the
    /// form `microprotocol_util::workdir` defines). Sent after every
    /// `conversation-changed` (session start, a switch) and whenever it
    /// changes (docs/working-directory.md)
    CwdChanged {
        cwd: String,
        /// (since v6.8.0) the agent's home, in the same form as `cwd`, sent with
        /// every one (the default too: `.` for a folder agent, the file's
        /// directory for a file agent), so a front end has both together and
        /// works no default out for itself. Absent from a MICA older than the
        /// home, and then unknown; a front end that doesn't know it ignores it
        /// (docs/agent-home.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        home: Option<String>,
    },
    /// the agent's own progress (`set-progress`): a last-value event, like
    /// `cwd-changed`: sent at every session start and switch (after
    /// `cwd-changed`) and on every change. Absent `progress` means none, or
    /// cleared: a switch to a conversation without one clears a client's
    /// bar. The harness copies it into the agent's session summary as
    /// `progress`. A client that doesn't know it skips it
    /// (docs/agent-progress.md)
    AgentProgress {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        progress: Option<crate::agents::AgentProgress>,
    },
    /// (since v6.5.0) the agent's own meta changed (`/star`, `/unstar`):
    /// always the whole state: every field MICA has, so the latest event is
    /// the state (idempotent, and a missed one heals at the next). The fields
    /// are optional only for a MICA older than a field: a reader leaves an
    /// absent one as it is. `starred` is `true` or `false` here, `false` for
    /// a conversation not starred (the summary and `meta.json` leave it out).
    /// Sent on every change, and at every session start and switch, so a
    /// switch clears a star the last conversation had. The harness applies it
    /// to the agent's session summary (`agents::SummaryFields::starred`) and
    /// need not relay it. A harness that doesn't know it skips it, as it
    /// skips any unknown event: the star is saved (MICA writes `meta.json`),
    /// but not shown until that harness next reads `meta.json`
    /// (docs/star-agents.md). Since v6.12.0 it also carries `stay_awake` (`/stay-awake`,
    /// `/allow-sleep`), sent with `starred` on every send, `false` included, and copied to
    /// `agents::SummaryFields::stay_awake`; an older harness skips the field
    MetaChanged {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        starred: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stay_awake: Option<bool>,
    },
    /// (since v6.6.0) a usage limit has stopped the agent, or no longer does: a
    /// last-value event, like `cwd-changed`: sent at every session start and
    /// switch and on every change. The bare form (no `limit`) means not
    /// limited, so a switch to a conversation that isn't limited clears a
    /// client's mark. The harness reads it as the agent's `limited` state
    /// (`agents::AgentState::Limited`) and its summary's `limit`. A client
    /// that doesn't know it skips it, and the row looks idle, as it did
    /// (docs/limits.md)
    Limit {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<crate::limits::LimitNotice>,
    },
    /// `/open-file-viewer`: show this file to the human in a viewer. `path`
    /// is the file's, relative to the microspace root, `/`-separated with no
    /// `.` or `..` parts (`docs/images/concepts.svg`); MICA has resolved it
    /// and checked that it exists inside the microspace. Sent only when the
    /// inbound `harness` line named `viewer`: the harness reading MICA's
    /// events starts the viewer session; any other client skips it
    /// (docs/viewer-protocol.md). `window` true asks for the viewer in a new
    /// window of its own; false, the default, is beside the agent's
    /// transcript. Skipped when false, so today's lines are unchanged; MICA
    /// sends it true only under a harness that named `viewer-window`
    OpenFileViewer {
        path: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        window: bool,
    },
    /// `/open-file-editor`: open this file in an editor, for the human.
    /// `path` as for `open-file-viewer`. Sent only when the inbound
    /// `harness` line named `editor`: the harness starts the editor session
    /// (docs/editor-protocol.md)
    OpenFileEditor {
        path: String,
    },
    /// the current conversation was deleted (`/delete-convo` on it), and
    /// MICA is about to exit: `conversation` is the directory name it had,
    /// slug included (`conversation-changed`'s `stamp` only when unnamed).
    /// Sent only when the inbound `harness` line named `conversation-deleted`, as MICA's last event; the harness ends the
    /// session with that reason. Any other client never sees it: MICA
    /// swaps in a fresh conversation instead (docs/conversation-deleted.md)
    ConversationDeleted {
        conversation: String,
    },
    /// MICA is restarting (`/restart [reason]`): the conversation is saved
    /// and its lock released, and MICA exits right after this event, its last.
    /// Sent only when the inbound `harness` line named `restart-requested`;
    /// the harness relaunches the same kind of session, at the same location,
    /// on the same conversation. Any other host never sees it: MICA
    /// re-executes itself instead (docs/restart-requested.md)
    RestartRequested {
        /// a short free text, when the one who asked gave one
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        /// the `/restart` came from inside a turn (the model's own tool call):
        /// the agent was working, and the harness tells it so when it comes
        /// back. Omitted when false, and read as false when absent (an older
        /// MICA's request; the harness then goes by the session's last state)
        /// (docs/restart-requested.md)
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        mid_turn: bool,
    },
    /// (since v8.11.0) MICA is switching to another agent (`/agent X`, `/agent-new`): the
    /// conversation is saved and its lock released, and MICA exits right after
    /// this event, its last. `agent` is the stamp of the agent to start. Sent
    /// only when the container offered `switch-requested` (the `harness` line's
    /// feature, or the environment variable); the container starts a new MICA on
    /// `agent`. Any other host never sees it: MICA re-executes itself onto the
    /// target instead (docs/switch-requested.md)
    SwitchRequested {
        agent: String,
    },
    /// the answer to the inbound `rename-agent`: `req` is the request's own.
    /// `ok` false: nothing was renamed, and `detail` is MICA's refusal text.
    /// `ok` true with `pending`: MICA is mid-turn and will rename at its next
    /// prompt; nothing more is sent for it but the `conversation-changed` that
    /// follows (`conversation` is empty). `ok` true without it: renamed, and
    /// `conversation` is the new directory name (the stamp never changes, so
    /// anything kept per agent is keyed by the stamp) (docs/rename-agent.md)
    AgentRenamed {
        req: String,
        ok: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pending: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        conversation: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        detail: String,
    },
    /// file mode only: a frame for the view (the editor process): the
    /// file's conversation reading the live text (`editor-refresh`),
    /// editing it (`editor-edit`), or showing a place (`editor-selection`).
    /// The harness takes it out of the stream (no watcher sees it), marks
    /// it the conversation's (`editor::Input::from_conversation`), tags it
    /// for MICA, and passes it to the process (docs/file-sessions.md)
    ViewInput {
        payload: crate::editor::Input,
    },
    /// file mode only: MICA moved its file (`file-rename`): `from` and `to`
    /// relative to the microspace root. MICA has written the conversation's
    /// `about` already; the harness moves the index's entry, and the view
    /// with it (docs/file-sessions.md)
    FileMoved {
        from: String,
        to: String,
    },
    /// under a harness offering `shells`: the agent's command, for a shell
    /// of the folder session (docs/shells.md). `call` is the tool call's
    /// (its `tool-banner`'s), which the answer repeats; `shell` the one named
    /// (`run-shell`'s `shell`; `!` for `run-shell-unsandboxed`, after the
    /// human approved it), omitted for the first idle sandboxed one; `cwd` the
    /// conversation's working directory (`microprotocol_util::workdir` form), where it
    /// runs; `timeout` in seconds. Answered with `shell-result` or
    /// `shell-refused`; the harness takes it out of the stream. `shell` is a
    /// shell's id or, since v6.4.0, its label (`shell::is_shell_id`: an id is
    /// `1` to `MAX_SANDBOXED` or `!`; anything else is read as a label), the
    /// latter only for a harness that offers `shell-labels`
    ShellRun {
        call: String,
        command: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shell: Option<String>,
        /// (since v6.4.0) names the shell the command lands in: the one `shell`
        /// names, the first idle one, or a new one; a shell that has a label
        /// is renamed (a label can be changed, not removed), at the moment the
        /// harness accepts the call, even when the command queues. Refused
        /// `bad-label` when it is not a label, or when the command lands in
        /// shell `!` (never labelled), and `label-taken` when another open
        /// shell has it (the shell the command lands in having it already is
        /// no clash). Omitted: the shell's label, if any, is left alone. Sent
        /// only to a harness that offers `shell-labels`
        /// (`HARNESS_FEATURE_SHELL_LABELS`; docs/shells.md, "Labels")
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        cwd: String,
        timeout: u64,
        /// (since v1.105.0) a regex: the model gets only the output lines
        /// that match, and the failure tail (docs/shells.md, "The filter")
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<String>,
        /// (since v1.106.0) the first / last N lines of the lines the model
        /// would get; either one makes the run a filtered one
        #[serde(default, skip_serializing_if = "Option::is_none")]
        head: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tail: Option<u64>,
        /// (since v6.19.0) true when the call was the sandboxed `run-shell`,
        /// false when it was `run-shell-unsandboxed` (after the human's y/N),
        /// so the harness can refuse a run into the host shell `!` for a
        /// sandboxed call. Absent: unknown (a MICA older than v6.19.0), and
        /// the harness does what it did before, unless that MICA's `hello`
        /// named `HELLO_FEATURE_SHELL_SANDBOXED`, when absent reads as `true`
        /// (docs/shells.md, "The agent's commands")
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sandboxed: Option<bool>,
        /// (since v8.4.0) true when the shell should come back if the macrospace
        /// reopens while it runs; the harness remembers its label, directory and
        /// command (docs/shells.md, "Resuming shells"). Sent only when true, and
        /// only to a harness that offers `resume-shells`; absent: false
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resume: Option<bool>,
        /// (since v7.13.0) the command's worker id, when MICA made the worker first (state
        /// `queued`, status `needs-approval`, while the human decided): the command takes that
        /// id and the row goes on from Needs approval. Sent only to a harness that offers
        /// `worker-approval` (`HARNESS_FEATURE_WORKER_APPROVAL`; docs/workers.md, "States")
        #[deprecated(since = "7.15.0", note = "no longer sent; removed in the next major release (docs/workers.md)")]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        worker: Option<String>,
    },
    /// under a harness offering `start-agent`: start an agent in a microspace
    /// of the window's macrospace, as a client's `start` of kind `agent`
    /// would. `req` is MICA's, and the answer repeats it: `agent-started` or
    /// `start-refused`. `microspace` is a macromail code or a path, left out
    /// for the caller's own; the rest as the design's `start-agent` tool has
    /// them. The harness takes it out of the stream (docs/agent-starting.md)
    StartAgent {
        req: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        microspace: Option<String>,
        /// the new conversation's name, and so its `CODE/NAME` address
        name: String,
        provider: String,
        model: String,
        role: crate::agents::Role,
        /// the first message, given to the new agent as a `line` with origin
        /// `agent`
        task: String,
        /// (since v6.8.0) the tier the new agent pins (`large`, `small`, `tiny`, ...):
        /// MICA sends it beside the `provider` and `model` it resolves now, so
        /// an older harness, which ignores `tier`, pins the pair as before,
        /// and a harness that knows it passes `--tier` and drops the two (the
        /// agent then follows a switch of the default provider). Left out when
        /// the caller named none (docs/model-tiers.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tier: Option<String>,
        /// (since v6.8.0) the new agent's home, a directory of the target
        /// microspace in the form of `cwd`; the agent starts there. Left out
        /// for the default; an older harness ignores it (docs/agent-home.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        home: Option<String>,
    },
    /// under a harness offering `start-agent`: list the active agents of a
    /// microspace (the caller's own when `microspace` is left out), answered
    /// with `agents` repeating `req` (docs/agent-starting.md)
    ListAgents {
        req: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        microspace: Option<String>,
    },
    /// under a harness offering `shells`: collect a running command's rest,
    /// waiting up to `timeout` seconds. Answered as `shell-run` is. `shell`
    /// is an id or, since v6.4.0, a label
    ShellWait {
        call: String,
        shell: String,
        timeout: u64,
    },
    /// under a harness offering `shells`: ^C to the shell's running command,
    /// then wait as `shell-wait` (`timeout` omitted:
    /// `shell::INTERRUPT_WAIT_SECS`). Addressed by `shell`, or by `of_call`
    /// (since v1.95.0): the call of an open `shell-run` or `shell-wait`, for
    /// a command whose shell MICA doesn't know yet; one of the two, the
    /// other omitted. A command of `of_call`'s still queued is dropped.
    /// `shell` is an id or, since v6.4.0, a label
    ShellInterrupt {
        call: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        shell: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        of_call: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout: Option<u64>,
    },
    /// the account's usage limits as the provider last reported them (Claude
    /// Code's `rate_limit_event`): a last-value event. A core sends it inside
    /// its `ui` line, the harness forwards it as is, keeps the last one and
    /// replays it to a watcher that attaches later (docs/usage-limits.md)
    UsageLimits(UsageLimits),
    /// (since v6.9.0) the account's extra-usage spend, cap and balance as the usage
    /// endpoint last gave them: a last-value event of its own, beside `usage-limits`
    /// (which a later `rate_limit_event` replaces whole, so it can't carry them).
    /// The core sends it inside its `ui` line, the harness keeps the last one and
    /// replays it to a watcher that attaches later, and the macro harness sends it
    /// to every client (docs/usage-limits.md, "The extra-usage spend")
    UsageSpend(UsageSpend),
    /// (since v6.13.0) a worker MICA runs began, changed or ended: an idle
    /// compaction, a cold check, a beacon, a limit wait. One event at each
    /// change of state or `note`, the whole worker each time (docs/workers.md,
    /// "The wire"). Sent only under a harness offering `workers`; the harness
    /// records it and puts it in the agent's summary. An older harness skips it
    #[deprecated(since = "7.15.0", note = "no longer sent; removed in the next major release (docs/workers.md)")]
    Worker(crate::worker::Worker),
    /// (since v6.13.0) under a harness offering `worker-schedules`: schedule a
    /// prompt for this agent (the `schedule-worker` tool). `req` is MICA's, and
    /// the answer repeats it: `worker-scheduled` or `worker-refused`. `what` is
    /// `prompt` (the only sort a schedule takes); `prompt` is the line the agent
    /// gets when it is due, `label` what it is called in the lists. The harness
    /// takes it out of the stream (docs/workers.md, "Scheduled workers")
    WorkerSchedule {
        req: String,
        what: String,
        prompt: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        label: String,
        schedule: crate::worker::Schedule,
    },
    /// (since v6.13.0) under a harness offering `worker-schedules`: cancel one of
    /// this agent's scheduled workers (the `cancel-worker` tool). Answered with
    /// `worker-cancelled` or `worker-refused`, repeating `req`
    WorkerCancel {
        req: String,
        worker: String,
    },
    /// (since v6.13.0) the harness's own workers, to every client: a last-value
    /// event like `usage-spend`. The macrospace-wide harness workers (the next of
    /// each sort that is scheduled, and those that ended in the last 24 hours,
    /// newest first, at most `HARNESS_ENDED_MAX`), then every scheduled prompt in
    /// the macrospace with its `owner`; the workers an agent owns are in its
    /// summary (docs/workers.md, "The wire"). The macro harness sends it; MICA
    /// never does
    #[deprecated(since = "7.15.0", note = "no longer sent; removed in the next major release (docs/workers.md)")]
    HarnessWorkers {
        #[serde(default)]
        workers: Vec<crate::worker::Worker>,
    },
    /// (since v7.18.0; deprecated: reminders replace it, removed in the next major release) under a
    /// harness offering `prompt-schedules`: schedule a prompt for this agent
    /// (the `schedule-prompt` tool). `req` is MICA's, and the answer repeats it: `prompt-scheduled` or
    /// `prompt-refused`. `prompt` is the line the agent gets when it is due, `label` what it is
    /// called in lists. The harness takes it out of the stream (docs/scheduled-prompts.md)
    PromptSchedule {
        req: String,
        prompt: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        label: String,
        schedule: crate::scheduled_prompt::Schedule,
    },
    /// (since v7.18.0; deprecated like `prompt-schedule`) under a harness offering
    /// `prompt-schedules`: cancel one of this agent's
    /// scheduled prompts, or with no `id` cancel nothing and list them (the `cancel-prompt` tool).
    /// Answered with `prompt-cancelled` or `prompt-refused`, repeating `req`
    PromptCancel {
        req: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },
    /// (since the next release) under a harness offering `reminders`: this agent's reminders file
    /// (`reminders.json` in its package) changed, so the harness rereads it. No answer
    /// (docs/scheduled-prompts.md, "Reminders")
    RemindersChanged {},
    /// (since v8.10.0) MICA wants the access token of an OAuth MCP server (docs/mcp-client.md,
    /// "OAuth"): `server` is the config name, `url` its endpoint, `oauth` the config's settings, `reason`
    /// why, and `scope` the scope a 403 challenged. Answered with `mcp-token`; a harness that doesn't
    /// know it ignores it. The macro harness passes it to FXMacroscope; the token never reaches a log
    McpTokenWanted {
        server: String,
        url: String,
        #[serde(default)]
        oauth: McpOauthWire,
        reason: McpTokenReason,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scope: Option<String>,
    },
    /// (since v8.10.0) the human typed `/mcp-login NAME`: start a sign-in for `server`. No answer
    /// but a later `mcp-token`
    McpLogin { server: String },
    /// (since v8.10.0) the human typed `/mcp-logout NAME`: forget the sign-in of `server`. Answered
    /// with `mcp-token` and a null `authorization`
    McpLogout { server: String },
    /// (since v7.18.0) the scheduled prompts of one microspace, to every client: a last-value event
    /// like `pacing`, one per microspace; sent when a client attaches and at every change. An empty
    /// `prompts` clears the microspace's row. The macro harness sends it; MICA never does
    ScheduledPrompts {
        microspace: String,
        #[serde(default)]
        prompts: Vec<crate::scheduled_prompt::ScheduledPrompt>,
    },
    /// (since v6.16.0) the pacer's state, to every client: a last-value event like
    /// `usage-spend`; sent at each change and replayed to a client that attaches later. The
    /// macro harness sends it; MICA never does (docs/pacing.md)
    Pacing(crate::pacing::Pacing),
    /// (since v6.16.0) under a harness offering `pacing`: change the pacer's policy or
    /// override (the `set-pacing` tool). `req` is MICA's and the answer repeats it:
    /// `pacing-answer`. The y/N is MICA's own tool approval, so this is sent only after the human
    /// said yes (a decline is MICA's to answer, never sent here), and MICA refuses the tool
    /// while the agent is `away`; the macro harness checks `away` again from the summary and
    /// accepts it only from a MICA session it offered `pacing` to, taking the setter from that
    /// session, never from the request (docs/pacing.md, "Who may change it"). It decodes
    /// leniently, so a policy or length this build doesn't know, or a line that is not one
    /// form, still yields its `req` (`Change::check` says what is wrong; the answer is
    /// `ok: false`)
    PacingSet {
        req: String,
        #[serde(flatten)]
        change: crate::pacing::Change,
    },
    /// (since v7.1.0) under a harness offering `agent-stop`: stop `agent` (`CODE/NAME`) once its
    /// turn ends. `req` is MICA's and the macro harness answers it with `stop-answer`. The
    /// requester is the MICA's own session, never a field; asking an already stopped agent is
    /// `ok` and keeps the first stop (docs/agent-stop.md)
    StopAfterTurn { req: String, agent: String },
    /// (since v7.1.0) as `stop-after-turn`, lifting `agent`'s stop; an agent may lift only a
    /// stop whose `by` is its own
    CarryOn { req: String, agent: String },
    /// (since 093432) under a harness offering `red-alert`: declare a Red Alert on `topic`
    /// (`declare` only; ending and status are the human's). `req` is MICA's and the macro harness
    /// answers it with `stop-answer` (docs/red-alert.md)
    RedAlert { req: String, topic: String },
    /// (since the emergency provider) under a harness offering `emergency`: switch the agents of
    /// `scope` to the emergency provider (`/emergency-on NAME... | all`; the bare form is the
    /// MICA's own, with no wire). `req` is MICA's and the macro harness answers it with
    /// `emergency-result`. Accepted only from a MICA session it offered `emergency` to
    /// (docs/emergency-provider.md, "The requests"). Decodes leniently: a `scope` that is not
    /// valid still yields its `req` (`Scope::is_valid`; the answer says so)
    EmergencyOn {
        req: String,
        #[serde(flatten)]
        scope: crate::emergency_provider::Scope,
    },
    /// (since the emergency provider) as `emergency-on`, switching the agents of `scope` back
    /// (`/emergency-off NAME... | all`)
    EmergencyOff {
        req: String,
        #[serde(flatten)]
        scope: crate::emergency_provider::Scope,
    },
    /// (since the next release) under a harness offering `agent-command`: send each of `agents`
    /// (`CODE/NAME`, or `NAME` in the asker's microspace; never `all`) the slash command
    /// `command`, for its own harness to run. `req` is MICA's and the macro harness answers it
    /// with `agent-command-result`. The asker is the MICA's own session, never a field
    /// (docs/agent-command.md). Decodes leniently: a missing `agents` is empty, and a `command`
    /// kind this build doesn't know reads as `Other` (the answer refuses it)
    AgentCommand {
        req: String,
        #[serde(default)]
        agents: Vec<String>,
        #[serde(default)]
        command: crate::agents::Command,
    },
    /// (since the emergency provider) every Claude account's last figures, to every client: a
    /// last-value event like `pacing`; sent at each change and replayed to a client that attaches
    /// later. The macro harness sends it; MICA never does (docs/emergency-provider.md, "The
    /// accounts' figures")
    ClaudeAccounts(crate::emergency_provider::ClaudeAccounts),
    /// an approval was declined without asking: a one-shot (`-c`) run with
    /// no terminal on stdin (the terminal UI only: `--jsonl` excludes `-c`)
    ApprovalDeclined {
        command: String,
    },
    /// the tokens of the response just assembled: one event per completed
    /// request/response pair, after the usage log row. Fields the provider did
    /// not report are omitted, so a front end composes its display from what
    /// is present; cache_created is the expensive write an idle warning tracks
    Usage {
        /// prompt tokens whole (input + cache read + cache created)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input: Option<i64>,
        /// tokens served from the prompt cache (a hit)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cache_read: Option<i64>,
        /// tokens written to the prompt cache (a miss's cost)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cache_created: Option<i64>,
        /// openai-shape cached tokens (details or header), when reported
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cached: Option<i64>,
        /// completion tokens whole (visible answer + reasoning)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<i64>,
        /// hidden reasoning tokens, when the provider splits them out
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reasoning: Option<i64>,
        /// whole-request latency, whole milliseconds
        #[serde(default, skip_serializing_if = "Option::is_none")]
        latency_ms: Option<i64>,
        /// time to first token, whole milliseconds, when the provider reports it
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ttft_ms: Option<i64>,
    },
    /// the context's state changed mid-turn (v1.103.0, docs/context-status.md):
    /// the harness sends it to its front ends whenever the core reports a new
    /// status, so the percentage moves during a turn and not only in the
    /// `prompt` frame at its end. Both fields are optional; a front end keeps
    /// the last value it saw of each
    ContextStatus {
        /// how far the conversation is toward the compaction threshold
        #[serde(default, skip_serializing_if = "Option::is_none")]
        percent: Option<i64>,
        /// when the prompt cache expires, as the `prompt` frame's field
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cache_expires_at: Option<String>,
        /// the input size of the agent's last request, in tokens; sent when a
        /// core has just reported a usage (docs/context-tokens.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tokens: Option<u64>,
        /// the recommended maximum context per call, in tokens, from the
        /// harness's setting; advice, never a cap (docs/context-tokens.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_tokens: Option<u64>,
        /// true when `percent` and `tokens` are the harness's estimate of the
        /// starting context, not a core's figure; left out when false
        /// (docs/context-status.md)
        #[serde(default, skip_serializing_if = "is_false")]
        estimate: bool,
    },
    /// (since v8.35.0) MICA's answer to `prepare-cold` (docs/prepare-cold.md): `state` is where its
    /// compaction before a cold event is. `compacting` is followed by `compacted` or `failed`; `skipped` says
    /// why in `reason` (a `SKIPPED_*` of `microprotocol::cold`, left out when MICA gives none)
    PrepareColdResult {
        state: crate::cold::PrepareColdState,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        reason: String,
    },
    /// a type this build does not know (a newer core): skipped, not an error
    /// --- additive protocol evolution only (docs/protocol.md, "Versioning")
    #[serde(other, skip_serializing)]
    Unknown,
}

/// a network report's verdicts (`NetReport::verdict`); a value a client
/// doesn't know reads as a proxy message
pub const NET_ALLOWED: &str = "allowed";
pub const NET_DENIED: &str = "denied";
/// a request let through and reported (since v7.6.0): an unlisted web read
/// under `[toolbox] web-reads` of `report` or `notify`
pub const NET_REPORTED: &str = "reported";
/// the proxy's own failure
pub const NET_FATAL: &str = "fatal";
/// a non-fatal failure in the middle of a session (the proxy's `warning`
/// report, `proxy_wire::warning_report`): a connection it could not serve,
/// with the endpoint when it is known
pub const NET_WARNING: &str = "warning";

/// how a [`Show`]'s text is drawn
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShowFormat {
    /// rendered as Markdown (docs/markdown.md)
    Markdown,
    /// as written, in monospace
    Text,
    /// a format this build does not know: draw the text as written
    #[serde(other)]
    Other,
}

/// text a call asks the front end to show the human, as a card under the call (`tool-result`'s
/// and the `tool_result` entry's `show`; docs/tool-output.md, "The events"). The harness has capped
/// `text`, so a replay never cuts it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Show {
    pub format: ShowFormat,
    /// the text shown, whole
    pub text: String,
    /// the folder its relative links resolve against, as `shown()` writes a path
    /// (docs/working-directory.md: `$/`, `$/docs/`); left out when outside the microspace
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

/// one session-proxy report, as structure beside the `notice` and
/// `activity-event` lines that tell it as text, and the `notice` entry
/// that records it (docs/network-reports.md)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetReport {
    /// the tool call that made the request, as its `tool-banner`'s `call`
    /// (omitted outside any call: a core's own traffic, a `$` run)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub call: String,
    /// `allowed`, `denied` or `fatal` (`NET_*`); an unknown value reads as
    /// a proxy message
    pub verdict: String,
    /// the request's endpoint (omitted on a `fatal`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// an unsandboxed child's request (omitted when false)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unsandboxed: bool,
    /// on a denial no allow matched: the rule that would allow it, as an
    /// inline TOML table to paste into a `[toolbox] rules` list
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// the proxy's reason, as in the text
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// on a count line (`... × N`): N, the run's total, its first report
    /// (sent before, without `count`) included
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
}

/// why a replay was sent: what a client does with what it held before
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReplayReason {
    /// the session started: draw the scrollback
    Start,
    /// the session switched conversations: clear, draw the new one's
    Switch,
    /// an inbound `replay-more` asked for older entries: prepend them
    More,
    /// an inbound `replay` asked for it: clear, draw it afresh (last: an
    /// unknown reason from a newer sender reads as this, a whole replay)
    #[serde(other)]
    Request,
}

/// an inbound request that answers no gate: sent at any time, mid-turn
/// included, and answered by a replay (one JSON line, `type`-tagged)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Request {
    /// replay the current conversation as a session start does (the same
    /// caps), `history-begin` reason `request`
    Replay {
        /// opaque, the client's own: echoed in `history-begin` (omitted when
        /// empty), so a relay can route the replay to the watcher that asked
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// the entries of the current segment before `before` (a `seq`), up to
    /// `count` of them (0: `[agent] replay-entries`), under the same
    /// tail and field rules, `history-begin` reason `more`
    ReplayMore {
        before: u64,
        #[serde(default, skip_serializing_if = "is_zero")]
        count: u64,
        /// the stamp of the conversation the client is scrolling; when it
        /// is no longer current the request is skipped (empty: the current)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        conversation: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// "you're under a harness": written by the harness that spawned this
    /// MICA, as the first line on its standard input, before any gate is
    /// answered. It gets no answer. `features` names what the harness does
    /// with MICA's events (`HARNESS_FEATURE_*`); a MICA that never gets the
    /// line, or gets one without a feature, refuses what needs it
    /// (`/open-file-viewer` without `viewer`)
    Harness {
        #[serde(default)]
        features: Vec<String>,
        /// the harness's own version, for diagnostics (omitted when empty)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        version: String,
        /// (since v8.10.0) the path-only links fenced Mac-wide, for every process of every harness,
        /// each as the declared path (omitted when empty). Sent again whenever the set
        /// changes; a MICA keeps the latest line. An older harness leaves it out, so a MICA
        /// under it follows no path-only link (docs/nofollow.md)
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        fenced_links: Vec<String>,
    },
    /// the files of MICA's microspace now open in editors: the whole set,
    /// each relative to the microspace root (as `open-file-editor` names
    /// it), sorted; empty when none. From a harness offering `editor`,
    /// after its `harness` line and whenever the set changes; it gets no
    /// answer. MICA's writing tools note a write to one of them
    /// (docs/editor-protocol.md)
    Editors {
        #[serde(default)]
        paths: Vec<String>,
    },
    /// file mode only: a frame from the view (the editor process), for the
    /// file's conversation: MICA is one more watcher, so it gets every frame
    /// the watchers get, and the answers to its own `view-input` (their
    /// `tag`s its own again). It gets no answer (docs/file-sessions.md)
    ViewEvent {
        payload: crate::editor::Event,
    },
    /// file mode only: the harness followed MICA's file to a new path (a
    /// rename from elsewhere, or a relink): MICA works on `to` from now on,
    /// and writes its `about`. It gets no answer
    FileMoved {
        from: String,
        to: String,
    },
    /// the answer to `shell-run`, `shell-wait` or `shell-interrupt`: the
    /// command's output since the last result for it (`shell::plain_text`,
    /// its tail within `shell::RESULT_CAP_BYTES`, `dropped` the bytes before
    /// it), and where it stands. `status`, `cwd` and `cwd_outside` only when
    /// `done`, the working directories as in the `shell` gate's answer
    ShellResult {
        call: String,
        /// the shell's id (`1`, ..., `!`), whatever the call named it by
        shell: String,
        /// (since v6.4.0) the shell's label, when it has one, so a result can
        /// say `name (2)`; omitted when the shell is unnamed
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        /// the command's id in the shell (as `shell-command` names it to the
        /// watchers)
        id: String,
        state: crate::shell::RunState,
        output: String,
        #[serde(default, skip_serializing_if = "is_zero")]
        dropped: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd_outside: Option<String>,
        /// (since v6.13.0) the command's worker id (`worker::Worker::id`), so
        /// the agent can name the command to `/workers` and `worker-output`;
        /// omitted by a harness without `workers`
        #[deprecated(since = "7.15.0", note = "no longer sent; removed in the next major release (docs/workers.md)")]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        worker: Option<String>,
        /// (since v6.13.0) where the command's output is recorded
        /// (`worker::Worker::record`), once it outlived its call or was long;
        /// omitted when there is no record
        #[deprecated(since = "7.15.0", note = "no longer sent; removed in the next major release (docs/workers.md)")]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        record: Option<String>,
    },
    /// the harness refused a `shell-run`, `shell-wait` or `shell-interrupt`:
    /// nothing ran (and no label changed). `detail` is a line for the model
    /// (omitted when empty)
    ShellRefused {
        call: String,
        reason: crate::shell::Refusal,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        detail: String,
    },
    /// the answer to `start-agent`: the agent is running. `address` is its
    /// `CODE/NAME`, `session` the harness's id for its session (docs/agent-starting.md).
    /// `warning` (since v8.20.0) is a line for the model about the start, such as a role
    /// that was no folder name and started as `other` (omitted when empty)
    AgentStarted {
        req: String,
        address: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        session: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        warning: String,
    },
    /// the answer to `start-agent`: nothing started. `detail` is a line for
    /// the model: MICA's own text for `bad-provider` and `bad-model` (omitted
    /// when empty). `active` lists the microspace's active agents, so the work
    /// can go to one of them by macromail (omitted when empty)
    StartRefused {
        req: String,
        reason: crate::agents::StartRefusal,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        detail: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        active: Vec<crate::agents::AgentEntry>,
    },
    /// the answer to `list-agents`: the microspace's active agents
    Agents {
        req: String,
        #[serde(default)]
        agents: Vec<crate::agents::AgentEntry>,
    },
    /// (since v6.13.0) a scheduled prompt is due: written by the harness to a
    /// MICA that names `worker-due`, at the time (or when the agent is next
    /// running, within the grace). `worker` is the schedule's id and `run` the
    /// id of this run; MICA starts a turn on `prompt` as a `line` of origin
    /// `schedule` would, and sends `worker` events for `run`. The harness holds
    /// it until the turn ends, as it does mail; one that arrives mid-turn is
    /// queued like a `line` and run after the turn, never dropped. Gets no answer
    WorkerDue {
        worker: String,
        run: String,
        prompt: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        label: String,
    },
    /// (since v6.13.0) the answer to `worker-schedule`: the scheduled worker, as
    /// the harness holds it (with its `scheduled` time filled)
    WorkerScheduled {
        req: String,
        worker: crate::worker::Worker,
    },
    /// (since v6.13.0) the answer to `worker-cancel`: the worker is cancelled
    WorkerCancelled {
        req: String,
        worker: String,
    },
    /// (since v6.13.0) the answer to `worker-schedule` or `worker-cancel`:
    /// nothing changed. `detail` is a line for the model (omitted when empty)
    WorkerRefused {
        req: String,
        reason: crate::worker::WorkerRefusal,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        detail: String,
    },
    /// (since v7.18.0; deprecated with `prompt-schedule`) the answer to it: the prompt, as the harness holds it
    PromptScheduled {
        req: String,
        prompt: crate::scheduled_prompt::ScheduledPrompt,
    },
    /// (since v7.18.0) the answer to `prompt-cancel`: `id` is the prompt cancelled (left out when the
    /// request had none), `prompts` the agent's list after it
    PromptCancelled {
        req: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default)]
        prompts: Vec<crate::scheduled_prompt::ScheduledPrompt>,
    },
    /// (since v7.18.0) the answer to `prompt-schedule` or `prompt-cancel` when nothing changed.
    /// `detail` is a line for the model (omitted when empty)
    PromptRefused {
        req: String,
        reason: crate::scheduled_prompt::PromptRefusal,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        detail: String,
    },
    /// urgent mail for the agent: written by the harness at any time, mid-turn
    /// and at a gate included, it gets no answer. `text` is the line the model
    /// reads (it names the message and says to read it before the next step);
    /// `ids` are the macromail ids it covers, for the transcript and the log
    /// (docs/urgent-mail.md). An older MICA skips the line
    UrgentMail {
        text: String,
        #[serde(default)]
        ids: Vec<String>,
    },
    /// (since v8.10.0) the access token of the OAuth MCP server `server`, or `null` when there is none
    /// (`state` says why), sent when MICA asked (`mcp-token-wanted`) and again at every change. Holds a
    /// secret: the macro harness sends it to the stdio client's MICA alone, and nothing logs it
    McpToken {
        server: String,
        #[serde(default)]
        authorization: Option<crate::mcp::Secret>,
        state: McpTokenState,
    },
    /// a note from the harness for the agent to read, such as that the harness
    /// started or is shutting down: written at any time, to a MICA whose
    /// `hello` names `harness-event` (`HELLO_FEATURE_HARNESS_EVENT`); it gets
    /// no answer. `text` is the bare note, which the MICA shows to the model as
    /// `[harness: TEXT]` (docs/harness-event.md)
    HarnessEvent {
        text: String,
    },
    /// a stop of this agent is pending (`active: true`) or withdrawn
    /// (`active: false`: a carry-on, or the stop reached `stopped`): written by
    /// the harness at any time, to a MICA whose `hello` names `stop-pending`
    /// (`HELLO_FEATURE_STOP_PENDING`); it gets no answer. While it is pending the
    /// MICA starts no further tool call and the agent reports the stop; a call
    /// already running finishes. `by` and `at` are the stop's, as in the `stop`
    /// summary field (docs/agent-stop.md)
    StopPending {
        by: String,
        at: String,
        active: bool,
    },
    /// rename the current conversation (the agent that is running) to `name`,
    /// as `/rename-agent` does: written by the harness at any time, to a MICA
    /// whose `hello` names `rename-agent` (`HELLO_FEATURE_RENAME_AGENT`); it
    /// is answered with `agent-renamed` carrying `req`. Only the current
    /// conversation: an inactive one is renamed by the one-shot
    /// `--rename-agent` (docs/rename-agent.md). An older MICA skips the line
    RenameAgent {
        req: String,
        name: String,
    },
    /// (since v6.14.0) where the human is now (`place`), or that it can no longer
    /// be known (`place` null, and `why`: `stale` or `off`): written by the
    /// harness whenever the place it holds changes, to a MICA whose `hello` names `place`
    /// (`place::HELLO_FEATURE_PLACE`) and that was offered it
    /// (`place::HARNESS_FEATURE_PLACE`). MICA keeps the latest, and writes a
    /// `[place: ...]` line into a turn's context when it moved
    /// (docs/place.md). Gets no answer; an older MICA skips the line
    Place {
        /// the place; `null` when it is withdrawn
        #[serde(default)]
        place: Option<crate::place::Place>,
        /// why it was withdrawn: only with a `null` place
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<crate::place::PlaceGone>,
    },
    /// (since v6.16.0) the answer to `pacing-set`: `ok` says the change was made (the new
    /// state follows to every client as a `pacing` event); otherwise nothing changed and
    /// `detail` is a line for the model (the agent is `away`, ...; never "declined", which
    /// is MICA's own gate's; omitted when empty). Only the macro harness writes it, as it
    /// writes `place`, and it refuses one that comes from a watcher. A MICA that never sent
    /// `pacing-set` never sees it
    PacingAnswer {
        req: String,
        ok: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        detail: String,
    },
    /// (since v7.1.0) the answer to `stop-after-turn` or `carry-on`: `ok` says it was done;
    /// otherwise nothing changed and `detail` is a line for the model saying why (omitted when
    /// empty)
    StopAnswer {
        req: String,
        ok: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        detail: String,
    },
    /// (since the next release) the answer to `agent-command`: one result per agent named, in
    /// order; `detail` is a line for the whole request when it was refused as a whole (no agent
    /// named, the asker named, a command that is not allowed; omitted when empty). Only the macro
    /// harness writes it, and it refuses one that comes from a watcher
    AgentCommandResult {
        req: String,
        #[serde(default)]
        results: Vec<crate::agents::CommandResult>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        detail: String,
    },
    /// (since the emergency provider) the answer to `emergency-on` or `emergency-off`: one result
    /// per agent the scope named, in order (`crate::emergency_provider::AgentResult`); `detail` is a line
    /// for the whole request when it was refused as a whole (an invalid scope, no emergency
    /// provider set; omitted when empty). Only the macro harness writes it, and it refuses one
    /// that comes from a watcher. A MICA that never sent either never sees it
    EmergencyResult {
        req: String,
        #[serde(default)]
        results: Vec<crate::emergency_provider::AgentResult>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        detail: String,
    },
    /// (since v8.4.0) the harness brought an agent's shells back after a relaunch: each
    /// `{label, command}` it started again (docs/shells.md, "Resuming shells"). Sent only
    /// to a MICA whose `hello` named `HELLO_FEATURE_SHELLS_RESUMED`; MICA adds the
    /// `[shells resumed: …]` note to the next turn's context
    ShellsResumed {
        #[serde(default)]
        shells: Vec<ResumedShell>,
    },
    /// (since v8.35.0) the harness asks the agent to compact now, while its cache is warm, because
    /// an install is about to change the prompt or the tools (docs/prepare-cold.md). `hashes` are the installed
    /// build's prefix hashes; MICA compares them with its own and skips when they match. Sent only to a MICA
    /// whose `hello` named `HELLO_FEATURE_PREPARE_COLD`; answered with `prepare-cold-result`
    PrepareCold {
        #[serde(default)]
        hashes: crate::cold::PrefixHashes,
    },
}

/// (since v8.4.0) one shell of a `shells-resumed` line
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumedShell {
    pub label: String,
    pub command: String,
}

impl Request {
    /// whether this is a `harness` line naming `feature`
    pub fn harness_offers(&self, feature: &str) -> bool {
        matches!(self, Request::Harness { features, .. } if features.iter().any(|f| f == feature))
    }
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// the notice's voice: harness lines are green, plain lines are not coloured
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Voice {
    /// the harness speaking: status lines, warnings, errors (green)
    Harness,
    /// a plain status line about the model's reply (uncoloured)
    Plain,
}

/// how serious a notice is, for a front end that styles or filters by it
/// (the text still says so too: `[WARNING: ...]`, `[ERROR: ...]`)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    /// something the human should look at; the session carries on
    Warning,
    /// something failed
    Error,
    /// status, notes, slash-command output, `[interrupted]` (last: an unknown
    /// value from a newer sender reads as this)
    #[default]
    #[serde(other)]
    Info,
}

impl Severity {
    pub fn is_info(&self) -> bool {
        *self == Severity::Info
    }
}

/// how much the drawing should make a line stand out
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Attention {
    /// a sandboxed call: ordinary
    Plain,
    /// an unsandboxed or gated call: stop and look
    Stop,
    /// in between (an ungated unsandboxed runner): noted, not alarming
    Warn,
}

/// (since v7.15.0) the `title` line's `step` while a compaction runs: the idle one, the cold check's "Compact
/// first" and one in a turn
pub const STEP_COMPACTING: &str = "compacting";

/// the tab title's activity
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Activity {
    Idle,
    Away,
    Working,
    Question,
    Approval,
}

/// `usage-limits`: what the figures describe, when they were seen, and the
/// windows. The figures are account-wide, so every session on the account
/// reports the same ones: a front end shows the newest by `observed_at`.
/// Every value the provider may lack is optional, and the open-ended ones
/// (`source`, window names, statuses) are strings, passed through as given
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageLimits {
    /// what the figures describe: `claude-subscription` today
    /// (`USAGE_SOURCE_CLAUDE_SUBSCRIPTION`); other sources may come
    pub source: String,
    /// when the sender saw them, epoch seconds
    pub observed_at: i64,
    /// the overall status: `allowed`, `allowed_warning`, `rejected`, ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// when the limiting window resets, epoch seconds
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
    /// the name of the window that limits now (`five_hour`, ...)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limiting_window: Option<String>,
    /// each window's figures, in the provider's order (empty when it gave none)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub windows: Vec<UsageWindow>,
    /// the overage (extra usage) state, when reported
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overage: Option<UsageOverage>,
    /// (since v6.12.0) the Claude Code account the figures are for (its name in
    /// `claude-accounts.json`, docs/claude-accounts.md); absent means `default`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

/// `usage-limits.source` for a Claude subscription's limits
pub const USAGE_SOURCE_CLAUDE_SUBSCRIPTION: &str = "claude-subscription";

/// one usage window: `five_hour`, `seven_day`, ...
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageWindow {
    pub name: String,
    /// the share used, 0 to 1, as the provider gave it (a JSON number: read
    /// it with `fraction()`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utilization: Option<serde_json::Number>,
    /// when the window resets, epoch seconds
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
    /// `allowed`, `allowed_warning`, `rejected`, ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

impl UsageWindow {
    /// the share used, 0 to 1
    pub fn fraction(&self) -> Option<f64> {
        self.utilization.as_ref().and_then(serde_json::Number::as_f64)
    }
}

/// the overage state: every field optional
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageOverage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_use: Option<bool>,
    /// epoch seconds
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
}

impl UsageLimits {
    /// whether these figures replace `held` (the latest of the same `source`
    /// a harness or front end keeps): they were observed no earlier, so a tie
    /// goes to the later arrival (docs/usage-limits.md, "Account-wide")
    pub fn supersedes(&self, held: &UsageLimits) -> bool {
        self.observed_at >= held.observed_at
    }

    /// Claude Code's stream-json `rate_limit_event` (the whole line, or its
    /// `rate_limit_info`) as `usage-limits`, seen at `observed_at`; None when
    /// it is neither. `unifiedWindows` is undocumented: without it, only the
    /// top-level status, reset and limiting window are known
    pub fn from_claude_rate_limit(line: &serde_json::Value, observed_at: i64) -> Option<Self> {
        use serde_json::Value;
        let info = match line.get("type").and_then(Value::as_str) {
            Some("rate_limit_event") => line.get("rate_limit_info")?,
            Some(_) => return None,
            None => line,
        }
        .as_object()?;
        let text = |v: Option<&Value>| v.and_then(Value::as_str).map(str::to_string);
        let epoch = |v: Option<&Value>| v.and_then(Value::as_i64);
        let windows = match info.get("unifiedWindows") {
            Some(Value::Object(windows)) => windows.iter().filter_map(|(name, w)| {
                let w = w.as_object()?;
                Some(UsageWindow {
                    name: name.clone(),
                    utilization: w.get("utilization").and_then(|u| u.as_number().cloned()),
                    resets_at: epoch(w.get("resetsAt")),
                    status: text(w.get("status")),
                })
            }).collect(),
            _ => Vec::new(),
        };
        let overage = UsageOverage {
            status: text(info.get("overageStatus")),
            in_use: info.get("isUsingOverage").and_then(Value::as_bool),
            resets_at: epoch(info.get("overageResetsAt")),
        };
        Some(UsageLimits {
            source: USAGE_SOURCE_CLAUDE_SUBSCRIPTION.into(),
            observed_at,
            status: text(info.get("status")),
            resets_at: epoch(info.get("resetsAt")),
            limiting_window: text(info.get("rateLimitType")),
            windows,
            overage: (overage != UsageOverage::default()).then_some(overage),
            account: None,
        })
    }

    /// the usage endpoint's response body (`GET /api/oauth/usage`, docs/usage-limits.md) as
    /// `usage-limits`, seen at `observed_at`; None when it holds neither window
    ///
    /// - **windows:** the objects `five_hour` and `seven_day`, in that order; a null or missing one is
    ///   left out
    /// - **`utilization`:** the endpoint gives a percent (`24.0` is 24%), read as 0 to 1 (`0.24`); a value
    ///   that is not a number, or is negative, is dropped, never read as zero
    /// - **`resets_at`:** an RFC 3339 string (`2026-11-27T14:30:00Z`) or integer epoch seconds, read as epoch
    ///   seconds; one that can't be read is dropped
    /// - **no `status`, `limiting_window`, `overage` or `account`:** the endpoint gives none; the caller
    ///   tags the account
    pub fn from_oauth_usage(body: &serde_json::Value, observed_at: i64) -> Option<Self> {
        use serde_json::Value;
        let windows: Vec<UsageWindow> = ["five_hour", "seven_day"]
            .into_iter()
            .filter_map(|name| {
                let w = body.get(name)?.as_object()?;
                let utilization = w
                    .get("utilization")
                    .and_then(Value::as_f64)
                    .filter(|p| p.is_finite() && *p >= 0.0)
                    .and_then(|p| serde_json::Number::from_f64((p / 100.0 * 1e6).round() / 1e6));
                let resets_at = w.get("resets_at").and_then(|r| match r {
                    Value::String(text) => parse_rfc3339(text),
                    other => other.as_i64(),
                });
                if utilization.is_none() && resets_at.is_none() {
                    return None;
                }
                Some(UsageWindow { name: name.to_string(), utilization, resets_at, status: None })
            })
            .collect();
        if windows.is_empty() {
            return None;
        }
        Some(UsageLimits {
            source: USAGE_SOURCE_CLAUDE_SUBSCRIPTION.into(),
            observed_at,
            status: None,
            resets_at: None,
            limiting_window: None,
            windows,
            overage: None,
            account: None,
        })
    }
}

/// an RFC 3339 date-time (`2026-11-27T14:30:00Z`, with optional fraction and `+hh:mm` offset) as epoch
/// seconds; None for anything else
fn parse_rfc3339(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    let num = |from: usize, len: usize| -> Option<i64> {
        let digits = b.get(from..from + len)?;
        digits.iter().all(u8::is_ascii_digit).then(|| digits.iter().fold(0, |n, d| n * 10 + i64::from(d - b'0')))
    };
    let sep = |at: usize, want: &[u8]| b.get(at).is_some_and(|c| want.contains(c));
    if !(sep(4, b"-") && sep(7, b"-") && sep(10, b"Tt ") && sep(13, b":") && sep(16, b":")) {
        return None;
    }
    let (year, month, day, hour, minute, second) = (num(0, 4)?, num(5, 2)?, num(8, 2)?, num(11, 2)?, num(14, 2)?, num(17, 2)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let mut at = 19;
    if sep(at, b".") {
        at += 1;
        let start = at;
        while b.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        if at == start {
            return None;
        }
    }
    let offset = match b.get(at)? {
        b'Z' | b'z' if at + 1 == b.len() => 0,
        sign @ (b'+' | b'-') if at + 6 == b.len() && sep(at + 3, b":") => {
            let secs = num(at + 1, 2)? * 3600 + num(at + 4, 2)? * 60;
            if *sign == b'+' { secs } else { -secs }
        }
        _ => return None,
    };
    // days since 1970-01-01 of a proleptic Gregorian date
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

/// money, as the wire carries it (since v6.9.0): an integer count of minor units with its currency
/// and the exponent that turns it into major units: `{"amount_minor":541,"currency":"USD","exponent":2}`
/// is US$5.41. Never a float, and never a number without its currency
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Money {
    pub amount_minor: i64,
    /// an ISO 4217 code as the endpoint gave it (`USD`)
    pub currency: String,
    /// how many of `amount_minor`'s digits are the fraction: 2 for cents
    pub exponent: u32,
}

/// the largest exponent read from the endpoint: a larger one is dropped, as a figure that can't be scaled
/// safely is dropped rather than guessed
pub const MONEY_EXPONENT_MAX: u32 = 6;

impl Money {
    /// whether the two are in the same unit: the same currency and exponent, so their minor units compare
    pub fn same_unit(&self, other: &Money) -> bool {
        self.currency == other.currency && self.exponent == other.exponent
    }

    /// `self` less `other`, or None when they are not in the same unit (or the sum overflows): it never
    /// converts, and an answer may be negative (a spend over its cap)
    pub fn minus(&self, other: &Money) -> Option<Money> {
        if !self.same_unit(other) {
            return None;
        }
        Some(Money { amount_minor: self.amount_minor.checked_sub(other.amount_minor)?, currency: self.currency.clone(), exponent: self.exponent })
    }

    /// for a person: the currency's symbol where there is a well-known one, else its code and a space,
    /// then the amount with `exponent` decimals: `US$5.41`, `-US$0.05`, `JPY 500`. An absurd exponent is
    /// shown as the raw units (`541e-40 USD`) rather than a wrong figure
    pub fn display(&self) -> String {
        let prefix = match self.currency.as_str() {
            "USD" => "US$".to_string(),
            "AUD" => "A$".to_string(),
            "CAD" => "C$".to_string(),
            "NZD" => "NZ$".to_string(),
            "EUR" => "\u{20ac}".to_string(),
            "GBP" => "\u{a3}".to_string(),
            code => format!("{code} "),
        };
        let Some(scale) = 10u128.checked_pow(self.exponent).filter(|_| self.exponent <= 18) else {
            return format!("{}e-{} {}", self.amount_minor, self.exponent, self.currency);
        };
        let units = self.amount_minor.unsigned_abs() as u128;
        let sign = if self.amount_minor < 0 { "-" } else { "" };
        if self.exponent == 0 {
            return format!("{sign}{prefix}{units}");
        }
        format!("{sign}{prefix}{}.{:0width$}", units / scale, units % scale, width = self.exponent as usize)
    }

    /// a money object of the endpoint's `spend` shape (`amount_minor`, `currency`, `exponent`), or None
    /// when any of the three is missing, of the wrong type, or out of range
    fn from_current(value: &serde_json::Value) -> Option<Money> {
        let object = value.as_object()?;
        let amount_minor = object.get("amount_minor")?.as_i64()?;
        let currency = object.get("currency")?.as_str().filter(|c| !c.is_empty())?.to_string();
        let exponent = u32::try_from(object.get("exponent")?.as_u64()?).ok().filter(|e| *e <= MONEY_EXPONENT_MAX)?;
        Some(Money { amount_minor, currency, exponent })
    }
}

/// `usage-spend.error`: why the last fetch failed, in short words and never a body or a header
pub const SPEND_ERRORS: [&str; 4] = ["unauthorised", "rate-limited", "network", "bad-response"];

/// `usage-spend` (since v6.9.0): the account's extra usage as the usage endpoint last gave it: whether
/// it is on, the spend this month, the monthly cap and the prepaid balance. Account-wide, like
/// `usage-limits`, so a front end shows the newest by `fetched_at` (for the same `source`).
///
/// - **Optional means absent:** a figure the endpoint did not give, or gave in a shape that can't be read
///   safely, is left out, never sent as null, never as zero
/// - **`capped`** is true when a monthly cap is set, false when the endpoint says there is none (a null
///   `limit`), and absent when that is not known; `limit` is present only for a cap that could be read
/// - **`balance`** is present only when the endpoint gives a non-null one (it often does not): absent means
///   unknown, never zero, and the cap is never a balance
/// - **`failed_at` and `error`** say the last fetch failed; the figures are the earlier ones, from `fetched_at`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageSpend {
    /// what the figures describe: `claude-subscription` (`USAGE_SOURCE_CLAUDE_SUBSCRIPTION`), as for `usage-limits`
    pub source: String,
    /// when the figures were fetched, epoch seconds (not when they were sent)
    pub fetched_at: i64,
    /// extra usage is turned on for the account
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// the spend this month
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used: Option<Money>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capped: Option<bool>,
    /// the monthly cap; only when `capped` is true
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<Money>,
    /// the prepaid balance, only when the endpoint gives a non-null one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balance: Option<Money>,
    /// the endpoint's own word (`normal`, ...), passed through as given
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity: Option<String>,
    /// the spend reached the cap: the legacy `spend_limit_reached`, or `used` at or over `limit`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_hit: Option<bool>,
    /// the last fetch failed at this time, epoch seconds
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed_at: Option<i64>,
    /// that failure in short words ([`SPEND_ERRORS`]); never a body or a header
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// (since v6.12.0) the Claude Code account the figures are for (docs/claude-accounts.md);
    /// absent means `default`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

impl UsageSpend {
    /// the figures with nothing known yet, for `source` fetched at `fetched_at`
    pub fn empty(source: &str, fetched_at: i64) -> Self {
        UsageSpend {
            source: source.into(),
            fetched_at,
            enabled: None,
            used: None,
            capped: None,
            limit: None,
            balance: None,
            severity: None,
            limit_hit: None,
            failed_at: None,
            error: None,
            account: None,
        }
    }

    /// whether these figures replace `held` (the latest of the same `source`): they were fetched no
    /// earlier, so a tie goes to the later arrival, as for `UsageLimits::supersedes`
    pub fn supersedes(&self, held: &UsageSpend) -> bool {
        self.fetched_at >= held.fetched_at
    }

    /// the same figures, marked as left over from a fetch that failed at `failed_at` for `error` (one of
    /// [`SPEND_ERRORS`]); `fetched_at` stays the earlier fetch's
    pub fn failed(mut self, failed_at: i64, error: &str) -> Self {
        self.failed_at = Some(failed_at);
        self.error = Some(error.into());
        self
    }

    /// the usage endpoint's response body (`GET /api/oauth/usage`, docs/usage-limits.md) as
    /// `usage-spend`, fetched at `fetched_at`; None when it holds neither shape
    ///
    /// - **the current shape,** an object `spend`: `enabled`, `used`, `limit` (null means no cap),
    ///   `balance`, `severity`; each money is `{amount_minor, currency, exponent}`
    /// - **the legacy shape,** an object `extra_usage` (read when there is no `spend` object): `is_enabled`,
    ///   `used_credits` and `monthly_limit` in cents (so exponent 2; `0` or null means no cap), `currency`,
    ///   `spend_limit_reached`
    /// - **tolerant:** any field missing or of the wrong type is left out; a money value without a currency
    ///   (or with an exponent past [`MONEY_EXPONENT_MAX`], or an amount that is not a whole number of minor
    ///   units) is dropped rather than guessed; nothing is ever read as zero
    pub fn from_oauth_usage(body: &serde_json::Value, fetched_at: i64) -> Option<Self> {
        use serde_json::Value;
        let mut spend = UsageSpend::empty(USAGE_SOURCE_CLAUDE_SUBSCRIPTION, fetched_at);
        if let Some(current) = body.get("spend").and_then(Value::as_object) {
            spend.enabled = current.get("enabled").and_then(Value::as_bool);
            spend.used = current.get("used").and_then(Money::from_current);
            match current.get("limit") {
                Some(Value::Null) => spend.capped = Some(false),
                Some(limit) => {
                    spend.limit = Money::from_current(limit);
                    spend.capped = spend.limit.is_some().then_some(true);
                }
                None => {}
            }
            spend.balance = current.get("balance").and_then(Money::from_current);
            spend.severity = current.get("severity").and_then(Value::as_str).map(str::to_string);
            spend.limit_hit = spend.reached();
            return Some(spend);
        }
        let legacy = body.get("extra_usage").and_then(Value::as_object)?;
        let currency = legacy.get("currency").and_then(Value::as_str).filter(|c| !c.is_empty());
        let cents = |value: Option<&Value>| -> Option<Money> {
            Some(Money { amount_minor: whole_minor_units(value?)?, currency: currency?.to_string(), exponent: 2 })
        };
        spend.enabled = legacy.get("is_enabled").and_then(Value::as_bool);
        spend.used = cents(legacy.get("used_credits"));
        match legacy.get("monthly_limit") {
            Some(Value::Null) => spend.capped = Some(false),
            Some(value) => match whole_minor_units(value) {
                Some(0) => spend.capped = Some(false),
                Some(cap) if cap > 0 => {
                    spend.capped = Some(true);
                    spend.limit = cents(Some(value));
                }
                _ => {}
            },
            None => {}
        }
        spend.limit_hit = legacy.get("spend_limit_reached").and_then(Value::as_bool).or_else(|| spend.reached());
        Some(spend)
    }

    /// whether `used` is at or over `limit`, when both are known in one unit
    fn reached(&self) -> Option<bool> {
        let (used, limit) = (self.used.as_ref()?, self.limit.as_ref()?);
        used.same_unit(limit).then_some(used.amount_minor >= limit.amount_minor)
    }
}

/// a JSON number that is a whole number of minor units: an integer, or a float with no fraction (some
/// writers send cents as `541.0`); anything else (a fraction, a string, out of range) is None
fn whole_minor_units(value: &serde_json::Value) -> Option<i64> {
    let number = value.as_number()?;
    if let Some(whole) = number.as_i64() {
        return Some(whole);
    }
    let float = number.as_f64()?;
    (float.fract() == 0.0 && float.abs() < 9.0e15).then_some(float as i64)
}

/// the session proxy's ports on MICA's `hello`: `{"port": P, "open_port":
/// O}`, each omitted when the proxy has none
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxyPorts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_port: Option<u16>,
}

/// the terminal UI's settings, sent inside `hello` to the client that owns
/// this host's terminal: what the host used to hand over in-process (the
/// phase-5 `Settings` struct) --- the drawing templates, the paths the TUI
/// runs against, and the tab-completion names. Session state (the
/// conversation, the provider, the context fill) never comes this way: it
/// arrives on the wire as events
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiSettings {
    /// the prompt template (`[agent] prompt`), tokens unsubstituted
    pub prompt_template: String,
    /// the tab title template (`[agent.tab-title]`)
    pub tab_title_template: String,
    /// the approval gate's alert sound file; empty for none
    pub alert_sound: String,
    /// the microspace: where `$`/`$$` run, and the titles' `{CWD-NAME}`
    pub microspace: String,
    /// readline's history file
    pub history_file: String,
    /// the slash commands' names, for tab completion
    pub completions: Vec<String>,
    /// (since v7.18.0) per command, the values its first argument takes, for tab completion: the
    /// key is the command's canonical name (no `/`), the list as the host knows it at the hello.
    /// Left out when empty; an older host's hello decodes with none
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub arguments: std::collections::BTreeMap<String, Vec<String>>,
}

/// decodes a field that is always sent, as a value or null: the key must be
/// there. (Serde reads a missing `Option` as None; with `deserialize_with` it
/// is an error, which is what makes the field required.)
fn required_nullable<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

/// a human gate's request, one JSON line from core to front end
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum GateRequest {
    /// the context-fill prompt
    Prompt {
        percent: i64,
        /// the binding's label, as `provider-changed`'s `name` is: a shorthand's
        /// name or `<provider>/<model name>`; shown, never parsed
        provider: String,
        /// the current conversation's ID
        conversation: String,
        /// when the prompt cache expires, RFC 3339 in UTC
        /// (`2026-11-13T13:20:00Z`): the last API request plus the core's
        /// cache lifetime, from the harness's idle-compaction timer. Always
        /// sent, null when no lifetime is known (a provider with none); a line
        /// without the key does not decode. A front end ticks the countdown
        /// down locally (v1.92.0)
        #[serde(deserialize_with = "required_nullable")]
        cache_expires_at: Option<String>,
        /// the input size of the agent's last request, in tokens; 0 after a
        /// compaction or a clear. Left out when the harness has no figure:
        /// a front end keeps the last it saw (docs/context-tokens.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tokens: Option<u64>,
        /// the recommended maximum context per call, in tokens; a front end
        /// warns when `tokens` is above it. Left out when the harness has no
        /// setting (docs/context-tokens.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_tokens: Option<u64>,
        /// true when `percent` and `tokens` are the harness's estimate of the
        /// starting context, not a core's figure; left out when false
        /// (docs/context-status.md)
        #[serde(default, skip_serializing_if = "is_false")]
        estimate: bool,
    },
    /// the approval gate: the call's subject and its full detail for `show`
    Approve {
        command: String,
        detail: String,
        /// the ask's id, for a watcher to answer by (maha's `decide`): the
        /// harness's serial of this gate, opaque, unique within the session.
        /// MICA never sets it; a harness that forwards the gate to watchers
        /// stamps it, and it is left out when none (docs/ask-id.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ask: Option<String>,
        /// where the tool being approved came from, as on the banner
        /// (omitted when it is the harness's own or a script's)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<crate::mcp::ToolSource>,
        /// the host a read pass would cover, when the harness offers the `r`
        /// answer (`DECISION_READ_PASS`) at this prompt: approve this call and
        /// every read-only Chrome call on that host until the agent's session
        /// ends. Absent means `r` is not offered, and is left out then. Present
        /// but empty is allowed (the `chrome-tabs` prompt, which has no host:
        /// its pass is per Chrome session): a client offers `r` all the same
        /// and shows the host only when it is not empty. Opaque text, shown and
        /// never parsed (docs/read-pass-answer.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        read_pass_host: Option<String>,
        /// the model's id of the tool call being approved (the `call_id` of its `tool_call`
        /// entry and its `tool-call` audit entry), since v5.19.0: MICA fills it from the call it
        /// gates, and a harness that logs the approval copies it onto its `approval` and
        /// `notification` entries, so a view joins an approval to its call exactly. Left out when
        /// the core has none; an older MICA never sends it (docs/ask-id.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call_id: Option<String>,
        /// whether this gate opens a five-minute pass: `true`, a `5` answer opens it; `false`
        /// (a tool's own y/N, `set-pacing`, the Chrome gates), a `5` approves this call alone.
        /// The micro harness sets it on every gate it sends, and the macro harness and the apps
        /// read it in place of their own copies of the rule. Absent (an older micro harness):
        /// the reader falls back to those rules. Left out when absent, and a present `false` is
        /// sent (since v8.19.0; docs/approve-five-minutes.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        five_minutes: Option<bool>,
        /// (since v6.6.0) the answers the gate offers, in order, when it is
        /// more than approve or decline (the cold-resume gate,
        /// `limits::cold_resume_choices`): a front end shows one button per
        /// choice and answers with the chosen `id` as the `decision`'s
        /// `answer`. Omitted when empty. A front end that doesn't know it
        /// shows y/N: `y` is the `default` choice and any other plain answer
        /// declines (docs/limits.md)
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        choices: Vec<crate::limits::Choice>,
        /// with `choices`, the id of the one to highlight, and what `y` means
        /// (omitted otherwise; absent with choices reads as the first)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default: Option<String>,
    },
    /// the ask-human gate
    Reply {
        request: String,
        /// the ask's id, as on `approve`
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ask: Option<String>,
    },
    /// a `$` (or, `shared`, a `$$`) escape for the front end to run on the
    /// human's own terminal; a front end that can't answers EOF, and nothing
    /// runs (the core never runs an escape itself, from v1.58.0)
    Shell {
        command: String,
        shared: bool,
        /// where to run it: the conversation's working directory, in
        /// `microprotocol_util::workdir` form
        cwd: String,
    },
}

/// the approval answer that grants a read pass: approve this call and every
/// read-only Chrome call on the request's `read_pass_host` until the agent's
/// session ends, a new conversation, a `chrome-close` or Chrome's session
/// ending. At a prompt whose `read_pass_host` is empty (`chrome-tabs`) it
/// covers later `chrome-tabs` calls only, no host (a host's pass also covers
/// `chrome-tabs`). Sent only to an `approve` that carried a `read_pass_host`
/// (docs/read-pass-answer.md)
pub const DECISION_READ_PASS: &str = "r";

/// the human's answer, one JSON line back
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum GateReply {
    /// the prompt gate: one line
    Line {
        text: String,
        /// what the human's editor (or viewer) shows, for "this file" and
        /// "this text": the harness writes it into the message as a line
        /// before `[cwd: …]` (docs/editor-context.md). Absent means none, and
        /// is left out when none (v1.93.0)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        editor_context: Option<EditorContext>,
        /// the shell the human has chosen in the folder session's terminal,
        /// where a `$` or `$$` line runs (the harness answers the `shell`
        /// gate that follows in it). Absent means shell `1`, and is left out
        /// when none (docs/shells.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shell: Option<String>,
        /// where the line came from: `mail` (`ORIGIN_MAIL`) for the harness's
        /// own nudge about waiting mail, `agent` (`ORIGIN_AGENT`) for the task
        /// a starter gave an agent it started. Absent means the human typed it, and
        /// is left out then. MICA records it on the `user` entry it files and
        /// on its `human-input` log record, and its live `entry` echo and the
        /// replay carry it (docs/line-origin.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        origin: Option<String>,
        /// (since the next release) with origin `schedule` (`ORIGIN_SCHEDULE`): the id of the
        /// reminder that fired. Absent otherwise, and left out then
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reminder: Option<String>,
        /// (since the next release) with origin `harness`: who sent the line, an agent's
        /// `CODE/STAMP` (a sent command, docs/agent-command.md). Absent otherwise, and left out
        /// then; an older reader ignores it
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
        /// (since v8.21.0) with origin `mail`: the ids of every message the nudge covers, oldest
        /// first, so MICA can read them itself and show them in the turn (docs/mail-in-prompt.md). Absent
        /// otherwise, and left out when empty; an older MICA ignores it and reads its mail as before
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        mail_ids: Vec<String>,
    },
    /// the prompt gate: go away, as a blank Enter past the threshold would:
    /// MICA re-emits `title` `away` and the prompt, and a failed turn is not
    /// resent. Sent only to a MICA whose `hello` named `pause`
    /// (`HELLO_FEATURE_PAUSE`; docs/pause.md)
    Pause,
    /// the prompt gate: come back from `away` (a pause, or blank Enters past
    /// the threshold): MICA re-emits `title` `idle` and the prompt, files
    /// nothing, starts no turn and resends nothing; a no-op when it is not
    /// away. Sent only to a MICA whose `hello` named `unpause`
    /// (`HELLO_FEATURE_UNPAUSE`; docs/pause.md)
    Unpause,
    /// the prompt gate: ctrl-D (the session quit)
    Quit,
    /// the approval gate: the raw typed answer (y/N/show/5, and `r` when the
    /// request carried a `read_pass_host`; a `: comment` riding it; the chosen
    /// `id` when the request carried `choices`)
    Decision {
        answer: String,
    },
    /// the ask-human gate: the EOF-terminated multiline answer
    Answer {
        text: String,
    },
    /// the `shell` gate's answer: what ran, its output as the terminal showed
    /// it (empty for `$`: only `$$` files it), and its exit code
    Shell {
        command: String,
        output: String,
        code: i64,
        /// where the line's shell finished, inside the microspace, in
        /// `microprotocol_util::workdir` form (as fx-microtoolbox's run-shell reply)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        /// where it finished when that is outside the microspace: the
        /// absolute `pwd -P`, for the harness to refuse. Neither field (not
        /// known): the harness keeps the current one
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd_outside: Option<String>,
    },
    /// ctrl-C at any gate
    Interrupted,
    /// the gate's read hit EOF (an approval reads as a decline)
    Eof,
}

/// the cap on an editor context's selected text, in bytes: past it, the
/// text is left out and `truncated_lines` counts the selection's lines
pub const EDITOR_CONTEXT_TEXT_CAP: usize = 4096;

/// what a message's editor context comes from
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContextKind {
    /// a text editor: a cursor, and maybe a selection
    #[default]
    Editor,
    /// a viewer (an SVG, a PDF): the file alone, no cursor or selection
    Viewer,
}

/// a place in a file, 1-based, as the editor's header shows it
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextPosition {
    pub line: u32,
    pub column: u32,
}

/// a selection, from its start to its end (`to` past `from`)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextSelection {
    pub from: TextPosition,
    pub to: TextPosition,
}

/// the editor (or viewer) the human last focused in the session's
/// microspace, riding a `line` (docs/editor-context.md). Every field is
/// sent, null where it has no value; on decoding, a missing one reads as
/// null (or empty, or `editor`), except `rev`, which must be there
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorContext {
    #[serde(default)]
    pub kind: ContextKind,
    /// the file, relative to the microspace root, `/`-separated
    pub path: String,
    /// null when nothing is selected (and always for a viewer)
    #[serde(default)]
    pub selection: Option<TextSelection>,
    /// null for a viewer
    #[serde(default)]
    pub cursor: Option<TextPosition>,
    /// the selected text; null with no selection, or past the cap
    #[serde(default)]
    pub text: Option<String>,
    /// past the cap: the selection's line count, its text left out (the
    /// agent reads the file); null otherwise
    #[serde(default)]
    pub truncated_lines: Option<u64>,
    /// the microspace's other open editors, relative to its root
    #[serde(default)]
    pub also_open: Vec<String>,
    /// the file's revision, as the editor session counts it (its
    /// `editor-content` `rev`); always sent, null when not known; a context
    /// without the key does not decode. For file sessions, later: today, the
    /// harness may ignore it
    #[serde(deserialize_with = "required_nullable")]
    pub rev: Option<i64>,
}

impl EditorContext {
    /// applies the cap: selected text longer than `EDITOR_CONTEXT_TEXT_CAP`
    /// bytes is left out, and `truncated_lines` counts its lines. A front
    /// end applies it before sending; the harness again, on what it receives
    pub fn capped(mut self) -> Self {
        if let Some(text) = &self.text {
            if text.len() > EDITOR_CONTEXT_TEXT_CAP {
                self.truncated_lines = Some(text.lines().count() as u64);
                self.text = None;
            }
        }
        self
    }
}

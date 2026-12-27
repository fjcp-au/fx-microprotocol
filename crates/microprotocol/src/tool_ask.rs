//! Tools in the toolbox (docs/tools-in-toolbox.md): the harness's own tools run as
//! toolbox built-ins, each a child process, and ask the harness through the toolbox
//! when they need it. This module is the wire for that, from toolbox control protocol
//! [`TOOLBOX_TOOLS_PROTOCOL`].
//!
//! - **the ask channel:** a built-in whose front matter says `asks-harness` gets fd 3
//!   ([`ASK_FD`]) and writes one JSON line on it. The toolbox sends it up as
//!   [`ToolsUp::Ask`]; the harness answers [`ToolsDown::Answer`] of the same `call_id`
//! - **the commands table:** [`ToolsDown::Commands`] lists the slash commands that are
//!   tools ([`CommandEntry`]); the toolbox offers one tool per entry under the command's
//!   own name
//! - **the fixed table:** [`ask_allowed`] says which tool may ask which [`AskKind`]; the
//!   harness accepts an ask only for an approved call in flight
//!
//! Additive, as every wire here: a reader skips a `type` it doesn't know and ignores a
//! field it doesn't know.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// the toolbox control protocol (its `ready` line's `protocol`) from which the ask,
/// answer and commands lines are spoken. A harness sends none of them to a toolbox that
/// says less, and a toolbox that says less keeps the tools in the harness. The shell
/// lines took 11 ([`crate::shell_link::TOOLBOX_SHELLS_PROTOCOL`])
pub const TOOLBOX_TOOLS_PROTOCOL: i64 = 12;

/// the file descriptor a built-in flagged `asks-harness` writes its asks to (one JSON
/// line each: `{"kind": ..., "body": ...}`) and reads the answers from (`{"ok": ...,
/// "body": ...}`); the toolbox adds the `call_id` going up and takes it off coming down
pub const ASK_FD: i32 = 3;

/// the front matter key that flags a built-in as one that asks the harness
pub const ASKS_HARNESS_KEY: &str = "asks-harness";

/// the built-in that runs a slash command, named by the command's own tool
pub const HARNESS_COMMAND_TOOL: &str = "harness-command";

/// what an ask is for, and so what its `body` holds
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AskKind {
    /// a line for maha, relayed; `body` is the event itself, as MICA writes it today
    /// (`{"type": "start-agent", ...}`; the macro ones are built as `macro_lines` builds them), and the harness sets its
    /// `req`. It checks the `type` against the tool and relays the line unchanged, apart from its `req` and,
    /// for a tier start, `provider` and `model`. The
    /// answer waits for maha's answer line.
    /// The answer's `body` is maha's answer event as MICA reads it (`agent-started`,
    /// `start-refused`, `agents`, `stop-answer`), and `ok` is true, `start-refused` and the harness's own tier
    /// refusal included. `ok` is false, with a string reason, for whatever else the harness answers itself
    /// instead of an answer from maha: not in the table, declined, the gate ended, ^C, no answer
    /// from maha in 120 s (the harness's own wait), the link lost.
    /// A `start-agent` for a tier carries `provider` and `model` empty: the harness fills
    /// them from its config before relaying, and answers `start-refused` (`bad-provider` or
    /// `bad-model`) if the tier maps nothing
    Line,
    /// a slash command; `body` is `{"command": name, "arguments": {...}}`
    Command,
    /// `ask-human`; `body` is `{"request": text}`. The answer is the human's reply
    Human,
    /// `ask-yes-no`; `body` is `{"question": text}`. The answer is `yes`, `no` or `cancel`, and
    /// `ID: TEXT` when the human added text (the harness asks through an approval gate with
    /// [`crate::limits::yes_no_cancel_choices`])
    #[serde(rename = "yes-no")]
    YesNo,
    /// `set-progress`; `body` is `{"done": n, "total": n, "label": text}` or `{"clear": true}`
    Progress,
    /// `end-agent`; `body` is `{}`, or holds `reason` (a line) and `keep` (true: no `ended` mark). The agent closes when its turn ends
    End,
    /// a kind this build doesn't know: always refused
    #[serde(other)]
    Unknown,
}

/// what a call to a command's tool needs before it runs (the harness's gate)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateClass {
    /// runs at once
    None,
    /// the human's y/N first, every call
    Approve,
    /// a class this build doesn't know: treated as `Approve`
    #[serde(other)]
    Unknown,
}

/// one slash command offered as a tool
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandEntry {
    /// the command's name, and the tool's (`agent-rename`)
    pub name: String,
    /// what the tool does, for the model
    pub description: String,
    /// when to use it: one line
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub when: String,
    /// the JSON Schema of the arguments (an object schema)
    pub schema: Value,
    pub gate: GateClass,
}

/// one control line from the harness to the toolbox (`type` is the tag)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToolsDown {
    /// the answer to an ask. For a `Line` ask, `body` is maha's answer event (see
    /// [`AskKind::Line`])
    Answer {
        call_id: u64,
        ok: bool,
        /// the result (or, when `ok` is false, the reason)
        #[serde(default)]
        body: Value,
    },
    /// the commands to offer as tools, at start and again whenever they change; the
    /// latest line replaces the earlier
    Commands { commands: Vec<CommandEntry> },
    #[serde(other)]
    Unknown,
}

/// one control line from the toolbox to the harness (`type` is the tag)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToolsUp {
    /// a running tool asks the harness. `call_id` is the forwarded `call`'s own id (the
    /// `call` of the `exec` that started the built-in), not an `mcp_call`'s `id`. A call has
    /// at most one ask waiting. The toolbox built-in has no deadline of its own: the answer,
    /// or the cancel of the call (which stops the built-in), ends its wait. The harness's own
    /// 120 s wait for maha's answer to a `Line` ask is answered as `ok: false` (see [`AskKind::Line`])
    Ask {
        call_id: u64,
        kind: AskKind,
        #[serde(default)]
        body: Value,
    },
    #[serde(other)]
    Unknown,
}

/// the asks a tool may make, by the tool's name: the fixed table the harness checks
/// every ask against. The third column is, for a `line` ask, the line `type`s the tool may
/// send (the `type` of the `Event` MICA writes today, in `ui_events`). A tool not in it (and
/// not a command's) asks nothing
pub const TOOL_ASKS: &[(&str, AskKind, &[&str])] = &[
    ("start-agent", AskKind::Line, &["start-agent"]),
    ("list-agents", AskKind::Line, &["list-agents"]),
    ("stop-agent-after-turn", AskKind::Line, &["stop-after-turn"]),
    ("carry-on-agent", AskKind::Line, &["carry-on"]),
    ("set-pacing", AskKind::Line, &["pacing-set"]),
    ("microspace-list", AskKind::Line, &["microspaces"]),
    ("microspace-new", AskKind::Line, &["make-microspace"]),
    ("agent-sleep", AskKind::Line, &["pause"]),
    ("agent-sleep-idle", AskKind::Line, &["pause"]),
    ("agent-wake", AskKind::Line, &["unpause"]),
    ("mail-recipient", AskKind::Line, &["nominate"]),
    ("agent-relink", AskKind::Line, &["relink", "repair"]),
    ("mail-deliver", AskKind::Line, &["mover-deliver"]),
    ("mail-mover-restart", AskKind::Line, &["mover-restart"]),
    // since v8.34.0: the agent's `resume-start`, sent as the `resume-go` line (docs/tool-surface.md)
    ("resume-start", AskKind::Line, &["resume-go"]),
    // since the release after v8.37.0 (232635): `agent-archive`, sent as the `archive-conversation` line
    ("agent-archive", AskKind::Line, &["archive-conversation"]),
    ("ask-human", AskKind::Human, &[]),
    // since the release after v8.49.0 (175820): `ask-yes-no`, a question that yes, no or cancel answers
    ("ask-yes-no", AskKind::YesNo, &[]),
    ("set-progress", AskKind::Progress, &[]),
    ("end-agent", AskKind::End, &[]),
];

/// whether the tool `tool` may make this ask:
/// - `Unknown` is never allowed
/// - `Command`: `body.command` is the tool's own name, and the commands table lists the tool
/// - `Line`: `body.type` is one of the tool's line types in [`TOOL_ASKS`]
/// - the others: the tool's kind in [`TOOL_ASKS`] is `kind`
pub fn ask_allowed(tool: &str, kind: AskKind, body: &Value, commands: &[CommandEntry]) -> bool {
    match kind {
        AskKind::Unknown => false,
        AskKind::Command => body.get("command").and_then(Value::as_str) == Some(tool) && commands.iter().any(|c| c.name == tool),
        AskKind::Line => {
            let Some(line) = body.get("type").and_then(Value::as_str) else { return false };
            TOOL_ASKS.iter().any(|(t, k, lines)| *t == tool && *k == kind && lines.contains(&line))
        }
        _ => TOOL_ASKS.iter().any(|(t, k, _)| *t == tool && *k == kind),
    }
}

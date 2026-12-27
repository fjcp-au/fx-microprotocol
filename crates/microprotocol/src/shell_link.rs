//! An agent's shells belong to it (docs/agent-shells.md): the toolbox starts and holds
//! them, and the macro harness only relays. This module is the wire for that, from
//! v8.11.0 and toolbox control protocol [`TOOLBOX_SHELLS_PROTOCOL`].
//!
//! - **the shell link** (maha to the toolbox and back): a socket pair maha makes when it
//!   spawns MICA, named by [`SHELLS_FD_ENV`]. [`LinkUp`] goes toward maha, [`LinkDown`]
//!   comes from it, as JSON lines; every frame but a few names its `shell`
//! - **the control lines** (miha and the toolbox, on the toolbox control link):
//!   [`ShellsDown`] and [`ShellsUp`]
//! - **the resume record** in the agent's package: [`ShellsFile`] (`shells.json`) and
//!   [`StoppedFile`] (`stopped.json`)
//!
//! Additive, as every wire here: a reader skips a `type` it doesn't know and ignores a
//! field it doesn't know. The shells' own frames are `shell`'s: [`Origin`], [`Stdin`],
//! [`ShellInfo`], [`Refusal`] and the base64 `data`.

use serde::{Deserialize, Serialize};

pub use crate::shell::{Origin, Refusal, ShellInfo, Stdin};

/// the toolbox control protocol (its `ready` line's `protocol`) from which the shell
/// lines, the identity rows and the stop order are spoken. A harness sends none of them
/// to a toolbox that says less, and a toolbox that says less keeps today's path
/// (a shell per call, spawned by the harness). OAuth took 10
/// ([`crate::mcp::TOOLBOX_MCP_AUTH_PROTOCOL`])
pub const TOOLBOX_SHELLS_PROTOCOL: i64 = 11;

/// the feature a toolbox reports in `--features` when it holds the agent's shells (the
/// shell tools, the identity rows, the stop order). The same name as
/// [`crate::ui_events::HARNESS_FEATURE_AGENT_SHELLS`] and `HELLO_FEATURE_AGENT_SHELLS`
pub const TOOLBOX_FEATURE_AGENT_SHELLS: &str = "agent-shells";

/// the environment variable that names the link's file descriptor, in MICA's environment
/// and in the toolbox's. It is close-on-exec for every other child: the toolbox never
/// passes it to a shell or a command, and drops the variable from their environment
pub const SHELLS_FD_ENV: &str = "MICA_SHELLS_FD";

/// the file in the agent's package that holds the shells to rerun at every start
pub const SHELLS_FILE: &str = "shells.json";

/// the file in the agent's package that holds the commands a clean stop interrupted
pub const STOPPED_FILE: &str = "stopped.json";

/// the `version` of [`ShellsFile`] and [`StoppedFile`]
pub const FILE_VERSION: u32 = 1;

/// one frame up the link, the toolbox to maha (`type`-tagged)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum LinkUp {
    /// the first frame the toolbox sends on the link at every start: close every shell you
    /// hold for this link. A toolbox that crashed sent no `shell-closed`, and the new one
    /// numbers its shells again from `1`. A line a crash cut off is dropped at the next
    /// newline, so the reader resyncs
    #[serde(rename = "shells-reset")]
    Reset,
    /// a shell is open: `shell` is its id (`1`, `2`, ..., `!`), `cwd` absolute. `req` echoes
    /// the `shell-open` it answers, and is left out for a shell the agent's own tool opened
    #[serde(rename = "shell-opened")]
    Opened {
        shell: String,
        cwd: String,
        sandboxed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        req: String,
    },
    /// the shell's terminal bytes, base64, in order, prompts and echoes too
    #[serde(rename = "shell-output")]
    Output { shell: String, data: String },
    /// a command started: the mark that opens its row. `call` is the agent's tool call, omitted for a `$` line
    #[serde(rename = "shell-command")]
    Command {
        shell: String,
        id: String,
        command: String,
        origin: Origin,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        call: String,
    },
    /// a command ended: its status, how long it ran, where it ended (absolute)
    #[serde(rename = "shell-done")]
    Done {
        shell: String,
        id: String,
        status: i64,
        duration_ms: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
    },
    /// the shell's summary changed: its state, command and counts (`ShellInfo`)
    #[serde(rename = "shell-info")]
    Info { shell: String, info: ShellInfo },
    /// the shell ended (an `exit`, a close, a stop): `status` is the shell's, when it has one
    #[serde(rename = "shell-closed")]
    Closed {
        shell: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<i64>,
    },
    /// a `shell-open` was refused (`reason`: `busy` at the shell limit, `failed` when the shell couldn't start)
    #[serde(rename = "shell-open-refused")]
    OpenRefused {
        sandboxed: bool,
        reason: Refusal,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        detail: String,
        /// echoes the `shell-open`'s `req`
        #[serde(default, skip_serializing_if = "String::is_empty")]
        req: String,
    },
    /// a frame this build doesn't know
    #[serde(other)]
    Unknown,
}

/// one frame down the link, maha to the toolbox (`type`-tagged). They are the apps' frames
/// (`shell::WatcherInput`), unchanged in meaning, after maha's own gate for `!`
/// (item 204959): the toolbox enforces the shell limit, for the agent's opens and the
/// human's alike
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum LinkDown {
    /// open a shell: the next sandboxed one, or with `sandboxed` false the unsandboxed one `!`.
    /// `req` is the sender's own token, echoed on the `shell-opened` or `shell-open-refused`
    /// that answers it, so several watchers can tell whose open it was
    #[serde(rename = "shell-open")]
    Open {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        req: String,
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        sandboxed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rows: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cols: Option<u16>,
    },
    /// hang a shell up (SIGHUP, and the stop order of the docs); never shell `1`
    #[serde(rename = "shell-close")]
    Close { shell: String },
    /// the size's controller changed; with `rows` and `cols` (both or neither) the terminal is sized too
    #[serde(rename = "shell-take-control")]
    TakeControl {
        shell: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rows: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cols: Option<u16>,
    },
    /// a ^C to the shell's running command, only when `id` is its running one
    #[serde(rename = "shell-stop")]
    Stop { shell: String, id: String },
    /// the human's keys, base64, written to the terminal while a command runs
    #[serde(rename = "shell-input")]
    Input { shell: String, data: String },
    /// the terminal's size
    #[serde(rename = "shell-resize")]
    Resize { shell: String, rows: u16, cols: u16 },
    /// a `$` or `$$` line the human typed: run `command` in `shell`, after those queued
    /// (`origin` is `human` or `human-shared`). The only command maha runs; every other
    /// comes from the agent's tools. A line for a shell that isn't open is dropped, as a
    /// `shell-stop` is. `cwd` is the shell's directory as maha last saw it, for the row:
    /// the line runs in the shell's own directory
    #[serde(rename = "shell-line")]
    Line {
        shell: String,
        id: String,
        command: String,
        origin: Origin,
        #[serde(default)]
        stdin: Stdin,
        cwd: String,
    },
    /// a frame this build doesn't know
    #[serde(other)]
    Unknown,
}

fn yes() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// a shell that runs a command, in a `busy_shells` answer
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusyShell {
    /// the shell's id
    pub shell: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// the running command's first line, cut to `shell::COMMAND_TEXT_MAX`
    pub command: String,
    /// the shell was started with `resume`: it doesn't count as busy for the agent's own restart
    #[serde(default, skip_serializing_if = "is_false")]
    pub resume: bool,
}

/// one shell to rerun at every start, in [`ShellsFile`]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeShell {
    pub label: String,
    pub cwd: String,
    pub command: String,
}

/// one command a clean stop interrupted, in [`StoppedFile`]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoppedShell {
    pub label: String,
    pub command: String,
}

/// `shells.json` in the agent's package: the shells started with `resume`, rerun at every
/// start. The toolbox is its one writer
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellsFile {
    pub version: u32,
    #[serde(default)]
    pub shells: Vec<ResumeShell>,
}

impl Default for ShellsFile {
    fn default() -> Self {
        ShellsFile { version: FILE_VERSION, shells: Vec::new() }
    }
}

/// `stopped.json` in the agent's package: what a clean stop interrupted. The toolbox is
/// its one writer, replacing it whole at a clean stop. miha reads it at the next start for
/// the `[shells stopped by the restart: ...]` note, and then deletes it, so the note
/// shows once
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoppedFile {
    pub version: u32,
    #[serde(default)]
    pub shells: Vec<StoppedShell>,
}

impl Default for StoppedFile {
    fn default() -> Self {
        StoppedFile { version: FILE_VERSION, shells: Vec::new() }
    }
}

/// one control line down, miha to the toolbox (`type`-tagged), toolbox protocol
/// [`TOOLBOX_SHELLS_PROTOCOL`] and up. A reader that has several such enums (this one and
/// `mcp::McpDown`) dispatches on `type`, or tries them in a fixed order and treats
/// `Unknown` as "not mine": the first enum's `Unknown` must not end the search
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ShellsDown {
    /// the agent's identity, sent at start and again on a rename or a package move: the
    /// toolbox puts the latest values into every later tool call and shell command
    /// (`MICA_AGENT`, `MICA_HOME`, `MICA_AGENT_TMP`), never into its own environment.
    /// `package` is the agent's package folder, where `shells.json` lives. `agent_shells`
    /// says the harness offers `agent-shells`: the toolbox starts and holds the shells
    ShellsIdentity {
        agent: String,
        home: String,
        tmp: String,
        package: String,
        #[serde(default)]
        agent_shells: bool,
    },
    /// ask which shells run a command: answered by `busy_shells`, for the agent's own restart
    BusyShells { id: String },
    /// a line this build doesn't know
    #[serde(other)]
    Unknown,
}

/// one control line up, the toolbox to miha
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ShellsUp {
    /// the answer to `busy_shells`: the shells that run a command, none when all are idle
    BusyShells {
        id: String,
        #[serde(default)]
        shells: Vec<BusyShell>,
    },
    /// the shells the toolbox reran at its start (`shells.json`), for the `[shells resumed: ...]` note
    ShellsResumed {
        #[serde(default)]
        shells: Vec<crate::ui_events::ResumedShell>,
    },
    /// a line this build doesn't know
    #[serde(other)]
    Unknown,
}

//! A folder session's shells (docs/shells.md): the folder's conversation and
//! its terminal, side by side. Each shell is a long-running bash on a
//! pseudo-terminal, run by a shell process (`fx-microtoolbox --shell`) under
//! the microspace's sandbox for its whole life (the unsandboxed shell, `!`,
//! under none); the agent's commands and the human's `$` and `$$` lines run
//! in the same shells, one at a time per shell, and the terminal shows them
//! all.
//!
//! Three links, each its own frames:
//! - **the shell process and the harness:** `Event` (down, the process's
//!   standard output) and `Input` (up, its standard input), JSON lines
//! - **the harness and its front ends:** `WatcherEvent` and `WatcherInput`,
//!   in the harness protocol's `event` and `input` payloads of the folder's
//!   agent session; and `ShellInfo` in its summary's `shells`
//! - **MICA and the harness:** `ui_events::Event::ShellRun`, `ShellWait`,
//!   `ShellInterrupt` (out) and `Request::ShellResult`, `ShellRefused` (in),
//!   when the `harness` line offers `shells` (`HARNESS_FEATURE_SHELLS`); labels
//!   (since v6.4.0) only when it offers `shell-labels`
//!   (`HARNESS_FEATURE_SHELL_LABELS`)
//!
//! A terminal's traffic is bytes, not text: every `data` is base64 (the
//! standard alphabet, padded), as the harness protocol's terminal sessions
//! have it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// the shell process: `fx-microtoolbox --shell --microspace ROOT --cwd DIR
/// --rows R --cols C [--unsandboxed]`, run in the microspace's root
pub const PROCESS_FLAG: &str = "--shell";

/// the shell's first working directory, absolute (the conversation's)
pub const CWD_FLAG: &str = "--cwd";

/// the terminal's first size
pub const ROWS_FLAG: &str = "--rows";
pub const COLS_FLAG: &str = "--cols";

/// the unsandboxed shell: no seatbelt profile, no proxy
pub const UNSANDBOXED_FLAG: &str = "--unsandboxed";

/// the session proxy's enforcing port, for a sandboxed shell's network
/// (MICA's `hello`'s `proxy.port`); without it, no network
pub const PROXY_PORT_FLAG: &str = "--proxy-port";

/// the session proxy's open port, for shell `!` (`proxy.open_port`)
pub const OPEN_PROXY_PORT_FLAG: &str = "--open-proxy-port";

/// the unsandboxed shell's name
pub const UNSANDBOXED: &str = "!";

/// the first shell's name, started with the session; the others are `2`,
/// `3`, ... up to `MAX_SANDBOXED`
pub const FIRST: &str = "1";

/// the most sandboxed shells a folder session has at once
pub const MAX_SANDBOXED: usize = 4;

/// the most characters of a shell's label (since v6.4.0)
pub const LABEL_MAX: usize = 24;

/// whether `s` is a shell's id: `1` to `MAX_SANDBOXED`, or `!` (the number stays the id; a label
/// is a name on top of it)
pub fn is_shell_id(s: &str) -> bool {
    s == UNSANDBOXED || s.parse::<usize>().is_ok_and(|n| (1..=MAX_SANDBOXED).contains(&n) && n.to_string() == s)
}

/// whether `s` may be a shell's label (since v6.4.0): a slug of lower-case ASCII letters, digits and
/// hyphens, 1 to `LABEL_MAX` characters, starting and ending with a letter or digit with no doubled
/// hyphen (as an agent's name), and never a bare number (so a label can't be taken for an id) nor `!`.
/// A harness refuses anything else as `bad-label`; uniqueness among a session's open shells is its to
/// check (`label-taken`)
pub fn is_valid_label(s: &str) -> bool {
    let alnum = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let bytes = s.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= LABEL_MAX
        && bytes.iter().all(|&b| alnum(b) || b == b'-')
        && alnum(bytes[0])
        && alnum(bytes[bytes.len() - 1])
        && !s.contains("--")
        && !bytes.iter().all(u8::is_ascii_digit)
}

/// the most bytes of one command's output a `shell-result` carries: past
/// it, the start is dropped (`dropped`), the end kept
pub const RESULT_CAP_BYTES: usize = 1024 * 1024;

/// how long `shell-interrupt` waits for the command to end, when its
/// `timeout` is not given (seconds)
pub const INTERRUPT_WAIT_SECS: u64 = 5;

/// who a command is from, and so who is told of it
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    /// the agent's `run-shell` (or, in shell `!`, `run-shell-unsandboxed`)
    Agent,
    /// the human's `$` line: the model is not told
    Human,
    /// the human's `$$` line: the model is told, the line and its output
    HumanShared,
}

/// a command's standard input
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stdin {
    /// `</dev/null`: the agent's, so nothing waits on a prompt nobody sees
    /// (the human's keys still reach the terminal: a ^C, a pager's `q`)
    #[default]
    None,
    /// the terminal: the human's `$` and `$$` lines, for a prompt or a pager
    Terminal,
}

/// one frame down, the shell process to the harness (`type`-tagged)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Event {
    /// the shell is up and at its first prompt: commands may come. `cwd`
    /// absolute, as OSC 7 gives it
    #[serde(rename = "shell-ready")]
    Ready { cwd: String },
    /// what the shell wrote to its terminal, base64: everything, prompts
    /// and echoes included, in order. `id` is the running command's, for the
    /// bytes between its output-start and end marks (OSC 133 C and D);
    /// omitted for the rest
    #[serde(rename = "shell-output")]
    Output {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        id: String,
        data: String,
    },
    /// a command left the queue and runs now
    #[serde(rename = "shell-started")]
    Started { id: String },
    /// a command ended: its exit status (`$?`: 130 after a ^C) and the
    /// directory it ended in, absolute
    #[serde(rename = "shell-done")]
    Done { id: String, status: i64, cwd: String },
    /// the shell itself ended (an `exit`, a crash): the process ends after
    /// it, and every queued command with it, unrun
    #[serde(rename = "shell-exited")]
    Exited { status: i64 },
    /// (since v8.15.0) the running command printed the sleep mark: `id` is the command's; `seconds`
    /// the length it gave, whole seconds rounded up (at most [`SLEEP_MAX_SECS`]), absent when it gave
    /// none or a bad one (docs/shells.md, "The sleep mark")
    #[serde(rename = "shell-sleep")]
    Sleep {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seconds: Option<u64>,
    },
    /// (since v8.15.0) the running command printed the wake mark
    #[serde(rename = "shell-wake")]
    Wake { id: String },
    /// a frame this build doesn't know
    #[serde(other)]
    Unknown,
}

/// one frame up, the harness to the shell process (`type`-tagged)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Input {
    /// run a command, after those queued. `id` the harness's, unique in the
    /// shell; `cwd` absolute: where it runs (the process `cd`s there first
    /// when the shell is elsewhere). `filter` (since v1.105.0): a regex
    /// (Rust `regex` syntax) the process judges each output line by, writing
    /// the `sent` mark on those that match (docs/shells.md, "The filter");
    /// omitted: no filtering. `env` (since v5.11.0): the agent's identity
    /// for this one command, as variable names to values (`MICA_AGENT`,
    /// `MICA_CONVERSATION`, `MICA_AGENT_TMP`, `MICA_CONVERSATION_TMP`): the
    /// process sets them for that command and unsets them when a `Run` has
    /// none, so a stale identity never lingers; empty or omitted: none, and
    /// none is written (docs/shells.md, "Up, the harness to the process")
    #[serde(rename = "shell-run")]
    Run {
        id: String,
        command: String,
        origin: Origin,
        stdin: Stdin,
        cwd: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<String>,
        /// (since v1.106.0) the first and last N matching lines the model gets
        #[serde(default, skip_serializing_if = "Option::is_none")]
        head: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tail: Option<u64>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        env: BTreeMap<String, String>,
    },
    /// ^C to the running command's process group; nothing when idle.
    /// Queued commands stay queued
    #[serde(rename = "shell-interrupt")]
    Interrupt {},
    /// drop a queued command: answered `shell-done {id, status: 130}` with
    /// the shell's directory, and no `shell-started`. For a running command
    /// it is a `shell-interrupt`; for one ended or unknown, nothing
    #[serde(rename = "shell-cancel")]
    Cancel { id: String },
    /// the human's keys, base64, written to the terminal while a command
    /// runs; dropped when idle (the human types commands as `$` lines)
    #[serde(rename = "shell-input")]
    Input { data: String },
    /// the terminal's size (SIGWINCH to the foreground program)
    #[serde(rename = "shell-resize")]
    Resize { rows: u16, cols: u16 },
}

/// one shell, in the folder session's summary (`shells`, in order: `1`,
/// `2`, ..., then `!`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellInfo {
    /// `1`, `2`, ...; `!` for the unsandboxed one
    pub name: String,
    pub sandboxed: bool,
    /// a command runs (others may wait behind it)
    pub busy: bool,
    /// (since v6.4.0) the name the agent gave the shell (`is_valid_label`), unique among the session's
    /// open shells; absent while the shell is unnamed, which a front end shows by its number
    /// (docs/shells.md, "Labels")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// (since v6.1.0) the shell's current command: the running or queued one, and with none the oldest
    /// ended one still waiting for `shell-wait`; absent while the shell is idle (docs/shells.md, "The
    /// summary's `command`")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<ShellCommandInfo>,
    /// (since v6.1.0) how many more commands wait behind `command`; absent when none
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queued: Option<u32>,
    /// (since v6.1.0) how many ended agent commands wait for `shell-wait`, besides the one `command`
    /// shows; absent when none
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncollected: Option<u32>,
    /// (since v6.13.0) the shell's worker id (`worker::Worker::id`: the shell is the persistent
    /// worker), so a client can match the shell to the `workers` of the summary; absent from a harness
    /// without `workers` (docs/workers.md)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker: Option<String>,
    /// (since v7.13.0) the shell's Level 3 state (`starting`, `stopping`, `running`, `idle`,
    /// `needs-approval`, or `done` once ended); omitted by an older harness (docs/workers.md, "States")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<crate::worker::WorkerStatus>,
}

/// the most characters of a command's first line that `ShellCommandInfo::text` keeps
pub const COMMAND_TEXT_MAX: usize = 120;

/// a shell's current command, in its `ShellInfo` (since v6.1.0)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellCommandInfo {
    /// the command's id, unique in the shell: the one `shell-stop` names
    pub id: String,
    /// the command's first line, cut to `COMMAND_TEXT_MAX` characters
    pub text: String,
    pub origin: Origin,
    pub state: CommandState,
    /// when it started (RFC 3339, the Mac's local offset, to the second); for a queued command, when it
    /// was queued
    pub started: String,
    /// when it ended, in the same form; only once it has
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<String>,
    /// its exit status, once it has ended (130 after a ^C)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<i64>,
    /// (since v8.15.0) when a sleeping command wakes (RFC 3339, the Mac's local offset, to the second):
    /// present while the shell's `status` is `sleeping` and the command gave a length; absent otherwise
    /// (docs/shells.md, "The sleep mark")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wakes: Option<String>,
}

/// where a shell's current command stands (since v6.1.0)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CommandState {
    /// waiting behind another command in the shell
    Queued,
    /// runs, and an agent's call waits on it (or it is a human's line)
    Running,
    /// runs, and the agent's call was answered `running` and moved on
    Background,
    /// ended with status 0, not yet collected by the agent
    Finished,
    /// ended with a status other than 0 and 130, not yet collected
    Failed,
    /// ended with 130 (a ^C), not yet collected
    Stopped,
    /// a state a newer harness sends: a reader shows it as `running`
    #[serde(other, skip_serializing)]
    Unknown,
}

impl CommandState {
    /// whether the command counts towards the agent's background badge: `background`, or ended and
    /// not yet collected
    pub fn is_background(self) -> bool {
        matches!(self, CommandState::Background | CommandState::Finished | CommandState::Failed | CommandState::Stopped)
    }
}

impl ShellInfo {
    /// the agent's background count: per shell, `command` when its state is background or an ended
    /// one waiting to be collected, plus `uncollected`
    pub fn background_count(&self) -> u32 {
        let own = u32::from(self.command.as_ref().is_some_and(|c| c.state.is_background()));
        own + self.uncollected.unwrap_or(0)
    }
}

/// one frame down, the harness to a folder session's watchers (in `event`'s
/// `payload`), `shell` naming the shell
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum WatcherEvent {
    /// the shell's terminal bytes, base64, to every watcher; a late
    /// watcher's first is a redraw, as a terminal session's catch-up
    #[serde(rename = "shell-output")]
    Output { shell: String, data: String },
    /// the shell's terminal size, and whether this watcher controls it, as
    /// a terminal session's `size`
    #[serde(rename = "shell-size")]
    Size { shell: String, rows: u16, cols: u16, control: bool },
    /// a command starts running: the transcript's row, which leads to it in
    /// the terminal. `call` is the agent's tool call (its `tool-banner`'s
    /// `call`), omitted for a `$` or `$$` line
    #[serde(rename = "shell-command")]
    Command {
        shell: String,
        id: String,
        command: String,
        origin: Origin,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        call: String,
    },
    /// a command ended: its status, how long it ran, where it ended (in
    /// `microprotocol_util::workdir` form; omitted when outside the microspace)
    #[serde(rename = "shell-done")]
    Done {
        shell: String,
        id: String,
        status: i64,
        duration_ms: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
    },
    /// a frame this build doesn't know
    #[serde(other)]
    Unknown,
}

/// one frame up, a watcher to the harness (in `input`'s `payload`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum WatcherInput {
    /// keys or a paste, base64, from any watcher: written to the terminal
    /// while a command runs, dropped when idle
    #[serde(rename = "shell-input")]
    Input { shell: String, data: String },
    /// sizes the terminal: the watcher in control only
    #[serde(rename = "shell-resize")]
    Resize { shell: String, rows: u16, cols: u16 },
    /// makes the sender the size's controller; with `rows` and `cols` (both
    /// or neither) it sizes the terminal too
    #[serde(rename = "shell-take-control")]
    TakeControl {
        shell: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rows: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cols: Option<u16>,
    },
    /// opens a shell: the next sandboxed one (refused at `MAX_SANDBOXED`),
    /// or with `sandboxed` false the unsandboxed one (refused when open)
    #[serde(rename = "shell-open")]
    Open {
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        sandboxed: bool,
    },
    /// closes a shell, hanging it up (SIGHUP, as a terminal's close); never
    /// shell `1`, which lives as long as the session
    #[serde(rename = "shell-close")]
    Close { shell: String },
    /// (since v6.1.0) stops a command: a ^C to the running command's process group, as the agent's own
    /// interrupt does, which reaches a program that has put the terminal in raw mode. `id` is the
    /// command's (`ShellCommandInfo::id`): the harness sends the ^C only when it is the shell's running
    /// command, and otherwise does nothing, quietly and with no frame back (a queued command, an ended
    /// one, an idle shell, an unknown shell or id)
    #[serde(rename = "shell-stop")]
    Stop { shell: String, id: String },
}

fn yes() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

/// where a `shell-result`'s command stands
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunState {
    /// it ended: `status` and the working directory are given
    Done,
    /// the timeout came first: it runs on in the shell, which stays busy;
    /// `shell-wait` collects the rest
    Running,
    /// the timeout came while it waited behind another command
    Queued,
}

/// why the harness refused a `shell-run`, `shell-wait` or `shell-interrupt`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Refusal {
    /// no shell named so is open
    NoShell,
    /// every sandboxed shell is busy, `MAX_SANDBOXED` of them, and none was
    /// named: wait on one, or name one to queue behind it
    Busy,
    /// `shell-wait` on a shell with nothing running and nothing uncollected
    Idle,
    /// the shell couldn't start, or ended (`detail` says how)
    Failed,
    /// `shell-interrupt`'s `of_call` names no open `shell-run` or
    /// `shell-wait`: it was answered already, or never sent; or the line
    /// gave both `shell` and `of_call`, or neither
    NoCall,
    /// (since v6.4.0) a `shell-run`'s `label` is already another open shell's
    LabelTaken,
    /// (since v6.4.0) a `shell-run`'s `label` is not a label (`is_valid_label`)
    BadLabel,
    /// (since v6.19.0) a `shell-run` whose `sandboxed` is `true` landed in the
    /// host shell `!`: the sandboxed `run-shell` never reaches it, whatever
    /// `shell` it names (by id or by label). Nothing ran. An older reader
    /// reads it as `other` (docs/shells.md, "The agent's commands")
    SandboxedHost,
    /// a reason this build doesn't know
    #[serde(other)]
    Other,
}

/// a terminal's output as text for the model: UTF-8 read lossily, the
/// colour, cursor and OSC codes dropped, `\r\n` as `\n`, a line redrawn after
/// a lone `\r` (a progress bar) keeping its last drawing, and a backspace
/// taking the character before it
pub fn plain_text(bytes: &[u8]) -> String {
    let text = crate::context::strip_ansi(&String::from_utf8_lossy(bytes));
    let mut out = String::with_capacity(text.len());
    let mut line_start = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' if chars.peek() == Some(&'\n') => {}
            '\r' => out.truncate(line_start),
            '\n' => {
                out.push('\n');
                line_start = out.len();
            }
            '\u{8}' => {
                if out.len() > line_start {
                    out.pop();
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// the OSC code of the kind mark (docs/shells.md, "The kind mark")
pub const MARK_OSC: &str = "7717";

/// the SGR a harness shows an agent's command in: bright white, bold
pub const AGENT_COMMAND_SGR: &str = "\x1b[1;97m";

/// what a row of a shell's output is, as the kind mark says
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// a prompt, with no command on it yet
    Prompt,
    /// a command, shown after the prompt; `origin` is who it is from (None
    /// when the mark gave none, or one this build doesn't know)
    Command { origin: Option<Origin> },
    /// standard output
    Stdout,
    /// standard error
    Stderr,
}

impl Origin {
    /// the name on the wire (`agent`, `human`, `human-shared`)
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Agent => "agent",
            Origin::Human => "human",
            Origin::HumanShared => "human-shared",
        }
    }

    fn from_name(name: &str) -> Option<Origin> {
        [Origin::Agent, Origin::Human, Origin::HumanShared].into_iter().find(|o| o.as_str() == name)
    }
}

/// the bytes of a kind mark: `ESC ] 7717 ; kind=K [; origin=O] BEL`
pub fn mark_bytes(kind: Kind) -> Vec<u8> {
    let body = match kind {
        Kind::Prompt => "kind=prompt".to_string(),
        Kind::Stdout => "kind=stdout".to_string(),
        Kind::Stderr => "kind=stderr".to_string(),
        Kind::Command { origin: None } => "kind=command".to_string(),
        Kind::Command { origin: Some(o) } => format!("kind=command;origin={}", o.as_str()),
    };
    format!("\x1b]{MARK_OSC};{body}\x07").into_bytes()
}

/// a kind mark from its OSC parameters after `7717`, as a terminal
/// emulator's handler gets them (`kind=command`, `origin=agent`, each its
/// own parameter; a handler given the rest as one string splits it on `;`
/// first, or calls [`parse_mark_text`]). Unknown keys are ignored; None when
/// there is no `kind`, or one this build doesn't know
pub fn parse_mark(params: &[&[u8]]) -> Option<Kind> {
    let (mut kind, mut origin) = (None, None);
    for param in params {
        let Ok(text) = std::str::from_utf8(param) else { continue };
        match text.split_once('=') {
            Some(("kind", k)) if kind.is_none() => kind = Some(k.to_string()),
            Some(("origin", o)) if origin.is_none() => origin = Origin::from_name(o),
            _ => {}
        }
    }
    match kind?.as_str() {
        "prompt" => Some(Kind::Prompt),
        "command" => Some(Kind::Command { origin }),
        "stdout" => Some(Kind::Stdout),
        "stderr" => Some(Kind::Stderr),
        _ => None,
    }
}

/// [`parse_mark`] for the parameters as one string, `kind=command;origin=agent`
pub fn parse_mark_text(rest: &str) -> Option<Kind> {
    let params: Vec<&[u8]> = rest.split(';').map(str::as_bytes).collect();
    parse_mark(&params)
}

/// the bytes of a command's kind mark, as [`mark_bytes`] writes it, with
/// `; filter=1` after the origin when the command is filtered:
/// `ESC ] 7717 ; kind=command [; origin=O] [; filter=1] BEL`
pub fn command_mark_bytes(origin: Option<Origin>, filtered: bool) -> Vec<u8> {
    let mut body = "kind=command".to_string();
    if let Some(o) = origin {
        body.push_str(&format!(";origin={}", o.as_str()));
    }
    if filtered {
        body.push_str(";filter=1");
    }
    format!("\x1b]{MARK_OSC};{body}\x07").into_bytes()
}

/// whether a kind mark's OSC parameters (as [`parse_mark`] takes them) say
/// the command is filtered (`filter=1`): its rows without a `sent` mark are
/// the ones to dim. Only meaningful beside a `kind=command`
pub fn parse_filtered(params: &[&[u8]]) -> bool {
    params.iter().any(|p| *p == b"filter=1")
}

/// [`parse_filtered`] for the parameters as one string
pub fn parse_filtered_text(rest: &str) -> bool {
    rest.split(';').any(|p| p == "filter=1")
}

/// the sent mark: written by the shell process just before the `\n` of each
/// output line of a filtered command that matched, so the row the cursor is
/// on is the one tagged: `ESC ] 7717 ; sent BEL`
pub const SENT_MARK: &[u8] = b"\x1b]7717;sent\x07";

/// whether a mark's OSC parameters after `7717` are the sent mark (a lone
/// `sent`). [`parse_mark`] gives None for it, so a decoder that doesn't
/// know it drops it
pub fn parse_sent(params: &[&[u8]]) -> bool {
    params == [b"sent".as_slice()]
}

/// [`parse_sent`] for the parameters as one string
pub fn parse_sent_text(rest: &str) -> bool {
    rest == "sent"
}

/// the longest sleep a mark can name, one year in seconds: a longer one is cut to it
pub const SLEEP_MAX_SECS: u64 = 366 * 24 * 3600;

/// what a sleep mark says (since v8.15.0, docs/shells.md, "The sleep mark")
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sleep {
    /// `ESC ] 7717 ; sleep [= SECONDS] BEL`: the command is about to sleep; the length in whole
    /// seconds, rounded up, and None when it gave none or a bad one (not a number, zero, negative)
    Sleeping { seconds: Option<u64> },
    /// `ESC ] 7717 ; wake BEL`
    Wake,
}

/// the wake mark: `ESC ] 7717 ; wake BEL`
pub const WAKE_MARK: &[u8] = b"\x1b]7717;wake\x07";

/// the bytes of a sleep mark: `ESC ] 7717 ; sleep=SECONDS BEL`, or `sleep` alone for no length or
/// a bad one (zero, negative, not a finite number)
pub fn sleep_mark_bytes(seconds: Option<f64>) -> Vec<u8> {
    match seconds.filter(|s| s.is_finite() && *s > 0.0) {
        Some(s) => format!("\x1b]{MARK_OSC};sleep={s}\x07").into_bytes(),
        None => format!("\x1b]{MARK_OSC};sleep\x07").into_bytes(),
    }
}

/// a sleep or wake mark from its OSC parameters after `7717` (as [`parse_mark`] takes them): the
/// first parameter says which. [`parse_mark`] gives None for these, so a decoder that doesn't know
/// them drops them
pub fn parse_sleep(params: &[&[u8]]) -> Option<Sleep> {
    let first = std::str::from_utf8(params.first()?).ok()?;
    match first.split_once('=') {
        None if first == "wake" => Some(Sleep::Wake),
        None if first == "sleep" => Some(Sleep::Sleeping { seconds: None }),
        Some(("sleep", length)) => Some(Sleep::Sleeping { seconds: sleep_seconds(length) }),
        _ => None,
    }
}

/// [`parse_sleep`] for the parameters as one string, `sleep=300`
pub fn parse_sleep_text(rest: &str) -> Option<Sleep> {
    let params: Vec<&[u8]> = rest.split(';').map(str::as_bytes).collect();
    parse_sleep(&params)
}

/// a length as a mark gives it: a decimal number above zero, in whole seconds rounded up, and
/// at most [`SLEEP_MAX_SECS`]; None for anything else
fn sleep_seconds(text: &str) -> Option<u64> {
    let s: f64 = text.parse().ok()?;
    (s.is_finite() && s > 0.0).then(|| (s.ceil().min(SLEEP_MAX_SECS as f64)) as u64)
}

/// how many of a filtered command's last lines a failed run gives the model
/// besides the matching ones
pub const FAILURE_TAIL_LINES: usize = 20;

/// what the model gets from a filtered run: the matching lines (`sent`, no
/// trailing newlines), then `N lines not sent (filter: RE)` unless every
/// line was sent, then, for a failed run (non-zero exit or timeout), `tail`
/// (the last [`FAILURE_TAIL_LINES`] lines, matching or not) under a header.
/// The harness builds it; the exit status travels beside it as ever
pub fn filtered_output(sent: &[&str], not_sent: u64, filter: &str, tail: Option<&[&str]>) -> String {
    let mut out = String::new();
    for line in sent {
        out.push_str(line);
        out.push('\n');
    }
    if not_sent > 0 {
        let noun = if not_sent == 1 { "line" } else { "lines" };
        out.push_str(&format!("{not_sent} {noun} not sent (filter: {filter})\n"));
    }
    if let Some(tail) = tail {
        out.push_str(&format!("last {} lines:\n", tail.len()));
        for line in tail {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// the note where `head` / `tail` left lines out: `… N lines not sent …`
pub fn skipped_note(skipped: u64) -> String {
    let noun = if skipped == 1 { "line" } else { "lines" };
    format!("… {skipped} {noun} not sent …")
}

/// the lines the model gets under `head` and/or `tail` (since v1.106.0):
/// the first `head` and the last `tail` of `lines` (the lines it would get
/// otherwise: all of them, or those matching the filter), a line in both
/// parts once, and [`skipped_note`] where the middle is left out (after the
/// head part, before the tail part; at the end for `head` alone, at the
/// start for `tail` alone). Each line ends in `\n`. Neither given: all the
/// lines, no note. The harness and miha's own `run_shell` both use it, so
/// the text is the same. A `0` counts as no limit
pub fn limited_output(lines: &[&str], head: Option<u64>, tail: Option<u64>) -> String {
    fn push(out: &mut String, ls: &[&str]) {
        for l in ls {
            out.push_str(l);
            out.push('\n');
        }
    }
    let (head, tail) = (head.filter(|n| *n > 0), tail.filter(|n| *n > 0));
    let total = lines.len();
    let keep_head = head.map_or(0, |n| (n as usize).min(total));
    let keep_tail = tail.map_or(0, |n| (n as usize).min(total));
    let mut out = String::new();
    if (head.is_none() && tail.is_none()) || keep_head + keep_tail >= total {
        push(&mut out, lines);
        return out;
    }
    push(&mut out, &lines[..keep_head]);
    out.push_str(&skipped_note((total - keep_head - keep_tail) as u64));
    out.push('\n');
    push(&mut out, &lines[total - keep_tail..]);
    out
}

/// the tail of a command's output within `RESULT_CAP_BYTES` (never
/// splitting a character), and how many bytes were dropped before it
pub fn capped(text: &str) -> (&str, u64) {
    if text.len() <= RESULT_CAP_BYTES {
        return (text, 0);
    }
    let mut start = text.len() - RESULT_CAP_BYTES;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    (&text[start..], start as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn marks_round_trip_and_parse_leniently() {
        let all = [Kind::Prompt, Kind::Stdout, Kind::Stderr, Kind::Command { origin: None },
                   Kind::Command { origin: Some(Origin::Agent) }, Kind::Command { origin: Some(Origin::Human) },
                   Kind::Command { origin: Some(Origin::HumanShared) }];
        for kind in all {
            let bytes = mark_bytes(kind);
            let text = std::str::from_utf8(&bytes).unwrap();
            let rest = text.strip_prefix("\x1b]7717;").unwrap().strip_suffix('\x07').unwrap();
            assert_eq!(parse_mark_text(rest), Some(kind), "{text:?}");
            let params: Vec<&[u8]> = rest.split(';').map(str::as_bytes).collect();
            assert_eq!(parse_mark(&params), Some(kind));
            // a terminal ignores it: the model sees nothing of it
            assert_eq!(plain_text(&[&bytes[..], b"ls\n"].concat()), "ls\n");
        }
        assert_eq!(mark_bytes(Kind::Command { origin: Some(Origin::Agent) }), b"\x1b]7717;kind=command;origin=agent\x07");
        // unknown keys and kinds, order, repeats, junk
        assert_eq!(parse_mark_text("future=1;kind=stderr;more"), Some(Kind::Stderr));
        assert_eq!(parse_mark_text("origin=agent;kind=command"), Some(Kind::Command { origin: Some(Origin::Agent) }));
        assert_eq!(parse_mark_text("kind=command;origin=robot"), Some(Kind::Command { origin: None }));
        assert_eq!(parse_mark_text("kind=stdout;origin=agent"), Some(Kind::Stdout));
        assert_eq!(parse_mark_text("kind=stdout;kind=stderr"), Some(Kind::Stdout));
        assert_eq!(parse_mark_text("kind=banner"), None);
        assert_eq!(parse_mark_text("origin=agent"), None);
        assert_eq!(parse_mark_text(""), None);
        assert_eq!(parse_mark(&[b"kind=prompt", &[0xff, 0xfe]]), Some(Kind::Prompt));
    }

    #[test]
    fn the_filter_marks_are_additive() {
        let bytes = command_mark_bytes(Some(Origin::Agent), true);
        assert_eq!(bytes, b"\x1b]7717;kind=command;origin=agent;filter=1\x07");
        assert_eq!(command_mark_bytes(Some(Origin::Agent), false), mark_bytes(Kind::Command { origin: Some(Origin::Agent) }));
        assert_eq!(command_mark_bytes(None, true), b"\x1b]7717;kind=command;filter=1\x07");
        let rest = "kind=command;origin=agent;filter=1";
        // an old decoder still reads the kind and origin
        assert_eq!(parse_mark_text(rest), Some(Kind::Command { origin: Some(Origin::Agent) }));
        assert!(parse_filtered_text(rest));
        assert!(!parse_filtered_text("kind=command;origin=agent"));
        assert!(!parse_filtered_text("kind=command;filter=0"));
        let params: Vec<&[u8]> = rest.split(';').map(str::as_bytes).collect();
        assert!(parse_filtered(&params));
        assert!(!parse_filtered(&[b"kind=command"]));
        // the sent mark: no kind, so an old decoder drops it; a terminal ignores it
        assert_eq!(SENT_MARK, b"\x1b]7717;sent\x07");
        assert_eq!(parse_mark_text("sent"), None);
        assert!(parse_sent_text("sent"));
        assert!(!parse_sent_text("kind=stdout"));
        assert!(parse_sent(&[b"sent"]));
        assert!(!parse_sent(&[b"sent", b"x=1"]));
        assert!(!parse_sent(&[]));
        assert_eq!(plain_text(&[b"ok ", SENT_MARK, b"\n"].concat()), "ok \n");
    }

    #[test]
    fn a_filtered_result_reads_as_the_design_says() {
        assert_eq!(filtered_output(&["test result: ok"], 1834, "^test result", None),
                   "test result: ok\n1834 lines not sent (filter: ^test result)\n");
        assert_eq!(filtered_output(&[], 1, "x", None), "1 line not sent (filter: x)\n");
        assert_eq!(filtered_output(&["a", "b"], 0, "[ab]", None), "a\nb\n");
        assert_eq!(filtered_output(&["FAILED"], 2, "FAILED", Some(&["x", "y"])),
                   "FAILED\n2 lines not sent (filter: FAILED)\nlast 2 lines:\nx\ny\n");
        let run: Input = serde_json::from_value(json!({"type":"shell-run","id":"h1","command":"ls","origin":"agent","stdin":"none","cwd":"/m"})).unwrap();
        assert!(matches!(run, Input::Run { filter: None, .. }));
        let run = Input::Run { id: "h2".into(), command: "make".into(), origin: Origin::Agent, stdin: Stdin::None, cwd: "/m".into(), filter: Some("^ok".into()), head: Some(3), tail: None, env: BTreeMap::new() };
        let wire = serde_json::to_value(&run).unwrap();
        assert_eq!(wire["filter"], "^ok");
        assert_eq!(wire["head"], 3);
        assert!(wire.get("tail").is_none());
        assert_eq!(serde_json::from_value::<Input>(wire).unwrap(), run);
    }

    #[test]
    fn head_and_tail_pick_lines_and_note_the_rest() {
        let l = ["1", "2", "3", "4", "5", "6"];
        assert_eq!(limited_output(&l, None, None), "1\n2\n3\n4\n5\n6\n");
        assert_eq!(limited_output(&l, Some(2), None), "1\n2\n… 4 lines not sent …\n");
        assert_eq!(limited_output(&l, None, Some(2)), "… 4 lines not sent …\n5\n6\n");
        assert_eq!(limited_output(&l, Some(1), Some(2)), "1\n… 3 lines not sent …\n5\n6\n");
        assert_eq!(limited_output(&l, Some(5), None), "1\n2\n3\n4\n5\n… 1 line not sent …\n");
        // overlap: a line in both parts is sent once, and no note
        assert_eq!(limited_output(&l, Some(4), Some(4)), "1\n2\n3\n4\n5\n6\n");
        assert_eq!(limited_output(&l, Some(9), None), "1\n2\n3\n4\n5\n6\n");
        assert_eq!(limited_output(&[], Some(2), Some(2)), "");
        assert_eq!(limited_output(&l, Some(0), Some(0)), "1\n2\n3\n4\n5\n6\n");
        assert_eq!(skipped_note(312), "… 312 lines not sent …");
        // additive on the wire: absent = no limit, and none is written
        let run: Input = serde_json::from_value(json!({"type":"shell-run","id":"h1","command":"ls","origin":"agent","stdin":"none","cwd":"/m","tail":5})).unwrap();
        assert!(matches!(run, Input::Run { head: None, tail: Some(5), filter: None, .. }));
        let plain: Input = serde_json::from_value(json!({"type":"shell-run","id":"h1","command":"ls","origin":"agent","stdin":"none","cwd":"/m"})).unwrap();
        assert!(!serde_json::to_string(&plain).unwrap().contains("head"));
    }

    #[test]
    fn a_run_may_carry_the_agents_environment() {
        let env: BTreeMap<String, String> = [("MICA_AGENT", "2026-11-07-212931+1100-engineer"), ("MICA_AGENT_TMP", "/m/tmp/it's a \"path\"\nx")]
            .into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let run = Input::Run { id: "h1".into(), command: "fx-macromail check".into(), origin: Origin::Agent, stdin: Stdin::None, cwd: "/m".into(), filter: None, head: None, tail: None, env };
        let wire = serde_json::to_value(&run).unwrap();
        assert_eq!(wire["env"], json!({"MICA_AGENT": "2026-11-07-212931+1100-engineer", "MICA_AGENT_TMP": "/m/tmp/it's a \"path\"\nx"}));
        // values travel intact, whatever they hold, and the round trip is exact
        assert_eq!(serde_json::from_value::<Input>(wire).unwrap(), run);
        // an old frame, with no `env`, decodes to none and writes none
        let old: Input = serde_json::from_value(json!({"type":"shell-run","id":"h1","command":"ls","origin":"agent","stdin":"none","cwd":"/m"})).unwrap();
        assert!(matches!(&old, Input::Run { env, .. } if env.is_empty()));
        assert!(!serde_json::to_string(&old).unwrap().contains("env"));
        // an empty map is the same as none
        let empty: Input = serde_json::from_value(json!({"type":"shell-run","id":"h1","command":"ls","origin":"agent","stdin":"none","cwd":"/m","env":{}})).unwrap();
        assert_eq!(empty, old);
        // a value must be a string
        assert!(serde_json::from_value::<Input>(json!({"type":"shell-run","id":"h1","command":"ls","origin":"agent","stdin":"none","cwd":"/m","env":{"A":1}})).is_err());
    }

    #[test]
    fn plain_text_is_what_the_terminal_shows() {
        assert_eq!(plain_text(b"\x1b[32mok\x1b[0m\r\n"), "ok\n");
        assert_eq!(plain_text(b"10%\r50%\r100%\r\ndone\n"), "100%\ndone\n");
        assert_eq!(plain_text(b"abc\x08\x08d\n\x08x"), "ad\nx");
        assert_eq!(plain_text(b"\x1b]133;D;0\x07\x1b]7;file://h/tmp\x1b\\$ "), "$ ");
        assert_eq!(plain_text(b"caf\xc3"), "caf\u{fffd}");
    }

    #[test]
    fn a_result_keeps_the_end_of_a_long_output() {
        assert_eq!(capped("short"), ("short", 0));
        let long = format!("é{}", "x".repeat(RESULT_CAP_BYTES - 1));
        let (tail, dropped) = capped(&long);
        assert_eq!((tail.len(), dropped), (RESULT_CAP_BYTES - 1, 2), "never inside the é");
    }

    #[test]
    fn a_label_is_a_slug_that_is_never_a_number_or_an_id() {
        for ok in ["cargo-build", "dev-server", "a", "x1", "1x", "0a", "a-1", "a-b-c", &"a".repeat(LABEL_MAX)] {
            assert!(is_valid_label(ok), "{ok}");
        }
        for bad in ["", "1", "42", "007", "!", "-", "--", "a-", "-a", "a--b", "Cargo", "cargo build", "cargo_build", "é", "a/b",
                    &"a".repeat(LABEL_MAX + 1)] {
            assert!(!is_valid_label(bad), "{bad:?}");
        }
        for id in ["1", "2", "3", "4", "!"] {
            assert!(is_shell_id(id) && !is_valid_label(id), "{id}");
        }
        for not_id in ["", "0", "5", "01", "+1", "!!", "cargo-build"] {
            assert!(!is_shell_id(not_id), "{not_id:?}");
        }
    }

    #[test]
    fn shell_run_carries_sandboxed_when_known_and_an_old_payload_without_it_decodes() {
        use crate::ui_events::Event as Ui;
        // present, true and false: written back as given
        for flag in [true, false] {
            let line = json!({"type": "shell-run", "call": "c", "command": "ls", "shell": "!", "cwd": ".", "timeout": 5, "sandboxed": flag});
            let run: Ui = serde_json::from_value(line.clone()).unwrap();
            assert!(matches!(&run, Ui::ShellRun { sandboxed: Some(s), .. } if *s == flag));
            assert_eq!(serde_json::to_value(&run).unwrap(), line);
        }
        // absent (an older MICA): unknown, and left out again
        let old = json!({"type": "shell-run", "call": "c", "command": "ls", "shell": "!", "cwd": ".", "timeout": 5});
        let run: Ui = serde_json::from_value(old.clone()).unwrap();
        assert!(matches!(&run, Ui::ShellRun { sandboxed: None, .. }));
        assert_eq!(serde_json::to_value(&run).unwrap(), old);
    }

    #[test]
    fn the_label_fields_are_additive_and_left_out_when_absent() {
        use crate::ui_events::{Event as Ui, Request};
        // a 6.3.0 line, with no label, reads and writes as before
        let run: Ui = serde_json::from_value(json!({"type": "shell-run", "call": "c", "command": "ls", "cwd": ".", "timeout": 5})).unwrap();
        assert!(matches!(&run, Ui::ShellRun { label: None, shell: None, .. }));
        assert_eq!(serde_json::to_value(&run).unwrap(), json!({"type": "shell-run", "call": "c", "command": "ls", "cwd": ".", "timeout": 5}));
        // a labelled one round-trips, and a label may stand in `shell`
        let line = json!({"type": "shell-run", "call": "c", "command": "ls", "shell": "dev-server", "label": "serve", "cwd": ".", "timeout": 5});
        let run: Ui = serde_json::from_value(line.clone()).unwrap();
        assert!(matches!(&run, Ui::ShellRun { label: Some(l), shell: Some(s), .. } if l == "serve" && s == "dev-server"));
        assert_eq!(serde_json::to_value(&run).unwrap(), line);
        let result: Request = serde_json::from_value(json!({"type": "shell-result", "call": "c", "shell": "2", "id": "h1", "state": "done", "output": ""})).unwrap();
        assert!(matches!(&result, Request::ShellResult { label: None, .. }));
        let result: Request = serde_json::from_value(json!({"type": "shell-result", "call": "c", "shell": "2", "label": "serve", "id": "h1", "state": "done", "output": ""})).unwrap();
        assert!(matches!(&result, Request::ShellResult { label: Some(l), .. } if l == "serve"));
        // this build's own round trip of a labelled summary entry (a 6.3.0 reader skipping it: `ShellInfo600`,
        // `ShellRun630` and `ShellResult630` in tests/shell_fixtures.rs)
        let info: ShellInfo = serde_json::from_value(json!({"name": "2", "sandboxed": true, "busy": false, "label": "serve"})).unwrap();
        assert_eq!(info.label.as_deref(), Some("serve"));
        assert_eq!(serde_json::to_value(&info).unwrap(), json!({"name": "2", "sandboxed": true, "busy": false, "label": "serve"}));
        // a reason a 6.3.0 reader doesn't know reads as `other` there; here both are known
        assert_eq!(serde_json::from_value::<Refusal>(json!("label-taken")).unwrap(), Refusal::LabelTaken);
        assert_eq!(serde_json::from_value::<Refusal>(json!("bad-label")).unwrap(), Refusal::BadLabel);
        assert_eq!(serde_json::from_value::<Refusal>(json!("sandboxed-host")).unwrap(), Refusal::SandboxedHost);
    }

    #[test]
    fn a_harness_offers_labels_by_its_own_feature() {
        use crate::ui_events::{Request, HARNESS_FEATURE_SHELLS, HARNESS_FEATURE_SHELL_LABELS};
        assert_eq!(HARNESS_FEATURE_SHELL_LABELS, "shell-labels");
        let new: Request = serde_json::from_value(json!({"type": "harness", "features": ["shells", "shell-labels"]})).unwrap();
        assert!(new.harness_offers(HARNESS_FEATURE_SHELLS) && new.harness_offers(HARNESS_FEATURE_SHELL_LABELS));
        let old: Request = serde_json::from_value(json!({"type": "harness", "features": ["shells"]})).unwrap();
        assert!(old.harness_offers(HARNESS_FEATURE_SHELLS) && !old.harness_offers(HARNESS_FEATURE_SHELL_LABELS));
    }

    #[test]
    fn a_mica_names_shell_sandboxed_in_its_hello_and_always_sends_the_flag() {
        use crate::ui_events::{Event as Ui, HELLO_FEATURE_SHELL_SANDBOXED};
        assert_eq!(HELLO_FEATURE_SHELL_SANDBOXED, "shell-sandboxed");
        let hello: Ui = serde_json::from_value(json!({"type": "hello", "protocol": 2, "version": "6.19.0", "features": ["editor-context", "shell-sandboxed"]})).unwrap();
        let Ui::Hello { features, .. } = hello else { panic!("not a hello") };
        assert!(features.iter().any(|f| f == HELLO_FEATURE_SHELL_SANDBOXED));
        let old: Ui = serde_json::from_value(json!({"type": "hello", "protocol": 2, "version": "6.18.0", "features": ["editor-context"]})).unwrap();
        let Ui::Hello { features, .. } = old else { panic!("not a hello") };
        assert!(!features.iter().any(|f| f == HELLO_FEATURE_SHELL_SANDBOXED));
    }

    #[test]
    fn sleep_and_wake_marks_round_trip_and_read_leniently() {
        // the bytes
        assert_eq!(sleep_mark_bytes(Some(300.0)), b"\x1b]7717;sleep=300\x07");
        assert_eq!(sleep_mark_bytes(None), b"\x1b]7717;sleep\x07");
        for bad in [0.0, -5.0, f64::NAN, f64::INFINITY] {
            assert_eq!(sleep_mark_bytes(Some(bad)), b"\x1b]7717;sleep\x07", "{bad}");
        }
        assert_eq!(WAKE_MARK, b"\x1b]7717;wake\x07");
        // the reading: whole seconds, rounded up, and a bad length is none
        assert_eq!(parse_sleep_text("sleep=300"), Some(Sleep::Sleeping { seconds: Some(300) }));
        assert_eq!(parse_sleep_text("sleep=0.2"), Some(Sleep::Sleeping { seconds: Some(1) }));
        assert_eq!(parse_sleep_text("sleep=2.5"), Some(Sleep::Sleeping { seconds: Some(3) }));
        assert_eq!(parse_sleep_text("sleep"), Some(Sleep::Sleeping { seconds: None }));
        for bad in ["sleep=", "sleep=0", "sleep=-3", "sleep=soon", "sleep=NaN", "sleep=inf"] {
            assert_eq!(parse_sleep_text(bad), Some(Sleep::Sleeping { seconds: None }), "{bad}");
        }
        assert_eq!(parse_sleep_text("sleep=99999999999"), Some(Sleep::Sleeping { seconds: Some(SLEEP_MAX_SECS) }));
        assert_eq!(parse_sleep_text("wake"), Some(Sleep::Wake));
        assert_eq!(parse_sleep_text("kind=prompt"), None);
        assert_eq!(parse_sleep_text("wake=1"), None);
        assert_eq!(parse_sleep_text(""), None);
        assert_eq!(parse_sleep(&[]), None);
        assert_eq!(parse_sleep(&[&[0xff, 0xfe]]), None);
        // to a decoder that doesn't know them they are no mark, and a terminal shows nothing
        assert_eq!(parse_mark_text("sleep=300"), None);
        assert_eq!(parse_mark_text("wake"), None);
        assert_eq!(plain_text(&[&sleep_mark_bytes(Some(5.0))[..], b"zzz\n", WAKE_MARK].concat()), "zzz\n");
        // what the bytes say reads back
        let bytes = sleep_mark_bytes(Some(90.0));
        let text = std::str::from_utf8(&bytes).unwrap();
        let rest = text.strip_prefix("\x1b]7717;").unwrap().strip_suffix('\x07').unwrap();
        assert_eq!(parse_sleep_text(rest), Some(Sleep::Sleeping { seconds: Some(90) }));
    }

    #[test]
    fn the_sleep_frames_and_wakes_are_additive() {
        let sleep = Event::Sleep { id: "h4".into(), seconds: Some(300) };
        assert_eq!(serde_json::to_value(&sleep).unwrap(), json!({"type": "shell-sleep", "id": "h4", "seconds": 300}));
        let none: Event = serde_json::from_value(json!({"type": "shell-sleep", "id": "h4"})).unwrap();
        assert_eq!(none, Event::Sleep { id: "h4".into(), seconds: None });
        assert_eq!(serde_json::to_value(&none).unwrap(), json!({"type": "shell-sleep", "id": "h4"}));
        assert_eq!(serde_json::to_value(Event::Wake { id: "h4".into() }).unwrap(), json!({"type": "shell-wake", "id": "h4"}));
        // an entry with no `wakes` (an older MICA) reads, and is left out again
        let old = json!({"id": "h4", "text": "x", "origin": "agent", "state": "running", "started": "2026-12-05T09:00:00+08:00"});
        let info: ShellCommandInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(info.wakes, None);
        assert_eq!(serde_json::to_value(&info).unwrap(), old);
        let mut woken = old;
        woken["wakes"] = json!("2026-12-05T09:05:00+08:00");
        let info: ShellCommandInfo = serde_json::from_value(woken.clone()).unwrap();
        assert_eq!(info.wakes.as_deref(), Some("2026-12-05T09:05:00+08:00"));
        assert_eq!(serde_json::to_value(&info).unwrap(), woken);
    }

    #[test]
    fn the_frames_wire_names() {
        let open: WatcherInput = serde_json::from_value(json!({"type": "shell-open"})).unwrap();
        assert_eq!(open, WatcherInput::Open { sandboxed: true });
        assert_eq!(serde_json::to_value(&open).unwrap(), json!({"type": "shell-open"}));
        assert_eq!(serde_json::to_value(WatcherInput::Open { sandboxed: false }).unwrap(),
                   json!({"type": "shell-open", "sandboxed": false}));
        assert_eq!(serde_json::to_value(Input::Interrupt {}).unwrap(), json!({"type": "shell-interrupt"}));
        assert_eq!(serde_json::from_value::<Event>(json!({"type": "shell-title", "title": "x"})).unwrap(), Event::Unknown);
        assert_eq!(serde_json::from_value::<WatcherEvent>(json!({"type": "shell-bell", "shell": "1"})).unwrap(),
                   WatcherEvent::Unknown);
        assert_eq!(serde_json::to_value([Origin::Agent, Origin::Human, Origin::HumanShared]).unwrap(),
                   json!(["agent", "human", "human-shared"]));
        assert_eq!(serde_json::from_value::<Refusal>(json!("too-many")).unwrap(), Refusal::Other);
        assert_eq!(serde_json::to_value(Refusal::NoCall).unwrap(), json!("no-call"));
        assert_eq!(serde_json::to_value(Refusal::SandboxedHost).unwrap(), json!("sandboxed-host"));
        assert_eq!(serde_json::to_value([Refusal::LabelTaken, Refusal::BadLabel]).unwrap(), json!(["label-taken", "bad-label"]));
        assert_eq!(serde_json::to_value([RunState::Done, RunState::Running, RunState::Queued]).unwrap(),
                   json!(["done", "running", "queued"]));
    }
}

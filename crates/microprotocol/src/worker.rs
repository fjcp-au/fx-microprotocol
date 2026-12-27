//! Workers (docs/workers.md; the design is fx-agents-arch's
//! `docs/2026-11-27-workers-design.md`): a worker runs a piece of work for an
//! agent or for the harness and leaves a record of it: what it is, whose, when
//! it ran, how it ended. A shell is a worker, so is a command in it, an idle
//! compaction, a tmp sweep, and a prompt scheduled for an agent.
//!
//! This module holds the shapes and the pure rules; the running, the timer and
//! the files are maha's and miha's.
//!
//! - [`Worker`], its [`WorkerKind`] and [`WorkerState`], and the [`WorkerOwner`]
//! - [`Schedule`] (`at`, `every` or `calendar`, and `grace`), and the rules a
//!   schedule is checked by ([`Schedule::check`], [`parse_interval`],
//!   [`CalendarRule`])
//! - the names of the harness's own workers ([`harness_what`]) and of the
//!   index and the record on disk
//! - [`new_id`] and [`is_valid_id`]
//! - the frames of a client with the macro harness ([`WorkerOutput`],
//!   [`WorkerStop`] and the answer, [`WorkerLines`]) and the audit entry of a
//!   scheduled worker's run ([`ran_fields`])
//!
//! The frames between MICA and its harness are in `ui_events`: `Event::Worker`,
//! `WorkerSchedule`, `WorkerCancel` and `HarnessWorkers`, and `Request::WorkerDue`,
//! `WorkerScheduled`, `WorkerCancelled` and `WorkerRefused`; the summary's
//! `workers` is `agents::SummaryFields::workers`, a shell's worker id is
//! `shell::ShellInfo::worker`, and `shell-result` gains `worker` and `record`.
//!
//! Everything is additive (since v6.13.0): an optional field is left out when
//! absent (never null), a name this build doesn't know reads as the `Other` of
//! its type, and a `what` it doesn't know is kept as written.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// the inbound `harness` line's `features` (since v6.13.0): the harness shows and
/// records workers: MICA sends a `worker` event at each change of a worker it
/// runs (an idle compaction, a limit wait, ...), and a client reads the
/// summary's `workers`, `ShellInfo::worker` and `harness-workers`. A MICA that
/// was not offered it sends none (docs/workers.md)
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub const HARNESS_FEATURE_WORKERS: &str = "workers";

/// the inbound `harness` line's `features` (since v6.13.0): the harness keeps
/// scheduled workers, so MICA's `schedule-worker` and `cancel-worker` go through
/// it (`worker-schedule`, `worker-cancel`). Offered only together with `workers`.
/// A MICA that was not offered it answers the tools that the harness doesn't
/// offer scheduling (docs/workers.md, "Scheduled workers")
/// **Deprecated since v7.18.0:** use `prompt-schedules` (docs/scheduled-prompts.md); kept until the next major
pub const HARNESS_FEATURE_WORKER_SCHEDULES: &str = "worker-schedules";

/// the inbound `harness` line's `features` (since v7.13.0): the harness takes `shell-run`'s
/// `worker`, the id of a command worker MICA made first (state `queued`, status `needs-approval`)
/// while the human decides an unsandboxed `run-shell`. A MICA that was not offered it makes no such
/// worker (docs/workers.md, "States")
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub const HARNESS_FEATURE_WORKER_APPROVAL: &str = "worker-approval";

/// the `hello` line's `features` (since v6.13.0): MICA takes the `worker-due`
/// request and its answers (`worker-scheduled`, `worker-cancelled`,
/// `worker-refused`) and sends the scheduled line at its time; a harness sends
/// them only to a MICA that names it (an older MICA skips the lines).
/// **Deprecated since v7.18.0:** a due prompt is a `line` of origin `schedule`; kept until the next major
pub const HELLO_FEATURE_WORKER_DUE: &str = "worker-due";

/// a `line`'s `origin` (and a `user` entry's), since v6.13.0: the prompt of a
/// scheduled worker, sent when its `worker-due` arrives. A harness-started
/// line, like `mail`; a value a client doesn't know reads as one too
/// (docs/line-origin.md)
pub const ORIGIN_SCHEDULE: &str = "schedule";

// ---- sorts --------------------------------------------------------------------------------

/// a shell, the persistent worker
pub const WHAT_SHELL: &str = "shell";
/// an agent's command in a shell
pub const WHAT_COMMAND: &str = "command";
/// a line to the agent at a scheduled time
pub const WHAT_PROMPT: &str = "prompt";
/// the idle compaction at the cache's expiry (miha, run-once)
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub const WHAT_IDLE_COMPACT: &str = "idle-compact";
/// the check of a large context before a turn's first request (miha, run-once)
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub const WHAT_COLD_CHECK: &str = "cold-check";
/// the notice sent when a limit stops the agent (miha, run-once)
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub const WHAT_BEACON: &str = "beacon";
/// the wait for a limit to lift (miha, background)
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub const WHAT_LIMIT_WAIT: &str = "limit-wait";
/// an entry of the resume queue, at its time (maha, run-once)
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub const WHAT_RESUME: &str = "resume";
/// a run of the tmp sweep (maha, run-once; macrospace-wide)
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub const WHAT_TMP_SWEEP: &str = "tmp-sweep";
/// a run of the audit trim (maha, run-once; macrospace-wide)
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub const WHAT_AUDIT_TRIM: &str = "audit-trim";
/// an age-out of old reports (maha, run-once; macrospace-wide)
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub const WHAT_REPORT_AGE: &str = "report-age";
/// the daily removal of worker records past their time (maha, run-once; macrospace-wide)
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub const WHAT_WORKER_SWEEP: &str = "worker-sweep";

/// the harness's own workers, as a worker's `what` names them
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub const HARNESS_WHATS: [&str; 9] = [
    WHAT_IDLE_COMPACT,
    WHAT_COLD_CHECK,
    WHAT_BEACON,
    WHAT_LIMIT_WAIT,
    WHAT_RESUME,
    WHAT_TMP_SWEEP,
    WHAT_AUDIT_TRIM,
    WHAT_REPORT_AGE,
    WHAT_WORKER_SWEEP,
];

/// the harness's own workers that serve the whole macrospace and so have no `owner`
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub const MACROSPACE_WIDE_WHATS: [&str; 4] = [WHAT_TMP_SWEEP, WHAT_AUDIT_TRIM, WHAT_REPORT_AGE, WHAT_WORKER_SWEEP];

/// whether `what` names one of the harness's own workers
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub fn harness_what(what: &str) -> bool {
    HARNESS_WHATS.contains(&what)
}

/// whether `what` is a worker that serves the whole macrospace, which is the
/// only kind that has no `owner`
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub fn macrospace_wide(what: &str) -> bool {
    MACROSPACE_WIDE_WHATS.contains(&what)
}

// ---- limits -------------------------------------------------------------------------------

/// the fewest seconds between two `note`s of one worker on the wire
pub const NOTE_INTERVAL_SECS: u64 = 5;
/// how long an ended worker stays in an agent's summary, in seconds
pub const SUMMARY_ENDED_SECS: u64 = 3600;
/// the most ended workers an agent's summary lists
pub const SUMMARY_ENDED_MAX: usize = 10;
/// how long an ended macrospace-wide harness worker stays in `harness-workers`, in seconds
pub const HARNESS_ENDED_SECS: u64 = 86_400;
/// the most ended workers `harness-workers` lists
pub const HARNESS_ENDED_MAX: usize = 20;
/// the most lines `worker-output` may ask for, and `worker-lines` carries
pub const OUTPUT_LINES_MAX: u32 = 500;
/// the most bytes of one command's output a record keeps
pub const RECORD_CAP_BYTES: u64 = 8 * 1024 * 1024;
/// the first bytes of a command's output, kept whole in `head.log`
pub const RECORD_HEAD_BYTES: u64 = 1024 * 1024;
/// the most bytes the records of one microspace may hold, the oldest ended workers cleared first
pub const RECORDS_TOTAL_CAP_BYTES: u64 = 1024 * 1024 * 1024;
/// how many days the index keeps
pub const INDEX_KEEP_DAYS: u32 = 30;
/// the mode of every file of a record: it holds whatever a command printed
pub const RECORD_FILE_MODE: u32 = 0o600;

// ---- on disk ------------------------------------------------------------------------------

/// the folder of the index, in `$(user-state)/`, and of the records, in `$(microspace-config)/`
pub const WORKERS_DIR: &str = "workers";
/// the microspace's scheduled workers, in its `workers/` folder (maha's file)
pub const SCHEDULES_FILE: &str = "schedules.json";
/// a record's description: the worker, the command, the working directory, the shell, whether it was sandboxed
pub const RECORD_META_FILE: &str = "meta.json";
/// a record's output, as plain text: the rolling end of it
pub const RECORD_OUTPUT_FILE: &str = "output.log";
/// the output's first [`RECORD_HEAD_BYTES`]
pub const RECORD_HEAD_FILE: &str = "head.log";
/// the output before `output.log`, when the output has rolled
pub const RECORD_PREVIOUS_FILE: &str = "output.1.log";
/// the line the `.gitignore` of a microspace's config folder gains, which also covers `schedules.json`
pub const GITIGNORE_LINE: &str = "/workers/";

/// the index's file for the local date `date` (`2026-11-27`): `2026-11-27.jsonl`
#[deprecated(since = "7.15.0", note = "no longer sent; removed in the next major release (docs/workers.md)")]
pub fn index_file_name(date: &str) -> String {
    format!("{date}.jsonl")
}

/// the index's file for `date` under the user-state folder `state`
#[deprecated(since = "7.15.0", note = "no longer sent; removed in the next major release (docs/workers.md)")]
pub fn index_path(state: &Path, date: &str) -> PathBuf {
    state.join(WORKERS_DIR).join(index_file_name(date))
}

/// a worker's record folder under the microspace's config folder `dotdir`
#[deprecated(since = "7.15.0", note = "no longer sent; removed in the next major release (docs/workers.md)")]
pub fn record_dir(dotdir: &Path, id: &str) -> PathBuf {
    dotdir.join(WORKERS_DIR).join(id)
}

/// one line of the index: the worker as JSON, with no newline (the writer appends it whole, in
/// `O_APPEND` mode, so two writers never mix a line). A line is written as a worker starts, as it
/// ends or is skipped, and when a schedule is set or cancelled; never for a `note`
#[deprecated(since = "7.15.0", note = "no longer sent; removed in the next major release (docs/workers.md)")]
pub fn index_line(worker: &Worker) -> String {
    serde_json::to_string(worker).unwrap_or_default()
}

// ---- ids ----------------------------------------------------------------------------------

/// the characters of an id's suffix: base 32, Crockford's, lower-case (no `i`, `l`, `o`, `u`)
const ID_ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// a new worker's id: the UTC time `epoch` (seconds) as `YYYYMMDDhhmmss`, a hyphen and four base-32
/// characters made from the low 20 bits of `entropy`: `20261127034512-k3f9`. Unique on the machine as
/// macromail's ids are; the caller supplies the clock and the randomness
pub fn new_id(epoch: i64, entropy: u32) -> String {
    let (y, m, d) = microprotocol_util::clock::civil_from_days(epoch.div_euclid(86_400));
    let s = epoch.rem_euclid(86_400);
    let mut id = format!("{y:04}{m:02}{d:02}{:02}{:02}{:02}-", s / 3600, s % 3600 / 60, s % 60);
    for shift in [15, 10, 5, 0] {
        id.push(ID_ALPHABET[(entropy >> shift & 31) as usize] as char);
    }
    id
}

/// whether `text` has an id's form: 14 digits, a hyphen and four lower-case letters or digits
pub fn is_valid_id(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 19 && b[..14].iter().all(u8::is_ascii_digit) && b[14] == b'-' && b[15..].iter().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase())
}

/// a command's first line as a worker's `label`: cut at [`LABEL_MAX`] characters
pub fn command_label(command: &str) -> String {
    command.lines().next().unwrap_or("").trim().chars().take(LABEL_MAX).collect()
}

// ---- the worker ---------------------------------------------------------------------------

/// how a worker lives
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkerKind {
    /// you come and go and come back to it, and it keeps its state: a shell
    Persistent,
    /// it runs, finishes and goes away, leaving its record: a command that ends within its call, an
    /// idle compaction, a tmp sweep
    RunOnce,
    /// it starts, then gives status updates until it ends: a command that outlives its call (the only
    /// change of kind), the wait for a limit to lift
    Background,
    /// a kind this build doesn't know
    #[default]
    #[serde(other)]
    Other,
}

/// where a worker stands
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkerState {
    /// due at `scheduled`, not yet started
    Scheduled,
    /// due, waiting for its shell (a command behind another)
    Queued,
    /// running; for a shell, open
    Running,
    /// ended as it should: exit 0, or the work done
    Done,
    /// ended with an error, or a non-zero exit
    Failed,
    /// stopped or cancelled (^C, Stop, Cancel), or ended when the window closed
    Stopped,
    /// was due, but didn't run; `outcome` says why
    Skipped,
    /// a state this build doesn't know
    #[default]
    #[serde(other)]
    Other,
}

impl WorkerState {
    /// whether the worker has ended: `done`, `failed`, `stopped` or `skipped`. `other` (a state this
    /// build doesn't know) is not taken to have ended
    pub fn is_ended(self) -> bool {
        matches!(self, WorkerState::Done | WorkerState::Failed | WorkerState::Stopped | WorkerState::Skipped)
    }
}

/// (since v7.13.0, docs/workers.md "States") the Level 3 state of a worker or shell, sent as
/// `status`: the apps draw it. A token this build doesn't know reads as `Unknown`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkerStatus {
    /// an unsandboxed `run-shell` waits on the human's y/N
    #[deprecated(since = "7.15.0", note = "no shell reaches this state; removed in the next major release")]
    NeedsApproval,
    /// a ^C or a `worker-stop` went, and it has not ended
    Stopping,
    /// a shell not yet ready
    Starting,
    #[deprecated(since = "7.15.0", note = "no shell reaches this state; removed in the next major release")]
    Queued,
    Running,
    /// a shell open with no command running or waiting
    Idle,
    /// (since v8.15.0, Level 2 Resting) a shell's running command printed the sleep mark and
    /// waits on purpose; an older reader sees `Unknown`
    Sleeping,
    #[deprecated(since = "7.15.0", note = "no shell reaches this state; removed in the next major release")]
    Scheduled,
    /// a harness worker (no owner) failed, with no later good run of it
    #[deprecated(since = "7.15.0", note = "no shell reaches this state; removed in the next major release")]
    FailedHarness,
    #[deprecated(since = "7.15.0", note = "no shell reaches this state; removed in the next major release")]
    Failed,
    #[deprecated(since = "7.15.0", note = "no shell reaches this state; removed in the next major release")]
    Stopped,
    #[deprecated(since = "7.15.0", note = "no shell reaches this state; removed in the next major release")]
    Skipped,
    Done,
    /// a token this build doesn't know
    #[default]
    #[serde(other)]
    Unknown,
}

impl WorkerStatus {
    /// the Level 3 name, as scopekit shows it
    pub fn name(self) -> &'static str {
        match self {
            WorkerStatus::NeedsApproval => "Needs approval",
            WorkerStatus::Stopping => "Stopping",
            WorkerStatus::Starting => "Starting",
            WorkerStatus::Queued => "Queued",
            WorkerStatus::Running => "Running",
            WorkerStatus::Idle => "Idle",
            WorkerStatus::Sleeping => "Sleeping",
            WorkerStatus::Scheduled => "Scheduled",
            WorkerStatus::FailedHarness => "Failed (harness's)",
            WorkerStatus::Failed => "Failed",
            WorkerStatus::Stopped => "Stopped",
            WorkerStatus::Skipped => "Skipped",
            WorkerStatus::Done => "Done",
            WorkerStatus::Unknown => "Unknown",
        }
    }

    /// the pure rule for the rows that need no harness facts: a worker's `state`, and whether it
    /// has an `owner` (`owned`). A failed worker with none reads as the harness's own failure; the
    /// harness then turns it to `Failed` once a later run of the same worker has ended `done`
    pub fn from_state(state: WorkerState, owned: bool) -> WorkerStatus {
        match state {
            WorkerState::Scheduled => WorkerStatus::Scheduled,
            WorkerState::Queued => WorkerStatus::Queued,
            WorkerState::Running => WorkerStatus::Running,
            WorkerState::Done => WorkerStatus::Done,
            WorkerState::Failed if owned => WorkerStatus::Failed,
            WorkerState::Failed => WorkerStatus::FailedHarness,
            WorkerState::Stopped => WorkerStatus::Stopped,
            WorkerState::Skipped => WorkerStatus::Skipped,
            WorkerState::Other => WorkerStatus::Unknown,
        }
    }
}

/// the agent a worker runs for
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerOwner {
    /// the agent's directory name
    #[serde(default)]
    pub agent: String,
    /// its microspace's macromail code (empty in an anonymous microspace, which has none)
    #[serde(default)]
    pub microspace: String,
}

/// one worker (`docs/workers.md`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub struct Worker {
    /// `YYYYMMDDhhmmss-xxxx` ([`new_id`]), unique on the machine
    pub id: String,
    #[serde(default)]
    pub kind: WorkerKind,
    /// its sort: `shell`, `command`, `prompt` or a harness worker's name (the `WHAT_*` constants);
    /// one this build doesn't know is shown as written; empty when a producer left it out, so that
    /// one bad entry never fails the whole list it is in
    #[serde(default)]
    pub what: String,
    /// the agent it runs for, a harness worker acting on one agent included; absent only for the
    /// macrospace-wide ones ([`macrospace_wide`])
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<WorkerOwner>,
    /// the worker it runs inside: a command's shell; a scheduled worker's run, its schedule
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// a shell's label, a command's first line ([`command_label`]), a harness worker's words
    /// ("Idle compaction"), or the label an agent gave a scheduled worker
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub state: WorkerState,
    /// for a scheduled worker
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
    /// when it is next due, `2026-11-27T18:00:00+11:00`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled: Option<String>,
    /// when it began, in the same form (the Mac's local offset)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<String>,
    /// when it ended
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<String>,
    /// a command's
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i64>,
    /// one line on how it ended ("compacted 182k to 21k tokens", "skipped: the window was closed")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    /// a background worker's latest status, one line (a command's: its last output line); sent at most
    /// once every [`NOTE_INTERVAL_SECS`] per worker
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// the path of its output, for a command
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
    /// (since v7.13.0) its Level 3 state, worked out by the harness (MICA sends only
    /// `needs-approval`); omitted by an older harness (docs/workers.md, "States")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<WorkerStatus>,
}

impl Worker {
    /// a worker with the four fields every one has, and the rest absent
    pub fn new(id: &str, kind: WorkerKind, what: &str, label: &str, state: WorkerState) -> Worker {
        Worker {
            id: id.into(),
            kind,
            what: what.into(),
            owner: None,
            parent: None,
            label: label.into(),
            state,
            schedule: None,
            scheduled: None,
            started: None,
            ended: None,
            exit_code: None,
            outcome: None,
            note: None,
            record: None,
            status: None,
        }
    }

    /// whether it has ended ([`WorkerState::is_ended`])
    pub fn is_ended(&self) -> bool {
        self.state.is_ended()
    }
}

// ---- the schedule: moved to `scheduled_prompt` ---------------------------------------------

pub use crate::scheduled_prompt::{
    CalendarRule, EVERY_MIN_SECS, GRACE_DEFAULT_SECS, LABEL_MAX, MAX_SCHEDULES_PER_AGENT, Schedule, ScheduleError, is_date_time,
    parse_interval,
};

impl ScheduleError {
    /// the refusal `worker-refused` gives for it
    pub fn refusal(self) -> WorkerRefusal {
        match self {
            ScheduleError::TooSoon => WorkerRefusal::TooSoon,
            _ => WorkerRefusal::BadSchedule,
        }
    }
}


// ---- refusals and the client's frames -----------------------------------------------------

/// why the harness refused a `worker-schedule` or a `worker-cancel`.
/// **Deprecated since v7.18.0:** use `scheduled_prompt::PromptRefusal`; kept until the next major
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkerRefusal {
    /// the agent already holds [`MAX_SCHEDULES_PER_AGENT`]
    TooMany,
    /// `at` is in the past
    Past,
    /// `every` is shorter than [`EVERY_MIN_SECS`]
    TooSoon,
    /// the schedule is not well formed ([`ScheduleError`])
    BadSchedule,
    /// a `what` other than `prompt`: only a prompt can be scheduled (the `detail` names the `what`)
    Unsupported,
    /// no such worker, or not the agent's own
    NoWorker,
    /// the worker is not a scheduled one, so there is nothing to cancel
    NotScheduled,
    /// a reason this build doesn't know
    #[default]
    #[serde(other)]
    Other,
}

/// the harness protocol request `{"type":"worker-output","worker":ID,"lines":N}`, a client to the
/// macro harness: the last `lines` lines (at most [`OUTPUT_LINES_MAX`]) of a command's record, so a
/// phone can read it. Answered with [`WorkerLines`]; an unknown worker, or one with no record, is
/// answered with no lines
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "worker-output")]
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub struct WorkerOutput {
    pub worker: String,
    /// how many lines; absent: [`OUTPUT_LINES_MAX`]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<u32>,
    /// echoed in the answer
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<String>,
}

/// the harness protocol request `{"type":"worker-stop","worker":ID}`, a client to the macro harness:
/// Stop for a running worker, Cancel for a scheduled one. It has no answer: the worker's own change
/// (`stopped`) follows in the summary. A worker that has ended, or is unknown, is left alone
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "worker-stop")]
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub struct WorkerStop {
    pub worker: String,
}

/// the macro harness's answer to [`WorkerOutput`]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "worker-lines")]
#[deprecated(since = "7.15.0", note = "workers are no longer sent; removed in the next major release (docs/workers.md)")]
pub struct WorkerLines {
    pub worker: String,
    /// the last lines, oldest first, plain text
    #[serde(default)]
    pub lines: Vec<String>,
    /// the output has more before them (its start, or what rolled away); sent only when true
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<String>,
}

// ---- the audit chain ----------------------------------------------------------------------

/// the fields of a `worker` `ran` audit entry: each run of a scheduled worker, since it starts a turn
/// with no tool call of its own. `worker` is the run's id, `what` its sort (`prompt`) and `state` how it
/// stands when it is written. Ordinary commands add nothing beyond their `tool-call`. Neither notable
/// nor routine (docs/audit-log.md)
pub fn ran_fields(worker: &str, what: &str, state: WorkerState) -> Map<String, Value> {
    let Value::Object(fields) = json!({"event": microprotocol_util::audit::EVENT_RAN, "worker": worker, "what": what, "state": state}) else {
        unreachable!("a JSON object literal is an object")
    };
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worker_status_is_a_kebab_token_that_falls_back_to_unknown() {
        let mut w = Worker::new("20261127034512-k3f9", WorkerKind::RunOnce, WHAT_COMMAND, "ls", WorkerState::Queued);
        assert!(!serde_json::to_string(&w).unwrap().contains("status"), "absent status is left out");
        w.status = Some(WorkerStatus::NeedsApproval);
        let text = serde_json::to_string(&w).unwrap();
        assert!(text.contains(r#""status":"needs-approval""#), "{text}");
        assert_eq!(serde_json::from_str::<Worker>(&text).unwrap(), w);
        let odd: Worker = serde_json::from_str(r#"{"id":"x","status":"hovering"}"#).unwrap();
        assert_eq!(odd.status, Some(WorkerStatus::Unknown));
        assert_eq!(serde_json::to_string(&WorkerStatus::FailedHarness).unwrap(), r#""failed-harness""#);
        assert_eq!(WorkerStatus::FailedHarness.name(), "Failed (harness's)");
        assert_eq!(serde_json::to_string(&WorkerStatus::Sleeping).unwrap(), r#""sleeping""#);
        assert_eq!(serde_json::from_str::<WorkerStatus>(r#""sleeping""#).unwrap(), WorkerStatus::Sleeping);
        assert_eq!(WorkerStatus::Sleeping.name(), "Sleeping");
    }

    #[test]
    fn from_state_is_the_pure_rule() {
        assert_eq!(WorkerStatus::from_state(WorkerState::Failed, false), WorkerStatus::FailedHarness);
        assert_eq!(WorkerStatus::from_state(WorkerState::Failed, true), WorkerStatus::Failed);
        assert_eq!(WorkerStatus::from_state(WorkerState::Queued, true), WorkerStatus::Queued);
        assert_eq!(WorkerStatus::from_state(WorkerState::Done, false), WorkerStatus::Done);
        assert_eq!(WorkerStatus::from_state(WorkerState::Other, false), WorkerStatus::Unknown);
    }

    #[test]
    fn shell_run_takes_a_worker_id_and_leaves_it_out_when_absent() {
        let run: crate::ui_events::Event = serde_json::from_str(r#"{"type":"shell-run","call":"c","command":"ls","cwd":"/","timeout":5,"worker":"20261127034512-k3f9"}"#).unwrap();
        assert!(matches!(&run, crate::ui_events::Event::ShellRun { worker: Some(w), .. } if w == "20261127034512-k3f9"));
        let old: crate::ui_events::Event = serde_json::from_str(r#"{"type":"shell-run","call":"c","command":"ls","cwd":"/","timeout":5}"#).unwrap();
        assert!(!serde_json::to_string(&old).unwrap().contains("worker"));
    }

    fn command() -> Worker {
        let mut w = Worker::new("20261127034512-k3f9", WorkerKind::Background, WHAT_COMMAND, "cargo build --release", WorkerState::Running);
        w.owner = Some(WorkerOwner { agent: "2026-11-27-102745+0800-designer-7".into(), microspace: "arch".into() });
        w.parent = Some("20261127022745-a1c0".into());
        w.started = Some("2026-11-27T11:45:12+08:00".into());
        w.note = Some("Compiling microprotocol v6.5.0".into());
        w
    }

    #[test]
    fn the_designs_example_worker_round_trips_and_leaves_out_what_is_absent() {
        let text = r#"{"id":"20261127034512-k3f9","kind":"background","what":"command","owner":{"agent":"2026-11-27-102745+0800-designer-7","microspace":"arch"},"parent":"20261127022745-a1c0","label":"cargo build --release","state":"running","started":"2026-11-27T11:45:12+08:00","note":"Compiling microprotocol v6.5.0"}"#;
        let w: Worker = serde_json::from_str(text).unwrap();
        assert_eq!(w, command());
        assert_eq!(serde_json::to_string(&w).unwrap(), text);
        assert!(!text.contains("null"));
        assert_eq!(index_line(&w), text);
    }

    #[test]
    fn a_worker_reads_leniently_and_keeps_an_unknown_what() {
        let w: Worker = serde_json::from_str(r#"{"id":"20261127034512-k3f9","kind":"daemon","what":"hover","state":"paused","newer":1}"#).unwrap();
        assert_eq!((w.kind, w.state, w.what.as_str(), w.label.as_str()), (WorkerKind::Other, WorkerState::Other, "hover", ""));
        assert!(!w.is_ended(), "a state it doesn't know has not ended");
        let bare: Worker = serde_json::from_str(r#"{"id":"20261127034512-k3f9","what":"shell"}"#).unwrap();
        assert_eq!((bare.kind, bare.state), (WorkerKind::Other, WorkerState::Other));
    }

    #[test]
    fn kinds_and_states_are_kebab_case_and_four_of_the_states_have_ended() {
        for (kind, name) in [(WorkerKind::Persistent, "persistent"), (WorkerKind::RunOnce, "run-once"), (WorkerKind::Background, "background")] {
            assert_eq!(serde_json::to_value(kind).unwrap(), json!(name));
        }
        let states = [
            (WorkerState::Scheduled, "scheduled", false),
            (WorkerState::Queued, "queued", false),
            (WorkerState::Running, "running", false),
            (WorkerState::Done, "done", true),
            (WorkerState::Failed, "failed", true),
            (WorkerState::Stopped, "stopped", true),
            (WorkerState::Skipped, "skipped", true),
        ];
        for (state, name, ended) in states {
            assert_eq!(serde_json::to_value(state).unwrap(), json!(name));
            assert_eq!(serde_json::from_value::<WorkerState>(json!(name)).unwrap(), state);
            assert_eq!(state.is_ended(), ended, "{name}");
        }
    }

    #[test]
    fn ids_have_the_time_and_four_base_32_characters() {
        // 2026-11-27 03:45:12 UTC
        let epoch = 1_795_751_112;
        let id = new_id(epoch, 0);
        assert_eq!(id, "20261127034512-0000");
        assert!(is_valid_id(&id) && is_valid_id("20261127034512-k3f9"));
        let all = new_id(epoch, (1 << 20) - 1);
        assert_eq!(all, "20261127034512-zzzz");
        assert_eq!(new_id(epoch, 1 << 20), id, "only the low 20 bits count");
        let distinct: std::collections::BTreeSet<String> = (0..1000u32).map(|n| new_id(epoch, n * 997)).collect();
        assert_eq!(distinct.len(), 1000);
        for bad in ["", "20261127034512k3f9", "20261127034512-K3F9", "20261127034512-k3f", "2026112703451-k3f9", "20261127034512-k3f9x", "2026112703451a-k3f9"] {
            assert!(!is_valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn a_commands_label_is_its_first_line_cut_at_eighty_characters() {
        assert_eq!(command_label("cargo build\ncargo test"), "cargo build");
        assert_eq!(command_label("  ls  "), "ls");
        assert_eq!(command_label(&"x".repeat(200)).chars().count(), LABEL_MAX);
        assert_eq!(command_label(&"é".repeat(200)).chars().count(), LABEL_MAX);
        assert_eq!(command_label(""), "");
    }

    #[test]
    fn the_harness_workers_and_the_macrospace_wide_ones_are_named() {
        for what in ["idle-compact", "cold-check", "beacon", "limit-wait", "resume", "tmp-sweep", "audit-trim", "report-age", "worker-sweep"] {
            assert!(harness_what(what), "{what}");
        }
        assert!(!harness_what("shell") && !harness_what("command") && !harness_what("prompt") && !harness_what("hover"));
        for what in ["tmp-sweep", "audit-trim", "report-age", "worker-sweep"] {
            assert!(macrospace_wide(what), "{what}");
        }
        assert!(!macrospace_wide("resume") && !macrospace_wide("idle-compact"));
    }

    #[test]
    fn intervals_are_digits_and_a_unit() {
        assert_eq!(parse_interval("90m"), Some(5400));
        assert_eq!(parse_interval("2h"), Some(7200));
        assert_eq!(parse_interval("1d"), Some(86_400));
        assert_eq!(parse_interval("2w"), Some(1_209_600));
        for bad in ["", "h", "0h", "2", "2x", "1.5h", "-2h", "+2h", " 2h", "2h ", "2 h", "1234567h", "２h"] {
            assert_eq!(parse_interval(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn date_times_carry_an_offset() {
        for good in ["2026-11-27T18:00:00+11:00", "2026-11-27 18:00:00-05:00", "2026-11-27T07:00:00Z"] {
            assert!(is_date_time(good), "{good}");
        }
        for bad in ["", "2026-11-27", "2026-11-27T18:00:00", "2026-11-27T18:00:00+1100", "2026-13-27T18:00:00+11:00", "2026-11-27T24:00:00+11:00", "2026-11-27T18:60:00Z", "2026-11-27T18:00:00+24:00", "2026-11-27T18:00:00+11:60", "2026-11-27X18:00:00Z", "２026-11-27T18:00:00Z"] {
            assert!(!is_date_time(bad), "{bad:?}");
        }
    }

    #[test]
    fn calendar_rules_are_days_and_a_time() {
        assert_eq!(CalendarRule::parse("daily 18:00"), Some(CalendarRule { days: CalendarRule::ALL_DAYS, hour: 18, minute: 0 }));
        let weekdays = CalendarRule::parse("weekdays 09:00").unwrap();
        assert!((0..5).all(|d| weekdays.runs_on(d)) && !weekdays.runs_on(5) && !weekdays.runs_on(6) && !weekdays.runs_on(7));
        let some = CalendarRule::parse("mon,thu 08:30").unwrap();
        assert_eq!((some.days, some.hour, some.minute), (0b000_1001, 8, 30));
        assert!(some.runs_on(0) && some.runs_on(3) && !some.runs_on(1));
        assert_eq!(CalendarRule::parse("sun 23:59").unwrap().days, 0b100_0000);
        for bad in ["", "daily", "daily 18", "daily 1800", "daily 6:00", "daily 24:00", "daily 18:60", "daily  18:00", "Daily 18:00", "mon,mon 08:00", "mon, thu 08:00", "mon,,thu 08:00", "funday 08:00", "mon,thu", "daily 18:00 now", "daily +8:00"] {
            assert_eq!(CalendarRule::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_schedule_has_one_form_and_its_parts_are_checked() {
        let at = |s: &str| Schedule { at: Some(s.into()), ..Schedule::default() };
        let every = |s: &str| Schedule { every: Some(s.into()), ..Schedule::default() };
        let calendar = |s: &str| Schedule { calendar: Some(s.into()), ..Schedule::default() };
        assert_eq!(at("2026-11-27T18:00:00+11:00").check(), Ok(()));
        assert_eq!(every("1h").check(), Ok(()));
        assert_eq!(every("1d").check(), Ok(()));
        assert_eq!(calendar("weekdays 09:00").check(), Ok(()));
        assert_eq!(Schedule::default().check(), Err(ScheduleError::NoForm));
        assert_eq!(Schedule { at: Some("2026-11-27T18:00:00Z".into()), every: Some("2h".into()), ..Schedule::default() }.check(), Err(ScheduleError::ManyForms));
        assert_eq!(at("tomorrow").check(), Err(ScheduleError::BadAt));
        assert_eq!(every("soon").check(), Err(ScheduleError::BadEvery));
        assert_eq!(every("59m").check(), Err(ScheduleError::TooSoon));
        assert_eq!(calendar("daily").check(), Err(ScheduleError::BadCalendar));
        assert_eq!(Schedule { grace: Some("a while".into()), ..every("2h") }.check(), Err(ScheduleError::BadGrace));
        assert_eq!(Schedule { grace: Some("30m".into()), ..every("2h") }.check(), Ok(()));
        assert_eq!(ScheduleError::TooSoon.refusal(), WorkerRefusal::TooSoon);
        assert_eq!(ScheduleError::NoForm.refusal(), WorkerRefusal::BadSchedule);
        for error in [ScheduleError::NoForm, ScheduleError::ManyForms, ScheduleError::BadAt, ScheduleError::BadEvery, ScheduleError::TooSoon, ScheduleError::BadCalendar, ScheduleError::BadGrace] {
            assert!(!error.detail().is_empty());
        }
    }

    #[test]
    fn the_grace_defaults_to_an_hour() {
        let every = Schedule { every: Some("2h".into()), ..Schedule::default() };
        assert_eq!(every.grace_secs(), 3600);
        assert_eq!(Schedule { grace: Some("30m".into()), ..every.clone() }.grace_secs(), 1800);
        assert_eq!(Schedule { grace: Some("junk".into()), ..every }.grace_secs(), 3600);
    }

    #[test]
    fn a_schedule_leaves_out_what_is_absent_and_a_worker_nests_it() {
        let schedule = Schedule { calendar: Some("daily 18:00".into()), grace: Some("2h".into()), ..Schedule::default() };
        assert_eq!(serde_json::to_string(&schedule).unwrap(), r#"{"calendar":"daily 18:00","grace":"2h"}"#);
        assert_eq!(serde_json::to_string(&Schedule::default()).unwrap(), "{}");
        let mut w = Worker::new("20261127040000-p9x2", WorkerKind::RunOnce, WHAT_PROMPT, "regression run", WorkerState::Scheduled);
        w.schedule = Some(schedule);
        w.scheduled = Some("2026-11-27T18:00:00+11:00".into());
        let back: Worker = serde_json::from_str(&serde_json::to_string(&w).unwrap()).unwrap();
        assert_eq!(back, w);
    }

    #[test]
    fn the_refusals_and_the_clients_frames_round_trip() {
        for (refusal, name) in [
            (WorkerRefusal::TooMany, "too-many"),
            (WorkerRefusal::Past, "past"),
            (WorkerRefusal::TooSoon, "too-soon"),
            (WorkerRefusal::BadSchedule, "bad-schedule"),
            (WorkerRefusal::Unsupported, "unsupported"),
            (WorkerRefusal::NoWorker, "no-worker"),
            (WorkerRefusal::NotScheduled, "not-scheduled"),
        ] {
            assert_eq!(serde_json::to_value(refusal).unwrap(), json!(name));
        }
        assert_eq!(serde_json::from_value::<WorkerRefusal>(json!("quota")).unwrap(), WorkerRefusal::Other);
        let output = WorkerOutput { worker: "20261127034512-k3f9".into(), lines: Some(200), req: Some("r1".into()) };
        let text = serde_json::to_string(&output).unwrap();
        assert_eq!(text, r#"{"type":"worker-output","worker":"20261127034512-k3f9","lines":200,"req":"r1"}"#);
        assert_eq!(serde_json::from_str::<WorkerOutput>(&text).unwrap(), output);
        let bare: WorkerOutput = serde_json::from_str(r#"{"type":"worker-output","worker":"x"}"#).unwrap();
        assert_eq!((bare.lines, bare.req), (None, None));
        let stop = WorkerStop { worker: "20261127034512-k3f9".into() };
        assert_eq!(serde_json::to_string(&stop).unwrap(), r#"{"type":"worker-stop","worker":"20261127034512-k3f9"}"#);
        let lines = WorkerLines { worker: "w".into(), lines: vec!["a".into(), "b".into()], more: true, req: None };
        assert_eq!(serde_json::to_string(&lines).unwrap(), r#"{"type":"worker-lines","worker":"w","lines":["a","b"],"more":true}"#);
        assert_eq!(serde_json::to_string(&WorkerLines { more: false, ..lines }).unwrap(), r#"{"type":"worker-lines","worker":"w","lines":["a","b"]}"#);
    }

    #[test]
    fn the_index_and_the_record_have_their_paths() {
        assert_eq!(index_file_name("2026-11-27"), "2026-11-27.jsonl");
        assert_eq!(index_path(Path::new("/s"), "2026-11-27"), Path::new("/s/workers/2026-11-27.jsonl"));
        assert_eq!(record_dir(Path::new("/ms/.microspace"), "20261127034512-k3f9"), Path::new("/ms/.microspace/workers/20261127034512-k3f9"));
        assert_eq!(RECORD_FILE_MODE, 0o600);
        assert_eq!((RECORD_CAP_BYTES, RECORD_HEAD_BYTES, RECORDS_TOTAL_CAP_BYTES), (8 << 20, 1 << 20, 1 << 30));
    }

    #[test]
    fn a_ran_entry_names_the_worker_what_and_state_and_is_neither_notable_nor_routine() {
        let fields = ran_fields("20261127180000-b7q4", WHAT_PROMPT, WorkerState::Running);
        assert_eq!(Value::Object(fields.clone()), json!({"event": "ran", "worker": "20261127180000-b7q4", "what": "prompt", "state": "running"}));
        let mut entry = Map::new();
        entry.insert("kind".into(), json!(microprotocol_util::audit::KIND_WORKER));
        entry.extend(fields);
        let entry = Value::Object(entry);
        assert!(!microprotocol_util::audit::is_notable(&entry) && !microprotocol_util::audit::is_routine(&entry) && !microprotocol_util::audit::is_alert(&entry));
    }
}

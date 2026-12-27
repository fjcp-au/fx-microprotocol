# Scheduled prompts

- **What it is:** a prompt sent to an agent at a time, as a `line` of origin `schedule`
- **Since v7.18.0:** it has its own frames, feature and audit entry, no longer under `worker-`
- **Covers:** the frames, the schedule rules and the audit entry
- **Leaves to others:** workers to [workers.md](workers.md), the audit entry's place in the log to [audit-log.md](audit-log.md)


## The wire


### What MICA sends

- **`prompt-schedule`:** `{req, prompt, label, schedule}`; schedules a prompt for this agent
- **`prompt-cancel`:** `{req, id}`; cancels one of the agent's prompts
  - With no `id` it cancels nothing, and the answer lists the agent's prompts
- **Gated:** MICA sends them only under the `prompt-schedules` feature


### What the harness sends MICA

- **`prompt-scheduled`:** `{req, prompt}`; the `ScheduledPrompt` as held, with `id`, `next_due` and `created` filled
- **`prompt-cancelled`:** `{req, id, prompts}`
  - `prompts` is the agent's list after the cancel
  - `id` is left out when the request had none
- **`prompt-refused`:** `{req, reason, detail}`
  - `reason` is `too-many`, `past`, `too-soon`, `bad-schedule` or `no-prompt` (`PromptRefusal`)
  - An unknown reason reads as `other`
  - `detail` is a line for the model, left out when empty
- **A due prompt has no frame:** the harness sends a `line` of origin `schedule` (`ORIGIN_SCHEDULE`)
  - It holds the line until MICA's turn ends, as it does mail
  - One that arrives mid-turn is queued like any `line`
- **A prompt that starts with `/` is not run as a command:** origin `schedule` is not one that may run a slash command (see [line-origin.md](line-origin.md#which-origins-may-run-a-slash-command))
  - It reaches the AI as text, with a notice
  - The AI may call the matching tool, behind its gate
  - A reminder is written by the agent itself, so it must not skip the human's y/N


### What the macro harness sends every client

- **`scheduled-prompts`:** `{microspace, prompts}`, the microspace's list of `ScheduledPrompt`
  - `microspace` is the microspace's location: its path relative to the macrospace root, as `browse` and `resume-queue` use it
  - It is never the microspace's mail code
  - MICA never sends it
  - One per microspace, the last value
  - Sent on attach and at every change
  - An empty `prompts` clears the row


### A `ScheduledPrompt`

- **Fields:** `{id, stamp, name, address?, prompt, label, schedule, created, next_due, last_ran?}`
- **`stamp`:** the agent's start stamp, which outlives a rename


### Feature

- **`prompt-schedules`** (`HARNESS_FEATURE_PROMPT_SCHEDULES`), in the inbound `harness` line's `features`
- **MICA offers** the scheduling tools only under it
- **An older reader** skips each new event and request, and ignores each new field


## Deprecated names

- **Still sent and read until the next major:** `worker-schedule`, `worker-cancel`, `worker-due`, `worker-scheduled`, `worker-cancelled`, `worker-refused`
- **Also:** `WorkerRefusal`, `worker-schedules` (`HARNESS_FEATURE_WORKER_SCHEDULES`) and `worker-due` (`HELLO_FEATURE_WORKER_DUE`)
- **New code uses** the names above
- **`worker::*` re-exports** the schedule types from `scheduled_prompt`, so old paths still compile


## The schedule

- **Only a prompt** is scheduled
- **A `Schedule` has exactly one of:**
  - `at`: once, at a date-time with its offset; one in the past is refused (`past`)
  - `every`: an interval of at least an hour (`2h`, `1d`; `parse_interval`); a shorter one is refused (`too-soon`)
  - `calendar`: a rule in local time (`daily 18:00`, `weekdays 09:00`, `mon,thu 08:30`; `CalendarRule::parse`)
- **`grace`** is optional: how late a run may still start (default 1 hour, `GRACE_DEFAULT_SECS`)
- **After a closed window or a sleep,** the latest missed run of a recurring schedule runs if within `grace`
  - Each earlier missed run is `skipped`, once, with no burst of catching up
- **`Schedule::check`** says whether a schedule is well formed (`ScheduleError`, which gives `prompt_refusal`)
- **A reminder** uses `Schedule::check_reminder` instead
  - Its `every` may be as short as 1 minute (`REMINDER_EVERY_MIN_SECS`) (the human's word, backlog item 101420)
  - `ScheduleError::reminder_detail` gives the line for the model: `TooSoon` names the 1 minute limit
  - `schedule-prompt` and workers keep the 1 hour minimum (`EVERY_MIN_SECS`)
- **The harness checks** whether `at` is past, and how many an agent holds (at most `MAX_SCHEDULES_PER_AGENT`, else `too-many`)
- **The timer and the files** are the macro harness's, not this crate's


## The audit entry

- **Each run** adds a `schedule` `ran` entry; missed runs add `skipped` with a `count`
- **Fields:** `id`, `label`, and the agent
- **Names:** `audit::KIND_SCHEDULE`, `EVENT_RAN`, `EVENT_SKIPPED`
- **Details:** [audit-log.md](audit-log.md), "The `schedule` entries"


## Reminders

- **What changes:** a scheduled prompt becomes a reminder kept in the agent's own package, under the harness feature `reminders` (`HARNESS_FEATURE_REMINDERS`)
  - the design is fx-agents-arch's `docs/2026-12-03-sidebar-rows-and-names-design.md`, "The wire (mitp)"
- **The time maths lives here:** `first_due`, `next_after`, `next_calendar`, `decide`, `Zone`, `Local` and the time formats are in `scheduled_prompt.rs`
  - the toolbox and the macro harness compute the next due with the same code
  - they moved from maha's `macroharness-prompts`, with their tests (`tests/schedule_time.rs`)
- **New, all additive:**
  - `reminders-changed {}` (`Event::RemindersChanged`), MICA to the macro harness: reread this agent's file
  - the `line` of origin `schedule` gains `reminder: <id>` (`GateReply::Line.reminder`)
  - `reminder-cancel {microspace, stamp, id}` (`scheduled_prompt::ReminderCancel`, a standalone frame like the requests in `packages`), a client to the macro harness
  - each `scheduled-prompts` entry gains `queued: bool` (`ScheduledPrompt.queued`): fired, and its turn has not started
- **Kept:** the `scheduled-prompts {microspace, prompts}` listing, and each entry's `stamp`, so an older app still shows its Schedule row
- **Deprecated:** `prompt-schedule`, `prompt-cancel`, their answers, and the feature `prompt-schedules`
  - still sent and read until the next major release
- **The audit kind:** new entries are `reminder` (`fired`); readers still show old `schedule` entries ([audit-log.md](audit-log.md), "The `reminder` entries")


## A reminder's off switch

- **What it is:** a reminder can be switched off and on; it keeps its schedule while off and is never fired
- **Design:** fx-agents-arch's `docs/designs/2026-12-11-140744-reminder-off-switch-design.md`; this section is the wire (mitp-2)
- **Feature:** `reminder-switch` (`HARNESS_FEATURE_REMINDER_SWITCH`), in the harness line's `features`, beside `reminders`
  - a client offers the switch only when it is there
- **`ScheduledPrompt.enabled`:** a bool, default `true`, left out when `true`
  - an older reader sees today's listing
  - `ScheduledPrompt::default()` is on
- **`reminder-enable {microspace, stamp, id, enabled}`** (`scheduled_prompt::ReminderEnable`), a client to the macro harness
  - a standalone frame like `reminder-cancel`, with no `Request` variant
  - not answered: the new `scheduled-prompts` follows
  - all four fields are required: it is a new frame
- **The firing rule is the harness's:** a reminder fires only when it is on and its agent is active
  - this crate carries the flag, the frame and the audit names, and checks nothing of them
- **Audit:** the `reminder` kind gains `skipped`, with `id`, `label` and `why` (`inactive`)
  - `audit::{EVENT_REMINDER_SKIPPED, WHY_INACTIVE}`; `EVENT_SKIPPED` stays the `schedule` kind's ([audit-log.md](audit-log.md), "The `reminder` entries")


## A reminder that runs a call

- **What it is:** a reminder holds a tool call instead of a prompt, and the harness makes it at each due time with no model
- **Design:** fx-agents-arch's `docs/designs/2026-12-08-100857-reminder-runs-script-design.md`; this section is the wire (mitp-1)
- **Feature:** `reminder-calls` (`HARNESS_FEATURE_REMINDER_CALLS`), in the harness line's `features`, beside `reminders`
- **New fields of a `ScheduledPrompt`,** all optional and left out when unset:
  - `call`: `{tool, args}` (`ReminderCall`); `tool` is `run-shell` or a curated script's tool name
    - `args`: the object the agent would pass; a missing or odd `unsandboxed` means sandboxed
  - `timeout`: seconds, 1 to `REMINDER_TIMEOUT_MAX_SECS` (600); absent means `REMINDER_TIMEOUT_DEFAULT_SECS` (60); `ScheduledPrompt::timeout_secs`
  - `last_exit`: the last run's exit code, `-1` for a timeout or a lost run
  - `running`: a run is going now
- **`prompt`:** may be empty with a `call`; when set, it heads the wake turn
- **This crate checks nothing of these:** mito's store checks the call, `args` and `timeout`
- **`ReminderRun`:** what `fx-microharness reminder-run` prints: `{exit, stdout, stderr, timed_out?, bytes_cut?, needs_session?}`
  - `exit` is `-1` for a killed run or one that never started
  - `bytes_cut` is what the runner itself dropped
  - `needs_session`: a gate asked for approval, so nothing ran, and the agent's session must run the call
  - `ReminderRun::wakes`: true when `exit` isn't 0, the run timed out, or stdout or stderr isn't empty
    - a `needs_session` result is usually exit 0 with no output, so check `needs_session` first, then `wakes`
- **`call_text(reminder, run)`:** the one place that makes the wake turn's text
  - it holds the label, the schedule, the call, the exit code or the timeout, the reminder's `prompt` and each stream
  - each stream is headed as data, not instructions, and ends with `[end of stdout]` or `[end of stderr]`
  - the schedule's words come from `Schedule::words`, which maha can use too
  - a stream over `CALL_STREAM_MAX_BYTES` (1 KB) keeps its first and last 512 bytes, cut at a character boundary, with a note of the bytes cut
- **An older reader** ignores the new fields; a reminder without them reads as today

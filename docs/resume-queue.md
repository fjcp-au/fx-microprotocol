# The resume queue

How a front end shows, and steers, the agents the macro harness brings back after a relaunch: the frames of the macro harness's `resume` session kind, the shape of the agents it remembers, and the wording of the resume note. The serde types are `crates/microprotocol/src/resume.rs`, and the fixture is `docs/fixtures/resume-session.jsonl`. The design is fx-agents-arch's `docs/resume-after-relaunch-design.md` ("The resume queue and its pacing", "What the human sees"); the pacing rules (order, the pacer's slots) are the harness's and are written there, not here. Since fx-microprotocol 5.7.0 (not yet released).


## The parts

- **The queue** is the harness's: after a relaunch it lists the conversations that were at work (and the standing agents), and starts them as the pacing allows
- **The harness** serves the kind itself: there is no process. It sends a front end the whole queue whenever it changes, and takes the three requests below
- **A front end** draws the "Resuming" strip, and sends Pause, Resume now and Skip

```
front end  ◀── event {payload: {"type":"resume-queue",…}} ──  harness
front end  ──  input {payload: {"type":"resume-pause" | "resume-go" | "resume-skip",…}} ──▶ harness
```

- **Additive, as every wire here:** a reader skips a frame `type` it doesn't know and ignores a field it doesn't know; `resume::Event` decodes an unknown down frame as `Unknown`, and an unknown state, `why` or `reason` as the catch-all of its enum (`Unknown`, `Other`)


## Starting a resume session

The harness protocol's `start`, with the macrospace root as its location and no payload, as for any session of the macro harness:

```json
{"type":"start","kind":"resume","location":"."}
```

- `kind`: `resume` (`resume::KIND`); `location`: `.` (`resume::LOCATION`)
- **One per harness:** a `start` while one runs joins it; there is never a second
- **No process:** the harness runs it itself, and it ends when its last watcher leaves
- **Listed in `hello`'s `kinds`:** so a client knows the harness serves it


## The event: `resume-queue`

```json
{"type":"resume-queue","state":"held","reason":"rejected","resets_at":1796083200,"entries":[{"microspace":"_common/fx-microprotocol","stamp":"2026-11-19-101500+1100","name":"mitp work","address":"mitp/work","why":"mid-turn","state":"held","reason":"rejected","since":"2026-11-20 09:08:12+11:00"}]}
```

It rides in the harness protocol's `event` payload.

- **Whole snapshots, never deltas:** a front end replaces what it holds. Sent on attach (to that watcher alone), and to every watcher whenever the queue changes
- **An empty `entries`** means the queue is done, or there was nothing to resume: a front end drops its strip. It says "nothing to resume" only when `resumed` is empty too. A queue that is done is sent once more as `{"type":"resume-queue","state":"running","entries":[]}` (with `resumed`, when it has any) so a watcher that saw it running sees it end
- **When an entry leaves the list:** once its turn ends, it reaches a gate, or the human or mail starts it first. So an agent can be in one snapshot and gone from the next (in the fixture, `comms` is: its turn ended)
- **When the queue is done:** once no entry is `queued`, `starting` or `held`. Skipped and failed entries stay listed until then, and go with the empty snapshot
- `state`: the queue as a whole
  - `running`: starting entries as the pacing allows
  - `paused`: the human paused it; nothing new starts, what is starting carries on
  - `held`: nothing starts, for `reason`
  - anything else reads as `unknown`
- `reason`: with `held`, why: `ask` (`[harness] resume = "ask"`: everything waits for `resume-go`), `rejected` (a usage window is rejected: held until `resets_at`), `load` (the machine's load is over its limit) or `pacer` (since v7.18.0: the pacer gives 0 slots). Omitted otherwise
- `resets_at`: with a `rejected` hold, when the window resets, in epoch seconds (as a usage window's `resets_at`, docs/usage-limits.md). Omitted otherwise
- `pace`: how the queue is pacing itself when it is not at full pace; omitted otherwise. It is a note for the strip, not a hold: the queue is `running`, and it shows only as fewer entries `starting`. A value this build doesn't know reads as `other`
  - `single`: one entry starts at a time. Before v6.16.0 this meant a usage window was at 80% or over; from v6.16.0 (with a macro harness that runs the pacer, [pacing.md](pacing.md)) it means the pacer has one free slot
  - `paced` (since v6.16.0): the pacer has more than one free slot but fewer than the queue's own cap (`AT_ONCE`), so the queue starts that many at a time. An older reader reads it as `other` and shows no note
  - The queue starts `min(AT_ONCE, free slots)` entries at a time; the 80% single-file rule is gone, so a window at 80% or over no longer sets a pace by itself
- **A usage window at 80% or over is not a hold:** there is no `usage` reason. Only `rejected` holds the queue
- `entries`: in the order the queue runs them; absent reads as empty
- `resumed` (since v8.16.0): the agents this relaunch brought back, oldest first, so a done queue can still say what it did
  - each is `microspace`, `stamp`, `name`, `address` and `why`, as in an entry (`resume::Resumed`); `name` and `address` are omitted when empty
  - it stays on every snapshot, the done one included, for the harness's life
  - **capped at the latest 50** (`resume::RESUMED_MAX`): the oldest drop first
  - omitted when none; an older reader ignores it
- **A stale `rejected` figure is retried (since v7.17.0):** figures refresh only on a request, and a held queue makes none, so a limit that lifted early would never be seen
  - a rejected figure older than 10 minutes (`RETRY_AFTER`, by its `observed_at`) no longer refuses a probe
  - at most one probe per 10 minutes across the queue, even while the pacer is stopped for that figure
  - with mail for a held agent, the mail's probe is that one; without, the minute tick probes the first held agent (the coordinator, then by rank) with a `resume_try`, the failed turn resent
  - a probe still refused brings back a fresh figure, so the agent stays held
  - a file agent is not probed: it waits for its lift
  - no wire change: the `resume-queue` event is as above

An entry:

- `microspace`: the microspace's path relative to the macrospace root, `.` for the macrospace's own. With `stamp`, the conversation's identity
- `stamp`: the conversation's stamp, as in its directory name (`2026-11-19-101500+1100`)
- `name`: the conversation's display name, for the strip; never empty from v7.0.0 (its name, else its file's path, else its package's folder name, `packages::unnamed_package_name`); an older sender omits it when it has none
- `address`: its macromail address, `CODE/NAME`, when it has one; omitted otherwise
- `why`: `mid-turn` (it was working, waiting or at an approval when the harness went down) `standing` (the microspace's config names it a standing agent, started idle) or `limited` (since v6.6.0: a usage limit stopped it, and its cut turn comes back when the limit lifts; docs/limits.md) or `shells` (since v8.4.0: it has running shells to bring back, "Running shells", below) or `open` (since v8.14.0: it was open when the last harness stopped, idle or asleep, and comes back open: no turn and no model call); anything else reads as `other`, so an older build reads `open` as `other`
- `shells`: with `why` `shells`, the labels of the shells to bring back (since v8.4.0); omitted when none; an older reader ignores it
- `state`: `queued`, `starting` (started, and not yet at the end of its turn, a gate or a failure), `held` (kept back, for `reason`), `skipped` (the human skipped it: not resumed) or `failed` (MICA could not start it: not resumed, `detail` says why); anything else reads as `unknown`. `skipped` and `failed` stay listed until the queue is done
- `reason`: with `held`, why, and what clears it. Anything else reads as `other`. Omitted otherwise
  - `ask`: the queue's; `resume-go` clears it
  - the queue's `rejected` hold applies only to entries on the subscription (since v8.32.0): an entry whose `usage_limits` is `false` shows `queued` or `starting` under it, as no Claude account's window applies to it
  - `rejected` and `load`: the queue's, and an entry held under them; they clear when the condition does, and a bare `resume-go` does not clear them (a `limited` entry is the exception, below). A `limited` entry held for `rejected` is a window's: its `resets_at` says when it lifts
  - `credit` (since v6.6.0): a `limited` entry, held because credit is out or a cap was reached, with no reset to wait for; it stays held until a `resume-go` naming it (Try now, after a top-up) or a line the human types to the agent
  - `cap`: the microspace's cap of active agents refused it (not `limits::LimitKind::Cap`, a spending cap an account set: a `limited` entry for that is held as `credit`, or as `rejected` when the provider gave a reset); it stays listed, held, until there is room or the human opens it himself
  - `age`: its cut is older than the age limit; it stays held until the human opens it himself (or a `resume-go` naming it)
  - `crash-loop`: it was cut off again and again without finishing a turn between (`RememberedAgent.cuts`); held as `age`
  - `locked`: another process holds its conversation's lock; held until the lock is gone or the human opens it himself
  - `linked-folder` (since v6.15.0): a link on the way in a mail folder, which Macromail will not follow; held until the link is gone
  - `pacer` (since v7.18.0): the pacer gives 0 slots and something is queued; held until it frees one
    - sent only as the queue's `reason`, with `state` `held`, never as an entry's
    - `ask`, `rejected` and `load` win over it, in that order
    - the entries stay `queued`: the pacer holds the whole queue, not each entry
    - an older reader reads it as `other` and shows "Held" as before
- `resets_at` (since v6.6.0): with `held` for `rejected`, on a `limited` entry, when its window resets, in epoch seconds; omitted otherwise
- `account` (since v6.22.0): on a `limited` entry, the account the limit was hit on (`limits::Limit::account`, a `claude_accounts` name, never an email or token), so the queue can tell which entries a switch to another account would free; omitted when unknown, and an older reader ignores it
- `detail`: with `failed`, MICA's words for why it did not start; omitted otherwise
- `since`: when the agent was last known to be at work, `2026-11-20 09:08:12+11:00` (the remembered `changed`); omitted when not known

- The code: `resume::Event::ResumeQueue { state, reason, resets_at, pace, entries, resumed }`, `resume::Entry`, and the enums `QueueState`, `Pace`, `Why`, `EntryState` and `HoldReason`; `Event::empty()` is the done queue of a relaunch that resumed nothing


## The input: `resume-pause`, `resume-go`, `resume-skip`

```json
{"type":"resume-pause"}
{"type":"resume-go"}
{"type":"resume-go","microspace":"_common/fx-microprotocol","stamp":"2026-11-19-101500+1100"}
{"type":"resume-go","all":true}
{"type":"resume-skip","microspace":"_common/fx-microprotocol","stamp":"2026-11-19-101500+1100"}
{"type":"resume-skip","all":true}
```

- `resume-pause`: nothing new starts until `resume-go`; what is starting carries on. The queue's `state` becomes `paused`
- `resume-go` ("resume now"), with no conversation: clears a pause and the `ask` hold, and nothing else. Entries held for `cap`, `age`, `crash-loop` or `locked` stay held, and a queue held for `rejected` or `load` stays held until the condition clears. Since v6.6.0 it is also Try now for every `limited` entry, held for `rejected` or `credit`: their holds clear, whatever the reset says (the queue's own `rejected` hold, if there is one, is not cleared). So one bare `resume-go` does both jobs. What the harness does with the entries then (the pacer's slots) is its pacing, in the design
- `resume-go` with `microspace` and `stamp` (both, or neither): the way to resume one held entry on purpose, whatever it was held for (a `limited` entry held for `rejected` or `credit` included: this is its Try now, for a window lifted early by a top-up as for credit). It starts a `queued` entry as well as a held one, past the queue's pace, `load` and the pacer. The queue's `state` and `pace` are left alone. The harness may still refuse it (`cap`, `locked`): the entry then stays held, or becomes `failed` with a `detail`
- `resume-go` with `all: true` (the type since v8.32.0, the feature since v8.33.0): does what a bare go does, and also releases entries held for `age`, `crash-loop` and `other`
  - it also lifts the queue's own `rejected` hold, until the queue is done: an agent started into a full window meets the limit on its first turn and is held again as `limited`, with its own floor
  - `load` and the pacer still hold: they ration what starts
  - the harness still refuses an entry for `cap` or `locked`
- **The feature `resume-go-all`** (`ui_events::HARNESS_FEATURE_RESUME_GO_ALL`, since v8.33.0): the `harness` line names it when the harness acts on `all`
  - a harness older than that ignores `all` and does a bare go, so a front end or MICA never sends `all` to a harness that did not offer it
- **Exactly one form of go:** `microspace` and `stamp` together (with `all` absent or `false`), `all: true` with neither, or none of them (a bare go; `all: false` alone is one). A `microspace` without a `stamp` (or the reverse), and both a conversation and `all: true`, are refused
- `resume-skip`: do not resume this conversation (`microspace` and `stamp`), or every entry (`all: true`). An entry already `starting` is not stopped; a skipped entry stays listed as `skipped`
- **Exactly one form of skip:** `microspace` and `stamp` together (with `all` absent or `false`), or `all: true` with neither. `{"type":"resume-skip"}`, `all: false` alone, a `microspace` without a `stamp` (or the reverse) and both a conversation and `all: true` are refused
- **Anything else is refused:** the session takes no other frame. The refusal is the harness's, in its protocol
- A skip naming a conversation not in the queue is no change
- **The answer** is not a frame of its own: the queue changes, and every watcher, the sender included, gets the new snapshot
- The code: `resume::Input::{Pause, Go(resume::Go), Skip(resume::Skip)}`; `Go::{Queue, One(Target), All}`; `Skip::One(Target)` or `Skip::All`; `Target { microspace, stamp }`


## The remembered agents

The harness remembers its sessions in `.macrospace/harness.local.json` (the viewers and editors it keeps are the harness's own type); the agents join them as an `agents` list, so a relaunch knows what to queue.

```json
{"agents":[{"microspace":"_common/fx-microprotocol","stamp":"2026-11-19-101500+1100","state":"working","changed":"2026-11-20 09:08:12+11:00"}]}
```

- `microspace`: its path relative to the macrospace root, as in an entry
- `stamp`: the conversation's stamp
- `state`: its last state, as `agents::AgentState` has it (`working`, `idle`, `waiting`, `approval`, `paused`; anything else reads as `unknown`). Absent reads as `unknown`
- `changed`: when the state last changed, `2026-11-20 09:08:12+11:00`; omitted when not known (an `Option`, as an entry's `since`)
- `cuts`: how many times it has been resumed since its last finished turn; omitted when 0. The harness raises it when it resumes the agent and zeroes it when a turn ends, so the crash-loop rule has something to read
- `stopped`: the human stopped it (Stop, or closed its tab), so it is not resumed; omitted when false
- `queued`: the text of each line the human had queued for the agent while it was busy, in order (v5.17.0); a relaunch sends them too, as his words with no origin, ahead of the carry-on. Omitted when none; an older file reads as none, and an older harness leaves the field alone when it rewrites the list
- `shells` (since v8.4.0): the agent's running shells that asked to come back (`resume` on `shell-run`, [shells.md](shells.md), "Resuming shells"), each `{label, cwd, command}` (`resume::RememberedShell`); omitted when none
- `provider` (since v8.32.0): the provider the agent last ran on (the session summary's `provider`, e.g. `anthropic-opus`); omitted when not known
- `usage_limits` (since v8.32.0): whether that provider spends the subscription, as `provider-changed.usage_limits` says; omitted when not known, and **absent counts as on the subscription**, as the pacer counts it
- **An older file without `agents` reads as empty**, and a harness that doesn't know the list leaves it alone
- The code: `resume::RememberedAgent`, for the `agents: Vec<RememberedAgent>` of the harness's remembered state (`#[serde(default)]`)
- **`alive`** (since v8.4.0, on the book itself, beside `agents`): the time the harness last knew it was running, `2026-12-02 09:08:12+11:00`, stamped by its minute tick. The harness owns the type, so there is none here
- **An older harness drops `shells`, `alive`, `provider` and `usage_limits`** when it rewrites the file, as serde drops what it doesn't know. A downgrade loses the shells


## Running shells

- **An agent with shells to bring back is queued** with `why` `shells`, even when it was idle, and its entry's `shells` names the labels
- **The agent comes back as usual:** the harness starts the shells again once it is up, then sends the `shells-resumed` line ([shells.md](shells.md), "Resuming shells")
- **The `age` hold reads `alive`** (since v8.4.0): an agent is held `age` when `alive` is more than `AGE_LIMIT` (24 hours) old, whatever its state. The age is how long the harness was down, not how long the agent sat in its state
- **No `alive` in the book** (the first start after the upgrade): the hold falls back to `changed`, as before
- **Skip drops the shells:** a skipped agent's shells are not started, and the book forgets them
- **A package that is gone** (moved, or deleted) cannot take its shells back: the harness drops them and writes a `shells-dropped` audit entry ([audit-log.md](audit-log.md))


## The resume note

When an agent whose turn was cut off is resumed, the next turn starts with a note, so it knows its calls may have half run. It is the harness's `line` (origin `harness`, `ui_events::ORIGIN_HARNESS`, which a front end treats as not typed by the human, docs/line-origin.md) and the first line of the turn's context.

```
[resumed: FXMacroscope was relaunched at 09:09:41+11:00; your turn was cut off. Calls with unknown effect: git-push, fx-macromail send (run-shell). Check what they did before repeating them, then carry on with what you were doing.]
```

- `resume::resumed_note(what, at, calls)` builds it: `what` is what happened (`FXMacroscope was relaunched`), `at` the time of the relaunch (`09:09:41+11:00`, Melbourne's offset), `calls` the calls with unknown effect, each as it should read (`git-push`, `fx-macromail send (run-shell)`)
- **With no call to name,** the sentence about calls reads `No call was running. Carry on with what you were doing.`
- `resume::RESUMED_NOTE_PREFIX` (`[resumed: `) is how a reader recognises one


## The report

When the queue settles, the harness writes one `harness` entry with `event` `resume-queue` to the audit log (docs/audit-log.md, "The `harness` entries") saying who was resumed and who was not. Until v6.0.0 it was a `resumed` line of `runs.jsonl` (`microprotocol_util::reports::AgentRecord::Resumed`), which is removed with the reports.

```json
{"mode":"auto","resumed":["arch/comms"],"held":[{"agent":"_common/fx-microprotocol/2026-11-19-101500+1100","reason":"cap"}],"skipped":[],"failed":[{"agent":"arch/review","detail":"no such conversation"}]}
```

- **The fields above** are the entry's own, after the common keys (`seq`, `at`, `kind` `harness`, and the rest)
- **`mode`:** the harness's `resume` setting for the start: `auto`, `ask` or `off`
- **`resumed`:** the agents resumed, each as its `CODE/NAME` address, or `microspace/stamp` when it has none
- **`held`, `skipped`, `failed`:** lists of `{agent, reason?, detail?}`: `agent` as above; `reason` usually with `held`, a `HoldReason`'s wire name; `detail` with `failed`; `reason` and `detail` are left out when absent
- **A reader** treats a field it does not find as empty, as it does any audit field a newer or older writer leaves out


## Turn-ending notices

When the harness repairs a turn that was cut off, it must tell a turn that ended on purpose (an interrupt, an error, a refusal, a core that exited) from one that was cut off after an informational notice (a retry, a login refresh, a rate-limit warning). The list of notices that end a turn lives here, so every core and the harness share it.

- `resume::is_turn_ending_notice(text) -> bool` is the test, on a notice's text
- `resume::ENDING_NOTICE_PREFIXES` is the list; each core and the harness emit their own, and **a new core adds its prefix there**

| Prefix                                                                           | Emitted by                              |
| -------------------------------------------------------------------------------- | --------------------------------------- |
| `[interrupted`                                                                   | fx-microloop and fx-microclaude         |
| `[api error`, `[the model's reply was`, `[the model produced no content`         | fx-microloop                            |
| `[claude: `, `[claude ended the turn`, `[claude exited`, `[rate limit: rejected` | fx-microclaude                          |
| `[core: `                                                                        | fx-microharness, for its link to a core |

- **`[claude: ` needs care:** fx-microclaude begins both its endings (claude's error text: `[claude: error_max_turns]`, `[claude: You've hit your session limit]`, `[claude: log in again with …]`) and its information with it. The information is left out: `INFORMATIONAL_CLAUDE_PREFIXES` (`[claude: the login`, `[claude: the refresh failed`, `[claude: Claude Code no longer has`) and any `[claude: …]` containing `CLAUDE_NO_TOOLS_MARKER` (` --- this turn has no tools;`)
- **`[rate limit: ` ends a turn only as `[rate limit: rejected`:** `[rate limit: allowed_warning …]` is information
- no wire change: a notice is still a `notice` event with free text; the list is only how a reader reads it


## Versions

| What                                                                                                   | Since                  |
| ------------------------------------------------------------------------------------------------------ | ---------------------- |
| the `resume` session kind's frames (`resume.rs`), `RememberedAgent` and `resumed_note`                 | fx-microprotocol 5.7.0 |
| `is_turn_ending_notice` and `ENDING_NOTICE_PREFIXES`                                                   | fx-microprotocol 5.8.0 |
| `AgentRecord::Resumed` and `ResumeEntry` (the report)                                                  | 5.9.0                  |
| `RememberedAgent::queued`                                                                              | 5.17.0                 |
| the report is a `harness` `resume-queue` audit entry; `AgentRecord::Resumed` and `ResumeEntry` removed | 6.0.0                  |
| `Why::Shells`, `Entry::shells`, `RememberedAgent::shells`, `RememberedShell`, the book's `alive`       | 8.4.0                  |
| `Why::Open`                                                                                            | 8.14.0                 |
| `ResumeQueue::resumed`, `Resumed` and `RESUMED_MAX`                                                    | 8.16.0                 |

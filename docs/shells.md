# Shells: a session's terminal, the wire

A folder session (and, since the session layout design, a file session: docs/file-sessions.md, "Shells") is a folder's conversation and its terminal, side by side. The terminal is shared and sandboxed: the agent's commands and the human's `$` and `$$` lines run in the same long-running shells, under the same sandbox, and the terminal shows them all. This spec is the wire for it, across its three links: the shell process and the harness, the harness and its front ends, MICA and the harness. The design is fx-agents-arch's `docs/folder-terminal-design.md` (the why: its `docs/concept.md`); this spec wins where they differ (see "Differences from the design"). Since fx-microprotocol v1.95.0.

- **The serde types:** `crates/microprotocol/src/shell.rs` (the process's frames, the watchers', the summary's `ShellInfo`, `plain_text`), `ui_events.rs` (`shell-run`, `shell-wait`, `shell-interrupt`, `shell-result`, `shell-refused`, the `line`'s `shell`, `HARNESS_FEATURE_SHELLS`)
- **The fixtures:** `docs/fixtures/shell.jsonl` (one shell's play on the process link, the watchers' frames, a summary; `tests/shell_fixtures.rs` plays it) and `docs/protocol-catalog.jsonl` (MICA's lines)
- **Words, as the concept has them:** a *session* is an awake conversation; its *view* is the process beside it, here the *terminal*; the *transcript* is the conversation as shown. The harness protocol's session kinds stay as they are: a folder session is its `agent` session, with shells; its `terminal` kind (a plain shell) is left for the front ends to retire
- **Additive, as every wire here:** a reader skips a frame `type` it doesn't know and ignores a field it doesn't know; `shell::Event` and `WatcherEvent` decode an unknown frame as `Unknown`, and a refusal's unknown reason as `other`
- **Bytes, as base64:** a terminal's traffic is bytes, not text, so every `data` is base64 (the standard alphabet, padded), as the harness protocol's terminal sessions have it


## The parts

```
front end ── input {payload: shell-input | shell-resize | shell-take-control | shell-open | shell-close} ──▶ harness
front end ◀── event {payload: shell-output | shell-size | shell-command | shell-done}, MICA's lines ── harness
                                           harness ── shell-run | shell-interrupt | shell-cancel | shell-input | shell-resize ──▶ shell process (one per shell)
                                           harness ◀── shell-ready | shell-output | shell-started | shell-done | shell-exited | shell-sleep | shell-wake ── shell process
                                           harness ◀── shell-run | shell-wait | shell-interrupt ── MICA
                                           harness ── shell-result | shell-refused, the shell gate's answer ──▶ MICA
```

- **A shell** is a long-running bash on a pseudo-terminal, its state (directory, environment, an activated venv) carried from command to command, the agent's and the human's alike
- **Shells are named:** `1`, started with the session and living as long as it; `2`, `3`, `4` (`shell::MAX_SANDBOXED`) opened as needed; `!`, the unsandboxed shell, marked red, opened on first use
- **The shell process** (fx-microtoolbox's) runs one shell; the harness runs one process per shell, relays its terminal to the watchers and routes commands to it
- **MICA** sends its commands to the harness rather than spawning them, when the harness offers `shells`; the human's `$` and `$$` lines reach the harness as the `shell` gate, which it answers itself


## The shell process

```
fx-microtoolbox --shell --microspace /Users/me/ms --cwd /Users/me/ms/docs --rows 24 --cols 80
fx-microtoolbox --shell --microspace /Users/me/ms --cwd /Users/me/ms --rows 24 --cols 80 --unsandboxed
```

- **Run in the microspace's root**, as the editor and viewer processes are; `--microspace ROOT` absolute
- **`--shell`** (`shell::PROCESS_FLAG`): the user's bash on a pseudo-terminal of the process's own, with `TERM=xterm-256color` and `COLORTERM=truecolor`, under the microspace's sandbox profile for its whole life, the network through the sandbox's proxy, as `run-shell` has it
- **`--unsandboxed`** (`UNSANDBOXED_FLAG`): shell `!`, with no profile and no proxy
- **`--cwd DIR`** (`CWD_FLAG`): where it starts, absolute: the conversation's working directory
- **`--rows R --cols C`** (`ROWS_FLAG`, `COLS_FLAG`): its first size
- **`--proxy-port P`** (`PROXY_PORT_FLAG`), for a sandboxed shell, or **`--open-proxy-port O`** (`OPEN_PROXY_PORT_FLAG`), for `!`: the session proxy's port, from MICA's `hello` (below); without it, no network
- **Frames:** one JSON object per line, UTF-8, `\n`-terminated, on the process's standard output (down, `shell::Event`) and standard input (up, `shell::Input`); its standard error is free text
- **Telling commands apart:** the process sets up bash's shell integration, OSC 133 marks (prompt, command start, output start, end with the exit status) and OSC 7 (the working directory), and splits the stream into commands with them
- **One command at a time:** a `shell-run` while one runs waits in the process's queue, in order
- **Ending:** the process hangs the shell up (SIGHUP) when its standard input closes, and kills its process group if it outlasts the stop

### Down, the process to the harness

```json
{"type":"shell-ready","cwd":"/Users/me/ms"}
{"type":"shell-output","data":"JCA="}
{"type":"shell-started","id":"h2"}
{"type":"shell-output","id":"h2","data":"Q29tcGlsaW5nIG1pY3JvcHJvdG9jb2wNCg=="}
{"type":"shell-sleep","id":"h2","seconds":300}
{"type":"shell-wake","id":"h2"}
{"type":"shell-done","id":"h2","status":130,"cwd":"/Users/me/ms/docs"}
{"type":"shell-exited","status":0}
```

| Frame           | Fields                | Meaning                                                                                                                                                                                                                         |
| --------------- | --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `shell-ready`   | `cwd`                 | the shell is at its first prompt: commands may come. `cwd` absolute                                                                                                                                                             |
| `shell-output`  | `id`?, `data`         | what the shell wrote to its terminal, every byte in order, prompts and echoes too. `id` is the running command's, on the bytes between its output-start and end marks; omitted for the rest                                     |
| `shell-started` | `id`                  | a command left the queue and runs now                                                                                                                                                                                           |
| `shell-done`    | `id`, `status`, `cwd` | a command ended: `$?` (130 after a ^C), and the directory it ended in, absolute                                                                                                                                                 |
| `shell-sleep`   | `id`, `seconds`?      | (since v8.15.0) the running command printed the sleep mark ([below](#the-sleep-mark)), between its output-start and end marks only (at the prompt it is dropped); `seconds` whole seconds, rounded up, absent when it gave none |
| `shell-wake`    | `id`                  | (since v8.15.0) the running command printed the wake mark; a `shell-done` also ends a sleep, with no `shell-wake` before it                                                                                                     |
| `shell-exited`  | `status`              | the shell itself ended (an `exit`, a crash); the process ends after it, the queued commands unrun                                                                                                                               |

### Up, the harness to the process

```json
{"type":"shell-run","id":"h2","command":"cargo build","origin":"agent","stdin":"none","cwd":"/Users/me/ms/docs","env":{"MICA_AGENT":"2026-11-07-212931+1100-engineer","MICA_AGENT_TMP":"/Users/me/ms/tmp/2026-11-07-212931+1100","MICA_CONVERSATION":"2026-11-07-212931+1100-engineer","MICA_CONVERSATION_TMP":"/Users/me/ms/tmp/2026-11-07-212931+1100"}}
{"type":"shell-run","id":"h3","command":"ls","origin":"human","stdin":"terminal","cwd":"/Users/me/ms/docs"}
{"type":"shell-interrupt"}
{"type":"shell-cancel","id":"h5"}
{"type":"shell-input","data":"cQ=="}
{"type":"shell-resize","rows":40,"cols":120}
```

| Frame             | Fields                                                       | Meaning                                                                                                                                                                                                |
| ----------------- | ------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `shell-run`       | `id`, `command`, `origin`, `stdin`, `cwd`, `filter`?, `env`? | run `command` after those queued. `id` the harness's, unique in the shell; `cwd` absolute, where it runs (below); `filter` a regex ("The filter"); `env` the agent's identity for this command (below) |
| `shell-interrupt` |                                                              | ^C to the running command's process group; nothing when idle; the queue stays                                                                                                                          |
| `shell-cancel`    | `id`                                                         | drop a queued command: answered `shell-done {id, status: 130}` (the shell's directory), with no `shell-started`. For the running command it's a `shell-interrupt`; for one ended or unknown, nothing   |
| `shell-input`     | `data`                                                       | the human's keys, written to the terminal while a command runs; dropped when idle                                                                                                                      |
| `shell-resize`    | `rows`, `cols`                                               | the terminal's size; the foreground program hears of it (SIGWINCH)                                                                                                                                     |

- **`origin`** (`shell::Origin`): `agent`, the agent's `run-shell`; `human`, a `$` line (the model is not told); `human-shared`, a `$$` line (the model is told)
- **`stdin`** (`shell::Stdin`): `none` for the agent's commands, run with `</dev/null` so nothing waits on a prompt nobody sees; `terminal` for the human's, for a prompt or a pager. Either way the human's keys reach the terminal while it runs, so a ^C or a pager's `q` works
- **`cwd`:** the conversation's working directory when the command was sent. When the shell is elsewhere (another shell moved the conversation), the process `cd`s there first, shown in the terminal as any command is
- **`env` (since 5.11.0):** the agent's identity for this one command, an object of variable names to string values (`shell::Input::Run`'s `env`, a `BTreeMap`): `MICA_AGENT`, `MICA_CONVERSATION`, `MICA_AGENT_TMP` and `MICA_CONVERSATION_TMP`, so that a tool run from the shell (`fx-macromail check`) knows whose command it is. The process sets them for that command, beside its `cd`, and **unsets** them when a `shell-run` has none, so a stale identity never lingers; the values are data, never text the shell evaluates, and the human never sees them in the terminal. The harness fills it for every `shell-run` of an agent's session (the human's `$` and `$$` lines too), per command so a switch of conversation follows, and none while the session has no conversation; never by prefixing `export` to the command. Omitted or empty: none, and none is written; an older process ignores it, as it ignores any field it doesn't know
- **The rule the harness follows:** a finished command moves the conversation's working directory only when it ended elsewhere than it started:** the harness compares the `shell-done`'s `cwd` with the `cwd` the command was sent with (the directory the call started in), not with the conversation's current one. So a command that never moved cannot undo another's `cd`; when two commands both `cd`, the last to end wins (docs/working-directory.md)
- **The command is shown** as typed at the prompt, then its output; the human never types at the prompt itself


## The harness and its front ends

A folder session is the harness protocol's `agent` session; its shells' frames ride in the same `event` and `input` payloads as MICA's lines, every one carrying `shell`. Their `type`s never clash with MICA's: MICA's `shell-*` lines are taken out of the stream.

### The summary's `shells`

```json
{"shells":[{"name":"1","sandboxed":true,"busy":true},{"name":"2","sandboxed":true,"busy":false},{"name":"!","sandboxed":false,"busy":false}]}
```

- The session's summary gains `shells` (`shell::ShellInfo`), in order (`1`, `2`, ..., then `!`), sent anew (`session-updated`) whenever a shell opens, closes, or goes busy or idle
- `status` (since v7.13.0): the shell's Level 3 state (`worker::WorkerStatus`, docs/workers.md, "A shell's worker id and status"); absent from an older harness
- `shell-run` gains `worker` (since v7.13.0): the command's worker id, under the `worker-approval` feature; deprecated since v7.15.0 and no longer sent (docs/workers.md, "Deprecated")
- `shell-result`'s `worker` and `record` (since v6.13.0): deprecated since v7.15.0 and no longer sent (docs/workers.md, "Deprecated")
- `busy`: a command runs (others may wait behind it)
- **Since v6.4.0, an optional `label`** (`ShellInfo::label`): the name the agent gave the shell, shown beside or instead of its number ("Labels", below). Absent while the shell is unnamed; `name` stays the id, `1`, `2`, ..., `!`. An older reader ignores it and shows the number
- **Since v6.1.0, three optional fields a shell may carry** (`command`, `queued`, `uncollected`; below), so a front end can list an agent's shells with what they run, and an agent's background commands. An older reader ignores them, and an older harness sends none; a client offers Stop (below) only on a shell whose summary has `command`

#### The summary's `command`

```json
{"shells":[{"name":"1","sandboxed":true,"busy":true,"command":{"id":"h4","text":"npm run dev","origin":"agent","state":"background","started":"2026-11-24T06:10:02+08:00"},"uncollected":1},{"name":"2","sandboxed":true,"busy":true,"command":{"id":"h7","text":"cargo build","origin":"agent","state":"running","started":"2026-11-24T06:12:40+08:00"},"queued":2}]}
```

- **`command`** (`shell::ShellCommandInfo`): the shell's running command (or its background one); when none runs, the oldest queued one, for the moment before it starts; with none of those, the oldest ended one still waiting for `shell-wait`; absent while the shell is idle
  - `id`: the command's id in the shell (the process's `shell-run` `id`): the one `shell-stop` names
  - `text`: the command's first line, cut to `COMMAND_TEXT_MAX` (120) characters
  - `origin`: `agent`, `human` or `human-shared`
  - `state`: one of the table below (`CommandState`; a state this build does not know reads as `Unknown`, which a front end shows as `running`)
  - `started`, `ended`: RFC 3339 in the Mac's local offset, to the second (`2026-11-24T06:10:02+08:00`); a queued command's `started` is when it was queued; `ended` only once it has
  - `status`: only once it has ended; 130 after a ^C
  - `wakes` (since v8.15.0): when a sleeping command wakes, RFC 3339 in the Mac's local offset, to the second; present only while the shell's `status` is `sleeping` and the command gave a length; an older reader ignores it
- **`queued`:** how many more commands wait behind `command`, which then runs or is in the background; absent when none, and never beside an ended command or a `queued` one
- **`uncollected`:** how many ended agent commands in the shell wait for `shell-wait`, besides the one `command` shows; absent when none. One command per shell cannot show all it holds: command A goes to the background and ends uncollected, then the agent runs B in the same shell; `command` is B, and `uncollected` counts A
- **Nothing ticks:** a client works out the age from `started`; the harness sends a new summary (`session-updated`, at most one a second) when a command starts or ends and when an agent's call is answered `running`
- **A file session's agent** carries the same fields in its `agent_summary`'s `shells`

| `state`      | When                                                                          | `ended` and `status` |
| ------------ | ----------------------------------------------------------------------------- | -------------------- |
| `queued`     | waiting its turn; it is `command` only while nothing else in the shell runs   | no                   |
| `running`    | runs, and an agent's call waits on it, or it is a human's line                | no                   |
| `background` | runs, and the agent's call was answered `running` and moved on                | no                   |
| `finished`   | ended with status 0, not yet collected by the agent                           | yes                  |
| `failed`     | ended with a status other than 0 and 130, not yet collected                   | yes                  |
| `stopped`    | ended with 130 (a ^C: the agent's, a key, or `shell-stop`), not yet collected | yes                  |

- **The shell is `busy`** while `command` is `queued`, `running` or `background`, and idle once it has ended
- **Once collected** (`shell-wait` got the end), the command leaves the summary and the shell is idle; a human's command is gone as soon as it ends
- **The background count** (an agent row's badge): per shell, `command` when its state is `background`, `finished`, `failed` or `stopped` (`CommandState::is_background`), plus `uncollected` (`ShellInfo::background_count`)
- **A job detached with `&` or `nohup`** is not seen: the command has ended, and nothing scans the shell's process tree

### Down, to the watchers

```json
{"type":"shell-size","shell":"1","rows":24,"cols":80,"control":true}
{"type":"shell-output","shell":"1","data":"JCA="}
{"type":"shell-command","shell":"1","id":"h2","command":"cargo build","origin":"agent","call":"toolu_01S"}
{"type":"shell-done","shell":"1","id":"h2","status":130,"duration_ms":41200,"cwd":"docs"}
```

| Frame           | Fields                                         | Meaning                                                                                                                                  |
| --------------- | ---------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `shell-output`  | `shell`, `data`                                | the shell's terminal bytes, to every watcher (the process's `shell-output`, its `id` dropped)                                            |
| `shell-size`    | `shell`, `rows`, `cols`, `control`             | the terminal's size, and whether this watcher controls it, as a terminal session's `size`                                                |
| `shell-command` | `shell`, `id`, `command`, `origin`, `call`?    | a command starts running: the transcript's row, which leads to it in the terminal. `call` is the agent's tool call (its `tool-banner`'s) |
| `shell-done`    | `shell`, `id`, `status`, `duration_ms`, `cwd`? | a command ended; `cwd` in `crate::workdir` form, omitted when outside the microspace                                                     |

- **Size control and catch-up** are a terminal session's, per shell: one watcher controls each shell's size; a watcher attaching gets, per shell, a `shell-size` and one `shell-output` redrawing it (the harness's vt100 emulator), then live output
- **A row leads to its command:** a front end notes where its emulator stood at `shell-command`, and scrolls there from the row

### Up, from a watcher

```json
{"type":"shell-input","shell":"1","data":"Aw=="}
{"type":"shell-resize","shell":"1","rows":40,"cols":120}
{"type":"shell-take-control","shell":"2","rows":30,"cols":100}
{"type":"shell-open"}
{"type":"shell-open","sandboxed":false}
{"type":"shell-close","shell":"2"}
{"type":"shell-stop","shell":"1","id":"h4"}
```

| Frame                | Fields                        | Meaning                                                                                                    |
| -------------------- | ----------------------------- | ---------------------------------------------------------------------------------------------------------- |
| `shell-input`        | `shell`, `data`               | keys or a paste, from any watcher: to the terminal while a command runs, dropped when idle                 |
| `shell-resize`       | `shell`, `rows`, `cols`       | sizes the terminal; the watcher in control only                                                            |
| `shell-take-control` | `shell`, `rows`?, `cols`?     | makes the sender the controller; with `rows` and `cols` (both or neither) sizes it too                     |
| `shell-open`         | `sandboxed`? (default `true`) | opens the next sandboxed shell (refused at `MAX_SANDBOXED`), or with `false` shell `!` (refused when open) |
| `shell-close`        | `shell`                       | hangs a shell up; never shell `1`                                                                          |
| `shell-stop`         | `shell`, `id`                 | (since v6.1.0) stops a command: a ^C to its process group; see below                                       |

- **`shell-stop`** (`WatcherInput::Stop`) is the way to stop a command from a watcher, and is not `shell-interrupt`, which is already MICA's line to the harness with another shape
  - **It names the command:** `id` is `ShellCommandInfo::id`. The harness sends the ^C only when `id` is the shell's running command; otherwise it does nothing, quietly, with no frame back: a queued command is not touched, nor an ended one, an idle shell, an unknown shell or an unknown `id`. So a Stop that arrives as the command ends cannot land on the next queued one; the next summary already shows the command gone
  - **It is the agent's own interrupt:** a ^C to the running command's process group, so unlike the human's ^C key (`shell-input`) it reaches a program that has put the terminal in raw mode
  - **What the agent sees:** a call waiting on the command gets its answer as it does today (`done`, status 130); a command in the background is found ended with 130 at the agent's next `shell-wait`. MICA is not told at the moment of stopping
  - **Who may send it:** any attached watcher, as with `shell-input` and `shell-close`; it reaches the shells only through a session the client is attached to
  - **An older harness refuses it** as an unknown input, so a client sends it only to a shell whose summary carries `command`
  - **Closing a shell** (`shell-close`) stays the hard stop: it hangs the shell up and kills its process group

- **The human's commands** don't come this way: they are `$` and `$$` lines to MICA (below), so every command is a line in the conversation's record
- **The chosen shell:** a front end that lets the human pick a shell for `$` lines names it in the `line` (below)


## MICA and the harness

Lines of MICA's JSONL protocol, additive under protocol version 2, between MICA and a harness whose `harness` line names `shells` (`ui_events::HARNESS_FEATURE_SHELLS`):

```json
{"type":"harness","features":["viewer","conversation-deleted","editor","shells","shell-labels"],"version":"0.24.0"}
```

`shell-labels` (since v6.4.0, `HARNESS_FEATURE_SHELL_LABELS`) is offered only with `shells`, by a harness that keeps shell labels ("Labels", below).

`resume-shells` (since v8.4.0, `HARNESS_FEATURE_RESUME_SHELLS`) is offered only with `shells`, by a harness that brings running shells back when the macrospace reopens ("Resuming shells", below).

Without it (MICA in a plain terminal), `$` lines go to the front end's `shell` gate.


### The old lines, gone

- **Gone:** a MICA that holds its own shells (the `agent-shells` feature; MICA 3.75.0 and later) sends no `shell-run`, `shell-wait` or `shell-interrupt`, and no longer names `shell-sandboxed` in its `hello`
- **A harness may ignore** those lines
- **The harness no longer sends `shells-resumed`:** the toolbox's `shells_resumed` control line replaces it ([agent-shells.md](agent-shells.md), "The control lines")
- **The cut-over** is stated once, in [agent-shells.md](agent-shells.md), "The feature"
- **Still current:** the proxy's ports, "Labels", "Each agent's own shells" and the human's `$` lines
- **History, kept while the types are in the crate** (wire policy): "The agent's commands", "Interrupting a call", the `shells-resumed` part of "Resuming shells", and "The answers"
- **The shell process's own frames** (the harness to its shell process) are unchanged


### The proxy's ports, on MICA's `hello`

```json
{"type":"hello","protocol":2,"version":"1.95.0","features":["editor-context"],"proxy":{"port":50123,"open_port":50124}}
```

- **`proxy`** (`ui_events::ProxyPorts`, `From<proxy_wire::Ready>`): the session proxy's ports, as its `ready` names them: `port`, the enforcing one, for the sandboxed shells; `open_port`, for shell `!`. Each omitted when the proxy has none; `proxy` absent, no proxy
- **The harness passes them on** to each shell process, `--proxy-port P` (sandboxed) or `--open-proxy-port O` (`!`): without one, a shell has no network

### The agent's commands

```json
{"type":"shell-run","call":"toolu_01S","command":"cargo build","cwd":".","timeout":60}
{"type":"shell-run","call":"toolu_01V","command":"sudo -n true","shell":"!","cwd":"docs","timeout":30}
{"type":"shell-run","call":"toolu_01Y","command":"ls","cwd":".","timeout":30,"sandboxed":true}
{"type":"shell-run","call":"toolu_023","command":"cargo build","label":"cargo-build","cwd":".","timeout":60}
{"type":"shell-run","call":"toolu_024","command":"cargo test","shell":"cargo-build","label":"cargo-test","cwd":".","timeout":600}
{"type":"shell-run","call":"toolu_026","command":"while true; do sleep 300; done","label":"now-wave","cwd":".","timeout":3600,"resume":true}
{"type":"shell-wait","call":"toolu_01T","shell":"1","timeout":120}
{"type":"shell-wait","call":"toolu_025","shell":"cargo-test","timeout":120}
{"type":"shell-interrupt","call":"toolu_01X","shell":"1"}
{"type":"shell-interrupt","call":"toolu_021-interrupt","of_call":"toolu_021","timeout":0}
```

| Line              | Fields                                                                                      | Tool (miha's)                                                                                                                             |
| ----------------- | ------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `shell-run`       | `call`, `command`, `shell`?, `label`?, `cwd`, `timeout`, `filter`?, `sandboxed`?, `resume`? | `run-shell` (its `shell`, `name` and `filter` arguments); `run-shell-unsandboxed` with `shell` `!`, sent only after the human approved it |
| `shell-wait`      | `call`, `shell`, `timeout`                                                                  | `shell-wait`: the rest of a command a timeout left running                                                                                |
| `shell-interrupt` | `call`, `shell` or `of_call`, `timeout`?                                                    | `shell-interrupt`: ^C, then waits as `shell-wait` (`timeout` omitted: `shell::INTERRUPT_WAIT_SECS`); MICA's own ⌃C, by `of_call`          |

- **`call`:** the tool call's id, as its `tool-banner` names it; the answer repeats it, and the watchers' `shell-command` carries it, so the call's row leads to the command
- **`shell` omitted:** the first idle sandboxed shell; a new one when every open one is busy; refused `busy` when `MAX_SANDBOXED` are busy. A named busy shell queues the command
- **`shell` is an id or a label** (since v6.4.0), in `shell-run`, `shell-wait` and `shell-interrupt`: an id (`shell::is_shell_id`: `1` to `MAX_SANDBOXED`, or `!`) is read as one, anything else as a label; one that names no open shell is refused `no-shell`
- **`label`** (since v6.4.0, `shell-run` only): names the shell the command lands in ("Labels", below)
- **Several calls may be in flight at once** (the rule the harness follows; not every build does yet): one per busy sandboxed shell, at most `MAX_SANDBOXED`. A call that names a shell which a call in flight also named waits for it, and runs when that one ends. `run-shell-unsandboxed` never runs beside another call: it stays a barrier, one y/N prompt at a time
- **`sandboxed`** (since v6.19.0, `shell-run` only, an optional bool): `true` when the call was the sandboxed `run-shell`, `false` when it was `run-shell-unsandboxed`, which is sent only after the human approved it. It lets the harness refuse a `shell-run` that would land in the host shell `!` when `sandboxed` is `true`: the sandboxed tool never reaches it
  - **The rule is on the shell the call lands in,** after the harness resolves `shell` (an id or a label; `shell` omitted lands in a sandboxed shell): it refuses when that shell is `!` and `sandboxed` is `Some(true)`, whatever string `shell` was. The reason is `sandboxed-host` (`shell::Refusal::SandboxedHost`, since v6.19.0), with nothing run and no label changed
  - **`shell-wait` and `shell-interrupt` on `!`** from the sandboxed tools are allowed: they run nothing new, only collect or stop what is already there, and carry no `sandboxed`
  - **Absent means unknown** (a MICA older than v6.19.0): the harness does what it did before, with no new refusal. A MICA that names the `shell-sandboxed` hello feature (below) always sends it, so for that MICA absent reads as `true` (the harness fails closed)
  - **A reader that doesn't know it ignores it,** and one that doesn't know `sandboxed-host` reads it as `other`: the wire change is additive. The refusal is the harness's own rule; the wire carries the flag, the reason and the feature name
  - **The `shell-sandboxed` hello feature** (since v6.19.0, `ui_events::HELLO_FEATURE_SHELL_SANDBOXED`): in the `features` of MICA's `hello`, beside `editor-context` and the rest; a MICA that names it always sends `sandboxed` on `shell-run`. Without it, the harness treats a missing `sandboxed` as it always did. `sandboxed` is a bool, not the tool's name; a separate optional `tool` for the audit trail may come later
- **`resume`** (since v8.4.0, `shell-run` only, an optional bool): `true` asks the harness to bring the shell back when the macrospace reopens ("Resuming shells", below). Sent only when true, and only to a harness that offers `resume-shells`. Absent: false
- **`cwd`:** the conversation's working directory (`crate::workdir` form), where it runs
- **`timeout`:** seconds. **A timeout doesn't kill:** the answer comes with what's been printed so far, `state` `running` (or `queued`), and the command runs on, its shell busy, until `shell-wait` collects the rest or `shell-interrupt` stops it
- **The harness takes these lines out of the stream:** no watcher sees them; they see the `shell-command` and the terminal instead, and MICA's own `tool-banner` and `tool-result` as ever
- **No `tool-output`** comes for these calls: the terminal is the live view

#### Interrupting a call: `of_call`

`shell-interrupt` is addressed by `shell` or by `of_call` (since v1.95.0), one of the two, the other omitted:

- **`of_call`:** the `call` of an open `shell-run` or `shell-wait`, one not answered yet: the harness knows its shell and its command even when MICA doesn't (the harness picked the shell, and no `shell-result` has said which)
- **The command running:** ^C (`shell-interrupt` to its process). **Still queued:** dropped (`shell-cancel`), so it never runs
- **Both calls are answered:** the open one first, with its `shell-result` when the command ends (or at the interrupt's `timeout`, `state` `running`), then the interrupt's own, with any output since (empty, usually). `timeout` `0` answers both at once with what there is
- **Refused `no-call`** when `of_call` names no open call (answered already, or never sent), or when the line gives both `shell` and `of_call`, or neither
- **MICA's ⌃C** while `run-shell`, its twin or `shell-wait` waits sends it with the waiting call's `of_call`: nothing else to address it by

### Resuming shells

The design is in the arch repo's `2026-12-02-resume-running-shells-design.md`. This section is the wire.

- **The idea:** a long-running shell (a watch, a server) is lost when FXMacroscope quits. With `resume`, the harness starts it again after the relaunch, and tells the agent
- **`run-shell` gains `resume`** (miha's tool, an optional bool). MICA sends it on `shell-run` as `resume: true`
- **MICA refuses `resume`** under a harness whose `harness` line does not name `resume-shells`: that harness would drop it silently, and the agent would think the shell comes back
- **What the harness remembers:** the shell's label, `cwd` and command, in the book (`resume::RememberedShell`, [resume-queue.md](resume-queue.md), "The remembered agents")
- **A resumed shell needs a label,** so the agent can name it with `shell-wait` and `shell-interrupt`

```json
{"type":"shells-resumed","shells":[{"label":"now-wave","command":"while true; do sleep 300; done"}]}
```

- **`shells-resumed`** (since v8.4.0, `ui_events::Request::ShellsResumed`): the harness to MICA, once the shells are started again. `shells` is each `{label, command}` (`ui_events::ResumedShell`)
- **MICA adds a note** to the agent's next turn: `[shells resumed: now-wave (while true; do sleep 300; done)]` ([turn-context.md](turn-context.md), "The shells-resumed note")
- **The `shells-resumed` hello feature** (since v8.4.0, `ui_events::HELLO_FEATURE_SHELLS_RESUMED`): the harness sends the line only to a MICA that names it. An older MICA never sees the line
- **A reader that doesn't know** `resume` ignores it, and a MICA that doesn't know `shells-resumed` is not sent it: the change is additive
- **The audit log** records each agent's resumed shells, and the ones it could not bring back ([audit-log.md](audit-log.md), "The `harness` entries")


### The answers

```json
{"type":"shell-result","call":"toolu_01S","shell":"1","id":"h7","state":"running","output":"   Compiling microprotocol v1.95.0\n"}
{"type":"shell-result","call":"toolu_01T","shell":"1","id":"h7","state":"done","output":"    Finished `dev` profile in 41.2s\n","status":0,"cwd":"."}
{"type":"shell-refused","call":"toolu_01Z","reason":"busy","detail":"shells 1 to 4 are busy: shell-wait on one, or name one to queue behind it"}
```

**`shell-result`** (`Request::ShellResult`):

| Field                 | Meaning                                                                                                                                         |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| `call`, `shell`, `id` | the call answered, the shell it ran in (its id, whatever the call named it by), the command's id there (as `shell-command` names it)            |
| `label`               | (since v6.4.0) the shell's label, when it has one, so a result can say `name (2)`; omitted when the shell is unnamed                            |
| `state`               | `done`; `running`, the timeout came first; `queued`, it came while the command waited behind another (`shell::RunState`)                        |
| `output`              | the command's output since the last result for it, as text (`shell::plain_text`): its tail within `shell::RESULT_CAP_BYTES` (`shell::capped`)   |
| `dropped`             | bytes dropped before `output` by the cap; omitted when none                                                                                     |
| `status`              | `done` only: its exit status                                                                                                                    |
| `cwd`, `cwd_outside`  | `done` only: where it ended, as the `shell` gate's answer has them; MICA moves the conversation's working directory, as `run-shell`'s `cd` does |

- **`plain_text`:** UTF-8 read lossily, the colour, cursor and OSC codes dropped, `\r\n` as `\n`, a line redrawn after a lone `\r` keeping its last drawing (a progress bar), a backspace taking the character before it
- **MICA's result for the model** is shaped from it as `run-shell`'s is today (docs/tool-output.md); a `running` one says the command runs on in shell `N`, and how to collect it

**`shell-refused`** (`Request::ShellRefused`): nothing ran. `reason` (`shell::Refusal`): `no-shell` (none named so is open), `busy` (as above), `idle` (`shell-wait` with nothing running or uncollected), `failed` (the shell couldn't start, or ended), `no-call` (`shell-interrupt`'s `of_call` names no open call, or it gave both `shell` and `of_call`, or neither), since v6.4.0 `label-taken` and `bad-label` ("Labels", below), and since v6.19.0 `sandboxed-host` (`shell-run` with `sandboxed` `true` landed in shell `!`; see `sandboxed` under "The agent's commands"); `detail` a line for the model, omitted when empty. A reader of 6.3.0 or before reads a reason it does not know as `other`, and one before 6.19.0 reads `sandboxed-host` as `other`.

### Labels

Since v6.4.0 an agent may name the shells it starts, as it names the agents it starts, so a front end can show what each is for (a build, a server) instead of `1`, `2`. The number stays the shell's id: the slots, their order and `MAX_SANDBOXED` hang on it, and every watcher frame's `shell` is still the id. A label is a name on top of it.

- **A label** (`shell::is_valid_label`): a slug as an agent's name is: lower-case ASCII letters, digits and hyphens, 1 to `shell::LABEL_MAX` (24) characters, starting and ending with a letter or digit, no doubled hyphen, never a bare number (so it cannot be taken for an id) and never `!`. A shell has one at most, and `!` is never labelled
- **Setting and renaming:** `shell-run`'s `label` names the shell the command lands in: the one `shell` names, the first idle one, or a new one. A shell that has a label is renamed; the old one is free at once. A `shell-run` with no `label` leaves the shell's label alone. A label can be changed, not removed
- **When it takes effect:** when the harness accepts the call, not when the command starts: a command that queues behind another on a busy shell has already named it, so two queued calls with different labels leave the later one's, and the next summary shows it. A refusal comes at the same moment, so a refused call changes nothing
- **Refused, with nothing run and no label changed:** `bad-label` when `label` is not a label, or when the command lands in shell `!` (it is never labelled; so a `run-shell-unsandboxed` call, which always lands there, is sent with no `label`, and a name given to it is the harness's to refuse the same way); `label-taken` when another open shell has it. The landing shell already having the label is no clash
- **Unique** among the session's open shells; a closed shell's label goes with it, and a new shell starts unnamed
- **Reaching a shell by label:** `shell` in `shell-run`, `shell-wait` and `shell-interrupt` takes a label as well as an id. Ids and labels cannot be confused (a label is never a number or `!`). The harness resolves it; the answer's `shell` is the id and its `label` the label
- **What a front end shows:** the summary's `label` where there is one (the sidebar's shell rows, the `shell:` row of a tool result as `name (2)`), the number otherwise. Watcher frames and inputs (`shell-input`, `shell-close`, `shell-stop`, ...) name a shell by its id only
- **The `shell-labels` feature** (since v6.4.0, `ui_events::HARNESS_FEATURE_SHELL_LABELS`): the `harness` line of a harness that keeps labels names it, beside `shells`. A MICA sends `label` and a label in `shell` only to a harness that offers it, and leaves `run-shell`'s `name` out of the tool (or refuses it locally) otherwise. The reason is an older harness: it drops a `label` silently, so the model would think the shell named, and refuses a label in `shell` as `no-shell`
- **Compatibility:** `label` is additive (a minor). An older front end ignores it and shows the number; an older MICA ignores a `label` it is sent and answers as before; an older harness is why the feature is needed, as above


### Each agent's own shells

A rule of the harness and the front ends: no wire type changes, so a MICA and a front end need no new feature. The design is arch's `docs/2026-12-01-shell-names-design.md`.

- **Each agent has its own shells,** so two agents can each have a `sandboxed`
- **The name comes from the shell's id,** worked out by each program, so nothing on the wire changes
- **Replaces the earlier rule** (6.8.0), where the harness labelled shells with the agent's name (`<name>`, `<name>-2`)

- **The names:** the first of a kind is plain, a later one has its number
  - shell `1` is `sandboxed`, shell `N` (2 to 4) is `sandboxed-N`, and shell `!` is `unsandboxed`
  - **The old names** `sandboxed-1` and `unsandboxed-1` still resolve to shells `1` and `!`, but are never shown
- **The harness sends no label** unless the agent gave one, so a shell is unlabelled on the wire by default
- **A label wins:** a shell the agent named (`shell-run`'s `label`, e.g. `cargo-build`) shows its label
  - A `shell` argument reaches it by the label, or still by its `sandboxed` or `sandboxed-N`
- **The derived name wins:** it is read before any learned label, so `unsandboxed` always means `!`
- **Reserved:** a label of `sandboxed`, `unsandboxed`, or the form `sandboxed-<digits>` or `unsandboxed-<digits>` is refused `bad-label`, so the two kinds of name never clash
  - As a `shell`, only `sandboxed`, `sandboxed-1` to `sandboxed-4`, `unsandboxed` and `unsandboxed-1` name a shell
  - Any other reserved form (`sandboxed-0`, `sandboxed-5`, `sandboxed-02`, `unsandboxed-2`) is `no-shell`
- **The bare ids still work:** `1` to `4` and `!` are still accepted as a `shell`, and stay the ids on the wire
- **The unsandboxed shell `!`** stays unlabelled on the wire, as above (a `label` sent for it is `bad-label`). The id `!` stays on the wire, in `shell-wait` and the rest. One per agent
  - **Its look (a front end's, not the wire's):** the row reads `unsandboxed`, with a red shield (`exclamationmark.shield.fill`) in place of the terminal icon
  - **Standing apart from its agent's row** (a tab, a slot's header): the title is `<name> · unsandboxed`
- **The number is the shell's id,** so a name never changes while its shell is open
  - After `cargo-build` (shell 2), the next shell is `sandboxed-3`
  - Ids are reused, so a name can come back after its shell closes
- **Default routing:** a `run-shell` with no `shell` goes to shell `1` when it is idle, else the first idle sandboxed shell, else a new one. `MAX_SANDBOXED` stays at its value, and shell `1` is one of those shells
- **A rename of the agent** changes no shell name
- **File agents** (editor and viewer agents) follow the same rule
- **A restart** stops every shell and every process a command started; a rename keeps them ([agent-shells.md](agent-shells.md), "Restart and rename")
- **Unique within a session only:** labels are checked among a session's open shells (as above). A `shell-run` that asks for a taken label is still refused `label-taken`, as in 6.4.0
- **Compatibility:** nothing is added to the wire
  - An older harness still sends agent-named labels, which a front end shows, as a label wins
  - An older front end shows an unlabelled shell as its number, and `!` as "unsandboxed"
  - A new miha with an older harness sends the id on the wire, so it works with either


### The human's `$` and `$$` lines

```json
{"type":"line","text":"$$ls","shell":"2"}
```

- **The `line` gains `shell`** (`GateReply::Line`): the shell the human has chosen in the terminal; absent means `1`
- **MICA sends the `shell` gate as ever** (`GateRequest::Shell`: `command`, `shared`, `cwd`); a harness offering `shells` answers it itself, running the command in the line's shell with `origin` `human` (`shared` false) or `human-shared` and `stdin` `terminal`, and answering with the gate's `shell` reply when it ends (`output` the `plain_text`, empty for `$`; `code`; `cwd` or `cwd_outside`)
- **No timeout:** the human's command runs until it ends or the human stops it (^C in the terminal); the gate waits
- **Shell `!`:** the human's own `$` lines run there, when it's the chosen shell, with no approval: the human typed them


## The kind mark

A front end draws a margin down the left of each shell pane, marking what each row is (design: fx-agents-arch `docs/shell-margin-design.md`). The kinds travel inside the `shell-output` bytes as a private OSC mark, so the wire's JSON schema is unchanged and each mark sits exactly where its bytes start.

- **Syntax:** `ESC ] 7717 ; kind=K BEL`, K one of `prompt`, `command`, `stdout`, `stderr`
- **`command` adds an origin:** `ESC ] 7717 ; kind=command ; origin=O BEL`, O as in `shell-command`: `agent`, `human`, `human-shared`
- **Terminator:** a writer uses `BEL`; a parser accepts `ST` (`ESC \`) as well
- **Parsers ignore** unknown keys, and unknown kinds (the mark is dropped); an unknown or missing `origin` is none
- **Where the shell process writes each:**
  - `prompt`: at OSC 133;A
  - `command`: before the command it shows after the prompt (the shell's echo is off, so the process writes the command itself)
  - `stdout`: at OSC 133;C, and again whenever the stream changes back to standard output
  - `stderr`: whenever the stream changes to standard error; the process runs each command with `2>` the slave of a second PTY (so `isatty(2)` stays true), reads both masters, and marks each chunk with its stream
  - the order between stdout and stderr chunks is the order the process reads them: close, not exact
- **The agent's command** is shown in bright white and bold (`ESC[1;97m`, then a reset: `shell::AGENT_COMMAND_SGR`), so every view and every catch-up redraw shows it
- **The harness's catch-up redraw** writes each row's mark before the row: its emulator drops OSC codes it doesn't know, so it keeps a kind for each row of its screen and scrollback
- **A client that ignores the mark** sees the bytes as before: a terminal ignores OSC codes it doesn't know. `plain_text` drops the mark too, so the model never sees it
- **A row's kind** is the strongest kind written to it: `command` over `stderr` over `stdout` over `prompt`
- **In the crate:** `shell::Kind` (`Prompt`, `Command { origin }`, `Stdout`, `Stderr`), `mark_bytes(kind)` to write a mark, `parse_mark(params)` for the OSC parameters after `7717` (as a vt100 or SwiftTerm handler sees them, each `key=value` a parameter) and `parse_mark_text(rest)` for them as one `;`-separated string; `Origin::as_str`, `MARK_OSC`


## The sleep mark

- **What it is:** a command that waits on purpose says so, so a front end shows the shell as resting, not stuck (design: fx-agents-arch `docs/2026-12-05-shell-sleeping-design.md`)
- **How it travels:** in the `shell-output` bytes, like the kind mark

- **Sleep:** `ESC ] 7717 ; sleep=SECONDS BEL`, or `ESC ] 7717 ; sleep BEL` with no length
- **Wake:** `ESC ] 7717 ; wake BEL`
- **Give a length** when the command knows one: the front end shows when it wakes (`wakes`); without one it shows only that the shell sleeps
- **A bad length** (not a number, zero, negative) reads as no length; a number is rounded up to whole seconds and cut to `SLEEP_MAX_SECS` (366 days)
- **The mark has no `kind`,** so `parse_mark` gives None for it: a reader that doesn't know it drops it, and `plain_text` drops it, so the model never sees it
- **The process** turns a sleep mark into `shell-sleep` and a wake mark into `shell-wake`, each with the running command's `id`; a mark with no command running is dropped
- **The shell stays `busy`;** the harness sets its `status` to `sleeping` (Level 2 Resting, [workers.md](workers.md)) until it wakes
- **A sleep ends at the first of** (the toolbox's rules, in the design's "The toolbox's rules"):
  - a `shell-wake`
  - output other than marks
  - the next line of a several-line `run-shell`
  - the wake time plus one second
  - a ^C the toolbox sends
  - the command's end
- **So `sleeping` can end** with no `shell-wake`
- **An older reader** sees the status `sleeping` as `unknown`, and ignores the new frames and `wakes`
- **In the crate:** `shell::Sleep` (`Sleeping { seconds }`, `Wake`), `sleep_mark_bytes(Option<f64>)`, `WAKE_MARK`, `parse_sleep(params)` and `parse_sleep_text(rest)`, `SLEEP_MAX_SECS`


## The filter

A `run-shell` with `filter` gives the model only the output lines that match, while the terminal shows every line live (design: fx-agents-arch `docs/shell-filter-design.md`). Everything is additive: a decoder that doesn't know it ignores the new fields and marks.

- **The wire:** MICA's `shell-run` and the process's `shell-run` carry `filter`, an optional regex in Rust `regex` syntax; omitted, nothing is filtered. The harness passes it down as given
- **The shell process judges each line,** once, as it ends: the line's text with colour and other escape codes stripped, as `plain_text` has it. A `\r` rewrite is judged by its last text, when the line ends
- **The command mark gains `filter=1`:** `ESC ] 7717 ; kind=command ; origin=O ; filter=1 BEL`, for a filtered command only, so a front end knows to dim that command's rows that carry no `sent` mark. `parse_mark` still reads the kind and origin from it
- **The sent mark:** `ESC ] 7717 ; sent BEL`, written by the process just before the `\n` of each output line that matched, so the cursor is still on the row it tags. It is a lone `sent` parameter with no `kind`, so `parse_mark` gives None and an old decoder drops it; a terminal ignores it and `plain_text` drops it
- **Rows:** a front end keeps the sent flag beside a row's kind, so a catch-up redraw dims the same rows; one that ignores the marks shows every row at normal brightness
- **The result for the model** is built by the harness from the marked lines: the exit status (as ever), the matching lines (capped as `RESULT_CAP_BYTES`), `N lines not sent (filter: RE)` (omitted when none), and, for a failure (non-zero exit or a timeout), the last `FAILURE_TAIL_LINES` (20) lines, matching or not, under `last N lines:`. The text goes in `shell-result`'s `output`; `shell::filtered_output` builds it. Without `filter` the result is as before
- **miha's own `run_shell`** (no harness) applies the same filter to the output it collects, with the same result format
- **Head and tail (since 1.106.0):** `shell-run` (both links) takes optional positive integers `head` and `tail`: the model gets the first N and/or last N of the lines it would otherwise get (all, or those matching `filter`), a line in both parts once, with `… N lines not sent …` (`shell::skipped_note`) where lines were left out: after the head part, before the tail part. Either one makes the command filtered (`filter=1` on its command mark, every line matching when there is no `filter`); no new mark. The process marks `sent` as the design says (with `head` alone only the first N matches, with `tail` every match); the harness and miha pick and write the text with `shell::limited_output(lines, head, tail)`. A failure still adds the last 20 lines
- **In the crate:** `command_mark_bytes(origin, filtered)` writes the command mark, `parse_filtered(params)` and `parse_filtered_text(rest)` read `filter=1`, `SENT_MARK` is the sent mark's bytes, `parse_sent(params)` and `parse_sent_text(rest)` recognise it, `filtered_output(sent, not_sent, filter, tail)` and `FAILURE_TAIL_LINES` shape the result


## Differences from the design

The design's "The wire (mitp)" (fx-agents-arch `docs/folder-terminal-design.md`) differs from this spec here:

- **More frames on the process link:** `shell-ready` (commands wait for the first prompt), `shell-started` (the queue's order, and a row's start time), `shell-exited` (the shell can end on its own); `shell-output`'s `id` is optional (prompts and echoes belong to no command); `shell-run` carries `cwd`, since several shells share one working directory
- **`origin`'s values** are `agent`, `human` and `human-shared` (the `shell` gate's `shared`)
- **`$` and `$$` lines keep their route:** MICA's `shell` gate, answered by the harness rather than the front end, so MICA changes nothing for them; the chosen shell rides on the `line`
- **The watchers' frames** are `shell-output`, `shell-size`, `shell-command` and `shell-done`, each with `shell`; plus `shell-take-control`, as a terminal session's size control
- **The unsandboxed twin's approval stays MICA's:** it asks, as for `run-shell-unsandboxed` today, then sends `shell-run` with `shell` `!`; the harness runs what it's sent
- **`shell-interrupt` by call too** (`of_call`), not MICA's `cancel` read as an interrupt: it names one command, the one MICA's waiting call ran, where a cancel names none; a cancel ends a turn, and a command a timeout left running is meant to outlive turns; and the harness answers it as any other call, refusal included
- **A named shell that isn't open is refused** (`no-shell`); the agent's commands open new ones only when `shell` is omitted
- **The output is text to MICA, bytes to the watchers:** the harness turns it into text (`plain_text`) and caps it, so MICA's result is as today's


## Versions

| What                                                                                                                            | Since                    |
| ------------------------------------------------------------------------------------------------------------------------------- | ------------------------ |
| the shell process's frames and flags, the watchers' frames, the summary's `shells` (`shell`)                                    | fx-microprotocol 1.95.0  |
| `shell-interrupt`'s `of_call`, `no-call`, the process's `shell-cancel`                                                          | fx-microprotocol 1.95.0  |
| `hello`'s `proxy`                                                                                                               | fx-microprotocol 1.95.0  |
| `shells`, `shell-run`, `shell-wait`, `shell-interrupt`, `shell-result`, `shell-refused`, the `line`'s `shell`                   | fx-microprotocol 1.95.0  |
| the kind mark (`ESC ] 7717`; `Kind`, `mark_bytes`, `parse_mark`)                                                                | fx-microprotocol 1.96.0  |
| the filter: `shell-run`'s `filter`, the command mark's `filter=1`, the `sent` mark, `filtered_output`                           | fx-microprotocol 1.105.0 |
| `head` and `tail` on `shell-run`, `skipped_note`, `limited_output`                                                              | fx-microprotocol 1.106.0 |
| `env` on the process's `shell-run`: the agent's `MICA_*` variables for one command                                              | fx-microprotocol 5.11.0  |
| the summary's `command`, `queued` and `uncollected` (`ShellCommandInfo`, `CommandState`), `shell-stop`                          | fx-microprotocol 6.1.0   |
| shell labels: `ShellInfo::label`, `shell-run`'s and `shell-result`'s `label`, a label in `shell`, `label-taken` and `bad-label` | fx-microprotocol 6.4.0   |
| each agent's own named shells (a harness rule, no wire change)                                                                  | fx-microprotocol 6.8.0   |
| shells named for their sandbox and id: `sandboxed-N`, `unsandboxed-1`, the reserved label form (no wire change)                 | 7.13.1                   |
| `shell-run`'s `sandboxed`, the `sandboxed-host` refusal, the `shell-sandboxed` hello feature                                    | fx-microprotocol 6.19.0  |
| the sleep and wake marks, `shell-sleep`, `shell-wake`, `ShellCommandInfo::wakes`, `WorkerStatus::Sleeping`                      | fx-microprotocol 8.15.0  |

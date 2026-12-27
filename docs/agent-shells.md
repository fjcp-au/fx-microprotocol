# Agent shells: the toolbox holds an agent's shells

- **Covers:** the wire of the toolbox holding the shells: the link, the control lines, the two package files
- **Leaves to others:** why and who builds what, in fx-agents-arch's `docs/2026-12-03-agent-owns-its-shells-design.md`; the shells' own frames, in [shells.md](shells.md)
- **Types:** `crates/microprotocol/src/shell_link.rs`
- **Fixture:** `docs/fixtures/shell-link.jsonl`, played by `tests/shell_link_fixtures.rs`
- **Since:** v8.11.0


## The idea

- **The toolbox starts and holds** the agent's shells, so MICA → toolbox → shell → command
- **When MICA ends,** the toolbox stops every shell and everything below it
- **The macro harness relays:** shell output goes to the apps, and the human's keys and requests come back, over a link
- **The apps see no change:** `shells.md`'s watcher frames stay as they are


## The feature

- **MICA's `hello`** names `agent-shells` (`HELLO_FEATURE_AGENT_SHELLS`): it can hold its shells
- **The harness's `harness` line** answers `agent-shells` (`HARNESS_FEATURE_AGENT_SHELLS`)
  - offered only with `shells`, and only to a MICA that named it
- **Without it,** the old path served: the harness spawned the shells, and MICA's `shell-run`, `shell-wait` and `shell-interrupt` lines served
  - **That path has ended:** MICA 3.75.0 and later hold their shells and send none of those lines; a harness may ignore them ([shells.md](shells.md), "The old lines, gone")


## The shell link

- **What it is:** a socket pair the macro harness makes when it spawns MICA, never a path on disk
- **How it reaches the toolbox:** MICA gets its end as an inherited file descriptor, named in `MICA_SHELLS_FD` (`SHELLS_FD_ENV`)
  - it is close-on-exec for every other child
  - MICA hands a copy to each toolbox it spawns, so a toolbox restart keeps the link
  - the toolbox never passes it to a shell or a command, and drops the variable from their environment
- **Frames:** one JSON object per line; every `data` is base64, as in `shells.md`
- **A crash:** MICA keeps its end of the link, so a crashed toolbox sends no `shell-closed`
  - the new toolbox sends `shells-reset` first at every start
  - the macro harness closes every shell it holds for the link, then takes the new ones
  - a line a crash cut off is dropped at the next newline, so the reader resyncs
- **Up, toolbox to macro harness** (`LinkUp`), each but two naming its `shell`:
  - `shells-reset`: no fields; the first frame at every start
  - `shell-opened`: `cwd`, `sandboxed`, `label`?, `req`?
  - `shell-output`: `data`
  - `shell-command`: `id`, `command`, `origin`, `call`?
  - `shell-done`: `id`, `status`, `duration_ms`, `cwd`?
  - `shell-info`: `info`, a `ShellInfo`
  - `shell-closed`: `status`?
  - `shell-open-refused`: `sandboxed`, `reason` (`busy` at the limit, `failed`), `detail`?, `req`?, naming no shell
- **Down, macro harness to toolbox** (`LinkDown`):
  - `shell-open`: `req`?, `sandboxed` (true when left out), `rows`?, `cols`?
    - `req` is the sender's own token, echoed on the `shell-opened` or `shell-open-refused` that answers it
    - it tells several watchers whose open an answer is
    - a `shell-opened` with no `req` is a shell the agent's own tool opened
  - `shell-close`: `shell`; never shell `1`
  - `shell-take-control`: `shell`, `rows`?, `cols`?
  - `shell-stop`: `shell`, `id`; a ^C only when `id` is the running command
  - `shell-input`: `shell`, `data`
  - `shell-resize`: `shell`, `rows`, `cols`
  - `shell-line`: `shell`, `id`, `command`, `origin`, `stdin`, `cwd`; a `$` or `$$` line the human typed
    - for a shell that isn't open, it is dropped, as a `shell-stop` is
    - `cwd` is the shell's directory as macs last saw it, for the row; the line runs in the shell's own directory
- **Who enforces what**
  - the macro harness keeps its local-only gate for `!`, before anything goes down the link
  - the toolbox enforces the shell limit (`shell::MAX_SANDBOXED`), for the agent's opens and the human's alike
- **The macro harness runs only the human's own lines;** every other command comes from the agent's tools
- **`run-shell`'s `args.whole: true`** is the output-show form: the full output comes back
  - the toolbox normally caps a result (`shell::capped`, the last `shell::RESULT_CAP_BYTES`)
  - with `whole` it skips that cap, and the human sees the output whole
  - `whole` is a boolean; the toolbox refuses any other type
  - in fx-microtoolbox it rides on `holder::Job` and `queue::Command`
- **The feature name** a toolbox reports in `--features` is `TOOLBOX_FEATURE_AGENT_SHELLS` (`agent-shells`), the same string as the hello and harness names


## The control lines

- **Toolbox control protocol 11** (`TOOLBOX_SHELLS_PROTOCOL`): the identity rows, `agent-shells`, the shell tools and the stop order
  - the harness sends none of them to a toolbox that says less, and keeps today's path
  - OAuth took level 10; the next step takes level 12
- **Down, micro harness to toolbox** (`ShellsDown`):
  - `shells_identity`: `agent`, `home`, `tmp`, `package`, `agent_shells`
    - sent at start, and again on a rename or a package move
    - the toolbox puts the latest `MICA_AGENT`, `MICA_HOME` and `MICA_AGENT_TMP` into every later tool call and shell command, never into its own environment
    - `package` is the agent's package folder, where `shells.json` lives
  - `busy_shells`: `id`; asks which shells run a command, for the agent's own restart
- **Up, toolbox to micro harness** (`ShellsUp`):
  - `busy_shells`: `id`, `shells` (each `shell`, `label`?, `command`, `resume`?)
    - a `resume` shell doesn't count as busy for the agent's own restart
  - `shells_resumed`: `shells` (each `label`, `command`), the shells the toolbox reran at its start


## The shell tools' exec requests

- **Where:** the harness sends the toolbox an `exec` line: `id`, `request`, and `stream`, `call`, `home`, `agent`
  - `request` is `{tool, args, sandboxed?, cwd?}`; `tool` is `run-shell`, `shell-wait` or `shell-interrupt`
  - the toolbox answers with `exec_result`: `id`, `response`
  - the source is fx-microtoolbox's `shell_run.rs`
- **`run-shell`:** `args` are
  - `command`: required, not blank
  - `timeout`: seconds, default 60, at most 86400, never negative
  - `shell`: an id or a label; `name` is the older spelling, and `shell` wins when both are given
  - `filter`: a regex, matched line by line as each output line ends
  - `head`, `tail`: the first and last N of the lines kept (the matches, or every line), each a positive whole number
  - the lines left out are counted, and a failure (non-zero exit or a timeout) adds its last 20 lines
  - `resume`: boolean, rerun the shell at every start (see `shells.json`)
    - a `resume` run whose command ends inside its call is dropped from `shells.json`
  - `whole`: boolean, see above
  - and `request.sandboxed` (default `true`) and `request.cwd` (relative to the microspace root, inside it; default the root)
- **`shell` as the id:** `1` to `shell::MAX_SANDBOXED`, or `!`
  - `!` is the unsandboxed shell: `run-shell` reaches it only with `sandboxed: false`, after the human approved it
  - `!` takes no label
  - `shell-wait` and `shell-interrupt` may name `!`: they only collect or stop what is there
  - anything else is read as a label
- **`shell-wait`:** `args.shell` (required, an id or a label) and `timeout` (default 60)
  - it collects the command left in that shell, now if it has ended
- **`shell-interrupt`:** `args.shell` (required) and `timeout` (default `shell::INTERRUPT_WAIT_SECS`, 5)
  - it sends the shell a ^C, then waits as `shell-wait` does
  - it stops only the agent's own command
- **A missing shell or a bad argument** is `{"ok": false, "error": ...}`, with no shell touched
- **The answer:** `{"ok": true, "result": TEXT}`
  - the text is the output, then `exit status N` on a failure
  - a command that outlived its timeout adds a line: still running or queued in the shell, `shell-wait` to collect, `shell-interrupt` to stop
  - `cwd` (inside the microspace) or `cwd_outside` (an absolute path) names the shell's directory after the command
  - a refusal is `{"ok": false, "error": "TOOL: DETAIL"}`, where the detail is the refusal's own or its reason
- **Aborted:** a call cancelled before it answers gets `{"ok": false, "aborted": true, "error": "aborted"}`
  - the commands it waited on keep running, for `shell-wait`


## The package files

- **`shells.json`** (`ShellsFile`): `{"version": 1, "shells": [{label, cwd, command}]}`
  - the shells started with `resume`, rerun at every start
  - a `resume` run whose command ends inside its call is dropped from it
  - the toolbox is its one writer
- **The `shells import` file** is a `ShellsFile` too: `{"version": 1, "shells": [{label, cwd, command}]}`
  - each shell is `{label, cwd, command}`, as in `shells.json`
  - maha and mito both read it this way
- **`stopped.json`** (`StoppedFile`): `{"version": 1, "shells": [{label, command}]}`
  - the commands a clean stop interrupted
  - the toolbox is its one writer, and replaces it whole at a clean stop
  - the next start reads it for the `[shells stopped by the restart: label (command); ...]` note
  - the micro harness deletes it once read, so the note shows once
  - it is in the package, not the agent's tmp, where the agent's own commands could forge it
- **Written the way `reminders.json` is:** a lock, a temp file, a rename, and the `**/*.agent/` git-ignore line


## Restart and rename

- **A restart** stops every shell, and every process a command started
- **A rename** keeps the shells: the toolbox stays, takes the new identity, and later commands see it
- **Resume after reopen** becomes a rerun at every start: reopen, restart, switch back, after a crash


## Compatibility

- **Additive:** a reader skips a `type` it doesn't know, and ignores a field it doesn't know
- **Control enums:** `ShellsDown` and the MCP control enum each end in `Unknown`
  - a reader dispatches on `type`, or tries them in a fixed order and treats `Unknown` as "not mine"
- **Mixed versions:** an older micro or macro harness keeps today's path, behind the feature
- **Terminal front end:** with no `agent-shells`, `run-shell` runs a fresh shell per call, as today

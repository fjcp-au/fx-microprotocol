# A line's origin

A `line` the harness sent itself (its nudge about waiting mail) can say so, so the transcript and the front ends show it as the harness's, not as the human's typing. Added in v1.109.0; additive within JSONL protocol 2.


## On the wire

- **Inbound `line`:** an optional `origin` string; absent means the human typed it, and it is left out then
  - `mail`: the harness's nudge to check macromail (`ui_events::ORIGIN_MAIL`)
  - `agent`: the first message a starter gives an agent it started, the task (`ui_events::ORIGIN_AGENT`; docs/agent-starting.md). It is never `mail`, and never absent, which reads as the human's
  - `harness`: a line the harness queued for the agent on its own account, none of the others: the `[resumed: …]` note after a relaunch (`ui_events::ORIGIN_HARNESS`; docs/resume-queue.md). The harness sends it and MICA takes the first `line` with this origin **and no `by`** as the note (a sent command is also origin `harness`, and carries `by`: below): miha writes the resume note alone (built with `resume::resumed_note`), and maha's resume `line` is a neutral prompt only, so there is never a second note. It is never `mail` or `agent`, and never absent
  - `schedule` (since v6.13.0): the prompt of a scheduled prompt, sent as a `line` when it is due (since v7.18.0 with no `worker-due` frame; `ui_events::ORIGIN_SCHEDULE`; docs/scheduled-prompts.md). MICA gives the model one as the harness's, like `mail`
  - **`by`** (since the next release): an optional string on a `harness` line, the sender's `CODE/STAMP`, set when another agent sent the line as a command (`/provider`, `/model`, `/tier`; docs/agent-command.md). A `harness` line with `by` is never the resume note; absent means the harness's own line, and it is left out then
  - a value MICA does not know is kept and passed on as it is; a front end treats any `origin` as "not typed by the human"
- **Only a line with no `origin` is the human's:** the Red Alert command is read from those alone ([red-alert.md](red-alert.md))
- **MICA records it:** on the `user` entry it files for the line (`Entry::origin`, `Entry::with_origin`), and on its `human-input` event line, beside `source` (no contents: see docs/session-log.md)
- **MICA passes it on:** wherever it echoes a submitted line: the live `entry` event for the `user` entry, and the `history` event of a replay, both carry `origin` on the entry
- **Not in the typed `Body::User`:** the field rides in the entry's object, so a build that names `Body::User`'s fields is not affected; an entry copy (compaction, a replay) keeps it

```json
{"type":"line","text":"check your macromail","origin":"mail"}
{"type":"entry","entry":{"kind":"user","seq":23,"at":"2026-11-16T09:00:00+11:00","text":"check your macromail\n\n[cwd: $/]","origin":"mail"}}
```


## What each side does

- **The harness:** sets `origin` on the lines it queues itself
- **MICA:** records and echoes it, and (from v5.17.0) gives the model a `mail`, `harness` or unknown-origin line as the harness's, not as the human's words: **one `<turn-context>` block**, with the line as its first line, `[harness: check your macromail]`, and no block of the human's text. Its message is still one `user` message per entry (so `compacted.kept` is unchanged). The core's `submit` carries the `origin` for this (docs/turn-context.md, "In the model's context")
  - **`agent`** (a starter's task) and an absent origin are as before: the words, then the context block
  - **A new origin value must be the harness's kind:** a core that does not know a value gives the line to the model as the harness's (above), so a line the human typed, from any device, carries no `origin`, and never a new value of its own
  - **The harness line is one line:** `context::harness_line` folds a newline in the text to a space, so a later line of it can never read as a note (`[resumed: `, `[restart: `)
  - **An entry with no `context`** (from before v4.3.0) is sent as it was written
  - **A system prompt line** tells the model that a turn whose only block is a `<turn-context>` starting `[harness: ` is the harness's, not the human's (miha's, not this repo's)
- **A front end:** shows an entry with an `origin` as the harness's (its own style, a label), not as typed; one that ignores the field shows it as before


## Which origins may run a slash command

- **The rule:** MICA runs a line that starts with `/` as a slash command only for these origins
  - **A typed line:** no `origin`, so the human typed it (terminal, app or phone)
  - **A sent command:** origin `harness` with `by`, sent by another agent through `send-command` (docs/agent-command.md)
  - **The emergency line:** origin `harness` for `/emergency-on` and `/emergency-off`, which maha sends
- **Every other origin gives the line to the AI as text,** with a notice that the command was not run
  - That covers `mail`, `schedule`, `agent`, an unknown value, and a `harness` line with no `by` that is not the emergency line
  - The AI may then call the matching tool, behind that tool's own gate
- **Why:** an agent picks the text of a stored reminder (`schedule`) and of a starter's message (`agent`)
  - If they ran as commands, an agent could run commands that need the human's y/N on the tool path
- **The same check** covers a bare `quit` or `exit` and a `$` or `$$` shell line
- **A released held line** keeps its own origin, so it is judged by that origin
- **A client** that sends a command `line` sets no `origin`, and never `by`
  - Only the macro harness sets `by`, from the asker's session, on a sent command (docs/agent-command.md)
  - A sent command's text is only `/provider`, `/model` or `/tier`, so MICA may also check the command word

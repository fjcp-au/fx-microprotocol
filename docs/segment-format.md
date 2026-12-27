# The conversation record: segments and replay

Status: **implemented** in the agent and `microprotocol`; it shipped with both cores.

A conversation is the complete record of what happened in it: the human's messages, the model's text, tool calls with their arguments, tool results, shell runs with their exit codes, approvals, notices, and compactions with their summaries. It stores meaning, not drawing. On disk it is a series of **segments**. A compaction closes one segment and opens the next, which starts with the summary. The model's context is built from the current segment only. Old segments stay on disk, untouched.

The fixtures this doc refers to are in this repo's [docs/fixtures/](fixtures/). This spec lives in fx-microprotocol, beside the code that reads and writes the format (`microprotocol::segment`, `entry`, `replay`, `context`); the harness's use of it is described in fx-microharness's [docs/core-design.md](../../../microagent/fx-microharness/docs/core-design.md).


## The conversation directory

```text
$$/agents/    (`convos/` when no `agents/` exists: the store is the one directory found)
  2026-10-30-151200+1100-proxy-tests/    one conversation (the naming is unchanged)
    segments/
      2026-10-30T041200Z.jsonl           closed by a compaction
      2026-10-30T063015Z.jsonl           the current segment: the last by name
    attachments/                         shared by every segment
    meta.json                            the core, the pinned provider, last-active, cwd
    mica.lock                            the session lock
    claude-session                       microclaude's Claude Code session ID
```

- A new conversation has a `segments/` directory holding one segment, which holds the header only. A conversation is **fresh** when its current segment has no entries.
- A conversation with no `segments/` directory can't be read, and is refused (see "Refusals").


## Segment files


### Naming

- Each segment is named after the moment it was opened: `YYYY-MM-DDThhmmssZ.jsonl`, **in UTC**, so the names sort in time order whatever the time zone. The current segment is the last by name.
- If that name is already taken (two compactions in one second), the writer adds a second until the name is free.
- Nothing else lives in `segments/`. A reader skips a file whose name does not match that pattern.


### The header line

The first line of every segment:

```json
{"format":"mica-conversation-segment","version":1,"opened":"2026-10-30T17:30:15+11:00","previous":"2026-10-30T041200Z.jsonl"}
```

| Field      | Type           | Meaning                                                                                                   |
| ---------- | -------------- | --------------------------------------------------------------------------------------------------------- |
| `format`   | string         | always `mica-conversation-segment`                                                                        |
| `version`  | integer        | `1`; `2` once it carries an `emergency_compaction` or `emergency_clear`; bumped only by a breaking change |
| `opened`   | RFC 3339       | when the segment was opened, in local time with the offset                                                |
| `previous` | string or null | the file name of the segment this one follows; `null` for the first segment                               |

A segment whose first line is not a header with `format` `mica-conversation-segment` and a `version` this build reads is refused (see "Refusals").


### Entries

Every line after the header is one **entry**: a JSON object, UTF-8, one line, `\n`-terminated, written without escaping slashes. Every entry has:

| Field  | Type     | Meaning                                                                                                      |
| ------ | -------- | ------------------------------------------------------------------------------------------------------------ |
| `kind` | string   | what the entry is (below)                                                                                    |
| `seq`  | integer  | its position in this segment: 1, 2, 3, ... with no gaps                                                      |
| `at`   | RFC 3339 | when it happened, in local time with the offset, to the second                                               |
| `kept` | bool     | optional; `true` on a copy carried into a new segment by a compaction (see "Compaction"). Omitted when false |

The fields specific to each kind follow. Optional fields are omitted when empty or false. A reader ignores a field it does not know.

**In context** says whether the entry becomes part of what the model sees when its context is rebuilt from the segment (see "The context rule").


#### `session`

A session opened the conversation, or switched its core. Not in context.

| Field      | Type   | Meaning                                                                                                                                                       |
| ---------- | ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `mica`     | string | the MICA version                                                                                                                                              |
| `core`     | string | `micro`, `claude` or `phone`                                                                                                                                  |
| `provider` | string | the binding's label at the start of the session: a shorthand's name (`claude-code-opus`) or `<provider>/<model name>` (`anthropic/opus`); shown, never parsed |

Written each time a session opens the conversation: at startup **after** the replay (so a replay ends with the earlier sessions' entries), and on a mid-session switch to it, after the switch's replay. Also written on every core switch (`/provider` between `claude-code` and an API provider), naming the new core, before the new core's `load`: microclaude reads the `session` entries to find what was filed since the claude core last ran.

```json
{"kind":"session","seq":1,"at":"2026-10-30T15:12:00+11:00","mica":"1.57.0","core":"micro","provider":"anthropic-opus"}
```


#### `user`

A message from the human to the model, as submitted. In context.

| Field  | Type   | Meaning                 |
| ------ | ------ | ----------------------- |
| `text` | string | the submission as typed |

A `user` entry can also carry, beside these (read with `Entry::origin` and `Entry::context`, not typed fields):

- `origin`: a line the harness sent itself ([line-origin.md](line-origin.md))
- `context`: the harness's environment lines for the turn, joined by newlines, without any tag; left out when there are none ([turn-context.md](turn-context.md))

```json
{"kind":"user","seq":2,"at":"2026-10-30T15:12:04+11:00","text":"Which tests cover the proxy?"}
```

A resend (a bare Enter after a failed turn) writes no entry. Slash commands and `$` lines are not `user` entries.


#### `assistant`

One reply from the model: its text, and the tool calls it made (as the `tool_call` entries right after it). In context.

| Field    | Type    | Meaning                                                                                           |
| -------- | ------- | ------------------------------------------------------------------------------------------------- |
| `text`   | string  | the reply's text, Markdown. Empty for a reply that only called tools                              |
| `calls`  | integer | optional: how many `tool_call` entries follow it and belong to it. Omitted for none               |
| `native` | object  | optional: core-private data the core needs to rebuild this reply exactly. Opaque to everyone else |
| `usage`  | object  | optional: what the reply cost and how long it took, as the provider reported it (below)           |

```json
{"kind":"assistant","seq":3,"at":"2026-10-30T15:12:09+11:00","text":"","calls":1}
{"kind":"assistant","seq":6,"at":"2026-10-30T15:12:15+11:00","text":"Two test files cover it:\n\n- `crates/mica-agent/tests/proxy.rs`\n- `crates/mica-toolbox/tests/network_rules.rs`"}
```

- `native` exists for microloop's `anthropic_content` and `thinking_prefix` (the thinking blocks and their signatures), so a resumed conversation sends exactly what the model wrote. Example: `"native":{"anthropic_content":[...],"thinking_prefix":"..."}`. Clients never draw it. microclaude writes none.
- The `calls` tool calls follow the assistant entry directly, in order. Nothing else comes between them.
- `usage` is the figures of the request that made the reply: the fields of the `usage` event (`ui_events::Event::Usage`), as MICA's core sent them just before it filed the entry. Every field is an integer and optional: a field the provider did not report is absent, and a reply with no figures has no `usage` key. Example: `"usage":{"input":9200,"cache_read":8000,"output":340,"latency_ms":4100,"ttft_ms":620}`
  - `input`: the prompt tokens whole (input, cache read and cache created together)
  - `cache_read`: the tokens served from the prompt cache (a hit)
  - `cache_created`: the tokens written to the prompt cache
  - `cached`: the cached tokens as an OpenAI-shaped provider reports them (details or header), when reported
  - `output`: the completion tokens whole (the visible answer and the reasoning)
  - `reasoning`: the hidden reasoning tokens, when the provider splits them out
  - `latency_ms`: the whole request's latency, in whole milliseconds
  - `ttft_ms`: the time to the first token, in whole milliseconds, when the provider reports it
- `usage` is absent for the claude core (microclaude writes none), and for every entry written before the release of fx-microharness that records it. A reader that doesn't know it ignores it.
- `history` and the live `entry` carry `usage` like any other field of the entry, so it needs no wire change; a client draws it or skips it. `microprotocol::entry::Entry` is the object itself, so a build that doesn't name `usage` passes it through unchanged (a copy into a new segment keeps it).


#### `tool_call`

One tool call the model made. In context, as part of the `assistant` entry before it.

| Field       | Type   | Meaning                                                                                                         |
| ----------- | ------ | --------------------------------------------------------------------------------------------------------------- |
| `call_id`   | string | the model's ID for the call                                                                                     |
| `tool`      | string | the tool's canonical name (`run-shell`, `edit-file`, a curated script's name), without the `mcp__mica__` prefix |
| `arguments` | object | the model's arguments, as sent. Arguments that did not parse are stored as `{}` (the result says why)           |

- **`sandboxed`** (since v7.16.0, optional): a bool beside the fields above, the audit's `sandboxed` for the call.
  - It is `false` when the call ran on the host, `true` when it ran in the sandbox.
  - A call the harness refuses ran nowhere, so it is `true`.
  - It is left out of an older record and of an entry a core wrote on its own.
  - `Entry::sandboxed` reads it and `Entry::with_sandboxed` sets it.
  - A reader that does not know it ignores it, and a copy keeps it.

```json
{"kind":"tool_call","seq":4,"at":"2026-10-30T15:12:09+11:00","call_id":"toolu_01A","tool":"run-shell","arguments":{"command":"grep -rln proxy crates/*/tests"}}
```


#### `tool_result`

What a tool call returned to the model. In context.

| Field         | Type     | Meaning                                                                                                              |
| ------------- | -------- | -------------------------------------------------------------------------------------------------------------------- |
| `call_id`     | string   | the call it answers                                                                                                  |
| `tool`        | string   | the canonical name, as in the call                                                                                   |
| `ok`          | bool     | as in the `tool-result` event: false for an error, a decline, an interruption or a non-zero exit code                |
| `content`     | string   | the whole text the model saw                                                                                         |
| `attachments` | string[] | optional: file names in `attachments/` that went with the result                                                     |
| `show`        | object   | optional: text the human reads as a card, `{format, text, base}` (docs/tool-output.md, "The events"); not in context |

```json
{"kind":"tool_result","seq":5,"at":"2026-10-30T15:12:11+11:00","call_id":"toolu_01A","tool":"run-shell","ok":true,"content":"cwd: /Users/me/src/demo\nexit code: 0\n--- stdout ---\ncrates/mica-agent/tests/proxy.rs\ncrates/mica-toolbox/tests/network_rules.rs\n"}
```


#### `approval`

The human's answer at an `approve` gate. Not in context: the verdict reaches the model in the call's `tool_result`.

| Field      | Type   | Meaning                                                    |
| ---------- | ------ | ---------------------------------------------------------- |
| `call_id`  | string | the call that needed approval                              |
| `subject`  | string | the gate's `command` line                                  |
| `answer`   | string | the answer as typed (`y`, `5`, `n: use the sandboxed one`) |
| `approved` | bool   | whether the call ran                                       |

```json
{"kind":"approval","seq":12,"at":"2026-10-30T15:14:02+11:00","call_id":"toolu_01C","subject":"run-shell-unsandboxed: brew upgrade","answer":"n: not now","approved":false}
```

An approval given by an open five-minute pass writes no entry: no gate was shown.


#### `shell`

A `$` or `$$` line the human ran. In context only when `shared`.

| Field     | Type    | Meaning                                                                                                          |
| --------- | ------- | ---------------------------------------------------------------------------------------------------------------- |
| `command` | string  | the command line, without the `$` or `$$`                                                                        |
| `output`  | string  | stdout and stderr as run, ANSI codes removed, cut to the same cap the model sees today (`MAX_TOOL_RESULT_CHARS`) |
| `code`    | integer | the exit code (128 plus the signal number for a signal death, 130 for ⌃C)                                        |
| `shared`  | bool    | optional: `true` for `$$`, which files the run into the conversation                                             |

```json
{"kind":"shell","seq":7,"at":"2026-10-30T15:13:20+11:00","command":"git log --oneline -1","output":"4f2a9c1 proxy: retry once on a reset\n","code":0,"shared":true}
```

A bare `$` or `$$` (the usage line) writes no entry.


#### `notice`

A status line the session showed: an error, `[interrupted]`, a compaction's result, a slash command's output. Not in context.

| Field   | Type   | Meaning                                                                                                              |
| ------- | ------ | -------------------------------------------------------------------------------------------------------------------- |
| `text`  | string | the line, as in the `notice` event                                                                                   |
| `voice` | string | `harness` or `plain`, as in the event                                                                                |
| `net`   | object | a network report's structure, as in the event (docs/network-reports.md); omitted on any other notice (since v1.90.0) |

```json
{"kind":"notice","seq":8,"at":"2026-10-30T15:13:20+11:00","text":"[added to the conversation --- it goes with your next message; press Enter to send it alone]","voice":"harness"}
```

Every `notice` event sent after the replay is recorded, whether the agent or the core sent it. Startup warnings (before the replay) and the "Resumed" notice are not recorded. The drawing hints (`separate`, `blank_after`) are not recorded.


#### `retract`

Withdraws an earlier entry from the model's context. The entry stays in the record; the context rule skips it. Not in context itself.

| Field    | Type    | Meaning                          |
| -------- | ------- | -------------------------------- |
| `of`     | integer | the `seq` of the entry withdrawn |
| `reason` | string  | a short phrase, for the record   |

```json
{"kind":"retract","seq":17,"at":"2026-10-30T15:15:40+11:00","of":15,"reason":"the model produced no content"}
```

The file is append-only, but today microloop takes things back. When a reply comes back empty, or is cut off mid-tool-call, as the first reply to a message, it pops the human's message so a retry starts clean. `retract` is how the record says that. The core names only a kind; microharness picks the latest in-context entry of that kind not already withdrawn (for `shell`, only a `shared` one), and writes its `seq` in `of`. A client may draw the withdrawn entry struck through, or leave it as it was.


#### `compaction`

The first entry of every segment after the first. In context, as the summary message.

| Field         | Type    | Meaning                                                                                                                                                   |
| ------------- | ------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `summary`     | string  | the summary of everything before the kept entries, as the core produced it                                                                                |
| `core`        | string  | the core that compacted: `micro`, `claude` or `phone`                                                                                                     |
| `kept`        | integer | how many entries follow as copies (`kept: true`); 0 for none                                                                                              |
| `pre_tokens`  | integer | optional: the context's size before, when the core knows it                                                                                               |
| `post_tokens` | integer | optional: its size after                                                                                                                                  |
| `usage`       | object  | optional (since the next release): the compaction request's `input`, `cache_read`, `cache_created`, `output`, `reasoning` and `latency_ms`, each optional |

```json
{"kind":"compaction","seq":1,"at":"2026-10-30T17:30:15+11:00","summary":"The human asked which tests cover the proxy ...","core":"micro","kept":6,"pre_tokens":182000,"post_tokens":23000}
```


#### `emergency`, `emergency_compaction` and `emergency_clear`

Marks of the emergency provider (Rust: `entry::Body::{Emergency, EmergencyCompaction, EmergencyClear}`; since the emergency provider, [emergency-provider.md](emergency-provider.md), "In the record"). None opens a segment: they sit in the segment in order, and a replay draws `emergency` and `emergency_clear` as `history` lines.

| Kind                   | Fields                                                                                                                                  |
| ---------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| `emergency`            | `state` (`on` or `off`), `provider` (the emergency provider's name), `by` (an address, or the human's marker (`agents::STARTER_FELIX`)) |
| `emergency_compaction` | `summary`, `core`, and optional `pre_tokens` and `post_tokens`, as `compaction` less `kept`                                             |
| `emergency_clear`      | optional `reason`                                                                                                                       |

```json
{"kind":"emergency","seq":41,"at":"2026-11-28T20:55:27+08:00","state":"on","provider":"fireworks","by":"felix"}
```

The last two drop `cache.json`, as a compaction does. Which entries belong to the emergency context (those between an `on` and its `off`, less what `emergency_clear` and `emergency_compaction` closed) is the harness's rule, not this crate's.

**Version 2.** `emergency_compaction` and `emergency_clear` are in context (the emergency send starts from the latest summary or clear, and the normal provider drops the entries before one), so by "Unknown kinds" below a segment that carries either is written with header `version` 2 (`segment::VERSION_EMERGENCY`): the writer raises it lazily, at the first such entry or the first `emergency` mark `on`, and every other segment stays 1. This build reads 1 and 2. The `emergency` mark alone is not in context: an older reader skips it.

An older MICA (a downgrade) ignores `meta.json`'s `emergency` and the `emergency` marks, and refuses a version 2 segment ("update MICA") rather than send it whole. micl's catch-up applies the two context kinds as the harness does.


### Unknown kinds

- A reader skips an entry whose `kind` it does not know: a client draws nothing for it, and the context rule leaves it out.
- So a new kind that is **not in context** can be added without a version bump.
- A new kind that must be **in context** is a breaking change: an older core would leave it out of the model's context without saying so. It bumps the segment `version`.


## The context rule

How a core turns the current segment into the model's messages. It lives in `microprotocol` as one function that both cores and the agent call, so all three count messages the same way.

1. Drop every entry that a `retract` names, and the `retract` entries themselves.
2. Drop the kinds that are not in context: `session`, `approval`, `notice`, an unshared `shell`, and any kind the reader does not know.
3. Map what is left, in order:

| Entry                   | Message                                                                                                                                                                                                                                                                                                |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `compaction`            | `user`: `[context compaction: the turns before these recent ones were summarized to fit the context window. summary of the earlier conversation --- not a user message:]\n\n{summary}` (today's microloop text, moved to `microprotocol`)                                                              |
| `user`                  | `user`: `text`; with a `context`, a list of two text blocks: `text`, then `\n<turn-context>\nCONTEXT\n</turn-context>`; one block, `<turn-context>\n[harness: text]\nCONTEXT\n</turn-context>`, for a `mail` or `harness` origin, or one this build does not know ([turn-context.md](turn-context.md)) |
| `shell` with `shared`   | `user`: the `$$` transcript text exactly as today (`$ {command}\n{output}`, plus `\n[exit code N]` when it failed: `shell_escape::message_text`, moved to `microprotocol`)                                                                                                                             |
| `assistant` + its calls | one `assistant` message: `content` the `text`, `tool_calls` from the `tool_call` entries; `native` restored by the core that wrote it                                                                                                                                                                  |
| `tool_result`           | `tool`: `tool_call_id` the `call_id`, `content` the `content`, `attachments` as stored                                                                                                                                                                                                                 |

4. The system prompt is not stored: each session rebuilds it, as today, and puts it first.

Consecutive `user` messages (a `$$` run, then the next submission) are not merged by the rule. A core whose provider needs them merged does so after.

The load repairs microloop does today (`transcript::load`) still apply to the result: a dangling tool-call reply with no results is dropped (from the messages, not the file), and an empty assistant reply is marked.


## Compaction

A compaction closes the current segment and opens a new one. The new segment holds, in order:

1. the header, with `previous` naming the closed segment;
2. the `compaction` entry, with the summary;
3. copies of the entries kept word for word: the entries behind the last `kept` messages of the closed segment's context. Each copy keeps its original `at`, gets a new `seq` and `kept: true`, and is otherwise the same object (the same keys and values; a copy a writer re-serializes may come out with its keys re-sorted and its numbers re-printed, `1.0` as `1`, so it is not the same bytes). Retracted entries and `retract` entries are not copied. The entries not in context between them (approvals, notices) are copied too, so the kept stretch reads as it happened.

Then the session carries on in the new segment: the compaction's own `notice` (`[compacted: ...]`) is the first new entry.

So each segment stands alone: replaying it, or rebuilding the context from it, never needs the one before.

- **microloop** compacts as today (manual `/compact-convo`, at submission, or mid-run), keeping `keep_recent` messages, with its orphan adjustment. It reports the summary and how many messages it kept, and the agent does the rest.
- **microclaude** reports Claude Code's own compaction (automatic, or the `/compact` it sends). Claude Code keeps no messages verbatim that microclaude can map back to entries, so `kept` is 0 for it (see "Decisions").
- A failed compaction opens no segment: the notices record it, as today.


## Who writes the segment file

**The agent, and only the agent. The plan's recommendation stands.**

Reasons:

- **The agent sees everything; a core does not.** Approvals, `$` and `$$` runs, slash-command notices and session starts all happen in the agent. A core sees the model's side only. With the core writing, the agent would have to send most entries to the core just to have them written.
- **One writer, one order.** Entries from the agent (approvals) and from the core (tool results) interleave inside one turn. With one process appending, the file's order is the order things happened, with no locking between processes.
- **The agent already owns the lock.** `mica.lock` is the agent's. A second writer would need its own coordination.
- **Torn lines stay simple.** Only one process can crash mid-write, and the same process repairs the file at the next start.
- **A core crash loses nothing already recorded.** The agent outlives its core, and records the core's exit as a `notice`.
- **Today's duplication goes away.** microclaude keeps a display mirror of a transcript it does not own. With the agent writing, neither core writes conversation files at all (microclaude keeps `claude-session`).

The cost, and why it is acceptable:

- A core reports its entries over `core_wire` instead of saving them. That's one line per entry on a local socket: cheap.
- A core rebuilds its context from the entries the agent hands it at start, so the context rule must be shared code. It is: one function in `microprotocol`.
- Compaction is decided by the core, which knows the token counts, and is written by the agent. The core reports the outcome (`compacted`), and the agent opens the segment. The split is counted in context messages, with the shared rule, so both sides agree on it.


### How the agent writes

- The current segment is opened for append (`O_APPEND`). Each entry is one `write` of the whole line, `\n` included.
- The agent assigns `seq`. A core's entries arrive without one.
- The agent `fsync`s at the end of each turn, after each `$`/`$$` run, and when it closes a segment. It doesn't `fsync` after every entry.
- A new segment is written in full (header, `compaction`, the kept copies) to a temp name in `segments/`, `fsync`ed, then renamed into place. A crash mid-compaction leaves the old segment current and complete, and leaves no half-written new one. A reader skips the temp name, which does not match the naming pattern.


## Loading a segment


### A torn last line

A crash can leave the last line half-written. When the agent loads the current segment:

- if the last line has no `\n`, or does not parse as a JSON object, it is dropped: the agent truncates the file to the end of the last good line, so the next append starts clean, and sends a notice:

```text
[dropped an incomplete last entry from 2026-10-30T063015Z.jsonl --- the session before this one ended mid-write]
```

- the dropped bytes are logged as a warning line in the program's log (`event: segment-torn-line`, see `sessionlog`), so nothing is lost silently.

Only the last line gets this. A damaged line anywhere else is a refusal (below): something other than a crash damaged the file.


### Refusals

Each refusal names the directory and says why. The conversation is not opened, and its files are left exactly as they are.

**No `segments/`, or a file that can't be read:**

```text
[cannot open conversation 2026-10-28-221936+1100: cannot read segments (No such file or directory (os error 2))]
```

**An unknown or missing format or version:**

```text
[cannot open conversation 2026-10-30-151200+1100-proxy-tests: segments/2026-10-30T063015Z.jsonl is mica-conversation-segment version 3, and this MICA reads versions 1 to 2 --- update MICA to open it]
[cannot open conversation 2026-10-30-151200+1100-proxy-tests: segments/2026-10-30T063015Z.jsonl has no format header --- it was not written by MICA]
```

**A damaged line before the last:**

```text
[cannot open conversation 2026-10-30-151200+1100-proxy-tests: segments/2026-10-30T063015Z.jsonl line 14 is damaged (expected value at line 1 column 1)]
```

Where a refusal lands:

| Where                                       | What happens                                                             |
| ------------------------------------------- | ------------------------------------------------------------------------ |
| startup, opening the pointer's conversation | the refusal as a `notice`, then a new conversation                       |
| startup, a `NAME` given                     | the same: the session still starts, on a new conversation                |
| `/switch-convo`, `/convo <target>`          | the refusal as a `notice`; the session stays on its current conversation |
| `/convo` (the list)                         | refused conversations are listed, marked `(unreadable)`                  |
| `/delete-convo`, `/rename-convo`            | work as usual, so refused conversations can be cleaned up                |

Old segments (not the current one) are read only by the human or by tools, never by a session, so they are not checked at load.


## Replay and the divider

The front-end protocol side is in fx-microharness's [protocol.md](../../../microagent/fx-microharness/docs/protocol.md); the serde types are `microprotocol::ui_events` (`HistoryBegin`, `History`, `HistoryDone`, `Entry`, `ReplayReason`, `Request`), and the entry selection is `microprotocol::replay`. In short:

- **A replay** is one `history-begin`, then one `history` event per entry, oldest first, then one `history-done{omitted}`. Nothing else comes between `history-begin` and `history-done`: MICA sends a replay whole, holding any live event until it is over, so a relay can route the bracket as one piece.
- **At session start** the current segment is replayed (`reason` `start`). This covers a new session, opening a macrospace, and a restart.
- **The replay is capped,** since a full replay at every start costs too much over SSH. Two config keys set the caps:
  - `[agent] replay-entries` (default 300; 0 sends none): only the last N entries are sent. The tail never starts inside an assistant turn: a start on a `tool_call`, `approval` or `tool_result` moves back to its `assistant` entry. `history-done.omitted` counts the entries before the tail.
  - `[agent] replay-field-bytes` (default 4096; 0 cuts nothing): a tool output string over the cap is cut to its start and its end, with `[... N bytes left out ...]` between. Tool output means `tool_result.content`, `shell.output`, and any string at any depth inside `tool_call.arguments`; no other field is ever cut, `tool_result.show.text` included (the harness has capped it). `user.text`, `assistant.text`, `compaction.summary` and `notice.text` are the readable conversation, and small next to tool output. The entry gets `truncated: true` and `original_lengths`, keyed by JSON Pointer.
  - A replayed entry leaves out `native`, which only a core reads.
  - The caps apply to the replay only. The segment on disk stays complete, and so does `load`. Every session gets the same caps, local or SSH.
- **The "Resumed" notice** reports both counts: `Resumed 300 entries from '…/segments/2026-10-30T063015Z.jsonl', 412 earlier ones left out`. The second part is left off when nothing was left out.
- **A mid-session switch** (`/switch-convo`, `/new-convo`, `/convo`, or a run-slash-command doing one) replays the conversation switched to (`reason` `switch`). It sends `conversation-changed`, `cwd-changed` and `conversation-divider` as before, then the replay: a fresh conversation's is `history-begin` and `history-done{omitted: 0}` alone. A client clears and draws the new conversation ([fixtures/divider.jsonl](fixtures/divider.jsonl)).
- **On request** (inbound `replay`), at any time, mid-turn included: the current segment under the same caps as a start (`reason` `request`), for a watcher that attaches late or reconnects. It holds every entry filed so far, the running turn's included.
- **More** (inbound `replay-more{before, count}`): the entries of the current segment before the one whose `seq` is `before`, the last `count` of them (absent or 0: `replay-entries`), under the same tail rule and field cap (`reason` `more`). `omitted` counts the entries still before them; 0 means the client has the segment's start. A request naming a `conversation` (a stamp) that is no longer current is skipped, with a note on stderr: the switch's replay has superseded it. More never reaches into an earlier segment.
- **Each replay says what it is.** `history-begin` carries:
  - `conversation`: the stamp of the conversation replayed (empty when there is none)
  - `reason`: `start`, `switch` or `request` (a whole replay: clear, then draw) or `more` (older entries: prepend them); an unknown reason from a newer MICA reads as `request`
  - `tag`: the inbound request's own `tag`, echoed (omitted when empty), so a relay can send the replay to the watcher that asked
- **No replay re-sends state or gates.** The conversation, provider, working directory, title and an open gate request are last-value events, sent once as they change; a relay that serves late watchers keeps the latest of each, as it keeps the open gate.
- **Live entries.** Each entry MICA files itself that no other live event shows is sent as it is filed: `entry{entry}`, with its `seq`, capped and without `native` as a replayed entry is. Today that is:
  - `user`: the human's submission, as filed (the `[session: ...]` and `[cwd: ...]` lines included), right after the core takes the `prompt` gate's `line` and before the turn's first event
  - `shell`: a `$$` transcript (`shared`), as filed, before the "added to the conversation" notice; a plain `$` run is filed unshared, out of context, and sends none
  - `retract`: the withdrawal of an entry, naming its `seq` in `of`

  Every watcher, the sender included, draws the submission from this event; with `seq`, a client can match it against a later replay. A slash command and an empty submission file no `user` entry, so send none. The other kinds have live events of their own (`answer`, `tool-banner`, `tool-result`, `approve`, `notice`) and are never sent this way. A client skips a kind it does not draw.
- **`hello.features`** is where MICA names an addition a client needs to know of before relying on it. None is named today: every MICA brackets each replay with `history-begin`, replays on a switch, answers `replay` and `replay-more`, and sends `entry`.
- MICA owns these rules. Clients draw what arrives.

The fixtures: [replay-stream.jsonl](fixtures/replay-stream.jsonl) and [replay-stream-capped.jsonl](fixtures/replay-stream-capped.jsonl) (a start), [divider.jsonl](fixtures/divider.jsonl) (switches), and [requests.jsonl](fixtures/requests.jsonl) (`replay-more`, `replay` and `entry`, in a session capped at 4 entries).


## Format versions on every file

Every file that MICA or a core writes, and whether it gets a format name and version:

| File                                                       | Written by      | Shape                       | Gets                                                                                                                                                                                                                                                                   |
| ---------------------------------------------------------- | --------------- | --------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `agents/<id>/segments/*.jsonl`                             | agent           | JSONL                       | header line: `mica-conversation-segment` v1 (v2 once it carries an `emergency_compaction` or `emergency_clear`)                                                                                                                                                        |
| `agents/<id>/mica.lock`                                    | agent           | JSON `{pid, started, host}` | `"format":"mica-conversation-lock","version":1`                                                                                                                                                                                                                        |
| `agents/<id>/claude-session`                               | microclaude     | JSON `{id, started}`        | `"format":"mica-claude-session","version":1`                                                                                                                                                                                                                           |
| `agents/<id>/meta.json`                                    | agent           | JSON                        | `"format":"mica-conversation-meta","version":2`, with `core`, `provider` (optional), `last-active` and `cwd` (optional, docs/working-directory.md); since v6.8.0 also `home` (optional, docs/agent-home.md), `tier` and `pin-migrated` (optional, docs/model-tiers.md) |
| `agents/<id>/attachments/*`                                | agent (toolbox) | copies of the model's files | excluded: not MICA's format                                                                                                                                                                                                                                            |
| `~/.local/state/fx-microagent/*.yaml` (old session logs)   | none now        | YAML stream of `log-entry`  | excluded: retired; a session's events are `event:` lines in the programs' plain logs, with no header and no version                                                                                                                                                    |
| `~/.local/state/fx-microagent/usage-log.jsonl`             | microloop       | JSONL rows                  | header line: `mica-usage-log` v1                                                                                                                                                                                                                                       |
| `~/.local/state/fx-microagent/sandbox-failures.log`        | toolbox         | plain text lines            | excluded: a text log for people                                                                                                                                                                                                                                        |
| `<run dir>/claude-mcp.json`                                | microclaude     | Claude Code's MCP config    | excluded: Claude Code's schema, not ours                                                                                                                                                                                                                               |
| `readline-history`                                         | a terminal UI   | rustyline's format          | excluded: rustyline's format                                                                                                                                                                                                                                           |
| `$$/memory` file (`/remember`)                             | agent           | Markdown                    | excluded: written for people and the model                                                                                                                                                                                                                             |
| `AGENTS.md`, `config.toml`, `transfer/.gitignore` (`init`) | agent           | hand-written files' seeds   | excluded: hand-written                                                                                                                                                                                                                                                 |
| `transfer/*` (`read-binary` copies)                        | toolbox         | copies of the human's files | excluded: not MICA's format                                                                                                                                                                                                                                            |
| the human's files (`write-file`, `edit-file`)              | toolbox         | anything                    | excluded                                                                                                                                                                                                                                                               |

Rules, as in the plan:

- A reader refuses a missing or unknown format or version, with a message naming the file.

- **The lock** (`mica.lock`) is read only to name the holder in "in use by pid N". A payload that can't be read is not a refusal, since the lock itself (the `flock`) is what counts. Since the agent packages (docs/agent-packages.md) the payload also has `host`, the machine of the holder: a record from another host is stale, whatever its pid, and one with no `host` (an older build's) counts as this host's. `host` is a hint for clearing, not a lock: only a clearer that holds the `flock` consults it, never a reader that takes no `flock` (FXMacroscope, fx-macromail) and never as grounds to take the lock. In a package the file is `conversation/mica.lock`; its `meta.json` is `conversation/meta.json`, with `stamp`, `kind`, `file_id` and `root` added and no `home`.
- Every JSON writer writes slashes unescaped (serde_json does by default).


## Where each piece lives

The format is spec'd here and implemented in `microprotocol` (`crates/microprotocol/src/`):

- the entry types (`entry.rs`)
- the segment reader (torn line, refusals) and writer (`segment.rs`)
- the context rule (`context.rs`)
- the `$$` text and compaction-prefix constants (`spawn.rs`, `context.rs`)
- the `core_wire` v3 messages (`core_wire.rs`), and the replay (`replay.rs`)

The repos that use it, and what each does with it:

**fx-microharness** (the agent) --- writes every entry it owns and the core's, opens segments on `compacted`, hands `load` to a new core, refuses conversations it can't read, replays at start under the two caps and holds `meta.json` and the lock. Its [docs/core-design.md](../../../microagent/fx-microharness/docs/core-design.md) covers that side.

**fx-microscope** and **fx-macroscope** (the terminal UIs) --- draw a replay: user, assistant, tool calls with their results, shell runs, approvals, notices, the compaction summary. A cut field already carries its `[... N bytes left out ...]` marker. They draw the divider, and test their decoders against [fixtures/](fixtures/).


## Decisions

Choices made while writing the spec, all accepted at review:

1. **Segment names are in UTC** (`2026-10-30T041200Z.jsonl`), not local time as in the plan's example. Local names can sort out of order across a DST change or travel. Entry timestamps (`at`) stay local with the offset, like conversation IDs.
2. **Segments live in a `segments/` subdirectory**, not loose in the conversation directory. The segments can't be confused with the conversation's other files.
3. **`seq` on every entry.** `retract` needs something stable to point at.
4. **`retract` is a new kind** the plan didn't list. Without it, microloop's pop-on-refusal can't be expressed in an append-only file.
5. **A `session` entry** marks each session start. It isn't in the plan's list, and it's cheap.
6. **`native` on `assistant`** keeps microloop's thinking blocks across a resume, which means some core-private bytes in the record. The alternative is to drop thinking on resume, as microloop already does on compaction. That's simpler, but the first request after a resume would differ from the one before the restart.
7. **Protocol 2.** `history` changed shape and meaning, which `protocol.md`'s own rule calls breaking.
8. **An end-of-replay marker.** The draft had none, leaving the first `title` to end the replay. Review added `history-done{omitted}`, sent after the last `history` line and before the first `title`.
9. **The plain-text files become JSON** (`core` and `provider` into `meta.json`; `current-convo` into `current.json`), to meet "every file says what it is". The alternative is to exempt single-value plain-text files. Fewer changes, but it bends the plan's rule. (`current.json` was later dropped again: fx-microharness v1.63.0 takes the most recent conversation from `last-active` in `meta.json` v2, so no pointer file remains.)
10. **Refusals at startup open a new conversation** rather than failing the session. Macroscope then never faces a session that dies on start because of an unreadable conversation.
11. **Every notice is recorded**, slash-command output included: "the complete record". The alternative is to record only notices about the model's work. The replay would be quieter, but there'd be a rule to maintain.
12. **No fsync per entry**: once per turn, per shell run and per segment. The torn-line rule covers the rest.
13. **Replay on switch and request, "more" and live entries are additions at protocol 2**, each a new type (`history-begin`, `entry`, inbound `replay` and `replay-more`) named in `hello.features`. `history-begin` opens the bracket rather than a new end marker, so `history-done` ends every replay.

Questions settled at review:

1. **Where Claude Code's compaction summary comes from** is a phase 2 job for microclaude. Claude Code's session file stores it as a user message flagged `isCompactSummary`, right after the `compact_boundary`: check whether stream-json emits that message, or whether it must be read from `~/.claude/projects/<cwd>/<session>.jsonl`. If neither works, the `compaction` entry gets the summary `(Claude Code compacted its context; its summary was not available)`.
2. **Kept messages for microclaude:** `kept` stays 0. The new segment holds only the summary, so a replay after a Claude compaction starts there. Claude's own session doesn't need our kept copies (it resumes from its own store).
3. **Replay size:** capped by `[agent] replay-entries` and `[agent] replay-field-bytes` (see "Replay and the divider"), because SSH sessions are common.
4. **The "Resumed" notice** stays, and says how many entries were replayed and how many were left out.

Choices made when applying the review:

- `native` is left out of replayed entries: only a core reads it, and it can be large.
- `original_lengths` is keyed by JSON Pointer, so one shape covers `/content`, `/output` and strings nested in `/arguments`.
- The tail moves back to the assistant entry rather than forward past the turn, so it can run a few entries over `replay-entries`.
- The `compaction` entry gets no special case: past the entry cap it is left out, like any other.
- `history-done` is always sent at session start, even when nothing came before it, so a client can wait for it.
- The field cap applies only to tool output: `tool_result.content`, `shell.output`, and the strings inside `tool_call.arguments` (a change at the second review; the draft cut every string). The readable conversation (`user.text`, `assistant.text`, `compaction.summary`, `notice.text`) is never cut.

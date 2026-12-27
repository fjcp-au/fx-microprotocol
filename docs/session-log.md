# The session log's events

- **Covers:** `microprotocol_util::sessionlog`, which writes a session's events as lines of the suite's plain logs
- **Leaves to others:** the line, levels and files ([logging.md](logging.md)); the conversation record ([segment-format.md](segment-format.md)); the audit log ([audit-log.md](audit-log.md))


## The idea

- **No file of its own:** the session YAML is gone; events are log lines
- **A line:** `event: <kind> <fields as compact JSON>`, e.g. `2026-12-06T00:12:03.481+08:00 debug pid 4242 agent arch/comms sessionlog: event: tool-call {"tool":"read-file","id":"t17","bytes":212}`
- **The log layer** (`microprotocol-log`) adds the time, level, pid and agent; the target is `sessionlog`
- **With no log layer installed,** an event goes nowhere and `log` returns false


## The calls

- **`log(kind, fields) -> bool`:** a debug line
- **`log_at(level, kind, fields) -> bool`:** the same at `sessionlog::Level` (trace, debug, info, warning, error)
  - **The return value** is true when a log layer wants a line at that level
  - **`fields`** is an object; `null` is `{}`; any other value is written as `{"value": ...}`
- **`log_request(body) -> bool`:** one debug line per request: `request {"model":"...","messages":N,"bytes":N,"system":"<12 hex>","tools":"<12 hex>"}`
  - **The hashes** are the first 12 hex digits of a sha-256 of the `system` and `tools` values, so a broken prompt cache can be traced
  - **With no top-level `system`** (chat completions), `system` hashes the leading `system` and `developer` messages of `messages`; none leading, no `system` field
  - **A field the body lacks** is left out
  - **`request_summary(body)`** builds the fields without logging
- **Deprecated no-ops,** until the next major:
  - `set_log_file` remembers a path and writes nothing
  - `session_log_file` returns that path, or `session-log.yaml` in the state dir
  - `check_log` finds nothing
  - `HEADER` keeps its old value, though nothing writes it
  - **A caller** needs `#[allow(deprecated)]` under `-D warnings`
- **`log_request` skips its work** when debug is off, and returns false


## What a caller passes

- **Never contents:** what a human typed, what a model said, a tool's input or output; they are in the conversation
- **Never a turn's context:** it holds the place line
- **Never a secret or token:** each program reviews its call sites
- **Sizes, ids, hashes and names are fine**
- **Levels:** routine events at info, problems at warning or error, the rest at debug

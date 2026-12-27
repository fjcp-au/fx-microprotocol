# The context size in tokens, and its recommended maximum

- **Covers:** the `tokens` and `max_tokens` fields on the `prompt` gate request and the `context-status` event (item 075217, parent 004435).
- **Leaves to others:** the setting and the log line (miha), and the warning in a front end's row (macs).


## What

- **`tokens`:** the input size of the agent's last request, in tokens.
- **`max_tokens`:** the recommended maximum context per call, from the harness's setting.
- **Advice, never a cap:** a front end warns when `tokens` is above `max_tokens`; nothing is blocked.

```json
{"type": "prompt", "percent": 42, "provider": "claude-code", "conversation": "ui-split", "cache_expires_at": null, "tokens": 134000, "max_tokens": 100000}
{"type": "context-status", "percent": 38, "tokens": 134000, "max_tokens": 100000}
```


## The fields

- **Both are optional, on both messages,** unsigned integers, left out when none.
- **`prompt`:** the harness sends the two at a turn's end, with the other figures.
- **`context-status`:** the harness sends `tokens` only when a core has just reported a usage.
- **`tokens` of 0** is a figure: the context was emptied by a compaction or a clear.
- **A missing field** means no new figure: a front end keeps the last value it saw, as `context-status.md` says.
- **`estimate` and `overhead_tokens`:** defined in `docs/context-status.md`
- **Over means above:** `tokens` equal to `max_tokens` is no warning.
- **`max_tokens` of 0 or none:** no warning.


## Compatibility (`docs/wire-policy.md`)

- **Additive:** optional fields on existing messages: `tokens`, `max_tokens` and `estimate`.
- **An older reader** ignores them, and an older harness leaves them out.
- **Break sites:** a literal of `GateRequest::Prompt`, `Event::ContextStatus` or `core_wire::Status` without the fields; a `..` pattern is unaffected.
- **Who bumps:** miha to send them; scki and macs to show them.


## Fixtures

- `docs/protocol-catalog.jsonl`: both messages, with the fields.
- `tests/protocol_fixtures.rs`: round trips, with and without them.

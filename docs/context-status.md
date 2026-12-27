# The context percentage mid-turn


## What

Front ends got the context `percent` only in the `prompt` gate request, at a turn's end. The `context-status` event (`Event::ContextStatus`, harness to front ends) carries it as the core reports it, so the percentage moves during a turn (v1.103.0).

```json
{"type": "context-status", "percent": 37, "cache_expires_at": "2026-11-13T13:20:00Z"}
{"type": "context-status", "percent": 38}
```


## The fields

- **`percent`:** as the `prompt` frame's: how far the conversation is toward the compaction threshold. Optional
- **`cache_expires_at`:** as the `prompt` frame's (`docs/cache-countdown.md`): RFC 3339 in UTC. Optional; absent when the harness has none to give
- **`tokens` and `max_tokens`:** the context size and its recommended maximum, in tokens; optional (`docs/context-tokens.md`)
- **`estimate`:** true when `percent` and `tokens` are the harness's estimate of the starting context, sent before the first real call; left out when false
- **The `~`:** a front end shows it before the figure, and drops it when the next frame has no `estimate`
- **A frame with none of them** is valid and changes nothing
- **A front end keeps** the last value it saw of each field, and the next `prompt` frame overrides them


## When

- **The harness sends it** whenever the core reports a new status (the claude core sends a core `status` on each model call, micl 1.91.0), once per report, to every front end of the conversation
- **Never replayed:** a front end that attaches mid-turn shows the percentage from its next `context-status` or `prompt`
- **An estimate is sent** at an agent's start and after a clear or a compaction, before any real call; the same flag is on the `prompt` frame
- **The core's `status`** (`core_wire::Status`) gains two optional fields, left out when none:
  - `compacts_at`: the core's compaction threshold, in tokens, the denominator of its `percent`
  - `overhead_tokens`: what the core adds to every request beyond the system prompt and tools the harness gives it


## Compatibility (`docs/wire-policy.md`)

- **Additive:** a new event type, every field optional; `estimate`, `compacts_at` and `overhead_tokens` came later and are optional too
- **Break sites:** a literal of `core_wire::Status`, `Event::ContextStatus` or `GateRequest::Prompt` without the new fields
- **A front end that doesn't know it** decodes it as `Event::Unknown` and skips it; a decoder with an exhaustive `match` over `Event` must add an arm to build against this version
- **Who bumps:** miha to send it (and for its exhaustive match); maha, macs, isos and mics to show it


## Fixtures

`docs/protocol-catalog.jsonl` (`context-status`, with and without `cache_expires_at`), round-tripped by `tests/protocol_fixtures.rs`.

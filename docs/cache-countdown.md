# The prompt cache's expiry on the prompt frame


## What

Beside the context percentage, the `prompt` gate request (`GateRequest::Prompt`, harness to front ends) carries when the prompt cache expires, so a front end can show a countdown: whether replying now reads the history from the cache at a tenth of the price, or not (v1.92.0).

```json
{"type": "prompt", "percent": 42, "provider": "claude-code", "conversation": "ui-split", "cache_expires_at": "2026-11-13T13:20:00Z"}
```


## The field

- **`cache_expires_at`:** RFC 3339, in UTC (`Z`): the last API request the core made, plus the core's cache lifetime
- **Always sent;** `null` when no lifetime is known (a micro core provider with automatic caching and no stated lifetime, such as Fireworks or Z.ai; an `anthropic-messages` provider's is five minutes when unset): the front end shows nothing
- **Required on decode:** a `prompt` line without the key does not decode; `null` reads as `None`
- **Where the harness gets it:** its idle-compaction timer, restarted at every API request the core makes, with each core's cache lifetime (the claude core an hour, or five minutes on overage; the micro core its provider's `prompt-cache-ttl`); fx-microharness `docs/functional-design.md`, "Idle compaction". An idle compaction's own request restarts it like any other
- **The core wire is unchanged:** `core_wire::Status` (the core's `percent` and `resendable`) carries no expiry; the harness adds it


## Front ends

- **Tick locally** from the timestamp, each second; the harness sends a new prompt frame only at the next prompt
- **The look** (fx-agents-arch's backlog item `20261113125347-cache-countdown`): `42% · cache 4:12`; above ten minutes, `cache 52m`; under a minute, amber; once past, `cache cold`, dimmed; for `null`, nothing
- **The clock:** the countdown is the timestamp less the front end's own clock; a front end on another machine (FXIsoscope) trusts its clock to within a second or two


## Fixtures

- `docs/protocol-catalog.jsonl` has a prompt line with a timestamp and one with `null`; every recorded prompt line in `docs/fixtures/` carries `null`
- `tests/protocol_fixtures.rs` round-trips them, and checks that `null` is sent and that a line without the field decodes as `None`

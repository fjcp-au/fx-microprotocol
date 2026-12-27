# The harness-event line

How the harness gives an agent a note of its own, such as that it started or is shutting down. The serde type is `ui_events::Request::HarnessEvent`; the fixture is in `docs/protocol-catalog.jsonl`. The design is fx-agents-arch's `docs/2026-11-29-startup-shutdown-notes-design.md`. It leaves what the notes say to the harness.


## The line

Harness → MICA, on MICA's JSONL standard input:

```json
{"type":"harness-event","text":"FXMacroscope started at 2026-12-03 09:00:00+11:00, after a quit at 2026-12-03 08:59:10+11:00"}
```

- **`text`:** required; the bare note, written by the harness; the MICA shows it to the model as `[harness: TEXT]`
- **Valid at any time:** it gets no answer
- **Opt-in:** the harness sends it only to a MICA whose `hello` names the feature `harness-event` (`ui_events::HELLO_FEATURE_HARNESS_EVENT`)
- **An older MICA** skips the line, so nothing is lost but the note
- **Unlike `urgent-mail`:** it carries no ids and is no mail


## Compatibility (`docs/wire-policy.md`)

- **Additive:** a new inbound line and a new hello feature
- **A Rust decoder with an exhaustive `match` over `Request`** needs an arm: fx-microharness's inbound handling
- **Order:** this release first, then fx-microharness (the decoder and the feature), then the sender

# The restart-requested event

How MICA tells the macro harness it is restarting (`/restart [reason]`), so the harness relaunches it, instead of MICA re-executing itself. The serde types are in `crates/microprotocol/src/ui_events.rs`; the fixtures are in `docs/protocol-catalog.jsonl`. Since fx-microprotocol v1.104.0.


## The behaviour

- **Under a harness that offers it,** `/restart` saves the conversation, releases its lock, sends `restart-requested` as MICA's last event, and MICA exits with code 0. The harness relaunches the same kind of session, at the same location, on the same conversation
- **Everywhere else** (a terminal, microscope, a direct JSONL client, a harness that doesn't offer it), MICA re-executes itself, standalone, and carries on


## The harness opts in

The harness names `restart-requested` (`HARNESS_FEATURE_RESTART_REQUESTED`) in its `harness` line's `features` (docs/viewer-protocol.md, "The 'you're under a harness' line"):

```json
{"type":"harness","features":["viewer","restart-requested"],"version":"0.22.0"}
```

- **Why an opt-in, not just an event:** MICA exits after the event, so it must know a harness will relaunch it
- The check is `Request::harness_offers(HARNESS_FEATURE_RESTART_REQUESTED)`


## The event

MICA → harness, on MICA's JSONL stream (`ui_events::Event::RestartRequested`):

```json
{"type":"restart-requested","reason":"config changed"}
{"type":"restart-requested","reason":"reinstalled","mid_turn":true}
```

- **`reason`:** optional; absent, or a short free text given to `/restart`. A decoder that needs nothing from it ignores it
- **`mid_turn`:** optional, `true` when the `/restart` came from inside a turn (the model's own tool call, for example after installing a release): the agent was working, so the harness tells it so when it comes back (the carry-on `line`, origin `harness`, with miha's `[restart: …]` note). Left out when false and read as false when absent (since v5.17.0): an older MICA's event reads as not mid-turn, and the harness then goes by the session's last state
- It is MICA's last event: the conversation is saved and its lock released before it, and MICA exits right after
- A client that doesn't know it skips it, as it skips any unknown event; only a harness that offered the feature ever gets it


## The harness's side

This repo defines the event only; the harness's behaviour is fx-macroharness's to document. As agreed so far:

- **The old session** ends with reason `restarting`, on both `session-ending` and `session-ended`. A decoder that keeps unknown reasons (Swift `HarnessEndReason.other`) breaks nothing
- **The new session** carries a replacement hint (for example `replaced-by` on `session-ended`; the field is fx-macroharness's to settle), so a client can move its window, sidebar row and phone onto it


## Compatibility (`docs/wire-policy.md`)

- **Additive:** a new event type and a new feature name; `reason` and `mid_turn` are optional
- **A Rust decoder with an exhaustive `match` over `Event`** needs an arm to build against this version: miha's `from_wire` (`WireEvent::RestartRequested { .. } => return None`, beside `ConversationDeleted`)
- **Other decoders** skip it: mics' `draw` has a wildcard arm; maha decodes no `Event`; the Swift `MicroProtocol` reads an unknown type as `.unknown`

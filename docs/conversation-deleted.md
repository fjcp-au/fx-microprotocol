# The conversation-deleted event

How MICA tells the macro harness that its current conversation was deleted, so the harness ends the session instead of MICA carrying on with a fresh conversation. The serde types are in `crates/microprotocol/src/ui_events.rs`; the fixtures are in `docs/protocol-catalog.jsonl`. Since fx-microprotocol v1.76.0.


## The behaviour

- **Under a harness that offers it,** `/delete-convo` on the current conversation deletes it, sends `conversation-deleted` as MICA's last event, and MICA exits. The harness ends the session with an end reason of its own, and the front ends drop the session's row: no ended state, no Restart
- **Everywhere else** (a terminal, microscope, a direct JSONL client, a harness that doesn't offer it), MICA swaps in a fresh conversation and carries on
- Deleting a conversation that is not the current one changes nothing: no event, no exit


## The harness opts in

The harness names `conversation-deleted` (`HARNESS_FEATURE_CONVERSATION_DELETED`) in its `harness` line's `features` (docs/viewer-protocol.md, "The 'you're under a harness' line"):

```json
{"type":"harness","features":["viewer","conversation-deleted"],"version":"0.18.0"}
```

- **Why an opt-in, not just an event:** the event changes what MICA does, not only what it says: MICA exits only for a harness that ends the session in turn
- The check is `Request::harness_offers(HARNESS_FEATURE_CONVERSATION_DELETED)`


## The event

MICA → harness, on MICA's JSONL stream (`ui_events::Event::ConversationDeleted`):

```json
{"type":"conversation-deleted","conversation":"2026-11-11-101500+1100-scratch"}
```

- `conversation`: the deleted conversation's directory name under `$$/agents/` (`convos/` when no `agents/` exists), slug included (`2026-11-11-101500+1100-scratch` for a conversation renamed `scratch`). It equals `conversation-changed`'s `stamp` only for an unnamed conversation, whose directory name has no slug
- It is MICA's last event: MICA exits right after it, with exit code 0
- A client that doesn't know it skips it, as it skips any unknown event; only a harness that offered the feature ever gets it


## The harness's end reason

The `session-ended` reason the front ends see is the macro harness's to define (fx-macroharness's `docs/protocol.md`, its `EndReason`), not this repo's. The suggested name is `conversation-deleted`, on both `session-ending` and `session-ended`.

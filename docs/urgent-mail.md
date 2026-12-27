# The urgent-mail line

How the harness tells a working agent, in the middle of its turn, that urgent macromail has arrived. The serde type is `ui_events::Request::UrgentMail` (`crates/microprotocol/src/ui_events.rs`); the fixture is in `docs/protocol-catalog.jsonl`. The design behind it is fx-agents-arch's `docs/plans/2026-11-22-urgent-mail-design.md`. Since fx-microprotocol 5.12.0.


## The line

Harness → MICA, on MICA's JSONL standard input (`ui_events::Request::UrgentMail`):

```json
{"type":"urgent-mail","text":"[urgent mail from arch: \"Stop: rows 10-40 are taken\" (20261122050312-arch-mitp). Read it now (fx-macromail read --message 20261122050312-arch-mitp), then decide whether to change course before your next step.]","ids":["20261122050312-arch-mitp"]}
```

- **`text`:** required; the line the model reads, written by the harness: who sent it, its subject, its id, and what to do (read it now, before the next step). MICA shows it to the agent as is
- **`ids`:** the macromail ids the line covers; absent reads as none, and is written as `[]`. MICA uses them for the transcript notice and its log; it never opens the mail itself
- **Valid at any time:** mid-turn (a tool call running, or the provider streaming), and at a gate. It gets no answer
- **No opt-in:** it is not a `harness` feature. A MICA that doesn't know the line skips it, as it skips any inbound line it cannot decode, and the message stays unread mail that the end-of-turn nudge delivers as before


## What MICA does with it

As agreed in the design (the behaviour is fx-microharness's to document):

- **Inject after the next tool result:** the line's `text` is appended to the next tool result of the running turn, so the agent reads it with the result and decides whether to change course. Nothing running is stopped
- **One pending line:** a second line before delivery replaces the first, keeping both sets of `ids`
- **Turn end:** a line still pending when the turn ends is dropped; the mail is unread, so the usual nudge carries it
- **Seen by the human:** MICA emits a warning notice naming the ids, and logs it


## The harness's side

The harness decides when to send. As agreed in the design (fx-macroharness's to document):

- **Only to an agent that is working:** an idle agent, at its prompt, gets the normal nudge, which already starts a turn
- **Rate limit:** at most one interjection per session in 2 minutes; ids already sent are never sent again


## Compatibility (`docs/wire-policy.md`)

- **Additive:** a new inbound line type; nothing changes for a client that never sends it, and a MICA that doesn't know it skips it
- **A Rust decoder with an exhaustive `match` over `Request`** needs an arm to build against this version: fx-microharness's inbound handling (and any other that matches every variant); the harness builds the line with the shared type
- **Order:** this release first, then fx-microharness (the decoder), then fx-macroharness (the sender)

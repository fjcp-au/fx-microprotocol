# The read-pass answer on the approval gate

A harness that offers a read pass at a Chrome approval prompt tells the front end so on the `approve` request, and a front end answers `r` to take it. Additive within JSONL protocol 2: a client that knows neither the field nor the answer works as before.

What the pass is, and how the harness grants it, is in docs/technical-design.md ("The read pass", `read_pass_covers`); this page is the wire.


## On the wire

- **`GateRequest::Approve`:** an optional `read_pass_host` string, left out when none
  - **Absent:** `r` is not offered at this prompt; a client shows no read-pass control
  - **Present:** `r` is offered; the value names the host the pass would cover, the same host the harness's own notice names
  - **Present and empty:** `r` is offered with no host to name. The `chrome-tabs` prompt is one: `chrome-tabs` lists every tab and has no host, so its pass is per Chrome session. A client shows the control and leaves the host out of its label when the value is empty
  - **Opaque:** the harness decides the text (a host name for the host-bound tools, anything it likes otherwise); a client shows it and never parses or compares it
- **`GateReply::Decision`'s `answer`:** `r` is a valid answer, beside `y`, `5` and `n` (`microprotocol::ui_events::DECISION_READ_PASS`), and a `: comment` may ride it as on the others
  - **Meaning:** approve this call, and every read-only Chrome call on that host until the agent's session ends, a new conversation, a `chrome-close` or Chrome's session ending (the harness also ends it when the last tab closes)
  - **At a prompt whose `read_pass_host` is empty** (`chrome-tabs`): `r` covers later `chrome-tabs` calls only, no host. A host's pass also covers `chrome-tabs`
  - **Only when offered:** a client sends `r` only to an `approve` that carried `read_pass_host`; a harness that did not offer it reads `r` as it reads any other unknown answer (a decline)
  - **The answer stays the raw text:** `decision` carries a string, so no type changes; a relay that forwards the answer unread needs nothing

```json
{"type":"approve","command":"chrome-read-unsandboxed: https://docs.rs/serde","detail":"{\"host\": \"docs.rs\"}","read_pass_host":"docs.rs"}
{"type":"approve","command":"chrome-tabs-unsandboxed","detail":"{}","read_pass_host":""}
{"type":"decision","answer":"r"}
```


## A client that has not moved

- **Ignores the field:** it shows its fixed buttons (`y`, `5`, `n`), and the human cannot take the pass; the call is approved or declined as always
- **A relay that re-encodes the request:** it must keep `read_pass_host`, or the clients behind it never see it; one that forwards the line as it is (as fx-macroharness does, adding `ask`) needs nothing
- **`decide` (fx-macroharness):** takes `approve` and `deny` (sending `y` and `n`) and, once the harness has moved, the word `read-pass`, which sends MICA `r`; it refuses `read-pass` when the approval did not offer it. A watcher attached to the session may also answer `r` as a raw `decision` line. fx-scopekit carries the word as `HarnessDecision.readPass`


## Before this release

- The terminal UI alone could answer `r`, since the request said nothing of it

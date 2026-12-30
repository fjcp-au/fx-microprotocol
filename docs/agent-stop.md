# Stopping an agent after its current tool call

Since v7.1.0. The design is fx-agents-arch's `docs/2026-11-29-agent-states-design.md`.

This covers the `stop` summary field and the `stop-after-turn` and `carry-on` requests.

It leaves to others what the macro harness does with a stop (the book, mail, the pacer) and how a front end draws it.


## The idea

- **A stop takes effect after the agent's current tool call ends,** not at the end of its turn (see "Reaching a running agent")
- **A stopped agent takes no more lines** until a `carry-on`, or a line the human types
- **Not a new state:** `AgentState` is unchanged, so an older app shows a stopped agent as idle
- **The summary says so:** a `stop` field, absent when there is none


## The `stop` field

- **Where:** `agents::SummaryFields::stop` (the session summary) and `agents::AgentEntry::stop` (the `agents` answer)
- **Shape:** `{ "state": "pending" | "stopped", "by": "...", "at": "..." }`
  - `pending`: asked, and the turn is still running
  - `stopped`: the turn has ended
  - `by`: the human's marker (`agents::STARTER_FELIX`), or the starter's form `<address>/<stamp>`
  - `at`: when it was asked, as `2026-11-29 15:04:05+11:00`
  - `cause` (since 093432): `red-alert` for a stop a Red Alert made, left out when empty; "let all go" lifts only those ([red-alert.md](red-alert.md))
- **Left out** when there is no stop
- **Lenient:** a `state` this build doesn't know reads as `other`; a missing `by` or `at` reads as empty


## The requests

```
client ──  {type: "stop-after-turn", agent}  ──▶  macro harness
MICA   ──  ui {type: "stop-after-turn", req, agent}  ──▶  macro harness  ──▶  MICA {type: "stop-answer", req, ok, detail?}
```

- **`stop-after-turn { agent }`:** stop `agent` (`CODE/NAME`) once its turn ends
- **`carry-on { agent }`:** lift the stop
- **Two forms, as `pacing-set`:**
  - a client's line (`agents::StopAfterTurn`, `agents::CarryOn`) has no answer: the new `stop` follows in the summary
  - a MICA's (`ui_events::Event::StopAfterTurn`, `Event::CarryOn`) carries a `req` and is answered with `ui_events::Request::StopAnswer { req, ok, detail }`
- **A refused client line is silent:** one for an unknown agent, or one not allowed, changes nothing, so no `stop` appears in the summary; maha logs it
- **`detail`:** a line for the model saying why nothing changed; left out when empty
- **Feature:** `agents::HARNESS_FEATURE_AGENT_STOP` (`agent-stop`), offered in the `harness` line; a MICA that was not offered it offers no stop tools
- **`stop-agent` is not extended:** it stays maha's own


## Who may, and who is `by`

- **`by` comes from the requesting session,** never from a request field
- **The human's front end** may do either request
- **An agent's request** (through miha) may stop any agent, and carry on only one whose `by` is its own
- **A stop asked of an already stopped agent** is `ok` and keeps the first `by` and `at`
- **Only the macro harness writes `stop-answer`,** as it writes `pacing-answer`


## Lifted by

- **A stop is lifted by:**
  - `carry-on`, from the human, or from the agent that set it
  - a line the human types to the agent
  - a Start, Restart or Wake that the human confirms (the front end marks the request, `lift_stop`)
- **Without that mark,** mail, the resume queue and an agent's own `start-agent` still respect the stop
- **A confirmed Start, Restart or Wake** comes with a warning first that names the stopper and the time
- **The stopper is told:** when the human lifts a stop that an agent set, by any route above, the harness sends that agent a `harness-event` note
  - it is shown at the agent's next tool result or turn, even when it is not running now
  - the note says what the human did and when the stop was set
  - it starts no turn
  - a note owed for more than 7 days is dropped; the audit still has the lift
- **The human's own stop** is lifted with no warning and no note


## Reaching a running agent

```
macro harness  ──  {type: "stop-pending", by, at, active}  ──▶  MICA
```

- **`stop-pending { by, at, active }`:** `active: true` says a stop is pending; `active: false` withdraws it
  - a carry-on, or the stop reaching `stopped`, withdraws it
  - `by` and `at` are the `stop` field's
- **Opt-in:** sent only to a MICA whose `hello` names `stop-pending` (`ui_events::HELLO_FEATURE_STOP_PENDING`); no answer
- **A pending MICA** starts no further tool call and answers each with "not run: stopped by X at T"
  - a call already running finishes and keeps its result
  - the agent sees the refusal and reports the stop
- **Sent again** when the session reconnects while the stop is pending
- **An older MICA** skips the line and ends the stopped turn at its end, as before


## Older readers

- **An older app** ignores `stop` and shows the agent as idle
- **An older MICA** never sends the requests and skips `stop-answer`
- **An older harness** never offers `agent-stop`


## Fixtures

- The `stop-after-turn`, `carry-on`, `stop-answer` and `stop-pending` lines of `docs/protocol-catalog.jsonl`
- The tests in `agents.rs`

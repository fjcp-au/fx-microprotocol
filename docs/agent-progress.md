# An agent's own progress

How an agent shows its progress beside its name in a viewer (FXMacroscope, FXIsoscope): the `agent-progress` event from MICA, and the `progress` field of the agent's session summary from the harness. The serde types are `agents::AgentProgress` and `ui_events::Event::AgentProgress`; the fixtures are in `docs/protocol-catalog.jsonl`. The design behind it is fx-agents-arch's `docs/plans/2026-11-22-agent-progress-design.md`. Since fx-microprotocol 5.13.0.


## The idea

- **The agent sets it:** its `set-progress` tool (fx-microharness) takes `done`, `total`, `label` or `clear`; MICA keeps the value in the conversation and sends the event
- **The harness carries it:** it keeps the event as a last value, as for `cwd-changed`, and puts the object in the agent's session summary as `progress`
- **A viewer draws it:** a still bar beside the agent's name, from `fraction()`, with `label` as text; no animation


## The type

`agents::AgentProgress`:

| Field   | Type   | Meaning                                                                                                |
| ------- | ------ | ------------------------------------------------------------------------------------------------------ |
| `done`  | number | the steps finished; required                                                                           |
| `total` | number | the steps in all (it may grow); absent for a step that can't be counted: a label only, and no bar      |
| `label` | string | what is being counted, one line, at most `LABEL_MAX` (60) characters; omitted when empty               |
| `at`    | string | when it was last set, `2026-11-22 13:20:00+08:00`, the local offset, as `started` is written; required |

- **`fraction()`:** `done / total`, clamped to 1; none without a `total`, or with a `total` of 0
- **`finished()`:** `done` has reached a `total` of 1 or more; never without a `total`
- **MICA's checks** (the setting side, not the wire's): `total` is at least 1 when given, `done` is not above `total`, and a label is trimmed, one line and cut at `LABEL_MAX`. A reader tolerates what it gets: it never refuses a value for breaking them


## The event

MICA → harness (and any client of its JSONL stream), `ui_events::Event::AgentProgress`, tag `agent-progress`:

```json
{"type":"agent-progress","progress":{"done":3,"total":7,"label":"tests","at":"2026-11-22 13:20:00+08:00"}}
```

Cleared:

```json
{"type":"agent-progress"}
```

- **A last-value event:** sent at every session start and switch (after `cwd-changed`) and on every change. The newest one is the current state
- **Absent `progress` means none:** the agent cleared it, or the conversation switched to one without. A reader that keeps the last value replaces it with none; an explicit `null` reads the same
- **Not an opt-in:** any client of the stream gets it; one that doesn't know the type skips it, as it skips any unknown event


## The session summary

The harness's session summary for an agent (folder or file) gains `progress`: the same object as the event's, as MICA sent it, **omitted when none**. A reader of summaries ignores a field it doesn't know, so an older client is unaffected. The harness needs no decoded type to carry it, and a client decodes it as `AgentProgress` (a viewer draws it dimmed once `at` is old: that is the viewer's rule, not the wire's).


## The rules around it

As agreed in the design (the behaviour is fx-microharness's, and the drawing the viewers', to document):

- **Spans turns and restarts:** the value is kept with the conversation, so a plan that waits on mail keeps its bar, and a restart or resume announces it again
- **Cleared at the turn's end** when `finished()`, so a finished bar doesn't linger
- **Stale values:** MICA drops a stored one older than 24 hours when the conversation starts or is switched to; a viewer dims one whose `at` is 30 minutes old
- **Per conversation:** a switch announces the new conversation's value, or none


## Compatibility (`docs/wire-policy.md`)

- **Additive:** a new event type, a new type, and a new optional summary field; nothing changes for a client that never reads them
- **A Rust decoder with an exhaustive `match` over `Event`** needs an arm to build against this version: fx-microharness's `from_wire` (it draws nothing in the terminal UI)
- **Other decoders** skip it: mics's `draw` has a wildcard arm, the harness decodes no `Event`, and the Swift `MicroProtocol` reads an unknown type as `.unknown`
- **Order:** this release first, then fx-microharness (the tool and the event), then fx-macroharness (the summary field), then the viewers

# Agent flags: starred and stay-awake

The flags an agent carries in its `meta.json`, and how a viewer (FXMacroscope, FXIsoscope) learns of them: the `meta-changed` event from MICA, and the `starred` and `stay_awake` fields of the agent's summaries. **Starred** is below; **stay-awake** (since 6.12.0) follows it, under "Stay-awake". The serde types are `ui_events::Event::MetaChanged` and `agents::SummaryFields::starred`; the fixtures are in `docs/protocol-catalog.jsonl`. The design behind it is fx-agents-arch's backlog item `20261124063355-star-agents`. Since fx-microprotocol 6.5.0.


## The idea

- **The agent is starred in the agent:** `/star` and `/unstar` (fx-microharness) run in the agent, as `/rename-agent` does; a front end sends them as a line
- **The harnesses hold it:** fx-microharness writes `starred: true` into the conversation's `meta.json` on `/star` and `/unstar`, and sends `meta-changed`; fx-macroharness applies the event to the live summary and reads `meta.json` for the inactive agents' listing. Absent means not starred, and `false` is never written
- **The front end draws it:** it sorts starred agents first, and shows a star on the row


## The event

MICA → harness (and any client of its JSONL stream), `ui_events::Event::MetaChanged`, tag `meta-changed`:

```json
{"type":"meta-changed","starred":true,"stay_awake":false}
```

- **The whole state, every time:** the event carries every field MICA has (`starred` and, since 6.12.0, `stay_awake`), so the latest event is the whole state: idempotent, and an event missed is healed by the next. A field added later joins every send. The fields stay optional only so that a MICA older than a field still parses: a reader treats an absent field as unknown, and leaves it as it is
- **`false` is written here,** as the star taken off: it is the one place `false` appears. fx-microharness removes `starred` from `meta.json`, and fx-macroharness from the summary, as the summaries never carry `false`
- **Sent on every change,** and at every session start and switch, always with `"starred":false` for a conversation not starred, so a switch clears the star of the conversation left
- **Not an opt-in:** any client of the stream gets it; one that doesn't know the type skips it, as it skips any unknown event
- **The agent's name is not in it:** a rename already has its own path (`rename-agent`, `agent-renamed`, then `conversation-changed`, docs/rename-agent.md), and `meta.json` moves with the conversation's directory, so a star goes with the agent. A name can join the event later as one more optional field


## Where `starred` is carried

`starred` is optional, **sent only when true**, and never `false`; a reader that doesn't know it ignores it, and a summary without it reads as not starred.

| Where                                                                 | Whose type                                                                                                                                                    |
| --------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| the session summary of a folder agent                                 | `agents::SummaryFields::starred` (here)                                                                                                                       |
| a file agent's summary, under `agent_summary` (docs/file-sessions.md) | the same `SummaryFields`: the file session's summary holds the agent's fields there                                                                           |
| the entry listing an inactive agent, in the `conversations` reply     | fx-macroharness's own (or microharness-convos'), `ConversationInfo`; not in this crate. It reads `starred` from `meta.json`, as it reads `starter` and `role` |

- **`meta.json`** is the harness's file, written by fx-microharness: this crate defines no type for it
- **fx-macroharness consumes `meta-changed`:** it applies it to the agent's summary (`true` sets `starred`, `false` takes it out) and does not forward it, nor keep it as a last value for a late watcher, which learns of the star from the summary alone, so a viewer never needs the event. It reads the latest event as the whole state; a field it lacks (a MICA older than the field) is left as it is


## Compatibility (`docs/wire-policy.md`)

- **Additive:** a new event type and a new optional summary field; nothing changes for a client that never reads them
- **A Rust program with an exhaustive `match` over `Event`** needs an arm to build against this version: fx-microharness's `from_wire`
- **A literal of `SummaryFields` that lists its fields** needs `starred` (or `..Default::default()`)
- **An older harness** skips the event: the star is saved (MICA writes `meta.json` itself), but the viewers do not see it until that harness next reads `meta.json`, and nothing else changes. No `harness` hello feature is needed for safety, as one was for `shell-labels`: that dropped a `label` silently and refused a shell name, where this only skips an event. If MICA should tell the human that its harness can't keep a star, a feature (say `meta-changed`) would offer that, and it is one constant to add later
- **Older readers of a summary** ignore `starred`, so an older viewer shows no star and sorts as before
- **Order:** this release first, then fx-microharness (the commands, the event, `meta.json`), then fx-macroharness (the summary and listing fields), then the viewers (macs, isos, scki)


## Stay-awake

Since fx-microprotocol 6.12.0. An agent that stays awake is not put to sleep: neither by the human's Sleep control nor by blank Enters past MICA's threshold. The design is fx-agents-arch's `docs/2026-11-27-asleep-design.md` (backlog item `20261122072042`).

- **Shown as asleep:** the wire's `away` activity and `paused` state, and the `pause`, `unpause` and `label {paused}` lines keep their names (docs/pause.md); only the word a front end shows changes, to *asleep*
- **Set in the agent:** `/stay-awake` and `/allow-sleep` (fx-microharness) run in the agent, as `/star` and `/unstar` do
- **Kept in `meta.json`:** `"stay-awake": true`, written by fx-microharness; absent means not set, and `false` is never written. It moves with the conversation on a rename
- **The event carries it:** `meta-changed` has `stay_awake` (`ui_events::Event::MetaChanged`), sent on every send, `false` included, so a switch clears the flag of the conversation left; a field an older MICA lacks is absent, and a reader leaves it as it is
- **The summary carries it:** `agents::SummaryFields::stay_awake`, **sent only when true**, never `false`; a summary without it reads as not set. A file agent carries it under `agent_summary`, as it carries `starred`. The `conversations` listing of inactive agents carries it too: `ConversationInfo::stay_awake`, beside `starred`, sent only when true (fx-macroharness adds it)
- **`hello` feature `stay-awake`** (`ui_events::HELLO_FEATURE_STAY_AWAKE`): a MICA that names it keeps the flag. fx-macroharness then sets `can_stay_awake` in the summary (its own field, not defined here), and a front end offers the control only for such an agent
- **fx-macroharness refuses `pause` for an agent with the flag set,** and the resume queue keeps its "Pause" (docs/resume-queue.md)
- **Compatibility:** additive, as the section above says: a literal of `SummaryFields` that lists its fields needs `stay_awake` (or `..Default::default()`), and a `match` on `Event::MetaChanged { .. }` that names its fields needs `stay_awake`; an older reader ignores the field

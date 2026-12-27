# The pause reply

A front end can tell MICA to go away at its prompt, as a blank Enter past its threshold would. Added in v1.109.0; additive within JSONL protocol 2.

**Shown as asleep** (since v6.12.0): the wire keeps its tokens (`away`, `paused`, `pause`, `unpause`, `label {paused}`), and a front end shows them as *asleep* and *Sleep*. An agent that has the stay-awake flag is not put to sleep (docs/star-agents.md, "Stay-awake").


## The reply

```json
{"type":"pause"}
```

- **`GateReply::Pause`:** an answer to the `prompt` gate only; a front end sends it nowhere else, and what MICA does with it at another gate is not defined
- **What MICA does:** the same as when its blank-Enter threshold passes: it re-emits `title` with `activity: "away"` and the `prompt` gate again, and does not resend a failed turn
- **No other state:** it files nothing into the conversation record and starts no turn
- **Who sends it:** a front end's own control, or a harness for a client that asked (maha's wire carries it as an input payload, like `line`)


## Knowing a MICA accepts it

- **`hello` feature `pause`:** `ui_events::HELLO_FEATURE_PAUSE`, in the `features` list of MICA's `hello`
- **Offer the control only then:** a front end shows its pause control only for a MICA that named it, and a harness never forwards `pause` to one that did not (an older MICA fails to decode the line)
- **No protocol bump:** the feature is the announcement, as for `editor-context`


## The unpause reply

A front end can bring a MICA back from `away`: a pause, or blank Enters past its threshold. Added in v5.17.0; additive within JSONL protocol 2.

```json
{"type":"unpause"}
```

- **`GateReply::Unpause`:** an answer to the `prompt` gate only, as `pause` is
- **What MICA does:** it leaves `away`: it zeroes its blank-Enter count and re-emits `title` with `activity: "idle"` and the `prompt` gate again. It files nothing into the conversation record, starts no turn and resends nothing
- **A no-op when MICA is not away:** the same re-emitted `title` and prompt, and nothing else; a front end that races a line against it is harmless (both leave `away`, and a turn just starts)
- **Who sends it:** a front end's own control, or a harness for a client that asked (maha's wire carries it as an input payload, like `pause`)
- **`hello` feature `unpause`:** `ui_events::HELLO_FEATURE_UNPAUSE`, in the `features` list of MICA's `hello`; a front end offers Unpause only for a MICA that named it, and a harness never forwards `unpause` to one that did not (an older MICA fails to decode the line): so a running agent on an older MICA keeps its Unpause item greyed until it restarts
- **No protocol bump**, as for `pause`

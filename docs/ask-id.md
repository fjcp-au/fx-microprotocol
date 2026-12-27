# The ask id on the gates

A harness that shows a session to watchers can name each approval and question by an id, so a watcher answers by it (`decide {session, ask, decision}` in maha's protocol). Added in v1.109.0; additive within JSONL protocol 2.


## On the wire

- **`GateRequest::Approve` and `GateRequest::Reply`:** an optional `ask` string, left out when none
- **Opaque:** the harness's serial of the gate, unique within the session, never repeated; a client compares it for equality and sends it back as it is
- **MICA never sets it:** it does not know the harness's serial; the harness that forwards the gate to watchers stamps it, so the line a watcher sees is MICA's with `ask` added
- **A gate and its id:** the harness gives every copy of one gate that it forwards the same `ask`, the one its push announces it with (`fx.ask`)

```json
{"type":"approve","command":"run-shell-unsandboxed: brew upgrade","detail":"{\"command\": \"brew upgrade\", \"timeout\": 600}","ask":"1794481363814"}
{"type":"reply","request":"Which branch should I base this on?","ask":"1794481363815"}
```

- **`prompt` and `shell` gates:** no `ask`: they are not asks of the human in maha's sense (a prompt is the idle state)


## The call's id on the approval gate (since v5.19.0)

- **`GateRequest::Approve`** has an optional `call_id`, left out when none: the model's id of the tool call being approved, the same string as the `call_id` of its `tool_call` entry and of its `tool-call` audit entry
- **MICA fills it** from the call it gates; an older MICA never sends it, and a harness copes with its absence
- **A harness that logs the approval** (maha's `approval` and `notification` `asked` entries, docs/audit-log.md) copies it onto them, so a view joins an approval to its call exactly, and the guess of "the next `tool-call` of the same conversation and tool" goes
- **Opaque,** like `ask`: compared for equality, never parsed

```json
{"type":"approve","command":"git-push: origin main","detail":"{}","ask":"1794481363816","call_id":"toolu_01b"}
```

- A Rust program that matches `GateRequest::Approve { .. }` without `..` needs the new field when it moves its pin


## Before this release

- The id existed only in maha's push payloads (`fx.ask`) and in its `decide`; the gate lines a watcher saw carried none, so a watcher that saw the gate on screen had no id to answer by

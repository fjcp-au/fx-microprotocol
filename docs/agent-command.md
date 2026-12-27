# Sending an agent a slash command

Not yet released. The design is fx-agents-arch's `docs/2026-12-06-agent-slash-commands-design.md`.

This covers the `agent-command` request, its answer, `by` on a `line`, and the two features.

It leaves to others how the macro harness holds and orders the lines, and how a harness runs and shows one.


## The idea

- **One agent asks the macro harness to send other agents a command:** `/provider`, `/model` or `/tier`
- **The target's harness runs it** as a slash command; its AI never sees it
- **Only those three:** the command is a typed enum, so no other text reaches a harness this way
- **`/emergency-on` and `/emergency-off`** keep their own route (docs/emergency-provider.md)


## The request and the answer

```
MICA ── {type: "agent-command", req, agents, command: {kind, name}} ──▶ macro harness ──▶ MICA {type: "agent-command-result", req, results, detail?}
```

- **`agents::Command`:** `{kind: provider | model | tier, name}`
  - `name` is a provider, model or tier name, or `default` (`agents::COMMAND_DEFAULT`)
  - `Command::line()` makes the line, `/provider NAME`; `None` for an unknown kind, or a name that is not one word of visible ASCII
- **`ui_events::Event::AgentCommand { req, agents, command }`:**
  - `agents` are `CODE/NAME`, or `NAME` in the asker's microspace; there is no `all`
  - the asker is the MICA's own session, never a field
- **`ui_events::Request::AgentCommandResult { req, results, detail? }`:**
  - one `agents::CommandResult { agent, outcome, detail? }` per agent, in order
  - `detail` on the whole is a line for a request refused as a whole (no agent named, the asker named, a kind not allowed)
- **`agents::CommandOutcome`:**
  - `sent`: the line is held for the agent's next prompt
  - `not-active`: no session runs it; nothing is sent
  - `not-here`: another macro harness holds it
  - `too-old`: its harness doesn't offer `agent-command-target`; nothing is sent
  - `refused`: `detail` says why
  - a word this build doesn't know reads as `other`
- **Only the macro harness writes the answer,** and it refuses a request from a watcher or a connection with no MICA session


## `by` on the line

- **`GateReply::Line` gains an optional `by`:** the asker's `CODE/STAMP`, set by the macro harness from the session, never taken from the request
- **With origin `harness`;** left out when absent
- **The resume note is the first `harness` line without `by`:** a sent command never counts as it (docs/line-origin.md)
- **The target's harness shows it** in a notice before it runs the command (miha's)
- **An older MICA ignores it:** the types don't deny unknown fields


## The features

- **`agents::HARNESS_FEATURE_AGENT_COMMAND` (`agent-command`):** the macro harness offers it in the `harness` line; a MICA that was not offered it offers no tool to send a command
- **`agents::HARNESS_FEATURE_AGENT_COMMAND_TARGET` (`agent-command-target`):** a MICA offers it in the `features` of its `hello`, from the release whose holds let a sent command through; the macro harness sends a command only to an agent that offers it


## Older readers

- **An older macro harness** never offers `agent-command`, so no MICA sends the request
- **An older MICA** never offers `agent-command-target`: the answer is `too-old`


## Fixtures

- The `agent-command` and `agent-command-result` lines of `docs/protocol-catalog.jsonl`
- The tests in `agents.rs` and `tests/protocol_fixtures.rs`

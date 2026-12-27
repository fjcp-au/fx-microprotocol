# The switch-requested event

- **Covers:** how MICA tells its container it is switching to another agent (`/agent X`, `/agent-new`), so the container starts a new MICA on that agent
- **Types:** `crates/microprotocol/src/ui_events.rs`
- **Fixtures:** `docs/protocol-catalog.jsonl`
- **Since:** fx-microprotocol v8.11.0
- **The restart twin:** [restart-requested.md](restart-requested.md)


## The behaviour

- **Under a container that offers it,** the switch saves the conversation, releases its lock, sends `switch-requested` as MICA's last event, and MICA exits with code 0
- **The container starts a new MICA** on the agent named in the event: one MICA process runs one agent for its whole life
- **Everywhere else** (a direct JSONL client, an older container), MICA re-executes itself onto the target and carries on


## The container opts in

- **A container with a `harness` line** (the macro harness) names `switch-requested` (`HARNESS_FEATURE_SWITCH_REQUESTED`) in its `features`:

  ```json
  {"type":"harness","features":["viewer","switch-requested"],"version":"0.26.0"}
  ```

  - the check is `Request::harness_offers(HARNESS_FEATURE_SWITCH_REQUESTED)`
- **A container with no `harness` line** (microscope in a terminal) sets the environment variable `MICA_SWITCH_REQUESTED=1` (`SWITCH_REQUESTED_ENV`)
  - a `harness` line means a macro harness to MICA: it stops writing approvals to the audit log, and leaves a limited agent's resume to the harness
  - microscope does neither, so it must not send one
  - MICA reads and clears the variable at its start, so no shell inherits it
  - an older MICA ignores it
- **Why an opt-in:** MICA exits after the event, so it must know a container will start the next one


## The event

MICA → container, on MICA's JSONL stream (`ui_events::Event::SwitchRequested`):

```json
{"type":"switch-requested","agent":"2026-12-03-140112+0800"}
```

- **`agent`:** required, the stamp of the agent to start
  - an agent and its copy share a stamp, but MICA's checks refuse a copy before it asks
  - the new MICA resolves the stamp as at any start, to the agent itself
- **It is MICA's last event:** the conversation is saved and its lock released before it, and MICA exits right after
- **A client that doesn't know it** skips it, as it skips any unknown event; only a container that offered the feature ever gets it


## The container's side

- **This repo defines the event only;** the macro harness and microscope document what they do
- **As agreed so far:** the old session ends with reason `switching` and `replaced_by`; the new session starts on `agent` with no `--cwd`


## Compatibility (`docs/wire-policy.md`)

- **Additive:** a new event type, a new feature name and a new environment variable; no field of an existing frame changes
- **A Rust decoder with an exhaustive `match` over `Event`** needs an arm to build against this version: miha's `from_wire` (`WireEvent::SwitchRequested { .. } => return None`, beside `RestartRequested`)
- **Other decoders** skip it: microscope's `draw` has a wildcard arm; the macro harness decodes no `Event`; the Swift `MicroProtocol` reads an unknown type as `.unknown`

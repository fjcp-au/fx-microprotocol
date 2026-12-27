# Model tiers on the wire

The wire for fx-agents-arch's `docs/2026-11-27-model-tiers-design.md`: a tier is a name for how capable a model an agent needs, the same across providers (`large`, `small`, `tiny`, and any the user defines); an agent pins the tier and its provider decides which model that is. The tier tables, the resolution and the commands are fx-microharness's; this repo holds what crosses a process boundary or sits in a file other programs read. The serde types are in `crates/microprotocol/src/` (`ui_events.rs`, `agents.rs`); the fixtures are in `docs/protocol-catalog.jsonl`, and `tests/tiers_home_fixtures.rs` reads each new line with copies of the v6.7.0 types. Since fx-microprotocol v6.8.0, an addition under JSONL protocol 2: every field is optional, and nothing needs a `hello` feature.


## Where `tier` appears

| Where                                         | Field                          | Meaning                                                                                                                  |
| --------------------------------------------- | ------------------------------ | ------------------------------------------------------------------------------------------------------------------------ |
| `provider-changed` (MICA to the harness)      | `Event::ProviderChanged::tier` | the agent's resolved tier, when it runs one; shown after the label (`claude-code-opus · large`), never parsed            |
| `start-agent` (MICA to the harness)           | `Event::StartAgent::tier`      | the tier the new agent pins; MICA still sends `provider` and `model`, the pair it resolves now                           |
| the agent `start` payload (client to harness) | `agents::StartFields::tier`    | as above, for a client that starts an agent                                                                              |
| the session summary                           | `agents::SummaryFields::tier`  | the agent's resolved tier, as `provider-changed` has it; omitted when it pins none                                       |
| the `agents` reply                            | `agents::AgentEntry::tier`     | the tier the agent pins, shown after `provider` by `list-agents` (`claude-code/opus (large)`); omitted when it pins none |

- **A name, not an enum:** a tier is any slug the config defines, so every reader passes the string through and shows or skips one it doesn't know
- **Absent means none:** an agent that pins a provider or a shorthand has no tier, and the key is left out; so is it from a MICA or harness older than the tier


## `start-agent`: both, for older harnesses

- **MICA sends the `tier` and the pair:** the `provider` and `model` stay required on the line, filled with what the tier resolves to now
- **A harness that knows `tier`** passes `--tier` to the new agent and drops the `provider` and `model`, so the agent pins only the tier and follows a later switch of the default provider
- **An older harness** ignores `tier`, pins the pair, and the agent runs as it did (fixture test: `start_agent_carries_the_tier_beside_the_pair_and_the_home`)
- **The tool the model sees** may leave `provider` and `model` out when it gives a `tier`: that is MICA's to resolve, not a wire change


## In `meta.json`

The conversation's `meta.json` (`"format":"mica-conversation-meta"`, [segment-format.md](segment-format.md)) gains two optional keys, written by fx-microharness; the version stays 2:

```json
{"format":"mica-conversation-meta","version":2,"core":"claude","last-active":"2026-11-27T10:00:00+08:00","tier":"large","pin-migrated":true}
```

- **`tier`:** the agent's tier pin, beside `provider` and `model`. Absent means no tier pin (the chain's tier applies). A reader that doesn't know it ignores it
- **`pin-migrated`:** `true` once the agent's old shorthand pin was turned into a tier pin at its first start on a MICA that knows tiers, so a later `/provider claude-code-opus` by hand is never undone. Absent means not yet migrated; `false` is never written
- **Who reads them:** fx-microharness; fx-macroharness ignores `pin-migrated`, and reads `tier` only as the fallback below
- **The summary's `tier` and the file's:** `meta.json`'s `tier` is the *pin*; the summary's is the *resolved* tier. fx-macroharness takes the summary's `tier` from the latest `provider-changed` (so an agent that pins none but runs the chain's `[inference] tier` still shows it). Only an inactive agent, which has sent none, falls back to `meta.json`'s pin, and the value is then the pin
- **`AgentEntry::tier` is the pin,** as in the table, and differs from the summary's on purpose: a reader (fx-macroharness, the shared Swift package) must not treat them as one field


## Who decodes what

- **`provider-changed.tier`:** fx-macroharness (keeps it for the summary), the shared Swift package and the apps read it; the terminal front end of fx-microharness skips it. Every Swift decoder here reads fields by name and ignores keys it doesn't know, so FXIsoscope needs no change
- **`start-agent.tier`:** fx-macroharness only (it passes `--tier`); an older one ignores the key
- **`SummaryFields::tier`, `StartFields::tier`, `AgentEntry::tier`:** the harness writes and the clients read; an older client ignores them


## Rust source breaks at the pin move

- **A literal or pattern naming every field** of `ui_events::Event::ProviderChanged` (add `tier`), `Event::StartAgent` (add `tier` and `home`), `agents::StartFields`, `SummaryFields` (add `tier` and `home`) or `AgentEntry` (add `tier`), or `..`

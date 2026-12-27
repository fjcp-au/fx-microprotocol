# An agent's home directory on the wire

The wire for fx-agents-arch's `docs/2026-11-27-agent-home-design.md`: every agent has a home, a directory it is taken back to, in the same form as the working directory (`cwd`: relative to the microspace root, confined to it, `.` the root). The return at the turn's end, `/home` and `MICA_HOME` are fx-microharness's and fx-microtoolbox's; this repo holds what crosses a process boundary or sits in a file other programs read. The serde types are in `crates/microprotocol/src/` (`ui_events.rs`, `agents.rs`); the fixtures are in `docs/protocol-catalog.jsonl`, and `tests/tiers_home_fixtures.rs` reads each new line with copies of the v6.7.0 types. Since fx-microprotocol v6.8.0, an addition under JSONL protocol 2: every field is optional, and nothing needs a `hello` feature. The working directory's own rules are in [working-directory.md](working-directory.md).

With the agent packages ([agent-packages.md](agent-packages.md)):

- **The home is the package's owner** (`locations::package_owner`): the folder the package sits in, or the folder above it when that one is named `agents`
- **`meta.json`'s `home` is no longer written:** a reader still ignores one
- **The `home` fields on the wire below stay:** a harness sends the owner in them
- **A new folder agent's package** is made in the home's `agents/` folder: see "Finding the packages" in [agent-packages.md](agent-packages.md)
- **A package made before** stays where it is, with the same home as before


## Where `home` appears

| Where                                         | Field                         | Meaning                                                                                                             |
| --------------------------------------------- | ----------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| `meta.json`                                   | `home`                        | the stored home; absent means the default (below)                                                                   |
| `cwd-changed` (MICA to the harness)           | `Event::CwdChanged::home`     | the agent's home, sent with every one, the default too, so a front end has both together                            |
| `start-agent` (MICA to the harness)           | `Event::StartAgent::home`     | the new agent's home, a directory of the target microspace; the agent starts there                                  |
| the agent `start` payload (client to harness) | `agents::StartFields::home`   | as above; the harness passes `--home` and validates it as it validates a `cwd` (inside the microspace, a directory) |
| the session summary                           | `agents::SummaryFields::home` | the agent's home, always sent (the default too), beside the `cwd` the summary has already                           |

- **The default:** `.` for a folder agent, and the file's directory for a file agent (today's rule: working-directory.md, "A file agent's home"). A harness sends the default in `cwd-changed` and the summary, so a client never works it out for itself
- **An explicit home stays put:** a file agent with a `home` set doesn't follow its file when the file moves; one without does, as before
- **Read leniently,** as `cwd` is (`workdir::or_root`): a value not in the form reads as absent, never as somewhere outside the microspace
- **Absent from a MICA or harness older than the home:** unknown, and a client falls back to what it did (the row at the `cwd`)


## In `meta.json`

```json
{"format":"mica-conversation-meta","version":2,"core":"claude","last-active":"2026-11-27T10:00:00+08:00","cwd":"docs","home":"tools/fx-x"}
```

- **`home`:** optional, in the form of `cwd`; written when the human or the agent sets it (`/home`, a launch's `--home`, a `start-agent`'s `home`), removed by `/home default`. The version stays 2: a version-2 reader that doesn't know it ignores it, and its absence has a meaning
- **It belongs to the conversation,** so it survives a restart, a resume and a switch


## Who decodes what

- **`cwd-changed.home`:** the shared Swift package (the row at home only, no ghost at `cwd`), fx-macroharness (keeps it for the summary); fx-microharness's terminal front end skips it. The Swift decoders read fields by name and ignore keys they don't know, so FXIsoscope needs no change to keep working
- **The row follows the state:** an agent's one row shows its state (sparkle, working, resuming and so on), and there is no separate ghost row at `cwd` any more
- **`start-agent.home` and `StartFields::home`:** fx-macroharness (passes `--home`); an older one ignores the key and the agent starts at the default
- **`SummaryFields::home`:** fx-macroharness writes it; the shared Swift package and the apps read it; an older client ignores it


## Rust source breaks at the pin move

- **A literal or pattern naming every field** of `ui_events::Event::CwdChanged` (add `home`), `Event::StartAgent` (add `tier` and `home`), `agents::StartFields` or `SummaryFields` (add `tier` and `home`), or `..`

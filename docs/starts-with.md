# What an agent will start with


This covers the wire types that say what an agent that isn't running will start with: `agents::StartsWith`, and the two top-level fields of an asleep file session's summary. It leaves out the resolution (the harness's `microharness-config` code resolves it, fx-microharness's) and how a front end draws the line (the apps').

The design is fx-agents-arch's `docs/2026-11-28-folder-file-agents-review.md`, "054643: the status line before an agent starts".


## The type

`agents::StartsWith` is what the agent's start resolves to today, by the config chain (the model pin, then the tier pin mapped by the provider, then the config's model and tier):

| key        | meaning                                                                                |
| ---------- | -------------------------------------------------------------------------------------- |
| `provider` | the provider, as `provider-changed`'s: `claude-code`, `anthropic`                      |
| `model`    | the model's name, as the provider knows it (`opus`)                                    |
| `tier`     | the tier it resolves to or pins (`large`); left out when there is none                 |
| `account`  | the Claude account it uses, by name only (docs/claude-accounts.md); left out when none |

- **Additive:** a key a newer build adds is ignored; a missing `provider` or `model` reads as empty, so a front end shows nothing it cannot say
- **A front end never resolves it:** it shows what it is sent; only the harness's config code maps a tier to a provider and a model
- **No context and no cache:** there is none until the agent runs, so the type carries none


## On a file session's summary

An editor or viewer session's summary (docs/file-sessions.md, "The harness protocol's additions") gains two top-level fields, `file_session::AsleepFields`, sent only while its `agent` is `asleep`:

- **`starts_with`:** what the agent will start with; with no conversation yet, from the microspace's defaults; left out when it cannot be resolved (a broken config, a `meta.json` that won't read), never the defaults in its place
- **`starred`:** the conversation is starred; sent only when true, as `agents::SummaryFields::starred` is (docs/star-agents.md)
- **Both from one read** of the conversation's `meta.json`, when the file session opens and again when its agent goes asleep (a stop, an exit)
- **Awake:** the live ones are under `agent_summary` (its `starred`, `tier`, and the status line); the harness sends no top-level `starts_with` or `starred` then
- **An orphan** gets neither: it starts on nothing

**On a `conversations` item** with no `session` (an inactive folder agent, an asleep file agent's conversation): `starts_with`, the same type; the item is the harness's own (docs/file-sessions.md).

A reader of the summary decodes `AsleepFields` from the summary object, which has other keys too (they are ignored).

An older harness sends neither field, and a reader reads that as nothing to show, as before.


## Fixtures and versions

- **Fixtures:** `docs/fixtures/starts-with.jsonl`, read by `crates/microprotocol/tests/starts_with_fixtures.rs`
- **Since 6.20.0:** the types are in the CHANGELOG's 6.20.0 section ("Agent packages, phase 2"), with who moves

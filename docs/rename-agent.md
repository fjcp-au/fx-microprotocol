# Renaming an agent

How an agent is renamed from a front end: a live one through MICA's inbound `rename-agent` request, an inactive one through the one-shot `fx-microharness --rename-agent TARGET NAME`. The serde types are `ui_events::Request::RenameAgent` and `ui_events::Event::AgentRenamed` (`crates/microprotocol/src/ui_events.rs`); the fixtures are in `docs/protocol-catalog.jsonl`. The design behind it is fx-agents-arch's `docs/plans/2026-11-22-rename-agent-design.md`. Since fx-microprotocol 5.15.0.


## The suite rule: per-agent state is keyed by the stamp

- **Anything stored per agent is keyed by its conversation's stamp** (`2026-11-22-125933+0800`), never by its directory name, which a rename changes
- **The name is a label only:** a rename appends `-{slug}` to the stamp (`2026-11-22-125933+0800-scratch`) and keeps the typed name in the conversation's `meta.json`; the stamp stays
- **Why it matters:** a program that kept a setting, a queue or a selection under the directory name loses it at the rename. Macromail is already keyed by stamp (`to-conversation`, the recipient, the starter), so a rename strands no mail
- **Check each repo against it:** a layout setting per agent, a resume memory, a pending queue, a nominee, a tree row or a selection are all stamp-keyed; the directory name is for display and for finding the files

`conversation-changed`'s `id` is the conversation's **short ID**, not its directory name: the slug a rename gives it (`ui-split`), or the time part of the stamp for an unnamed one (`101010`); it is empty when there is none to show, and it changes at a rename. Its `stamp` is the stamp, which never changes: key by `stamp`. The directory name is the stamp with the slug after it (`2026-10-17-101010+1100-ui-split`); never build a key from `id` alone, and treat `id` as a label to show.


## The two lines

- **A live agent** renames itself: the process that holds its lock is the only one allowed to touch its files. The harness sends the inbound `rename-agent` request to the agent's MICA, which renames, re-announces the conversation (`conversation-changed`, a new `id`, the same `stamp`) and answers `agent-renamed`
- **An inactive agent** is renamed by the one-shot `fx-microharness --rename-agent TARGET NAME`, run in its microspace, as `--delete-agent` is. The harness runs it; it never touches the store itself
- **A client** sends the harness one request for either case, and the harness picks the line

`rename-agent` renames the **current** conversation only: the one the MICA is running.


## The request

Harness → MICA, on MICA's JSONL standard input (`ui_events::Request::RenameAgent`):

```json
{"type":"rename-agent","req":"r1","name":"scratch"}
```

- **`req`:** required; the harness's own id for the request, echoed in the answer
- **`name`:** required; the new name, as `/rename-agent` takes it (MICA makes the slug)
- **Valid at any time,** and answered at once, whether MICA is idle at its prompt or in a turn
- **Opt-in by the `hello`:** MICA names `rename-agent` (`HELLO_FEATURE_RENAME_AGENT`) in its `hello` line's `features`; a harness sends the request only to a MICA that does. An older MICA skips the line as it skips any inbound line it cannot decode, and the request would never be answered


## The answer

MICA → harness (`ui_events::Event::AgentRenamed`):

```json
{"type":"agent-renamed","req":"r1","ok":true,"conversation":"2026-11-22-125933+0800-scratch"}
{"type":"agent-renamed","req":"r2","ok":true,"pending":true}
{"type":"agent-renamed","req":"r3","ok":false,"detail":"the name \"scratch\" is taken by another conversation"}
```

- **`req`:** the request's own
- **`ok`:** false means nothing was renamed
- **`pending`:** true (written only when true) means MICA is mid-turn and holds the rename until its next prompt, so the record and the core's files never move under a running turn. The answer comes at once, after the checks that can be made now; the rename itself is seen by the later `conversation-changed`. A failure at apply time (rare: the name was taken meanwhile) is a transcript notice only
- **`conversation`:** the new directory name, slug included; empty (and left out) while `pending`, and on a refusal
- **`detail`:** MICA's refusal text, for the person; empty (and left out) otherwise
- **A client that doesn't know the event** skips it, as it skips any unknown event


## The refusals

- **A slug another conversation has:** the name is taken in this microspace
- **An empty slug:** the name leaves nothing to make a slug from
- **A file agent:** it is named by its file, so it cannot be renamed
- **A conversation another live session holds:** the one-shot line only (the live line is its own session's); see the exit codes below

On a refusal `ok` is false and `detail` carries MICA's text.


## The one-shot

`fx-microharness --rename-agent TARGET NAME`, run in the agent's microspace:

- **`TARGET`:** the conversation's stamp or its directory name
- **On success:** prints the new directory name on standard output
- **On a refusal:** the text on standard error

| Exit code | Meaning                                                     |
| --------- | ----------------------------------------------------------- |
| 0         | renamed                                                     |
| 1         | refused (a name taken, an empty slug, no such conversation) |
| 3         | locked: another live session holds the conversation         |

- **Any other code** (2 is a usage error, a signal or a crash another) is a refusal: the caller treats it as refused and shows standard error, and never guesses
- **Why 3 is its own code:** the harness can tell "it went live meanwhile" and use the live line instead


## What a rename does to the rest

- **The stamp, the conversation's files and its mail are unchanged;** only the directory name and the label move
- **`MICA_AGENT`** in an agent's shells follows `conversation-changed`; a toolbox takes the agent's directory per call so a tool sees the new name after a live rename. `MICA_AGENT_TMP` does not change, as it is under the stamp
- **A transcript note** `[renamed to NAME]` is written, as `/rename-agent` writes it

# fx-microprotocol functional design

What this repo does for the programs of fx-agents, and what it promises them. How it is built is [technical-design.md](technical-design.md); each wire's own spec is the doc named beside it below.


## Purpose

- **One definition of each shared shape:** every line two programs of the suite exchange, every record more than one program reads, and every rule more than one program applies is defined here once, as Rust types and functions, so the programs cannot disagree about it
- **A library, not a program:** it has no binary to install and no data of its own; its users are the suite's Rust repos, which build against it
- **Shapes and rules, not behaviour:** it says what a line, a record or a rule is; the programs decide what to do with it (when to send, what to show, what to grant)


## Who uses it

- **The Rust repos of fx-agents pin it by tag** (`tag = "vX.Y.Z"`): fx-microharness (MICA), fx-macroharness, fx-microloop and fx-microclaude (the cores), fx-microtoolbox, fx-nanomcp and fx-microproxy
- **The Swift apps** (FXMacroscope, FXIsoscope) and their shared kit do not link it; they decode the same lines, from the specs and the fixture catalog here
- **A change reaches a program when its repo moves the pin:** each repo moves at its own pace, so at any moment the installed programs speak several releases of the wires at once, which is why the compatibility rules below exist


## What it provides


### The wires

Each protocol between the suite's programs, one JSON object per line:

- **MICA and a front end** (the terminal, the macro harness, the apps through it): the events, the human's gates and the requests (`ui_events`); a turn's `context` lines ([turn-context.md](turn-context.md)), a line's `origin` ([line-origin.md](line-origin.md)), the ask id ([ask-id.md](ask-id.md)), live tool output ([tool-output.md](tool-output.md)), the context percentage ([context-status.md](context-status.md)), the cache countdown ([cache-countdown.md](cache-countdown.md)), progress bars ([agent-progress.md](agent-progress.md)), renaming and starring ([rename-agent.md](rename-agent.md), [star-agents.md](star-agents.md)), urgent mail ([urgent-mail.md](urgent-mail.md)), harness notes ([harness-event.md](harness-event.md)), restarts ([restart-requested.md](restart-requested.md)), pausing ([pause.md](pause.md)), deletion ([conversation-deleted.md](conversation-deleted.md))
- **MICA and a core** (fx-microloop, fx-microclaude): [core-protocol.md](core-protocol.md); the resolved provider, model tiers ([model-tiers.md](model-tiers.md)) and Claude accounts ([claude-accounts.md](claude-accounts.md))
- **MICA and its toolbox, and MICA and its proxy:** the tool-request vocabulary, the toolbox's control lines, the MCP client's ([mcp-client.md](mcp-client.md)), the proxy's lines and network reports ([network-reports.md](network-reports.md))
- **The macro harness and its clients** (the apps, the phone): the session kinds beside a conversation: `editor` and `viewer` ([editor-protocol.md](editor-protocol.md), [viewer-protocol.md](viewer-protocol.md)), `resume` ([resume-queue.md](resume-queue.md)), `audit` ([audit-log.md](audit-log.md)) and browsing a disk ([browse.md](browse.md)); the session summary and starting agents ([agent-starting.md](agent-starting.md))
- **The suite's newer features, each with its own doc:** file sessions and re-pairing ([file-sessions.md](file-sessions.md)), a folder's shells ([shells.md](shells.md)), scratch microspaces ([scratch.md](scratch.md)), agent packages ([agent-packages.md](agent-packages.md)), an agent's home ([agent-home.md](agent-home.md)), what an agent will start with ([starts-with.md](starts-with.md)), workers ([workers.md](workers.md)), scheduled prompts ([scheduled-prompts.md](scheduled-prompts.md)), an agent's status ([agent-status.md](agent-status.md)), usage limits, spend and cold resume ([usage-limits.md](usage-limits.md), [limits.md](limits.md)), the human's place ([place.md](place.md)), pacing to the quota ([pacing.md](pacing.md)), the emergency provider and every Claude account's figures ([emergency-provider.md](emergency-provider.md)), a slash command one agent sends another ([agent-command.md](agent-command.md)), editor context ([editor-context.md](editor-context.md)), the read pass ([read-pass-answer.md](read-pass-answer.md)), reported scripts ([reported-scripts.md](reported-scripts.md)) and `read-file`'s arguments ([read-file.md](read-file.md))
- **Which text is Markdown:** [markdown.md](markdown.md) says which fields a front end renders and which it shows as written


### The records

- **The conversation record:** segment files, their entries, how entries become the model's messages, and which entries a replay sends ([segment-format.md](segment-format.md))
- **A conversation's working directory:** one relative form, in `meta.json` and on the wire ([working-directory.md](working-directory.md))
- **The audit log:** the hash-chained, append-only record of what agents did, and the rules for which entries are routine, notable or an alert ([audit-log.md](audit-log.md))
- **The session log's events:** `event: <kind> <fields>` lines in the programs' plain logs, with no contents; a request is one summary line ([session-log.md](session-log.md))
- **The data check:** each program's `--check-data` and its refusal to start on data it cannot read share one check per kind of file, so the two never disagree


### The sandbox's and the config's rules

- **The config files:** the four tiers of a microspace's and of a macrospace's config, their headers, their merge, the `$(name)` path roots and the `[toolbox.env]` rows
- **The sandbox rules:** the `[toolbox]` and `[harness]` rule chains (first match wins, no match is a deny), their ops, their checks and their wire form; `[toolbox.chrome]` and `[mcp]`
- **Curated scripts as tools:** front matter, the script tiers, the tool definition the model sees, and the check of a call against it, so the harness and the toolbox offer and accept the same tools
- **The shared helpers:** child spawning, the clock and its formats, the suite's folders, proxy selection, typo hints, Python-style messages and JSON errors


### Fixtures for the users' tests

- **The fixture catalog and files:** `docs/protocol-catalog.jsonl` and `docs/fixtures/` hold real lines and records; this repo's tests read them, so they cannot drift from the types, and a client's decoder (Rust or Swift) tests against the same lines
- **The testkit:** `microprotocol-testkit` gives the users' tests a throwaway microspace with a fake model, a pty driver, the golden tests' normaliser and the fixture config in tiers


## What it promises

- **The wires stay compatible** ([wire-policy.md](wire-policy.md)): a release never drops, renames or newly requires a field without staging; a new event, field or word is additive, and an older decoder skips it; an enum read from the wire has an `Other` arm, so a word a later release adds does not fail a line
- **Every release lists its wire changes** in [CHANGELOG.md](../CHANGELOG.md): what changed, which programs must rebuild, and which pins must move first (decoders before writers)
- **A Rust source break is said:** a new enum arm or struct field can break a consumer's `match` or literal at its next pin move, so the CHANGELOG names it
- **No migrations:** the crates read only the current format of what they parse; older data is the fresh-install path's to handle, not code here
- **Security is enforced elsewhere:** the rule types and their checks are here, but the harness and the toolbox enforce them; a check here fails closed (a rule key the wire does not know is refused, not dropped)


## Releases

- **A release is a tag** (`vX.Y.Z`), with no binaries and nothing to install
- **Semver:** a wire break or a removed public item is a major; a new shape a minor; a fix a patch
- **Before a wire change,** the agents of the repos that speak it are told, with the versions that are compatible
- **The tests run inside the sandbox,** apart from the few that cannot ([testing.md](testing.md)); a release passes the release gate first


## What it is not

- **Not a program:** no binary, no config of its own, no state on disk
- **Not the policy-maker:** which tool needs approval, what the pacer does, or when a front end shows a note is the programs' decision; this repo gives them one vocabulary for it
- **Not every wire of the suite:** macromail's message files are fx-macromail's, and the apps' own storage is theirs

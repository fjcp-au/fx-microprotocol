# The tool surface

Covers what the code of every repo shares about tools: the properties, the names, the `unsandboxed` parameter, the aliases, the agent lines and maha's allowed list.
It leaves the reasons and the order of work to the design in fx-agents-arch (`2026-11-28-tool-surface-design.md`, with its mapping and steps).


## The idea

- Everything an agent may do is a tool with a name, a description, a schema and a `when` line.
- Where a tool comes from (toolbox, harness, macro harness, script tier, MCP server, wrapper) is only provenance.
- An unsandboxed form is a parameter, never a name.
- Security is set in code, never by an instruction or by the model.


## Properties

- Each tool has two, set by code:
  - `runs`: `sandboxed`, `unsandboxed`, `harness` or `maha`
  - `gate`: `none`, `approve` (y/N every call) or `report` (runs, logged)
- `runs` comes from the executor, the script's tier folder, or an MCP server's config.
- `gate` is compiled, or comes from the tier folder.
- Front matter may raise a script's gate (`approve: true`), never lower it.
- Human-only tools are a compiled list in miha: not offered to an agent, and refused if called, by name or by alias.


## Names

- Kebab-case, subject first: `agent-rename`, `mail-send`, `microspace-new`.
- No suffix: an unsandboxed form is the parameter.
- MCP tools keep `<server>__<tool>`.
- One namespace: a name defined by two sources refuses the session start, naming both paths.
- An old name stays as an alias: `RENAMED_TOOLS` for a name to a name, `TOOL_ALIASES` for a twin.


## The `unsandboxed` parameter

- A tool that runs either way has the parameter, default `false`.
  - absent or `false` runs sandboxed
  - `true` runs unsandboxed, behind y/N every call
- A tool that always runs unsandboxed (`chrome-*`, `render-web-page`, safe and reported scripts) defaults to `true`.
  - `false` is an error, never a sandboxed run
- A value that is not a boolean is refused, for every tool, after the schema check.
- An MCP tool has no parameter: its server's config key `unsandboxed` decides where it runs.
- A script whose front matter has `unsandboxed:`, or an argument named `unsandboxed`, is skipped at load with a warning (since v7.3.0).
- `unsafe_tool_definitions` adds the property to a tool that runs either way, and not to its alias twin, an always-unsandboxed tool or a tool with no twin (the file primitives).
- Front matter `approve: true` sets `TrustedScript::approve` (since v7.3.0); a reader of it may raise the gate and never lowers it.
- Dispatch works out one value per call and strips the argument, so no executor reads it.


## The `save_to` parameter

- A tool whose result may run large has an optional `save_to`: the result goes to a file, not into the conversation.
- The design is in fx-agents-arch (`2026-12-02-tool-output-to-file-design.md`); this section is what the code shares.
- **Who has it:** every MCP tool, `fetch-url`, `render-web-page` and `chrome-read`.
- **Schema:** `{"type": "string"}`, optional, snake case, named `save_to`.
- **A path ending `/`** is a folder: the tool names the file, `<tool>-<HHMMSS>.<ext>`, or the next free `-2`, `-3`.
- **An existing file** is never overwritten: a named file that exists is refused.
- **An error result** is not saved.
- **A refused save** loses nothing: the refusal, then today's result cut to the cap.
- **The write** is sandboxed whatever `unsandboxed` says, and capped at 100 MiB.
- **The note the model gets:** the path, the bytes, the lines, and the first 20 lines or 2 KB.
- **On the control link:** `mcp_call` carries `save_to`, and `mcp_result` carries `saved` (`path`, `bytes`, `lines`, `files`): see [mcp-client.md](mcp-client.md#from-the-toolbox).
- **`fetch-url`, `render-web-page` and `chrome-read`:** `offset` and `limit` are refused beside `save_to`.
- **A call carrying `save_to`** is a barrier in the harness's call order, as one carrying `unsandboxed` is.
- **A server's own `save_to`** property keeps its meaning, and the harness adds none.
- **Not given to:** `run-shell`, `read-file`, `read-binary`, `web-search`, the mail and git tools, and the curated scripts.


## The `direct_output` parameter

- A tool whose output the human may want to read as it is has an optional `direct_output`: the human sees the output, and the model reads a copy next turn.
- The design is in fx-agents-arch (`2026-12-03-direct-output-design.md`); the wire is in [tool-output.md](tool-output.md#direct-output).
- **Schema:** `{"type": "boolean"}`, optional, snake case, named `direct_output`.
- **On the control link:** `mcp_call` carries `direct`: see [mcp-client.md](mcp-client.md#from-the-toolbox).
- **In the record:** the `tool_result` entry carries `direct`, and the next `user` entry carries `direct_output`.
- **In the audit:** the `tool-call` entry carries `direct` (see [audit-log.md](audit-log.md)).
- **A server's own `direct_output`** property keeps its meaning, and the harness adds none.


## The aliases

- `TOOL_ALIASES` (in `microprotocol_sandbox::scripts`) lists each old twin name with its base tool and the value forced on the call.
- The forced value is `true` for every twin.
- `twin_alias(name)` returns the base and the value for a name in the table.
- It also does so for any other name ending in `-unsandboxed`, the twin of a curated unsafe script.
- An explicit `false` on a call by an alias is overridden, never a silent sandboxed run.
- The alias asks y/N like its base with `true`.
- The aliases live for one release.


## The agent lines

- A maha request an agent should make becomes a macro-harness tool that forwards a line from MICA to maha, as `start-agent` does.
- maha checks each line's paths itself.
- Each line is offered under its own harness feature; miha offers a tool only when its feature is there.
- Tool and wire name per line:

  | maha request           | Tool                                                        | Gate                                |
  | ---------------------- | ----------------------------------------------------------- | ----------------------------------- |
  | `microspaces`          | `microspace-list {}`                                        | none                                |
  | `make-microspace`      | `microspace-new {folder, mail}`                             | approve                             |
  | `pause`                | `agent-sleep {agent?}` and `agent-sleep-idle {microspace?}` | none                                |
  | `unpause`              | `agent-wake {agent}`                                        | none                                |
  | `nominate`             | `mail-recipient {agent}`, own microspace only               | approve                             |
  | `relink`, `repair`     | `agent-relink {agent, file}`                                | approve                             |
  | `mover-deliver`        | `mail-deliver {}`                                           | none                                |
  | `mover-restart`        | `mail-mover-restart {}`                                     | approve                             |
  | `resume-go`            | `resume-start {agent?}`                                     | approve                             |
  | `restart-agent`        | `agent-restart {agent?, reason?, force?}`                   | none for a child, approve otherwise |
  | `archive-conversation` | `agent-archive {agent}`                                     | none                                |

- The wire keeps its names (`pause`, `unpause`).
- `mover-deliver` and `mover-restart` are new lines: each acts on the calling agent's own macrospace's mover only.
- `start-agent`, `list-agents` and `set-pacing` are unchanged.
- `resume-go` (since v8.33.0) is offered under the feature `line-resume-go`.
  - `resume-start {agent}` starts one queued or held agent; with no `agent` it sends `all: true`, which needs the harness feature `resume-go-all` (docs/resume-queue.md).
- `archive-conversation` (232635) reuses the client request's name, with its own shape: `{agent}`, an agent of the caller's own microspace.
  - It is offered under the feature `line-archive-conversation`.
  - Its checks: the target is inactive or stopped, not starred, not the mail recipient, and not about to resume.
  - There is no new wire type and no wire version change.
  - maha's own documents hold the line's checks.
- `restart-agent` (since v8.36.0) is offered under the feature `line-restart-agent`: restart another agent (051354).
  - The line is `restart-agent {req, agent, reason?, force?, approved?}`.
  - `agent` is `CODE/NAME`, or `NAME` in the caller's microspace.
  - `agent-restart` with no `agent`, or the caller's own, is today's restart of the caller, and sends no line.
  - **A child** (an agent the caller started: the target's `starter` is the caller's `CODE/STAMP`) restarts at once, unless one of its shells runs a command and `force` is not set. Then maha refuses, naming the commands.
  - **Any other agent** answers `ok: false` with `result: {"needs": "approval", "running": [...]}` and does nothing. `running` lists the shell commands a restart would stop.
  - miha then asks the human's y/N at its own gate, `agent-restart --- /agent-restart CODE/NAME`, and sends the line again with `approved: true`. A no sends nothing.
  - The human's own typed `/agent-restart CODE/NAME` counts as his yes: miha sends `approved: true` at once.
  - Only miha writes `approved`: maha hears agent lines on the MICA's own channel only.
  - The restart never lifts a stop (`stop-agent-after-turn`).
  - There is no new wire type: an agent line has none (`Event::HarnessLine`).
  - The audit entry is the `harness` entry `agent-restart` ([audit-log.md](audit-log.md), "The `harness` entries").
  - maha's own documents hold the line's checks and the target's note: its `docs/protocol.md` (the client request `restart-agent` there is a different thing, a client to maha).


## maha's allowed list

- maha takes from an agent session only these lines: `microspaces`, `make-microspace`, `pause`, `unpause`, `nominate`, `relink`, `repair`, `mover-deliver`, `mover-restart`, `start-agent`, `list-agents`, `set-pacing`, `resume-go`, `restart-agent`, `archive-conversation`.
- It refuses and records every other request from an agent session.
- Never agent lines: `decide`, `dismiss`, `push-register`, `push-unregister`, `share`, `unshare`, `place-source`, `place`, the `audit-*` requests that write, `delete-conversation`, `stop`, and `input` to another session.
- Path checks, after realpath:
  - `make-microspace`'s folder is inside the agent's macrospace, not through a symlink out of it, not an existing microspace, not its `.macrospace/`
  - `nominate` is only for the agent's own microspace

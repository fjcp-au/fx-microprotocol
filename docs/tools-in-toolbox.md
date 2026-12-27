# Tools in the toolbox: the ask channel and the commands table

- **Covers:** the wire of the harness's own tools running as toolbox built-ins: `ask`, `answer`, the `commands` table, control level 12, and the moved tools' front matter
- **Leaves to others:** why and who builds what, in fx-agents-arch's `docs/2026-12-03-tools-in-the-toolbox-design.md`
- **Types:** `crates/microprotocol/src/tool_ask.rs`
- **Front matter:** `HARNESS_TOOL_SCRIPTS` in `crates/microprotocol-sandbox/src/scripts.rs`, files in `crates/microprotocol-sandbox/shipped/`
- **Fixture:** `docs/fixtures/tool-ask.jsonl`, played by `tests/tool_ask_fixtures.rs`
- **Since:** the release after v8.11.0


## The idea

- **Every moved tool is a toolbox built-in,** run as its own child process
- **The harness keeps only the gates:** the approval, the caps, the refusals
- **A tool that needs the harness asks:** it writes one line on fd 3, the toolbox sends it up, the harness answers
- **Control protocol 12** (`TOOLBOX_TOOLS_PROTOCOL`): a harness sends none of this to a toolbox that says less


## The ask channel

- **Flagged in the front matter** with `asks-harness: <kind>` (`ASKS_HARNESS_KEY`); only a flagged built-in gets fd 3 (`ASK_FD`)
- **Tool to toolbox,** one JSON line on fd 3: `{"kind": ..., "body": ...}`
- **Toolbox to harness:** `ask {call_id, kind, body}` on the control link; `call_id` is the forwarded call's id
- **Harness to toolbox:** `answer {call_id, ok, body}`; the toolbox writes `{"ok", "body"}` back on fd 3
- **A call has at most one ask waiting**
- **No timeout:** only the answer ends the wait
- **The call's own cancel** stops the built-in, so there is no separate ask cancel


## Ask kinds

| kind       | body                                              | answered by                                             |
| ---------- | ------------------------------------------------- | ------------------------------------------------------- |
| `line`     | the event itself, e.g. `{"type": "start-agent"}`  | maha's `tool-answer`, relayed                           |
| `command`  | `{"command": name, "arguments": {...}}`           | the slash command's result                              |
| `human`    | `{"request": text}`                               | the human's reply                                       |
| `progress` | `{"done", "total", "label"}` or `{"clear": true}` | an acknowledgement                                      |
| `end`      | `{}`                                              | an acknowledgement; the agent closes when its turn ends |

- **An unknown kind** reads as `unknown` and is refused
- **`output-show` asks nothing:** its result carries `show`


## The harness enforces the asks

- **An ask is accepted only for an approved call in flight**
- **By a fixed table** (`TOOL_ASKS`, `ask_allowed`): each row is tool, kind and, for `line`, the line types it may send
  - `start-agent`: `line`, only `start-agent`; likewise `list-agents`, `stop-agent-after-turn` (`stop-after-turn`), `carry-on-agent` (`carry-on`), `set-pacing` (`pacing-set`)
  - The macro slash tools (e.g. `microspace-new`, `agent-sleep`, `mail-deliver`): `line`, each with its own line types
  - `ask-human`: `human`
  - `ask-yes-no`: `yes-no`, body `{"question": text}`; the answer is `yes`, `no` or `cancel`, or `ID: TEXT` with text
  - `set-progress`: `progress`
  - `end-agent`: `end`
  - a command's own tool: `command`, only with `body.command` equal to the tool, and while the commands table lists it
- **Anything else is refused** with `ok: false`


## The commands table

- **Sent by the harness** as `commands {commands: [...]}` at start, and again when it changes; the latest replaces the earlier
- **An entry:** `name`, `description`, optional `when`, `schema` (an object schema), `gate`
- **The gate class:** `none` (runs at once) or `approve` (the human's y/N, every call); one this build doesn't know is treated as `approve`
- **The toolbox offers one tool per entry** under the command's own name; each runs the `harness-command` built-in (`HARNESS_COMMAND_TOOL`), which asks with kind `command`
- **The gate is the harness's:** the toolbox never decides it


## The moved tools' front matter

- **One file** per moved tool, listed in `HARNESS_TOOL_SCRIPTS`; they are the tools' descriptions and arguments as the harness gave them
- **Not yet offered:** the list is apart from `SHIPPED_SCRIPTS` until the toolbox and the harness that take them release together
- **`asks-harness`** agrees with `TOOL_ASKS`; a test checks it
- **Tools that need the human's y/N** (e.g. `set-pacing`, `microspace-new`) carry `approve: true`
- **`harness-command`** has a file: the one built-in every command's tool runs, with `asks-harness: command` and no `approve` (the gate is the harness's, per command)
  - **Never offered under its own name:** it is only run behind each command's tool, and offered alone it could only fail (it is not in the commands table)
  - **`arguments` is a JSON object as text:** the built-in parses it and sends an object in the ask body; it never passes the string through
- **The other slash-command tools** have no file: they come from the commands table


## Compatibility

- **Additive:** a reader skips a `type` it doesn't know, and a field it doesn't know
- **An older toolbox** says protocol 11 or less: the harness keeps the tools and sends no `commands`
- **Release order:** fx-microprotocol, then fx-microtoolbox and fx-microharness together

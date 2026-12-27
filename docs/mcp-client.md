# MCP client support: the shared types and control messages

The shared part of the harness's MCP client (the design is fx-microtoolbox's `docs/mcp-client-design.md`; this is its step 1). The toolbox hosts the connections and speaks MCP; the harness owns the config, the tiers, the credentials, the tool list, the naming, the gating and the banners. This crate set holds what both sides must agree on: the config section and its loader, the control messages, the tool `source` field, the naming helper, and a fixture MCP server for tests.

Everything here is additive (docs/wire-policy.md): a client that knows none of it ignores it.


## The parts

- **config types and the loader:** `microprotocol_sandbox::mcp_config`, the `[mcp.servers.NAME]` section of the tier files
- **policy helpers:** `microprotocol_util::mcp_policy`, trust, approval and the `tools` allow-list
- **naming:** `microprotocol_util::mcp_names`, `<server>__<tool>` and its budget
- **control messages and the `source` field:** `microprotocol::mcp`
- **fixtures:** `docs/fixtures/mcp-control.jsonl` (a control-link session) and `microprotocol_testkit::mcp_fixture` with its `mcp-fixture-server` binary (a stdio MCP server)


## The config section

```toml
[mcp.servers.github]
command  = "npx"
args     = ["-y", "@modelcontextprotocol/server-github"]
env      = { LOG_LEVEL = "info" }
env-from = { GITHUB_TOKEN = "credentials/github" }
tools    = ["get_*", "list_*", "search_*"]

[mcp.servers.github.toolbox]
rules = [{ action = "allow", op = "network", host = "api.github.com", port = "https" }]

[mcp.servers.docs]
url          = "https://docs.example.com/mcp"
headers-from = { Authorization = "credentials/docs" }
```

- **the name:** the key after `servers.`, made of `a-z`, `0-9` and `-`; it goes into every tool's listed name
- **one transport:** `command` (with `args`, `cwd`, `env`, `env-from`) for a stdio server, or `url` (with `headers`, `headers-from`) for an HTTP one; both, neither, or a key of the other transport is an error
- **`env-from` and `headers-from`:** a variable or header name mapped to `credentials/<table>`, a table of the credentials file; the harness resolves it at session start, exactly as a script's `injected:` source resolves today (the harness's `config::credential(table)`: one secret per table). There is no key syntax of its own: a reference names a table, and the table's secret is the value (decided by arch, 2026-11-19)
- **secrets:** never literal. A name in `env` or `headers` that has one of the words KEY, TOKEN, SECRET, PASSWORD, PASSWD, CREDENTIAL, CREDENTIALS, AUTH, AUTHORIZATION, COOKIE, BEARER or APIKEY in it, with a literal value, is refused at load; a value that is wholly `${NAME}` (from the sandbox env), alone or after `Bearer `, `Basic `, `Token `, `Bot `, `ApiKey ` or `Api-Key ` (any case), is allowed. A literal around a reference (`sk-live ${X}`) is refused. The test is by whole word: `TOKENIZERS_PARALLELISM` passes
- **`unsandboxed`** (since v7.4.0): a boolean, `false` by default; `true` runs a stdio server outside the seatbelt. Meaningless on an HTTP server (ignored with a warning: the proxy bounds it)
- **`trust`** (the old key, read for one release with a warning): `sandbox` is `unsandboxed = false`, `host` is `unsandboxed = true`; `unsandboxed` wins when both are set
- **The wire is unchanged:** the spec's `trust` field still says `sandbox` or `host`
- **`approval`:** `none` or `call`. Left out, a stdio server in the sandbox asks nothing and every other server asks for each call (a `host` stdio server, any HTTP server)
- **`tools`:** an allow-list of names, `*` standing for any run of characters; left out, every tool
- **`enabled`:** default true
- **`always`:** default false. A server whose tools are always in the model's tool list; the others' tools are deferred, found by tool search. The old `defer` key is still read and ignored for one release
- **`[mcp.servers.NAME.toolbox] rules`:** extra sandbox rules for the server's process, in the form of `[toolbox] rules`
- **values:** `command` and `cwd` expand as paths (`$/`, `~/`, `$(root)/`, `${NAME}` as a whole segment); `args` too when one starts with `$/` or `~/`, else as text (`${NAME}` and `$(root)` anywhere); `url`, `env` and `headers` values as text


## Tiers

A definition is honoured from the user's tier files (`global`, `global-local`, and the macrospace's user files); a macrospace's or a microspace's own definition counts only when a broader level's `.local` file OKs it, and a name defined at two levels is a clash that refuses the start (the levels, the OK keys and the clash are in [every-asset-every-level.md](every-asset-every-level.md)): a cloned repository's config cannot start a program or lower a gate.

- **the user tiers:** entries merge key by key, a table into a table, a list or a scalar replaced; extra rules join, the most specific tier's first
- **a space tier** (the microspace's `config.toml` and `config.local.toml`, and the macrospace's `microspace.toml` and `microspace.local.toml`) may, for a server any counted definition makes (the user's, or a macrospace's or microspace's that a broader `.local` OKs):
    - `enabled`: switch it on or off; the last tier to say wins, so a server the user left off can be switched on in a space
    - `tools`: narrow the list. A pattern stays when the wider list lets the pattern itself through (`get_i*` inside `get_*`); one that does not is left out with a warning. With no wider list every pattern stays
    - `approval = "call"`: raise the gate. `approval = "none"` is ignored with a warning
    - `always`
- **the user's entry for a name a space defines** (no `command` or `url`) is a floor under that definition, applied after it: `enabled = false` holds, `tools` narrow, `approval` only rises, `unsandboxed = false` (or the old `trust = "sandbox"`) holds (every-asset-every-level.md, "The `[mcp]` levels and their OKs"). For a floored name `enabled = false` is absolute: no space switches it on again. For a server the user defines (it has a `command` or `url`), a later space's `enabled = true` still wins over the user's `enabled = false`: that is as designed, not a bug (the server it switches on is the user's own definition, under the user's rules and trust)
- **everything else from a space tier** (`command`, `args`, `env`, `trust`, `toolbox`, and a server no counted definition makes) is ignored with a warning naming the file and the server; a definition at a space level that nothing OKs is dropped with a warning (every-asset-every-level.md, "The `[mcp]` levels and their OKs"); the load does not fail
- **the file check:** every tier's file is checked at load whatever its tier (`Tier::new`): an unknown key (with a did-you-mean hint), a wrong type, a bad credential reference, a literal secret or a bad rule is an error naming the file. `merge_settings` leaves the `[mcp]` table out; `mcp_config::mcp_servers` is the one reader


## Names

The model's tool list carries `<server>__<tool>`.

- **the budget:** 53 characters (the 64 of the API, less the 11 of the claude core's `mcp__mica__`); a longer name leaves the tool out with a banner
- **sanitizing:** every character of the tool's name outside `A-Za-z0-9_-` becomes `_` in the listed name; a call carries the server's own name for the tool
- **collisions:** a name a built-in tool or a script has (the `reserved` test the caller gives) wins; two tools of one server that sanitize alike keep the first in name order
- **order:** servers in name order, each one's tools in name order, MCP tools after every other tool
- **the helper:** `mcp_names::name_tools` does all of it, so the harness and the toolbox agree; `listed_name`, `split_listed` and `sanitize_tool` are its parts


## The `source` field

A tool definition (`ui_events::Event::ToolBanner`, `GateRequest::Approve`, and a definition in a tool list) may carry `source`: `{"kind": "mcp", "server": "github"}`. A front end may show "from MCP server github"; `ToolSource::label` gives the text. A decoder that does not know a kind reads it as `ToolSource::Other`. It sits at the top level of a definition, not under `_meta`.


## Tool search keys

The harness's tool search (fx-microharness `docs/tool-search-design.md`) splits tools into those always loaded and those deferred. The keys are constants in `microprotocol::mcp`, with helpers that read and write them.

- **tool `_meta`** (a tool as an MCP server lists it, and as `McpTool::definition` gives it):
    - `mica/defer` (`META_DEFER`): `true` on a deferred tool; absent on an always-loaded one
    - `mica/when` (`META_WHEN`): the one-line "when" of a deferred tool; absent when empty
- **definition fields** (a tool definition the toolbox pushes in the `tools` line): `defer` (`FIELD_DEFER`, a boolean) and `when` (`FIELD_WHEN`, a string), both optional and omitted when false or empty, so a line with neither is byte-identical to one from before
- **helpers:** `put_search_meta` and `search_meta_of` for `_meta`; `put_search_fields` and `search_fields_of` for the fields; `put_defer` in `microprotocol-sandbox` for a script definition
- **scripts:** front matter `always: true` (default false) and `when:` (one line, clipped to 120 characters) become `TrustedScript.always` and `TrustedScript.when`; `script_tool_definition` carries `when` and `always: true` when set, and never `defer`, which the harness applies from its policy
- **servers:** `always` on a server spec (config key `always`, default false) keeps the server's tools always loaded; a space tier may set it too


## Control messages

On the toolbox's control link, as JSON lines with a `type` tag, like `file_moved`. The control protocol is `TOOLBOX_MCP_PROTOCOL`, 9: the toolbox's `ready` line carries it, and the harness sends `mcp_servers` only to a toolbox that says 9 or more. Every message is additive: an older peer ignores a line it does not know.

The fixture `docs/fixtures/mcp-control.jsonl` is one session of all of them; each line says its direction (`to_toolbox`, `from_toolbox`) and why.


### To the toolbox

- **`mcp_servers`:** once, at session start: `servers`, a list of server specs. A spec is `name`, `transport`, `trust`, `approval`, and optionally `tools`, `rules`, `always` and `auth` (since v8.10.0: `"oauth"`, see [OAuth](#oauth))
    - `transport` is `{"type": "stdio", "command", "args", "cwd", "env"}` or `{"type": "http", "url", "headers"}`; the values are resolved, so `env` and `headers` hold the credentials. The debug form of a spec shows the names of those only
    - `tools` is the allow-list; the toolbox enforces it on a call too
    - `rules` are sandbox rules (expanded, not yet resolved) for the server's process
    - the toolbox connects every server, lists its tools, and answers each with `mcp_status` and `mcp_tools`
- **`mcp_call`:** `id` (the harness's own serial, unique in the session), `server`, `tool` (the server's own name), `arguments`, and optionally `call` (the id of the forwarded call it serves, for the heartbeat) and `save_to` (a path, or a folder ending `/`, sent as the model gave it, with `$(tmp)/` and `$/` unexpanded: the toolbox resolves it as the file tools do, and saves the whole result there and answers a note; see [`save_to`](tool-surface.md#the-save_to-parameter)) and `direct` (a bool, omitted when false: the human is to see the output as it is, and the next turn repeats it; see [direct output](tool-output.md#direct-output))
- **`mcp_auth`** (since v8.10.0): `server` and `authorization`, the header value or `null`. See [OAuth](#oauth)
- **`mcp_cancel`:** `id` of a call to stop. Not in the design document, which implies it: the toolbox answers the call at once with `aborted`


### From the toolbox

- **`mcp_status`:** `server`, `state` and optionally `detail`, `stderr` (the last lines of the server's stderr, bounded) and `spec` (the revision spoken: `2026-07-28` or `2025-11-25`) and `scope` (since v8.10.0: the scope a 403 challenged)
    - `started`: connected, its tools listed
    - `failed`: did not connect, or the connect timed out; the session goes on without it
    - `restarted`: the process ended and came back, on the next call, with a backoff; its tools stay listed meanwhile
    - `down`: restarts are used up; calls fail fast until the session restarts
    - `needs_sign_in` (since v8.10.0): an OAuth server waiting for a header; no sign-in yet, or `mcp_auth` took it away
    - `unauthorized` (since v8.10.0): a 401 to a request that carried a header
    - `insufficient_scope` (since v8.10.0): a 403 for a missing scope; `scope` on the line names it
- **`mcp_tools`:** `server`, `tools` (after its `tools` allow-list; each `name`, optionally `title`, `description`, `inputSchema`, `annotations`, as the server gave them), `offered` (how many it listed before the allow-list), and optionally `hash` (an opaque digest of the offered tools) and `previous_hash` (the one recorded the last session). A differing `previous_hash` is the "tools changed" banner. Sent after `started`, and again when the server announces a changed list
- **`mcp_result`:** `id`, `content` (text and images only; any other type is a text note, `dropped_content_note`), and the flags `is_error` (the server's, or the toolbox's own: a server down, a tool the list refuses), `aborted` (cancelled) and `truncated` (cut to the toolbox's cap). Not in the design document, which implies it as the answer to `mcp_call`
    - `saved` (since 8.5.0): present when the result went to a file; `path` (resolved), `bytes`, `lines` and `files` (further files beside it, omitted when none)
    - then `content` is the short note: path, size, line count and the first lines
    - an error result is never saved; a refused save answers the result as today, after a refusal line
    - a toolbox that does not know `save_to` ignores it and answers the result whole, with no `saved`

A state or a content type a release adds reads as `Unknown`.


## OAuth

Since v8.10.0. The design is `fx-agents-arch/docs/2026-12-03-mcp-client-oauth-design.md`; this is the part mitp holds: the config keys and the wire.

- **Config:** on `[mcp.servers.NAME]`, an HTTP server
    - `auth`: `"headers"` (the default, today's behaviour) or `"oauth"`
    - `oauth.client-id`: a client registered beforehand; left out, the sign-in registers one
    - `oauth.scopes`: a list; left out, the 401's `scope`, else the server's `scopes_supported`
    - `oauth.callback-port`: 1 to 65535, for a client registered with a fixed redirect
    - `oauth.metadata-url`: an `https://` URL that overrides discovery of the authorization server
    - `auth` and `oauth` are read from the user's own files only: in an OK'd macrospace or microspace definition they are ignored, with a warning
    - an `oauth` table without `auth = "oauth"` on the merged entry (another tier may set it) is an error, as is `auth = "oauth"` on a stdio server
    - an `Authorization` entry in `headers` or `headers-from` (any case) with `auth = "oauth"` is an error
    - `sandbox::mcp_config::McpServer.oauth` is `Some(McpOauth)` for an OAuth server
- **Toolbox protocol:** `TOOLBOX_MCP_AUTH_PROTOCOL`, 10, beside `TOOLBOX_MCP_PROTOCOL`, which stays 9
    - the harness sends a server with `auth: "oauth"`, and `mcp_auth`, only to a toolbox whose `ready` line says 10 or more
    - with an older toolbox it shows that server as needing a toolbox update and runs the others
    - an older toolbox ignores `auth` and would connect with no header, so the number is needed
- **Toolbox behaviour:** it does not connect an OAuth server until `mcp_auth` brings a header
    - a header on a `needs_sign_in` server connects it
    - a header on a connected server goes on later requests, with no reconnect
    - `null` drops the server to `needs_sign_in`
- **Never logged:** `mcp_auth` is recorded by size only
    - `Secret` is `Serialize`, so a JSON log of a `Request` or `McpDown` would write the token
    - a log of `mcp-token`, `mcp_auth` or a frame holding a `Secret` goes by `Debug` (which redacts) or by size, never by `serde_json`
- **MICA to the macro harness** (`ui_events::Event`, kebab-case like the rest of that wire)
    - `mcp-token-wanted`: `server`, `url`, `oauth` (the config's settings, `McpOauthWire`), `reason` (`startup`, `unauthorized` or `insufficient_scope`) and optionally `scope` (the 403's challenged scope)
    - `mcp-login`: `server`, from the human-only `/mcp-login NAME`
    - `mcp-logout`: `server`, from `/mcp-logout NAME`
- **Macro harness to MICA** (`ui_events::Request`, ungated): `mcp-token`
    - `server`, `authorization` (the header value or `null`) and `state`: `ok`, `needs_sign_in`, `refreshing` or `needs_fxmacroscope`
    - sent when MICA asked, and again at every change; a session that asks later gets the kept value at once
    - `authorization` is a `mcp::Secret`: a string on the wire, and a `Debug` that shows its size only
- **Older peers:** an unknown event or request type is skipped, and an unknown reason or state reads as `Unknown`


## The fixture MCP server

`mcp-fixture-server`, a binary of `microprotocol-testkit` (`cargo build -p microprotocol-testkit --bin mcp-fixture-server`; its tests use `CARGO_BIN_EXE_mcp-fixture-server`). Stdio, newline-delimited JSON-RPC, logs on stderr, ends when stdin does (unless `--ignore-eof`).

- **flags:** `--spec 2025-11-25|2026-07-28`, `--delay-ms N` (before the first reply), `--hang` (answers nothing), `--reverse` (lists the tools in reverse name order), `--die-after N` (exits after N requests), `--ignore-eof` (keeps running after stdin closes, until signalled), `--ignore-sigterm` (ignores SIGTERM, so only SIGKILL ends it; with `--ignore-eof` it tests the whole shutdown escalation)
- **the 2025-11-25 mode:** `initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`; any other method is `-32601`
- **the 2026-07-28 mode:** checked against the spec text. It is stateless: `server/discover`, `tools/list`, `tools/call` and `subscriptions/listen` only, and any other method (`initialize` and `ping` too) is `-32601`; the `initialize` error names the version the server speaks
    - **every request** must carry `_meta` with `io.modelcontextprotocol/protocolVersion` and `io.modelcontextprotocol/clientCapabilities` (`-32602` if either is missing); `clientInfo` is optional. A version other than `2026-07-28` is `-32022` with `data.supported` and `data.requested`
    - **every result** carries `resultType: "complete"` and `_meta["io.modelcontextprotocol/serverInfo"]`
    - **cacheable results** (`server/discover`, `tools/list`) carry `ttlMs` and `cacheScope: "public"`; discover also lists `supportedVersions` and `capabilities`
    - **`list_changed`** goes only to a `subscriptions/listen` stream that asked for `toolsListChanged`: the stream's first message is `notifications/subscriptions/acknowledged` (the honoured subset), and each notification is tagged with `io.modelcontextprotocol/subscriptionId` (the listen request's id). `notifications/cancelled` for that id ends the stream. The 2025-11-25 mode still sends the bare notification at once
- **the tools:** `echo`, `add`, `image` (text and a PNG), `audio` (a content type a client drops), `fail` (`isError`), `big` (that many characters), `slow` (waits `ms`, stops at `notifications/cancelled`), `crash` (exits 3 with no answer), `env` (an environment variable of the server), `stderr` (writes its text there), `add_tool` (adds a tool and sends `notifications/tools/list_changed`), `weird.name` (a name that sanitizes), and one whose listed name is over the budget


## Open points

- **`defer`:** the old hint, read and ignored; `always` replaces it
- **the allow-list narrowing:** conservative; a pattern inside a wider list only as a union of several patterns is refused

# The core protocol and the proxy wire

The wires the harness speaks to its children, spec'd here in fx-microprotocol
beside the code that defines them (`microprotocol::core_wire`, `proxy_wire`,
`cage`). How the harness uses them --- the session loop, the gates, the
spawning --- is fx-microharness's side, in its
[docs/core-design.md](../../../microagent/fx-microharness/docs/core-design.md); the
conversation record the core protocol carries is spec'd in
[segment-format.md](segment-format.md); the front end's JSONL mode is
fx-microharness's [protocol.md](../../../microagent/fx-microharness/docs/protocol.md).


## The channels

| From → to                 | Protocol (transport)                                                               |
| ------------------------- | ---------------------------------------------------------------------------------- |
| Front end ↔ microharness  | JSONL (stdio), [protocol](../../../microagent/fx-microharness/docs/protocol.md) v2 |
| microharness ↔ core       | Core protocol (stdio) --- this doc                                                 |
| microharness ↔ toolbox    | Control (stdio)                                                                    |
| microharness ↔ proxy      | Proxy wire (stdio) --- this doc                                                    |
| **microloop only**        |                                                                                    |
| microloop ↔ toolbox       | MCP (Unix socket)                                                                  |
| **microclaude only**      |                                                                                    |
| microclaude ↔ `claude -p` | stream-json (stdio)                                                                |
| `claude -p` ↔ fx-nanomcp  | MCP (stdio)                                                                        |
| fx-nanomcp ↔ toolbox      | MCP (Unix socket)                                                                  |

(HTTP links --- tools and cores to the proxy, the proxy to the provider ---
are HTTP, not MICA wires.)

The sandboxed parties sit in seatbelt cages of one shape, `microprotocol::cage`:
network only to the session proxy and the toolbox's socket, home unreadable but
for named paths, writes denied but for named paths.


## The core protocol

JSONL on the core's stdio (`microprotocol::core_wire`). microharness spawns the core with `--conversation DIR --socket PATH --session-log PATH` (the path is going: a core accepts it and ignores it, since the session log is lines of the plain logs, docs/session-log.md), the toolbox token in `MICA_TOOLBOX_TOKEN`, then sends `load` and `configure`, and waits for `ready`.

```text
microharness → core   load{entries} · configure{config} · submit{text, context?} · resend · append{text}
                    compact · interrupt · yield
core → microharness   ready{messages, status, protocol} · ui{event} · tool_use{id, name}
                    entry{entry} · retract{kind, reason} · compacted{summary, kept, ...}
                    status{status} · turn_end{outcome, status, limit?} · fatal{error}
```

microharness writes the conversation record ([segment-format.md](segment-format.md)): a core reports what the model did, and gets the record back at start. The cores keep `--conversation DIR` (for `attachments/` and `claude-session`) but read and write no conversation file.

- **load** comes once, after spawn, before the first `configure`: the current segment's entries, header left out, in file order. The core builds its context from them with the shared context rule (`microprotocol::entry`), then applies its own load repairs; `ready.messages` counts the messages that result. microclaude uses the entries only to seed a Claude Code session that has not seen the conversation, and resumes Claude's own session otherwise, and, on a resume, to catch Claude up on the entries filed since the claude core last ran (another core's turns), found from the record's `session` and `compaction` entries. The harness writes a `session` entry at every session start and on every core switch (`/provider` between `claude-code` and an API provider), before the new core's `load` ([segment-format.md](segment-format.md#session)).

  ```json
  {"type":"load","entries":[{"kind":"session","seq":1,"at":"2026-10-30T15:12:00+11:00","mica":"1.57.0","core":"micro","provider":"anthropic-opus"},{"kind":"user","seq":2,"at":"2026-10-30T15:12:04+11:00","text":"Which tests cover the proxy?"}]}
  ```

- **submit** and **append** come after microharness has written the `user` entry, or the shared `shell` entry.
  - A usage-log row's trigger is the submit's `origin` (absent: the human typed it), and its cache lifetime is the provider's `anthropic_cache_ttl`: neither needs a field of its own.
  - `submit` carries an optional `context`: the harness's environment lines (session, file/editor, now, cwd), joined by newlines, without any tag, the same string as the `user` entry's `context`; it is left out when there are none. The core's context rule sends it to the model apart from `text` ([turn-context.md](turn-context.md)). A core that does not know the field ignores it. `submit` also carries an optional `origin` (v5.17.0), the entry's: a core builds the model's content with `context::user_content(text, context, origin)`, so a `mail` or `harness` line reaches the model as one `[harness: …]` block of the harness's, not as the human's words.
- **entry** is one `assistant`, `tool_call` or `tool_result` entry, without `seq`: microharness assigns it and appends the entry.
  - The core sends the `assistant` entry and its `tool_call` entries together, before any tool runs, so they sit together in the file.
  - The core sends each `tool_result` once the result is final: the text the model will see, including an interruption or a malformed-arguments error.
  - Approvals, shell runs, notices and `user` entries are microharness's own. A core never sends them: microharness records the `notice` events it relays from the core's `ui` lines itself.

  ```json
  {"type":"entry","entry":{"kind":"assistant","at":"2026-10-30T15:12:09+11:00","text":"","calls":1}}
  {"type":"entry","entry":{"kind":"tool_call","at":"2026-10-30T15:12:09+11:00","call_id":"toolu_01A","tool":"run-shell","arguments":{"command":"grep -rln proxy crates/*/tests"}}}
  ```

- **retract**: the latest in-context entry of `kind` not already withdrawn (`user`, or a shared `shell` run: a plain `$` run is never in context, so never the one) is withdrawn, and microharness writes a `retract` entry naming its `seq`. Sent where microloop drops the human's message: an empty reply, or a reply cut off mid-tool-call, as the first reply to it.
- **compacted**: the core compacted its context; microharness closes the segment and opens the next, starting with the summary.
  - `kept` counts the **context messages** kept word for word, under the shared context rule, so microharness can find the entries behind them.
  - The core sends it after switching its own context, and before anything that belongs to the compacted context: entries that follow it go into the new segment.
  - microloop sends it for every successful compaction, whether manual, at submission or mid-run. microclaude sends it for Claude Code's own compaction, auto or `/compact`, once `compact_boundary` and the summary have both arrived, with `kept` 0.
  - A failed compaction sends no `compacted`.

  ```json
  {"type":"compacted","summary":"The human asked which tests cover the proxy ...","kept":4,"pre_tokens":182000,"post_tokens":23000}
  ```

  - `compacted` may carry `usage` (since the next release): what the compaction request cost, as `input`, `cache_read`, `cache_created`, `output`, `reasoning` and `latency_ms`, each optional. The agent copies it into the `compaction` entry.

  ```json
  {"type":"compacted","summary":"...","kept":4,"usage":{"input":9000,"cache_read":8000,"cache_created":1000,"output":700,"reasoning":0,"latency_ms":4100}}
  ```

- **configure** carries everything the core needs: the provider (with its key), the
  system prompt, and the compaction budget (`compact_at`, `keep_recent`). Cores read no
  config. A later `configure` (a `/provider` switch) is answered with `status`.
  - **`deferred_tools`** (since v8.37.0, 113149): true when the agent sends the deferred-tools list as the `deferred-tools` piece of its `instructions`
  - omitted when false
  - a core that claims `deferred-tools` in `ready.features` (`FEATURE_DEFERRED_TOOLS`) then freezes `find-tools`' description and leaves the list to the piece
  - the agent's first `configure` says `deferred_tools`; a `ready` without the claim (an old core) makes it send `configure` again without it, and that core keeps the list in the description
  - a `configure` without it (an old agent): the core keeps today's description
  - **`cache_points`** (since the release after v8.46.0, 002659): the most cache points a core marks on a new session's first message, 0 to 2
    - omitted when unset, so each core keeps its own default
    - an older core ignores it
    - `context::mark_cache_points` applies it: see [turn-context.md](turn-context.md), "Cache groups"
  - **`compact_instructions`** (since the next release, 004344): text each core adds to its compaction summary prompt, from `[agent.context] compact-instructions`
    - omitted when empty, so each core compacts as before
    - an older core ignores it, so it needed no `CORE_PROTOCOL` bump
    - micl hands it to Claude Code through a `PreCompact` hook
    - milo appends it to its own summary instruction
  - the list's format is `microprotocol::mcp::catalogue`
- **The provider** is `microprotocol::ApiProvider`: name (the binding's label, a display string: a shorthand's name or `<provider>/<model name>`, as `provider-changed.name` and `prompt.provider` carry it), protocol, auth, endpoint, model, key,
  and the per-protocol knobs (`anthropic_max_tokens`, `anthropic_effort`,
  `anthropic_thinking`, `anthropic_cache_ttl`, `openai_service_tier`, `openai_reasoning_effort`, headers).
  `anthropic_thinking` is the Messages API's `thinking` object, sent as is; None sends no
  field. microharness fills in the default (adaptive, summarized), so the core never guesses.
  `anthropic_cache_ttl` (v1.80.0) is the prompt cache's lifetime, `"5m"` or `"1h"`, which the core sends as `cache_control.ttl`; None, and absent from the wire, means the core's default (5m). An older core ignores it, so it needed no `CORE_PROTOCOL` bump. The provider's optional knobs are `#[serde(default)]`. `CoreConfig`'s other fields
  (`system_prompt`, `compact_at`, `keep_recent`) are required; an optional `agent` (since the next release) is the agent's folder name, for the usage log; an optional `compact_instructions` (since the next release) is the compaction text above; its `provider` is None, or absent, for a core that brings its own.
- **Version:** `CORE_PROTOCOL` is 3 (2 added `anthropic_thinking`; 3 added `load`, `entry`, `retract` and `compacted`, and took the conversation files away from the cores). The core announces it in `ready` as `protocol` (`core_wire::Ready::new` fills it in), and microharness refuses a core whose `ready` names a different version (`Ready::speaks_this_protocol`). The field is required: a `ready` without it does not decode.
- **ui** events are the front end's wire events: microharness forwards them as they are.
- **status** is what the prompt shows: the context `percent`, and whether a bare Enter
  would `resend` the conversation as it stands. A core may send a `status` at any point
  in a turn, and both cores send one after each model call. The harness forwards each to
  its front ends as a `context-status` event, so the percentage moves mid-turn
  ([context-status.md](context-status.md)).
- **turn_end** ends a `submit` or `resend`: `answered`, `failed`, `interrupted`, or
  `yielded`. `append` and `compact` end in a `status`. A `failed` turn that a usage limit
  stopped also carries a `limit` object (since v6.6.0; `outcome` stays `failed`, so a reader that
  doesn't know it does as it did: [limits.md](limits.md)).
- **compact** (`core_wire::Compact`) compacts now; it ends in `compacted` and a `status`
  - **`account`** (since v8.35.0): the Claude account name to compact under, for the compaction before an account switch (133819)
  - the agent sends `account` only to a core that claims `compact-account` in its `ready` `features` (`FEATURE_COMPACT_ACCOUNT`)
  - a core running under that account compacts as before, warm, with no respawn
  - a core running under another account fails the compaction: no `compacted`, no respawn
  - with no `account`, the core reads the active account as before
  - the next turn reads the active account as always, and respawns under it on the compacted session
- **yield** asks the running turn to end once its tool results are in: a run-slash-command
  that switches conversations is waiting.
- Ctrl-C during a tool call aborts that call ("aborted by user (CTRL-C)") and the model
  carries on. Ctrl-C while waiting for the model sends `interrupt`.
- The core and the toolbox run in process groups of their own (`exe::own_process_group`),
  so the terminal's Ctrl-C reaches only microharness: the children hear of it as
  `interrupt` or a cancel, never as SIGINT.
- Attachments: microharness files them in the conversation's `attachments/` dir and returns
  their names in the MCP result's `_meta["mica/attachments"]` (microloop stores the names
  and lifts the bytes at request time), with the images inline for Claude.
- **The toolbox leg of `show`:** the toolbox makes the MCP result from microharness's control `result` message
  - microharness puts `show` on that message beside `attachments`
  - the toolbox copies it into `_meta["mica/show"]`, inserting it beside `mica/attachments` and never replacing `_meta` whole
- `show` (since v8.4.0): a result that asks for a card carries it in `_meta["mica/show"]`, the
  same object as the `tool-result` event's and the entry's `show` (`ui_events::Show`,
  docs/tool-output.md), omitted when the call shows nothing.
  - the core does not copy it into the `tool_result` entry: under direct output, microharness adds `show` and `direct` to the entry itself
  - `mcp::show_of_result` reads it leniently (a value that is not a `Show` reads as none);
  `mcp::put_show` writes it; `mcp::META_SHOW` and `mcp::META_ATTACHMENTS` name the keys.


## The rules payload

microharness hands a session's frozen sandbox rules to the toolbox as one JSON list (`policy::rules_to_json`, `--rules`), and the network share of them to the proxy (below). Each rule is a `policy::SandboxRule`: `action`, `op`, `path`, `host`, `port`, `symlink`, `missing`, `source`, `resolved`, and `private`.

- **`resolved`** is the rule's path as microharness resolved it once, at startup, with symlinks followed. The toolbox compiles the seatbelt profile from `resolved` and never re-resolves, so a symlink swapped mid-session cannot move a rule; it refuses a path rule without one.
- It is None, and omitted from the wire, for a rule with no path. It is never a config key: a `[toolbox]` rule that names it is refused as an unknown key.

- **`private`** (`private = true` on a `[toolbox]` network rule) lets the rule's host resolve to private addresses. It applies only to a network rule naming an exact host, never a wildcard or `*`. The proxy keeps its rebinding guard (no private address behind a public name) for every other host.
- It is `false` by default and omitted from the wire when false (`SandboxRule::with_private` sets it). The proxy honours it on the rules it is sent.
- `policy::parse_sandbox_rules` reads it from the config and refuses it where it doesn't belong, so a rule that reaches the wire with `private` set always names an exact host:
  - `private = true` needs a network rule with an exact host; a wildcard host (`*`, `*.example.com`) is refused (`private = true needs an exact host`), and so is a network rule with no host
  - `private = true` is for an allow rule (since 4.4.1): a deny rule carrying it is refused (`private = true is for an allow rule`)
  - `private = false` asks for nothing, so any network rule may carry it
  - it rides in the rule as sent, on the `rules` and the `core_rules` lists alike, so the proxy sees it on both
  - a value that isn't a boolean is refused (`private must be true or false`)
  - a files rule or an `op = "*"` rule carrying `private` at all is refused (`... take(s) no private --- it is for a network rule's exact host`)


## The proxy wire

The session proxy (`fx-microproxy`, its own repo, fx-microgateway, checked out at `../../../gateway/fx-microproxy/`) is the only network way out of the sandbox. Its own docs ([README](../../../gateway/fx-microproxy/README.md), [technical design](../../../gateway/fx-microproxy/docs/technical-design.md)) cover the proxy itself: its listeners, the matcher, the relay. Its wire with the harness, `microprotocol::proxy_wire`, is specified here. microharness spawns it once per session, at session start, as a sibling of the toolbox (not its child), in its own process group. Its wire is `microprotocol::proxy_wire`:

```text
spawn         fx-microproxy      no arguments
mica → proxy  {"type":"rules","protocol":2,"rules":[…],"core_rules":[…]}    its stdin's first and only line: the chain's network rules; core_rules (since 4.4.0) is left out when empty
proxy → mica  {"type":"ready","protocol":2,"port":P,"open_port":O,"core_port":C}    first line; a port it could not bind is left out (core_port since 4.4.0)
proxy → mica  {"type":"report","report":{"event":…,"host":…,"port":…,"reason":…,"unsandboxed":…}}    one per enforcement event
mica → proxy  (nothing more)      EOF on its stdin is the shutdown
```

- **The rules go on stdin, and only the network ones.** The command line is world-readable (`ps`) and bounded by `ARG_MAX`, so the proxy's carries nothing; the rules line is the first thing the harness writes. It holds the rules with `op = "network"` or `op = "*"`, in chain order (`proxy_wire::network_rules`): the only ones the matcher and `could_allow_network` read. A catch-all `op = "*"` rule matches network requests too, so it goes along; file rules never do. A first line that is not a rules line of this protocol (an older harness, say) gets exit 2 and a reason on stderr, before any `ready`; EOF before it ends the proxy quietly.
- **Its listeners are its own decision.** It binds the enforcing listener (`port`) only when the chain could allow network traffic; an all-deny chain gets none. It always binds the open listener (`open_port`) for unsandboxed children: allowed whatever the rules say, reported and marked `"unsandboxed": true` --- visibility, not enforcement (the network semantics are in fx-microharness's [technical-design.md](../../../microagent/fx-microharness/docs/technical-design.md), "Network semantics"). The two never reach each other.
- **The core port is the harness's own way out (since 4.4.0).** `core_rules` is a second list of the same rule shape, for a third listener, `core_port`: the one the cores (the model-API calls) use, so the AI's network rules (`rules`, from `[toolbox] rules`) and the harness's (`core_rules`, from `[harness] rules` and the providers' hosts) are separate. The proxy knows a request's kind from the port it came in on, with no token. Build the line with `proxy_wire::rules_line_with_core` and read it with `proxy_wire::rules_and_core_from_line` (`rules_line` and `rules_from_line` are the no-core forms, unchanged); `Ready::with_core_port` sets the port. Additive: an old proxy ignores `core_rules`, and a harness uses `port` for the cores when `ready` has no `core_port`; `core_rules` is left out of the line when empty, and a proxy with no core listener leaves `core_port` out of `ready`. The toolbox keeps `port` and `open_port`.
- **The harness's rules and a provider's host.** `[harness] rules` is a list in the `[toolbox] rules` shape with `op = "network"` only (technical design, "The merge rules"). `policy::provider_host_rule(api_url)` gives the allow rule for a provider's host and port (https 443, http 80, an explicit port as given; `source = "provider"`), marked `private` for `localhost`, `*.localhost` and a loopback, private, link-local or Tailscale (100.64.0.0/10) IPv4 literal, so a model server on this machine or LAN works; any other host that resolves to a private address needs its own `[harness] rules` entry with `private = true`. A URL that is not http(s), has no host or a bad port, or names an IPv6 literal is an error.
- **No report comes before `ready`.** A listener that could not bind is a report right after `ready`, with `"event": "fatal"`; microharness shows it as the "network proxy could not start" warning at session start.
- **Ports flow one way.** microharness passes `port` to the claude core's `--proxy-port`, to microloop's cage and `HTTPS_PROXY`, and both ports to every toolbox spawn (`--proxy-port`, `--open-proxy-port`; the long-lived one and one-shot runs alike), which points its sandboxed and unsandboxed children at them. Neither core starts without `port`.
- **Reports flow up its own stdout.** microharness's reader thread shows each one on the console (`net: DENIED …`, `net: allowed (unsandboxed) …`; quiet hosts stay off it). The toolbox's control link carries no network traffic at all.
- **It dies with the session.** microharness closes the proxy's stdin as the session shuts down (killing it only if it lingers); a dead harness closes the pipe the same way. A proxy that exits on its own takes both ports with it (fail closed): microharness says so, and later spawns get no ports.

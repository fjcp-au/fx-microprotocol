# Code split proposal (split B, first step)

Status: arch approved this proposal on 2026-11-16, and steps 1 and 2 are released as 2.3.0. Step 4 (with the removals) is released as 3.0.0; step 3, the clients' switch, is arch's to schedule. Its aim:

- a wire change no longer rebuilds utility code
- a sandbox fix no longer reaches clients that don't use it
- each part has a clear owner

Sources: the clients' source, read-only, at their checkouts in `fx-agents/`. The module-to-client map was made by scanning each client for `microprotocol::` paths and `use microprotocol as tp;` uses; the module-to-module edges by scanning `crate::` paths in non-test code.


## Client abbreviations

| Short | Repo            | Crates                                                     |
| ----- | --------------- | ---------------------------------------------------------- |
| miha  | fx-microharness | `microharness-core`, `microharness-convos`, `microharness` |
| micl  | fx-microclaude  | the core                                                   |
| milo  | fx-microloop    | the core                                                   |
| mito  | fx-microtoolbox | the toolbox                                                |
| nmcp  | fx-nanomcp      | the MCP server                                             |
| mipy  | fx-microproxy   | the proxy                                                  |
| mics  | fx-microscope   | `microscope`                                               |
| maha  | fx-macroharness | `macroharness-core`                                        |

The clients pin mitp by git tag; none uses a path dependency.


## Map: module to clients

x = used by runtime code; t = test-only. `miha-core` and `miha-convos` are shown apart because only the core needs most of it.

| Module         | Clients                                                                |
| -------------- | ---------------------------------------------------------------------- |
| browse         | maha                                                                   |
| cage           | miha-core, micl                                                        |
| clock          | miha-core, miha-convos, milo, mito, maha                               |
| config_tiers   | miha-core; t: miha, milo (`tier_files`)                                |
| context        | miha-core, micl, milo                                                  |
| core_wire      | miha-core, micl, milo; t: miha                                         |
| editor         | miha-core, mito, maha                                                  |
| entry          | miha-core, micl, milo, mics, maha                                      |
| file_session   | miha-core, miha-convos (`About`, `META_KEY`), maha                     |
| lib constants  | every client (binary names, protocol numbers); nmcp uses only these    |
| locations      | miha-core, miha-convos, micl, milo, mito, maha; t: miha, mics          |
| net            | miha-core, milo, mito                                                  |
| policy         | miha-core, mito, mipy; t: miha                                         |
| provider       | miha-core, milo                                                        |
| proxy_wire     | miha-core, mito, mipy; t: miha                                         |
| pyfmt          | miha-core, miha-convos, micl, milo, mito, mics, mipy                   |
| pyjson         | none directly (reached through `scripts::json_error`)                  |
| replay         | miha-core, maha                                                        |
| roots          | miha-core, mito, maha                                                  |
| scratch        | miha-core, maha                                                        |
| scripts        | miha-core, miha-convos, mito; milo uses `json_error` and `py_str` only |
| segment        | miha-core, maha                                                        |
| sessionlog     | miha-core, micl, milo                                                  |
| shell          | miha-core, mito, maha                                                  |
| spawn          | miha-core, milo, mito; mics uses `OutputStream` and `take_abort` only  |
| toolbox_config | miha-core, mito; t: miha                                               |
| ui_events      | miha-core, micl, milo, mics, maha                                      |
| viewer         | mito, maha                                                             |
| wire           | miha-core, mito                                                        |
| workdir        | miha-core, miha-convos, mito, mics, maha                               |

What the map says:

- **Sandbox code** (`policy`, `toolbox_config`, `config_tiers`, `scripts`, `roots`, `proxy_wire`) is used by miha-core and mito, plus mipy (`policy::{SandboxRule, could_allow_network, rules_from_json}` and `proxy_wire`), and, for two small functions, milo and miha-convos (`scripts::json_error`, `py_str`). A correction to the brief: mipy does use sandbox code. micl uses `cage` (`Cage`, `Filter`, `SANDBOX_EXEC`, `real`, `regex_escape`).
- **Wire-only clients** are micl, mics and nmcp: they need `entry`, `ui_events`, `context`, `core_wire` and a few utilities, and nothing of the sandbox rules.
- **Utilities** (`clock`, `pyfmt`, `locations`, `workdir`, `spawn`, `net`, `sessionlog`) are used by nearly every client, and are all leaves or near-leaves.


## How the modules depend on each other

Non-test edges inside the crate:

| Module         | Depends on                                                                                          |
| -------------- | --------------------------------------------------------------------------------------------------- |
| browse         | entry, workdir                                                                                      |
| cage           | locations (`home_dir`)                                                                              |
| config_tiers   | locations, policy (`SandboxRule`), pyfmt, toolbox_config (`SandboxEnv`)                             |
| context        | entry, pyfmt, spawn (`MAX_TOOL_RESULT_CHARS`)                                                       |
| core_wire      | provider (`ApiProvider`), context, entry                                                            |
| editor         | viewer (`Detail`)                                                                                   |
| entry          | clock, ui_events (`NetReport`)                                                                      |
| file_session   | clock (`parse_stamp`)                                                                               |
| policy         | locations, pyfmt, roots (`Roots`)                                                                   |
| proxy_wire     | policy (`SandboxRule`)                                                                              |
| replay         | entry                                                                                               |
| roots          | locations, policy (`PlaceholderError`), pyfmt, toolbox_config (`nearest`)                           |
| scratch        | clock, locations, workdir                                                                           |
| scripts        | locations, pyfmt, pyjson                                                                            |
| segment        | clock, entry                                                                                        |
| sessionlog     | clock, pyfmt, locations (`state_dir`)                                                               |
| shell          | context (`strip_ansi`), workdir                                                                     |
| spawn          | pyfmt                                                                                               |
| toolbox_config | config_tiers, locations, policy, pyfmt                                                              |
| ui_events      | editor, entry, proxy_wire (`Ready`), shell (`Refusal`, `RunState`), spawn (`OutputStream`), workdir |
| wire           | pyfmt, scripts (`py_str`)                                                                           |

Leaves: `clock`, `locations`, `net`, `provider`, `pyfmt`, `pyjson`, `viewer`, `workdir`.

Cycles inside the crate today, which any split has to break:

- `entry` and `ui_events` refer to each other; both are wire, so they stay together.
- `policy`, `roots`, `toolbox_config` and `config_tiers` form one cluster: `policy`→`roots` (`Roots`), `roots`→`policy` (`PlaceholderError`) and →`toolbox_config` (`nearest`), `toolbox_config`↔`config_tiers`. All four are sandbox, so they stay together, but `roots` is also used on its own and is better placed lower (see below).
- `ui_events`→`proxy_wire` (a trivial `From<Ready> for ProxyPorts`) and `proxy_wire`→`policy` make the wire reach into the sandbox cluster. This one has to be cut.


## Proposed parts

Split into crates of the one workspace and repo, so there is one tag, one pin per client, one `CHANGELOG.md` and one wire policy.

| Crate                   | Holds                                                                                                                                                                                    | Depends on                        | Owner               |
| ----------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------- | ------------------- |
| `microprotocol`         | the wire: `ui_events`, `core_wire`, `entry`, `editor`, `viewer`, `browse`, `shell`, `replay`, `segment`, `context`, `provider`, `wire`, `scratch`, `file_session`, and the lib constants | `microprotocol-util`              | mitp                |
| `microprotocol-util`    | `clock`, `pyfmt`, `pyjson`, `locations`, `net`, `spawn`, `sessionlog`, `workdir`, `cage`, and `roots` (with `PlaceholderError` and `nearest` moved down into it)                         | nothing of ours (`libc`, `serde`) | mitp                |
| `microprotocol-sandbox` | `policy`, `toolbox_config`, `config_tiers`, `scripts`, `proxy_wire`                                                                                                                      | `microprotocol-util`              | mito (later, maybe) |

Notes on the placement:

- **Wire stays in `microprotocol`**, under the same name, so every pin and every `use microprotocol as tp;` keeps working. It is the only crate the wire policy governs.
- **Util is a leaf crate**: no module in it depends on the wire or the sandbox. Changes to it are rare and additive.
- **Sandbox leaves the wire**: a sandbox fix then reaches only clients that depend on that crate: miha-core, mito and mipy, plus the testkit (dev-only).
- **Where `cage` goes**: into util. It needs only `locations::home_dir`, and its users (miha-core and micl) are not the sandbox-rules users. Putting it in the sandbox crate would make micl depend on the rules code for a profile builder. If it later proves mito's or miha's, it can move there.
- **Why a second crate, not a separate repo**: separate repos would multiply tags, pins and changelogs across eight clients, and the testkit would have to reach into several of them. The sandbox crate can leave to mito's or miha's repo later, since its users are few, and nothing in the split blocks that.
- **Why util and sandbox are both split off**: with util alone split off, the sandbox rules would still ride on every wire change. With the sandbox alone split off, it would still need `roots` and the utilities from the wire crate, which would make the sandbox depend on the wire. The cycle cut below needs util under both.

Changes to code that make this possible:

- **`roots`**: move `PlaceholderError` out of `policy`, and `nearest` out of `toolbox_config`, into `roots` (or a small private module of util); `policy` and `toolbox_config` re-export them. `roots` then needs only `locations` and `pyfmt`, so it sits in util, and the `policy`↔`roots` cycle is gone.
- **`scripts`**: move `py_str` into `pyfmt` and `json_error` into `pyjson`; `scripts` and `wire` import them from util. milo and miha-convos then need nothing from the sandbox crate.
- **`proxy_wire`**: the wire's `ui_events` must not depend on the sandbox crate. Drop `From<Ready> for ProxyPorts`: its one user is miha (`tools/netproxy.rs`), which builds `ProxyPorts` itself. This is a Rust-API change only; the wire format is untouched. `proxy_wire` then moves whole to the sandbox crate, as all of its users (miha-core, mito, mipy) also use `policy`.
- **`file_session`**: after the removals below, it needs no `toml`; `clock::parse_stamp` is its only internal dependency.

Cycle check on the result:

- `microprotocol` → `microprotocol-util`
- `microprotocol-sandbox` → `microprotocol-util`
- nothing depends on `microprotocol` from util or sandbox, and neither depends on the other, so there is no cycle.
- the wire crate does not use the sandbox crate after the `From<Ready>` impl goes, which the module scan above confirms (`ui_events` was its only reach).
- `microprotocol-testkit` depends on `microprotocol` and `microprotocol-sandbox` (it uses `config_tiers::{with_defaults_header, check_defaults, defaults_body, DefaultsCheck, check_header, MICROSPACE_FORMAT}` and `toolbox_config::load_toml`); clients use it as a dev-dependency only.

External dependencies per crate:

| Crate                   | External dependencies                                         |
| ----------------------- | ------------------------------------------------------------- |
| `microprotocol`         | `serde`, `serde_json`, `regex` (`context`)                    |
| `microprotocol-util`    | `libc` (`clock`, `locations`, `spawn`), `serde`, `serde_json` |
| `microprotocol-sandbox` | `regex`, `sha2`, `toml`, `yaml-rust2`, `serde`, `serde_json`  |

(Exact lists to be settled when the crates are cut; `file_session` drops `toml`, `cage` brings none.)


## Also to remove

Both were moved to `microharness-convos` by miha v1.110.0, and no client uses mitp's copies.

- **`file_session::FilesIndex`**, its `rebuild`, `render` and `parse`, and the private `IndexFile` and `parse_rfc3339`, with the consts `INDEX_FILE`, `INDEX_FORMAT` and `INDEX_VERSION`.
  - miha-convos has its own `microharness_convos::files::FilesIndex` and its own `INDEX_*` consts ("mitp's `FilesIndex`, moved here"), and maha imports `FilesIndex` and `INDEX_FILE` from `microharness_convos::files`.
  - No client names `file_session::FilesIndex` or `file_session::INDEX_*`; miha-convos uses only `file_session::About` and `META_KEY`.
- **`scratch::title`** (the newest-scratch lookup): miha-convos has its own `newest_name`. The rest of `scratch` is still used (`FLAG`, `macrospace`, `make`, `Refusal`, the frames, the templates).
- **To consider, not part of this ask**: `file_session::Relink`. maha defines its own `Request::Relink`, and nothing names mitp's struct, but it is a documented wire shape, so it stays unless arch says otherwise.

Removing a `pub` item is breaking under the wire policy, so both go in the same major as the module moves (step 4), not before; arch settled this on 2026-11-16. `From<Ready> for ProxyPorts` stays until step 4 as well, and is listed there.


## Order of steps

Every step keeps all clients building: the old paths keep working until the last step. Each step is one release of mitp unless noted.

| Step | Change                                                                                                                                                                                                                 | mitp release | Client repos touched            |
| ---- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------ | ------------------------------- |
| 0    | Done in step 4: removed `FilesIndex` and its consts, `scratch::title`, `From<Ready> for ProxyPorts`. Before it, miha replaces its one use of the `From`.                                                               | with step 4  | miha (one line)                 |
| 1    | Done: cut `microprotocol-util`: move the util modules and the moved items; `microprotocol` re-exports each as `pub use microprotocol_util::clock;` and so on. Same paths for every client.                             | minor        | none                            |
| 2    | Done: break the cycles (`PlaceholderError`, `nearest`, `py_str`, `json_error` in util) and cut `microprotocol-sandbox`; `microprotocol` depends on it to re-export the old paths and for `From<Ready> for ProxyPorts`. | minor        | none                            |
| 3    | Clients switch their imports and pins, one repo at a time: wire-only clients (micl, mics, nmcp) first, then milo, mipy, maha, mito, and miha last. Each takes the new crates it needs.                                 | none         | one repo per client change      |
| 4    | Done: removed the re-exports and the wire's dependency on the sandbox crate.                                                                                                                                           | major        | none (clients already switched) |

Details:

- **As built (steps 1 and 2)**: one change, additive, so one minor release once arch says "test and release".
  - `distance` and `nearest` went into a new util module `hints`, not `roots`; `toolbox_config` re-exports `nearest`.
  - `PlaceholderError` is now defined in `roots` and re-exported by `policy`; `py_str` is in `pyfmt` and `json_error` in `pyjson`, both re-exported by `scripts`. Every old path and the root globs still resolve.
  - `roots::split_root` became `pub`, since the sandbox crate uses it.
  - The wire crate's tests stay in `crates/microprotocol/tests/` and use the re-exported paths; the testkit is unchanged and still reaches the moved items through the re-exports, so step 4 moves it to the new crates.
  - Checked by building micl and miha's tree against this branch by path copies (micl builds; miha stops at its own unrelated in-progress errors).
- **As built (step 4)**: the re-exports and the root globs are gone, the wire crate depends on util only (the sandbox crate is a dev-dependency for its tests), the testkit depends on the sandbox crate, and `toolbox_config.rs` moved to the sandbox crate's tests; `toolbox_protocol.rs` stays in the wire crate, since it mixes wire and sandbox items. Scan of the clients (read-only, path copies of their working trees): one break, a test of milo (`tests/binary.rs`, `microprotocol::config_tiers::tier_files`), which needs `microprotocol-sandbox`; the rest build unchanged.
- **Legacy sweep 3**: the sandbox crate no longer re-exports `PlaceholderError` (from `policy`), `py_str` and `json_error` (from `scripts`) or `nearest` (from `toolbox_config`); they are named in the util crate. The util crate's root globs `locations::*` and `spawn::*` stay: the clients use them as the paths of their own code.
- **Step 3 order**: micl, mics, nmcp, milo and maha need only the wire and util crates; mito and mipy add the sandbox crate; miha needs all three. A client can switch whenever it likes between steps 2 and 4, and the old paths work until step 4.
- **Pins**: during step 3 a client may pin step 2's tag while another pins an older one; that is safe only because the wire types are the same types, re-exported, not copies (see the risks).
- **Release rule**: each of these is a release, so they wait for arch's "test and release" and a scheduled window. Step 1 and step 2 can be one release if arch prefers fewer rebuilds.


## Risks

**Breaking for a client**

- **Root glob re-exports**: the lib root re-exports `locations::*`, `policy::*`, `scripts::*`, `spawn::*` and `wire::*`, so clients write `tp::Item` for items of those modules. The wire crate has to keep those globs through step 3, for the sandbox and util items, and step 4 breaks every `tp::` use of them. Step 4 therefore needs a full scan of the clients for `tp::` paths, and the changelog must list them.
- **Struct literals**: maha builds `Roots` by struct literal; a field added in 2.2.0 already needed its change. Moving `Roots` between crates keeps the type but any further field is a build break for maha. Prefer a constructor or `Default` before step 2.
- **Type identity**: if a client's own crates, or a client and the testkit, end up with two versions of a crate (different tags), types such as `Roots` or `SandboxRule` do not unify and the build fails with unhelpful errors. Clients that pin different tags today (mics v2.1.0; nmcp, micl, milo and mipy v2.0.0) must not share a crate graph with a newer one. Cutting util and sandbox from the same repo and tag keeps this within one pin per client.
- **`include_str!` templates**: `scratch` embeds `scratch/*.toml` and `AGENTS.md` by relative path; they stay with `scratch` in the wire crate, so nothing moves. Anything that moves with `config_tiers` (its defaults header and fixtures) must carry its fixture paths.
- **Testkit**: it depends on `config_tiers` and `toolbox_config`, so it gains a dependency on the sandbox crate; clients that use it as a dev-dependency need nothing else, but its version moves in step.
- **Fixtures and docs**: `docs/fixtures/` and `protocol-catalog.jsonl` stay with the wire; tests that load them from the sandbox side (`tests/toolbox_config.rs`, `tests/scratch.rs`, `tests/editor_fixtures.rs` use `config_tiers`) move or reach across and need care.
- **Test layout**: the integration tests in `crates/microprotocol/tests/` use several modules at once (`scratch.rs` uses `clock`, `config_tiers` and `toolbox_config`); after the split they depend on the sandbox crate as a dev-dependency or move.

**Touching the wire**

- **No wire format change**: only module and crate paths move; serde derives, field names and shapes are untouched. The `From<Ready> for ProxyPorts` removal is a Rust API change only.
- **Wire policy**: moving public items between crates is a Rust-level breaking change, so step 4 is a major by the policy; steps 0 to 3 are additive, because the old paths remain. The CHANGELOG entry of each step must still say which programs rebuild (none need to for steps 1 and 2 until they take the new tag) and which pins move.
- **Which programs rebuild afterwards**: a wire change rebuilds `microprotocol` and its dependents only; a util change rebuilds everything (rare); a sandbox change rebuilds miha-core, mito and mipy only. That is the point of the split.

**Process**

- **Many repos change in step 3**: each client change is its own commit and review; they can go one at a time.
- **Cost**: more crates to version in one workspace is little extra work, but the release script, `docs/technical-design.md` and the release gate's coverage floor need updating to name the new crates.

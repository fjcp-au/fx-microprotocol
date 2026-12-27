# fx-microprotocol technical design

What the repo does for its users, and what it promises them, is [functional-design.md](functional-design.md); the wire protocols themselves are specified in their own docs (`docs/core-protocol.md`, `docs/segment-format.md`, `docs/working-directory.md`, `docs/markdown.md` (which text is Markdown), one doc per feature) and in the fixture catalog `docs/protocol-catalog.jsonl`, which the tests read. This doc covers how the repo is built: the workspace and its modules, the script tool definitions, the config and rules loaders, and testing.


## Workspace

The members, none published (`publish = false`), share one
`[workspace.package]` block --- `rust-version` 1.87, edition 2021, licence
MIT. The code split follows `docs/split-proposal.md` (steps 1, 2 and 4 are released, step 4 as v3.0.0; the wire crate no longer re-exports the moved modules, so a client names each crate it uses):

- `crates/microprotocol-util` --- the leaf: `audit`, `cage`, `claude_accounts`, `clock`, `datacheck`, `hints`, `locations`, `mcp_names`, `mcp_policy`, `net`, `pyfmt`, `pyjson`, `roots`, `sessionlog`, `spawn` and `workdir`. Depends on `libc`, `serde`, `serde_json`, `sha2` (the audit log's chain, `audit::helpers_sha` and the request hashes) and `tracing` (the session log's events); dev-depends on `tempfile`.
- `crates/microprotocol-log` --- the suite's plain logs ([logging.md](logging.md)): the line, the levels, the file names and the shared writer. Depends on `libc` and `microprotocol-util` (for `clock`); dev-depends on `serde_json` and `tempfile`.
- `crates/microprotocol-sandbox` --- the sandbox and toolbox side: `config_tiers`, `mcp_config`, `policy`, `proxy_wire`, `scripts` and `toolbox_config`, and the shipped defaults (`shipped/`). Depends on `microprotocol-util`, `regex`, `serde`, `serde_json`, `sha2`, `toml` (order-preserving, for the `[toolbox]` rules loader) and `yaml-rust2`; dev-depends on `tempfile`. It never depends on the wire crate.
- `crates/microprotocol` --- the wire: the frames, the conversation record and the session kinds (the module map is below). Depends on `microprotocol-util`, `regex`, `serde` and `serde_json` (order-preserving); dev-depends on `microprotocol-sandbox`, `libc`, `tempfile` and `toml` (tests only). It re-exports nothing from the other two crates: `clock`, `locations`, `spawn` and the rest are `microprotocol_util::…`, `policy`, `scripts`, `config_tiers` and the rest are `microprotocol_sandbox::…`, and the lib root globs only `wire::*`. It never depends on the sandbox crate outside its tests; its tests of the toolbox protocol, the scratch rows and the editor fixtures use both crates.
- `crates/microprotocol-testkit` --- the test fixtures (`Env`, `FakeModel`, `Pty`, `norm`, `serial`, `mcp_fixture` and the `mcp-fixture-server` binary). Depends on `libc`, `microprotocol-sandbox` (for the tier 1 header and the tiers), `microprotocol-util`, `regex`, `serde_json` and `tempfile`. Not a dependency of the other crates; a repo takes it as a dev-dependency beside the crates it uses.

The shared dependency set is deliberately small: the crates must stay leaves
(no fx-agents crate above them), so every consumer's dependency graph stays
simple.

**No data of its own** (fresh install, not migrations: fx-agents-arch `docs/fresh-install-design.md`): these crates are libraries with no binary, so they have no `--check-data` and no startup refusal. They read only the current format of what they parse (config version 2 only, the segment header's one version, the session log's header) and carry no migration, fallback or old-name code. They do hold the shared check a program's `--check-data` is built on, below.


### The shared data check

Each check is read-only and applies the same test as the load it mirrors, so a program that refuses to start on a finding never disagrees with its `--check-data`.

- `microprotocol_util::datacheck` --- `DataFinding { path, reason }` (one per file that would be refused) and the output side: `lines(&[DataFinding]) -> String` (one JSON object `{"path","reason"}` per line), `report(&findings, &mut out) -> i32` and `run(check, &mut out, &mut err) -> i32`, which also turns a check that itself failed (`Err(message)`) into `error: the data check failed: …` on `err`. The exit codes are `EXIT_CURRENT` 0, `EXIT_FOUND` 1 and `EXIT_FAILED` 2. `finding_from_error(path, message)` makes a finding from a loader's `error: <path> …` message
- `microprotocol_sandbox::config_tiers::check_data(&[TierFile]) -> Vec<DataFinding>` --- one finding per tier file `load_tier` would refuse (a missing file is none)
- `microprotocol::segment::check_conversation(&Path) -> Vec<DataFinding>` --- one finding when the conversation's current segment would be refused by `segment::load`: another format or version, no header, a damaged line, no segment, or unreadable. A torn last line is not one (loading repairs it)
- `microprotocol_util::sessionlog::check_log(&Path) -> Vec<DataFinding>` --- deprecated: a session log is no longer a file, so it always returns none

A program lists every location it reads, collects the findings, and passes them to `datacheck`. The same function runs at startup, where any finding is a refusal to start:

```rust
use microprotocol_sandbox::config_tiers;
use microprotocol_util::datacheck::{self, DataFinding};

fn check_data(dotdir: &Path) -> Vec<DataFinding> {
    config_tiers::check_data(&config_tiers::tier_files(Some(dotdir)))
}

fn main() {
    if std::env::args().any(|a| a == "--check-data") {
        let findings = check_data(&dotdir(), &log_path());
        std::process::exit(datacheck::run(|| Ok(findings), &mut std::io::stdout(), &mut std::io::stderr()));
    }
}
```

When the check can fail (a directory it cannot list), return `Err(message)` from the closure and `run` exits 2.

`microprotocol::VERSION` is `env!("CARGO_PKG_VERSION")` --- this workspace's
version, and no other crate's: an executable that wants its own release
version takes it from its own package (as `mica_agent::VERSION` does).


## The wire crate's modules

Each module holds the types of one protocol or feature, with its spec beside it; the lib root globs only `wire::*`, so a consumer names the module (`microprotocol::pacing::Pacing`).

| Module         | What it holds                                                                                            | Spec                                                   |
| -------------- | -------------------------------------------------------------------------------------------------------- | ------------------------------------------------------ |
| `wire`         | the tool-request vocabulary: the runner protocol version, the default page, the untyped-argument readers | `docs/core-protocol.md`                                |
| `core_wire`    | the core protocol, MICA and a core on the core's stdio                                                   | `docs/core-protocol.md`                                |
| `provider`     | an inference provider, resolved, as MICA hands it to a core                                              | `docs/core-protocol.md`, `docs/model-tiers.md`         |
| `ui_events`    | the front-end protocol: the core's events, the human's gates and the requests                            | the feature docs (`docs/turn-context.md` and the rest) |
| `entry`        | the conversation record's entries                                                                        | `docs/segment-format.md`                               |
| `segment`      | segment files: loading, repair of a torn line, `check_conversation`                                      | `docs/segment-format.md`                               |
| `context`      | the context rule: how a segment's entries become the model's messages                                    | `docs/segment-format.md`                               |
| `replay`       | the replay's caps                                                                                        | `docs/segment-format.md`                               |
| `agents`       | starting agents, the session summary and its fields                                                      | `docs/agent-starting.md`, `docs/starts-with.md`        |
| `packages`     | agents as packages on disk                                                                               | `docs/agent-packages.md`                               |
| `file_session` | file sessions: a conversation's `about`, the `files.toml` index, file mode's lines                       | `docs/file-sessions.md`, `docs/starts-with.md`         |
| `repair`       | re-pairing a moved file or folder                                                                        | `docs/file-sessions.md`                                |
| `editor`       | the `editor` session kind's frames                                                                       | `docs/editor-protocol.md`                              |
| `viewer`       | the `viewer` session kind's frames                                                                       | `docs/viewer-protocol.md`                              |
| `resume`       | the `resume` session kind's frames: the queue after a relaunch                                           | `docs/resume-queue.md`                                 |
| `audit`        | the `audit` session kind's frames (the log itself is `microprotocol_util::audit`)                        | `docs/audit-log.md`                                    |
| `browse`       | browsing a window's disk from a front end that has none                                                  | `docs/browse.md`                                       |
| `shell`        | a folder session's shells                                                                                | `docs/shells.md`                                       |
| `scratch`      | scratch microspaces                                                                                      | `docs/scratch.md`                                      |
| `mcp`          | the MCP client's control messages                                                                        | `docs/mcp-client.md`                                   |
| `limits`       | usage limits and cold-resume gates                                                                       | `docs/limits.md`, `docs/usage-limits.md`               |
| `worker`       | workers                                                                                                  | `docs/workers.md`                                      |
| `place`        | the human's place                                                                                        | `docs/place.md`                                        |
| `pacing`       | pacing the agents to the quota left                                                                      | `docs/pacing.md`                                       |
| `emergency`    | the emergency provider, and every Claude account's figures                                               | `docs/emergency-provider.md`                           |

**Decoding, in every module:** an enum read from the wire has an `Other` (or `Unknown`) arm under `#[serde(other)]`, and a field added after a shape first shipped is optional on decode and skipped when empty, so a line from a later release reads in an earlier build (`docs/wire-policy.md`). A request a program must answer decodes leniently and is refused after decoding (as `pacing::Change::check` does), so an unknown word gets an answer rather than a line nobody can reply to.


## Script tool definitions

`scripts::script_tool_definition` turns a curated or shipped script's front matter into the tool the model sees, so the definition alone carries what the system prompt's script manifest says (v1.66.0):

- `args:` become the parameters, in front-matter order; `injected:` never shows
- A declared `stdin:` publishes a `stdin` parameter whose description is `standard input for the script (EOF when omitted): <declaration>`
- A declared `stdout:` ends the description, after a blank line: `<description>\n\nstdout: <declaration>`
- The tier (safe, reported, unsafe: the directory a script is in, docs/reported-scripts.md) is not part of the definition: it decides how a run is logged and where it runs, never the tool the model sees. A `report:` key (a bool) is retired (since v4.6.0): still parsed so an old script loads (`TrustedScript::report`, `TrustedScript::report_key`), anything but `true` or `false` is still a load error, and the toolbox warns on it (`scripts::report_deprecation`) and ignores it
- It is a pure function of the front matter: the same scripts give the same bytes. The tool list heads every request, so any change rewrites the prompt cache behind it
- `script_tool_twin` replaces the description wholesale ("twin of NAME: identical arguments and result ..."), so a twin points at its sandboxed form rather than repeating the stdout note

**The kinds of shipped tool (the unsandboxed-only kind since v4.2.0).** The shipped tier holds four kinds, and `scripts::unsafe_tool_definitions(script)` is the one place that turns a script of it into the definitions the model is offered, so the harness and the toolbox agree:

- **A tool with a twin** (`OWN_TOOL_NAMES`: `read-file`, `fetch-url` and the others): offered as itself, then as its `-unsandboxed` twin (`script_tool_twin`); `has_own_tool` is true for both names, `has_twin` for the bare one
- **A file primitive** (`FILE_MODE_SCRIPTS`): offered as itself only, in a file session only; `has_twin` is false (docs/file-sessions.md)
- **An unsandboxed-only tool** (`UNSANDBOXED_ONLY_SCRIPTS`: `render-web-page` (`browse-website` before v6.7.0) and the `chrome-…` tools): offered only as `<name>-unsandboxed`, never bare, with its own front-matter description (not a twin's); `is_unsandboxed_only` is true for the bare name, `has_own_tool` is true for the `-unsandboxed` name only, and `has_twin` is false for both. A call to the bare name gets `unsandboxed_only_refusal` ("unknown tool"). The human's y/N comes from the kind: `needs_human_approval(base, sandboxed)` is true for the kind whatever the call's `sandboxed` flag says, so no flag value runs it unasked. It is not for a file session: the harness leaves it out of a file session's tool list (it knows the tool by `is_unsandboxed_only` on the name without its suffix)
- **A tool that takes no pass** (`NO_PASS_SCRIPTS`: `chrome-open`, `chrome-read`, `chrome-screenshot`, `chrome-act`, `chrome-tabs`, `chrome-close`, all of them unsandboxed-only; since fx-microprotocol 5.7.0): `takes_pass(name)` is false for each, by the bare name or the `-unsandboxed` name the model calls, and true for every other name. The harness's five-minute pass (the `5` answer to an approval) must not cover a call of such a tool, and a pass already open must not let one through: every call asks the human, so one `5` on an unrelated command cannot open the logged-in Chrome ungated. The data is here, so a harness asks `takes_pass` and keeps no list of its own. An older harness ignores it and keeps its behaviour (the pass covers every unsandboxed call)
- **The read pass** (`SITE_READ_PASS_SCRIPTS`, `SITE_READ_PASS_ACTIONS`; since fx-microprotocol 5.7.0): `read_pass_covers(name, arguments)` is true for `chrome-read`, `chrome-screenshot` and `chrome-tabs` always, and for `chrome-act` only when its `action` argument is `scroll`; it is false for every other call (`click`, `type`, `key`, `select`, `back`, a missing or unknown action, and any other tool). The name is the bare or the `-unsandboxed` name, as for `takes_pass`, so the harness keeps no list of its own. At a per-call prompt for such a call the harness may offer an extra answer that approves those read-only calls until the Chrome session ends; the grant and its end are the harness's
  - **Per host:** `chrome-read`, `chrome-screenshot` and `chrome-act` each take a required `host`, checked against the tab by the toolbox before it reads (a call whose tab is on another host is refused), so the pass is per host
    - **What "host" is:** the URL's hostname, lowercased, with no scheme or port, compared exactly, with no subdomain matching, so `www.example.com` is not `example.com`. A mismatch fails safe: a refusal or an extra prompt, never a wider pass
    - **A covered kind with no usable `host`** (missing, not a string, or one with no granted pass): `read_pass_covers` says the kind, not the grant, so miha never covers such a call by a read pass; it prompts, or mito refuses
  - **`chrome-tabs`** lists every tab and has no host, so its pass is per Chrome session: once any read pass is granted in the session, `chrome-tabs` is covered until the session ends
  - It is a narrower grant than the five-minute pass, which still covers none of these tools
  - **On the wire:** the `approve` request's optional `read_pass_host` says the harness offers the pass at this prompt (absent: not offered; present and empty: offered with no host to name, as at `chrome-tabs`), and `r` (`ui_events::DECISION_READ_PASS`) is the `decision` answer that takes it (docs/read-pass-answer.md)
  - **Five minutes:** the `approve` request's optional `five_minutes` says whether a `5` opens the pass (docs/approve-five-minutes.md)
- **A curated script** (global, macrospace or microspace tier; a name at two levels is a `ScriptCollisionError`): offered as itself and its twin, unless its own name already ends in `-unsandboxed`

`render-web-page`'s front matter is `shipped/render-web-page.frontmatter` (the old name `browse-website` is still recognised for one release: `RENAMED_TOOLS`, `current_name`): `url` (required), `offset` and `limit`, as `fetch-url`'s, and no `format`. It is a tool of the toolbox (fx-microtoolbox), which renders the page in headless Chrome; no wire frame changes, since an approval prompt is the same message whatever the tool.

The `chrome-…` tools' front matter (`shipped/chrome-*.frontmatter`) follows arch's `docs/chrome-driving-design.md`, "The tool surface": `chrome-open` (`url` required; `new_tab`, `sign_in`, `purpose`), `chrome-read` (`host` required; `tab`, `format`, `offset`, `limit`), `chrome-screenshot` (`host` required; `tab`, `full_page`; its result carries an attachment, as `read-binary`'s), `chrome-act` (`action` and `host` required; `tab`, `ref`, `element`, `text`), `chrome-tabs` (none) and `chrome-close` (`tab`). The names, arguments and descriptions are what the model is offered; the toolbox that runs them (fx-microtoolbox) and its `[toolbox.chrome] enabled` setting are not in this repo. The harness must not offer them where Chrome is not enabled; until the toolbox serves them, a call fails there.

`scripts::script_call_error(script, arguments, has_stdin) -> Option<String>` is the one check of a call against that front matter (v1.67.0), made by both sides: the harness before it runs, and the toolbox --- the boundary --- before it spawns, since a safe script runs on the host without a prompt:

- An argument that is not published (`args:`) is refused, naming the first such (in sorted order) and the published ones: `error: 'NAME' has no argument 'X' --- published arguments: `a`, `b`` (or `(none)`). From v1.69.0 an `injected:` name is refused too: injected values never travel as arguments
- stdin to a script that declares no `stdin:` is refused: `error: 'NAME' does not read standard input --- pass values as arguments (`a`, `b`)` (or `none published`)


### Injected values: their own field, delivered on stdin (v1.69.0)

A script's `injected:` values (credentials, today) never reach its argv, where `ps` and the denial log would show them. The runner request for `run-safe-script` / `run-reported-script` / `run-unsafe-script` carries them in a field of their own, `scripts::INJECTED_FIELD`:

```json
{"name": "push", "arguments": {"repo": "x"}, "stdin": "the payload", "injected": {"api_key": "sk-..."}}
```

- `arguments` holds only what the model passed; `injected` is an object of strings keyed by the script's `injected:` names, filled in by the harness. The model never sees or sets it
- `scripts::injected_call_error(script, injected) -> Option<String>` checks it, on both sides: a key the script does not declare is refused (`error: 'NAME' declares no injected argument 'X' --- declared: `a`` or `(none)`), and so is a value that is not a string. Messages name keys, never values
- A declared name the request leaves out (its source did not resolve) is refused too, before anything spawns, naming the credential and where it was looked for, never a value: `error: 'NAME' needs the injected credential 'X', which did not resolve (looked for: credentials/x)`
- `scripts::injected_stdin(script, injected, stdin) -> String` builds the script's standard input, so the format lives in one place

**The stdin contract, for script authors:**

- A script that declares `injected:` reads **one line** first: a compact JSON object of strings, in declaration order, every declared name present (an unresolved one never gets this far), then `\n`. The line is always there, even when the call carries no stdin
- After it comes the script's own stdin, unchanged (only for a script that also declares `stdin:`; otherwise nothing)
- Read the line with `sys.stdin.readline()` and `json.loads` it, then keep reading through `sys.stdin` (never fd 0 directly: the text layer may have buffered past the line). Never echo the values
- A script that declares no `injected:` gets its own stdin exactly, as before

The shipped primitives' path arguments are relative to the conversation's working directory (docs/working-directory.md), and where `write-file` may write is the `[toolbox]` sandbox rules' decision.

**`edit-file`'s `anchor` (since v5.18.0).** `shipped/edit-file.frontmatter` publishes an optional `anchor` string, on the single form and in each object of `edits`: `line_start`, `line_end` or `whole_line`. It says where `old_string` must sit in its line, and only the matches there count for the exactly-once rule, so an agent needs no `sed -i 's/^…$/…/'` for it. The description tells the model to change files with `edit-file` and never with `sed -i`, `perl -pi` or a shell redirect over an existing file, and says when to set `anchor`. The rules themselves (an unknown value or a non-string refused, `anchor` beside `edits` refused, null or empty is none, a trailing `\n` in `old_string` counts as a line end) are the toolbox's, fx-microtoolbox `builtins/edit_file.rs`. The top-level argument names the three values in its description (a front-matter argument has no `enum` of its own); the `items` schema of `edits` carries the `enum`.

- **Who serves what:** the harness both builds the tool definition the model sees from the front matter at its pin of this crate, and forwards the call: its `edit-file` dispatch (fx-microharness `tools/dispatch.rs` and `tools::edit_file`) must pass a top-level `anchor` on to the toolbox, only when the model gave one (not null, not empty), or a single-form `anchor` is dropped and the edit runs unanchored. A per-edit `anchor` inside `edits` travels with the raw list. The toolbox runs `edit-file` by its own parameter list, and checks a built-in against no front matter (`script_call_error` is for curated scripts), so the toolbox's own pin of this repo does not matter for `anchor`
- **The floor:** a toolbox older than the one with `anchor` (fx-microtoolbox 1.122.0) drops `anchor` inside a batch silently and refuses a top-level one, so a harness may move its pin to this release only once that toolbox is installed


## The `[toolbox]` rules loader (v1.75.0)

`toolbox_config` reads a microspace's sandbox rules from the config files, so a process other than the harness (the toolbox's `view-file`) gets the chain the harness freezes for its tools. It moved from fx-microharness (`config.rs`, `config/toolbox.rs`, the hints of `config/diagnose.rs`) with its tests, behaviour unchanged; errors are the same messages, as `String`.

```rust
pub fn load_toolbox_rules(root: &str) -> Result<Vec<SandboxRule>, String>
pub fn load_toolbox_chain(root: &str) -> Result<(Vec<SandboxRule>, SandboxEnv), String>
```

- **`load_toolbox_rules(root)`** freezes `root` as the microspace root (`freeze_microspace`, so `$/` and the `$(name)` roots expand against it and the `MICA_MICROSPACE_*` pins are set), then gives the chain of the four tiers (below), each rule `resolved`
- **`load_toolbox_chain(root)`** is the same load, with the merged `[toolbox.env]` rows beside the chain; the warnings of the lines left out (config v2, below) are dropped, since the harness shows them from its own load
- **The built-in rules:** `load_toolbox_chain` puts deny rules (`builtin_rules`) for anything at or under a `*.agent` package and the old store at index 0, ahead of every tier (docs/every-asset-every-level.md, "The built-in rules")
- **An anonymous folder** (no `.microspace/` directory in `root`) gets tiers 1 and 2 alone: config files lying in it are not read
- **A missing file** is an empty one; a malformed one is an error naming the file, the line and the column, quoting the line (never for `secrets/credentials.toml`)

**The pieces**, all public: `load_toml`, `toml_to_json`, `toml_error`, `parse_sandbox_env`, `execute_sandbox_env`, `env_get`, `env_merge`, `is_env_name`, `RESERVED_ENV`, `resolve_rules`, and the typo hints `did_you_mean` and `with_hints` (`nearest` is `microprotocol_util::hints::nearest`). The three-file forms `microspace_sandbox_config`, `sandbox_pipeline` and `toolbox_chain(global, tier)` were removed in v1.83.0: `config_tiers` replaced them, and no repo of the suite called them any more.

- `resolve_rules` follows each path rule's symlinks once, at load, and refuses a resolved path the seatbelt cannot quote (fail closed)

**Decisions:**

- **`toml` is a plain dependency, not a feature:** a feature would have to be switched on in each consumer that loads rules, and a path dependency with a feature off in one workspace and on in another is one more way for two builds of the same crate to differ. The cost is the `toml` crate in the build of the consumers that read no config
- **The env rows execute here:** a rule path may name a row (`${TMPDIR}/...`), so the rules cannot be parsed without running them; the loader returns the rows it ran rather than making a caller run them again
- **Anonymous is decided by the folder**, not by a flag: no `.microspace/` directory. The harness decides it by `--anonymous`, and refuses to open a plain folder without it, so the two agree wherever the harness runs
- **The module is not re-exported from the crate root** (`toolbox_config::load_toolbox_rules`), so its names cannot collide with a consumer's own
- **What stays in the harness:** `shell-path`, `python-path`, the TMPDIR requirement, the transfer directory, safe mode and its warnings, and the check of the merged config's keys. The loader therefore reads files the harness would refuse or run in safe mode over; it never widens what they grant

The tests are `tests/toolbox_config.rs` of the sandbox crate: an integration test, so its freezes of the microspace root never race the unit tests' (one process each under nextest; one lock within it).


## The config in four tiers (v1.82.0; the files of config v2, v1.91.0)

`config_tiers` is the one loader of the config files, over an ordered list of tier files, lowest precedence first. The design is fx-microharness's `docs/config-tiers-design.md`; this crate does its step 1. Config v2 (below) renamed the user-level files and added the macrospace's four.

| Tier | Microspace config                            | Source label                  |
| ---- | -------------------------------------------- | ----------------------------- |
| 1    | `$(user-config)/microspace.toml`             | `global`                      |
| 2    | `$(user-config)/microspace.local.toml`       | `global-local`                |
| 3    | `$(macrospace-config)/microspace.toml`       | `macrospace-microspace`       |
| 4    | `$(macrospace-config)/microspace.local.toml` | `macrospace-microspace-local` |
| 5    | `$(microspace-config)/config.toml`           | `microspace`                  |
| 6    | `$(microspace-config)/config.local.toml`     | `local`                       |

Tiers 3 and 4 exist only in a macrospace; an anonymous folder has tiers 1 and 2. What the two macrospace files and the other levels allow is [every-asset-every-level.md](every-asset-every-level.md).

| Tier | Macrospace config                        | Source label            |
| ---- | ---------------------------------------- | ----------------------- |
| 1    | `$(user-config)/macrospace.toml`         | `macrospace-user`       |
| 2    | `$(user-config)/macrospace.local.toml`   | `macrospace-user-local` |
| 3    | `$(macrospace-config)/config.toml`       | `macrospace`            |
| 4    | `$(macrospace-config)/config.local.toml` | `macrospace-local`      |

```rust
pub struct TierFile { pub source: String, pub path: PathBuf }
pub struct Tier { pub source: String, pub path: PathBuf, pub table: Map<String, Value> }

pub fn tier_files(dotdir: Option<&Path>) -> Vec<TierFile>                  // None: anonymous, tiers 1 and 2
pub fn tier_files_in(dotdir: Option<&Path>, macrospace_config: Option<&Path>) -> Vec<TierFile>  // tier_files, the macrospace given
pub fn macrospace_tier_files(config_dir: Option<&Path>) -> Vec<TierFile>   // None: in no macrospace, tiers 1 and 2
pub fn load_tier(file: &TierFile) -> Result<Tier, String>
pub fn load_tiers(files: &[TierFile]) -> Result<Vec<Tier>, String>
pub fn check_data(files: &[TierFile]) -> Vec<DataFinding>                  // what load_tier would refuse
pub fn merge_settings(tiers: &[Tier]) -> Map<String, Value>
pub fn sandbox_tiers(tiers: &[Tier], env: &mut BTreeMap<String, String>)
    -> Result<(Vec<SandboxRule>, SandboxEnv, Vec<String>), String>        // the third: warnings
pub fn tiered_chain(tiers: &[Tier]) -> Result<(Vec<SandboxRule>, SandboxEnv, Vec<String>), String>
```

**Loading:**

- `load_tier` reads one file; a missing (or unreadable) file is an empty tier. An existing one must start with its header (config v2, below), an empty file included. `Tier::new(source, path, table)` does the same checks on a table already parsed (the binary's copy of tier 1); an empty table is an absent file's, so it needs no header
- Refused in every tier, by an error naming the file: a missing or wrong header, `api-key` as a key at any depth, except as a name in an MCP server's `env-from` or `headers-from`; in `env` and `headers` the MCP check refuses a secret-looking name with a literal value (keys live in `secrets/credentials.toml`; the message names the dotted key, never the value), a non-table `[toolbox]`, a bad `[toolbox.env]` row, the reserved names included, and a bad `[toolbox.chrome]` (below)
- Nothing else is refused: every tier may set every key (`[mail]` in each microspace-format file, `[apns-config]` in each macrospace-format one), with no trust boundary for now except `[mcp]`'s levels and OKs ([every-asset-every-level.md](every-asset-every-level.md)). The harness checks the merged result's keys
- The file is the unit: a caller in safe mode leaves a failing tier out whole

**The merge rules:**

- **`merge_settings`:** tables merge key by key, recursively; a scalar or a list goes to the latest tier that sets it, a list replaced whole (`allowed-providers`); a table over a non-table, or the reverse, replaces whole. It gives the whole config but `[toolbox] rules`, `[harness] rules`, `[toolbox.env]`, `[level] packages` (read per level by `level_packages`, never merged) and each file's `format` and `version`; `[toolbox.chrome]` is still in it, merged as any table, for a reader that has not moved to the resolved value (below)
- **`[toolbox.chrome]` (since v5.9.0):** the typed settings of driving Chrome (`chrome_config`; arch's `docs/chrome-driving-design.md`), resolved by their own merge, not `merge_settings`'s
  - **Keys:** `enabled` (true or false), `allow` and `deny` (lists of host strings); any other key is an error naming it, with a did-you-mean hint, and a wrong type is an error (`error: [toolbox.chrome] enabled must be true or false in <file>`, `... must be a table in <file>`, `... allow must be a list of host strings ...`). Each file is checked when its tier loads, so the error names the file
  - **A host entry** names the host and its subdomains (`docs.rs` covers `www.docs.rs`), or in `deny` alone is `host/path-prefix`. Its host part is trimmed, lower-cased and without leading or trailing dots, so a repeat is found (the cookie-domain form `.example.com` is `example.com`: stripped, not refused); a leading `*.` is dropped (the toolbox ignores it, so `*.a.com` and `a.com` are one entry). A `deny` path prefix is kept exactly as written (`Bank.example./Login` is `bank.example/Login`), and the toolbox compares it without regard to case, so `example.com/Admin` also refuses `/admin` (it denies more, the safe direction)
  - **An entry that could never match is an error**, naming the entry and the form wanted: an empty one or one holding a space or a comma; one with a scheme (`https://example.com`), a port (`example.com:8443`; the host covers every port), `user@host`, a `?` or a `#`; a `*` anywhere but a leading `*.`; an empty label inside the host (`a..com`); a non-ASCII host ("write the punycode form") or path ("write it percent-encoded"); and in `allow` a `/` ("allow takes hosts only")
  - **Limits, for now:** an IPv6 literal (`[::1]`) is refused, as a port, on purpose. A `deny` path prefix with a comma or a `*` cannot be written (the rows are comma-separated text, and there is no wildcard); the way out is a shorter prefix, which denies more. The non-ASCII path message asks for the percent-encoded form (`caf%C3%A9`), and the toolbox compares the path without regard to case, so `caf%c3%a9` matches too
  - **The merge across the levels** (user, macrospace, microspace, each with its `.local` file, least specific first): `deny` is the union of every level, so a level adds to it and never removes from it; `allow` is the union; `enabled` is the most specific level's that sets it, false when none does. The union keeps first-seen order. An absent section is off, with nothing allowed or denied
  - **The resolved value** is `chrome_config::ChromeConfig { enabled, allow, deny }`: `chrome_config::resolve(&tiers)` over tiers already loaded, or `toolbox_config::load_chrome(root)` from the files (the user's, then the macrospace's when `root` is in one, then the microspace's). miha and mito both call it, so they read one value with one parser. The macrospace's files are added whenever a macrospace is found, even for a folder with no `.microspace/` (the user's files and the macrospace's, none of a microspace's)
  - **Safe mode:** a caller whose `config_tiers::load_tier` left a failing tier out, or whose `load_chrome` failed, treats Chrome as off; it never uses the shorter list the tiers that did load give, because the file left out may hold a `deny` entry
  - **`ChromeConfig::env_rows()`** renders it as the `FX_CHROME_*` rows the toolbox's built-in takes, always every one: `FX_CHROME_ENABLED` (`true` or `false`), `FX_CHROME_ALLOW` and `FX_CHROME_DENY` (the hosts joined with commas, empty when none). The toolbox sets them itself from the typed section and does not read them from `[toolbox.env]`: those names are reserved, so a `[toolbox.env]` row named `FX_CHROME_ENABLED`, `FX_CHROME_ALLOW` or `FX_CHROME_DENY` (any case) is an error in every level ("set [toolbox.chrome] instead"), as the proxy vars are (`toolbox_config::CHROME_ENV`)
  - **The shipped deny list is not here:** it stays the toolbox's, added to the resolved `deny` there
- **The rule chain:** tier 4's rules, then 3's, 2's and 1's; first match wins, so each file shadows the ones after it. A rule is removed by shadowing it, never deleted
- **The ops (`policy::SANDBOX_OPS`):** `files-read`, `files-write`, `files-*`, `network`, `*`, and since v6.2.0 `pty` and `unix-sockets`. `deny` forms work for each, first match wins, and a rule names exactly one op (an `op = "*"` rule matches the files and network ops only, never `pty` or `unix-sockets`: an `allow` with `op = "*"` must not open every tty or every Unix socket, so those two are allowed or denied by a rule that names them)
  - **`pty`:** allows opening pseudo-terminals (`/dev/ptmx` and `/dev/ttys*`). It takes no path, host, port or policy (`op 'pty' allows opening pseudo-terminals --- it takes no path, host, port or policy`)
  - **`unix-sockets`:** allows binding, listening and connecting Unix sockets under a directory. It takes one `path`, an absolute directory ending in `/` (`$/tmp/`, `$(tmp)/`; the suite's convention is that a trailing `/` is a directory, so `$/tmp/x.sock` is an error and not a rule that reads as if it covered one file; `*` and a relative path are errors too), expanded as a files rule's is and with the same `symlink`, `missing` and `undefined` policies. The harness resolves it once (`toolbox_config::resolve_rules`, `resolved`, the canonical path, which has no trailing `/`), as for a file rule, and `rules_from_json` refuses one that arrives with no `resolved`, with a `path` that is not an absolute directory ending in `/`, or with a `resolved` that is not absolute; a `pty` rule that arrives with a path, `resolved`, host or port is refused there too. Every other rule is read as before
  - **`pattern` (a files rule's regex, since v6.11.0):** `files-read`, `files-write` and `files-*` take an optional `pattern`, a regex that the path the kernel sees must match (`SandboxRule.pattern`, left out of the JSON when none). The kernel sees symlinks followed, so a temp path is `/private/...`, not `/tmp/...`: write the pattern for what the kernel sees. A `path` is then optional, and scopes the rule: it is expanded, resolved and policed as a files rule's path is (`$/` is the microspace root, so the design's `$/` scope is `path = "$/"`); with no path the pattern alone decides. Any other op with a pattern is an error. **A pattern is for a `deny` rule only:** the parser and `rules_from_json` refuse one on an `allow` (an allow by regex widens the sandbox in a way that is hard to read, and an older toolbox reads an allow with a pattern as a plain allow, which fails open; a deny fails closed). An allow pattern would be its own change, behind the feature gate below
  - **How a pattern matches (seatbelt's `(regex ...)`):** it is **unanchored** unless it starts with `^` (and ends with `$`), and it matches the **whole resolved absolute path** (`/private/var/...` for a temp path), so `\.agent/conversation/mica\.lock$` matches at any depth. The syntax is seatbelt's own; the `regex` crate check is only a first filter, so a pattern it accepts that seatbelt does not still fails at the toolbox's `sandbox-exec` test
  - **What the parser refuses in a `pattern`:** an empty one, a non-string, one with `"` or a control character (the profile quotes it, as it does a path; `seatbelt_safe` also refuses a backslash, which a regex needs, so it can't be reused), and one the `regex` crate does not compile (`policy::pattern_error`). **Since 6.12.0 a pattern is also held to a portable subset,** so the `regex` crate (the viewer's advisory reading) and the kernel's regex mean the same: ASCII only (the kernel reads bytes, the crate chars, so `.` and `[^/]` differ on a multi-byte character), POSIX ERE, a backslash only before one of `. \ / ( ) [ ] { } * + ? | ^ $` (`PATTERN_ESCAPABLE`), no `(?` (flags, `(?:`, look-around), **since 6.14.0** no unescaped `{` or `}` (under the kernel `n{2}o` is literal text, not a count, so it denied `n{2}o` and spared `nno`; `\{` and `\}` are literal in both engines, and braces inside a bracket expression stay), no quantifier right after a quantifier (`*?`, `+?`, `??`, `a*+`), no empty alternative or group (`a|`, `(|a)`, `()`: undefined in POSIX, and `a|` matches every path in the crate), and inside a bracket expression no backslash, no `[` (so no nested set and no `[:class:]`) and no `&&`, `--` or `~~` (the crate's set operations). `\d`, `\w`, `\s`, `\b`, `\p{..}`, `(?i)` and `[a-z&&[^x]]` are accepted by both engines with different meanings, which could make a deny match nothing under the kernel and so fail open; each is refused with a message naming the form. A backslash before `/` is kept, as it is harmless, though ERE leaves it undefined. It only refuses more than 6.11.0 did. A seatbelt regex that does not compile fails the whole profile, so every sandboxed command would die at launch; the `regex` crate is only the first filter, with its own syntax, and the final check is the toolbox's own `sandbox-exec` test. `rules_from_json` runs the same checks on a rule it receives, and refuses a pattern on a rule with a host or port. An older toolbox does not know the key: the toolbox that compiles it is installed before a harness sends one
  - **The toolbox must know the key (the feature gate):** an older toolbox's `rules_from_json` passes a files rule through without knowing `pattern`, so a scoped pattern rule (`deny`, `files-write`, `path = "$/"`) reaches it as "deny every write under `$/`", and a pattern rule with no path as a files rule with no path (undefined). `policy::TOOLBOX_FEATURE_PATTERN` (`rule-pattern`) is the name the toolbox reports in `--features` when it reads `pattern`. **A harness whose chain holds a pattern rule must not send it to a toolbox without that feature, and refuses to start** rather than leaving the rule out (dropping a deny fails open against the config). The gate is in the harness, at startup; mito adds the feature. fx-microtoolbox and fx-microharness are both installed before any config uses a pattern rule
  - **A key the wire does not know is refused, not dropped:** `rules_from_json` and the proxy's rules line (`rules_and_core_from_line`) refuse a rule with a key outside `policy::RULE_WIRE_KEYS` (`unknown_rule_keys_error`), so the next key added fails closed in every build from this one on (an older build still drops it); a harness checks the feature of the toolbox before it sends a new key
  - **A Unix socket's path is limited to 104 bytes on macOS** (`sun_path`), whatever the rule says. An agent's `$(tmp)/` is already about 90 bytes (`/Users/me/Development/fx-agents/_common/fx-agents-arch/tmp/2026-11-23-220715+0800/`), so a socket made there by a long name fails with `ENAMETOOLONG`: short names, or `$/tmp/`, work better, and a default picks its directory with that in mind
  - **Nested sandboxes cannot be allowed by any rule:** a process already in the sandbox cannot start `sandbox-exec` (the kernel refuses a second profile), so a test that applies a sandbox runs outside the sandbox, never inside one
  - **No TCP op:** the kernel cannot allow loopback binds without allowing wildcard ones (`0.0.0.0`, `::`), so there is no `network-local` and no rule that opens a listener; a TCP listener stays outside the sandbox
  - **Compatibility:** an older toolbox fails closed on an op it does not know, so a session would not start; the toolbox that compiles `pty` and `unix-sockets` (fx-microtoolbox) is installed before the harness ships a default that uses them
  - **An example** (a microspace's `config.toml`):

    ```toml
    [toolbox]
    rules = [
      { action = "deny",  op = "unix-sockets", path = "$(tmp)/private/" },
      { action = "allow", op = "unix-sockets", path = "$/tmp/" },
      { action = "allow", op = "pty" },
    ]
    ```
- **The harness's rules (since 4.4.0):** `[harness] rules` chain the same way, tier 4's first (`config_tiers::harness_tiers`), with `op = "network"` only (`policy::parse_harness_rules`: another op is a config error naming the rule and the file; a non-table `[harness]` is refused too). They are the harness's own network allow list, for the proxy's core port, apart from the AI's `[toolbox] rules`; the rule for a provider's `api-url` is `policy::provider_host_rule`
- **The env rows:** run in tier order 1 to 4, each row seeing the outside environment and the rows before it; a same-named row replaces the value in place
- **`NAME = { unset = true }`:** drops the row inherited so far, and puts the name back to its value in the outside environment (or removes it). It stands alone in its table and must be `true`; a reserved name can't be unset either
- **Rule-path expansion by tier:** a tier's rules expand against the rows of its own tier and the tiers below it, never above. A tier 3 `HOME` can't move tier 1's `~/.ssh/` deny; that falls out of the order, not a guard
- `tiered_chain` runs `sandbox_tiers` against this process's environment and `resolve_rules`; `sandbox_tiers` takes the environment as an argument, for tests and for a caller with its own
- **The warnings,** in tier order, are one per line left out for naming a root with no value here; the harness shows them at startup

**Tier 1's header:** the shipped defaults' first line carries the sha256 of the rest of the file, so any reader can tell an unedited file from an edited one.

```rust
pub fn defaults_header(version: &str, body: &str) -> String       // the line, no newline
pub fn with_defaults_header(version: &str, body: &str) -> String  // header, newline, body
pub fn check_defaults(text: &str) -> DefaultsCheck
pub fn defaults_body(text: &str) -> &str                          // after the header, or all of it
pub fn sha256_hex(text: &str) -> String

pub enum DefaultsCheck { Unedited { version: String, sha256: String }, Edited { version: String }, NoHeader }
```

- The line is `# fx-microharness <version> shipped defaults, sha256 <64 lowercase hex> --- do not edit: put changes in microspace.local.toml` (the wording after the hash is never checked)
- The hash is of the bytes after the first newline. A CRLF header line reads the same; the wording after the hash isn't checked
- "From another release" is the harness's comparison: an `Unedited` file's version or hash against the binary's own copy

**Decisions:**

- **`sha2` is a plain dependency,** for the header's hash: the harness checks the header, and the toolbox already builds `sha2` 0.11
- **Neither module is re-exported from the crate root** (`config_tiers::tiered_chain`), so their names cannot collide with a consumer's own
- **The tests** of the tiers are in `tests/toolbox_config.rs`, beside the loader's; the header's are unit tests in `config_tiers.rs`


## Config v2: the roots and the header (v1.91.0)

Step 1 of fx-agents-arch's `docs/config-v2-design.md`: the shared code that fx-microtoolbox, fx-microharness, fx-microclaude, fx-microloop and fx-macromail build on.

**The folders** (`locations`):

- `APP_DIR` is `fx-agents`: `config_dir`, `state_dir` and `cache_dir` are `~/.config/fx-agents/`, `~/.local/state/fx-agents/` and `~/.cache/fx-agents/` (each XDG base still moves its own).
- `find_macrospace(root)`: the nearest folder strictly above `root` with a `.macrospace/` directory; `macrospace_root()` is the frozen root's, memoized per root as the dotdir is; `macrospace_config_dir()` its `.macrospace/`; `microspace_tmp_dir()` the root's `tmp/`

**The roots** (`roots`): `$(name)` is a root built into the suite, `${NAME}` an environment variable.

| Root                   | Value                                                                    |
| ---------------------- | ------------------------------------------------------------------------ |
| `$(user)`, `$(home)`   | `HOME`; short form `~/`                                                  |
| `$(user-config)`       | `$XDG_CONFIG_HOME/fx-agents`, default `~/.config/fx-agents`              |
| `$(user-state)`        | `$XDG_STATE_HOME/fx-agents`, default `~/.local/state/fx-agents`          |
| `$(user-cache)`        | `$XDG_CACHE_HOME/fx-agents`, default `~/.cache/fx-agents`                |
| `$(macrospace)`        | the nearest folder above the microspace with `.macrospace/`              |
| `$(macrospace-config)` | the macrospace's `.macrospace`                                           |
| `$(microspace)`        | the microspace; short form `$/`                                          |
| `$(microspace-config)` | its `.microspace` (anonymous: its state dir)                             |
| `$(microspace-tmp)`    | its `tmp`, or `$MICA_MICROSPACE_TMP` when set (since 7.0.0)             |
| `$(tmp)`               | its `tmp`, or `$MICA_AGENT_TMP`, else `$MICA_CONVERSATION_TMP`, when set |
| `$(microagent-config)` | `$MICA_MICROAGENT_CONFIG`, the agent's own package; no value if unset    |

```rust
pub const ROOT_NAMES: [&str; 12]
pub struct Roots { pub home, pub user_config, pub user_state, pub user_cache, pub macrospace: Option<String>,
                   pub microspace: String, pub microspace_config: String,
                   pub conversation_tmp: Option<String>,    // from MICA_AGENT_TMP, else MICA_CONVERSATION_TMP
                   pub microspace_tmp: Option<String>,      // from MICA_MICROSPACE_TMP
                   pub microagent_config: Option<String> }  // from MICA_MICROAGENT_CONFIG
impl Roots {
    pub fn from_env(env: &BTreeMap<String, String>) -> Roots     // as the config grammars expand
    pub fn current() -> Roots                                     // this process, the frozen root
    pub fn value(&self, name: &str) -> Result<String, PlaceholderError>
}
pub fn expand_tool_path(path: &str) -> Result<String, PlaceholderError>
pub fn expand_leading_root(path: &str, roots: &Roots) -> Result<String, PlaceholderError>
```

- **Rule paths and `[toolbox.env]` path rows:** a root at position 0 only (`$(name)`, `$/`, `~/` or `/`); `$(name)` stands alone before `/` or the end. `${NAME}` segments follow as before
- **`[toolbox.env]` text values:** `${NAME}` and `$(name)` anywhere; the short forms don't exist there
- **Tool paths:** `expand_tool_path` expands a leading `$(name)`, `$/` or `~/` (a bare `$(name)`, `$` or `~` too) and returns any other path as written, a `$` in a file name included. An error is for that call alone
- **Prompt recipe paths** (since v8.20.0, `policy::expand_recipe_path(text, env, role)`): the rule-path grammar, and `$(role)` may fill a whole segment after the root (`$(user-config)/roles/$(role)/AGENTS.md`)
  - `role` is the agent's role; `None` gives `NoValue`, so the line's `undefined=ok` leaves it out
  - a role that is not a folder name (`roots::is_role_name`: letters, digits, `-` and `_`, up to 64) gives `NoValue` too, so the prompt still builds; nothing of it is expanded
  - glued to other text, or first in the path, `$(role)` is a `Syntax` error
  - `$(role)` is no root: sandbox rules, tool paths and text values keep today's grammar and refuse it
- **Values carry no trailing `/`;** the root folder is `/`
- **Instructions in the context** (since v8.22.0): the entry's and `Submit`'s `instructions`, the `<instructions>` block, and `escape_instructions_tags` for tool results (docs/instructions-in-prompt.md)
- **Mail in the prompt** (since v8.21.0): the nudge's `mail_ids`, the entry's and `Submit`'s `mail`, and the `<macromail>` block (docs/mail-in-prompt.md)

**Names that can't be used:**

| Case                            | Error                                   | In a config line                                          | In a tool path      |
| ------------------------------- | --------------------------------------- | --------------------------------------------------------- | ------------------- |
| an unknown name, `$$/`, `~$$/`  | `UnknownRoot` (with a "did you mean")   | refuses to start, naming the file and the rule or row     | an error, this call |
| a known root with no value here | `NoValue` (`$(macrospace)` outside one) | the line is left out, with a warning; `undefined` decides | an error, this call |
| `$(user...)` with no `HOME`     | `Undefined`                             | refuses to start                                          | an error, this call |

- **`undefined = "ok" | "warn" | "critical"`** on a files rule or a `[toolbox.env]` row (table form): `ok` leaves the line out quietly, `warn` (the default) with a warning, `critical` refuses to start. A network or `*` rule takes no `undefined`
- **The warnings** come from `parse_sandbox_rules_warned(raw, source, env, &mut warnings)` and `config_tiers::sandbox_tiers` / `tiered_chain`; `parse_sandbox_rules` and `execute_sandbox_env` drop them. Each reads `warning: <sandbox rule #N | [toolbox.env] NAME> in <file> is left out: <why> (undefined = "ok" on it silences this)`

**The header** (`config_tiers`):

```rust
pub const MICROSPACE_FORMAT: &str = "fx-microspace-config";
pub const MACROSPACE_FORMAT: &str = "fx-macrospace-config";
pub const CONFIG_VERSION: i64 = 2;
pub const HEADER_KEYS: [&str; 2] = ["format", "version"];
pub const MAIL_TABLE: &str = "mail";
pub fn format_of(source: &str) -> &'static str                    // by tier source label
pub fn check_header(path: &Path, table: &Map<String, Value>, format: &str) -> Result<(), String>
```

- Every file, `.local` included, says `format = "fx-microspace-config"` (or `fx-macrospace-config`) and `version = 2`. No version line, version 1 or another, a non-number, no format line or another format: each an error naming the file
- `HEADER_KEYS` and `MAIL_TABLE` are top-level names a consumer's key check must accept: the header, and fx-macromail's `[mail]` (the address in `config.toml`, the recipient in `config.local.toml`). Nothing here refuses `[mail]`; it merges as any table does

**Decisions:**

- **`$(macrospace)` is strictly above the microspace:** a microspace's own `.macrospace/` is not its macrospace, and an anonymous session gets one as any folder would
- **The user roots come from the expansion's environment,** as `~/` always has (`HOME`, the `XDG_*_HOME` bases), so a tier's `$(user-cache)` follows the env rows of its tier and those below, never above
- **`SandboxRule` and `SandboxEnvEntry` gain no field:** `undefined` is decided as a rule is parsed, so the wire and the consumers' struct literals don't change


## The MCP client's shared parts

The spec is `docs/mcp-client.md`; this is where the code lives and why.

- **`microprotocol::mcp`:** the control messages (`McpDown`, `McpUp`), the specs and tools they carry, `ToolSource` and `TOOLBOX_MCP_PROTOCOL`. Every enum has an `Unknown` arm (`#[serde(other)]`), so a line or a state a later release adds does not fail the decoder
- **`microprotocol-util::mcp_names` and `mcp_policy`:** the pure rules (naming, budget, collisions, trust, approval, allow-list), in the leaf so the harness and the toolbox call one implementation
- **`microprotocol-sandbox::mcp_config`:** the loader. `check_mcp` runs from `check_tier` on every file of every tier, so a bad `[mcp]` table is refused where the file is read; `merge_settings` leaves `[mcp]` out, and `mcp_servers` is its one reader, which applies the tier rule (definitions from the user tiers only; a space tier enables and narrows)
- **`microprotocol-testkit::mcp_fixture`:** the fixture server's logic as a library function over a reader and a writer (so a unit test runs it in-process), and the `mcp-fixture-server` binary over stdio (so a client's test spawns it)
- **`source` on `ui_events`:** an optional field of `ToolBanner` and of `GateRequest::Approve`; omitted when none, so every existing line is unchanged


## Re-pairing's shapes

The spec is `docs/file-sessions.md`, "Re-pairing"; this is where the code lives and why.

- **`file_session`:** `FileId` gains `volume`, `FileHash` is the content hash, and `About::File` gains `hash` and `candidates` (`About::candidates` is empty unless the `about` is an orphan, and never more than `MAX_CANDIDATES`). Every field is optional on decode and skipped when empty, so an older record reads as before and a newer one reads in an older build
- **`repair`:** `CwdId` (a folder conversation's `meta.json` `cwd_id`, built from a directory by `CwdId::of`, or read by `of_meta`), `CwdProposal` (a folder conversation's `cwd_proposal`, from `of_meta`), `Repair` and `RepairRefused` with `RepairReason`. A reason has an `Other` arm (`#[serde(other)]`), as `RelinkReason` does
- **No ladder here:** the rungs, the search's bounds and the writes are the harness's; this crate is the shapes and their fixtures (`docs/fixtures/file-session-repair.jsonl`)
- **`FileId` is not `Copy`, and `==` compares the volume:** the volume is a string, and a stored id with one is `!=` a fresh `FileId::of`. Identity checks use `FileId::same_file`. A major bump carries both (CHANGELOG 5.0.0)


## Testing

```bash
cargo clippy --workspace --all-targets            # warnings are errors
cargo nextest run --workspace --profile inside    # the release gate's inside suite (inside the sandbox)
cargo nextest run --workspace --profile outside   # the outside suite: tests that must run outside the sandbox (docs/testing.md)
cargo llvm-cov nextest --workspace --profile ci --summary-only \
    --ignore-filename-regex microprotocol-testkit --fail-under-lines=96
```

Where the tests run, and the few that must run outside the sandbox, is `docs/testing.md`: the `inside` and `outside` nextest profiles partition the suite by the `outside_` name prefix. The `release-gate` script runs the suite in two modes: `quick` (the default, for daytime releases) is plain `cargo nextest run` of the `inside` profile (no prompt; the plain call) on the packages with files changed since the last `v*` tag and every workspace package that depends on one, dev-dependencies included (a root `Cargo.toml`, `Cargo.lock`, `.cargo/` or `.config/` change counts as every package), narrowed by an optional nextest `filter`, with no coverage; `full` is the coverage command above, run only for the end-of-day regression run. The script is the shared global `release-gate` unsafe script, configured for this repo by `.microspace/release-gate.toml` (the coverage floor, the workspace-wide files, the testkit exclusion); its tests are in the fx-microskills repo, not here.

- Apart from the tests outside the sandbox (`docs/testing.md`), the tests never bind a
  port and never build a binary --- unlike the consumers', these suites run
  anywhere cargo does, sandbox included (the process-group kill tests too);
  the `ci` nextest profile (`.config/nextest.toml`), which `inside` and
  `outside` inherit, bounds each test anyway, so a hang is named and killed,
  not awaited.
- The fixture tests (`crates/microprotocol/tests/`: `protocol_fixtures.rs` for the catalog, `conversation_record.rs` for the record, and one `*_fixtures.rs` per feature's file in `docs/fixtures/`) read the fixtures with `include_str!`, so a wire change that outdates the catalog fails here first.
- The coverage floor is held on the three protocol crates together (`--ignore-filename-regex
  microprotocol-testkit`, default `--min-lines 96`; they held 97.8% before the split):
  `microprotocol-testkit` is the fixture crate --- it is exercised by the
  consumers' suites, so little here covers it (its own tests pin only the
  fake model's sandbox fallback and the tiered config), and counting it would cap this repo's
  number at 76% for code no test in this repo reaches.
- **The fake model in the sandbox.** The seatbelt denies `bind`, so
  `FakeModel::start` (and with it `Env::new`) gives an *unavailable* model
  there: no server, port 0. The many consumer tests that build an `Env` but
  never talk to the model then run in the sandbox; one that does fails at
  once in `script()` or `requests()` with `FAKE_MODEL_UNAVAILABLE` ("the fake
  model is unavailable: the sandbox denies bind"), not after a timeout.
  `FakeModel::available()` tells them apart; any other bind error still
  fails.
- **The fake model on a Unix socket (additive; a minor release).** Where the sandbox denies a TCP bind, the model can serve the same HTTP bytes on a Unix socket, which the shipped `unix-sockets` rule allows under `$/tmp/`. The TCP mode and every existing consumer are unchanged.
  - **Start it:** `FakeModel::start_unix()` binds a short unique name in `std::env::temp_dir()` (`$TMPDIR`; the socket file goes when the model drops); `FakeModel::serve_unix(path)` binds an absolute path of your choosing, at most `MAX_SOCKET_PATH` (103) bytes, that must not exist; `Env::new_unix()` and `Env::new_tiered_unix(defaults)` are `Env::new` and `Env::new_tiered` on a Unix model, so the config's `api-url` lines carry the Unix URL. A test's own temp directory is usually too deep for a socket (macOS `sun_path` is 104 bytes), which is why `start_unix` names the file itself; a path too long, relative or taken panics, saying why
  - **The URL form:** `http+unix://` + the socket's absolute path percent-encoded (every byte but `A-Za-z0-9-._~` as `%XX`) + the request path, e.g. `http+unix://%2Fabs%2Fpath%2Ffm-1-0.sock/openai`. `FakeModel::url(protocol)` returns it in this mode (`port()` is 0, `socket_path()` the path), `unix_url(socket, "/openai")` builds one and `parse_unix_url(url)` splits it into the socket path and the request path. A client takes the part between `http+unix://` and the first `/` or `?` as the encoded socket path, decodes it, connects there, and speaks HTTP/1.1 for the request path as it would over TCP (the `Host` header is not read)
  - **Tests:** the testkit's own tests of the mode run in the sandbox
- **The tiered config (v1.83.0).** `Env::new` writes the fixture as tier 1, `$(user-config)/microspace.toml` (under the test's `xdg/fx-agents/`), with no defaults header line, so a harness that checks tier 1 against its shipped defaults warns in every test. `Env::new_tiered(defaults)` (or `write_tiered_config` on an existing `Env`) puts the config in tiers, as an installed release has it:
  - **Tier 1** is `defaults` as given (a harness passes its own shipped defaults, header and all), or, for None, `minimal_defaults()`: a body of only the config v2 header under a defaults header naming the testkit's version with the body's sha256. It passes a header check, but a harness comparing tier 1 with its own defaults still sees another release's
  - **Tier 2**, `$(user-config)/microspace.local.toml`, is `tiered_fixture()`: `default_global_config` with the test root readable by a path rule first, since a tier 1 path deny (the shipped defaults' `/Users/`) outranks a `path = "*"` allow in the seatbelt; it also sets `[toolbox] python-path` to `Env::stub_python()` (v2.1.0), an executable stub under `home/stub-bin/` that runs `python3`, since a harness whose tier 1 sets none refuses to start
- **Config v2 in the fixture (v1.91.0).** Every config file `Env` writes starts with `CONFIG_HEADER` (`format = "fx-microspace-config"`, `version = 2`), `default_global_config` included, and the folders are `xdg/fx-agents/` and `state/fx-agents/`. A consumer's own fixture files need `CONFIG_HEADER` too

# fx-microprotocol

<img src="docs/images/logo.svg" alt="microagent logo" width="128">

The **shared Rust crates** of fx-microharness (MICA) and its parts --- the
leaf every Rust repo of fx-agents depends on, so the wire shapes, the policy
chain and the process-spawning hygiene have exactly one definition.

- **[Functional design](docs/functional-design.md):** what the crates give the suite's programs, every wire and record with its spec, and what a release promises
- **[Technical design](docs/technical-design.md):** the workspace, the modules, the config and rules loaders, the script tools, and testing


## The crates

- **`microprotocol`** --- the wire: the front-end, core and session-kind protocols (`ui_events`, `core_wire`, `editor`, `viewer`, `resume`, `audit`, `browse`, `shell` and the rest), the conversation record (`entry`, `segment`, `context`, `replay`), and the features' types (`agents`, `packages`, `file_session`, `repair`, `scratch`, `mcp`, `limits`, `worker`, `place`, `pacing`); the module map, with each module's spec, is in the technical design
- **`microprotocol-log`** --- the suite's plain logs: the line, the levels, the file names and the shared writer ([docs/logging.md](docs/logging.md))
- **`microprotocol-sandbox`** --- the sandbox side: the policy chain (`policy`), the config in tiers (`config_tiers`), the `[toolbox]` rules loader (`toolbox_config`), `[toolbox.chrome]` (`chrome_config`), `[mcp]` (`mcp_config`), curated scripts and the shipped tools (`scripts`, `shipped/`) and the proxy protocol (`proxy_wire`)
- **`microprotocol-util`** --- the leaf helpers: child spawning (`spawn`), the seatbelt cage (`cage`), the clock, the suite's folders and path roots (`locations`, `roots`), the working-directory form (`workdir`), the audit log and the session log (`audit`, `sessionlog`), the data check (`datacheck`), Claude accounts, the MCP names and policy words, proxy selection (`net`), typo hints and the Python-style messages (`pyfmt`, `pyjson`)
- **`microprotocol-testkit`** --- test-only fixtures: temp microspaces with a fake
  HOME and XDG config, a scripted fake model server (on a loopback TCP port,
  or on a Unix socket for where the sandbox denies a TCP bind: `FakeModel::start_unix`,
  `Env::new_unix`; the TCP model is unavailable, not failing, there), a
  pseudo-terminal driver, the MCP fixture server, and the fixture config in tiers.
  The fake model's Unix mode and its `http+unix://` URL form are in `docs/technical-design.md`.

The crates are `publish = false` leaves: none depends on any fx-agents crate outside this workspace. The repos that depend on them --- fx-microharness,
fx-macroharness, fx-microloop, fx-microclaude, fx-microtoolbox, fx-nanomcp and fx-microproxy
--- pin them **by tag** (`tag = "vX.Y.Z"`, as git dependencies on this
repo's checkout in `_common/`), and live in other groups of `fx-agents/`
(grouped since Restructuring 6, regrouped since Restructuring 10; the paths
here are relative to `fx-agents/`):

```
fx-agents/
  _common/
    fx-agents-arch/                the architect's repo
    fx-macromail/                  the mail between agents
    fx-microprotocol/              this repo
  macroagent/
    fx-macroharness/               the macro harness
  microagent/
    fx-microharness/               the harness, toolbox, cores
    fx-microloop/                  the micro core
    fx-microclaude/                the claude core
  tools/
    fx-microtoolbox/               the long-lived toolbox
    fx-nanomcp/                    the stdio-to-socket MCP relay
  gateway/
    fx-microproxy/                 the session proxy
```

so fx-microharness's dependency is a git dependency on
`file:///…/fx-agents/_common/fx-microprotocol` at a tag, and fx-microproxy's
the same.

A change here reaches a repo when it moves its pin to a release that has it,
so a change to a wire or a type is a change to every repo that uses it, at
its pin move. A release here is a **tag** (`v1.59.0` and on): the repos
build against the tag they pin, and a tag marks the version their next
release speaks. (The crates
began inside the fx-microharness repo, and their history before v1.59.0 is
there.)

Wire changes follow [docs/wire-policy.md](docs/wire-policy.md): never drop,
rename or newly require a field without the staging it sets out, and every
release's wire changes are listed in [CHANGELOG.md](CHANGELOG.md).

`microprotocol::VERSION` is this repo's workspace version --- this crate's
own, not any binary's: each executable that prints a version takes its own
`env!("CARGO_PKG_VERSION")`. It stays the workspace's
`[workspace.package] version`, inherited by every crate of the workspace.

The suite's directories are `fx-agents` under each XDG base
(`~/.config/`, `~/.local/state/`, `~/.cache/`: `locations::APP_DIR`,
`config_dir`, `state_dir`, `cache_dir`), named `$(user-config)`,
`$(user-state)` and `$(user-cache)` in config files (config v2; before it,
`fx-microagent`). The macrospace is the nearest folder above the microspace
with a `.macrospace/` (`locations::find_macrospace`, `macrospace_root`).

A microspace's dotdir, what `$(microspace-config)` names, is `locations::find_microspace_dotdir(root)`: `$/.microspace/` when that is a directory, else the folder's anonymous state dir, `<state dir>/anonymous/<slug>/` (`locations::anonymous_state_dir`), where an `--anonymous` session keeps what the dotdir would hold. Every process (harness, toolbox, `$(microspace-config)` in `[toolbox]` rule paths, the microspace script tier, `MICA_MICROSPACE_DOTDIR`) gets the same answer from the root alone. The slug (`locations::anonymous_slug`) is the root made readable plus its FNV-1a 64-bit hash: `/Users/me/My Notes` is `Users-me-My_Notes-622d0cb2faf42a7d`.

Which text on the wire is Markdown (GFM) and which is plain, and what each front end does with it, is `docs/markdown.md`.

`docs/protocol-catalog.jsonl` and `docs/fixtures/` are the wire and
conversation-record fixtures the crate's tests read (`include_str!`): the
catalog a client's decoder tests against can never drift from the wire.
(fx-microharness keeps its own recorded session, as
`docs/protocol-session.jsonl`, re-recorded by its `regen-goldens`.)


## Build and test

```bash
cargo clippy --workspace --all-targets   # warnings are errors (.cargo/config.toml)
cargo nextest run --workspace --profile inside    # the tests that run inside the sandbox
cargo nextest run --workspace --profile outside   # the tests that run outside the sandbox
```

The dev profile (which the test profile inherits) keeps only line tables for
this workspace's crates and no debug info for dependencies, so `tmp/target/`
stays small; backtraces still show file and line.

The tests are pure library tests --- no binaries are built --- and all but a few
run in the sandbox; the ones that need the host (a nested seatbelt, a TCP bind)
are named, with why, in `docs/testing.md`. The release gate's `full` mode runs them under
instrumentation (`cargo llvm-cov nextest`, a line coverage floor), only for the
end-of-day regression run; a daytime release uses its `quick` mode (the tests of
the packages changed since the last tag and their dependents, no coverage); see
`docs/technical-design.md`. This repo has no binaries, so there is no
install step: a release is a tag.

Run `mkdir tmp` once in a fresh clone: `tmp/` holds the build and is not tracked.

On GitHub, the tests run on a macOS runner (`.github/workflows/ci.yml`). The workflow starts by hand only (Actions tab, "Run workflow") and runs both profiles, since a runner has no sandbox.

`xcrun`'s lookup cache goes in `tmp/xcrun_db` (`[env] xcrun_db` in `.cargo/config.toml`): rustc and the `/usr/bin/cc` shim look their tools up through `xcrun`, whose default cache in `/var/folders/` the sandbox denies.

# Microspace-level instructions for AI agents

This microspace develops `fx-microprotocol`: the shared Rust crates of the 'fx-microharness' harness (MICA) and its parts. `microprotocol` holds the wire types and protocols (JSONL front end, core, toolbox control, proxy), the rule types, the session log and the shared helpers; `microprotocol-testkit` holds the test-only fixtures. Every Rust repo of fx-agents depends on them: fx-microharness, fx-microloop, fx-microclaude, fx-microtoolbox, fx-nanomcp and fx-microproxy.

fx-microharness is ALSO the agent harness used to do work in this microspace.

Keep the two uses clear: this repo builds the crates the harness and its parts are built from, and the work here is *done with* the harness (the installed `fx-microharness` from its last release).

- This repo has no binaries of its own, so nothing to install; its release is a tag, which the other repos build against
- Release gate: the `release-gate` unsafe script (its own tool, or `run-unsafe-script`) is the shared global one, configured by `.microspace/release-gate.toml` (this repo keeps no copy of it). The tests are split into an inside suite (inside the sandbox) and an outside suite (outside the sandbox) (`docs/testing.md`; the nextest profiles `inside` and `outside`, named in that config by `inside-profile` and `outside-profile`): run `release-gate` (sandboxed, no prompt) before a release, and `release-gate` with `unsandboxed: true` only for the outside suite and for the end-of-day full run. It has two modes. Daytime releases use `quick` (the default: plain `cargo nextest run` of the inside profile on the packages changed since the last `v*` tag and their workspace dependents, plus an optional nextest `filter` for the targeted tests, no coverage); `full` (the whole workspace under coverage, with the floor, through `release-gate` with `unsandboxed: true`: the plain call's full run reports coverage with no floor) only when arch sends the regression run
- Releasing: follow `docs/wire-policy.md` --- never drop, rename or newly require a field (a removed field keeps being sent for a release), and put each release's wire changes, with the programs that must rebuild and any pin that must move, in `CHANGELOG.md`
- The other repos (`microagent/`, `tools/`, `gateway/`, and the rest of `fx-agents/`'s groups; this repo is in `_common/`) pin these crates by tag (`tag = "vX.Y.Z"`): a change here reaches a repo when it moves its pin to a release that has it, so a change to a wire or a type is a change to every repo that uses it, at the pin move
- Before changing a wire, tell the agents of the repos that speak it by macromail, and say which versions are compatible; `fx-macromail addresses` lists them
- The crates build into `tmp/target/` (set in `.cargo/config.toml`)


## Releasing

What the shared `ship` and `get-latest` skills need from this repo:

- **Version source:** `[workspace.package] version` in `$/Cargo.toml`, the one source; every crate inherits it, and `microprotocol::VERSION` is `env!("CARGO_PKG_VERSION")`
- **After the bump:** `cargo build --workspace`, so `Cargo.lock` picks it up
- **Lint:** `cargo clippy --workspace --all-targets`; warnings are errors through `.cargo/config.toml`
- **Binaries, publish, install:** none
  - This repo builds no binaries
  - Its release is the tag; skip steps 6 and 7 of `ship`
  - Other repos pin the tag (`tag = "vX.Y.Z"`), so a release reaches one only when it moves its pin
- **Commit subject:** starts with the version (`8.18.1: what it is`); the tag's message is that subject with a `v`
- **CHANGELOG:** every release adds a section to `CHANGELOG.md` (wire changes, programs that must rebuild, pins that must move), as `docs/wire-policy.md` says
- **Tests:**
  - The suites are described in `docs/testing.md`
  - The gate's facts are in `.microspace/release-gate.toml`
  - A plain `cargo nextest run` in the sandbox fails the one test that needs a process-group kill; the outside suite runs it
- **Docs-only change after a tag:** the tag may move; nothing is built, so nothing is reinstalled
- **After a pull (`get-latest`):** fast-forward only, then clippy; nothing to install, and a pull changes nothing for another repo until it moves its pin

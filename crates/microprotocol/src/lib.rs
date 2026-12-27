//! The wire shapes of fx-microharness's executables: the tool-request
//! vocabulary and the protocols between the harness, its cores, the toolbox
//! and the front ends.
//!
//! The utilities live in `microprotocol-util` (clock, paths, spawning, the
//! session log, ...) and the sandbox code (policy, tiers, scripts, the proxy's
//! wire) in `microprotocol-sandbox`; this crate no longer re-exports them,
//! so a client names them by their own crate. See docs/split-proposal.md.
//!
//! The harness (`mica-agent`), the executor (`mica-toolbox`) and, from its own
//! repository (fx-microproxy), the session proxy (`mica-proxy`) depend on
//! these crates --- never on each other --- so the wire shapes, the policy
//! chain, the script metadata and the process-spawning hygiene have exactly
//! one definition. The workspace makes that a compile-time fact. See
//! docs/technical-design.md.

#![allow(deprecated)] // the crate still holds the deprecated worker items (docs/workers.md)

pub mod agents;
pub mod audit;
pub mod browse;
pub mod cold;
pub mod context;
pub mod core_wire;
pub mod editor;
pub mod emergency_provider;
pub mod entry;
pub mod file_session;
pub mod instructions_diff;
pub mod limits;
pub mod mcp;
pub mod pacing;
pub mod packages;
pub mod place;
pub mod provider;
pub mod red_alert;
pub mod repair;
pub mod replay;
pub mod resume;
pub mod scratch;
pub mod segment;
pub mod scheduled_prompt;
pub mod shell;
pub mod shell_link;
pub mod tool_ask;
pub mod ui_events;
pub mod viewer;
pub mod wire;
pub mod worker;

pub use provider::ApiProvider;
pub use wire::*;

/// the harness's command
pub const AGENT_BIN: &str = "fx-microharness";
/// the app's names, as titles, prompts and notifications show them
pub const APP_NAME: &str = "fx-microharness";
pub const APP_NAME_ABBR: &str = "mica";
pub const TOOLBOX_BIN: &str = "fx-microtoolbox";
/// the session proxy: one per session, the only network way out of the sandbox
pub const PROXY_BIN: &str = "fx-microproxy";
/// the microclaude core: drives the Claude Code CLI
pub const CLAUDE_CORE_BIN: &str = "fx-microclaude";
/// the stdio-to-socket MCP relay Claude Code spawns inside its sandbox
pub const NANOMCP_BIN: &str = "fx-nanomcp";
/// the micro core: the agent loop against an LLM API provider
pub const MICRO_CORE_BIN: &str = "fx-microloop";
/// the long-lived toolbox's session token: an MCP client's first line must carry it
pub const TOOLBOX_TOKEN_ENV: &str = "MICA_TOOLBOX_TOKEN";

/// this crate's own release version --- fx-microprotocol's, and no binary's.
/// Consumers that version on their own (the harness, the proxy) print their
/// own `env!("CARGO_PKG_VERSION")` beside it; the others report it as the
/// protocol version next to theirs in `--version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

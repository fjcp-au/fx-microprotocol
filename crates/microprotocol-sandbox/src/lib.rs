//! The sandbox code of fx-microprotocol: the policy chain (rules, placeholders),
//! the toolbox config tiers, curated-script metadata and loading, and the
//! proxy's rule lines.
//!
//! Depends on `microprotocol-util` only, so a change to the wire shapes
//! (`microprotocol`) does not rebuild it, and a fix here reaches only the
//! programs that use it. See docs/split-proposal.md.

pub mod chrome_config;
pub mod web_search_config;
pub mod config_tiers;
pub mod env_lists;
pub mod links;
pub mod mcp_config;
pub mod policy;
pub mod proxy_wire;
pub mod scripts;
pub mod toolbox_config;

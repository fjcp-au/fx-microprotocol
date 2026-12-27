//! The utilities of fx-microprotocol: the clock, Python-style formatting and
//! JSON errors, the suite's locations and roots, typo hints, child spawning,
//! the session log, working directories, the seatbelt profile builder, the
//! data check a program's `--check-data` is built on, the hash-chained audit
//! log.
//!
//! A leaf: nothing here depends on the wire shapes (`microprotocol`) or on the
//! sandbox rules (`microprotocol-sandbox`), so a change to either does not
//! rebuild it. See docs/split-proposal.md.

pub mod audit;
pub mod cage;
pub mod claude_accounts;
pub mod clock;
pub mod datacheck;
pub mod hints;
pub mod locations;
pub mod mcp_names;
pub mod mcp_policy;
pub mod net;
pub mod nofollow;
pub mod process;
pub mod pyfmt;
pub mod pyjson;
pub mod roots;
pub mod sessionlog;
pub mod spawn;
pub mod workdir;

pub use locations::*;
pub use spawn::*;

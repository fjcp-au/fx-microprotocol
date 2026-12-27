//! Compacting before a cold cache event (docs/prepare-cold.md): the macro harness asks each agent to
//! compact while its cache is warm, before an install that changes the prompt or tools makes it cold.
//!
//! - on the MICA's link: `Request::PrepareCold {hashes}` from maha, answered by `Event::PrepareColdResult`
//!   (`PrepareColdState`, the `SKIPPED_*` reasons); feature [`HELLO_FEATURE_PREPARE_COLD`]
//! - on a client's link, standalone frames like `reminder-cancel`: [`PrepareColdRequest`] to maha, then
//!   [`PrepareColdProgress`] and [`PrepareColdAnswer`] back; feature [`HARNESS_FEATURE_PREPARE_COLD`]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// (since v8.35.0) a `hello` `features` name: MICA answers `prepare-cold`. maha asks no MICA that
/// doesn't name it (docs/prepare-cold.md)
pub const HELLO_FEATURE_PREPARE_COLD: &str = "prepare-cold";

/// (since v8.35.0) a `harness` line `features` name: maha takes a client's [`PrepareColdRequest`]
/// and answers with [`PrepareColdProgress`] and [`PrepareColdAnswer`]. A client offers the compaction only then
pub const HARNESS_FEATURE_PREPARE_COLD: &str = "prepare-cold";

/// `PrepareColdResult.reason` (since v8.35.0): the installed build's prefix hashes equal the running ones
pub const SKIPPED_SAME_PREFIX: &str = "same-prefix";
/// `PrepareColdResult.reason`: the cache is cold already (past its lifetime)
pub const SKIPPED_COLD: &str = "cold";
/// `PrepareColdResult.reason`: the context is under the compaction threshold
pub const SKIPPED_SMALL: &str = "small";
/// `PrepareColdResult.reason`: the account is at its usage limit, so a compaction would be refused
pub const SKIPPED_LIMITED: &str = "limited";

/// (since v8.35.0) where a MICA's compaction before a cold event is, in `prepare-cold-result`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PrepareColdState {
    /// it is compacting (at once, at its prompt, or when its turn ends); `compacted` or `failed` follows
    Compacting,
    /// the compaction is done
    Compacted,
    /// it did not compact; `reason` says why
    Skipped,
    /// it tried and the compaction failed (the cold gate is the fallback)
    Failed,
    /// a state this build doesn't know
    #[serde(other)]
    Unknown,
}

/// (since v8.35.0) the prefix hashes of an installed build, as `fx-microharness --prompt-hashes`
/// prints them: a name and its hash each, opaque to this crate (a MICA compares them with its own)
pub type PrefixHashes = BTreeMap<String, String>;

/// (since v8.35.0) client to maha: compact the agents before a quit or restart that loads a new
/// prefix. Standalone frame, no `Request` variant; sent only under [`HARNESS_FEATURE_PREPARE_COLD`]. maha
/// answers with progress frames and one [`PrepareColdAnswer`]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "prepare-cold")]
pub struct PrepareColdRequest {}

/// (since v8.35.0) maha to clients: `done` of `total` agents asked have answered (compacted or skipped)
/// while any is still compacting ("compacting N of M")
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "prepare-cold-progress")]
pub struct PrepareColdProgress {
    /// agents that have answered
    #[serde(default)]
    pub done: u32,
    /// agents asked
    #[serde(default)]
    pub total: u32,
}

/// (since v8.35.0) maha to the client that asked: the end of a [`PrepareColdRequest`], with the
/// counts
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "prepare-cold-answer")]
pub struct PrepareColdAnswer {
    /// agents that compacted
    #[serde(default)]
    pub compacted: u32,
    /// agents that did not, by `SKIPPED_*` reason; left out when none
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub skipped: BTreeMap<String, u32>,
    /// agents whose compaction failed; left out when none
    #[serde(default, skip_serializing_if = "is_zero")]
    pub failed: u32,
    /// agents still compacting when the wait ended; left out when none
    #[serde(default, skip_serializing_if = "is_zero")]
    pub going: u32,
    /// agents not asked, because their MICA doesn't offer [`HELLO_FEATURE_PREPARE_COLD`]; left out when none
    #[serde(default, skip_serializing_if = "is_zero")]
    pub not_asked: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl PrepareColdAnswer {
    /// whether anything was still compacting at the end of the wait
    pub fn unfinished(&self) -> bool {
        self.going > 0
    }
}

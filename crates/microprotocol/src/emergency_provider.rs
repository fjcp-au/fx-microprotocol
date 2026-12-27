//! The emergency provider, and every Claude account's figures (docs/emergency-provider.md; the
//! design is fx-agents-arch's `docs/2026-11-28-accounts-and-limits-design.md`): what the
//! agents, the macro harness and its clients say to each other about switching agents to the
//! emergency provider and back, and about each account's last figures.
//!
//! - **The override:** `meta.json`'s `emergency` ([`Override`]), set while an agent is switched
//! - **The flags:** `emergency` and `emergency_provider` on `ui_events::Event::ProviderChanged`,
//!   `agents::SummaryFields` and the `conversations` items; `emergency` on `limits::Limit` and
//!   `limits::LimitSummary`
//! - **The requests:** `emergency-on` and `emergency-off` ([`Scope`]: `agents` or `all`), from a
//!   client, or from a MICA as `ui_events::Event::{EmergencyOn, EmergencyOff}` (when the harness
//!   offers [`HARNESS_FEATURE_EMERGENCY`]); a MICA's is answered with
//!   `ui_events::Request::EmergencyResult` ([`AgentResult`])
//! - **The record entries:** `emergency`, `emergency_compaction` and `emergency_clear`
//!   (`entry::Body`)
//! - **The accounts' figures:** the `claude-accounts` line ([`ClaudeAccounts`],
//!   `ui_events::Event::ClaudeAccounts`), from the macro harness to every client
//! - **The push names** ([`PUSH_LIMITED_EMERGENCY`], [`PUSH_EMERGENCY_OVER`],
//!   [`PUSH_ACCOUNT_RESET_COLLAPSE_ID`])
//!
//! What is the macro harness's or MICA's own is not here: the switching, the contexts it keeps
//! apart, the gate, the notices and the files. Everything is additive: an optional field is left
//! out when absent, and a name this build doesn't know reads as the `Other` of its type.

use serde::{Deserialize, Serialize};

use crate::limits::Limit;
use crate::ui_events::{UsageLimits, UsageSpend};

/// the inbound `harness` line's `features`: the macro harness takes `emergency-on` and
/// `emergency-off` from a MICA (`ui_events::Event::EmergencyOn`) and answers them. A MICA that
/// was not offered it takes only the bare form of the commands (this agent), on its own
pub const HARNESS_FEATURE_EMERGENCY: &str = "emergency";

/// the name `/emergency-on` and `/emergency-off` read as every agent of the macrospace; reserved,
/// so no agent is named it
pub const ALL_AGENTS: &str = "all";

/// the push category sent when an agent is held by a limit and the emergency provider could carry it
pub const PUSH_LIMITED_EMERGENCY: &str = "limited-emergency";

/// the push category sent when Claude has quota again while agents are switched
pub const PUSH_EMERGENCY_OVER: &str = "emergency-over";

/// the collapse id of the push that says a non-active limited account's window has reset: one per
/// window and reset, so a second send of the same one replaces the first
pub const PUSH_ACCOUNT_RESET_COLLAPSE_ID: &str = "account-reset";

/// an agent's switch to the emergency provider, as `meta.json` keeps it under `emergency`; absent
/// while the agent is not switched. "Back" is the pins and config the agent had, which are never
/// touched while this is set
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Override {
    /// the emergency provider's name in the config (`fireworks`)
    #[serde(default)]
    pub provider: String,
    /// when it was switched, `2026-11-28 20:55:27+08:00`: the local offset, as
    /// `limits::LimitNotice::since` is written
    #[serde(default)]
    pub since: String,
    /// who switched it: an agent's address, or the human's marker ([`STARTER_FELIX`](crate::agents::STARTER_FELIX))
    #[serde(default)]
    pub by: String,
    /// the limit the agent was held by at the switch, recorded only when it was limited, so the
    /// notice that Claude has quota again, and `/emergency-off`'s hold of an agent whose limit
    /// still lasts, can use it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<Limit>,
}

/// which agents an `emergency-on` or `emergency-off` is for: `agents` (names in the caller's
/// microspace, or `CODE/NAME` addresses), or `all` (every agent of the macrospace, folder and file
/// agents, active or not). The bare form, for the caller itself, is not on this wire. Flattened
/// into the request beside its `req`
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scope {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<String>,
    /// every agent of the macrospace; sent only when true
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all: bool,
}

impl Scope {
    /// every agent of the macrospace
    pub fn everyone() -> Scope {
        Scope { agents: vec![], all: true }
    }

    /// the named agents
    pub fn of(agents: &[&str]) -> Scope {
        Scope { agents: agents.iter().map(|a| a.to_string()).collect(), all: false }
    }

    /// whether it names a set to act on: `all` alone, or `agents` alone and non-empty with no name
    /// that reads as `all`; anything else is refused by the macro harness
    pub fn is_valid(&self) -> bool {
        if self.all {
            self.agents.is_empty()
        } else {
            !self.agents.is_empty() && self.agents.iter().all(|a| !a.is_empty() && a != ALL_AGENTS)
        }
    }
}

/// what became of one agent in an `emergency-on` or `emergency-off`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    /// it is on the other provider now (its next turn runs there)
    Switched,
    /// it already was as asked (on the emergency provider for `on`; not switched, a no-op, for `off`)
    Already,
    /// it was left as it was (no emergency provider set, no such agent, the agent could not be reached)
    NotSwitched,
    /// the request was refused for this agent; `detail` says why
    Refused,
    /// an outcome this build doesn't know
    #[default]
    #[serde(other)]
    Other,
}

/// the model change a switch makes, for the reply's words
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelChange {
    /// the label before (`claude-code/opus (large)`), as `provider-changed`'s `name`
    #[serde(default)]
    pub from: String,
    /// the label after
    #[serde(default)]
    pub to: String,
}

/// one agent's outcome in an `emergency-result`
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentResult {
    /// the agent's `CODE/NAME` address
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub outcome: Outcome,
    /// a line for a person or the model: why it was refused or not switched; left out when empty
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// for a switch: the model before and after; left out otherwise
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelChange>,
    /// for the switch of a limited agent: when Claude resets, epoch seconds (as
    /// `ui_events::UsageWindow::resets_at`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
}

/// what a record's `emergency` entry marks
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mark {
    /// the agent switched to the emergency provider: what follows is the emergency context
    On,
    /// the agent switched back: the emergency context joins the main one
    Off,
    /// a mark this build doesn't know
    #[default]
    #[serde(other)]
    Other,
}

/// one Claude account's figures in the `claude-accounts` line
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountFigures {
    /// its name in `claude-accounts.json` (docs/claude-accounts.md), never an email, a path or a token
    #[serde(default)]
    pub name: String,
    /// (since v7.14.0) the name to show for it, from `claude_accounts::shown(name)`: `anthropic` for `default`,
    /// else the name itself; left out when the sender does not fill it, and a reader falls back to
    /// `shown(name)`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<String>,
    /// the account the agents run on now; sent only when true
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub active: bool,
    /// its newest figures, as the `usage-limits` event has them (its `account` is this `name`);
    /// left out when none have been seen. A window is never dropped once reset: the reader words
    /// it as `free since` the reset (a window with no `five_hour` is `default`'s: the weekly alone)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<UsageLimits>,
    /// (since v7.12.0) its newest extra-usage figures, as the `usage-spend` event has them (its `account` is
    /// this `name`); left out when none have been seen. Replayed with the line, so a client that attaches
    /// late shows each account's own spend, not the last one sent
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spend: Option<UsageSpend>,
}

/// the `claude-accounts` line: every account's last figures, names and figures only, from the macro
/// harness to every client, a last-value event like `pacing`, sent at each change and replayed to a
/// client that attaches later
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaudeAccounts {
    #[serde(default)]
    pub accounts: Vec<AccountFigures>,
    /// the emergency providers the macrospace's config names, for the all-agents menus; left out
    /// when none is set (the feature is off)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub emergency_providers: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scope_is_all_or_names_and_never_both() {
        assert!(Scope::everyone().is_valid());
        assert!(Scope::of(&["engineer", "arch/comms"]).is_valid());
        assert!(!Scope::default().is_valid(), "nothing named");
        assert!(!Scope::of(&["all"]).is_valid(), "all is reserved as a name");
        assert!(!Scope { agents: vec!["x".into()], all: true }.is_valid());
        assert!(!Scope::of(&[""]).is_valid());
        assert_eq!(serde_json::to_string(&Scope::everyone()).unwrap(), r#"{"all":true}"#);
        assert_eq!(serde_json::to_string(&Scope::of(&["a"])).unwrap(), r#"{"agents":["a"]}"#);
    }

    #[test]
    fn a_name_this_build_does_not_know_reads_as_other() {
        assert_eq!(serde_json::from_str::<Outcome>(r#""queued""#).unwrap(), Outcome::Other);
        assert_eq!(serde_json::from_str::<Mark>(r#""pause""#).unwrap(), Mark::Other);
        assert_eq!(serde_json::from_str::<Outcome>(r#""not-switched""#).unwrap(), Outcome::NotSwitched);
    }
}

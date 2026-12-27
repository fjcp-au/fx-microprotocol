//! Usage limits and cold-resume gates (docs/limits.md; the design is
//! fx-agents-arch's `docs/2026-11-26-limits-and-cold-resume-design.md`): the
//! `limit` object a core's `turn_end` carries, the `limit` event MICA sends
//! its harness, the summary's `limit`, and the choices of the cold-resume
//! gate.
//!
//! - the lines themselves are `core_wire::TurnEnd` (the core's `turn_end`),
//!   `ui_events::Event::Limit`, `agents::SummaryFields::limit` and
//!   `ui_events::GateRequest::Approve`'s `choices` and `default`
//! - everything here is additive: an optional field is left out when absent, a
//!   name this build doesn't know reads as the `Other` of its type

use serde::{Deserialize, Serialize};

/// what stopped the agent
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LimitKind {
    /// a usage window (a subscription's 5-hour or 7-day window) is rejected: it
    /// resets at `resets_at`
    Window,
    /// the provider's credit is out and nothing says when it comes back
    Credit,
    /// a spending cap the account set was reached; the reset is in the
    /// provider's text when it parses
    Cap,
    /// a kind this build doesn't know
    #[default]
    #[serde(other)]
    Other,
}

/// the limit a core's failed `turn_end` reports (the core wire's `limit`), and
/// the core of the `limit` event. Everything but `kind` is left out when unknown
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limit {
    /// what stopped it; absent reads as `other`
    #[serde(default)]
    pub kind: LimitKind,
    /// the `usage-limits` source the limit belongs to (`claude-subscription`)
    /// when there is one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// else the provider's name (`anthropic-opus`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// the Claude account the agent was running on when the limit hit (the
    /// `claude_accounts` name, never an email or a token); absent when unknown
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// the window's name as the provider gave it (`five_hour`, `seven_day`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<String>,
    /// when the limit lifts, epoch seconds (as `ui_events::UsageWindow::resets_at`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
    /// the human can lift it sooner by topping up (extra usage is out too, or
    /// the kind is credit): sent only when true, never `false`
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub topup: bool,
    /// the provider's own words, shown and never parsed
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// the limit is on the emergency provider (a credit-out there is a `credit` limit): sent only
    /// when true, never `false` (docs/emergency-provider.md)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub emergency: bool,
}

/// the `limit` event's object: the limit, with when it began and whom MICA
/// told. The `limit` fields sit beside `since` and `beacon_to`
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitNotice {
    #[serde(flatten)]
    pub limit: Limit,
    /// when the limit was first seen, `2026-11-26 14:07:54+08:00`: the local
    /// offset, as `agents::AgentProgress::at` is written
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// the address the beacon went to (`arch/comms`); absent when it went to
    /// no one (the agent is the coordinator itself) or has not gone
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beacon_to: Option<String>,
}

/// the summary's `limit` (a harness's session summary of a `limited` agent):
/// what a row needs for its words and its Try now
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitSummary {
    #[serde(default)]
    pub kind: LimitKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
    /// as `Limit::topup`: sent only when true
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub topup: bool,
    /// as `Limit::emergency`: sent only when true
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub emergency: bool,
    /// (since v6.22.0) the account the limit was hit on, as `Limit::account`: absent when unknown;
    /// an older reader ignores it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

impl From<&Limit> for LimitSummary {
    fn from(limit: &Limit) -> LimitSummary {
        LimitSummary { kind: limit.kind, resets_at: limit.resets_at, topup: limit.topup, emergency: limit.emergency, account: limit.account.clone() }
    }
}

/// one answer an approval offers (`GateRequest::Approve`'s `choices`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    /// what the `decision`'s `answer` carries when it is chosen
    pub id: String,
    /// the button's words
    pub label: String,
}

impl Choice {
    pub fn new(id: &str, label: &str) -> Choice {
        Choice { id: id.into(), label: label.into() }
    }
}

/// the cold-resume gate's command, as the `approve` names it
pub const COLD_RESUME_COMMAND: &str = "resume on a cold cache";

/// the cold-resume gate's choices, by id: send the context as it is (the
/// default), compact it first, empty it in place, or send nothing
pub const COLD_SEND: &str = "send";
pub const COLD_COMPACT: &str = "compact";
pub const COLD_CLEAR: &str = "clear";
pub const COLD_CANCEL: &str = "cancel";

/// the cold-resume gate's choices in their order, for a MICA building the
/// gate and a harness answering one
pub fn cold_resume_choices() -> Vec<Choice> {
    vec![Choice::new(COLD_SEND, "Send"), Choice::new(COLD_COMPACT, "Compact first"), Choice::new(COLD_CLEAR, "Clear context"), Choice::new(COLD_CANCEL, "Cancel")]
}

/// the tool that asks the human a yes, no or cancel question
pub const YES_NO_TOOL: &str = "ask-yes-no";

/// the yes-no-cancel gate's choices, by id
pub const YES_NO_YES: &str = "yes";
pub const YES_NO_NO: &str = "no";

/// the choice that declines at any gate with choices: the agent does nothing and may ask
/// again. The audit's `approval` is `declined` for this choice alone. Equal to [`COLD_CANCEL`]
pub const CANCEL_CHOICE: &str = "cancel";

/// the yes-no-cancel gate's choices in their order (the default is `yes`)
pub fn yes_no_cancel_choices() -> Vec<Choice> {
    vec![Choice::new(YES_NO_YES, "Yes"), Choice::new(YES_NO_NO, "No"), Choice::new(CANCEL_CHOICE, "Cancel")]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_limit_leaves_out_what_is_unknown_and_reads_an_unknown_kind_as_other() {
        let bare: Limit = serde_json::from_value(json!({"kind": "credit", "provider": "anthropic-opus"})).unwrap();
        assert_eq!(bare, Limit { kind: LimitKind::Credit, provider: Some("anthropic-opus".into()), ..Limit::default() });
        assert_eq!(serde_json::to_value(&bare).unwrap(), json!({"kind": "credit", "provider": "anthropic-opus"}));
        let full = json!({"kind": "window", "source": "claude-subscription", "window": "five_hour", "resets_at": 1795688400, "topup": true,
                          "message": "You've hit your session limit · resets 6:20pm (Australia/Perth)"});
        let limit: Limit = serde_json::from_value(full.clone()).unwrap();
        assert_eq!((limit.kind, limit.resets_at, limit.topup), (LimitKind::Window, Some(1795688400), true));
        assert_eq!(serde_json::to_value(&limit).unwrap(), full);
        let newer: Limit = serde_json::from_value(json!({"kind": "quota", "later": 1})).unwrap();
        assert_eq!(newer.kind, LimitKind::Other);
        let none: Limit = serde_json::from_value(json!({})).unwrap();
        assert_eq!(none, Limit::default());
        assert_eq!(serde_json::to_value(&Limit { topup: false, ..limit }).unwrap().get("topup"), None, "never written false");
    }

    #[test]
    fn a_limit_carries_the_account_it_hit_on_and_an_old_payload_without_it_decodes() {
        let line = json!({"kind": "window", "source": "claude-subscription", "account": "work", "window": "five_hour", "resets_at": 1795688400});
        let limit: Limit = serde_json::from_value(line.clone()).unwrap();
        assert_eq!(limit.account.as_deref(), Some("work"));
        assert_eq!(serde_json::to_value(&limit).unwrap(), line, "present: written back");
        let old: Limit = serde_json::from_value(json!({"kind": "window", "window": "five_hour"})).unwrap();
        assert_eq!(old.account, None);
        assert_eq!(serde_json::to_value(&old).unwrap().get("account"), None, "absent: left out");
        // flattened onto the event's object, LimitNotice unchanged
        let notice: LimitNotice = serde_json::from_value(json!({"kind": "window", "account": "work", "since": "2026-11-26 14:07:54+08:00"})).unwrap();
        assert_eq!((notice.limit.account.as_deref(), notice.since.as_deref()), (Some("work"), Some("2026-11-26 14:07:54+08:00")));
        assert_eq!(serde_json::to_value(&notice).unwrap()["account"], "work");
        // the summary's LimitSummary carries it too (since v6.22.0), and leaves it out when unknown
        assert_eq!(serde_json::to_value(LimitSummary::from(&notice.limit)).unwrap()["account"], "work");
        assert_eq!(serde_json::to_value(LimitSummary::from(&old)).unwrap().get("account"), None);
        let summary: LimitSummary = serde_json::from_value(json!({"kind": "window"})).unwrap();
        assert_eq!(summary.account, None);
    }

    #[test]
    fn the_notice_carries_the_limit_beside_since_and_beacon_to() {
        let line = json!({"kind": "window", "window": "five_hour", "resets_at": 1795688400, "topup": true, "since": "2026-11-26 14:07:54+08:00", "beacon_to": "arch/comms"});
        let notice: LimitNotice = serde_json::from_value(line.clone()).unwrap();
        assert_eq!((notice.limit.kind, notice.since.as_deref(), notice.beacon_to.as_deref()), (LimitKind::Window, Some("2026-11-26 14:07:54+08:00"), Some("arch/comms")));
        assert_eq!(serde_json::to_value(&notice).unwrap(), line);
        let summary = LimitSummary::from(&notice.limit);
        assert_eq!(serde_json::to_value(&summary).unwrap(), json!({"kind": "window", "resets_at": 1795688400, "topup": true}));
    }

    #[test]
    fn the_cold_gate_offers_send_first_and_cancel_last() {
        let ids: Vec<String> = cold_resume_choices().into_iter().map(|c| c.id).collect();
        assert_eq!(ids, [COLD_SEND, COLD_COMPACT, COLD_CLEAR, COLD_CANCEL]);
        let yes_no: Vec<(String, String)> = yes_no_cancel_choices().into_iter().map(|c| (c.id, c.label)).collect();
        assert_eq!(yes_no, [("yes".into(), "Yes".into()), ("no".into(), "No".into()), ("cancel".into(), "Cancel".into())]);
        assert_eq!(CANCEL_CHOICE, COLD_CANCEL, "one decline for every gate with choices");
        assert_eq!(serde_json::to_value(Choice::new("send", "Send")).unwrap(), json!({"id": "send", "label": "Send"}));
    }
}

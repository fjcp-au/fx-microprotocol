//! docs/fixtures/emergency.jsonl: the emergency provider's wire (docs/emergency-provider.md) ---
//! the `meta.json` override, a request's scope, an agent's result, the `claude-accounts` line,
//! the record's entries and the flags on the summary and the limit.
//!
//! Each `wire` decodes into its type and re-encodes to the same object; the older-reader tests
//! read the same lines as a build that predates the emergency provider.

use microprotocol::agents::SummaryFields;
use microprotocol::emergency_provider::{AgentResult, ClaudeAccounts, Mark, Outcome, Override, Scope};
use microprotocol::entry::{Body, Entry};
use microprotocol::limits::{Limit, LimitKind, LimitSummary};
use microprotocol::packages::ListingFields;
use microprotocol::ui_events::{Event, Request};
use serde::Deserialize;
use serde_json::{json, Value};

const STREAM: &str = include_str!("../../../docs/fixtures/emergency.jsonl");

fn lines(link: &str) -> Vec<Value> {
    let all: Vec<Value> = STREAM.lines().map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}"))).collect();
    all.into_iter().filter(|l| l["link"] == link).collect()
}

fn round_trips<T: serde::Serialize + for<'a> Deserialize<'a>>(link: &str) -> Vec<T> {
    let found = lines(link);
    assert!(!found.is_empty(), "no `{link}` lines");
    found
        .iter()
        .map(|l| {
            let value: T = serde_json::from_value(l["wire"].clone()).unwrap_or_else(|e| panic!("{e}: {l}"));
            assert_eq!(serde_json::to_value(&value).unwrap(), l["wire"], "re-encoded differently: {l}");
            value
        })
        .collect()
}

#[test]
fn the_override_keeps_the_limit_only_when_the_agent_was_limited() {
    let found: Vec<Override> = round_trips("override");
    assert_eq!(found[0].provider, "fireworks");
    assert_eq!(found[0].limit.as_ref().map(|l| l.kind), Some(LimitKind::Window));
    assert_eq!(found[1].limit, None);
}

#[test]
fn a_scope_is_names_or_all() {
    let found: Vec<Scope> = round_trips("scope");
    assert!(found.iter().all(Scope::is_valid));
    assert_eq!(found[0], Scope::of(&["engineer", "arch/comms"]));
    assert_eq!(found[1], Scope::everyone());
}

#[test]
fn the_requests_flatten_the_scope_beside_req_and_decode_leniently() {
    let on: Event = serde_json::from_value(json!({"type": "emergency-on", "req": "e1", "agents": ["engineer"]})).unwrap();
    assert_eq!(on, Event::EmergencyOn { req: "e1".into(), scope: Scope::of(&["engineer"]) });
    assert_eq!(serde_json::to_value(&on).unwrap(), json!({"type": "emergency-on", "req": "e1", "agents": ["engineer"]}));
    let off: Event = serde_json::from_value(json!({"type": "emergency-off", "req": "e2", "all": true})).unwrap();
    assert_eq!(off, Event::EmergencyOff { req: "e2".into(), scope: Scope::everyone() });
    // a request with no scope still yields its req, so the answer can say what is wrong
    let bare: Event = serde_json::from_value(json!({"type": "emergency-on", "req": "e3"})).unwrap();
    assert!(matches!(&bare, Event::EmergencyOn { req, scope } if req == "e3" && !scope.is_valid()));
}

#[test]
fn the_results_read_and_write_as_the_docs_have_it() {
    let found: Vec<AgentResult> = round_trips("result");
    assert_eq!(found[0].outcome, Outcome::Switched);
    assert_eq!(found[0].resets_at, Some(1796083200));
    assert_eq!(found[0].model.as_ref().map(|m| m.to.as_str()), Some("fireworks/kimi (large)"));
    assert_eq!(found[1].outcome, Outcome::Already);
    assert_eq!(found[2].outcome, Outcome::NotSwitched);
    assert_eq!(found[3].outcome, Outcome::Refused);
    let answer: Request = serde_json::from_value(json!({"type": "emergency-result", "req": "e1", "results": [found[1].clone()]})).unwrap();
    assert!(matches!(&answer, Request::EmergencyResult { req, results, detail } if req == "e1" && results.len() == 1 && detail.is_empty()));
    // an outcome this build doesn't know reads as other
    let future: AgentResult = serde_json::from_value(json!({"agent": "a/b", "outcome": "queued"})).unwrap();
    assert_eq!(future.outcome, Outcome::Other);
}

#[test]
fn the_accounts_line_carries_names_and_figures_only() {
    let found: Vec<ClaudeAccounts> = round_trips("accounts");
    assert!(found[0].accounts[0].active && !found[0].accounts[1].active);
    let default = found[0].accounts[1].usage.as_ref().unwrap();
    assert_eq!(default.windows.len(), 1, "default has the weekly window alone");
    assert_eq!(found[0].emergency_providers, ["fireworks"]);
    // (since v7.12.0) an account's own extra-usage spend rides with it, so each account shows its own figures
    let spend = found[0].accounts[1].spend.as_ref().unwrap();
    assert_eq!(spend.account.as_deref(), Some("default"));
    assert_eq!(spend.balance.as_ref().unwrap().amount_minor, 5000);
    assert_eq!(found[0].accounts[0].spend, None, "left out when none was seen");
    // (since v7.14.0) `shown` rides beside the stored name when the sender fills it, and is left out otherwise
    assert_eq!(found[0].accounts[1].shown.as_deref(), Some("anthropic"));
    assert_eq!(found[0].accounts[0].shown, None, "left out when the sender does not fill it");
    assert!(found[0].accounts[0].usage.is_some());
    let bare = serde_json::to_value(&found[1].accounts[0]).unwrap();
    assert!(bare.get("shown").is_none());
    // a reader before 7.14 skips it and still has the stored name
    #[derive(Deserialize)]
    struct Figures713 {
        name: String,
        #[serde(default)]
        active: bool,
    }
    let old: Figures713 = serde_json::from_value(serde_json::to_value(&found[0].accounts[1]).unwrap()).unwrap();
    assert_eq!((old.name.as_str(), old.active), ("default", false));
    assert_eq!(found[1].accounts[0].usage, None);
    assert!(found[1].emergency_providers.is_empty());
    let event: Event = serde_json::from_value(json!({"type": "claude-accounts", "accounts": [{"name": "work"}]})).unwrap();
    assert!(matches!(&event, Event::ClaudeAccounts(a) if a.accounts[0].name == "work"));
}

#[test]
fn the_entries_are_snake_case_kinds_a_reader_skips_when_it_does_not_know_them() {
    let found = lines("entry");
    let kinds = ["emergency", "emergency", "emergency_compaction", "emergency_clear"];
    for (line, kind) in found.iter().zip(kinds) {
        let entry = Entry::new(&serde_json::from_value::<Body>(line["wire"].clone()).unwrap_or_else(|e| panic!("{e}: {line}")), "2026-11-28T20:55:27+08:00");
        assert_eq!(entry.0["kind"], kind);
        for (key, value) in line["wire"].as_object().unwrap() {
            assert_eq!(&entry.0[key], value, "{key} of {line}");
        }
    }
    assert!(matches!(serde_json::from_value::<Body>(found[0]["wire"].clone()).unwrap(), Body::Emergency { state: Mark::On, .. }));
    assert!(matches!(serde_json::from_value::<Body>(found[1]["wire"].clone()).unwrap(), Body::Emergency { state: Mark::Off, .. }));
    assert!(matches!(serde_json::from_value::<Body>(found[3]["wire"].clone()).unwrap(), Body::EmergencyClear { .. }));
    // an older build has no such variants: the line is `Unknown`, and its fields survive in the entry
    let line = Entry::parse(r#"{"kind":"emergency","seq":7,"state":"on","provider":"fireworks","by":"felix","future":1}"#).unwrap();
    assert!(matches!(line.body(), Body::Emergency { .. }));
    assert_eq!(line.0["future"], 1);
    assert_eq!(microprotocol::entry::KIND_EMERGENCY_COMPACTION, "emergency_compaction");
    assert_eq!(microprotocol::entry::KIND_EMERGENCY_CLEAR, "emergency_clear");
}

#[test]
fn the_flags_ride_the_summary_the_listing_and_the_limit() {
    for line in lines("flags") {
        let summary: SummaryFields = serde_json::from_value(line["wire"].clone()).unwrap();
        let mut with_stamp = line["wire"].clone();
        with_stamp["stamp"] = json!("s");
        let listing: ListingFields = serde_json::from_value(with_stamp).unwrap();
        assert_eq!((summary.emergency, &summary.emergency_provider), (listing.emergency, &listing.emergency_provider));
        let encoded = serde_json::to_value(&summary).unwrap();
        for (key, value) in line["wire"].as_object().unwrap() {
            assert_eq!(&encoded[key], value);
        }
    }
    // the flags are left out when false or absent, so an older reader sees the same line
    let plain = serde_json::to_value(SummaryFields::default()).unwrap();
    assert!(plain.get("emergency").is_none() && plain.get("emergency_provider").is_none());
    let limits: Vec<Limit> = round_trips("limit");
    assert!(limits[0].emergency);
    assert!(LimitSummary::from(&limits[0]).emergency);
    let old: Limit = serde_json::from_value(json!({"kind": "credit", "provider": "p"})).unwrap();
    assert!(!old.emergency);
    assert_eq!(serde_json::to_value(LimitSummary::from(&old)).unwrap(), json!({"kind": "credit"}));
}

#[test]
fn the_names_are_the_designs() {
    use microprotocol::emergency_provider::{HARNESS_FEATURE_EMERGENCY, PUSH_ACCOUNT_RESET_COLLAPSE_ID, PUSH_EMERGENCY_OVER, PUSH_LIMITED_EMERGENCY};
    assert_eq!(microprotocol::ui_events::HARNESS_FEATURE_EMERGENCY, HARNESS_FEATURE_EMERGENCY);
    assert_eq!((PUSH_LIMITED_EMERGENCY, PUSH_EMERGENCY_OVER, PUSH_ACCOUNT_RESET_COLLAPSE_ID), ("limited-emergency", "emergency-over", "account-reset"));
}

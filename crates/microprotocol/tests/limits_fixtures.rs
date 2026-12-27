//! Usage limits and cold-resume gates (docs/limits.md): the `limit` object, the
//! `limit` event, the summary's `limited` state and `limit`, the approval's
//! `choices`, and the resume queue's `limited` entries. Each is additive, so
//! a reader of v6.5.0 --- the `*650` copies below, which are that version's
//! types as they were --- still decodes the new lines and skips what it does
//! not know. docs/fixtures/resume-limited.jsonl round-trips as well.

use microprotocol::agents::{AgentState, SummaryFields};
use microprotocol::core_wire::{Outcome, Status, TurnEnd};
use microprotocol::limits::{cold_resume_choices, Choice, Limit, LimitKind, COLD_CANCEL, COLD_COMPACT, COLD_SEND};
use microprotocol::resume::{EntryState, Event as ResumeEvent, HoldReason, Why};
use microprotocol::ui_events::{Event, GateRequest};
use serde::Deserialize;
use serde_json::{json, Value};

const RESUME_LIMITED: &str = include_str!("../../../docs/fixtures/resume-limited.jsonl");

/// the core wire's `turn_end`, as a v6.5.0 reader had it: no `limit`, and a plain string for the outcome
#[derive(Debug, Deserialize)]
struct TurnEnd650 {
    outcome: String,
    status: Status,
}

/// the ui events, as a v6.5.0 reader had them: any type it does not know is skipped
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum Event650 {
    CwdChanged { cwd: String },
    #[serde(other)]
    Unknown,
}

/// the approval, as a v6.5.0 reader had it: y/N, with no `choices`
#[derive(Debug, Deserialize)]
struct Approve650 {
    command: String,
    detail: String,
}

/// the agent states a v6.5.0 reader knew; one it does not know reads as `unknown`
#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum AgentState650 {
    Working,
    Idle,
    Waiting,
    Approval,
    Paused,
    #[serde(other)]
    Unknown,
}

/// a summary's added fields, as a v6.5.0 reader had them
#[derive(Debug, Deserialize)]
struct SummaryFields650 {
    #[serde(default)]
    starter: Option<String>,
    #[serde(default)]
    starred: bool,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Why650 {
    MidTurn,
    Standing,
    #[serde(other)]
    Other,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Reason650 {
    Ask,
    Rejected,
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
struct QueueEntry650 {
    name: String,
    why: Why650,
    reason: Option<Reason650>,
}

#[derive(Debug, Deserialize)]
struct Queue650 {
    entries: Vec<QueueEntry650>,
}

fn window_limit() -> Value {
    json!({"kind": "window", "source": "claude-subscription", "window": "five_hour", "resets_at": 1795688400, "topup": true,
           "message": "You've hit your session limit · resets 6:20pm (Australia/Perth)"})
}

#[test]
fn a_failed_turn_end_carries_the_limit_and_an_older_reader_still_reads_it_as_failed() {
    let line = json!({"type": "turn_end", "outcome": "failed", "status": {"percent": 41, "resendable": true}, "limit": window_limit()});
    let end: TurnEnd = serde_json::from_value(line.clone()).unwrap();
    assert_eq!(end.outcome, Outcome::Failed);
    let limit = end.limit.as_ref().unwrap();
    assert_eq!((limit.kind, limit.window.as_deref(), limit.resets_at, limit.topup), (LimitKind::Window, Some("five_hour"), Some(1795688400), true));
    assert_eq!(serde_json::to_value(&end).unwrap(), line, "round trip");
    // the 6.5.0 reader: the unknown `limit` is ignored and the turn is what it always was, failed and resendable
    let old: TurnEnd650 = serde_json::from_value(line).unwrap();
    assert_eq!((old.outcome.as_str(), old.status), ("failed", Status { percent: 41, resendable: true, ..Default::default() }));
    // a turn that was not limited has no `limit`, and writes none
    let plain = serde_json::to_value(TurnEnd { outcome: Outcome::Answered, status: Status { percent: 3, ..Default::default() }, limit: None }).unwrap();
    assert_eq!(plain, json!({"type": "turn_end", "outcome": "answered", "status": {"percent": 3, "resendable": false}}));
    // a core newer than this reader: an outcome it does not know, and a limit kind it does not know
    let newer: TurnEnd = serde_json::from_value(json!({"type": "turn_end", "outcome": "paused", "status": {"percent": 0, "resendable": false},
                                                        "limit": {"kind": "quota"}})).unwrap();
    assert_eq!((newer.outcome, newer.limit.map(|l| l.kind)), (Outcome::Other, Some(LimitKind::Other)));
    // a turn_end of 6.5.0 (no limit) still decodes here
    let before: TurnEnd = serde_json::from_value(json!({"type": "turn_end", "outcome": "failed", "status": {"percent": 1, "resendable": true}})).unwrap();
    assert_eq!(before.limit, None);
}

#[test]
fn the_limit_event_is_a_last_value_and_the_bare_form_means_not_limited() {
    let line = json!({"type": "limit", "limit": {"kind": "window", "source": "claude-subscription", "window": "five_hour", "resets_at": 1795688400, "topup": true,
                                                 "since": "2026-11-26 14:07:54+08:00", "beacon_to": "arch/comms"}});
    let event: Event = serde_json::from_value(line.clone()).unwrap();
    let Event::Limit { limit: Some(notice) } = &event else { panic!("{event:?}") };
    assert_eq!((notice.limit.kind, notice.since.as_deref(), notice.beacon_to.as_deref()), (LimitKind::Window, Some("2026-11-26 14:07:54+08:00"), Some("arch/comms")));
    assert_eq!(serde_json::to_value(&event).unwrap(), line);
    let bare: Event = serde_json::from_value(json!({"type": "limit"})).unwrap();
    assert_eq!(bare, Event::Limit { limit: None });
    assert_eq!(serde_json::to_value(&bare).unwrap(), json!({"type": "limit"}));
    // a limit with no beacon (the agent is the coordinator) and no reset (credit)
    let credit: Event = serde_json::from_value(json!({"type": "limit", "limit": {"kind": "credit", "provider": "anthropic-opus", "since": "s"}})).unwrap();
    let Event::Limit { limit: Some(notice) } = credit else { panic!() };
    assert_eq!((notice.limit.kind, notice.limit.resets_at, notice.beacon_to), (LimitKind::Credit, None, None));
    // the account the agent was on (v6.18.0) rides on the event's object; an event without it still decodes
    let with_account = json!({"type": "limit", "limit": {"kind": "window", "source": "claude-subscription", "account": "work", "window": "five_hour",
                                                         "resets_at": 1795688400, "since": "2026-11-26 14:07:54+08:00"}});
    let event: Event = serde_json::from_value(with_account.clone()).unwrap();
    let Event::Limit { limit: Some(notice) } = &event else { panic!("{event:?}") };
    assert_eq!((notice.limit.account.as_deref(), notice.beacon_to.as_deref()), (Some("work"), None));
    assert_eq!(serde_json::to_value(&event).unwrap(), with_account);
    let Event::Limit { limit: Some(before) } = serde_json::from_value(line.clone()).unwrap() else { panic!() };
    assert_eq!(before.limit.account, None);
    assert_eq!(serde_json::from_value::<Event650>(with_account).unwrap(), Event650::Unknown);
    // a 6.5.0 reader skips the event, as it skips any it does not know
    assert_eq!(serde_json::from_value::<Event650>(line).unwrap(), Event650::Unknown);
    assert_eq!(serde_json::from_value::<Event650>(json!({"type": "limit"})).unwrap(), Event650::Unknown);
    assert_eq!(serde_json::from_value::<Event650>(json!({"type": "cwd-changed", "cwd": "."})).unwrap(), Event650::CwdChanged { cwd: ".".into() });
}

#[test]
fn the_limited_state_and_the_summary_limit_are_additive() {
    assert_eq!(serde_json::to_value(AgentState::Limited).unwrap(), json!("limited"));
    assert_eq!(serde_json::from_value::<AgentState>(json!("limited")).unwrap(), AgentState::Limited);
    // an older build reads the state as unknown
    assert_eq!(serde_json::from_value::<AgentState650>(json!("limited")).unwrap(), AgentState650::Unknown);
    assert_eq!(serde_json::from_value::<AgentState650>(json!("approval")).unwrap(), AgentState650::Approval);
    // the summary's limit: what a row needs, left out when none
    let line = json!({"starter": "felix", "starred": true, "limit": {"kind": "window", "resets_at": 1795688400, "topup": true}});
    let summary: SummaryFields = serde_json::from_value(line.clone()).unwrap();
    let limit = summary.limit.as_ref().unwrap();
    assert_eq!((limit.kind, limit.resets_at, limit.topup), (LimitKind::Window, Some(1795688400), true));
    assert_eq!(serde_json::to_value(&summary).unwrap(), line);
    assert_eq!(serde_json::to_value(SummaryFields::default()).unwrap(), json!({}));
    let old: SummaryFields650 = serde_json::from_value(line).unwrap();
    assert_eq!((old.starter.as_deref(), old.starred), (Some("felix"), true));
    // the account the limit was hit on (since v6.22.0): left out when unknown, ignored by an older reader
    let line = json!({"limit": {"kind": "window", "resets_at": 1795688400, "account": "anthropic2"}});
    let summary: SummaryFields = serde_json::from_value(line.clone()).unwrap();
    assert_eq!(summary.limit.as_ref().unwrap().account.as_deref(), Some("anthropic2"));
    assert_eq!(serde_json::to_value(&summary).unwrap(), line);
    // the other states and the older summary are unchanged
    let before: SummaryFields = serde_json::from_value(json!({"starter": "felix"})).unwrap();
    assert_eq!(before.limit, None);
}

#[test]
fn an_approval_may_offer_choices_and_an_older_front_end_keeps_y_n() {
    let line = json!({"type": "approve", "command": "resume on a cold cache", "detail": "182k tokens to re-read uncached",
                      "choices": [{"id": "send", "label": "Send"}, {"id": "compact", "label": "Compact first"}, {"id": "clear", "label": "Clear context"}, {"id": "cancel", "label": "Cancel"}],
                      "default": "send"});
    let gate: GateRequest = serde_json::from_value(line.clone()).unwrap();
    let GateRequest::Approve { choices, default, .. } = &gate else { panic!("{gate:?}") };
    assert_eq!(choices, &cold_resume_choices());
    assert_eq!(default.as_deref(), Some(COLD_SEND));
    assert_eq!(serde_json::to_value(&gate).unwrap(), line);
    assert_eq!(choices.first(), Some(&Choice::new(COLD_SEND, "Send")));
    assert_eq!(choices.last().map(|c| c.id.as_str()), Some(COLD_CANCEL));
    assert!(choices.iter().any(|c| c.id == COLD_COMPACT));
    // a 6.5.0 front end ignores the two fields and shows y/N
    let old: Approve650 = serde_json::from_value(line).unwrap();
    assert_eq!((old.command.as_str(), old.detail.as_str()), ("resume on a cold cache", "182k tokens to re-read uncached"));
    // an ordinary approval offers none, and writes neither field
    let plain: GateRequest = serde_json::from_value(json!({"type": "approve", "command": "c", "detail": "d"})).unwrap();
    let GateRequest::Approve { choices, default, .. } = &plain else { panic!() };
    assert!(choices.is_empty() && default.is_none());
    assert_eq!(serde_json::to_value(&plain).unwrap(), json!({"type": "approve", "command": "c", "detail": "d"}));
}

#[test]
fn the_resume_queue_lists_limited_agents_held_for_a_window_or_for_credit() {
    let mut seen = Vec::new();
    for (n, line) in RESUME_LIMITED.lines().enumerate() {
        let fixture: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("line {}: {e}", n + 1));
        let wire = &fixture["wire"];
        if fixture["dir"] != "down" {
            continue;
        }
        let event: ResumeEvent = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(&serde_json::to_value(&event).unwrap(), wire, "line {}: re-encoded differently", n + 1);
        let ResumeEvent::ResumeQueue { entries, .. } = event else { panic!("line {}", n + 1) };
        assert!(entries.iter().all(|e| e.why == Why::Limited), "line {}", n + 1);
        assert!(entries.iter().all(|e| (e.state == EntryState::Held) == e.reason.is_some()), "line {}", n + 1);
        for e in &entries {
            match e.reason {
                // a window's hold names its reset, a credit hold has none
                Some(HoldReason::Rejected) => assert!(e.resets_at.is_some(), "{}", e.name),
                Some(HoldReason::Credit) => assert_eq!(e.resets_at, None, "{}", e.name),
                _ => assert_eq!(e.resets_at, None, "{}", e.name),
            }
        }
        seen.extend(entries.into_iter().filter_map(|e| e.reason));
        // a 6.5.0 reader keeps the entries and reads what it does not know as `other`
        let old: Queue650 = serde_json::from_value(wire.clone()).unwrap();
        assert!(old.entries.iter().all(|e| e.why == Why650::Other), "line {}", n + 1);
        for e in &old.entries {
            assert!(matches!(e.reason, None | Some(Reason650::Rejected) | Some(Reason650::Other)), "{}", e.name);
        }
        assert!(old.entries.iter().any(|e| e.name == "comms"));
    }
    assert!(seen.contains(&HoldReason::Rejected) && seen.contains(&HoldReason::Credit), "both holds are shown");
    // the entry's account (since v6.22.0): comms has one, opus-helper none, and it is left out when unknown
    let first: Value = serde_json::from_str(RESUME_LIMITED.lines().next().unwrap()).unwrap();
    let ResumeEvent::ResumeQueue { entries, .. } = serde_json::from_value(first["wire"].clone()).unwrap() else { panic!() };
    assert_eq!((entries[0].account.as_deref(), entries[1].account.as_deref()), (Some("anthropic2"), None));
    assert_eq!(serde_json::to_value(&entries[1]).unwrap().get("account"), None);
    let credit = RESUME_LIMITED.lines().next().unwrap();
    let old: Queue650 = serde_json::from_value(serde_json::from_str::<Value>(credit).unwrap()["wire"].clone()).unwrap();
    assert_eq!(old.entries[1].reason, Some(Reason650::Other), "an older reader reads credit as other");
    assert_eq!(old.entries[0].reason, Some(Reason650::Rejected));
    // the older types keep their names
    assert_eq!(serde_json::to_value([Why::Limited, Why::MidTurn]).unwrap(), json!(["limited", "mid-turn"]));
    assert_eq!(serde_json::to_value(HoldReason::Credit).unwrap(), json!("credit"));
    let _ = (Why650::MidTurn, Why650::Standing, Reason650::Ask);
}

#[test]
fn the_limit_object_round_trips_with_its_defaults() {
    let limit: Limit = serde_json::from_value(window_limit()).unwrap();
    assert_eq!(serde_json::to_value(&limit).unwrap(), window_limit());
    assert_eq!(serde_json::from_value::<Limit>(json!({})).unwrap().kind, LimitKind::Other);
    let _: (AgentState650, AgentState650, AgentState650, AgentState650) =
        (AgentState650::Working, AgentState650::Idle, AgentState650::Waiting, AgentState650::Paused);
}

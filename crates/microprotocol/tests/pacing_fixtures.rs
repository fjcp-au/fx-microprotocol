//! docs/fixtures/pacing.jsonl: the pacing wire (docs/pacing.md) --- the `pacing` event's
//! state, a client's `pacing-set` (and the forms it refuses), the summary's `held`, and
//! the resume queue's `pace`.
//!
//! Each `wire` decodes into its type and re-encodes to the same object; the
//! older-reader tests read the same lines as a build that predates the pacer.

use microprotocol::agents::SummaryFields;
use microprotocol::pacing::{Change, Held, Length, Pacing, PacingSet, Policy, Reason, Speed};
use microprotocol::resume::{Event as ResumeEvent, Pace};
use microprotocol::ui_events::{Event, Request};
use serde::Deserialize;
use serde_json::Value;

const STREAM: &str = include_str!("../../../docs/fixtures/pacing.jsonl");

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
fn the_state_reads_and_writes_as_the_docs_have_it() {
    let states: Vec<Pacing> = round_trips("state");
    assert_eq!((states[0].policy, states[0].speed, states[0].reason, states[0].slots, states[0].in_use), (Policy::Finish, Speed::OnCourse, Reason::Window, 4, 3));
    assert_eq!(states[0].limiting_window.as_deref(), Some("five_hour"));
    assert_eq!(states[0].windows[1].slots, Some(7));
    // an override wins while it lasts, and says who set it and when it ends
    let over = states[1].r#override.as_ref().unwrap();
    assert_eq!((over.policy, over.until, over.by.as_str()), (Policy::Maximum, 1796083200, "felix"));
    assert_eq!((states[1].effective_policy(), states[1].windows[0].projected_fraction()), (Policy::Maximum, None));
    assert_eq!((states[2].speed, states[2].slots, states[2].reason), (Speed::Stopped, 0, Reason::Reserve));
    assert_eq!((states[3].policy, states[3].speed), (Policy::Economy, Speed::Economy));
    assert_eq!(states[4].reason, Reason::Learning);
    // `off` shows its calculation and holds nothing
    assert!(!states[5].holds() && states[0].holds());
    assert_eq!(states[6].reason, Reason::Api);
    assert!(states[3].windows.is_empty() && states[3].r#override.is_none() && states[3].limiting_window.is_none());
}

#[test]
fn the_entity_fields_read_when_present_and_are_left_out_when_absent() {
    let states: Vec<Pacing> = round_trips("state");
    let full = &states[7];
    assert_eq!((full.max_slots, full.api_slots, full.wanting), (Some(8), Some(3), Some(3)));
    assert_eq!((full.reserve_fraction(), full.credit_per_day_major(), full.spent_today_major()), (Some(0.1), Some(5.0), Some(1.25)));
    assert_eq!((full.windows[0].reason, full.windows[1].reason), (Some(Reason::Window), Some(Reason::Reserve)));
    let credit = &states[8];
    assert_eq!((credit.reason, credit.wanting, credit.windows[0].reason), (Reason::Credit, Some(0), Some(Reason::Credit)));
    assert_eq!((credit.reserve_fraction(), credit.api_slots), (None, None));
    // a state without them leaves them out
    let bare = serde_json::to_value(&states[0]).unwrap();
    for key in ["max_slots", "api_slots", "wanting", "reserve", "credit_per_day", "spent_today"] {
        assert!(bare.get(key).is_none(), "{key}");
    }
    assert!(bare["windows"][0].get("reason").is_none());
    assert_eq!((states[0].max_slots, states[0].wanting, states[0].windows[0].reason), (None, None, None));
}

#[test]
fn a_window_reason_this_build_doesnt_know_reads_as_other() {
    let state: Pacing = serde_json::from_str(r#"{"windows":[{"name":"five_hour","reason":"banana"}]}"#).unwrap();
    assert_eq!(state.windows[0].reason, Some(Reason::Other));
}

#[test]
fn an_older_reader_of_the_pacing_event_ignores_the_entity_fields() {
    // the state as a build before the entity fields has it (6.20.0)
    #[derive(Deserialize)]
    #[allow(dead_code)]
    struct OldTarget {
        name: String,
        slots: Option<u32>,
    }
    #[derive(Deserialize)]
    #[allow(dead_code)]
    struct OldPacing {
        slots: u32,
        in_use: u32,
        reason: Reason,
        #[serde(default)]
        windows: Vec<OldTarget>,
    }
    for l in lines("state") {
        let old: OldPacing = serde_json::from_value(l["wire"].clone()).unwrap_or_else(|e| panic!("{e}: {l}"));
        assert_eq!(u64::from(old.slots), l["wire"]["slots"].as_u64().unwrap());
    }
}

#[test]
fn the_state_travels_as_a_ui_event_and_a_client_sees_it_as_one() {
    for l in lines("state") {
        let mut wire = l["wire"].clone();
        wire["type"] = "pacing".into();
        let event: Event = serde_json::from_value(wire.clone()).unwrap();
        assert!(matches!(&event, Event::Pacing(_)), "{wire}");
        assert_eq!(serde_json::to_value(&event).unwrap(), wire);
    }
}

#[test]
fn a_pacing_set_is_one_of_three_forms() {
    let sets: Vec<PacingSet> = round_trips("set");
    let changes: Vec<Change> = sets.iter().map(|s| s.change).collect();
    assert_eq!(
        changes,
        [
            Change::Policy(Policy::Economy),
            Change::Override { policy: Policy::Maximum, length: Length::Hour1 },
            Change::Override { policy: Policy::Finish, length: Length::Minutes30 },
            Change::Override { policy: Policy::Off, length: Length::UntilReset },
            Change::Back,
        ]
    );
}

#[test]
fn a_pacing_set_that_is_not_one_form_is_refused() {
    let refused = lines("refused-set");
    assert!(!refused.is_empty());
    for l in refused {
        assert!(serde_json::from_value::<PacingSet>(l["wire"].clone()).is_err(), "{l}");
    }
}

#[test]
fn a_pacing_set_from_a_mica_carries_req_and_is_answered_by_the_harness() {
    let line = r#"{"type":"pacing-set","req":"p2","override":"maximum","for":"1h"}"#;
    let event: Event = serde_json::from_str(line).unwrap();
    assert_eq!(event, Event::PacingSet { req: "p2".into(), change: Change::Override { policy: Policy::Maximum, length: Length::Hour1 } });
    assert_eq!(serde_json::to_string(&event).unwrap(), line);
    // a MICA's set that is wrong still yields its `req`, so the harness can answer it
    for (line, why) in [
        (r#"{"type":"pacing-set","req":"p3","policy":"finish","back":true}"#, "exactly one"),
        (r#"{"type":"pacing-set","req":"p3"}"#, "exactly one"),
        (r#"{"type":"pacing-set","req":"p3","policy":"turbo"}"#, "policy"),
        (r#"{"type":"pacing-set","req":"p3","override":"turbo","for":"1h"}"#, "policy"),
        (r#"{"type":"pacing-set","req":"p3","override":"maximum","for":"2h"}"#, "length"),
    ] {
        match serde_json::from_str::<Event>(line).unwrap_or_else(|e| panic!("{e}: {line}")) {
            Event::PacingSet { req, change } => {
                assert_eq!(req, "p3", "{line}");
                assert!(change.check().unwrap_err().contains(why), "{line}");
            }
            other => panic!("{other:?}"),
        }
    }
    let answer: Request = serde_json::from_str(r#"{"type":"pacing-answer","req":"p2","ok":false,"detail":"the agent is away"}"#).unwrap();
    assert_eq!(answer, Request::PacingAnswer { req: "p2".into(), ok: false, detail: "the agent is away".into() });
    let yes: Request = serde_json::from_str(r#"{"type":"pacing-answer","req":"p1","ok":true}"#).unwrap();
    assert_eq!(serde_json::to_string(&yes).unwrap(), r#"{"type":"pacing-answer","req":"p1","ok":true}"#);
    assert_eq!(microprotocol::ui_events::HARNESS_FEATURE_PACING, "pacing");
}

#[test]
fn a_held_agent_is_idle_with_held_pace_and_one_not_held_leaves_the_field_out() {
    let summaries: Vec<SummaryFields> = round_trips("summary");
    assert_eq!(summaries[0].held, Some(Held::Pace));
    assert_eq!(summaries[1].held, None);
    // a reason this build doesn't know reads as other, never an error
    let newer: SummaryFields = serde_json::from_str(r#"{"held":"moon"}"#).unwrap();
    assert_eq!(newer.held, Some(Held::Other));
}

#[test]
fn the_resume_queue_notes_the_pacers_slots() {
    let queues: Vec<ResumeEvent> = round_trips("queue");
    let paces: Vec<Option<Pace>> = queues.iter().map(|q| if let ResumeEvent::ResumeQueue { pace, .. } = q { *pace } else { panic!() }).collect();
    assert_eq!(paces, [Some(Pace::Single), Some(Pace::Paced)]);
}

#[test]
fn a_build_before_the_pacer_reads_what_it_has_and_skips_the_rest() {
    // the summary as an older reader has it: no `held`, and a field it doesn't know is ignored
    #[derive(Debug, Deserialize)]
    struct OldSummary {
        #[serde(default)]
        starter: Option<String>,
    }
    for l in lines("summary") {
        let old: OldSummary = serde_json::from_value(l["wire"].clone()).unwrap();
        assert!(old.starter.is_some());
    }
    // the queue's `paced` as an older reader has the pace: the note it doesn't know, never a failure
    #[derive(Debug, Deserialize, PartialEq)]
    #[serde(rename_all = "kebab-case")]
    enum OldPace {
        Single,
        #[serde(other)]
        Other,
    }
    #[derive(Debug, Deserialize)]
    struct OldQueue {
        pace: OldPace,
    }
    let old: Vec<OldPace> = lines("queue").iter().map(|l| serde_json::from_value::<OldQueue>(l["wire"].clone()).unwrap().pace).collect();
    assert_eq!(old, [OldPace::Single, OldPace::Other]);
    // the events, to a core or a harness that predates them, are `unknown`: skipped
    let event: Event = serde_json::from_str(r#"{"type":"pacing-gauge"}"#).unwrap();
    assert_eq!(event, Event::Unknown);
}

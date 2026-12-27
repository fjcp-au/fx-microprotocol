//! docs/fixtures/resume-session.jsonl round-trips through the serde types: the
//! fixture a front end's decoder tests read can never drift from the wire
//! (docs/resume-queue.md).

use microprotocol::resume::{EntryState, Event, Go, Input, Pace, QueueState, RememberedAgent, Skip, KIND, LOCATION};
use serde_json::Value;

const STREAM: &str = include_str!("../../../docs/fixtures/resume-session.jsonl");

#[test]
fn the_stream_round_trips() {
    let (mut refused, mut snapshots, mut inputs, mut saw_single, mut last_was_empty) = (0, 0, Vec::new(), false, false);
    for (n, line) in STREAM.lines().enumerate() {
        let fixture: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("line {}: {e}", n + 1));
        let wire = &fixture["wire"];
        match fixture["dir"].as_str().unwrap() {
            "down" => {
                let event: Event = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("line {}: {e}", n + 1));
                assert_eq!(&serde_json::to_value(&event).unwrap(), wire, "line {}: re-encoded differently", n + 1);
                let Event::ResumeQueue { state, reason, resets_at, pace, entries, .. } = &event else { panic!("line {}: decoded as Unknown", n + 1) };
                snapshots += 1;
                saw_single |= *pace == Some(Pace::Single);
                // a hold names its reason, a rejected hold its reset; an entry's reason goes with `held`, its detail with `failed`
                assert_eq!(*state == QueueState::Held, reason.is_some(), "line {}", n + 1);
                assert!(resets_at.is_none() || reason.is_some(), "line {}", n + 1);
                assert!(entries.iter().all(|e| (e.state == EntryState::Held) == e.reason.is_some()), "line {}", n + 1);
                assert!(entries.iter().all(|e| (e.state == EntryState::Failed) == e.detail.is_some()), "line {}", n + 1);
                last_was_empty = entries.is_empty();
            }
            // a frame the harness refuses: it must not decode, and the queue is not changed by it
            "up" if fixture["refused"] == true => {
                assert!(serde_json::from_value::<Input>(wire.clone()).is_err(), "line {}: a refused frame decoded", n + 1);
                refused += 1;
            }
            "up" => {
                let input: Input = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("line {}: {e}", n + 1));
                assert_eq!(&serde_json::to_value(&input).unwrap(), wire, "line {}: re-encoded differently", n + 1);
                inputs.push(input);
            }
            dir => panic!("line {}: dir is down or up: {dir}", n + 1),
        }
    }
    assert!(snapshots >= 5, "an empty queue, a queue, and the answers");
    assert!(inputs.contains(&Input::Pause) && inputs.contains(&Input::Go(Go::Queue)));
    assert!(inputs.iter().any(|i| matches!(i, Input::Go(Go::One(_)))), "a go naming one conversation");
    assert!(inputs.iter().any(|i| matches!(i, Input::Skip(Skip::One(_)))));
    assert!(inputs.contains(&Input::Skip(Skip::All)));
    assert!(inputs.contains(&Input::Go(Go::All)), "a go for every held entry");
    assert_eq!(refused, 1, "a go naming a conversation and all");
    assert!(STREAM.contains(r#""reason":"cap""#) && STREAM.contains(r#""reason":"rejected""#));
    assert!(saw_single, "a snapshot at single file");
    assert!(last_was_empty, "the queue ends with the empty snapshot, which drops the strip");
    assert_eq!(serde_json::from_str::<Value>(STREAM.lines().next().unwrap()).unwrap()["wire"]["entries"], serde_json::json!([]));
}

const REMEMBERED: &str = include_str!("../../../docs/fixtures/resume-remembered.jsonl");

#[test]
fn the_remembered_agents_keep_their_provider_and_leave_out_what_is_absent() {
    let mut seen = Vec::new();
    for (n, line) in REMEMBERED.lines().enumerate() {
        let fixture: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("line {}: {e}", n + 1));
        let agent: RememberedAgent = serde_json::from_value(fixture["entry"].clone()).unwrap_or_else(|e| panic!("line {}: {e}", n + 1));
        assert_eq!(serde_json::to_value(&agent).unwrap(), fixture["entry"], "line {}: re-encoded differently", n + 1);
        seen.push((agent.provider, agent.usage_limits));
    }
    assert_eq!(
        seen,
        [(Some("claude-code/opus".to_string()), Some(true)), (Some("fireworks/kimi".to_string()), Some(false)), (None, None)]
    );
}

#[test]
fn the_kind_and_the_start_it_takes() {
    assert_eq!(KIND, "resume");
    assert_eq!(LOCATION, ".");
    // the start carries no payload: nothing of the session's own travels in it
    let start = serde_json::json!({"type": "start", "kind": KIND, "location": LOCATION});
    assert!(start.get("payload").is_none());
}

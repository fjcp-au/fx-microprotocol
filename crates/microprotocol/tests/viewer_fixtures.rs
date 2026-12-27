//! docs/fixtures/viewer.jsonl round-trips through the serde types: every
//! line decodes, re-encodes to the same object, and the stream holds every
//! viewer frame and state --- the fixture a front end's decoder tests read
//! can never drift from the wire (docs/viewer-protocol.md).

use std::collections::{BTreeMap, BTreeSet};

use microprotocol::viewer::{chunk_count, Event, Input, Start, State, INPUT_TYPES};
use serde_json::Value;

const STREAM: &str = include_str!("../../../docs/fixtures/viewer.jsonl");

/// the wire name of each frame (exhaustive: a new variant fails to compile
/// here until it is named --- then the fixture must show it too)
fn event_type(event: &Event) -> &'static str {
    match event {
        Event::State { .. } => "viewer-state",
        Event::Content { .. } => "viewer-content",
        Event::Resource { .. } => "viewer-resource",
        Event::ResourceFailed { .. } => "viewer-resource-failed",
        Event::Link { .. } => "viewer-link",
        Event::Unknown => panic!("a fixture decoded as Unknown"),
    }
}

fn input_type(input: &Input) -> &'static str {
    match input {
        Input::ResourceRequest { .. } => "viewer-resource-request",
        Input::LinkRequest { .. } => "viewer-link-request",
        Input::Refresh { .. } => "viewer-refresh",
    }
}

fn state_name(state: State) -> &'static str {
    match state {
        State::Ok => "ok",
        State::Missing => "missing",
        State::Refused => "refused",
        State::TooLarge => "too-large",
        State::Error => "error",
    }
}

#[test]
fn the_viewer_stream_round_trips_and_is_complete() {
    let (mut seen, mut states) = (BTreeSet::new(), BTreeSet::new());
    let mut up_seen = BTreeSet::new();
    // each open resource request's tag, by id; each resource's next chunk
    let (mut asked, mut next_chunk) = (BTreeMap::new(), BTreeMap::new());
    // each open link request's tag and target, by id
    let mut link_asked: BTreeMap<String, (String, String)> = BTreeMap::new();
    let (mut last_seq, mut shown) = (0, false);
    for (n, line) in STREAM.lines().enumerate() {
        let fixture: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("line {}: {e}", n + 1));
        let wire = &fixture["wire"];
        match fixture["dir"].as_str().unwrap() {
            "down" => {
                let event: Event = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("line {}: {e}", n + 1));
                assert_eq!(&serde_json::to_value(&event).unwrap(), wire, "line {}: re-encoded differently", n + 1);
                assert_eq!(event_type(&event), wire["type"], "line {}", n + 1);
                seen.insert(event_type(&event));
                match event {
                    Event::State { state, detail, .. } => {
                        states.insert(state_name(state));
                        assert_eq!(state == State::Ok, detail.is_empty(), "line {}: a detail says why not", n + 1);
                        shown = state == State::Ok;
                    }
                    Event::Content { seq, size, chunk, chunks, tag, .. } => {
                        assert!(shown, "line {}: content only while the state is ok", n + 1);
                        assert_eq!(chunks, chunk_count(size), "line {}", n + 1);
                        assert!(chunk < chunks, "line {}", n + 1);
                        // a change is the next seq; a refresh's answer repeats the current one
                        assert!(seq == last_seq + 1 || (seq == last_seq && !tag.is_empty()), "line {}: seq {seq}", n + 1);
                        last_seq = seq;
                    }
                    Event::Resource { id, chunk, chunks, tag, .. } => {
                        assert_eq!(asked.get(&id), Some(&tag), "line {}: answers a request, with its tag", n + 1);
                        let next = next_chunk.entry(id.clone()).or_insert(0);
                        assert_eq!(chunk, *next, "line {}: chunks in order", n + 1);
                        *next += 1;
                        if *next == chunks {
                            asked.remove(&id);
                        }
                    }
                    Event::ResourceFailed { id, reason, tag, .. } => {
                        assert_eq!(asked.remove(&id), Some(tag), "line {}: answers a request, with its tag", n + 1);
                        assert_ne!(reason, State::Ok, "line {}", n + 1);
                    }
                    Event::Link { id, target, path, matches, tag } => {
                        assert_eq!(link_asked.remove(&id), Some((tag, target)), "line {}: answers a request, with its tag and target", n + 1);
                        assert!(path.is_empty() || matches.is_empty(), "line {}: one match or several, never both", n + 1);
                        assert!(matches.len() != 1, "line {}: one match is a path", n + 1);
                        assert!(matches.windows(2).all(|w| w[0] < w[1]), "line {}: matches sorted", n + 1);
                    }
                    Event::Unknown => unreachable!(),
                }
            }
            "up" => {
                let input: Input = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("line {}: {e}", n + 1));
                assert_eq!(&serde_json::to_value(&input).unwrap(), wire, "line {}: re-encoded differently", n + 1);
                assert_eq!(input_type(&input), wire["type"], "line {}", n + 1);
                seen.insert(input_type(&input));
                up_seen.insert(input_type(&input));
                match input {
                    Input::ResourceRequest { id, tag, .. } => {
                        assert!(asked.insert(id, tag).is_none(), "line {}: an id is asked once", n + 1);
                    }
                    Input::LinkRequest { id, target, tag } => {
                        assert!(link_asked.insert(id, (tag, target)).is_none(), "line {}: an id is asked once", n + 1);
                    }
                    Input::Refresh { .. } => {}
                }
            }
            dir => panic!("line {}: dir is down or up: {dir}", n + 1),
        }
    }
    assert!(asked.is_empty(), "every request is answered: {asked:?}");
    assert!(link_asked.is_empty(), "every link request is answered: {link_asked:?}");
    let all = [
        "viewer-state",
        "viewer-content",
        "viewer-resource",
        "viewer-resource-failed",
        "viewer-resource-request",
        "viewer-link",
        "viewer-link-request",
        "viewer-refresh",
    ];
    assert_eq!(seen, BTreeSet::from(all), "every frame, once at least");
    assert_eq!(up_seen, BTreeSet::from(INPUT_TYPES), "INPUT_TYPES names every frame up");
    assert_eq!(states, BTreeSet::from(["ok", "missing", "refused", "too-large", "error"]), "every state, once at least");
}

#[test]
fn the_start_payload_is_the_path_alone() {
    let start: Start = serde_json::from_str(r#"{"path":"docs/images/concepts.svg"}"#).unwrap();
    assert_eq!(start, Start { path: "docs/images/concepts.svg".into() });
    assert_eq!(serde_json::to_string(&start).unwrap(), r#"{"path":"docs/images/concepts.svg"}"#);
    assert!(serde_json::from_str::<Start>("{}").is_err());
}

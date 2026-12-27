//! The browse frames (docs/browse.md): the fixture reads as the types say, and
//! a request or answer may lack every field that is not essential, so a newer
//! sender's additions and an older one's omissions both decode (the wire
//! policy, docs/wire-policy.md).

use std::collections::BTreeSet;

use microprotocol::browse::{ConversationHistory, ListDir, Reply};
use serde_json::Value;

const FIXTURE: &str = include_str!("../../../docs/fixtures/browse.jsonl");

/// the fields a decoder requires, by frame: a new one here is a wire break
const REQUIRED_FIELDS: &[(&str, &str)] = &[
    ("browse-refused", "message"),
    ("browse-refused", "reason"),
    ("conversation-history", "conversation"),
    ("dir-listing", "entries"),
    ("dir-listing", "microspace"),
    ("dir-listing", "path"),
    ("history-page", "conversation"),
    ("history-page", "entries"),
    ("list-dir", "microspace"),
];

fn decode(kind: &str, frame: Value) -> Result<Value, serde_json::Error> {
    match kind {
        "list-dir" => serde_json::from_value::<ListDir>(frame).map(|f| serde_json::to_value(f).unwrap()),
        "conversation-history" => serde_json::from_value::<ConversationHistory>(frame).map(|f| serde_json::to_value(f).unwrap()),
        _ => serde_json::from_value::<Reply>(frame).map(|f| serde_json::to_value(f).unwrap()),
    }
}

#[test]
fn the_fixture_frames_read() {
    let mut seen = BTreeSet::new();
    for line in FIXTURE.lines().filter(|l| !l.trim().is_empty()) {
        let v: Value = serde_json::from_str(line).unwrap();
        let kind = v["type"].as_str().unwrap().to_string();
        let back = decode(&kind, v.clone()).unwrap_or_else(|e| panic!("{e}: {line}"));
        // `req` is the harness's envelope, not the types'
        let mut expected = v;
        expected.as_object_mut().unwrap().remove("req");
        assert_eq!(back, expected, "{line}");
        seen.insert(kind);
    }
    for kind in ["list-dir", "dir-listing", "conversation-history", "history-page", "browse-refused"] {
        assert!(seen.contains(kind), "{kind} missing from the fixture");
    }
}

#[test]
fn only_the_listed_fields_are_required_on_decode() {
    let mut required = BTreeSet::new();
    for line in FIXTURE.lines().filter(|l| !l.trim().is_empty()) {
        let v: Value = serde_json::from_str(line).unwrap();
        let kind = v["type"].as_str().unwrap().to_string();
        for key in v.as_object().unwrap().keys().filter(|k| *k != "type" && *k != "req") {
            let mut cut = v.clone();
            cut.as_object_mut().unwrap().remove(key);
            if decode(&kind, cut).is_err() {
                required.insert((kind.clone(), key.clone()));
            }
        }
    }
    let listed: BTreeSet<(String, String)> = REQUIRED_FIELDS.iter().map(|(t, f)| (t.to_string(), f.to_string())).collect();
    assert_eq!(required, listed);
}

#[test]
fn an_older_sender_sends_no_heads_and_a_newer_one_may_add_them() {
    // a request from before `heads`, and an answer with no `head`
    assert!(serde_json::from_str::<ListDir>(r#"{"type":"list-dir","microspace":"."}"#).is_ok());
    let old = r#"{"type":"dir-listing","microspace":".","path":".","entries":[{"name":"a.md","kind":"file","size":3,"modified":""}]}"#;
    assert!(serde_json::from_str::<Reply>(old).is_ok());
    // an unknown field beside `head` is skipped
    let newer = r##"{"type":"dir-listing","microspace":".","path":".","entries":[{"name":"a.md","kind":"file","head":"# A","tags":[]}]}"##;
    assert!(serde_json::from_str::<Reply>(newer).is_ok());
}

#[test]
fn a_listing_entry_may_lack_its_size_and_time() {
    let line = r#"{"type":"dir-listing","microspace":".","path":".","entries":[{"name":"a","kind":"file"}]}"#;
    assert!(serde_json::from_str::<Reply>(line).is_ok());
}

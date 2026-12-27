//! the conversation-record fixtures in docs/fixtures/ hold against the code:
//! both segments load, the short one's context follows the context rule, its
//! compaction copies are the after-compaction segment's copies, and the
//! replay of that segment is the history the replay streams show.

use std::fs;
use std::path::{Path, PathBuf};

use microprotocol::context::{build, compaction_text, kept_copies, shell_text};
use microprotocol::entry::Entry;
use microprotocol::replay::{more, replay, DEFAULT_ENTRIES, DEFAULT_FIELD_BYTES};
use microprotocol::segment::{self, Segment};
use serde_json::{json, Value};

const SHORT: &str = include_str!("../../../docs/fixtures/segment-short.jsonl");
const AFTER: &str = include_str!("../../../docs/fixtures/segment-after-compaction.jsonl");
const STREAM: &str = include_str!("../../../docs/fixtures/replay-stream.jsonl");
const STREAM_CAPPED: &str = include_str!("../../../docs/fixtures/replay-stream-capped.jsonl");
const REQUESTS: &str = include_str!("../../../docs/fixtures/requests.jsonl");

/// a conversation directory holding one segment with the fixture's text
fn conversation(test: &str, name: &str, text: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("conversation_record").join(test);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(segment::segments_dir(&dir)).unwrap();
    fs::write(segment::segments_dir(&dir).join(name), text).unwrap();
    dir
}

fn load(test: &str, name: &str, text: &str) -> Segment {
    let segment = segment::load(&conversation(test, name, text)).unwrap();
    assert!(segment.torn.is_none(), "{name} has a torn last line");
    segment
}

fn short(test: &str) -> Segment {
    load(&format!("{test}-short"), "2026-10-30T041200Z.jsonl", SHORT)
}

fn after(test: &str) -> Segment {
    load(&format!("{test}-after"), "2026-10-30T063015Z.jsonl", AFTER)
}

/// the stream's first replay: its `history` entries and its `history-done` count
fn history(stream: &str) -> (Vec<Value>, u64) {
    brackets(stream).remove(0).1
}

/// each replay of the stream: its `history-begin` reason, then its
/// `history` entries and its `history-done` count
fn brackets(stream: &str) -> Vec<(String, (Vec<Value>, u64))> {
    let wires: Vec<Value> = stream.lines().map(|l| serde_json::from_str::<Value>(l).unwrap()["wire"].clone()).collect();
    let mut found = Vec::new();
    let mut open: Option<(String, Vec<Value>)> = None;
    for wire in wires {
        match wire["type"].as_str().unwrap_or("") {
            "history-begin" => open = Some((wire["reason"].as_str().unwrap().into(), Vec::new())),
            "history" => open.as_mut().unwrap().1.push(wire["entry"].clone()),
            "history-done" => {
                let (reason, entries) = open.take().unwrap();
                found.push((reason, (entries, wire["omitted"].as_u64().unwrap())));
            }
            _ => {}
        }
    }
    found
}

fn values(entries: &[Entry]) -> Vec<Value> {
    entries.iter().map(|e| Value::Object(e.0.clone())).collect()
}

#[test]
fn both_segments_load() {
    let short = short("load");
    assert_eq!(short.entries.len(), 19);
    assert_eq!(short.header.previous, None);
    let after = after("load");
    assert_eq!(after.entries.len(), 19);
    assert_eq!(after.header.previous.as_deref(), Some("2026-10-30T041200Z.jsonl"));
    for segment in [&short, &after] {
        let seqs: Vec<u64> = segment.entries.iter().map(|e| e.seq().unwrap()).collect();
        assert_eq!(seqs, (1..=19).collect::<Vec<_>>());
    }
}

#[test]
fn the_short_segment_context_follows_the_rule() {
    let context = build(&short("context").entries);
    let sources: Vec<Vec<u64>> = vec![vec![2], vec![3, 4], vec![5], vec![6], vec![10], vec![11], vec![12], vec![14], vec![15, 16], vec![18], vec![19]];
    assert_eq!(context.sources, sources);
    let roles: Vec<&str> = context.messages.iter().map(|m| m["role"].as_str().unwrap()).collect();
    assert_eq!(roles, ["user", "assistant", "tool", "assistant", "user", "assistant", "user", "user", "assistant", "tool", "assistant"]);

    let call = &context.messages[1];
    assert_eq!(call["tool_calls"][0]["id"], "toolu_01A");
    assert_eq!(call["tool_calls"][0]["function"]["arguments"], r#"{"command":"grep -rln proxy crates/*/tests"}"#);
    assert!(call["anthropic_content"].is_array(), "native's keys are merged in");
    assert_eq!(context.messages[2]["tool_call_id"], "toolu_01A");
    assert_eq!(context.messages[6]["content"], shell_text("git log --oneline -1", "4f2a9c1 proxy: retry once on a reset\n", 0, usize::MAX));
}

#[test]
fn the_compaction_copies_are_the_next_segments_copies() {
    let copies: Vec<Entry> = kept_copies(&short("copies").entries, 4).iter().zip(2..).map(|(e, seq)| e.with_seq(seq)).collect();
    assert_eq!(values(&copies), values(&after("copies").entries[1..7]));
}

#[test]
fn the_after_compaction_context_opens_with_the_summary() {
    let after = after("summary");
    let context = build(&after.entries);
    assert_eq!(context.messages[0], json!({"role": "user", "content": compaction_text(after.entries[0].str_field("summary"))}));
    assert_eq!(context.sources[0], vec![1]);
    assert_eq!(context.sources[1], vec![2]);
}

#[test]
fn the_replay_is_the_streams_history() {
    let after = after("replay");
    let (sent, omitted) = replay(&after.entries, DEFAULT_ENTRIES, DEFAULT_FIELD_BYTES);
    assert_eq!((values(&sent), omitted as u64), history(STREAM));
}

#[test]
fn the_capped_replay_is_the_capped_streams_history() {
    let after = after("capped");
    let (sent, omitted) = replay(&after.entries, 4, DEFAULT_FIELD_BYTES);
    assert_eq!((values(&sent), omitted as u64), history(STREAM_CAPPED));
}

#[test]
fn the_requested_replays_are_the_request_streams_history() {
    // the session the stream shows replays 4 entries, as the capped stream's
    let after = after("requests");
    let replays = brackets(REQUESTS);
    let reasons: Vec<&str> = replays.iter().map(|(r, _)| r.as_str()).collect();
    assert_eq!(reasons, ["more", "request"]);
    let (sent, omitted) = more(&after.entries, 15, 4, 4, DEFAULT_FIELD_BYTES);
    assert_eq!((values(&sent), omitted as u64), replays[0].1);
    let (sent, omitted) = replay(&after.entries, 4, DEFAULT_FIELD_BYTES);
    assert_eq!((values(&sent), omitted as u64), replays[1].1);
}

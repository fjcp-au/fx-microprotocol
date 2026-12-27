//! docs/fixtures/starts-with.jsonl: what an agent that isn't running will
//! start with (docs/starts-with.md) --- the `StartsWith` type, and the file
//! session summary's top-level `starts_with` and `starred` while the agent is
//! asleep.
//!
//! Each `starts-with` wire round-trips; each `summary` wire is a whole summary
//! object, from which `AsleepFields` reads its two keys and ignores the rest
//! (and a reader that predates them reads the same lines unchanged).

use microprotocol::agents::StartsWith;
use microprotocol::file_session::AsleepFields;
use serde::Deserialize;
use serde_json::Value;

const STREAM: &str = include_str!("../../../docs/fixtures/starts-with.jsonl");

fn lines(link: &str) -> Vec<Value> {
    let all: Vec<Value> = STREAM.lines().map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}"))).collect();
    all.into_iter().filter(|l| l["link"] == link).collect()
}

/// what a build before these fields reads of a summary
#[derive(Debug, Deserialize)]
struct OlderSummary {
    conversation: Option<String>,
    agent: Option<String>,
}

#[test]
fn starts_with_round_trips_and_leaves_out_what_it_lacks() {
    let found = lines("starts-with");
    assert_eq!(found.len(), 2);
    for l in &found {
        let value: StartsWith = serde_json::from_value(l["wire"].clone()).unwrap();
        assert_eq!(serde_json::to_value(&value).unwrap(), l["wire"], "re-encoded differently: {l}");
    }
    let bare: StartsWith = serde_json::from_value(found[1]["wire"].clone()).unwrap();
    assert_eq!((bare.tier, bare.account), (None, None));
}

#[test]
fn an_asleep_summary_carries_starts_with_and_starred_at_the_top_level() {
    let summaries = lines("summary");
    let fields: Vec<AsleepFields> = summaries.iter().map(|l| serde_json::from_value(l["wire"].clone()).unwrap()).collect();
    // with a conversation
    assert_eq!(fields[0].starts_with.as_ref().map(|s| (s.provider.as_str(), s.tier.as_deref())), Some(("claude-code", Some("large"))));
    assert!(fields[0].starred);
    // none yet: the defaults, never starred
    assert_eq!(fields[1].starts_with.as_ref().and_then(|s| s.account.as_deref()), Some("work"));
    assert!(!fields[1].starred);
    // unreadable, an orphan, or awake: neither
    assert_eq!(fields[2], AsleepFields::default());
    assert_eq!(fields[3], AsleepFields::default());
    // what the fields write back is the two keys, and starred only when true
    assert_eq!(serde_json::to_value(&fields[0]).unwrap(), serde_json::json!({"starts_with": summaries[0]["wire"]["starts_with"], "starred": true}));
    assert_eq!(serde_json::to_string(&fields[2]).unwrap(), "{}");
}

#[test]
fn an_older_reader_reads_the_same_summaries() {
    for l in lines("summary") {
        let older: OlderSummary = serde_json::from_value(l["wire"].clone()).unwrap();
        assert!(older.agent.is_some(), "{l}");
        assert_eq!(older.conversation.is_some(), l["wire"].get("conversation").is_some());
    }
}

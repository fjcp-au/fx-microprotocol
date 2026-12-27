//! The session log's events, through the layer: `event: <kind> <fields>` lines in `current.log`.

use microprotocol_log::{subscriber, Level, Options, CURRENT};
use microprotocol_util::sessionlog;
use serde_json::json;
use std::fs;

fn run(options: Options, f: impl FnOnce()) -> Vec<String> {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("logs");
    tracing::subscriber::with_default(subscriber(&dir, options), f);
    fs::read_to_string(dir.join(CURRENT)).unwrap_or_default().lines().map(String::from).collect()
}

/// the part after the time
fn after_time(line: &str) -> &str {
    line.split_once(' ').unwrap().1
}

#[test]
fn an_event_is_a_debug_line_with_its_kind_and_compact_fields() {
    let got = run(Options::new(Level::Debug).agent("arch/comms"), || {
        assert!(sessionlog::log("tool-call", json!({"tool": "read-file", "id": "t17", "bytes": 212})));
    });
    let pid = std::process::id();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(after_time(&got[0]), format!(r#"debug pid {pid} agent arch/comms sessionlog: event: tool-call {{"tool":"read-file","id":"t17","bytes":212}}"#));
}

#[test]
fn a_debug_event_is_dropped_at_the_default_level_and_says_so() {
    let got = run(Options::new(Level::Info), || {
        assert!(!sessionlog::log("delta", json!({"n": 1})));
    });
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn a_request_below_the_level_is_dropped_before_any_work() {
    let got = run(Options::new(Level::Info), || {
        assert!(!sessionlog::log_request(&serde_json::json!({"model": "m", "messages": []})));
    });
    assert!(got.is_empty(), "{got:?}");
}

#[test]
#[allow(deprecated)]
fn the_old_header_is_kept_unchanged() {
    assert_eq!(sessionlog::HEADER, "---\nformat: mica-session-log\nversion: 1\n");
}

#[test]
fn log_at_sets_the_level() {
    let got = run(Options::new(Level::Info), || {
        sessionlog::log_at(sessionlog::Level::Info, "core", json!({}));
        sessionlog::log_at(sessionlog::Level::Warning, "limit-again", json!({"n": 2}));
        sessionlog::log_at(sessionlog::Level::Error, "api-error", json!({"code": 500}));
        sessionlog::log_at(sessionlog::Level::Debug, "quiet", json!({}));
    });
    let levels: Vec<&str> = got.iter().map(|l| after_time(l).split(' ').next().unwrap()).collect();
    assert_eq!(levels, ["info", "warning", "error"], "{got:?}");
}

#[test]
fn a_request_is_one_line_with_no_contents_and_no_place() {
    let place = "[place: time zone Australia/Perth; from the iPhone at 22:41+08:00]";
    let body = json!({"model": "m-1", "system": "sys", "tools": [], "messages": [{"role": "user", "content": place}]});
    let got = run(Options::new(Level::Debug), || {
        assert!(sessionlog::log_request(&body));
    });
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains(r#"event: request {"model":"m-1","messages":1,"bytes":"#), "{}", got[0]);
    assert!(!got[0].contains("Perth") && !got[0].contains("place"), "{}", got[0]);
}

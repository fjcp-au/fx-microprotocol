//! The session log's pure parts: the line's fields, the request summary, the hash.
//! The lines themselves, through a log layer, are tested in `microprotocol-log`'s `tests/sessionlog.rs`.

use serde_json::json;

use super::*;

#[test]
fn fields_are_compact_json_on_one_line() {
    assert_eq!(compact(json!({"tool": "read-file", "bytes": 212})), r#"{"tool":"read-file","bytes":212}"#);
    assert_eq!(compact(json!({"text": "a\nb"})), r#"{"text":"a\nb"}"#);
    assert_eq!(compact(Value::Null), "{}");
    assert_eq!(compact(json!([1, 2])), r#"{"value":[1,2]}"#);
}

#[test]
fn a_hash_is_the_first_twelve_hex_digits_of_a_sha_256() {
    // sha-256 of "abc" is ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
    assert_eq!(short_hash("abc"), "ba7816bf8f01");
    assert_eq!(short_hash("abc").len(), HASH_DIGITS);
}

#[test]
fn a_request_summary_has_sizes_and_hashes_and_no_contents() {
    let place = "[place: time zone Australia/Perth; from the iPhone at 22:41+08:00]";
    let body = json!({
        "model": "m-1",
        "system": "be brief",
        "tools": [{"name": "a"}],
        "messages": [{"role": "user", "content": place}, {"role": "assistant", "content": "ok"}],
    });
    let summary = request_summary(&body);
    assert_eq!(summary["model"], "m-1");
    assert_eq!(summary["messages"], 2);
    assert_eq!(summary["bytes"], body.to_string().len());
    assert_eq!(summary["system"], short_hash("\"be brief\""));
    assert_eq!(summary["tools"], short_hash(&dumps_sorted(&body["tools"])));
    let text = summary.to_string();
    assert!(!text.contains("place") && !text.contains("be brief") && !text.contains("ok"), "{text}");
}

#[test]
fn a_request_summary_leaves_out_what_the_body_lacks() {
    let summary = request_summary(&json!({"messages": []}));
    assert_eq!(summary, json!({"messages": 0, "bytes": 15}));
    assert_eq!(request_summary(&json!("not a body"))["messages"], 0);
}

#[test]
fn a_changed_system_prompt_changes_its_hash_and_a_resent_one_does_not() {
    let a = request_summary(&json!({"system": "one"}));
    let b = request_summary(&json!({"system": "two"}));
    assert_ne!(a["system"], b["system"]);
    assert_eq!(a["system"], request_summary(&json!({"system": "one", "messages": [1]}))["system"]);
}

#[test]
fn a_chat_completions_request_hashes_its_leading_system_messages() {
    let body = |sys: &str| {
        json!({"messages": [
            {"role": "system", "content": sys},
            {"role": "developer", "content": "dev"},
            {"role": "user", "content": "hi"},
        ]})
    };
    let a = request_summary(&body("one"));
    assert_eq!(a["system"].as_str().map(str::len), Some(HASH_DIGITS));
    assert_eq!(a["system"], request_summary(&body("one"))["system"]);
    assert_ne!(a["system"], request_summary(&body("two"))["system"]);
}

#[test]
fn a_chat_completions_request_without_a_system_message_has_no_system_hash() {
    let summary = request_summary(&json!({"messages": [{"role": "user", "content": "hi"}]}));
    assert!(summary.get("system").is_none());
}

#[test]
fn a_system_message_after_a_user_message_is_not_the_prompt() {
    let body = json!({"messages": [{"role": "user", "content": "hi"}, {"role": "system", "content": "x"}]});
    assert!(request_summary(&body).get("system").is_none());
}

#[test]
fn a_top_level_system_wins_over_system_messages() {
    let with = request_summary(&json!({"system": "s", "messages": [{"role": "system", "content": "x"}]}));
    assert_eq!(with["system"], request_summary(&json!({"system": "s"}))["system"]);
}

#[test]
#[allow(deprecated)]
fn the_old_file_calls_still_answer_and_write_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.yaml");
    set_log_file(Some(path.clone()));
    assert_eq!(session_log_file(), path);
    log("anything", json!({"a": 1}));
    assert!(!path.exists());
    std::fs::write(&path, "not a session log").unwrap();
    assert!(check_log(&path).is_empty());
    set_log_file(None);
    assert_eq!(session_log_file(), crate::state_dir().join("session-log.yaml"));
}

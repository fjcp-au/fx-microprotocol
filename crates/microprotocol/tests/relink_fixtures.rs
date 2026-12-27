//! docs/fixtures/file-session-relink.jsonl: a `relink` of a folder
//! conversation, its reply, and the refusals (docs/file-sessions.md).
//!
//! The up lines are `Relink`s and re-encode to the same object; a refusal is
//! a `RelinkRefused` whose `reason` re-encodes to the same code; the
//! `relinked` reply, which this crate has no type for, is checked as an
//! object. The `meta` lines are a folder conversation's `meta.json` before
//! and after, read with `About::of_meta`.

use microprotocol::file_session::{About, FileId, Relink, RelinkReason, RelinkRefused};
use serde_json::Value;

const STREAM: &str = include_str!("../../../docs/fixtures/file-session-relink.jsonl");

fn lines() -> Vec<Value> {
    STREAM.lines().map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}"))).collect()
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_else(|| panic!("no `{key}` in {v}"))
}

fn refusals() -> Vec<RelinkRefused> {
    lines().iter().filter(|l| l["dir"] == "down" && l["wire"]["type"] == "error").map(|l| {
        let refused: RelinkRefused = serde_json::from_value(l["wire"].clone()).unwrap_or_else(|e| panic!("{e}: {l}"));
        assert_eq!(serde_json::to_value(&refused).unwrap(), l["wire"], "re-encoded differently");
        refused
    }).collect()
}

#[test]
fn every_up_line_is_a_relink_that_re_encodes_the_same() {
    let mut seen = 0;
    for line in lines().iter().filter(|l| l["dir"] == "up") {
        let relink: Relink = serde_json::from_value(line["wire"].clone()).unwrap_or_else(|e| panic!("{e}: {line}"));
        assert_eq!(serde_json::to_value(&relink).unwrap(), line["wire"], "re-encoded differently");
        seen += 1;
    }
    assert!(seen > 0);
}

#[test]
fn a_reply_is_relinked_or_an_error_with_a_message() {
    let all = lines();
    let frames: Vec<&Value> = all.iter().filter(|l| l["link"] == "relink").collect();
    for pair in frames.chunks(2) {
        let (up, down) = (&pair[0], &pair[1]);
        assert_eq!(up["dir"], "up");
        assert_eq!(down["dir"], "down");
        let reply = &down["wire"];
        match str_of(reply, "type") {
            "relinked" => {
                for key in ["conversation", "location", "path"] {
                    assert_eq!(reply[key], up["wire"][key], "relinked echoes `{key}`");
                }
            }
            "error" => assert!(!str_of(reply, "message").is_empty()),
            other => panic!("a reply of type {other}"),
        }
    }
}

#[test]
fn each_refusal_carries_its_code_and_it_round_trips() {
    let reasons: Vec<Option<RelinkReason>> = refusals().iter().map(|r| r.reason).collect();
    use RelinkReason::*;
    assert_eq!(reasons,
               [Some(FileHasConversation), Some(ReplaceNotForFolder), Some(OutsideMicrospace), Some(NotAFile),
                Some(HeldElsewhere), Some(AlreadyAFileConversation), Some(NotFound), None],
               "the last is an older harness's: words only");
    for refused in refusals() {
        assert!(!refused.message.is_empty());
        assert_ne!(refused.reason, Some(Other), "a fixture's code is one this build knows");
    }
}

#[test]
fn a_decoder_falls_back_to_the_message_for_a_code_it_does_not_know() {
    let newer: RelinkRefused = serde_json::from_str(
        r#"{"type":"error","message":"the file is on a read-only volume","reason":"read-only-volume"}"#).unwrap();
    assert_eq!(newer.reason, Some(RelinkReason::Other));
    assert_eq!(newer.message, "the file is on a read-only volume");
}

#[test]
fn a_folder_conversation_becomes_a_file_conversation_and_keeps_its_cwd() {
    let all = lines();
    let metas: Vec<&Value> = all.iter().filter(|l| l["link"] == "meta").collect();
    let (before, after) = (metas[0], metas[1]);
    assert_eq!(before["step"], "before");
    assert_eq!(after["step"], "after");

    assert_eq!(About::of_meta(&before["meta"]), About::Folder);
    let about = About::of_meta(&after["meta"]);
    assert_eq!(about,
               About::File { path: "docs/new-notes.md".into(), file_id: Some(FileId { device: 16777234, inode: 9137, volume: None }),
                             orphaned: false, hash: None, candidates: vec![] });
    assert_eq!(about.live_file(), Some("docs/new-notes.md"));

    // the meta is rewritten whole: nothing but `about` is new
    let mut rest = after["meta"].clone();
    rest.as_object_mut().unwrap().remove("about");
    assert_eq!(rest, before["meta"]);

    // the relinked reply names the file the meta now has
    let reply = all.iter().find(|l| l["link"] == "relink" && l["wire"]["type"] == "relinked").unwrap();
    assert_eq!(reply["wire"]["path"], "docs/new-notes.md");
}

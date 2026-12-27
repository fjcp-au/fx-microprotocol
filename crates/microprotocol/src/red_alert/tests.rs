//! The command's words and the record's locked writes

use super::*;

fn declare(topic: &str) -> Option<Line> {
    Some(Line::Declare { topic: topic.into() })
}

#[test]
fn a_slash_with_a_name_declares_status_or_ends() {
    assert_eq!(parse_line("/red-alert"), declare("red-alert"));
    assert_eq!(parse_line("/red-alert the queue is stuck"), declare("the queue is stuck"));
    assert_eq!(parse_line("/red-alert status"), Some(Line::Status));
    assert_eq!(parse_line("/red-alert OFF"), Some(Line::Off));
    assert_eq!(parse_line("/stop-everything off"), Some(Line::Off));
    assert_eq!(parse_line("/big-red-button status"), Some(Line::Status));
}

#[test]
fn a_slash_takes_the_shortest_unique_prefix_and_longer_ones() {
    for word in ["red", "reda", "red-al", "redalert", "RED"] {
        assert!(parse_line(&format!("/{word} off")) == Some(Line::Off), "{word}");
    }
    assert_eq!(parse_line("/sto off"), Some(Line::Off));
    assert_eq!(parse_line("/stopeverything off"), Some(Line::Off));
    assert_eq!(parse_line("/bi off"), Some(Line::Off));
    assert_eq!(parse_line("/bigredbutton off"), Some(Line::Off));
}

#[test]
fn a_slash_with_a_shorter_prefix_or_another_command_is_no_match() {
    for line in ["/re off", "/r off", "/st off", "/s off", "/b off", "/bye", "/restart", "/star-on", "/redx", "/"] {
        assert_eq!(parse_line(line), None, "{line}");
    }
}

#[test]
fn the_names_as_separate_words_read_as_the_name() {
    assert_eq!(parse_line("/red alert"), declare("red alert"));
    assert_eq!(parse_line("/red alert off"), Some(Line::Off));
    assert_eq!(parse_line("/stop everything status"), Some(Line::Status));
    assert_eq!(parse_line("/big red button the disk is full"), declare("the disk is full"));
    // `red` alone is a prefix of the name, so its next word is the topic
    assert_eq!(parse_line("/red the disk is full"), declare("the disk is full"));
}

#[test]
fn a_bare_declaration_names_the_line_as_typed_without_the_slash() {
    assert_eq!(parse_line("  /red-alert  "), declare("red-alert"));
    assert_eq!(parse_line("/red alert"), declare("red alert"));
}

#[test]
fn a_message_that_is_only_a_name_declares() {
    for line in ["red alert", "Red Alert", "red-alert", "redalert", "stop everything", "stop-everything", "big red button", "Red alert.", "Red alert!", "stop everything!!"] {
        assert!(matches!(parse_line(line), Some(Line::Declare { .. })), "{line}");
    }
}

#[test]
fn two_names_in_either_order_declare_and_the_same_name_twice_does_not() {
    assert!(parse_line("Red alert  stop everything.").is_some());
    assert!(parse_line("stop everything, red alert").is_some());
    assert!(parse_line("big red button red alert").is_some());
    assert_eq!(parse_line("red alert red alert"), None);
    assert_eq!(parse_line("red alert stop everything big red button"), None);
}

#[test]
fn any_other_character_or_word_is_no_match() {
    for line in ["Red alert?", "Red alert, now!", "red alert 2", "I'm glad we built the red alert mechanism", "red alert off", "red", "alert", "", "stop", "please stop everything"] {
        assert_eq!(parse_line(line), None, "{line}");
    }
}

#[test]
fn the_names_table_is_the_shortest_prefixes_of_the_spellings() {
    for (name, prefix) in NAMES {
        assert!(name.starts_with(prefix));
        assert!(prefix.len() < name.len());
    }
}

fn alert(topic: &str, builds: Option<u32>) -> Alert {
    Alert { topic: topic.into(), started: "2026-12-22T20:00:00+11:00".into(), by: "felix".into(), builds }
}

#[test]
fn the_record_reads_back_and_a_missing_or_topicless_one_is_off() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    assert_eq!(read_at(&path), None);
    fs::write(&path, "topic = \"  \"\nstarted = \"x\"\n").unwrap();
    assert_eq!(read_at(&path), None);
    fs::write(&path, "garbled [[").unwrap();
    assert_eq!(read_at(&path), None);
    fs::write(&path, to_toml(&alert("t", Some(2)))).unwrap();
    assert_eq!(read_at(&path), Some(alert("t", Some(2))));
}

#[test]
fn declare_then_retitle_keeps_the_start_and_the_build_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state").join(FILE_NAME);
    declare_at(&path, "first", "felix", "2026-12-22T20:00:00+11:00").unwrap();
    set_builds_at(&path, 3).unwrap();
    let again = declare_at(&path, "second", "someone", "2026-12-22T21:00:00+11:00").unwrap();
    assert_eq!(again, alert("second", Some(3)));
    assert_eq!(read_at(&path), Some(again));
}

#[test]
fn build_queue_writes_builds_only_while_on_and_keeps_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    assert_eq!(set_builds_at(&path, 1).unwrap(), None);
    assert!(!path.exists());
    declare_at(&path, "t", "felix", "2026-12-22T20:00:00+11:00").unwrap();
    assert_eq!(set_builds_at(&path, 4).unwrap(), Some(alert("t", Some(4))));
}

#[test]
fn off_removes_the_record_and_says_what_was_on() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    assert_eq!(off_at(&path).unwrap(), None);
    declare_at(&path, "t", "felix", "2026-12-22T20:00:00+11:00").unwrap();
    assert_eq!(off_at(&path).unwrap(), Some(alert("t", None)));
    assert!(!path.exists());
}

#[test]
fn writers_in_threads_lose_no_write() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    declare_at(&path, "t", "felix", "2026-12-22T20:00:00+11:00").unwrap();
    std::thread::scope(|scope| {
        for n in 1..=8u32 {
            let path = path.clone();
            scope.spawn(move || {
                for _ in 0..10 {
                    set_builds_at(&path, n).unwrap();
                    declare_at(&path, &format!("topic {n}"), "x", "y").unwrap();
                }
            });
        }
    });
    let end = read_at(&path).expect("still on");
    assert_eq!(end.started, "2026-12-22T20:00:00+11:00");
    assert_eq!(end.by, "felix");
    assert!(end.builds.is_some());
}

#[test]
fn the_fixture_in_the_doc_parses_and_round_trips() {
    let doc = include_str!("../../../../docs/red-alert.md");
    let fixture = doc.split("```toml\n").nth(1).and_then(|rest| rest.split("```").next()).expect("the fixture");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    fs::write(&path, fixture).unwrap();
    let read = read_at(&path).expect("on");
    assert_eq!(read, Alert { topic: "the build queue is stuck".into(), started: "2026-12-22T20:00:00+11:00".into(), by: "felix".into(), builds: Some(2) });
    fs::write(&path, to_toml(&read)).unwrap();
    assert_eq!(read_at(&path), Some(read));
}

#[test]
fn punctuation_closing_the_name_is_not_the_topic() {
    assert_eq!(parse_line("/red alert: the queue is stuck"), declare("the queue is stuck"));
    assert_eq!(parse_line("/red alert, now"), declare("now"));
    assert_eq!(parse_line("/stop everything. off"), Some(Line::Off));
    assert_eq!(parse_line("/red-alert: the disk is full"), declare("the disk is full"));
}

#[test]
fn a_key_a_newer_writer_added_survives_a_retitle_and_a_build_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    fs::write(&path, "topic = \"t\"\nstarted = \"s\"\nby = \"someone\"\nfuture = \"keep me\"\n").unwrap();
    declare_at(&path, "new topic", "x", "y").unwrap();
    set_builds_at(&path, 2).unwrap();
    let table: toml::Table = fs::read_to_string(&path).unwrap().parse().unwrap();
    assert_eq!(table["future"].as_str(), Some("keep me"));
    assert_eq!(table["topic"].as_str(), Some("new topic"));
    assert_eq!(table["builds"].as_integer(), Some(2));
}

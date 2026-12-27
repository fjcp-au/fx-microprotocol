use super::*;
use crate::entry::Body;

const HEADER: &str = r#"{"format":"mica-conversation-segment","version":1,"opened":"2026-10-30T15:12:00+11:00","previous":null}"#;
const USER: &str = r#"{"kind":"user","seq":1,"at":"2026-10-30T15:12:04+11:00","text":"hi"}"#;
const NAME: &str = "2026-10-30T041200Z.jsonl";
const ID: &str = "2026-10-30-151200+1100-demo";

/// a conversation dir holding one segment of `text`
fn conversation(text: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let conv = tmp.path().join(ID);
    std::fs::create_dir_all(conv.join(SEGMENTS_DIR)).unwrap();
    std::fs::write(conv.join(SEGMENTS_DIR).join(NAME), text).unwrap();
    (tmp, conv)
}

fn refusal(text: &[u8]) -> String {
    let (_tmp, conv) = conversation(text);
    load(&conv).unwrap_err().to_string()
}

#[test]
fn names_sort_and_match() {
    assert_eq!(name_at(clock::parse_stamp("2026-10-30-151200+1100").unwrap()), NAME);
    assert!(is_name(NAME));
    for bad in ["2026-10-30T041200Z.json", ".2026-10-30T041200Z.jsonl.tmp", "2026-10-30T04120xZ.jsonl", "x"] {
        assert!(!is_name(bad), "{bad}");
    }
}

#[test]
fn loads_a_segment() {
    let (_tmp, conv) = conversation(format!("{HEADER}\n{USER}\n").as_bytes());
    std::fs::write(conv.join(SEGMENTS_DIR).join("2026-10-29T000000Z.jsonl"), "older").unwrap();
    std::fs::write(conv.join(SEGMENTS_DIR).join("notes.txt"), "skipped").unwrap();
    let seg = load(&conv).unwrap();
    assert_eq!(seg.name, NAME);
    assert_eq!(seg.header.previous, None);
    assert_eq!(seg.entries.len(), 1);
    assert!(seg.torn.is_none() && !seg.is_fresh() && seg.torn_notice().is_none());
}

#[test]
fn a_torn_last_line_is_dropped_and_cut_off() {
    for tail in [r#"{"kind":"user","seq":2,"at":"a","te"#, "{\"kind\":\"user\",\"seq\":2}", "not json\n"] {
        let (_tmp, conv) = conversation(format!("{HEADER}\n{USER}\n{tail}").as_bytes());
        let mut seg = load(&conv).unwrap();
        assert_eq!(seg.entries.len(), 1, "{tail}");
        assert_eq!(seg.torn.as_ref().unwrap().dropped, tail.trim_end());
        assert_eq!(seg.torn_notice().unwrap(),
                   format!("[dropped an incomplete last entry from {NAME} --- the session before this one ended mid-write]"));
        seg.repair().unwrap();
        assert!(seg.torn.is_none());
        assert_eq!(std::fs::read_to_string(&seg.path).unwrap(), format!("{HEADER}\n{USER}\n"));
        seg.repair().unwrap();
    }
}

#[test]
fn refusals_name_the_file_and_why() {
    let tmp = tempfile::tempdir().unwrap();
    let bare = tmp.path().join("2026-10-28-221936+1100");
    std::fs::create_dir_all(&bare).unwrap();
    // no segments/: unreadable
    let r = load(&bare).unwrap_err();
    assert!(matches!(&r, Refusal::Unreadable { file, .. } if file == SEGMENTS_DIR), "{r:?}");
    assert!(r.to_string().starts_with("[cannot open conversation 2026-10-28-221936+1100: cannot read segments ("), "{r}");
    std::fs::create_dir_all(bare.join(SEGMENTS_DIR)).unwrap();
    assert_eq!(load(&bare).unwrap_err().to_string(), "[cannot open conversation 2026-10-28-221936+1100: segments/ holds no \
                                                      segment --- it was not written by MICA]");

    let v3 = HEADER.replace("\"version\":1", "\"version\":3");
    assert_eq!(refusal(format!("{v3}\n").as_bytes()), format!(
        "[cannot open conversation {ID}: segments/{NAME} is mica-conversation-segment version 3, and this MICA reads \
         versions 1 to 2 --- update MICA to open it]"));
    let no_header = format!("[cannot open conversation {ID}: segments/{NAME} has no format header --- it was not written by MICA]");
    for text in [format!("{USER}\n"), HEADER.to_string(), String::new(), HEADER.replace("\"version\":1", "\"version\":\"1\"") + "\n",
                 HEADER.replace("\"opened\"", "\"when\"") + "\n", "[]\n".into()] {
        let r = load(&conversation(text.as_bytes()).1).unwrap_err();
        assert_eq!(r.to_string(), no_header, "{text}");
    }
    assert_eq!(refusal(format!("{HEADER}\n{USER}\n\n{USER}\n").as_bytes()), format!(
        "[cannot open conversation {ID}: segments/{NAME} line 3 is damaged (EOF while parsing a value at line 1 column 0)]"));
    assert_eq!(refusal(format!("{HEADER}\nnope\n{USER}\n").as_bytes()), format!(
        "[cannot open conversation {ID}: segments/{NAME} line 2 is damaged (expected ident at line 1 column 2)]"));
    assert!(refusal(&[HEADER.as_bytes(), b"\n\xff\n", USER.as_bytes(), b"\n"].concat()).contains("line 2 is damaged (invalid utf-8"));
}

#[test]
fn check_conversation_finds_what_load_refuses() {
    let seg = |name: &str| format!("{SEGMENTS_DIR}/{name}");
    // current, and a torn last line (the load repairs it): none
    let (_tmp, conv) = conversation(format!("{HEADER}\n{USER}\n").as_bytes());
    assert!(check_conversation(&conv).is_empty());
    let (_tmp, conv) = conversation(format!("{HEADER}\n{USER}\n{{\"kind\":\"us").as_bytes());
    assert!(check_conversation(&conv).is_empty());

    // another version, no header, a damaged line: one finding naming the segment
    let v3 = HEADER.replace("\"version\":1", "\"version\":3");
    let (_tmp, conv) = conversation(format!("{v3}\n").as_bytes());
    let found = check_conversation(&conv);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, conv.join(seg(NAME)));
    assert_eq!(found[0].reason, "is mica-conversation-segment version 3, and this program reads versions 1 to 2 only");
    // version 2 (the emergency provider's entries) is read
    let v2 = HEADER.replace("\"version\":1", "\"version\":2");
    let (_tmp, conv) = conversation(format!("{v2}\n{USER}\n").as_bytes());
    assert!(check_conversation(&conv).is_empty());
    let (_tmp, conv) = conversation(format!("{USER}\n").as_bytes());
    assert_eq!(check_conversation(&conv)[0].reason, "has no mica-conversation-segment header (version 1)");
    let (_tmp, conv) = conversation(format!("{HEADER}\nnope\n{USER}\n").as_bytes());
    assert!(check_conversation(&conv)[0].reason.starts_with("line 2 is damaged ("));

    // only the current (last) segment is read, so only it is checked
    let (_tmp, conv) = conversation(format!("{HEADER}\n").as_bytes());
    std::fs::write(conv.join(SEGMENTS_DIR).join("2026-10-29T000000Z.jsonl"), "older").unwrap();
    assert!(check_conversation(&conv).is_empty());

    // no segments/ and an empty one
    let tmp = tempfile::tempdir().unwrap();
    let bare = tmp.path().join(ID);
    std::fs::create_dir_all(&bare).unwrap();
    let found = check_conversation(&bare);
    assert_eq!(found[0].path, bare.join(SEGMENTS_DIR));
    assert!(found[0].reason.starts_with("cannot be read ("), "{}", found[0].reason);
    std::fs::create_dir_all(bare.join(SEGMENTS_DIR)).unwrap();
    assert_eq!(check_conversation(&bare)[0].reason, "holds no segment");
    assert_eq!(check_conversation(&bare)[0].path, bare.join(SEGMENTS_DIR));

    // a segment that cannot be read
    let (_tmp, conv) = conversation(b"");
    let path = conv.join(SEGMENTS_DIR).join(NAME);
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(check_conversation(&conv)[0].reason.starts_with("cannot be read ("));
}

#[test]
fn an_unreadable_segment_is_refused() {
    let (_tmp, conv) = conversation(b"");
    let path = conv.join(SEGMENTS_DIR).join(NAME);
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap(); // a directory by a segment's name
    let r = load(&conv).unwrap_err().to_string();
    assert!(r.starts_with(&format!("[cannot open conversation {ID}: cannot read segments/{NAME} (")), "{r}");
}

#[test]
fn the_writer_appends_and_opens_the_next_segment() {
    let tmp = tempfile::tempdir().unwrap();
    let conv = tmp.path().join(ID);
    let now = LocalTime::now();
    let mut w = Writer::create(&conv, &now).unwrap();
    let first = w.name().to_string();
    assert!(is_name(&first));
    assert!(load(&conv).unwrap().is_fresh());

    let user = w.append(&Entry::new(&Body::User { text: "hi".into() }, "a")).unwrap();
    assert_eq!(user.seq(), Some(1));
    w.append(&Entry::new(&Body::User { text: "again".into() }, "b")).unwrap();
    w.sync().unwrap();
    assert_eq!(w.next_seq(), 3);
    let seg = load(&conv).unwrap();
    assert_eq!(seg.entries, vec![user.clone(), Entry::new(&Body::User { text: "again".into() }, "b").with_seq(2)]);

    let mut resumed = Writer::resume(&seg).unwrap();
    assert_eq!(resumed.path(), seg.path);
    let compaction = Entry::new(&Body::Compaction { summary: "s".into(), core: "micro".into(), kept: 1, pre_tokens: None,
                                                    post_tokens: None, usage: None }, "c");
    let written = resumed.open_next(&now, &compaction, &[seg.entries[1].as_kept()]).unwrap();
    assert_eq!(written.iter().map(|e| (e.seq(), e.kept())).collect::<Vec<_>>(), vec![(Some(1), false), (Some(2), true)]);
    assert!(resumed.name() > first.as_str(), "the next segment sorts after the one it closes, even within a second");
    resumed.append(&Entry::new(&Body::User { text: "more".into() }, "d")).unwrap();

    let next = load(&conv).unwrap();
    assert_eq!(next.name, resumed.name());
    assert_eq!(next.header.previous.as_deref(), Some(first.as_str()));
    assert_eq!(next.entries.len(), 3);
    assert_eq!(next.entries[2].seq(), Some(3));
    assert_eq!(names(&conv).unwrap().len(), 2);
    let files = std::fs::read_dir(segments_dir(&conv)).unwrap().count();
    assert_eq!(files, 2, "no temp file left behind");
}

#[test]
fn a_taken_name_moves_on_a_second() {
    let tmp = tempfile::tempdir().unwrap();
    let conv = tmp.path().join(ID);
    let now = LocalTime::now();
    let a = Writer::create(&conv, &now).unwrap();
    let b = Writer::create(&conv, &now).unwrap();
    assert_eq!(b.name(), name_at(now.epoch + 1));
    assert_ne!(a.name(), b.name());
}

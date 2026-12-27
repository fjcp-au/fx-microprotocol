use serde_json::json;

use super::*;

/// 2026-11-17 00:00:00 UTC
fn base() -> i64 {
    days_from_civil(2026, 11, 17) * 86_400
}

/// `days` after 2026-11-17, `secs` into that day, in UTC
fn stamp(days: i64, secs: i64) -> Stamp {
    let epoch = base() + days * 86_400 + secs;
    let (y, m, d) = civil_from_days(epoch.div_euclid(86_400));
    let s = epoch.rem_euclid(86_400);
    Stamp { epoch, at: format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}+00:00", s / 3600, s % 3600 / 60, s % 60) }
}

fn who() -> Who {
    Who {
        agent: Some("arch/designer-3".into()),
        conversation: Some("2026-11-22-125428+0800".into()),
        microspace: "/ms".into(),
        host: "host".into(),
    }
}

fn fields(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn put(dir: &Path, days: i64, secs: i64, kind: &str, body: Value) -> Head {
    append_to(dir, &stamp(days, secs), &who(), kind, fields(body), false).unwrap()
}

fn call(n: i64) -> Value {
    json!({"tool": "git-commit", "call_id": format!("c{n}"), "sandboxed": true, "outcome": "ok", "duration_ms": n})
}

/// the entry lines of a file that parse
fn lines(path: &Path) -> Vec<Value> {
    fs::read_to_string(path).unwrap().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn names(dir: &Path) -> Vec<String> {
    segments(dir).unwrap().iter().map(|p| p.file_name().unwrap().to_str().unwrap().to_string()).collect()
}

/// a directory with `n` entries on the first day
fn logged(n: i64) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    for i in 1..=n {
        put(dir.path(), 0, i * 10, "tool-call", call(i));
    }
    let file = segment_path(dir.path(), "2026-11-17");
    (dir, file)
}

#[test]
fn entries_chain_from_an_empty_prev_and_seq_one() {
    let dir = tempfile::tempdir().unwrap();
    let a = put(dir.path(), 0, 10, "tool-call", call(1));
    let b = put(dir.path(), 0, 20, "tool-call", call(2));
    assert_eq!((a.seq, b.seq), (1, 2));
    assert_eq!(a.at, "2026-11-17 00:00:10+00:00");
    let entries = lines(&segment_path(dir.path(), "2026-11-17"));
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["prev"], "");
    assert_eq!(entries[1]["prev"], entries[0]["hash"]);
    assert_eq!(entries[1]["hash"], b.hash);
    assert_eq!(entries[0]["v"], 1);
    assert!(entries.iter().all(hash_matches));
    let keys: Vec<&str> = entries[0].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        ["v", "seq", "at", "kind", "agent", "conversation", "microspace", "host", "tool", "call_id", "sandboxed", "outcome", "duration_ms", "prev", "hash"]
    );
    let chain = verify_dir(dir.path()).unwrap();
    assert!(chain.ok && chain.breaks.is_empty());
    assert_eq!(chain.head, Some(b.clone()));
    assert_eq!(chain.first_kept, FirstKept::default());
    assert_eq!(entries[1]["at"], b.at);
}

#[test]
fn an_entry_with_no_agent_leaves_the_key_out() {
    let dir = tempfile::tempdir().unwrap();
    let anon = Who { agent: None, conversation: None, microspace: "/ms".into(), host: "host".into() };
    append_to(dir.path(), &stamp(0, 1), &anon, "agent", fields(json!({"event": "started"})), false).unwrap();
    let entries = lines(&segment_path(dir.path(), "2026-11-17"));
    assert!(entries[0].get("agent").is_none() && entries[0].get("conversation").is_none());
    assert!(verify_dir(dir.path()).unwrap().ok);
}

#[test]
fn a_later_utc_day_opens_a_new_file_and_an_earlier_one_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let a = put(dir.path(), 0, 23 * 3600, "tool-call", call(1));
    put(dir.path(), 1, 10, "tool-call", call(2));
    assert_eq!(names(dir.path()), ["2026-11-17.jsonl", "2026-11-18.jsonl"]);
    let second = lines(&segment_path(dir.path(), "2026-11-18"));
    assert_eq!(second[0]["seq"], 2);
    assert_eq!(second[0]["prev"], a.hash);
    // the clock goes back a day: the entry still goes to the newest file
    let c = put(dir.path(), 0, 100, "tool-call", call(3));
    assert_eq!(c.seq, 3);
    assert_eq!(names(dir.path()).len(), 2);
    assert_eq!(lines(&segment_path(dir.path(), "2026-11-18")).len(), 2);
    let chain = verify_dir(dir.path()).unwrap();
    assert!(chain.ok && chain.breaks.is_empty());
    assert_eq!(chain.head.unwrap().seq, 3);
}

#[test]
fn the_head_is_found_past_a_long_unparsable_tail_and_a_long_torn_one() {
    let (dir, file) = logged(3);
    let mut open = OpenOptions::new().append(true).open(&file).unwrap();
    open.write_all("x".repeat(100_000).as_bytes()).unwrap();
    open.write_all(b"\n").unwrap();
    let tail = read_tail(&file).unwrap();
    assert_eq!(tail.head.unwrap().seq, 3);
    assert!(tail.torn.is_none() && !tail.unterminated);
    let fragment = vec![b'y'; 50_000];
    open.write_all(&fragment).unwrap();
    drop(open);
    let tail = read_tail(&file).unwrap();
    assert_eq!(tail.head.unwrap().seq, 3);
    assert_eq!(tail.torn, Some(Torn { len: 50_000, sha256: sha256_hex(&fragment) }));
    let head = put(dir.path(), 0, 99, "tool-call", call(4));
    assert_eq!(head.seq, 5);
    let chain = verify_dir(dir.path()).unwrap();
    assert!(chain.ok, "{chain:?}");
    assert_eq!(chain.breaks, [Break { seq: 4, kind: BreakKind::Torn }]);
}

#[test]
fn a_torn_last_line_is_noted_and_the_chain_goes_on() {
    let (dir, file) = logged(2);
    let fragment = b"{\"v\":1,\"seq\":3,\"at\":\"2026";
    OpenOptions::new().append(true).open(&file).unwrap().write_all(fragment).unwrap();
    let tail = read_tail(&file).unwrap();
    assert_eq!(tail.head.as_ref().unwrap().seq, 2);
    assert_eq!(tail.torn, Some(Torn { len: fragment.len() as u64, sha256: sha256_hex(fragment) }));
    let head = put(dir.path(), 0, 99, "tool-call", call(3));
    assert_eq!(head.seq, 4);
    let entries = lines(&file);
    assert_eq!(entries.len(), 4);
    let torn = &entries[2];
    assert_eq!((torn["kind"].as_str(), torn["event"].as_str()), (Some("audit"), Some("torn")));
    assert_eq!(torn["seq"], 3);
    assert_eq!(torn["length"], fragment.len());
    assert_eq!(torn["sha256"], sha256_hex(fragment));
    assert_eq!(torn["file"], "2026-11-17.jsonl");
    assert_eq!(torn["prev"], entries[1]["hash"]);
    assert_eq!(entries[3]["prev"], torn["hash"]);
    let chain = verify_dir(dir.path()).unwrap();
    assert!(chain.ok, "a torn line is reported, not a failure");
    assert_eq!(chain.breaks, [Break { seq: 3, kind: BreakKind::Torn }]);
    // the next append finds a clean end
    assert!(read_tail(&file).unwrap().torn.is_none());
}

#[test]
fn a_last_line_that_is_whole_but_for_its_newline_gets_only_the_newline() {
    let (dir, file) = logged(2);
    let mut bytes = fs::read(&file).unwrap();
    assert_eq!(bytes.pop(), Some(b'\n'));
    fs::write(&file, &bytes).unwrap();
    let tail = read_tail(&file).unwrap();
    assert!(tail.unterminated && tail.torn.is_none());
    assert_eq!(tail.head.unwrap().seq, 2);
    let head = put(dir.path(), 0, 99, "tool-call", call(3));
    assert_eq!(head.seq, 3);
    assert_eq!(lines(&file).len(), 3);
    let chain = verify_dir(dir.path()).unwrap();
    assert!(chain.ok && chain.breaks.is_empty(), "{chain:?}");
    // the same when the next write is on a later day: the old file gets its newline
    let mut bytes = fs::read(&file).unwrap();
    bytes.pop();
    fs::write(&file, &bytes).unwrap();
    let head = put(dir.path(), 1, 5, "tool-call", call(4));
    assert_eq!(head.seq, 4);
    assert!(fs::read(&file).unwrap().ends_with(b"\n"));
    assert_eq!(names(dir.path()).len(), 2);
    let chain = verify_dir(dir.path()).unwrap();
    assert!(chain.ok && chain.breaks.is_empty(), "{chain:?}");
}

#[test]
fn a_file_with_no_entry_leaves_the_head_to_the_file_before() {
    let (dir, _file) = logged(2);
    fs::write(segment_path(dir.path(), "2026-11-18"), b"").unwrap();
    let head = put(dir.path(), 1, 5, "tool-call", call(3));
    assert_eq!(head.seq, 3);
    let second = lines(&segment_path(dir.path(), "2026-11-18"));
    assert_eq!(second[0]["seq"], 3);
    assert!(verify_dir(dir.path()).unwrap().breaks.is_empty());
}

#[test]
fn a_changed_line_is_a_mismatch_at_that_seq_alone() {
    let (dir, file) = logged(4);
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replacen("\"c2\"", "\"cX\"", 1)).unwrap();
    let chain = verify_dir(dir.path()).unwrap();
    assert!(!chain.ok);
    assert_eq!(chain.breaks, [Break { seq: 2, kind: BreakKind::Mismatch }]);
    assert_eq!(chain.head.unwrap().seq, 4);
}

#[test]
fn a_deleted_line_is_a_gap() {
    let (dir, file) = logged(4);
    let text = fs::read_to_string(&file).unwrap();
    let kept: Vec<&str> = text.lines().enumerate().filter(|(i, _)| *i != 2).map(|(_, l)| l).collect();
    fs::write(&file, kept.join("\n") + "\n").unwrap();
    let chain = verify_dir(dir.path()).unwrap();
    assert!(!chain.ok);
    assert_eq!(chain.breaks, [Break { seq: 4, kind: BreakKind::Gap }, Break { seq: 4, kind: BreakKind::Mismatch }]);
}

#[test]
fn a_deleted_first_line_is_a_gap_and_a_deleted_last_line_is_not_seen_by_the_chain() {
    let (dir, file) = logged(3);
    let text = fs::read_to_string(&file).unwrap();
    let all: Vec<&str> = text.lines().collect();
    fs::write(&file, all[1..].join("\n") + "\n").unwrap();
    let chain = verify_dir(dir.path()).unwrap();
    assert!(!chain.ok);
    assert_eq!(chain.breaks, [Break { seq: 2, kind: BreakKind::Gap }]);
    // the chain alone can't see the end go: the anchor's stored heads do
    fs::write(&file, all[..2].join("\n") + "\n").unwrap();
    let chain = verify_dir(dir.path()).unwrap();
    assert!(chain.ok && chain.breaks.is_empty());
    assert_eq!(chain.head.unwrap().seq, 2);
    // and with every file gone the log is empty
    fs::remove_file(&file).unwrap();
    let chain = verify_dir(dir.path()).unwrap();
    assert!(chain.ok && chain.head.is_none() && chain.breaks.is_empty());
}

#[test]
fn a_garbage_line_is_a_torn_break_and_the_chain_goes_on() {
    let (dir, file) = logged(3);
    let text = fs::read_to_string(&file).unwrap();
    let mut all: Vec<&str> = text.lines().collect();
    all.insert(2, "not json at all");
    all.insert(3, "");
    fs::write(&file, all.join("\n") + "\n").unwrap();
    let chain = verify_dir(dir.path()).unwrap();
    assert!(chain.ok);
    assert_eq!(chain.breaks, [Break { seq: 3, kind: BreakKind::Torn }]);
    assert_eq!(chain.head.unwrap().seq, 3);
}

#[test]
fn what_is_stored_is_what_is_hashed_whatever_it_holds() {
    // a field a newer writer adds, and every kind of value, with non-ASCII text (a surrogate pair too)
    let mut body = json!({
        "v": 1, "seq": 1, "at": "2026-11-17 00:00:01+00:00", "kind": "tool-call", "microspace": "/ms", "host": "h",
        "args": {"text": "é 日本語 😀", "list": [1, -2, null, true]},
        "future": {"b": [1, 2], "a": "\u{1f600}"},
        "prev": ""
    });
    let hash = entry_hash("", &body);
    body["hash"] = json!(hash);
    assert!(hash_matches(&body));
    let chain = verify_range(&[body.clone()]);
    assert!(chain.ok && chain.breaks.is_empty());
    // read back from its text, it hashes the same
    let text = serde_json::to_string(&body).unwrap();
    let reparsed: Value = serde_json::from_str(&text).unwrap();
    assert!(hash_matches(&reparsed));
    // a change to the unknown field shows
    let mut changed = body.clone();
    changed["future"]["b"] = json!([1, 3]);
    assert!(!hash_matches(&changed));
    assert_eq!(verify_range(&[changed]).breaks, [Break { seq: 1, kind: BreakKind::Mismatch }]);
}

#[test]
fn an_entry_over_the_cap_is_trimmed_to_fit_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let big = "\u{e9}".repeat(20_000);
    put(dir.path(), 0, 1, "tool-call", json!({"tool": "run-shell", "args": {"command": big, "other": "short"}, "outcome": "ok"}));
    let file = segment_path(dir.path(), "2026-11-17");
    let text = fs::read_to_string(&file).unwrap();
    let line = text.trim_end();
    assert!(line.len() <= ENTRY_MAX, "{}", line.len());
    let entry: Value = serde_json::from_str(line).unwrap();
    assert_eq!(entry["truncated"], true);
    assert!(entry["args"]["command"].as_str().unwrap().ends_with('\u{2026}'));
    assert_eq!(entry["args"]["other"], "short");
    assert!(hash_matches(&entry));
    assert!(verify_dir(dir.path()).unwrap().ok);
}

#[test]
fn an_entry_that_cannot_be_trimmed_is_an_error_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let many: Vec<Value> = (0..20_000).map(|_| json!("xx")).collect();
    let err = append_to(dir.path(), &stamp(0, 1), &who(), "tool-call", fields(json!({"list": many})), false).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert!(!segment_path(dir.path(), "2026-11-17").exists());
}

#[test]
fn a_small_entry_is_never_marked_truncated() {
    let (_dir, file) = logged(1);
    assert!(lines(&file)[0].get("truncated").is_none());
}

#[test]
fn a_reserved_key_and_a_float_are_refused_before_anything_is_made() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("audit");
    for body in [json!({"seq": 9}), json!({"hash": "x"}), json!({"truncated": true}), json!({"duration_ms": 1.5}), json!({"args": {"n": [0.25]}})] {
        let err = append_to(&log, &stamp(0, 1), &who(), "tool-call", fields(body.clone()), false).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput, "{body}");
    }
    assert!(!log.exists());
}

#[test]
fn a_trim_removes_old_whole_files_after_writing_where_the_history_starts() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    for day in 0..5 {
        put(d, day, 10, "tool-call", call(day));
    }
    let done = trim(d, &stamp(6, 5), &who(), 3, false).unwrap();
    assert_eq!(done.iter().map(|t| t.last_seq).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(done[0].file, "2026-11-17.jsonl");
    assert_eq!(names(d), ["2026-11-20.jsonl", "2026-11-21.jsonl", "2026-11-23.jsonl"]);
    let written = lines(&segment_path(d, "2026-11-23"));
    assert_eq!(written.len(), 3);
    assert!(written.iter().all(|e| e["kind"] == "audit" && e["event"] == "trimmed"));
    assert_eq!(written[0]["last_seq"], 1);
    assert_eq!(written[0]["file"], "2026-11-17.jsonl");
    assert_eq!(written[0]["first_kept"]["seq"], 2);
    assert_eq!(written[2]["first_kept"]["seq"], 4);
    assert_eq!(written[2]["first_kept"]["day"], "2026-11-19");
    assert_eq!(written[2]["last_hash"], written[2]["first_kept"]["prev"]);
    let chain = verify_dir(d).unwrap();
    assert!(chain.ok && chain.breaks.is_empty(), "{chain:?}");
    assert_eq!(chain.first_kept, FirstKept { seq: 4, prev: done[2].last_hash.clone(), day: "2026-11-19".into() });
    // nothing older is left to trim
    assert!(trim(d, &stamp(6, 9), &who(), 3, false).unwrap().is_empty());
    // a much later trim removes the older ones too, and never the file that was newest when it began
    let done = trim(d, &stamp(1000, 0), &who(), 3, false).unwrap();
    assert_eq!(done.iter().map(|t| t.file.as_str()).collect::<Vec<_>>(), ["2026-11-20.jsonl", "2026-11-21.jsonl"]);
    let latest = format!("{}.jsonl", utc_day(stamp(1000, 0).epoch));
    assert_eq!(names(d), ["2026-11-23.jsonl".to_string(), latest]);
    let chain = verify_dir(d).unwrap();
    assert!(chain.ok && chain.breaks.is_empty(), "{chain:?}");
    assert_eq!(chain.first_kept.seq, 6);
    assert_eq!(chain.first_kept.day, "2026-11-21");
}

#[test]
fn a_trim_of_a_single_file_removes_nothing() {
    let (dir, _file) = logged(2);
    assert!(trim(dir.path(), &stamp(1000, 0), &who(), 3, false).unwrap().is_empty());
    assert_eq!(names(dir.path()), ["2026-11-17.jsonl"]);
}

#[test]
fn a_trimmed_entrys_day_must_be_a_date_or_empty_and_nothing_more_is_checked() {
    let mismatch = vec![Break { seq: 1, kind: BreakKind::Mismatch }];
    for (day, breaks) in [
        (Some("yesterday"), mismatch.clone()),
        (Some("2026-13-01"), mismatch.clone()),
        (Some(""), vec![]),
        (Some("2026-11-16"), vec![]),
        // a day newer than the trim's own, or before an earlier trim's, is not a break: it is no security check
        (Some("2099-01-01"), vec![]),
        (None, vec![]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut first_kept = json!({"seq": 1, "prev": ""});
        if let Some(day) = day {
            first_kept["day"] = json!(day);
        }
        put(dir.path(), 0, 1, "audit", json!({"event": "trimmed", "file": "x.jsonl", "last_seq": 0, "last_hash": "", "first_kept": first_kept}));
        assert_eq!(verify_dir(dir.path()).unwrap().breaks, breaks, "{day:?}");
    }
}

#[test]
fn a_trimmed_entry_with_no_first_kept_is_a_mismatch() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), 0, 1, "audit", json!({"event": "trimmed", "file": "x.jsonl"}));
    assert_eq!(verify_dir(dir.path()).unwrap().breaks, [Break { seq: 1, kind: BreakKind::Mismatch }]);
}

#[test]
fn a_first_entry_past_the_first_kept_is_a_gap_and_one_before_it_is_fine() {
    // the history starts at seq 5 by the trimmed entry: the four before it were trimmed away, the last hash was p4
    let sealed = |mut body: Value| {
        let prev = body["prev"].as_str().unwrap().to_string();
        let hash = entry_hash(&prev, &body);
        body["hash"] = json!(hash);
        body
    };
    let plain = |seq: u64, prev: &str| {
        sealed(json!({"v": 1, "seq": seq, "at": "2026-11-17 00:00:01+00:00", "kind": "tool-call", "microspace": "/ms", "host": "h", "prev": prev}))
    };
    let trimmed = |seq: u64, prev: &str, last_seq: u64, last_hash: &str, first_seq: u64, first_prev: &str| {
        sealed(json!({
            "v": 1, "seq": seq, "at": "2026-11-17 00:00:01+00:00", "kind": "audit", "event": "trimmed", "microspace": "/ms", "host": "h",
            "file": "x.jsonl", "last_seq": last_seq, "last_hash": last_hash, "first_kept": {"seq": first_seq, "prev": first_prev, "day": ""}, "prev": prev
        }))
    };
    let good_trim = |seq: u64, prev: &str| trimmed(seq, prev, 4, "p4", 5, "p4");
    let hash_of = |entry: &Value| entry["hash"].as_str().unwrap().to_string();
    // the log starts at first_kept
    let five = plain(5, "p4");
    let chain = verify_range(&[five.clone(), good_trim(6, &hash_of(&five))]);
    assert!(chain.ok && chain.breaks.is_empty(), "{chain:?}");
    assert_eq!(chain.first_kept.seq, 5);
    // the log's first entry is past first_kept: seq 7
    let seven = plain(7, "p6");
    let chain = verify_range(&[seven.clone(), good_trim(8, &hash_of(&seven))]);
    assert_eq!(chain.breaks, [Break { seq: 7, kind: BreakKind::Gap }]);
    // an older file a trim has written about but not yet deleted: seq 3 and 4, before first_kept
    let three = plain(3, "");
    let four = plain(4, &hash_of(&three));
    let trim_entry = good_trim(5, &hash_of(&four));
    let chain = verify_range(&[three, four, trim_entry]);
    assert!(chain.breaks.is_empty(), "{chain:?}");
    // the first entry is first_kept's seq but its prev is not first_kept's
    let five = plain(5, "something-else");
    assert_eq!(verify_range(&[five.clone(), good_trim(6, &hash_of(&five))]).breaks, [Break { seq: 5, kind: BreakKind::Mismatch }]);
}

#[test]
fn a_trimmed_entry_that_disagrees_with_itself_is_a_mismatch_and_changes_no_first_kept() {
    let sealed = |mut body: Value| {
        let hash = entry_hash("", &body);
        body["hash"] = json!(hash);
        body
    };
    let trimmed = |seq: u64, last_seq: u64, last_hash: &str, first_seq: u64, first_prev: &str| {
        sealed(json!({
            "v": 1, "seq": seq, "at": "2026-11-17 00:00:01+00:00", "kind": "audit", "event": "trimmed", "microspace": "/ms", "host": "h",
            "file": "x.jsonl", "last_seq": last_seq, "last_hash": last_hash, "first_kept": {"seq": first_seq, "prev": first_prev, "day": ""}, "prev": ""
        }))
    };
    let no_last_seq = sealed(json!({
        "v": 1, "seq": 1, "at": "x", "kind": "audit", "event": "trimmed", "microspace": "/ms", "host": "h",
        "first_kept": {"seq": 1, "prev": ""}, "prev": ""
    }));
    // each is the log's first entry, so a trim entry that is wrong is the only thing to find
    for (name, entry) in [
        ("first_kept.seq is not last_seq + 1", trimmed(1, 0, "", 9, "")),
        ("first_kept.prev is not last_hash", trimmed(1, 0, "a", 1, "b")),
        ("first_kept.seq is past the entry's own seq", trimmed(1, 4, "p4", 5, "p4")),
        ("no last_seq", no_last_seq),
    ] {
        let chain = verify_range(&[entry]);
        assert!(!chain.ok, "{name}");
        assert_eq!(chain.breaks, [Break { seq: 1, kind: BreakKind::Mismatch }], "{name}");
        assert_eq!(chain.first_kept, FirstKept::default(), "{name}: a bad trimmed entry does not move first_kept");
    }
    // the same entry, agreeing with itself, is fine
    let chain = verify_range(&[trimmed(1, 0, "", 1, "")]);
    assert!(chain.ok && chain.breaks.is_empty(), "{chain:?}");
}

#[test]
fn a_break_of_a_kind_a_newer_harness_adds_reads_as_unknown() {
    let breaks: Vec<Break> = serde_json::from_str(r#"[{"seq":4,"kind":"reordered"},{"seq":5,"kind":"gap"}]"#).unwrap();
    assert_eq!(breaks, [Break { seq: 4, kind: BreakKind::Unknown }, Break { seq: 5, kind: BreakKind::Gap }]);
}

#[test]
fn a_verify_resumes_after_a_known_head() {
    let (_dir, file) = logged(3);
    let entries = lines(&file);
    let head = Head { seq: 1, hash: entries[0]["hash"].as_str().unwrap().into(), at: entries[0]["at"].as_str().unwrap().into() };
    let mut verifier = Verifier::resume(&head, FirstKept::default());
    verifier.feed(&entries[1]);
    verifier.feed(&entries[2]);
    assert_eq!(verifier.checked, 2);
    let chain = verifier.finish();
    assert!(chain.ok && chain.breaks.is_empty());
    assert_eq!(chain.head.unwrap().seq, 3);
    // an entry that does not follow the head is flagged
    let mut verifier = Verifier::resume(&head, FirstKept::default());
    verifier.feed(&entries[2]);
    assert_eq!(verifier.finish().breaks, [Break { seq: 3, kind: BreakKind::Gap }, Break { seq: 3, kind: BreakKind::Mismatch }]);
}

#[test]
fn hashes_are_looked_up_by_seq_in_the_order_asked() {
    let (dir, file) = logged(3);
    let entries = lines(&file);
    let got = hashes(dir.path(), &[2, 9, 1]).unwrap();
    assert_eq!(got, [Some(entries[1]["hash"].as_str().unwrap().to_string()), None, Some(entries[0]["hash"].as_str().unwrap().to_string())]);
    assert!(hashes(&dir.path().join("nothing"), &[1]).unwrap().iter().all(Option::is_none));
}

#[test]
fn the_days_and_the_file_names() {
    assert_eq!(utc_day(base()), "2026-11-17");
    assert_eq!(utc_day(base() + 86_399), "2026-11-17");
    assert_eq!(utc_day(base() + 86_400), "2026-11-18");
    assert_eq!(utc_day(-1), "1969-12-31");
    for good in ["2026-11-17", "1999-01-31"] {
        assert!(is_day(good), "{good}");
    }
    for bad in ["", "2026-11-1", "2026-13-01", "2026-00-10", "2026-11-00", "2026-11-32", "26-11-17", "2026/11/17", "2026-11-1x", "yesterday"] {
        assert!(!is_day(bad), "{bad}");
    }
    assert_eq!(segment_name("2026-11-17"), "2026-11-17.jsonl");
    assert_eq!(day_of("2026-11-17.jsonl"), Some("2026-11-17"));
    for name in [".lock", "2026-11-17.jsonl.tmp", "2026-13-17.jsonl", "notes.jsonl", "2026-11-17"] {
        assert_eq!(day_of(name), None, "{name}");
    }
}

#[test]
fn only_day_named_files_are_segments_and_they_come_oldest_first() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["2026-11-19.jsonl", "2026-11-17.jsonl", ".lock", "README", "2026-11-18.jsonl.bak"] {
        fs::write(dir.path().join(name), b"").unwrap();
    }
    assert_eq!(names(dir.path()), ["2026-11-17.jsonl", "2026-11-19.jsonl"]);
    assert!(segments(&dir.path().join("missing")).unwrap().is_empty());
}

#[test]
fn an_entrys_at_is_read_in_its_own_offset() {
    let utc = days_from_civil(2026, 11, 22) * 86_400 + 13 * 3600 + 14 * 60 + 3;
    assert_eq!(at_epoch("2026-11-22 21:14:03+08:00"), Some(utc));
    assert_eq!(at_epoch("2026-11-22T21:14:03+08:00"), Some(utc));
    assert_eq!(at_epoch("2026-11-22 13:14:03+00:00"), Some(utc));
    assert_eq!(at_epoch("2026-11-22 07:44:03-05:30"), Some(utc));
    for bad in ["", "2026-11-22", "2026-13-22 00:00:00+00:00", "2026-11-22 24:00:00+00:00", "2026-11-22 21:14:03", "2026-11-22 21:14:0x+08:00", "x"] {
        assert_eq!(at_epoch(bad), None, "{bad}");
    }
}

#[test]
fn a_calls_category_comes_from_its_tool_and_its_command() {
    let cases = [
        ("git-commit", json!({}), Some("commit")),
        ("mcp__mica__git-push", json!({}), Some("push")),
        ("publish-release", json!({}), Some("release")),
        ("install-release", json!({}), Some("install")),
        ("start-agent", json!({}), Some("agent-start")),
        ("run-shell", json!({"command": "cd x\ngit commit -m hi"}), Some("commit")),
        ("run-shell-unsandboxed", json!({"command": "git -C /tmp push origin main"}), Some("push")),
        ("mcp__mica__run-shell", json!({"command": "FOO=1 /usr/bin/git commit"}), Some("commit")),
        ("run-shell", json!({"command": "git -c user.name=x commit"}), Some("commit")),
        ("run-shell", json!({"command": "fx-macromail send --to arch"}), Some("mail-send")),
        ("run-shell", json!({"command": "gh release create v1"}), Some("release")),
        ("run-shell", json!({"command": "git status && git log"}), None),
        ("run-shell", json!({"command": "ls -l"}), None),
        ("run-shell", json!({}), None),
        ("read-file", json!({"path": "a"}), None),
        ("run-safe-script", json!({"name": "git-push"}), Some("push")),
        ("run-unsafe-script-unsandboxed", json!({"name": "git-commit", "arguments": {}}), Some("commit")),
        ("run-safe-script", json!({"name": "other"}), None),
    ];
    for (tool, args, want) in cases {
        assert_eq!(category(tool, &args), want, "{tool} {args}");
    }
}

#[test]
fn a_writer_has_a_host() {
    assert_eq!(Who::new(Some("a/b"), None, "/ms").agent.as_deref(), Some("a/b"));
    assert!(!host_name().is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn a_new_file_is_append_only_and_can_still_be_appended_to() {
    let dir = tempfile::tempdir().unwrap();
    append_to(dir.path(), &stamp(0, 1), &who(), "tool-call", fields(call(1)), true).unwrap();
    let file = segment_path(dir.path(), "2026-11-17");
    assert!(OpenOptions::new().write(true).truncate(true).open(&file).is_err(), "a rewrite is refused");
    append_to(dir.path(), &stamp(0, 2), &who(), "tool-call", fields(call(2)), true).unwrap();
    assert_eq!(lines(&file).len(), 2);
    unprotect(dir.path()).unwrap();
    assert!(OpenOptions::new().write(true).open(&file).is_ok());
}


// ---- seen, notable entries, the ask key (v5.19.0) ------------------------------------------

#[test]
fn a_notification_text_is_capped_at_the_limit_in_characters() {
    assert_eq!(TEXT_MAX, 120);
    let exact = "a".repeat(TEXT_MAX);
    assert_eq!(cap_text(&exact), exact);
    assert_eq!(cap_text(""), "");
    let long = "é".repeat(TEXT_MAX + 5);
    let cut = cap_text(&long);
    assert_eq!(cut.chars().count(), TEXT_MAX, "counted in characters, not bytes");
    assert!(cut.ends_with(ELLIPSIS) && cut.starts_with("éé"));
    assert_eq!(cap_text(&"b".repeat(TEXT_MAX + 1)).chars().count(), TEXT_MAX);
}

#[test]
fn notable_is_what_reports_counted_and_nothing_else() {
    let cases = [
        // every script-run
        (json!({"kind": "script-run", "script": "release-ipa"}), true),
        // a tool-call is notable only for a release or an install
        (json!({"kind": "tool-call", "tool": "publish-release", "category": "release"}), true),
        (json!({"kind": "tool-call", "tool": "install-release", "category": "install"}), true),
        (json!({"kind": "tool-call", "tool": "git-push", "category": "push"}), false),
        (json!({"kind": "tool-call", "tool": "run-shell"}), false),
        // an agent is notable when it was started by another
        (json!({"kind": "agent", "event": "started", "by": "arch/coordinator"}), true),
        (json!({"kind": "agent", "event": "started"}), false),
        (json!({"kind": "agent", "event": "started", "by": ""}), false),
        (json!({"kind": "agent", "event": "first-message", "by": "arch"}), false),
        (json!({"kind": "agent", "event": "resumed"}), false),
        (json!({"kind": "agent", "event": "renamed", "from": "a", "to": "b"}), false),
        // the resume queue's report
        (json!({"kind": "harness", "event": "resume-queue", "mode": "single-file"}), true),
        (json!({"kind": "harness", "event": "started", "version": "1.2.3"}), false),
        // the first mail from anyone but the starter
        (json!({"kind": "mail", "from": "a", "to": "b", "first_from_other": true}), true),
        (json!({"kind": "mail", "from": "a", "to": "b", "first_from_other": false}), false),
        (json!({"kind": "mail", "from": "a", "to": "b"}), false),
        // an audit break (the red banner), and no other audit event
        (json!({"kind": "audit", "event": "break", "seq": 4}), true),
        (json!({"kind": "audit", "event": "trimmed"}), false),
        (json!({"kind": "audit", "event": "torn"}), false),
        (json!({"kind": "audit", "event": "dropped", "count": 31}), false),
        // since v6.9.0: a conversation deleted or archived, the sandbox rules changing, remote access
        (json!({"kind": "agent", "event": "deleted", "by": "felix", "segments": 3}), true),
        (json!({"kind": "agent", "event": "archived", "by": "arch/comms"}), true),
        // since v7.17.0: the harness archiving a finished helper is not notable; a hand archive, and a sweep's delete, are
        (json!({"kind": "agent", "event": "archived", "by": "auto", "segments": 2}), false),
        (json!({"kind": "agent", "event": "archived", "by": "felix"}), true),
        (json!({"kind": "agent", "event": "archived"}), true),
        (json!({"kind": "agent", "event": "deleted", "by": "sweep", "segments": 2}), true),
        (json!({"kind": "config", "event": "rules", "sha": "ab"}), true),
        (json!({"kind": "access", "event": "refused", "remote": "192.168.1.9", "count": 4}), true),
        (json!({"kind": "access", "event": "paired", "device": "ab12"}), true),
        (json!({"kind": "access", "event": "forgotten", "device": "ab12", "why": "gone"}), true),
        // a sandbox denial is notable only at the audit fence
        (json!({"kind": "sandbox", "event": "denied", "op": "network", "host": "example.com", "port": 443, "count": 2}), false),
        (json!({"kind": "sandbox", "event": "denied", "op": "file", "detail": "deny file-write-create /x", "count": 1}), false),
        (json!({"kind": "sandbox", "event": "denied", "op": "file", "fence": true, "count": 1}), true),
        (json!({"kind": "sandbox", "event": "denied", "op": "file", "fence": false}), false),
        (json!({"kind": "sandbox", "event": "denied", "fence": "true"}), false),
        (json!({"kind": "sandbox", "event": "other", "fence": true}), false),
        // since v6.14.0: the git scripts' runs are routine version control, any other script's run stays notable
        (json!({"kind": "script-run", "script": "git-push"}), false),
        (json!({"kind": "script-run", "script": "git-branch-delete"}), false),
        (json!({"kind": "script-run", "script": "git-update-branch", "exit_code": 1}), false),
        (json!({"kind": "script-run", "script": "publish-release"}), true),
        (json!({"kind": "script-run", "script": "git-commit"}), true),
        (json!({"kind": "script-run", "script": "git-pushed-later"}), true),
        (json!({"kind": "script-run", "script": "git-push", "notify": true}), false),
        (json!({"kind": "script-run"}), true),
        (json!({"kind": "script-run", "script": 7}), true),
        // a pushed script run is notable, whatever its `why` (a newer value too), and is not an alert
        (json!({"kind": "notification", "event": "alerted", "what": "script", "about": 9, "script": "git-push", "why": "changed"}), true),
        (json!({"kind": "notification", "event": "alerted", "what": "script", "about": 9, "script": "x", "why": "quarantined"}), true),
        (json!({"kind": "notification", "event": "alerted", "what": "script"}), true),
        (json!({"kind": "notification", "event": "shown", "what": "script"}), false),
        // a push, a banner for an alert, a crash and an old push-failed move nothing
        (json!({"kind": "notification", "event": "alerted", "what": "alert", "about": 9}), false),
        (json!({"kind": "notification", "event": "alerted", "what": "crash", "about": 9}), false),
        (json!({"kind": "notification", "event": "push-failed", "device": "ab12", "why": "BadDeviceToken"}), false),
        // the rest, and a kind this build does not know
        (json!({"kind": "approval", "answer": "approved"}), false),
        (json!({"kind": "notification", "event": "asked"}), false),
        (json!({"kind": "notification", "event": "ended", "outcome": "answered"}), false),
        (json!({"kind": "future-kind", "event": "resume-queue", "category": "release"}), false),
        (json!({"event": "break"}), false),
        (json!("not an object"), false),
    ];
    for (entry, want) in cases {
        assert_eq!(is_notable(&entry), want, "{entry}");
    }
}

/// one entry of every kind and event the docs name, each in the forms that matter to the three rules
fn every_entry() -> Vec<Value> {
    vec![
        json!({"kind": "tool-call", "tool": "read-file", "sandboxed": true, "outcome": "ok"}),
        json!({"kind": "tool-call", "tool": "read-file", "sandboxed": true, "outcome": "error"}),
        json!({"kind": "tool-call", "tool": "run-shell-unsandboxed", "sandboxed": false, "outcome": "ok"}),
        json!({"kind": "tool-call", "tool": "git-commit", "category": "commit", "outcome": "ok"}),
        json!({"kind": "tool-call", "tool": "publish-release", "category": "release", "outcome": "ok"}),
        json!({"kind": "tool-call", "tool": "install-release", "category": "install", "outcome": "ok"}),
        json!({"kind": "tool-call", "tool": "read-file", "outcome": "declined"}),
        json!({"kind": "tool-call", "tool": "read-file", "outcome": "interrupted"}),
        json!({"kind": "tool-call", "tool": "read-file", "sandboxed": true, "category": "", "outcome": "ok"}),
        json!({"kind": "script-run", "script": "release-gate"}),
        json!({"kind": "approval", "answer": "approved", "via": "phone"}),
        json!({"kind": "approval", "answer": "approved", "via": "terminal", "grants": "five-minutes"}),
        json!({"kind": "notification", "event": "asked"}),
        json!({"kind": "notification", "event": "shown"}),
        json!({"kind": "notification", "event": "dismissed"}),
        json!({"kind": "notification", "event": "ended"}),
        json!({"kind": "notification", "event": "alerted", "what": "crash"}),
        json!({"kind": "notification", "event": "alerted", "what": "script", "script": "git-push", "why": "changed"}),
        json!({"kind": "script-run", "script": "git-push", "helpers_sha": "ab"}),
        json!({"kind": "notification", "event": "push-failed", "device": "ab12"}),
        json!({"kind": "agent", "event": "started"}),
        json!({"kind": "agent", "event": "started", "by": "arch/comms"}),
        json!({"kind": "agent", "event": "first-message"}),
        json!({"kind": "agent", "event": "resumed"}),
        json!({"kind": "agent", "event": "stopped"}),
        json!({"kind": "agent", "event": "ended", "reason": "crashed"}),
        json!({"kind": "agent", "event": "restarted"}),
        json!({"kind": "agent", "event": "renamed"}),
        json!({"kind": "agent", "event": "deleted", "by": "felix"}),
        json!({"kind": "agent", "event": "archived", "by": "felix"}),
        json!({"kind": "mail", "from": "a", "to": "b"}),
        json!({"kind": "mail", "from": "a", "to": "b", "first_from_other": true}),
        json!({"kind": "harness", "event": "started"}),
        json!({"kind": "harness", "event": "resume-queue"}),
        json!({"kind": "sandbox", "event": "denied", "op": "network"}),
        json!({"kind": "sandbox", "event": "denied", "op": "file"}),
        json!({"kind": "sandbox", "event": "denied", "op": "file", "fence": true}),
        json!({"kind": "config", "event": "rules"}),
        json!({"kind": "access", "event": "refused"}),
        json!({"kind": "access", "event": "paired"}),
        json!({"kind": "access", "event": "forgotten"}),
        json!({"kind": "nano", "event": "prompt"}),
        json!({"kind": "nano", "event": "answer"}),
        json!({"kind": "nano", "event": "tool-call"}),
        json!({"kind": "nano", "event": "asked"}),
        json!({"kind": "nano", "event": "ended"}),
        json!({"kind": "nano", "event": "shown"}),
        json!({"kind": "nano", "event": "dropped"}),
        json!({"kind": "audit", "event": "trimmed"}),
        json!({"kind": "audit", "event": "torn"}),
        json!({"kind": "audit", "event": "dropped"}),
        json!({"kind": "audit", "event": "break"}),
        json!({"kind": "future-kind", "event": "denied", "fence": true}),
        json!({"event": "refused"}),
        json!("not an object"),
        json!(null),
    ]
}

#[test]
fn an_alert_is_an_audit_break_a_refused_token_or_a_denial_at_the_fence() {
    let alerts = [
        json!({"kind": "audit", "event": "break", "seq": 4}),
        json!({"kind": "access", "event": "refused", "remote": "10.0.0.7", "path": "/ws", "count": 3}),
        json!({"kind": "sandbox", "event": "denied", "op": "file", "detail": "deny file-write-data /audit/x", "fence": true, "count": 1}),
        json!({"kind": "sandbox", "event": "denied", "op": "network", "fence": true}),
    ];
    for entry in &alerts {
        assert!(is_alert(entry), "{entry}");
    }
    let not_alerts = [
        json!({"kind": "access", "event": "paired"}),
        json!({"kind": "access", "event": "forgotten"}),
        json!({"kind": "access"}),
        json!({"kind": "sandbox", "event": "denied", "op": "network", "host": "example.com", "port": 443}),
        json!({"kind": "sandbox", "event": "denied", "fence": false}),
        json!({"kind": "sandbox", "event": "other", "fence": true}),
        json!({"kind": "audit", "event": "torn"}),
        json!({"kind": "config", "event": "rules"}),
        json!({"kind": "agent", "event": "deleted"}),
        json!({"kind": "agent", "event": "ended", "reason": "crashed"}),
        json!({"kind": "notification", "event": "alerted"}),
        json!({"kind": "future-kind", "event": "refused", "fence": true}),
        json!({"event": "break"}),
        json!(7),
    ];
    for entry in &not_alerts {
        assert!(!is_alert(entry), "{entry}");
    }
}

#[test]
fn routine_is_a_sandboxed_uncategorised_tool_call_that_ran_and_three_housekeeping_entries() {
    let routine = [
        json!({"kind": "tool-call", "tool": "read-file", "sandboxed": true, "outcome": "ok"}),
        json!({"kind": "tool-call", "tool": "run-shell", "sandboxed": true, "outcome": "error", "exit_code": 1}),
        json!({"kind": "tool-call", "tool": "read-file", "sandboxed": true, "category": "", "outcome": "ok"}),
        json!({"kind": "harness", "event": "started"}),
        json!({"kind": "audit", "event": "trimmed"}),
        json!({"kind": "audit", "event": "torn"}),
        json!({"kind": "audit", "event": "dropped"}),
    ];
    for entry in &routine {
        assert!(is_routine(entry), "{entry}");
    }
    let shown = [
        // unsandboxed, categorised, declined or interrupted: the Actions preset shows them
        json!({"kind": "tool-call", "tool": "run-shell-unsandboxed", "sandboxed": false, "outcome": "ok"}),
        json!({"kind": "tool-call", "tool": "git-commit", "category": "commit", "outcome": "ok"}),
        json!({"kind": "tool-call", "tool": "read-file", "outcome": "declined"}),
        json!({"kind": "tool-call", "tool": "read-file", "sandboxed": true, "outcome": "interrupted"}),
        // it fails towards showing: no `sandboxed`, one that is not a bool or not true, an outcome or a
        // category it does not know, or none
        json!({"kind": "tool-call", "tool": "read-file", "outcome": "ok"}),
        json!({"kind": "tool-call", "tool": "edit-file"}),
        json!({"kind": "tool-call", "tool": "read-file", "sandboxed": "yes", "outcome": "ok"}),
        json!({"kind": "tool-call", "tool": "read-file", "sandboxed": 1, "outcome": "ok"}),
        json!({"kind": "tool-call", "tool": "read-file", "sandboxed": null, "outcome": "ok"}),
        json!({"kind": "tool-call", "tool": "read-file", "sandboxed": true, "outcome": "timed-out"}),
        json!({"kind": "tool-call", "tool": "read-file", "sandboxed": true, "outcome": 7}),
        json!({"kind": "tool-call", "tool": "read-file", "sandboxed": true}),
        // folded entries show under their row, so are not routine
        json!({"kind": "script-run", "script": "release-gate"}),
        json!({"kind": "approval", "answer": "approved"}),
        json!({"kind": "notification", "event": "shown"}),
        json!({"kind": "nano", "event": "prompt"}),
        // the rest
        json!({"kind": "harness", "event": "resume-queue"}),
        json!({"kind": "audit", "event": "break"}),
        json!({"kind": "sandbox", "event": "denied", "op": "network"}),
        json!({"kind": "future-kind", "event": "started"}),
        json!({"event": "trimmed"}),
        json!([]),
    ];
    for entry in &shown {
        assert!(!is_routine(entry), "{entry}");
    }
}

#[test]
fn every_alert_is_notable_and_no_routine_entry_is_notable_or_an_alert() {
    let all = every_entry();
    assert!(all.iter().any(is_alert) && all.iter().any(is_routine) && all.iter().any(is_notable), "the list has each kind of entry");
    for entry in &all {
        assert!(!is_alert(entry) || is_notable(entry), "an alert is notable: {entry}");
        assert!(!is_routine(entry) || (!is_notable(entry) && !is_alert(entry)), "routine is neither notable nor an alert: {entry}");
    }
}

#[test]
fn the_three_rules_over_every_kind_and_event_are_what_the_doc_table_says() {
    // (entry, routine, notable, alert) for each row of docs/audit-log.md's table
    let table = [
        (json!({"kind": "tool-call", "tool": "read-file", "sandboxed": true, "outcome": "ok"}), true, false, false),
        (json!({"kind": "tool-call", "tool": "run-shell-unsandboxed", "sandboxed": false}), false, false, false),
        (json!({"kind": "tool-call", "tool": "git-push", "category": "push"}), false, false, false),
        (json!({"kind": "tool-call", "tool": "publish-release", "category": "release"}), false, true, false),
        (json!({"kind": "tool-call", "tool": "install-release", "category": "install"}), false, true, false),
        (json!({"kind": "tool-call", "tool": "read-file", "outcome": "declined"}), false, false, false),
        (json!({"kind": "script-run", "script": "git-commit"}), false, true, false),
        (json!({"kind": "script-run", "script": "git-push"}), false, false, false),
        (json!({"kind": "approval", "answer": "approved", "grants": "read-pass", "host": "example.com"}), false, false, false),
        (json!({"kind": "notification", "event": "asked"}), false, false, false),
        (json!({"kind": "notification", "event": "alerted", "what": "script"}), false, true, false),
        (json!({"kind": "notification", "event": "alerted", "what": "crash"}), false, false, false),
        (json!({"kind": "agent", "event": "started", "by": "arch/comms"}), false, true, false),
        (json!({"kind": "agent", "event": "started"}), false, false, false),
        (json!({"kind": "agent", "event": "ended", "reason": "crashed"}), false, false, false),
        (json!({"kind": "agent", "event": "deleted", "by": "felix", "segments": 2}), false, true, false),
        (json!({"kind": "agent", "event": "archived", "by": "arch/comms", "segments": 2}), false, true, false),
        (json!({"kind": "agent", "event": "archived", "by": "auto", "segments": 2}), false, false, false),
        (json!({"kind": "agent", "event": "deleted", "by": "sweep", "segments": 2}), false, true, false),
        (json!({"kind": "mail", "first_from_other": true}), false, true, false),
        (json!({"kind": "harness", "event": "started"}), true, false, false),
        (json!({"kind": "harness", "event": "resume-queue"}), false, true, false),
        (json!({"kind": "sandbox", "event": "denied", "op": "network"}), false, false, false),
        (json!({"kind": "sandbox", "event": "denied", "op": "file", "fence": true}), false, true, true),
        (json!({"kind": "config", "event": "rules", "sha": "ab", "files": []}), false, true, false),
        (json!({"kind": "access", "event": "refused", "count": 1}), false, true, true),
        (json!({"kind": "access", "event": "paired"}), false, true, false),
        (json!({"kind": "access", "event": "forgotten"}), false, true, false),
        (json!({"kind": "nano", "event": "answer"}), false, false, false),
        (json!({"kind": "audit", "event": "trimmed"}), true, false, false),
        (json!({"kind": "audit", "event": "dropped"}), true, false, false),
        (json!({"kind": "audit", "event": "break"}), false, true, true),
    ];
    for (entry, routine, notable, alert) in table {
        assert_eq!((is_routine(&entry), is_notable(&entry), is_alert(&entry)), (routine, notable, alert), "{entry}");
    }
}

#[test]
fn helpers_sha_is_over_the_named_bytes() {
    let dir = tempfile::tempdir().unwrap();
    // no helpers: none; the script itself, a non-helper and a directory named like one do not count
    assert_eq!(helpers_sha(dir.path()), None);
    fs::write(dir.path().join("script.py"), "print(1)\n").unwrap();
    fs::write(dir.path().join("_notes.txt"), "x").unwrap();
    fs::create_dir(dir.path().join("_dir.py")).unwrap();
    assert_eq!(helpers_sha(dir.path()), None);
    // the fixed vector: b"_a.py\0" b"4\0" b"x=1\n" b"_b.py\0" b"0\0", whatever order they were written in
    fs::write(dir.path().join("_b.py"), "").unwrap();
    fs::write(dir.path().join("_a.py"), "x=1\n").unwrap();
    assert_eq!(helpers_sha(dir.path()).as_deref(), Some("2b07a03e5ddf3d26a1ed5c3ced567a0e00ca77ceed8fc1c8dc3b3eb650892e5a"));
    // a changed helper changes it; the length is in the bytes, so moving a byte between files does too
    fs::write(dir.path().join("_a.py"), "x=2\n").unwrap();
    assert_ne!(helpers_sha(dir.path()).as_deref(), Some("2b07a03e5ddf3d26a1ed5c3ced567a0e00ca77ceed8fc1c8dc3b3eb650892e5a"));
}

#[cfg(unix)]
#[test]
fn helpers_sha_follows_symlinks_and_skips_a_dangling_one() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    fs::write(other.path().join("real.py"), "x=1\n").unwrap();
    std::os::unix::fs::symlink(other.path().join("real.py"), dir.path().join("_a.py")).unwrap();
    fs::write(dir.path().join("_b.py"), "").unwrap();
    assert_eq!(helpers_sha(dir.path()).as_deref(), Some("2b07a03e5ddf3d26a1ed5c3ced567a0e00ca77ceed8fc1c8dc3b3eb650892e5a"));
    // a dangling symlink is no file, so it is not a helper; a directory that cannot be read has none
    fs::remove_file(other.path().join("real.py")).unwrap();
    assert_eq!(helpers_sha(dir.path()).as_deref().map(str::len), Some(64));
    assert_eq!(helpers_sha(&dir.path().join("missing")), None);
}

#[test]
fn the_git_scripts_and_the_script_alert_words_are_the_docs() {
    assert_eq!(GIT_SCRIPTS, ["git-push", "git-branch-delete", "git-update-branch"]);
    assert_eq!((WHAT_SCRIPT, WHY_NEW, WHY_CHANGED, WHY_HELPERS_CHANGED, WHY_NOTIFY), ("script", "new", "changed", "helpers-changed", "notify"));
    for name in GIT_SCRIPTS {
        assert!(!is_notable(&json!({"kind": "script-run", "script": name})), "{name}");
    }
    // a surfaced script run is not an alert, as a crash is not, and not routine: it shows under its row
    let alerted = json!({"kind": "notification", "event": EVENT_ALERTED, "what": WHAT_SCRIPT, "about": 3, "script": "git-push", "why": WHY_CHANGED});
    assert!(is_notable(&alerted) && !is_alert(&alerted) && !is_routine(&alerted));
}

#[test]
fn a_refused_answer_is_notable_not_an_alert_and_keeps_its_ask_key() {
    let refused = json!({"kind": "notification", "event": EVENT_REFUSED, "ask": "41", "answer": "five-minutes",
                         "reason": "opens no five-minute pass", "client": "mac", "conversation": "2026-12-06-100000+0800"});
    assert!(is_notable(&refused) && !is_alert(&refused) && !is_routine(&refused));
    assert_eq!(ask_key(&refused), Some(("2026-12-06-100000+0800".to_string(), "41".to_string())));
    // the `access` `refused` is still notable and an alert, and a `shown` is neither
    assert!(is_alert(&json!({"kind": "access", "event": EVENT_REFUSED})));
    assert!(!is_notable(&json!({"kind": "notification", "event": "shown", "what": "ask"})));
}

#[test]
fn an_old_push_failed_entry_still_reads_as_it_did() {
    // v6.9.0 stops writing push-failed; one already in the chain keeps its ask key and moves nothing
    let old = json!({"kind": "notification", "event": "push-failed", "ask": "41", "ask_kind": "approval", "conversation": "2026-11-23-100000+0800", "device": "ab12", "why": "BadDeviceToken", "gone": true});
    assert_eq!(ask_key(&old), Some(("2026-11-23-100000+0800".to_string(), "41".to_string())));
    assert!(!is_notable(&old) && !is_alert(&old) && !is_routine(&old));
}

#[test]
fn unseen_counts_the_notable_entries_above_the_mark() {
    let log = [
        json!({"seq": 1, "kind": "script-run"}),
        json!({"seq": 2, "kind": "tool-call", "category": "commit"}),
        json!({"seq": 3, "kind": "tool-call", "category": "release"}),
        json!({"seq": 4, "kind": "mail", "first_from_other": true}),
        json!({"kind": "script-run"}),
    ];
    assert_eq!(unseen_in(&log, 0), 3, "an entry with no seq is never counted");
    assert_eq!(unseen_in(&log, 1), 2);
    assert_eq!(unseen_in(&log, 3), 1);
    assert_eq!(unseen_in(&log, 4), 0);
    assert_eq!(unseen_in(&log, 99), 0);
    assert_eq!(unseen_in(&[], 0), 0);
}

#[test]
fn an_ask_has_one_key_across_its_entries() {
    let asked = json!({"kind": "notification", "event": "asked", "conversation": "2026-11-23-100000+0800", "ask": "41", "session_kind": "agent"});
    let ended = json!({"kind": "notification", "event": "ended", "conversation": "2026-11-23-100000+0800", "ask": "41", "outcome": "answered"});
    let approval = json!({"kind": "approval", "conversation": "2026-11-23-100000+0800", "ask": "41", "answer": "approved", "via": "notification"});
    let key = Some(("2026-11-23-100000+0800".to_string(), "41".to_string()));
    for entry in [&asked, &ended, &approval] {
        assert_eq!(ask_key(entry), key, "{entry}");
    }
    // another conversation's ask with the same serial is another ask
    let other = json!({"kind": "notification", "event": "asked", "conversation": "2026-11-23-110000+0800", "ask": "41"});
    assert_ne!(ask_key(&other), key);
    // Macromail's held mail: the mover's scope and the ask `held`, with no conversation
    let held = json!({"kind": "notification", "event": "asked", "session_kind": "mover", "ask": "held", "ask_kind": "held"});
    assert_eq!(ask_key(&held), Some((MOVER_SCOPE.to_string(), "held".to_string())));
    // its `ended` and `dismissed` carry the ask's kind and no session kind: still the mover's
    for event in ["ended", "dismissed", "push-failed"] {
        let entry = json!({"kind": "notification", "event": event, "ask": "held", "ask_kind": "held"});
        assert_eq!(ask_key(&entry), Some((MOVER_SCOPE.to_string(), "held".to_string())), "{event}");
    }
    // no ask, no key: a shown mail note, a miha approval, an entry of another kind, a conversation missing
    assert_eq!(ask_key(&json!({"kind": "notification", "event": "shown", "what": "mail", "conversation": "c"})), None);
    assert_eq!(ask_key(&json!({"kind": "approval", "conversation": "c", "via": "terminal"})), None);
    assert_eq!(ask_key(&json!({"kind": "tool-call", "conversation": "c", "ask": "41"})), None);
    assert_eq!(ask_key(&json!({"kind": "notification", "ask": "41"})), None);
    assert_eq!(ask_key(&json!({"kind": "notification", "conversation": "c", "ask": ""})), None);
}

#[test]
fn the_seen_mark_is_read_raised_and_never_lowered() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    assert_eq!(seen_path(d), d.join("seen.json"));
    assert_eq!(read_seen(d), 0, "no file reads as 0");
    assert_eq!(raise_seen(d, 5).unwrap(), 5);
    assert_eq!(read_seen(d), 5);
    assert_eq!(fs::read_to_string(seen_path(d)).unwrap(), "{\"seen\":5}\n");
    assert_eq!(raise_seen(d, 3).unwrap(), 5, "a lower raise answers the mark and changes nothing");
    assert_eq!(raise_seen(d, 5).unwrap(), 5);
    assert_eq!(read_seen(d), 5);
    assert_eq!(raise_seen(d, 812).unwrap(), 812);
    assert_eq!(read_seen(d), 812);
    assert!(!d.join(".seen.json.tmp").exists(), "the temp file is renamed away");
    // a file that is not `{"seen": N}` reads as 0, and a raise replaces it
    for junk in ["", "garbage", "{}", "{\"seen\":-1}", "{\"seen\":\"7\"}", "[7]"] {
        fs::write(seen_path(d), junk).unwrap();
        assert_eq!(read_seen(d), 0, "{junk:?}");
    }
    assert_eq!(raise_seen(d, 2).unwrap(), 2);
    assert_eq!(read_seen(d), 2);
    // the directory is made when it is not there yet
    let fresh = d.join("deeper").join("audit");
    assert_eq!(raise_seen(&fresh, 9).unwrap(), 9);
    assert_eq!(read_seen(&fresh), 9);
}

#[test]
fn two_writers_raising_at_once_leave_the_highest_and_never_a_lower_one() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    std::thread::scope(|scope| {
        for writer in 0..2u64 {
            scope.spawn(move || {
                // the Mac sends the even marks, the phone the odd ones, each in rising and falling order
                let mut previous = 0;
                for n in 1..=100u64 {
                    let seq = n * 2 + writer;
                    let now = raise_seen(d, seq).unwrap();
                    assert!(now >= seq, "the answer is at least what was asked");
                    assert!(now >= previous, "the mark an answer reports never goes down");
                    previous = now;
                    let low = raise_seen(d, 1).unwrap();
                    assert!(low >= previous, "a lower raise reports the higher mark");
                    previous = low;
                }
            });
        }
    });
    assert_eq!(read_seen(d), 201);
    // the file was always whole: it reads as the number, with nothing left over
    assert_eq!(fs::read_to_string(seen_path(d)).unwrap(), "{\"seen\":201}\n");
}

#[test]
fn the_seen_file_is_never_a_segment_never_trimmed_and_outside_the_chain() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    for n in 0..4 {
        put(d, n, 1, "tool-call", call(n));
    }
    raise_seen(d, 3).unwrap();
    // it is not listed with the day files, and the chain verifies as it did
    assert_eq!(names(d), ["2026-11-17.jsonl", "2026-11-18.jsonl", "2026-11-19.jsonl", "2026-11-20.jsonl"]);
    let chain = verify_dir(d).unwrap();
    assert!(chain.ok && chain.breaks.is_empty(), "{chain:?}");
    assert_eq!((chain.seen, chain.unseen), (0, 0), "a verify knows neither; the harness fills them in");
    assert_eq!(chain.head.unwrap().seq, 4);
    // a trim that deletes every old day file leaves it, and the mark
    let done = trim(d, &stamp(1000, 0), &who(), 3, false).unwrap();
    assert!(!done.is_empty());
    assert!(seen_path(d).exists());
    assert_eq!(read_seen(d), 3);
    // an append writes to the log and leaves it alone
    put(d, 1000, 5, "tool-call", call(9));
    assert_eq!(read_seen(d), 3);
    let chain = verify_dir(d).unwrap();
    assert!(chain.ok && chain.breaks.is_empty(), "{chain:?}");
}

#[test]
fn the_new_entry_kinds_and_the_dropped_event_are_ordinary_entries() {
    // maha writes these through `append`, with no special case: the writer's own fields pass the reserved-key check
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    put(d, 0, 1, KIND_NOTIFICATION, json!({"event": "asked", "ask": "41", "ask_kind": "approval", "session_kind": "agent",
        "subject": "run-shell", "text": cap_text("Approve run-shell?"), "category": "approval", "pushed": 1, "on_screen": false}));
    put(d, 0, 2, KIND_HARNESS, json!({"event": "started", "version": "1.45.0", "pid": 311, "anonymous": false}));
    put(d, 0, 3, "audit", json!({"event": EVENT_DROPPED, "client": "phone", "remote": true, "count": 31}));
    put(d, 0, 4, "mail", json!({"from": "a", "to": "b", "id": "x", "subject": "s", "urgent": false, "first_from_other": true}));
    let chain = verify_dir(d).unwrap();
    assert!(chain.ok && chain.breaks.is_empty(), "{chain:?}");
    assert_eq!(chain.head.unwrap().seq, 4);
    let all = lines(&segment_path(d, "2026-11-17"));
    assert_eq!(all.iter().filter(|e| is_notable(e)).map(|e| e["seq"].as_u64().unwrap()).collect::<Vec<_>>(), [4], "only the first mail from another is notable here");
}

#[test]
fn an_argument_keeps_at_most_two_hundred_characters() {
    assert_eq!(cap_argument(&json!("1.134.0")), "1.134.0");
    assert_eq!(cap_argument(&json!(3)), "3");
    assert_eq!(cap_argument(&json!(["a", "b"])), "[\"a\",\"b\"]");
    let exact = "é".repeat(ARGUMENT_CAP);
    assert_eq!(cap_argument(&json!(exact)), exact, "characters, not bytes");
    let capped = cap_argument(&json!("é".repeat(ARGUMENT_CAP + 1)));
    assert_eq!(capped.chars().count(), ARGUMENT_CAP);
    assert!(capped.ends_with('…') && capped.starts_with("éé"));
    let arguments = json!({"version": "1.1.0", "n": 2});
    assert_eq!(arguments_of(arguments.as_object().unwrap()),
               BTreeMap::from([("n".to_string(), "2".to_string()), ("version".to_string(), "1.1.0".to_string())]));
}

#[test]
fn a_tier_is_its_lowercase_name_on_the_wire() {
    for (tier, name) in [(Tier::Safe, "safe"), (Tier::Unsafe, "unsafe"), (Tier::Reported, "reported")] {
        assert_eq!(serde_json::to_value(tier).unwrap(), json!(name));
        assert_eq!(serde_json::from_value::<Tier>(json!(name)).unwrap(), tier);
    }
    assert!(serde_json::from_value::<Tier>(json!("other")).is_err());
}

#[test]
fn a_fired_reminder_carries_its_lateness_and_a_suspend_and_stays_a_plain_entry() {
    let dir = tempfile::tempdir().unwrap();
    let on_time = json!({"event": EVENT_FIRED, "id": "r1", "label": "queues-sweep", FIELD_LATE_SECS: 0});
    let late = json!({"event": EVENT_FIRED, "id": "r1", "label": "queues-sweep", FIELD_LATE_SECS: 540, FIELD_HOST_SUSPENDED: true});
    put(dir.path(), 0, 10, KIND_REMINDER, on_time);
    put(dir.path(), 0, 20, KIND_REMINDER, late);
    let entries = lines(&segment_path(dir.path(), "2026-11-17"));
    assert_eq!(entries.len(), 2);
    assert_eq!((entries[0][FIELD_LATE_SECS].clone(), entries[0].get(FIELD_HOST_SUSPENDED)), (json!(0), None));
    assert_eq!((entries[1][FIELD_LATE_SECS].clone(), entries[1][FIELD_HOST_SUSPENDED].clone()), (json!(540), json!(true)));
    assert!(verify_dir(dir.path()).unwrap().ok);
    // the new fields change nothing about how the entry is classed
    for entry in &entries {
        assert!(!is_notable(entry) && !is_routine(entry) && !is_alert(entry));
    }
    assert_eq!((FIELD_LATE_SECS, FIELD_HOST_SUSPENDED), ("late_secs", "host_suspended"));
}

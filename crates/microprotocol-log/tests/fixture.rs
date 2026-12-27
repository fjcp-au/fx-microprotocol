//! The fixture in `tests/fixture/`: the line, the file names, the rotation rule, the 30-day sweep and `KEEP-SINCE`.
//! The Swift (`FXLog`) and Python (`fx_macromail.log`) writers test against a copy of the same files.

use microprotocol_log::{expired, expired_keeping, file_name, format_line, local_time, must_rotate, parse_file_name, parse_keep_since, Level, MAX_FILE_BYTES, MAX_LINE_BYTES};
use microprotocol_util::clock::LocalTime;
use serde_json::Value;

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixture/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

/// `2026-12-05T00:12:03.481+08:00` as a time, in that offset whatever the machine's zone
fn iso(s: &str) -> LocalTime {
    let (date_time, off) = s.split_at(s.len() - 6);
    let (dt, millis) = match date_time.split_once('.') {
        Some((a, m)) => (a, m.parse().unwrap()),
        None => (date_time, 0),
    };
    let stamp = format!("{}-{}{}{}{}{}{}", &dt[..10], &dt[11..13], &dt[14..16], &dt[17..19], &off[..1], &off[1..3], &off[4..6]);
    let s = parse_file_name(&format!("{stamp}.log")).unwrap_or_else(|| panic!("bad time {s}"));
    local_time(s.start, millis, s.offset)
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_else(|| panic!("`{key}` in {v}"))
}

#[test]
fn the_lines_are_the_fixtures() {
    let f = fixture("lines.json");
    let cases = f["lines"].as_array().unwrap();
    assert!(!cases.is_empty());
    for c in cases {
        let level: Level = str_of(c, "level").parse().unwrap();
        let got = format_line(&iso(str_of(c, "time")), level, c["pid"].as_u64().unwrap() as u32, c["agent"].as_str(), str_of(c, "target"), str_of(c, "text"));
        assert_eq!(got, str_of(c, "line"));
    }
}

#[test]
fn a_long_line_is_cut_as_the_fixture_says() {
    let f = fixture("lines.json");
    for c in f["cut"].as_array().unwrap() {
        let text = str_of(c, "text_char").repeat(c["text_count"].as_u64().unwrap() as usize);
        let level: Level = str_of(c, "level").parse().unwrap();
        let got = format_line(&iso(str_of(c, "time")), level, c["pid"].as_u64().unwrap() as u32, c["agent"].as_str(), str_of(c, "target"), &text);
        assert_eq!(got.len() as u64, c["len"].as_u64().unwrap());
        assert!(got.len() <= MAX_LINE_BYTES);
        assert!(got.ends_with(str_of(c, "ends_with")));
    }
}

#[test]
fn the_names_are_the_fixtures() {
    for c in fixture("files.json")["names"].as_array().unwrap() {
        let name = str_of(c, "name");
        assert_eq!(file_name(&iso(str_of(c, "time"))), name);
        assert!(parse_file_name(name).is_some());
    }
}

#[test]
fn the_rotation_rule_is_the_fixtures() {
    let f = fixture("files.json");
    assert_eq!(f["max_bytes"].as_u64().unwrap(), MAX_FILE_BYTES);
    for c in f["rotation"].as_array().unwrap() {
        let stamp = parse_file_name(str_of(c, "file"));
        let got = must_rotate(stamp, c["size"].as_u64().unwrap(), iso(str_of(c, "now")).epoch, MAX_FILE_BYTES);
        assert_eq!(got, c["rotate"].as_bool().unwrap(), "{c}");
    }
}

#[test]
fn the_sweep_is_the_fixtures() {
    let s = &fixture("files.json")["sweep"];
    let files: Vec<&str> = s["files"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    let want: Vec<&str> = s["deleted"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(expired(files, iso(str_of(s, "now")).epoch), want);
}

#[test]
fn the_sweep_with_a_keep_since_is_the_fixtures() {
    let cases = fixture("files.json")["sweep_keep"].clone();
    let cases = cases.as_array().unwrap();
    assert!(cases.len() >= 8);
    for c in cases {
        let files: Vec<&str> = c["files"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        let want: Vec<&str> = c["deleted"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        // the file's text, not a parsed time, so every reader is tested on its own parsing
        let keep = c["keep_since"].as_str().and_then(parse_keep_since);
        assert_eq!(expired_keeping(files, iso(str_of(c, "now")).epoch, keep), want, "{}", str_of(c, "note"));
    }
}

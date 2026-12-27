//! The replay's caps (docs/segment-format.md, "Replay"): which entries of
//! the current segment a replay sends (a session start, a switch, a
//! `replay` request, or a `replay-more` for older ones), and how their tool
//! output is cut. The caps shape the replay only --- never the segment, never
//! `load`.

use serde_json::{Map, Value};

use crate::entry::{Entry, KIND_APPROVAL, KIND_SHELL, KIND_TOOL_CALL, KIND_TOOL_RESULT};

/// `[agent] replay-entries`' default
pub const DEFAULT_ENTRIES: usize = 300;
/// `[agent] replay-field-bytes`' default
pub const DEFAULT_FIELD_BYTES: usize = 4096;

/// the index the replay starts at: the last `cap` entries, moved back so the
/// tail never starts inside an assistant turn. `cap` 0 sends none
pub fn tail_start(entries: &[Entry], cap: usize) -> usize {
    if cap == 0 {
        return entries.len();
    }
    let mut start = entries.len().saturating_sub(cap);
    while start > 0 && matches!(entries[start].kind(), KIND_TOOL_CALL | KIND_APPROVAL | KIND_TOOL_RESULT) {
        start -= 1;
    }
    start
}

/// `s` cut to its first and last `cap / 2` bytes (on character boundaries),
/// the bytes between named
pub fn cut(s: &str, cap: usize) -> String {
    let half = cap / 2;
    let mut head = half.min(s.len());
    while !s.is_char_boundary(head) {
        head -= 1;
    }
    let mut tail = s.len().saturating_sub(half).max(head);
    while !s.is_char_boundary(tail) {
        tail += 1;
    }
    format!("{}\n[... {} bytes left out ...]\n{}", &s[..head], tail - head, &s[tail..])
}

/// a JSON Pointer reference token: `~` and `/` escaped
fn token(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

/// cut every string over `cap` bytes at any depth of `value`, noting each
/// one's original length under its pointer
fn capped(value: &Value, pointer: &str, cap: usize, lengths: &mut Map<String, Value>) -> Value {
    match value {
        Value::String(s) if s.len() > cap => {
            lengths.insert(pointer.into(), s.len().into());
            Value::String(cut(s, cap))
        }
        Value::Object(o) => {
            Value::Object(o.iter().map(|(k, v)| (k.clone(), capped(v, &format!("{pointer}/{}", token(k)), cap, lengths))).collect())
        }
        Value::Array(a) => Value::Array(a.iter().enumerate().map(|(i, v)| capped(v, &format!("{pointer}/{i}"), cap, lengths)).collect()),
        _ => value.clone(),
    }
}

/// the tool output field of an entry kind: the only field the cap cuts
fn tool_output(kind: &str) -> Option<&'static str> {
    match kind {
        KIND_TOOL_RESULT => Some("content"),
        KIND_SHELL => Some("output"),
        KIND_TOOL_CALL => Some("arguments"),
        _ => None,
    }
}

/// an entry as replayed: `native` left out, tool output over `cap` bytes cut
/// (`cap` 0 cuts nothing), and a cut entry marked `truncated` with its
/// `original_lengths`
pub fn entry(entry: &Entry, cap: usize) -> Entry {
    let mut out: Map<String, Value> = entry.0.iter().filter(|(k, _)| *k != "native").map(|(k, v)| (k.clone(), v.clone())).collect();
    let mut lengths = Map::new();
    if let Some(field) = tool_output(entry.kind()).filter(|_| cap > 0) {
        if let Some(value) = out.get(field) {
            let cut = capped(value, &format!("/{field}"), cap, &mut lengths);
            out.insert(field.into(), cut);
        }
    }
    if !lengths.is_empty() {
        out.insert("truncated".into(), true.into());
        out.insert("original_lengths".into(), Value::Object(lengths));
    }
    Entry(out)
}

/// what a session start, a switch or a `replay` request replays: the
/// entries to send, each capped, and how many earlier ones were left out
pub fn replay(entries: &[Entry], entry_cap: usize, field_cap: usize) -> (Vec<Entry>, usize) {
    let start = tail_start(entries, entry_cap);
    (entries[start..].iter().map(|e| entry(e, field_cap)).collect(), start)
}

/// what a `replay-more` replays: the entries before the one whose `seq` is
/// `before`, the last `count` of them (0: `entry_cap`) under the same tail
/// rule, each capped, and how many earlier ones are still left out. An
/// entry without a `seq` counts as before; a `before` past the end takes all
pub fn more(entries: &[Entry], before: u64, count: usize, entry_cap: usize, field_cap: usize) -> (Vec<Entry>, usize) {
    let end = entries.iter().position(|e| e.seq().is_some_and(|s| s >= before)).unwrap_or(entries.len());
    let cap = if count == 0 { entry_cap } else { count };
    replay(&entries[..end], cap, field_cap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_land_on_character_boundaries() {
        assert_eq!(cut("abcdefghij", 4), "ab\n[... 6 bytes left out ...]\nij");
        // é is two bytes: the head backs off, the tail moves on
        assert_eq!(cut("aébcdefgéh", 4), "a\n[... 10 bytes left out ...]\nh");
        assert_eq!(cut("abc", 1), "\n[... 3 bytes left out ...]\n");
    }

    #[test]
    fn only_tool_output_is_cut() {
        let long = "x".repeat(20);
        let e = Entry::parse(&format!(r#"{{"kind":"user","seq":1,"at":"a","text":"{long}"}}"#)).unwrap();
        assert_eq!(entry(&e, 8), e);
        let e = Entry::parse(&format!(r#"{{"kind":"tool_call","seq":1,"at":"a","call_id":"c","tool":"t",
            "arguments":{{"a/b~":"{long}","list":["{long}",1],"short":"s"}}}}"#)).unwrap();
        let r = entry(&e, 8);
        assert_eq!(r.get("truncated"), Some(&Value::Bool(true)));
        assert_eq!(r.get("original_lengths").unwrap(), &serde_json::json!({"/arguments/a~1b~0": 20, "/arguments/list/0": 20}));
        assert_eq!(r.get("arguments").unwrap()["short"], "s");
        assert_eq!(entry(&e, 0), e);
    }

    #[test]
    fn show_is_never_cut() {
        let long = "x".repeat(20);
        let line = format!(r#"{{"kind":"tool_result","seq":1,"at":"a","call_id":"c","tool":"output-show","ok":true,"content":"{long}",
            "show":{{"format":"text","text":"{long}","base":"$/"}}}}"#);
        let e = Entry::parse(&line).unwrap();
        let r = entry(&e, 8);
        assert_eq!(r.get("show"), e.get("show"), "the harness capped show.text; the replay keeps it whole");
        assert_eq!(r.get("original_lengths").unwrap(), &serde_json::json!({"/content": 20}));
        assert_eq!(entry(&e, 0), e);
    }

    #[test]
    fn native_is_left_out() {
        let e = Entry::parse(r#"{"kind":"assistant","seq":1,"at":"a","text":"","native":{"k":1}}"#).unwrap();
        assert_eq!(entry(&e, 0).get("native"), None);
    }

    #[test]
    fn the_tail_moves_back_to_its_reply() {
        let es: Vec<Entry> = ["user", "assistant", "tool_call", "approval", "tool_result", "assistant"].iter()
            .map(|k| Entry::parse(&format!(r#"{{"kind":"{k}"}}"#)).unwrap()).collect();
        assert_eq!(tail_start(&es, 0), 6);
        assert_eq!(tail_start(&es, 1), 5);
        assert_eq!(tail_start(&es, 2), 1);
        assert_eq!(tail_start(&es, 99), 0);
        assert_eq!(replay(&es, 2, 0).1, 1);
    }

    #[test]
    fn more_takes_the_entries_before_a_seq() {
        let es: Vec<Entry> = ["user", "assistant", "tool_call", "tool_result", "assistant", "user", "assistant"].iter().enumerate()
            .map(|(i, k)| Entry::parse(&format!(r#"{{"kind":"{k}","seq":{}}}"#, i + 1)).unwrap()).collect();
        let seqs = |(sent, omitted): (Vec<Entry>, usize)| (sent.iter().map(|e| e.seq().unwrap()).collect::<Vec<_>>(), omitted);
        // before seq 6, two of them: seq 4 is a tool_result, so back to its assistant (2)
        assert_eq!(seqs(more(&es, 6, 2, 300, 0)), (vec![2, 3, 4, 5], 1));
        // count 0 falls back to the entry cap
        assert_eq!(seqs(more(&es, 6, 0, 1, 0)), (vec![5], 4));
        assert_eq!(seqs(more(&es, 1, 5, 300, 0)), (vec![], 0));
        assert_eq!(seqs(more(&es, 99, 1, 300, 0)), (vec![7], 6));
    }
}

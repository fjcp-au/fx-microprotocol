//! Text formatting in Python's conventions, the house style of the suite's
//! messages and files: error messages quote values the way Python's `repr()`
//! does (`'path'`, `True`, `None`), and some files (the usage log) are the
//! bytes `json.dumps` would produce. The names say which convention each
//! function follows.

use serde_json::Value;

/// Python's `repr()` of a `str`: single quotes unless the text contains a
/// single quote and no double quote; backslash escapes for the usual
/// suspects, `\xNN` / `\uNNNN` for the non-printables.
pub fn repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if is_printable(c) => out.push(c),
            c => {
                let n = c as u32;
                if n < 0x100 {
                    out.push_str(&format!("\\x{n:02x}"));
                } else if n < 0x10000 {
                    out.push_str(&format!("\\u{n:04x}"));
                } else {
                    out.push_str(&format!("\\U{n:08x}"));
                }
            }
        }
    }
    out.push(quote);
    out
}

/// an approximation of Python's `str.isprintable()` per character: control
/// characters, the C1 range, separators other than the plain space, and the
/// unassigned/format code points commonly met are non-printable.
fn is_printable(c: char) -> bool {
    let n = c as u32;
    !(n < 0x20
        || (0x7f..0xa1).contains(&n)
        || n == 0xad
        || (0x2000..=0x200f).contains(&n)
        || (0x2028..=0x202f).contains(&n)
        || (0x205f..=0x206f).contains(&n)
        || n == 0x3000
        || n == 0xfeff
        || (0xd800..=0xdfff).contains(&n)
        || (0xfff0..=0xfffb).contains(&n)
        || (0xe0000..=0xe0fff).contains(&n))
}

/// Python's `repr()` of the value a JSON/TOML document parsed to: dicts as
/// `{'k': v}`, lists as `[a, b]`, `True`/`False`/`None`.
pub fn repr(value: &Value) -> String {
    match value {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) => repr_number(n),
        Value::String(s) => repr_str(s),
        Value::Array(items) => format!("[{}]", items.iter().map(repr).collect::<Vec<_>>().join(", ")),
        Value::Object(map) => format!(
            "{{{}}}",
            map.iter().map(|(k, v)| format!("{}: {}", repr_str(k), repr(v))).collect::<Vec<_>>().join(", ")
        ),
    }
}

fn repr_number(n: &serde_json::Number) -> String {
    if let Some(f) = n.as_f64().filter(|_| n.is_f64()) {
        return repr_float(f);
    }
    n.to_string()
}

/// Python's float repr: shortest round-trip digits, always with a `.0` or an
/// exponent, `inf`/`nan` spelled Python's way.
pub fn repr_float(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let abs = f.abs();
    if abs != 0.0 && !(1e-4..1e16).contains(&abs) {
        // scientific: Python writes 1e+16, 1.5e-05
        let s = format!("{f:e}");
        let (mantissa, exp) = s.split_once('e').unwrap_or((&s, "0"));
        let exp: i32 = exp.parse().unwrap_or(0);
        let sign = if exp < 0 { '-' } else { '+' };
        return format!("{mantissa}e{sign}{:02}", exp.abs());
    }
    let s = format!("{f}");
    if s.contains('.') { s } else { format!("{s}.0") }
}

/// The name Python gives a value's type (`type(x).__name__`) --- for the
/// "must be a string (got int)" family of messages.
pub fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

/// Python truthiness of a JSON value (`bool(x)`).
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// `json.dumps(value)` (no indent): `, ` and `: ` separators, ASCII-only
/// output with `\uXXXX` escapes.
pub fn dumps(value: &Value) -> String {
    let mut out = String::new();
    write_json(&mut out, value, None, 0, true, false);
    out
}

/// `json.dumps(value, indent=2)` --- the conversation file's shape.
pub fn dumps_indent(value: &Value, indent: usize) -> String {
    let mut out = String::new();
    write_json(&mut out, value, Some(indent), 0, true, false);
    out
}

/// `json.dumps(value, indent=2, ensure_ascii=False)` --- the approval gate's
/// `show` detail.
pub fn dumps_indent_unicode(value: &Value, indent: usize) -> String {
    let mut out = String::new();
    write_json(&mut out, value, Some(indent), 0, false, false);
    out
}

/// `json.dumps(value, sort_keys=True)` --- a stable fingerprint.
pub fn dumps_sorted(value: &Value) -> String {
    let mut out = String::new();
    write_json(&mut out, value, None, 0, true, true);
    out
}

fn write_json(out: &mut String, value: &Value, indent: Option<usize>, depth: usize, ascii: bool, sort: bool) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if n.is_f64() {
                let f = n.as_f64().unwrap_or(0.0);
                if f.is_nan() {
                    out.push_str("NaN")
                } else if f.is_infinite() {
                    out.push_str(if f > 0.0 { "Infinity" } else { "-Infinity" })
                } else {
                    out.push_str(&repr_float(f))
                }
            } else {
                out.push_str(&n.to_string())
            }
        }
        Value::String(s) => write_json_str(out, s, ascii),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                    if indent.is_none() {
                        out.push(' ');
                    }
                }
                newline(out, indent, depth + 1);
                write_json(out, item, indent, depth + 1, ascii, sort);
            }
            newline(out, indent, depth);
            out.push(']');
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            if sort {
                entries.sort_by(|a, b| a.0.cmp(b.0));
            }
            for (i, (k, v)) in entries.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                    if indent.is_none() {
                        out.push(' ');
                    }
                }
                newline(out, indent, depth + 1);
                write_json_str(out, k, ascii);
                out.push_str(": ");
                write_json(out, v, indent, depth + 1, ascii, sort);
            }
            newline(out, indent, depth);
            out.push('}');
        }
    }
}

fn newline(out: &mut String, indent: Option<usize>, depth: usize) {
    if let Some(width) = indent {
        out.push('\n');
        out.extend(std::iter::repeat_n(' ', width * depth));
    }
}

fn write_json_str(out: &mut String, s: &str, ascii: bool) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if ascii && (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Python slicing `text[:n]` --- by characters, never mid-codepoint.
pub fn take_chars(text: &str, n: usize) -> &str {
    match text.char_indices().nth(n) {
        Some((byte, _)) => &text[..byte],
        None => text,
    }
}

/// Python `len(text)` --- in characters.
pub fn char_len(text: &str) -> usize {
    text.chars().count()
}

/// Python's `str.splitlines(keepends=True)`: every line boundary Python
/// recognizes (\n, \r, \r\n, \v, \f, \x1c-\x1e, \x85, \u2028, \u2029).
pub fn splitlines_keepends(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut iter = text.char_indices().peekable();
    while let Some((i, c)) = iter.next() {
        let end = match c {
            '\r' => {
                if let Some((j, '\n')) = iter.peek().copied() {
                    iter.next();
                    j + 1
                } else {
                    i + 1
                }
            }
            '\n' | '\u{0b}' | '\u{0c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}' => i + c.len_utf8(),
            _ => continue,
        };
        out.push(&text[start..end]);
        start = end;
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// Python's `str.splitlines()` (line boundaries dropped)
pub fn splitlines(text: &str) -> Vec<&str> {
    splitlines_keepends(text)
        .into_iter()
        .map(|l| l.trim_end_matches(['\n', '\r', '\u{0b}', '\u{0c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}']))
        .collect()
}

/// an OSError the way Python prints it: `[Errno 2] No such file or directory: 'x'`
pub fn oserror(e: &std::io::Error, path: Option<&str>) -> String {
    match e.raw_os_error() {
        Some(code) => {
            let text = std::io::Error::from_raw_os_error(code).to_string();
            let strerror = text.split(" (os error").next().unwrap_or(&text).to_string();
            match path {
                Some(p) => format!("[Errno {code}] {strerror}: {}", repr_str(p)),
                None => format!("[Errno {code}] {strerror}"),
            }
        }
        None => e.to_string(),
    }
}

/// the strerror text alone (Python's `e.strerror`)
pub fn strerror(e: &std::io::Error) -> String {
    let text = e.to_string();
    text.split(" (os error").next().unwrap_or(&text).to_string()
}

/// Python's `str(x)` of a parsed YAML/JSON value.
pub fn py_str(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => repr(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn repr_matches_python() {
        assert_eq!(repr_str("abc"), "'abc'");
        assert_eq!(repr_str("it's"), "\"it's\"");
        assert_eq!(repr_str("a'b\"c"), "'a\\'b\"c'");
        assert_eq!(repr_str("a\nb\\"), "'a\\nb\\\\'");
        assert_eq!(repr_str("\x07"), "'\\x07'");
        assert_eq!(repr_str("é✨"), "'é✨'");
        assert_eq!(repr(&json!({"action": "allow", "port": 80, "x": true, "n": null})),
                   "{'action': 'allow', 'port': 80, 'x': True, 'n': None}");
        assert_eq!(repr(&json!([1.0, "a"])), "[1.0, 'a']");
    }

    #[test]
    fn dumps_matches_python() {
        let v = json!({"a": [1, 2], "b": "é", "c": {}, "d": []});
        assert_eq!(dumps(&v), r#"{"a": [1, 2], "b": "\u00e9", "c": {}, "d": []}"#);
        assert_eq!(dumps_indent(&v, 2), "{\n  \"a\": [\n    1,\n    2\n  ],\n  \"b\": \"\\u00e9\",\n  \"c\": {},\n  \"d\": []\n}");
        assert_eq!(dumps(&json!("✨")), "\"\\u2728\"");
        assert_eq!(dumps(&json!("😀")), "\"\\ud83d\\ude00\"");
        assert_eq!(dumps(&json!(262.0)), "262.0");
        assert_eq!(dumps_sorted(&json!({"b": 1, "a": 2})), r#"{"a": 2, "b": 1}"#);
    }

    #[test]
    fn lines() {
        assert_eq!(splitlines_keepends("a\nb\r\nc\rd"), ["a\n", "b\r\n", "c\r", "d"]);
        assert_eq!(splitlines("a\n\nb\n"), ["a", "", "b"]);
        assert!(splitlines("").is_empty());
        assert_eq!(oserror(&std::io::Error::from_raw_os_error(2), Some("x")), "[Errno 2] No such file or directory: 'x'");
    }

    #[test]
    fn floats() {
        assert_eq!(repr_float(0.5), "0.5");
        assert_eq!(repr_float(1e16), "1e+16");
        assert_eq!(repr_float(1.5e-5), "1.5e-05");
        assert_eq!(repr_float(3.0), "3.0");
    }
}

//! The tool-request vocabulary both packages share: the runner protocol
//! version, the default page, and the untyped-argument readers.

use serde_json::{Map, Value};

use microprotocol_util::pyfmt::repr_str;

/// the runner protocol version: `{"protocol": 1, "tool": ..., "args": ...}`
pub const PROTOCOL: i64 = 1;

/// the fetch-url/read-file default page, harness and tools alike
pub const READ_FILE_PAGE: i64 = 500;

/// the wire value for `key`, or None when absent/empty/null (Python's
/// `arg(args, key)` falls back to its default exactly then).
pub fn arg<'a>(args: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    match args.get(key) {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.is_empty() => None,
        Some(v) => Some(v),
    }
}

/// the wire value as text (`str(value)` for non-strings), "" when absent.
pub fn arg_str(args: &Map<String, Value>, key: &str) -> String {
    match arg(args, key) {
        None => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => microprotocol_util::pyfmt::py_str(other),
    }
}

/// `bool(args.get(key))`
pub fn flag(args: &Map<String, Value>, key: &str) -> bool {
    args.get(key).map(microprotocol_util::pyfmt::truthy).unwrap_or(false)
}

/// `int(arg(args, key) or default)`: junk is an error in Python's words.
pub fn int_arg(args: &Map<String, Value>, key: &str, default: i64) -> Result<i64, String> {
    let Some(value) = arg(args, key) else { return Ok(default) };
    if !microprotocol_util::pyfmt::truthy(value) {
        return Ok(default);
    }
    to_int(value)
}

/// Python's `int(value)` for a JSON value.
pub fn to_int(value: &Value) -> Result<i64, String> {
    match value {
        Value::Bool(b) => Ok(i64::from(*b)),
        Value::Number(n) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f.trunc() as i64))
            .ok_or_else(|| format!("cannot convert {n} to int")),
        Value::String(s) => s
            .trim()
            .replace('_', "")
            .parse::<i64>()
            .map_err(|_| format!("invalid literal for int() with base 10: {}", repr_str(s))),
        Value::Null => Err("int() argument must be a string, a bytes-like object or a real number, not 'NoneType'".into()),
        Value::Array(_) => Err("int() argument must be a string, a bytes-like object or a real number, not 'list'".into()),
        Value::Object(_) => Err("int() argument must be a string, a bytes-like object or a real number, not 'dict'".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn readers() {
        let a = json!({"s": "", "n": 0, "x": "12", "f": 3.7, "bad": "abc", "t": true});
        let a = a.as_object().unwrap();
        assert!(arg(a, "s").is_none());
        assert_eq!(int_arg(a, "n", 5).unwrap(), 5);
        assert_eq!(int_arg(a, "x", 5).unwrap(), 12);
        assert_eq!(int_arg(a, "f", 5).unwrap(), 3);
        assert_eq!(int_arg(a, "missing", 5).unwrap(), 5);
        assert_eq!(int_arg(a, "bad", 5).unwrap_err(), "invalid literal for int() with base 10: 'abc'");
        assert!(flag(a, "t"));
        assert!(!flag(a, "n"));
    }
}

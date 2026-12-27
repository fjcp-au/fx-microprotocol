//! The session log's events, as lines of the suite's plain logs.
//!
//! - **A line:** `event: <kind> <fields as compact JSON>`, written through `tracing`: the program's log layer (`microprotocol-log`) gives it the time, level, pid and agent
//! - **No file of its own:** there is no YAML any more; an event with no log layer installed goes nowhere
//! - **No contents:** a caller passes sizes, ids and hashes, never what a human typed or a model said (they are in the conversation), and never a turn's context, which holds the place line
//! - **A request** leaves one debug line: [`log_request`]
//! - **Kept as no-ops:** [`set_log_file`], [`session_log_file`] and [`check_log`] stay for callers that still name a file; they go at the next major

use std::path::PathBuf;
use std::sync::Mutex;

use crate::pyfmt::dumps_sorted;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

/// the target of an event's line; the log layer drops the crate, so the line says `sessionlog`
const TARGET: &str = "microprotocol_util::sessionlog";

/// how many hex digits of a hash a request line carries
pub const HASH_DIGITS: usize = 12;

/// deprecated: the first document of a session log, which is no longer written; kept, unchanged, until the next major
#[deprecated(note = "the session log is lines of the plain logs now; there is no header")]
pub const HEADER: &str = "---\nformat: mica-session-log\nversion: 1\n";

/// a line's level: routine events are info, problems warning or error, the rest debug
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Trace,
    Debug,
    Info,
    Warning,
    Error,
}

/// the pinned path, kept only so a program that still hands it to a core gets the same answer
static PINNED: Mutex<Option<PathBuf>> = Mutex::new(None);

/// deprecated, and no longer logs to a file: remembers the path for [`session_log_file`]
#[deprecated(note = "the session log is lines of the plain logs now; nothing is written to this file")]
pub fn set_log_file(path: Option<PathBuf>) {
    *PINNED.lock().unwrap_or_else(|e| e.into_inner()) = path;
}

/// deprecated: the path last given to [`set_log_file`], or `session-log.yaml` in the state dir; nothing is written to it
#[deprecated(note = "the session log is lines of the plain logs now; nothing is written to this file")]
pub fn session_log_file() -> PathBuf {
    PINNED.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| crate::state_dir().join("session-log.yaml"))
}

/// deprecated: a session log is no longer a file, so there is nothing to find
#[deprecated(note = "the session log is lines of the plain logs now; there is no file to check")]
pub fn check_log(_path: &std::path::Path) -> Vec<crate::datacheck::DataFinding> {
    Vec::new()
}

/// log one event at debug: `event: <kind> <fields as compact JSON>`; true when a log layer wants it
pub fn log(kind: &str, fields: Value) -> bool {
    log_at(Level::Debug, kind, fields)
}

/// log one event at `level`; true when a log layer wants it
pub fn log_at(level: Level, kind: &str, fields: Value) -> bool {
    macro_rules! emit {
        ($level:expr) => {{
            if tracing::enabled!(target: TARGET, $level) {
                tracing::event!(target: TARGET, $level, "event: {} {}", kind, compact(fields));
                true
            } else {
                false
            }
        }};
    }
    match level {
        Level::Trace => emit!(tracing::Level::TRACE),
        Level::Debug => emit!(tracing::Level::DEBUG),
        Level::Info => emit!(tracing::Level::INFO),
        Level::Warning => emit!(tracing::Level::WARN),
        Level::Error => emit!(tracing::Level::ERROR),
    }
}

/// the fields as one line of compact JSON: an object as it is, nothing as `{}`, anything else under `value`
fn compact(fields: Value) -> String {
    let object = match fields {
        Value::Object(map) => map,
        Value::Null => Map::new(),
        other => Map::from_iter([("value".to_string(), other)]),
    };
    Value::Object(object).to_string()
}

/// log what a request is, at debug: the model, the message count, the bytes, and short hashes of `system` and `tools`
///
/// - the body itself is never logged: its messages carry the place line
/// - the hashes show a changed prompt, so a broken prompt cache can be traced
pub fn log_request(body: &Value) -> bool {
    // the summary serializes and hashes the body: never for a line that is dropped
    if !tracing::enabled!(target: TARGET, tracing::Level::DEBUG) {
        return false;
    }
    log("request", request_summary(body))
}

/// the fields of a request's line (see [`log_request`])
///
/// - `system` hashes the top-level `system`, or, with none, the leading `system` and `developer` messages (chat completions)
pub fn request_summary(body: &Value) -> Value {
    let mut out = Map::new();
    if let Some(model) = body.get("model").and_then(Value::as_str) {
        out.insert("model".into(), json!(model));
    }
    let messages = body.get("messages").and_then(Value::as_array).map_or(0, Vec::len);
    out.insert("messages".into(), json!(messages));
    out.insert("bytes".into(), json!(body.to_string().len()));
    if let Some(value) = body.get("system").filter(|v| !v.is_null()) {
        out.insert("system".into(), json!(short_hash(&dumps_sorted(value))));
    } else if let Some(value) = leading_system_messages(body) {
        out.insert("system".into(), json!(short_hash(&dumps_sorted(&value))));
    }
    if let Some(value) = body.get("tools").filter(|v| !v.is_null()) {
        out.insert("tools".into(), json!(short_hash(&dumps_sorted(value))));
    }
    Value::Object(out)
}

/// the leading `system` and `developer` messages of a chat-completions body, where that API carries the prompt
fn leading_system_messages(body: &Value) -> Option<Value> {
    let messages = body.get("messages")?.as_array()?;
    let leading: Vec<Value> = messages
        .iter()
        .take_while(|m| matches!(m.get("role").and_then(Value::as_str), Some("system" | "developer")))
        .cloned()
        .collect();
    (!leading.is_empty()).then_some(Value::Array(leading))
}

/// the first [`HASH_DIGITS`] hex digits of the sha-256 of `text`
pub fn short_hash(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    let mut hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    hex.truncate(HASH_DIGITS);
    hex
}

#[cfg(test)]
mod tests;

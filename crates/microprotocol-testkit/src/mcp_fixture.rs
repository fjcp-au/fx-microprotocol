//! A fixture MCP server over stdio (docs/mcp-client.md): newline-delimited
//! JSON-RPC on stdin and stdout, logs on stderr, for the tests of an MCP
//! client (the toolbox's) and of the harness's end-to-end run.
//!
//! - **the process:** the `mcp-fixture-server` binary of this crate
//!   (`cargo build -p microprotocol-testkit --bin mcp-fixture-server`; in this
//!   crate's own integration tests, `env!("CARGO_BIN_EXE_mcp-fixture-server")`).
//!   It ends at EOF on stdin
//! - **the protocol:** `--spec 2025-11-25` (the default: `initialize`,
//!   `notifications/initialized`, `tools/list`, `tools/call`, `ping`; and
//!   `notifications/tools/list_changed` after the `add_tool` tool, to every
//!   client) or `--spec 2026-07-28`, checked against the spec text of that
//!   revision (modelcontextprotocol.io/specification/2026-07-28):
//!   - no `initialize` and no `ping` (`-32601`); `server/discover`,
//!     `tools/list`, `tools/call` and `subscriptions/listen`
//!   - every request carries `_meta` with `io.modelcontextprotocol/protocolVersion`
//!     and `io.modelcontextprotocol/clientCapabilities`, else `-32602`; a version
//!     other than `2026-07-28` is `-32022` with `data.supported` and
//!     `data.requested`
//!   - every result has `resultType: "complete"` and the server's name in
//!     `_meta["io.modelcontextprotocol/serverInfo"]`; `server/discover` and
//!     `tools/list` results also carry `ttlMs` and `cacheScope: "public"`
//!   - `notifications/tools/list_changed` only to a `subscriptions/listen` that
//!     asked for `toolsListChanged`, after its `notifications/subscriptions/acknowledged`,
//!     and tagged with `io.modelcontextprotocol/subscriptionId`
//! - **the tools** ([`TOOL_NAMES`]): `add`, `audio`, `big`, `crash`, `echo`,
//!   `env`, `fail`, `image`, `slow`, `stderr`, `add_tool`, `weird.name`, and
//!   one whose name is over the 53-character budget
//! - **the flags:** `--spec V`, `--delay-ms N` (before the first reply),
//!   `--hang` (never answer anything), `--reverse` (list the tools in
//!   reverse name order, to check a client sorts), `--die-after N` (exit
//!   after N requests, to test restarts), `--ignore-eof` (keep running after
//!   stdin closes, until signalled: a client's shutdown then escalates to
//!   SIGTERM) and `--ignore-sigterm` (also ignore SIGTERM, so only SIGKILL
//!   ends it; the binary sets it, a `serve` call in a test does not)

use std::collections::HashSet;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

/// the spec revisions the server can speak
pub const SPEC_2025: &str = "2025-11-25";
pub const SPEC_2026: &str = "2026-07-28";

/// the name of the tool whose listed name, with a server named `fixture`, is
/// over `microprotocol_util::mcp_names::NAME_BUDGET`
pub const LONG_TOOL: &str = "a_tool_with_a_name_so_long_that_it_cannot_fit_any_budget";

/// the tools the server lists, in name order, before `add_tool` adds more
pub const TOOL_NAMES: [&str; 12] =
    ["a_tool_with_a_name_so_long_that_it_cannot_fit_any_budget", "add", "add_tool", "audio", "big", "crash", "echo", "env", "fail", "image", "slow", "stderr"];

/// the `weird.name` tool's name: not a legal listed name until sanitized
pub const WEIRD_TOOL: &str = "weird.name";

/// a 1x1 transparent PNG, base64
pub const PNG_1X1: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub spec: String,
    pub delay_ms: u64,
    pub hang: bool,
    pub reverse: bool,
    pub die_after: Option<u64>,
    pub ignore_eof: bool,
    pub ignore_sigterm: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { spec: SPEC_2025.into(), delay_ms: 0, hang: false, reverse: false, die_after: None, ignore_eof: false, ignore_sigterm: false }
    }
}

impl Options {
    /// the options of a command line (without the program name)
    pub fn from_args(args: &[String]) -> Result<Options, String> {
        let mut out = Options::default();
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            let mut value = |name: &str| it.next().cloned().ok_or(format!("{name} takes a value"));
            match arg.as_str() {
                "--spec" => {
                    out.spec = value("--spec")?;
                    if out.spec != SPEC_2025 && out.spec != SPEC_2026 {
                        return Err(format!("--spec is {SPEC_2025} or {SPEC_2026}"));
                    }
                }
                "--delay-ms" => out.delay_ms = value("--delay-ms")?.parse().map_err(|_| "--delay-ms takes a number".to_string())?,
                "--die-after" => out.die_after = Some(value("--die-after")?.parse().map_err(|_| "--die-after takes a number".to_string())?),
                "--hang" => out.hang = true,
                "--reverse" => out.reverse = true,
                "--ignore-eof" => out.ignore_eof = true,
                "--ignore-sigterm" => out.ignore_sigterm = true,
                other => return Err(format!("unknown argument {other}")),
            }
        }
        Ok(out)
    }

    /// the command line that gives these options
    pub fn to_args(&self) -> Vec<String> {
        let mut args = vec!["--spec".to_string(), self.spec.clone()];
        if self.delay_ms > 0 {
            args.extend(["--delay-ms".to_string(), self.delay_ms.to_string()]);
        }
        if let Some(n) = self.die_after {
            args.extend(["--die-after".to_string(), n.to_string()]);
        }
        if self.hang {
            args.push("--hang".into());
        }
        if self.reverse {
            args.push("--reverse".into());
        }
        if self.ignore_eof {
            args.push("--ignore-eof".into());
        }
        if self.ignore_sigterm {
            args.push("--ignore-sigterm".into());
        }
        args
    }
}

/// a tool definition of the fixed set
fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {"type": "object", "properties": properties, "required": required},
    })
}

/// the fixed tools, in name order
pub fn fixed_tools() -> Vec<Value> {
    let mut tools = vec![
        tool(LONG_TOOL, "a tool whose listed name is over budget", json!({}), &[]),
        tool("add", "adds two numbers", json!({"a": {"type": "number"}, "b": {"type": "number"}}), &["a", "b"]),
        tool("add_tool", "adds a tool to the list and announces it", json!({"name": {"type": "string"}}), &["name"]),
        tool("audio", "returns an audio block, which a client does not show", json!({}), &[]),
        tool("big", "returns that many characters", json!({"bytes": {"type": "integer"}}), &["bytes"]),
        tool("crash", "ends the server's process at once", json!({}), &[]),
        tool("echo", "returns its text", json!({"text": {"type": "string"}}), &["text"]),
        tool("env", "returns the value of an environment variable of the server", json!({"name": {"type": "string"}}), &["name"]),
        tool("fail", "returns an error result", json!({}), &[]),
        tool("image", "returns text and a 1x1 image", json!({}), &[]),
        tool("slow", "waits that many milliseconds, unless cancelled", json!({"ms": {"type": "integer"}}), &["ms"]),
        tool("stderr", "writes its text to the server's stderr", json!({"text": {"type": "string"}}), &["text"]),
    ];
    tools.push(tool(WEIRD_TOOL, "a name with a dot", json!({}), &[]));
    tools.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    // the annotations a gate shows
    for t in &mut tools {
        let read_only = matches!(t["name"].as_str(), Some("add" | "echo" | "env"));
        t["annotations"] = json!({"readOnlyHint": read_only, "destructiveHint": !read_only});
    }
    tools
}

/// where the server writes its lines
type Out = Arc<Mutex<Box<dyn Write + Send>>>;

/// the `_meta` keys of the 2026-07-28 revision
const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const META_CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
const META_SERVER_INFO: &str = "io.modelcontextprotocol/serverInfo";
const META_SUBSCRIPTION: &str = "io.modelcontextprotocol/subscriptionId";

/// the requests a 2026-07-28 server answers
const MODERN_METHODS: [&str; 4] = ["server/discover", "tools/list", "tools/call", "subscriptions/listen"];

/// an open `subscriptions/listen` (2026-07-28)
struct Subscription {
    /// the request's id, which tags every notification on the stream
    id: Value,
    tools_list_changed: bool,
}

struct State {
    opts: Options,
    extra: Mutex<Vec<Value>>,
    cancelled: Mutex<HashSet<String>>,
    subscriptions: Mutex<Vec<Subscription>>,
    requests: AtomicU64,
    out: Out,
}

impl State {
    fn send(&self, message: &Value) {
        let mut out = self.out.lock().unwrap_or_else(|e| e.into_inner());
        let _ = writeln!(out, "{message}");
        let _ = out.flush();
    }

    fn modern(&self) -> bool {
        self.opts.spec == SPEC_2026
    }

    /// a result; on a 2026-07-28 server it gets `resultType` and the server's
    /// name in `_meta`, as every result of that revision does
    fn reply(&self, id: &Value, mut result: Value) {
        if self.modern() {
            if let Some(object) = result.as_object_mut() {
                object.entry("resultType").or_insert(json!("complete"));
                let meta = object.entry("_meta").or_insert_with(|| json!({}));
                meta[META_SERVER_INFO] = json!({"name": "fixture", "version": "1.0.0"});
            }
        }
        self.send(&json!({"jsonrpc": "2.0", "id": id, "result": result}));
    }

    fn error(&self, id: &Value, code: i64, message: &str) {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}));
    }

    fn error_with_data(&self, id: &Value, code: i64, message: &str, data: Value) {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message, "data": data}}));
    }

    /// the tool list changed: a 2025-11-25 server tells its client; a
    /// 2026-07-28 server tells only the open streams that asked for it
    fn tools_list_changed(&self) {
        if !self.modern() {
            self.send(&json!({"jsonrpc": "2.0", "method": "notifications/tools/list_changed"}));
            return;
        }
        for sub in self.subscriptions.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|s| s.tools_list_changed) {
            self.send(&json!({
                "jsonrpc": "2.0",
                "method": "notifications/tools/list_changed",
                "params": {"_meta": {META_SUBSCRIPTION: sub.id}},
            }));
        }
    }

    /// a `subscriptions/listen`: the acknowledgment first, naming what the
    /// server honours (it has tools and nothing else), then the stream stays
    /// open with no response
    fn listen(&self, id: &Value, params: &Value) {
        let wants = params.pointer("/notifications/toolsListChanged").and_then(Value::as_bool).unwrap_or(false);
        self.subscriptions.lock().unwrap_or_else(|e| e.into_inner()).push(Subscription { id: id.clone(), tools_list_changed: wants });
        let honoured = if wants { json!({"toolsListChanged": true}) } else { json!({}) };
        self.send(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/subscriptions/acknowledged",
            "params": {"_meta": {META_SUBSCRIPTION: id}, "notifications": honoured},
        }));
    }

    fn tools(&self) -> Vec<Value> {
        let mut tools = fixed_tools();
        tools.extend(self.extra.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned());
        tools.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        if self.opts.reverse {
            tools.reverse();
        }
        tools
    }
}

fn text(s: impl Into<String>) -> Value {
    json!({"type": "text", "text": s.into()})
}

/// the result of a `tools/call`, or None for no answer (a cancelled call)
fn call(state: &State, id: &Value, name: &str, args: &Value) -> Option<Value> {
    let result = |parts: Vec<Value>, is_error: bool| Some(json!({"content": parts, "isError": is_error}));
    let arg_str = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let arg_i64 = |k: &str| args.get(k).and_then(Value::as_i64).unwrap_or(0);
    match name {
        "echo" => result(vec![text(arg_str("text"))], false),
        "add" => {
            let (a, b) = (args.get("a").and_then(Value::as_f64), args.get("b").and_then(Value::as_f64));
            match (a, b) {
                (Some(a), Some(b)) => result(vec![text(format!("{}", a + b))], false),
                _ => result(vec![text("add takes numbers a and b")], true),
            }
        }
        "fail" => result(vec![text("the fixture failed on purpose")], true),
        "image" => result(vec![text("an image follows"), json!({"type": "image", "data": PNG_1X1, "mimeType": "image/png"})], false),
        "audio" => result(vec![text("audio follows"), json!({"type": "audio", "data": "AAAA", "mimeType": "audio/wav"})], false),
        "big" => result(vec![text("x".repeat(arg_i64("bytes").max(0) as usize))], false),
        "env" => {
            let value = std::env::var(arg_str("name")).unwrap_or_else(|_| "<unset>".into());
            result(vec![text(value)], false)
        }
        "stderr" => {
            eprintln!("{}", arg_str("text"));
            result(vec![text("written")], false)
        }
        "crash" => std::process::exit(3),
        "add_tool" => {
            let new = arg_str("name");
            state.extra.lock().unwrap_or_else(|e| e.into_inner()).push(tool(&new, "added at run time", json!({}), &[]));
            // the result first, then the notice, as a server that adds one would
            state.reply(id, json!({"content": [text(format!("added {new}"))], "isError": false}));
            state.tools_list_changed();
            None
        }
        "slow" => {
            let mut left = arg_i64("ms").max(0);
            let key = id.to_string();
            while left > 0 {
                if state.cancelled.lock().unwrap_or_else(|e| e.into_inner()).contains(&key) {
                    return None;
                }
                let step = left.min(10);
                std::thread::sleep(Duration::from_millis(step as u64));
                left -= step;
            }
            result(vec![text(format!("slept {} ms", arg_i64("ms")))], false)
        }
        name if name == LONG_TOOL || name == WEIRD_TOOL || state.tools().iter().any(|t| t["name"] == name) => {
            result(vec![text(format!("ran {name}"))], false)
        }
        _ => {
            state.error(id, -32602, &format!("unknown tool: {name}"));
            None
        }
    }
}

/// one request or notification
fn handle(state: &Arc<State>, message: Value, workers: &Mutex<Vec<std::thread::JoinHandle<()>>>) {
    let method = message.get("method").and_then(Value::as_str).unwrap_or("").to_string();
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let Some(id) = message.get("id").cloned() else {
        // a notification: only a cancel matters, of a call or of a stream
        if method == "notifications/cancelled" {
            if let Some(request) = params.get("requestId") {
                state.cancelled.lock().unwrap_or_else(|e| e.into_inner()).insert(request.to_string());
                state.subscriptions.lock().unwrap_or_else(|e| e.into_inner()).retain(|s| s.id != *request);
            }
        }
        return;
    };
    let seen = state.requests.fetch_add(1, Ordering::SeqCst) + 1;
    dispatch(state, &id, &method, params, workers);
    if state.opts.die_after.is_some_and(|n| seen >= n) {
        // let the answers out first
        std::thread::sleep(Duration::from_millis(50));
        std::process::exit(4);
    }
}

/// the per-request `_meta` of a 2026-07-28 request, checked: the code, the
/// message and the data of the error it earns, if any
fn check_meta(params: &Value) -> Result<(), (i64, String, Option<Value>)> {
    let invalid = |what: &str| Err((-32602, format!("invalid params: {what}"), None));
    let Some(meta) = params.get("_meta").and_then(Value::as_object) else {
        return invalid("_meta is required");
    };
    let Some(version) = meta.get(META_VERSION).and_then(Value::as_str) else {
        return invalid(&format!("_meta.{META_VERSION} is required"));
    };
    if !meta.get(META_CAPABILITIES).is_some_and(Value::is_object) {
        return invalid(&format!("_meta.{META_CAPABILITIES} is required"));
    }
    if version != SPEC_2026 {
        return Err((-32022, "Unsupported protocol version".into(), Some(json!({"supported": [SPEC_2026], "requested": version}))));
    }
    Ok(())
}

/// answer one request
fn dispatch(state: &Arc<State>, id: &Value, method: &str, params: Value, workers: &Mutex<Vec<std::thread::JoinHandle<()>>>) {
    let id = id.clone();
    let new_spec = state.modern();
    if new_spec {
        if !MODERN_METHODS.contains(&method) {
            // `initialize` and `ping` are gone; a legacy client's error names what is spoken
            let note = if method == "initialize" { format!("; this server speaks {SPEC_2026}, with no initialize") } else { String::new() };
            state.error(&id, -32601, &format!("method not found: {method}{note}"));
            return;
        }
        if let Err((code, message, data)) = check_meta(&params) {
            match data {
                Some(data) => state.error_with_data(&id, code, &message, data),
                None => state.error(&id, code, &message),
            }
            return;
        }
    }
    match method {
        "ping" if !new_spec => state.reply(&id, json!({})),
        "initialize" if !new_spec => state.reply(&id, json!({
            "protocolVersion": SPEC_2025,
            "capabilities": {"tools": {"listChanged": true}},
            "serverInfo": {"name": "fixture", "version": "1.0.0"},
        })),
        "server/discover" if new_spec => state.reply(&id, json!({
            "supportedVersions": [SPEC_2026],
            "capabilities": {"tools": {"listChanged": true}},
            "ttlMs": 60_000,
            "cacheScope": "public",
        })),
        "subscriptions/listen" if new_spec => state.listen(&id, &params),
        "tools/list" => {
            let mut result = json!({"tools": state.tools()});
            if new_spec {
                result["ttlMs"] = json!(60_000);
                result["cacheScope"] = json!("public");
            }
            state.reply(&id, result);
        }
        "tools/call" => {
            // each call on its own thread, so a `slow` call can be cancelled
            let state2 = Arc::clone(state);
            let handle = std::thread::spawn(move || {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                let args = params.get("arguments").cloned().unwrap_or(Value::Null);
                if let Some(result) = call(&state2, &id, &name, &args) {
                    state2.reply(&id, result);
                }
            });
            workers.lock().unwrap_or_else(|e| e.into_inner()).push(handle);
        }
        _ => state.error(&id, -32601, &format!("method not found: {method}")),
    }
}

/// serve until `input` ends; every reply goes to `output`
pub fn serve(opts: Options, input: impl BufRead, output: impl Write + Send + 'static) {
    if opts.delay_ms > 0 {
        std::thread::sleep(Duration::from_millis(opts.delay_ms));
    }
    let (hang, ignore_eof) = (opts.hang, opts.ignore_eof);
    let state = Arc::new(State {
        opts,
        extra: Mutex::new(Vec::new()),
        cancelled: Mutex::new(HashSet::new()),
        subscriptions: Mutex::new(Vec::new()),
        requests: AtomicU64::new(0),
        out: Arc::new(Mutex::new(Box::new(output))),
    });
    let workers = Mutex::new(Vec::new());
    for line in input.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() || hang {
            continue;
        }
        match serde_json::from_str::<Value>(&line) {
            Ok(message) => handle(&state, message, &workers),
            Err(e) => state.send(&json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("parse error: {e}")}})),
        }
    }
    for worker in workers.into_inner().unwrap_or_default() {
        let _ = worker.join();
    }
    // a server that does not take the end of its input as its cue: only a signal ends it
    if ignore_eof {
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a writer a test can read back
    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<u8>>>);

    impl Write for Sink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn run(opts: Options, lines: &[Value]) -> Vec<Value> {
        let input: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let sink = Sink::default();
        serve(opts, std::io::Cursor::new(input), sink.clone());
        let text = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn req(id: i64, method: &str, params: Value) -> Value {
        json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
    }

    fn modern() -> Options {
        Options { spec: SPEC_2026.into(), ..Options::default() }
    }

    /// the `_meta` a 2026-07-28 client sends on every request
    fn meta() -> Value {
        json!({META_VERSION: SPEC_2026, "io.modelcontextprotocol/clientInfo": {"name": "test", "version": "0"}, META_CAPABILITIES: {}})
    }

    /// a 2026-07-28 request: the params, with the per-request `_meta`
    fn mreq(id: i64, method: &str, mut params: Value) -> Value {
        params["_meta"] = meta();
        req(id, method, params)
    }

    fn by_id(out: &[Value], id: i64) -> Value {
        out.iter().find(|m| m["id"] == id).unwrap_or_else(|| panic!("no answer to {id}: {out:?}")).clone()
    }

    #[test]
    fn the_fixed_tools_are_in_name_order_and_the_constants_agree() {
        let names: Vec<String> = fixed_tools().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
        for known in TOOL_NAMES.iter().chain([&WEIRD_TOOL]) {
            assert!(names.iter().any(|n| n == *known), "{known}");
        }
        assert_eq!(names.len(), TOOL_NAMES.len() + 1);
        let long = microprotocol_util_budget_check();
        assert!(long, "the long tool is over the budget with server name fixture");
    }

    /// `fixture__LONG_TOOL` against the 53-character budget (the util crate is
    /// not a dependency of this one, so the number is spelled out)
    fn microprotocol_util_budget_check() -> bool {
        format!("fixture__{LONG_TOOL}").len() > 53 && format!("fixture__{WEIRD_TOOL}").len() <= 53
    }

    #[test]
    fn the_options_round_trip_through_a_command_line() {
        let opts = Options { spec: SPEC_2026.into(), delay_ms: 5, hang: true, reverse: true, die_after: Some(2), ignore_eof: true, ignore_sigterm: true };
        assert_eq!(Options::from_args(&opts.to_args()).unwrap(), opts);
        assert_eq!(Options::from_args(&[]).unwrap(), Options::default());
        assert!(Options::from_args(&["--spec".into(), "1999".into()]).is_err());
        assert!(Options::from_args(&["--bogus".into()]).is_err());
        assert!(Options::from_args(&["--delay-ms".into()]).is_err());
    }

    #[test]
    fn the_2025_handshake_lists_and_calls() {
        let out = run(Options::default(), &[
            req(1, "initialize", json!({"protocolVersion": SPEC_2025, "capabilities": {}})),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            req(2, "tools/list", json!({})),
            req(3, "tools/call", json!({"name": "echo", "arguments": {"text": "hi"}})),
            req(4, "server/discover", json!({})),
            req(5, "ping", json!({})),
        ]);
        let by_id = |id: i64| out.iter().find(|m| m["id"] == id).unwrap_or_else(|| panic!("no answer to {id}: {out:?}")).clone();
        assert_eq!(by_id(1)["result"]["protocolVersion"], SPEC_2025);
        assert_eq!(by_id(1)["result"]["capabilities"]["tools"]["listChanged"], true);
        let tools = by_id(2)["result"]["tools"].as_array().unwrap().clone();
        assert_eq!(tools.len(), TOOL_NAMES.len() + 1);
        assert!(by_id(2)["result"].get("ttlMs").is_none());
        assert_eq!(by_id(3)["result"], json!({"content": [{"type": "text", "text": "hi"}], "isError": false}));
        assert_eq!(by_id(4)["error"]["code"], -32601, "a 2025 server has no discover: a client falls back");
        assert!(by_id(2)["result"].get("resultType").is_none() && by_id(2)["result"].get("_meta").is_none(), "the old revision's results are as they were");
        assert_eq!(by_id(5)["result"], json!({}));
    }

    #[test]
    fn the_2026_server_discovers_and_has_no_initialize_and_no_ping() {
        let out = run(modern(), &[
            mreq(1, "server/discover", json!({})),
            req(2, "initialize", json!({})),
            mreq(3, "tools/list", json!({})),
            mreq(4, "ping", json!({})),
        ]);
        let discover = by_id(&out, 1)["result"].clone();
        assert_eq!(discover["supportedVersions"], json!([SPEC_2026]));
        assert_eq!(discover["resultType"], "complete");
        assert_eq!(discover["_meta"][META_SERVER_INFO]["name"], "fixture");
        assert!(discover.get("serverInfo").is_none(), "serverInfo belongs in _meta: {discover}");
        assert!(discover["ttlMs"].is_u64());
        assert_eq!(discover["cacheScope"], "public");
        let initialize = by_id(&out, 2)["error"].clone();
        assert_eq!(initialize["code"], -32601);
        assert!(initialize["message"].as_str().unwrap().contains(SPEC_2026), "a legacy client is told what is spoken: {initialize}");
        let list = by_id(&out, 3)["result"].clone();
        assert!(list["ttlMs"].is_u64() && list["resultType"] == "complete" && list["_meta"][META_SERVER_INFO].is_object());
        assert_eq!(list["cacheScope"], "public", "the scope is public or private");
        assert_eq!(by_id(&out, 4)["error"]["code"], -32601, "ping is removed in 2026-07-28");
    }

    #[test]
    fn every_2026_result_has_a_result_type_and_the_server_info() {
        let out = run(modern(), &[mreq(1, "tools/call", json!({"name": "echo", "arguments": {"text": "hi"}}))]);
        let result = by_id(&out, 1)["result"].clone();
        assert_eq!(result["resultType"], "complete");
        assert_eq!(result["content"][0]["text"], "hi");
        assert!(result["_meta"][META_SERVER_INFO].is_object());
        assert!(result.get("ttlMs").is_none(), "a call result is not cacheable");
    }

    #[test]
    fn a_2026_request_without_its_meta_is_invalid_params() {
        let no_meta = req(1, "tools/list", json!({}));
        let no_version = req(2, "tools/list", json!({"_meta": {META_CAPABILITIES: {}}}));
        let no_capabilities = req(3, "tools/list", json!({"_meta": {META_VERSION: SPEC_2026}}));
        let no_params = json!({"jsonrpc": "2.0", "id": 4, "method": "server/discover"});
        let out = run(modern(), &[no_meta, no_version, no_capabilities, no_params, mreq(5, "tools/list", json!({}))]);
        for id in 1..=4 {
            assert_eq!(by_id(&out, id)["error"]["code"], -32602, "{id}");
        }
        assert!(by_id(&out, 5)["result"].is_object(), "a client without clientInfo is fine: it is optional");
        let bare = run(modern(), &[req(1, "tools/list", json!({"_meta": {META_VERSION: SPEC_2026, META_CAPABILITIES: {}}}))]);
        assert!(by_id(&bare, 1)["result"].is_object());
    }

    #[test]
    fn an_unknown_version_is_32022_with_the_supported_and_requested_versions() {
        let params = json!({"_meta": {META_VERSION: "1900-01-01", META_CAPABILITIES: {}}});
        let out = run(modern(), &[req(1, "server/discover", params.clone()), req(2, "tools/call", params)]);
        for id in [1, 2] {
            let error = by_id(&out, id)["error"].clone();
            assert_eq!(error["code"], -32022);
            assert_eq!(error["data"], json!({"supported": [SPEC_2026], "requested": "1900-01-01"}));
        }
        // a 2025 server is not a 2026 one: the version in `_meta` is not checked there
        let old = run(Options::default(), &[req(1, "tools/list", params_of_version("1900-01-01"))]);
        assert!(by_id(&old, 1)["result"].is_object());
    }

    fn params_of_version(version: &str) -> Value {
        json!({"_meta": {META_VERSION: version, META_CAPABILITIES: {}}})
    }

    #[test]
    fn a_2026_server_sends_list_changed_only_to_a_stream_that_asked() {
        let add = |id| mreq(id, "tools/call", json!({"name": "add_tool", "arguments": {"name": "later"}}));
        let changed = |out: &[Value]| out.iter().filter(|m| m["method"] == "notifications/tools/list_changed").cloned().collect::<Vec<_>>();
        // no stream: no notice
        let out = run(modern(), &[add(1)]);
        assert!(changed(&out).is_empty(), "{out:?}");
        assert_eq!(by_id(&out, 1)["result"]["content"][0]["text"], "added later");
        // a stream that wants it: acknowledged first, then tagged with its id
        let out = run(modern(), &[mreq(7, "subscriptions/listen", json!({"notifications": {"toolsListChanged": true, "resourceSubscriptions": ["file:///x"]}})), add(8)]);
        let ack = out.iter().position(|m| m["method"] == "notifications/subscriptions/acknowledged").expect("an acknowledgment");
        let notice = out.iter().position(|m| m["method"] == "notifications/tools/list_changed").expect("a notice");
        assert!(ack < notice, "{out:?}");
        assert_eq!(out[ack]["params"]["_meta"][META_SUBSCRIPTION], 7);
        assert_eq!(out[ack]["params"]["notifications"], json!({"toolsListChanged": true}), "only what the server honours");
        assert_eq!(out[notice]["params"]["_meta"][META_SUBSCRIPTION], 7);
        assert!(out.iter().all(|m| m["id"] != 7), "the stream has no response while it is open: {out:?}");
        // a stream that asked for something else: acknowledged, and no tools notice
        let out = run(modern(), &[mreq(7, "subscriptions/listen", json!({"notifications": {}})), add(8)]);
        assert_eq!(out.iter().find(|m| m["method"] == "notifications/subscriptions/acknowledged").unwrap()["params"]["notifications"], json!({}));
        assert!(changed(&out).is_empty(), "{out:?}");
        // a cancelled stream gets nothing more
        let cancel = json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 7}});
        let out = run(modern(), &[mreq(7, "subscriptions/listen", json!({"notifications": {"toolsListChanged": true}})), cancel, add(8)]);
        assert!(changed(&out).is_empty(), "{out:?}");
    }

    #[test]
    fn the_listing_order_can_be_reversed_to_test_a_clients_sort() {
        let out = run(Options { reverse: true, ..Options::default() }, &[req(1, "tools/list", json!({}))]);
        let names: Vec<&str> = out[0]["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        let mut sorted = names.clone();
        sorted.sort();
        sorted.reverse();
        assert_eq!(names, sorted);
    }

    #[test]
    fn the_tools_return_what_they_say() {
        let calls = [
            ("add", json!({"a": 2, "b": 3.5})),
            ("add", json!({"a": 2})),
            ("fail", json!({})),
            ("image", json!({})),
            ("audio", json!({})),
            ("big", json!({"bytes": 5})),
            ("env", json!({"name": "FIXTURE_SURELY_UNSET_VARIABLE"})),
            ("stderr", json!({"text": "to stderr"})),
            (WEIRD_TOOL, json!({})),
            ("nope", json!({})),
        ];
        let lines: Vec<Value> = calls.iter().enumerate().map(|(i, (n, a))| req(i as i64 + 1, "tools/call", json!({"name": n, "arguments": a}))).collect();
        let out = run(Options::default(), &lines);
        let by_id = |id: i64| out.iter().find(|m| m["id"] == id).unwrap().clone();
        assert_eq!(by_id(1)["result"]["content"][0]["text"], "5.5");
        assert_eq!(by_id(2)["result"]["isError"], true);
        assert_eq!(by_id(3)["result"]["isError"], true);
        assert_eq!(by_id(4)["result"]["content"][1], json!({"type": "image", "data": PNG_1X1, "mimeType": "image/png"}));
        assert_eq!(by_id(5)["result"]["content"][1]["type"], "audio");
        assert_eq!(by_id(6)["result"]["content"][0]["text"], "xxxxx");
        assert_eq!(by_id(7)["result"]["content"][0]["text"], "<unset>");
        assert_eq!(by_id(8)["result"]["content"][0]["text"], "written");
        assert_eq!(by_id(9)["result"]["content"][0]["text"], format!("ran {WEIRD_TOOL}"));
        assert_eq!(by_id(10)["error"]["code"], -32602);
    }

    #[test]
    fn a_tool_added_at_run_time_is_announced_and_listed() {
        let out = run(Options::default(), &[
            req(1, "tools/call", json!({"name": "add_tool", "arguments": {"name": "later"}})),
        ]);
        assert!(out.iter().any(|m| m["method"] == "notifications/tools/list_changed" && m.get("params").is_none()), "{out:?}");
        assert!(out.iter().any(|m| m["id"] == 1 && m["result"]["content"][0]["text"] == "added later"));
    }

    #[test]
    fn a_cancelled_slow_call_is_never_answered() {
        let slow = req(1, "tools/call", json!({"name": "slow", "arguments": {"ms": 5000}}));
        // the cancel follows the call at once; the worker sees it within its 10 ms step
        let cancel = json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 1}});
        let started = std::time::Instant::now();
        let out = run(Options::default(), &[slow, cancel]);
        assert!(started.elapsed() < Duration::from_secs(4), "the cancel did not stop the call");
        assert!(out.is_empty(), "{out:?}");
    }

    #[test]
    fn a_slow_call_that_is_left_alone_answers() {
        let out = run(Options::default(), &[req(1, "tools/call", json!({"name": "slow", "arguments": {"ms": 20}}))]);
        assert_eq!(out[0]["result"]["content"][0]["text"], "slept 20 ms");
    }

    #[test]
    fn a_hung_server_answers_nothing_and_a_bad_line_is_a_parse_error() {
        let out = run(Options { hang: true, ..Options::default() }, &[req(1, "ping", json!({}))]);
        assert!(out.is_empty());
        let sink = Sink::default();
        serve(Options::default(), std::io::Cursor::new("not json\n"), sink.clone());
        let text = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
        assert!(text.contains("-32700"), "{text}");
    }
}

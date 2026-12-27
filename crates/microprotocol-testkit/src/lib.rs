//! Test-only fixtures shared by the workspace's integration and unit tests:
//!
//! - [`Env`]: a throwaway HOME / XDG / microspace, wired to a [`FakeModel`].
//! - [`FakeModel`]: a scripted model server speaking both streaming protocols
//!   (`/openai` chat-completions SSE, `/anthropic` messages SSE); every request
//!   it receives is recorded. It serves on a loopback TCP port, or, for a
//!   sandbox that denies a TCP bind, on a Unix socket ([`FakeModel::start_unix`],
//!   [`FakeModel::serve_unix`]; the URL form is [`unix_url`]).
//! - [`Pty`]: drive a binary through a pseudo-terminal, expect-style.
//! - [`norm`]: the golden tests' normaliser (roots, stamps, shas, uuids).
//! - [`serial`]/[`Env::enter`]: tests that touch process-wide state (env vars,
//!   the cwd, the frozen config) take one global lock.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{json, Value};

pub mod mcp_fixture;

// ---------------------------------------------------------------------------
// the global serial lock

static SERIAL: Mutex<()> = Mutex::new(());

/// one test at a time through process-wide state (a panicking test does not
/// poison the rest)
pub fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------
// test servers

/// an accept loop on its own thread that ends, closing the listener, when this
/// guard drops. A test server must not outlive its test: under plain `cargo
/// test` every test shares one process, and leaked listeners pile up past the
/// open-file limit (256 by default on macOS).
pub struct Acceptor {
    port: u16,
    stop: Arc<AtomicBool>,
    /// the socket path of a Unix acceptor (port 0): the drop wakes it there and removes the file
    socket: Option<PathBuf>,
}

impl Acceptor {
    /// run `handle` for each accepted connection until the guard drops
    pub fn spawn(listener: TcpListener, mut handle: impl FnMut(TcpStream) + Send + 'static) -> Acceptor {
        let port = listener.local_addr().expect("local addr").port();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                if let Ok(stream) = stream {
                    handle(stream);
                }
            }
        });
        Acceptor { port, stop, socket: None }
    }

    /// the same on a Unix socket bound at `path` (the guard's drop removes the file)
    pub fn spawn_unix(listener: UnixListener, path: PathBuf, mut handle: impl FnMut(UnixStream) + Send + 'static) -> Acceptor {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                if let Ok(stream) = stream {
                    handle(stream);
                }
            }
        });
        Acceptor { port: 0, stop, socket: Some(path) }
    }

    /// the TCP port, 0 for a Unix acceptor
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Acceptor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        match &self.socket {
            None => {
                let _ = TcpStream::connect(("127.0.0.1", self.port)); // wakes the blocked accept
            }
            Some(path) => {
                let _ = UnixStream::connect(path); // wakes the blocked accept
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// the fake model server

#[derive(Default)]
struct ModelState {
    replies: VecDeque<Value>,
    requests: Vec<Value>,
}

/// a scripted model: each POST pops the next reply and streams it as SSE in
/// the endpoint's protocol. a reply is an object with any of
/// `thinking`, `text`, `tools: [{id, name, args}]`, `truncate`, `status`
/// (a bare error response), `sleep` (seconds before answering).
///
/// Where the sandbox denies the bind (`PermissionDenied`), it starts
/// **unavailable** instead of failing: no server, port 0 (nothing connects),
/// so the many tests that build an [`Env`] but never talk to the model still
/// run there. One that does need it fails fast in `script()` / `requests()`,
/// saying why, rather than waiting out a timeout. Any other bind error fails
/// as before.
pub struct FakeModel {
    port: u16,
    /// the socket path when it serves on a Unix socket (port 0)
    socket: Option<PathBuf>,
    state: Arc<Mutex<ModelState>>,
    _accept: Option<Acceptor>,
}

/// what `script()` and `requests()` say on a model the sandbox kept from binding
pub const FAKE_MODEL_UNAVAILABLE: &str = "the fake model is unavailable: the sandbox denies bind";

impl FakeModel {
    pub fn start() -> FakeModel {
        Self::from_bind(TcpListener::bind("127.0.0.1:0"))
    }

    fn from_bind(bound: std::io::Result<TcpListener>) -> FakeModel {
        let state = Arc::new(Mutex::new(ModelState::default()));
        let listener = match bound {
            Ok(listener) => listener,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                return FakeModel { port: 0, socket: None, state, _accept: None };
            }
            Err(e) => panic!("bind fake model: {e:?}"),
        };
        let shared = Arc::clone(&state);
        let accept = Acceptor::spawn(listener, move |stream| {
            let shared = Arc::clone(&shared);
            std::thread::spawn(move || {
                if let Ok(read) = stream.try_clone() {
                    let _ = serve(read, stream, &shared);
                }
            });
        });
        FakeModel { port: accept.port(), socket: None, state, _accept: Some(accept) }
    }

    /// the same model on a Unix socket in `std::env::temp_dir()` (`$TMPDIR`; under
    /// the sandbox `$/tmp/`, where the shipped `unix-sockets` rule allows it), at a
    /// short unique name: a macOS socket path is limited to [`MAX_SOCKET_PATH`]
    /// bytes, and a test's own temp directory is usually too deep for one. Use
    /// this where a TCP bind is denied. The socket file goes with the model.
    /// Panics, saying why, when the temp directory is too deep or not writable.
    pub fn start_unix() -> FakeModel {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        Self::start_unix_numbered(NEXT.fetch_add(1, Ordering::SeqCst))
    }

    fn start_unix_numbered(n: u32) -> FakeModel {
        let name = format!("fm-{}-{n}.sock", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = std::fs::remove_file(&path); // a crashed run's leftover (this name is ours)
        Self::serve_unix(path)
    }

    /// the same model on a Unix socket bound at `path`, which must be absolute
    /// and at most [`MAX_SOCKET_PATH`] bytes, and must not exist; the file is
    /// removed when the model drops. Where it is served, `url(protocol)` is
    /// [`unix_url`] of the path and `port()` is 0; everything else (`script`,
    /// `requests`, `remaining`, the bytes on the wire) is as for TCP.
    /// Panics, saying why, on a path that cannot be bound.
    pub fn serve_unix(path: impl AsRef<Path>) -> FakeModel {
        let path = path.as_ref();
        assert!(path.is_absolute(), "fake model socket path must be absolute: {}", path.display());
        let len = path.as_os_str().len();
        assert!(
            len <= MAX_SOCKET_PATH,
            "fake model socket path is {len} bytes, over the {MAX_SOCKET_PATH} a socket path may have: {} (point TMPDIR at a shorter directory)",
            path.display()
        );
        let listener = UnixListener::bind(path).unwrap_or_else(|e| panic!("bind fake model on {}: {e:?}", path.display()));
        let state = Arc::new(Mutex::new(ModelState::default()));
        let shared = Arc::clone(&state);
        let accept = Acceptor::spawn_unix(listener, path.to_path_buf(), move |stream| {
            let shared = Arc::clone(&shared);
            std::thread::spawn(move || {
                if let Ok(read) = stream.try_clone() {
                    let _ = serve(read, stream, &shared);
                }
            });
        });
        FakeModel { port: 0, socket: Some(path.to_path_buf()), state, _accept: Some(accept) }
    }

    /// the socket path, when it serves on a Unix socket
    pub fn socket_path(&self) -> Option<&Path> {
        self.socket.as_deref()
    }

    /// false when the sandbox denied the bind: there is no server
    pub fn available(&self) -> bool {
        self._accept.is_some()
    }

    fn require(&self) {
        assert!(self.available(), "{FAKE_MODEL_UNAVAILABLE}");
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// the endpoint's URL: `http://127.0.0.1:PORT/PROTOCOL`, or, on a Unix
    /// socket, `unix_url(socket, "/PROTOCOL")`
    pub fn url(&self, protocol: &str) -> String {
        match &self.socket {
            Some(socket) => unix_url(socket, &format!("/{protocol}")),
            None => format!("http://127.0.0.1:{}/{protocol}", self.port),
        }
    }

    /// replace the reply script (a JSON array of replies)
    pub fn script(&self, replies: Value) {
        self.require();
        let mut st = self.state.lock().unwrap();
        st.replies = replies.as_array().cloned().unwrap_or_default().into();
        st.requests.clear();
    }

    /// every request so far: `{path, headers, body}`
    pub fn requests(&self) -> Vec<Value> {
        self.require();
        self.state.lock().unwrap().requests.clone()
    }

    pub fn remaining(&self) -> usize {
        self.state.lock().unwrap().replies.len()
    }
}

/// the longest socket path macOS takes (`sun_path` is 104 bytes, one for the NUL)
pub const MAX_SOCKET_PATH: usize = 103;

/// the scheme of a model URL that names a Unix socket
pub const UNIX_URL_SCHEME: &str = "http+unix://";

/// the URL of `request_path` (e.g. `/openai`, with its leading slash) on the
/// Unix socket at `socket`: `http+unix://` + the socket's absolute path,
/// percent-encoded (every byte but `A-Za-z0-9-._~` as `%XX`) + the request
/// path. e.g. `http+unix://%2Ftmp%2Ffm-1-0.sock/openai`. A client that gets one
/// connects to the socket and sends HTTP/1.1 for `request_path`; see
/// [`parse_unix_url`]
pub fn unix_url(socket: &Path, request_path: &str) -> String {
    let mut url = String::from(UNIX_URL_SCHEME);
    use std::os::unix::ffi::OsStrExt;
    for &b in socket.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    url.push_str(request_path);
    url
}

/// the inverse of [`unix_url`]: the socket path (the text up to the first `/`
/// or `?`) and the request path (`/` when the URL has none; a query kept), or None for any other URL or a
/// socket part that is not percent-encoded UTF-8
pub fn parse_unix_url(url: &str) -> Option<(PathBuf, String)> {
    let rest = url.strip_prefix(UNIX_URL_SCHEME)?;
    let (encoded, request_path) = match rest.find(['/', '?']) {
        Some(i) if rest[i..].starts_with('?') => (&rest[..i], format!("/{}", &rest[i..])),
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    let bytes = encoded.as_bytes();
    let mut socket = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            socket.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            socket.push(bytes[i]);
            i += 1;
        }
    }
    let socket = String::from_utf8(socket).ok()?;
    (!socket.is_empty()).then(|| (PathBuf::from(socket), request_path))
}

fn serve(read: impl Read, mut out: impl Write, state: &Mutex<ModelState>) -> std::io::Result<()> {
    let mut reader = BufReader::new(read);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let path = request_line.split_whitespace().nth(1).unwrap_or("/").to_string();
    let mut headers = serde_json::Map::new();
    let mut length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let v = v.trim();
            if k.eq_ignore_ascii_case("content-length") {
                length = v.parse().unwrap_or(0);
            }
            headers.insert(k.to_string(), json!(v));
        }
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let reply = {
        let mut st = state.lock().unwrap();
        st.requests.push(json!({"path": path, "headers": headers, "body": body}));
        st.replies.pop_front().unwrap_or_else(|| json!({"text": "(no more replies)"}))
    };
    if let Some(status) = reply.get("status").and_then(Value::as_u64) {
        let data = br#"{"error": "nope"}"#;
        write!(out, "HTTP/1.1 {status} Error\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", data.len())?;
        out.write_all(data)?;
        return out.flush();
    }
    if let Some(secs) = reply.get("sleep").and_then(Value::as_f64) {
        std::thread::sleep(Duration::from_secs_f64(secs));
    }
    out.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n")?;
    let mut send = |s: String| -> std::io::Result<()> {
        write!(out, "{:x}\r\n", s.len())?;
        out.write_all(s.as_bytes())?;
        out.write_all(b"\r\n")?;
        out.flush()
    };
    let text = reply.get("text").and_then(Value::as_str).unwrap_or("");
    let thinking = reply.get("thinking").and_then(Value::as_str).unwrap_or("");
    let tools = reply.get("tools").and_then(Value::as_array).cloned().unwrap_or_default();
    if path.ends_with("/anthropic") {
        let event = |name: &str, data: Value| format!("event: {name}\ndata: {data}\n\n");
        send(event("message_start", json!({"type":"message_start","message":{"usage":{"input_tokens":120,"cache_read_input_tokens":30}}})))?;
        let mut idx = 0;
        if !thinking.is_empty() {
            send(event("content_block_delta", json!({"type":"content_block_delta","index":idx,"delta":{"type":"thinking_delta","thinking":thinking}})))?;
            idx += 1;
        }
        if !text.is_empty() {
            let cut = text.char_indices().nth(5).map(|(i, _)| i).unwrap_or(text.len());
            for part in [&text[..cut], &text[cut..]] {
                send(event("content_block_delta", json!({"type":"content_block_delta","index":idx,"delta":{"type":"text_delta","text":part}})))?;
            }
            idx += 1;
        }
        for tc in &tools {
            send(event("content_block_start", json!({"type":"content_block_start","index":idx,"content_block":{"type":"tool_use","id":tc["id"],"name":tc["name"]}})))?;
            send(event("content_block_delta", json!({"type":"content_block_delta","index":idx,"delta":{"type":"input_json_delta","partial_json":py_dumps(&tc["args"])}})))?;
            idx += 1;
        }
        let stop = if tools.is_empty() { "end_turn" } else { "tool_use" };
        send(event("message_delta", json!({"type":"message_delta","delta":{"stop_reason":stop},"usage":{"output_tokens":7}})))?;
        send(event("message_stop", json!({"type":"message_stop"})))?;
    } else {
        let data = |v: Value| format!("data: {v}\n\n");
        if !thinking.is_empty() {
            send(data(json!({"choices":[{"delta":{"reasoning_content":thinking}}]})))?;
        }
        if !text.is_empty() {
            send(data(json!({"choices":[{"delta":{"content":text}}]})))?;
        }
        for (i, tc) in tools.iter().enumerate() {
            let a = py_dumps(&tc["args"]);
            let cut = a.char_indices().nth(4).map(|(i, _)| i).unwrap_or(a.len());
            send(data(json!({"choices":[{"delta":{"tool_calls":[{"index":i,"id":tc["id"],"function":{"name":tc["name"],"arguments":&a[..cut]}}]}}]})))?;
            send(data(json!({"choices":[{"delta":{"tool_calls":[{"index":i,"function":{"arguments":&a[cut..]}}]}}]})))?;
        }
        if !reply.get("truncate").and_then(Value::as_bool).unwrap_or(false) {
            let finish = if tools.is_empty() { "stop" } else { "tool_calls" };
            send(data(json!({"choices":[{"delta":{},"finish_reason":finish}],"usage":{"prompt_tokens":100,"completion_tokens":5,"total_tokens":105}})))?;
            send("data: [DONE]\n\n".to_string())?;
        }
    }
    out.write_all(b"0\r\n\r\n")?;
    out.flush()
}

/// JSON with ", " and ": " separators, the way the fake server splits tool
/// arguments
pub fn py_dumps(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let items: Vec<String> = m.iter().map(|(k, v)| format!("{}: {}", Value::String(k.clone()), py_dumps(v))).collect();
            format!("{{{}}}", items.join(", "))
        }
        Value::Array(a) => format!("[{}]", a.iter().map(py_dumps).collect::<Vec<_>>().join(", ")),
        other => other.to_string(),
    }
}

// ---------------------------------------------------------------------------
// the environment fixture

pub const GREET_SCRIPT: &str = r#"# ---
# description: greet someone
# args:
#   - name: who
#     description: who to greet
#     required: true
# ---
import sys
print("hello,", sys.argv[2])
"#;

/// a microspace config file's first lines (config v2): every file the
/// fixture writes starts with them
pub const CONFIG_HEADER: &str = "format  = \"fx-microspace-config\"\nversion = 2\n";

/// the minimal tier 1 body `minimal_defaults` puts under its header
pub const MINIMAL_DEFAULTS_BODY: &str =
    "# the testkit's stand-in for the shipped defaults: its fixture is tier 2\nformat  = \"fx-microspace-config\"\nversion = 2\n";

/// a header-correct tier 1 with nothing in it: the header names this
/// crate's version, and its sha256 matches the body. It passes a header
/// check, but a harness that compares tier 1 with its own shipped defaults
/// still sees a different release's; pass those to `Env::new_tiered` instead
pub fn minimal_defaults() -> String {
    microprotocol_sandbox::config_tiers::with_defaults_header(env!("CARGO_PKG_VERSION"), MINIMAL_DEFAULTS_BODY)
}

/// a fresh HOME, XDG dirs, global config and microspace, pointed at its own
/// fake model server
pub struct Env {
    _dir: tempfile::TempDir,
    pub root: PathBuf,
    pub model: FakeModel,
}

impl Drop for Env {
    /// a harness under test protects its audit files with `chflags uappnd`, which no one can
    /// delete: clear it first (also on a panic), or the temp folder is left behind for good
    fn drop(&mut self) {
        let _ = microprotocol_util::audit::unprotect(&self.root.join("state/fx-agents/audit"));
    }
}

impl Env {
    pub fn new() -> Env {
        Self::build(FakeModel::start)
    }

    /// the same, with the fake model on a Unix socket ([`FakeModel::start_unix`]):
    /// the provider URLs in the config are `http+unix://...` ([`unix_url`]).
    /// For where the sandbox denies a TCP bind, instead of an unavailable model
    pub fn new_unix() -> Env {
        Self::build(FakeModel::start_unix)
    }

    fn build(start_model: fn() -> FakeModel) -> Env {
        // built under the serial lock: rustyline's history save narrows the
        // process-wide umask to 0o177 for a moment, and a directory made in that
        // window gets no search bit (EACCES for a non-root user)
        let _lock = serial();
        let model = start_model();
        let dir = tempfile::Builder::new().prefix("microprotocol-test-").tempdir().expect("tempdir");
        // canonical: macOS /var -> /private/var would otherwise leak into outputs
        let root = dir.path().canonicalize().expect("canonical root");
        let env = Env { _dir: dir, root, model };
        for d in ["home", "state", "ms/.microspace/safe-scripts", "ms/tmp", "xdg/fx-agents/secrets"] {
            std::fs::create_dir_all(env.root.join(d)).expect("mkdir");
        }
        env.write_global_config(&env.default_global_config());
        env.write(
            "xdg/fx-agents/secrets/credentials.toml",
            "[inference.providers.fake]\napi-key = \"sk-fake\"\n[inference.providers.fake-anthropic]\napi-key = \"sk-ant-fake\"\n",
        );
        env.write("ms/.microspace/config.toml", &format!("{CONFIG_HEADER}[inference]\nallowed-providers = \"all\"\n"));
        env.write("ms/.microspace/safe-scripts/greet.py", GREET_SCRIPT);
        // an interactive zsh in a HOME without startup files runs the new-user
        // wizard (Ubuntu's zsh does); an empty .zshrc is what a real home has
        env.write("home/.zshrc", "");
        env
    }

    pub fn default_global_config(&self) -> String {
        format!(
            r#"format  = "fx-microspace-config"
version = 2
[inference]
provider = "fake"
[inference.providers.fake]
protocol = "openai-chat-completions"
api-url  = "{openai}"
model    = "fake-model"
[inference.providers.fake-anthropic]
protocol = "anthropic-messages"
api-url  = "{anthropic}"
model    = "claude-fake"
effort   = "high"
[toolbox]
shell-path = "/bin/bash"
rules = [
  {{ action = "allow", op = "files-read", path = "*" }},
  {{ action = "allow", op = "files-write", path = "$/" }},
  {{ action = "allow", op = "network", host = "*", port = "*" }},
  {{ action = "allow", op = "network", host = "127.0.0.1", port = "*" }},
]
[toolbox.env]
TMPDIR = {{ path = "$/tmp/", override = "ok" }}
[agent]
prompt = "{{CWD-NAME}} [{{PROVIDER}} {{CONVO-TIME}} @ {{CONTEXT-USED}}] > "
[agent.tab-title]
template = "{{ACTIVITY}} {{PROVIDER}} -> {{CONVO-ID}}"
"#,
            openai = self.model.url("openai"),
            anthropic = self.model.url("anthropic"),
        )
    }

    pub fn write_global_config(&self, text: &str) {
        self.write("xdg/fx-agents/microspace.toml", text);
    }

    /// the same `Env` with its config in tiers, as an installed release has
    /// it: tier 1 is `defaults` (the caller's shipped defaults, header and
    /// all) or, when None, a header-correct minimal stand-in; the fixture is
    /// tier 2, `$(user-config)/microspace.local.toml` (see `tiered_fixture`)
    pub fn new_tiered(defaults: Option<&str>) -> Env {
        let env = Env::new();
        env.write_tiered_config(defaults);
        env
    }

    /// `new_tiered` with the fake model on a Unix socket (`new_unix`)
    pub fn new_tiered_unix(defaults: Option<&str>) -> Env {
        let env = Env::new_unix();
        env.write_tiered_config(defaults);
        env
    }

    /// put this `Env`'s config in tiers: tier 1 `defaults` (or the minimal
    /// stand-in), tier 2 the fixture
    pub fn write_tiered_config(&self, defaults: Option<&str>) {
        let minimal;
        let defaults = match defaults {
            Some(text) => text,
            None => {
                minimal = minimal_defaults();
                &minimal
            }
        };
        self.write_global_config(defaults);
        self.write_global_local_config(&self.tiered_fixture());
    }

    /// tier 2, `$(user-config)/microspace.local.toml`
    pub fn write_global_local_config(&self, text: &str) {
        self.write("xdg/fx-agents/microspace.local.toml", text);
    }

    /// a stub interpreter for `python-path`: an executable shell script at
    /// `home/stub-bin/python3` that hands over to the first `python3` on PATH.
    /// Written on the first call and left alone after; returns its path
    pub fn stub_python(&self) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let file = self.home().join("stub-bin/python3");
        if !file.exists() {
            self.write("home/stub-bin/python3", "#!/bin/sh\nexec python3 \"$@\"\n");
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        }
        file
    }

    /// the fixture as a tier 2 file: `default_global_config` with the test
    /// root readable by a path rule first, since a tier 1 path deny (the
    /// shipped defaults' `/Users/`) outranks the fixture's wildcard read in the
    /// seatbelt, where a `path = "*"` rule is only the fallback, and a
    /// `python-path` naming `stub_python()` (a harness whose tier 1 sets none
    /// refuses to start without one); this writes the stub
    pub fn tiered_fixture(&self) -> String {
        let python = self.stub_python();
        self.default_global_config()
            .replacen(
                "rules = [\n",
                &format!("rules = [\n  {{ action = \"allow\", op = \"files-read\", path = \"{}/\" }},\n", self.root.display()),
                1,
            )
            .replacen("shell-path = \"/bin/bash\"\n", &format!("shell-path = \"/bin/bash\"\npython-path = \"{}\"\n", python.display()), 1)
    }

    /// write a file under the root (parents created)
    pub fn write(&self, rel: &str, text: &str) {
        let path = self.root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
        std::fs::write(path, text).expect("write");
    }

    pub fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap_or_default()
    }

    pub fn home(&self) -> PathBuf {
        self.root.join("home")
    }
    pub fn ms(&self) -> PathBuf {
        self.root.join("ms")
    }
    pub fn xdg_config(&self) -> PathBuf {
        self.root.join("xdg")
    }
    pub fn xdg_state(&self) -> PathBuf {
        self.root.join("state")
    }
    pub fn state_dir(&self) -> PathBuf {
        self.root.join("state/fx-agents")
    }
    pub fn xdg_cache(&self) -> PathBuf {
        self.root.join("cache")
    }

    /// the variables a run gets on top of the inherited environment.
    /// Locale vars are removed by the spawn seams: macOS injects a raw
    /// BCP-47 tag into LC_ALL for GUI-launched processes, whose warning
    /// bash prints into the captured output; the goldens were recorded
    /// without it.
    pub fn vars(&self) -> Vec<(String, String)> {
        vec![
            ("HOME".into(), self.home().display().to_string()),
            ("XDG_CONFIG_HOME".into(), self.xdg_config().display().to_string()),
            ("XDG_STATE_HOME".into(), self.xdg_state().display().to_string()),
            // the harness migrates the cache dir at startup too: never the real one
            ("XDG_CACHE_HOME".into(), self.xdg_cache().display().to_string()),
        ]
    }

    /// `bin` run in the microspace with this environment, stdin closed
    pub fn command(&self, bin: impl AsRef<Path>) -> Command {
        let mut cmd = Command::new(bin.as_ref());
        // a test run under a live mica session inherits ITS microspace pins;
        // every pin here must come from `vars()` and this Env's dirs
        for leaked in ["MICA_MICROSPACE_ROOT", "MICA_MICROSPACE_DOTDIR"] {
            cmd.env_remove(leaked);
        }
        cmd.current_dir(self.ms()).envs(self.vars()).stdin(Stdio::null());
        cmd.env_remove("NO_COLOR");
        cmd.env_remove("LANG");
        cmd.env_remove("LC_ALL");
        cmd
    }

    /// run `bin args` to completion, outputs normalised
    pub fn run(&self, bin: impl AsRef<Path>, args: &[&str]) -> Run {
        let out = self.command(bin).args(args).output().expect("spawn");
        Run {
            code: out.status.code().unwrap_or(-1),
            stdout: self.norm(&String::from_utf8_lossy(&out.stdout)),
            stderr: self.norm(&String::from_utf8_lossy(&out.stderr)),
        }
    }

    /// run a shell snippet in the microspace with this environment (`$IMPL` = bin)
    pub fn sh(&self, bin: impl AsRef<Path>, script: &str) -> Run {
        let out = Command::new("bash")
            .arg("-c")
            .arg(script)
            .current_dir(self.ms())
            .envs(self.vars())
            .env("IMPL", bin.as_ref())
            .env_remove("MICA_MICROSPACE_ROOT")
            .env_remove("MICA_MICROSPACE_DOTDIR")
            .env_remove("LANG")
            .env_remove("LC_ALL")
            .stdin(Stdio::null())
            .output()
            .expect("spawn bash");
        Run {
            code: out.status.code().unwrap_or(-1),
            stdout: self.norm(&String::from_utf8_lossy(&out.stdout)),
            stderr: self.norm(&String::from_utf8_lossy(&out.stderr)),
        }
    }

    pub fn norm(&self, text: &str) -> String {
        norm(text, &self.root.display().to_string())
    }

    /// every conversation's current segment (the last by name), oldest write
    /// first: an array of its entries as written, the header dropped.
    /// Finds both layouts: the old store, `.microspace/agents/<id>/`, and the
    /// agent packages, `<slug>.agent/conversation/`, found as the harness's
    /// scan finds them ([`package_conversations`]; archived ones are left out)
    pub fn conversations(&self) -> Vec<Value> {
        let ms = self.ms();
        let store = microprotocol_util::locations::agent_store_in(&ms.join(".microspace"));
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(&store).into_iter().flatten().flatten().map(|e| e.path()).collect();
        dirs.extend(package_conversations(&ms));
        let mut files: Vec<(std::time::SystemTime, PathBuf)> = dirs
            .iter()
            .filter_map(|d| current_segment(d))
            .map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).unwrap(), p))
            .collect();
        files.sort();
        files.into_iter().map(|(_, p)| Value::Array(segment_entries(&p))).collect()
    }

    /// the usage log's rows
    pub fn usage(&self) -> Vec<Value> {
        self.read("state/fx-agents/usage-log.jsonl").lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
    }

    /// the session logs' event names, in order
    pub fn log_events(&self) -> Vec<String> {
        let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(self.state_dir())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "yaml"))
            .map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).unwrap(), p))
            .collect();
        files.sort();
        let re = Regex::new(r"(?m)^  event: (.*)$").unwrap();
        files
            .iter()
            .flat_map(|(_, p)| {
                let text = std::fs::read_to_string(p).unwrap_or_default();
                re.captures_iter(&text).map(|c| c[1].trim_matches(['"', '\'']).to_string()).collect::<Vec<_>>()
            })
            .collect()
    }

    /// the requests the model saw, minus tool schemas and the system prompt
    pub fn requests_stripped(&self) -> Vec<Value> {
        self.model
            .requests()
            .into_iter()
            .map(|r| {
                let mut b = r["body"].clone();
                if let Some(o) = b.as_object_mut() {
                    o.remove("tools");
                    if o.get("system").is_some_and(Value::is_string) {
                        o.insert("system".into(), json!("<SYSTEM>"));
                    }
                }
                if let Some(msgs) = b.get_mut("messages").and_then(Value::as_array_mut) {
                    for m in msgs {
                        if m["role"] == "system" {
                            m["content"] = json!("<SYSTEM>");
                        }
                    }
                }
                b
            })
            .collect()
    }

    /// point the process at this environment (env vars and cwd) for an
    /// in-process test; restored when the guard drops. holds the serial lock.
    pub fn enter(&self) -> Entered {
        let lock = serial();
        let saved_cwd = std::env::current_dir().ok();
        let keys = ["HOME", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"];
        let saved: Vec<(String, Option<String>)> = keys.iter().map(|k| (k.to_string(), std::env::var(k).ok())).collect();
        for (k, v) in self.vars() {
            std::env::set_var(k, v);
        }
        std::env::set_current_dir(self.ms()).expect("chdir");
        Entered { saved, saved_cwd, _lock: lock }
    }
}

impl Default for Env {
    fn default() -> Self {
        Env::new()
    }
}

pub struct Entered {
    saved: Vec<(String, Option<String>)>,
    saved_cwd: Option<PathBuf>,
    _lock: MutexGuard<'static, ()>,
}

impl Drop for Entered {
    fn drop(&mut self) {
        for (k, v) in &self.saved {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
        if let Some(cwd) = &self.saved_cwd {
            let _ = std::env::set_current_dir(cwd);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// a conversation directory's current segment: the last `segments/*.jsonl` by name
pub fn current_segment(conversation: &Path) -> Option<PathBuf> {
    let mut segments: Vec<PathBuf> = std::fs::read_dir(conversation.join("segments"))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .collect();
    segments.sort();
    segments.pop()
}

/// the `conversation/` directory of every unarchived agent package under the
/// microspace `root`, found as the harness's scan finds them: the walk is
/// [`locations::scan_step`](microprotocol_util::locations::scan_step), and a
/// package under a `z_archive/` is left out
pub fn package_conversations(root: &Path) -> Vec<PathBuf> {
    use microprotocol_util::locations::{is_archived, package_conversation, scan_step, ScanStep};
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            match scan_step(root, &path) {
                ScanStep::Package if !is_archived(root, &path) => found.push(package_conversation(&path)),
                ScanStep::Descend => stack.push(path),
                ScanStep::Package | ScanStep::Skip => {}
            }
        }
    }
    found
}

/// seed a conversation directory with one segment holding these entries
/// (each a `{"kind": ...}` object; `seq` and `at` are filled in when absent)
pub fn write_conversation(conversation: &Path, entries: &[Value]) {
    let segments = conversation.join("segments");
    std::fs::create_dir_all(&segments).unwrap();
    let header = json!({"format": "mica-conversation-segment", "version": 1, "opened": "2026-01-01T09:00:00+11:00"});
    let mut text = format!("{header}\n");
    for (i, entry) in entries.iter().enumerate() {
        let mut entry = entry.clone();
        let map = entry.as_object_mut().expect("an entry is an object");
        map.entry("seq").or_insert(json!(i + 1));
        map.entry("at").or_insert(json!("2026-01-01T09:00:00+11:00"));
        text.push_str(&format!("{entry}\n"));
    }
    std::fs::write(segments.join("2026-01-01T000000Z.jsonl"), text).unwrap();
}

/// a segment file's entries, the header line dropped
pub fn segment_entries(segment: &Path) -> Vec<Value> {
    std::fs::read_to_string(segment)
        .unwrap_or_default()
        .lines()
        .skip(1)
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

// ---------------------------------------------------------------------------
// normalisation

/// the golden tests' normaliser: the temp root, stamps, times, shas, uuids
pub fn norm(text: &str, root: &str) -> String {
    static RES: std::sync::OnceLock<Vec<(Regex, &'static str)>> = std::sync::OnceLock::new();
    let res = RES.get_or_init(|| {
        vec![
            (Regex::new(r"\d{4}-\d\d-\d\d-\d{6}[+-]\d{4}").unwrap(), "<STAMP>"),
            (Regex::new(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?[+-]\d\d:\d\d").unwrap(), "<TS>"),
            (Regex::new(r"\d{4}-\d\d-\d\dT\d{6}Z\.jsonl").unwrap(), "<SEGMENT>.jsonl"),
            (Regex::new(r"\b\d{6}\b").unwrap(), "<TIME>"),
            (Regex::new(r#""latency_ms":\d+"#).unwrap(), "\"latency_ms\":<LATENCY>"),
            (Regex::new(r"sha=[0-9a-f]{12}").unwrap(), "sha=<SHA>"),
            (Regex::new(r"[0-9a-f]{12}\.(png|pdf|jpg)").unwrap(), "<UUID>.$1"),
            (Regex::new(r"\(Rust build, [^)]*\)").unwrap(), "(<IMPL>)"),
            (Regex::new(r"127\.0\.0\.1:\d+").unwrap(), "127.0.0.1:<PORT>"),
        ]
    });
    let mut text = text.replace(root, "<ROOT>");
    for (re, rep) in res {
        text = re.replace_all(&text, *rep).into_owned();
    }
    text
}

// ---------------------------------------------------------------------------
// golden files

/// compare `actual` with the golden file at `path`; `UPDATE_GOLDEN=1` rewrites it
pub fn golden(path: impl AsRef<Path>, actual: &str) {
    let path = path.as_ref();
    if std::env::var_os("UPDATE_GOLDEN").is_some() || !path.exists() && std::env::var_os("CI").is_none() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(path).unwrap_or_else(|_| panic!("missing golden file {}", path.display()));
    if expected != actual {
        let mut diff = String::new();
        let (e, a): (Vec<&str>, Vec<&str>) = (expected.lines().collect(), actual.lines().collect());
        for i in 0..e.len().max(a.len()) {
            let (x, y) = (e.get(i).copied(), a.get(i).copied());
            if x != y {
                diff.push_str(&format!("line {}:\n  - {}\n  + {}\n", i + 1, x.unwrap_or("<eof>"), y.unwrap_or("<eof>")));
            }
        }
        panic!("golden mismatch: {} (UPDATE_GOLDEN=1 to accept)\n{diff}", path.display());
    }
}

// ---------------------------------------------------------------------------
// tools on PATH

pub fn have(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(program).is_file()))
}

// ---------------------------------------------------------------------------
// the pseudo-terminal driver

/// what the reader thread has seen and not yet handed out, and whether the
/// child side of the terminal has closed
type Screen = Arc<(Mutex<(Vec<u8>, bool)>, std::sync::Condvar)>;

/// a child process on a pseudo-terminal, driven expect-style. like a real
/// terminal emulator, a background thread reads everything the child writes
/// as soon as it is written: on macOS `tcsetattr(TCSADRAIN)` waits until the
/// master has read pending output, so a driver that only reads inside
/// `expect` would stall the child mid-way through a terminal-mode switch.
pub struct Pty {
    master: OwnedFd,
    pub child: Child,
    /// output not yet consumed by `expect`/`drain`, and whether the reader is done
    shared: Screen,
}

impl Pty {
    /// spawn `cmd` with a fresh pty as its controlling terminal and stdio
    pub fn spawn(mut cmd: Command) -> Pty {
        let (mut master, mut slave) = (0, 0);
        let mut size = libc::winsize { ws_row: 40, ws_col: 120, ws_xpixel: 0, ws_ypixel: 0 };
        // SAFETY: openpty fills the two fds; the pointers are valid
        let rc = unsafe { libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null_mut(), &mut size as *mut libc::winsize as _) };
        assert_eq!(rc, 0, "openpty failed");
        // SAFETY: both fds were just opened and are owned here
        let (master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
        let slave_fd = slave.as_raw_fd();
        cmd.stdin(Stdio::from(slave.try_clone().unwrap()))
            .stdout(Stdio::from(slave.try_clone().unwrap()))
            .stderr(Stdio::from(slave.try_clone().unwrap()));
        use std::os::unix::process::CommandExt;
        let master_fd = master.as_raw_fd();
        // SAFETY: only async-signal-safe calls between fork and exec
        unsafe {
            cmd.pre_exec(move || {
                libc::close(master_fd);
                if libc::setsid() < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                if libc::ioctl(slave_fd, libc::TIOCSCTTY as _, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = cmd.spawn().expect("spawn on pty");
        drop(slave);
        let shared: Screen = Arc::new((Mutex::new((Vec::new(), false)), std::sync::Condvar::new()));
        let reader = master.try_clone().expect("dup master");
        let sink = Arc::clone(&shared);
        std::thread::spawn(move || {
            let mut chunk = [0u8; 65536];
            loop {
                // SAFETY: reading into a local buffer of the stated size
                let got = unsafe { libc::read(reader.as_raw_fd(), chunk.as_mut_ptr() as *mut libc::c_void, chunk.len()) };
                if got < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                let (lock, cvar) = &*sink;
                let mut state = lock.lock().unwrap();
                if got <= 0 {
                    state.1 = true; // EOF/EIO: the child side is gone
                    cvar.notify_all();
                    return;
                }
                state.0.extend_from_slice(&chunk[..got as usize]);
                cvar.notify_all();
            }
        });
        Pty { master, child, shared }
    }

    /// wait for `pattern`; consume the output through the match and return it
    pub fn expect(&mut self, pattern: &str) -> String {
        self.expect_within(pattern, Duration::from_secs(20))
    }

    pub fn expect_within(&mut self, pattern: &str, timeout: Duration) -> String {
        let re = regex::bytes::Regex::new(pattern).expect("pattern");
        let deadline = Instant::now() + timeout;
        let (lock, cvar) = &*self.shared;
        let mut state = lock.lock().unwrap();
        loop {
            if let Some(m) = re.find(&state.0) {
                let end = m.end();
                let seen = String::from_utf8_lossy(&state.0[..end]).into_owned();
                state.0.drain(..end);
                return seen;
            }
            let now = Instant::now();
            if now >= deadline || state.1 {
                let tail = String::from_utf8_lossy(&state.0);
                let tail: String = tail.chars().rev().take(1500).collect::<Vec<_>>().into_iter().rev().collect();
                let why = if state.1 { "the child closed the terminal" } else { "timeout" };
                panic!("{why} waiting for {pattern:?}; buffer tail:\n{tail}");
            }
            state = cvar.wait_timeout(state, deadline - now).unwrap().0;
        }
    }

    /// everything that arrives within `wait`
    pub fn drain(&mut self, wait: Duration) -> String {
        std::thread::sleep(wait);
        let mut state = self.shared.0.lock().unwrap();
        let text = String::from_utf8_lossy(&state.0).into_owned();
        state.0.clear();
        text
    }

    pub fn send(&mut self, text: &str) {
        let fd = self.master.as_raw_fd();
        let bytes = text.as_bytes();
        // SAFETY: writing a valid buffer to an owned fd
        let n = unsafe { libc::write(fd, bytes.as_ptr() as *const libc::c_void, bytes.len()) };
        assert_eq!(n as usize, bytes.len(), "short write to pty");
        std::thread::sleep(Duration::from_millis(150));
    }

    /// wait for the child to exit; its code
    pub fn wait(&mut self) -> i32 {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(status) = self.child.try_wait().expect("wait") {
                return status.code().unwrap_or(-1);
            }
            assert!(Instant::now() < deadline, "child did not exit");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// ---------------------------------------------------------------------------
// the agent core under test

/// the workspace's target dir, relative to its root: keep in step with
/// `target-dir` in .cargo/config.toml
const WORKSPACE_TARGET_DIR: &str = "tmp/target";

/// the MICA core binary this suite drives, found once: `MICA_CORE_BIN` wins
/// (point it at a fresh build to test what you just changed); else the
/// `fx-microharness` of this test binary's own build (`<profile>/deps/..`: the
/// one llvm-cov instruments, in its own target dir); else the first
/// `tmp/target/debug/fx-microharness` above this test binary (the workspace's
/// target dir, `WORKSPACE_TARGET_DIR`, where its own bins land); else the
/// installed ~/.cargo/bin/fx-microharness
pub fn core_bin() -> PathBuf {
    static CORE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    CORE.get_or_init(|| {
        if let Some(from_env) = std::env::var_os("MICA_CORE_BIN") {
            let path = PathBuf::from(from_env);
            if path.is_file() {
                return path;
            }
            panic!("MICA_CORE_BIN is set but not a file: {}", path.display());
        }
        let profile = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.parent()?.join("fx-microharness")));
        if let Some(own) = profile.filter(|p| p.is_file()) {
            return own;
        }
        let mut dir = std::env::current_exe().ok();
        for _ in 0..8 {
            let Some(ancestor) = dir else { break };
            let candidate = ancestor.join(WORKSPACE_TARGET_DIR).join("debug/fx-microharness");
            if candidate.is_file() {
                return candidate;
            }
            dir = ancestor.parent().map(Path::to_path_buf);
        }
        let installed = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo/bin/fx-microharness"));
        if installed.as_ref().is_some_and(|p| p.is_file()) {
            return installed.expect("checked above");
        }
        panic!(
            "no fx-microharness core binary found: build the fx-microharness workspace, install it (cargo install --path crates/mica-harness), or set MICA_CORE_BIN"
        )
    })
    .clone()
}

// ---------------------------------------------------------------------------
// the robot wire client

/// a scripted front end for the core's protocol session: it spawns
/// `fx-microharness` (the core speaks the protocol on stdio, no flags),
/// renders every event the way the terminal does (the same colours),
/// answers each gate from a queue of typed lines, and collects what was
/// drawn: readline-over-pipe plus the pump, in one fixture. Unknown event
/// types are skipped, per protocol.
pub struct Robot {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: mpsc::Receiver<String>,
    stderr: std::thread::JoinHandle<String>,
    drawn: Arc<Mutex<String>>,
    seen: usize,
    typed: VecDeque<String>,
    patience: Duration,
    /// every approval gate declines outright (the `-c` one-shot's behaviour:
    /// the queue is for the prompt and ask-human gates alone)
    decline_approvals: bool,
    /// how many prompt-gate requests the wire has delivered (a one-shot
    /// client's turn is over when the SECOND one arrives: the first carried
    /// the once-text, the second is the next prompt after the turn)
    prompt_gates: usize,
    /// where this front end runs the human's `$`/`$$` lines (the core never
    /// does); None: it can't, and answers the `shell` gate with EOF
    shell_cwd: Option<PathBuf>,
}

/// run one `$` line as a terminal front end does, but in `/bin/sh` rather
/// than the human's zsh (no rc files from the real HOME): in `cwd`, stdin
/// from /dev/null, stderr folded into stdout; (output, exit code)
fn run_escape(command: &str, cwd: &Path) -> (String, i64) {
    match Command::new("/bin/sh").arg("-c").arg(format!("exec 2>&1; {command}")).current_dir(cwd)
        .stdin(Stdio::null()).output() {
        Ok(out) => (String::from_utf8_lossy(&out.stdout).into_owned(), i64::from(out.status.code().unwrap_or(-1))),
        Err(e) => (format!("could not run /bin/sh: {e}\n"), 127),
    }
}

/// what one rendered event looks like: the terminal's colours, without the
/// separator state machine (draws are newline-joined; nothing depends on the
/// exact blanks except the goldens, which are re-recorded)
fn render(v: &Value) -> Option<String> {
    const HARNESS: &str = "\x1b[92m";
    const ANSWER: &str = "\x1b[3;38;5;75m";
    const BANNER: &str = "\x1b[1;38;5;75m";
    const ARG: &str = "\x1b[38;5;215m";
    const RED: &str = "\x1b[91m";
    const RESET: &str = "\x1b[0m";
    Some(match v["type"].as_str()? {
        "answer" => format!("{ANSWER}{}{RESET}\n\n", v["text"].as_str()?),
        "notice" => {
            let text = v["text"].as_str()?;
            let blank = if v["blank_after"].as_bool().unwrap_or(false) { "\n" } else { "" };
            match v["voice"].as_str()? {
                "harness" => format!("{HARNESS}{text}{RESET}\n{blank}"),
                _ => format!("{text}\n{blank}"),
            }
        }
        "thinking-dot" => ".".to_string(),
        "tool-banner" => {
            let (name, args) = (v["name"].as_str()?, v["args"].as_str()?);
            let (icon, arg_color) = match v["attention"].as_str()? {
                "warn" => ("\u{26a0}\u{fe0f}", ARG),
                "stop" => ("\u{1f6d1}", ARG),
                _ => ("\u{2139}\u{fe0f}", ARG),
            };
            let gap = if args.contains('\n') { "\n" } else { " " };
            format!("{icon} {BANNER}[{name}]{RESET}{gap}{arg_color}{args}{RESET}\n")
        }
        "progress" => v["text"].as_str()?.to_string(),
        "progress-done" => format!("{}\n", v["text"].as_str()?),
        "approval-declined" => format!("{RED}[approval declined --- no terminal to ask on: {}]{RESET}\n", v["command"].as_str()?),
        "blank-line" => "\n".to_string(),
        "conversation-divider" => format!("{HARNESS}[conversation divider: {}]{RESET}\n", v["id"].as_str()?),
        // drawing-only state and the wire's own lines: nothing to show
        _ => return None,
    })
}

impl Robot {
    /// spawn the core in JSONL mode, its gates answered from the lines the
    /// tests would have piped
    pub fn spawn(env: &Env, args: &[&str]) -> Robot {
        Robot::spawn_with(env, &core_bin(), args, &[])
    }

    /// the same, with environment variables stripped from the core's spawn
    /// (the proxy vars a fetch test needs out of the way)
    pub fn spawn_with(env: &Env, bin: &Path, args: &[&str], env_removes: &[&str]) -> Robot {
        let mut cmd = env.command(bin);
        for name in env_removes {
            cmd.env_remove(name);
        }
        let mut child = cmd
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn the core on the wire");
        let stdin = child.stdin.take().expect("child stdin");
        let stdout = child.stdout.take().expect("child stdout");
        let stderr = child.stderr.take().expect("child stderr");
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let err_reader = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = BufReader::new(stderr).read_to_string(&mut text);
            text
        });
        Robot::over_child(child, stdin, lines, err_reader).running_escapes_in(env.ms())
    }

    /// the one-shot's front end: every approval gate declines outright (as
    /// `-c` without a terminal does), the typed queue feeding prompt and
    /// ask-human gates alone
    pub fn spawn_one_shot(env: &Env, args: &[&str]) -> Robot {
        Robot::spawn_one_shot_bin(env, &core_bin(), args)
    }

    /// the same, over a caller-chosen core binary (the install-layout tests)
    pub fn spawn_one_shot_bin(env: &Env, bin: &Path, args: &[&str]) -> Robot {
        let mut robot = Robot::spawn_with(env, bin, args, &[]);
        robot.decline_approvals = true;
        robot
    }

    /// this front end runs `$`/`$$` lines in `cwd` (the microspace)
    pub fn running_escapes_in(mut self, cwd: PathBuf) -> Robot {
        self.shell_cwd = Some(cwd);
        self
    }

    /// a robot over a caller-spawned child (extra env, a different binary),
    /// with the stdout line pump and the stderr reader already wired
    pub fn over_child(
        child: Child,
        stdin: ChildStdin,
        lines: mpsc::Receiver<String>,
        stderr: std::thread::JoinHandle<String>,
    ) -> Robot {
        Robot {
            stdin: Some(stdin),
            child,
            lines,
            stderr,
            drawn: Arc::new(Mutex::new(String::new())),
            seen: 0,
            typed: VecDeque::new(),
            patience: Duration::from_secs(20),
            decline_approvals: false,
            prompt_gates: 0,
            shell_cwd: None,
        }
    }

    /// type lines ahead of time (the queue the gates are answered from; an
    /// empty typed line is a real prompt answer --- blank Enter --- and is
    /// kept). A trailing newline ends the last line, it does not type an
    /// extra blank Enter (the piped stdin's bytes ended, they did not press)
    pub fn send(&mut self, line: &str) {
        let mut parts: Vec<&str> = line.split('\n').collect();
        if line.ends_with('\n') {
            parts.pop();
        }
        for typed in parts {
            self.typed.push_back(typed.to_string());
        }
    }

    /// one wire line in: a gate gets its queued answer; an event is drawn
    fn answer(&mut self, line: &str) {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return };
        let kind = v["type"].as_str().unwrap_or("").to_string();
        if kind == "prompt" {
            self.prompt_gates += 1;
        }
        let reply = match kind.as_str() {
            "prompt" => self.typed_reply(|t| json!({"type": "line", "text": t})),
            "approve" if self.decline_approvals => Some(json!({"type": "eof"})),
            "approve" => self.typed_reply(|t| json!({"type": "decision", "answer": t})),
            "reply" => {
                // the ask-human gate's answer runs to the typed "EOF" line
                let mut body: Vec<String> = Vec::new();
                while let Some(next) = self.typed.pop_front() {
                    if next.trim() == "EOF" {
                        break;
                    }
                    body.push(next);
                }
                Some(json!({"type": "answer", "text": body.join("\n")}))
            }
            // the shell gate: this front end runs the line itself and draws
            // its output, as a terminal does; a bare `$`, or a robot with no
            // place to run it, answers EOF (the core shows the usage, or
            // says nothing ran)
            "shell" => {
                let command = v["command"].as_str().unwrap_or("").to_string();
                match &self.shell_cwd {
                    Some(cwd) if !command.is_empty() => {
                        let (output, code) = run_escape(&command, cwd);
                        let mut drawn = self.drawn.lock().unwrap();
                        drawn.push_str(&output);
                        if code != 0 {
                            drawn.push_str(&format!("[exit code {code}]\n"));
                        }
                        Some(json!({"type": "shell", "command": command, "output": output, "code": code}))
                    }
                    _ => Some(json!({"type": "eof"})),
                }
            }
            _ => None,
        };
        if let Some(reply) = reply {
            if let Some(mut stdin) = self.stdin.as_ref() {
                let _ = writeln!(stdin, "{reply}");
                let _ = stdin.flush();
                return;
            }
        }
        if let Some(drawn) = render(&v) {
            self.drawn.lock().unwrap().push_str(&drawn);
        }
    }

    /// the next typed line as this gate's answer; none left means quit (the
    /// wire's ctrl-D)
    fn typed_reply(&mut self, wire: fn(String) -> Value) -> Option<Value> {
        let Some(first) = self.typed.pop_front() else { return Some(json!({"type": "quit"})) };
        let first = first.trim(); // the terminal's prompt read trims, so a block opener may be indented
        // a bare '>'-marker line (any whitespace between the chevrons) opens
        // the block, as the terminal's whitespace-collapse does
        let opener = first.split_whitespace().collect::<String>() == ">>";
        if !opener && !first.starts_with('>') {
            return Some(wire(first.to_string()));
        }
        // a '>>' first line opens a multi-line block, assembled here the way
        // the terminal assembles it: to the typed EOF, indentation kept
        let head = if opener { "" } else { first.strip_prefix(">>").unwrap_or(first).trim_start() };
        let mut block = vec![head.to_string()];
        loop {
            match self.typed.pop_front() {
                Some(next) if next.trim() == "EOF" => break,
                Some(next) => block.push(next),
                None => break,
            }
        }
        Some(wire(block.join("\n")))
    }

    /// how many prompt-gate requests the wire has delivered
    pub fn prompt_gates(&self) -> usize {
        self.prompt_gates
    }

    /// wait until `pattern` appears in what was drawn, answering gates as the
    /// wire delivers them; returns everything drawn through the match
    pub fn wait_for(&mut self, pattern: &str) -> String {
        let re = regex::Regex::new(pattern).expect("pattern");
        let deadline = Instant::now() + self.patience;
        loop {
            let drawn = self.drawn.lock().unwrap().clone();
            if let Some(m) = re.find(&drawn[self.seen.min(drawn.len())..]) {
                let end = self.seen.min(drawn.len()) + m.end();
                let seen = drawn[self.seen.min(drawn.len())..end].to_string();
                self.seen = end;
                return seen;
            }
            self.seen = drawn.len();
            assert!(Instant::now() < deadline, "timeout waiting for {pattern:?}; drawn:\n{drawn}");
            match self.lines.recv_timeout(Duration::from_millis(50)) {
                Ok(line) => self.answer(&line),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    panic!("the core hung up waiting for {pattern:?}; drawn:\n{drawn}")
                }
            }
        }
    }

    /// everything drawn so far, drawn-and-unseen included
    pub fn drawn(&self) -> String {
        self.drawn.lock().unwrap().clone()
    }

    /// answer the next gate (or event batch) if one arrives within `wait`;
    /// false when the core hung up. A typed-ahead gate answer crosses only
    /// when this (or `wait_for`/`finish`) drives the wire
    pub fn drive(&mut self, wait: Duration) -> bool {
        match self.lines.recv_timeout(wait) {
            Ok(line) => {
                self.answer(&line);
                true
            }
            Err(mpsc::RecvTimeoutError::Timeout) => true,
            Err(mpsc::RecvTimeoutError::Disconnected) => false,
        }
    }

    /// ctrl-C on the wire
    pub fn interrupt(&mut self) {
        if let Some(mut stdin) = self.stdin.as_ref() {
            let _ = writeln!(stdin, "{{\"type\": \"interrupt\"}}");
            let _ = stdin.flush();
        }
    }

    /// quit and wait; (exit code, drawn, stderr). No quit goes upfront: the
    /// typed queue answers the gates in order as their requests arrive, and
    /// the first gate past its end takes the quit --- the piped stdin's EOF,
    /// observed one gate later
    pub fn finish(mut self) -> (i32, String, String) {
        let deadline = Instant::now() + self.patience;
        loop {
            match self.lines.recv_timeout(Duration::from_millis(500)) {
                Ok(line) => self.answer(&line),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            assert!(Instant::now() < deadline, "the core did not exit; drawn:\n{}", self.drawn());
        }
        let out = self.child.wait().expect("wait").code().unwrap_or(-1);
        let drawn = self.drawn();
        let err = self.stderr.join().unwrap_or_default();
        (out, drawn, err)
    }
}

/// run the core on the wire with `input` as the typed lines (one per newline,
/// as the piped tests typed them), quit at the end; the drawn events are the
/// stdout, normalised
pub fn run_jsonl(env: &Env, args: &[&str], input: &str) -> Run {
    let mut robot = Robot::spawn(env, args);
    robot.send(input);
    let (code, drawn, err) = robot.finish();
    Run { code, stdout: env.norm(&strip_sgr(&drawn)), stderr: env.norm(&strip_sgr(&err)) }
}

/// the client's `-c`: submit `text`, pump the wire until the turn is over
/// (the core reaches the prompt again --- its second gate request), let the
/// session end, and map the turn's outcome to the exit code `-c` gives:
/// answered 0; a failed turn (`[error ...]`) 1; an interrupted one 130.
/// Approvals are declined (`{"type": "eof"}`), the prompt and ask-human
/// queues fed from `input`. (`$`/`$$` do not set the exit code: a shell
/// escape is not a turn outcome.)
pub fn run_one_shot(env: &Env, args: &[&str], text: &str) -> Run {
    run_one_shot_bin(env, &core_bin(), args, text)
}

/// the same, over a caller-chosen core binary (the install-layout tests point
/// this at their `bin/` copy, whose sibling toolbox the core must find)
pub fn run_one_shot_bin(env: &Env, bin: &Path, args: &[&str], text: &str) -> Run {
    let mut robot = Robot::spawn_one_shot_bin(env, bin, args);
    robot.send(text); // the prompt gate's answer: the once-text
    let deadline = Instant::now() + Duration::from_secs(20);
    while robot.prompt_gates() < 2 {
        assert!(Instant::now() < deadline, "the one-shot turn never ended");
        if !robot.drive(Duration::from_millis(100)) {
            break; // the core hung up (a startup failure): take its own exit
        }
    }
    let (code, drawn, err) = robot.finish();
    let plain = strip_sgr(&drawn);
    // the turn's outcome, from the notices a failed or interrupted turn
    // leaves (the wire has no turn-outcome event): an interrupt cuts short
    // ("[interrupted]"), a failure is any of the failure notices (the api
    // error, the stream error, the refusal)
    let failed = ["[api error", "[the model's reply was", "[the model produced no content"]
        .iter()
        .any(|w| plain.contains(w));
    let code = if plain.contains("[interrupted]") {
        130
    } else if failed {
        1
    } else {
        code
    };
    Run { code, stdout: env.norm(&plain), stderr: env.norm(&strip_sgr(&err)) }
}

/// the terminal's SGR sequences, for tests that match plain text
pub fn strip_sgr(text: &str) -> String {
    Regex::new(r"\x1b\[[0-9;]*m").unwrap().replace_all(text, "").into_owned()
}

// ---------------------------------------------------------------------------
// a static web server

/// serves fixed pages (path -> (content type, body)) to GET and POST; any other
/// path is a text/plain 404. every request path is recorded.
pub struct StaticServer {
    port: u16,
    pub hits: Arc<Mutex<Vec<String>>>,
    _accept: Acceptor,
}

impl StaticServer {
    pub fn start(pages: Vec<(&str, &str, String)>) -> StaticServer {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind static server");
        let pages: Arc<Vec<(String, String, String)>> =
            Arc::new(pages.into_iter().map(|(p, t, b)| (p.to_string(), t.to_string(), b)).collect());
        let hits = Arc::new(Mutex::new(Vec::new()));
        let shared = Arc::clone(&hits);
        let accept = Acceptor::spawn(listener, move |stream| {
            let (pages, hits) = (Arc::clone(&pages), Arc::clone(&shared));
            std::thread::spawn(move || {
                let _ = serve_static(stream, &pages, &hits);
            });
        });
        StaticServer { port: accept.port(), hits, _accept: accept }
    }

    pub fn base(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

fn serve_static(stream: TcpStream, pages: &[(String, String, String)], hits: &Mutex<Vec<String>>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut out = stream;
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
    let mut length = 0usize;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 || h.trim_end().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                length = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    hits.lock().unwrap().push(path.clone());
    let (status, ctype, data) = match pages.iter().find(|(p, _, _)| *p == path) {
        Some((_, t, b)) => ("200 OK", t.as_str(), b.as_str()),
        None => ("404 Not Found", "text/plain", "no such   page\nat all"),
    };
    write!(out, "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{data}", data.len())?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Error, ErrorKind};

    fn denied() -> FakeModel {
        FakeModel::from_bind(Err(Error::from(ErrorKind::PermissionDenied)))
    }

    fn panic_text(f: impl FnOnce() + std::panic::UnwindSafe) -> String {
        let err = std::panic::catch_unwind(f).expect_err("should panic");
        err.downcast_ref::<String>().cloned().or_else(|| err.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
    }

    #[test]
    fn conversations_finds_the_old_store_and_the_packages_but_not_archived_ones() {
        use microprotocol_util::locations::{agent_store_in, package_conversation, package_name};
        let env = Env::new_unix();
        let ms = env.ms();
        let entry = |text: &str| json!({"kind": "user", "text": text});
        write_conversation(&agent_store_in(&ms.join(".microspace")).join("2026-01-01-000000+0000-old"), &[entry("old")]);
        write_conversation(&package_conversation(&ms.join(package_name("engineer"))), &[entry("folder agent")]);
        write_conversation(&package_conversation(&ms.join("docs").join(package_name("notes.md"))), &[entry("file agent")]);
        write_conversation(&package_conversation(&ms.join("z_archive").join(package_name("gone"))), &[entry("archived")]);
        write_conversation(&package_conversation(&ms.join("docs/z_archive").join(package_name("gone-2"))), &[entry("archived deeper")]);
        let mut texts: Vec<String> = env.conversations().iter().map(|c| c[0]["text"].as_str().unwrap().to_string()).collect();
        texts.sort();
        assert_eq!(texts, ["file agent", "folder agent", "old"]);
    }

    #[test]
    fn conversations_walk_as_the_scan_does() {
        use microprotocol_util::locations::{package_conversation, package_suffix};
        let env = Env::new_unix();
        let ms = env.ms();
        let s = package_suffix();
        let entry = |text: &str| json!({"kind": "user", "text": text});
        let seed = |path: &str, text: &str| write_conversation(&package_conversation(&ms.join(format!("{path}{s}"))), &[entry(text)]);
        seed("engineer", "found");
        seed(".zshrc", "hidden package");
        seed("tmp/x", "under tmp");
        seed(".hidden/y", "under a hidden folder");
        seed(".microspace/AGENTS.md", "in .microspace");
        seed(".microspace/agents/old", "in the old store");
        seed(".microspace/mail/m", "in the mail");
        std::fs::create_dir_all(ms.join("inner/.microspace")).unwrap();
        seed("inner/z", "in a nested microspace");
        std::fs::create_dir_all(ms.join(format!("{s}/conversation"))).unwrap();
        std::os::unix::fs::symlink(ms.join(format!("engineer{s}")), ms.join(format!("linked{s}"))).unwrap();
        std::os::unix::fs::symlink(&ms, ms.join("docs-loop")).unwrap();
        let mut texts: Vec<String> = env.conversations().iter().map(|c| c[0]["text"].as_str().unwrap().to_string()).collect();
        texts.sort();
        assert_eq!(texts, ["found", "hidden package", "in .microspace", "under a hidden folder"]);
    }

    #[test]
    fn conversations_of_a_microspace_with_neither_layout_is_empty() {
        assert!(Env::new_unix().conversations().is_empty());
    }

    #[test]
    fn a_denied_bind_gives_an_unavailable_model() {
        let model = denied();
        assert!(!model.available());
        assert_eq!(model.port(), 0);
        assert_eq!(model.url("openai"), "http://127.0.0.1:0/openai");
        assert_eq!(model.remaining(), 0);
        assert!(TcpStream::connect(("127.0.0.1", model.port())).is_err(), "port 0 connects to nothing");
    }

    #[test]
    fn script_and_requests_on_an_unavailable_model_fail_fast_saying_why() {
        assert!(panic_text(|| denied().script(json!([{"text": "hi"}]))).contains(FAKE_MODEL_UNAVAILABLE));
        assert!(panic_text(|| { denied().requests(); }).contains(FAKE_MODEL_UNAVAILABLE));
        assert_eq!(FAKE_MODEL_UNAVAILABLE, "the fake model is unavailable: the sandbox denies bind");
    }

    #[test]
    fn another_bind_error_still_fails() {
        let text = panic_text(|| { FakeModel::from_bind(Err(Error::from(ErrorKind::AddrInUse))); });
        assert!(text.starts_with("bind fake model: "), "{text}");
    }

    #[test]
    fn the_minimal_defaults_pass_the_header_check() {
        use microprotocol_sandbox::config_tiers::{check_defaults, defaults_body, DefaultsCheck};
        let text = minimal_defaults();
        assert!(matches!(check_defaults(&text), DefaultsCheck::Unedited { ref version, .. } if version == env!("CARGO_PKG_VERSION")));
        assert_eq!(defaults_body(&text), MINIMAL_DEFAULTS_BODY);
    }

    #[test]
    fn dropping_an_env_removes_its_folder_even_with_a_protected_audit_file() {
        use microprotocol_util::audit::{append_to, Stamp, Who};
        let env = Env::new();
        let root = env.root.clone();
        let dir = root.join("state/fx-agents/audit");
        let who = Who::new(None, None, "/ms");
        append_to(&dir, &Stamp::now(), &who, "tool-call", serde_json::Map::new(), true).unwrap();
        drop(env);
        assert!(!root.exists(), "left behind: {}", root.display());
    }

    #[test]
    fn a_tiered_env_has_the_defaults_as_tier_1_and_the_fixture_as_tier_2() {
        let env = Env::new_tiered(None);
        assert_eq!(env.read("xdg/fx-agents/microspace.toml"), minimal_defaults());
        let fixture = env.read("xdg/fx-agents/microspace.local.toml");
        assert_eq!(fixture, env.tiered_fixture());
        let read_root = format!("rules = [\n  {{ action = \"allow\", op = \"files-read\", path = \"{}/\" }},\n", env.root.display());
        assert!(fixture.contains(&read_root), "{fixture}");
        let python = format!("python-path = \"{}\"\n", env.stub_python().display());
        assert!(fixture.contains(&python), "{fixture}");
        assert_eq!(fixture.replacen(&read_root, "rules = [\n", 1).replacen(&python, "", 1), env.default_global_config());
        // the stub is an executable that hands over to python3
        use std::os::unix::fs::PermissionsExt;
        let stub = env.stub_python();
        assert!(stub.starts_with(env.home()) && std::fs::metadata(&stub).unwrap().permissions().mode() & 0o111 != 0);
        assert_eq!(env.read("home/stub-bin/python3"), "#!/bin/sh\nexec python3 \"$@\"\n");
        assert_eq!(env.stub_python(), stub, "idempotent");
        // a caller's own defaults go in as given
        env.write_tiered_config(Some("# shipped\n"));
        assert_eq!(env.read("xdg/fx-agents/microspace.toml"), "# shipped\n");
        assert_eq!(env.read("xdg/fx-agents/microspace.local.toml"), fixture);
    }

    #[test]
    fn every_config_file_the_env_writes_is_config_v2() {
        use microprotocol_sandbox::config_tiers::{check_header, MICROSPACE_FORMAT};
        let env = Env::new_tiered(None);
        for rel in ["xdg/fx-agents/microspace.toml", "xdg/fx-agents/microspace.local.toml", "ms/.microspace/config.toml"] {
            let path = env.root.join(rel);
            let table = microprotocol_sandbox::toolbox_config::load_toml(&path).unwrap();
            check_header(&path, &table, MICROSPACE_FORMAT).unwrap();
        }
        assert!(env.default_global_config().starts_with(CONFIG_HEADER));
    }

    /// one HTTP/1.1 POST of `body` to `path` over the Unix socket, the whole response
    fn post_unix(socket: &Path, path: &str, body: &str) -> String {
        let mut stream = UnixStream::connect(socket).expect("connect");
        write!(stream, "POST {path} HTTP/1.1\r\nHost: fake\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    #[test]
    fn a_unix_url_round_trips_and_names_the_request_path() {
        let socket = Path::new("/tmp/a b/fm+1%2.sock");
        let url = unix_url(socket, "/openai");
        assert_eq!(url, "http+unix://%2Ftmp%2Fa%20b%2Ffm%2B1%252.sock/openai");
        assert_eq!(parse_unix_url(&url), Some((socket.to_path_buf(), "/openai".to_string())));
        assert_eq!(parse_unix_url("http+unix://%2Ftmp%2Fx.sock"), Some((PathBuf::from("/tmp/x.sock"), "/".to_string())));
        assert_eq!(parse_unix_url("http+unix://%2Ftmp%2Fx.sock/a/b?c=d"), Some((PathBuf::from("/tmp/x.sock"), "/a/b?c=d".to_string())));
        assert_eq!(parse_unix_url("http+unix://%2Ftmp%2Fx.sock?a=b"), Some((PathBuf::from("/tmp/x.sock"), "/?a=b".to_string())));
    }

    #[test]
    fn a_non_utf8_socket_path_is_encoded_by_its_bytes_not_lossily() {
        use std::os::unix::ffi::OsStrExt;
        let socket = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/a\xFFb.sock"));
        assert_eq!(unix_url(socket, "/openai"), "http+unix://%2Ftmp%2Fa%FFb.sock/openai");
        assert_eq!(parse_unix_url("http+unix://%2Ftmp%2Fa%FFb.sock/openai"), None, "the parser stays UTF-8 only");
    }

    #[test]
    fn start_unix_replaces_a_stale_file_of_its_own_name() {
        // a number the counter never reaches in a test run
        let n = u32::MAX - 7;
        let stale = std::env::temp_dir().join(format!("fm-{}-{n}.sock", std::process::id()));
        std::fs::write(&stale, b"stale").unwrap();
        let model = FakeModel::start_unix_numbered(n);
        assert_eq!(model.socket_path(), Some(stale.as_path()));
        drop(model);
        assert!(!stale.exists());
    }

    #[test]
    fn parse_unix_url_refuses_what_is_not_one() {
        for bad in ["http://127.0.0.1:1/openai", "unix:/tmp/x.sock", "http+unix:///openai", "http+unix://%2Ftmp%2", "http+unix://%2Ftmp%zz/x", "http+unix://%FF%FE/x"] {
            assert_eq!(parse_unix_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_unix_model_serves_the_same_bytes_and_records_requests() {
        let model = FakeModel::start_unix();
        let socket = model.socket_path().expect("a unix model has a socket").to_path_buf();
        assert!(model.available() && model.port() == 0 && socket.exists());
        assert_eq!(model.url("openai"), unix_url(&socket, "/openai"));
        assert_eq!(parse_unix_url(&model.url("anthropic")), Some((socket.clone(), "/anthropic".to_string())));
        model.script(json!([{"text": "hi"}, {"text": "there", "tools": [{"id": "t1", "name": "greet", "args": {"who": "x"}}]}]));
        let first = post_unix(&socket, "/openai", r#"{"q": 1}"#);
        assert!(first.starts_with("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked"), "{first}");
        assert!(first.contains("data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}") && first.contains("data: [DONE]"), "{first}");
        let second = post_unix(&socket, "/anthropic", "{}");
        assert!(second.contains("event: message_start") && second.contains("tool_use") && second.ends_with("0\r\n\r\n"), "{second}");
        let seen = model.requests();
        assert_eq!(seen.len(), 2);
        assert_eq!((seen[0]["path"].as_str(), seen[0]["body"].clone()), (Some("/openai"), json!({"q": 1})));
        assert_eq!(seen[1]["path"], "/anthropic");
        assert_eq!(model.remaining(), 0);
        drop(model);
        assert!(!socket.exists(), "the socket file goes with the model");
    }

    #[test]
    fn a_unix_model_reports_a_status_reply_and_two_models_do_not_share_a_socket() {
        let (a, b) = (FakeModel::start_unix(), FakeModel::start_unix());
        assert_ne!(a.socket_path(), b.socket_path());
        a.script(json!([{"status": 429}]));
        let response = post_unix(a.socket_path().unwrap(), "/openai", "{}");
        assert!(response.starts_with("HTTP/1.1 429 Error") && response.ends_with("{\"error\": \"nope\"}"), "{response}");
        assert!(b.requests().is_empty());
    }

    #[test]
    fn serve_unix_refuses_a_relative_a_too_long_and_a_taken_path() {
        assert!(panic_text(|| { FakeModel::serve_unix("fm.sock"); }).contains("must be absolute"));
        let long = std::env::temp_dir().join("x".repeat(MAX_SOCKET_PATH));
        let text = panic_text(|| { FakeModel::serve_unix(&long); });
        assert!(text.contains("over the 103") && text.contains("TMPDIR"), "{text}");
        let model = FakeModel::start_unix();
        let taken = model.socket_path().unwrap().to_path_buf();
        assert!(panic_text(move || { FakeModel::serve_unix(&taken); }).starts_with("bind fake model on "));
    }

    #[test]
    fn serve_unix_binds_the_given_path_at_the_limit() {
        let base = std::env::temp_dir().join(format!("fm-limit-{}", std::process::id()));
        let pad = MAX_SOCKET_PATH - base.as_os_str().len();
        let path = PathBuf::from(format!("{}{}", base.display(), "x".repeat(pad)));
        assert_eq!(path.as_os_str().len(), MAX_SOCKET_PATH);
        let model = FakeModel::serve_unix(&path);
        assert_eq!(model.socket_path(), Some(path.as_path()));
        drop(model);
        assert!(!path.exists());
    }

    #[test]
    fn an_env_on_a_unix_model_points_both_providers_at_it() {
        let env = Env::new_unix();
        let socket = env.model.socket_path().expect("unix").to_path_buf();
        let config = env.read("xdg/fx-agents/microspace.toml");
        assert!(config.contains(&format!("api-url  = \"{}\"", unix_url(&socket, "/openai"))), "{config}");
        assert!(config.contains(&format!("api-url  = \"{}\"", unix_url(&socket, "/anthropic"))), "{config}");
        let tiered = Env::new_tiered_unix(None);
        assert!(tiered.model.socket_path().is_some());
        assert!(tiered.read("xdg/fx-agents/microspace.local.toml").contains("http+unix://"));
        // the TCP Env is as it was
        assert!(!Env::new().default_global_config().contains("http+unix"));
    }

    /// outside the sandbox (the `outside_` name prefix puts it in the nextest outside profile):
    /// the sandbox denies a TCP bind
    #[test]
    fn outside_where_bind_works_the_model_serves() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a TCP bind: this test runs outside the sandbox only");
        let model = FakeModel::from_bind(Ok(listener));
        assert!(model.available() && model.port() != 0);
        model.script(json!([{"text": "hi"}]));
        assert_eq!(model.remaining(), 1);
        assert!(model.requests().is_empty());
    }
}

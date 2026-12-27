//! The fixture MCP server as a real process: the handshake, a call and a
//! crash, over its stdin and stdout.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::{json, Value};

const SERVER: &str = env!("CARGO_BIN_EXE_mcp-fixture-server");

struct Server {
    child: std::process::Child,
    lines: std::io::Lines<BufReader<std::process::ChildStdout>>,
}

impl Server {
    fn start(args: &[&str]) -> Server {
        let mut child = Command::new(SERVER).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        Server { child, lines }
    }

    fn send(&mut self, message: Value) {
        let stdin = self.child.stdin.as_mut().unwrap();
        writeln!(stdin, "{message}").unwrap();
        stdin.flush().unwrap();
    }

    fn next(&mut self) -> Option<Value> {
        self.lines.next().map(|l| serde_json::from_str(&l.unwrap()).unwrap())
    }

    /// one round trip, so the server is up and has set up its signals
    fn ready(&mut self) {
        self.send(json!({"jsonrpc": "2.0", "id": 0, "method": "ping"}));
        assert_eq!(self.next().unwrap()["result"], json!({}));
    }

    fn signal(&self, signal: i32) {
        // SAFETY: a signal to the child this struct owns, which is still unreaped
        assert_eq!(unsafe { libc::kill(self.child.id() as i32, signal) }, 0);
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // a test that fails must not leave a server that ignores its stdin behind
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn a_process_handshakes_lists_calls_and_ends_at_eof() {
    let mut s = Server::start(&["--spec", "2025-11-25"]);
    s.send(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}));
    assert_eq!(s.next().unwrap()["result"]["protocolVersion"], "2025-11-25");
    s.send(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "echo", "arguments": {"text": "over a pipe"}}}));
    assert_eq!(s.next().unwrap()["result"]["content"][0]["text"], "over a pipe");
    drop(s.child.stdin.take());
    assert!(s.child.wait().unwrap().success());
}

#[test]
fn the_crash_tool_ends_the_process_without_an_answer() {
    let mut s = Server::start(&[]);
    s.send(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "crash", "arguments": {}}}));
    assert!(s.next().is_none());
    assert_eq!(s.child.wait().unwrap().code(), Some(3));
}

#[test]
fn die_after_ends_the_process_after_that_many_requests() {
    let mut s = Server::start(&["--die-after", "1"]);
    s.send(json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}));
    assert_eq!(s.next().unwrap()["result"], json!({}));
    assert!(s.next().is_none());
    assert_eq!(s.child.wait().unwrap().code(), Some(4));
}

#[test]
fn ignore_eof_keeps_the_process_running_after_stdin_closes_until_it_is_signalled() {
    let mut s = Server::start(&["--ignore-eof"]);
    s.ready();
    drop(s.child.stdin.take());
    std::thread::sleep(Duration::from_millis(300));
    assert!(s.child.try_wait().unwrap().is_none(), "it must outlive the end of its input");
    s.signal(libc::SIGTERM);
    assert_eq!(s.child.wait().unwrap().signal(), Some(libc::SIGTERM), "SIGTERM ends it");
}

#[test]
fn ignore_sigterm_leaves_only_sigkill_to_end_the_process() {
    let mut s = Server::start(&["--ignore-eof", "--ignore-sigterm"]);
    s.ready();
    drop(s.child.stdin.take());
    s.signal(libc::SIGTERM);
    std::thread::sleep(Duration::from_millis(300));
    assert!(s.child.try_wait().unwrap().is_none(), "it must survive stdin closing and SIGTERM");
    s.signal(libc::SIGKILL);
    assert_eq!(s.child.wait().unwrap().signal(), Some(libc::SIGKILL));
}

#[test]
fn without_ignore_eof_the_process_ends_when_stdin_closes() {
    let mut s = Server::start(&[]);
    s.ready();
    drop(s.child.stdin.take());
    assert!(s.child.wait().unwrap().success());
}

#[test]
fn a_2026_process_answers_discover_and_rejects_an_unknown_version() {
    let mut s = Server::start(&["--spec", "2026-07-28"]);
    let meta = |version: &str| json!({"io.modelcontextprotocol/protocolVersion": version, "io.modelcontextprotocol/clientCapabilities": {}});
    s.send(json!({"jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": {"_meta": meta("2026-07-28")}}));
    let discover = s.next().unwrap();
    assert_eq!(discover["result"]["resultType"], "complete");
    s.send(json!({"jsonrpc": "2.0", "id": 2, "method": "server/discover", "params": {"_meta": meta("2099-01-01")}}));
    let refused = s.next().unwrap();
    assert_eq!(refused["error"]["code"], -32022);
    assert_eq!(refused["error"]["data"]["requested"], "2099-01-01");
}

#[test]
fn a_bad_flag_is_refused_with_status_2() {
    let status = Command::new(SERVER).arg("--bogus").stdin(Stdio::null()).stderr(Stdio::null()).status().unwrap();
    assert_eq!(status.code(), Some(2));
}

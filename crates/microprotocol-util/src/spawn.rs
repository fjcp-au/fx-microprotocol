//! Child spawning and result shaping: the one executor both the harness and
//! the toolbox use.
//!
//! Every child runs in its own session (setsid) and the whole tree is made
//! mortal: when the call ends the group is SIGKILLed, so no backgrounded
//! grandchild (`nohup ... & disown`) outlives the tool call --- that survival
//! was the persistence primitive in the 2026-09 escape report. A call cut
//! short (timeout, Ctrl-C, the parent's own SIGTERM) gets SIGTERM first and
//! SIGKILL after KILL_GRACE: a child that is itself a supervisor (the toolbox,
//! whose children sit in their own sessions) needs the TERM to pass the kill on.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::pyfmt::{char_len, take_chars};

pub const MAX_TOOL_RESULT_CHARS: usize = 10_000;
/// seconds: run-shell's model-chosen timeout is clamped to this
pub const MAX_SHELL_TIMEOUT: u64 = 1_800;
/// seconds between SIGTERM and SIGKILL when a tool call is cut short
pub const KILL_GRACE: u64 = 3;
/// anthropic caps an image at 5 MiB of BASE64, so the raw cap is 3/4 of that
pub const ATTACHMENT_MAX_BYTES: u64 = 5 * 1024 * 1024 * 3 / 4;
/// bytes kept per captured stream: past it the pipe is still drained (so the
/// child never blocks on a full pipe) but the bytes are dropped --- a `yes` or
/// a log flood must not grow the supervisor without bound. generous, because
/// the toolbox's JSON response travels through this same capture.
pub const MAX_CAPTURE_BYTES: usize = 8 * 1024 * 1024;

static ABORT: AtomicBool = AtomicBool::new(false);

extern "C" fn on_abort_signal(_: libc::c_int) {
    ABORT.store(true, Ordering::SeqCst);
}

/// route `sig` to the abort flag (async-signal-safe: one atomic store). the
/// harness routes SIGINT (Ctrl-C cuts the current call short); the toolbox
/// routes SIGTERM (the harness cutting it short).
pub fn install_abort_handler(sig: libc::c_int) {
    // SAFETY: the handler only performs an atomic store; sa_flags without
    // SA_RESTART so a blocked read returns EINTR and the caller re-checks.
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = on_abort_signal as *const () as usize;
        libc::sigemptyset(&mut action.sa_mask);
        action.sa_flags = 0;
        libc::sigaction(sig, &action, std::ptr::null_mut());
    }
}

pub fn abort_requested() -> bool {
    ABORT.load(Ordering::SeqCst)
}

/// consume a pending abort (true if there was one)
pub fn take_abort() -> bool {
    ABORT.swap(false, Ordering::SeqCst)
}

pub fn request_abort() {
    ABORT.store(true, Ordering::SeqCst);
}

#[derive(Debug, Clone)]
pub struct Completed {
    pub argv: Vec<String>,
    /// the exit code, or -signal for a signal death (Python's returncode)
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug)]
pub enum SpawnError {
    Timeout { stdout: String, stderr: String },
    /// the abort flag fired (Ctrl-C in the harness, SIGTERM in the toolbox)
    Aborted,
    Io(std::io::Error),
}

impl std::fmt::Display for SpawnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SpawnError::Timeout { .. } => f.write_str("timed out"),
            SpawnError::Aborted => f.write_str("aborted"),
            SpawnError::Io(e) => write!(f, "{e}"),
        }
    }
}

/// which pipe a chunk of output came from
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputStream {
    Stdout,
    Stderr,
}

/// a chunk of a child's output as it arrived, for a live view: raw bytes,
/// which may end inside a UTF-8 character (`utf8_complete_len`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputChunk {
    pub stream: OutputStream,
    pub bytes: Vec<u8>,
}

/// where `spawn_child_with_sink` sends each chunk. It never blocks the pipe:
/// the channel is unbounded, and it carries only the bytes the capture keeps,
/// so `MAX_CAPTURE_BYTES` per stream bounds it too. A receiver gone away is
/// fine; the capture carries on
pub type OutputSink = Sender<OutputChunk>;

/// the length of `bytes`' longest prefix that does not end inside a UTF-8
/// character: a live view sends that much and keeps the rest for the next
/// chunk. Invalid bytes count as complete (they decode lossily either way)
pub fn utf8_complete_len(bytes: &[u8]) -> usize {
    // a character is at most 4 bytes: look back at most 3 for its lead byte
    for back in 1..=bytes.len().min(3) {
        let b = bytes[bytes.len() - back];
        if b & 0xC0 == 0x80 {
            continue; // a continuation byte: keep looking for the lead
        }
        let need = match b {
            0xC0..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF7 => 4,
            _ => 1,
        };
        return if need > back { bytes.len() - back } else { bytes.len() };
    }
    bytes.len()
}

/// one captured stream: the kept bytes, and whether any were dropped
#[derive(Default)]
struct Capture {
    bytes:    Vec<u8>,
    overflow: bool,
}

impl Capture {
    /// keep what fits under `cap`; returns the part kept
    fn push<'a>(&mut self, chunk: &'a [u8], cap: usize) -> &'a [u8] {
        let room = cap.saturating_sub(self.bytes.len());
        if chunk.len() > room {
            self.overflow = true;
        }
        let kept = &chunk[..chunk.len().min(room)];
        self.bytes.extend_from_slice(kept);
        kept
    }

    fn text(&self) -> String {
        // tool output is arbitrary child bytes: decode permissively
        let mut text = String::from_utf8_lossy(&self.bytes).into_owned();
        if self.overflow {
            text.push_str(&format!("\n... (output truncated at capture: over {} bytes)", self.bytes.len()));
        }
        text
    }
}

type SharedCapture = Arc<Mutex<Capture>>;

fn collect(pipe: impl Read + Send + 'static, live: Option<(OutputStream, OutputSink)>) -> (SharedCapture, thread::JoinHandle<()>) {
    collect_capped(pipe, MAX_CAPTURE_BYTES, live)
}

fn collect_capped(mut pipe: impl Read + Send + 'static, cap: usize, live: Option<(OutputStream, OutputSink)>)
                  -> (SharedCapture, thread::JoinHandle<()>) {
    let buf = Arc::new(Mutex::new(Capture::default()));
    let capture = Arc::clone(&buf);
    let handle = thread::spawn(move || {
        let mut chunk = [0u8; 65_536];
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    let mut capture = capture.lock().expect("pipe buffer");
                    let kept = capture.push(&chunk[..n], cap);
                    if let (Some((stream, sink)), false) = (&live, kept.is_empty()) {
                        let _ = sink.send(OutputChunk { stream: *stream, bytes: kept.to_vec() });
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    });
    (buf, handle)
}

fn drain(buf: &SharedCapture, handle: thread::JoinHandle<()>, wait: Duration) -> String {
    let deadline = Instant::now() + wait;
    while !handle.is_finished() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    if handle.is_finished() {
        let _ = handle.join();
    }
    buf.lock().expect("pipe buffer").text()
}

/// run a child in its own session and make the whole tree mortal. `env` is the
/// caller's composition; None passes this process's own environment through.
pub fn spawn_child(argv: &[String], stdin: Option<&str>, timeout: Duration,
                   env: Option<&BTreeMap<String, String>>) -> Result<Completed, SpawnError> {
    spawn_child_with_sink(argv, stdin, timeout, env, None)
}

/// `spawn_child`, also sending each piece of output to `sink` as it arrives
/// (per stream, in order; every byte the capture keeps, and no other). The
/// result is the same as without a sink. The sink's last chunk has been sent
/// once this returns `Ok`; after a timeout or an abort a reader may still be
/// draining. The channel disconnects when the readers end and the caller has
/// dropped its own sender
pub fn spawn_child_with_sink(argv: &[String], stdin: Option<&str>, timeout: Duration,
                             env: Option<&BTreeMap<String, String>>, sink: Option<OutputSink>)
                             -> Result<Completed, SpawnError> {
    let opts = SpawnOptions { timeout: Some(timeout), pass_fd: None };
    spawn_child_with_options(argv, stdin, env, sink, &opts)
}

/// the fd number a child gets its `pass_fd` as
pub const PASS_FD: libc::c_int = 3;

/// the options `spawn_child_with_options` adds to the plain spawn
#[derive(Debug, Clone, Copy, Default)]
pub struct SpawnOptions {
    /// the deadline; `None` means none (a call that waits for a person, for
    /// hours); abort still cuts it short
    pub timeout: Option<Duration>,
    /// an open fd the child gets as fd `PASS_FD`: duplicated onto it in the
    /// child, and the original is not inherited. No other fd is. The caller
    /// keeps its own copy open, and keeps fd 3 occupied (a `/dev/null`
    /// placeholder at start), so `spawn` never takes it for its own pipes,
    /// whose copy in the child `dup2` would replace. Close-on-exec is cleared on fd 3, so it
    /// survives an exec (the sandbox wrapper's); a child that starts others
    /// sets it again itself
    pub pass_fd: Option<std::os::unix::io::RawFd>,
}

/// `spawn_child_with_sink` with `SpawnOptions`: an optional deadline and an
/// optional fd for the child
pub fn spawn_child_with_options(argv: &[String], stdin: Option<&str>, env: Option<&BTreeMap<String, String>>,
                                sink: Option<OutputSink>, opts: &SpawnOptions)
                                -> Result<Completed, SpawnError> {
    let pass_fd = opts.pass_fd;
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(env) = env {
        cmd.env_clear().envs(env);
    }
    // SAFETY: setsid is async-signal-safe and touches no Rust state
    unsafe {
        cmd.pre_exec(move || {
            if libc::setsid() < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if let Some(fd) = pass_fd {
                // dup2 onto a different fd clears close-on-exec; onto itself it
                // does nothing, so clear the flag by hand
                if fd == PASS_FD {
                    let flags = libc::fcntl(fd, libc::F_GETFD);
                    if flags < 0 || libc::fcntl(fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                } else if libc::dup2(fd, PASS_FD) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    let mut child = cmd.spawn().map_err(SpawnError::Io)?;
    let pid = child.id() as libc::pid_t;
    let live = |stream| sink.clone().map(|s| (stream, s));
    let (out_buf, out_handle) = collect(child.stdout.take().expect("stdout piped"), live(OutputStream::Stdout));
    let (err_buf, err_handle) = collect(child.stderr.take().expect("stderr piped"), live(OutputStream::Stderr));
    drop(sink);
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let bytes = text.as_bytes().to_vec();
        thread::spawn(move || {
            let _ = pipe.write_all(&bytes); // a child that never reads stdin is fine
        });
    }

    let deadline = opts.timeout.map(|t| Instant::now() + t);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => {
                terminate_group(pid, &mut child);
                return Err(SpawnError::Io(e));
            }
        }
        if abort_requested() {
            terminate_group(pid, &mut child);
            return Err(SpawnError::Aborted);
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            terminate_group(pid, &mut child);
            let stdout = drain(&out_buf, out_handle, Duration::from_secs(2));
            let stderr = drain(&err_buf, err_handle, Duration::from_secs(2));
            return Err(SpawnError::Timeout { stdout, stderr });
        }
        thread::sleep(Duration::from_millis(10));
    };
    signal_group(pid, libc::SIGKILL); // the tree dies with the call
    let stdout = drain(&out_buf, out_handle, Duration::from_secs(5));
    let stderr = drain(&err_buf, err_handle, Duration::from_secs(5));
    let code = status.code().unwrap_or_else(|| -status.signal().unwrap_or(0));
    Ok(Completed { argv: argv.to_vec(), code, stdout, stderr })
}

/// SIGTERM the child's group, give it KILL_GRACE to pass the kill on to its own
/// sessions and exit, then SIGKILL whatever is left of the group.
fn terminate_group(pid: libc::pid_t, child: &mut std::process::Child) {
    signal_group(pid, libc::SIGTERM);
    let deadline = Instant::now() + Duration::from_secs(KILL_GRACE);
    while Instant::now() < deadline {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    signal_group(pid, libc::SIGKILL);
    let _ = child.wait();
}

/// signal the child's process group; a group already gone is fine, and a group
/// we may not signal (EPERM --- seen inside a seatbelt sandbox) falls back to
/// the direct child.
pub fn signal_group(pid: libc::pid_t, sig: libc::c_int) {
    // SAFETY: plain syscalls on a pid we spawned
    unsafe {
        if libc::killpg(pid, sig) != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) {
            libc::kill(pid, sig);
        }
    }
}

/// the cwd row every command result opens with --- the child's cwd
pub fn cwd_row() -> String {
    match std::env::current_dir() {
        Ok(p) => format!("cwd: {}", p.display()),
        Err(_) => "cwd: (gone)".into(),
    }
}

/// exit code + captured streams, joined and truncated to the tool budget ---
/// the shared shape of every command/script result.
pub fn proc_result(proc: &Completed) -> String {
    let mut parts = vec![cwd_row(), format!("exit code: {}", proc.code)];
    if !proc.stdout.is_empty() {
        parts.push(format!("--- stdout ---\n{}", proc.stdout.trim_end()));
    }
    if !proc.stderr.is_empty() {
        parts.push(format!("--- stderr ---\n{}", proc.stderr.trim_end()));
    }
    let result = parts.join("\n");
    truncate_result(&result)
}

/// the tool budget: past MAX_TOOL_RESULT_CHARS characters, cut and say so
pub fn truncate_result(result: &str) -> String {
    if char_len(result) > MAX_TOOL_RESULT_CHARS {
        format!("{}\n... (truncated)", take_chars(result, MAX_TOOL_RESULT_CHARS))
    } else {
        result.to_string()
    }
}

/// run-shell's timeout, clamped to [1, MAX_SHELL_TIMEOUT].
pub fn shell_timeout(requested: i64) -> u64 {
    requested.clamp(1, MAX_SHELL_TIMEOUT as i64) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sv(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn runs_and_captures() {
        let p = spawn_child(&sv(&["sh", "-c", "cat; echo err >&2; exit 3"]), Some("hello"), Duration::from_secs(5), None).unwrap();
        assert_eq!(p.code, 3);
        assert_eq!(p.stdout, "hello");
        assert_eq!(p.stderr, "err\n");
        let r = proc_result(&p);
        assert!(r.contains("exit code: 3\n--- stdout ---\nhello\n--- stderr ---\nerr"));
    }

    #[test]
    fn times_out_and_kills_tree() {
        let t0 = Instant::now();
        let e = spawn_child(&sv(&["sh", "-c", "sleep 30 & sleep 30"]), None, Duration::from_millis(200), None).unwrap_err();
        assert!(matches!(e, SpawnError::Timeout { .. }));
        assert!(t0.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn background_grandchild_does_not_survive() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("m");
        let script = format!("(sleep 1; touch {}) >/dev/null 2>&1 & exit 0", marker.display());
        spawn_child(&sv(&["sh", "-c", &script]), None, Duration::from_secs(5), None).unwrap();
        thread::sleep(Duration::from_millis(1500));
        assert!(!marker.exists());
    }

    #[test]
    fn signal_death_is_negative() {
        let p = spawn_child(&sv(&["sh", "-c", "kill -9 $$"]), None, Duration::from_secs(5), None).unwrap();
        assert_eq!(p.code, -9);
    }

    #[test]
    fn capture_is_capped_but_drained() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (buf, handle) = collect_capped(std::io::Cursor::new(vec![b'y'; 100_000]), 1_000, Some((OutputStream::Stdout, tx)));
        let text = drain(&buf, handle, Duration::from_secs(5));
        assert!(text.starts_with(&"y".repeat(1_000)));
        assert!(text.ends_with("\n... (output truncated at capture: over 1000 bytes)"));
        // the sink got exactly what the capture kept
        let live: Vec<u8> = rx.iter().flat_map(|c| c.bytes).collect();
        assert_eq!(live, vec![b'y'; 1_000]);
        let (buf, handle) = collect_capped(std::io::Cursor::new(b"short".to_vec()), 1_000, None);
        assert_eq!(drain(&buf, handle, Duration::from_secs(5)), "short");
    }

    #[test]
    fn the_sink_sees_each_stream_in_order_and_the_result_is_unchanged() {
        let (tx, rx) = std::sync::mpsc::channel();
        let script = "printf 'one\\n'; printf 'oops\\n' >&2; sleep 0.2; printf 'two\\n'; exit 2";
        let p = spawn_child_with_sink(&sv(&["sh", "-c", script]), None, Duration::from_secs(5), None, Some(tx)).unwrap();
        let plain = spawn_child(&sv(&["sh", "-c", script]), None, Duration::from_secs(5), None).unwrap();
        assert_eq!((p.code, &p.stdout, &p.stderr), (plain.code, &plain.stdout, &plain.stderr));
        let chunks: Vec<OutputChunk> = rx.iter().collect(); // disconnected: the readers are done
        assert!(chunks.len() >= 3, "the sleep splits stdout: {chunks:?}");
        let of = |s| chunks.iter().filter(|c| c.stream == s).flat_map(|c| c.bytes.clone()).collect::<Vec<u8>>();
        assert_eq!((of(OutputStream::Stdout), of(OutputStream::Stderr)), (b"one\ntwo\n".to_vec(), b"oops\n".to_vec()));
        // the first stdout chunk arrived before the child ended
        assert_eq!(chunks.iter().find(|c| c.stream == OutputStream::Stdout).unwrap().bytes, b"one\n");
    }

    #[test]
    fn a_flood_with_a_sink_never_blocks_and_a_dropped_receiver_is_fine() {
        let (tx, rx) = std::sync::mpsc::channel();
        let p = spawn_child_with_sink(&sv(&["sh", "-c", "head -c 20000000 /dev/zero"]), None, Duration::from_secs(30), None, Some(tx)).unwrap();
        assert_eq!(p.code, 0);
        assert_eq!(rx.iter().map(|c| c.bytes.len()).sum::<usize>(), MAX_CAPTURE_BYTES);
        let (tx, rx) = std::sync::mpsc::channel();
        drop(rx);
        let p = spawn_child_with_sink(&sv(&["sh", "-c", "echo hi"]), None, Duration::from_secs(5), None, Some(tx)).unwrap();
        assert_eq!(p.stdout, "hi\n");
    }

    #[test]
    fn utf8_complete_len_stops_before_a_split_character() {
        let euro = "€".as_bytes(); // 3 bytes
        let snow = "🦀".as_bytes(); // 4 bytes
        assert_eq!(utf8_complete_len(b""), 0);
        assert_eq!(utf8_complete_len(b"abc"), 3);
        assert_eq!(utf8_complete_len(&[b"a", euro].concat()), 4);
        assert_eq!(utf8_complete_len(&[b"a", &euro[..1]].concat()), 1);
        assert_eq!(utf8_complete_len(&[b"a", &euro[..2]].concat()), 1);
        assert_eq!(utf8_complete_len(&[b"a", &snow[..3]].concat()), 1);
        assert_eq!(utf8_complete_len(snow), 4);
        assert_eq!(utf8_complete_len(&"é".as_bytes()[..1]), 0);
        // invalid bytes: a lone continuation run, a stray 0xFF, count as complete
        assert_eq!(utf8_complete_len(&[0x80, 0x80, 0x80, 0x80]), 4);
        assert_eq!(utf8_complete_len(&[b'a', 0xFF]), 2);
    }

    #[test]
    fn flooding_child_is_bounded() {
        let p = spawn_child(&sv(&["sh", "-c", "head -c 20000000 /dev/zero"]), None, Duration::from_secs(30), None).unwrap();
        assert_eq!(p.code, 0);
        assert!(p.stdout.len() < MAX_CAPTURE_BYTES + 100);
        assert!(p.stdout.ends_with("over 8388608 bytes)"));
    }

    /// an fd the child can read: a pipe holding `text`, its read end
    fn pipe_with(text: &str) -> std::os::unix::io::RawFd {
        let mut fds = [0 as libc::c_int; 2];
        // SAFETY: plain syscalls on fds made here; the fds are above 3, so the
        // dup onto 3 is a real move
        unsafe {
            assert_eq!(libc::pipe(fds.as_mut_ptr()), 0);
            assert_eq!(libc::write(fds[1], text.as_ptr().cast(), text.len()), text.len() as isize);
            libc::close(fds[1]);
            // keep it out of the low numbers, whatever the test binary has open
            let high = libc::fcntl(fds[0], libc::F_DUPFD_CLOEXEC, 100);
            libc::close(fds[0]);
            assert!(high >= 100);
            high
        }
    }

    #[test]
    fn the_child_gets_pass_fd_as_fd_3_and_no_other() {
        let fd = pipe_with("secret");
        let opts = SpawnOptions { timeout: Some(Duration::from_secs(5)), pass_fd: Some(fd) };
        // fd 3 reads back; the original number is closed in the child (a shell
        // test of fd `fd` fails to read); fds 4 to 9 are not open
        let script = format!("cat <&3; echo; (: <&{fd}) 2>/dev/null && echo ORIGINAL_OPEN; for n in 4 5 6 7 8 9; do (: <&$n) 2>/dev/null && echo OPEN_$n; done; exit 0");
        let p = spawn_child_with_options(&sv(&["sh", "-c", &script]), None, None, None, &opts).unwrap();
        assert_eq!(p.stdout, "secret\n", "{p:?}");
        // SAFETY: closing our own fd
        unsafe { libc::close(fd) };
    }

    // takes over fd 3 of the test process: safe under nextest (one process per test)
    #[test]
    fn pass_fd_already_3_stays_open_across_the_exec() {
        let mut fds = [0 as libc::c_int; 2];
        // SAFETY: plain syscalls on fds made here
        let three = unsafe {
            assert_eq!(libc::pipe(fds.as_mut_ptr()), 0);
            libc::write(fds[1], b"hi".as_ptr().cast(), 2);
            libc::close(fds[1]);
            // put the read end on exactly 3, close-on-exec set (as std makes them)
            if fds[0] != PASS_FD {
                libc::dup2(fds[0], PASS_FD);
                libc::close(fds[0]);
            }
            libc::fcntl(PASS_FD, libc::F_SETFD, libc::FD_CLOEXEC);
            PASS_FD
        };
        let opts = SpawnOptions { timeout: Some(Duration::from_secs(5)), pass_fd: Some(three) };
        let p = spawn_child_with_options(&sv(&["sh", "-c", "cat <&3"]), None, None, None, &opts).unwrap();
        // SAFETY: closing our own fd
        unsafe { libc::close(three) };
        assert_eq!(p.stdout, "hi", "{p:?}");
    }

    #[test]
    fn no_timeout_runs_past_the_old_default_and_a_timeout_still_applies() {
        // the old shortest wait here is the 200 ms the other test uses; a None
        // deadline outlives a Some one on the same command
        let slow = sv(&["sh", "-c", "sleep 1; echo done"]);
        let short = SpawnOptions { timeout: Some(Duration::from_millis(200)), pass_fd: None };
        assert!(matches!(spawn_child_with_options(&slow, None, None, None, &short), Err(SpawnError::Timeout { .. })));
        let none = SpawnOptions { timeout: None, pass_fd: None };
        let p = spawn_child_with_options(&slow, None, None, None, &none).unwrap();
        assert_eq!(p.stdout, "done\n");
    }

    #[test]
    fn clamps() {
        assert_eq!(shell_timeout(0), 1);
        assert_eq!(shell_timeout(99_999), 1_800);
    }
}

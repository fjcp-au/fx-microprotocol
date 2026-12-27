//! docs/fixtures/shell.jsonl round-trips through the serde types, and plays
//! as one shell: every line decodes and re-encodes to the same object, the
//! stream holds every frame of each link, and the process's frames keep the
//! shell's rules --- one command at a time, started in the order sent, its
//! output tagged while it runs, every `data` base64 (docs/shells.md).

#![allow(deprecated)] // the deprecated worker items stay decodable until the next major release

use std::collections::{BTreeSet, VecDeque};

use microprotocol::shell::{is_valid_label, plain_text, CommandState, Event, Input, Origin, ShellInfo, Stdin, WatcherEvent, WatcherInput, COMMAND_TEXT_MAX, SLEEP_MAX_SECS};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

const STREAM: &str = include_str!("../../../docs/fixtures/shell.jsonl");

fn decoded<T: DeserializeOwned + Serialize>(wire: &Value) -> T {
    let value: T = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("{e}: {wire}"));
    assert_eq!(&serde_json::to_value(&value).unwrap(), wire, "re-encoded differently");
    value
}

/// standard base64, padded
fn base64(data: &str) -> Vec<u8> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    assert!(!data.is_empty() && data.len().is_multiple_of(4), "padded: {data}");
    let body = data.trim_end_matches('=');
    assert!(data.len() - body.len() <= 2, "{data}");
    let mut bits = Vec::new();
    for c in body.bytes() {
        let six = ALPHABET.iter().position(|&a| a == c).unwrap_or_else(|| panic!("not base64: {data}"));
        bits.extend((0..6).rev().map(|i| (six >> i) & 1));
    }
    bits.chunks_exact(8).map(|byte| byte.iter().fold(0u8, |acc, &b| acc << 1 | b as u8)).collect()
}

fn event_type(event: &Event) -> &'static str {
    match event {
        Event::Ready { .. } => "shell-ready",
        Event::Output { .. } => "shell-output",
        Event::Started { .. } => "shell-started",
        Event::Done { .. } => "shell-done",
        Event::Exited { .. } => "shell-exited",
        Event::Sleep { .. } => "shell-sleep",
        Event::Wake { .. } => "shell-wake",
        Event::Unknown => panic!("a fixture decoded as Unknown"),
    }
}

fn input_type(input: &Input) -> &'static str {
    match input {
        Input::Run { .. } => "shell-run",
        Input::Interrupt {} => "shell-interrupt",
        Input::Cancel { .. } => "shell-cancel",
        Input::Input { .. } => "shell-input",
        Input::Resize { .. } => "shell-resize",
    }
}

fn watcher_event_type(event: &WatcherEvent) -> &'static str {
    match event {
        WatcherEvent::Output { .. } => "shell-output",
        WatcherEvent::Size { .. } => "shell-size",
        WatcherEvent::Command { .. } => "shell-command",
        WatcherEvent::Done { .. } => "shell-done",
        WatcherEvent::Unknown => panic!("a fixture decoded as Unknown"),
    }
}

fn watcher_input_type(input: &WatcherInput) -> &'static str {
    match input {
        WatcherInput::Input { .. } => "shell-input",
        WatcherInput::Resize { .. } => "shell-resize",
        WatcherInput::TakeControl { .. } => "shell-take-control",
        WatcherInput::Open { .. } => "shell-open",
        WatcherInput::Close { .. } => "shell-close",
        WatcherInput::Stop { .. } => "shell-stop",
    }
}

/// one shell process, as the harness sees it
#[derive(Default)]
struct Shell {
    ready: bool,
    exited: bool,
    queue: VecDeque<(String, Origin, Stdin)>,
    running: Option<String>,
    /// the running command's output, decoded
    output: Vec<u8>,
    /// each command's output, as the model would get it
    results: Vec<(String, String, i64)>,
    /// a queued command cancelled, its `shell-done` to come
    cancelled: Option<String>,
}

impl Shell {
    fn up(&mut self, input: Input, at: &str) {
        assert!(self.ready && !self.exited, "{at}: only to a live shell");
        match input {
            Input::Run { id, command, origin, stdin, cwd, .. } => {
                assert!(cwd.starts_with('/') && !command.is_empty(), "{at}");
                // the agent's commands get no keyboard; the human's get the terminal
                assert_eq!(stdin == Stdin::None, origin == Origin::Agent, "{at}");
                self.queue.push_back((id, origin, stdin));
            }
            Input::Input { data } => {
                base64(&data);
                assert!(self.running.is_some(), "{at}: keys only while a command runs");
            }
            Input::Interrupt {} => assert!(self.running.is_some(), "{at}"),
            Input::Cancel { id } => {
                let at_ = self.queue.iter().position(|(q, _, _)| *q == id).unwrap_or_else(|| panic!("{at}: cancels a queued one"));
                self.queue.remove(at_);
                self.cancelled = Some(id);
            }
            Input::Resize { rows, cols } => assert!(rows > 0 && cols > 0, "{at}"),
        }
    }

    fn down(&mut self, event: Event, at: &str) {
        assert!(!self.exited, "{at}: nothing after shell-exited");
        match event {
            Event::Ready { cwd } => {
                assert!(!self.ready && cwd.starts_with('/'), "{at}");
                self.ready = true;
            }
            Event::Output { id, data } => {
                let bytes = base64(&data);
                if !id.is_empty() {
                    assert_eq!(Some(&id), self.running.as_ref(), "{at}: tagged with the running command");
                    self.output.extend(bytes);
                }
            }
            Event::Started { id } => {
                assert!(self.running.is_none(), "{at}: one command at a time");
                let (next, _, _) = self.queue.pop_front().unwrap_or_else(|| panic!("{at}: nothing queued"));
                assert_eq!(id, next, "{at}: in the order sent");
                self.running = Some(id);
            }
            Event::Done { id, status, cwd } if self.cancelled.as_ref() == Some(&id) => {
                // dropped from the queue: never started, nothing printed
                assert!(status == 130 && cwd.starts_with('/'), "{at}");
                self.cancelled = None;
                self.results.push((id, String::new(), status));
            }
            Event::Done { id, status, cwd } => {
                assert_eq!(Some(&id), self.running.as_ref(), "{at}");
                assert!(cwd.starts_with('/'), "{at}");
                self.results.push((id, plain_text(&std::mem::take(&mut self.output)), status));
                self.running = None;
            }
            Event::Sleep { id, seconds } => {
                assert_eq!(Some(&id), self.running.as_ref(), "{at}: the running command sleeps");
                assert!(seconds.is_none_or(|s| s > 0 && s <= SLEEP_MAX_SECS), "{at}");
            }
            Event::Wake { id } => assert_eq!(Some(&id), self.running.as_ref(), "{at}: the running command wakes"),
            Event::Exited { .. } => {
                assert!(self.running.is_none() && self.queue.is_empty(), "{at}");
                self.exited = true;
            }
            Event::Unknown => unreachable!(),
        }
    }
}

#[test]
fn the_shell_fixture_round_trips_and_plays() {
    let mut seen = BTreeSet::new();
    let mut badges: Vec<u32> = Vec::new();
    let mut shell = Shell::default();
    for (n, line) in STREAM.lines().enumerate() {
        let at = format!("shell.jsonl line {}", n + 1);
        let fixture: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{at}: {e}"));
        let (link, dir, wire) = (fixture["link"].as_str().unwrap(), fixture["dir"].as_str().unwrap(), &fixture["wire"]);
        let name = match (link, dir) {
            ("process", "down") => {
                let event: Event = decoded(wire);
                let name = event_type(&event);
                shell.down(event, &at);
                name
            }
            ("process", "up") => {
                let input: Input = decoded(wire);
                let name = input_type(&input);
                shell.up(input, &at);
                name
            }
            ("watcher", "down") => {
                let event: WatcherEvent = decoded(wire);
                match &event {
                    WatcherEvent::Output { data, .. } => drop(base64(data)),
                    WatcherEvent::Command { origin, call, .. } => assert_eq!(*origin == Origin::Agent, !call.is_empty(), "{at}"),
                    WatcherEvent::Done { shell, cwd, .. } => assert!(cwd.is_some() || shell == "!", "{at}"),
                    _ => {}
                }
                watcher_event_type(&event)
            }
            ("watcher", "up") => {
                let input: WatcherInput = decoded(wire);
                if let WatcherInput::Close { shell } = &input {
                    assert_ne!(shell, "1", "{at}: shell 1 lives as long as the session");
                }
                watcher_input_type(&input)
            }
            ("summary", "down") => {
                let shells: Vec<ShellInfo> = decoded(&wire["shells"]);
                assert_eq!(shells.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["1", "2", "!"]);
                assert!(shells.iter().all(|s| s.sandboxed == (s.name != "!")), "{at}");
                for s in &shells {
                    check_command(s, &at);
                }
                let labels: Vec<&str> = shells.iter().filter_map(|s| s.label.as_deref()).collect();
                assert!(labels.iter().all(|l| is_valid_label(l)), "{at}: a label is a slug: {labels:?}");
                assert_eq!(labels.len(), labels.iter().collect::<BTreeSet<_>>().len(), "{at}: unique among the open shells");
                badges.push(shells.iter().map(ShellInfo::background_count).sum());
                "shells"
            }
            _ => panic!("{at}: link and dir"),
        };
        seen.insert(format!("{link} {dir} {name}"));
    }
    let expected: BTreeSet<String> = [
        "process down shell-ready", "process down shell-output", "process down shell-started", "process down shell-done",
        "process down shell-exited", "process down shell-sleep", "process down shell-wake", "process up shell-run", "process up shell-interrupt", "process up shell-cancel", "process up shell-input",
        "process up shell-resize", "summary down shells", "watcher down shell-output", "watcher down shell-size",
        "watcher down shell-command", "watcher down shell-done", "watcher up shell-input", "watcher up shell-resize",
        "watcher up shell-take-control", "watcher up shell-open", "watcher up shell-close", "watcher up shell-stop",
    ].iter().map(|s| s.to_string()).collect();
    assert_eq!(seen, expected, "every frame of every link, once at least");
    // the agent row's badge, per summary: the old shape (none), a background command and an uncollected
    // one, three ended ones and one uncollected, a running human line with one queued behind it (not background),
    // and two labelled shells, one with a background command
    assert_eq!(badges, [0, 2, 4, 0, 1, 0]);
    // what the model gets: the agent's command interrupted, the human's ls
    assert_eq!(shell.results, [("h1".to_string(), String::new(), 0),
                               ("h2".to_string(), "Compiling microprotocol\n^C\n".to_string(), 130),
                               ("h3".to_string(), "a.md  b.md\n".to_string(), 0),
                               ("h5".to_string(), String::new(), 130),
                               ("h4".to_string(), "^C\n".to_string(), 130)]);
}

/// what a summary's `command` must keep to, whatever its state (docs/shells.md, "The summary's `command`")
fn check_command(shell: &ShellInfo, at: &str) {
    let Some(command) = &shell.command else {
        assert!(shell.queued.is_none() && shell.uncollected.is_none(), "{at}: a count needs a command to count beside");
        return;
    };
    assert!(!command.text.is_empty() && command.text.chars().count() <= COMMAND_TEXT_MAX && !command.text.contains('\n'), "{at}");
    assert!(command.started.len() == 25 && command.started.as_bytes()[10] == b'T', "{at}: RFC 3339 to the second: {}", command.started);
    let ended = matches!(command.state, CommandState::Finished | CommandState::Failed | CommandState::Stopped);
    assert_eq!(ended, command.ended.is_some() && command.status.is_some(), "{at}: only an ended command has `ended` and `status`");
    assert_eq!(shell.busy, !ended, "{at}: busy while it queues, runs or is in the background");
    assert!(shell.queued.is_none() || matches!(command.state, CommandState::Running | CommandState::Background), "{at}: `queued` counts what waits behind a command that runs or is in the background");
    match command.state {
        CommandState::Finished => assert_eq!(command.status, Some(0), "{at}"),
        CommandState::Stopped => assert_eq!(command.status, Some(130), "{at}"),
        CommandState::Failed => assert!(command.status.is_some_and(|s| s != 0 && s != 130), "{at}"),
        _ => {}
    }
}

/// an older reader's `ShellInfo`: the 6.0.0 one, which has no `command`, `queued`, `uncollected` or `label`
#[derive(serde::Deserialize)]
struct ShellInfo600 {
    name: String,
    sandboxed: bool,
    busy: bool,
}

#[test]
fn a_reader_of_6_0_0_takes_the_new_summary_and_skips_what_it_does_not_know() {
    let mut summaries = 0;
    for line in STREAM.lines() {
        let fixture: Value = serde_json::from_str(line).unwrap();
        if fixture["link"] != "summary" {
            continue;
        }
        let old: Vec<ShellInfo600> = serde_json::from_value(fixture["wire"]["shells"].clone()).unwrap();
        let new: Vec<ShellInfo> = serde_json::from_value(fixture["wire"]["shells"].clone()).unwrap();
        assert_eq!(old.iter().map(|s| (s.name.as_str(), s.sandboxed, s.busy)).collect::<Vec<_>>(),
                   new.iter().map(|s| (s.name.as_str(), s.sandboxed, s.busy)).collect::<Vec<_>>());
        summaries += 1;
    }
    assert!(summaries >= 4);
}

/// an older reader's `shell-run`: the 6.3.0 one, which has no `label`
#[derive(serde::Deserialize)]
struct ShellRun630 {
    call: String,
    command: String,
    shell: Option<String>,
    timeout: u64,
}

/// an older reader's `shell-result`: the 6.3.0 one, which has no `label`
#[derive(serde::Deserialize)]
struct ShellResult630 {
    call: String,
    shell: String,
    id: String,
}

#[test]
fn a_reader_of_6_3_0_takes_a_labelled_run_and_result_and_skips_the_label() {
    let run = serde_json::json!({"type": "shell-run", "call": "c", "command": "cargo test", "shell": "cargo-build", "label": "cargo-test", "cwd": ".", "timeout": 600});
    let old: ShellRun630 = serde_json::from_value(run).unwrap();
    assert_eq!((old.call.as_str(), old.command.as_str(), old.shell.as_deref(), old.timeout), ("c", "cargo test", Some("cargo-build"), 600));
    let result = serde_json::json!({"type": "shell-result", "call": "c", "shell": "2", "label": "cargo-build", "id": "h13", "state": "running", "output": ""});
    let old: ShellResult630 = serde_json::from_value(result).unwrap();
    assert_eq!((old.call.as_str(), old.shell.as_str(), old.id.as_str()), ("c", "2", "h13"));
}

#[test]
fn a_reader_of_6_3_0_takes_a_run_with_sandboxed_and_skips_it() {
    for flag in [true, false] {
        let run = serde_json::json!({"type": "shell-run", "call": "c", "command": "ls", "shell": "!", "cwd": ".", "timeout": 30, "sandboxed": flag});
        let old: ShellRun630 = serde_json::from_value(run).unwrap();
        assert_eq!((old.call.as_str(), old.command.as_str(), old.shell.as_deref(), old.timeout), ("c", "ls", Some("!"), 30));
    }
}

/// `shell::Refusal` as a reader of 6.18.0 has it: no `sandboxed-host`
#[derive(Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Refusal618 {
    NoShell,
    LabelTaken,
    #[serde(other)]
    Other,
}

#[test]
fn a_reader_of_6_18_0_reads_the_sandboxed_host_refusal_as_other() {
    let refused = serde_json::json!({"type": "shell-refused", "call": "c", "reason": "sandboxed-host", "detail": "run-shell never reaches shell !"});
    let new: microprotocol::ui_events::Request = serde_json::from_value(refused).unwrap();
    assert!(matches!(&new, microprotocol::ui_events::Request::ShellRefused { reason: microprotocol::shell::Refusal::SandboxedHost, .. }));
    assert_eq!(serde_json::from_value::<Refusal618>(serde_json::json!("sandboxed-host")).unwrap(), Refusal618::Other);
    assert_eq!(serde_json::from_value::<Refusal618>(serde_json::json!("no-shell")).unwrap(), Refusal618::NoShell);
}

#[test]
fn a_state_a_newer_harness_sends_reads_as_unknown_and_an_old_summary_has_no_command() {
    let info: ShellInfo = serde_json::from_value(serde_json::json!({
        "name": "1", "sandboxed": true, "busy": true,
        "command": {"id": "h1", "text": "x", "origin": "agent", "state": "paused", "started": "2026-11-24T06:10:02+08:00"}
    })).unwrap();
    assert_eq!(info.command.unwrap().state, CommandState::Unknown);
    let old: ShellInfo = serde_json::from_value(serde_json::json!({"name": "1", "sandboxed": true, "busy": false})).unwrap();
    assert!(old.command.is_none() && old.queued.is_none() && old.uncollected.is_none() && old.label.is_none());
    assert_eq!(serde_json::to_value(&old).unwrap(), serde_json::json!({"name": "1", "sandboxed": true, "busy": false}), "nothing new is sent when absent");
    assert_eq!(old.background_count(), 0);
}

#[test]
fn only_a_background_or_ended_command_is_a_background_task() {
    for (state, background) in [(CommandState::Queued, false), (CommandState::Running, false), (CommandState::Background, true),
                                (CommandState::Finished, true), (CommandState::Failed, true), (CommandState::Stopped, true),
                                (CommandState::Unknown, false)] {
        assert_eq!(state.is_background(), background, "{state:?}");
    }
}

const FILE_SESSION: &str = include_str!("../../../docs/fixtures/file-session-shells.jsonl");

/// a file session carries shells as a folder session does (docs/file-sessions.md,
/// "Shells"): the same summary list and watcher frames, an editor session
#[test]
fn a_file_session_carries_shells_like_a_folder_session() {
    let mut seen = BTreeSet::new();
    for (n, line) in FILE_SESSION.lines().enumerate() {
        let at = format!("file-session-shells.jsonl line {}", n + 1);
        let fixture: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{at}: {e}"));
        let (link, dir, wire) = (fixture["link"].as_str().unwrap(), fixture["dir"].as_str().unwrap(), &fixture["wire"]);
        let name = match (link, dir) {
            ("summary", "down") => {
                assert_eq!(fixture["about"], "editor", "{at}");
                let shells: Vec<ShellInfo> = decoded(&wire["shells"]);
                assert_eq!(shells[0].name, "1", "{at}: shell 1 lives as long as the session");
                "shells"
            }
            ("watcher", "down") => watcher_event_type(&decoded::<WatcherEvent>(wire)),
            ("watcher", "up") => watcher_input_type(&decoded::<WatcherInput>(wire)),
            _ => panic!("{at}: link and dir"),
        };
        seen.insert(format!("{link} {dir} {name}"));
    }
    assert!(seen.contains("summary down shells") && seen.contains("watcher up shell-open") && seen.contains("watcher down shell-done"), "{seen:?}");
}

#[test]
fn a_reader_of_6_3_0_takes_a_run_with_worker_and_a_shell_with_status_and_skips_them() {
    let run = serde_json::json!({"type": "shell-run", "call": "c", "command": "ls", "shell": "!", "cwd": ".", "timeout": 30, "sandboxed": false, "worker": "20261201040310-q7m2"});
    let old: ShellRun630 = serde_json::from_value(run.clone()).unwrap();
    assert_eq!((old.call.as_str(), old.shell.as_deref(), old.timeout), ("c", Some("!"), 30));
    assert!(matches!(serde_json::from_value::<microprotocol::ui_events::Event>(run).unwrap(), microprotocol::ui_events::Event::ShellRun { worker: Some(_), .. }));
    let shells = serde_json::json!([{"name": "1", "sandboxed": true, "busy": true, "status": "running"}, {"name": "!", "sandboxed": false, "busy": false, "status": "needs-approval"}]);
    let old: Vec<ShellInfo600> = serde_json::from_value(shells.clone()).unwrap();
    assert_eq!(old.len(), 2);
    let new: Vec<ShellInfo> = serde_json::from_value(shells.clone()).unwrap();
    assert_eq!(new[0].status, Some(microprotocol::worker::WorkerStatus::Running));
    assert_eq!(new[1].status, Some(microprotocol::worker::WorkerStatus::NeedsApproval));
    assert_eq!(serde_json::to_value(&new).unwrap(), shells);
    let plain: ShellInfo = serde_json::from_value(serde_json::json!({"name": "1", "sandboxed": true, "busy": false})).unwrap();
    assert_eq!(plain.status, None);
    assert!(!serde_json::to_string(&plain).unwrap().contains("status"));
}

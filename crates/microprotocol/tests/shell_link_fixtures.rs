//! docs/fixtures/shell-link.jsonl round-trips through the serde types: the shell link's
//! frames, the control lines, and the two files of the agent's package
//! (docs/agent-shells.md). The fixture a toolbox's, a harness's or a macro harness's tests
//! read can never drift from the wire.

use microprotocol::shell_link::{LinkDown, LinkUp, ShellsDown, ShellsFile, ShellsUp, StoppedFile, FILE_VERSION, SHELLS_FD_ENV, SHELLS_FILE, STOPPED_FILE, TOOLBOX_SHELLS_PROTOCOL};
use microprotocol::ui_events::{Request, HARNESS_FEATURE_AGENT_SHELLS, HELLO_FEATURE_AGENT_SHELLS};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};

const STREAM: &str = include_str!("../../../docs/fixtures/shell-link.jsonl");

fn decoded<T: DeserializeOwned + Serialize>(n: usize, wire: &Value) -> T {
    let value: T = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("line {n}: {e}"));
    assert_eq!(&serde_json::to_value(&value).unwrap(), wire, "line {n}: re-encoded differently");
    value
}

#[test]
fn every_line_round_trips_and_every_frame_is_there() {
    let (mut up, mut down, mut control_down, mut control_up) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut files, mut stopped) = (0, 0);
    for (i, line) in STREAM.lines().enumerate() {
        let n = i + 1;
        let fixture: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("line {n}: {e}"));
        let wire = &fixture["wire"];
        match fixture["dir"].as_str().unwrap() {
            "up" => {
                let frame: LinkUp = decoded(n, wire);
                assert_ne!(frame, LinkUp::Unknown, "line {n}");
                up.push(frame);
            }
            "down" => {
                let frame: LinkDown = decoded(n, wire);
                assert_ne!(frame, LinkDown::Unknown, "line {n}");
                down.push(frame);
            }
            "control_down" => {
                let msg: ShellsDown = decoded(n, wire);
                assert_ne!(msg, ShellsDown::Unknown, "line {n}");
                control_down.push(msg);
            }
            "control_up" => {
                let msg: ShellsUp = decoded(n, wire);
                assert_ne!(msg, ShellsUp::Unknown, "line {n}");
                control_up.push(msg);
            }
            "shells_file" => {
                let file: ShellsFile = decoded(n, wire);
                assert_eq!(file.version, FILE_VERSION);
                files += 1;
            }
            "stopped_file" => {
                let file: StoppedFile = decoded(n, wire);
                assert_eq!(file.version, FILE_VERSION);
                stopped += 1;
            }
            other => panic!("line {n}: unknown dir {other}"),
        }
    }
    macro_rules! has {
        ($list:expr, $pat:pat) => {
            assert!($list.iter().any(|f| matches!(f, $pat)), "{}", stringify!($pat))
        };
    }
    has!(up, LinkUp::Reset);
    has!(up, LinkUp::Opened { .. });
    assert!(up.iter().any(|f| matches!(f, LinkUp::Opened { req, .. } if !req.is_empty())));
    assert!(up.iter().any(|f| matches!(f, LinkUp::OpenRefused { req, .. } if !req.is_empty())));
    has!(up, LinkUp::Output { .. });
    has!(up, LinkUp::Command { .. });
    has!(up, LinkUp::Done { .. });
    has!(up, LinkUp::Info { .. });
    has!(up, LinkUp::Closed { .. });
    has!(up, LinkUp::OpenRefused { .. });
    has!(down, LinkDown::Open { .. });
    has!(down, LinkDown::Close { .. });
    has!(down, LinkDown::TakeControl { .. });
    has!(down, LinkDown::Stop { .. });
    has!(down, LinkDown::Input { .. });
    has!(down, LinkDown::Resize { .. });
    has!(down, LinkDown::Line { .. });
    has!(control_down, ShellsDown::ShellsIdentity { agent_shells: true, .. });
    has!(control_down, ShellsDown::BusyShells { .. });
    has!(control_up, ShellsUp::BusyShells { .. });
    has!(control_up, ShellsUp::ShellsResumed { .. });
    assert_eq!((files, stopped), (1, 1));
}

#[test]
fn a_sandboxed_open_is_the_default_and_left_out() {
    let open: LinkDown = serde_json::from_value(json!({"type": "shell-open"})).unwrap();
    assert_eq!(open, LinkDown::Open { req: String::new(), sandboxed: true, rows: None, cols: None });
    assert_eq!(serde_json::to_value(&open).unwrap(), json!({"type": "shell-open"}));
}

#[test]
fn a_frame_a_later_release_adds_decodes_as_unknown() {
    assert_eq!(serde_json::from_value::<LinkUp>(json!({"type": "shell-future", "x": 1})).unwrap(), LinkUp::Unknown);
    assert_eq!(serde_json::from_value::<LinkDown>(json!({"type": "shell-future"})).unwrap(), LinkDown::Unknown);
    assert_eq!(serde_json::from_value::<ShellsDown>(json!({"type": "future"})).unwrap(), ShellsDown::Unknown);
    assert_eq!(serde_json::from_value::<ShellsUp>(json!({"type": "future"})).unwrap(), ShellsUp::Unknown);
    let busy: ShellsUp = serde_json::from_value(json!({"type": "busy_shells", "id": "b", "shells": [{"shell": "1", "command": "x", "later": 1}]})).unwrap();
    assert!(matches!(busy, ShellsUp::BusyShells { shells, .. } if !shells[0].resume));
}

#[test]
fn the_names_and_the_level_are_the_documented_ones() {
    assert_eq!(TOOLBOX_SHELLS_PROTOCOL, 11);
    assert_eq!(microprotocol::shell_link::TOOLBOX_FEATURE_AGENT_SHELLS, "agent-shells");
    assert_eq!(SHELLS_FD_ENV, "MICA_SHELLS_FD");
    assert_eq!((SHELLS_FILE, STOPPED_FILE), ("shells.json", "stopped.json"));
    assert_eq!((HELLO_FEATURE_AGENT_SHELLS, HARNESS_FEATURE_AGENT_SHELLS), ("agent-shells", "agent-shells"));
}

#[test]
fn the_harness_line_offers_agent_shells() {
    let harness: Request = serde_json::from_value(json!({"type": "harness", "features": ["shells", "agent-shells"]})).unwrap();
    assert!(harness.harness_offers(HARNESS_FEATURE_AGENT_SHELLS));
    let old: Request = serde_json::from_value(json!({"type": "harness", "features": ["shells"]})).unwrap();
    assert!(!old.harness_offers(HARNESS_FEATURE_AGENT_SHELLS));
}

#[test]
fn an_older_shells_file_reads_with_no_shells() {
    let file: ShellsFile = serde_json::from_value(json!({"version": 1})).unwrap();
    assert!(file.shells.is_empty());
    assert_eq!(ShellsFile::default().version, FILE_VERSION);
}

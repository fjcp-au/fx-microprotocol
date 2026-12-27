//! docs/fixtures/workers.jsonl: the workers' frames and files (docs/workers.md) ---
//! the summary's `workers`, a shell's `worker`, a client's `worker-output`,
//! `worker-stop` and the answer `worker-lines`, a line of the index, and the audit
//! `worker` `ran` entry.
//!
//! Each `wire` decodes into its type and re-encodes to the same object; the
//! older-reader tests read the same lines as a build that predates the workers.

#![allow(deprecated)] // the deprecated worker items stay decodable until the next major release

use microprotocol::agents::SummaryFields;
use microprotocol::shell::ShellInfo;
use microprotocol::worker::{self, Worker, WorkerKind, WorkerLines, WorkerOutput, WorkerState, WorkerStop};
use microprotocol_util::audit::{is_alert, is_notable, is_routine, EVENT_RAN, KIND_WORKER};
use serde::Deserialize;
use serde_json::Value;

const STREAM: &str = include_str!("../../../docs/fixtures/workers.jsonl");

fn lines(link: &str) -> Vec<Value> {
    let all: Vec<Value> = STREAM.lines().map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}"))).collect();
    all.into_iter().filter(|l| l["link"] == link).collect()
}

fn round_trips<T: serde::Serialize + for<'a> Deserialize<'a>>(link: &str) -> Vec<T> {
    let found = lines(link);
    assert!(!found.is_empty(), "no `{link}` lines");
    found
        .iter()
        .map(|l| {
            let value: T = serde_json::from_value(l["wire"].clone()).unwrap_or_else(|e| panic!("{e}: {l}"));
            assert_eq!(serde_json::to_value(&value).unwrap(), l["wire"], "re-encoded differently: {l}");
            value
        })
        .collect()
}

#[test]
fn the_summary_lists_the_workers_and_a_summary_without_them_leaves_the_field_out() {
    let summaries: Vec<SummaryFields> = round_trips("summary");
    let with = &summaries[0];
    let states: Vec<WorkerState> = with.workers.iter().map(|w| w.state).collect();
    // the shells are not in the list: they stay in `shells`, matched by `ShellInfo.worker`
    assert_eq!(states, [WorkerState::Running, WorkerState::Scheduled, WorkerState::Done]);
    assert!(with.workers.iter().all(|w| w.what != "shell" && w.kind != WorkerKind::Persistent));
    assert_eq!(with.workers[0].parent.as_deref(), Some("20261127022745-a1c0"), "a command's parent is its shell, whose worker id is the `shell-info`'s");
    assert!(summaries[1].workers.is_empty());
}

#[test]
fn a_worker_missing_a_field_does_not_fail_the_list_it_is_in() {
    let found = lines("lenient-summary");
    let summary: SummaryFields = serde_json::from_value(found[0]["wire"].clone()).unwrap();
    assert_eq!(summary.workers.len(), 3);
    assert_eq!(summary.workers[0].owner.as_ref().unwrap().microspace, "");
    assert_eq!(summary.workers[1].what, "");
    assert_eq!(summary.workers[2].state, WorkerState::Done);
}

#[test]
fn a_build_before_the_workers_reads_the_summary_and_the_shell_it_has() {
    #[derive(Debug, Deserialize)]
    struct Before {
        starter: Option<String>,
    }
    #[derive(Debug, Deserialize)]
    struct ShellBefore {
        name: String,
        sandboxed: bool,
        busy: bool,
        label: Option<String>,
    }
    for l in lines("summary") {
        let before: Before = serde_json::from_value(l["wire"].clone()).unwrap();
        assert_eq!(before.starter.as_deref(), Some("felix"));
    }
    for l in lines("shell-info") {
        let before: ShellBefore = serde_json::from_value(l["wire"].clone()).unwrap();
        assert!(before.sandboxed && !before.name.is_empty());
        assert_eq!(before.busy, before.label.is_some());
    }
}

#[test]
fn a_shell_names_its_worker() {
    let shells: Vec<ShellInfo> = round_trips("shell-info");
    assert_eq!(shells[0].worker.as_deref(), Some("20261127022745-a1c0"));
    assert_eq!(shells[1].worker, None);
}

#[test]
fn the_clients_frames_round_trip() {
    let outputs: Vec<WorkerOutput> = round_trips("worker-output");
    assert_eq!((outputs[0].lines, outputs[0].req.as_deref()), (Some(200), Some("r1")));
    assert_eq!((outputs[1].lines, outputs[1].req.as_deref()), (None, None));
    let stops: Vec<WorkerStop> = round_trips("worker-stop");
    assert_eq!(stops[0].worker, "20261127040310-q7m2");
    let answers: Vec<WorkerLines> = round_trips("worker-lines");
    assert!(answers[0].more && answers[0].lines.len() == 2 && !answers[1].more && answers[1].lines.is_empty());
}

#[test]
fn an_index_line_is_the_worker_as_json() {
    let found = lines("index-line");
    let workers: Vec<Worker> = round_trips("index-line");
    for (l, w) in found.iter().zip(&workers) {
        assert!(worker::is_valid_id(&w.id), "{}", w.id);
        assert!(w.is_ended());
        assert!(!worker::index_line(w).contains('\n'), "one line");
        assert_eq!(serde_json::from_str::<Value>(&worker::index_line(w)).unwrap(), l["wire"]);
    }
    assert_eq!(workers[0].exit_code, Some(101));
    assert!(workers[1].owner.is_none() && worker::macrospace_wide(&workers[1].what));
}

#[test]
fn the_ran_entry_is_what_the_helper_makes_and_is_neither_notable_nor_routine() {
    let entry = &lines("audit-ran")[0]["wire"];
    assert_eq!(entry["kind"], KIND_WORKER);
    assert_eq!(entry["event"], EVENT_RAN);
    let fields = worker::ran_fields("20261127180000-b7q4", "prompt", WorkerState::Running);
    for (key, value) in &fields {
        assert_eq!(&entry[key], value, "{key}");
    }
    assert_eq!(entry.as_object().unwrap().len(), fields.len() + 1, "the fields and the kind");
    assert!(!is_notable(entry) && !is_routine(entry) && !is_alert(entry));
}

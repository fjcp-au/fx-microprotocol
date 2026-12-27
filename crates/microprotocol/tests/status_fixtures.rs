//! the token tables of `docs/agent-status.md` and `docs/workers.md`, which scopekit copies:
//! a typo in one variant fails here

#![allow(deprecated)] // the deprecated worker items stay decodable until the next major release

use microprotocol::agents::AgentStatus as A;
use microprotocol::worker::{Worker, WorkerKind, WorkerState, WorkerStatus as W};

#[test]
fn every_agent_status_has_its_token_and_name() {
    let table = [
        (A::Exiting, "exiting", "Exiting"),
        (A::Restarting, "restarting", "Restarting"),
        (A::Starting, "starting", "Starting"),
        (A::NeedsApproval, "needs-approval", "Needs approval"),
        (A::HasQuestion, "has-question", "Has a question"),
        (A::StopsAfterTurn, "stops-after-turn", "Stopping after turn"),
        (A::Compacting, "compacting", "Compacting"),
        (A::WaitingOnWorker, "waiting-on-worker", "Tool running"),
        (A::WaitingOnAi, "waiting-on-ai", "Waiting on AI"),
        (A::ActiveElsewhere, "active-elsewhere", "Active elsewhere"),
        (A::Failed, "failed", "Failed"),
        (A::StoppedHasMail, "stopped-has-mail", "Stopped (has mail)"),
        (A::Stopped, "stopped", "Stopped"),
        (A::PausedTillReset, "paused-till-reset", "Paused till reset"),
        (A::PausedForCredit, "paused-for-credit", "Paused for credit"),
        (A::PausedByPacer, "paused-by-pacer", "Paused by pacer"),
        (A::Asleep, "asleep", "Asleep"),
        (A::Idle, "idle", "Idle"),
        (A::Exited, "exited", "Exited"),
        (A::Inactive, "inactive", "Inactive"),
        (A::Unknown, "unknown", "Unknown"),
    ];
    for (status, token, name) in table {
        assert_eq!(serde_json::to_value(status).unwrap(), token);
        assert_eq!(serde_json::from_value::<A>(serde_json::json!(token)).unwrap(), status);
        assert_eq!(status.name(), name);
    }
}

#[test]
fn every_worker_status_has_its_token_and_name() {
    let table = [
        (W::NeedsApproval, "needs-approval", "Needs approval"),
        (W::Stopping, "stopping", "Stopping"),
        (W::Starting, "starting", "Starting"),
        (W::Queued, "queued", "Queued"),
        (W::Running, "running", "Running"),
        (W::Idle, "idle", "Idle"),
        (W::Scheduled, "scheduled", "Scheduled"),
        (W::FailedHarness, "failed-harness", "Failed (harness's)"),
        (W::Failed, "failed", "Failed"),
        (W::Stopped, "stopped", "Stopped"),
        (W::Skipped, "skipped", "Skipped"),
        (W::Done, "done", "Done"),
        (W::Unknown, "unknown", "Unknown"),
    ];
    for (status, token, name) in table {
        assert_eq!(serde_json::to_value(status).unwrap(), token);
        assert_eq!(serde_json::from_value::<W>(serde_json::json!(token)).unwrap(), status);
        assert_eq!(status.name(), name);
    }
}

/// a `Worker` as a reader before 7.13 has it: no `status`
#[derive(serde::Deserialize)]
struct Worker712 {
    id: String,
    state: WorkerState,
}

#[test]
fn a_reader_before_7_13_takes_a_worker_with_status_and_skips_it() {
    let mut w = Worker::new("20261201040310-q7m2", WorkerKind::RunOnce, "command", "ls", WorkerState::Queued);
    w.status = Some(W::NeedsApproval);
    let old: Worker712 = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!((old.id.as_str(), old.state), ("20261201040310-q7m2", WorkerState::Queued));
}

#[test]
fn an_open_call_is_optional_and_left_out_when_absent() {
    use microprotocol::agents::{OpenCall, SummaryFields};
    assert_eq!(serde_json::to_string(&SummaryFields::default()).unwrap(), "{}");
    let text = r#"{"open_call":{"tool":"release-gate","call":"c17","more":2}}"#;
    let summary: SummaryFields = serde_json::from_str(text).unwrap();
    assert_eq!(summary.open_call, Some(OpenCall { tool: "release-gate".into(), call: "c17".into(), more: Some(2) }));
    assert_eq!(serde_json::to_string(&summary).unwrap(), text);
    // no other call open: `more` is left out
    let one: SummaryFields = serde_json::from_str(r#"{"open_call":{"tool":"run-shell","call":"c1"}}"#).unwrap();
    assert_eq!(one.open_call.as_ref().and_then(|c| c.more), None);
    assert_eq!(serde_json::to_string(&one).unwrap(), r#"{"open_call":{"tool":"run-shell","call":"c1"}}"#);
    // a field a newer build adds is skipped
    let newer: SummaryFields = serde_json::from_str(r#"{"open_call":{"tool":"a","call":"b","future":1}}"#).unwrap();
    assert_eq!(newer.open_call.map(|c| c.call), Some("b".to_string()));
}

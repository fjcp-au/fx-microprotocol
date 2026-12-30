//! docs/protocol-catalog.jsonl round-trips through the serde types: every
//! line decodes, re-encodes to the same object, and the catalog holds every
//! outbound event, gate request and inbound verb --- the catalog a client's
//! decoder tests read can never drift from the wire. (The recorded session
//! lives in fx-microharness, whose jsonl_mode checks it; the conversation
//! records it streams are docs/fixtures/', below.)

#![allow(deprecated)] // the deprecated worker items stay decodable until the next major release

use std::collections::BTreeSet;

use microprotocol::ui_events::{
    ContextKind, EditorContext, Event, GateReply, GateRequest, ReplayReason, Request, TextPosition, EDITOR_CONTEXT_TEXT_CAP,
};
use serde_json::Value;

const CATALOG: &str = include_str!("../../../docs/protocol-catalog.jsonl");

/// the conversation-record streams the spec shows (lines are `{dir, wire}`)
const STREAMS: [(&str, &str); 4] = [
    ("replay-stream", include_str!("../../../docs/fixtures/replay-stream.jsonl")),
    ("replay-stream-capped", include_str!("../../../docs/fixtures/replay-stream-capped.jsonl")),
    ("divider", include_str!("../../../docs/fixtures/divider.jsonl")),
    ("requests", include_str!("../../../docs/fixtures/requests.jsonl")),
];

/// the wire name of each event (exhaustive: a new variant fails to compile
/// here until it is named --- then the catalog must show it too)
fn event_type(event: &Event) -> &'static str {
    match event {
        Event::Hello { .. } => "hello",
        Event::Answer { .. } => "answer",
        Event::AnswerDelta { .. } => "answer-delta",
        Event::HistoryBegin { .. } => "history-begin",
        Event::History { .. } => "history",
        Event::HistoryDone { .. } => "history-done",
        Event::Entry { .. } => "entry",
        Event::Notice { .. } => "notice",
        Event::ThinkingDot => "thinking-dot",
        Event::ThinkingDelta { .. } => "thinking-delta",
        Event::ToolBanner { .. } => "tool-banner",
        Event::ToolOutput { .. } => "tool-output",
        Event::ToolResult { .. } => "tool-result",
        Event::Progress { .. } => "progress",
        Event::ProgressDone { .. } => "progress-done",
        Event::ActivityEvent { .. } => "activity-event",
        Event::Title { .. } => "title",
        Event::BlankLine => "blank-line",
        Event::ConversationChanged { .. } => "conversation-changed",
        Event::ConversationDivider { .. } => "conversation-divider",
        Event::ProviderChanged { .. } => "provider-changed",
        Event::CwdChanged { .. } => "cwd-changed",
        Event::AgentProgress { .. } => "agent-progress",
        Event::MetaChanged { .. } => "meta-changed",
        Event::Limit { .. } => "limit",
        Event::OpenFileViewer { .. } => "open-file-viewer",
        Event::OpenFileEditor { .. } => "open-file-editor",
        Event::ConversationDeleted { .. } => "conversation-deleted",
        Event::RestartRequested { .. } => "restart-requested",
        Event::SwitchRequested { .. } => "switch-requested",
        Event::AgentRenamed { .. } => "agent-renamed",
        Event::ViewInput { .. } => "view-input",
        Event::FileMoved { .. } => "file-moved",
        Event::ShellRun { .. } => "shell-run",
        Event::ShellWait { .. } => "shell-wait",
        Event::ShellInterrupt { .. } => "shell-interrupt",
        Event::StartAgent { .. } => "start-agent",
        Event::ListAgents { .. } => "list-agents",
        Event::UsageLimits(_) => "usage-limits",
        Event::UsageSpend(_) => "usage-spend",
        Event::Worker(_) => "worker",
        Event::WorkerSchedule { .. } => "worker-schedule",
        Event::WorkerCancel { .. } => "worker-cancel",
        Event::HarnessWorkers { .. } => "harness-workers",
        Event::PromptSchedule { .. } => "prompt-schedule",
        Event::PromptCancel { .. } => "prompt-cancel",
        Event::RemindersChanged {} => "reminders-changed",
        Event::McpTokenWanted { .. } => "mcp-token-wanted",
        Event::McpLogin { .. } => "mcp-login",
        Event::McpLogout { .. } => "mcp-logout",
        Event::ScheduledPrompts { .. } => "scheduled-prompts",
        Event::Pacing(_) => "pacing",
        Event::PacingSet { .. } => "pacing-set",
        Event::StopAfterTurn { .. } => "stop-after-turn",
        Event::CarryOn { .. } => "carry-on",
        Event::RedAlert { .. } => "red-alert",
        Event::AgentCommand { .. } => "agent-command",
        Event::EmergencyOn { .. } => "emergency-on",
        Event::EmergencyOff { .. } => "emergency-off",
        Event::ClaudeAccounts(_) => "claude-accounts",
        Event::ApprovalDeclined { .. } => "approval-declined",
        Event::Usage { .. } => "usage",
        Event::ContextStatus { .. } => "context-status",
        Event::PrepareColdResult { .. } => "prepare-cold-result",
        Event::Unknown => panic!("a fixture decoded as Unknown"),
    }
}

fn request_type(request: &GateRequest) -> &'static str {
    match request {
        GateRequest::Prompt { .. } => "prompt",
        GateRequest::Approve { .. } => "approve",
        GateRequest::Reply { .. } => "reply",
        GateRequest::Shell { .. } => "shell",
    }
}

/// the inbound verbs a client sends (`eof` answers a gate without hanging
/// up: the client owns no terminal --- the core runs the escape itself)
fn reply_type(reply: &GateReply) -> &'static str {
    match reply {
        GateReply::Line { .. } => "line",
        GateReply::Pause => "pause",
        GateReply::Unpause => "unpause",
        GateReply::Quit => "quit",
        GateReply::Decision { .. } => "decision",
        GateReply::Answer { .. } => "answer",
        GateReply::Shell { .. } => "shell",
        GateReply::Interrupted => "interrupted",
        GateReply::Eof => "eof",
    }
}

/// the inbound requests that answer no gate
fn ungated_type(request: &Request) -> &'static str {
    match request {
        Request::Replay { .. } => "replay",
        Request::ReplayMore { .. } => "replay-more",
        Request::Harness { .. } => "harness",
        Request::Editors { .. } => "editors",
        Request::ViewEvent { .. } => "view-event",
        Request::FileMoved { .. } => "file-moved",
        Request::ShellResult { .. } => "shell-result",
        Request::ShellRefused { .. } => "shell-refused",
        Request::AgentStarted { .. } => "agent-started",
        Request::StartRefused { .. } => "start-refused",
        Request::Agents { .. } => "agents",
        Request::UrgentMail { .. } => "urgent-mail",
        Request::HarnessEvent { .. } => "harness-event",
        Request::StopPending { .. } => "stop-pending",
        Request::McpToken { .. } => "mcp-token",
        Request::WorkerDue { .. } => "worker-due",
        Request::WorkerScheduled { .. } => "worker-scheduled",
        Request::WorkerCancelled { .. } => "worker-cancelled",
        Request::WorkerRefused { .. } => "worker-refused",
        Request::PromptScheduled { .. } => "prompt-scheduled",
        Request::PromptCancelled { .. } => "prompt-cancelled",
        Request::PromptRefused { .. } => "prompt-refused",
        Request::RenameAgent { .. } => "rename-agent",
        Request::Place { .. } => "place",
        Request::PacingAnswer { .. } => "pacing-answer",
        Request::StopAnswer { .. } => "stop-answer",
        Request::AgentCommandResult { .. } => "agent-command-result",
        Request::EmergencyResult { .. } => "emergency-result",
        Request::ShellsResumed { .. } => "shells-resumed",
        Request::PrepareCold { .. } => "prepare-cold",
    }
}

const OUT_TYPES: [&str; 68] = [
    "prompt-schedule", "prompt-cancel", "reminders-changed", "scheduled-prompts", "mcp-token-wanted", "mcp-login", "mcp-logout",
    "hello", "answer", "answer-delta", "history-begin", "history", "history-done", "entry", "conversation-divider", "notice", "thinking-dot", "thinking-delta", "tool-banner", "tool-output", "tool-result", "progress", "progress-done", "activity-event", "title",
    "blank-line", "conversation-changed", "provider-changed", "cwd-changed", "agent-progress", "meta-changed", "limit", "open-file-viewer", "open-file-editor", "conversation-deleted", "restart-requested", "switch-requested", "agent-renamed",
    "view-input", "file-moved", "shell-run", "shell-wait", "shell-interrupt", "start-agent", "list-agents", "approval-declined", "usage", "context-status", "usage-limits", "usage-spend", "worker", "worker-schedule", "worker-cancel", "harness-workers", "pacing", "pacing-set", "stop-after-turn", "carry-on", "red-alert", "agent-command", "emergency-on", "emergency-off", "claude-accounts", "prompt", "approve", "reply", "shell", "prepare-cold-result",
];
const IN_TYPES: [&str; 41] = ["mcp-token", "prompt-scheduled", "prompt-cancelled", "prompt-refused", "line", "pause", "unpause", "quit", "decision", "answer", "shell", "interrupted", "interrupt", "interrupt (bare)", "eof", "replay",
                              "replay-more", "harness", "editors", "view-event", "file-moved",
                              "shell-result", "shell-refused", "agent-started", "start-refused", "agents", "urgent-mail", "harness-event", "stop-pending", "rename-agent",
                              "worker-due", "worker-scheduled", "worker-cancelled", "worker-refused", "place", "pacing-answer", "stop-answer", "agent-command-result", "emergency-result", "shells-resumed", "prepare-cold"];
const UNGATED_TYPES: [&str; 30] = ["mcp-token", "prompt-scheduled", "prompt-cancelled", "prompt-refused", "replay", "replay-more", "harness", "editors", "view-event", "file-moved", "shell-result", "shell-refused",
                               "agent-started", "start-refused", "agents", "urgent-mail", "harness-event", "stop-pending", "rename-agent",
                               "worker-due", "worker-scheduled", "worker-cancelled", "worker-refused", "place", "pacing-answer", "stop-answer", "agent-command-result", "emergency-result", "shells-resumed", "prepare-cold"];
const REQUEST_TYPES: [&str; 4] = ["prompt", "approve", "reply", "shell"];

/// re-encoding gives back the fixture's object (key order aside)
fn same<T: serde::Serialize>(decoded: &T, wire: &Value) {
    assert_eq!(&serde_json::to_value(decoded).unwrap(), wire, "re-encoded differently");
}

/// one fixture line's wire object: decoded, re-encoded, named
fn check(dir: &str, wire: &Value) -> String {
    let kind = wire["type"].as_str().unwrap_or("");
    match dir {
        "out" if REQUEST_TYPES.contains(&kind) => {
            let request: GateRequest = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("{e}: {wire}"));
            same(&request, wire);
            request_type(&request).into()
        }
        "out" => {
            let event: Event = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("{e}: {wire}"));
            same(&event, wire);
            event_type(&event).into()
        }
        "in" if wire == "interrupt" => "interrupt (bare)".into(),
        "in" if kind == "interrupt" => "interrupt".into(),
        "in" if UNGATED_TYPES.contains(&kind) => {
            let request: Request = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("{e}: {wire}"));
            same(&request, wire);
            ungated_type(&request).into()
        }
        "in" => {
            let reply: GateReply = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("{e}: {wire}"));
            same(&reply, wire);
            reply_type(&reply).into()
        }
        _ => panic!("dir is out or in: {dir}"),
    }
}

#[test]
fn every_catalog_line_round_trips_and_the_catalog_is_complete() {
    let (mut out_seen, mut in_seen) = (BTreeSet::new(), BTreeSet::new());
    for (n, line) in CATALOG.lines().enumerate() {
        let fixture: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("line {}: {e}", n + 1));
        let (case, dir) = (fixture["case"].as_str().unwrap(), fixture["dir"].as_str().unwrap());
        assert_eq!(case, "catalog", "line {}: the catalog holds catalog lines only (the recorded session is fx-microharness's)", n + 1);
        let name = check(dir, &fixture["wire"]);
        match dir {
            "out" => out_seen.insert(name),
            "in" => in_seen.insert(name),
            _ => panic!("line {}: dir is out or in: {dir}", n + 1),
        };
    }
    assert_eq!(out_seen, OUT_TYPES.iter().map(|s| s.to_string()).collect(), "every outbound type, once at least");
    assert_eq!(in_seen, IN_TYPES.iter().map(|s| s.to_string()).collect(), "every inbound verb, once at least");
}

#[test]
fn the_record_streams_round_trip() {
    for (name, text) in STREAMS {
        let kinds: Vec<String> = text.lines().enumerate().map(|(n, line)| {
            let fixture: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{name} line {}: {e}", n + 1));
            check(fixture["dir"].as_str().unwrap(), &fixture["wire"])
        }).collect();
        let outbound: Vec<&String> =
            text.lines().zip(&kinds).filter(|(line, _)| line.contains(r#""dir":"out""#)).map(|(_, kind)| kind).collect();
        brackets(name, &outbound);
        let at = |kind: &str| kinds.iter().position(|k| k == kind);
        match name {
            // the session start's replay, before the first prompt
            "replay-stream" | "replay-stream-capped" => assert!(at("history-done") < at("prompt"), "{name}"),
            // every divider is followed by its switch's replay
            "divider" => {
                for (i, kind) in outbound.iter().enumerate().filter(|(_, k)| **k == "conversation-divider") {
                    assert_eq!(outbound[i + 1], "history-begin", "{name}: outbound line {i}: {kind} without a replay");
                }
            }
            "requests" => assert!(kinds.iter().any(|k| k == "entry"), "{name}"),
            _ => panic!("no rule for stream {name}"),
        }
    }
}

/// every `history` sits inside a `history-begin` ... `history-done` bracket,
/// and nothing but `history` does
fn brackets(name: &str, outbound: &[&String]) {
    let mut open = false;
    for (i, kind) in outbound.iter().enumerate() {
        match kind.as_str() {
            "history-begin" => assert!(!open, "{name}: outbound line {i}: a bracket inside a bracket"),
            "history" => assert!(open, "{name}: outbound line {i}: history outside a bracket"),
            "history-done" => assert!(open, "{name}: outbound line {i}: history-done with no history-begin"),
            other => assert!(!open, "{name}: outbound line {i}: {other} inside a bracket"),
        }
        open = match kind.as_str() {
            "history-begin" => true,
            "history-done" => false,
            _ => open,
        };
    }
    assert!(!open, "{name}: a bracket never closed");
}

#[test]
fn a_replay_reason_tolerates_unknown_values_and_the_requests_default() {
    let reason = |line: &str| match serde_json::from_str::<Event>(line).unwrap() {
        Event::HistoryBegin { reason, .. } => reason,
        other => panic!("not a history-begin: {other:?}"),
    };
    assert_eq!(reason(r#"{"type":"history-begin","conversation":"c","reason":"more"}"#), ReplayReason::More);
    // a newer sender's reason reads as a whole replay
    assert_eq!(reason(r#"{"type":"history-begin","conversation":"c","reason":"resync"}"#), ReplayReason::Request);
    // a history-begin names its conversation
    assert!(serde_json::from_str::<Event>(r#"{"type":"history-begin","reason":"start"}"#).is_err());
    // the bare requests: no tag, count or conversation, and they stay that way
    for line in [r#"{"type":"replay"}"#, r#"{"type":"replay-more","before":15}"#] {
        let request: Request = serde_json::from_str(line).unwrap();
        assert_eq!(serde_json::to_string(&request).unwrap(), line);
    }
    assert_eq!(
        serde_json::from_str::<Request>(r#"{"type":"replay-more","before":15}"#).unwrap(),
        Request::ReplayMore { before: 15, count: 0, conversation: String::new(), tag: String::new() }
    );
    // a gate reply reader sees no gate reply in them
    assert!(serde_json::from_str::<GateReply>(r#"{"type":"replay"}"#).is_err());
}

#[test]
fn the_harness_line_names_what_the_harness_offers() {
    use microprotocol::ui_events::HARNESS_FEATURE_VIEWER;
    let line = r#"{"type":"harness","features":["viewer"]}"#;
    let harness: Request = serde_json::from_str(line).unwrap();
    assert_eq!(serde_json::to_string(&harness).unwrap(), line);
    assert!(harness.harness_offers(HARNESS_FEATURE_VIEWER));
    assert!(!harness.harness_offers("editor"));
    // a line with no features, and a line that isn't the harness's, offer nothing
    let bare: Request = serde_json::from_str(r#"{"type":"harness"}"#).unwrap();
    assert!(!bare.harness_offers(HARNESS_FEATURE_VIEWER));
    assert!(!Request::Replay { tag: String::new() }.harness_offers(HARNESS_FEATURE_VIEWER));
    // a gate reply reader sees no gate reply in it
    assert!(serde_json::from_str::<GateReply>(line).is_err());
    let event: Event = serde_json::from_str(r#"{"type":"open-file-viewer","path":"docs/a.md"}"#).unwrap();
    assert_eq!(event, Event::OpenFileViewer { path: "docs/a.md".into(), window: false });
}

#[test]
fn open_file_viewer_carries_window_only_when_true() {
    // today's line is unchanged: no `window` when false
    let plain = Event::OpenFileViewer { path: "docs/a.md".into(), window: false };
    assert_eq!(serde_json::to_string(&plain).unwrap(), r#"{"type":"open-file-viewer","path":"docs/a.md"}"#);
    // true is sent, and round-trips
    let windowed = Event::OpenFileViewer { path: "docs/a.md".into(), window: true };
    let line = serde_json::to_string(&windowed).unwrap();
    assert_eq!(line, r#"{"type":"open-file-viewer","path":"docs/a.md","window":true}"#);
    assert_eq!(serde_json::from_str::<Event>(&line).unwrap(), windowed);
    // an old line decodes with window false
    let old: Event = serde_json::from_str(r#"{"type":"open-file-viewer","path":"docs/a.md"}"#).unwrap();
    assert_eq!(old, plain);
    // the harness line can offer the feature
    let harness: Request = serde_json::from_str(r#"{"type":"harness","features":["viewer","viewer-window"]}"#).unwrap();
    assert!(harness.harness_offers(microprotocol::ui_events::HARNESS_FEATURE_VIEWER_WINDOW));
    assert!(!harness.harness_offers("editor"));
}

#[test]
fn start_agent_is_offered_by_the_harness_line_and_answered_by_req() {
    use microprotocol::agents::{AgentState, Role, StartRefusal};
    use microprotocol::ui_events::{HARNESS_FEATURE_START_AGENT, HARNESS_FEATURE_VIEWER, ORIGIN_AGENT, ORIGIN_HARNESS, ORIGIN_MAIL};
    let harness: Request = serde_json::from_str(r#"{"type":"harness","features":["viewer","start-agent"]}"#).unwrap();
    assert!(harness.harness_offers(HARNESS_FEATURE_START_AGENT) && harness.harness_offers(HARNESS_FEATURE_VIEWER));
    let viewer_only: Request = serde_json::from_str(r#"{"type":"harness","features":["viewer"]}"#).unwrap();
    assert!(!viewer_only.harness_offers(HARNESS_FEATURE_START_AGENT));
    assert_eq!((HARNESS_FEATURE_START_AGENT, ORIGIN_AGENT), ("start-agent", "agent"));
    assert_ne!(ORIGIN_AGENT, ORIGIN_MAIL);
    assert_eq!(ORIGIN_HARNESS, "harness");
    assert!(ORIGIN_HARNESS != ORIGIN_MAIL && ORIGIN_HARNESS != ORIGIN_AGENT);
    // the microspace is left out for the caller's own
    let line = r#"{"type":"start-agent","req":"toolu_01A","name":"review","provider":"anthropic","model":"opus","role":"review","task":"read docs/a.md"}"#;
    let event: Event = serde_json::from_str(line).unwrap();
    assert_eq!(
        event,
        Event::StartAgent { req: "toolu_01A".into(), microspace: None, name: "review".into(), provider: "anthropic".into(), model: "opus".into(), role: Role::new("review"), task: "read docs/a.md".into(), tier: None, home: None }
    );
    assert_eq!(serde_json::to_string(&event).unwrap(), line);
    let bare: Event = serde_json::from_str(r#"{"type":"list-agents","req":"toolu_01B"}"#).unwrap();
    assert_eq!(bare, Event::ListAgents { req: "toolu_01B".into(), microspace: None });
    assert_eq!(serde_json::to_string(&bare).unwrap(), r#"{"type":"list-agents","req":"toolu_01B"}"#);
    // an answer with only what is required decodes; a refusal's list is optional
    let refused: Request = serde_json::from_str(r#"{"type":"start-refused","req":"toolu_01A","reason":"name-taken"}"#).unwrap();
    assert_eq!(refused, Request::StartRefused { req: "toolu_01A".into(), reason: StartRefusal::NameTaken, detail: String::new(), active: vec![] });
    let agents: Request = serde_json::from_str(r#"{"type":"agents","req":"toolu_01B"}"#).unwrap();
    assert_eq!(agents, Request::Agents { req: "toolu_01B".into(), agents: vec![] });
    let entry: Request = serde_json::from_str(r#"{"type":"agents","req":"x","agents":[{"name":"a","address":"mitp/a","state":"hovering"}]}"#).unwrap();
    let Request::Agents { agents, .. } = entry else { panic!() };
    assert_eq!((agents[0].state, agents[0].role.clone()), (AgentState::Unknown, Role::default()));
    assert_eq!(agents[0].file, None);
    // an active file agent is listed with its file, a folder agent without
    let listed = r#"{"type":"agents","req":"x","agents":[{"name":"a","address":"mitp/a","starter":"","role":"other","state":"idle"},{"name":"notes","address":"mitp/notes","starter":"","role":"other","state":"idle","file":"docs/notes.md"}]}"#;
    let Request::Agents { agents, .. } = serde_json::from_str::<Request>(listed).unwrap() else { panic!() };
    assert_eq!((agents[0].file.as_deref(), agents[1].file.as_deref()), (None, Some("docs/notes.md")));
    assert_eq!(serde_json::to_string(&Request::Agents { req: "x".into(), agents }).unwrap(), listed);
    // a gate reply reader sees no gate reply in them
    assert!(serde_json::from_str::<GateReply>(r#"{"type":"agents","req":"x"}"#).is_err());
}

#[test]
fn agent_started_may_carry_a_warning_and_leaves_it_out_when_empty() {
    // today's line: no warning, and an empty one is left out again
    let plain = r#"{"type":"agent-started","req":"toolu_01A","address":"mitp/a","session":"s1"}"#;
    let decoded: Request = serde_json::from_str(plain).unwrap();
    assert_eq!(decoded, Request::AgentStarted { req: "toolu_01A".into(), address: "mitp/a".into(), session: "s1".into(), warning: String::new() });
    assert_eq!(serde_json::to_string(&decoded).unwrap(), plain);
    let empty: Request = serde_json::from_str(r#"{"type":"agent-started","req":"toolu_01A","address":"mitp/a","session":"s1","warning":""}"#).unwrap();
    assert_eq!(serde_json::to_string(&empty).unwrap(), plain);
    // a warning round-trips
    let warned = r#"{"type":"agent-started","req":"toolu_01A","address":"mitp/a","session":"s1","warning":"the role \"a b\" is not a folder name; started as other"}"#;
    let decoded: Request = serde_json::from_str(warned).unwrap();
    let Request::AgentStarted { ref warning, .. } = decoded else { panic!() };
    assert!(warning.starts_with("the role"));
    assert_eq!(serde_json::to_string(&decoded).unwrap(), warned);
    // an older reader ignores the key it doesn't know: its own shape has no `warning`
    #[derive(serde::Deserialize)]
    #[allow(dead_code)]
    struct Older { req: String, address: String, #[serde(default)] session: String }
    assert!(serde_json::from_str::<Older>(warned).is_ok());
}

#[test]
fn meta_changed_is_the_whole_state_and_an_absent_field_is_unknown() {
    let starred = r#"{"type":"meta-changed","starred":true}"#;
    let event: Event = serde_json::from_str(starred).unwrap();
    assert_eq!(event, Event::MetaChanged { starred: Some(true), stay_awake: None });
    assert_eq!(serde_json::to_string(&event).unwrap(), starred);
    // a conversation not starred is written `false` here, unlike the summary and meta.json
    let off = r#"{"type":"meta-changed","starred":false}"#;
    let event: Event = serde_json::from_str(off).unwrap();
    assert_eq!(event, Event::MetaChanged { starred: Some(false), stay_awake: None });
    assert_eq!(serde_json::to_string(&event).unwrap(), off);
    // (since v6.12.0) stay_awake rides with starred, `false` included; a MICA older than it sends none
    let both = r#"{"type":"meta-changed","starred":false,"stay_awake":true}"#;
    let event: Event = serde_json::from_str(both).unwrap();
    assert_eq!(event, Event::MetaChanged { starred: Some(false), stay_awake: Some(true) });
    assert_eq!(serde_json::to_string(&event).unwrap(), both);
    let cleared = r#"{"type":"meta-changed","starred":true,"stay_awake":false}"#;
    assert_eq!(serde_json::to_string(&serde_json::from_str::<Event>(cleared).unwrap()).unwrap(), cleared);
    assert_eq!(microprotocol::ui_events::HELLO_FEATURE_STAY_AWAKE, "stay-awake");
    // a MICA older than a field sends none of it: unknown, left as it is; a field a newer MICA adds is ignored
    let none: Event = serde_json::from_str(r#"{"type":"meta-changed","later":1}"#).unwrap();
    assert_eq!(none, Event::MetaChanged { starred: None, stay_awake: None });
    assert_eq!(serde_json::to_string(&none).unwrap(), r#"{"type":"meta-changed"}"#);
    // the inbound readers of MICA (a line from the harness) have no such event either
    assert!(serde_json::from_str::<Request>(starred).is_err());
    assert!(serde_json::from_str::<GateReply>(starred).is_err());
}

#[test]
fn agent_progress_is_a_last_value_event_and_absent_means_cleared() {
    use microprotocol::agents::AgentProgress;
    let set = r#"{"type":"agent-progress","progress":{"done":3,"total":7,"label":"tests","at":"2026-11-22 13:20:00+08:00"}}"#;
    let event: Event = serde_json::from_str(set).unwrap();
    let Event::AgentProgress { progress: Some(p) } = &event else { panic!("{event:?}") };
    assert_eq!(*p, AgentProgress { done: 3, total: Some(7), label: "tests".into(), at: "2026-11-22 13:20:00+08:00".into() });
    assert_eq!(serde_json::to_string(&event).unwrap(), set);
    // cleared: no `progress`, and written as none
    let cleared: Event = serde_json::from_str(r#"{"type":"agent-progress"}"#).unwrap();
    assert_eq!(cleared, Event::AgentProgress { progress: None });
    assert_eq!(serde_json::to_string(&cleared).unwrap(), r#"{"type":"agent-progress"}"#);
    // an explicit null reads as cleared too
    let null: Event = serde_json::from_str(r#"{"type":"agent-progress","progress":null}"#).unwrap();
    assert_eq!(null, cleared);
    // an older reader has no such event: the inbound readers see nothing in it
    assert!(serde_json::from_str::<Request>(set).is_err());
    assert!(serde_json::from_str::<GateReply>(set).is_err());
    // a label-only progress has no total and no bar
    let label_only: Event = serde_json::from_str(r#"{"type":"agent-progress","progress":{"done":0,"label":"reading","at":"2026-11-22 13:20:00+08:00"}}"#).unwrap();
    let Event::AgentProgress { progress: Some(p) } = label_only else { panic!() };
    assert_eq!(p.total, None);
    assert_eq!(p.fraction(), None);
}

#[test]
fn rename_agent_is_asked_by_req_and_answered_with_the_same_req() {
    use microprotocol::ui_events::HELLO_FEATURE_RENAME_AGENT;
    assert_eq!(HELLO_FEATURE_RENAME_AGENT, "rename-agent");
    let line = r#"{"type":"rename-agent","req":"r1","name":"scratch"}"#;
    let request: Request = serde_json::from_str(line).unwrap();
    assert_eq!(request, Request::RenameAgent { req: "r1".into(), name: "scratch".into() });
    assert_eq!(serde_json::to_string(&request).unwrap(), line);
    // both fields are needed, and it is no gate reply and no harness line
    assert!(serde_json::from_str::<Request>(r#"{"type":"rename-agent","req":"r1"}"#).is_err());
    assert!(serde_json::from_str::<Request>(r#"{"type":"rename-agent","name":"n"}"#).is_err());
    assert!(serde_json::from_str::<GateReply>(line).is_err());
    assert!(!request.harness_offers(HELLO_FEATURE_RENAME_AGENT));

    // the answers: the three optional fields are left out when empty, and read as empty when absent
    let renamed = Event::AgentRenamed { req: "r1".into(), ok: true, pending: false, conversation: "2026-11-22-125933+0800-scratch".into(), detail: String::new() };
    let wire = r#"{"type":"agent-renamed","req":"r1","ok":true,"conversation":"2026-11-22-125933+0800-scratch"}"#;
    assert_eq!(serde_json::to_string(&renamed).unwrap(), wire);
    assert_eq!(serde_json::from_str::<Event>(wire).unwrap(), renamed);
    let pending = Event::AgentRenamed { req: "r2".into(), ok: true, pending: true, conversation: String::new(), detail: String::new() };
    let wire = r#"{"type":"agent-renamed","req":"r2","ok":true,"pending":true}"#;
    assert_eq!(serde_json::to_string(&pending).unwrap(), wire);
    assert_eq!(serde_json::from_str::<Event>(wire).unwrap(), pending);
    let refused: Event = serde_json::from_str(r#"{"type":"agent-renamed","req":"r3","ok":false,"detail":"taken"}"#).unwrap();
    assert_eq!(refused, Event::AgentRenamed { req: "r3".into(), ok: false, pending: false, conversation: String::new(), detail: "taken".into() });
    assert_eq!(serde_json::to_string(&refused).unwrap(), r#"{"type":"agent-renamed","req":"r3","ok":false,"detail":"taken"}"#);
    // an older reader of events skips what it does not know; a newer field is ignored by this one
    let newer: Event = serde_json::from_str(r#"{"type":"agent-renamed","req":"r","ok":true,"later":1}"#).unwrap();
    assert!(matches!(newer, Event::AgentRenamed { ok: true, .. }));
    // a request an older MICA does not know decodes as nothing it can use
    assert!(serde_json::from_str::<Request>(r#"{"type":"rename-agent-later","req":"r","name":"n"}"#).is_err());
}

#[test]
fn place_is_an_inbound_line_with_no_answer_and_withdrawn_by_a_null_place() {
    use microprotocol::place::{PlaceGone, HARNESS_FEATURE_PLACE, HELLO_FEATURE_PLACE};
    assert_eq!((HARNESS_FEATURE_PLACE, HELLO_FEATURE_PLACE), ("place", "place"));
    // a place: the optional fields are left out when absent
    let line = r#"{"type":"place","place":{"lat":48.8566,"lon":2.3522,"accuracy_m":65,"time_zone":"Europe/Paris","at":"2026-11-27T15:20:00+01:00","source":"iphone"}}"#;
    let request: Request = serde_json::from_str(line).unwrap();
    let Request::Place { place: Some(p), why: None } = &request else { panic!("not a place: {request:?}") };
    assert_eq!((p.accuracy_m, p.time_zone.as_str(), p.locality.as_deref()), (65, "Europe/Paris", None));
    assert_eq!(serde_json::to_string(&request).unwrap(), line);
    // withdrawn: the place is null (written, not left out), and `why` says why
    let line = r#"{"type":"place","place":null,"why":"stale"}"#;
    let request: Request = serde_json::from_str(line).unwrap();
    assert_eq!(request, Request::Place { place: None, why: Some(PlaceGone::Stale) });
    assert_eq!(serde_json::to_string(&request).unwrap(), line);
    // a reason this build doesn't know reads as other, and an absent place as none
    let other: Request = serde_json::from_str(r#"{"type":"place","why":"airplane-mode"}"#).unwrap();
    assert_eq!(other, Request::Place { place: None, why: Some(PlaceGone::Other) });
    // it is no gate reply, no harness line, and a place missing a required field is no place
    assert!(serde_json::from_str::<GateReply>(line).is_err());
    assert!(!request.harness_offers(HARNESS_FEATURE_PLACE));
    assert!(serde_json::from_str::<Request>(r#"{"type":"place","place":{"lat":1.0,"lon":2.0}}"#).is_err());
}

#[test]
fn place_notes_show_in_the_turn_context_notes() {
    let line = "[place: time zone Australia/Perth; from the iPhone at 22:41+08:00]";
    let context = format!("[session: x]\n[resumed: a; b]\n{line}\n[now: 2026-11-27 22:41:07+08:00 (Fri)]\n[cwd: $/]");
    assert_eq!(microprotocol::context::notes(&context), vec!["[resumed: a; b]".to_string(), line.to_string()]);
    let gone = "[place: no longer shared]";
    assert_eq!(microprotocol::context::notes(gone), vec![gone.to_string()]);
}

#[test]
fn stop_pending_is_an_inbound_line_with_no_answer() {
    let line = r#"{"type":"stop-pending","by":"felix","at":"2026-12-30 12:03:00+11:00","active":true}"#;
    let request: Request = serde_json::from_str(line).unwrap();
    let Request::StopPending { by, at, active } = &request else { panic!("{request:?}") };
    assert!(by == "felix" && at.starts_with("2026-12-30") && *active);
    assert_eq!(serde_json::to_string(&request).unwrap(), line);
    // withdrawn
    let off = line.replace("true", "false");
    assert!(matches!(serde_json::from_str::<Request>(&off).unwrap(), Request::StopPending { active: false, .. }));
    // an unknown `active` value is refused, and each field is needed
    assert!(serde_json::from_str::<Request>(&line.replace("true", "\"maybe\"")).is_err());
    assert!(serde_json::from_str::<Request>(&line.replace("true", "null")).is_err());
    assert!(serde_json::from_str::<Request>(r#"{"type":"stop-pending","by":"felix","at":"x"}"#).is_err());
    // it is no harness line, and no gate reply
    assert!(!request.harness_offers(microprotocol::ui_events::HARNESS_FEATURE_VIEWER));
    assert!(serde_json::from_str::<GateReply>(line).is_err());
    assert_eq!(microprotocol::ui_events::HELLO_FEATURE_STOP_PENDING, "stop-pending");
}

#[test]
fn harness_event_is_an_inbound_line_with_no_answer() {
    let line = r#"{"type":"harness-event","text":"FXMacroscope started at 09:00+11:00"}"#;
    let request: Request = serde_json::from_str(line).unwrap();
    let Request::HarnessEvent { text } = &request else { panic!("{request:?}") };
    assert!(text.starts_with("FXMacroscope started") && !text.starts_with("[harness:"));
    assert_eq!(serde_json::to_string(&request).unwrap(), line);
    // the text is the one thing it needs
    assert!(serde_json::from_str::<Request>(r#"{"type":"harness-event"}"#).is_err());
    // it is no harness line, and no gate reply
    assert!(!request.harness_offers(microprotocol::ui_events::HARNESS_FEATURE_VIEWER));
    assert!(serde_json::from_str::<GateReply>(line).is_err());
    assert_eq!(microprotocol::ui_events::HELLO_FEATURE_HARNESS_EVENT, "harness-event");
}

#[test]
fn mcp_oauth_frames_are_additive_and_hide_the_token() {
    use microprotocol::ui_events::{McpOauthWire, McpTokenReason, McpTokenState};
    // MICA to the harness: wants a token, with the config's settings; the optional parts are left out
    let wanted = Event::McpTokenWanted { server: "s".into(), url: "https://s.example/mcp".into(), oauth: McpOauthWire::default(), reason: McpTokenReason::Startup, scope: None };
    assert_eq!(serde_json::to_string(&wanted).unwrap(), r#"{"type":"mcp-token-wanted","server":"s","url":"https://s.example/mcp","oauth":{},"reason":"startup"}"#);
    let bare: Event = serde_json::from_str(r#"{"type":"mcp-token-wanted","server":"s","url":"https://s.example/mcp","reason":"unauthorized"}"#).unwrap();
    assert!(matches!(bare, Event::McpTokenWanted { reason: McpTokenReason::Unauthorized, scope: None, .. }));
    let other: Event = serde_json::from_str(r#"{"type":"mcp-token-wanted","server":"s","url":"u","reason":"later"}"#).unwrap();
    assert!(matches!(other, Event::McpTokenWanted { reason: McpTokenReason::Unknown, .. }));
    for (event, line) in [(Event::McpLogin { server: "s".into() }, r#"{"type":"mcp-login","server":"s"}"#), (Event::McpLogout { server: "s".into() }, r#"{"type":"mcp-logout","server":"s"}"#)] {
        assert_eq!(serde_json::to_string(&event).unwrap(), line);
        assert_eq!(serde_json::from_str::<Event>(line).unwrap(), event);
    }
    // the harness to MICA: a token, or none and why
    let line = r#"{"type":"mcp-token","server":"s","authorization":"Bearer SECRETVALUE","state":"ok"}"#;
    let token: Request = serde_json::from_str(line).unwrap();
    assert!(matches!(&token, Request::McpToken { authorization: Some(a), state: McpTokenState::Ok, .. } if a.expose() == "Bearer SECRETVALUE"));
    assert_eq!(serde_json::to_string(&token).unwrap(), line);
    assert!(!format!("{token:?}").contains("SECRETVALUE"), "the Debug of a token message shows no token");
    for state in ["ok", "needs_sign_in", "refreshing", "needs_fxmacroscope"] {
        let none: Request = serde_json::from_str(&format!(r#"{{"type":"mcp-token","server":"s","authorization":null,"state":"{state}"}}"#)).unwrap();
        assert!(matches!(none, Request::McpToken { authorization: None, state, .. } if state != McpTokenState::Unknown));
    }
    let later: Request = serde_json::from_str(r#"{"type":"mcp-token","server":"s","state":"asleep"}"#).unwrap();
    assert!(matches!(later, Request::McpToken { authorization: None, state: McpTokenState::Unknown, .. }));
    assert!(serde_json::from_str::<Request>(r#"{"type":"mcp-token","server":"s"}"#).is_err());
}

#[test]
fn reminder_frames_are_additive() {
    use microprotocol::scheduled_prompt::{HARNESS_FEATURE_REMINDERS, ScheduledPrompt};
    assert_eq!(HARNESS_FEATURE_REMINDERS, "reminders");
    // MICA to the harness: reread this agent's reminders
    assert_eq!(serde_json::to_string(&Event::RemindersChanged {}).unwrap(), r#"{"type":"reminders-changed"}"#);
    assert!(matches!(serde_json::from_str::<Event>(r#"{"type":"reminders-changed"}"#).unwrap(), Event::RemindersChanged {}));
    // a client to the macro harness: cancel one (a standalone frame, no `Request` variant)
    let line = r#"{"type":"reminder-cancel","microspace":"fx-agents-arch","stamp":"2026-12-02-090000+1100","id":"20261202090000-k3f9"}"#;
    let cancel: microprotocol::scheduled_prompt::ReminderCancel = serde_json::from_str(line).unwrap();
    assert_eq!(cancel.id, "20261202090000-k3f9");
    assert_eq!(serde_json::to_string(&cancel).unwrap(), line);
    assert!(serde_json::from_str::<microprotocol::scheduled_prompt::ReminderCancel>(r#"{"type":"reminder-cancel","microspace":"m","stamp":"s"}"#).is_err());
    assert!(serde_json::from_str::<Request>(line).is_err());
    // the line of origin `schedule` names its reminder, and an older line decodes without it
    let fired = GateReply::Line { text: "Check the build.".into(), editor_context: None, shell: None, origin: Some("schedule".into()), reminder: Some("r1".into()), by: None, mail_ids: vec![] };
    let wire = serde_json::to_value(&fired).unwrap();
    assert_eq!(wire["reminder"], "r1");
    assert_eq!(serde_json::from_value::<GateReply>(wire).unwrap(), fired);
    let plain = serde_json::to_value(GateReply::Line { text: "hi".into(), editor_context: None, shell: None, origin: None, reminder: None, by: None, mail_ids: vec![] }).unwrap();
    assert!(plain.get("reminder").is_none());
    // a listing entry says whether it is queued, and leaves it out when not
    let entry: ScheduledPrompt = serde_json::from_str(r#"{"id":"i","stamp":"s","name":"n","prompt":"p","schedule":{"every":"1h"},"created":"2026-12-02T09:00:00+11:00","next_due":"2026-12-02T10:00:00+11:00","queued":true}"#).unwrap();
    assert!(entry.queued);
    assert_eq!(serde_json::to_value(&entry).unwrap()["queued"], true);
    let idle = ScheduledPrompt { queued: false, ..entry };
    assert!(serde_json::to_value(&idle).unwrap().get("queued").is_none());
}

#[test]
fn a_reminder_switches_off_and_an_older_entry_reads_as_on() {
    use microprotocol::scheduled_prompt::{ReminderEnable, ScheduledPrompt, HARNESS_FEATURE_REMINDER_SWITCH};
    use microprotocol_util::audit::{EVENT_FIRED, EVENT_REMINDER_SKIPPED, EVENT_SKIPPED, KIND_REMINDER, WHY_INACTIVE};
    assert_eq!(HARNESS_FEATURE_REMINDER_SWITCH, "reminder-switch");
    assert_eq!(microprotocol::ui_events::HARNESS_FEATURE_REMINDER_SWITCH, "reminder-switch");
    // a client to the macro harness: switch one (a standalone frame, no `Request` variant)
    let line = r#"{"type":"reminder-enable","microspace":"fx-agents-arch","stamp":"2026-12-02-090000+1100","id":"20261202090000-k3f9","enabled":false}"#;
    let switch: ReminderEnable = serde_json::from_str(line).unwrap();
    assert!(!switch.enabled);
    assert_eq!(serde_json::to_string(&switch).unwrap(), line);
    assert!(serde_json::from_str::<ReminderEnable>(r#"{"type":"reminder-enable","microspace":"m","stamp":"s","id":"i"}"#).is_err());
    assert!(serde_json::from_str::<Request>(line).is_err());
    // an entry without `enabled` is on, writes none, and an off one writes `false`
    let old = r#"{"id":"i","stamp":"s","name":"n","prompt":"p","schedule":{"every":"1h"},"created":"2026-12-02T09:00:00+11:00","next_due":"2026-12-02T10:00:00+11:00"}"#;
    let entry: ScheduledPrompt = serde_json::from_str(old).unwrap();
    assert!(entry.enabled);
    assert!(ScheduledPrompt::default().enabled);
    assert!(serde_json::to_value(&entry).unwrap().get("enabled").is_none());
    let off = ScheduledPrompt { enabled: false, ..entry };
    let wire = serde_json::to_value(&off).unwrap();
    assert_eq!(wire["enabled"], false);
    assert!(!serde_json::from_value::<ScheduledPrompt>(wire).unwrap().enabled);
    // the audit's `reminder` kind has a second event, its own constant beside the old `schedule` kind's
    assert_eq!((KIND_REMINDER, EVENT_FIRED, EVENT_REMINDER_SKIPPED, WHY_INACTIVE), ("reminder", "fired", "skipped", "inactive"));
    assert_eq!(EVENT_SKIPPED, "skipped");
}

#[test]
fn prepare_cold_asks_a_micas_agent_to_compact_and_the_answers_name_the_outcome() {
    use microprotocol::cold::{
        PrepareColdAnswer, PrepareColdProgress, PrepareColdRequest, PrepareColdState, HARNESS_FEATURE_PREPARE_COLD, HELLO_FEATURE_PREPARE_COLD,
        SKIPPED_COLD, SKIPPED_LIMITED, SKIPPED_SAME_PREFIX, SKIPPED_SMALL,
    };
    assert_eq!((HELLO_FEATURE_PREPARE_COLD, HARNESS_FEATURE_PREPARE_COLD), ("prepare-cold", "prepare-cold"));
    assert_eq!(microprotocol::ui_events::HELLO_FEATURE_PREPARE_COLD, "prepare-cold");
    assert_eq!(microprotocol::ui_events::HARNESS_FEATURE_PREPARE_COLD, "prepare-cold");
    assert_eq!([SKIPPED_SAME_PREFIX, SKIPPED_COLD, SKIPPED_SMALL, SKIPPED_LIMITED], ["same-prefix", "cold", "small", "limited"]);
    // maha to MICA: the installed build's hashes, opaque; none reads as an empty map
    let ask: Request = serde_json::from_str(r#"{"type":"prepare-cold","hashes":{"system":"ab12","tools":"cd34"}}"#).unwrap();
    assert!(matches!(&ask, Request::PrepareCold { hashes } if hashes.get("tools").map(String::as_str) == Some("cd34")));
    assert!(matches!(serde_json::from_str::<Request>(r#"{"type":"prepare-cold"}"#).unwrap(), Request::PrepareCold { hashes } if hashes.is_empty()));
    // MICA to maha: the state, a reason only when skipped; a state this build doesn't know decodes, as Unknown
    let skipped: Event = serde_json::from_str(r#"{"type":"prepare-cold-result","state":"skipped","reason":"same-prefix"}"#).unwrap();
    assert_eq!(skipped, Event::PrepareColdResult { state: PrepareColdState::Skipped, reason: SKIPPED_SAME_PREFIX.into() });
    let going = Event::PrepareColdResult { state: PrepareColdState::Compacting, reason: String::new() };
    assert_eq!(serde_json::to_string(&going).unwrap(), r#"{"type":"prepare-cold-result","state":"compacting"}"#);
    assert!(matches!(serde_json::from_str::<Event>(r#"{"type":"prepare-cold-result","state":"later"}"#).unwrap(), Event::PrepareColdResult { state: PrepareColdState::Unknown, .. }));
    // a client to maha, and maha's frames back: standalone, no `Request` or `Event` variant
    let frame = r#"{"type":"prepare-cold"}"#;
    assert_eq!(serde_json::to_string(&serde_json::from_str::<PrepareColdRequest>(frame).unwrap()).unwrap(), frame);
    let progress = PrepareColdProgress { done: 2, total: 5 };
    assert_eq!(serde_json::to_string(&progress).unwrap(), r#"{"type":"prepare-cold-progress","done":2,"total":5}"#);
    let mut answer = PrepareColdAnswer { compacted: 3, ..Default::default() };
    assert_eq!(serde_json::to_string(&answer).unwrap(), r#"{"type":"prepare-cold-answer","compacted":3}"#);
    assert!(!answer.unfinished());
    answer.skipped.insert(SKIPPED_SMALL.into(), 4);
    answer.going = 1;
    answer.not_asked = 2;
    let wire = serde_json::to_string(&answer).unwrap();
    assert_eq!(serde_json::from_str::<PrepareColdAnswer>(&wire).unwrap(), answer);
    assert!(answer.unfinished());
}

#[test]
fn a_call_reminder_round_trips_and_an_older_entry_reads_without_its_fields() {
    use microprotocol::scheduled_prompt::{ReminderCall, ReminderRun, ScheduledPrompt, HARNESS_FEATURE_REMINDER_CALLS};
    assert_eq!(HARNESS_FEATURE_REMINDER_CALLS, "reminder-calls");
    let wire = serde_json::json!({
        "id": "i", "stamp": "s", "name": "n", "prompt": "", "label": "sweep", "schedule": {"every": "1m"},
        "created": "2026-12-08T09:00:00+08:00", "next_due": "2026-12-08T09:01:00+08:00",
        "call": {"tool": "run-shell", "args": {"command": "./sweep.sh"}}, "timeout": 30, "last_exit": 0, "running": true
    });
    let entry: ScheduledPrompt = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(entry.call, Some(ReminderCall { tool: "run-shell".into(), args: serde_json::json!({"command": "./sweep.sh"}) }));
    assert_eq!((entry.timeout, entry.last_exit, entry.running), (Some(30), Some(0), true));
    assert_eq!(serde_json::to_value(&entry).unwrap(), wire);
    // today's entry, with none of the new fields: it reads, and writes none of them
    let old = r#"{"id":"i","stamp":"s","name":"n","prompt":"p","schedule":{"every":"1h"},"created":"2026-12-02T09:00:00+11:00","next_due":"2026-12-02T10:00:00+11:00"}"#;
    let old: ScheduledPrompt = serde_json::from_str(old).unwrap();
    assert_eq!((old.call.clone(), old.timeout, old.last_exit, old.running), (None, None, None, false));
    let back = serde_json::to_value(&old).unwrap();
    for key in ["call", "timeout", "last_exit", "running"] {
        assert!(back.get(key).is_none(), "{key}");
    }
    // a run result: only the set flags are written, and a bare `{}` reads as a quiet exit 0
    let quiet: ReminderRun = serde_json::from_str("{}").unwrap();
    assert_eq!(quiet, ReminderRun::default());
    assert!(!quiet.wakes());
    assert_eq!(serde_json::to_value(&quiet).unwrap(), serde_json::json!({"exit": 0, "stdout": "", "stderr": ""}));
    let killed = ReminderRun { exit: -1, timed_out: true, needs_session: false, ..ReminderRun::default() };
    assert_eq!(serde_json::to_value(&killed).unwrap()["timed_out"], true);
    assert_eq!(serde_json::from_value::<ReminderRun>(serde_json::to_value(&killed).unwrap()).unwrap(), killed);
}

#[test]
fn urgent_mail_is_an_inbound_line_with_no_answer() {
    let line = r#"{"type":"urgent-mail","text":"[urgent mail from arch: \"Stop\" (20261122050312). Read it now.]","ids":["20261122050312-arch-mitp"]}"#;
    let request: Request = serde_json::from_str(line).unwrap();
    let Request::UrgentMail { text, ids } = &request else { panic!("{request:?}") };
    assert!(text.contains("\"Stop\"") && ids == &["20261122050312-arch-mitp"]);
    assert_eq!(serde_json::to_string(&request).unwrap(), line);
    // no ids reads as none, and is written as none
    let bare: Request = serde_json::from_str(r#"{"type":"urgent-mail","text":"t"}"#).unwrap();
    assert_eq!(bare, Request::UrgentMail { text: "t".into(), ids: vec![] });
    assert_eq!(serde_json::to_string(&bare).unwrap(), r#"{"type":"urgent-mail","text":"t","ids":[]}"#);
    // the text is the one thing it needs
    assert!(serde_json::from_str::<Request>(r#"{"type":"urgent-mail","ids":["a"]}"#).is_err());
    // it is no harness line, and a gate reply reader sees no gate reply in it
    assert!(!request.harness_offers(microprotocol::ui_events::HARNESS_FEATURE_VIEWER));
    assert!(serde_json::from_str::<GateReply>(line).is_err());
}

#[test]
fn editors_are_offered_by_the_harness_line_and_told_to_mica() {
    use microprotocol::ui_events::{HARNESS_FEATURE_EDITOR, HARNESS_FEATURE_VIEWER};
    let harness: Request = serde_json::from_str(r#"{"type":"harness","features":["viewer","editor"]}"#).unwrap();
    assert!(harness.harness_offers(HARNESS_FEATURE_EDITOR) && harness.harness_offers(HARNESS_FEATURE_VIEWER));
    assert_eq!(HARNESS_FEATURE_EDITOR, "editor");
    let line = r#"{"type":"open-file-editor","path":"docs/a.md"}"#;
    let event: Event = serde_json::from_str(line).unwrap();
    assert_eq!(event, Event::OpenFileEditor { path: "docs/a.md".into() });
    assert_eq!(serde_json::to_string(&event).unwrap(), line);
    // the editors line: the whole set; no paths reads as none
    let editors: Request = serde_json::from_str(r#"{"type":"editors","paths":["a.md","b/c.rs"]}"#).unwrap();
    assert_eq!(editors, Request::Editors { paths: vec!["a.md".into(), "b/c.rs".into()] });
    assert!(!editors.harness_offers(HARNESS_FEATURE_EDITOR));
    assert_eq!(serde_json::from_str::<Request>(r#"{"type":"editors"}"#).unwrap(), Request::Editors { paths: vec![] });
    assert_eq!(serde_json::to_string(&Request::Editors { paths: vec![] }).unwrap(), r#"{"type":"editors","paths":[]}"#);
    // a gate reply reader sees no gate reply in it
    assert!(serde_json::from_str::<GateReply>(r#"{"type":"editors","paths":[]}"#).is_err());
}

#[test]
fn conversation_deleted_is_offered_by_the_harness_line_and_names_the_stamp() {
    use microprotocol::ui_events::{HARNESS_FEATURE_CONVERSATION_DELETED, HARNESS_FEATURE_VIEWER};
    let harness: Request = serde_json::from_str(r#"{"type":"harness","features":["viewer","conversation-deleted"]}"#).unwrap();
    assert!(harness.harness_offers(HARNESS_FEATURE_CONVERSATION_DELETED) && harness.harness_offers(HARNESS_FEATURE_VIEWER));
    // a harness that offers viewers alone: MICA swaps in a fresh conversation
    let viewer_only: Request = serde_json::from_str(r#"{"type":"harness","features":["viewer"]}"#).unwrap();
    assert!(!viewer_only.harness_offers(HARNESS_FEATURE_CONVERSATION_DELETED));
    let line = r#"{"type":"conversation-deleted","conversation":"2026-11-11-101500+1100-scratch"}"#;
    let event: Event = serde_json::from_str(line).unwrap();
    assert_eq!(event, Event::ConversationDeleted { conversation: "2026-11-11-101500+1100-scratch".into() });
    assert_eq!(serde_json::to_string(&event).unwrap(), line);
}

#[test]
fn restart_requested_is_offered_by_the_harness_line_and_its_reason_is_optional() {
    use microprotocol::ui_events::HARNESS_FEATURE_RESTART_REQUESTED;
    let harness: Request = serde_json::from_str(r#"{"type":"harness","features":["viewer","restart-requested"]}"#).unwrap();
    assert!(harness.harness_offers(HARNESS_FEATURE_RESTART_REQUESTED));
    let viewer_only: Request = serde_json::from_str(r#"{"type":"harness","features":["viewer"]}"#).unwrap();
    assert!(!viewer_only.harness_offers(HARNESS_FEATURE_RESTART_REQUESTED));
    let line = r#"{"type":"restart-requested","reason":"config changed"}"#;
    let event: Event = serde_json::from_str(line).unwrap();
    assert_eq!(event, Event::RestartRequested { reason: Some("config changed".into()), mid_turn: false });
    assert_eq!(serde_json::to_string(&event).unwrap(), line);
    let bare: Event = serde_json::from_str(r#"{"type":"restart-requested"}"#).unwrap();
    assert_eq!(bare, Event::RestartRequested { reason: None, mid_turn: false });
    assert_eq!(serde_json::to_string(&bare).unwrap(), r#"{"type":"restart-requested"}"#);
    // mid_turn: the restart came from inside a turn; left out when false, false when absent (an older MICA)
    let mid = r#"{"type":"restart-requested","mid_turn":true}"#;
    let event: Event = serde_json::from_str(mid).unwrap();
    assert_eq!(event, Event::RestartRequested { reason: None, mid_turn: true });
    assert_eq!(serde_json::to_string(&event).unwrap(), mid);
    let explicit: Event = serde_json::from_str(r#"{"type":"restart-requested","mid_turn":false}"#).unwrap();
    assert_eq!(explicit, bare);
}

#[test]
fn switch_requested_is_offered_by_the_harness_line_and_names_the_agent() {
    use microprotocol::ui_events::{HARNESS_FEATURE_SWITCH_REQUESTED, SWITCH_REQUESTED_ENV};
    let harness: Request = serde_json::from_str(r#"{"type":"harness","features":["viewer","switch-requested"]}"#).unwrap();
    assert!(harness.harness_offers(HARNESS_FEATURE_SWITCH_REQUESTED));
    let restart_only: Request = serde_json::from_str(r#"{"type":"harness","features":["viewer","restart-requested"]}"#).unwrap();
    assert!(!restart_only.harness_offers(HARNESS_FEATURE_SWITCH_REQUESTED));
    assert_eq!((HARNESS_FEATURE_SWITCH_REQUESTED, SWITCH_REQUESTED_ENV), ("switch-requested", "MICA_SWITCH_REQUESTED"));
    let line = r#"{"type":"switch-requested","agent":"2026-12-03-140112+0800"}"#;
    let event: Event = serde_json::from_str(line).unwrap();
    assert_eq!(event, Event::SwitchRequested { agent: "2026-12-03-140112+0800".into() });
    assert_eq!(serde_json::to_string(&event).unwrap(), line);
}

#[test]
fn tool_output_carries_the_banners_call_and_the_old_lines_are_unchanged() {
    use microprotocol_util::spawn::OutputStream;
    let line = r#"{"type":"tool-output","call":"c3","stream":"stderr","text":"x\n"}"#;
    let event: Event = serde_json::from_str(line).unwrap();
    assert_eq!(event, Event::ToolOutput { call: "c3".into(), stream: OutputStream::Stderr, text: "x\n".into(), dropped: None, tail: false });
    assert_eq!(serde_json::to_string(&event).unwrap(), line, "dropped and tail are omitted when absent");
    // a banner and a result without a call (pair by order) stay byte for byte as they were
    for line in [r#"{"type":"tool-banner","name":"RUN SHELL","args":"ls","attention":"plain"}"#,
                 r#"{"type":"tool-result","tool":"run-shell","ok":true,"summary":"exit code 0"}"#] {
        assert_eq!(serde_json::to_string(&serde_json::from_str::<Event>(line).unwrap()).unwrap(), line);
    }
}

#[test]
fn a_result_can_carry_show_and_an_older_one_without_it_decodes() {
    use microprotocol::ui_events::{Show, ShowFormat};
    let line = r##"{"type":"tool-result","tool":"output-show","ok":true,"summary":"exit code 0","call":"c21","show":{"format":"markdown","text":"# t\n","base":"$/"}}"##;
    let event: Event = serde_json::from_str(line).unwrap();
    assert!(matches!(&event, Event::ToolResult { show: Some(Show { format: ShowFormat::Markdown, text, base: Some(b) }), .. } if text == "# t\n" && b == "$/"));
    assert_eq!(serde_json::to_string(&event).unwrap(), line);
    // no base (a folder outside the microspace) is left out; a format from the future reads as `Other`
    let line = r#"{"type":"tool-result","tool":"output-show","ok":true,"summary":"s","show":{"format":"html","text":"<b>"}}"#;
    let event: Event = serde_json::from_str(line).unwrap();
    assert!(matches!(&event, Event::ToolResult { show: Some(Show { format: ShowFormat::Other, base: None, .. }), .. }));
    let old = r#"{"type":"tool-result","tool":"run-shell","ok":true,"summary":"exit code 0","call":"c17"}"#;
    assert!(matches!(serde_json::from_str::<Event>(old).unwrap(), Event::ToolResult { show: None, .. }));
}

#[test]
fn a_banner_says_where_its_call_runs_and_an_older_one_without_it_decodes() {
    for ran in [false, true] {
        let line = format!(r#"{{"type":"tool-banner","name":"RUN SHELL","args":"ls","attention":"stop","tool":"run-shell","arguments":{{"command":"ls"}},"call":"c1","sandboxed":{ran}}}"#);
        let event: Event = serde_json::from_str(&line).unwrap();
        assert!(matches!(event, Event::ToolBanner { sandboxed: Some(s), .. } if s == ran));
        assert_eq!(serde_json::to_string(&event).unwrap(), line);
    }
    let older: Event = serde_json::from_str(r#"{"type":"tool-banner","name":"RUN SHELL","args":"ls","attention":"plain"}"#).unwrap();
    assert!(matches!(older, Event::ToolBanner { sandboxed: None, .. }));
}

#[test]
fn usage_limits_come_from_claudes_rate_limit_event() {
    use microprotocol::ui_events::{UsageLimits, UsageOverage, UsageWindow};
    use serde_json::json;
    // micl's sample, 2026-11-11
    let line = json!({"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1794402600,
        "rateLimitType":"five_hour","overageStatus":"allowed","overageResetsAt":1796083200,"isUsingOverage":false,
        "unifiedWindows":{"five_hour":{"utilization":0.24,"resetsAt":1794402600,"status":"allowed"},
                          "seven_day":{"utilization":0.17,"resetsAt":1794535200,"status":"allowed"}}}});
    let limits = UsageLimits::from_claude_rate_limit(&line, 1794390000).unwrap();
    // the catalog's first usage-limits line is exactly this
    let catalog: Value = CATALOG.lines().map(|l| serde_json::from_str::<Value>(l).unwrap())
        .find(|f| f["wire"]["type"] == "usage-limits").unwrap();
    assert_eq!(serde_json::to_value(Event::UsageLimits(limits.clone())).unwrap(), catalog["wire"]);
    assert_eq!(limits.windows[0].fraction(), Some(0.24));
    assert_eq!(limits.overage, Some(UsageOverage { status: Some("allowed".into()), in_use: Some(false), resets_at: Some(1796083200) }));
    // the info alone reads the same
    assert_eq!(UsageLimits::from_claude_rate_limit(&line["rate_limit_info"], 1794390000), Some(limits));
    // no unifiedWindows (undocumented), no overage: the top-level figures alone
    let bare = UsageLimits::from_claude_rate_limit(
        &json!({"status":"rejected","resetsAt":5,"rateLimitType":"seven_day","unifiedWindows":{"odd":3}}), 1).unwrap();
    assert_eq!((bare.status.as_deref(), bare.resets_at, bare.limiting_window.as_deref()), (Some("rejected"), Some(5), Some("seven_day")));
    assert_eq!((bare.windows, bare.overage), (Vec::<UsageWindow>::new(), None));
    // some other line is not one
    assert_eq!(UsageLimits::from_claude_rate_limit(&json!({"type":"assistant"}), 1), None);
    assert_eq!(UsageLimits::from_claude_rate_limit(&json!("x"), 1), None);
    // a minimal line decodes, unknown values pass through, unknown fields are ignored
    let minimal = r#"{"type":"usage-limits","source":"openai-api","observed_at":7,"windows":[{"name":"tokens_per_minute","status":"throttled"}],"new":1}"#;
    let Event::UsageLimits(m) = serde_json::from_str::<Event>(minimal).unwrap() else { panic!("not usage-limits") };
    assert_eq!((m.source.as_str(), m.windows[0].status.as_deref(), m.windows[0].fraction()), ("openai-api", Some("throttled"), None));
}

#[test]
fn a_notice_severity_defaults_to_info_and_tolerates_unknown_values() {
    use microprotocol::ui_events::Severity;
    let severity = |line: &str| match serde_json::from_str::<Event>(line).unwrap() {
        Event::Notice { severity, .. } => severity,
        other => panic!("not a notice: {other:?}"),
    };
    let base = r#"{"type":"notice","text":"x","voice":"harness","blank_after":false"#;
    assert_eq!(severity(&format!("{base}}}")), Severity::Info);
    assert_eq!(severity(&format!(r#"{base},"severity":"error"}}"#)), Severity::Error);
    assert_eq!(severity(&format!(r#"{base},"severity":"fatal"}}"#)), Severity::Info);
    // info is omitted on the way out, so info lines stay byte-stable
    let info = serde_json::to_string(&serde_json::from_str::<Event>(&format!(r#"{base},"severity":"info"}}"#)).unwrap()).unwrap();
    assert!(!info.contains("severity"), "{info}");
}

#[test]
fn the_shell_gate_carries_the_working_directory() {
    // the request always names it; a request without it does not decode
    let request = GateRequest::Shell { command: "ls".into(), shared: false, cwd: "docs".into() };
    let line = serde_json::to_string(&request).unwrap();
    assert_eq!(line, r#"{"type":"shell","command":"ls","shared":false,"cwd":"docs"}"#);
    assert_eq!(serde_json::from_str::<GateRequest>(&line).unwrap(), request);
    assert!(serde_json::from_str::<GateRequest>(r#"{"type":"shell","command":"ls","shared":true}"#).is_err());
    // a reply that does not know where the shell finished names neither field
    let unknown = r#"{"type":"shell","command":"ls","output":"a\n","code":0}"#;
    let reply: GateReply = serde_json::from_str(unknown).unwrap();
    assert_eq!(reply, GateReply::Shell { command: "ls".into(), output: "a\n".into(), code: 0, cwd: None, cwd_outside: None });
    assert_eq!(serde_json::to_string(&reply).unwrap(), unknown);
    for reply in [
        GateReply::Shell { command: "cd x".into(), output: String::new(), code: 0, cwd: Some("docs/x".into()), cwd_outside: None },
        GateReply::Shell { command: "cd /tmp".into(), output: String::new(), code: 0, cwd: None, cwd_outside: Some("/private/tmp".into()) },
    ] {
        let line = serde_json::to_string(&reply).unwrap();
        assert_eq!(serde_json::from_str::<GateReply>(&line).unwrap(), reply, "{line}");
    }
}

#[test]
fn a_network_report_rides_beside_its_text_and_omits_what_it_lacks() {
    use microprotocol::entry::{Body, Entry};
    use microprotocol::ui_events::{NetReport, NET_DENIED, NET_FATAL};
    // the old lines, without net, are unchanged byte for byte
    for line in [r#"{"type":"notice","text":"x","voice":"harness","blank_after":false}"#, r#"{"type":"activity-event","text":"net: x"}"#] {
        let event: Event = serde_json::from_str(line).unwrap();
        assert!(matches!(event, Event::Notice { net: None, .. } | Event::ActivityEvent { net: None, .. }), "{line}");
        assert_eq!(serde_json::to_string(&event).unwrap(), line);
    }
    // a fatal report: a verdict alone, every optional field omitted
    let fatal = NetReport { verdict: NET_FATAL.into(), ..NetReport::default() };
    assert_eq!(serde_json::to_string(&fatal).unwrap(), r#"{"verdict":"fatal"}"#);
    // an unknown verdict and an unknown field pass through: the client reads it as a proxy message
    let odd: NetReport = serde_json::from_str(r#"{"verdict":"throttled","host":"h","port":8080,"new":1}"#).unwrap();
    assert_eq!((odd.verdict.as_str(), odd.host.as_deref(), odd.port), ("throttled", Some("h"), Some(8080)));
    // the recorded notice carries it too, and an old record reads as none
    let entry: Entry = serde_json::from_str(
        r#"{"kind":"notice","seq":3,"at":"2026-10-30T15:12:11+11:00","text":"net: DENIED h:443","voice":"harness","net":{"verdict":"denied","host":"h","port":443}}"#,
    ).unwrap();
    let Body::Notice { net: Some(net), .. } = entry.body() else { panic!("no net: {entry:?}") };
    assert_eq!((net.verdict.as_str(), net.port), (NET_DENIED, Some(443)));
    let old: Entry = serde_json::from_str(r#"{"kind":"notice","seq":4,"at":"2026-10-30T15:12:12+11:00","text":"x","voice":"plain"}"#).unwrap();
    assert!(matches!(old.body(), Body::Notice { net: None, .. }));
    let rebuilt = Body::Notice { text: "x".into(), voice: "plain".into(), net: None };
    assert_eq!(serde_json::to_string(&rebuilt).unwrap(), r#"{"kind":"notice","text":"x","voice":"plain"}"#);
}

#[test]
fn the_prompt_carries_the_caches_expiry_always_sent_and_required_on_decode() {
    let prompt = |cache_expires_at: Option<&str>| GateRequest::Prompt {
        percent: 42,
        provider: "claude-code".into(),
        conversation: "c".into(),
        cache_expires_at: cache_expires_at.map(String::from),
        tokens: None,
        max_tokens: None,
        estimate: false,
    };
    let wire = serde_json::to_value(prompt(Some("2026-11-13T13:20:00Z"))).unwrap();
    assert_eq!(wire["cache_expires_at"], "2026-11-13T13:20:00Z");
    // no lifetime known: sent, as null
    let none = serde_json::to_value(prompt(None)).unwrap();
    assert!(none.as_object().unwrap().contains_key("cache_expires_at") && none["cache_expires_at"].is_null(), "{none}");
    // null is read as None; a line without the key does not decode
    let null: GateRequest = serde_json::from_str(
        r#"{"type": "prompt", "percent": 9, "provider": "p", "conversation": "c", "cache_expires_at": null}"#).unwrap();
    assert!(matches!(null, GateRequest::Prompt { cache_expires_at: None, percent: 9, .. }));
    assert!(serde_json::from_str::<GateRequest>(
        r#"{"type": "prompt", "percent": 9, "provider": "p", "conversation": "c"}"#).is_err());
}

#[test]
fn the_prompt_and_context_status_carry_tokens_and_max_tokens_both_optional() {
    // the prompt: sent when set (0 after a compaction is a figure), left out when none
    let prompt = |tokens: Option<u64>, max_tokens: Option<u64>| GateRequest::Prompt {
        percent: 42,
        provider: "claude-code".into(),
        conversation: "c".into(),
        cache_expires_at: None,
        tokens,
        max_tokens,
        estimate: false,
    };
    let wire = serde_json::to_value(prompt(Some(134000), Some(100000))).unwrap();
    assert_eq!((wire["tokens"].as_u64(), wire["max_tokens"].as_u64()), (Some(134000), Some(100000)), "{wire}");
    let zero = serde_json::to_value(prompt(Some(0), Some(100000))).unwrap();
    assert_eq!(zero["tokens"].as_u64(), Some(0), "{zero}");
    let none = serde_json::to_value(prompt(None, None)).unwrap();
    assert!(!none.as_object().unwrap().contains_key("tokens") && !none.as_object().unwrap().contains_key("max_tokens"), "{none}");
    // an older harness's prompt, without the keys, still decodes
    let old: GateRequest = serde_json::from_str(
        r#"{"type": "prompt", "percent": 9, "provider": "p", "conversation": "c", "cache_expires_at": null}"#).unwrap();
    assert!(matches!(old, GateRequest::Prompt { tokens: None, max_tokens: None, percent: 9, .. }));
    let full: GateRequest = serde_json::from_str(
        r#"{"type": "prompt", "percent": 9, "provider": "p", "conversation": "c", "cache_expires_at": null, "tokens": 134000, "max_tokens": 100000}"#).unwrap();
    assert!(matches!(full, GateRequest::Prompt { tokens: Some(134000), max_tokens: Some(100000), .. }));

    // context-status: the same two keys, both optional
    let status = Event::ContextStatus { percent: Some(37), cache_expires_at: None, tokens: Some(134000), max_tokens: Some(100000), estimate: false };
    let wire = serde_json::to_value(&status).unwrap();
    assert_eq!((wire["tokens"].as_u64(), wire["max_tokens"].as_u64()), (Some(134000), Some(100000)), "{wire}");
    let bare = serde_json::to_value(Event::ContextStatus { percent: Some(38), cache_expires_at: None, tokens: None, max_tokens: None, estimate: false }).unwrap();
    assert!(!bare.as_object().unwrap().contains_key("estimate"), "{bare}");
    assert_eq!(bare, serde_json::json!({"type": "context-status", "percent": 38}));
    let old: Event = serde_json::from_str(r#"{"type": "context-status", "percent": 38}"#).unwrap();
    assert!(matches!(old, Event::ContextStatus { tokens: None, max_tokens: None, .. }));
    let back: Event = serde_json::from_value(wire).unwrap();
    assert_eq!(back, status);
}

#[test]
fn the_prompt_and_context_status_flag_an_estimate_only_when_true() {
    let status = Event::ContextStatus { percent: Some(38), cache_expires_at: None, tokens: Some(38000), max_tokens: None, estimate: true };
    let wire = serde_json::to_value(&status).unwrap();
    assert_eq!(wire["estimate"], true, "{wire}");
    assert_eq!(serde_json::from_value::<Event>(wire).unwrap(), status);
    let old: Event = serde_json::from_str(r#"{"type": "context-status", "percent": 38}"#).unwrap();
    assert!(matches!(old, Event::ContextStatus { estimate: false, .. }));
    let prompt = GateRequest::Prompt {
        percent: 38,
        provider: "p".into(),
        conversation: "c".into(),
        cache_expires_at: None,
        tokens: Some(38000),
        max_tokens: None,
        estimate: true,
    };
    let wire = serde_json::to_value(&prompt).unwrap();
    assert_eq!(wire["estimate"], true, "{wire}");
    assert_eq!(serde_json::from_value::<GateRequest>(wire).unwrap(), prompt);
    let old: GateRequest = serde_json::from_str(
        r#"{"type": "prompt", "percent": 9, "provider": "p", "conversation": "c", "cache_expires_at": null}"#).unwrap();
    assert!(matches!(old, GateRequest::Prompt { estimate: false, .. }));
}

#[test]
fn a_line_carries_the_editor_context_left_out_when_none_and_absent_from_an_older_front_end() {
    // none: the line is as it always was
    let plain = GateReply::Line { text: "hi".into(), editor_context: None, shell: None, origin: None, reminder: None, by: None, mail_ids: vec![] };
    assert_eq!(serde_json::to_value(&plain).unwrap(), serde_json::json!({"type": "line", "text": "hi"}));
    let old: GateReply = serde_json::from_str(r#"{"type": "line", "text": "hi"}"#).unwrap();
    assert_eq!(old, plain);
    // a context: every field sent, null where it has none
    let context = EditorContext {
        path: "src/editor.rs".into(),
        cursor: Some(TextPosition { line: 3, column: 1 }),
        ..EditorContext::default()
    };
    let wire = serde_json::to_value(GateReply::Line { text: "this".into(), editor_context: Some(context.clone()), shell: None, origin: None, reminder: None, by: None, mail_ids: vec![] }).unwrap();
    let sent = wire["editor_context"].as_object().unwrap();
    for key in ["kind", "path", "selection", "cursor", "text", "truncated_lines", "also_open", "rev"] {
        assert!(sent.contains_key(key), "{key}: {wire}");
    }
    assert_eq!(wire["editor_context"]["kind"], "editor");
    // a sparse context reads its missing fields as none, kind editor; `rev` alone must be there (null when unknown)
    let sparse: EditorContext = serde_json::from_str(r#"{"path": "docs/c1.svg", "rev": null}"#).unwrap();
    assert_eq!(sparse, EditorContext { path: "docs/c1.svg".into(), ..EditorContext::default() });
    let viewer: EditorContext = serde_json::from_str(r#"{"kind": "viewer", "path": "docs/c1.svg", "rev": null}"#).unwrap();
    assert_eq!(viewer.kind, ContextKind::Viewer);
    let revised: EditorContext = serde_json::from_str(r#"{"path": "a.md", "rev": 7}"#).unwrap();
    assert_eq!(revised.rev, Some(7));
    assert!(serde_json::from_str::<EditorContext>(r#"{"path": "docs/c1.svg"}"#).is_err());
}

#[test]
fn the_cap_leaves_long_selected_text_out_and_counts_its_lines() {
    let with = |text: &str| EditorContext { text: Some(text.into()), ..EditorContext::default() }.capped();
    // at the cap: kept
    let at = "x".repeat(EDITOR_CONTEXT_TEXT_CAP);
    assert_eq!(with(&at).text.as_deref(), Some(at.as_str()));
    assert_eq!(with(&at).truncated_lines, None);
    // past it: out, its lines counted
    let past = "a line of text\n".repeat(EDITOR_CONTEXT_TEXT_CAP / 10);
    let capped = with(&past);
    assert_eq!((capped.text, capped.truncated_lines), (None, Some((EDITOR_CONTEXT_TEXT_CAP / 10) as u64)));
    // no text: nothing to cap
    assert_eq!(EditorContext::default().capped(), EditorContext::default());
}

/// the fields a decoder requires: a catalog line without one fails to decode.
/// A new field the previous release's sender does not send, if required,
/// breaks every decoder reading that sender (docs/wire-policy.md): a new field
/// is optional (`#[serde(default)]`), so this list only grows with a type that
/// is itself new
const REQUIRED_FIELDS: &[(&str, &str)] = &[
    ("in:agent-started", "address"),
    ("in:agent-started", "req"),
    ("in:agents", "req"),
    ("in:answer", "text"),
    ("in:decision", "answer"),
    ("in:file-moved", "from"),
    ("in:file-moved", "to"),
    ("in:line", "text"),
    ("in:prompt-cancelled", "req"),
    ("in:prompt-refused", "reason"),
    ("in:prompt-refused", "req"),
    ("in:prompt-scheduled", "prompt"),
    ("in:prompt-scheduled", "req"),
    ("in:pacing-answer", "ok"),
    ("in:pacing-answer", "req"),
    ("in:agent-command-result", "req"),
    ("in:emergency-result", "req"),
    ("in:stop-answer", "ok"),
    ("in:stop-answer", "req"),
    ("in:rename-agent", "name"),
    ("in:rename-agent", "req"),
    ("in:replay-more", "before"),
    ("in:start-refused", "reason"),
    ("in:start-refused", "req"),
    ("in:urgent-mail", "text"),
    ("in:harness-event", "text"),
    ("in:stop-pending", "active"),
    ("in:stop-pending", "at"),
    ("in:stop-pending", "by"),
    ("in:mcp-token", "server"),
    ("in:mcp-token", "state"),
    ("in:shell", "code"),
    ("in:shell", "command"),
    ("in:shell", "output"),
    ("in:shell-refused", "call"),
    ("in:shell-refused", "reason"),
    ("in:shell-result", "call"),
    ("in:shell-result", "id"),
    ("in:shell-result", "output"),
    ("in:shell-result", "shell"),
    ("in:shell-result", "state"),
    ("in:view-event", "payload"),
    ("in:worker-cancelled", "req"),
    ("in:worker-cancelled", "worker"),
    ("in:worker-due", "prompt"),
    ("in:worker-due", "run"),
    ("in:worker-due", "worker"),
    ("in:worker-refused", "reason"),
    ("in:worker-refused", "req"),
    ("in:worker-scheduled", "req"),
    ("in:worker-scheduled", "worker"),
    ("out:activity-event", "text"),
    ("out:agent-renamed", "ok"),
    ("out:agent-renamed", "req"),
    ("out:answer", "text"),
    ("out:answer-delta", "text"),
    ("out:approval-declined", "command"),
    ("out:approve", "command"),
    ("out:approve", "detail"),
    ("out:conversation-changed", "id"),
    ("out:conversation-deleted", "conversation"),
    ("out:conversation-divider", "id"),
    ("out:cwd-changed", "cwd"),
    ("out:entry", "entry"),
    ("out:file-moved", "from"),
    ("out:file-moved", "to"),
    ("out:hello", "protocol"),
    ("out:hello", "version"),
    ("out:history", "entry"),
    ("out:history-begin", "conversation"),
    ("out:history-begin", "reason"),
    ("out:history-done", "omitted"),
    ("out:list-agents", "req"),
    ("out:mcp-login", "server"),
    ("out:mcp-logout", "server"),
    ("out:mcp-token-wanted", "reason"),
    ("out:mcp-token-wanted", "server"),
    ("out:mcp-token-wanted", "url"),
    ("out:notice", "blank_after"),
    ("out:notice", "text"),
    ("out:notice", "voice"),
    ("out:open-file-editor", "path"),
    ("out:open-file-viewer", "path"),
    ("out:pacing-set", "req"),
    ("out:prepare-cold-result", "state"),
    ("out:prompt-cancel", "req"),
    ("out:prompt-schedule", "prompt"),
    ("out:prompt-schedule", "req"),
    ("out:prompt-schedule", "schedule"),
    ("out:scheduled-prompts", "microspace"),
    ("out:stop-after-turn", "agent"),
    ("out:stop-after-turn", "req"),
    ("out:carry-on", "agent"),
    ("out:carry-on", "req"),
    ("out:red-alert", "req"),
    ("out:red-alert", "topic"),
    ("out:agent-command", "req"),
    ("out:emergency-on", "req"),
    ("out:emergency-off", "req"),
    ("out:progress", "text"),
    ("out:progress-done", "blank_after"),
    ("out:progress-done", "text"),
    ("out:prompt", "cache_expires_at"),
    ("out:prompt", "conversation"),
    ("out:prompt", "percent"),
    ("out:prompt", "provider"),
    ("out:provider-changed", "name"),
    ("out:reply", "request"),
    ("out:shell", "command"),
    ("out:shell", "cwd"),
    ("out:shell", "shared"),
    ("out:shell-interrupt", "call"),
    ("out:shell-run", "call"),
    ("out:shell-run", "command"),
    ("out:shell-run", "cwd"),
    ("out:shell-run", "timeout"),
    ("out:shell-wait", "call"),
    ("out:shell-wait", "shell"),
    ("out:shell-wait", "timeout"),
    ("out:switch-requested", "agent"),
    ("out:start-agent", "model"),
    ("out:start-agent", "name"),
    ("out:start-agent", "provider"),
    ("out:start-agent", "req"),
    ("out:start-agent", "role"),
    ("out:start-agent", "task"),
    ("out:thinking-delta", "text"),
    ("out:title", "activity"),
    ("out:tool-banner", "args"),
    ("out:tool-banner", "attention"),
    ("out:tool-banner", "name"),
    ("out:tool-output", "call"),
    ("out:tool-output", "stream"),
    ("out:tool-output", "text"),
    ("out:tool-result", "ok"),
    ("out:tool-result", "summary"),
    ("out:tool-result", "tool"),
    ("out:usage-limits", "observed_at"),
    ("out:usage-limits", "source"),
    ("out:usage-spend", "fetched_at"),
    ("out:usage-spend", "source"),
    ("out:view-input", "payload"),
    ("out:worker", "id"),
    ("out:worker-cancel", "req"),
    ("out:worker-cancel", "worker"),
    ("out:worker-schedule", "prompt"),
    ("out:worker-schedule", "req"),
    ("out:worker-schedule", "schedule"),
    ("out:worker-schedule", "what"),
];

#[test]
fn only_the_listed_fields_are_required_on_decode() {
    let mut required = BTreeSet::new();
    for line in CATALOG.lines() {
        let fixture: Value = serde_json::from_str(line).unwrap();
        let (dir, wire) = (fixture["dir"].as_str().unwrap(), &fixture["wire"]);
        let Some(object) = wire.as_object() else { continue };
        let kind = wire["type"].as_str().unwrap_or("").to_string();
        for key in object.keys().filter(|k| *k != "type") {
            let mut cut = object.clone();
            cut.remove(key);
            let cut = Value::Object(cut);
            let decodes = match dir {
                "out" if REQUEST_TYPES.contains(&kind.as_str()) => serde_json::from_value::<GateRequest>(cut).is_ok(),
                "out" => serde_json::from_value::<Event>(cut).is_ok_and(|e| !matches!(e, Event::Unknown)),
                _ if UNGATED_TYPES.contains(&kind.as_str()) => serde_json::from_value::<Request>(cut).is_ok(),
                _ => serde_json::from_value::<GateReply>(cut).is_ok(),
            };
            if !decodes {
                required.insert((format!("{dir}:{kind}"), key.clone()));
            }
        }
    }
    let listed: BTreeSet<(String, String)> = REQUIRED_FIELDS.iter().map(|(t, f)| (t.to_string(), f.to_string())).collect();
    assert_eq!(required, listed);
}

#[test]
fn the_phase_two_additions_are_optional_and_left_out_when_absent() {
    use microprotocol::entry::Entry;
    use microprotocol::ui_events::{HELLO_FEATURE_PAUSE, ORIGIN_MAIL};
    // provider-changed: `usage_limits` absent reads as unknown, and is left out
    let old: Event = serde_json::from_str(r#"{"type": "provider-changed", "name": "p"}"#).unwrap();
    assert_eq!(old, Event::ProviderChanged { name: "p".into(), usage_limits: None, tier: None, account: None, emergency: false, emergency_provider: None, display_name: None, model: None });
    assert_eq!(serde_json::to_value(&old).unwrap(), serde_json::json!({"type": "provider-changed", "name": "p"}));
    let api: Event = serde_json::from_str(r#"{"type": "provider-changed", "name": "p", "usage_limits": false}"#).unwrap();
    assert_eq!(api, Event::ProviderChanged { name: "p".into(), usage_limits: Some(false), tier: None, account: None, emergency: false, emergency_provider: None, display_name: None, model: None });
    // (since v7.17.0) the name a person reads and the model's id: optional, left out when absent
    let named: Event = serde_json::from_str(r#"{"type": "provider-changed", "name": "z-ai/glm", "display_name": "Z.ai", "model": "accounts/x/models/glm-5"}"#).unwrap();
    assert!(matches!(&named, Event::ProviderChanged { display_name: Some(d), model: Some(m), .. } if d == "Z.ai" && m == "accounts/x/models/glm-5"));
    assert_eq!(serde_json::to_value(&named).unwrap()["display_name"], "Z.ai");
    // and the summary's copies
    let summary: microprotocol::agents::SummaryFields = serde_json::from_str(r#"{"provider_display_name": "Claude Code", "model": "claude-opus-5-5"}"#).unwrap();
    assert_eq!((summary.provider_display_name.as_deref(), summary.model.as_deref()), (Some("Claude Code"), Some("claude-opus-5-5")));
    assert_eq!(serde_json::to_string(&microprotocol::agents::SummaryFields::default()).unwrap(), "{}");
    // the gates: `ask` absent decodes as None
    let approve: GateRequest = serde_json::from_str(r#"{"type": "approve", "command": "c", "detail": "d"}"#).unwrap();
    assert_eq!(approve, GateRequest::Approve { command: "c".into(), detail: "d".into(), ask: None, source: None, read_pass_host: None, call_id: None, five_minutes: None, choices: vec![], default: None });
    // ... and so does `read_pass_host` (absent: `r` is not offered), left out when none
    assert_eq!(serde_json::to_value(&approve).unwrap(), serde_json::json!({"type": "approve", "command": "c", "detail": "d"}));
    for host in ["docs.rs", ""] {
        let line = serde_json::json!({"type": "approve", "command": "c", "detail": "d", "read_pass_host": host});
        let offered: GateRequest = serde_json::from_value(line.clone()).unwrap();
        assert_eq!(offered, GateRequest::Approve { command: "c".into(), detail: "d".into(), ask: None, source: None, read_pass_host: Some(host.into()), call_id: None, five_minutes: None, choices: vec![], default: None });
        assert_eq!(serde_json::to_value(&offered).unwrap(), line, "an empty host is present, not absent");
    }
    // the call's id (since v5.19.0): the harness copies it onto its `approval` and `notification` entries
    let line = serde_json::json!({"type": "approve", "command": "c", "detail": "d", "ask": "7", "call_id": "toolu_01b"});
    let with_call: GateRequest = serde_json::from_value(line.clone()).unwrap();
    assert_eq!(with_call, GateRequest::Approve { command: "c".into(), detail: "d".into(), ask: Some("7".into()), source: None,
                                                 read_pass_host: None, call_id: Some("toolu_01b".into()), five_minutes: None, choices: vec![], default: None });
    assert_eq!(serde_json::to_value(&with_call).unwrap(), line);
    // whether a `5` opens the five-minute pass here: absent (an older harness) is None, and a
    // present false is kept, not dropped as a default
    for flag in [true, false] {
        let line = serde_json::json!({"type": "approve", "command": "remember --- /remember x", "detail": "d", "five_minutes": flag});
        let gate: GateRequest = serde_json::from_value(line.clone()).unwrap();
        assert!(matches!(&gate, GateRequest::Approve { five_minutes: Some(f), .. } if *f == flag), "{gate:?}");
        assert_eq!(serde_json::to_value(&gate).unwrap(), line);
    }
    // the answer `r` is one raw decision, a comment riding it as on any other
    assert_eq!(microprotocol::ui_events::DECISION_READ_PASS, "r");
    let answer: GateReply = serde_json::from_str(r#"{"type": "decision", "answer": "r: docs only"}"#).unwrap();
    assert_eq!(answer, GateReply::Decision { answer: "r: docs only".into() });
    // ... and so does `source`, on the gate and on the banner (docs/mcp-client.md)
    let from_mcp: GateRequest = serde_json::from_str(
        r#"{"type": "approve", "command": "c", "detail": "d", "source": {"kind": "mcp", "server": "docs"}}"#).unwrap();
    assert_eq!(from_mcp, GateRequest::Approve {
        command: "c".into(), detail: "d".into(), ask: None, read_pass_host: None, call_id: None, five_minutes: None, choices: vec![], default: None,
        source: Some(microprotocol::mcp::ToolSource::Mcp { server: "docs".into() }),
    });
    let banner: Result<Event, _> = serde_json::from_str(
        r#"{"type": "tool-banner", "name": "docs__search", "args": "q", "attention": "plain", "source": {"kind": "future", "x": 1}}"#);
    let banner = banner.unwrap_or_else(|e| panic!("a banner with a source of a kind not known must decode: {e}"));
    assert!(matches!(banner, Event::ToolBanner { source: Some(microprotocol::mcp::ToolSource::Other), .. }));
    let reply: GateRequest = serde_json::from_str(r#"{"type": "reply", "request": "q", "ask": "7"}"#).unwrap();
    assert_eq!(reply, GateRequest::Reply { request: "q".into(), ask: Some("7".into()) });
    // a line's origin: absent is typed
    let typed: GateReply = serde_json::from_str(r#"{"type": "line", "text": "hi"}"#).unwrap();
    assert!(matches!(typed, GateReply::Line { origin: None, .. }));
    let nudge = GateReply::Line { text: "check your macromail".into(), editor_context: None, shell: None, origin: Some(ORIGIN_MAIL.into()), reminder: None, by: None, mail_ids: vec![] };
    assert_eq!(serde_json::to_value(&nudge).unwrap(),
               serde_json::json!({"type": "line", "text": "check your macromail", "origin": "mail"}));
    // a sent command's line carries who sent it; an older line decodes without `by`
    let sent: GateReply = serde_json::from_str(r#"{"type": "line", "text": "/tier large", "origin": "harness", "by": "arch/2026-12-06-000000+0800"}"#).unwrap();
    assert!(matches!(&sent, GateReply::Line { by: Some(b), .. } if b == "arch/2026-12-06-000000+0800"));
    assert_eq!(serde_json::to_value(&sent).unwrap()["by"], "arch/2026-12-06-000000+0800");
    assert!(matches!(typed, GateReply::Line { by: None, .. }));
    // a nudge names every message it covers; an older line decodes without `mail_ids`
    let ids = r#"{"type":"line","text":"check your macromail","origin":"mail","mail_ids":["20261206145547-mitp-mitp","20261206145740-mitp-mitp"]}"#;
    let carried: GateReply = serde_json::from_str(ids).unwrap();
    assert!(matches!(&carried, GateReply::Line { mail_ids, .. } if mail_ids.len() == 2 && mail_ids[0].ends_with("5547-mitp-mitp")));
    assert_eq!(serde_json::to_string(&carried).unwrap(), ids);
    assert!(matches!(serde_json::from_str::<GateReply>(r#"{"type":"line","text":"hi","origin":"mail"}"#).unwrap(), GateReply::Line { mail_ids, .. } if mail_ids.is_empty()));
    // the pause reply and its feature
    assert_eq!(serde_json::to_value(GateReply::Pause).unwrap(), serde_json::json!({"type": "pause"}));
    assert_eq!(HELLO_FEATURE_PAUSE, "pause");
    // the unpause reply and its feature: a bare reply for the prompt gate, a verb an older MICA cannot decode
    assert_eq!(serde_json::to_value(GateReply::Unpause).unwrap(), serde_json::json!({"type": "unpause"}));
    assert_eq!(serde_json::from_str::<GateReply>(r#"{"type":"unpause"}"#).unwrap(), GateReply::Unpause);
    assert_eq!(microprotocol::ui_events::HELLO_FEATURE_UNPAUSE, "unpause");
    assert!(serde_json::from_str::<Request>(r#"{"type":"unpause"}"#).is_err(), "not an ungated request");
    // a user entry's origin survives a replay's copy
    let entry = Entry::new(&microprotocol::entry::Body::User { text: "t".into() }, "2026-11-16T09:00:00+11:00").with_origin(ORIGIN_MAIL);
    let echoed: Event = serde_json::from_value(serde_json::to_value(Event::Entry { entry: entry.clone() }).unwrap()).unwrap();
    assert_eq!(echoed, Event::Entry { entry });
}

#[test]
fn newer_usage_figures_supersede_older_ones() {
    use microprotocol::ui_events::{UsageLimits, USAGE_SOURCE_CLAUDE_SUBSCRIPTION};
    let at = |observed_at| UsageLimits {
        source: USAGE_SOURCE_CLAUDE_SUBSCRIPTION.into(), observed_at, status: None, resets_at: None,
        limiting_window: None, windows: vec![], overage: None, account: None,
    };
    assert!(at(20).supersedes(&at(10)));
    assert!(at(10).supersedes(&at(10)), "a tie goes to the later arrival");
    assert!(!at(10).supersedes(&at(20)));
}

#[test]
fn the_catalogs_account_lines_read_into_their_types_with_the_account() {
    // docs/claude-accounts.md: `account` is the name in claude-accounts.json; absent means `default`
    let wires: Vec<Value> = CATALOG.lines().map(|l| serde_json::from_str::<Value>(l).unwrap()).map(|f| f["wire"].clone()).collect();
    let with_account = |ty: &str| wires.iter().filter(|w| w["type"] == ty && w.get("account").is_some()).cloned().collect::<Vec<_>>();
    let limits = with_account("usage-limits");
    assert_eq!(limits.len(), 1);
    let Event::UsageLimits(l) = serde_json::from_value::<Event>(limits[0].clone()).unwrap() else { panic!("not usage-limits") };
    assert_eq!(l.account.as_deref(), Some("work"));
    let spend = with_account("usage-spend");
    assert_eq!(spend.len(), 1);
    let Event::UsageSpend(s) = serde_json::from_value::<Event>(spend[0].clone()).unwrap() else { panic!("not usage-spend") };
    assert_eq!(s.account.as_deref(), Some("work"));
    // and a line without one reads as none (the default account), and is written without
    let bare = wires.iter().find(|w| w["type"] == "usage-limits" && w.get("account").is_none()).unwrap();
    let Event::UsageLimits(b) = serde_json::from_value::<Event>(bare.clone()).unwrap() else { panic!("not usage-limits") };
    assert_eq!(b.account, None);
    assert!(serde_json::to_value(Event::UsageLimits(b)).unwrap().get("account").is_none());
}

#[test]
fn the_hello_ui_arguments_default_to_none_and_decode_when_sent() {
    use microprotocol::ui_events::UiSettings;
    let mut ui = serde_json::to_value(UiSettings::default()).unwrap();
    assert!(ui.get("arguments").is_none(), "an empty map is left out");
    let old: UiSettings = serde_json::from_value(ui.clone()).unwrap();
    assert!(old.arguments.is_empty());
    ui.as_object_mut().unwrap().insert("arguments".into(), serde_json::json!({"model": ["opus", "sonnet"]}));
    let decoded: UiSettings = serde_json::from_value(ui).unwrap();
    assert_eq!(decoded.arguments["model"], ["opus", "sonnet"]);
}

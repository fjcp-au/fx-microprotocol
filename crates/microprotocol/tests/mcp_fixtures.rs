//! docs/fixtures/mcp-control.jsonl round-trips through the serde types, and
//! what it says of names, sources and the rest is what the helpers make: the
//! fixture a toolbox's or a harness's tests read can never drift from the wire
//! (docs/mcp-client.md).

use std::collections::BTreeMap;

use microprotocol::mcp::{McpContent, McpDown, McpServerSpec, McpState, McpTool, McpTransportSpec, McpUp, ToolSource, TOOLBOX_MCP_AUTH_PROTOCOL, TOOLBOX_MCP_PROTOCOL};
use microprotocol_util::mcp_names::{name_tools, DropReason, NameError};
use serde_json::{json, Value};

const SESSION: &str = include_str!("../../../docs/fixtures/mcp-control.jsonl");

fn lines() -> Vec<(usize, String, Value)> {
    SESSION
        .lines()
        .enumerate()
        .map(|(n, line)| {
            let fixture: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("line {}: {e}", n + 1));
            (n + 1, fixture["dir"].as_str().unwrap().to_string(), fixture["wire"].clone())
        })
        .collect()
}

#[test]
fn every_line_round_trips() {
    let (mut down, mut up) = (Vec::new(), Vec::new());
    for (n, dir, wire) in lines() {
        match dir.as_str() {
            "to_toolbox" => {
                let msg: McpDown = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("line {n}: {e}"));
                assert_ne!(msg, McpDown::Unknown, "line {n}");
                assert_eq!(serde_json::to_value(&msg).unwrap(), wire, "line {n}: re-encoded differently");
                down.push(msg);
            }
            "from_toolbox" => {
                let msg: McpUp = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("line {n}: {e}"));
                assert_ne!(msg, McpUp::Unknown, "line {n}");
                assert_eq!(serde_json::to_value(&msg).unwrap(), wire, "line {n}: re-encoded differently");
                up.push(msg);
            }
            other => panic!("line {n}: dir is to_toolbox or from_toolbox: {other}"),
        }
    }
    assert!(down.iter().any(|m| matches!(m, McpDown::McpServers { .. })));
    assert!(down.iter().any(|m| matches!(m, McpDown::McpCancel { .. })));
    assert!(up.iter().any(|m| matches!(m, McpUp::McpTools { .. })));
    assert!(down.iter().any(|m| matches!(m, McpDown::McpAuth { authorization: None, .. })));
    assert!(down.iter().any(|m| matches!(m, McpDown::McpAuth { authorization: Some(_), .. })));
    for state in [McpState::Started, McpState::Failed, McpState::Down, McpState::Restarted, McpState::NeedsSignIn, McpState::Unauthorized, McpState::InsufficientScope] {
        assert!(up.iter().any(|m| matches!(m, McpUp::McpStatus { state: s, .. } if *s == state)), "{state:?}");
    }
}

#[test]
fn every_call_is_answered_once_and_a_cancel_names_a_call() {
    let (mut asked, mut answered, mut cancelled) = (Vec::new(), Vec::new(), Vec::new());
    for (_, _, wire) in lines() {
        match serde_json::from_value::<McpDown>(wire.clone()) {
            Ok(McpDown::McpCall { id, .. }) => asked.push(id),
            Ok(McpDown::McpCancel { id }) => cancelled.push(id),
            _ => {}
        }
        if let Ok(McpUp::McpResult { id, .. }) = serde_json::from_value::<McpUp>(wire) {
            answered.push(id);
        }
    }
    asked.sort();
    answered.sort();
    assert_eq!(asked, answered);
    assert!(cancelled.iter().all(|id| asked.contains(id)));
}

#[test]
fn the_servers_line_carries_what_a_client_needs_and_its_debug_holds_no_secret() {
    let (_, _, wire) = lines().into_iter().next().unwrap();
    let McpDown::McpServers { servers } = serde_json::from_value(wire).unwrap() else { panic!() };
    let by_name: BTreeMap<&str, &McpServerSpec> = servers.iter().map(|s| (s.name.as_str(), s)).collect();
    assert!(by_name["docs"].transport.is_http());
    assert!(!by_name["fixture"].transport.is_http());
    assert_eq!(by_name["fixture"].rules.len(), 1);
    let McpTransportSpec::Http { headers, .. } = &by_name["docs"].transport else { panic!() };
    assert!(headers["Authorization"].contains("fixture-not-a-secret"));
    let shown = format!("{:?}", by_name["docs"]);
    assert!(!shown.contains("fixture-not-a-secret") && shown.contains("Authorization"), "{shown}");
}

#[test]
fn the_tools_line_is_named_by_the_shared_helper_and_carries_its_source() {
    let tools: Vec<McpTool> = lines()
        .into_iter()
        .find_map(|(_, _, wire)| match serde_json::from_value::<McpUp>(wire) {
            Ok(McpUp::McpTools { tools, offered, hash, previous_hash, .. }) => {
                assert_eq!(offered, 13);
                assert_ne!(hash, previous_hash);
                Some(tools)
            }
            _ => None,
        })
        .unwrap();
    let mut servers = BTreeMap::new();
    servers.insert("fixture".to_string(), tools.iter().map(|t| t.name.clone()).collect::<Vec<_>>());
    let naming = name_tools(&servers, |name| name == "fixture__echo");
    let names: Vec<&str> = naming.named.iter().map(|n| n.name.as_str()).collect();
    assert!(names.contains(&"fixture__weird_name"), "{names:?}");
    assert!(names.contains(&"fixture__add") && !names.contains(&"fixture__echo"), "{names:?}");
    let weird = naming.named.iter().find(|n| n.name == "fixture__weird_name").unwrap();
    assert_eq!(weird.tool, "weird.name", "a call carries the server's own name");
    let reasons: Vec<&DropReason> = naming.dropped.iter().map(|d| &d.reason).collect();
    assert!(matches!(reasons.iter().find(|r| matches!(r, DropReason::Name(_))), Some(DropReason::Name(NameError::TooLong { budget: 53, .. }))));
    assert!(reasons.contains(&&DropReason::Reserved));

    let echo = tools.iter().find(|t| t.name == "echo").unwrap();
    let def = echo.definition("fixture__echo", "fixture");
    assert_eq!(ToolSource::of_tool(&def), Some(ToolSource::Mcp { server: "fixture".into() }));
    assert_eq!(def["annotations"]["readOnlyHint"], true);
}

#[test]
fn a_result_reads_text_and_images_and_the_flags() {
    let results: BTreeMap<u64, McpUp> = lines()
        .into_iter()
        .filter_map(|(_, _, wire)| match serde_json::from_value::<McpUp>(wire) {
            Ok(r @ McpUp::McpResult { .. }) => Some((if let McpUp::McpResult { id, .. } = &r { *id } else { 0 }, r)),
            _ => None,
        })
        .collect();
    let McpUp::McpResult { content, .. } = &results[&9] else { panic!() };
    assert!(matches!(&content[1], McpContent::Image { mime_type, .. } if mime_type == "image/png"));
    assert_eq!(McpContent::text_of(content), "an image follows");
    assert!(matches!(&results[&10], McpUp::McpResult { is_error: true, .. }));
    assert!(matches!(&results[&11], McpUp::McpResult { aborted: true, content, .. } if content.is_empty()));
    assert!(matches!(&results[&12], McpUp::McpResult { truncated: true, .. }));
}

#[test]
fn a_call_with_save_to_is_answered_with_a_note_and_where_it_went() {
    let mut save_to = None;
    let mut saved = None;
    for (_, _, wire) in lines() {
        if let Ok(McpDown::McpCall { id: 15, save_to: s, .. }) = serde_json::from_value::<McpDown>(wire.clone()) {
            save_to = s;
        }
        if let Ok(McpUp::McpResult { id: 15, content, saved: s, .. }) = serde_json::from_value::<McpUp>(wire) {
            assert!(McpContent::text_of(&content).starts_with("saved to "));
            saved = s;
        }
    }
    assert_eq!(save_to.as_deref(), Some("$(tmp)/"));
    let saved = saved.unwrap();
    assert_eq!((saved.bytes, saved.lines, saved.files.is_empty()), (200000, 1, true));
}

#[test]
fn a_line_a_later_release_adds_decodes_as_unknown_and_the_protocol_is_the_documented_one() {
    let down: McpDown = serde_json::from_value(json!({"type": "mcp_future", "x": 1})).unwrap();
    assert_eq!(down, McpDown::Unknown);
    let up: McpUp = serde_json::from_value(json!({"type": "mcp_future", "x": 1})).unwrap();
    assert_eq!(up, McpUp::Unknown);
    let status: McpUp = serde_json::from_value(json!({"type": "mcp_status", "server": "s", "state": "hibernating", "extra": true})).unwrap();
    assert!(matches!(status, McpUp::McpStatus { state: McpState::Unknown, .. }));
    let part: McpContent = serde_json::from_value(json!({"type": "audio", "data": "x"})).unwrap();
    assert_eq!(part, McpContent::Unknown);
    assert_eq!(TOOLBOX_MCP_PROTOCOL, 9);
    assert_eq!(TOOLBOX_MCP_AUTH_PROTOCOL, 10);
}

#[test]
fn an_oauth_server_spec_carries_auth_and_an_older_spec_reads_none() {
    let spec: McpServerSpec = serde_json::from_value(json!({
        "name": "o", "transport": {"type": "http", "url": "https://o.example/mcp"}, "trust": "sandbox", "approval": "call", "auth": "oauth"
    }))
    .unwrap();
    assert_eq!(spec.auth.as_deref(), Some("oauth"));
    assert_eq!(serde_json::to_value(&spec).unwrap()["auth"], "oauth");
    let old: McpServerSpec =
        serde_json::from_value(json!({"name": "o", "transport": {"type": "http", "url": "https://o.example/mcp"}, "trust": "sandbox", "approval": "call"})).unwrap();
    assert_eq!(old.auth, None);
    assert!(serde_json::to_value(&old).unwrap().get("auth").is_none(), "left out when none");
    let up: McpUp = serde_json::from_value(json!({"type": "mcp_status", "server": "o", "state": "insufficient_scope", "scope": "a b"})).unwrap();
    assert!(matches!(up, McpUp::McpStatus { state: McpState::InsufficientScope, scope: Some(s), .. } if s == "a b"));
}

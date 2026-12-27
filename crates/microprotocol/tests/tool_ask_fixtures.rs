//! docs/fixtures/tool-ask.jsonl round-trips through the serde types: the ask, answer and
//! commands lines of tools in the toolbox (docs/tools-in-toolbox.md), and the fixed table of
//! who may ask what.

use microprotocol::tool_ask::{ask_allowed, AskKind, CommandEntry, GateClass, ToolsDown, ToolsUp, ASK_FD, TOOLBOX_TOOLS_PROTOCOL, TOOL_ASKS};
use serde_json::{json, Value};

const STREAM: &str = include_str!("../../../docs/fixtures/tool-ask.jsonl");

#[test]
fn every_line_round_trips_and_every_kind_is_there() {
    let mut kinds = Vec::new();
    let mut commands: Vec<CommandEntry> = Vec::new();
    for (i, line) in STREAM.lines().enumerate() {
        let n = i + 1;
        let fixture: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("line {n}: {e}"));
        let wire = &fixture["wire"];
        match fixture["dir"].as_str().unwrap() {
            "control_up" => {
                let up: ToolsUp = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("line {n}: {e}"));
                assert_eq!(&serde_json::to_value(&up).unwrap(), wire, "line {n}");
                let ToolsUp::Ask { kind, .. } = up else { panic!("line {n}: not an ask") };
                kinds.push(kind);
            }
            "control_down" => {
                let down: ToolsDown = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("line {n}: {e}"));
                assert_eq!(&serde_json::to_value(&down).unwrap(), wire, "line {n}");
                if let ToolsDown::Commands { commands: c } = down {
                    commands = c;
                }
            }
            other => panic!("line {n}: dir {other}"),
        }
    }
    for kind in [AskKind::Line, AskKind::Human, AskKind::YesNo, AskKind::Progress, AskKind::End, AskKind::Command] {
        assert!(kinds.contains(&kind), "{kind:?} has no fixture line");
    }
    assert_eq!(commands.len(), 2);
    assert_eq!(commands[0].gate, GateClass::Approve);
    assert_eq!(commands[1].gate, GateClass::None);
    assert_eq!(commands[1].when, "", "an omitted `when` reads as empty and is left out again");
}

#[test]
fn an_unknown_type_or_kind_is_skipped_not_fatal() {
    let down: ToolsDown = serde_json::from_value(json!({"type": "later", "x": 1})).unwrap();
    assert_eq!(down, ToolsDown::Unknown);
    let up: ToolsUp = serde_json::from_value(json!({"type": "later"})).unwrap();
    assert_eq!(up, ToolsUp::Unknown);
    let ask: ToolsUp = serde_json::from_value(json!({"type": "ask", "call_id": 1, "kind": "later"})).unwrap();
    assert_eq!(ask, ToolsUp::Ask { call_id: 1, kind: AskKind::Unknown, body: Value::Null });
    let gate: GateClass = serde_json::from_value(json!("later")).unwrap();
    assert_eq!(gate, GateClass::Unknown);
}

#[test]
fn the_fixed_table_allows_only_its_own_asks() {
    let commands = vec![CommandEntry {
        name: "agent-rename".into(),
        description: "d".into(),
        when: String::new(),
        schema: json!({"type": "object"}),
        gate: GateClass::Approve,
    }];
    let none = json!({});
    let line = |t: &str| json!({"type": t, "req": "c1"});
    let cmd = |c: &str| json!({"command": c, "arguments": {}});
    assert!(ask_allowed("ask-human", AskKind::Human, &none, &commands));
    assert!(ask_allowed("ask-yes-no", AskKind::YesNo, &none, &commands));
    assert!(TOOL_ASKS.iter().any(|(t, k, _)| *t == microprotocol::limits::YES_NO_TOOL && *k == AskKind::YesNo), "YES_NO_TOOL is the TOOL_ASKS name");
    assert!(!ask_allowed("ask-human", AskKind::YesNo, &none, &commands), "the wrong kind");
    assert!(!ask_allowed("ask-yes-no", AskKind::Human, &none, &commands), "the wrong kind");
    assert!(ask_allowed("set-progress", AskKind::Progress, &none, &commands));
    assert!(ask_allowed("end-agent", AskKind::End, &none, &commands));
    assert!(ask_allowed("agent-rename", AskKind::Command, &cmd("agent-rename"), &commands));
    assert!(!ask_allowed("ask-human", AskKind::End, &none, &commands), "the wrong kind");
    assert!(ask_allowed("agent-archive", AskKind::Line, &line("archive-conversation"), &commands), "232635");
    assert!(!ask_allowed("agent-archive", AskKind::Line, &line("pause"), &commands), "agent-archive sends only its own line");
    assert!(!ask_allowed("agent-sleep", AskKind::Line, &line("archive-conversation"), &commands), "no other tool sends it");
    assert!(!ask_allowed("read-file", AskKind::Line, &line("start-agent"), &commands), "a tool not in the table");
    assert!(!ask_allowed("read-file", AskKind::Command, &cmd("read-file"), &commands), "not a command");
    assert!(!ask_allowed("end-agent", AskKind::Unknown, &none, &commands), "an unknown kind");
    assert!(!ask_allowed("agent-rename", AskKind::Command, &cmd("agent-rename"), &[]), "a command the table no longer lists");
    assert!(!ask_allowed("agent-rename", AskKind::Command, &cmd("agent"), &commands), "a command tool asking for another command");
    assert!(!ask_allowed("agent-rename", AskKind::Command, &none, &commands), "a command ask with no command");
    assert!(!ask_allowed("start-agent", AskKind::Line, &none, &commands), "a line with no type");
    for (tool, kind, lines) in TOOL_ASKS {
        assert!(!ask_allowed(tool, AskKind::Command, &cmd(tool), &[]), "{tool}");
        assert_eq!(*kind == AskKind::Line, !lines.is_empty(), "{tool}: line types go with the line kind");
        for own in *lines {
            assert!(ask_allowed(tool, AskKind::Line, &line(own), &commands), "{tool} may send {own}");
        }
        for (other, _, other_lines) in TOOL_ASKS {
            for foreign in *other_lines {
                if !lines.contains(foreign) {
                    assert!(!ask_allowed(tool, AskKind::Line, &line(foreign), &commands), "{tool} may not send {other}'s {foreign}");
                }
            }
        }
    }
}

/// 175657: the toolbox binds a call's arguments to the manifest's, so `end-agent` must declare `reason` and `keep`
#[test]
fn end_agent_manifest_declares_reason_and_keep() {
    use microprotocol_sandbox::scripts::{parse_comment_front_matter, script_arguments, HARNESS_TOOL_SCRIPTS};
    let (_, text) = HARNESS_TOOL_SCRIPTS.iter().find(|(n, _)| *n == "end-agent").expect("end-agent is listed");
    let meta = parse_comment_front_matter(text).unwrap();
    let args = script_arguments(meta.get("args"));
    let shape: Vec<(&str, &str, bool)> = args.iter().map(|a| (a.name.as_str(), a.arg_type.as_str(), a.required)).collect();
    assert_eq!(shape, vec![("reason", "string", false), ("keep", "boolean", false)]);
}

#[test]
fn every_moved_tools_front_matter_parses_and_agrees_with_the_fixed_table() {
    use microprotocol_sandbox::scripts::{parse_comment_front_matter, script_arguments, HARNESS_TOOL_SCRIPTS};
    use microprotocol::tool_ask::{ASKS_HARNESS_KEY, HARNESS_COMMAND_TOOL};
    let names: Vec<&str> = HARNESS_TOOL_SCRIPTS.iter().map(|(n, _)| *n).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted, "in name order");
    for (name, text) in HARNESS_TOOL_SCRIPTS {
        let meta = parse_comment_front_matter(text).unwrap_or_else(|e| panic!("{name}: {e}"));
        let description = meta.get("description").and_then(Value::as_str).unwrap_or_default();
        assert!(!description.trim().is_empty(), "{name}");
        let when = meta.get("when").and_then(Value::as_str).unwrap_or_default();
        assert!(!when.trim().is_empty() && !when.contains('\n'), "{name}: a one-line `when:`");
        let args = meta.get("args");
        assert!(matches!(args, Some(Value::Array(_))), "{name}");
        assert_eq!(script_arguments(args).len(), args.unwrap().as_array().unwrap().len(), "{name}: every arg parses");
        let asks: Option<AskKind> = meta.get(ASKS_HARNESS_KEY).map(|v| serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{name}: {e}")));
        // the one built-in every command's tool runs: its ask is checked against the commands table, not TOOL_ASKS
        let in_table = if name == HARNESS_COMMAND_TOOL {
            Some(AskKind::Command)
        } else {
            TOOL_ASKS.iter().find(|(t, _, _)| *t == name).map(|(_, k, _)| *k)
        };
        assert_eq!(asks, in_table, "{name}: `asks-harness:` and TOOL_ASKS agree");
        assert_ne!(asks, Some(AskKind::Unknown), "{name}");
    }
}

#[test]
fn every_tool_that_may_ask_has_front_matter_listed() {
    use microprotocol_sandbox::scripts::HARNESS_TOOL_SCRIPTS;
    for (tool, _, _) in TOOL_ASKS {
        assert!(HARNESS_TOOL_SCRIPTS.iter().any(|(n, _)| n == tool), "{tool}: in TOOL_ASKS but not in HARNESS_TOOL_SCRIPTS (024924)");
    }
}

#[test]
fn harness_command_is_listed_and_asks_with_the_command_kind() {
    use microprotocol::tool_ask::HARNESS_COMMAND_TOOL;
    use microprotocol_sandbox::scripts::{parse_comment_front_matter, HARNESS_TOOL_SCRIPTS};
    let (_, text) = HARNESS_TOOL_SCRIPTS.iter().find(|(n, _)| *n == HARNESS_COMMAND_TOOL).expect("harness-command is listed");
    let meta = parse_comment_front_matter(text).unwrap();
    assert_eq!(meta.get("asks-harness").and_then(Value::as_str), Some("command"));
    assert!(meta.get("approve").is_none(), "the gate is the harness's, per command");
}

#[test]
fn the_constants() {
    assert_eq!(TOOLBOX_TOOLS_PROTOCOL, 12);
    assert_eq!(ASK_FD, 3);
}

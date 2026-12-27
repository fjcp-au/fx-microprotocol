//! Model tiers and the home directory on the wire (docs/model-tiers.md,
//! docs/agent-home.md): `tier` on `provider-changed`, `start-agent`, the
//! agent `start` payload, the session summary and the `agents` entry; `home`
//! on `cwd-changed`, `start-agent`, the `start` payload and the summary. Each
//! is additive, so a reader of v6.7.0 --- the `*670` copies below, which are
//! that version's types as they were --- still decodes the new lines and
//! ignores the new keys; that includes a reader that rejects nothing it does
//! not know, as the Swift decoders of FXIsoscope and FXMacroscope do.

use microprotocol::agents::{AgentEntry, Role, StartFields, SummaryFields};
use microprotocol::ui_events::Event;
use serde::Deserialize;
use serde_json::json;

/// `provider-changed` and `cwd-changed`, as a v6.7.0 reader had them
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum Event670 {
    ProviderChanged {
        name: String,
        #[serde(default)]
        usage_limits: Option<bool>,
    },
    CwdChanged {
        cwd: String,
    },
    StartAgent {
        req: String,
        name: String,
        provider: String,
        model: String,
        task: String,
    },
    #[serde(other)]
    Unknown,
}

/// the harness protocol's `start` payload fields and a summary's, as v6.7.0 had them
#[derive(Debug, Deserialize)]
struct StartFields670 {
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    task: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SummaryFields670 {
    #[serde(default)]
    starter: Option<String>,
    #[serde(default)]
    starred: bool,
}

#[derive(Debug, Deserialize)]
struct AgentEntry670 {
    name: String,
    #[serde(default)]
    provider: String,
}

#[test]
fn provider_changed_carries_the_tier_and_an_older_reader_ignores_it() {
    let line = json!({"type": "provider-changed", "name": "claude-code/opus", "usage_limits": true, "tier": "large"});
    let event: Event = serde_json::from_value(line.clone()).unwrap();
    assert_eq!(event, Event::ProviderChanged { name: "claude-code/opus".into(), usage_limits: Some(true), tier: Some("large".into()), account: None, emergency: false, emergency_provider: None, display_name: None, model: None });
    assert_eq!(serde_json::to_value(&event).unwrap(), line);
    // absent: the agent pins no tier, and none is written
    let plain: Event = serde_json::from_value(json!({"type": "provider-changed", "name": "claude-code-opus"})).unwrap();
    assert_eq!(plain, Event::ProviderChanged { name: "claude-code-opus".into(), usage_limits: None, tier: None, account: None, emergency: false, emergency_provider: None, display_name: None, model: None });
    assert_eq!(serde_json::to_value(&plain).unwrap(), json!({"type": "provider-changed", "name": "claude-code-opus"}));
    // a tier of the user's own naming is carried as it is
    let user: Event = serde_json::from_value(json!({"type": "provider-changed", "name": "p", "tier": "huge"})).unwrap();
    assert!(matches!(user, Event::ProviderChanged { tier: Some(t), .. } if t == "huge"));
    // a 6.7.0 reader
    let old: Event670 = serde_json::from_value(line).unwrap();
    assert_eq!(old, Event670::ProviderChanged { name: "claude-code/opus".into(), usage_limits: Some(true) });
}

#[test]
fn cwd_changed_carries_the_home_with_every_one_and_an_older_reader_ignores_it() {
    let line = json!({"type": "cwd-changed", "cwd": "tools/fx-x/docs", "home": "tools/fx-x"});
    let event: Event = serde_json::from_value(line.clone()).unwrap();
    assert_eq!(event, Event::CwdChanged { cwd: "tools/fx-x/docs".into(), home: Some("tools/fx-x".into()) });
    assert_eq!(serde_json::to_value(&event).unwrap(), line);
    // the default home is sent too: `.` at the root
    let root: Event = serde_json::from_value(json!({"type": "cwd-changed", "cwd": ".", "home": "."})).unwrap();
    assert_eq!(serde_json::to_value(&root).unwrap(), json!({"type": "cwd-changed", "cwd": ".", "home": "."}));
    // a MICA older than the home sends none, and it reads as unknown
    let before: Event = serde_json::from_value(json!({"type": "cwd-changed", "cwd": "docs"})).unwrap();
    assert_eq!(before, Event::CwdChanged { cwd: "docs".into(), home: None });
    assert_eq!(serde_json::to_value(&before).unwrap(), json!({"type": "cwd-changed", "cwd": "docs"}));
    // a 6.7.0 reader
    assert_eq!(serde_json::from_value::<Event670>(line).unwrap(), Event670::CwdChanged { cwd: "tools/fx-x/docs".into() });
}

#[test]
fn start_agent_carries_the_tier_beside_the_pair_and_the_home() {
    let line = json!({"type": "start-agent", "req": "toolu_01T", "name": "docs-check", "provider": "claude-code", "model": "sonnet", "role": "other",
                      "task": "Check the docs.", "tier": "small", "home": "tools/fx-x"});
    let event: Event = serde_json::from_value(line.clone()).unwrap();
    let Event::StartAgent { provider, model, role, tier, home, .. } = &event else { panic!("{event:?}") };
    assert_eq!((provider.as_str(), model.as_str(), role.as_str(), tier.as_deref(), home.as_deref()), ("claude-code", "sonnet", Role::OTHER, Some("small"), Some("tools/fx-x")));
    assert_eq!(serde_json::to_value(&event).unwrap(), line);
    // the old line, with neither, is the same as before
    let old_line = json!({"type": "start-agent", "req": "r", "name": "n", "provider": "anthropic", "model": "opus", "role": "review", "task": "t"});
    let before: Event = serde_json::from_value(old_line.clone()).unwrap();
    assert!(matches!(&before, Event::StartAgent { tier: None, home: None, .. }));
    assert_eq!(serde_json::to_value(&before).unwrap(), old_line);
    // a harness of 6.7.0 pins the pair and ignores the tier and the home
    let old: Event670 = serde_json::from_value(line).unwrap();
    assert_eq!(old, Event670::StartAgent { req: "toolu_01T".into(), name: "docs-check".into(), provider: "claude-code".into(), model: "sonnet".into(), task: "Check the docs.".into() });
}

#[test]
fn provider_changed_and_the_summary_carry_the_account_name_left_out_when_absent() {
    // docs/claude-accounts.md, "In the status line": the name only, additive
    let line = json!({"type": "provider-changed", "name": "claude-code/opus", "usage_limits": true, "tier": "large", "account": "work"});
    let event: Event = serde_json::from_value(line.clone()).unwrap();
    assert!(matches!(&event, Event::ProviderChanged { account: Some(a), .. } if a == "work"));
    assert_eq!(serde_json::to_value(&event).unwrap(), line);
    // absent: another provider, no account set, or a MICA older than this: none is written
    let plain: Event = serde_json::from_value(json!({"type": "provider-changed", "name": "p"})).unwrap();
    assert!(matches!(&plain, Event::ProviderChanged { account: None, .. }));
    assert_eq!(serde_json::to_value(&plain).unwrap(), json!({"type": "provider-changed", "name": "p"}));
    // a 6.7.0 reader ignores the key
    let old: Event670 = serde_json::from_value(line).unwrap();
    assert_eq!(old, Event670::ProviderChanged { name: "claude-code/opus".into(), usage_limits: Some(true) });
    // the summary
    let summary_line = json!({"starter": "felix", "tier": "small", "account": "work"});
    let summary: SummaryFields = serde_json::from_value(summary_line.clone()).unwrap();
    assert_eq!(summary.account.as_deref(), Some("work"));
    assert_eq!(serde_json::to_value(&summary).unwrap(), summary_line);
    assert_eq!(serde_json::to_value(SummaryFields::default()).unwrap(), json!({}));
    let before: SummaryFields = serde_json::from_value(json!({"starter": "felix"})).unwrap();
    assert_eq!(before.account, None);
    let old: SummaryFields670 = serde_json::from_value(summary_line).unwrap();
    assert_eq!((old.starter.as_deref(), old.starred), (Some("felix"), false));
}

#[test]
fn the_start_payload_and_the_summary_carry_tier_and_home_left_out_when_absent() {
    let start = json!({"provider": "claude-code", "model": "sonnet", "task": "t", "tier": "large", "home": "tools/fx-x"});
    let fields: StartFields = serde_json::from_value(start.clone()).unwrap();
    assert_eq!((fields.tier.as_deref(), fields.home.as_deref()), (Some("large"), Some("tools/fx-x")));
    assert_eq!(serde_json::to_value(&fields).unwrap(), start);
    assert_eq!(serde_json::to_value(StartFields::default()).unwrap(), json!({}));
    let old: StartFields670 = serde_json::from_value(start).unwrap();
    assert_eq!((old.provider.as_deref(), old.model.as_deref(), old.task.as_deref()), (Some("claude-code"), Some("sonnet"), Some("t")));
    // the summary: both sent by a harness that knows them (the default home too)
    let summary_line = json!({"starter": "felix", "starred": true, "tier": "small", "home": "."});
    let summary: SummaryFields = serde_json::from_value(summary_line.clone()).unwrap();
    assert_eq!((summary.tier.as_deref(), summary.home.as_deref()), (Some("small"), Some(".")));
    assert_eq!(serde_json::to_value(&summary).unwrap(), summary_line);
    let before: SummaryFields = serde_json::from_value(json!({"starter": "felix"})).unwrap();
    assert_eq!((before.tier, before.home), (None, None));
    let old: SummaryFields670 = serde_json::from_value(summary_line).unwrap();
    assert_eq!((old.starter.as_deref(), old.starred), (Some("felix"), true));
}

#[test]
fn an_agents_entry_may_carry_the_tier_after_its_provider() {
    let line = json!({"name": "a", "address": "m/a", "starter": "felix", "role": "coding", "provider": "claude-code/opus", "tier": "large", "state": "idle"});
    let entry: AgentEntry = serde_json::from_value(line.clone()).unwrap();
    assert_eq!((entry.provider.as_str(), entry.tier.as_deref()), ("claude-code/opus", Some("large")));
    assert_eq!(serde_json::to_value(&entry).unwrap(), line);
    let old: AgentEntry670 = serde_json::from_value(line).unwrap();
    assert_eq!((old.name.as_str(), old.provider.as_str()), ("a", "claude-code/opus"));
    let none: AgentEntry = serde_json::from_value(json!({"name": "a", "address": "m/a"})).unwrap();
    assert_eq!(none.tier, None);
}

#[test]
fn a_status_on_the_summary_and_the_entry_is_skipped_by_an_older_reader() {
    use microprotocol::agents::AgentStatus;
    let summary_line = json!({"starter": "felix", "status": "waiting-on-ai"});
    let summary: SummaryFields = serde_json::from_value(summary_line.clone()).unwrap();
    assert_eq!(summary.status, Some(AgentStatus::WaitingOnAi));
    assert_eq!(serde_json::to_value(&summary).unwrap(), summary_line);
    let old: SummaryFields670 = serde_json::from_value(summary_line).unwrap();
    assert_eq!(old.starter.as_deref(), Some("felix"));
    let line = json!({"name": "a", "address": "m/a", "state": "idle", "status": "paused-by-pacer"});
    let entry: AgentEntry = serde_json::from_value(line.clone()).unwrap();
    assert_eq!(entry.status, Some(AgentStatus::PausedByPacer));
    assert_eq!(serde_json::to_value(&entry).unwrap(), json!({"name": "a", "address": "m/a", "starter": "", "role": "other", "state": "idle", "status": "paused-by-pacer"}));
    let old: AgentEntry670 = serde_json::from_value(line).unwrap();
    assert_eq!(old.name, "a");
}

#[test]
fn the_start_payload_may_carry_a_file_and_a_view_left_out_when_absent() {
    let start = json!({"name": "notes", "file": "docs/notes.md", "view": "editor"});
    let fields: StartFields = serde_json::from_value(start.clone()).unwrap();
    assert_eq!((fields.file.as_deref(), fields.view.as_deref()), (Some("docs/notes.md"), Some("editor")));
    assert_eq!(serde_json::to_value(&fields).unwrap(), start);
    let before: StartFields = serde_json::from_value(json!({"name": "notes"})).unwrap();
    assert_eq!((before.file, before.view), (None, None));
    let old: StartFields670 = serde_json::from_value(start).unwrap();
    assert_eq!(old.provider, None);
}

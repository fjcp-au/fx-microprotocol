//! The proxy protocol: the harness and its session proxy (`fx-microproxy`),
//! one JSON object per line each way on the proxy's stdio.
//!
//! ```text
//! harness spawns   fx-microproxy                       no arguments: nothing on its command line
//! harness -> proxy {"type": "rules", "protocol": 2, "rules": [Rule, ...],
//!                      "core_rules"?: [Rule, ...]}
//!                                                      first and only line on its stdin: the
//!                                                      chain's network rules (`network_rules`),
//!                                                      and the cores' own (`core_rules`)
//! proxy -> harness {"type": "ready", "protocol": 2, "port"?: P, "open_port"?: O,
//!                   "core_port"?: C}
//!                                                      first, once the listeners are bound
//!                  {"type": "report", "report": Report}
//!                                                      each enforcement decision, and each
//!                                                      listener that could not start
//! Report           {"event": "allowed" | "denied" | "fatal" | "warning", "host"?, "port"?,
//!                   "reason"?, "unsandboxed"?: true}
//! ```
//!
//! - `warning` (since v1.109.0) is a non-fatal failure in the middle of a
//!   session, such as a connection the proxy could not serve (no thread at
//!   accept time, before the host is known): `reason` says what, `host` and
//!   `port` are there when known (`warning_report`). It needs no protocol
//!   bump: a report is free-form JSON, and a harness that does not know the
//!   event shows it as a proxy message (`net: proxy: <reason>`).
//!
//! - `port` is the enforcing listener, for sandboxed children. It is absent
//!   when the chain could not allow network traffic (no listener is started),
//!   or when it could not bind (a `fatal` report follows the ready line).
//! - `open_port` is the open listener, for unsandboxed children: always
//!   started, absent only when it could not bind (a `fatal` report likewise).
//!   Its reports are marked `"unsandboxed": true`.
//! - `core_rules` (since v4.4.0) are the harness's own network rules, for the
//!   cores' traffic (the provider hosts and what the claude core needs): the
//!   same rule shape as `rules`, network rules only, first match wins; omitted
//!   or empty means none, and the proxy then starts no core listener. An old
//!   proxy ignores the field. `core_port` is the core listener, for the
//!   cores: absent when no core rules were sent, when the proxy has no core
//!   listener (an older one), or when it could not bind (a `fatal` report
//!   follows the ready line); a harness without it uses `port`, as before.
//!   The proxy knows a request's kind from the listener it arrived on. Both
//!   additive within protocol 2.
//! - The rules travel on stdin, not argv: the command line is world-readable
//!   (`ps`), and bounded by `ARG_MAX`. Only the rules that can decide a
//!   network request are sent --- `op = "network"` and `op = "*"`, in chain
//!   order (first match wins, so their order is kept); file rules never are.
//! - After the rules line the harness writes nothing more, and EOF on the
//!   proxy's stdin is its shutdown: a harness that dies, even by SIGKILL,
//!   closes the pipe and takes the proxy with it.
//!
//! Specified in docs/core-design.md, "The session proxy".

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::policy::{unknown_rule_keys_error, SandboxRule};

/// the proxy protocol's version (2: the rules moved from argv to stdin)
pub const PROXY_PROTOCOL: i64 = 2;

/// the feature a proxy lists in `--features` when it reads `report_unlisted` (since v7.6.0): miha
/// sets `report_unlisted` only when the proxy lists it
pub const PROXY_FEATURE_REPORT_UNLISTED: &str = "report-unlisted";

/// the report `event` (since v7.6.0) for a request the proxy let through because `report_unlisted` is
/// set and no rule allowed it: the verdict `reported`. Additive: a reader that does not know it shows
/// the report as it is
pub const REPORT_EVENT_REPORTED: &str = "reported";

/// a `denied` report's `reason` (since v7.6.0): the read cap refused the request
pub const REASON_READ_CAP: &str = "read-cap";

/// a `denied` report's `reason` (since v7.6.0): the send cap refused the request
pub const REASON_SEND_CAP: &str = "send-cap";

/// the rules that can decide a network request, in chain order: the proxy's
/// whole view of the chain
pub fn network_rules(rules: &[SandboxRule]) -> Vec<SandboxRule> {
    rules.iter().filter(|r| r.op == "network" || r.op == "*").cloned().collect()
}

/// the harness's one line to the proxy: the chain's network rules
pub fn rules_line(rules: &[SandboxRule]) -> String {
    rules_line_with_core(rules, &[])
}

/// [`rules_line`] with the cores' own rules as `core_rules` (the network ones
/// only, in order; the field is left out when there are none)
pub fn rules_line_with_core(rules: &[SandboxRule], core_rules: &[SandboxRule]) -> String {
    rules_line_full(rules, core_rules, false)
}

/// [`rules_line_with_core`] with `report_unlisted` (since v7.6.0): the proxy lets a request no rule
/// allows through and reports it as `reported`. The field is left out when false, so an older proxy
/// reads the same line as before
pub fn rules_line_full(rules: &[SandboxRule], core_rules: &[SandboxRule], report_unlisted: bool) -> String {
    let mut line = json!({"type": "rules", "protocol": PROXY_PROTOCOL, "rules": network_rules(rules)});
    let core = network_rules(core_rules);
    if !core.is_empty() {
        line["core_rules"] = json!(core);
    }
    if report_unlisted {
        line["report_unlisted"] = json!(true);
    }
    line.to_string()
}

/// a rules line's `report_unlisted` (false when omitted); a non-bool is an error
pub fn report_unlisted_from_line(line: &str) -> Result<bool, String> {
    let message: Value = serde_json::from_str(line.trim()).map_err(|e| format!("not JSON: {e}"))?;
    match &message["report_unlisted"] {
        Value::Null => Ok(false),
        Value::Bool(b) => Ok(*b),
        _ => Err("report_unlisted must be a boolean".into()),
    }
}

/// the rules a rules line carries, or why the line is not one of this protocol
pub fn rules_from_line(line: &str) -> Result<Vec<SandboxRule>, String> {
    rules_and_core_from_line(line).map(|(rules, _)| rules)
}

/// the rules and the `core_rules` (none when omitted) a rules line carries, or
/// why the line is not one of this protocol
pub fn rules_and_core_from_line(line: &str) -> Result<(Vec<SandboxRule>, Vec<SandboxRule>), String> {
    let message: Value = serde_json::from_str(line.trim()).map_err(|e| format!("not JSON: {e}"))?;
    if message["type"] != "rules" {
        return Err("expected a rules line first".into());
    }
    if message["protocol"] != json!(PROXY_PROTOCOL) {
        return Err(format!("proxy protocol {} (this proxy speaks {PROXY_PROTOCOL})", message["protocol"]));
    }
    if !message["rules"].is_array() {
        return Err("rules must be a JSON list".into());
    }
    // a key this build does not know is refused, not dropped: the rule would be read as wider than written
    if let Some(err) = unknown_rule_keys_error(&message["rules"]) {
        return Err(format!("bad rules: {err}"));
    }
    let rules = serde_json::from_value(message["rules"].clone()).map_err(|e| format!("bad rules: {e}"))?;
    let core_rules = match &message["core_rules"] {
        Value::Null => Vec::new(),
        list if list.is_array() => {
            if let Some(err) = unknown_rule_keys_error(list) {
                return Err(format!("bad core_rules: {err}"));
            }
            serde_json::from_value(list.clone()).map_err(|e| format!("bad core_rules: {e}"))?
        }
        _ => return Err("core_rules must be a JSON list".into()),
    };
    Ok((rules, core_rules))
}

/// the proxy's first line: the ports it serves on
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "ready")]
pub struct Ready {
    pub protocol: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_port: Option<u16>,
    /// the core listener, for the cores (since v4.4.0): omitted by a proxy
    /// that has none, and read as absent from an older one's line
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core_port: Option<u16>,
}

impl Ready {
    pub fn new(port: Option<u16>, open_port: Option<u16>) -> Self {
        Ready { protocol: PROXY_PROTOCOL, port, open_port, core_port: None }
    }

    /// this ready line with its core listener's port
    pub fn with_core_port(mut self, core_port: Option<u16>) -> Self {
        self.core_port = core_port;
        self
    }

    pub fn to_line(&self) -> String {
        serde_json::to_string(self).expect("ready serializes")
    }

    /// the ready line, or None for anything else (another type, another
    /// protocol version, a port out of range)
    pub fn from_line(line: &str) -> Option<Self> {
        // serde lets an internally tagged struct leave its tag out: insist on it
        let message: Value = serde_json::from_str(line.trim()).ok()?;
        if message["type"] != "ready" {
            return None;
        }
        serde_json::from_value::<Ready>(message).ok().filter(|r| r.protocol == PROXY_PROTOCOL)
    }
}

/// one report as its line
pub fn report_line(report: &Value) -> String {
    json!({"type": "report", "report": report}).to_string()
}

/// a `warning` report: a non-fatal failure mid-session, `reason` saying what,
/// with the endpoint when it is known
pub fn warning_report(reason: &str, host: Option<&str>, port: Option<u16>) -> Value {
    let mut report = json!({"event": "warning", "reason": reason});
    if let Some(host) = host {
        report["host"] = json!(host);
    }
    if let Some(port) = port {
        report["port"] = json!(port);
    }
    report
}

/// the report a line carries, or None for anything else
pub fn report_from_line(line: &str) -> Option<Value> {
    let message: Value = serde_json::from_str(line.trim()).ok()?;
    (message["type"] == "report" && message["report"].is_object()).then(|| message["report"].clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rules_line_carries_only_the_network_rules_in_order() {
        let chain = vec![
            SandboxRule::new("allow", "files-read").with_path("/secret/"),
            SandboxRule::new("deny", "network").with_host("bad.example", None),
            SandboxRule::new("deny", "files-write").with_path("/etc/"),
            SandboxRule::new("allow", "*"),
            SandboxRule::new("allow", "network").with_host("*", Some(443)),
        ];
        let line = rules_line(&chain);
        assert!(!line.contains("/secret/") && !line.contains("/etc/"), "{line}");
        assert_eq!(rules_from_line(&format!("{line}\n")).unwrap(), vec![chain[1].clone(), chain[3].clone(), chain[4].clone()]);
        assert_eq!(rules_from_line(&rules_line(&[])).unwrap(), vec![]);
    }

    #[test]
    fn a_private_host_rides_the_rules_line_and_is_omitted_when_false() {
        let chain = vec![
            SandboxRule::new("allow", "network").with_host("nas.home.arpa", Some(443)).with_private(),
            SandboxRule::new("allow", "network").with_host("example.com", None),
        ];
        let line = rules_line(&chain);
        assert_eq!(line.matches(r#""private":true"#).count(), 1, "{line}");
        assert!(!line.contains(r#""private":false"#), "{line}");
        let rules = rules_from_line(&line).unwrap();
        assert_eq!(rules, chain);
        assert!(rules[0].private && !rules[1].private);
    }

    #[test]
    fn core_rules_ride_the_rules_line_and_are_left_out_when_none() {
        let chain = vec![SandboxRule::new("allow", "network").with_host("exa.example", Some(443)),
                         SandboxRule::new("allow", "files-read").with_path("/secret/")];
        let core = vec![SandboxRule::new("allow", "network").with_host("api.example", Some(443)),
                        SandboxRule::new("allow", "network").with_host("localhost", Some(8787)).with_private(),
                        SandboxRule::new("allow", "files-write").with_path("/etc/")];
        let line = rules_line_with_core(&chain, &core);
        assert!(!line.contains("/secret/") && !line.contains("/etc/"), "{line}");
        let (rules, core_rules) = rules_and_core_from_line(&format!("{line}\n")).unwrap();
        assert_eq!(rules, vec![chain[0].clone()]);
        assert_eq!(core_rules, vec![core[0].clone(), core[1].clone()]);
        // the old reader's view of the same line: the rules alone
        assert_eq!(rules_from_line(&line).unwrap(), rules);
        // none: the field is omitted, and `rules_line` is the same line
        let bare = rules_line_with_core(&chain, &[]);
        assert!(!bare.contains("core_rules"), "{bare}");
        assert_eq!(bare, rules_line(&chain));
        assert_eq!(rules_and_core_from_line(&bare).unwrap(), (rules, vec![]));
        // an empty or null core_rules is none; a non-list or a bad rule is refused
        assert_eq!(rules_and_core_from_line(r#"{"type":"rules","protocol":2,"rules":[],"core_rules":[]}"#).unwrap(), (vec![], vec![]));
        assert_eq!(rules_and_core_from_line(r#"{"type":"rules","protocol":2,"rules":[],"core_rules":null}"#).unwrap(), (vec![], vec![]));
        for (line, why) in [(r#"{"type":"rules","protocol":2,"rules":[],"core_rules":"x"}"#, "core_rules must be a JSON list"),
                            (r#"{"type":"rules","protocol":2,"rules":[],"core_rules":[{"op":7}]}"#, "bad core_rules")] {
            let e = rules_and_core_from_line(line).unwrap_err();
            assert!(e.contains(why), "{line}: {e}");
        }
    }

    #[test]
    fn report_unlisted_rides_the_rules_line_and_is_left_out_when_false() {
        let chain = vec![SandboxRule::new("allow", "network").with_host("a.example", None)];
        let on = rules_line_full(&chain, &[], true);
        assert!(on.contains(r#""report_unlisted":true"#), "{on}");
        assert_eq!(report_unlisted_from_line(&on), Ok(true));
        // an older reader's view of the same line: the rules alone
        assert_eq!(rules_from_line(&on).unwrap(), chain);
        let off = rules_line_full(&chain, &[], false);
        assert!(!off.contains("report_unlisted"), "{off}");
        assert_eq!(off, rules_line(&chain));
        assert_eq!(report_unlisted_from_line(&off), Ok(false));
        assert!(report_unlisted_from_line(r#"{"report_unlisted":1}"#).is_err());
        assert_eq!((PROXY_FEATURE_REPORT_UNLISTED, REPORT_EVENT_REPORTED, REASON_READ_CAP, REASON_SEND_CAP), ("report-unlisted", "reported", "read-cap", "send-cap"));
    }

    #[test]
    fn anything_but_a_rules_line_of_this_protocol_is_refused() {
        for (line, why) in [("nope", "not JSON"), (r#"{"type":"ready","protocol":2}"#, "expected a rules line"),
                            (r#"{"type":"rules","protocol":1,"rules":[]}"#, "proxy protocol 1"),
                            (r#"{"type":"rules","protocol":2}"#, "must be a JSON list"),
                            (r#"{"type":"rules","protocol":2,"rules":[{"op":7}]}"#, "bad rules")] {
            let e = rules_from_line(line).unwrap_err();
            assert!(e.contains(why), "{line}: {e}");
        }
    }

    #[test]
    fn a_rule_key_the_proxy_does_not_know_is_refused_and_not_dropped() {
        let rule = r#"{"action":"deny","op":"network","host":"a.example","within":"x"}"#;
        let e = rules_from_line(&format!(r#"{{"type":"rules","protocol":2,"rules":[{rule}]}}"#)).unwrap_err();
        assert!(e.starts_with("bad rules: rule #1: unknown key(s): within"), "{e}");
        let e = rules_and_core_from_line(&format!(r#"{{"type":"rules","protocol":2,"rules":[],"core_rules":[{rule}]}}"#)).unwrap_err();
        assert!(e.starts_with("bad core_rules: rule #1: unknown key(s): within"), "{e}");
        // the keys the type writes are all known
        let line = rules_line_with_core(&[SandboxRule::new("deny", "network").with_host("a.example", Some(1)).with_private()], &[SandboxRule::new("allow", "*")]);
        assert!(rules_and_core_from_line(&line).is_ok());
    }

    #[test]
    fn ready_round_trips_and_leaves_out_missing_ports() {
        let both = Ready::new(Some(1), Some(2));
        assert_eq!(both.to_line(), r#"{"type":"ready","protocol":2,"port":1,"open_port":2}"#);
        assert_eq!(Ready::from_line(&both.to_line()), Some(both));
        let open_only = Ready::new(None, Some(2));
        assert_eq!(open_only.to_line(), r#"{"type":"ready","protocol":2,"open_port":2}"#);
        assert_eq!(Ready::from_line(&format!("{}\n", open_only.to_line())), Some(open_only));
    }

    #[test]
    fn ready_carries_an_optional_core_port_and_reads_an_older_line_without_one() {
        let all = Ready::new(Some(1), Some(2)).with_core_port(Some(3));
        assert_eq!(all.to_line(), r#"{"type":"ready","protocol":2,"port":1,"open_port":2,"core_port":3}"#);
        assert_eq!(Ready::from_line(&all.to_line()), Some(all));
        let core_only = Ready::new(None, Some(2)).with_core_port(Some(3));
        assert_eq!(Ready::from_line(&core_only.to_line()), Some(core_only));
        // an older proxy's line: no core_port, so the harness falls back to `port`
        let old = Ready::from_line(r#"{"type":"ready","protocol":2,"port":1,"open_port":2}"#).unwrap();
        assert_eq!(old.core_port, None);
        assert_eq!(old, Ready::new(Some(1), Some(2)));
        assert_eq!(Ready::from_line(r#"{"type":"ready","protocol":2,"core_port":70000}"#), None);
    }

    #[test]
    fn anything_but_a_ready_line_of_this_protocol_is_refused() {
        for line in [r#"{"type":"ready","protocol":1,"port":1}"#, r#"{"type":"ready","protocol":2,"port":70000}"#,
                     r#"{"type":"report","report":{}}"#, r#"{"protocol":2,"port":1}"#, "a library banner", ""] {
            assert_eq!(Ready::from_line(line), None, "{line}");
        }
    }

    #[test]
    fn reports_round_trip() {
        let report = json!({"event": "denied", "host": "h", "port": 1, "reason": "r"});
        assert_eq!(report_from_line(&report_line(&report)), Some(report));
        for line in [r#"{"type":"ready","protocol":2}"#, r#"{"type":"report","report":"x"}"#, "nope"] {
            assert_eq!(report_from_line(line), None, "{line}");
        }
    }

    #[test]
    fn a_warning_names_its_reason_and_the_endpoint_only_when_known() {
        assert_eq!(warning_report("no thread for a connection", None, None),
                   json!({"event": "warning", "reason": "no thread for a connection"}));
        let report = warning_report("relay failed", Some("h.example"), Some(443));
        assert_eq!(report, json!({"event": "warning", "reason": "relay failed", "host": "h.example", "port": 443}));
        assert_eq!(report_from_line(&report_line(&report)), Some(report));
    }
}

//! The policy words of an MCP server's config (docs/mcp-client.md): its trust,
//! its approval, and its `tools` allow-list, with the one definition of each
//! rule so the harness (which gates and lists) and the toolbox (which runs)
//! agree.
//!
//! - **trust:** `sandbox` (the default: a stdio server runs inside the
//!   seatbelt) or `host` (unsandboxed)
//! - **approval:** whether a call asks the human y/N: `call` (each call) or
//!   `none`; left unset, [`default_approval`] says
//! - **tools:** names, with `*` for any run of characters (`get_*`); a server
//!   with no list contributes all its tools. A narrower tier's list may only
//!   narrow a wider one's ([`narrow_tools`])

use serde::{Deserialize, Serialize};

/// where a stdio server's process runs
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Trust {
    /// inside the seatbelt, with the session's policy and the proxy (default)
    #[default]
    Sandbox,
    /// on the host, unsandboxed: user tiers only
    Host,
}

impl Trust {
    pub fn parse(text: &str) -> Option<Trust> {
        match text {
            "sandbox" => Some(Trust::Sandbox),
            "host" => Some(Trust::Host),
            _ => None,
        }
    }
}

/// whether a call to a server's tool asks the human; `PerCall` is the stricter
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Approval {
    /// no prompt
    #[serde(rename = "none")]
    Never,
    /// a y/N for each call
    #[serde(rename = "call")]
    PerCall,
}

impl Approval {
    pub fn parse(text: &str) -> Option<Approval> {
        match text {
            "none" => Some(Approval::Never),
            "call" => Some(Approval::PerCall),
            _ => None,
        }
    }

    /// the stricter of the two: a space tier can raise an approval, never lower it
    pub fn raised_by(self, asked: Approval) -> Approval {
        self.max(asked)
    }
}

/// the approval a server gets when no tier sets one: a stdio server inside
/// the seatbelt asks nothing (the sandbox bounds it); a host-run stdio server
/// and every HTTP server ask for each call (nothing bounds, or the effect is
/// on a system the sandbox can't see)
pub fn default_approval(http: bool, trust: Trust) -> Approval {
    if http || trust == Trust::Host { Approval::PerCall } else { Approval::Never }
}

/// whether `name` matches `pattern`, `*` standing for any run of characters
/// (the empty run too); everything else must match exactly
pub fn glob_matches(pattern: &str, name: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == name;
    }
    let first = parts[0];
    let last = parts[parts.len() - 1];
    if name.len() < first.len() + last.len() || !name.starts_with(first) || !name.ends_with(last) {
        return false;
    }
    let mut rest = &name[first.len()..name.len() - last.len()];
    for part in &parts[1..parts.len() - 1] {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    true
}

/// whether a server's `tools` list lets `tool` through; None is no list: all
pub fn tool_allowed(allow: Option<&[String]>, tool: &str) -> bool {
    allow.is_none_or(|patterns| patterns.iter().any(|p| glob_matches(p, tool)))
}

/// a narrower tier's `tools` onto a wider one's: the patterns of `narrower`
/// that stay inside `base`, and those that don't. With no `base` (all tools)
/// every pattern narrows. A pattern stays inside when `base` lets the pattern
/// itself through as a name (`get_*` is inside `get_*` and `*`; `get_i*` is
/// inside `get_*`; `*` is not inside `get_*`), which is sound and a little
/// strict: a pattern that is inside only as a union of the base's is refused
pub fn narrow_tools(base: Option<&[String]>, narrower: &[String]) -> (Vec<String>, Vec<String>) {
    let mut kept = Vec::new();
    let mut refused = Vec::new();
    for pattern in narrower {
        if tool_allowed(base, pattern) {
            if !kept.contains(pattern) {
                kept.push(pattern.clone());
            }
        } else {
            refused.push(pattern.clone());
        }
    }
    (kept, refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn trust_and_approval_read_their_config_words() {
        assert_eq!(Trust::parse("sandbox"), Some(Trust::Sandbox));
        assert_eq!(Trust::parse("host"), Some(Trust::Host));
        assert_eq!(Trust::parse("Host"), None);
        assert_eq!(Trust::default(), Trust::Sandbox);
        assert_eq!(Approval::parse("none"), Some(Approval::Never));
        assert_eq!(Approval::parse("call"), Some(Approval::PerCall));
        assert_eq!(Approval::parse("always"), None);
        assert_eq!(serde_json::to_string(&Approval::PerCall).unwrap(), "\"call\"");
        assert_eq!(serde_json::to_string(&Approval::Never).unwrap(), "\"none\"");
        assert_eq!(serde_json::to_string(&Trust::Host).unwrap(), "\"host\"");
        assert_eq!(serde_json::from_str::<Approval>("\"none\"").unwrap(), Approval::Never);
    }

    #[test]
    fn approval_defaults_follow_what_bounds_the_effect() {
        assert_eq!(default_approval(false, Trust::Sandbox), Approval::Never);
        assert_eq!(default_approval(false, Trust::Host), Approval::PerCall);
        assert_eq!(default_approval(true, Trust::Sandbox), Approval::PerCall);
        assert_eq!(default_approval(true, Trust::Host), Approval::PerCall);
    }

    #[test]
    fn approval_can_only_be_raised() {
        assert_eq!(Approval::Never.raised_by(Approval::PerCall), Approval::PerCall);
        assert_eq!(Approval::PerCall.raised_by(Approval::Never), Approval::PerCall);
        assert_eq!(Approval::Never.raised_by(Approval::Never), Approval::Never);
    }

    #[test]
    fn a_glob_is_exact_but_for_its_stars() {
        for (pattern, name, want) in [
            ("create_issue", "create_issue", true),
            ("create_issue", "create_issues", false),
            ("get_*", "get_repo", true),
            ("get_*", "get_", true),
            ("get_*", "got_repo", false),
            ("*", "anything", true),
            ("*", "", true),
            ("*_issue", "create_issue", true),
            ("*_issue", "create_issues", false),
            ("a*b*c", "aXbYc", true),
            ("a*b*c", "abc", true),
            ("a*b*c", "acb", false),
            ("a*b", "ab", true),
            ("ab*ba", "aba", false),
            ("**", "x", true),
        ] {
            assert_eq!(glob_matches(pattern, name), want, "{pattern} against {name}");
        }
    }

    #[test]
    fn a_missing_list_lets_every_tool_through_and_an_empty_one_none() {
        assert!(tool_allowed(None, "anything"));
        assert!(!tool_allowed(Some(&[]), "anything"));
        let list = v(&["create_issue", "get_*"]);
        assert!(tool_allowed(Some(&list), "get_repo"));
        assert!(tool_allowed(Some(&list), "create_issue"));
        assert!(!tool_allowed(Some(&list), "delete_repo"));
    }

    #[test]
    fn a_narrower_list_keeps_only_what_the_wider_one_covers() {
        // no wider list: everything narrows
        let (kept, refused) = narrow_tools(None, &v(&["a", "b*", "a"]));
        assert_eq!((kept, refused), (v(&["a", "b*"]), v(&[])));
        // inside a wider list
        let base = v(&["create_issue", "get_*", "list_*"]);
        let (kept, refused) = narrow_tools(Some(&base), &v(&["get_*", "get_issue", "list_i*", "*", "delete_repo", "create_issue"]));
        assert_eq!(kept, v(&["get_*", "get_issue", "list_i*", "create_issue"]));
        assert_eq!(refused, v(&["*", "delete_repo"]));
        // a star base takes everything
        let (kept, _) = narrow_tools(Some(&v(&["*"])), &v(&["x*", "y"]));
        assert_eq!(kept, v(&["x*", "y"]));
        // nothing is inside an empty base
        let (kept, refused) = narrow_tools(Some(&[]), &v(&["x"]));
        assert_eq!((kept, refused), (v(&[]), v(&["x"])));
    }

    #[test]
    fn what_narrow_keeps_never_lets_through_a_name_the_base_refuses() {
        let base = v(&["get_*", "a*b"]);
        let (kept, _) = narrow_tools(Some(&base), &v(&["get_i*", "a*b*b", "ab"]));
        for name in ["get_x", "get_ix", "axb", "axbxb", "ab", "other", "delete"] {
            if tool_allowed(Some(&kept), name) {
                assert!(tool_allowed(Some(&base), name), "{name} got through");
            }
        }
    }
}

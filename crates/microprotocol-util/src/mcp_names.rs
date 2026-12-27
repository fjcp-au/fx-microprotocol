//! The names of MCP servers and their tools in the model's tool list
//! (docs/mcp-client.md, "Names"): one rule, so the harness (which builds the
//! list) and the toolbox (which routes a call) agree.
//!
//! - a server's name is its config key, `[a-z0-9-]+` ([`is_server_name`]): no
//!   underscore, so the first `__` of a listed name always ends the server
//! - a listed name is `<server>__<tool>` ([`listed_name`]); the tool's name
//!   passes through where it already fits `[A-Za-z0-9_-]`, else each other
//!   character becomes `_` ([`sanitize_tool`])
//! - the whole name fits [`NAME_BUDGET`]: Anthropic's cap on a tool name, less
//!   the prefix the claude core adds (`mcp__mica__`, [`CLAUDE_CORE_PREFIX`])
//! - [`name_tools`] names every server's tools in the one order the list is
//!   held in (servers by name, each server's tools by name), and drops, with
//!   a reason, a tool whose name is over budget or already taken

use std::collections::BTreeMap;

/// the longest tool name the Anthropic API takes
pub const API_NAME_MAX: usize = 64;

/// what the claude core puts before every tool name the model sees
/// (`mcp__mica__github__create_issue`)
pub const CLAUDE_CORE_PREFIX: &str = "mcp__mica__";

/// the longest `<server>__<tool>`: the API's cap less the claude core's prefix
pub const NAME_BUDGET: usize = API_NAME_MAX - CLAUDE_CORE_PREFIX.len();

/// between a server's name and its tool's
pub const SEPARATOR: &str = "__";

/// a server's name as config writes it: one or more of `[a-z0-9-]`
pub fn is_server_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// a tool's name as the model's list may carry it: every character outside
/// `[A-Za-z0-9_-]` becomes `_`; a name that already fits is unchanged
pub fn sanitize_tool(tool: &str) -> String {
    tool.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect()
}

/// why a tool has no name in the list
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameError {
    /// the server's name is not [`is_server_name`]
    BadServer,
    /// the tool's name is empty
    EmptyTool,
    /// `<server>__<tool>` is `len` characters, over the `budget`
    TooLong { len: usize, budget: usize },
}

impl std::fmt::Display for NameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NameError::BadServer => write!(f, "the server's name must be made of a-z, 0-9 and '-'"),
            NameError::EmptyTool => write!(f, "the tool has no name"),
            NameError::TooLong { len, budget } => {
                write!(f, "the name is {len} characters, over the budget of {budget}: shorten the server's name in the config")
            }
        }
    }
}

impl std::error::Error for NameError {}

/// the name `<server>__<tool>` the model's list carries, the tool sanitized,
/// checked against [`NAME_BUDGET`]
pub fn listed_name(server: &str, tool: &str) -> Result<String, NameError> {
    if !is_server_name(server) {
        return Err(NameError::BadServer);
    }
    if tool.is_empty() {
        return Err(NameError::EmptyTool);
    }
    let name = format!("{server}{SEPARATOR}{}", sanitize_tool(tool));
    match name.chars().count() {
        len if len > NAME_BUDGET => Err(NameError::TooLong { len, budget: NAME_BUDGET }),
        _ => Ok(name),
    }
}

/// the server and the (sanitized) tool of a listed name: the text either side
/// of its first `__`, the server being a valid name; None for any other name
/// (a builtin, a script)
pub fn split_listed(name: &str) -> Option<(&str, &str)> {
    let (server, tool) = name.split_once(SEPARATOR)?;
    (is_server_name(server) && !tool.is_empty()).then_some((server, tool))
}

/// a tool that has a name in the list
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub server: String,
    /// the tool's own name, as the server gave it: what a call to it carries
    pub tool: String,
    /// the name in the model's list
    pub name: String,
}

/// why a tool was left out of the list
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropReason {
    /// no name could be made ([`listed_name`])
    Name(NameError),
    /// the name is one a builtin or a curated script has, which wins
    Reserved,
    /// the name is the one the same server's `with` already has (two tool
    /// names that sanitize alike); the first, in tool-name order, is kept
    Duplicate { with: String },
}

/// a tool left out, for a banner
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    pub server: String,
    pub tool: String,
    pub reason: DropReason,
}

impl Dropped {
    /// the banner's text
    pub fn message(&self) -> String {
        let what = format!("MCP tool {} of server {}", self.tool, self.server);
        match &self.reason {
            DropReason::Name(e) => format!("{what} is left out: {e}"),
            DropReason::Reserved => {
                let name = listed_name(&self.server, &self.tool).unwrap_or_default();
                format!("{what} is left out: its name {name} is a built-in tool's or a script's")
            }
            DropReason::Duplicate { with } => format!("{what} is left out: its name is the one of the tool {with}"),
        }
    }
}

/// every server's tools named, in list order, and the ones dropped
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Naming {
    pub named: Vec<Named>,
    pub dropped: Vec<Dropped>,
}

/// name the tools of every server, `servers` mapping a server's name to its
/// tools' own names (already narrowed by its `tools` allow-list). Servers are
/// taken in name order and each server's tools in name order, whatever order
/// they came in, so the list is the same whenever the tools are; the result's
/// `named` is in that order. A tool is dropped when its name is over budget,
/// when `reserved` says a builtin or script has the name, or when an earlier
/// tool (in this order) has it
pub fn name_tools(servers: &BTreeMap<String, Vec<String>>, reserved: impl Fn(&str) -> bool) -> Naming {
    let mut out = Naming::default();
    let mut taken: BTreeMap<String, String> = BTreeMap::new();
    for (server, tools) in servers {
        let mut tools: Vec<&String> = tools.iter().collect();
        tools.sort();
        tools.dedup();
        for tool in tools {
            let dropped = |reason| Dropped { server: server.clone(), tool: tool.clone(), reason };
            let name = match listed_name(server, tool) {
                Ok(name) => name,
                Err(e) => {
                    out.dropped.push(dropped(DropReason::Name(e)));
                    continue;
                }
            };
            if reserved(&name) {
                out.dropped.push(dropped(DropReason::Reserved));
            } else if let Some(with) = taken.get(&name) {
                out.dropped.push(dropped(DropReason::Duplicate { with: with.clone() }));
            } else {
                taken.insert(name.clone(), tool.clone());
                out.named.push(Named { server: server.clone(), tool: tool.clone(), name });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn servers(rows: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
        rows.iter().map(|(s, t)| (s.to_string(), t.iter().map(|t| t.to_string()).collect())).collect()
    }

    #[test]
    fn the_budget_is_the_api_cap_less_the_claude_prefix() {
        assert_eq!(CLAUDE_CORE_PREFIX, "mcp__mica__");
        assert_eq!(NAME_BUDGET, 53);
    }

    #[test]
    fn a_server_name_is_lowercase_digits_and_hyphens() {
        for good in ["github", "docs-2", "a", "0"] {
            assert!(is_server_name(good), "{good}");
        }
        for bad in ["", "GitHub", "my_server", "a b", "a.b", "é", "a__b"] {
            assert!(!is_server_name(bad), "{bad}");
        }
    }

    #[test]
    fn a_name_is_server_double_underscore_tool_and_a_tool_that_fits_is_unchanged() {
        assert_eq!(listed_name("github", "create_issue").unwrap(), "github__create_issue");
        assert_eq!(listed_name("github", "Get-Repo_2").unwrap(), "github__Get-Repo_2");
        assert_eq!(listed_name("github", "get.repo v2").unwrap(), "github__get_repo_v2");
        assert_eq!(listed_name("Github", "x"), Err(NameError::BadServer));
        assert_eq!(listed_name("github", ""), Err(NameError::EmptyTool));
    }

    #[test]
    fn the_budget_is_checked_to_the_character() {
        let server = "srv";
        let fits = "t".repeat(NAME_BUDGET - server.len() - SEPARATOR.len());
        assert_eq!(listed_name(server, &fits).unwrap().len(), NAME_BUDGET);
        let over = format!("{fits}t");
        let e = listed_name(server, &over).unwrap_err();
        assert_eq!(e, NameError::TooLong { len: NAME_BUDGET + 1, budget: NAME_BUDGET });
        assert!(e.to_string().contains("shorten the server's name"));
    }

    #[test]
    fn a_listed_name_splits_at_its_first_double_underscore() {
        assert_eq!(split_listed("github__create_issue"), Some(("github", "create_issue")));
        assert_eq!(split_listed("github__a__b"), Some(("github", "a__b")));
        // what is no MCP name: builtins and scripts use hyphens
        for no in ["read-file", "release-gate", "__x", "github__", "Bad__x", "plain"] {
            assert_eq!(split_listed(no), None, "{no}");
        }
        // the split undoes the build, for a tool that needed no change
        let name = listed_name("docs", "search_pages").unwrap();
        assert_eq!(split_listed(&name), Some(("docs", "search_pages")));
    }

    #[test]
    fn tools_are_named_servers_by_name_then_tools_by_name_whatever_their_order() {
        let a = name_tools(&servers(&[("zed", &["b", "a"]), ("alpha", &["y", "x"])]), |_| false);
        let b = name_tools(&servers(&[("alpha", &["x", "y"]), ("zed", &["a", "b"])]), |_| false);
        assert_eq!(a, b);
        let names: Vec<&str> = a.named.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["alpha__x", "alpha__y", "zed__a", "zed__b"]);
        assert!(a.dropped.is_empty());
        assert_eq!((a.named[0].server.as_str(), a.named[0].tool.as_str()), ("alpha", "x"));
    }

    #[test]
    fn a_tool_that_is_over_budget_or_has_a_builtins_name_is_dropped_with_a_reason() {
        let long = "t".repeat(NAME_BUDGET);
        let naming = name_tools(&servers(&[("x", &["ok", &long, "taken"])]), |n| n == "x__taken");
        let named: Vec<&str> = naming.named.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(named, ["x__ok"]);
        assert_eq!(naming.dropped.len(), 2);
        let reasons: Vec<&DropReason> = naming.dropped.iter().map(|d| &d.reason).collect();
        assert!(reasons.contains(&&DropReason::Reserved));
        assert!(reasons.iter().any(|r| matches!(r, DropReason::Name(NameError::TooLong { .. }))));
        let msgs: Vec<String> = naming.dropped.iter().map(Dropped::message).collect();
        assert!(msgs.iter().any(|m| m.contains("x__taken is a built-in tool's or a script's")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("over the budget of 53")), "{msgs:?}");
    }

    #[test]
    fn two_tools_that_sanitize_alike_keep_the_first_and_a_repeat_is_one() {
        let naming = name_tools(&servers(&[("x", &["a.b", "a_b", "a_b"])]), |_| false);
        // "a.b" sorts before "a_b" ('.' < '_'), so it is kept and "a_b" is the duplicate
        assert_eq!(naming.named.len(), 1);
        assert_eq!(naming.named[0].tool, "a.b");
        assert_eq!(naming.dropped, [Dropped { server: "x".into(), tool: "a_b".into(), reason: DropReason::Duplicate { with: "a.b".into() } }]);
        assert!(naming.dropped[0].message().contains("the one of the tool a.b"));
    }

    #[test]
    fn a_bad_server_name_drops_all_its_tools() {
        let naming = name_tools(&servers(&[("Bad_Name", &["a", "b"])]), |_| false);
        assert!(naming.named.is_empty());
        assert_eq!(naming.dropped.len(), 2);
        assert!(naming.dropped[0].message().contains("a-z, 0-9 and '-'"));
    }
}

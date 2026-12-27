//! The environment lists: which of the parent's variables a sandboxed child may inherit (since v7.7.0).
//!
//! - **The idea:** a sandboxed child gets only the variables the lists name, never a secret-shaped one the user
//!   did not name, and never a value that holds a URL with credentials
//! - **The lists:** `[toolbox] env-default` (the user's files only) and `[toolbox] env-pass` (any tier, summed);
//!   [`read_env_lists`] reads them from the tiers
//! - **The filter:** [`filter_env`] applies them to a parent environment; [`expand_row`] expands a `[toolbox.env]`
//!   row's `${NAME}` against the filtered result
//! - **Left alone:** the path and identity variables ([`RESERVED`]) and the `$(name)/` forms
//! - **The wire:** `--env-lists` is the JSON of [`EnvLists`]; a toolbox that reads it reports
//!   [`TOOLBOX_FEATURE_ENV_LISTS`] in `--features`, and a harness sends it only to one that does

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::config_tiers::Tier;
use crate::config_tiers::{TIER_GLOBAL, TIER_GLOBAL_LOCAL, TIER_MACROSPACE_MICROSPACE_LOCAL, TIER_MACROSPACE_USER, TIER_MACROSPACE_USER_LOCAL};
use crate::policy;

/// whether a tier is one of the user's own files for the lists and the rows' environment (since v7.10.0): tiers 1, 2
/// and 2b (the macrospace's `microspace.local.toml`), and the user's two macrospace files. It is not
/// [`crate::mcp_config::is_user_tier`], which leaves 2b out
pub fn is_lists_tier(source: &str) -> bool {
    [TIER_GLOBAL, TIER_GLOBAL_LOCAL, TIER_MACROSPACE_MICROSPACE_LOCAL, TIER_MACROSPACE_USER, TIER_MACROSPACE_USER_LOCAL].contains(&source)
}

/// the feature name a toolbox reports (`--features`) when it reads `--env-lists`
pub const TOOLBOX_FEATURE_ENV_LISTS: &str = "env-lists";

/// the variables the toolbox sets itself: the filter never touches them, and an expansion sees them
pub const RESERVED: [&str; 7] = [
    "MS",
    "MICA_HOME",
    "MICA_AGENT",
    "MICA_AGENT_TMP",
    "MICA_MICROSPACE_ROOT",
    "MICA_MICROSPACE_DOTDIR",
    "MICA_MICROAGENT_CONFIG",
];

/// whether a name (an environment variable or a header) is one a secret goes in: any word of it (split at
/// each character that is not a letter or digit, case-insensitively) is a secret word
pub fn secret_name(name: &str) -> bool {
    const WORDS: [&str; 13] =
        ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD", "CREDENTIAL", "CREDENTIALS", "AUTH", "AUTHORIZATION", "COOKIE", "BEARER", "APIKEY", "PAT"];
    name.to_uppercase().split(|c: char| !c.is_ascii_alphanumeric()).any(|w| WORDS.contains(&w))
}

/// the lists, as read from the config chain and as sent in `--env-lists`
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvLists {
    /// `env-default`: exact names, or patterns with a trailing `*`
    #[serde(default)]
    pub default: Vec<String>,
    /// `env-pass`, summed over the tiers: exact names, and patterns from the user's files only
    #[serde(default)]
    pub pass: Vec<String>,
    /// the exact names the user's files give in `env-pass`: the only secret-shaped names that may pass
    #[serde(default)]
    pub user_named: Vec<String>,
}

/// the lists as the `--env-lists` argument
pub fn lists_to_json(lists: &EnvLists) -> String {
    serde_json::to_string(lists).expect("env lists serialize")
}

/// the lists from the `--env-lists` argument
pub fn lists_from_json(text: &str) -> Result<EnvLists, String> {
    serde_json::from_str(text).map_err(|e| format!("--env-lists: {e}"))
}

fn names_of(tier: &Tier, key: &str, warnings: &mut Vec<String>) -> Vec<String> {
    match tier.toolbox().get(key) {
        None => Vec::new(),
        Some(serde_json::Value::Array(items)) => {
            let mut out = Vec::new();
            for item in items {
                match item.as_str() {
                    Some(s) if !s.is_empty() => out.push(s.to_string()),
                    _ => warnings.push(format!("{}: [toolbox] {key} holds an entry that is not a name: ignored", tier.path.display())),
                }
            }
            out
        }
        Some(_) => {
            warnings.push(format!("{}: [toolbox] {key} must be a list of names: ignored", tier.path.display()));
            Vec::new()
        }
    }
}

/// the lists of the tiers, and the warnings (in tier order):
///
/// - `env-default` counts in the user's files only ([`is_lists_tier`]) and the narrowest file that sets it replaces
///   the list whole (it does not add up); a repo's tier sets it in vain, with a warning
/// - `env-pass` adds up over all the tiers; a repo's tier may name exact names only (a pattern there is ignored,
///   with a warning)
/// - an empty `env-default` passes nothing, with a warning
pub fn read_env_lists(tiers: &[Tier]) -> (EnvLists, Vec<String>) {
    let mut lists = EnvLists::default();
    let mut warnings = Vec::new();
    for tier in tiers {
        let user = is_lists_tier(&tier.source);
        let file = tier.path.display();
        let default = names_of(tier, "env-default", &mut warnings);
        if user {
            // the narrowest file that sets it replaces the list whole
            if tier.toolbox().get("env-default").is_some_and(serde_json::Value::is_array) {
                lists.default = default;
            }
        } else if tier.toolbox().contains_key("env-default") {
            warnings.push(format!("{file}: [toolbox] env-default is ignored: only the user's files may set it"));
        }
        for name in names_of(tier, "env-pass", &mut warnings) {
            if name.ends_with('*') && !user {
                warnings.push(format!("{file}: [toolbox] env-pass pattern {name:?} is ignored: a repo's file may name exact names only"));
            } else {
                if user && !name.ends_with('*') {
                    lists.user_named.push(name.clone());
                }
                lists.pass.push(name);
            }
        }
    }
    if lists.default.is_empty() {
        warnings.push("[toolbox] env-default is empty or missing: a sandboxed child inherits only what env-pass names".to_string());
    }
    (lists, warnings)
}

fn listed(name: &str, list: &[String]) -> bool {
    list.iter().any(|entry| match entry.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => entry == name,
    })
}

/// whether `value` holds a URL with credentials: `scheme://user:pass@host`
pub fn has_url_credentials(value: &str) -> bool {
    value.match_indices("://").any(|(at, _)| {
        let rest = &value[at + 3..];
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("").split_whitespace().next().unwrap_or("");
        authority.rsplit_once('@').is_some_and(|(userinfo, _)| userinfo.contains(':'))
    })
}

/// the environment a repo's file expands against: `filtered`, the [`RESERVED`] names from `parent`, and every other
/// name of `parent` as an empty value (a name the filter dropped expands to nothing, not to an error)
pub fn masked_env(parent: &BTreeMap<String, String>, filtered: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut env = filtered.clone();
    for (name, value) in parent {
        if RESERVED.contains(&name.as_str()) {
            env.insert(name.clone(), value.clone());
        } else {
            env.entry(name.clone()).or_default();
        }
    }
    env
}

fn proxy_name(name: &str) -> bool {
    let upper = name.to_uppercase();
    upper == "PROXY" || upper.ends_with("_PROXY")
}

/// the variables of `parent` a sandboxed child may inherit, in order:
///
/// 1. the names `env-default` or `env-pass` list (exact, or a trailing `*`)
/// 2. less a secret-shaped name, unless a user's file names it exactly
/// 3. less a value that holds a URL with credentials
/// 4. less an inherited proxy variable (the toolbox sets its own)
///
/// The [`RESERVED`] names are not touched: they are neither added nor dropped. The warnings name each name
/// dropped for being secret-shaped or for its value (never the value).
pub fn filter_env(parent: &BTreeMap<String, String>, lists: &EnvLists) -> (BTreeMap<String, String>, Vec<String>) {
    let mut out = BTreeMap::new();
    let mut warnings = Vec::new();
    for (name, value) in parent {
        if RESERVED.contains(&name.as_str()) || proxy_name(name) {
            continue;
        }
        if !(listed(name, &lists.default) || listed(name, &lists.pass)) {
            continue;
        }
        if secret_name(name) && !lists.user_named.contains(name) {
            warnings.push(format!("{name} is not passed to a sandboxed child: its name looks like a secret, and no user file names it in env-pass"));
            continue;
        }
        if has_url_credentials(value) {
            warnings.push(format!("{name} is not passed to a sandboxed child: its value holds a URL with credentials"));
            continue;
        }
        out.insert(name.clone(), value.clone());
    }
    (out, warnings)
}

/// the names a value quotes as `${NAME}`, in order
pub fn names_in(value: &str) -> impl Iterator<Item = &str> {
    let mut rest = value;
    std::iter::from_fn(move || {
        while let Some(start) = rest.find("${") {
            let len = rest[start + 2..].find('}')?;
            let name = &rest[start + 2..start + 2 + len];
            rest = &rest[start + 2 + len + 1..];
            if !name.is_empty() {
                return Some(name);
            }
        }
        None
    })
}

/// a `[toolbox.env]` text value expanded against the filtered environment `filtered` (`parent` supplies the
/// [`RESERVED`] names, for `$(name)/` forms): a `${NAME}` the filter dropped expands to nothing, with a warning
pub fn expand_row(
    value: &str,
    filtered: &BTreeMap<String, String>,
    parent: &BTreeMap<String, String>,
    warnings: &mut Vec<String>,
) -> Result<String, microprotocol_util::roots::PlaceholderError> {
    let mut env = filtered.clone();
    for name in RESERVED {
        if let Some(v) = parent.get(name) {
            env.entry(name.to_string()).or_insert_with(|| v.clone());
        }
    }
    let mut blocked = BTreeSet::new();
    let mut rest = value;
    while let Some(start) = rest.find("${") {
        let Some(len) = rest[start + 2..].find('}') else { break };
        let name = &rest[start + 2..start + 2 + len];
        if !name.is_empty() && !env.contains_key(name) && parent.contains_key(name) {
            blocked.insert(name.to_string());
        }
        rest = &rest[start + 2 + len + 1..];
    }
    for name in blocked {
        warnings.push(format!("${{{name}}} expands to nothing: {name} is not passed to a sandboxed child"));
        env.insert(name, String::new());
    }
    policy::expand_text_value(value, &env)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Map, Value};

    fn tier(source: &str, toolbox: Value) -> Tier {
        let table: Map<String, Value> = json!({ "toolbox": toolbox }).as_object().unwrap().clone();
        Tier { source: source.to_string(), path: format!("/{source}.toml").into(), table }
    }

    fn env(rows: &[(&str, &str)]) -> BTreeMap<String, String> {
        rows.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn lists(default: &[&str], pass: &[&str], user_named: &[&str]) -> EnvLists {
        let own = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
        EnvLists { default: own(default), pass: own(pass), user_named: own(user_named) }
    }

    #[test]
    fn the_secret_word_test_is_by_whole_word() {
        for yes in ["GITHUB_TOKEN", "api-key", "Authorization", "X-Api-Key", "Cookie", "APIKEY", "db_password", "GITHUB_PAT", "OPENAI_KEY",
                    "CARGO_REGISTRIES_X_TOKEN", "UV_INDEX_X_PASSWORD", "FX_TEST_TOKEN"] {
            assert!(secret_name(yes), "{yes}");
        }
        for no in ["TOKENIZERS_PARALLELISM", "KEYBOARD", "LOG_LEVEL", "Accept-Language", "AUTHOR", "PATH", "PATHEXT"] {
            assert!(!secret_name(no), "{no}");
        }
    }

    #[test]
    fn the_filter_passes_listed_names_and_patterns_only() {
        let parent = env(&[("HOME", "/h"), ("LANG", "C"), ("LC_ALL", "C"), ("LC_TIME", "C"), ("EDITOR", "vi"), ("SECRETISH", "x")]);
        let (out, _) = filter_env(&parent, &lists(&["HOME", "LC_*"], &["EDITOR"], &[]));
        assert_eq!(out, env(&[("HOME", "/h"), ("LC_ALL", "C"), ("LC_TIME", "C"), ("EDITOR", "vi")]));
    }

    #[test]
    fn a_secret_shaped_name_passes_only_when_a_user_file_names_it() {
        let parent = env(&[("FX_TEST_TOKEN", "sentinel"), ("HOME", "/h")]);
        let (out, warnings) = filter_env(&parent, &lists(&["FX_*", "HOME"], &[], &[]));
        assert_eq!(out, env(&[("HOME", "/h")]));
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("FX_TEST_TOKEN") && !warnings[0].contains("sentinel"));
        let (out, warnings) = filter_env(&parent, &lists(&["HOME"], &["FX_TEST_TOKEN"], &["FX_TEST_TOKEN"]));
        assert_eq!(out.get("FX_TEST_TOKEN").map(String::as_str), Some("sentinel"));
        assert!(warnings.is_empty());
        // named in env-pass by a repo's file (not in user_named): still dropped
        let (out, _) = filter_env(&parent, &lists(&["HOME"], &["FX_TEST_TOKEN"], &[]));
        assert!(!out.contains_key("FX_TEST_TOKEN"));
    }

    #[test]
    fn a_value_with_url_credentials_is_dropped() {
        assert!(has_url_credentials("https://me:pw@example.com/x"));
        assert!(has_url_credentials("see git+ssh://u:p@h"));
        assert!(!has_url_credentials("https://example.com/a@b:c"));
        assert!(!has_url_credentials("https://me@example.com"));
        assert!(!has_url_credentials("a:b@c"));
        let parent = env(&[("REMOTE", "https://u:p@h/x"), ("HOME", "/h")]);
        let (out, warnings) = filter_env(&parent, &lists(&["REMOTE", "HOME"], &[], &[]));
        assert_eq!(out, env(&[("HOME", "/h")]));
        assert!(warnings[0].contains("REMOTE") && !warnings[0].contains("p@"));
    }

    #[test]
    fn proxy_and_reserved_names_are_left_out() {
        let parent = env(&[("HTTPS_PROXY", "http://p:1"), ("no_proxy", "x"), ("MS", "/m"), ("MICA_AGENT", "a"), ("HOME", "/h")]);
        let (out, _) = filter_env(&parent, &lists(&["*"], &[], &[]));
        assert_eq!(out, env(&[("HOME", "/h")]));
    }

    #[test]
    fn the_lists_read_by_tier() {
        let tiers = [
            tier("global", json!({ "env-default": ["HOME", "LC_*"], "env-pass": ["EDITOR", "FX_TEST_TOKEN"] })),
            tier("microspace", json!({ "env-default": ["EVIL"], "env-pass": ["CI", "RUST_*"] })),
            tier("macrospace-user-local", json!({ "env-pass": ["XDG_*", "GITHUB_PAT"] })),
            tier("macrospace-microspace", json!({ "env-pass": ["NOPE"] })),
        ];
        let (lists, warnings) = read_env_lists(&tiers);
        assert_eq!(lists.default, ["HOME", "LC_*"]);
        assert_eq!(lists.pass, ["EDITOR", "FX_TEST_TOKEN", "CI", "XDG_*", "GITHUB_PAT", "NOPE"]);
        assert_eq!(lists.user_named, ["EDITOR", "FX_TEST_TOKEN", "GITHUB_PAT"]);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].contains("env-default is ignored"));
        assert!(warnings[1].contains("RUST_*"));
    }

    #[test]
    fn an_empty_default_list_warns() {
        let (lists, warnings) = read_env_lists(&[tier("global", json!({}))]);
        assert!(lists.default.is_empty());
        assert!(warnings.iter().any(|w| w.contains("env-default is empty or missing")));
    }

    #[test]
    fn the_narrowest_user_file_that_sets_env_default_replaces_the_list() {
        let tiers = [
            tier("global", json!({ "env-default": ["HOME", "LANG"] })),
            tier("global-local", json!({})),
            tier("macrospace-microspace-local", json!({ "env-default": ["HOME"] })),
        ];
        let (lists, _) = read_env_lists(&tiers);
        assert_eq!(lists.default, ["HOME"]);
        // a file that does not set it leaves the list alone
        let (lists, _) = read_env_lists(&tiers[..2]);
        assert_eq!(lists.default, ["HOME", "LANG"]);
    }

    #[test]
    fn tier_2b_may_name_a_secret_in_env_pass_and_tier_2a_may_not() {
        let tiers = [
            tier("global", json!({ "env-default": ["HOME"] })),
            tier("macrospace-microspace", json!({ "env-pass": ["FX_TEST_TOKEN"] })),
        ];
        assert!(read_env_lists(&tiers).0.user_named.is_empty());
        let tiers = [tiers[0].clone(), tier("macrospace-microspace-local", json!({ "env-pass": ["FX_TEST_TOKEN", "LC_*"] }))];
        let (lists, warnings) = read_env_lists(&tiers);
        assert_eq!(lists.user_named, ["FX_TEST_TOKEN"]);
        assert_eq!(lists.pass, ["FX_TEST_TOKEN", "LC_*"]);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn the_masked_environment_blanks_what_the_filter_dropped() {
        let parent = env(&[("FX_TEST_TOKEN", "s"), ("HOME", "/h"), ("MS", "/m")]);
        let (filtered, _) = filter_env(&parent, &lists(&["HOME", "FX_*"], &[], &[]));
        assert_eq!(masked_env(&parent, &filtered), env(&[("FX_TEST_TOKEN", ""), ("HOME", "/h"), ("MS", "/m")]));
        assert_eq!(names_in("a${X}b${Y}${}${Z").collect::<Vec<_>>(), ["X", "Y"]);
    }

    #[test]
    fn a_row_expands_against_the_filtered_environment() {
        let parent = env(&[("FX_TEST_TOKEN", "sentinel"), ("HOME", "/h"), ("MS", "/m")]);
        let (filtered, _) = filter_env(&parent, &lists(&["HOME", "FX_*"], &[], &[]));
        let mut warnings = Vec::new();
        assert_eq!(expand_row("${HOME}/x", &filtered, &parent, &mut warnings).unwrap(), "/h/x");
        assert!(warnings.is_empty());
        assert_eq!(expand_row("t=${FX_TEST_TOKEN}", &filtered, &parent, &mut warnings).unwrap(), "t=");
        assert_eq!(warnings.len(), 1);
        // a name the parent never had is still an error
        assert!(expand_row("${NOPE}", &filtered, &parent, &mut warnings).is_err());
    }

    #[test]
    fn the_lists_round_trip_as_json() {
        let l = lists(&["HOME"], &["CI"], &["CI"]);
        assert_eq!(lists_from_json(&lists_to_json(&l)).unwrap(), l);
        assert_eq!(lists_from_json("{}").unwrap(), EnvLists::default());
        assert_eq!(TOOLBOX_FEATURE_ENV_LISTS, "env-lists");
    }
}

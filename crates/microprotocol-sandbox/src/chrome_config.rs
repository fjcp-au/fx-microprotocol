//! The `[toolbox.chrome]` section (since fx-microprotocol 5.9.0): the settings of
//! driving a real, visible Chrome (arch's `docs/chrome-driving-design.md`), typed,
//! checked at load, and merged across the config levels into one resolved value.
//!
//! - `enabled` (true or false; off when no level sets it)
//! - `allow` (a list of hosts that skip the per-site prompt)
//! - `deny` (a list of hosts refused outright; an entry is `host`, or
//!   `host/path-prefix`)
//! - `path` (since v7.8.0: the Chrome program to run, replacing the variable `FX_CHROME_PATH`; the user's
//!   files only, since it names a program to run, and the most specific such file wins)
//!
//! A host entry names the host and its subdomains (`docs.rs` covers `www.docs.rs`).
//! It is written as the bare host, in ASCII (`xn--` punycode for an international
//! name): the host part is lower-cased and loses leading and trailing dots (so the
//! cookie-domain form `.example.com` is `example.com`), and a leading `*.` is
//! dropped (the toolbox ignores it, so `*.a.com` and `a.com` are one entry). A
//! `deny` path prefix is kept exactly as written; the toolbox compares it without
//! regard to case, so `deny = ["example.com/Admin"]` also refuses `/admin`. An entry
//! that could never match is an error, naming the entry and the form wanted: one
//! with a scheme (`https://example.com`), a port, `user@`, a `?` or `#`, a `*`
//! anywhere but a leading `*.`, an empty label (`a..com`), or a non-ASCII
//! character; and an `allow` entry with a `/` (only `deny` takes a path).
//!
//! Limits, for now: an IPv6 literal (`[::1]`) is refused, as a port. A `deny` path
//! prefix holding a comma or a `*` cannot be written (the rows are comma-separated
//! text, and there is no wildcard); the way out is a shorter prefix, which denies
//! more. A path is ASCII, percent-encoded (`caf%C3%A9`); the toolbox compares it
//! without regard to case, so `caf%c3%a9` matches too.
//!
//! Any other key is an error naming it; a wrong type is an error. Each file is
//! checked when its tier loads ([`crate::config_tiers::load_tier`]), so a bad file
//! fails there, naming the file.
//!
//! The merge, over every level the caller passes (user, macrospace, microspace,
//! each with its `.local` file; lowest precedence first):
//! - `deny` is the union of every level's, so a more specific level adds to the
//!   list and can never remove from it
//! - `allow` is the union too
//! - `enabled` is the most specific level that sets it
//!
//! The shipped deny list is not here: it stays the toolbox's, which adds it to
//! the resolved `deny`.
//!
//! One resolved value, [`ChromeConfig`], for every program: [`resolve`] over tiers
//! already loaded, or [`crate::toolbox_config::load_chrome`] from the files on
//! disk. [`ChromeConfig::env_rows`] renders it as the rows the toolbox's
//! built-in takes (`FX_CHROME_ENABLED`, `FX_CHROME_ALLOW`, `FX_CHROME_DENY`), so
//! the toolbox sets them itself from the typed section and never reads them from
//! `[toolbox.env]`.
//!
//! Not re-exported from the crate root: name these as `chrome_config::...`.

use serde_json::Value;

use crate::config_tiers::Tier;
use crate::mcp_config::is_user_tier;
use crate::policy;
use crate::toolbox_config::with_hints;
use microprotocol_util::pyfmt::repr;

/// the table's name in `[toolbox]`
pub const CHROME_TABLE: &str = "chrome";

/// the keys `[toolbox.chrome]` takes
pub const CHROME_KEYS: [&str; 4] = ["enabled", "allow", "deny", "path"];

/// the row (an environment-variable name) that carries `enabled`
pub const ENABLED_ENV: &str = "FX_CHROME_ENABLED";
/// the row that carries `allow`
pub const ALLOW_ENV: &str = "FX_CHROME_ALLOW";
/// the row that carries `deny`
pub const DENY_ENV: &str = "FX_CHROME_DENY";

/// one file's `[toolbox.chrome]`, checked: what the file says, nothing more
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChromeTier {
    /// None when the file does not set it
    pub enabled: Option<bool>,
    pub allow: Vec<String>,
    pub deny: Vec<String>,
    /// None when the file does not set it
    pub path: Option<String>,
}

/// the resolved settings: every level merged
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChromeConfig {
    /// false when no level sets it
    pub enabled: bool,
    /// the union of every level's `allow`, in first-seen order
    pub allow: Vec<String>,
    /// the union of every level's `deny`, in first-seen order (the shipped list is not in it)
    pub deny: Vec<String>,
    /// the Chrome program, from the most specific user file that sets it
    pub path: Option<String>,
}

impl ChromeConfig {
    /// the rows (name, value) the toolbox's built-in takes, always every one of
    /// them: `FX_CHROME_ENABLED` is `true` or `false`, the others the hosts
    /// joined with commas (empty when there are none)
    pub fn env_rows(&self) -> [(&'static str, String); 3] {
        [(ENABLED_ENV, self.enabled.to_string()), (ALLOW_ENV, self.allow.join(",")), (DENY_ENV, self.deny.join(","))]
    }
}

fn chrome_error<T>(source: &str, msg: &str) -> Result<T, String> {
    Err(format!("error: {msg} in {}", policy::where_label(source)))
}

/// a host entry as the toolbox compares it: the host part trimmed, lower case, with
/// no trailing dot and no leading `*.`; a `deny` path prefix kept as written. An
/// entry that could never match is `Err`, the rest of the sentence that names it
/// (`entry 'x' ...`) and the form wanted
fn normalise(key: &str, text: &str) -> Result<String, String> {
    let entry = text.trim();
    if entry.contains(|c: char| c == ',' || c.is_whitespace()) {
        return Err("is not a host: it must be text with no spaces or commas".into());
    }
    if entry.contains("://") {
        return Err("has a scheme: write the host alone, like example.com, not https://example.com".into());
    }
    if entry.contains(['?', '#']) {
        return Err("has a ? or a #: write a host like example.com, or in deny a host and path prefix like example.com/admin".into());
    }
    let (host, path) = match entry.split_once('/') {
        Some((host, path)) => (host, Some(path)),
        None => (entry, None),
    };
    if path.is_some() && key == "allow" {
        return Err("has a path: allow takes hosts only, like example.com (only deny takes host/path-prefix)".into());
    }
    if host.contains('@') {
        return Err("has a user@: write the host alone, like example.com".into());
    }
    if host.contains(':') {
        return Err("has a port: write the host alone, like example.com (it covers every port)".into());
    }
    let lowered = host.to_lowercase();
    let bare = lowered.strip_prefix("*.").unwrap_or(&lowered).trim_matches('.');
    if bare.contains('*') || path.is_some_and(|p| p.contains('*')) {
        return Err("has a *: the only wildcard is a leading *. (and an entry already covers its subdomains), like example.com".into());
    }
    if !bare.is_ascii() {
        return Err("has a non-ASCII host: write the punycode form, like xn--bcher-kva.example".into());
    }
    if path.is_some_and(|p| !p.is_ascii()) {
        return Err("has a non-ASCII path: write it percent-encoded, like example.com/caf%C3%A9".into());
    }
    if bare.is_empty() {
        return Err("is not a host: write a name like example.com".into());
    }
    if bare.contains("..") {
        return Err("has an empty label (..): write the host like example.com".into());
    }
    Ok(match path {
        Some(path) => format!("{bare}/{path}"),
        None => bare.to_string(),
    })
}

/// one list key: an array of host strings, each normalised ([`normalise`]; one that
/// could never match is an error, so the list is the rows' comma-separated text
/// without loss); a repeat within the list is dropped
fn parse_hosts(key: &str, raw: &Value, source: &str) -> Result<Vec<String>, String> {
    let Value::Array(items) = raw else {
        return chrome_error(source, &format!("[toolbox.chrome] {key} must be a list of host strings (got {})", repr(raw)));
    };
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let Value::String(text) = item else {
            return chrome_error(source, &format!("[toolbox.chrome] {key} must be a list of host strings (found {})", repr(item)));
        };
        let host = match normalise(key, text) {
            Ok(host) => host,
            Err(why) => return chrome_error(source, &format!("[toolbox.chrome] {key} entry {} {why}", repr(item))),
        };
        if !out.contains(&host) {
            out.push(host);
        }
    }
    Ok(out)
}

/// one file's `[toolbox.chrome]` (`raw`: the value under `chrome` in its
/// `[toolbox]`, None when absent), checked: a table of `enabled`, `allow` and `deny`
/// only, each of its type. `source` is the tier's label, for the errors
pub fn parse_chrome(raw: Option<&Value>, source: &str) -> Result<ChromeTier, String> {
    let table = match raw {
        None => return Ok(ChromeTier::default()),
        Some(Value::Object(table)) => table,
        Some(_) => return chrome_error(source, "[toolbox.chrome] must be a table"),
    };
    let mut unknown: Vec<&String> = table.keys().filter(|k| !CHROME_KEYS.contains(&k.as_str())).collect();
    if !unknown.is_empty() {
        unknown.sort();
        return chrome_error(source, &format!("[toolbox.chrome] has no key {} --- it takes only enabled, allow, deny and path",
                                             with_hints(&unknown, &CHROME_KEYS)));
    }
    let enabled = match table.get("enabled") {
        None => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => return chrome_error(source, "[toolbox.chrome] enabled must be true or false"),
    };
    let hosts = |key: &str| table.get(key).map(|raw| parse_hosts(key, raw, source)).transpose().map(Option::unwrap_or_default);
    let path = match table.get("path") {
        None => None,
        Some(Value::String(p)) if !p.trim().is_empty() => {
            if !is_user_tier(source) {
                return chrome_error(source, "[toolbox.chrome] path is only for the user's files: it names a program to run");
            }
            Some(p.trim().to_string())
        }
        Some(_) => return chrome_error(source, "[toolbox.chrome] path must be a non-empty string"),
    };
    Ok(ChromeTier { enabled, allow: hosts("allow")?, deny: hosts("deny")?, path })
}

/// `extra` appended to `into`, each host not already there
fn union(into: &mut Vec<String>, extra: Vec<String>) {
    for host in extra {
        if !into.contains(&host) {
            into.push(host);
        }
    }
}

/// the resolved `[toolbox.chrome]` of the tiers, lowest precedence first (every
/// level the caller means: user, macrospace, microspace, each with its `.local`
/// file): `deny` and `allow` the union of every tier's, `enabled` the latest
/// tier's that sets it, false when none does. An absent section is the default:
/// off, nothing allowed, nothing denied.
///
/// Safe mode: a caller whose [`crate::config_tiers::load_tier`] left a failing tier
/// out must treat Chrome as off, not resolve the tiers that did load: the left-out
/// file may hold a `deny` entry, so the shorter list is not the user's list
pub fn resolve(tiers: &[Tier]) -> Result<ChromeConfig, String> {
    let mut out = ChromeConfig::default();
    for tier in tiers {
        let toolbox = tier.toolbox();
        let chrome = parse_chrome(toolbox.get(CHROME_TABLE), &tier.source)?;
        if let Some(enabled) = chrome.enabled {
            out.enabled = enabled;
        }
        union(&mut out.allow, chrome.allow);
        union(&mut out.deny, chrome.deny);
        if chrome.path.is_some() {
            out.path = chrome.path;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_tiers::{TIER_GLOBAL, TIER_GLOBAL_LOCAL, TIER_LOCAL, TIER_MACROSPACE, TIER_MICROSPACE};
    use serde_json::json;
    use std::path::PathBuf;

    fn tier(source: &str, chrome: Value) -> Tier {
        let format = crate::config_tiers::format_of(source);
        let table = match json!({ "format": format, "version": 2, "toolbox": { "chrome": chrome } }) {
            Value::Object(m) => m,
            _ => unreachable!(),
        };
        Tier::new(source, PathBuf::from(format!("{source}.toml")), table).unwrap()
    }

    fn bare(source: &str) -> Tier {
        let format = crate::config_tiers::format_of(source);
        let table = match json!({ "format": format, "version": 2 }) {
            Value::Object(m) => m,
            _ => unreachable!(),
        };
        Tier::new(source, PathBuf::from(format!("{source}.toml")), table).unwrap()
    }

    fn parse(chrome: Value) -> Result<ChromeTier, String> {
        parse_chrome(Some(&chrome), TIER_MICROSPACE)
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn an_absent_section_is_off_with_nothing_allowed_or_denied() {
        assert_eq!(parse_chrome(None, TIER_GLOBAL).unwrap(), ChromeTier::default());
        assert_eq!(resolve(&[]).unwrap(), ChromeConfig::default());
        let resolved = resolve(&[bare(TIER_GLOBAL), bare(TIER_MICROSPACE)]).unwrap();
        assert_eq!(resolved, ChromeConfig { enabled: false, allow: vec![], deny: vec![], path: None });
        // an empty section is the same
        assert_eq!(parse(json!({})).unwrap(), ChromeTier::default());
    }

    #[test]
    fn path_is_a_string_from_the_users_files_the_most_specific_winning() {
        assert_eq!(parse_chrome(Some(&json!({ "path": " /Applications/Chrome " })), TIER_GLOBAL).unwrap().path.as_deref(), Some("/Applications/Chrome"));
        for wrong in [json!(1), json!(""), json!(" "), json!(["x"])] {
            let e = parse_chrome(Some(&json!({ "path": wrong })), TIER_GLOBAL).unwrap_err();
            assert!(e.contains("path must be a non-empty string"), "{e}");
        }
        let e = parse_chrome(Some(&json!({ "path": "/x" })), TIER_MICROSPACE).unwrap_err();
        assert!(e.contains("only for the user's files"), "{e}");
        let resolved = resolve(&[tier(TIER_GLOBAL, json!({ "path": "/a" })), tier(TIER_GLOBAL_LOCAL, json!({ "path": "/b" })), tier(TIER_LOCAL, json!({}))]).unwrap();
        assert_eq!(resolved.path.as_deref(), Some("/b"));
    }

    #[test]
    fn enabled_is_true_or_false_and_nothing_else() {
        assert_eq!(parse(json!({ "enabled": true })).unwrap().enabled, Some(true));
        assert_eq!(parse(json!({ "enabled": false })).unwrap().enabled, Some(false));
        assert_eq!(parse(json!({})).unwrap().enabled, None);
        for wrong in [json!("yes"), json!(1), json!(null), json!(["true"]), json!({})] {
            let e = parse(json!({ "enabled": wrong })).unwrap_err();
            assert!(e.starts_with("error: [toolbox.chrome] enabled must be true or false in "), "{e}");
            assert!(e.contains("config.toml"), "names the file: {e}");
        }
    }

    #[test]
    fn allow_and_deny_are_lists_of_host_strings_normalised_and_deduplicated() {
        let t = parse(json!({ "allow": ["Wikipedia.org", " docs.rs. ", "docs.rs", "*.Docs.rs", ".docs.rs"],
                              "deny": ["Bank.example./Login", "evil.example", "*.Evil.example.", ".Evil.example"] })).unwrap();
        assert_eq!(t.allow, strings(&["wikipedia.org", "docs.rs"]));
        // the host part is lower-cased, the path kept as written
        assert_eq!(t.deny, strings(&["bank.example/Login", "evil.example"]));
        assert_eq!(parse(json!({ "allow": [] })).unwrap().allow, Vec::<String>::new());
        for key in ["allow", "deny"] {
            for wrong in [json!("docs.rs"), json!(true), json!({ "a": 1 }), json!(3), json!(null)] {
                let e = parse(json!({ key: wrong })).unwrap_err();
                assert!(e.starts_with(&format!("error: [toolbox.chrome] {key} must be a list of host strings")), "{e}");
            }
            for wrong in [json!(1), json!(null), json!(["a.example", false]), json!([["a.example"]])] {
                let e = parse(json!({ key: wrong })).unwrap_err();
                assert!(e.starts_with(&format!("error: [toolbox.chrome] {key} must be a list of host strings")), "{e}");
            }
            for odd in ["", "  ", ".", "*.", "a b", "a,b", "a.example, b.example"] {
                let e = parse(json!({ key: [odd] })).unwrap_err();
                assert!(e.contains(&format!("{key} entry")) && e.contains("is not a host"), "{odd:?}: {e}");
            }
        }
    }

    #[test]
    fn an_entry_that_could_never_match_is_refused_naming_it_and_the_form_wanted() {
        let refused = [
            ("https://example.com", "has a scheme"),
            ("http://example.com/admin", "has a scheme"),
            ("example.com:8443", "has a port"),
            ("user@example.com", "has a user@"),
            ("example.com?x=1", "has a ? or a #"),
            ("example.com#top", "has a ? or a #"),
            ("*", "has a *"),
            ("a..com", "has an empty label"),
            ("[::1]", "has a port"),
            ("a.*.com", "has a *"),
            ("*.*.a.com", "has a *"),
            ("exam*.com", "has a *"),
            ("b\u{fc}cher.example", "has a non-ASCII host: write the punycode form"),
        ];
        for key in ["allow", "deny"] {
            for (entry, why) in refused {
                let e = parse(json!({ key: ["fine.example", entry] })).unwrap_err();
                assert!(e.starts_with(&format!("error: [toolbox.chrome] {key} entry {} {why}", repr(&json!(entry)))), "{key} {entry:?}: {e}");
                assert!(e.contains("config.toml"), "names the file: {e}");
            }
        }
        // only deny takes a path, and a path may not hold a * or a non-ASCII character
        let e = parse(json!({ "allow": ["example.com/admin"] })).unwrap_err();
        assert!(e.contains("allow entry 'example.com/admin' has a path: allow takes hosts only"), "{e}");
        assert!(parse(json!({ "allow": ["example.com/"] })).is_err());
        assert_eq!(parse(json!({ "deny": ["example.com/admin"] })).unwrap().deny, strings(&["example.com/admin"]));
        let e = parse(json!({ "deny": ["example.com/a*"] })).unwrap_err();
        assert!(e.contains("has a *"), "{e}");
        let e = parse(json!({ "deny": ["example.com/caf\u{e9}"] })).unwrap_err();
        assert!(e.contains("has a non-ASCII path: write it percent-encoded"), "{e}");
        // a leading *. is dropped, and a punycode host is fine
        assert_eq!(parse(json!({ "deny": ["*.a.com/Admin", "xn--bcher-kva.example"] })).unwrap().deny,
                   strings(&["a.com/Admin", "xn--bcher-kva.example"]));
        // a bad entry in a tier fails the tier's load
        let table = match json!({ "format": "fx-microspace-config", "version": 2, "toolbox": { "chrome": { "deny": ["https://a.example"] } } }) {
            Value::Object(m) => m,
            _ => unreachable!(),
        };
        assert!(Tier::new(TIER_MICROSPACE, PathBuf::from("config.toml"), table).unwrap_err().contains("has a scheme"));
    }

    #[test]
    fn a_star_dot_entry_and_its_bare_host_are_one_entry_across_the_levels() {
        let tiers = [tier(TIER_GLOBAL, json!({ "deny": ["*.a.com"] })), tier(TIER_MICROSPACE, json!({ "deny": ["A.com."] }))];
        assert_eq!(resolve(&tiers).unwrap().deny, strings(&["a.com"]));
    }

    #[test]
    fn an_unknown_key_is_refused_naming_it_with_a_hint() {
        let e = parse(json!({ "denny": ["a.example"] })).unwrap_err();
        assert!(e.starts_with("error: [toolbox.chrome] has no key denny (did you mean `deny`?)"), "{e}");
        assert!(e.contains("takes only enabled, allow, deny and path"), "{e}");
        let e = parse(json!({ "enabled": true, "zzz": 1, "aaa": 2 })).unwrap_err();
        assert!(e.contains("aaa, zzz"), "every unknown key, in order: {e}");
        // an old row name is no key either
        assert!(parse(json!({ "FX_CHROME_DENY": "a.example" })).is_err());
    }

    #[test]
    fn a_section_that_is_not_a_table_is_refused() {
        for wrong in [json!(true), json!("on"), json!(["enabled"]), json!(1)] {
            let e = parse_chrome(Some(&wrong), TIER_MICROSPACE).unwrap_err();
            assert!(e.starts_with("error: [toolbox.chrome] must be a table in "), "{e}");
        }
    }

    #[test]
    fn a_tier_with_a_bad_section_does_not_load() {
        let table = match json!({ "format": "fx-microspace-config", "version": 2, "toolbox": { "chrome": { "enabled": "yes" } } }) {
            Value::Object(m) => m,
            _ => unreachable!(),
        };
        let e = Tier::new(TIER_MICROSPACE, PathBuf::from("config.toml"), table).unwrap_err();
        assert!(e.starts_with("error: [toolbox.chrome] enabled must be true or false in "), "{e}");
        let table = match json!({ "format": "fx-microspace-config", "version": 2, "toolbox": { "chrome": { "alow": [] } } }) {
            Value::Object(m) => m,
            _ => unreachable!(),
        };
        let e = Tier::new(TIER_LOCAL, PathBuf::from("config.local.toml"), table).unwrap_err();
        assert!(e.contains("alow (did you mean `allow`?)"), "{e}");
    }

    #[test]
    fn deny_is_the_union_of_every_level_and_a_level_cannot_remove_from_it() {
        let tiers = [
            tier(TIER_GLOBAL, json!({ "deny": ["a.example", "b.example"] })),
            tier(TIER_GLOBAL_LOCAL, json!({ "deny": ["c.example"] })),
            tier(TIER_MACROSPACE, json!({ "deny": ["b.example", "d.example"] })),
            tier(TIER_MICROSPACE, json!({ "deny": [] })),
            tier(TIER_LOCAL, json!({ "deny": ["e.example/admin"] })),
        ];
        let resolved = resolve(&tiers).unwrap();
        assert_eq!(resolved.deny, strings(&["a.example", "b.example", "c.example", "d.example", "e.example/admin"]));
        // a tier with no section changes nothing
        let with_gap = [tiers[0].clone(), bare(TIER_MICROSPACE), tiers[4].clone()];
        assert_eq!(resolve(&with_gap).unwrap().deny, strings(&["a.example", "b.example", "e.example/admin"]));
    }

    #[test]
    fn allow_is_the_union_of_every_level() {
        let tiers = [
            tier(TIER_GLOBAL, json!({ "allow": ["wikipedia.org"] })),
            tier(TIER_MACROSPACE, json!({ "allow": ["docs.rs", "wikipedia.org"] })),
            tier(TIER_MICROSPACE, json!({})),
            tier(TIER_LOCAL, json!({ "allow": ["github.com"] })),
        ];
        assert_eq!(resolve(&tiers).unwrap().allow, strings(&["wikipedia.org", "docs.rs", "github.com"]));
    }

    #[test]
    fn enabled_is_the_most_specific_levels_that_sets_it() {
        let on = |s| tier(s, json!({ "enabled": true }));
        let off = |s| tier(s, json!({ "enabled": false }));
        let silent = |s| tier(s, json!({ "allow": [] }));
        assert!(resolve(&[on(TIER_GLOBAL)]).unwrap().enabled);
        assert!(!resolve(&[off(TIER_GLOBAL)]).unwrap().enabled);
        // a more specific level turns it off, or on, over a less specific one
        assert!(!resolve(&[on(TIER_GLOBAL), off(TIER_MICROSPACE)]).unwrap().enabled);
        assert!(resolve(&[off(TIER_GLOBAL), on(TIER_MACROSPACE)]).unwrap().enabled);
        assert!(resolve(&[off(TIER_GLOBAL), off(TIER_MACROSPACE), on(TIER_LOCAL)]).unwrap().enabled);
        assert!(!resolve(&[on(TIER_GLOBAL), on(TIER_MACROSPACE), off(TIER_LOCAL)]).unwrap().enabled);
        // a level that does not say leaves the one below standing
        assert!(resolve(&[on(TIER_GLOBAL), silent(TIER_MICROSPACE), bare(TIER_LOCAL)]).unwrap().enabled);
        assert!(!resolve(&[off(TIER_GLOBAL), silent(TIER_MICROSPACE)]).unwrap().enabled);
    }

    #[test]
    fn a_bad_tier_fails_the_resolve_naming_its_file() {
        // built by hand, past Tier::new's check, as a caller holding a stale Tier might
        let table = match json!({ "toolbox": { "chrome": { "enabled": 3 } } }) {
            Value::Object(m) => m,
            _ => unreachable!(),
        };
        let bad = Tier { source: TIER_LOCAL.into(), path: PathBuf::from("config.local.toml"), table };
        let e = resolve(&[tier(TIER_GLOBAL, json!({ "enabled": true })), bad]).unwrap_err();
        assert!(e.starts_with("error: [toolbox.chrome] enabled must be true or false in ") && e.contains("config.local.toml"), "{e}");
    }

    #[test]
    fn the_env_rows_carry_the_resolved_value() {
        let config = ChromeConfig { enabled: true, allow: strings(&["docs.rs", "github.com"]), deny: strings(&["a.example", "b.example/x"]), path: None };
        assert_eq!(config.env_rows(), [(ENABLED_ENV, "true".to_string()), (ALLOW_ENV, "docs.rs,github.com".to_string()),
                                       (DENY_ENV, "a.example,b.example/x".to_string())]);
        // always all three, empty ones included: no stale row can stand in for a missing one
        assert_eq!(ChromeConfig::default().env_rows(), [("FX_CHROME_ENABLED", "false".to_string()), ("FX_CHROME_ALLOW", String::new()),
                                                         ("FX_CHROME_DENY", String::new())]);
        // the values split back into what they were, on commas or white space
        let rows = config.env_rows();
        let back: Vec<&str> = rows[2].1.split(|c: char| c == ',' || c.is_whitespace()).collect();
        assert_eq!(back, ["a.example", "b.example/x"]);
    }
}

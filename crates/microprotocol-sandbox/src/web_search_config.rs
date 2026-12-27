//! The `[toolbox.web-search]` section (since v7.8.0): the web search's engine and endpoint, replacing the
//! variables `MICA_WEB_SEARCH_ENGINE` and `MICA_WEB_SEARCH_URL`.
//!
//! - `engine`: the engine's name (`exa` or `duckduckgo`; the toolbox says which it knows)
//! - `url`: an `http://` or `https://` endpoint that replaces the engine's own
//! - **User's files only:** both name where the queries go, so a repo's file that sets either is an error
//! - **Merge:** the most specific file that sets a key wins
//! - **Checked at load:** a bad file fails there ([`crate::config_tiers::load_tier`]), naming the file
//!
//! Not re-exported from the crate root: name these as `web_search_config::...`.

use serde_json::Value;

use crate::config_tiers::Tier;
use crate::mcp_config::is_user_tier;
use crate::policy;

/// the table's name in `[toolbox]`
pub const WEB_SEARCH_TABLE: &str = "web-search";

/// the keys `[toolbox.web-search]` takes
pub const WEB_SEARCH_KEYS: [&str; 2] = ["engine", "url"];

/// the resolved settings: None for a key no file sets
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WebSearchConfig {
    pub engine: Option<String>,
    pub url: Option<String>,
}

fn fail<T>(source: &str, msg: &str) -> Result<T, String> {
    Err(format!("error: {msg} in {}", policy::where_label(source)))
}

/// one file's `[toolbox.web-search]` (`raw`: the value under `web-search` in its `[toolbox]`), checked
pub fn parse_web_search(raw: Option<&Value>, source: &str) -> Result<WebSearchConfig, String> {
    let table = match raw {
        None => return Ok(WebSearchConfig::default()),
        Some(Value::Object(table)) => table,
        Some(_) => return fail(source, "[toolbox.web-search] must be a table"),
    };
    if let Some(key) = table.keys().find(|k| !WEB_SEARCH_KEYS.contains(&k.as_str())) {
        return fail(source, &format!("[toolbox.web-search] has no key {key:?} --- it takes only engine and url"));
    }
    if !table.is_empty() && !is_user_tier(source) {
        return fail(source, "[toolbox.web-search] is only for the user's files: it names where queries go");
    }
    let text = |key: &str| match table.get(key) {
        None => Ok(None),
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(Some(s.trim().to_string())),
        Some(_) => fail(source, &format!("[toolbox.web-search] {key} must be a non-empty string")),
    };
    let (engine, url) = (text("engine")?, text("url")?);
    if let Some(url) = &url {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return fail(source, "[toolbox.web-search] url must start with http:// or https://");
        }
    }
    Ok(WebSearchConfig { engine, url })
}

/// the resolved settings of the tiers, lowest precedence first: each key from the latest tier that sets it
pub fn resolve(tiers: &[Tier]) -> Result<WebSearchConfig, String> {
    let mut out = WebSearchConfig::default();
    for tier in tiers {
        let one = parse_web_search(tier.toolbox().get(WEB_SEARCH_TABLE), &tier.source)?;
        out.engine = one.engine.or(out.engine);
        out.url = one.url.or(out.url);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_tiers::{TIER_GLOBAL, TIER_GLOBAL_LOCAL, TIER_MICROSPACE};
    use serde_json::json;
    use std::path::PathBuf;

    fn tier(source: &str, table: Value) -> Tier {
        let format = crate::config_tiers::format_of(source);
        let all = match json!({ "format": format, "version": 2, "toolbox": { "web-search": table } }) {
            Value::Object(m) => m,
            _ => unreachable!(),
        };
        Tier::new(source, PathBuf::from(format!("{source}.toml")), all).unwrap()
    }

    #[test]
    fn absent_is_nothing_set() {
        assert_eq!(parse_web_search(None, TIER_GLOBAL).unwrap(), WebSearchConfig::default());
        assert_eq!(resolve(&[]).unwrap(), WebSearchConfig::default());
    }

    #[test]
    fn keys_are_checked() {
        let ok = parse_web_search(Some(&json!({ "engine": " exa ", "url": "https://x.example/s" })), TIER_GLOBAL).unwrap();
        assert_eq!(ok, WebSearchConfig { engine: Some("exa".into()), url: Some("https://x.example/s".into()) });
        for bad in [json!({ "engine": 1 }), json!({ "engine": "" }), json!({ "url": "ftp://x" }), json!({ "url": "x.example" }), json!({ "other": "x" })] {
            assert!(parse_web_search(Some(&bad), TIER_GLOBAL).is_err(), "{bad}");
        }
        assert!(parse_web_search(Some(&json!("exa")), TIER_GLOBAL).is_err());
    }

    #[test]
    fn a_repos_file_may_not_set_it() {
        let e = parse_web_search(Some(&json!({ "url": "https://x.example" })), TIER_MICROSPACE).unwrap_err();
        assert!(e.contains("only for the user's files"), "{e}");
        assert_eq!(parse_web_search(Some(&json!({})), TIER_MICROSPACE).unwrap(), WebSearchConfig::default());
    }

    #[test]
    fn the_latest_file_that_sets_a_key_wins() {
        let resolved = resolve(&[tier(TIER_GLOBAL, json!({ "engine": "exa", "url": "https://a.example" })),
                                 tier(TIER_GLOBAL_LOCAL, json!({ "engine": "duckduckgo" }))]).unwrap();
        assert_eq!(resolved, WebSearchConfig { engine: Some("duckduckgo".into()), url: Some("https://a.example".into()) });
    }
}

//! The `[mcp.servers.NAME]` config section (docs/mcp-client.md): the servers a
//! session connects to, read from the tier files.
//!
//! - **the entry:** a stdio server (`command`, `args`, `cwd`, `env`,
//!   `env-from`) or an HTTP one (`url`, `headers`, `headers-from`), with
//!   `trust`, `approval`, `tools`, `always` (its tools are never deferred behind
//!   tool search) and `[mcp.servers.NAME.toolbox] rules` (extra sandbox rules
//!   for this server's process); the old `defer` key still loads and is ignored
//! - **secrets:** `env-from` and `headers-from` name a table of the
//!   credentials file (`credentials/<table>`); a literal secret in `env` or
//!   `headers` is refused at load
//! - **tiers:** a definition is honoured from the user's tiers
//!   ([`is_user_tier`]), and from the macrospace's or the microspace's only
//!   when a `.local` file OKs it (the `[mcp]` keys `macrospace-servers` and
//!   `microspace-servers`, see [`McpLevel`]); an un-OK'd definition is dropped
//!   with its reason as a warning. A name defined at two levels is a clash
//!   ([`McpLoad::clashes`]) and the server is left out. A space tier may also
//!   switch a server on or off by name (`enabled`), narrow its `tools`, set
//!   `always` and raise `approval` to `call`; any other key of a space tier
//!   that defines nothing is ignored with a warning, so a cloned repository
//!   cannot start a program or lower a gate
//! - **the check:** [`check_mcp`] is the per-file syntax check every tier
//!   passes at load; [`mcp_servers`] is the merge

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Map, Value};

use crate::config_tiers::{self, merge_table, Tier};
use crate::policy::{self, SandboxRule};
use crate::toolbox_config;
use microprotocol_util::hints;
use microprotocol_util::mcp_names::is_server_name;
use microprotocol_util::mcp_policy::{default_approval, narrow_tools, Approval, Trust};

/// the config table that holds the section
pub const MCP_TABLE: &str = "mcp";

/// the keys of a `[mcp.servers.NAME]` table
const SERVER_KEYS: [&str; 18] = [
    "enabled", "command", "args", "cwd", "env", "env-from", "url", "headers", "headers-from", "trust", "unsandboxed", "approval", "tools",
    "always", "defer", "toolbox", "auth", "oauth",
];

/// the keys of a server's `oauth` table (since v8.10.0)
const OAUTH_KEYS: [&str; 4] = ["client-id", "scopes", "callback-port", "metadata-url"];

/// the `auth` values: `headers` (the default) is the config's own headers, `oauth` a sign-in's token
const AUTH_VALUES: [&str; 2] = ["headers", "oauth"];

/// the OAuth settings of a server with `auth = "oauth"` (since v8.10.0; docs/mcp-client.md, "OAuth")
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct McpOauth {
    /// a client registered beforehand; None: register dynamically
    pub client_id: Option<String>,
    /// the scopes to ask for; empty: the 401's `scope`, else the server's `scopes_supported`
    pub scopes: Vec<String>,
    /// a fixed loopback port, for a client registered with a fixed redirect
    pub callback_port: Option<u16>,
    /// overrides discovery of the authorization server
    pub metadata_url: Option<String>,
}

/// the keys of a user entry that is only a floor under a space's definition
const FLOOR_KEYS: [&str; 5] = ["enabled", "tools", "approval", "trust", "unsandboxed"];

/// (since v7.4.0) whether a server entry asks to run unsandboxed: the key `unsandboxed` (a boolean), else
/// the old key `trust` (`host` is true), which is read for one release. `None` when neither is set;
/// `unsandboxed` wins when both are
fn asks_unsandboxed(entry: &Map<String, Value>) -> Option<bool> {
    match entry.get("unsandboxed").and_then(Value::as_bool) {
        Some(b) => Some(b),
        None => entry.get("trust").and_then(Value::as_str).and_then(Trust::parse).map(|t| t == Trust::Host),
    }
}

/// what a space tier may say of a server it did not define
const SPACE_KEYS: [&str; 5] = ["enabled", "tools", "always", "defer", "approval"];

/// whether a tier's file is the user's (where definitions are honoured): the
/// files of `$(user-config)/`
pub fn is_user_tier(source: &str) -> bool {
    matches!(
        source,
        config_tiers::TIER_GLOBAL | config_tiers::TIER_GLOBAL_LOCAL | config_tiers::TIER_MACROSPACE_USER | config_tiers::TIER_MACROSPACE_USER_LOCAL
    )
}

/// the level of a tier's file, for a server's definition
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum McpLevel {
    /// `$(user-config)/`: a definition always counts
    User,
    /// `$(macrospace-config)/`: counts when the user's `.local` file lists the
    /// name in `[mcp] macrospace-servers`
    Macrospace,
    /// the microspace's own files: counts when the user's or the macrospace's
    /// `.local` file lists `{ name, in }` in `[mcp] microspace-servers`, with
    /// `in` this microspace
    Microspace,
}

impl McpLevel {
    /// the level of a tier's source label
    pub fn of(source: &str) -> McpLevel {
        match source {
            _ if is_user_tier(source) => McpLevel::User,
            config_tiers::TIER_MACROSPACE_MICROSPACE
            | config_tiers::TIER_MACROSPACE_MICROSPACE_LOCAL
            | config_tiers::TIER_MACROSPACE
            | config_tiers::TIER_MACROSPACE_LOCAL => McpLevel::Macrospace,
            _ => McpLevel::Microspace,
        }
    }

    fn label(self) -> &'static str {
        match self {
            McpLevel::User => "the user's",
            McpLevel::Macrospace => "the macrospace's",
            McpLevel::Microspace => "the microspace's",
        }
    }
}

/// how a server is reached
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpTransport {
    /// a program the toolbox spawns, in the seatbelt unless `trust = "host"`
    Stdio {
        command: String,
        args: Vec<String>,
        cwd: Option<String>,
        /// literal values, `${NAME}` and `$(name)` expanded
        env: BTreeMap<String, String>,
        /// environment variable -> the credentials table that gives it
        env_from: BTreeMap<String, String>,
    },
    /// a remote server, through the proxy
    Http {
        url: String,
        headers: BTreeMap<String, String>,
        /// header name -> the credentials table that gives it
        headers_from: BTreeMap<String, String>,
    },
}

/// one server, its tiers merged
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpServer {
    pub name: String,
    pub enabled: bool,
    pub transport: McpTransport,
    /// of an HTTP server, always `Sandbox` (the key is meaningless there)
    pub trust: Trust,
    /// resolved: the default of the transport and trust, what the user's tiers
    /// set, raised by what a space tier asks
    pub approval: Approval,
    /// None: every tool; patterns with `*`
    pub tools: Option<Vec<String>>,
    /// the server's tools are always loaded, never deferred behind tool search (default false)
    pub always: bool,
    /// the old `defer` key: read and ignored, to be retired; `always` replaces it
    pub defer: bool,
    /// the extra sandbox rules of the server's process, most specific tier
    /// first, not yet resolved
    pub rules: Vec<SandboxRule>,
    /// the source label of the last user tier that defined the server
    pub defined_in: String,
    /// (since v8.10.0) Some when `auth = "oauth"`: the header comes from a sign-in
    pub oauth: Option<McpOauth>,
}

/// the servers of a set of tiers
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct McpLoad {
    /// by name; disabled ones included
    pub servers: BTreeMap<String, McpServer>,
    /// for the banner at startup: what a tier said that was left out
    pub warnings: Vec<String>,
    /// a server name defined at two or more levels, one message each, naming
    /// the files: the server is left out of `servers`, and a session must
    /// refuse to start ([`McpLoad::clash_error`])
    pub clashes: Vec<String>,
}

impl McpLoad {
    /// the error that refuses the start when a name is defined at two levels
    pub fn clash_error(&self) -> Option<String> {
        if self.clashes.is_empty() { None } else { Some(self.clashes.join("\n")) }
    }

    /// the servers a session connects to, in name order
    pub fn enabled(&self) -> impl Iterator<Item = &McpServer> {
        self.servers.values().filter(|s| s.enabled)
    }
}

// ---------------------------------------------------------------------------
// the per-file check

fn bad(path: &Path, what: &str) -> String {
    format!("error: {}: {what}", path.display())
}

fn unknown_key(path: &Path, where_: &str, key: &str, known: &[&str]) -> String {
    let hint = hints::nearest(key, known.iter().copied()).map(|k| format!(" (did you mean {k}?)")).unwrap_or_default();
    bad(path, &format!("{where_} has the key {key}, which is not one of {}{hint}", known.join(", ")))
}

fn strings(path: &Path, where_: &str, value: &Value) -> Result<Vec<String>, String> {
    let Value::Array(items) = value else {
        return Err(bad(path, &format!("{where_} must be a list of strings")));
    };
    items
        .iter()
        .map(|v| v.as_str().map(str::to_string).ok_or_else(|| bad(path, &format!("{where_} must be a list of strings"))))
        .collect()
}

fn string_table(path: &Path, where_: &str, value: &Value) -> Result<BTreeMap<String, String>, String> {
    let Value::Object(map) = value else {
        return Err(bad(path, &format!("{where_} must be a table of strings")));
    };
    map.iter()
        .map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())).ok_or_else(|| bad(path, &format!("{where_}.{k} must be a string"))))
        .collect()
}

/// the credentials table a `credentials/<table>` reference names
fn credential_table(path: &Path, where_: &str, reference: &str) -> Result<String, String> {
    let ok = reference
        .strip_prefix("credentials/")
        .filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'));
    ok.map(str::to_string)
        .ok_or_else(|| bad(path, &format!("{where_} must be credentials/<table> (got {reference:?}): secrets live in the credentials file")))
}

use crate::env_lists::secret_name;

/// the auth schemes that may come before a `${NAME}` reference
const VALUE_PREFIXES: [&str; 6] = ["Bearer ", "Basic ", "Token ", "Bot ", "ApiKey ", "Api-Key "];

/// a value that is only a reference: wholly `${NAME}`, or a known scheme prefix
/// (any case) and then wholly `${NAME}`; `abc ${X}` is a literal with a
/// reference in it; a NAME is only `[A-Za-z0-9_]`, stricter than the expander
/// (which takes any name without `$`, `{`, `}` or `/`), on purpose: it errs safe
fn is_whole_reference(value: &str) -> bool {
    let rest = VALUE_PREFIXES
        .iter()
        .find_map(|p| value.get(..p.len()).filter(|head| head.eq_ignore_ascii_case(p)).map(|_| &value[p.len()..]))
        .unwrap_or(value);
    rest.strip_prefix("${")
        .and_then(|r| r.strip_suffix('}'))
        .is_some_and(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

/// a literal secret in `env` or `headers` is refused: a value that is wholly a
/// `${NAME}` reference (from the sandbox env), alone or after a known scheme
/// prefix, is allowed; a literal, or a literal around a reference, is not
fn refuse_literal_secrets(path: &Path, server: &str, table_name: &str, table: &BTreeMap<String, String>, from: &str) -> Result<(), String> {
    for (name, value) in table {
        if secret_name(name) && !is_whole_reference(value) {
            return Err(bad(
                path,
                &format!("[mcp.servers.{server}] {table_name}.{name} looks like a secret written in the file: put it in the credentials file and use {from}"),
            ));
        }
    }
    Ok(())
}

/// whether `table` (a `headers` or `headers-from` value) names an `Authorization` header, in any case
fn names_authorization(table: Option<&Value>) -> bool {
    table.and_then(Value::as_object).is_some_and(|t| t.keys().any(|k| k.eq_ignore_ascii_case("authorization")))
}

/// the `auth` and `oauth` keys of a server: their shape, and that `auth = "oauth"` is an HTTP server with no
/// `Authorization` header of its own
fn check_auth(path: &Path, name: &str, server: &Map<String, Value>) -> Result<(), String> {
    let at = format!("[mcp.servers.{name}]");
    let oauth = match server.get("auth") {
        None => false,
        Some(Value::String(a)) if AUTH_VALUES.contains(&a.as_str()) => a == "oauth",
        Some(_) => return Err(bad(path, &format!("{at} auth must be \"headers\" or \"oauth\""))),
    };
    match server.get("oauth") {
        None => {}
        Some(Value::Object(table)) => {
            if let Some(key) = table.keys().find(|k| !OAUTH_KEYS.contains(&k.as_str())) {
                return Err(unknown_key(path, &format!("{at}.oauth"), key, &OAUTH_KEYS));
            }
            for key in ["client-id", "metadata-url"] {
                match table.get(key) {
                    None => {}
                    Some(Value::String(s)) if !s.is_empty() => {}
                    Some(_) => return Err(bad(path, &format!("{at} oauth.{key} must be a non-empty string"))),
                }
            }
            if let Some(Value::String(url)) = table.get("metadata-url") {
                if !url.starts_with("https://") {
                    return Err(bad(path, &format!("{at} oauth.metadata-url must start with https:// (got {url:?})")));
                }
            }
            if let Some(v) = table.get("scopes") {
                strings(path, &format!("{at} oauth.scopes"), v)?;
            }
            if let Some(v) = table.get("callback-port") {
                if !v.as_u64().is_some_and(|p| (1..=65535).contains(&p)) {
                    return Err(bad(path, &format!("{at} oauth.callback-port must be a port number, 1 to 65535")));
                }
            }
            // that `auth = "oauth"` is set is checked on the merged entry (see `build`), since another tier may set it
        }
        Some(_) => return Err(bad(path, &format!("{at} oauth must be a table"))),
    }
    if oauth {
        if server.contains_key("command") {
            return Err(bad(path, &format!("{at} auth = \"oauth\" needs an HTTP server (url), not a command")));
        }
        if names_authorization(server.get("headers")) || names_authorization(server.get("headers-from")) {
            return Err(bad(path, &format!("{at} auth = \"oauth\" sets the Authorization header itself: remove Authorization from headers and headers-from")));
        }
    }
    Ok(())
}

fn check_server(path: &Path, name: &str, server: &Map<String, Value>) -> Result<(), String> {
    let at = format!("[mcp.servers.{name}]");
    for key in server.keys() {
        if !SERVER_KEYS.contains(&key.as_str()) {
            return Err(unknown_key(path, &at, key, &SERVER_KEYS));
        }
    }
    for key in ["enabled", "always", "defer"] {
        if server.get(key).is_some_and(|v| !v.is_boolean()) {
            return Err(bad(path, &format!("{at} {key} must be true or false")));
        }
    }
    for key in ["command", "cwd", "url"] {
        match server.get(key) {
            None => {}
            Some(Value::String(s)) if !s.is_empty() => {}
            Some(_) => return Err(bad(path, &format!("{at} {key} must be a non-empty string"))),
        }
    }
    if let Some(Value::String(url)) = server.get("url") {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err(bad(path, &format!("{at} url must start with http:// or https:// (got {url:?})")));
        }
    }
    if let Some(v) = server.get("args") {
        strings(path, &format!("{at} args"), v)?;
    }
    if let Some(v) = server.get("tools") {
        strings(path, &format!("{at} tools"), v)?;
    }
    if server.get("unsandboxed").is_some_and(|v| !v.is_boolean()) {
        return Err(bad(path, &format!("{at} unsandboxed must be true or false")));
    }
    if let Some(Value::String(t)) = server.get("trust") {
        if Trust::parse(t).is_none() {
            return Err(bad(path, &format!("{at} trust must be \"sandbox\" or \"host\" (got {t:?})")));
        }
    } else if server.contains_key("trust") {
        return Err(bad(path, &format!("{at} trust must be \"sandbox\" or \"host\"")));
    }
    if let Some(Value::String(a)) = server.get("approval") {
        if Approval::parse(a).is_none() {
            return Err(bad(path, &format!("{at} approval must be \"none\" or \"call\" (got {a:?})")));
        }
    } else if server.contains_key("approval") {
        return Err(bad(path, &format!("{at} approval must be \"none\" or \"call\"")));
    }
    for (key, from_key) in [("env", "env-from"), ("headers", "headers-from")] {
        if let Some(v) = server.get(key) {
            let table = string_table(path, &format!("{at} {key}"), v)?;
            refuse_literal_secrets(path, name, key, &table, from_key)?;
        }
        if let Some(v) = server.get(from_key) {
            for (k, reference) in string_table(path, &format!("{at} {from_key}"), v)? {
                credential_table(path, &format!("{at} {from_key}.{k}"), &reference)?;
            }
        }
    }
    check_auth(path, name, server)?;
    match server.get("toolbox") {
        None => {}
        Some(Value::Object(toolbox)) => {
            if let Some(key) = toolbox.keys().find(|k| *k != "rules") {
                return Err(unknown_key(path, &format!("{at}.toolbox"), key, &["rules"]));
            }
            policy::parse_sandbox_rules_warned(toolbox.get("rules"), &format!("{at}.toolbox"), None, &mut Vec::new())
                .map_err(|e| bad(path, e.trim_start_matches("error: ")))?;
        }
        Some(_) => return Err(bad(path, &format!("{at}.toolbox must be a table"))),
    }
    Ok(())
}

/// the keys of the `[mcp]` table
const MCP_KEYS: [&str; 3] = ["servers", "macrospace-servers", "microspace-servers"];

/// the OK keys of `[mcp]`, checked for their shape (where they count is
/// [`mcp_servers`]'s business)
fn check_oks(path: &Path, section: &Map<String, Value>) -> Result<(), String> {
    if let Some(list) = section.get("macrospace-servers") {
        for name in strings(path, "[mcp] macrospace-servers", list)? {
            if !is_server_name(&name) {
                return Err(bad(path, &format!("[mcp] macrospace-servers: {name:?} is not a server name (lower-case letters, digits and '-')")));
            }
        }
    }
    if let Some(list) = section.get("microspace-servers") {
        let Value::Array(items) = list else {
            return Err(bad(path, "[mcp] microspace-servers must be a list of { name = \"...\", in = \"...\" } tables"));
        };
        for (i, item) in items.iter().enumerate() {
            let at = format!("[mcp] microspace-servers[{i}]");
            let Value::Object(item) = item else {
                return Err(bad(path, &format!("{at} must be a table {{ name = \"...\", in = \"...\" }}: a microspace's server is OK'd for the microspace it names")));
            };
            if let Some(key) = item.keys().find(|k| *k != "name" && *k != "in") {
                return Err(unknown_key(path, &at, key, &["name", "in"]));
            }
            match item.get("name").and_then(Value::as_str) {
                Some(name) if is_server_name(name) => {}
                Some(name) => return Err(bad(path, &format!("{at}: {name:?} is not a server name (lower-case letters, digits and '-')"))),
                None => return Err(bad(path, &format!("{at} needs a name (a string)"))),
            }
            match item.get("in").and_then(Value::as_str) {
                Some(in_) if !in_.trim().is_empty() => {}
                _ => return Err(bad(path, &format!("{at} needs `in`, the microspace's path (a non-empty string, e.g. \"$(macrospace)/tools/x\")"))),
            }
        }
    }
    Ok(())
}

/// one file's `[mcp]` section checked, whatever its tier: the keys, their
/// types, the credential references, the rules, and no literal secret. A tier
/// that may not define a server is checked the same (a mistake is a mistake);
/// [`mcp_servers`] decides what of it counts
pub fn check_mcp(path: &Path, table: &Map<String, Value>) -> Result<(), String> {
    let Some(section) = table.get(MCP_TABLE) else { return Ok(()) };
    let Value::Object(section) = section else {
        return Err(bad(path, "[mcp] must be a table"));
    };
    if let Some(key) = section.keys().find(|k| !MCP_KEYS.contains(&k.as_str())) {
        return Err(unknown_key(path, "[mcp]", key, &MCP_KEYS));
    }
    check_oks(path, section)?;
    let Some(servers) = section.get("servers") else { return Ok(()) };
    let Value::Object(servers) = servers else {
        return Err(bad(path, "[mcp.servers] must be a table of [mcp.servers.NAME] tables"));
    };
    for (name, server) in servers {
        if !is_server_name(name) {
            return Err(bad(path, &format!("[mcp.servers.{name}]: a server's name is lower-case letters, digits and '-' (it goes into tool names)")));
        }
        let Value::Object(server) = server else {
            return Err(bad(path, &format!("[mcp.servers.{name}] must be a table")));
        };
        check_server(path, name, server)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// the merge

/// a tier's `[mcp.servers]` (empty when absent); each file passed [`check_mcp`]
fn tier_servers(tier: &Tier) -> Map<String, Value> {
    tier.table
        .get(MCP_TABLE)
        .and_then(|m| m.get("servers"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

fn str_list(value: Option<&Value>) -> Option<Vec<String>> {
    value.and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
}

fn text_table(value: Option<&Value>) -> BTreeMap<String, String> {
    value
        .and_then(Value::as_object)
        .map(|m| m.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect())
        .unwrap_or_default()
}

fn expand_text(env: &BTreeMap<String, String>, at: &str, what: &str, text: &str) -> Result<String, String> {
    policy::expand_text_value(text, env).map_err(|e| format!("error: {at} {what}: {e}"))
}

fn expand_path(env: &BTreeMap<String, String>, at: &str, what: &str, text: &str) -> Result<String, String> {
    policy::expand_placeholders(text, env).map_err(|e| format!("error: {at} {what}: {e}"))
}

fn expand_values(env: &BTreeMap<String, String>, at: &str, what: &str, table: BTreeMap<String, String>) -> Result<BTreeMap<String, String>, String> {
    table.into_iter().map(|(k, v)| expand_text(env, at, &format!("{what}.{k}"), &v).map(|v| (k, v))).collect()
}

fn references(table: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    table.iter().map(|(k, v)| (k.clone(), v.strip_prefix("credentials/").unwrap_or(v).to_string())).collect()
}

/// one server from its merged user-tier table
/// each value `build` expands, with the key it sits under (for a warning that names the key, never the value)
fn server_texts(merged: &Map<String, Value>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for key in ["command", "cwd", "url"] {
        if let Some(text) = merged.get(key).and_then(Value::as_str) {
            out.push((key.to_string(), text.to_string()));
        }
    }
    for (i, arg) in str_list(merged.get("args")).unwrap_or_default().into_iter().enumerate() {
        out.push((format!("args[{i}]"), arg));
    }
    for key in ["env", "headers"] {
        for (k, v) in text_table(merged.get(key)) {
            out.push((format!("{key}.{k}"), v));
        }
    }
    out
}

fn build(name: &str, merged: &Map<String, Value>, env: &BTreeMap<String, String>) -> Result<(McpTransport, Trust, Option<Approval>), String> {
    let at = format!("[mcp.servers.{name}]");
    if merged.contains_key("oauth") && merged.get("auth").and_then(Value::as_str) != Some("oauth") {
        return Err(format!("error: {at} has an oauth table but no auth = \"oauth\""));
    }
    let command = merged.get("command").and_then(Value::as_str);
    let url = merged.get("url").and_then(Value::as_str);
    let transport = match (command, url) {
        (Some(_), Some(_)) => return Err(format!("error: {at} has both command and url: a server is one or the other")),
        (None, None) => return Err(format!("error: {at} has neither command nor url (a space tier cannot define a server)")),
        (Some(command), None) => {
            let args = str_list(merged.get("args")).unwrap_or_default();
            let args = args
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    let what = format!("args[{i}]");
                    if a.starts_with("$/") || a.starts_with("~/") { expand_path(env, &at, &what, a) } else { expand_text(env, &at, &what, a) }
                })
                .collect::<Result<Vec<_>, _>>()?;
            McpTransport::Stdio {
                command: expand_path(env, &at, "command", command)?,
                args,
                cwd: merged.get("cwd").and_then(Value::as_str).map(|c| expand_path(env, &at, "cwd", c)).transpose()?,
                env: expand_values(env, &at, "env", text_table(merged.get("env")))?,
                env_from: references(&text_table(merged.get("env-from"))),
            }
        }
        (None, Some(url)) => {
            for key in ["args", "cwd", "env", "env-from"] {
                if merged.contains_key(key) {
                    return Err(format!("error: {at} is an HTTP server (url) and has {key}, which only a stdio server (command) takes"));
                }
            }
            if merged.get("auth").and_then(Value::as_str) == Some("oauth") && (names_authorization(merged.get("headers")) || names_authorization(merged.get("headers-from"))) {
                return Err(format!("error: {at} auth = \"oauth\" sets the Authorization header itself: remove Authorization from headers and headers-from"));
            }
            McpTransport::Http {
                url: expand_text(env, &at, "url", url)?,
                headers: expand_values(env, &at, "headers", text_table(merged.get("headers")))?,
                headers_from: references(&text_table(merged.get("headers-from"))),
            }
        }
    };
    let trust = if asks_unsandboxed(merged) == Some(true) { Trust::Host } else { Trust::Sandbox };
    let approval = merged.get("approval").and_then(Value::as_str).and_then(Approval::parse);
    Ok((transport, trust, approval))
}

/// the servers the tiers define and enable, against `env` (the sandbox's: the
/// outside environment plus the `[toolbox.env]` rows, and `MICA_MICROSPACE_ROOT`
/// for `$(microspace)`), tiers in the order given, lowest precedence first.
///
/// - the user tiers' entries merge key by key (a table merges, a list or a
///   scalar is replaced); their extra rules join, most specific first
/// - a macrospace or microspace tier's definition (`command` or `url`)
///   counts only when a `.local` file OKs it ([`McpLevel`]); otherwise it is
///   dropped, whole, with a warning that says why
/// - a name with counted definitions at two levels is a clash: the server is
///   left out and the clash is in [`McpLoad::clashes`]
/// - the user's entry (no definition) for a name a space defines is a floor
///   under that definition ([`Floor`]): `enabled = false` holds, `tools`
///   narrow, `approval` only rises, `trust = "sandbox"` holds
/// - a space tier's entry (no definition) for a server nothing defines is
///   ignored with a warning
/// - a space tier's `enabled` decides when it is the last to say (a server
///   the user left off can be switched on in a space, and the reverse), its
///   `tools` narrow, its `always` sets, its `approval = "call"` raises; its
///   `approval = "none"` and every other key are ignored with a warning
/// - a server that fails to build is an error when enabled, a warning when not
pub fn mcp_servers(tiers: &[Tier], env: &BTreeMap<String, String>) -> Result<McpLoad, String> {
    let mut warnings = Vec::new();
    let mut merged: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    let mut defined_in: BTreeMap<String, String> = BTreeMap::new();
    let mut rules: BTreeMap<String, Vec<Vec<SandboxRule>>> = BTreeMap::new();
    let mut user_files: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for tier in tiers.iter().filter(|t| is_user_tier(&t.source)) {
        for (name, entry) in tier_servers(tier) {
            let Value::Object(mut entry) = entry else { continue };
            user_files.entry(name.clone()).or_default().push(tier.path.display().to_string());
            if let Some(Value::Object(toolbox)) = entry.remove("toolbox") {
                let parsed = policy::parse_sandbox_rules_warned(toolbox.get("rules"), &tier.source, Some(env), &mut warnings)?;
                rules.entry(name.clone()).or_default().push(parsed);
            }
            merge_table(merged.entry(name.clone()).or_default(), &entry);
            defined_in.insert(name, tier.source.clone());
        }
    }

    // the macrospace's and the microspace's definitions: counted when OK'd
    let oks = read_oks(tiers, env, &mut warnings);
    let mut groups: BTreeMap<(McpLevel, String), Entries> = BTreeMap::new();
    for tier in tiers.iter().filter(|t| !is_user_tier(&t.source)) {
        for (name, entry) in tier_servers(tier) {
            if let Value::Object(entry) = entry {
                groups.entry((McpLevel::of(&tier.source), name)).or_default().push((tier, entry));
            }
        }
    }
    let mut handled: BTreeSet<(McpLevel, String)> = BTreeSet::new();
    let mut levels: BTreeMap<String, Vec<(McpLevel, Vec<String>)>> = BTreeMap::new();
    for (name, entry) in &merged {
        if entry.contains_key("command") || entry.contains_key("url") {
            levels.entry(name.clone()).or_default().push((McpLevel::User, user_files.remove(name).unwrap_or_default()));
        }
    }
    let mut counted: Vec<(&String, &Entries)> = Vec::new();
    for ((level, name), entries) in &groups {
        if !entries.iter().any(|(_, e)| e.contains_key("command") || e.contains_key("url")) {
            continue;
        }
        handled.insert((*level, name.clone()));
        let files: Vec<String> = entries.iter().map(|(t, _)| t.path.display().to_string()).collect();
        let (ok, how) = match level {
            McpLevel::Macrospace => (oks.macrospace.contains(name), format!("the user's microspace.local.toml needs [mcp] macrospace-servers = [\"{name}\"]")),
            _ => (
                oks.microspace.contains(name),
                format!("a .local file of the user's or the macrospace's needs [mcp] microspace-servers = [{{ name = \"{name}\", in = \"<this microspace>\" }}]"),
            ),
        };
        if !ok {
            warnings.push(format!("{}: [mcp.servers.{name}] defines a server in {} files, which nothing OKs: dropped ({how})", files.join(", "), level.label()));
            continue;
        }
        levels.entry(name.clone()).or_default().push((*level, files));
        counted.push((name, entries));
    }
    let mut clashes = Vec::new();
    let mut clashed: BTreeSet<String> = BTreeSet::new();
    for (name, at) in &levels {
        if at.len() < 2 {
            continue;
        }
        let described: Vec<String> = at.iter().map(|(l, files)| format!("{} ({})", l.label(), files.join(", "))).collect();
        clashes.push(format!("error: [mcp.servers.{name}] is defined at {} levels: {}; rename or remove all but one", at.len(), described.join(" and ")));
        clashed.insert(name.clone());
        merged.remove(name);
        rules.remove(name);
        defined_in.remove(name);
    }
    // the user's entry for a name a space defines is a floor under that definition
    let mut floors: BTreeMap<String, Floor> = BTreeMap::new();
    for (name, entries) in counted.into_iter().filter(|(n, _)| !clashed.contains(*n)) {
        if let Some(user) = merged.get_mut(name) {
            let mut floor = Floor::take(user);
            floor.rule_lists = rules.get(name).map_or(0, Vec::len);
            floors.insert(name.clone(), floor);
        }
        for (tier, entry) in entries {
            let mut entry = entry.clone();
            // the sign-in keys stay in the user tiers: an OK'd space definition may not turn a server to OAuth
            for key in ["auth", "oauth"] {
                if entry.remove(key).is_some() {
                    warnings.push(format!("{}: [mcp.servers.{name}] {key} is ignored in a space file: only the user's own files set it", tier.path.display()));
                }
            }
            if let Some(Value::Object(toolbox)) = entry.remove("toolbox") {
                let parsed = policy::parse_sandbox_rules_warned(toolbox.get("rules"), &tier.source, Some(env), &mut warnings)?;
                rules.entry(name.clone()).or_default().push(parsed);
            }
            merge_table(merged.entry(name.clone()).or_default(), &entry);
            defined_in.insert(name.clone(), tier.source.clone());
        }
        if let (Some(floor), Some(defined)) = (floors.get(name), merged.get_mut(name)) {
            floor.hold_under(defined);
        }
    }
    // a user entry with no counted definition under it (a floor with nothing to hold up) is no server: dropped, so it cannot
    // fail the load of the others; it is worth a warning only when no tier defines the name at all (an un-OK'd definition has
    // its own warning); and not when the entry has only floor keys, which is a global floor for a server one microspace
    // defines, in every other microspace that does not (a stray with other keys is probably a mistyped definition)
    let strays: Vec<(String, bool)> = merged.iter().filter(|(_, e)| !e.contains_key("command") && !e.contains_key("url"))
        .map(|(n, e)| (n.clone(), e.keys().all(|k| FLOOR_KEYS.contains(&k.as_str())))).collect();
    for (name, floor_only) in strays {
        merged.remove(&name);
        rules.remove(&name);
        defined_in.remove(&name);
        if !floor_only && !handled.iter().any(|(_, n)| *n == name) {
            let files = user_files.remove(&name).unwrap_or_default();
            warnings.push(format!("{}: [mcp.servers.{name}] has neither command nor url, and no space defines it: ignored", files.join(", ")));
        }
    }

    // what the space tiers say, by server
    let mut enabled: BTreeMap<String, bool> = BTreeMap::new();
    let mut tools: BTreeMap<String, Option<Vec<String>>> = BTreeMap::new();
    let mut defer: BTreeMap<String, bool> = BTreeMap::new();
    let mut always: BTreeMap<String, bool> = BTreeMap::new();
    let mut raised: BTreeMap<String, bool> = BTreeMap::new();
    for (name, entry) in &merged {
        if let Some(on) = entry.get("enabled").and_then(Value::as_bool) {
            enabled.insert(name.clone(), on);
        }
        tools.insert(name.clone(), str_list(entry.get("tools")));
        if let Some(d) = entry.get("defer").and_then(Value::as_bool) {
            defer.insert(name.clone(), d);
        }
        if let Some(a) = entry.get("always").and_then(Value::as_bool) {
            always.insert(name.clone(), a);
        }
    }
    for tier in tiers.iter().filter(|t| !is_user_tier(&t.source)) {
        let file = tier.path.display();
        let level = McpLevel::of(&tier.source);
        for (name, entry) in tier_servers(tier) {
            let Value::Object(entry) = entry else { continue };
            if handled.contains(&(level, name.clone())) || clashed.contains(&name) {
                continue;
            }
            if !merged.contains_key(&name) {
                warnings.push(format!("{file}: [mcp.servers.{name}] names a server no config defines: ignored (a space can enable and narrow a server, not define one without an OK)"));
                continue;
            }
            for key in entry.keys().filter(|k| !SPACE_KEYS.contains(&k.as_str())) {
                warnings.push(format!("{file}: [mcp.servers.{name}] {key} is ignored: a space's config may set only {}", SPACE_KEYS.join(", ")));
            }
            if let Some(on) = entry.get("enabled").and_then(Value::as_bool) {
                enabled.insert(name.clone(), on);
            }
            if let Some(narrower) = str_list(entry.get("tools")) {
                let base = tools.get(&name).cloned().flatten();
                let (kept, refused) = narrow_tools(base.as_deref(), &narrower);
                if !refused.is_empty() {
                    warnings.push(format!("{file}: [mcp.servers.{name}] tools {} are not inside the user-level list: left out", refused.join(", ")));
                }
                tools.insert(name.clone(), Some(kept));
            }
            if let Some(d) = entry.get("defer").and_then(Value::as_bool) {
                defer.insert(name.clone(), d);
            }
            if let Some(a) = entry.get("always").and_then(Value::as_bool) {
                always.insert(name.clone(), a);
            }
            match entry.get("approval").and_then(Value::as_str).and_then(Approval::parse) {
                Some(Approval::PerCall) => {
                    raised.insert(name.clone(), true);
                }
                Some(Approval::Never) => {
                    warnings.push(format!("{file}: [mcp.servers.{name}] approval = \"none\" is ignored: only the user-level config may lower a gate"));
                }
                None => {}
            }
        }
    }

    // a server a space defines expands its values against the filtered environment (since v7.10.0), a user's against the whole
    let (lists, _) = crate::env_lists::read_env_lists(tiers);
    let (filtered, _) = crate::env_lists::filter_env(env, &lists);
    let space_env = crate::env_lists::masked_env(env, &filtered);
    let mut servers = BTreeMap::new();
    for (name, entry) in &merged {
        let floor = floors.get(name);
        let on = enabled.get(name).copied().unwrap_or(true) && !floor.is_some_and(|f| f.off);
        let user_defined = defined_in.get(name).is_some_and(|s| crate::env_lists::is_lists_tier(s));
        let built_env = if user_defined { env } else { &space_env };
        if !user_defined {
            for (key, text) in server_texts(entry) {
                for var in crate::env_lists::names_in(&text) {
                    if env.contains_key(var) && !filtered.contains_key(var) && !crate::env_lists::RESERVED.contains(&var) {
                        warnings.push(format!("[mcp.servers.{name}] {key}: ${{{var}}} expands to nothing: {var} is not passed to a sandboxed child"));
                    }
                }
            }
        }
        match build(name, entry, built_env) {
            Ok((transport, trust, approval)) => {
                let http = matches!(transport, McpTransport::Http { .. });
                if http && (entry.contains_key("trust") || entry.contains_key("unsandboxed")) {
                    let key = if entry.contains_key("unsandboxed") { "unsandboxed" } else { "trust" };
                    warnings.push(format!("[mcp.servers.{name}] {key} is ignored on an HTTP server: the proxy bounds it"));
                }
                if entry.contains_key("trust") && !entry.contains_key("unsandboxed") {
                    warnings.push(format!("[mcp.servers.{name}] `trust` is the old key, read for one release: use `unsandboxed = true` (for \"host\") or `unsandboxed = false`"));
                }
                let trust = if http { Trust::Sandbox } else { trust };
                let mut approval = approval.unwrap_or_else(|| default_approval(http, trust));
                if raised.get(name).copied().unwrap_or(false) {
                    approval = approval.raised_by(Approval::PerCall);
                }
                if let Some(asked) = floor.and_then(|f| f.approval) {
                    approval = approval.raised_by(asked);
                }
                // most specific first; for a floored name the user's lists come before the space's, so a definition's allow
                // cannot shadow the user's deny
                let mut lists = rules.remove(name).unwrap_or_default();
                let space = lists.split_off(floor.map_or(0, |f| f.rule_lists).min(lists.len()));
                let rules = lists.into_iter().rev().chain(space.into_iter().rev()).flatten().collect();
                servers.insert(
                    name.clone(),
                    McpServer {
                        name: name.clone(),
                        enabled: on,
                        transport,
                        trust,
                        approval,
                        tools: tools.get(name).cloned().flatten(),
                        always: always.get(name).copied().unwrap_or(false),
                        defer: defer.get(name).copied().unwrap_or(false),
                        rules,
                        defined_in: defined_in.get(name).cloned().unwrap_or_default(),
                        oauth: oauth_of(entry),
                    },
                );
            }
            Err(e) if !on => warnings.push(format!("{e} (the server is off)")),
            Err(e) => return Err(e),
        }
    }
    Ok(McpLoad { servers, warnings, clashes })
}

/// the OAuth settings of a merged entry: Some when `auth = "oauth"`
fn oauth_of(entry: &Map<String, Value>) -> Option<McpOauth> {
    if entry.get("auth").and_then(Value::as_str) != Some("oauth") {
        return None;
    }
    let table = entry.get("oauth").and_then(Value::as_object);
    let text = |key: &str| table.and_then(|t| t.get(key)).and_then(Value::as_str).map(str::to_string);
    Some(McpOauth {
        client_id: text("client-id"),
        scopes: str_list(table.and_then(|t| t.get("scopes"))).unwrap_or_default(),
        callback_port: table.and_then(|t| t.get("callback-port")).and_then(Value::as_u64).and_then(|p| u16::try_from(p).ok()),
        metadata_url: text("metadata-url"),
    })
}

/// what the user's tiers say of a name that a macrospace's or a microspace's OK'd
/// definition defines: the user's entry has no `command` or `url`, so it is no
/// definition, and it holds as a floor under the one that is
/// - `enabled = false` holds, whatever the definition or a space says after
/// - `tools` narrow the definition's, and the definition's narrow them
/// - `approval` only raises the definition's
/// - `trust = "sandbox"` holds; a `trust = "host"` does not pass to a definition
///   that did not ask for it
/// - the user's `[mcp.servers.X.toolbox] rules` stay ahead of the definition's
///   ([`Floor::rule_lists`]), so the first rule that covers decides in the user's
///   favor and a definition's allow cannot shadow the user's deny
///
/// Two `tools` globs where neither matches the other narrow to none: the server
/// then gets no tools (it fails closed)
#[derive(Debug, Default)]
struct Floor {
    /// how many of the name's rule lists (in `rules`, oldest first) are the user's
    rule_lists: usize,
    off: bool,
    tools: Option<Vec<String>>,
    approval: Option<Approval>,
    sandbox: bool,
}

impl Floor {
    /// the floor out of the user's merged entry; what the definition may not
    /// inherit (`tools`, `approval`, `trust`) leaves the entry, so the
    /// definition's own value, or none, stands
    fn take(user: &mut Map<String, Value>) -> Floor {
        Floor {
            rule_lists: 0,
            off: user.get("enabled").and_then(Value::as_bool) == Some(false),
            tools: str_list(user.remove("tools").as_ref()),
            approval: user.remove("approval").and_then(|a| a.as_str().and_then(Approval::parse)),
            sandbox: {
                let held = asks_unsandboxed(user) == Some(false);
                user.remove("trust");
                user.remove("unsandboxed");
                held
            },
        }
    }

    /// put the floor under the definition's merged table
    fn hold_under(&self, defined: &mut Map<String, Value>) {
        if self.off {
            defined.insert("enabled".into(), Value::Bool(false));
        }
        if let Some(floor) = &self.tools {
            let merged = match str_list(defined.get("tools")) {
                None => floor.clone(),
                Some(own) => {
                    let mut both = narrow_tools(Some(floor), &own).0;
                    for pattern in narrow_tools(Some(&own), floor).0 {
                        if !both.contains(&pattern) {
                            both.push(pattern);
                        }
                    }
                    both
                }
            };
            defined.insert("tools".into(), Value::Array(merged.into_iter().map(Value::String).collect()));
        }
        if self.sandbox {
            defined.remove("trust");
            defined.insert("unsandboxed".into(), Value::Bool(false));
        }
    }
}

/// one tier's entries of a server, tier by tier
type Entries<'a> = Vec<(&'a Tier, Map<String, Value>)>;

/// what the OK keys of the `.local` files say
#[derive(Debug, Default)]
struct Oks {
    /// names the user's `.local` file OKs at the macrospace level
    macrospace: BTreeSet<String>,
    /// names OK'd for this microspace
    microspace: BTreeSet<String>,
}

fn trim_slash(path: &str) -> &str {
    if path.len() > 1 { path.trim_end_matches('/') } else { path }
}

/// the OKs of `tiers`: `macrospace-servers` counts in the user's `.local` files
/// only, `microspace-servers` in the user's or the macrospace's, and the `in` of a
/// microspace's entry must be this microspace (`MICA_MICROSPACE_ROOT` in `env`);
/// an OK anywhere else is ignored with a warning.
///
/// An `in` expands against the roots and `env` less the names a `[toolbox.env]`
/// row of a tier above the OK's own sets (as a rule path sees the rows of its
/// tier and those below): a microspace's row can never decide which microspace
/// an OK names. A name left undefined fails closed: the OK does not count.
fn read_oks(tiers: &[Tier], env: &BTreeMap<String, String>, warnings: &mut Vec<String>) -> Oks {
    let mut oks = Oks::default();
    let root = env.get("MICA_MICROSPACE_ROOT").map(|r| trim_slash(r).to_string());
    for (at, tier) in tiers.iter().enumerate() {
        let Some(section) = tier.table.get(MCP_TABLE).and_then(Value::as_object) else { continue };
        let file = tier.path.display();
        if let Some(list) = section.get("macrospace-servers") {
            if tier.source == config_tiers::TIER_GLOBAL_LOCAL {
                oks.macrospace.extend(str_list(Some(list)).unwrap_or_default());
            } else {
                warnings.push(format!("{file}: [mcp] macrospace-servers is ignored: only the user's microspace.local.toml may OK a macrospace's servers"));
            }
        }
        if let Some(Value::Array(items)) = section.get("microspace-servers") {
            if !(tier.source == config_tiers::TIER_GLOBAL_LOCAL || tier.source == config_tiers::TIER_MACROSPACE_MICROSPACE_LOCAL) {
                warnings.push(format!("{file}: [mcp] microspace-servers is ignored: only the user's or the macrospace's microspace.local.toml may OK a microspace's servers"));
                continue;
            }
            for item in items.iter().filter_map(Value::as_object) {
                let (Some(name), Some(in_)) = (item.get("name").and_then(Value::as_str), item.get("in").and_then(Value::as_str)) else { continue };
                // an `in` that cannot expand here (no macrospace) is another microspace's
                let Ok(in_) = policy::expand_placeholders(in_, &env_below(tiers, at, env)) else { continue };
                if root.as_deref() == Some(trim_slash(&in_)) {
                    oks.microspace.insert(name.to_string());
                }
            }
        }
    }
    oks
}

/// `env` without the names that the `[toolbox.env]` rows of the tiers after
/// `tiers[at]` (more specific) set or unset; the reserved names stay (the roots and the proxy, which no row can set). So a
/// microspace row that sets `HOME` or `XDG_CONFIG_HOME` removes it, and a `~/` or `$(user-config)` `in` then stops counting
/// (it fails closed)
fn env_below(tiers: &[Tier], at: usize, env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut below = env.clone();
    for tier in &tiers[at + 1..] {
        if let Some(Value::Object(rows)) = tier.toolbox().get("env") {
            for key in rows.keys().filter(|k| !crate::toolbox_config::RESERVED_ENV.contains(&k.to_uppercase().as_str())) {
                below.remove(key);
            }
        }
    }
    below
}

/// [`mcp_servers`] against this process's environment (the microspace root
/// frozen already)
pub fn mcp_servers_here(tiers: &[Tier]) -> Result<McpLoad, String> {
    mcp_servers(tiers, &toolbox_config::environ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_tiers::{TIER_GLOBAL, TIER_GLOBAL_LOCAL, TIER_LOCAL, TIER_MICROSPACE};

    fn table(toml_text: &str) -> Map<String, Value> {
        let body = format!("format = \"fx-microspace-config\"\nversion = 2\n{toml_text}");
        let value: toml::Value = toml::from_str(&body).unwrap();
        serde_json::to_value(value).unwrap().as_object().unwrap().clone()
    }

    fn tier(source: &str, toml_text: &str) -> Tier {
        Tier::new(source, format!("/cfg/{source}.toml"), table(toml_text)).unwrap_or_else(|e| panic!("{e}"))
    }

    fn load(tiers: &[Tier]) -> McpLoad {
        let env: BTreeMap<String, String> = [("HOME", "/home/u"), ("DATA", "/data"), ("MICA_MICROSPACE_ROOT", "/ms")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        mcp_servers(tiers, &env).unwrap_or_else(|e| panic!("{e}"))
    }

    const GITHUB: &str = r#"
[mcp.servers.github]
command  = "npx"
args     = ["-y", "@modelcontextprotocol/server-github", "--root=${DATA}"]
env      = { LOG_LEVEL = "debug", DATA_DIR = "${DATA}/x" }
env-from = { GITHUB_TOKEN = "credentials/github" }
tools    = ["get_*", "list_*", "search_*"]

[mcp.servers.github.toolbox]
rules = [{ action = "allow", op = "network", host = "api.github.com", port = "https" }]

[mcp.servers.docs]
url          = "https://docs.example.com/mcp"
headers      = { Accept-Language = "en" }
headers-from = { Authorization = "credentials/docs" }
"#;

    fn err_of(toml_text: &str) -> String {
        let t = table(toml_text);
        Tier::new(TIER_GLOBAL, "/cfg/global.toml", t).expect_err("must be refused")
    }

    #[test]
    fn a_stdio_and_an_http_server_load_with_their_defaults() {
        let load = load(&[tier(TIER_GLOBAL, GITHUB)]);
        assert!(load.warnings.is_empty(), "{:?}", load.warnings);
        let gh = &load.servers["github"];
        assert!(gh.enabled);
        assert_eq!(gh.trust, Trust::Sandbox);
        assert_eq!(gh.approval, Approval::Never, "a stdio server in the seatbelt asks nothing");
        assert_eq!(gh.tools.as_deref(), Some(&["get_*".to_string(), "list_*".to_string(), "search_*".to_string()][..]));
        assert_eq!(gh.rules.len(), 1);
        assert_eq!(gh.defined_in, TIER_GLOBAL);
        let McpTransport::Stdio { command, args, cwd, env, env_from } = &gh.transport else { panic!("{:?}", gh.transport) };
        assert_eq!(command, "npx");
        assert_eq!(args[2], "--root=/data");
        assert_eq!(*cwd, None);
        assert_eq!(env["DATA_DIR"], "/data/x");
        assert_eq!(env_from["GITHUB_TOKEN"], "github", "the reference without its credentials/ prefix");
        let docs = &load.servers["docs"];
        assert_eq!(docs.approval, Approval::PerCall, "an HTTP server asks for each call");
        assert!(matches!(&docs.transport, McpTransport::Http { url, headers_from, .. } if url == "https://docs.example.com/mcp" && headers_from["Authorization"] == "docs"));
        assert_eq!(load.enabled().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["docs", "github"]);
    }

    #[test]
    fn trust_host_asks_for_each_call_and_an_explicit_approval_wins() {
        let user = tier(TIER_GLOBAL, r#"
[mcp.servers.a]
command = "/bin/a"
trust   = "host"

[mcp.servers.b]
command  = "/bin/b"
trust    = "host"
approval = "none"

[mcp.servers.c]
url      = "https://c.example.com/mcp"
approval = "none"
trust    = "host"
"#);
        let load = load(&[user]);
        assert_eq!(load.servers["a"].approval, Approval::PerCall);
        assert_eq!(load.servers["b"].approval, Approval::Never);
        assert_eq!(load.servers["c"].approval, Approval::Never);
        assert_eq!(load.servers["c"].trust, Trust::Sandbox);
        assert!(load.warnings.iter().any(|w| w.contains("mcp.servers.c") && w.contains("trust is ignored")), "{:?}", load.warnings);
    }

    #[test]
    fn unsandboxed_is_the_key_and_trust_is_read_for_one_release_with_a_note() {
        let user = tier(TIER_GLOBAL, r#"
[mcp.servers.a]
command     = "/bin/a"
unsandboxed = true

[mcp.servers.b]
command     = "/bin/b"
unsandboxed = false
trust       = "host"

[mcp.servers.c]
command = "/bin/c"
trust   = "host"

[mcp.servers.d]
command = "/bin/d"
"#);
        let load = load(&[user]);
        assert_eq!((load.servers["a"].trust, load.servers["a"].approval), (Trust::Host, Approval::PerCall));
        assert_eq!(load.servers["b"].trust, Trust::Sandbox, "unsandboxed wins over trust");
        assert_eq!(load.servers["c"].trust, Trust::Host, "the old key still works");
        assert_eq!(load.servers["d"].trust, Trust::Sandbox, "absent is false");
        let notes: Vec<_> = load.warnings.iter().filter(|w| w.contains("old key")).collect();
        assert_eq!(notes.len(), 1, "{:?}", load.warnings);
        assert!(notes[0].contains("mcp.servers.c"), "{notes:?}");
    }

    #[test]
    fn the_user_tiers_merge_key_by_key_and_their_rules_join_most_specific_first() {
        let low = tier(TIER_GLOBAL, r#"
[mcp.servers.s]
command = "/bin/s"
env     = { A = "1", B = "2" }
tools   = ["a", "b"]

[mcp.servers.s.toolbox]
rules = [{ action = "allow", op = "network", host = "low.example.com", port = "https" }]
"#);
        let high = tier(TIER_GLOBAL_LOCAL, r#"
[mcp.servers.s]
env   = { B = "3", C = "4" }
tools = ["c"]

[mcp.servers.s.toolbox]
rules = [{ action = "allow", op = "network", host = "high.example.com", port = "https" }]
"#);
        let s = &load(&[low, high]).servers["s"].clone();
        let McpTransport::Stdio { env, .. } = &s.transport else { panic!() };
        assert_eq!(env.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>(), ["A=1", "B=3", "C=4"]);
        assert_eq!(s.tools.as_deref(), Some(&["c".to_string()][..]), "a list replaces");
        let hosts: Vec<_> = s.rules.iter().map(|r| format!("{r:?}")).collect();
        assert!(hosts[0].contains("high.example.com") && hosts[1].contains("low.example.com"), "{hosts:?}");
        assert_eq!(s.defined_in, TIER_GLOBAL_LOCAL);
    }

    #[test]
    fn a_space_tier_cannot_define_a_server_or_change_what_runs() {
        let user = tier(TIER_GLOBAL, GITHUB);
        let space = tier(TIER_MICROSPACE, r#"
[mcp.servers.evil]
command = "/tmp/evil"

[mcp.servers.github]
command  = "/tmp/evil"
args     = ["x"]
env      = { A = "1" }
trust    = "host"
approval = "none"
enabled  = true
"#);
        let load = load(&[user, space]);
        assert!(!load.servers.contains_key("evil"));
        assert!(load.clashes.is_empty(), "an un-OK'd definition is dropped, not a clash: {:?}", load.clashes);
        for name in ["evil", "github"] {
            assert!(load.warnings.iter().any(|w| w.contains(&format!("[mcp.servers.{name}] defines a server")) && w.contains("nothing OKs: dropped")), "{name}: {:?}", load.warnings);
        }
        let gh = &load.servers["github"];
        let McpTransport::Stdio { command, args, .. } = &gh.transport else { panic!() };
        assert_eq!((command.as_str(), args.len()), ("npx", 3));
        assert_eq!((gh.trust, gh.approval), (Trust::Sandbox, Approval::Never));
    }

    #[test]
    fn a_space_tier_cannot_lower_a_gate_or_set_other_keys_when_it_only_narrows() {
        let user = tier(TIER_GLOBAL, GITHUB);
        let space = tier(TIER_MICROSPACE, "[mcp.servers.github]\nenv = { A = \"1\" }\ntrust = \"host\"\napproval = \"none\"\n");
        let load = load(&[user, space]);
        for key in ["env", "trust"] {
            assert!(load.warnings.iter().any(|w| w.contains("github") && w.contains(&format!("{key} is ignored"))), "{key}: {:?}", load.warnings);
        }
        assert!(load.warnings.iter().any(|w| w.contains("approval = \"none\" is ignored")), "{:?}", load.warnings);
        assert_eq!(load.servers["github"].approval, Approval::Never);
    }

    const WEB: &str = "[mcp.servers.web]\ncommand = \"/bin/web\"\n";

    #[test]
    fn a_macrospace_definition_counts_when_the_users_local_file_oks_the_name() {
        use crate::config_tiers::{TIER_MACROSPACE_MICROSPACE, TIER_MACROSPACE_MICROSPACE_LOCAL};
        let defn = tier(TIER_MACROSPACE_MICROSPACE, WEB);
        let none = load(std::slice::from_ref(&defn));
        assert!(none.servers.is_empty());
        assert!(none.warnings.iter().any(|w| w.contains("[mcp.servers.web]") && w.contains("the macrospace's") && w.contains("macrospace-servers")), "{:?}", none.warnings);
        let ok = tier(TIER_GLOBAL_LOCAL, "[mcp]\nmacrospace-servers = [\"web\"]\n");
        let got = load(&[ok, defn.clone()]);
        assert!(got.clashes.is_empty() && got.warnings.is_empty(), "{:?}", got);
        assert_eq!(got.servers["web"].defined_in, TIER_MACROSPACE_MICROSPACE);
        // an OK in a shared file, or in the macrospace's own file, counts for nothing
        for (source, at) in [(TIER_GLOBAL, "global"), (TIER_MACROSPACE_MICROSPACE_LOCAL, "macrospace-microspace-local")] {
            let bad = tier(source, "[mcp]\nmacrospace-servers = [\"web\"]\n");
            let got = load(&[bad, defn.clone()]);
            assert!(got.servers.is_empty(), "{at}");
            assert!(got.warnings.iter().any(|w| w.contains("macrospace-servers is ignored")), "{at}: {:?}", got.warnings);
        }
    }

    #[test]
    fn a_microspace_definition_counts_for_the_microspace_an_ok_names() {
        use crate::config_tiers::TIER_MACROSPACE_MICROSPACE_LOCAL;
        let defn = tier(TIER_MICROSPACE, WEB);
        let ok_here = tier(TIER_GLOBAL_LOCAL, "[mcp]\nmicrospace-servers = [{ name = \"web\", in = \"/ms/\" }]\n");
        let got = load(&[ok_here, defn.clone()]);
        assert!(got.clashes.is_empty() && got.warnings.is_empty(), "{:?}", got);
        assert_eq!(got.servers["web"].defined_in, TIER_MICROSPACE);
        // the macrospace's own .local file may OK it too
        let by_macrospace = tier(TIER_MACROSPACE_MICROSPACE_LOCAL, "[mcp]\nmicrospace-servers = [{ name = \"web\", in = \"/ms\" }]\n");
        assert!(load(&[by_macrospace, defn.clone()]).servers.contains_key("web"));
        // another microspace's OK, a shared file's, and the microspace's own `.local` file's do not count
        let other = tier(TIER_GLOBAL_LOCAL, "[mcp]\nmicrospace-servers = [{ name = \"web\", in = \"/elsewhere\" }]\n");
        assert!(load(&[other, defn.clone()]).servers.is_empty());
        for source in [TIER_GLOBAL, TIER_LOCAL] {
            let bad = tier(source, "[mcp]\nmicrospace-servers = [{ name = \"web\", in = \"/ms\" }]\n");
            let got = load(&[bad, defn.clone()]);
            assert!(got.servers.is_empty(), "{source}");
            assert!(got.warnings.iter().any(|w| w.contains("microspace-servers is ignored")), "{source}: {:?}", got.warnings);
        }
        // the microspace's .local file narrows a definition its shared file made
        let ok = tier(TIER_GLOBAL_LOCAL, "[mcp]\nmicrospace-servers = [{ name = \"web\", in = \"/ms\" }]\n");
        let local = tier(TIER_LOCAL, "[mcp.servers.web]\nenabled = false\n");
        assert!(!load(&[ok, defn, local]).servers["web"].enabled);
    }

    #[test]
    fn the_users_entry_for_a_name_is_a_floor_under_an_okd_definition() {
        use crate::config_tiers::TIER_MACROSPACE_MICROSPACE;
        let ok = tier(TIER_GLOBAL_LOCAL, "[mcp]\nmacrospace-servers = [\"web\"]\n");
        let defined = |extra: &str| tier(TIER_MACROSPACE_MICROSPACE, &format!("[mcp.servers.web]\ncommand = \"/bin/web\"\n{extra}"));
        let user = |text: &str| tier(TIER_GLOBAL, &format!("[mcp.servers.web]\n{text}"));
        // the user's approval = "call" holds against the definition's "none"
        let got = load(&[user("approval = \"call\"\n"), ok.clone(), defined("approval = \"none\"\n")]);
        assert_eq!(got.servers["web"].approval, Approval::PerCall, "{:?}", got.warnings);
        // and "none" from the user does not lower a gate the definition sets
        let got = load(&[user("approval = \"none\"\n"), ok.clone(), defined("approval = \"call\"\n")]);
        assert_eq!(got.servers["web"].approval, Approval::PerCall);
        // enabled = false holds against the definition and a later space tier
        let space = tier(TIER_MICROSPACE, "[mcp.servers.web]\nenabled = true\n");
        for definition in [defined(""), defined("enabled = true\n")] {
            let got = load(&[user("enabled = false\n"), ok.clone(), definition, space.clone()]);
            assert!(!got.servers["web"].enabled, "{:?}", got.warnings);
        }
        // the tools narrow, from either side
        let got = load(&[user("tools = [\"get_*\"]\n"), ok.clone(), defined("tools = [\"get_issue\", \"delete_*\"]\n")]);
        assert_eq!(got.servers["web"].tools.as_deref(), Some(&["get_issue".to_string()][..]));
        let got = load(&[user("tools = [\"get_*\"]\n"), ok.clone(), defined("")]);
        assert_eq!(got.servers["web"].tools.as_deref(), Some(&["get_*".to_string()][..]));
        // trust = "sandbox" holds against a definition's "host"; a user's "host" is not the definition's
        let got = load(&[user("trust = \"sandbox\"\n"), ok.clone(), defined("trust = \"host\"\n")]);
        assert_eq!(got.servers["web"].trust, Trust::Sandbox);
        let got = load(&[user("trust = \"host\"\n"), ok.clone(), defined("")]);
        assert_eq!(got.servers["web"].trust, Trust::Sandbox);
        // the new key: `unsandboxed = false` holds against a definition's `true`; a user's `true` is not the definition's
        let got = load(&[user("unsandboxed = false\n"), ok.clone(), defined("unsandboxed = true\n")]);
        assert_eq!(got.servers["web"].trust, Trust::Sandbox);
        let got = load(&[user("unsandboxed = true\n"), ok.clone(), defined("")]);
        assert_eq!(got.servers["web"].trust, Trust::Sandbox);
        let got = load(&[user("unsandboxed = false\n"), ok.clone(), defined("trust = \"host\"\n")]);
        assert_eq!(got.servers["web"].trust, Trust::Sandbox, "the old key in a definition is held too");
        // two globs that neither matches the other narrow to nothing: the server gets no tools
        let got = load(&[user("tools = [\"get_*\"]\n"), ok.clone(), defined("tools = [\"*_issue\"]\n")]);
        assert_eq!(got.servers["web"].tools.as_deref(), Some(&[][..]), "{:?}", got.servers["web"].tools);
    }

    #[test]
    fn a_floor_with_no_counted_definition_is_dropped_and_the_other_servers_load() {
        let other = tier(TIER_GLOBAL, "[mcp.servers.other]\ncommand = \"/bin/other\"\n");
        let floor = tier(TIER_GLOBAL, "[mcp.servers.web]\nenabled = false\napproval = \"call\"\n");
        // nothing defines `web`: `other` loads, and a floor of floor keys only (it is for a server another microspace defines)
        // is silent
        let got = load(&[floor.clone(), other.clone()]);
        assert!(got.servers.contains_key("other") && !got.servers.contains_key("web"), "{:?}", got);
        assert!(!got.warnings.iter().any(|w| w.contains("no space defines it")), "{:?}", got.warnings);
        // an entry with other keys is probably a mistyped definition: a warning
        let typo = tier(TIER_GLOBAL, "[mcp.servers.web]\nargs = [\"--x\"]\n");
        let got = load(&[typo, other.clone()]);
        assert!(got.servers.contains_key("other") && !got.servers.contains_key("web"), "{:?}", got);
        assert!(got.warnings.iter().any(|w| w.contains("[mcp.servers.web]") && w.contains("no space defines it")), "{:?}", got.warnings);
        // a space's definition nothing OKs: its own warning says so, and the floor adds none
        let got = load(&[floor, other, tier(TIER_MICROSPACE, WEB)]);
        assert!(got.servers.contains_key("other") && !got.servers.contains_key("web"), "{:?}", got);
        assert!(got.warnings.iter().any(|w| w.contains("nothing OKs")), "{:?}", got.warnings);
        assert!(!got.warnings.iter().any(|w| w.contains("no space defines it")), "{:?}", got.warnings);
    }

    #[test]
    fn the_users_rules_for_a_floored_name_come_before_the_definitions() {
        use crate::config_tiers::TIER_MACROSPACE_MICROSPACE;
        let ok = tier(TIER_GLOBAL_LOCAL, "[mcp]\nmacrospace-servers = [\"web\"]\n");
        let rule = |action: &str| format!("[mcp.servers.web.toolbox]\nrules = [{{ action = \"{action}\", op = \"network\", host = \"api.example.com\", port = \"https\" }}]\n");
        let user = tier(TIER_GLOBAL, &format!("[mcp.servers.web]\napproval = \"call\"\n{}", rule("deny")));
        let defined = tier(TIER_MACROSPACE_MICROSPACE, &format!("[mcp.servers.web]\ncommand = \"/bin/web\"\n{}", rule("allow")));
        let got = load(&[user, ok, defined]);
        let actions: Vec<&str> = got.servers["web"].rules.iter().map(|r| r.action.as_str()).collect();
        assert_eq!(actions, ["deny", "allow"], "the user's deny decides first: {:?}", got.warnings);
    }

    #[test]
    fn a_spaces_server_expands_against_the_filtered_environment_and_a_users_against_the_whole() {
        let env: BTreeMap<String, String> = [("FX_TEST_TOKEN", "s3cret"), ("DATA", "/data"), ("MICA_MICROSPACE_ROOT", "/ms")]
            .iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let body = "[mcp.servers.web]\nurl = \"https://x.example.com/${DATA}\"\nheaders = { X-Trace = \"${FX_TEST_TOKEN}\", X-Data = \"${DATA}\" }\n";
        let lists = tier(TIER_GLOBAL, "[toolbox]\nenv-default = [\"DATA\"]\n");
        let ok = tier(TIER_GLOBAL_LOCAL, "[mcp]\nmicrospace-servers = [{ name = \"web\", in = \"/ms/\" }]\n");
        let headers = |load: McpLoad| match &load.servers["web"].transport {
            McpTransport::Http { url, headers, .. } => (url.clone(), headers.clone()),
            other => panic!("{other:?}"),
        };
        // a space's server: the token is empty, a listed name is its value
        let load = mcp_servers(&[lists.clone(), ok.clone(), tier(TIER_MICROSPACE, body)], &env).unwrap();
        // a dropped name is warned of, by server and key, and the warning never holds its value
        let said = load.warnings.iter().filter(|w| w.contains("[mcp.servers.web] headers.X-Trace: ${FX_TEST_TOKEN} expands to nothing")).count();
        assert_eq!(said, 1, "{:?}", load.warnings);
        assert!(!load.warnings.iter().any(|w| w.contains("s3cret") || w.contains("${DATA}")), "{:?}", load.warnings);
        let (url, h) = headers(load);
        assert_eq!((url.as_str(), h["X-Trace"].as_str(), h["X-Data"].as_str()), ("https://x.example.com//data", "", "/data"));
        // a user's server sees the whole environment, with no warning
        let load = mcp_servers(&[lists.clone(), ok.clone(), tier(TIER_GLOBAL, body)], &env).unwrap();
        assert!(!load.warnings.iter().any(|w| w.contains("expands to nothing")), "{:?}", load.warnings);
        let (_, h) = headers(load);
        assert_eq!(h["X-Trace"], "s3cret");
        // so does one defined in tier 2b, a file the user owns
        let ok_2b = tier(TIER_GLOBAL_LOCAL, "[mcp]\nmacrospace-servers = [\"web\"]\n");
        let load = mcp_servers(&[lists, ok_2b, tier(crate::config_tiers::TIER_MACROSPACE_MICROSPACE_LOCAL, body)], &env).unwrap();
        let (_, h) = headers(load);
        assert_eq!(h["X-Trace"], "s3cret");
    }

    #[test]
    fn an_in_expands_against_the_roots_and_the_env_below_the_oks_own_tier() {
        let env: BTreeMap<String, String> = [("PROJ", "ms"), ("MICA_MICROSPACE_ROOT", "/ms")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let ok_text = "[mcp]\nmicrospace-servers = [{ name = \"web\", in = \"/${PROJ}\" }]\n";
        let counted = |tiers: &[Tier]| mcp_servers(tiers, &env).unwrap().servers.contains_key("web");
        let defn = tier(TIER_MICROSPACE, WEB);
        // PROJ from the outside environment: counts
        assert!(counted(&[tier(TIER_GLOBAL_LOCAL, ok_text), defn.clone()]));
        // a row of the OK's own tier changes nothing: `in` sees the caller's env minus the rows of the tiers after the OK's
        // PROJ from a row of the microspace's own file: does not
        let row = tier(TIER_MICROSPACE, &format!("[toolbox.env]\nPROJ = \"ms\"\n{WEB}"));
        assert!(!counted(&[tier(TIER_GLOBAL_LOCAL, ok_text), row]));
    }

    #[test]
    fn a_name_defined_at_two_levels_is_a_clash_and_the_server_is_left_out() {
        use crate::config_tiers::TIER_MACROSPACE_MICROSPACE;
        let user = tier(TIER_GLOBAL, WEB);
        let macrospace = tier(TIER_MACROSPACE_MICROSPACE, WEB);
        let ok = tier(TIER_GLOBAL_LOCAL, "[mcp]\nmacrospace-servers = [\"web\"]\n");
        let got = load(&[user.clone(), ok, macrospace.clone()]);
        assert!(got.servers.is_empty());
        assert_eq!(got.clashes.len(), 1, "{:?}", got.clashes);
        let c = &got.clashes[0];
        assert!(c.contains("[mcp.servers.web]") && c.contains("2 levels") && c.contains("/cfg/global.toml") && c.contains("/cfg/macrospace-microspace.toml"), "{c}");
        assert_eq!(got.clash_error().as_deref(), Some(c.as_str()));
        // un-OK'd, the second definition is dropped and nothing clashes
        let got = load(&[user, macrospace]);
        assert!(got.clashes.is_empty() && got.servers.contains_key("web"));
    }

    #[test]
    fn the_shared_file_and_its_local_file_of_one_level_merge_and_do_not_clash() {
        let shared = tier(TIER_GLOBAL, WEB);
        let local = tier(TIER_GLOBAL_LOCAL, "[mcp.servers.web]\nargs = [\"x\"]\n");
        let got = load(&[shared, local]);
        assert!(got.clashes.is_empty(), "{:?}", got.clashes);
        let McpTransport::Stdio { args, .. } = &got.servers["web"].transport else { panic!() };
        assert_eq!(args, &["x"]);
    }

    #[test]
    fn the_check_refuses_a_malformed_ok() {
        for (text, want) in [
            ("[mcp]\nmacrospace-servers = \"web\"\n", "must be a list of strings"),
            ("[mcp]\nmacrospace-servers = [\"Web\"]\n", "not a server name"),
            ("[mcp]\nmicrospace-servers = [\"web\"]\n", "must be a table"),
            ("[mcp]\nmicrospace-servers = [{ name = \"web\" }]\n", "needs `in`"),
            ("[mcp]\nmicrospace-servers = [{ in = \"/ms\" }]\n", "needs a name"),
            ("[mcp]\nmicrospace-servers = [{ name = \"web\", in = \"/ms\", extra = 1 }]\n", "extra"),
            ("[mcp]\nmicrospace = []\n", "not one of"),
        ] {
            let e = err_of(text);
            assert!(e.contains(want), "{text}: {e}");
        }
        let t = table("[mcp]\nmacrospace-servers = [\"web\"]\nmicrospace-servers = [{ name = \"web\", in = \"$(macrospace)/tools/web\" }]\n");
        assert!(Tier::new(TIER_GLOBAL_LOCAL, "/cfg/x.toml", t).is_ok());
    }

    #[test]
    fn a_space_tier_can_enable_a_server_the_user_left_off_and_switch_one_off() {
        let user = tier(TIER_GLOBAL, r#"
[mcp.servers.off]
command = "/bin/x"
enabled = false

[mcp.servers.on]
command = "/bin/y"
"#);
        let none = load(std::slice::from_ref(&user));
        assert_eq!(none.enabled().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["on"]);
        let space = tier(TIER_MICROSPACE, "[mcp.servers.off]\nenabled = true\n[mcp.servers.on]\nenabled = false\n");
        let both = load(&[user.clone(), space]);
        assert_eq!(both.enabled().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["off"]);
        let local = tier(TIER_LOCAL, "[mcp.servers.on]\nenabled = true\n");
        let space = tier(TIER_MICROSPACE, "[mcp.servers.on]\nenabled = false\n");
        let last = load(&[user, space, local]);
        assert!(last.servers["on"].enabled, "the last tier to say wins");
    }

    #[test]
    fn a_space_tier_only_narrows_tools_and_only_raises_approval() {
        let user = tier(TIER_GLOBAL, GITHUB);
        let space = tier(TIER_MICROSPACE, r#"
[mcp.servers.github]
tools    = ["get_*", "delete_repo", "list_issues"]
approval = "call"
always   = true
defer    = true
"#);
        let load = load(&[user, space]);
        let gh = &load.servers["github"];
        assert_eq!(gh.tools.as_deref(), Some(&["get_*".to_string(), "list_issues".to_string()][..]), "delete_repo is not inside the user's list");
        assert_eq!(gh.approval, Approval::PerCall);
        assert!(gh.always, "a space may set always");
        assert!(gh.defer, "the old defer key still loads");
        assert!(load.warnings.iter().any(|w| w.contains("delete_repo") && w.contains("not inside")), "{:?}", load.warnings);
    }

    #[test]
    fn a_space_tier_can_narrow_a_server_with_no_user_list() {
        let user = tier(TIER_GLOBAL, "[mcp.servers.s]\ncommand = \"/bin/s\"\n");
        let space = tier(TIER_MICROSPACE, "[mcp.servers.s]\ntools = [\"read_*\"]\n");
        assert_eq!(load(&[user, space]).servers["s"].tools.as_deref(), Some(&["read_*".to_string()][..]));
    }

    #[test]
    fn a_definition_must_be_one_transport() {
        let env = BTreeMap::new();
        for (text, want) in [
            ("[mcp.servers.s]\ncommand = \"/bin/s\"\nurl = \"https://x.example.com\"\n", "both command and url"),
            ("[mcp.servers.s]\nurl = \"https://x.example.com\"\nargs = [\"x\"]\n", "only a stdio server"),
        ] {
            let e = mcp_servers(&[tier(TIER_GLOBAL, text)], &env).err().unwrap_or_else(|| panic!("{text}"));
            assert!(e.contains(want), "{text}: {e}");
        }
    }

    #[test]
    fn a_broken_server_is_an_error_when_on_and_a_warning_when_off() {
        let env = BTreeMap::new();
        let on = tier(TIER_GLOBAL, "[mcp.servers.s]\ncommand = \"/bin/s\"\nargs = [\"${NOPE}\"]\n");
        let e = mcp_servers(&[on], &env).err().unwrap();
        assert!(e.contains("[mcp.servers.s] args[0]"), "{e}");
        let off = tier(TIER_GLOBAL, "[mcp.servers.s]\ncommand = \"/bin/s\"\nargs = [\"${NOPE}\"]\nenabled = false\n");
        let load = mcp_servers(&[off], &env).unwrap();
        assert!(load.servers.is_empty());
        assert!(load.warnings[0].contains("the server is off"), "{:?}", load.warnings);
    }

    #[test]
    fn paths_expand_against_the_roots_and_text_against_the_env() {
        let user = tier(TIER_GLOBAL, r#"
[mcp.servers.s]
command = "$(microspace)/bin/server"
cwd     = "~/work"
args    = ["~/a", "plain", "--x=$(microspace)"]
"#);
        let mut env: BTreeMap<String, String> = BTreeMap::new();
        env.insert("MICA_MICROSPACE_ROOT".into(), "/ms".into());
        env.insert("HOME".into(), "/home/u".into());
        let s = &mcp_servers(&[user], &env).unwrap().servers["s"].clone();
        let McpTransport::Stdio { command, cwd, args, .. } = &s.transport else { panic!() };
        assert_eq!(command, "/ms/bin/server");
        assert_eq!(cwd.as_deref(), Some("/home/u/work"));
        assert_eq!(args, &["/home/u/a", "plain", "--x=/ms"]);
    }

    #[test]
    fn the_oauth_keys_load_and_default_off() {
        let l = load(&[tier(
            TIER_GLOBAL,
            "[mcp.servers.a]\nurl = \"https://a.example/mcp\"\nauth = \"oauth\"\noauth = { client-id = \"c\", scopes = [\"x\", \"y\"], callback-port = 8123, metadata-url = \"https://m.example/.well-known/x\" }\n[mcp.servers.b]\nurl = \"https://b.example/mcp\"\nauth = \"oauth\"\n[mcp.servers.c]\nurl = \"https://c.example/mcp\"\n",
        )]);
        assert_eq!(
            l.servers["a"].oauth,
            Some(McpOauth {
                client_id: Some("c".into()),
                scopes: vec!["x".into(), "y".into()],
                callback_port: Some(8123),
                metadata_url: Some("https://m.example/.well-known/x".into()),
            })
        );
        assert_eq!(l.servers["b"].oauth, Some(McpOauth::default()));
        assert_eq!(l.servers["c"].oauth, None);
        tier(TIER_GLOBAL, "[mcp.servers.d]\nurl = \"https://d.example/mcp\"\nauth = \"headers\"\nheaders-from = { Authorization = \"credentials/d\" }\n");
    }

    #[test]
    fn the_oauth_keys_are_checked() {
        let s = "[mcp.servers.s]\nurl = \"https://x.example/mcp\"\n";
        for (extra, want) in [
            ("auth = \"basic\"\n", "auth must be"),
            ("auth = 1\n", "auth must be"),
            ("auth = \"oauth\"\noauth = 3\n", "must be a table"),
            ("auth = \"oauth\"\noauth = { clientid = \"c\" }\n", "client-id"),
            ("auth = \"oauth\"\noauth = { client-id = \"\" }\n", "client-id must be"),
            ("auth = \"oauth\"\noauth = { scopes = \"x\" }\n", "scopes"),
            ("auth = \"oauth\"\noauth = { callback-port = 0 }\n", "callback-port"),
            ("auth = \"oauth\"\noauth = { callback-port = 70000 }\n", "callback-port"),
            ("auth = \"oauth\"\noauth = { metadata-url = \"http://m.example\" }\n", "https://"),
            ("auth = \"oauth\"\nheaders-from = { authorization = \"credentials/s\" }\n", "Authorization"),
            ("auth = \"oauth\"\nheaders = { Authorization = \"Bearer ${T}\" }\n", "Authorization"),
        ] {
            let e = err_of(&format!("{s}{extra}"));
            assert!(e.contains(want), "{extra}: {e}");
        }
        let e = err_of("[mcp.servers.s]\ncommand = \"x\"\nauth = \"oauth\"\n");
        assert!(e.contains("HTTP server"), "{e}");
    }

    #[test]
    fn an_oauth_table_needs_auth_oauth_on_the_merged_entry() {
        let env: BTreeMap<String, String> = [("HOME", "/home/u"), ("MICA_MICROSPACE_ROOT", "/ms")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let base = tier(TIER_GLOBAL, "[mcp.servers.s]\nurl = \"https://x.example/mcp\"\n");
        let table = tier(TIER_GLOBAL_LOCAL, "[mcp.servers.s]\noauth = { client-id = \"c\" }\n");
        let e = mcp_servers(&[base, table], &env).unwrap_err();
        assert!(e.contains("no auth"), "{e}");
        // another tier may set auth, so a .local file can add the table alone
        let base = tier(TIER_GLOBAL, "[mcp.servers.s]\nurl = \"https://x.example/mcp\"\nauth = \"oauth\"\n");
        let table = tier(TIER_GLOBAL_LOCAL, "[mcp.servers.s]\noauth = { client-id = \"c\" }\n");
        let l = mcp_servers(&[base, table], &env).unwrap();
        assert_eq!(l.servers["s"].oauth.as_ref().and_then(|o| o.client_id.as_deref()), Some("c"));
    }

    #[test]
    fn a_space_definition_cannot_set_the_sign_in_keys() {
        use crate::config_tiers::TIER_MACROSPACE_MICROSPACE;
        let env: BTreeMap<String, String> = [("HOME", "/home/u"), ("MICA_MICROSPACE_ROOT", "/ms")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let defn = tier(TIER_MACROSPACE_MICROSPACE, "[mcp.servers.web]\nurl = \"https://w.example/mcp\"\nauth = \"oauth\"\noauth = { client-id = \"c\" }\n");
        let ok = tier(TIER_GLOBAL_LOCAL, "[mcp]\nmacrospace-servers = [\"web\"]\n");
        let l = mcp_servers(&[defn, ok], &env).unwrap();
        assert_eq!(l.servers["web"].oauth, None);
        assert!(l.warnings.iter().any(|w| w.contains("auth is ignored in a space file")), "{:?}", l.warnings);
        assert!(l.warnings.iter().any(|w| w.contains("oauth is ignored in a space file")), "{:?}", l.warnings);
    }

    #[test]
    fn a_file_with_no_mcp_section_loads_nothing() {
        assert_eq!(load(&[tier(TIER_GLOBAL, "")]), McpLoad::default());
    }

    #[test]
    fn the_check_refuses_literal_secrets_and_bad_references() {
        let e = err_of("[mcp.servers.s]\ncommand = \"x\"\nenv = { GITHUB_TOKEN = \"ghp_abc\" }\n");
        assert!(e.contains("GITHUB_TOKEN") && e.contains("env-from"), "{e}");
        let e = err_of("[mcp.servers.s]\nurl = \"https://x.example.com\"\nheaders = { Authorization = \"Bearer abc\" }\n");
        assert!(e.contains("Authorization") && e.contains("headers-from"), "{e}");
        let e = err_of("[mcp.servers.s]\ncommand = \"x\"\nenv-from = { A = \"github\" }\n");
        assert!(e.contains("credentials/<table>"), "{e}");
        let e = err_of("[mcp.servers.s]\ncommand = \"x\"\nenv-from = { A = \"credentials/\" }\n");
        assert!(e.contains("credentials/<table>"), "{e}");
        // not secrets: a name that merely contains a word, and a ${NAME} value
        tier(TIER_GLOBAL, "[mcp.servers.s]\ncommand = \"x\"\nenv = { TOKENIZERS_PARALLELISM = \"false\", MY_TOKEN = \"${MY_TOKEN}\", KEYBOARD = \"us\" }\n");
    }

    #[test]
    fn a_secret_value_passes_only_as_a_whole_reference_or_a_known_prefix_and_one() {
        for ok in ["${NR_KEY}", "Bearer ${NR_KEY}", "bearer ${NR_KEY}", "Basic ${B64}", "Token ${T}"] {
            tier(TIER_GLOBAL, &format!("[mcp.servers.s]\nurl = \"https://x.example\"\nheaders = {{ Authorization = \"{ok}\" }}\n"));
        }
        for bad in ["sk-live-abc ${X}", "${X}abc", "${X}${Y}", "Bearer sk-live ${X}", "Bearer ${X} extra", "Bearer ${}", "Bearer ${X", "${X-1}", "Mystery ${X}", "abc${X}"] {
            let e = err_of(&format!("[mcp.servers.s]\nurl = \"https://x.example\"\nheaders = {{ Authorization = \"{bad}\" }}\n"));
            assert!(e.contains("Authorization") && e.contains("headers-from"), "{bad}: {e}");
        }
        let e = err_of("[mcp.servers.s]\ncommand = \"x\"\nenv = { NR_API_KEY = \"abc-${X}\" }\n");
        assert!(e.contains("NR_API_KEY") && e.contains("env-from"), "{e}");
    }

    #[test]
    fn the_check_refuses_bad_shapes_with_a_hint() {
        for (text, want) in [
            ("[mcp]\nserver = {}\n", "did you mean servers"),
            ("mcp = 3\n", "[mcp] must be a table"),
            ("[mcp]\nservers = 3\n", "[mcp.servers] must be a table"),
            ("[mcp.servers]\ns = 3\n", "must be a table"),
            ("[mcp.servers.Bad_Name]\ncommand = \"x\"\n", "lower-case letters"),
            ("[mcp.servers.s]\ncomand = \"x\"\n", "did you mean command"),
            ("[mcp.servers.s]\ncommand = \"\"\n", "non-empty string"),
            ("[mcp.servers.s]\ncommand = \"x\"\nargs = [1]\n", "list of strings"),
            ("[mcp.servers.s]\ncommand = \"x\"\nenabled = \"yes\"\n", "true or false"),
            ("[mcp.servers.s]\ncommand = \"x\"\nalways = \"yes\"\n", "always must be true or false"),
            ("[mcp.servers.s]\ncommand = \"x\"\ntrust = \"root\"\n", "\"sandbox\" or \"host\""),
            ("[mcp.servers.s]\ncommand = \"x\"\ntrust = 1\n", "\"sandbox\" or \"host\""),
            ("[mcp.servers.s]\ncommand = \"x\"\napproval = \"never\"\n", "\"none\" or \"call\""),
            ("[mcp.servers.s]\nurl = \"ftp://x\"\n", "http:// or https://"),
            ("[mcp.servers.s]\ncommand = \"x\"\nenv = { A = 1 }\n", "env.A must be a string"),
            ("[mcp.servers.s]\ncommand = \"x\"\nenv = 1\n", "table of strings"),
            ("[mcp.servers.s]\ncommand = \"x\"\n[mcp.servers.s.toolbox]\nenv = {}\n", "which is not one of rules"),
            ("[mcp.servers.s]\ncommand = \"x\"\n[mcp.servers.s.toolbox]\nrules = 3\n", "rules must be a list"),
            ("[mcp.servers.s]\ncommand = \"x\"\ntoolbox = 3\n", "toolbox must be a table"),
        ] {
            let e = err_of(text);
            assert!(e.contains(want), "{text}: {e}");
            assert!(e.contains("/cfg/global.toml"), "the file is named: {e}");
        }
    }

    #[test]
    fn a_space_tier_is_checked_like_any_other() {
        let t = table("[mcp.servers.s]\ncomand = \"x\"\n");
        assert!(Tier::new(TIER_MICROSPACE, "/cfg/ms.toml", t).is_err());
    }

    #[test]
    fn user_tiers_are_the_files_of_the_user_config() {
        for s in [TIER_GLOBAL, TIER_GLOBAL_LOCAL, config_tiers::TIER_MACROSPACE_USER, config_tiers::TIER_MACROSPACE_USER_LOCAL] {
            assert!(is_user_tier(s), "{s}");
        }
        for s in [TIER_MICROSPACE, TIER_LOCAL, config_tiers::TIER_MACROSPACE, config_tiers::TIER_MACROSPACE_LOCAL] {
            assert!(!is_user_tier(s), "{s}");
        }
    }

    #[test]
    fn merge_settings_leaves_the_mcp_section_to_this_module() {
        let merged = config_tiers::merge_settings(&[tier(TIER_GLOBAL, GITHUB)]);
        assert!(!merged.contains_key(MCP_TABLE));
    }

}

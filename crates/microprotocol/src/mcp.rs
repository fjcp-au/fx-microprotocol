//! MCP client support (docs/mcp-client.md): the toolbox hosts the connections
//! to external MCP servers and the harness owns the tool list, so the two
//! speak these control lines, from toolbox control protocol
//! [`TOOLBOX_MCP_PROTOCOL`]. The design is fx-microtoolbox's
//! `docs/mcp-client-design.md`.
//!
//! - **down** ([`McpDown`], harness to toolbox): `mcp_servers` (what to run,
//!   once, after the config freeze), `mcp_call`, `mcp_cancel`
//! - **up** ([`McpUp`], toolbox to harness): `mcp_tools` (a server's tools, on
//!   connect and on each refresh), `mcp_status`, `mcp_result`
//! - **a tool's origin** ([`ToolSource`]): optional on a tool definition and on
//!   the banner and gate of a call to it, for a front end that shows it
//!
//! The config is `microprotocol_sandbox::mcp_config`'s; the names the tools
//! carry in the model's list are `microprotocol_util::mcp_names`'s. Additive,
//! as every wire here: a reader skips a `type` it doesn't know and ignores a
//! field it doesn't know.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use microprotocol_util::mcp_policy::{Approval, Trust};

/// the toolbox control protocol (its `ready` line's `protocol`) from which the
/// MCP lines are spoken. A harness sends none of them to a toolbox that says
/// less; a toolbox that says this much and is sent no `mcp_servers` runs no
/// server
pub const TOOLBOX_MCP_PROTOCOL: i64 = 9;

/// (since v8.10.0) the toolbox control protocol from which a server marked
/// `auth: "oauth"` and the `mcp_auth` line are spoken. A harness sends such a server only to
/// a toolbox that says this much or more, and shows it as needing a toolbox update
/// otherwise: an older toolbox ignores `auth` and would connect with no header.
/// [`TOOLBOX_MCP_PROTOCOL`] stays 9, so an older toolbox keeps every other server
pub const TOOLBOX_MCP_AUTH_PROTOCOL: i64 = 10;

/// (since v8.10.0) a header value that is a secret (an OAuth `Authorization` value): it is a plain string on the
/// wire, and its `Debug` shows only its size, so a log line that formats a message leaks nothing
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Secret(value.into())
    }

    /// the value, for the one place that sends it
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Secret(<{} bytes>)", self.0.len())
    }
}

/// the `auth` value of a server whose header comes from an OAuth sign-in
pub const AUTH_OAUTH: &str = "oauth";

/// where a tool came from, on a tool definition (`"source"`), on a call's
/// banner and on its approval gate: `{"kind":"mcp","server":"github"}`.
/// Omitted for a built-in tool and a script; a reader that doesn't know a kind
/// reads [`ToolSource::Other`] and shows nothing
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolSource {
    /// a tool of the MCP server `server` (its config name)
    Mcp { server: String },
    /// a kind this build doesn't know
    #[serde(other)]
    Other,
}

impl ToolSource {
    /// the words for a front end: `MCP server github`; None for [`ToolSource::Other`]
    pub fn label(&self) -> Option<String> {
        match self {
            ToolSource::Mcp { server } => Some(format!("MCP server {server}")),
            ToolSource::Other => None,
        }
    }

    /// a tool definition's `source`, when it has a readable one
    pub fn of_tool(tool: &Value) -> Option<ToolSource> {
        tool.get("source").and_then(|v| serde_json::from_value(v.clone()).ok())
    }

    /// set `source` on a tool definition (a JSON object; any other value is left alone)
    pub fn put_on(&self, tool: &mut Value) {
        if let (Some(map), Ok(me)) = (tool.as_object_mut(), serde_json::to_value(self)) {
            map.insert("source".into(), me);
        }
    }
}


// ---------------------------------------------------------------------------
// tool search: the keys a tool carries (docs/mcp-client.md, "Tool search keys")

/// the `_meta` key of a tool, in `tools/list`, that marks it deferred: `true` on a deferred
/// tool, absent on an always-loaded one. Absent means loaded, so a core that predates the key
/// loads every tool, as before
pub const META_DEFER: &str = "mica/defer";

/// the `_meta` key of a tool that holds its one-line "when" (a deferred tool's line in the
/// catalogue)
pub const META_WHEN: &str = "mica/when";

/// the `_meta` key of a tool's result that holds the names of the attachments it made (a list of
/// strings; docs/core-protocol.md): the core copies them into the entry's `attachments`
pub const META_ATTACHMENTS: &str = "mica/attachments";

/// (since v8.4.0) the `_meta` key of a tool's result that holds its `show`: the same object as
/// the `tool-result` event's and the `tool_result` entry's (`ui_events::Show`), omitted when the
/// call shows nothing. The core copies it into the entry, or a card vanishes on replay
/// (docs/tool-output.md)
pub const META_SHOW: &str = "mica/show";

/// (since v8.4.0) the `show` of an MCP tool result: `_meta["mica/show"]` read as a
/// [`crate::ui_events::Show`]. `None` when there is no `_meta`, no key, or a value that is not a
/// `Show` (a result is never refused for a malformed card)
pub fn show_of_result(result: &Value) -> Option<crate::ui_events::Show> {
    serde_json::from_value(result.get("_meta")?.get(META_SHOW)?.clone()).ok()
}

/// (since v8.4.0) put `show` into a tool result's `_meta` (keeping its other keys); nothing is written
/// for `None`, and a result that is not an object is left alone
pub fn put_show(result: &mut Value, show: Option<&crate::ui_events::Show>) {
    let (Some(map), Some(show)) = (result.as_object_mut(), show) else { return };
    let Some(meta) = map.entry("_meta").or_insert_with(|| Value::Object(Default::default())).as_object_mut() else { return };
    meta.insert(META_SHOW.into(), serde_json::to_value(show).expect("a Show is JSON"));
}

/// the keys on the harness's own tool-definition lines (the pushed `tools` line): the same
/// two facts as [`META_DEFER`] and [`META_WHEN`], at the top level of a definition, each
/// omitted when false or empty
pub const FIELD_DEFER: &str = "defer";
pub const FIELD_WHEN: &str = "when";

/// set the tool-search facts on an MCP-shaped tool (`tools/list`): `_meta["mica/defer"] = true`
/// when `defer`, `_meta["mica/when"]` when `when` is not empty. Neither is written when false or
/// empty, and an existing `_meta` keeps its other keys; a value that is not an object is left alone
pub fn put_search_meta(tool: &mut Value, defer: bool, when: &str) {
    let Some(map) = tool.as_object_mut() else { return };
    if !defer && when.is_empty() {
        return;
    }
    let meta = map.entry("_meta").or_insert_with(|| Value::Object(Default::default()));
    let Some(meta) = meta.as_object_mut() else { return };
    if defer {
        meta.insert(META_DEFER.into(), Value::Bool(true));
    }
    if !when.is_empty() {
        meta.insert(META_WHEN.into(), Value::String(when.to_string()));
    }
}

/// the tool-search facts of an MCP-shaped tool: (deferred, when). A tool with no `_meta`, or
/// none of the keys, is loaded with no "when"
pub fn search_meta_of(tool: &Value) -> (bool, String) {
    let meta = tool.get("_meta");
    let defer = meta.and_then(|m| m.get(META_DEFER)).and_then(Value::as_bool).unwrap_or(false);
    let when = meta.and_then(|m| m.get(META_WHEN)).and_then(Value::as_str).unwrap_or_default().to_string();
    (defer, when)
}

/// set `defer` and `when` on a tool definition of the harness's own shape (the pushed `tools`
/// line): `defer: true` when `defer`, `when` when it is not empty, neither otherwise, so a
/// definition with neither is byte-identical to one from before tool search
pub fn put_search_fields(definition: &mut Value, defer: bool, when: &str) {
    let Some(map) = definition.as_object_mut() else { return };
    if defer {
        map.insert(FIELD_DEFER.into(), Value::Bool(true));
    }
    if !when.is_empty() {
        map.insert(FIELD_WHEN.into(), Value::String(when.to_string()));
    }
}

/// the tool-search facts of a definition of the harness's own shape: (deferred, when)
pub fn search_fields_of(definition: &Value) -> (bool, String) {
    let defer = definition.get(FIELD_DEFER).and_then(Value::as_bool).unwrap_or(false);
    let when = definition.get(FIELD_WHEN).and_then(Value::as_str).unwrap_or_default().to_string();
    (defer, when)
}

/// the group of a built-in tool in the deferred-tools list
pub const CATALOGUE_BUILT_IN: &str = "built-in";

/// the most characters of a "when" taken from a description
pub const CATALOGUE_WHEN_MAX: usize = 120;

/// the group a deferred tool is listed under: its MCP server (the part of the name before
/// `__`), else [`CATALOGUE_BUILT_IN`]
pub fn group_of(name: &str) -> &str {
    name.split_once("__").map_or(CATALOGUE_BUILT_IN, |(server, _)| server)
}

/// the one line that says when to use a tool: the first line of `when` (the harness's), else
/// the first sentence of `description`, clipped to [`CATALOGUE_WHEN_MAX`] characters
pub fn when_line(when: &str, description: &str) -> String {
    let when = when.lines().next().unwrap_or("").trim();
    if !when.is_empty() {
        return when.to_string();
    }
    let line = description.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let sentence = line.split_once(". ").map_or(line, |(first, _)| first.trim_end_matches('.'));
    sentence.chars().take(CATALOGUE_WHEN_MAX).collect()
}

/// the deferred-tools list: `name: when` lines grouped by [`group_of`], the groups in the order
/// they first appear, each as `[group]` then its lines, groups split by a blank line. Each entry
/// is (name, when line, see [`when_line`])
pub fn catalogue<'a>(entries: impl IntoIterator<Item = (&'a str, String)>) -> String {
    let mut groups: Vec<(&str, Vec<String>)> = Vec::new();
    for (name, when) in entries {
        let line = format!("{name}: {when}");
        match groups.iter_mut().find(|(g, _)| *g == group_of(name)) {
            Some((_, lines)) => lines.push(line),
            None => groups.push((group_of(name), vec![line])),
        }
    }
    groups.iter().map(|(group, lines)| format!("[{group}]\n{}", lines.join("\n"))).collect::<Vec<_>>().join("\n\n")
}


// ---------------------------------------------------------------------------
// harness to toolbox

/// how a server is reached, resolved: placeholders expanded, credentials
/// injected
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum McpTransportSpec {
    /// a child process speaking MCP on its stdin and stdout
    Stdio {
        command: String,
        #[serde(default)]
        args: Vec<String>,
        /// the working directory, absolute (omitted: the microspace root)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        /// the server's environment on top of the sandbox's own: the config's
        /// `env` and, resolved, its `env-from`. Holds secrets
        #[serde(default)]
        env: BTreeMap<String, String>,
    },
    /// a streamable-HTTP endpoint, reached through the session proxy
    Http {
        url: String,
        /// request headers: the config's `headers` and, resolved, its
        /// `headers-from`. Holds secrets
        #[serde(default)]
        headers: BTreeMap<String, String>,
    },
}

impl McpTransportSpec {
    pub fn is_http(&self) -> bool {
        matches!(self, McpTransportSpec::Http { .. })
    }
}

/// the values of `env` and `headers` hold secrets: a spec's `Debug` shows
/// their names only, so a log line that formats one leaks nothing
impl fmt::Debug for McpTransportSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            McpTransportSpec::Stdio { command, args, cwd, env } => f
                .debug_struct("Stdio")
                .field("command", command)
                .field("args", args)
                .field("cwd", cwd)
                .field("env", &env.keys().collect::<Vec<_>>())
                .finish(),
            McpTransportSpec::Http { url, headers } => {
                f.debug_struct("Http").field("url", url).field("headers", &headers.keys().collect::<Vec<_>>()).finish()
            }
        }
    }
}

/// one server to run, from `mcp_servers`: everything the toolbox needs and
/// nothing it must decide. The harness has applied the tiers, so a server
/// that is off, or defined by no user tier, is not here
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerSpec {
    /// the config name: `[a-z0-9-]+` (`microprotocol_util::mcp_names::is_server_name`)
    pub name: String,
    pub transport: McpTransportSpec,
    /// a stdio server's process: in the seatbelt (the default) or on the host.
    /// Ignored for HTTP
    #[serde(default)]
    pub trust: Trust,
    /// whether a call asks the human: the harness's to act on (it gates before
    /// it sends `mcp_call`), sent so the toolbox's own log can say so
    pub approval: Approval,
    /// the tools to list, names or `*` globs
    /// (`microprotocol_util::mcp_policy::tool_allowed`); omitted: all. The
    /// toolbox reports no other tool in `mcp_tools` and refuses a call to one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    /// extra sandbox rules for this server's process alone, a JSON list in the
    /// shape of the policy's `--rules` (`SandboxRule`), expanded and
    /// resolved; added to the session's policy for this process, never to the
    /// session's. Empty for HTTP and for a host-run server
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Value>,
    /// the config's `always` (since v5.2.0): this server's tools are always loaded, never
    /// deferred behind tool search. Default false. The harness decides deferral; the toolbox
    /// only carries it, so an older toolbox ignores it
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub always: bool,
    /// the config's old `defer` hint: still carried (a wire field is never dropped), read
    /// and ignored, and to be retired. `always` replaces it
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub defer: bool,
    /// (since v8.10.0) `"oauth"` ([`AUTH_OAUTH`]): the server's header comes from a sign-in, and the
    /// toolbox does not connect it until `mcp_auth` brings one. Omitted: the config's own `headers`
    /// (docs/mcp-client.md, "OAuth")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<String>,
}

/// a control line from the harness to the toolbox (`type` is the tag). A line
/// of another type is [`McpDown::Unknown`]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum McpDown {
    /// the servers to run, sent once at startup after the config freeze,
    /// credentials resolved. Answered, server by server and as each settles,
    /// with `mcp_status` and `mcp_tools`; a toolbox runs the first such line
    /// only. A harness with no server sends none
    McpServers { servers: Vec<McpServerSpec> },
    /// call a tool; answered with `mcp_result` of the same `id`. The harness
    /// has gated it
    McpCall {
        /// the harness's own serial, unique in the session; shares no space
        /// with an `exec`'s
        id: u64,
        /// the server's config name
        server: String,
        /// the tool's own name, as the server gave it (not the listed name)
        tool: String,
        /// the model's arguments object
        #[serde(default)]
        arguments: Value,
        /// the id of the forwarded `call` this serves, so the toolbox's
        /// heartbeat can name it (as an `exec`'s `call`; omitted when none)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<u64>,
        /// a path (or a folder, ending `/`) to save the whole result to, in place of returning it: the toolbox writes it and answers a short note and `saved`. Omitted when the model gave none
        #[serde(default, skip_serializing_if = "Option::is_none")]
        save_to: Option<String>,
        /// (since the next release) the human is to see the tool's output as it is (the `direct_output` parameter): the call's `tool_result` entry then carries `direct`, and the next turn repeats the output. Omitted when false (docs/tool-output.md, "Direct output")
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        direct: bool,
    },
    /// the call `id` is cancelled: the toolbox tells the server
    /// (`notifications/cancelled`) and answers `mcp_result` with `aborted`
    McpCancel { id: u64 },
    /// (since v8.10.0; toolbox protocol 10, [`TOOLBOX_MCP_AUTH_PROTOCOL`]) the `Authorization`
    /// header value for an OAuth server. On a server in `needs_sign_in` it connects it; on a connected
    /// one it goes on later requests with no reconnect; `null` drops the server to `needs_sign_in`.
    /// Holds a secret: logged by size only
    McpAuth {
        server: String,
        #[serde(default)]
        authorization: Option<Secret>,
    },
    #[serde(other)]
    Unknown,
}


// ---------------------------------------------------------------------------
// toolbox to harness

/// a tool of a server, as it gave it (an MCP `tools/list` entry)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpTool {
    /// the tool's own name; the listed name is
    /// `microprotocol_util::mcp_names::listed_name`'s
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// the JSON Schema of the arguments, as the server gave it
    #[serde(default = "empty_object", rename = "inputSchema")]
    pub input_schema: Value,
    /// the server's hints (`readOnlyHint`, `destructiveHint`, ...): display
    /// only, never a boundary
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotations: Option<Value>,
}

fn empty_object() -> Value {
    Value::Object(Default::default())
}

impl McpTool {
    /// the definition the model's list carries, for the tool as `listed`:
    /// MCP's own shape with the name replaced and `source` set
    pub fn definition(&self, listed: &str, server: &str) -> Value {
        let mut out = serde_json::Map::new();
        out.insert("name".into(), Value::String(listed.into()));
        if let Some(title) = &self.title {
            out.insert("title".into(), Value::String(title.clone()));
        }
        if let Some(description) = &self.description {
            out.insert("description".into(), Value::String(description.clone()));
        }
        out.insert("inputSchema".into(), self.input_schema.clone());
        if let Some(annotations) = &self.annotations {
            out.insert("annotations".into(), annotations.clone());
        }
        let mut tool = Value::Object(out);
        ToolSource::Mcp { server: server.into() }.put_on(&mut tool);
        tool
    }
}

/// where a server is
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpState {
    /// connected and its tools listed (the first time: `mcp_tools` follows or
    /// precedes)
    Started,
    /// did not connect, or the connect timed out; `detail` says why
    Failed,
    /// the process ended and came back, on the next call, with a backoff
    Restarted,
    /// restarts are used up: calls fail fast until the session restarts
    Down,
    /// (since v8.10.0) an OAuth server waiting for a header: no sign-in yet, or `mcp_auth` took it away
    NeedsSignIn,
    /// (since v8.10.0) the server answered 401 to a request that carried a header
    Unauthorized,
    /// (since v8.10.0) the server answered 403 for a missing scope; `scope` on the line names it
    InsufficientScope,
    /// a state this build doesn't know
    #[serde(other)]
    Unknown,
}

/// a control line from the toolbox to the harness. A line of another type is
/// [`McpUp::Unknown`]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum McpUp {
    /// a server's tools, narrowed by its `tools` list: on connect and on
    /// every refresh (`list_changed`), the whole list each time
    McpTools {
        server: String,
        tools: Vec<McpTool>,
        /// how many tools the server offered before its `tools` list narrowed
        /// them, for the banner that names it
        #[serde(default)]
        offered: u64,
        /// an opaque digest of the server's offered tools, for the "tools
        /// changed since last session" notice
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hash: Option<String>,
        /// the digest recorded the last session (omitted: none, a first run)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        previous_hash: Option<String>,
    },
    /// a server's state changed
    McpStatus {
        server: String,
        state: McpState,
        /// a line saying why, for a banner
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
        /// the last lines of the server's stderr (a failure; bounded)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stderr: Option<String>,
        /// the spec revision the connection speaks (`2026-07-28`,
        /// `2025-11-25`), once known
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spec: Option<String>,
        /// (since v8.10.0) the scope a 403 challenged, with `insufficient_scope`
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scope: Option<String>,
    },
    /// the answer to `mcp_call` `id`, as the model sees it
    McpResult {
        id: u64,
        #[serde(default)]
        content: Vec<McpContent>,
        /// the server's `isError`, or the toolbox's own failure (the server
        /// down, a call to a tool the `tools` list refuses): `content` says
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        is_error: bool,
        /// the call was cancelled (`mcp_cancel`)
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        aborted: bool,
        /// the toolbox cut `content` to its cap
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        truncated: bool,
        /// the result was saved to a file (`save_to`): `content` is then the note
        #[serde(default, skip_serializing_if = "Option::is_none")]
        saved: Option<McpSaved>,
    },
    #[serde(other)]
    Unknown,
}

/// where a result was saved (`mcp_call`'s `save_to`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpSaved {
    /// the file written, resolved
    pub path: String,
    /// its size in bytes
    pub bytes: u64,
    /// its line count
    pub lines: u64,
    /// further files beside it (images and resources beyond the first)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

/// one piece of a result: text and images only. The toolbox turns any other
/// content type into a text note naming the type
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum McpContent {
    Text { text: String },
    Image {
        /// base64
        data: String,
        mime_type: String,
    },
    #[serde(other)]
    Unknown,
}

impl McpContent {
    /// a result's text parts joined by a newline: what a front end that takes
    /// no images shows
    pub fn text_of(parts: &[McpContent]) -> String {
        let texts: Vec<&str> = parts
            .iter()
            .filter_map(|p| match p {
                McpContent::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        texts.join("\n")
    }
}

/// the note a result carries in place of a content type it doesn't take
pub fn dropped_content_note(kind: &str) -> String {
    format!("[the server sent {kind} content, which is not shown]")
}

/// the error result of a call to a server that is down
pub fn server_down_result(id: u64, server: &str, why: &str) -> McpUp {
    McpUp::McpResult {
        id,
        content: vec![McpContent::Text { text: format!("MCP server {server} is down: {why}") }],
        is_error: true,
        aborted: false,
        truncated: false,
        saved: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_result_carries_its_show_in_meta_and_leniently() {
        use crate::ui_events::{Show, ShowFormat};
        let show = Show { format: ShowFormat::Markdown, text: "# hi".into(), base: Some("$/docs/".into()) };
        let mut result = json!({"content": [], "_meta": {"mica/attachments": ["a.png"]}});
        put_show(&mut result, Some(&show));
        assert_eq!(result["_meta"][META_ATTACHMENTS], json!(["a.png"]), "the other keys stay");
        assert_eq!(result["_meta"]["mica/show"]["format"], "markdown");
        assert_eq!(show_of_result(&result), Some(show));
        let mut bare = json!({"content": []});
        put_show(&mut bare, None);
        assert_eq!(bare, json!({"content": []}), "nothing written for none");
        assert_eq!(show_of_result(&bare), None);
        assert_eq!(show_of_result(&json!({"_meta": {"mica/show": 7}})), None);
    }

    #[test]
    fn a_source_reads_and_writes_the_documented_shape() {
        let s = ToolSource::Mcp { server: "github".into() };
        assert_eq!(serde_json::to_value(&s).unwrap(), json!({"kind": "mcp", "server": "github"}));
        assert_eq!(s.label().as_deref(), Some("MCP server github"));
        let other: ToolSource = serde_json::from_value(json!({"kind": "plugin", "x": 1})).unwrap();
        assert_eq!(other, ToolSource::Other);
        assert_eq!(other.label(), None);
    }

    #[test]
    fn a_tool_definition_carries_its_source() {
        let tool = McpTool {
            name: "create.issue".into(),
            title: None,
            description: Some("makes one".into()),
            input_schema: json!({"type": "object"}),
            annotations: Some(json!({"readOnlyHint": false})),
        };
        let def = tool.definition("github__create_issue", "github");
        assert_eq!(def["name"], "github__create_issue");
        assert_eq!(def["inputSchema"], json!({"type": "object"}));
        assert_eq!(def["annotations"]["readOnlyHint"], false);
        assert!(def.get("title").is_none());
        assert_eq!(ToolSource::of_tool(&def), Some(ToolSource::Mcp { server: "github".into() }));
        assert_eq!(ToolSource::of_tool(&json!({"name": "read-file"})), None);
        // a definition with a source nobody here reads is not an error
        assert_eq!(ToolSource::of_tool(&json!({"source": "x"})), None);
    }

    #[test]
    fn put_on_leaves_a_non_object_alone() {
        let mut v = json!([1]);
        ToolSource::Mcp { server: "x".into() }.put_on(&mut v);
        assert_eq!(v, json!([1]));
    }

    #[test]
    fn the_debug_of_a_spec_holds_no_secret() {
        let spec = McpServerSpec {
            name: "github".into(),
            transport: McpTransportSpec::Stdio {
                command: "npx".into(),
                args: vec![],
                cwd: None,
                env: [("GITHUB_TOKEN".to_string(), "ghp_SECRETVALUE".to_string())].into(),
            },
            trust: Trust::Sandbox,
            approval: Approval::Never,
            tools: None,
            rules: vec![],
            always: false,
            defer: false,
            auth: None,
        };
        let shown = format!("{spec:?}");
        assert!(shown.contains("GITHUB_TOKEN"), "{shown}");
        assert!(!shown.contains("SECRETVALUE"), "{shown}");
        let http = McpTransportSpec::Http { url: "https://x".into(), headers: [("Authorization".into(), "Bearer SECRETVALUE".into())].into() };
        let shown = format!("{http:?}");
        assert!(shown.contains("Authorization") && !shown.contains("SECRETVALUE"), "{shown}");
        assert!(http.is_http());
    }

    #[test]
    fn a_minimal_spec_decodes_with_the_defaults() {
        let spec: McpServerSpec = serde_json::from_value(json!({
            "name": "fixture",
            "transport": {"type": "stdio", "command": "fixture-server"},
            "approval": "none",
        }))
        .unwrap();
        assert_eq!(spec.trust, Trust::Sandbox);
        assert_eq!(spec.tools, None);
        assert!(spec.rules.is_empty() && !spec.defer && !spec.always);
        // and a minimal spec encodes without its empty fields
        let back = serde_json::to_value(&spec).unwrap();
        assert!(back.get("rules").is_none() && back.get("tools").is_none() && back.get("defer").is_none());
        assert!(back.get("always").is_none());
    }

    #[test]
    fn a_spec_with_always_round_trips_and_an_old_defer_still_decodes() {
        let spec: McpServerSpec = serde_json::from_value(json!({
            "name": "fixture",
            "transport": {"type": "stdio", "command": "fixture-server"},
            "approval": "none",
            "always": true,
        }))
        .unwrap();
        assert!(spec.always && !spec.defer);
        let back = serde_json::to_value(&spec).unwrap();
        assert_eq!(back["always"], true);
        assert!(back.get("defer").is_none());
        assert_eq!(serde_json::from_value::<McpServerSpec>(back).unwrap(), spec);
        // a harness from before sent `defer`; it still decodes, and is not `always`
        let old: McpServerSpec = serde_json::from_value(json!({
            "name": "fixture",
            "transport": {"type": "stdio", "command": "fixture-server"},
            "approval": "none",
            "defer": true,
        }))
        .unwrap();
        assert!(old.defer && !old.always);
    }

    #[test]
    fn the_search_meta_keys_have_their_documented_names() {
        assert_eq!(META_DEFER, "mica/defer");
        assert_eq!(META_WHEN, "mica/when");
        assert_eq!((FIELD_DEFER, FIELD_WHEN), ("defer", "when"));
    }

    #[test]
    fn the_search_meta_is_written_only_when_set_and_keeps_other_keys() {
        let mut loaded = json!({"name": "read-file"});
        put_search_meta(&mut loaded, false, "");
        assert_eq!(loaded, json!({"name": "read-file"}), "a loaded tool with no line: unchanged, no _meta");
        assert_eq!(search_meta_of(&loaded), (false, String::new()));

        let mut deferred = json!({"name": "x", "_meta": {"other": 1}});
        put_search_meta(&mut deferred, true, "you need x");
        assert_eq!(deferred["_meta"], json!({"other": 1, "mica/defer": true, "mica/when": "you need x"}));
        assert_eq!(search_meta_of(&deferred), (true, "you need x".to_string()));

        let mut only_when = json!({"name": "y"});
        put_search_meta(&mut only_when, false, "you need y");
        assert_eq!(only_when["_meta"], json!({"mica/when": "you need y"}));
        assert_eq!(search_meta_of(&only_when), (false, "you need y".to_string()));

        let mut not_object = json!([1]);
        put_search_meta(&mut not_object, true, "w");
        assert_eq!(not_object, json!([1]));
        let mut bad_meta = json!({"_meta": 3});
        put_search_meta(&mut bad_meta, true, "w");
        assert_eq!(bad_meta, json!({"_meta": 3}));
        assert_eq!(search_meta_of(&json!({"_meta": {"mica/defer": "yes"}})), (false, String::new()), "only a boolean counts");
    }

    #[test]
    fn the_search_fields_are_omitted_when_false_or_empty() {
        let mut definition = json!({"type": "function", "function": {"name": "x"}});
        let before = definition.to_string();
        put_search_fields(&mut definition, false, "");
        assert_eq!(definition.to_string(), before, "byte-identical to a line from before tool search");
        assert_eq!(search_fields_of(&definition), (false, String::new()));
        put_search_fields(&mut definition, true, "you need x");
        assert_eq!(definition["defer"], true);
        assert_eq!(definition["when"], "you need x");
        assert_eq!(search_fields_of(&definition), (true, "you need x".to_string()));
        let mut not_object = json!("x");
        put_search_fields(&mut not_object, true, "w");
        assert_eq!(not_object, json!("x"));
    }

    #[test]
    fn a_line_of_a_type_not_known_reads_as_unknown() {
        let down: McpDown = serde_json::from_str(r#"{"type":"mcp_reload","x":1}"#).unwrap();
        assert_eq!(down, McpDown::Unknown);
        let up: McpUp = serde_json::from_str(r#"{"type":"mcp_log","x":1}"#).unwrap();
        assert!(matches!(up, McpUp::Unknown));
        let state: McpState = serde_json::from_str("\"paused\"").unwrap();
        assert_eq!(state, McpState::Unknown);
        let part: McpContent = serde_json::from_str(r#"{"type":"audio","data":"x"}"#).unwrap();
        assert_eq!(part, McpContent::Unknown);
    }

    #[test]
    fn a_call_and_a_result_round_trip() {
        let call = McpDown::McpCall { id: 7, server: "docs".into(), tool: "search".into(), arguments: json!({"q": "x"}), call: Some(3), save_to: None, direct: false };
        let text = serde_json::to_string(&call).unwrap();
        assert_eq!(text, r#"{"type":"mcp_call","id":7,"server":"docs","tool":"search","arguments":{"q":"x"},"call":3}"#);
        assert_eq!(serde_json::from_str::<McpDown>(&text).unwrap(), call);
        let parts = vec![McpContent::Text { text: "a".into() }, McpContent::Image { data: "AAAA".into(), mime_type: "image/png".into() }, McpContent::Text { text: "b".into() }];
        let result = McpUp::McpResult { id: 7, content: parts.clone(), is_error: false, aborted: false, truncated: false, saved: None };
        let text = serde_json::to_string(&result).unwrap();
        assert_eq!(text, r#"{"type":"mcp_result","id":7,"content":[{"type":"text","text":"a"},{"type":"image","data":"AAAA","mime_type":"image/png"},{"type":"text","text":"b"}]}"#);
        assert_eq!(serde_json::from_str::<McpUp>(&text).unwrap(), result);
        assert_eq!(McpContent::text_of(&parts), "a\nb");
    }

    #[test]
    fn save_to_and_saved_are_additive_and_omitted_when_empty() {
        let call = McpDown::McpCall { id: 1, server: "nr".into(), tool: "query".into(), arguments: json!({}), call: None, save_to: Some("$(tmp)/".into()), direct: false };
        let text = serde_json::to_string(&call).unwrap();
        assert_eq!(text, r#"{"type":"mcp_call","id":1,"server":"nr","tool":"query","arguments":{},"save_to":"$(tmp)/"}"#);
        assert_eq!(serde_json::from_str::<McpDown>(&text).unwrap(), call);
        let old: McpDown = serde_json::from_str(r#"{"type":"mcp_call","id":1,"server":"nr","tool":"query"}"#).unwrap();
        assert!(matches!(old, McpDown::McpCall { save_to: None, direct: false, .. }));
        let direct = McpDown::McpCall { id: 2, server: "s".into(), tool: "t".into(), arguments: json!({}), call: None, save_to: None, direct: true };
        let text = serde_json::to_string(&direct).unwrap();
        assert_eq!(text, r#"{"type":"mcp_call","id":2,"server":"s","tool":"t","arguments":{},"direct":true}"#);
        assert_eq!(serde_json::from_str::<McpDown>(&text).unwrap(), direct);

        let note = vec![McpContent::Text { text: "saved to x".into() }];
        let saved = McpSaved { path: "/t/q.csv".into(), bytes: 1_284_551, lines: 12_004, files: vec![] };
        let result = McpUp::McpResult { id: 1, content: note, is_error: false, aborted: false, truncated: false, saved: Some(saved.clone()) };
        let text = serde_json::to_string(&result).unwrap();
        assert_eq!(text, r#"{"type":"mcp_result","id":1,"content":[{"type":"text","text":"saved to x"}],"saved":{"path":"/t/q.csv","bytes":1284551,"lines":12004}}"#);
        assert_eq!(serde_json::from_str::<McpUp>(&text).unwrap(), result);
        let more = McpSaved { files: vec!["/t/q-2.png".into()], ..saved };
        assert_eq!(serde_json::to_value(&more).unwrap()["files"], json!(["/t/q-2.png"]));
        let plain: McpUp = serde_json::from_str(r#"{"type":"mcp_result","id":2,"content":[]}"#).unwrap();
        assert!(matches!(plain, McpUp::McpResult { saved: None, .. }));
    }

    #[test]
    fn a_down_server_answers_an_error_result() {
        let McpUp::McpResult { id, content, is_error, .. } = server_down_result(4, "docs", "restarts used up") else { panic!() };
        assert_eq!((id, is_error), (4, true));
        assert_eq!(McpContent::text_of(&content), "MCP server docs is down: restarts used up");
        assert_eq!(dropped_content_note("audio"), "[the server sent audio content, which is not shown]");
    }

    #[test]
    fn the_catalogue_groups_by_server_in_first_seen_order() {
        assert_eq!((group_of("calendar__create-event"), group_of("web-search")), ("calendar", "built-in"));
        assert_eq!(when_line("first\nsecond", "ignored"), "first");
        assert_eq!(when_line("", "List the events. More text."), "List the events");
        assert_eq!(when_line("", &"x".repeat(300)).chars().count(), CATALOGUE_WHEN_MAX);
        let text = catalogue([("web-search", "look".to_string()), ("calendar__a", "a".to_string()), ("fetch-url", "get".to_string()), ("calendar__b", "b".to_string())]);
        assert_eq!(text, "[built-in]\nweb-search: look\nfetch-url: get\n\n[calendar]\ncalendar__a: a\ncalendar__b: b");
        assert_eq!(catalogue([]), "");
    }

    #[test]
    fn the_protocol_follows_the_file_mode_one() {
        const { assert!(TOOLBOX_MCP_PROTOCOL > crate::file_session::TOOLBOX_FILE_MODE_PROTOCOL) };
    }
}

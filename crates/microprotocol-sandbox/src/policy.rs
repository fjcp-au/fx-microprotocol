//! The sandbox policy chain: the `[toolbox]` rules (first-match-wins, no
//! match = deny), their validation, and the placeholder grammars that expand
//! rule paths and `[toolbox.env]` values.
//!
//! Both enforcement surfaces (the seatbelt profile and the network proxy) see
//! the same merged list, so the order is consistent. Invalid rules refuse to
//! start, naming their file. See docs/technical-design.md ("Sandbox policy and
//! enforcement").

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use microprotocol_util::locations::{self, MICROSPACE_ENV_VAR};
use microprotocol_util::pyfmt::{repr, repr_str};
use microprotocol_util::roots::{self, PlaceholderError, Roots};

pub const SANDBOX_ACTIONS: [&str; 2] = ["allow", "deny"];
/// the ops a rule may have. `pty` and `unix-sockets` are since v6.2.0: an older toolbox does not know them and
/// fails closed on one, so a toolbox that compiles them is installed before a harness ships a default that uses them
pub const SANDBOX_OPS: [&str; 7] = ["files-read", "files-write", "files-*", "network", "pty", "unix-sockets", "*"];

/// the op that allows opening pseudo-terminals (`/dev/ptmx`, `/dev/ttys*`); it takes no path
pub const OP_PTY: &str = "pty";

/// the op that allows binding, listening and connecting Unix sockets under a directory; it takes that
/// directory as its path, which the harness resolves as it does a file rule's (`resolved`)
pub const OP_UNIX_SOCKETS: &str = "unix-sockets";
pub const SYMLINK_POLICIES: [&str; 3] = ["ok", "warn", "critical"];
pub const MISSING_POLICIES: [&str; 3] = ["ok", "warn", "critical"];
/// what a line naming a root with no value here does: `ok` leaves it out
/// quietly, `warn` (the default) leaves it out with a warning, `critical`
/// refuses to start
pub const UNDEFINED_POLICIES: [&str; 3] = ["ok", "warn", "critical"];

/// the feature name a toolbox reports (`--features`) when it reads a rule's `pattern`: a harness that holds
/// a pattern rule must not start a toolbox that lacks it, and refuses to start rather than leaving the rule
/// out (leaving out a deny fails open against the config). An older toolbox reads a files rule it does not
/// know the `pattern` of as its `path` alone, which is wider than the rule says
pub const TOOLBOX_FEATURE_PATTERN: &str = "rule-pattern";

/// the feature name a toolbox reports (`--features`) when it compiles a rule path of the [`PATH_ANYWHERE`] form
/// (`/**/.microspace/secrets/`). An older toolbox reads it as a literal path that exists nowhere, so a deny
/// of that form would match nothing: a harness that holds one must not start a toolbox that lacks the feature
pub const TOOLBOX_FEATURE_ANYWHERE: &str = "path-anywhere";

/// the lead of a rule path that means "under any directory": `/**/` then a relative path (`/**/.microspace/secrets/`)
/// matches that path below any directory of the file system, whatever its case (the file system's is
/// insensitive on macOS), and a trailing `/` makes it a directory (it ends the match at a `/` or the path's
/// end). Nothing is resolved: the rule's `resolved` is the path as written. See [`anywhere_path_error`]
pub const PATH_ANYWHERE: &str = "/**/";

/// the `secret` value a rule carries to admit a read of a `secrets/` directory, the only value there is
pub const SECRET_OK: &str = "ok";

/// the keys of a rule on the wire (`--rules` JSON and the proxy's rules line); a key not in this list is
/// refused by [`unknown_rule_keys_error`], so the next key added fails closed in any build from this one on,
/// and a harness checks a toolbox's `--features` before it sends the key
pub const RULE_WIRE_KEYS: &[&str] = &["action", "op", "path", "host", "port", "symlink", "missing", "source", "resolved", "private", "pattern"];

/// one rule of the chain; field names and order are the wire payload's
/// (`--rules` JSON).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxRule {
    pub action: String,
    pub op: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub host: Option<String>,
    /// None = any port ("*")
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default = "warn")]
    pub symlink: String,
    #[serde(default = "warn")]
    pub missing: String,
    /// "global" | "global-local" | "microspace" | "local" --- which config
    /// file (tier 1, 2, 3 or 4) the rule came from
    #[serde(default = "global")]
    pub source: String,
    /// the rule's path as the harness resolved it once, at startup (symlinks
    /// followed). The toolbox compiles from `resolved` and never re-resolves;
    /// it refuses a path rule without it. None, and omitted, for a rule
    /// with no path
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved: Option<String>,
    /// a network rule naming an exact host: that host may resolve to
    /// private addresses (the proxy's rebinding guard still covers every
    /// other host). False by default and omitted when false
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    /// a `files-*` rule: a regex the path the kernel sees must match (symlinks followed, so `/private/...`
    /// for a temp path), scoped by `path` when the rule has one; checked by [`pattern_error`]. None, and
    /// omitted, for a rule with no pattern (since v6.11.0: an older toolbox does not know the key)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// an allow that reaches a `secrets/` directory, deliberately (`secret = "ok"`): for the harness's own
    /// check of the chain, which also holds that only the user's own files may carry it. Never on the wire: the
    /// toolbox and the proxy do not read it (so it is not in [`RULE_WIRE_KEYS`]), and a rule read from the wire has
    /// it false
    #[serde(skip)]
    pub secret: bool,
}

fn warn() -> String {
    "warn".into()
}

fn global() -> String {
    "global".into()
}

impl SandboxRule {
    pub fn new(action: &str, op: &str) -> Self {
        SandboxRule {
            action: action.into(),
            op: op.into(),
            path: None,
            host: None,
            port: None,
            symlink: warn(),
            missing: warn(),
            source: global(),
            resolved: None,
            private: false,
            pattern: None,
            secret: false,
        }
    }

    pub fn with_secret_ok(mut self) -> Self {
        self.secret = true;
        self
    }

    pub fn with_pattern(mut self, pattern: &str) -> Self {
        self.pattern = Some(pattern.into());
        self
    }

    pub fn with_private(mut self) -> Self {
        self.private = true;
        self
    }

    pub fn with_resolved(mut self, resolved: &str) -> Self {
        self.resolved = Some(resolved.into());
        self
    }

    pub fn with_path(mut self, path: &str) -> Self {
        self.path = Some(path.into());
        self
    }

    pub fn with_host(mut self, host: &str, port: Option<u16>) -> Self {
        self.host = Some(host.into());
        self.port = port;
        self
    }
}

/// the human-facing label for which config file a rule came from (a
/// `config_tiers` source label).
pub fn where_label(source: &str) -> String {
    let user = |file: &str| locations::config_dir().join(file).to_string_lossy().into_owned();
    match source {
        // the dotdir's NAME, not its path: the label reads the same no matter
        // where the microspace root sits on disk
        "microspace" => format!("the microspace's {}/config.toml", locations::dotdir_name()),
        "local" => format!("the microspace's {}/config.local.toml", locations::dotdir_name()),
        "global-local" => user("microspace.local.toml"),
        "macrospace-microspace" => format!("the macrospace's {}/microspace.toml", locations::MACROSPACE_DOTDIR),
        "macrospace-microspace-local" => format!("the macrospace's {}/microspace.local.toml", locations::MACROSPACE_DOTDIR),
        "macrospace-user" => user("macrospace.toml"),
        "macrospace-user-local" => user("macrospace.local.toml"),
        "macrospace" => format!("the macrospace's {}/config.toml", locations::MACROSPACE_DOTDIR),
        "macrospace-local" => format!("the macrospace's {}/config.local.toml", locations::MACROSPACE_DOTDIR),
        PROVIDER_SOURCE => "a provider's api-url".to_string(),
        _ => user("microspace.toml"),
    }
}

fn sandbox_error(source: &str, index: usize, rule: &Value, msg: &str) -> String {
    format!("error: invalid sandbox rule #{index} in {}:\n  {}\n{msg}", where_label(source), repr(rule))
}

/// a path pasted into `(literal "...")` / `(subpath "...")` in the seatbelt
/// profile: a quote, backslash or control character in it is arbitrary profile
/// syntax, i.e. sandbox escape by path. every interpolation checks here and
/// fails closed --- rule paths, the toolbox binary, the script interpreter.
pub fn seatbelt_safe(path: &str) -> Result<(), String> {
    let mut bad: Vec<char> = path.chars().filter(|c| *c == '"' || *c == '\\' || c.is_control()).collect();
    if bad.is_empty() {
        return Ok(());
    }
    bad.sort();
    bad.dedup();
    let listed: Vec<String> = bad.iter().map(|c| repr_str(&c.to_string())).collect();
    Err(format!("must not contain seatbelt metacharacters {} (got {})", listed.join(" "), repr_str(path)))
}

/// the part of a rule path after [`PATH_ANYWHERE`], or None for any other path
pub fn anywhere_tail(path: &str) -> Option<&str> {
    path.strip_prefix(PATH_ANYWHERE)
}

/// what is wrong with a rule path of the [`PATH_ANYWHERE`] form, if anything (a path of another form is Ok): the
/// tail is a relative path of literal segments, each non-empty, not `.` or `..`, with no `*` (so no second
/// wildcard), and nothing the seatbelt profile cannot quote ([`seatbelt_safe`]); the toolbox escapes the rest
pub fn anywhere_path_error(path: &str) -> Result<(), String> {
    let Some(tail) = anywhere_tail(path) else { return Ok(()) };
    let bad = |why: &str| Err(format!("path {} is not a valid '/**/' path: {why} --- expected '/**/' then a relative path of plain segments, e.g. '/**/.microspace/secrets/'", repr_str(path)));
    if tail.is_empty() {
        return bad("nothing follows '/**/'");
    }
    for segment in tail.strip_suffix('/').unwrap_or(tail).split('/') {
        match segment {
            "" => return bad("an empty segment"),
            "." | ".." => return bad(&format!("a {} segment", repr_str(segment))),
            s if s.contains('*') => return bad("a `*` after the lead"),
            _ => {}
        }
    }
    seatbelt_safe(path)
}

/// what is wrong with a rule's `pattern`, if anything: it is not empty, has no `"` or control character (the
/// seatbelt profile quotes it, as it does a path: `seatbelt_safe` would also refuse a backslash, which a regex
/// needs, so it can't be reused), and compiles as a regex. A seatbelt regex that does not compile fails the
/// whole profile --- every sandboxed command dies at launch --- so this is the first filter, with the `regex`
/// crate's syntax, which is not seatbelt's; the final check is the toolbox's own `sandbox-exec` test.
///
/// A pattern is also held to a portable subset, so the `regex` crate (the viewer's advisory reading) and the
/// kernel's regex mean the same: ASCII only (the kernel reads bytes, the crate chars), POSIX ERE, with a backslash
/// only before one of [`PATTERN_ESCAPABLE`], no `(?` (flags, `(?:`), no unescaped `{` or `}` (since 6.14.0: the kernel
/// reads `n{2}o` as literal text, not a count; `\{` and `\}` are literal in both, and so are braces inside a bracket
/// expression), no quantifier right after a quantifier (which covers the lazy `*?`, `+?`, `??`), no empty
/// alternative or group (`a|`, `()`), and in a bracket expression
/// no backslash, no `[` (so no nested set or POSIX class) and no `&&`, `--` or `~~` (the crate's set operations). A
/// form both accept with different meanings (`\d`, `\w`, `\s`, `\b`, `\p{..}`, `(?i)`, `[a-z&&[^x]]`) could make a
/// deny match nothing under the kernel, which fails open; so each is refused
pub fn pattern_error(pattern: &str) -> Result<(), String> {
    if pattern.is_empty() {
        return Err("pattern must not be empty".into());
    }
    let mut bad: Vec<char> = pattern.chars().filter(|c| *c == '"' || c.is_control()).collect();
    if !bad.is_empty() {
        bad.sort();
        bad.dedup();
        let listed: Vec<String> = bad.iter().map(|c| repr_str(&c.to_string())).collect();
        return Err(format!("pattern must not contain {} (got {})", listed.join(" "), repr_str(pattern)));
    }
    portable_pattern_error(pattern)?;
    Regex::new(pattern).map_err(|e| format!("pattern {} is not a valid regex: {}", repr_str(pattern), e.to_string().replace('\n', " ")))?;
    Ok(())
}

/// what a backslash may precede in a rule's `pattern`: a metacharacter, and nothing that is a class or an assertion
pub const PATTERN_ESCAPABLE: &str = ". \\ / ( ) [ ] { } * + ? | ^ $";

/// the portable-subset check of [`pattern_error`]: Err names the first form refused and why
fn portable_pattern_error(pattern: &str) -> Result<(), String> {
    let refuse = |what: &str| Err(format!("pattern {} uses {what}, which the kernel's regex (POSIX ERE) reads differently from the regex crate; use a portable form: ASCII only, a backslash only before one of {PATTERN_ESCAPABLE}, no (?, no quantifier after a quantifier, no empty alternative, no nested [ or && -- ~~ in a bracket expression", repr_str(pattern)));
    let chars: Vec<char> = pattern.chars().collect();
    if chars.iter().any(|c| !c.is_ascii()) {
        return refuse("a non-ASCII character");
    }
    let escapable: Vec<char> = PATTERN_ESCAPABLE.split(' ').filter_map(|s| s.chars().next()).collect();
    // `quantified`: the last token was a quantifier; `at_start`: nothing yet in this alternative (a start, `(` or `|`)
    let (mut i, mut quantified, mut at_start) = (0, false, true);
    while i < chars.len() {
        let c = chars[i];
        let (mut next_quantified, mut next_start) = (false, false);
        match c {
            '\\' => match chars.get(i + 1) {
                None => return refuse("a trailing backslash"),
                Some(n) if escapable.contains(n) => i += 1,
                Some(n) => return refuse(&format!("`\\{n}`")),
            },
            '[' => {
                // a bracket expression: an optional ^, a ] first is a literal, then to the closing ]
                i += 1;
                if chars.get(i) == Some(&'^') {
                    i += 1;
                }
                if chars.get(i) == Some(&']') {
                    i += 1;
                }
                while i < chars.len() && chars[i] != ']' {
                    match chars[i] {
                        '\\' => return refuse("a backslash inside a bracket expression"),
                        '[' => return refuse("a `[` inside a bracket expression"),
                        s @ ('&' | '-' | '~') if chars.get(i + 1) == Some(&s) => {
                            return refuse(&format!("`{s}{s}` inside a bracket expression"));
                        }
                        _ => {}
                    }
                    i += 1;
                }
            }
            '(' if chars.get(i + 1) == Some(&'?') => return refuse("`(?`"),
            '(' => next_start = true,
            '|' => {
                if at_start {
                    return refuse("an empty alternative");
                }
                next_start = true;
            }
            ')' if at_start => return refuse("an empty group or alternative"),
            '{' | '}' => return refuse(&format!("an unescaped `{c}`")),
            '*' | '+' | '?' => {
                if quantified {
                    return refuse("a quantifier after a quantifier");
                }
                next_quantified = true;
            }
            _ => {}
        }
        quantified = next_quantified;
        at_start = next_start;
        i += 1;
    }
    if at_start && chars.last() == Some(&'|') {
        return refuse("an empty alternative");
    }
    Ok(())
}

fn host_pattern() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?:[*][.])?[a-z0-9](?:[a-z0-9-]*[a-z0-9])?(?:[.][a-z0-9](?:[a-z0-9-]*[a-z0-9])?)*$").unwrap()
    })
}

fn validated_host(source: &str, i: usize, rule: &Value, host: &Value) -> Result<String, String> {
    if host.as_str() == Some("*") {
        return Ok("*".into());
    }
    if let Some(h) = host.as_str() {
        let lowered = h.to_lowercase();
        if host_pattern().is_match(&lowered) {
            return Ok(lowered);
        }
        return Err(sandbox_error(source, i, rule, &format!(
            "host must be 'example.com', a '*.example.com' wildcard, or '*' (got {})", repr_str(&lowered))));
    }
    Err(sandbox_error(source, i, rule, &format!(
        "host must be 'example.com', a '*.example.com' wildcard, or '*' (got {})", repr(host))))
}

fn validated_port(source: &str, i: usize, rule: &Value, port: &Value) -> Result<Option<u16>, String> {
    match port {
        Value::String(s) if s == "*" => return Ok(None),
        Value::String(s) if s == "http" => return Ok(Some(80)),
        Value::String(s) if s == "https" => return Ok(Some(443)),
        Value::Number(n) => {
            if let Some(n) = n.as_i64().filter(|n| (1..=65_535).contains(n)) {
                return Ok(Some(n as u16));
            }
        }
        _ => {}
    }
    Err(sandbox_error(source, i, rule, &format!(
        "port must be 1..65535, 'http' (=80), 'https' (=443) or '*' (got {})", repr(port))))
}

/// parse one config file's `[toolbox] rules` value (TOML converted to JSON).
/// placeholders in paths are expanded against `env` (the toolbox env executed
/// so far) with the frozen microspace root pinned on top. A rule naming a
/// root with no value here is left out; its warning is dropped (use
/// [`parse_sandbox_rules_warned`] to show it).
pub fn parse_sandbox_rules(raw: Option<&Value>, source: &str, env: Option<&BTreeMap<String, String>>)
                           -> Result<Vec<SandboxRule>, String> {
    parse_sandbox_rules_warned(raw, source, env, &mut Vec::new())
}

/// [`parse_sandbox_rules`], each rule left out for a root with no value here
/// (`$(macrospace)` outside a macrospace) adding its warning to `warnings`,
/// unless the rule says `undefined = "ok"`; `undefined = "critical"` makes
/// it an error
pub fn parse_sandbox_rules_warned(raw: Option<&Value>, source: &str, env: Option<&BTreeMap<String, String>>,
                                  warnings: &mut Vec<String>) -> Result<Vec<SandboxRule>, String> {
    let raw = match raw {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(v) => v,
    };
    let Value::Array(items) = raw else {
        return Err(sandbox_error(source, 0, raw, "[toolbox] rules must be a list of { action = ..., op = ... } tables"));
    };

    let mut rules = Vec::new();
    for (idx, rule) in items.iter().enumerate() {
        let i = idx + 1;
        let Value::Object(table) = rule else {
            return Err(sandbox_error(source, i, rule,
                "each rule must be an inline table: { action = \"allow\", op = \"files-read\", path = \"...\" }"));
        };
        let known = ["action", "op", "path", "host", "port", "symlink", "missing", "undefined", "private", "pattern", "secret"];
        let mut unknown: Vec<&str> = table.keys().map(String::as_str).filter(|k| !known.contains(k)).collect();
        if !unknown.is_empty() {
            unknown.sort();
            return Err(sandbox_error(source, i, rule, &format!(
                "unknown key(s): {} --- expected action, op, path, host, port, symlink, missing, undefined, private, pattern, secret", unknown.join(", "))));
        }
        let get = |k: &str| table.get(k).filter(|v| !v.is_null());
        let action = get("action");
        let op = get("op");
        let action_s = action.and_then(Value::as_str).filter(|a| SANDBOX_ACTIONS.contains(a));
        let Some(action_s) = action_s else {
            return Err(sandbox_error(source, i, rule, &format!(
                "action must be 'allow' or 'deny' (got {})", repr(action.unwrap_or(&Value::Null)))));
        };
        let Some(op_s) = op.and_then(Value::as_str).filter(|o| SANDBOX_OPS.contains(o)) else {
            return Err(sandbox_error(source, i, rule, &format!(
                "unknown op {} --- expected: files-read, files-write, files-*, network, pty, unix-sockets, *", repr(op.unwrap_or(&Value::Null)))));
        };
        let (path, host, port, symlink, missing) = (get("path"), get("host"), get("port"), get("symlink"), get("missing"));
        let (private, undefined_policy) = (get("private"), get("undefined"));
        let pattern = get("pattern");
        if pattern.is_some() && !matches!(op_s, "files-read" | "files-write" | "files-*") {
            return Err(sandbox_error(source, i, rule, &format!(
                "op {} takes no pattern --- it is for a files-read, files-write or files-* rule", repr_str(op_s))));
        }
        if pattern.is_some() && action_s == "allow" {
            return Err(sandbox_error(source, i, rule, "a pattern is for a deny rule --- an allow by regex widens the sandbox in a way that is hard to read"));
        }
        if let Some(s) = get("secret") {
            if s.as_str() != Some(SECRET_OK) {
                return Err(sandbox_error(source, i, rule, &format!(
                    "secret must be {} (the only value; leave the key out otherwise) (got {})", repr_str(SECRET_OK), repr(s))));
            }
            if action_s != "allow" || !matches!(op_s, "files-read" | "files-write" | "files-*") {
                return Err(sandbox_error(source, i, rule,
                    "secret = \"ok\" is for an allow rule of a files-read, files-write or files-* op: it admits tool access to a secrets directory"));
            }
        }
        if undefined_policy.is_some() && !op_s.starts_with("files-") && op_s != OP_UNIX_SOCKETS {
            return Err(sandbox_error(source, i, rule, &format!("op {} takes no undefined --- it is for a path rule", repr_str(op_s))));
        }

        let mut out = SandboxRule::new(action_s, op_s);
        out.source = source.into();
        out.secret = get("secret").is_some();
        match op_s {
            "network" => {
                if path.is_some() || symlink.is_some() || missing.is_some() {
                    return Err(sandbox_error(source, i, rule, "network rules take no path --- they match by host and port"));
                }
                let Some(host) = host else {
                    return Err(sandbox_error(source, i, rule,
                        "network rules require host (\"example.com\", \"*.example.com\" or \"*\")"));
                };
                out.host = Some(validated_host(source, i, rule, host)?);
                let Some(port) = port else {
                    return Err(sandbox_error(source, i, rule, "network rules require port (1..65535, 'http', 'https' or '*')"));
                };
                out.port = validated_port(source, i, rule, port)?;
                if let Some(p) = private {
                    let Some(p) = p.as_bool() else {
                        return Err(sandbox_error(source, i, rule, &format!("private must be true or false (got {})", repr(p))));
                    };
                    if p {
                        if action_s != "allow" {
                            return Err(sandbox_error(source, i, rule,
                                "private = true is for an allow rule --- a deny rule has no use for it"));
                        }
                        if out.host.as_deref().is_some_and(|h| h.contains('*')) {
                            return Err(sandbox_error(source, i, rule,
                                "private = true needs an exact host --- a wildcard host can't reach private addresses"));
                        }
                        out = out.with_private();
                    }
                }
            }
            "*" => {
                if path.is_some() || host.is_some() || port.is_some() || symlink.is_some() || missing.is_some() {
                    return Err(sandbox_error(source, i, rule,
                        "op '*' matches every operation --- it takes no path, host, port or policy"));
                }
                if private.is_some() {
                    return Err(sandbox_error(source, i, rule, "op '*' takes no private --- it is for a network rule's exact host"));
                }
            }
            OP_PTY => {
                if path.is_some() || host.is_some() || port.is_some() || symlink.is_some() || missing.is_some() {
                    return Err(sandbox_error(source, i, rule,
                        "op 'pty' allows opening pseudo-terminals --- it takes no path, host, port or policy"));
                }
                if private.is_some() {
                    return Err(sandbox_error(source, i, rule, "op 'pty' takes no private --- it is for a network rule's exact host"));
                }
            }
            files_op => {
                if host.is_some() || port.is_some() {
                    return Err(sandbox_error(source, i, rule, &format!("{files_op} rules take path, not host or port")));
                }
                if private.is_some() {
                    return Err(sandbox_error(source, i, rule, &format!(
                        "{files_op} rules take no private --- it is for a network rule's exact host")));
                }
                if let Some(s) = symlink {
                    match s.as_str().filter(|s| SYMLINK_POLICIES.contains(s)) {
                        Some(s) => out.symlink = s.into(),
                        None => return Err(sandbox_error(source, i, rule, &format!(
                            "symlink must be {} (got {})", SYMLINK_POLICIES.join(" | "), repr(s)))),
                    }
                }
                if let Some(m) = missing {
                    match m.as_str().filter(|m| MISSING_POLICIES.contains(m)) {
                        Some(m) => out.missing = m.into(),
                        None => return Err(sandbox_error(source, i, rule, &format!(
                            "missing must be {} (got {})", MISSING_POLICIES.join(" | "), repr(m)))),
                    }
                }
                let undefined_policy = match undefined_policy {
                    None => "warn",
                    Some(u) => match u.as_str().filter(|u| UNDEFINED_POLICIES.contains(u)) {
                        Some(u) => u,
                        None => return Err(sandbox_error(source, i, rule, &format!(
                            "undefined must be {} (got {})", UNDEFINED_POLICIES.join(" | "), repr(u)))),
                    },
                };
                if let Some(p) = pattern {
                    let Some(p) = p.as_str() else {
                        return Err(sandbox_error(source, i, rule, &format!("pattern must be a string (got {})", repr(p))));
                    };
                    if let Err(msg) = pattern_error(p) {
                        return Err(sandbox_error(source, i, rule, &msg));
                    }
                    out.pattern = Some(p.into());
                }
                // a pattern rule's path is optional: it scopes the pattern
                let Some(raw_path) = path.and_then(Value::as_str) else {
                    if pattern.is_some() && path.is_none() {
                        rules.push(out);
                        continue;
                    }
                    return Err(sandbox_error(source, i, rule, &format!("{files_op} rules require path")));
                };
                // placeholders expand as the rule is parsed; a stray '$' or brace is a
                // syntax error and an unknown ${NAME} is an error: a grant that silently
                // binds to nothing is worse than one that refuses to start
                let mut expansion_env = BTreeMap::new();
                expansion_env.insert(MICROSPACE_ENV_VAR.to_string(), locations::microspace_root());
                if let Some(env) = env {
                    expansion_env.extend(env.iter().map(|(k, v)| (k.clone(), v.clone())));
                }
                let expanded = match expand_placeholders(raw_path, &expansion_env) {
                    Ok(expanded) => expanded,
                    // a known root with no value here: the rule acts as though absent
                    Err(PlaceholderError::NoValue(msg)) if undefined_policy != "critical" => {
                        if undefined_policy == "warn" {
                            warnings.push(no_value_warning(&format!("sandbox rule #{i}"), source, &msg));
                        }
                        continue;
                    }
                    Err(e) => return Err(sandbox_error(source, i, rule, &e.to_string())),
                };
                if let Err(e) = seatbelt_safe(&expanded) {
                    return Err(sandbox_error(source, i, rule, &format!("path {e}")));
                }
                if files_op == OP_UNIX_SOCKETS {
                    if let Err(msg) = unix_sockets_path_error(&expanded) {
                        return Err(sandbox_error(source, i, rule, &msg));
                    }
                }
                if let Err(msg) = anywhere_path_error(&expanded) {
                    return Err(sandbox_error(source, i, rule, &msg));
                }
                // a `/**/` path is deny only, for now: an allow of it has no use, and
                // what it would grant (every such name, anywhere) is too wide to reason about
                if action_s == "allow" && anywhere_tail(&expanded).is_some() {
                    return Err(sandbox_error(source, i, rule, "a '/**/' path is for a deny rule only, for now: an allow of every such name anywhere is refused"));
                }
                // a `/**/` path names no one path: there is nothing to follow or to find missing
                if anywhere_tail(&expanded).is_some() && (symlink.is_some() || missing.is_some()) {
                    return Err(sandbox_error(source, i, rule, &format!(
                        "a '/**/' path takes no {} --- it names no one path, so there is no link to follow and no path that is missing",
                        if symlink.is_some() { "symlink" } else { "missing" })));
                }
                out.path = Some(expanded);
            }
        }
        rules.push(out);
    }
    Ok(rules)
}

/// what is wrong with a `unix-sockets` rule's path, if anything: it is a directory, so it is absolute and ends
/// in `/` (`$/tmp/`, `$(tmp)/`: the suite's convention, a trailing `/` is a directory), and `*`, which files
/// rules take for everywhere, is not one
fn unix_sockets_path_error(path: &str) -> Result<(), String> {
    if path == "*" {
        return Err("op 'unix-sockets' takes a directory ($/tmp/, $(tmp)/), not '*'".into());
    }
    if anywhere_tail(path).is_some() {
        return Err("op 'unix-sockets' takes a directory ($/tmp/, $(tmp)/), not a '/**/' path".into());
    }
    if !path.starts_with('/') {
        return Err(format!("op 'unix-sockets' takes an absolute directory ($/tmp/, $(tmp)/), not {}", repr_str(path)));
    }
    if !path.ends_with('/') {
        return Err(format!("op 'unix-sockets' takes a directory, ending in '/' ($/tmp/, $(tmp)/), not {}", repr_str(path)));
    }
    Ok(())
}

/// the one op a `[harness] rules` entry may have
pub const HARNESS_RULE_OP: &str = "network";

/// the `source` of a rule derived from a provider's `api-url`
/// ([`provider_host_rule`])
pub const PROVIDER_SOURCE: &str = "provider";

/// parse one config file's `[harness] rules` value: the `[toolbox]` rule
/// shape, with `op = "network"` only (any other op is an error naming the
/// rule and the file)
pub fn parse_harness_rules(raw: Option<&Value>, source: &str) -> Result<Vec<SandboxRule>, String> {
    let items = match raw {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(items)) => items,
        Some(other) => {
            return Err(format!("error: invalid harness rules in {}:\n  {}\n[harness] rules must be a list of \
                               {{ action = ..., op = \"network\", host = ..., port = ... }} tables",
                               where_label(source), repr(other)))
        }
    };
    for (idx, rule) in items.iter().enumerate() {
        let op = rule.get("op").filter(|op| !op.is_null());
        if rule.is_object() && op.and_then(Value::as_str) != Some(HARNESS_RULE_OP) {
            return Err(format!("error: invalid harness rule #{} in {}:\n  {}\n[harness] rules take network rules only: \
                                op = \"network\" (got {})",
                               idx + 1, where_label(source), repr(rule), repr(op.unwrap_or(&Value::Null))));
        }
    }
    parse_sandbox_rules_warned(raw, source, None, &mut Vec::new())
}

/// the allow rule for a provider's `api-url`: its host and port (https 443,
/// http 80, an explicit port as given), the rest of the URL ignored. The
/// rule is `private` for an exact host that is local by its name or its
/// address: `localhost`, `*.localhost`, a loopback, private or link-local
/// IPv4 literal (a model server on this machine or LAN); any other host that
/// resolves to a private address needs its own `[harness] rules` entry. An
/// error for a URL that is not http(s), has no host or a bad port, or whose
/// host is an IPv6 literal or not a plain host name
pub fn provider_host_rule(api_url: &str) -> Result<SandboxRule, String> {
    let bad = |why: &str| Err(format!("error: api-url {} {why}", repr_str(api_url)));
    let url = api_url.trim();
    let (default_port, rest) = if let Some(rest) = strip_scheme(url, "https") {
        (443, rest)
    } else if let Some(rest) = strip_scheme(url, "http") {
        (80, rest)
    } else {
        return bad("must start with http:// or https://");
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit('@').next().unwrap_or("");
    if authority.starts_with('[') {
        return bad("names an IPv6 address: use a host name, or a [harness] rules entry");
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => match port.parse::<u16>().ok().filter(|p| *p != 0) {
            Some(port) => (host, port),
            None => return bad(&format!("has a bad port {} (expected 1..65535)", repr_str(port))),
        },
        None => (authority, default_port),
    };
    let host = host.to_lowercase();
    if host.is_empty() {
        return bad("has no host");
    }
    if !host_pattern().is_match(&host) || host.starts_with("*.") {
        return bad(&format!("has a host {} that is not a plain host name", repr_str(&host)));
    }
    let mut rule = SandboxRule::new("allow", "network").with_host(&host, Some(port));
    rule.source = PROVIDER_SOURCE.into();
    Ok(if is_local_host(&host) { rule.with_private() } else { rule })
}

/// [`provider_host_rule`] for each URL, in order, an equal rule kept once
pub fn provider_host_rules(api_urls: &[&str]) -> Result<Vec<SandboxRule>, String> {
    let mut rules: Vec<SandboxRule> = Vec::new();
    for url in api_urls {
        let rule = provider_host_rule(url)?;
        if !rules.contains(&rule) {
            rules.push(rule);
        }
    }
    Ok(rules)
}

/// `url` without its `scheme://` (the scheme matched case-insensitively)
fn strip_scheme<'a>(url: &'a str, scheme: &str) -> Option<&'a str> {
    let head = url.get(..scheme.len() + 3)?;
    (head[..scheme.len()].eq_ignore_ascii_case(scheme) && &head[scheme.len()..] == "://").then(|| &url[scheme.len() + 3..])
}

/// a host that is this machine or this network by its name or address
fn is_local_host(host: &str) -> bool {
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| {
        // 100.64.0.0/10 is the shared (carrier-grade NAT) range Tailscale uses
        let tailnet = ip.octets()[0] == 100 && (ip.octets()[1] & 0xC0) == 0x40;
        ip.is_loopback() || ip.is_private() || ip.is_link_local() || tailnet
    })
}

/// the warning for a config line left out because it names a root with no
/// value here; `what` names the line (`sandbox rule #3`, `[toolbox.env] CACHE`)
pub fn no_value_warning(what: &str, source: &str, msg: &str) -> String {
    format!("warning: {what} in {} is left out: {msg} (undefined = \"ok\" on it silences this)", where_label(source))
}

fn undefined(name: &str) -> PlaceholderError {
    PlaceholderError::Undefined(format!(
        "${{{name}}} is not defined --- it must be a [toolbox.env] name or a variable of the outside \
         environment (names are conventionally [A-Za-z_][A-Za-z0-9_]*)"))
}

fn bad_name(name: &str, text: &str) -> PlaceholderError {
    PlaceholderError::Syntax(format!(
        "invalid env var name {} in {} --- expected ${{NAME}} with NAME free of '$', braces and '/'",
        repr_str(name), repr_str(text)))
}

fn unterminated(text: &str) -> PlaceholderError {
    PlaceholderError::Syntax(format!("unterminated '${{' in {} --- expected ${{NAME}}}}", repr_str(text)))
}

/// expand a rule path against the path grammar: a root (`$(name)`, `$/`,
/// `~/` or `/`) at position 0 only, `${NAME}` occupying a whole path segment,
/// and any other `$`, parenthesis or brace a syntax error.
/// inserted values are never re-scanned. The roots expand
/// against `env` ([`Roots::from_env`]): its `MICA_MICROSPACE_ROOT` if set,
/// else the frozen root. docs/technical-design.md carries the grammar.
pub fn expand_placeholders(text: &str, env: &BTreeMap<String, String>) -> Result<String, PlaceholderError> {
    let roots = Roots::from_env(env);
    PathParser { text, chars: text.char_indices().collect(), env, roots, out: String::new(), i: 0, recipe: false, role: None }.parse()
}

/// (since v8.20.0) [`expand_placeholders`] for a prompt recipe's path: the same grammar, and
/// `$(role)` may fill a whole path segment after the root (`$(user-config)/roles/$(role)/AGENTS.md`).
/// - `role` is the agent's role
/// - `None` (an agent with no role), or a name that is not a folder name (`roots::is_role_name`), gives
///   [`PlaceholderError::NoValue`], which a recipe line's `undefined=ok` leaves out; nothing of a bad name is expanded
/// - `$(role)` glued to other text, or first in the path, is a `Syntax` error: the recipe author's
/// - only the recipe has it: sandbox rules, tool paths and config values keep today's grammar
pub fn expand_recipe_path(text: &str, env: &BTreeMap<String, String>, role: Option<&str>) -> Result<String, PlaceholderError> {
    let roots = Roots::from_env(env);
    PathParser { text, chars: text.char_indices().collect(), env, roots, out: String::new(), i: 0, recipe: true, role }.parse()
}

/// expand a `[toolbox.env]` text value: `${NAME}` and `$(name)` substitution
/// anywhere --- the short forms `$/` and `~/` do not exist here, and any
/// other '$', '{' or '}' is an error.
pub fn expand_text_value(value: &str, env: &BTreeMap<String, String>) -> Result<String, PlaceholderError> {
    let chars: Vec<char> = value.chars().collect();
    let mut out = String::new();
    let mut roots = None;
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' && chars.get(i + 1) == Some(&'(') {
            let rest: String = chars[i..].iter().collect();
            let (name, after) = roots::split_root(&rest)?.expect("starts with $(");
            let roots = roots.get_or_insert_with(|| Roots::from_env(env));
            out.push_str(&roots.value(name)?);
            i = chars.len() - after.chars().count();
            continue;
        }
        if chars[i] == '$' && chars.get(i + 1) == Some(&'{') {
            let close = chars[i + 2..].iter().position(|c| *c == '}').map(|p| p + i + 2);
            let Some(close) = close else { return Err(unterminated(value)) };
            let name: String = chars[i + 2..close].iter().collect();
            if name.is_empty() || name.chars().any(|c| "${}/".contains(c)) {
                return Err(bad_name(&name, value));
            }
            match env.get(&name) {
                Some(v) => out.push_str(v),
                None => return Err(undefined(&name)),
            }
            i = close + 1;
        } else if "${}".contains(chars[i]) {
            return Err(PlaceholderError::Syntax(format!(
                "stray {} in {} --- text values substitute ${{NAME}} and $(name) only",
                repr_str(&chars[i].to_string()), repr_str(value))));
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    Ok(out)
}

/// recursive descent over the path grammar: one method per production; EBNF
/// repetition compiles to a loop, choice to if/else; one char of lookahead
/// decides every choice, so no backtracking exists.
struct PathParser<'a> {
    text: &'a str,
    chars: Vec<(usize, char)>,
    env: &'a BTreeMap<String, String>,
    roots: Roots,
    out: String,
    i: usize,
    /// a prompt recipe's path: `$(role)` may fill a whole segment
    recipe: bool,
    role: Option<&'a str>,
}

impl PathParser<'_> {
    /// `$(role)` as a whole path segment (recipe paths only): the agent's role, or no value when it has none
    fn role_segment(&mut self) -> Result<(), PlaceholderError> {
        let end = self.i + "$(role)".chars().count();
        if self.chars.get(end).is_some_and(|(_, c)| *c != '/') {
            return Err(PlaceholderError::Syntax(format!(
                "$(role) fills a whole path segment: {} --- expected .../$(role)/...", repr_str(self.text))));
        }
        let Some(role) = self.role else {
            return Err(PlaceholderError::NoValue("$(role) has no value here: the agent has no role".to_string()));
        };
        if !roots::is_role_name(role) {
            // no value, not a syntax error: the agent's role has no folder, so the line is left out and the prompt builds
            return Err(PlaceholderError::NoValue(format!(
                "$(role) has no value here: the role {} is not a folder name (letters, digits, '-' and '_', starting with a letter or digit)",
                repr_str(role))));
        }
        self.out.push_str(role);
        self.i = end;
        Ok(())
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.i).map(|(_, c)| *c)
    }

    fn rest(&self) -> &str {
        match self.chars.get(self.i) {
            Some((byte, _)) => &self.text[*byte..],
            None => "",
        }
    }

    fn starts_with(&self, s: &str) -> bool {
        self.rest().starts_with(s)
    }

    /// path = path-prefix, [ path-suffix ]
    fn parse(mut self) -> Result<String, PlaceholderError> {
        if self.root_ref()? {
            if self.peek().is_some_and(|c| c != '/') {
                self.path_part()?;
            }
        } else if !self.path_part()? {
            return Err(PlaceholderError::Syntax(format!(
                "{} does not start a valid path --- expected $(name), $/, ~/, /, a literal segment or ${{NAME}}",
                repr_str(self.text))));
        }
        while self.separator() {
            if !self.path_part()? {
                break; // [ path-separator ] trailing
            }
        }
        if self.i < self.chars.len() {
            return Err(PlaceholderError::Syntax(format!(
                "unexpected {} in {} --- a path segment is all-literal or all ${{NAME}} refs, joined by '/'",
                repr_str(self.rest()), repr_str(self.text))));
        }
        Ok(self.out)
    }

    /// root-ref: named-root-ref | sys-root-ref | ws-root-ref | home-ref (position 0 only).
    /// an unset or empty HOME is an error: `~/.ssh/` must never quietly become `/.ssh/`
    fn root_ref(&mut self) -> Result<bool, PlaceholderError> {
        if let Some((name, after)) = roots::split_root(self.rest())? {
            if !after.is_empty() && !after.starts_with('/') {
                return Err(PlaceholderError::Syntax(format!(
                    "a root stands alone before '/': {} --- expected $({name})/...", repr_str(self.text))));
            }
            let (value, left) = (self.roots.value(name)?, after.chars().count());
            self.out.push_str(&value);
            self.i = self.chars.len() - left;
        } else if self.starts_with("$/") {
            self.out.push_str(&format!("{}/", self.roots.microspace));
            self.i += 2;
        } else if self.starts_with("~/") {
            let home = self.env.get("HOME").map(|h| h.trim_end_matches('/')).filter(|h| !h.is_empty());
            let Some(home) = home else {
                return Err(PlaceholderError::Undefined(format!(
                    "{} needs HOME, which is unset or empty (or '/') --- '~/' cannot expand", repr_str(self.text))));
            };
            self.out.push_str(&format!("{home}/"));
            self.i += 2;
        } else if self.peek() == Some('/') {
            self.out.push('/');
            self.i += 1;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    /// path-part: path-literal | env-var-refs
    fn path_part(&mut self) -> Result<bool, PlaceholderError> {
        if self.starts_with("${") {
            self.env_var_refs()?;
            return Ok(true);
        }
        if self.recipe && self.starts_with("$(role)") {
            self.role_segment()?;
            return Ok(true);
        }
        if self.starts_with("$(") || self.starts_with("$$") {
            return Err(PlaceholderError::Syntax(format!(
                "a root comes first in a path: {} --- $(name), $/ and ~/ only at the start", repr_str(self.text))));
        }
        if self.peek().is_some_and(|c| !"${}/".contains(c)) {
            while let Some(c) = self.peek().filter(|c| !"${}/".contains(*c)) {
                self.out.push(c);
                self.i += 1;
            }
            return Ok(true);
        }
        Ok(false)
    }

    /// env-var-refs: env-var-ref, { env-var-ref } --- refs glue freely
    fn env_var_refs(&mut self) -> Result<(), PlaceholderError> {
        while self.starts_with("${") {
            let close = self.chars[self.i + 2..].iter().position(|(_, c)| *c == '}').map(|p| p + self.i + 2);
            let Some(close) = close else { return Err(unterminated(self.text)) };
            let name: String = self.chars[self.i + 2..close].iter().map(|(_, c)| *c).collect();
            if name.is_empty() || name.chars().any(|c| "${}/".contains(c)) {
                return Err(bad_name(&name, self.text));
            }
            match self.env.get(&name) {
                Some(v) => self.out.push_str(v),
                None => return Err(undefined(&name)),
            }
            self.i = close + 1;
        }
        Ok(())
    }

    /// path-separator: '/', { '/' }
    fn separator(&mut self) -> bool {
        if self.peek() != Some('/') {
            return false;
        }
        while self.peek() == Some('/') {
            self.out.push('/');
            self.i += 1;
        }
        true
    }
}

/// a rules path value, resolved for seatbelt compilation: (semi-resolved,
/// resolved). the semi form is `~` expanded, made absolute and lexically
/// normalized --- exactly what the user wrote; the resolved form follows every
/// symlink to the canonical path the kernel judges file opens at. differing
/// forms mean the config's path is not the path that ends up in the profile.
pub fn resolve_rule_path(path: &str) -> (String, String) {
    if anywhere_tail(path).is_some() {
        return (path.to_string(), path.to_string());
    }
    let semi = locations::absolute(Path::new(&locations::expanduser(path)));
    let resolved = locations::realpath(&semi);
    (semi.to_string_lossy().into_owned(), resolved.to_string_lossy().into_owned())
}

/// does the chain contain any rule that could allow network traffic?
pub fn could_allow_network(rules: &[SandboxRule]) -> bool {
    rules.iter().any(|r| (r.op == "network" || r.op == "*") && r.action == "allow")
}

/// the first write allow of the chain that could cover `path` or a folder above it (since v7.18.0), so
/// some write may try to replace the link at `path`; None when no allow does. Conservative on purpose:
///
/// - **Write allows** are `files-write`, `files-*` and `*` rules; a deny is not weighed, even one ahead
///   of a broad allow, and an extra find costs nothing
/// - **A path rule** covers what it names and everything below it: it counts when its path is `path` or
///   a folder above it; a rule that names something below `path` does not
/// - **A rule with no path** covers every path
/// - **An anywhere rule** (`/**/` and a tail) counts when `path`, or a folder above it, ends with the tail
/// - **A trailing `/`** on `path` or a rule's path is ignored; a rule's resolved path counts as well as its own
/// - **`path` is compared lexically:** the caller passes it with its parent folder resolved, as `Declared`
///   does; a link reached through a linked parent can miss a warning, which is safe, the fence being the guard
/// - **A rule's regex `pattern` is ignored:** it counts by its path scope alone, which only over-counts
pub fn could_allow_write<'a>(rules: &'a [SandboxRule], path: &str) -> Option<&'a SandboxRule> {
    let path = std::path::Path::new(path.trim_end_matches('/'));
    rules.iter().find(|r| r.action == "allow" && matches!(r.op.as_str(), "files-write" | "files-*" | "*") && rule_may_cover(r, path))
}

fn rule_may_cover(rule: &SandboxRule, path: &std::path::Path) -> bool {
    let Some(own) = rule.path.as_deref() else { return true };
    if let Some(tail) = anywhere_tail(own) {
        let tail: Vec<_> = std::path::Path::new(tail.trim_end_matches('/')).components().collect();
        let parts: Vec<_> = path.components().collect();
        return (tail.len()..=parts.len()).any(|end| parts[..end].ends_with(&tail));
    }
    [Some(own), rule.resolved.as_deref()].into_iter().flatten().any(|rule_path| path.starts_with(rule_path.trim_end_matches('/')))
}

/// the chain as one JSON string --- the argv payload that carries a session's
/// frozen rules to the toolbox process (it never re-reads config); the proxy
/// gets its share on stdin instead (`proxy_wire::rules_line`).
pub fn rules_to_json(rules: &[SandboxRule]) -> String {
    serde_json::to_string(rules).expect("rules serialize")
}

/// the chain from the `--rules` JSON, each rule of the ops v6.2.0 adds checked as the harness sends it: a
/// `pty` rule has no path, host, port or `resolved`; a `unix-sockets` rule has an absolute `path` and an
/// absolute `resolved` (the harness resolves it once, as for a file rule), and no host or port. Every other
/// rule is read as it always was: its checks are the config parser's, and the toolbox's own
pub fn rules_from_json(text: &str) -> Result<Vec<SandboxRule>, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if !value.is_array() {
        return Err("rules payload must be a JSON list".into());
    }
    if let Some(err) = unknown_rule_keys_error(&value) {
        return Err(err);
    }
    let rules: Vec<SandboxRule> = serde_json::from_value(value).map_err(|e| e.to_string())?;
    for (idx, rule) in rules.iter().enumerate() {
        wire_rule_error(rule).map_err(|msg| format!("rule #{}: {msg}", idx + 1))?;
    }
    Ok(rules)
}

/// why a list of rules (the `--rules` JSON, or the proxy's `rules` and `core_rules`) is refused for a key this
/// build does not know, or None: each rule's keys must be in [`RULE_WIRE_KEYS`] (a rule that is not an object
/// is left to the decoder). A key an older sender never wrote is no concern; a key a newer one adds would
/// otherwise be dropped, and a rule read as wider than it was written
pub fn unknown_rule_keys_error(list: &Value) -> Option<String> {
    for (idx, rule) in list.as_array()?.iter().enumerate() {
        let Some(table) = rule.as_object() else { continue };
        let mut unknown: Vec<&str> = table.keys().map(String::as_str).filter(|k| !RULE_WIRE_KEYS.contains(k)).collect();
        if !unknown.is_empty() {
            unknown.sort();
            return Some(format!("rule #{}: unknown key(s): {} --- this build does not know them, and would read the rule as wider than it is written", idx + 1, unknown.join(", ")));
        }
    }
    None
}

fn wire_rule_error(rule: &SandboxRule) -> Result<(), String> {
    let (op, host_or_port) = (rule.op.as_str(), rule.host.is_some() || rule.port.is_some() || rule.private);
    if let Some(pattern) = rule.pattern.as_deref() {
        if !matches!(op, "files-read" | "files-write" | "files-*") {
            return Err(format!("op {} takes no pattern", repr_str(op)));
        }
        if rule.action == "allow" {
            return Err("a pattern is for a deny rule".into());
        }
        if host_or_port {
            return Err(format!("op {} takes a path and a pattern, not a host or port", repr_str(op)));
        }
        pattern_error(pattern)?;
    }
    if let Some(path) = rule.path.as_deref() {
        anywhere_path_error(path)?;
    }
    match op {
        OP_PTY if rule.path.is_some() || rule.resolved.is_some() || host_or_port => Err("op 'pty' takes no path, host or port".into()),
        OP_UNIX_SOCKETS => {
            if host_or_port {
                return Err("op 'unix-sockets' takes a path, not a host or port".into());
            }
            let Some(path) = rule.path.as_deref() else { return Err("op 'unix-sockets' requires a path".into()) };
            unix_sockets_path_error(path)?;
            // the resolved form is the canonical path, which has no trailing `/`: only its being absolute is checked
            match rule.resolved.as_deref() {
                Some(resolved) if !resolved.starts_with('/') => Err(format!("op 'unix-sockets' resolved path {} is not absolute", repr_str(resolved))),
                Some(_) => Ok(()),
                None => Err("op 'unix-sockets' requires its resolved path --- the harness sends one with every path rule".into()),
            }
        }
        _ => Ok(()),
    }
}

/// one `[toolbox.env]` row, fully expanded (parsing lives in the harness).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxEnvEntry {
    pub value: String,
    /// "ok" | "warn" | "critical" --- what clobbering a host env var does
    pub override_policy: String,
    /// "text" | "path" --- which grammar expanded the value
    pub kind: String,
    pub source: String,
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_write_allow_above_at_or_without_a_path_could_replace_a_link_and_one_below_or_a_deny_could_not() {
        let allow = |op: &str, path: &str| SandboxRule::new("allow", op).with_path(path);
        let link = "/home/f/.config/fx/rules/";
        for rule in [allow("files-write", "/home/f/"), allow("files-*", "/home/f/.config/fx/rules"), allow("files-write", "/home/f/.config/fx/rules/"), SandboxRule::new("allow", "*")] {
            assert_eq!(could_allow_write(std::slice::from_ref(&rule), link), Some(&rule), "{rule:?}");
        }
        let below = allow("files-write", "/home/f/.config/fx/rules/sub/");
        let sibling = allow("files-write", "/home/f/.config/fx/rules-other/");
        let deny = SandboxRule::new("deny", "files-write").with_path("/home/f/");
        assert_eq!(could_allow_write(&[below, sibling, deny, allow("files-read", "/home/f/"), allow("network", "/home/f/")], link), None);
    }

    #[test]
    fn a_deny_ahead_of_an_allow_does_not_hide_it_and_the_first_allow_is_returned() {
        let deny = SandboxRule::new("deny", "files-write").with_path("/a/");
        let first = SandboxRule::new("allow", "files-write").with_path("/a/");
        let second = SandboxRule::new("allow", "files-write").with_path("/");
        let rules = [deny, first.clone(), second];
        assert_eq!(could_allow_write(&rules, "/a/b"), Some(&first));
    }

    #[test]
    fn an_anywhere_allow_counts_when_the_path_or_a_folder_above_ends_with_its_tail() {
        let rule = SandboxRule::new("allow", "files-write").with_path("/**/.microspace/skills/");
        assert!(could_allow_write(std::slice::from_ref(&rule), "/x/y/.microspace/skills/s1").is_some());
        assert!(could_allow_write(std::slice::from_ref(&rule), "/x/y/.microspace/skills").is_some());
        assert!(could_allow_write(&[rule], "/x/y/.microspace").is_none());
    }

    #[test]
    fn a_resolved_path_counts_too() {
        let rule = SandboxRule::new("allow", "files-write").with_path("/tmp/").with_resolved("/private/tmp/");
        assert!(could_allow_write(&[rule], "/private/tmp/x/link").is_some());
    }

    use super::*;
    use serde_json::json;

    fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        let mut e: BTreeMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        e.insert(MICROSPACE_ENV_VAR.into(), "/ms".into());
        e
    }

    #[test]
    fn a_recipe_path_takes_the_role_as_a_whole_segment() {
        let e = env(&[("HOME", "/home/f")]);
        let recipe = |text: &str, role: Option<&str>| expand_recipe_path(text, &e, role);
        assert_eq!(recipe("$(user-config)/roles/$(role)/AGENTS.md", Some("engineer")).unwrap(), "/home/f/.config/fx-agents/roles/engineer/AGENTS.md");
        assert_eq!(recipe("$(user-config)/roles/$(role)", Some("design-reviewer")).unwrap(), "/home/f/.config/fx-agents/roles/design-reviewer");
        assert_eq!(recipe("$(user-config)/roles.local/$(role)/rules/", Some("gate")).unwrap(), "/home/f/.config/fx-agents/roles.local/gate/rules/");
        // no role: no value, so the line's `undefined=ok` leaves it out; the paths without `$(role)` still expand
        assert!(matches!(recipe("$(user-config)/roles/$(role)/AGENTS.md", None), Err(PlaceholderError::NoValue(_))));
        assert_eq!(recipe("$(user-config)/AGENTS.md", None).unwrap(), "/home/f/.config/fx-agents/AGENTS.md");
        // a whole segment only: never glued to other text, never first
        for bad in ["$(user-config)/roles/x$(role)", "$(user-config)/roles/$(role)x", "$(user-config)/roles/${HOME}$(role)", "$(role)/x"] {
            assert!(recipe(bad, Some("engineer")).is_err(), "{bad}");
        }
        // a role that is no folder name (the wire carries any string) has no value, so the line is left out and the
        // prompt builds; nothing of it is expanded, so nothing climbs out of roles/ or adds a segment
        for bad in ["", ".", "..", "../x", "a/b", "a b", "-x", "a\0b", "é"] {
            assert!(matches!(recipe("$(user-config)/roles/$(role)", Some(bad)), Err(PlaceholderError::NoValue(_))), "{bad:?}");
        }
    }

    #[test]
    fn the_role_is_the_recipes_alone() {
        // sandbox rules, tool paths and config values keep today's grammar: `$(role)` is no root and no segment there
        let e = env(&[("HOME", "/home/f")]);
        for text in ["$(user-config)/roles/$(role)/AGENTS.md", "$(role)/x", "/a/$(role)"] {
            assert!(expand_placeholders(text, &e).is_err(), "{text}");
        }
        assert!(matches!(expand_placeholders("$(role)/x", &e), Err(PlaceholderError::UnknownRoot(_))));
        assert!(expand_text_value("$(role)", &e).is_err());
    }

    #[test]
    fn path_grammar() {
        let e = env(&[("HOME", "/home/f"), ("X", "x1"), ("Y", "y$2")]);
        assert_eq!(expand_placeholders("$/", &e).unwrap(), "/ms/");
        // /ms has no .microspace/: `$(microspace-config)` is its anonymous state dir; a real microspace's is its dotdir
        let anonymous = locations::anonymous_state_dir("/ms").join("rules/").to_string_lossy().into_owned();
        assert_eq!(expand_placeholders("$(microspace-config)/rules/", &e).unwrap(), anonymous);
        let ms = tempfile::tempdir().unwrap();
        std::fs::create_dir(ms.path().join(".microspace")).unwrap();
        let root = ms.path().to_string_lossy().into_owned();
        let mut real = e.clone();
        real.insert(MICROSPACE_ENV_VAR.into(), root.clone());
        assert_eq!(expand_placeholders("$(microspace-config)/rules/", &real).unwrap(), format!("{root}/.microspace/rules/"));
        assert_eq!(expand_placeholders("$(microspace-config)", &real).unwrap(), format!("{root}/.microspace"));
        // the long forms; ${NAME} segments after a root as after $/
        assert_eq!(expand_placeholders("$(tmp)/${X}/", &e).unwrap(), "/ms/tmp/x1/");
        assert_eq!(expand_placeholders("$(microspace)//a", &e).unwrap(), "/ms//a");
        assert_eq!(expand_placeholders("$(user-cache)/uv", &e).unwrap(), "/home/f/.cache/fx-agents/uv");
        assert_eq!(expand_placeholders("$(home)/.ssh/", &e).unwrap(), "/home/f/.ssh/");
        assert!(matches!(expand_placeholders("$(macrospace)/docs/", &e), Err(PlaceholderError::NoValue(_))));
        assert!(matches!(expand_placeholders("$(nosuchroot)/x", &e), Err(PlaceholderError::UnknownRoot(_))));
        // a root comes first, alone before '/'
        for bad in ["/a/$(tmp)/b", "$(tmp)x", "$(tmp", "a/$$/b"] {
            assert!(matches!(expand_placeholders(bad, &e), Err(PlaceholderError::Syntax(_))), "{bad}");
        }
        assert_eq!(expand_placeholders("~/.ssh/", &e).unwrap(), "/home/f/.ssh/");
        assert_eq!(expand_placeholders("/a//${X}${Y}/b", &e).unwrap(), "/a//x1y$2/b");
        assert_eq!(expand_placeholders("rel/${X}", &e).unwrap(), "rel/x1");
        assert_eq!(expand_placeholders("$/tmp", &e).unwrap(), "/ms/tmp");
        assert!(matches!(expand_placeholders("a${X}b", &e), Err(PlaceholderError::Syntax(_))));
        assert!(matches!(expand_placeholders("${NOPE}", &e), Err(PlaceholderError::Undefined(_))));
        assert!(matches!(expand_placeholders("/a/$b", &e), Err(PlaceholderError::Syntax(_))));
        assert!(matches!(expand_placeholders("", &e), Err(PlaceholderError::Syntax(_))));
        assert!(matches!(expand_placeholders("/a/${X", &e), Err(PlaceholderError::Syntax(_))));
        assert_eq!(expand_placeholders("~/.ssh/", &env(&[("HOME", "/home/f/")])).unwrap(), "/home/f/.ssh/");
        for home in [None, Some(""), Some("/")] {
            let e = env(&home.map(|h| vec![("HOME", h)]).unwrap_or_default());
            assert!(matches!(expand_placeholders("~/.ssh/", &e), Err(PlaceholderError::Undefined(_))), "{home:?}");
        }
    }

    #[test]
    fn text_grammar() {
        let e = env(&[("A", "1")]);
        assert_eq!(expand_text_value("-o x=${A}", &e).unwrap(), "-o x=1");
        assert_eq!(expand_text_value("", &e).unwrap(), "");
        assert!(expand_text_value("$A", &e).is_err());
        assert!(expand_text_value("}", &e).is_err());
        assert_eq!(expand_text_value("a$b", &e).unwrap_err().to_string(),
                   "stray '$' in 'a$b' --- text values substitute ${NAME} and $(name) only");
        // the roots expand anywhere in a text value; the short forms don't exist there
        let h = env(&[("HOME", "/home/f")]);
        assert_eq!(expand_text_value("-o c=$(user-cache)/x,t=$(tmp)", &h).unwrap(), "-o c=/home/f/.cache/fx-agents/x,t=/ms/tmp");
        assert!(matches!(expand_text_value("x=$(macrospace)", &h), Err(PlaceholderError::NoValue(_))));
        assert!(matches!(expand_text_value("$(nope)", &h), Err(PlaceholderError::UnknownRoot(_))));
        assert!(matches!(expand_text_value("$(tmp", &h), Err(PlaceholderError::Syntax(_))));
        assert_eq!(expand_text_value("$/x ~/y", &h).unwrap_err().to_string(),
                   "stray '$' in '$/x ~/y' --- text values substitute ${NAME} and $(name) only");
    }

    #[test]
    fn rule_validation() {
        locations::freeze_microspace(Some("/"));
        let rules = parse_sandbox_rules(Some(&json!([
            {"action": "allow", "op": "network", "host": "API.Example.com", "port": "https"},
            {"action": "deny", "op": "*"},
            {"action": "allow", "op": "files-read", "path": "/etc/", "symlink": "ok"},
        ])), "global", None).unwrap();
        assert_eq!(rules[0].host.as_deref(), Some("api.example.com"));
        assert_eq!(rules[0].port, Some(443));
        assert_eq!(rules[2].symlink, "ok");
        // "*" is a path: everywhere (the testkit's default read rule); "/" stays the root node alone
        let star = parse_sandbox_rules(Some(&json!([{"action": "allow", "op": "files-read", "path": "*"}])), "global", None).unwrap();
        assert_eq!(star[0].path.as_deref(), Some("*"));
        let err = parse_sandbox_rules(Some(&json!([{"action": "allow", "op": "network", "host": "x", "port": 0}])),
                                      "microspace", None).unwrap_err();
        assert!(err.contains("invalid sandbox rule #1 in the microspace's .microspace/config.toml:\n  {'action': 'allow', 'op': 'network', 'host': 'x', 'port': 0}\nport must be 1..65535"), "{err}");
        let err = parse_sandbox_rules(Some(&json!([{"action": "allow", "op": "files-read", "path": "/a\"b"}])),
                                      "global", None).unwrap_err();
        assert!(err.ends_with("path must not contain seatbelt metacharacters '\"' (got '/a\"b')"), "{err}");
        let err = parse_sandbox_rules(Some(&json!([{"action": "allow", "op": "files-read", "path": "/x", "bogus": 1}])),
                                      "global", None).unwrap_err();
        assert!(err.contains("unknown key(s): bogus"));
    }

    #[test]
    fn a_rule_naming_a_root_with_no_value_is_left_out_as_its_undefined_says() {
        locations::freeze_microspace(Some("/"));
        let rule = |undefined: Option<&str>| {
            let mut r = json!({"action": "allow", "op": "files-read", "path": "$(macrospace)/"});
            if let Some(u) = undefined {
                r["undefined"] = json!(u);
            }
            json!([r, {"action": "deny", "op": "files-read", "path": "/x/"}])
        };
        let mut warnings = Vec::new();
        let rules = parse_sandbox_rules_warned(Some(&rule(None)), "global", None, &mut warnings).unwrap();
        assert_eq!(rules.iter().map(|r| r.path.as_deref().unwrap()).collect::<Vec<_>>(), ["/x/"], "the line acts as though absent");
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].starts_with("warning: sandbox rule #1 in ") && warnings[0].contains("microspace.toml is left out: $(macrospace) has no value here")
                && warnings[0].ends_with("(undefined = \"ok\" on it silences this)"), "{}", warnings[0]);
        let mut quiet = Vec::new();
        assert_eq!(parse_sandbox_rules_warned(Some(&rule(Some("ok"))), "global", None, &mut quiet).unwrap().len(), 1);
        assert!(quiet.is_empty());
        assert_eq!(parse_sandbox_rules(Some(&rule(Some("warn"))), "global", None).unwrap().len(), 1);
        let err = parse_sandbox_rules(Some(&rule(Some("critical"))), "global", None).unwrap_err();
        assert!(err.contains("invalid sandbox rule #1") && err.contains("$(macrospace) has no value here"), "{err}");
        let err = parse_sandbox_rules(Some(&rule(Some("maybe"))), "global", None).unwrap_err();
        assert!(err.ends_with("undefined must be ok | warn | critical (got 'maybe')"), "{err}");
        // an unknown root is never tolerated
        let err = parse_sandbox_rules(Some(&json!([{"action": "allow", "op": "files-read", "path": "$(macro)/", "undefined": "ok"}])),
                                      "microspace", None).unwrap_err();
        assert!(err.contains("in the microspace's .microspace/config.toml") && err.contains("unknown root $(macro)"), "{err}");
        let err = parse_sandbox_rules(Some(&json!([{"action": "allow", "op": "network", "host": "x", "port": 1, "undefined": "ok"}])),
                                      "global", None).unwrap_err();
        assert!(err.ends_with("op 'network' takes no undefined --- it is for a path rule"), "{err}");
    }

    #[test]
    fn where_label_names_every_tier_file() {
        let user = locations::config_dir();
        assert_eq!(where_label("global"), user.join("microspace.toml").to_string_lossy());
        assert_eq!(where_label("global-local"), user.join("microspace.local.toml").to_string_lossy());
        assert_eq!(where_label("macrospace-user"), user.join("macrospace.toml").to_string_lossy());
        assert_eq!(where_label("macrospace-user-local"), user.join("macrospace.local.toml").to_string_lossy());
        assert_eq!(where_label("macrospace"), "the macrospace's .macrospace/config.toml");
        assert_eq!(where_label("macrospace-local"), "the macrospace's .macrospace/config.local.toml");
    }

    #[test]
    fn private_is_for_a_network_rules_exact_host() {
        locations::freeze_microspace(Some("/"));
        let parse = |rule: Value| parse_sandbox_rules(Some(&json!([rule])), "global", None);
        let net = |host: &str, private: Value| json!({"action": "allow", "op": "network", "host": host, "port": 443, "private": private});
        assert!(parse(net("NAS.home.arpa", json!(true))).unwrap()[0].private);
        assert!(!parse(net("nas.home.arpa", json!(false))).unwrap()[0].private);
        // false asks for nothing, so a wildcard may carry it
        assert!(!parse(net("*.home.arpa", json!(false))).unwrap()[0].private);
        for host in ["*", "*.home.arpa"] {
            let err = parse(net(host, json!(true))).unwrap_err();
            assert!(err.ends_with("private = true needs an exact host --- a wildcard host can't reach private addresses"), "{err}");
        }
        let err = parse(net("nas.home.arpa", json!("yes"))).unwrap_err();
        assert!(err.ends_with("private must be true or false (got 'yes')"), "{err}");
        // a deny rule has no use for it; private = false is the default, so it stays harmless
        let deny = |private: Value| parse(json!({"action": "deny", "op": "network", "host": "nas.home.arpa", "port": 443, "private": private}));
        let err = deny(json!(true)).unwrap_err();
        assert!(err.ends_with("private = true is for an allow rule --- a deny rule has no use for it"), "{err}");
        assert!(!deny(json!(false)).unwrap()[0].private);
        let err = parse(json!({"action": "allow", "op": "network", "port": 443, "private": true})).unwrap_err();
        assert!(err.contains("network rules require host"), "{err}");
        let err = parse(json!({"action": "allow", "op": "files-read", "path": "/x", "private": true})).unwrap_err();
        assert!(err.ends_with("files-read rules take no private --- it is for a network rule's exact host"), "{err}");
        let err = parse(json!({"action": "allow", "op": "*", "private": true})).unwrap_err();
        assert!(err.ends_with("op '*' takes no private --- it is for a network rule's exact host"), "{err}");
    }

    #[test]
    fn a_providers_api_url_gives_the_allow_rule_for_its_host_and_port() {
        let rule = |url: &str| {
            let r = provider_host_rule(url).unwrap();
            assert_eq!((r.action.as_str(), r.op.as_str(), r.source.as_str()), ("allow", "network", "provider"), "{url}");
            (r.host.clone().unwrap(), r.port, r.private)
        };
        let host = |h: &str, port: u16, private: bool| (h.to_string(), Some(port), private);
        assert_eq!(rule("https://api.anthropic.com"), host("api.anthropic.com", 443, false));
        assert_eq!(rule("https://api.anthropic.com/v1/messages?x=1#f"), host("api.anthropic.com", 443, false));
        assert_eq!(rule("http://models.example.com/v1"), host("models.example.com", 80, false));
        assert_eq!(rule("HTTPS://API.Example.COM:8443/v1"), host("api.example.com", 8443, false));
        assert_eq!(rule("  https://user:pw@api.example.com/v1  "), host("api.example.com", 443, false));
        // a model server on this machine or LAN: the rule may resolve privately
        assert_eq!(rule("http://localhost:8787/v1"), host("localhost", 8787, true));
        assert_eq!(rule("http://localhost/v1"), host("localhost", 80, true));
        assert_eq!(rule("https://llm.localhost:9000"), host("llm.localhost", 9000, true));
        assert_eq!(rule("http://127.0.0.1:11434"), host("127.0.0.1", 11434, true));
        assert_eq!(rule("http://192.168.1.20:8000/v1"), host("192.168.1.20", 8000, true));
        assert_eq!(rule("http://10.0.0.5/v1"), host("10.0.0.5", 80, true));
        assert_eq!(rule("http://100.101.102.103:8000/v1"), host("100.101.102.103", 8000, true)); // a Tailscale address
        assert_eq!(rule("http://100.128.0.1/v1"), host("100.128.0.1", 80, false)); // just past 100.64.0.0/10
        // a public address literal is not private
        assert_eq!(rule("https://8.8.8.8/v1"), host("8.8.8.8", 443, false));
    }

    #[test]
    fn a_provider_api_url_that_gives_no_rule_is_an_error_naming_it() {
        for (url, why) in [("ftp://h.example/v1", "must start with http:// or https://"),
                           ("h.example/v1", "must start with http:// or https://"),
                           ("", "must start with http:// or https://"),
                           ("https://", "has no host"),
                           ("https:///v1", "has no host"),
                           ("https://h.example:0/v1", "has a bad port '0'"),
                           ("https://h.example:99999/v1", "has a bad port '99999'"),
                           ("https://h.example:abc/v1", "has a bad port 'abc'"),
                           ("http://[::1]:8000/v1", "names an IPv6 address"),
                           ("https://*.example.com/v1", "is not a plain host name"),
                           ("https://bad host/v1", "is not a plain host name")] {
            let err = provider_host_rule(url).unwrap_err();
            assert!(err.starts_with(&format!("error: api-url {} ", repr_str(url))) && err.contains(why), "{url}: {err}");
        }
    }

    #[test]
    fn provider_host_rules_keep_one_rule_per_host_and_port_in_order() {
        let rules = provider_host_rules(&["https://a.example/v1", "http://localhost:8787", "https://a.example/v2", "https://b.example"]).unwrap();
        let hosts: Vec<_> = rules.iter().map(|r| (r.host.as_deref().unwrap(), r.port)).collect();
        assert_eq!(hosts, [("a.example", Some(443)), ("localhost", Some(8787)), ("b.example", Some(443))]);
        assert!(provider_host_rules(&[]).unwrap().is_empty());
        assert!(provider_host_rules(&["https://a.example", "nope"]).is_err());
    }

    #[test]
    fn harness_rules_are_network_rules_only() {
        let parse = |raw: Value| parse_harness_rules(Some(&raw), "microspace");
        assert_eq!(parse_harness_rules(None, "global").unwrap(), vec![]);
        assert_eq!(parse_harness_rules(Some(&Value::Null), "global").unwrap(), vec![]);
        assert_eq!(parse(json!([])).unwrap(), vec![]);
        let ok = parse(json!([{"action": "allow", "op": "network", "host": "localhost", "port": 8787, "private": true}])).unwrap();
        assert_eq!((ok[0].host.as_deref(), ok[0].port, ok[0].private, ok[0].source.as_str()), (Some("localhost"), Some(8787), true, "microspace"));
        let err = parse(json!([{"action": "allow", "op": "network", "host": "a.example", "port": 443},
                               {"action": "allow", "op": "files-read", "path": "/x/"}])).unwrap_err();
        assert!(err.contains("invalid harness rule #2") && err.contains("network rules only") && err.contains("got 'files-read'"), "{err}");
        let err = parse(json!([{"action": "allow", "host": "a.example", "port": 443}])).unwrap_err();
        assert!(err.contains("invalid harness rule #1") && err.contains("got None"), "{err}");
        assert!(parse(json!("x")).unwrap_err().contains("must be a list"));
    }

    #[test]
    fn rules_roundtrip() {
        let rules = vec![SandboxRule::new("allow", "network").with_host("*", None)];
        let json = rules_to_json(&rules);
        assert_eq!(json, r#"[{"action":"allow","op":"network","path":null,"host":"*","port":null,"symlink":"warn","missing":"warn","source":"global"}]"#);
        assert_eq!(rules_from_json(&json).unwrap(), rules);
    }

    #[test]
    fn resolved_round_trips_and_is_optional() {
        let rule = SandboxRule::new("allow", "files-read").with_path("~/link/").with_resolved("/Users/x/target/");
        let json = rules_to_json(std::slice::from_ref(&rule));
        assert!(json.ends_with(r#""source":"global","resolved":"/Users/x/target/"}]"#), "{json}");
        assert_eq!(rules_from_json(&json).unwrap(), vec![rule]);
        // a rule without `resolved` reads as None, and None is omitted
        let bare = r#"[{"action":"allow","op":"network","path":null,"host":"*","port":null,"symlink":"warn","missing":"warn","source":"global"}]"#;
        let rules = rules_from_json(bare).unwrap();
        assert_eq!(rules[0].resolved, None);
        assert_eq!(rules_to_json(&rules), bare);
        // the harness fills it in; a config file may not
        let err = parse_sandbox_rules(Some(&json!([{"action": "allow", "op": "files-read", "path": "/x", "resolved": "/y"}])),
                                      "global", None).unwrap_err();
        assert!(err.contains("unknown key(s): resolved"), "{err}");
    }

    fn parse_in_ms(rule: Value) -> Result<Vec<SandboxRule>, String> {
        locations::freeze_microspace(Some("/"));
        parse_sandbox_rules(Some(&json!([rule])), "microspace", Some(&env(&[])))
    }

    #[test]
    fn pty_and_unix_sockets_are_ops_and_pty_takes_nothing() {
        assert!(SANDBOX_OPS.contains(&"pty") && SANDBOX_OPS.contains(&"unix-sockets"));
        // no TCP op: the kernel cannot allow loopback binds without wildcard ones
        assert!(!SANDBOX_OPS.iter().any(|op| op.starts_with("network-")));
        for action in ["allow", "deny"] {
            let rules = parse_in_ms(json!({"action": action, "op": "pty"})).unwrap();
            assert_eq!((rules[0].action.as_str(), rules[0].op.as_str(), rules[0].path.clone()), (action, "pty", None));
            assert_eq!(rules[0].source, "microspace");
        }
        for (key, value) in [("path", json!("/dev/")), ("host", json!("a.example")), ("port", json!(443)), ("symlink", json!("ok")), ("missing", json!("ok"))] {
            let err = parse_in_ms(json!({"action": "allow", "op": "pty", key: value})).unwrap_err();
            assert!(err.ends_with("op 'pty' allows opening pseudo-terminals --- it takes no path, host, port or policy"), "{key}: {err}");
        }
        let err = parse_in_ms(json!({"action": "allow", "op": "pty", "private": true})).unwrap_err();
        assert!(err.ends_with("op 'pty' takes no private --- it is for a network rule's exact host"), "{err}");
        let err = parse_in_ms(json!({"action": "allow", "op": "pty", "undefined": "ok"})).unwrap_err();
        assert!(err.ends_with("op 'pty' takes no undefined --- it is for a path rule"), "{err}");
        // an unknown op names the new ones
        let err = parse_in_ms(json!({"action": "allow", "op": "network-local"})).unwrap_err();
        assert!(err.contains("expected: files-read, files-write, files-*, network, pty, unix-sockets, *"), "{err}");
    }

    #[test]
    fn unix_sockets_takes_one_absolute_directory() {
        for (path, want) in [("$/tmp/", "/ms/tmp/"), ("$(tmp)/", "/ms/tmp/"), ("/var/run/x/", "/var/run/x/")] {
            let rules = parse_in_ms(json!({"action": "allow", "op": "unix-sockets", "path": path})).unwrap();
            assert_eq!((rules[0].op.as_str(), rules[0].path.as_deref()), ("unix-sockets", Some(want)), "{path}");
        }
        // deny works as for the other ops, and the file ops' policies apply to its path
        let rules = parse_in_ms(json!({"action": "deny", "op": "unix-sockets", "path": "$/tmp/private/", "symlink": "critical", "missing": "ok"})).unwrap();
        assert_eq!((rules[0].action.as_str(), rules[0].symlink.as_str(), rules[0].missing.as_str()), ("deny", "critical", "ok"));
        // a root with no value leaves the rule out, as for a file rule
        assert!(parse_in_ms(json!({"action": "allow", "op": "unix-sockets", "path": "$(macrospace)/x/", "undefined": "ok"})).unwrap().is_empty());
        // none, relative, everywhere, and a host or a port, are refused
        let err = parse_in_ms(json!({"action": "allow", "op": "unix-sockets"})).unwrap_err();
        assert!(err.ends_with("unix-sockets rules require path"), "{err}");
        for file_like in ["$/tmp", "$/tmp/x.sock", "/var/run/x"] {
            let err = parse_in_ms(json!({"action": "allow", "op": "unix-sockets", "path": file_like})).unwrap_err();
            assert!(err.contains("op 'unix-sockets' takes a directory, ending in '/' ($/tmp/, $(tmp)/), not '/"), "{file_like}: {err}");
        }
        for relative in ["tmp/", "sockets"] {
            let err = parse_in_ms(json!({"action": "allow", "op": "unix-sockets", "path": relative})).unwrap_err();
            assert!(err.contains("op 'unix-sockets' takes an absolute directory ($/tmp/, $(tmp)/), not"), "{relative}: {err}");
        }
        let err = parse_in_ms(json!({"action": "allow", "op": "unix-sockets", "path": "*"})).unwrap_err();
        assert!(err.ends_with("op 'unix-sockets' takes a directory ($/tmp/, $(tmp)/), not '*'"), "{err}");
        let err = parse_in_ms(json!({"action": "allow", "op": "unix-sockets", "path": "$/tmp/", "host": "a.example"})).unwrap_err();
        assert!(err.ends_with("unix-sockets rules take path, not host or port"), "{err}");
        let err = parse_in_ms(json!({"action": "allow", "op": "unix-sockets", "path": "$/tmp/", "private": true})).unwrap_err();
        assert!(err.contains("unix-sockets rules take no private"), "{err}");
        let err = parse_in_ms(json!({"action": "allow", "op": "unix-sockets", "path": "/a\"b/"})).unwrap_err();
        assert!(err.contains("seatbelt metacharacters"), "{err}");
    }

    #[test]
    fn a_files_rule_takes_a_pattern_with_or_without_a_scoping_path() {
        for op in ["files-read", "files-write", "files-*"] {
            let rules = parse_in_ms(json!({"action": "deny", "op": op, "pattern": r"/\.git/hooks/[^/]+$"})).unwrap();
            assert_eq!((rules[0].op.as_str(), rules[0].path.as_deref(), rules[0].pattern.as_deref()), (op, None, Some(r"/\.git/hooks/[^/]+$")), "{op}");
            assert_eq!(rules[0].source, "microspace");
        }
        // a path scopes it, and is expanded as a files rule's path is
        let rules = parse_in_ms(json!({"action": "deny", "op": "files-write", "path": "$/", "pattern": r"\.env$", "symlink": "ok"})).unwrap();
        assert_eq!((rules[0].path.as_deref(), rules[0].pattern.as_deref(), rules[0].symlink.as_str()), (Some("/ms/"), Some(r"\.env$"), "ok"));
        // a rule with no pattern still needs a path
        let err = parse_in_ms(json!({"action": "allow", "op": "files-read"})).unwrap_err();
        assert!(err.ends_with("files-read rules require path"), "{err}");
        // a root with no value leaves a scoped pattern rule out, as for any file rule
        assert!(parse_in_ms(json!({"action": "deny", "op": "files-read", "path": "$(macrospace)/x/", "pattern": "x", "undefined": "ok"})).unwrap().is_empty());
        // a path with a seatbelt metacharacter is still refused
        let err = parse_in_ms(json!({"action": "deny", "op": "files-read", "path": "/a\"b/", "pattern": "x"})).unwrap_err();
        assert!(err.contains("seatbelt metacharacters"), "{err}");
    }

    #[test]
    fn a_pattern_is_refused_when_empty_unsafe_or_not_a_regex_or_on_another_op() {
        let case = |pattern: Value| parse_in_ms(json!({"action": "deny", "op": "files-read", "pattern": pattern})).unwrap_err();
        assert!(case(json!("")).ends_with("pattern must not be empty"));
        assert!(case(json!("a\"b")).contains("pattern must not contain '\"'"));
        assert!(case(json!("a\nb")).contains("pattern must not contain '\\n'"));
        assert!(case(json!("a\u{7}b")).contains("pattern must not contain"));
        assert!(case(json!("(unclosed")).contains("is not a valid regex"));
        assert!(case(json!("[a-")).contains("is not a valid regex"));
        assert!(case(json!(7)).ends_with("pattern must be a string (got 7)"));
        // a backslash before a metacharacter is a regex's own, so it is allowed
        assert!(parse_in_ms(json!({"action": "deny", "op": "files-read", "pattern": r"\.env$"})).is_ok());
        for op in ["network", "pty", "unix-sockets", "*"] {
            let err = parse_in_ms(json!({"action": "allow", "op": op, "pattern": "x", "host": "a.example", "port": 1, "path": "/x/"})).unwrap_err();
            assert!(err.ends_with(&format!("op '{op}' takes no pattern --- it is for a files-read, files-write or files-* rule")), "{op}: {err}");
        }
        let err = parse_in_ms(json!({"action": "deny", "op": "files-read", "pattern": "x", "host": "a.example"})).unwrap_err();
        assert!(err.ends_with("files-read rules take path, not host or port"), "{err}");
    }

    #[test]
    fn a_pattern_is_held_to_the_subset_the_regex_crate_and_the_kernel_read_alike() {
        // each refused form, by the kind of thing it is
        for (pattern, what) in [
            (r"\d", r"`\d`"),
            (r"a\w+", r"`\w`"),
            (r"\s", r"`\s`"),
            (r"x\b", r"`\b`"),
            (r"\p{L}", r"`\p`"),
            (r"\x41", r"`\x`"),
            (r"\n", r"`\n`"),
            (r"a\", "a trailing backslash"),
            (r"[\d]", "a backslash inside a bracket expression"),
            (r"[^\.]", "a backslash inside a bracket expression"),
            ("(?i)env", "`(?`"),
            ("(?:a|b)c", "`(?`"),
            ("(a)(?=b)", "`(?`"),
            // a quantifier after a quantifier: the lazy forms, and the ones POSIX leaves undefined
            ("a*?", "a quantifier after a quantifier"),
            ("a+?b", "a quantifier after a quantifier"),
            ("a??", "a quantifier after a quantifier"),
            ("a*+", "a quantifier after a quantifier"),
            ("a+*", "a quantifier after a quantifier"),
            ("a?+", "a quantifier after a quantifier"),
            // an unescaped brace: the kernel reads `n{2}o` as literal text, the regex crate as a count
            ("n{2}o$", "an unescaped `{`"),
            ("a{2,3}", "an unescaped `{`"),
            ("a{2,3}?", "an unescaped `{`"),
            ("a{2}*", "an unescaped `{`"),
            ("a*{2}", "an unescaped `{`"),
            ("a{2}{3}", "an unescaped `{`"),
            ("{", "an unescaped `{`"),
            ("a}", "an unescaped `}`"),
            ("(a|b)}", "an unescaped `}`"),
            // bracket contents the regex crate gives a meaning of its own
            ("[a-z&&[^x]]", "`&&` inside a bracket expression"),
            ("[a&&b]", "`&&` inside a bracket expression"),
            ("[a--b]", "`--` inside a bracket expression"),
            ("[a~~b]", "`~~` inside a bracket expression"),
            ("[a[b]]", "a `[` inside a bracket expression"),
            ("[[:alpha:]]+", "a `[` inside a bracket expression"),
            // the kernel reads bytes, the regex crate chars
            ("^/a/.$\u{e9}", "a non-ASCII character"),
            ("/a/\u{e9}", "a non-ASCII character"),
            // an empty alternative or group is undefined in POSIX, and `a|` is a deny-all in the regex crate
            ("a|", "an empty alternative"),
            ("|a", "an empty alternative"),
            ("a||b", "an empty alternative"),
            ("(|a)", "an empty alternative"),
            ("()", "an empty group or alternative"),
            ("(a|)", "an empty group or alternative"),
        ] {
            let err = pattern_error(pattern).unwrap_err();
            assert!(err.contains(&format!("uses {what}")), "{pattern}: {err}");
        }
        // the portable forms stay
        for ok in [r"\.env$", r"/\.git/hooks/[^/]+$", r"^/a\/b\(c\)\[d\]\{e\}\*\+\?\|\^\$\\", "[*]?", "[?]+", "a*b?", "(a|b)+c", "[{}]", "n\\{2\\}o$", "[]a]", "[^]a]x", "[a-z-]+", "^/a/.$", r"/\.credentials\.json$", r"\.agent/conversation/(mica\.lock|cache\.json|claude-session)$"] {
            assert_eq!(pattern_error(ok), Ok(()), "{ok}");
        }
        // and the parser refuses through it
        let err = parse_in_ms(json!({"action": "deny", "op": "files-read", "pattern": r"\.(?i)env$"})).unwrap_err();
        assert!(err.contains("uses `(?`"), "{err}");
    }

    #[test]
    fn a_pattern_is_for_a_deny_rule_only() {
        for op in ["files-read", "files-write", "files-*"] {
            let err = parse_in_ms(json!({"action": "allow", "op": op, "path": "/x/", "pattern": "x"})).unwrap_err();
            assert!(err.ends_with("a pattern is for a deny rule --- an allow by regex widens the sandbox in a way that is hard to read"), "{op}: {err}");
            let err = parse_in_ms(json!({"action": "allow", "op": op, "pattern": "x"})).unwrap_err();
            assert!(err.contains("a pattern is for a deny rule"), "{op}: {err}");
            assert!(parse_in_ms(json!({"action": "deny", "op": op, "pattern": "x"})).is_ok(), "{op}");
        }
        // the wire says the same, and checks the op first
        let allow = |op: &str| rules_from_json(&rules_to_json(&[SandboxRule::new("allow", op).with_pattern("x")])).unwrap_err();
        assert_eq!(allow("files-read"), "rule #1: a pattern is for a deny rule");
        assert_eq!(allow("files-*"), "rule #1: a pattern is for a deny rule");
        assert_eq!(allow("network"), "rule #1: op 'network' takes no pattern");
    }

    #[test]
    fn the_wire_refuses_a_key_it_does_not_know_so_the_next_one_fails_closed() {
        assert_eq!(TOOLBOX_FEATURE_PATTERN, "rule-pattern");
        // every key the type writes is known
        let full = SandboxRule::new("deny", "files-read").with_path("/x/").with_resolved("/x").with_pattern("y");
        let value = serde_json::to_value(&full).unwrap();
        assert!(value.as_object().unwrap().keys().all(|k| RULE_WIRE_KEYS.contains(&k.as_str())));
        assert!(RULE_WIRE_KEYS.iter().all(|k| serde_json::to_value(SandboxRule::new("deny", "network").with_private().with_pattern("y").with_path("/x/").with_resolved("/x").with_host("a.example", Some(1))).unwrap().get(k).is_some()));
        let future = r#"[{"action":"allow","op":"pty"},{"action":"deny","op":"files-read","path":"/x/","resolved":"/x","within":"y","also":1}]"#;
        let err = rules_from_json(future).unwrap_err();
        assert!(err.starts_with("rule #2: unknown key(s): also, within --- "), "{err}");
        assert!(rules_from_json(r#"[{"action":"allow","op":"pty"}]"#).is_ok());
        // a non-object is the decoder's to refuse
        assert!(rules_from_json("[7]").is_err());
    }

    #[test]
    fn a_pattern_rides_the_rules_json_and_is_checked_there() {
        let rules = vec![
            SandboxRule::new("allow", "files-read").with_path("/ms/").with_resolved("/private/ms/"),
            SandboxRule::new("deny", "files-write").with_pattern(r"/\.git/hooks/[^/]+$"),
            SandboxRule::new("deny", "files-*").with_path("/ms/").with_resolved("/private/ms/").with_pattern(r"\.env$"),
        ];
        let json = rules_to_json(&rules);
        // omitted when none, so an older toolbox reads the first rule as before
        assert_eq!(json.matches("\"pattern\"").count(), 2, "{json}");
        assert!(json.contains(r#""pattern":"/\\.git/hooks/[^/]+$""#), "{json}");
        assert_eq!(rules_from_json(&json).unwrap(), rules);
        // a rule from an older harness has no key
        let old = r#"[{"action":"allow","op":"files-read","path":"/x/","resolved":"/x"}]"#;
        assert_eq!(rules_from_json(old).unwrap()[0].pattern, None);
        let case = |rule: SandboxRule| rules_from_json(&rules_to_json(&[SandboxRule::new("allow", "pty"), rule])).unwrap_err();
        assert_eq!(case(SandboxRule::new("deny", "files-read").with_pattern("")), "rule #2: pattern must not be empty");
        assert!(case(SandboxRule::new("deny", "files-read").with_pattern("a\"b")).starts_with("rule #2: pattern must not contain"));
        assert!(case(SandboxRule::new("deny", "files-read").with_pattern("a\u{1}")).starts_with("rule #2: pattern must not contain"));
        assert!(case(SandboxRule::new("deny", "files-read").with_pattern("(x")).starts_with("rule #2: pattern '(x' is not a valid regex"));
        assert_eq!(case(SandboxRule::new("deny", "network").with_host("a.example", Some(1)).with_pattern("x")), "rule #2: op 'network' takes no pattern");
        assert_eq!(case(SandboxRule::new("deny", "pty").with_pattern("x")), "rule #2: op 'pty' takes no pattern");
        assert_eq!(case(SandboxRule::new("deny", "files-read").with_host("a.example", None).with_pattern("x")),
                   "rule #2: op 'files-read' takes a path and a pattern, not a host or port");
    }

    #[test]
    fn the_new_ops_round_trip_through_the_rules_json_and_are_checked_there() {
        // pty: no path; unix-sockets: a path and the harness's resolved one
        let rules = vec![
            SandboxRule::new("allow", "pty"),
            SandboxRule::new("allow", "unix-sockets").with_path("/ms/tmp/").with_resolved("/private/ms/tmp/"),
            SandboxRule::new("deny", "unix-sockets").with_path("/ms/tmp/private/").with_resolved("/private/ms/tmp/private/"),
        ];
        let json = rules_to_json(&rules);
        assert!(json.starts_with(r#"[{"action":"allow","op":"pty","path":null,"host":null,"port":null,"#), "{json}");
        assert_eq!(rules_from_json(&json).unwrap(), rules);
        // the resolved form is canonical, so it has no trailing slash and is still accepted
        let canonical = rules_to_json(&[SandboxRule::new("allow", "unix-sockets").with_path("/ms/tmp/").with_resolved("/private/ms/tmp")]);
        assert_eq!(rules_from_json(&canonical).unwrap().len(), 1);
        // a config's own rule has no resolved path: the harness fills it in before it sends the chain
        let unresolved = rules_to_json(&[SandboxRule::new("allow", "unix-sockets").with_path("/ms/tmp/")]);
        let err = rules_from_json(&unresolved).unwrap_err();
        assert_eq!(err, "rule #1: op 'unix-sockets' requires its resolved path --- the harness sends one with every path rule");
        let case = |rule: SandboxRule| rules_from_json(&rules_to_json(&[SandboxRule::new("allow", "pty"), rule])).unwrap_err();
        assert_eq!(case(SandboxRule::new("allow", "pty").with_path("/dev/")), "rule #2: op 'pty' takes no path, host or port");
        assert_eq!(case(SandboxRule::new("allow", "pty").with_resolved("/dev/")), "rule #2: op 'pty' takes no path, host or port");
        assert_eq!(case(SandboxRule::new("allow", "pty").with_host("a.example", None)), "rule #2: op 'pty' takes no path, host or port");
        assert_eq!(case(SandboxRule::new("allow", "unix-sockets")), "rule #2: op 'unix-sockets' requires a path");
        assert_eq!(case(SandboxRule::new("allow", "unix-sockets").with_path("tmp/").with_resolved("/x/")),
                   "rule #2: op 'unix-sockets' takes an absolute directory ($/tmp/, $(tmp)/), not 'tmp/'");
        assert_eq!(case(SandboxRule::new("allow", "unix-sockets").with_path("/x").with_resolved("/x/")),
                   "rule #2: op 'unix-sockets' takes a directory, ending in '/' ($/tmp/, $(tmp)/), not '/x'");
        assert_eq!(case(SandboxRule::new("allow", "unix-sockets").with_path("/x/").with_resolved("x/")),
                   "rule #2: op 'unix-sockets' resolved path 'x/' is not absolute");
        assert_eq!(case(SandboxRule::new("allow", "unix-sockets").with_path("/x/").with_resolved("/x/").with_host("a.example", Some(1))),
                   "rule #2: op 'unix-sockets' takes a path, not a host or port");
        // the other ops are read as ever: nothing about them is newly required
        let old = r#"[{"action":"allow","op":"files-read","path":"/x/","host":null,"port":null,"symlink":"warn","missing":"warn","source":"global"}]"#;
        assert_eq!(rules_from_json(old).unwrap().len(), 1);
        // an op this build does not know is still read, and left to the toolbox to refuse
        let future = r#"[{"action":"allow","op":"network-local","path":null,"host":null,"port":null,"symlink":"warn","missing":"warn","source":"global"}]"#;
        assert_eq!(rules_from_json(future).unwrap()[0].op, "network-local");
    }

    #[test]
    fn resolve_rules_follows_a_unix_sockets_path_like_a_file_rules() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("real")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("real"), dir.path().join("link")).unwrap();
        let path = format!("{}/link/", dir.path().display());
        let rules = crate::toolbox_config::resolve_rules(vec![SandboxRule::new("allow", "unix-sockets").with_path(&path), SandboxRule::new("allow", "pty")]).unwrap();
        let resolved = rules[0].resolved.as_deref().unwrap();
        assert!(resolved.starts_with('/') && resolved.contains("/real") && !resolved.contains("/link"), "{resolved}");
        assert_eq!(rules[1].resolved, None, "pty has no path to resolve");
    }

    #[test]
    fn the_examples_in_the_docs_parse() {
        locations::freeze_microspace(Some("/"));
        let docs = include_str!("../../../docs/technical-design.md");
        let mut parsed = 0;
        for block in docs.split("```toml\n").skip(1).filter_map(|rest| rest.split("```").next()).filter(|b| b.contains("op = \"pty\"") || b.contains("op = \"unix-sockets\"")) {
            let table: toml::Table = block.parse().unwrap_or_else(|e| panic!("{e}\n{block}"));
            let value = crate::toolbox_config::toml_to_json(&toml::Value::Table(table));
            let rules = parse_sandbox_rules(value.pointer("/toolbox/rules"), "microspace", Some(&env(&[]))).unwrap_or_else(|e| panic!("{e}\n{block}"));
            assert!(rules.iter().any(|r| r.op == "pty" || r.op == "unix-sockets"), "{block}");
            parsed += 1;
        }
        assert!(parsed >= 1, "the docs show the new ops in a toml block");
    }

    fn parse_one(rule: Value) -> Result<SandboxRule, String> {
        locations::freeze_microspace(Some("/"));
        parse_sandbox_rules(Some(&json!([rule])), "global-local", Some(&env(&[]))).map(|mut r| r.remove(0))
    }

    #[test]
    fn secret_ok_marks_an_allow_of_a_files_op_and_stays_off_the_wire() {
        let rule = parse_one(json!({"action": "allow", "op": "files-read", "path": "/a/", "secret": "ok"})).unwrap();
        assert!(rule.secret);
        let plain = parse_one(json!({"action": "allow", "op": "files-read", "path": "/a/"})).unwrap();
        assert!(!plain.secret, "absent is false");
        for op in ["files-write", "files-*"] {
            assert!(parse_one(json!({"action": "allow", "op": op, "path": "/a/", "secret": "ok"})).unwrap().secret, "{op}");
        }
        // never on the wire, and a rule read from the wire has it false
        let json = rules_to_json(std::slice::from_ref(&rule));
        assert!(!json.contains("secret"), "{json}");
        assert!(!rules_from_json(&json).unwrap()[0].secret);
        assert!(rules_from_json(&json.replace("}", ",\"secret\":\"ok\"}")).is_err(), "the key is not a wire key: a sender that wrote it would be refused");
    }

    #[test]
    fn secret_takes_ok_only_and_only_on_an_allow_of_a_files_op() {
        for bad in [json!("yes"), json!(true), json!("OK"), json!(""), json!(1)] {
            let err = parse_one(json!({"action": "allow", "op": "files-read", "path": "/a/", "secret": bad})).unwrap_err();
            assert!(err.contains("secret must be 'ok'"), "{err}");
        }
        for (action, op, extra) in [("deny", "files-read", json!({"path": "/a/"})), ("allow", "network", json!({"host": "a.example", "port": 443})),
                                    ("allow", "pty", json!({})), ("allow", "*", json!({})), ("allow", "unix-sockets", json!({"path": "/a/"}))] {
            let mut rule = json!({"action": action, "op": op, "secret": "ok"});
            rule.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            let err = parse_one(rule).unwrap_err();
            assert!(err.contains("secret = \"ok\" is for an allow rule of a files-read"), "{action} {op}: {err}");
        }
    }

    #[test]
    fn an_anywhere_path_parses_resolves_to_itself_and_rides_the_wire() {
        let rule = parse_one(json!({"action": "deny", "op": "files-*", "path": "/**/.microspace/secrets/"})).unwrap();
        assert_eq!(rule.path.as_deref(), Some("/**/.microspace/secrets/"));
        assert_eq!(anywhere_tail("/**/.microspace/secrets/"), Some(".microspace/secrets/"));
        assert_eq!(anywhere_tail("/a/**/b"), None);
        assert_eq!(resolve_rule_path("/**/.macrospace/secrets/"), ("/**/.macrospace/secrets/".to_string(), "/**/.macrospace/secrets/".to_string()));
        let rule = rule.with_resolved("/**/.microspace/secrets/");
        assert_eq!(rules_from_json(&rules_to_json(std::slice::from_ref(&rule))).unwrap(), vec![rule]);
        // a file (no trailing slash) and a deeper tail are fine for a deny
        for path in ["/**/.env", "/**/a/b/c/"] {
            assert!(parse_one(json!({"action": "deny", "op": "files-read", "path": path})).is_ok(), "{path}");
        }
    }

    #[test]
    fn an_anywhere_path_is_deny_only() {
        for path in ["/**/.env", "/**/a/b/c/", "/**/.microspace/secrets/"] {
            for op in ["files-read", "files-write", "files-*"] {
                let err = parse_one(json!({"action": "allow", "op": op, "path": path})).unwrap_err();
                assert!(err.contains("for a deny rule only"), "{op} {path}: {err}");
            }
        }
    }

    #[test]
    fn an_anywhere_path_takes_no_symlink_or_missing() {
        for (key, value) in [("symlink", "ok"), ("symlink", "warn"), ("missing", "ok"), ("missing", "critical")] {
            let err = parse_one(json!({"action": "deny", "op": "files-write", "path": "/**/.microspace/secrets/", key: value})).unwrap_err();
            assert!(err.contains(&format!("takes no {key}")) && err.contains("names no one path"), "{key}: {err}");
        }
        // a path that names one still takes them, and a `/**/` path with neither is as before
        for rule in [json!({"action": "deny", "op": "files-write", "path": "/a/b/", "symlink": "ok", "missing": "ok"}),
                     json!({"action": "deny", "op": "files-write", "path": "/**/.microspace/secrets/"})] {
            assert!(parse_one(rule).is_ok());
        }
    }

    #[test]
    fn an_anywhere_path_is_refused_when_malformed() {
        for (path, why) in [("/**/", "nothing follows"), ("/**/a//b/", "an empty segment"), ("/**/../x/", "a '..' segment"),
                            ("/**/./x/", "a '.' segment"), ("/**/a/*/b/", "a `*` after the lead"), ("/**/a*/", "a `*` after the lead"),
                            ("/**/a\"b/", "seatbelt metacharacters")] {
            // `//` collapses in the path grammar, so test the check itself as well as the parser
            let err = anywhere_path_error(path).unwrap_err();
            assert!(err.contains(why), "{path}: {err}");
        }
        let err = parse_one(json!({"action": "deny", "op": "files-read", "path": "/**/a/*/b/"})).unwrap_err();
        assert!(err.contains("not a valid '/**/' path"), "{err}");
        let err = parse_one(json!({"action": "allow", "op": "unix-sockets", "path": "/**/x/"})).unwrap_err();
        assert!(err.contains("not a '/**/' path"), "{err}");
        assert_eq!(anywhere_path_error("/a/b/"), Ok(()));
        // the wire check refuses one too
        let bad = SandboxRule::new("deny", "files-read").with_path("/**/../x/").with_resolved("/**/../x/");
        assert!(rules_from_json(&rules_to_json(&[bad])).unwrap_err().contains("not a valid '/**/' path"));
    }
}

//! The `[toolbox]` rules loader: the config files read as TOML, the
//! `[toolbox.env]` rows, and the global → microspace → local pipeline that
//! gives a microspace its sandbox rules and its sandbox env.
//!
//! Moved from fx-microharness (its `config.rs`, `config/toolbox.rs` and the
//! hints of `config/diagnose.rs`), behaviour unchanged, so a process other
//! than the harness (the toolbox's `view-file`) reads the same chain the
//! harness freezes for its tools. Errors are the same messages, as `String`.
//! What stays in the harness: `shell-path`, `python-path`, the TMPDIR
//! requirement, the transfer directory, safe mode and the warnings, and the
//! check of the global file's top-level tables.
//!
//! The processing order IS the semantics: the global file's [toolbox.env] rows
//! execute first, then the microspace's, then the local file's (each row sees
//! the rows executed before it); then each file's rules expand their paths
//! against the env executed so far --- a microspace or local rule path can
//! reference a global env row; a GLOBAL rule path sees only the global rows
//! (the microspace file may be model-writable and must not redirect a global
//! deny such as ~/.ssh/ by redefining HOME). Chain order is separate: local
//! rules, then microspace rules, then global ones (first-match-wins, so a
//! per-project deny stands ahead of the global allows).
//!
//! Not re-exported from the crate root: name these as `toolbox_config::...`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::chrome_config;
use crate::config_tiers;
use crate::env_lists::{self, EnvLists};
use microprotocol_util::locations;
use crate::policy::{self, SandboxEnvEntry, SandboxRule};
use microprotocol_util::hints::nearest;
use microprotocol_util::pyfmt::{repr, repr_str, type_name};

/// [toolbox.env] in file order: a later file's same-named row replaces the
/// value in place (a Python dict merge)
pub type SandboxEnv = Vec<(String, SandboxEnvEntry)>;

/// the proxy vars are sandbox network policy; the MICA_ pins are
/// harness-frozen fact --- none of them is configuration
pub const RESERVED_ENV: [&str; 5] =
    ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", locations::MICROSPACE_ENV_VAR, locations::MICROSPACE_DOTDIR_ENV_VAR];
/// the rows the toolbox sets itself from the typed `[toolbox.chrome]`
/// (since v5.9.0): no level may write them in `[toolbox.env]`
pub const CHROME_ENV: [&str; 3] = [chrome_config::ENABLED_ENV, chrome_config::ALLOW_ENV, chrome_config::DENY_ENV];
const OVERRIDE_POLICIES: [&str; 3] = ["ok", "warn", "critical"];

// ---------------------------------------------------------------------------
// the config files

/// tier 1, the user-level microspace config: `$(user-config)/microspace.toml`
pub fn global_config_file() -> PathBuf {
    locations::config_dir().join("microspace.toml")
}

/// per-call resolution keeps XDG_CONFIG_HOME test-settable; the secrets/
/// subdirectory groups what children must never read.
pub fn credentials_file() -> PathBuf {
    locations::config_dir().join("secrets").join("credentials.toml")
}

/// this process's environment, as the map the placeholder grammar expands against: the microspace's two
/// paths are the frozen ones when it is frozen (the process no longer sets them), never an inherited pair
pub fn environ() -> BTreeMap<String, String> {
    let mut env: BTreeMap<String, String> = std::env::vars().collect();
    if locations::microspace_frozen() {
        env.extend(locations::microspace_env_pairs().into_iter().map(|(k, v)| (k.to_string(), v)));
    }
    env
}

/// a TOML document as JSON (datetimes become their text): the policy parsers
/// work over one value model, shared with the toolbox's wire.
pub fn toml_to_json(value: &toml::Value) -> Value {
    match value {
        toml::Value::String(s) => Value::String(s.clone()),
        toml::Value::Integer(i) => Value::from(*i),
        toml::Value::Float(f) => serde_json::Number::from_f64(*f).map(Value::Number).unwrap_or(Value::Null),
        toml::Value::Boolean(b) => Value::Bool(*b),
        toml::Value::Datetime(d) => Value::String(d.to_string()),
        toml::Value::Array(items) => Value::Array(items.iter().map(toml_to_json).collect()),
        toml::Value::Table(t) => Value::Object(t.iter().map(|(k, v)| (k.clone(), toml_to_json(v))).collect()),
    }
}

/// {} when the file is missing --- or unreadable (the seatbelt denies the
/// secrets dir, so sandboxed processes simply see no credentials). a malformed
/// file is an error, not silent: a typo'd key would otherwise look like a missing one.
pub fn load_toml(path: &Path) -> Result<Map<String, Value>, String> {
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(Map::new()) };
    match text.parse::<toml::Table>() {
        Ok(table) => match toml_to_json(&toml::Value::Table(table)) {
            Value::Object(map) => Ok(map),
            _ => Ok(Map::new()),
        },
        // the credentials' lines hold keys: located, never quoted
        Err(e) => Err(format!("error: {} is not valid TOML: {}", path.display(), toml_error(&text, &e, path != credentials_file()))),
    }
}

/// a TOML error located by line and column, with the parser's own fix (its
/// messages say what it expected: "missing comma between array elements,
/// expected `,`") and, where `quote` allows, the line itself and a caret
pub fn toml_error(text: &str, e: &toml::de::Error, quote: bool) -> String {
    let message = e.message().trim().to_string();
    let Some(span) = e.span() else { return message };
    let start = span.start.min(text.len());
    let before = &text[..start];
    let line = before.matches('\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let column = text[line_start..start].chars().count() + 1;
    let mut out = format!("line {line}, column {column}: {message}");
    if quote {
        let source = text[line_start..].lines().next().unwrap_or("");
        let gutter = line.to_string().len();
        out.push_str(&format!("\n  {line} | {source}\n  {:gutter$} | {:>column$}", "", "^"));
    }
    out
}

// ---------------------------------------------------------------------------
// typo hints

/// " (did you mean `x`?)", or nothing
pub fn did_you_mean<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> String {
    nearest(word, known).map(|k| format!(" (did you mean `{k}`?)")).unwrap_or_default()
}

/// unknown names, comma-separated, each with its nearest known one if any
pub fn with_hints<S: AsRef<str>>(unknown: &[S], known: &[&str]) -> String {
    unknown.iter().map(|u| format!("{}{}", u.as_ref(), did_you_mean(u.as_ref(), known.iter().copied())))
        .collect::<Vec<_>>().join(", ")
}

// ---------------------------------------------------------------------------
// [toolbox.env]

fn env_error<T>(source: &str, msg: &str) -> Result<T, String> {
    Err(format!("error: {msg} in {}", policy::where_label(source)))
}

pub fn env_get<'a>(env: &'a SandboxEnv, key: &str) -> Option<&'a SandboxEnvEntry> {
    env.iter().find(|(k, _)| k == key).map(|(_, e)| e)
}

/// `rows` over `into`: a same-named row replaces the value in place, a new one appends
pub fn env_merge(into: &mut SandboxEnv, rows: SandboxEnv) {
    for (k, entry) in rows {
        match into.iter_mut().find(|(existing, _)| *existing == k) {
            Some(slot) => slot.1 = entry,
            None => into.push((k, entry)),
        }
    }
}

/// an environment-variable name as [toolbox.env] takes it: upper case, digits
/// and underscores, not starting with a digit
pub fn is_env_name(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && key.to_uppercase() == key
}

/// parse one file's [toolbox.env] table into unexpanded entries
pub fn parse_sandbox_env(raw: Option<&Value>, source: &str) -> Result<SandboxEnv, String> {
    Ok(parse_env_rows(raw, source)?.into_iter().map(|(key, entry, _)| (key, entry)).collect())
}

/// the table form's keys
const ENV_FORM_KEYS: [&str; 4] = ["text", "path", "override", "undefined"];

/// one file's rows, each with its `undefined` policy ("warn" by default)
fn parse_env_rows(raw: Option<&Value>, source: &str) -> Result<Vec<(String, SandboxEnvEntry, String)>, String> {
    let raw = match raw {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Object(m)) => m,
        Some(_) => return env_error(source, "[toolbox] env must be a table --- NAME = \"text value\" or NAME = { text = \"...\" | path = \"...\" }"),
    };
    let mut out = Vec::new();
    for (key, raw_value) in raw {
        // reserved first: "you may not set this" beats "this name looks funny"
        if RESERVED_ENV.contains(&key.to_uppercase().as_str()) {
            return env_error(source, &format!("[toolbox] env may not set {} --- reserved: the proxy vars, {} and {} ARE sandbox policy",
                                              repr_str(key), locations::MICROSPACE_ENV_VAR, locations::MICROSPACE_DOTDIR_ENV_VAR));
        }
        if CHROME_ENV.contains(&key.to_uppercase().as_str()) {
            return env_error(source, &format!("[toolbox] env may not set {} --- the toolbox sets it from the typed section: set [toolbox.chrome] instead",
                                              repr_str(key)));
        }
        if !is_env_name(key) {
            return env_error(source, &format!("invalid [toolbox] env key {} --- expected an environment-variable name like UV_CACHE_DIR",
                                              repr_str(key)));
        }
        // `NAME = { unset = true }` drops the row inherited so far: kind "unset",
        // an empty value, never in an executed env
        if let Some(unset) = raw_value.as_object().and_then(|form| form.get("unset").map(|u| (form.len(), u))) {
            match unset {
                (1, Value::Bool(true)) => {}
                (1, other) => return env_error(source, &format!("[toolbox] env {key} unset must be true (got {})", repr(other))),
                _ => return env_error(source, &format!("[toolbox] env {key} unset = true stands alone: no text, path or override beside it")),
            }
            out.push((key.clone(), SandboxEnvEntry { value: String::new(), override_policy: "warn".into(), kind: "unset".into(),
                                                     source: source.to_string() }, "warn".to_string()));
            continue;
        }
        let mut override_policy = "warn".to_string();
        let mut undefined = "warn".to_string();
        let mut kind = "text".to_string();
        let value = if let Value::Object(form) = raw_value {
            let mut unknown: Vec<&String> = form.keys().filter(|k| !ENV_FORM_KEYS.contains(&k.as_str())).collect();
            if !unknown.is_empty() {
                unknown.sort();
                return env_error(source, &format!("[toolbox] env {key} takes only text, path, override and undefined, or unset alone (found: {})",
                                                  with_hints(&unknown, &ENV_FORM_KEYS)));
            }
            if let Some(policy) = form.get("undefined") {
                match policy.as_str().filter(|p| policy::UNDEFINED_POLICIES.contains(p)) {
                    Some(p) => undefined = p.to_string(),
                    None => return env_error(source, &format!("[toolbox] env {key} undefined must be {} (got {})",
                                                              policy::UNDEFINED_POLICIES.join(" | "), repr(policy))),
                }
            }
            let policy = form.get("override").cloned().unwrap_or(Value::String("warn".into()));
            match policy.as_str().filter(|p| OVERRIDE_POLICIES.contains(p)) {
                Some(p) => override_policy = p.to_string(),
                None => return env_error(source, &format!("[toolbox] env {key} override must be {} (got {})",
                                                          OVERRIDE_POLICIES.join(" | "), repr(&policy))),
            }
            let given: Vec<&str> = ["text", "path"].into_iter().filter(|k| form.contains_key(*k)).collect();
            if given.len() != 1 {
                let shown = if given.is_empty() { "none".to_string() } else { repr(&Value::from(given.clone())) };
                return env_error(source, &format!("[toolbox] env {key} needs exactly one of text = ... or path = ... (found: {shown})"));
            }
            kind = given[0].to_string();
            form[given[0]].clone()
        } else {
            raw_value.clone()
        };
        let Value::String(text) = value else {
            return env_error(source, &format!("[toolbox] env {key} {kind} must be a string (got {})", type_name(&value)));
        };
        out.push((key.clone(), SandboxEnvEntry { value: text, override_policy, kind, source: source.to_string() }, undefined));
    }
    Ok(out)
}

/// [toolbox.env] as a mini shell script: rows run in file order, each value
/// expanding against `env` (the outside environment overlaid with the rows
/// already executed), through the grammar its kind declares. An unset row
/// drops this file's row of that name and the name from `env`.
pub fn execute_sandbox_env(raw: Option<&Value>, source: &str, env: &mut BTreeMap<String, String>) -> Result<SandboxEnv, String> {
    let mut out: SandboxEnv = Vec::new();
    run_env_rows(raw, source, env, None, None, &mut out, &mut Vec::new())?;
    Ok(out)
}

/// one file's rows run over `out` (the rows inherited so far) and `env`; an
/// unset row drops the inherited row and puts the name back to its `outside`
/// value (the environment before any row ran), or removes it. A row naming a
/// root with no value here acts as though absent, warning as its `undefined`
/// says. `blocked` (a repo's file; since v7.10.0) is every name the filter dropped, and `masked` the ones `env`
/// holds as an empty value as the file starts: a row's `${NAME}` of one still empty expands to nothing with a warning
/// (a path row quoting one is dropped, since v7.10.1), and an unset row of any blocked name puts it back as empty
pub(crate) fn run_env_rows(raw: Option<&Value>, source: &str, env: &mut BTreeMap<String, String>,
                           outside: Option<&BTreeMap<String, String>>,
                           blocked: Option<(&BTreeSet<String>, &BTreeSet<String>)>,
                           out: &mut SandboxEnv, warnings: &mut Vec<String>) -> Result<(), String> {
    let mut live: BTreeSet<String> = blocked.map(|(_, m)| m.clone()).unwrap_or_default();
    for (key, entry, undefined) in parse_env_rows(raw, source)? {
        if entry.kind == "unset" {
            if blocked.is_some_and(|(b, _)| b.contains(&key)) {
                env.insert(key.clone(), String::new());
                live.insert(key.clone());
            } else {
                match outside.and_then(|o| o.get(&key)) {
                    Some(value) => env.insert(key.clone(), value.clone()),
                    None => env.remove(&key),
                };
            }
            out.retain(|(k, _)| *k != key);
            continue;
        }
        let dropped: Vec<&str> = env_lists::names_in(&entry.value).filter(|n| live.contains(*n)).collect();
        for name in &dropped {
            warnings.push(format!("{source}: [toolbox.env] {key}: ${{{name}}} expands to nothing: {name} is not passed to a sandboxed child"));
        }
        if !dropped.is_empty() && entry.kind != "text" {
            // a path with a hole in it would point somewhere else (`${X}/x` is `/x`): the row is left out
            warnings.push(format!("{source}: [toolbox.env] {key}: the row is left out, as a path cannot be built without it"));
            continue;
        }
        let expanded = if entry.kind == "text" { policy::expand_text_value(&entry.value, env) } else { policy::expand_placeholders(&entry.value, env) };
        let expanded = match expanded {
            Ok(v) => v,
            Err(microprotocol_util::roots::PlaceholderError::NoValue(msg)) if undefined != "critical" => {
                if undefined == "warn" {
                    warnings.push(policy::no_value_warning(&format!("[toolbox.env] {key}"), source, &msg));
                }
                continue;
            }
            Err(e) => return env_error(source, &format!("[toolbox] env {key}: {e}")),
        };
        env.insert(key.clone(), expanded.clone());
        live.remove(&key);
        env_merge(out, vec![(key, SandboxEnvEntry { value: expanded, ..entry })]);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// the pipeline

/// every path rule's symlinks followed ONCE, at load: the toolbox compiles
/// each session's profile from `resolved` and never re-resolves, so a symlink
/// planted under a granted path later cannot redirect the grant. a resolved
/// path the seatbelt cannot quote fails the load (fail closed)
pub fn resolve_rules(rules: Vec<SandboxRule>) -> Result<Vec<SandboxRule>, String> {
    rules.into_iter().map(|rule| {
        let Some(path) = rule.path.clone().filter(|p| p != "*") else { return Ok(rule) };
        // a `/**/` path matches below any directory: there is nothing to resolve, so it is its own resolved form
        if policy::anywhere_tail(&path).is_some() {
            return Ok(rule.with_resolved(&path));
        }
        let (_, resolved) = policy::resolve_rule_path(&path);
        if let Err(msg) = policy::seatbelt_safe(&resolved) {
            return Err(format!("error: sandbox rule path {} in {} resolves to a path that {msg}", repr_str(&path),
                               policy::where_label(&rule.source)));
        }
        Ok(rule.with_resolved(&resolved))
    }).collect()
}

// ---------------------------------------------------------------------------
// the loader

/// `word` as a pattern that matches it in any letter case, with a bracket class for each letter (`agent` is
/// `[Aa][Gg][Ee][Nn][Tt]`): the volume is case-insensitive, and the kernel may match the pattern against the path as the caller
/// spelled it. A bracket class is in the portable subset [`policy::pattern_error`] holds a pattern to
fn any_case(word: &str) -> String {
    word.chars().map(|c| if c.is_ascii_alphabetic() {
        format!("[{}{}]", c.to_ascii_uppercase(), c.to_ascii_lowercase())
    } else {
        c.to_string()
    }).collect()
}

/// The patterns of the built-in deny of writes (unanchored: the kernel matches each against the whole resolved path), in
/// any letter case, with no group or alternation so that nothing in them rests on how the kernel reads `$` inside one.
/// Together they are `\.agent(/|$)`: nothing at or under a `*.agent` package is written (since v7.0.0; before, only
/// the package's `conversation/` and the folder's own path were):
/// - a path inside a `*.agent/` package, at any depth: its conversation, its `agent.json`, its config (only the harness
///   process, unsandboxed, writes there);
/// - the package folder's own path, `*.agent`: renaming it away, replacing it, making one (a folder, a link, a rename onto
///   the name: a forged package) or deleting one
pub fn package_patterns() -> Vec<String> {
    let package = format!(r"\.{}", any_case("agent"));
    vec![format!("{package}/"), format!("{package}$")]
}

/// the unanchored patterns of the built-in rules: [`package_patterns`]. The old store is not among them: a pattern for
/// `.microspace/agents/` of any microspace would refuse the temporary microspaces that a sandboxed inside suite makes under
/// `tmp/`, so the store is protected for the chain's own microspace only, by [`builtin_rules`]'s path rules
pub fn head_patterns() -> Vec<String> {
    package_patterns()
}

/// The built-in rules, at the head of every chain, ahead of tier 1 (named `fixed_head_rules` before v7.0.0): no config
/// tier can shadow or reopen them, since the first rule that covers a path decides it. Only the harness process
/// (unsandboxed) writes at or inside a `*.agent` package, makes, renames or deletes one, or writes in the old store,
/// `<dotdir>/agents/` (`$(microspace-config)/agents/`), so a sandboxed command may never do any of that, wherever the
/// package sits; reads stay allowed. There is no allow among them (the `tmp/` allow went in v7.0.0: a sandboxed test suite
/// makes its packages with the test suffix instead, see `locations::package_suffix`). The patterns are
/// [`head_patterns`]; the old store's path rule follows them, for the folder the chain is built for. The pattern rules
/// need a toolbox that reports [`policy::TOOLBOX_FEATURE_PATTERN`] (`rule-pattern`). [`load_toolbox_chain`] puts them at
/// index 0, and the harness's own chain takes them from here, so the two chains agree
pub fn builtin_rules(dotdir: &Path) -> Vec<SandboxRule> {
    let store = dotdir.join("agents");
    let mut old_store = SandboxRule::new("deny", "files-write").with_path(&format!("{}/", store.display()))
        .with_resolved(&format!("{}/", microprotocol_util::realpath(&store).display()));
    old_store.missing = "ok".into();
    let mut rules = Vec::new();
    rules.extend(head_patterns().iter().map(|p| SandboxRule::new("deny", "files-write").with_pattern(p)));
    // the dotdir's own path: no sandboxed command may rename it away (and write the old store under the new name, and rename it
    // back), replace it or delete it. A literal path rule, and an anchored any-case pattern where the path is portable
    let name = dotdir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let spelled = dotdir.parent().map(microprotocol_util::realpath).unwrap_or_default().join(&name);
    // and every folder above it, the microspace's root up to (not including) `/`: renaming one away (and then the dotdir under
    // its new parent, and back) would get round the rule on the dotdir. Each is an exact path, so what is inside the folders
    // stays writable
    let mut ancestors = Vec::new();
    for ancestor in spelled.ancestors().filter(|a| a.parent().is_some()) {
        if let Some(pattern) = anchored_pattern(&ancestor.to_string_lossy(), "$") {
            rules.push(SandboxRule::new("deny", "files-write").with_pattern(&pattern));
        }
        if ancestor != spelled {
            ancestors.push(ancestor.to_path_buf());
        }
    }
    // the old store in any letter case (the volume ignores case, and the literal path rule below does not): anchored to this
    // root, so a temporary microspace under `tmp/` stays writable
    let agents = any_case("agents");
    for tail in [format!("/{agents}/"), format!("/{agents}$")] {
        if let Some(pattern) = anchored_pattern(&spelled.to_string_lossy(), &tail) {
            rules.push(SandboxRule::new("deny", "files-write").with_pattern(&pattern));
        }
    }
    for ancestor in &ancestors {
        let text = ancestor.to_string_lossy();
        let mut rule = SandboxRule::new("deny", "files-write").with_path(&text).with_resolved(&text);
        rule.missing = "ok".into();
        rules.push(rule);
    }
    rules.push(old_store);
    let mut own = SandboxRule::new("deny", "files-write").with_path(&dotdir.display().to_string()).with_resolved(&spelled.to_string_lossy());
    own.missing = "ok".into();
    rules.push(own);
    rules
}

/// the anchored any-case pattern for exactly `path` (`tail` is `$`), or for what is under it (`tail` is raw
/// pattern text such as `/[Aa]gents/`), or None when `path` cannot be spelled in the portable subset of
/// [`policy::pattern_error`] (a non-ASCII or control character: the literal path rule then stands alone)
fn anchored_pattern(path: &str, tail: &str) -> Option<String> {
    let mut pattern = String::from("^");
    for c in path.chars() {
        if c.is_ascii_alphabetic() {
            pattern.push_str(&any_case(&c.to_string()));
        } else if policy::PATTERN_ESCAPABLE.split(' ').any(|e| e.starts_with(c)) && c != '/' {
            pattern.push('\\');
            pattern.push(c);
        } else {
            pattern.push(c);
        }
    }
    pattern.push_str(tail);
    policy::pattern_error(&pattern).is_ok().then_some(pattern)
}

/// the frozen chain and the sandbox env for a microspace root, read from the
/// files on disk: `root` is frozen as the microspace root first (so `$/` and
/// the `$(name)` roots expand against it), then the tiers run through
/// `config_tiers::tiered_chain`, with [`builtin_rules`] at the head. A folder
/// with no `.microspace/` directory is anonymous: tiers 1 and 2 alone (the head is
/// still there). The warnings are dropped: the harness shows them, from its own load
pub fn load_toolbox_chain(root: &str) -> Result<(Vec<SandboxRule>, SandboxEnv), String> {
    let root = locations::freeze_microspace(Some(root));
    let dotdir = Path::new(&root).join(locations::DEFAULT_DOTDIR);
    let files = config_tiers::tier_files(dotdir.is_dir().then_some(dotdir.as_path()));
    let (mut rules, env, _) = config_tiers::tiered_chain(&config_tiers::load_tiers(&files)?)?;
    rules.splice(0..0, builtin_rules(&dotdir));
    Ok((rules, env))
}

/// [`load_toolbox_chain`] and the env lists it read (since v7.10.0), from the same `tier_files`: the rules (the built-in
/// ones at the head), the rows (a repo's file expanded against the filtered environment) and the lists. A caller that
/// filters the environment (`--shell`, a row's source) uses these lists, so it filters as the rows did
pub fn load_toolbox_session(root: &str) -> Result<(Vec<SandboxRule>, SandboxEnv, EnvLists), String> {
    let root = locations::freeze_microspace(Some(root));
    let dotdir = Path::new(&root).join(locations::DEFAULT_DOTDIR);
    let files = config_tiers::tier_files(dotdir.is_dir().then_some(dotdir.as_path()));
    let mut env = environ();
    let (rules, rows, lists, _) = config_tiers::sandbox_session(&config_tiers::load_tiers(&files)?, &mut env)?;
    let mut rules = resolve_rules(rules)?;
    rules.splice(0..0, builtin_rules(&dotdir));
    Ok((rules, rows, lists))
}

/// the declared links for a microspace root (since v8.10.0), from the same tiers [`load_toolbox_session`] reads, with the
/// suite's own: what [`crate::links::load`] gives, and a warning for each table or entry ignored. A toolbox profile
/// loads these itself, so a process started with no `--links` still fences them
pub fn load_toolbox_links(root: &str) -> Result<(Vec<crate::links::DeclaredLink>, Vec<String>), String> {
    let root = locations::freeze_microspace(Some(root));
    let dotdir = Path::new(&root).join(locations::DEFAULT_DOTDIR);
    let files = config_tiers::tier_files(dotdir.is_dir().then_some(dotdir.as_path()));
    Ok(crate::links::load(&config_tiers::load_tiers(&files)?))
}

/// the resolved `[toolbox.chrome]` for a microspace root, read from the files on
/// disk (since v5.9.0): `root` is frozen as the microspace root first, then the
/// levels merge as [`chrome_config::resolve`] has it, least specific first: the
/// user's files, the macrospace's (the user's `macrospace.toml` and
/// `macrospace.local.toml`, then the macrospace's own, when `root` is in a
/// macrospace), then the microspace's. The macrospace's files are added whenever
/// a macrospace is found (`locations::macrospace_config_dir()`), even for a folder
/// with no `.microspace/`: that folder gets the user's files and the macrospace's,
/// and none of a microspace's. Any file that does not load is an error.
///
/// Safe mode: a caller that falls back when this is an error (or that loaded its
/// tiers with `load_tier`, leaving a failing one out) must treat Chrome as off, not
/// use the shorter list: the file left out may hold a `deny` entry
pub fn load_chrome(root: &str) -> Result<chrome_config::ChromeConfig, String> {
    let root = locations::freeze_microspace(Some(root));
    let dotdir = Path::new(&root).join(locations::DEFAULT_DOTDIR);
    let mut files = config_tiers::tier_files(dotdir.is_dir().then_some(dotdir.as_path()));
    let microspace_files = files.split_off(2);
    if let Some(macrospace) = locations::macrospace_config_dir() {
        files.extend(config_tiers::macrospace_tier_files(Some(&macrospace)));
    }
    files.extend(microspace_files);
    chrome_config::resolve(&config_tiers::load_tiers(&files)?)
}

/// the frozen chain for a microspace root, as MICA's tools get it: rules from
/// tier 4, 3, 2, then 1, each `resolved`; an anonymous folder (no
/// .microspace/) gets tiers 2 and 1
pub fn load_toolbox_rules(root: &str) -> Result<Vec<SandboxRule>, String> {
    load_toolbox_chain(root).map(|(rules, _)| rules)
}

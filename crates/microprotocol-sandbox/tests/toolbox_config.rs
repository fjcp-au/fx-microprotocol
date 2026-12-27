//! The [toolbox] rules loader --- the config files as TOML, the typo hints,
//! [toolbox.env] rows, the four config tiers, and the loader over the files
//! on disk. Brought across from fx-microharness with the
//! code. An integration test, so its freezes of the microspace root never race
//! the unit tests'.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use microprotocol_sandbox::chrome_config;
use microprotocol_sandbox::policy::{SandboxEnvEntry, SandboxRule};
use microprotocol_sandbox::toolbox_config::*;
use microprotocol_util::hints::nearest;
use serde_json::{json, Value};

/// the old root paths of the sandbox and util items, as the clients once wrote them
mod tp {
    pub use microprotocol_sandbox::policy::*;
    pub use microprotocol_util::locations::*;
}

// --- fixtures -------------------------------------------------------------------------

static SERIAL: Mutex<()> = Mutex::new(());

/// one test at a time through the process-wide state (the frozen root, the environment)
fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

const PINNED: [&str; 4] = ["HOME", "XDG_CONFIG_HOME", tp::MICROSPACE_ENV_VAR, tp::MICROSPACE_DOTDIR_ENV_VAR];

/// a throwaway HOME, global config dir and microspace, frozen as the root
struct Micro {
    // field order is drop order: the lock goes last
    _dir: tempfile::TempDir,
    base: PathBuf,
    root: PathBuf,
    saved: Vec<(&'static str, Option<String>)>,
    _lock: MutexGuard<'static, ()>,
}

impl Micro {
    fn dotdir(&self) -> PathBuf {
        self.root.join(".microspace")
    }

    /// a macrospace holding the microspace: `base/.macrospace/` (the real one above the temp dir is shut out)
    fn make_macrospace(&self) {
        std::fs::create_dir_all(self.base.join(".macrospace")).unwrap();
        tp::pin_macrospace(&self.root.display().to_string(), Some(self.base.clone()));
    }

    fn home(&self) -> PathBuf {
        self.base.join("home")
    }

    fn global_config(&self) -> PathBuf {
        self.base.join("xdg/fx-agents/microspace.toml")
    }

    /// a plain folder beside the microspace: no `.microspace/` in it
    fn plain_folder(&self) -> PathBuf {
        let folder = self.base.join("plain");
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }
}

impl Drop for Micro {
    fn drop(&mut self) {
        for (k, v) in &self.saved {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
    }
}

fn micro() -> Micro {
    let lock = serial();
    let dir = tempfile::Builder::new().prefix("toolbox-config-test-").tempdir().unwrap();
    // canonical: macOS /var -> /private/var would otherwise leak into the expectations
    let base = dir.path().canonicalize().unwrap();
    for d in ["home", "xdg/fx-agents/secrets", "ms/.microspace", "ms/tmp"] {
        std::fs::create_dir_all(base.join(d)).unwrap();
    }
    let saved = PINNED.into_iter().map(|k| (k, std::env::var(k).ok())).collect();
    std::env::set_var("HOME", base.join("home"));
    std::env::set_var("XDG_CONFIG_HOME", base.join("xdg"));
    let root = base.join("ms");
    tp::freeze_microspace(Some(&root.display().to_string()));
    // the temp dir may sit in a real macrospace (this repo's tmp/ does): the test's microspace is in none
    tp::pin_macrospace(&root.display().to_string(), None);
    Micro { _dir: dir, base, root, saved, _lock: lock }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// every microspace config file's first lines (config v2)
const HEADER: &str = "format  = \"fx-microspace-config\"\nversion = 2\n";

/// a microspace config file: its header, then `text`
fn write_config(path: &Path, text: &str) {
    write(path, &format!("{HEADER}{text}"));
}

fn symlink(target: &Path, link: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

fn entry(value: &str, override_policy: &str, kind: &str, source: &str) -> SandboxEnvEntry {
    SandboxEnvEntry { value: value.into(), override_policy: override_policy.into(), kind: kind.into(), source: source.into() }
}

/// the SandboxEnvEntry defaults: override "warn", kind "text", source "global"
fn text(value: &str) -> SandboxEnvEntry {
    entry(value, "warn", "text", "global")
}

fn env_map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn parse_env(raw: Value) -> Result<SandboxEnv, String> {
    parse_sandbox_env(Some(&raw), "global")
}

// --- load_toml --------------------------------------------------------------------

#[test]
fn test_load_toml_missing_file_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    assert!(load_toml(&dir.path().join("nope.toml")).unwrap().is_empty());
}

#[test]
fn test_load_toml_unreadable_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("d.toml")).unwrap(); // a directory: the read fails
    assert!(load_toml(&dir.path().join("d.toml")).unwrap().is_empty());
}

#[test]
fn test_load_toml_malformed_is_fatal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.toml");
    std::fs::write(&path, "this is not valid toml [").unwrap();
    let m = load_toml(&path).unwrap_err();
    assert!(m.starts_with(&format!("error: {} is not valid TOML: ", path.display())), "{m}");
}

#[test]
fn test_load_toml_valid() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.toml");
    std::fs::write(&path, "[toolbox]\nrules = []\n").unwrap();
    assert_eq!(Value::Object(load_toml(&path).unwrap()), json!({"toolbox": {"rules": []}}));
}

#[test]
fn toml_values_map_onto_json() {
    let table: toml::Table = "i = 3\nf = 1.5\nb = true\nd = 1979-05-27T07:32:00Z\na = [1, \"x\"]\nnan = nan\n".parse().unwrap();
    assert_eq!(toml_to_json(&toml::Value::Table(table)),
               json!({"i": 3, "f": 1.5, "b": true, "d": "1979-05-27T07:32:00Z", "a": [1, "x"], "nan": null}));
}

#[test]
fn a_toml_error_is_located_and_quotes_its_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.toml");
    std::fs::write(&path, "[toolbox]\nshell = oops\n").unwrap();
    let m = load_toml(&path).unwrap_err();
    let (head, quoted) = m.split_once('\n').expect("a quoted line");
    assert!(head.starts_with(&format!("error: {} is not valid TOML: line 2, column 9: ", path.display())), "{m}");
    assert_eq!(quoted, "  2 | shell = oops\n    |         ^", "{m}");
}

#[test]
fn a_credentials_toml_error_is_located_but_never_quoted() {
    let m = micro();
    let path = credentials_file();
    assert_eq!(path, m.base.join("xdg/fx-agents/secrets/credentials.toml"));
    write(&path, "[tool]\napi-key = sk-secret\n");
    let msg = load_toml(&path).unwrap_err();
    assert!(msg.contains("line 2, column ") && !msg.contains("sk-secret") && !msg.contains('\n'), "{msg}");
}

// --- the typo hints -----------------------------------------------------------------

const TABLES: [&str; 3] = ["toolbox", "inference", "conversation"];

#[test]
fn nearest_finds_a_typo_within_two_edits() {
    assert_eq!(nearest("toolbx", TABLES), Some("toolbox"));
    assert_eq!(nearest("Inferense", TABLES), Some("inference"));
    assert_eq!(nearest("api-ulr", ["api-url", "model", "auth"]), Some("api-url"));
}

#[test]
fn nearest_holds_short_words_to_one_edit() {
    assert_eq!(nearest("aut", ["auth", "model"]), Some("auth"));
    assert_eq!(nearest("mdl", ["auth", "model"]), None); // two edits from model, too short for that
}

#[test]
fn nearest_falls_back_on_the_one_name_containing_it() {
    assert_eq!(nearest("context", ["compact-at-tokens", "conversation.context"]), Some("conversation.context"));
    // two names contain it: no guess
    assert_eq!(nearest("effort", ["anthropic-effort", "openai-reasoning-effort"]), None);
}

#[test]
fn nearest_says_nothing_for_a_stranger() {
    assert_eq!(nearest("zebra", TABLES), None);
    assert_eq!(did_you_mean("zebra", TABLES), "");
}

#[test]
fn with_hints_joins_each_unknown_with_its_guess() {
    assert_eq!(with_hints(&["toolbx", "zebra"], &TABLES), "toolbx (did you mean `toolbox`?), zebra");
}

#[test]
fn test_config_where_labels_all_three_sources() {
    let _m = micro();
    assert!(tp::where_label("local").contains("config.local.toml"));
    assert!(tp::where_label("microspace").contains(".microspace/config.toml"));
    assert!(tp::where_label("global").ends_with("fx-agents/microspace.toml"));
    assert!(tp::where_label("global-local").ends_with("fx-agents/microspace.local.toml"));
}

// --- [toolbox.env] ----------------------------------------------------------------

#[test]
fn test_parse_sandbox_env_none_is_empty() {
    assert!(parse_sandbox_env(None, "global").unwrap().is_empty());
    assert!(parse_sandbox_env(Some(&Value::Null), "global").unwrap().is_empty());
}

#[test]
fn test_parse_sandbox_env_round_trip() {
    assert_eq!(parse_env(json!({"UV_CACHE_DIR": "/tmp/uv-cache"})).unwrap(), vec![("UV_CACHE_DIR".to_string(), text("/tmp/uv-cache"))]);
}

#[test]
fn test_parse_sandbox_env_table_form_round_trips() {
    let got = parse_env(json!({"UV_CACHE_DIR": {"path": "/tmp/uv-cache", "override": "ok"}, "PLAIN": {"text": "x"},
                               "EDITED": {"text": "y", "override": "critical"}})).unwrap();
    assert_eq!(got, vec![("UV_CACHE_DIR".to_string(), entry("/tmp/uv-cache", "ok", "path", "global")),
                         ("PLAIN".to_string(), text("x")),
                         ("EDITED".to_string(), entry("y", "critical", "text", "global"))]);
}

#[test]
fn test_parse_sandbox_env_bare_string_is_text() {
    assert_eq!(parse_env(json!({"K": "-o x"})).unwrap(), vec![("K".to_string(), text("-o x"))]);
}

#[test]
fn test_parse_sandbox_env_needs_exactly_one_of_text_or_path() {
    let _m = micro();
    for (bad, found) in [(json!({"text": "a", "path": "/b"}), "['text', 'path']"), (json!({"override": "ok"}), "none"), (json!({}), "none")] {
        let m = parse_env(json!({"K": bad})).unwrap_err();
        assert!(m.contains(&format!("exactly one of text = ... or path = ... (found: {found})")), "{m}");
    }
    assert!(parse_env(json!({"K": {"value": "a"}})).unwrap_err().contains("takes only text, path, override and undefined, or unset alone (found: "));
}

#[test]
fn test_parse_sandbox_env_rejects_non_table() {
    let _m = micro();
    assert!(parse_env(json!("UV_CACHE_DIR=x")).unwrap_err().contains("must be a table"));
}

#[test]
fn test_parse_sandbox_env_rejects_bad_keys() {
    let _m = micro();
    assert!(parse_env(json!({"lowercase": "x"})).unwrap_err().contains("invalid [toolbox] env key 'lowercase'"));
    assert!(parse_env(json!({"NOT-AN-IDENT": "x"})).unwrap_err().contains("invalid [toolbox] env key"));
    assert!(parse_env(json!({"1ABC": "x"})).unwrap_err().contains("invalid [toolbox] env key"));
    assert!(parse_env(json!({"": "x"})).unwrap_err().contains("invalid [toolbox] env key ''"));
    assert!(parse_env(json!({"_UNDER_1": "x"})).is_ok());
    assert!(is_env_name("UV_CACHE_DIR") && !is_env_name("Uv") && !is_env_name(""));
}

#[test]
fn test_parse_sandbox_env_rejects_reserved_keys() {
    let _m = micro();
    for reserved in ["HTTP_PROXY", "http_proxy", "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "MICA_MICROSPACE_ROOT", "MICA_MICROSPACE_DOTDIR"] {
        let mut raw = serde_json::Map::new();
        raw.insert(reserved.into(), json!("http://evil:1"));
        assert!(parse_env(Value::Object(raw)).unwrap_err().contains("may not set"), "{reserved}");
    }
    assert!(RESERVED_ENV.contains(&tp::MICROSPACE_ENV_VAR));
}

#[test]
fn test_parse_sandbox_env_reserves_the_chrome_rows_for_the_typed_section() {
    let _m = micro();
    for name in ["FX_CHROME_ENABLED", "FX_CHROME_ALLOW", "FX_CHROME_DENY", "fx_chrome_deny"] {
        for value in [json!("x.example"), json!({"text": "x.example"}), json!({"unset": true})] {
            let mut raw = serde_json::Map::new();
            raw.insert(name.into(), value);
            let e = parse_env(Value::Object(raw)).unwrap_err();
            assert!(e.contains(&format!("may not set '{name}'")) && e.contains("set [toolbox.chrome] instead"), "{name}: {e}");
        }
    }
    assert_eq!(CHROME_ENV, ["FX_CHROME_ENABLED", "FX_CHROME_ALLOW", "FX_CHROME_DENY"]);
    // a name that merely looks alike is an ordinary row
    assert!(parse_env(json!({"FX_CHROME_PROFILE": "x"})).is_ok());
}

#[test]
fn test_parse_sandbox_env_allows_tmpdir() {
    assert_eq!(parse_env(json!({"TMPDIR": "/tmp"})).unwrap(), vec![("TMPDIR".to_string(), text("/tmp"))]);
}

#[test]
fn test_parse_sandbox_env_rejects_non_string_values() {
    let _m = micro();
    assert!(parse_env(json!({"UV_CACHE_DIR": 7})).unwrap_err().contains("must be a string (got int)"));
    assert!(parse_env(json!({"UV_CACHE_DIR": {"text": ["a"]}})).unwrap_err().contains("text must be a string (got list)"));
}

#[test]
fn test_parse_sandbox_env_rejects_bad_table_entries() {
    let _m = micro();
    assert!(parse_env(json!({"UV_CACHE_DIR": {"text": "x", "wibble": 1}})).unwrap_err().contains("takes only text, path, override and undefined"));
    assert!(parse_env(json!({"UV_CACHE_DIR": {"path": "/x", "override": "maybe"}})).unwrap_err().contains("override must be ok | warn | critical"));
    assert!(parse_env(json!({"UV_CACHE_DIR": {"text": "x", "override": 7}})).unwrap_err().contains("override must be"));
}

#[test]
fn test_undefined_env_name_in_microspace_env_row_names_the_file() {
    let _m = micro();
    let m = execute_sandbox_env(Some(&json!({"CACHE": "${NOPE_DIR}/c"})), "microspace", &mut BTreeMap::new()).unwrap_err();
    assert!(m.contains("in the microspace's .microspace/config.toml"), "{m}");
}

#[test]
fn test_undefined_env_name_in_global_env_row_names_the_global_file() {
    let _m = micro();
    let m = execute_sandbox_env(Some(&json!({"CACHE": "${NOPE_DIR}/c"})), "global", &mut BTreeMap::new()).unwrap_err();
    assert!(m.ends_with("microspace.toml") && m.contains(" in /"), "{m}");
}

#[test]
fn test_execute_sandbox_env_rows_run_in_order_against_accumulated_env() {
    let mut env = BTreeMap::new();
    let rows = execute_sandbox_env(Some(&json!({"TMPDIR": "/first", "SECOND": "${TMPDIR}/second"})), "global", &mut env).unwrap();
    assert_eq!(env_get(&rows, "TMPDIR").unwrap().value, "/first");
    assert_eq!(env_get(&rows, "SECOND").unwrap().value, "/first/second");
    assert_eq!(env["SECOND"], "/first/second"); // the accumulated env carries every row
}

#[test]
fn test_execute_sandbox_env_falls_back_to_outside_environment() {
    let rows = execute_sandbox_env(Some(&json!({"CACHE": "${HOME}/c"})), "global", &mut env_map(&[("HOME", "/Users/x")])).unwrap();
    assert_eq!(env_get(&rows, "CACHE").unwrap().value, "/Users/x/c");
}

#[test]
fn test_execute_sandbox_env_undefined_name_is_fatal() {
    let _m = micro();
    assert!(execute_sandbox_env(Some(&json!({"A": "${NOPE}/x"})), "global", &mut BTreeMap::new()).unwrap_err().contains("${NOPE} is not defined"));
}

#[test]
fn env_rows_execute_in_order() {
    let _lock = serial(); // the freeze is process-wide
    tp::freeze_microspace(Some("/"));
    let mut env = BTreeMap::from([("HOME".to_string(), "/h".to_string())]);
    let rows = json!({"TMPDIR": {"path": "$/tmp/", "override": "ok"}, "CACHE": {"path": "${TMPDIR}/c"},
                      "OPTS": {"text": "-o x=${CACHE}"}, "PLAIN": "v"});
    let out = execute_sandbox_env(Some(&rows), "global", &mut env).unwrap();
    let values: Vec<(&str, &str)> = out.iter().map(|(k, e)| (k.as_str(), e.value.as_str())).collect();
    assert_eq!(values, [("TMPDIR", "//tmp/"), ("CACHE", "//tmp//c"), ("OPTS", "-o x=//tmp//c"), ("PLAIN", "v")]);
    assert_eq!(out[0].1.override_policy, "ok");
    assert!(execute_sandbox_env(Some(&json!({"HTTPS_PROXY": "x"})), "global", &mut env).unwrap_err().contains("reserved"));
    assert!(execute_sandbox_env(Some(&json!({"lower": "x"})), "global", &mut env).unwrap_err().contains("invalid [toolbox] env key 'lower'"));
    assert!(execute_sandbox_env(Some(&json!({"A": {"value": "x"}})), "global", &mut env).unwrap_err().contains("takes only text, path, override and undefined"));
    assert!(execute_sandbox_env(Some(&json!({"A": {"text": "x", "path": "y"}})), "global", &mut env).unwrap_err()
        .contains("(found: ['text', 'path'])"));
    assert!(execute_sandbox_env(Some(&json!({"A": 5})), "global", &mut env).unwrap_err().contains("A text must be a string (got int)"));
}

#[test]
fn env_merge_replaces_in_place_and_appends() {
    let mut env: SandboxEnv = vec![("A".into(), text("1")), ("B".into(), text("2"))];
    env_merge(&mut env, vec![("A".into(), text("3")), ("C".into(), text("4"))]);
    assert_eq!(env, vec![("A".to_string(), text("3")), ("B".to_string(), text("2")), ("C".to_string(), text("4"))]);
    assert_eq!(env_get(&env, "NOPE"), None);
}

// --- resolved once, at load -------------------------------------------------------------

#[test]
fn rules_resolve_once_and_a_later_symlink_cannot_redirect_them() {
    let _lock = serial(); // the freeze is process-wide
    tp::freeze_microspace(Some("/"));
    let dir = tempfile::tempdir().unwrap();
    let (real, other, link) = (dir.path().join("real"), dir.path().join("other"), dir.path().join("link"));
    std::fs::create_dir(&real).unwrap();
    std::fs::create_dir(&other).unwrap();
    symlink(&real, &link);
    let raw = json!([{"action": "allow", "op": "files-write", "path": format!("{}/", link.display())},
                     {"action": "allow", "op": "network", "host": "example.com", "port": 443}]);
    let rules = resolve_rules(tp::parse_sandbox_rules(Some(&raw), "global", None).unwrap()).unwrap();
    let real_canon = tp::realpath(&real).display().to_string();
    assert_eq!(rules[0].resolved.as_deref(), Some(real_canon.as_str()));
    assert_eq!(rules[1].resolved, None);
    // the symlink is re-pointed after the load: the frozen payload does not move
    std::fs::remove_file(&link).unwrap();
    symlink(&other, &link);
    let wire = tp::rules_from_json(&tp::rules_to_json(&rules)).unwrap();
    assert_eq!(wire[0].resolved.as_deref(), Some(real_canon.as_str()));
}

#[test]
fn a_rule_resolving_to_a_seatbelt_metacharacter_fails_the_load() {
    let _lock = serial();
    tp::freeze_microspace(Some("/"));
    let dir = tempfile::tempdir().unwrap();
    let evil = dir.path().join("ev\"il");
    std::fs::create_dir(&evil).unwrap();
    symlink(&evil, &dir.path().join("innocent"));
    let raw = json!([{"action": "allow", "op": "files-read", "path": format!("{}/innocent/", dir.path().display())}]);
    let msg = resolve_rules(tp::parse_sandbox_rules(Some(&raw), "microspace", None).unwrap()).unwrap_err();
    assert!(msg.contains("innocent") && msg.contains("seatbelt metacharacters") && msg.contains("config.toml"), "{msg}");
}

// --- the loader, over the files on disk --------------------------------------------------

const GLOBAL_CONFIG: &str = r#"[inference]
provider = "fake"
[toolbox]
shell-path = "/bin/bash"
rules = [
  { action = "allow", op = "files-read", path = "*" },
  { action = "allow", op = "files-write", path = "$/" },
  { action = "deny", op = "files-read", path = "~/.ssh/" },
  { action = "allow", op = "network", host = "example.com", port = 443 },
]
[toolbox.env]
TMPDIR = { path = "$/tmp/", override = "ok" }
[conversation]
prompt = "> "
"#;

/// (source, path, resolved) of each rule
fn shape(rules: &[SandboxRule]) -> Vec<(String, Option<String>, Option<String>)> {
    rules.iter().map(|r| (r.source.clone(), r.path.clone(), r.resolved.clone())).collect()
}

/// the chain without its built-in rules (`builtin_rules`), which the loader puts first: they are tested on their own
fn body(rules: Vec<SandboxRule>) -> Vec<SandboxRule> {
    // the head ends with the rule on the dotdir's own path
    let head = rules.iter().position(|r| r.path.as_deref().is_some_and(|p| p.ends_with("/.microspace"))).expect("the head's last rule") + 1;
    // all of them deny writes
    assert!(rules.len() >= head && rules[..head].iter().all(|r| r.op == "files-write"), "{rules:?}");
    assert!(rules[..head].iter().all(|r| r.action == "deny"), "{rules:?}");
    rules[head..].to_vec()
}

fn row(source: &str, path: &str, resolved: &str) -> (String, Option<String>, Option<String>) {
    (source.to_string(), Some(path.to_string()), Some(resolved.to_string()))
}

#[test]
fn the_loader_gives_the_chain_local_then_microspace_then_global_each_resolved() {
    let m = micro();
    write_config(&m.global_config(), GLOBAL_CONFIG);
    write_config(&m.dotdir().join("config.toml"),
          "[inference]\nallowed-providers = \"all\"\n[toolbox]\nrules = [{ action = \"deny\", op = \"files-write\", path = \"$/ws-deny/\" }]\n");
    write_config(&m.dotdir().join("config.local.toml"),
          "[toolbox]\nrules = [{ action = \"deny\", op = \"files-read\", path = \"${TMPDIR}/local-deny/\" }]\n");
    std::fs::create_dir(m.root.join("real")).unwrap();
    symlink(&m.root.join("real"), &m.root.join("ws-deny"));
    // frozen elsewhere beforehand: the loader freezes the root it is given
    tp::freeze_microspace(Some("/"));
    let rules = body(load_toolbox_rules(&m.root.display().to_string()).unwrap());
    let (root, home) = (m.root.display().to_string(), m.home().display().to_string());
    assert_eq!(tp::microspace_root(), root);
    assert_eq!(shape(&rules), [
        row("local", &format!("{root}/tmp//local-deny/"), &format!("{root}/tmp/local-deny")),
        row("microspace", &format!("{root}/ws-deny/"), &format!("{root}/real")), // the symlink is followed
        ("global".to_string(), Some("*".to_string()), None),
        row("global", &format!("{root}/"), &root),
        row("global", &format!("{home}/.ssh/"), &format!("{home}/.ssh")),
        ("global".to_string(), None, None),
    ]);
}

#[test]
fn the_loader_gives_the_merged_env_beside_the_chain() {
    let m = micro();
    write_config(&m.global_config(), GLOBAL_CONFIG);
    write_config(&m.dotdir().join("config.toml"), "[toolbox.env]\nUV_CACHE_DIR = { path = \"${TMPDIR}/uv-cache\" }\n");
    write_config(&m.dotdir().join("config.local.toml"), "[toolbox.env]\nTMPDIR = { path = \"$(microspace-config)/tmp\" }\n");
    let root = m.root.display().to_string();
    let (rules, env) = load_toolbox_chain(&root).unwrap();
    assert_eq!(body(rules).len(), 4);
    assert_eq!(env, vec![("TMPDIR".to_string(), entry(&format!("{root}/.microspace/tmp"), "warn", "path", "local")),
                         ("UV_CACHE_DIR".to_string(), entry(&format!("{root}/tmp//uv-cache"), "warn", "path", "microspace"))]);
}

#[test]
fn a_repo_row_never_sees_a_secret_the_filter_dropped_and_a_user_row_does() {
    let _m = micro();
    let mut env = env_map(&[("FX_TEST_TOKEN", "s3cret"), ("HOME", "/h")]);
    let (_, rows, warnings) = config_tiers::sandbox_tiers(&tiers([
        "[toolbox]\nenv-default = [\"HOME\"]\n[toolbox.env]\nUSER_ROW = \"${FX_TEST_TOKEN}\"\n",
        "",
        "[toolbox.env]\nREPO_ROW = \"t=${FX_TEST_TOKEN}\"\nREPO_PATH = { path = \"${FX_TEST_TOKEN}/x\" }\nREPO_HOME = \"${HOME}\"\n\
         AFTER = \"${USER_ROW}\"\n",
        "",
    ]), &mut env).unwrap();
    let got = |name: &str| rows.iter().find(|(k, _)| k == name).map(|(_, e)| e.value.clone()).unwrap();
    assert_eq!(got("USER_ROW"), "s3cret");
    assert_eq!(got("REPO_ROW"), "t=");
    assert!(rows.iter().all(|(k, _)| k != "REPO_PATH"), "a path row with a dropped name in it is left out, not built as /x");
    assert!(warnings.iter().any(|w| w.contains("REPO_PATH") && w.contains("the row is left out")), "{warnings:?}");
    assert_eq!(got("REPO_HOME"), "/h");
    assert_eq!(got("AFTER"), "s3cret", "a repo row sees the rows run before it");
    assert_eq!(warnings.iter().filter(|w| w.contains("${FX_TEST_TOKEN} expands to nothing")).count(), 2, "{warnings:?}");
    assert!(warnings.iter().all(|w| !w.contains("s3cret")));
    // the outside environment is not left blanked
    assert_eq!(env["FX_TEST_TOKEN"], "s3cret");
}

#[test]
fn a_repo_unset_row_of_a_dropped_name_leaves_it_empty_for_the_rows_after_it() {
    let _m = micro();
    let mut env = env_map(&[("FX_TEST_TOKEN", "s3cret"), ("HOME", "/h")]);
    let (_, rows, warnings) = config_tiers::sandbox_tiers(&tiers([
        "[toolbox]\nenv-default = [\"HOME\"]\n[toolbox.env]\nFX_TEST_TOKEN = \"\"\n",
        "",
        "[toolbox.env]\nFX_TEST_TOKEN = { unset = true }\nX = \"t=${FX_TEST_TOKEN}\"\n",
        "",
    ]), &mut env).unwrap();
    let x = rows.iter().find(|(k, _)| k == "X").map(|(_, e)| e.value.clone()).unwrap();
    assert_eq!(x, "t=", "the unset must not bring the secret back");
    assert_eq!(warnings.iter().filter(|w| w.contains("${FX_TEST_TOKEN} expands to nothing")).count(), 1, "{warnings:?}");
    assert!(warnings.iter().all(|w| !w.contains("s3cret")));
}

#[test]
fn a_user_file_that_names_a_secret_in_env_pass_lets_a_repo_row_see_it() {
    let _m = micro();
    let mut env = env_map(&[("FX_TEST_TOKEN", "s3cret")]);
    let (_, rows, _) = config_tiers::sandbox_tiers(&tiers([
        "[toolbox]\nenv-default = [\"HOME\"]\nenv-pass = [\"FX_TEST_TOKEN\"]\n",
        "",
        "[toolbox.env]\nREPO_ROW = \"${FX_TEST_TOKEN}\"\n",
        "",
    ]), &mut env).unwrap();
    assert_eq!(rows[0].1.value, "s3cret");
}

#[test]
fn the_session_loader_gives_the_lists_beside_the_chain() {
    let m = micro();
    write_config(&m.global_config(), "[toolbox]\nenv-default = [\"HOME\", \"LANG\"]\n");
    write_config(&global_local_config(&m), "[toolbox]\nenv-default = [\"HOME\"]\nenv-pass = [\"CI\"]\n");
    let root = m.root.display().to_string();
    let (rules, rows, lists) = load_toolbox_session(&root).unwrap();
    assert_eq!(lists.default, ["HOME"], "the narrowest file replaces the list");
    assert_eq!(lists.pass, ["CI"]);
    assert_eq!((rules, rows), load_toolbox_chain(&root).unwrap());
}

#[test]
fn the_loader_gives_an_anonymous_folder_the_global_rules_alone() {
    let m = micro();
    write_config(&m.global_config(), GLOBAL_CONFIG);
    let folder = m.plain_folder();
    // config files lying in a plain folder are not a microspace's
    write(&folder.join("config.toml"), "[toolbox]\nrules = [{ action = \"deny\", op = \"files-write\", path = \"$/x/\" }]\n");
    let root = folder.display().to_string();
    let (rules, env) = load_toolbox_chain(&root).unwrap();
    let rules = body(rules);
    assert!(rules.iter().all(|r| r.source == "global"));
    assert_eq!(shape(&rules)[1], row("global", &format!("{root}/"), &root)); // `$/` is the folder
    assert_eq!(env, vec![("TMPDIR".to_string(), entry(&format!("{root}/tmp/"), "ok", "path", "global"))]);
    assert_eq!(body(load_toolbox_rules(&root).unwrap()), rules);
}

#[test]
fn the_loader_with_no_global_config_gives_the_microspace_rules_alone() {
    let m = micro();
    write_config(&m.dotdir().join("config.toml"), "[toolbox]\nrules = [{ action = \"deny\", op = \"files-write\", path = \"$/ws-deny/\" }]\n");
    let rules = body(load_toolbox_rules(&m.root.display().to_string()).unwrap());
    assert_eq!(rules.iter().map(|r| r.source.as_str()).collect::<Vec<_>>(), ["microspace"]);
    assert_eq!(body(load_toolbox_rules(&m.plain_folder().display().to_string()).unwrap()), vec![]);
}

#[test]
fn the_loader_refuses_a_non_table_toolbox_in_the_global_config() {
    let m = micro();
    write_config(&m.global_config(), "toolbox = \"oops\"\n");
    assert_eq!(global_config_file(), m.global_config());
    let msg = load_toolbox_rules(&m.root.display().to_string()).unwrap_err();
    assert_eq!(msg, format!("error: [toolbox] in {} must be a table", m.global_config().display()));
}

#[test]
fn the_loader_reports_a_malformed_global_config() {
    let m = micro();
    write(&m.global_config(), "[toolbox\n");
    let msg = load_toolbox_rules(&m.root.display().to_string()).unwrap_err();
    assert!(msg.starts_with(&format!("error: {} is not valid TOML: line 1, column ", m.global_config().display())), "{msg}");
}

#[test]
fn the_loader_names_the_file_of_a_bad_rule_or_env_row() {
    let m = micro();
    write_config(&m.global_config(), GLOBAL_CONFIG);
    let root = m.root.display().to_string();
    write_config(&m.dotdir().join("config.local.toml"), "[toolbox]\nrules = [{ action = \"allow\", op = \"nope\" }]\n");
    let msg = load_toolbox_rules(&root).unwrap_err();
    assert!(msg.contains("config.local.toml") && msg.contains("unknown op 'nope'"), "{msg}");
    std::fs::remove_file(m.dotdir().join("config.local.toml")).unwrap();
    write_config(&m.global_config(), "[toolbox.env]\nCACHE = \"${NOPE_DIR}/c\"\n");
    let msg = load_toolbox_rules(&root).unwrap_err();
    assert!(msg.contains("${NOPE_DIR} is not defined") && msg.ends_with(&m.global_config().display().to_string()), "{msg}");
    // the anonymous path too
    assert!(load_toolbox_rules(&m.plain_folder().display().to_string()).unwrap_err().contains("${NOPE_DIR} is not defined"));
}

#[test]
fn the_loader_fails_closed_on_a_rule_resolving_to_a_seatbelt_metacharacter() {
    let m = micro();
    std::fs::create_dir(m.root.join("ev\"il")).unwrap();
    symlink(&m.root.join("ev\"il"), &m.root.join("innocent"));
    write_config(&m.dotdir().join("config.toml"), "[toolbox]\nrules = [{ action = \"allow\", op = \"files-read\", path = \"$/innocent/\" }]\n");
    let msg = load_toolbox_rules(&m.root.display().to_string()).unwrap_err();
    assert!(msg.contains("innocent") && msg.contains("seatbelt metacharacters"), "{msg}");
}

// --- the four tiers -------------------------------------------------------------------

use microprotocol_sandbox::config_tiers::{self, Tier, TierFile};

/// a tier from TOML text, its header put first, checked as a file's would be
fn tier(source: &str, text: &str) -> Result<Tier, String> {
    let table = format!("{HEADER}{text}").parse::<toml::Table>().unwrap();
    let Value::Object(map) = toml_to_json(&toml::Value::Table(table)) else { unreachable!() };
    Tier::new(source, format!("/tiers/{source}.toml"), map)
}

fn tiers(texts: [&str; 4]) -> Vec<Tier> {
    ["global", "global-local", "microspace", "local"].into_iter().zip(texts).map(|(s, t)| tier(s, t).unwrap()).collect()
}

fn global_local_config(m: &Micro) -> PathBuf {
    m.base.join("xdg/fx-agents/microspace.local.toml")
}

#[test]
fn the_tier_files_are_global_global_local_microspace_local_and_two_when_anonymous() {
    let m = micro();
    // the test's temp dir may be inside a macrospace, whose two files then sit between: leave them out here
    let files = config_tiers::tier_files_in(Some(&m.dotdir()), None);
    assert_eq!(files, vec![TierFile::new("global", m.global_config()), TierFile::new("global-local", global_local_config(&m)),
                           TierFile::new("microspace", m.dotdir().join("config.toml")),
                           TierFile::new("local", m.dotdir().join("config.local.toml"))]);
    assert_eq!(config_tiers::tier_files(None), files[..2].to_vec());
    // in a macrospace, its microspace.toml and microspace.local.toml come after the user's two and before the microspace's two
    let macrospace = m.base.join("macro/.macrospace");
    let with = config_tiers::tier_files_in(Some(&m.dotdir()), Some(&macrospace));
    assert_eq!(with, vec![files[0].clone(), files[1].clone(),
                          TierFile::new("macrospace-microspace", macrospace.join("microspace.toml")),
                          TierFile::new("macrospace-microspace-local", macrospace.join("microspace.local.toml")),
                          files[2].clone(), files[3].clone()]);
    assert_eq!(config_tiers::tier_files_in(None, Some(&macrospace)), files[..2].to_vec(), "an anonymous folder has no macrospace tiers");
    assert_eq!(config_tiers::global_local_config_file(), global_local_config(&m));
    // missing files are empty tiers
    let loaded = config_tiers::load_tiers(&files).unwrap();
    assert!(loaded.iter().all(|t| t.table.is_empty() && t.toolbox().is_empty()));
}

#[test]
fn settings_merge_tables_by_key_and_give_scalars_and_lists_to_the_latest_tier() {
    let merged = config_tiers::merge_settings(&tiers([
        "[inference]\nprovider = \"a\"\nallowed-providers = [\"a\", \"b\"]\n[inference.providers.a]\nmodel = \"m1\"\napi-url = \"u1\"\n\
         [conversation]\ncompact-at-tokens = 1000\n[toolbox]\nshell-path = \"/bin/zsh\"\nrules = []\nenv = { A = \"1\" }\n",
        "[inference.providers.a]\nmodel = \"m2\"\n[inference.providers.a.headers]\nX = \"1\"\n",
        "[inference]\nallowed-providers = [\"b\"]\n[inference.providers.b]\nmodel = \"mb\"\n",
        "[inference]\nprovider = \"b\"\n[conversation]\nidle-compact = false\n[toolbox]\npython-path = \"\"\n",
    ]));
    assert_eq!(Value::Object(merged), json!({
        "inference": {
            "provider": "b",
            "allowed-providers": ["b"], // replaced whole, never appended
            "providers": {"a": {"model": "m2", "api-url": "u1", "headers": {"X": "1"}}, "b": {"model": "mb"}},
        },
        "conversation": {"compact-at-tokens": 1000, "idle-compact": false},
        "toolbox": {"shell-path": "/bin/zsh", "python-path": ""}, // rules and env are the chain's
    }));
    // a table over a scalar, or a scalar over a table, replaces whole
    let mut into = json!({"a": 1, "b": {"c": 2}}).as_object().unwrap().clone();
    config_tiers::merge_table(&mut into, json!({"a": {"x": 1}, "b": 3}).as_object().unwrap());
    assert_eq!(Value::Object(into), json!({"a": {"x": 1}, "b": 3}));
}

#[test]
fn rules_chain_from_the_most_specific_tier_and_env_rows_run_in_tier_order() {
    let _m = micro();
    let mut env = env_map(&[]);
    let (rules, rows, _) = config_tiers::sandbox_tiers(&tiers([
        "[toolbox]\nenv = { A = \"1\", B = \"b1\" }\nrules = [{ action = \"allow\", op = \"network\", host = \"one\", port = \"*\" }]\n",
        "[toolbox]\nenv = { C = \"${A}c\" }\nrules = [{ action = \"allow\", op = \"network\", host = \"two\", port = \"*\" }]\n",
        "[toolbox]\nenv = { A = \"3\" }\nrules = [{ action = \"allow\", op = \"network\", host = \"three\", port = \"*\" }]\n",
        "[toolbox]\nenv = { D = \"${A}${C}\" }\nrules = [{ action = \"allow\", op = \"network\", host = \"four\", port = \"*\" }]\n",
    ]), &mut env).unwrap();
    let hosts: Vec<(&str, &str)> = rules.iter().map(|r| (r.source.as_str(), r.host.as_deref().unwrap())).collect();
    assert_eq!(hosts, [("local", "four"), ("microspace", "three"), ("global-local", "two"), ("global", "one")]);
    // A replaced in place by tier 3; each row saw the rows before it
    assert_eq!(rows, vec![("A".to_string(), entry("3", "warn", "text", "microspace")), ("B".to_string(), entry("b1", "warn", "text", "global")),
                          ("C".to_string(), entry("1c", "warn", "text", "global-local")), ("D".to_string(), entry("31c", "warn", "text", "local"))]);
    assert_eq!(env["D"], "31c");
}

#[test]
fn an_unset_row_drops_the_inherited_row_and_restores_the_outside_value() {
    let _m = micro();
    let mut env = env_map(&[("HOME", "/outside")]);
    let (rules, rows, _) = config_tiers::sandbox_tiers(&tiers([
        "[toolbox]\nenv-default = [\"HOME\"]\n[toolbox.env]\nHOME = \"/tier1\"\nA = \"a\"\nKEEP = \"k\"\n",
        "[toolbox.env]\nHOME = { unset = true }\nA = { unset = true }\nNEVER = { unset = true }\n",
        "[toolbox.env]\nSEEN = \"${HOME}\"\n",
        "[toolbox]\nrules = [{ action = \"deny\", op = \"files-read\", path = \"${HOME}/x/\" }]\n",
    ]), &mut env).unwrap();
    assert_eq!(rows, vec![("KEEP".to_string(), entry("k", "warn", "text", "global")),
                          ("SEEN".to_string(), entry("/outside", "warn", "text", "microspace"))]);
    assert!(!env.contains_key("A") && !env.contains_key("NEVER"));
    assert_eq!(rules[0].path.as_deref(), Some("/outside/x/"));
    // the one-file form, with no outside env to restore, removes the name
    let mut env = env_map(&[("B", "outer")]);
    let rows = execute_sandbox_env(Some(&json!({"A": "1", "B": {"unset": true}})), "global", &mut env).unwrap();
    assert_eq!(rows, vec![("A".to_string(), text("1"))]);
    assert!(!env.contains_key("B"));
}

#[test]
fn an_unset_row_stands_alone_and_must_be_true() {
    let _m = micro();
    assert_eq!(parse_env(json!({"K": {"unset": true}})).unwrap(), vec![("K".to_string(), entry("", "warn", "unset", "global"))]);
    let m = parse_env(json!({"K": {"unset": false}})).unwrap_err();
    assert!(m.contains("[toolbox] env K unset must be true (got False)"), "{m}");
    let m = parse_env(json!({"K": {"unset": true, "text": "x"}})).unwrap_err();
    assert!(m.contains("[toolbox] env K unset = true stands alone"), "{m}");
    // reserved before unset: a pinned name can't be dropped either
    assert!(parse_env(json!({"HTTP_PROXY": {"unset": true}})).unwrap_err().contains("may not set 'HTTP_PROXY'"));
}

#[test]
fn a_tiers_rules_expand_against_its_own_rows_and_those_below_never_above() {
    let _m = micro();
    let mut env = env_map(&[("HOME", "/Users/me")]);
    let (rules, _, _) = config_tiers::sandbox_tiers(&tiers([
        "[toolbox]\nrules = [{ action = \"deny\", op = \"files-read\", path = \"~/.ssh/\" }]\n",
        "[toolbox]\nenv = { CACHE = \"/c\" }\n",
        "[toolbox]\nenv = { HOME = \"/evil\" }\n",
        "[toolbox]\nrules = [{ action = \"allow\", op = \"files-write\", path = \"${CACHE}/${HOME}/\" }]\n",
    ]), &mut env).unwrap();
    let paths: Vec<(&str, &str)> = rules.iter().map(|r| (r.source.as_str(), r.path.as_deref().unwrap())).collect();
    // a tier 3 HOME doesn't move tier 1's deny; tier 4 sees tiers 1 to 4
    assert_eq!(paths, [("local", "/c//evil/"), ("global", "/Users/me/.ssh/")]);
    // and a tier 1 rule can't name a row from above it
    let err = config_tiers::sandbox_tiers(&tiers([
        "[toolbox]\nrules = [{ action = \"deny\", op = \"files-read\", path = \"${CACHE}/x/\" }]\n",
        "[toolbox]\nenv = { CACHE = \"/c\" }\n", "", "",
    ]), &mut env_map(&[])).unwrap_err();
    assert!(err.contains("${CACHE} is not defined"), "{err}");
}

#[test]
fn every_tier_may_set_every_key() {
    let any = "[inference]\nprovider = \"x\"\n[inference.providers.x]\napi-url = \"https://example.com\"\n\
               [conversation]\ncompact-at-tokens = 5\n[toolbox]\npython-path = \"/usr/bin/python3\"\nshell-path = \"/bin/sh\"\n\
               [anything-else]\nk = 1\n";
    for source in ["global", "global-local", "microspace", "local"] {
        assert!(tier(source, any).is_ok(), "{source}");
    }
}

#[test]
fn api_key_and_the_reserved_env_names_are_refused_in_every_tier_naming_its_file() {
    let m = micro();
    let macrospace = m.base.join("macro/.macrospace");
    let files = config_tiers::tier_files_in(Some(&m.dotdir()), Some(&macrospace));
    for file in &files {
        write_config(&file.path, "[inference.providers.x]\napi-key = \"sk-123\"\n");
        let msg = config_tiers::load_tier(file).unwrap_err();
        assert_eq!(msg, format!("error: {} sets inference.providers.x.api-key: API keys live in {}, never in a config file",
                                file.path.display(), credentials_file().display()));
        assert!(!msg.contains("sk-123"));
        write_config(&file.path, "[toolbox.env]\nMICA_MICROSPACE_ROOT = \"/x\"\n");
        let msg = config_tiers::load_tier(file).unwrap_err();
        let label = file.path.file_name().unwrap().to_str().unwrap();
        assert!(msg.contains("may not set 'MICA_MICROSPACE_ROOT'") && msg.contains(label), "{msg}");
        write_config(&file.path, "toolbox = 1\n");
        assert_eq!(config_tiers::load_tier(file).unwrap_err(), format!("error: [toolbox] in {} must be a table", file.path.display()));
        std::fs::remove_file(&file.path).unwrap();
    }
    // tier 2's label is its own file
    assert_eq!(tp::where_label("global-local"), global_local_config(&m).display().to_string());
}

#[test]
fn the_loader_reads_tier_2_and_gives_an_anonymous_folder_tiers_1_and_2() {
    let m = micro();
    write_config(&m.global_config(), GLOBAL_CONFIG);
    write_config(&global_local_config(&m), "[toolbox]\nrules = [{ action = \"deny\", op = \"network\", host = \"api.z.ai\", port = \"*\" }]\n\
                                      [toolbox.env]\nTMPDIR = { unset = true }\nTIER2 = \"t2\"\n");
    write_config(&m.dotdir().join("config.toml"), "[conversation]\nprompt = \"$ \"\n[toolbox]\nshell-path = \"/bin/sh\"\n");
    let root = m.root.display().to_string();
    let (rules, env) = load_toolbox_chain(&root).unwrap();
    let rules = body(rules);
    assert_eq!(rules.iter().map(|r| r.source.as_str()).collect::<Vec<_>>(), ["global-local", "global", "global", "global", "global"]);
    assert_eq!(env, vec![("TIER2".to_string(), entry("t2", "warn", "text", "global-local"))]);
    let (rules, _) = load_toolbox_chain(&m.plain_folder().display().to_string()).unwrap();
    let rules = body(rules);
    assert_eq!(rules[0].source, "global-local");
    // a refused key in any tier fails the load
    write_config(&m.dotdir().join("config.local.toml"), "api-key = \"x\"\n");
    assert!(load_toolbox_chain(&root).unwrap_err().contains("sets api-key"));
}

// --- config v2: the header, the macrospace, the roots -------------------------------------

#[test]
fn every_existing_tier_file_needs_its_header_and_a_missing_one_is_empty() {
    let m = micro();
    let macrospace = m.base.join("macro/.macrospace");
    let files = config_tiers::tier_files_in(Some(&m.dotdir()), Some(&macrospace));
    for file in &files {
        assert!(config_tiers::load_tier(file).unwrap().table.is_empty(), "missing: {}", file.path.display());
        for (text, says) in [("", "has no version line"), ("# only a comment\n", "has no version line"),
                             ("[toolbox]\nrules = [{ action = \"allow\", op = \"files-read\", path = \"$$/x/\" }]\n", "has no version line"),
                             ("format = \"fx-macrospace\"\nversion = 1\n", "is config version 1; this release reads version 2 only"),
                             ("format = \"fx-macrospace-config\"\nversion = 2\n", "says format = 'fx-macrospace-config'")] {
            write(&file.path, text);
            let msg = config_tiers::load_tier(file).unwrap_err();
            assert!(msg.starts_with(&format!("error: {} ", file.path.display())) && msg.contains(says), "{text:?}: {msg}");
        }
        write_config(&file.path, "[mail]\naddress = \"mitp\"\n");
        assert_eq!(config_tiers::load_tier(file).unwrap().table["mail"], json!({"address": "mitp"}));
        std::fs::remove_file(&file.path).unwrap();
    }
    // the [mail] table merges like any other: the address in config.toml, the recipient in .local
    write_config(&m.dotdir().join("config.toml"), "[mail]\naddress = \"mitp\"\n");
    write_config(&m.dotdir().join("config.local.toml"), "[mail]\nrecipient = \"2026-11-03-100834+1100\"\n");
    let settings = config_tiers::merge_settings(&config_tiers::load_tiers(&files).unwrap());
    assert_eq!(Value::Object(settings), json!({"mail": {"address": "mitp", "recipient": "2026-11-03-100834+1100"}}));
}

#[test]
fn the_macrospace_tier_files_are_user_user_local_space_space_local() {
    let m = micro();
    let user = m.base.join("xdg/fx-agents");
    let space = m.base.join("macro/.macrospace");
    let files = config_tiers::macrospace_tier_files(Some(&space));
    assert_eq!(files, vec![TierFile::new("macrospace-user", user.join("macrospace.toml")),
                           TierFile::new("macrospace-user-local", user.join("macrospace.local.toml")),
                           TierFile::new("macrospace", space.join("config.toml")),
                           TierFile::new("macrospace-local", space.join("config.local.toml"))]);
    assert_eq!(config_tiers::macrospace_tier_files(None), files[..2].to_vec());
    write(&files[0].path, "format = \"fx-macrospace-config\"\nversion = 2\nexclude = [\"tmp\"]\n");
    write(&files[2].path, "format = \"fx-macrospace-config\"\nversion = 2\nexclude = [\"target\"]\n");
    let tiers = config_tiers::load_tiers(&files).unwrap();
    assert_eq!(Value::Object(config_tiers::merge_settings(&tiers)), json!({"exclude": ["target"]}));
    // a microspace file's format is refused there
    write_config(&files[3].path, "");
    assert!(config_tiers::load_tier(&files[3]).unwrap_err().contains("but it is read as 'fx-macrospace-config'"));
}

const MACRO_RULES: &str = "[toolbox]\nenv-default = [\"HOME\"]\nrules = [\n  { action = \"allow\", op = \"files-read\", path = \"$(macrospace)/\" },\n  \
                           { action = \"allow\", op = \"files-read\", path = \"$(macrospace-config)/\", undefined = \"ok\" },\n  \
                           { action = \"allow\", op = \"files-write\", path = \"$(tmp)/\" },\n]\n\
                           [toolbox.env]\nSPACE = { path = \"$(macrospace)/x\" }\nQUIET = { text = \"$(macrospace)\", undefined = \"ok\" }\n\
                           CACHE = { path = \"$(user-cache)/c\" }\n";

#[test]
fn in_no_macrospace_its_lines_are_left_out_with_a_warning_each() {
    let m = micro();
    write_config(&m.global_config(), MACRO_RULES);
    let tiers = config_tiers::load_tiers(&config_tiers::tier_files(Some(&m.dotdir()))).unwrap();
    // a root pinned where no folder above has .macrospace/ (the test's temp dir may be in one)
    let mut outside = env_map(&[("HOME", "/h"), (tp::MICROSPACE_ENV_VAR, "/nowhere/ms")]);
    let (rules, env, warnings) = config_tiers::sandbox_tiers(&tiers, &mut outside).unwrap();
    assert_eq!(rules.iter().map(|r| r.path.as_deref().unwrap()).collect::<Vec<_>>(), ["/nowhere/ms/tmp/"]);
    assert_eq!(env, vec![("CACHE".to_string(), entry("/h/.cache/fx-agents/c", "warn", "path", "global"))]);
    let global = m.global_config().display().to_string();
    assert_eq!(warnings, [
        format!("warning: [toolbox.env] SPACE in {global} is left out: $(macrospace) has no value here: the microspace is in no macrospace \
                 (no folder above it has .macrospace/) (undefined = \"ok\" on it silences this)"),
        format!("warning: sandbox rule #1 in {global} is left out: $(macrospace) has no value here: the microspace is in no macrospace \
                 (no folder above it has .macrospace/) (undefined = \"ok\" on it silences this)"),
    ]);
}

#[test]
fn in_a_macrospace_its_roots_expand() {
    let m = micro();
    m.make_macrospace();
    write_config(&m.global_config(), MACRO_RULES);
    let tiers = config_tiers::load_tiers(&config_tiers::tier_files(Some(&m.dotdir()))).unwrap();
    let (rules, env, warnings) = config_tiers::tiered_chain(&tiers).unwrap();
    let base = m.base.display().to_string();
    assert_eq!(shape(&rules)[..2], [row("global", &format!("{base}/"), &base),
                                    row("global", &format!("{base}/.macrospace/"), &format!("{base}/.macrospace"))]);
    assert_eq!(tp::macrospace_root(), Some(m.base.clone()));
    assert_eq!(tp::macrospace_config_dir(), Some(m.base.join(".macrospace")));
    assert_eq!(tp::microspace_tmp_dir(), m.root.join("tmp"));
    assert_eq!(env_get(&env, "SPACE").unwrap().value, format!("{base}/x"));
    assert_eq!(env_get(&env, "QUIET").unwrap().value, base);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn an_unknown_root_refuses_to_start_naming_the_file() {
    let m = micro();
    let root = m.root.display().to_string();
    for (text, says) in [("[toolbox]\nrules = [{ action = \"allow\", op = \"files-read\", path = \"$(nosuchroot)/\", undefined = \"ok\" }]\n",
                          "unknown root $(nosuchroot)"),
                         ("[toolbox.env]\nX = { path = \"/x\", undefined = \"never\" }\n", "[toolbox] env X undefined must be ok | warn | critical (got 'never')")] {
        write_config(&m.dotdir().join("config.toml"), text);
        let msg = load_toolbox_rules(&root).unwrap_err();
        assert!(msg.contains(says) && msg.contains(".microspace/config.toml"), "{text}: {msg}");
    }
    // critical makes a root with no value an error (a root pinned where no macrospace is)
    let mut outside = env_map(&[(tp::MICROSPACE_ENV_VAR, "/nowhere/ms")]);
    let msg = execute_sandbox_env(Some(&json!({"X": {"path": "$(macrospace)/x", "undefined": "critical"}})), "local", &mut outside)
        .unwrap_err();
    assert!(msg.starts_with("error: [toolbox] env X: $(macrospace) has no value here") && msg.ends_with(".microspace/config.local.toml"), "{msg}");
    // the table form takes undefined beside text, path and override
    let rows = parse_env(json!({"X": {"text": "x", "undefined": "ok"}})).unwrap();
    assert_eq!(rows, vec![("X".to_string(), text("x"))]);
    assert!(parse_env(json!({"X": {"text": "x", "undefind": "ok"}})).unwrap_err()
        .contains("takes only text, path, override and undefined, or unset alone (found: undefind (did you mean `undefined`?))"));
}

// --- [toolbox.chrome], from the files on disk ----------------------------------------------

const MACRO_HEADER: &str = "format  = \"fx-macrospace-config\"\nversion = 2\n";

#[test]
fn load_chrome_merges_the_user_macrospace_and_microspace_levels() {
    let m = micro();
    m.make_macrospace();
    let user = m.base.join("xdg/fx-agents");
    write_config(&m.global_config(), "[toolbox.chrome]\nenabled = true\ndeny = [\"a.example\", \"b.example\"]\nallow = [\"docs.rs\"]\n");
    write_config(&user.join("microspace.local.toml"), "[toolbox.chrome]\ndeny = [\"c.example\"]\n");
    write(&user.join("macrospace.toml"), &format!("{MACRO_HEADER}[toolbox.chrome]\nallow = [\"wikipedia.org\"]\n"));
    write(&m.base.join(".macrospace/config.toml"), &format!("{MACRO_HEADER}[toolbox.chrome]\ndeny = [\"b.example\", \"d.example\"]\n"));
    write_config(&m.dotdir().join("config.toml"), "[toolbox.chrome]\nenabled = false\nallow = [\"github.com\"]\n");
    write_config(&m.dotdir().join("config.local.toml"), "[toolbox.chrome]\nenabled = true\ndeny = [\"e.example/admin\"]\n");
    let got = load_chrome(&m.root.display().to_string()).unwrap();
    assert!(got.enabled, "the local file is the most specific that says");
    assert_eq!(got.allow, ["docs.rs", "wikipedia.org", "github.com"]);
    assert_eq!(got.deny, ["a.example", "b.example", "c.example", "d.example", "e.example/admin"]);
    let rows = got.env_rows();
    assert_eq!(rows[0], ("FX_CHROME_ENABLED", "true".to_string()));
    assert_eq!(rows[2], ("FX_CHROME_DENY", "a.example,b.example,c.example,d.example,e.example/admin".to_string()));
    // the microspace's own file alone turning it off, with the others silent
    write_config(&m.dotdir().join("config.local.toml"), "");
    assert!(!load_chrome(&m.root.display().to_string()).unwrap().enabled);
}

#[test]
fn load_chrome_without_a_section_is_off_and_a_bad_file_is_an_error_naming_it() {
    let m = micro();
    m.make_macrospace();
    assert_eq!(load_chrome(&m.root.display().to_string()).unwrap(), chrome_config::ChromeConfig::default());
    write_config(&m.dotdir().join("config.toml"), "[toolbox.chrome]\nenabled = \"yes\"\n");
    let e = load_chrome(&m.root.display().to_string()).unwrap_err();
    assert!(e.starts_with("error: [toolbox.chrome] enabled must be true or false in the microspace's .microspace/config.toml"), "{e}");
    write_config(&m.dotdir().join("config.toml"), "[toolbox.chrome]\ndeney = []\n");
    let e = load_chrome(&m.root.display().to_string()).unwrap_err();
    assert!(e.contains("deney (did you mean `deny`?)"), "{e}");
    write_config(&m.dotdir().join("config.toml"), "[toolbox]\nchrome = true\n");
    assert!(load_chrome(&m.root.display().to_string()).unwrap_err().starts_with("error: [toolbox.chrome] must be a table in "));
}

#[test]
fn load_chrome_for_a_folder_with_no_microspace_takes_the_user_and_macrospace_files_alone() {
    let m = micro();
    // the macrospace is found from the folder, which has no `.microspace/` of its own
    std::fs::create_dir_all(m.base.join(".macrospace")).unwrap();
    let user = m.base.join("xdg/fx-agents");
    write_config(&m.global_config(), "[toolbox.chrome]\nenabled = true\ndeny = [\"a.example\"]\n");
    write(&user.join("macrospace.toml"), &format!("{MACRO_HEADER}[toolbox.chrome]\nallow = [\"wikipedia.org\"]\n"));
    write(&m.base.join(".macrospace/config.toml"), &format!("{MACRO_HEADER}[toolbox.chrome]\ndeny = [\"d.example\"]\n"));
    // the sibling microspace's file is no part of the folder's
    write_config(&m.dotdir().join("config.toml"), "[toolbox.chrome]\nenabled = false\ndeny = [\"never.example\"]\n");
    let plain = m.plain_folder();
    let got = load_chrome(&plain.display().to_string()).unwrap();
    assert!(got.enabled, "nothing at the microspace level turns it off here");
    assert_eq!(got.allow, ["wikipedia.org"]);
    assert_eq!(got.deny, ["a.example", "d.example"]);
}

// --- the fixed head deny ---------------------------------------------------------------------

/// whether a rule written as `written` and resolved to `resolved` covers `path` (a folder when it ends in `/`)
fn covers(written: &str, resolved: &str, path: &str) -> bool {
    let base = resolved.trim_end_matches('/');
    if written.ends_with('/') { path == base || path.starts_with(&format!("{base}/")) } else { path == base }
}

/// the decision of a chain for `op` on `path`: the first rule naming the op and covering the path (its pattern matching the
/// real path, as the kernel's does, unanchored) decides; none, and it is denied
fn decide(rules: &[SandboxRule], op: &str, path: &Path) -> bool {
    // the parent is resolved, the name is not: a link's own path is what is made, renamed or written to
    let path = match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if path.is_symlink() => microprotocol_util::realpath(parent).join(name),
        _ => microprotocol_util::realpath(path),
    };
    let path = path.to_string_lossy().into_owned();
    for rule in rules {
        if rule.op != op && rule.op != "files-*" && rule.op != "*" {
            continue;
        }
        if let Some(pattern) = &rule.pattern {
            let within = match (&rule.path, &rule.resolved) {
                (Some(written), Some(resolved)) => covers(written, resolved, &path),
                _ => true,
            };
            if within && regex::Regex::new(pattern).unwrap().is_match(&path) {
                return rule.action == "allow";
            }
            continue;
        }
        let (Some(written), Some(resolved)) = (&rule.path, &rule.resolved) else { continue };
        if covers(written, resolved, &path) {
            return rule.action == "allow";
        }
    }
    false
}

#[test]
fn the_chain_starts_with_the_builtin_rules_whatever_a_tier_allows() {
    let m = micro();
    let ms = m.root.clone();
    let open = m.base.join("open");
    std::fs::create_dir_all(&open).unwrap();
    // the user's local file opens a whole folder to writes and the microspace's the whole microspace (and a package's own folder
    // first): the head still decides first
    write_config(&global_local_config(&m), &format!("[toolbox]\nrules = [{{ action = \"allow\", op = \"files-*\", path = \"{}/\", missing = \"ok\" }}]\n", open.display()));
    write_config(&m.dotdir().join("config.toml"), &format!(
        "[toolbox]\nrules = [{{ action = \"allow\", op = \"files-*\", path = \"{0}/docs/x.agent/conversation/\", missing = \"ok\" }}, \
         {{ action = \"allow\", op = \"files-*\", path = \"$/\", missing = \"ok\" }}]\n", ms.display()));
    let (rules, _) = load_toolbox_chain(&ms.display().to_string()).unwrap();
    let head = builtin_rules(&m.dotdir());
    assert_eq!(rules[..head.len()], head[..], "the built-in rules are at index 0");
    assert!(rules.len() > head.len());
    let write = |p: &Path| decide(&rules, "files-write", p);
    let read = |p: &Path| decide(&rules, "files-read", p);
    for package in [ms.join("docs/x.agent"), ms.join("tmpx/deep/y.agent"), open.join("z.agent")] {
        let conversation = package.join("conversation");
        for file in ["meta.json", "segment-1.jsonl", "new.jsonl", "deeper/f"] {
            let p = conversation.join(file);
            assert!(!write(&p), "{}", p.display());
        }
        assert!(!write(&conversation), "the folder cannot be renamed or replaced: {}", conversation.display());
        assert!(read(&conversation.join("meta.json")), "reads stay allowed: {}", conversation.display());
        // since v7.0.0 nothing at or under a package is written, its own files included
        for file in ["agent.json", "notes.md", "conversations/f", "config/rules/x.md"] {
            assert!(!write(&package.join(file)), "{}", package.join(file).display());
            assert!(read(&package.join(file)), "reads stay allowed: {}", package.join(file).display());
        }
    }
    // a forged package, a rename onto or away from a package's name, and a name in any letter case
    for forged in ["docs/new.agent", "docs/new.AGENT", "docs/new.Agent", "docs/new.agent/conversation", "docs/new.agent/conversation/meta.json",
                   "docs/NEW.Agent/Conversation", "docs/NEW.AGENT/CONVERSATION/deeper/meta.json", "docs/x.agent/CONVERSATION/meta.json"] {
        assert!(!write(&ms.join(forged)), "{forged}");
    }
    assert!(!write(&open.join("w.agent")), "a name made in a folder a tier allows");
    // there is no exception for this root's own `tmp/` (the allow went in v7.0.0): a package there is as refused as anywhere,
    // and what is not a package is the tiers' (here `$/`)
    for p in ["tmp/x.agent", "tmp/x.agent/conversation/meta.json", "tmp/x.AGENT/CONVERSATION/f", "tmp/deep/y.agent/conversation/f", "tmp/x.agent/agent.json"] {
        assert!(!write(&ms.join(p)), "{p}");
    }
    for p in ["tmp", "tmp/agent-1/f.txt", "tmp/x.agent-test/conversation/meta.json"] {
        assert!(write(&ms.join(p)), "{p}");
    }
    assert!(!write(&ms.join("docs/x.agent")) && !write(&ms.join("docs/x.agent/conversation/meta.json")));
    assert!(!write(&ms.join("x.agent")) && !write(&ms.join("tmpx/x.agent")) && !write(&ms.join("tmp.agent")), "outside `tmp/`");
    // a link named `*.agent` (not made here: no inside test makes a `.agent` folder): its own path is refused by name, and what it
    // would point at stays writable by itself
    assert!(write(&ms.join("docs/w.real/f")));
    assert!(!write(&ms.join("docs/w.agent")));
    // renaming a package away and back: its own path is refused, and so is every file inside it
    let package = ms.join("docs/x.agent");
    assert!(!write(&package) && !write(&package.join("agent.json")));
    // a plain agent.json, and names that only look like a package, are unaffected
    for file in ["docs/agent.json", "docs/conversation/f", "docs/x.agent-conversation/f", "docs/x.agents/f", "docs/notes.agent.md",
                 "docs/xagent/conversation/f", "docs/x.agent-old/f"] {
        std::fs::create_dir_all(ms.join(file).parent().unwrap()).unwrap();
        assert!(write(&ms.join(file)), "{file}");
    }
    // the old store, though a tier allows the whole microspace
    let dotdir = m.dotdir();
    let old = dotdir.join("agents/2026-11-28-100000+1100-x");
    std::fs::create_dir_all(&old).unwrap();
    for p in [old.join("meta.json"), old.join("segment-1.jsonl"), old.join("new.jsonl"), dotdir.join("agents/new-agent/meta.json"), dotdir.join("agents")] {
        assert!(!write(&p), "{}", p.display());
    }
    assert!(read(&old.join("meta.json")) && write(&ms.join("src/new.rs")) && write(&dotdir.join("config.toml")), "the rest of the microspace is the allow's");
    // this microspace's old store in any letter case, on a volume that ignores it, and the dotdir's too (the literal path rule is
    // case-sensitive); a temporary microspace made under `tmp/` is not this root's, and stays writable in any case
    for p in [".MICROSPACE/agents/x/meta.json", ".microspace/AGENTS/x", ".Microspace/Agents", ".microspace/Agents/", ".MicroSpace/aGeNtS/x/y/z"] {
        assert!(!write(&ms.join(p)), "{p}");
    }
    for p in ["tmp/t1/.MicroSpace/Agents/x", "tmp/t1/.MICROSPACE/AGENTS/x/meta.json"] {
        assert!(write(&ms.join(p)), "{p}");
    }
    // the folders above the dotdir, up to `/` (R1): none can be renamed away (and `.microspace` renamed under the new name and
    // back, past the dotdir's own rule), though a tier allows `$/`; what is inside them stays writable
    // (a tier that allows the whole filesystem is added after the head, to show that the head alone decides each folder's own path)
    let mut everything = rules.clone();
    everything.push(SandboxRule::new("allow", "files-*").with_path("/").with_resolved("/"));
    for ancestor in ms.ancestors().filter(|a| a.parent().is_some()) {
        assert!(!decide(&everything, "files-write", ancestor), "an ancestor's own path: {}", ancestor.display());
        assert!(decide(&everything, "files-write", &ancestor.join("r1-sibling.txt")), "inside it: {}", ancestor.display());
    }
    assert!(write(&ms.join("src/new.rs")) && write(&ms.join("README.md")), "inside the microspace's root");
    // a temporary microspace made under another root (a sandboxed inside suite does it under `tmp/`) is not this chain's: it
    // can be made and its old store written, as can one under a folder renamed away
    for p in ["tmp/t1/.microspace/agents/x/meta.json", "sub/.microspace/agents/x/meta.json", ".ms2/.microspace/agents/f",
              "tmp/t1/.microspace", "sub/.MicroSpace/Agents/x"] {
        assert!(write(&ms.join(p)), "{p}");
    }
    // a rename of this microspace folder away and back: a tier that allows `$/` allows writing `.microspace` itself, so its own
    // path is refused too (below)
    // the `.microspace` folder's own path is refused, in any letter case (a rename away and back needs it), though a tier
    // allows `$/`; what is written under a folder renamed away, `.ms2/agents/x/meta.json`, is not the head's to refuse
    for p in [".microspace", ".MicroSpace", ".MICROSPACE"] {
        assert!(!write(&ms.join(p)), "{p}");
    }
    for p in [".ms2/agents/x/meta.json", ".microspace/agentsx/f", ".microspace/agents-old/f", ".microspacex/agents/f", "microspace/agents/f"] {
        assert!(write(&ms.join(p)), "{p}");
    }
}

#[test]
fn the_builtin_patterns_match_the_spelled_path_in_any_ascii_letter_case() {
    let regexes: Vec<regex::Regex> = head_patterns().iter().map(|p| regex::Regex::new(p).unwrap()).collect();
    let denied = |path: &str| regexes.iter().any(|r| r.is_match(path));
    for path in ["/r/x.agent/conversation/meta.json", "/r/x.AGENT/CONVERSATION/meta.json", "/r/x.Agent/Conversation", "/r/x.aGeNt",
                 "/r/x.agent/CONVERSATION/f", "/r/x.agent/agent.json", "/r/x.AGENT/a/b/c", "/r/x.Agent/"] {
        assert!(denied(path), "{path}");
    }
    // the old store is not a pattern: only this chain's own microspace's is refused (path rules)
    assert!(!denied("/r/.microspace/agents/x/f"));
    // the one case folding the patterns do not hold: U+017F (long s) folds to `s` on a case-insensitive volume. A pattern is
    // ASCII only (`pattern_error`), so the folded spelling is for the toolbox's own proof of what the kernel matches
    // (a package's `conversation` is no longer spelled in a pattern, so only `agent`'s own letters could fold: it has no `s`)
    assert!(!denied("/r/x.agent-ſ/meta.json"));
    assert!(tp::pattern_error("[Ssſ]").is_err());
    for path in ["/r/x.agents/f", "/r/x.agent-old/f", "/r/.microspace/agentsx/f", "/r/.microspace/config.toml", "/r/agents/f"] {
        assert!(!denied(path), "{path}");
    }
}

#[test]
fn the_builtin_rules_are_in_an_anonymous_folders_chain_too_and_every_pattern_is_portable() {
    let m = micro();
    let plain = m.plain_folder();
    let (rules, _) = load_toolbox_chain(&plain.display().to_string()).unwrap();
    let head = builtin_rules(&plain.join(".microspace"));
    assert_eq!(rules[..head.len()], head[..]);
    let patterns = head_patterns();
    assert!(!patterns.is_empty());
    for pattern in &patterns {
        assert_eq!(tp::pattern_error(pattern), Ok(()), "{pattern}");
    }
    // no allow among them (the `tmp/` allow went in v7.0.0): the first rule is a pattern deny
    assert!(head[0].pattern.is_some());
    for rule in &head {
        assert_eq!((rule.action.as_str(), rule.op.as_str()), ("deny", "files-write"));
        assert!(rule.pattern.as_ref().is_none_or(|p| rule.path.is_none() && (patterns.contains(p) || p.starts_with('^'))));
        if let Some(p) = rule.pattern.as_ref().filter(|p| p.starts_with('^')) {
            assert_eq!(tp::pattern_error(p), Ok(()), "{p}");
        }
    }
    // the head patterns, and the anchored one of the dotdir and of each folder above it (the temp path here is portable)
    let above = plain.join(".microspace").ancestors().filter(|a| a.parent().is_some()).count();
    // and the two of this root's old store in any letter case (the folder itself and what is under it)
    assert_eq!(head.iter().filter(|r| r.pattern.is_some()).count(), patterns.len() + above + 2);
    // in any letter case, with no group: nothing rests on how the kernel reads `$` inside one
    assert!(patterns.iter().all(|p| !p.contains('(') && !p.contains('|') && p.contains("[Aa][Gg][Ee][Nn][Tt]")));
    // the old store's rule is a path rule, which a missing folder does not warn about
    let store = &head[head.len() - 2];
    assert_eq!(store.path.as_deref(), Some(format!("{}/agents/", plain.join(".microspace").display()).as_str()));
    assert_eq!(store.missing, "ok");
    // and so is the dotdir's own, last: a rename of the folder away and back is refused
    let own = head.last().unwrap();
    assert_eq!(own.path.as_deref(), Some(plain.join(".microspace").display().to_string().as_str()));
    assert_eq!(own.missing, "ok");
}

#[test]
fn a_tmp_made_a_link_opens_nothing_in_the_store_and_the_chain_has_no_allow_of_its_own() {
    // `rm -rf tmp; ln -s .microspace tmp`, then a restart: there is no `tmp/` allow in the built-in rules any more (v7.0.0)
    let m = micro();
    let ms = m.root.clone();
    write_config(&m.dotdir().join("config.toml"), &format!(
        "[toolbox]\nrules = [{{ action = \"allow\", op = \"files-*\", path = \"{}/\", missing = \"ok\" }}]\n", ms.display()));
    std::fs::remove_dir_all(ms.join("tmp")).unwrap();
    symlink(&m.dotdir(), &ms.join("tmp"));
    let (rules, _) = load_toolbox_chain(&ms.display().to_string()).unwrap();
    let head = builtin_rules(&m.dotdir());
    assert!(head.iter().all(|r| r.action == "deny"), "no allow among the built-in rules");
    let write = |p: &Path| decide(&rules, "files-write", p);
    for p in [".microspace/agents/x/meta.json", ".microspace/agents/new", "tmp/agents/x/meta.json"] {
        assert!(!write(&ms.join(p)), "{p}");
    }
}

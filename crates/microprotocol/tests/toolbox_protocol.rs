//! The protocol leaf's edge branches (front matter, argument schemas,
//! spawn_child's group kill), plus table-driven checks against the reference
//! values in `toolbox_protocol.cases.json`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use microprotocol::*;
use microprotocol_sandbox::policy::*;
use microprotocol_sandbox::scripts::*;
use microprotocol_util::locations::*;
use microprotocol_util::pyjson::json_error;
use microprotocol_util::roots::PlaceholderError;
use microprotocol_util::spawn::*;
use microprotocol_util::{clock, net, pyfmt, pyjson};
use serde_json::{json, Map, Value};

// --- process-wide state ----------------------------------------------------------------

/// env vars, the cwd, the frozen microspace and the abort flag are process-wide:
/// every test touching one of them (or spawning, which reads the abort flag) holds this
static LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// set/remove env vars until dropped (the lock must be held)
struct EnvVars(Vec<(String, Option<String>)>);

impl EnvVars {
    fn set(vars: &[(&str, Option<&str>)]) -> EnvVars {
        let saved = vars.iter().map(|(k, _)| (k.to_string(), std::env::var(k).ok())).collect();
        for (k, v) in vars {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
        EnvVars(saved)
    }
}

impl Drop for EnvVars {
    fn drop(&mut self) {
        for (k, v) in self.0.iter().rev() {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
    }
}

/// chdir until dropped, back to the cwd the test binary started in (the lock must be held)
struct Cwd;

fn start_cwd() -> &'static Path {
    static START: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    START.get_or_init(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR"))))
}

impl Cwd {
    fn enter(dir: &Path) -> Cwd {
        start_cwd();
        std::env::set_current_dir(dir).unwrap();
        Cwd
    }
}

impl Drop for Cwd {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(start_cwd());
    }
}

/// the generator's world: XDG_CONFIG_HOME=/xdg, XDG_STATE_HOME=/st, the
/// microspace frozen at /ms
fn python_world() -> (MutexGuard<'static, ()>, EnvVars) {
    let guard = lock();
    let vars = EnvVars::set(&[("XDG_CONFIG_HOME", Some("/xdg")), ("XDG_STATE_HOME", Some("/st")), (MICROSPACE_ENV_VAR, None), (MICROSPACE_DOTDIR_ENV_VAR, None)]);
    freeze_microspace(Some("/ms"));
    (guard, vars)
}

/// `/ms` has no `.microspace/` here, so `$$/` is its anonymous state dir
/// (`locations::find_microspace_dotdir`); the generator's `/ms` was a
/// microspace, so its cases name `/ms/.microspace`, read as this dir
fn ms_dotdir() -> String {
    anonymous_state_dir("/ms").to_string_lossy().into_owned()
}

fn cases() -> Value {
    let text = include_str!("toolbox_protocol.cases.json").replace("/ms/.microspace", &ms_dotdir());
    serde_json::from_str(&text).unwrap()
}

fn rows(key: &str) -> Vec<Value> {
    cases()[key].as_array().unwrap().clone()
}

fn sv(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

// ---  -------------------------------------------------------------

#[test]
fn test_rules_from_json_rejects_a_non_list() {
    let e = rules_from_json(r#"{"rules": []}"#).unwrap_err();
    assert!(e.contains("must be a JSON list"), "{e}");
    assert!(rules_from_json("not json").is_err());
    assert!(rules_from_json(r#"[{"op": "x"}]"#).is_err()); // a rule needs its action
}

#[test]
fn test_meta_str_falls_back_on_a_non_string_value() {
    let meta = |v: Value| v.as_object().unwrap().clone();
    assert_eq!(meta_str(&meta(json!({"n": 5})), "n", "fallback"), "fallback");
    assert_eq!(meta_str(&meta(json!({"s": "v"})), "s", "fallback"), "v");
    assert_eq!(meta_str(&meta(json!({"l": [1, "two"]})), "l", "fallback"), "1, two");
    // a wider table of recorded answers
    let m = json!({"s": "v", "n": 5, "l": [1, "two", null, {"k": 1}], "b": true});
    for row in rows("meta_str") {
        assert_eq!(meta_str(&meta(m.clone()), row[0].as_str().unwrap(), "fb"), row[1].as_str().unwrap(), "{row}");
    }
}

#[test]
fn test_front_matter_invalid_yaml_is_fatal() {
    let text = "#!/bin/sh\n# ---\n# args: [unclosed\n# ---\n";
    let e = parse_comment_front_matter(text).unwrap_err();
    assert!(e.starts_with("invalid YAML in script front matter --- "), "{e}");
    assert!(e.ends_with("\nargs: [unclosed"), "{e}"); // the block follows the parser's message
}

#[test]
fn test_every_shipped_scripts_front_matter_parses() {
    for (name, text) in SHIPPED_SCRIPTS {
        let meta = parse_comment_front_matter(text).unwrap_or_else(|e| panic!("{name}: {e}"));
        let description = meta.get("description").and_then(Value::as_str).unwrap_or_default();
        assert!(!description.trim().is_empty(), "{name}");
        let when = meta.get("when").and_then(Value::as_str).unwrap_or_default();
        assert!(!when.trim().is_empty() && !when.contains('\n'), "{name}: a one-line `when:`");
        assert!(when.split_whitespace().count() <= 20, "{name}: `when:` is about 15 words");
        assert!(meta.get("always").is_none(), "{name}: the shipped core is not marked always here");
        let args = meta.get("args");
        assert!(matches!(args, Some(Value::Array(_))), "{name}");
        assert_eq!(script_arguments(args).len(), args.unwrap().as_array().unwrap().len(), "{name}: every arg parses");
    }
}

#[test]
fn test_script_timeout_accepts_a_digit_string() {
    assert_eq!(script_timeout(Some(&json!("12")), Path::new("/s/x.py")), Ok(12));
}

#[test]
fn test_script_argument_items_defaults_to_string_on_a_bad_shape() {
    let arg = script_argument(&json!({"name": "n", "items": 7})).unwrap();
    assert_eq!(arg.items, json!("string"));
}

#[test]
fn test_script_arguments_ignores_a_non_list() {
    assert!(script_arguments(Some(&json!(42))).is_empty());
    assert!(script_arguments(None).is_empty());
}

/// puts a folder's mode back when dropped (also on a panic), so the temp folder can be deleted
struct RestoreMode(PathBuf);

impl Drop for RestoreMode {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
    }
}

#[test]
fn test_restore_mode_unlocks_on_a_panic() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    let path = locked.clone();
    let result = std::panic::catch_unwind(move || {
        let _restore = RestoreMode(path.clone());
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        panic!("boom");
    });
    assert!(result.is_err());
    assert_eq!(std::fs::metadata(&locked).unwrap().permissions().mode() & 0o777, 0o755);
}

#[test]
fn test_load_scripts_skips_an_unreadable_dir() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::write(locked.join("x.py"), "# ---\n# description: d\n# args: []\n# ---\n").unwrap();
    let restore = RestoreMode(locked.clone());
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let loaded = load_scripts(&[(ScriptTier::Dir(locked.clone()), "locked".into())]);
    drop(restore);
    let (scripts, warnings) = loaded.unwrap();
    // root reads through the mode bits; anyone else gets nothing from the dir
    let root = unsafe { libc::geteuid() } == 0;
    assert_eq!(scripts.len(), usize::from(root));
    assert!(warnings.is_empty());
    let missing = load_scripts(&[(ScriptTier::Dir(dir.path().join("nope")), "global".into())]).unwrap();
    assert_eq!(missing, (vec![], vec![]));
}

/// a child that reports the SIGTERM it got (and, stubborn, ignores it)
fn trap_child(marker: &Path, stubborn: bool) -> Vec<String> {
    let on_term = if stubborn { format!("touch {}", marker.display()) } else { format!("touch {}; exit 143", marker.display()) };
    sv(&["/bin/sh", "-c", &format!("trap '{on_term}' TERM; echo ready; while :; do sleep 0.05; done")])
}

fn abort_case(stubborn: bool) {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("got-term");
    let argv = trap_child(&marker, stubborn);
    let aborter = std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(300));
        request_abort();
    });
    let started = Instant::now();
    let e = spawn_child(&argv, None, Duration::from_secs(30), None).unwrap_err();
    aborter.join().unwrap();
    let elapsed = started.elapsed();
    assert!(take_abort()); // the abort stays pending for the caller to consume
    assert!(!abort_requested());
    assert!(matches!(e, SpawnError::Aborted), "{e}");
    assert_eq!(e.to_string(), "aborted");
    assert!(marker.exists(), "SIGTERM came first"); // the trap ran: TERM before KILL
    if stubborn {
        // SIGTERM ignored: KILL_GRACE, then SIGKILL ends it
        assert!(elapsed >= Duration::from_secs(KILL_GRACE), "{elapsed:?}");
    } else {
        assert!(elapsed < Duration::from_secs(KILL_GRACE), "{elapsed:?}");
    }
    assert!(elapsed < Duration::from_secs(KILL_GRACE + 5));
}

#[test]
fn test_spawn_child_terminates_then_kills_the_group_on_abort_obedient() {
    abort_case(false);
}

#[test]
fn test_spawn_child_terminates_then_kills_the_group_on_abort_stubborn() {
    abort_case(true);
}

#[test]
fn test_signal_group_eperm_falls_back_to_the_child() {
    // EPERM cannot be staged without a sandbox or a second user: signal 0 to
    // init's group exercises the fallback when unprivileged, and must never panic
    signal_group(1, 0);
    // a group already gone is fine
    let _g = lock();
    let child = std::process::Command::new("true").spawn().unwrap().wait_with_output().unwrap();
    assert!(child.status.success());
    signal_group(999_999, libc::SIGKILL);
}

#[test]
fn test_shell_timeout_is_clamped() {
    assert_eq!(shell_timeout(60), 60);
    assert_eq!(shell_timeout(0), 1);
    assert_eq!(shell_timeout(-5), 1);
    assert_eq!(shell_timeout(1_000_000_000), MAX_SHELL_TIMEOUT);
}

#[test]
fn test_script_flags_strings_verbatim_everything_else_json() {
    let args = json!({"msg": "ship it", "flag": true, "n": 3, "items": ["a", "b"], "obj": {"k": 1}, "none": null});
    assert_eq!(script_flags(args.as_object().unwrap()),
               sv(&["--msg", "ship it", "--flag", "true", "--n", "3", "--items", "[\"a\", \"b\"]", "--obj", "{\"k\": 1}",
                    "--none", "null"]));
    let table = cases()["flags"].clone();
    let want: Vec<String> = serde_json::from_value(table[1].clone()).unwrap();
    assert_eq!(script_flags(table[0].as_object().unwrap()), want);
}

/// the middle supervisor of the grandchild test: this test binary re-executed
/// (Python ran `python -c` with tp.spawn_child and a SIGTERM -> exit handler)
#[test]
fn middle_helper() {
    let Ok(proof) = std::env::var("MICA_PY_MIDDLE_PROOF") else { return };
    install_abort_handler(libc::SIGTERM);
    let r = spawn_child(&sv(&["/bin/sh", "-c", &format!("sleep 2; touch {proof}")]), None, Duration::from_secs(60), None);
    std::process::exit(if matches!(r, Err(SpawnError::Aborted)) { 143 } else { 0 });
}

#[test]
fn test_spawn_child_timeout_reaches_a_grandchild_in_its_own_session() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let proof = dir.path().join("orphan-proof");
    let exe = std::env::current_exe().unwrap().to_string_lossy().into_owned();
    let mut env: BTreeMap<String, String> = std::env::vars().collect();
    env.insert("MICA_PY_MIDDLE_PROOF".into(), proof.to_string_lossy().into_owned());
    let started = Instant::now();
    let e = spawn_child(&sv(&[&exe, "--exact", "middle_helper", "--test-threads=1"]), None, Duration::from_secs(1), Some(&env))
        .unwrap_err();
    assert!(matches!(e, SpawnError::Timeout { .. }), "{e}");
    assert_eq!(e.to_string(), "timed out");
    std::thread::sleep(Duration::from_secs_f64((3.5 - started.elapsed().as_secs_f64()).max(0.0)));
    assert!(!proof.exists()); // the grandchild died with the call
}

// --- spawn: the rest of the executor ---------------------------------------------------

#[test]
fn spawn_child_env_stdin_and_failures() {
    let _g = lock();
    let env = BTreeMap::from([("ONLY".to_string(), "this".to_string())]);
    let p = spawn_child(&sv(&["/usr/bin/env"]), None, Duration::from_secs(5), Some(&env)).unwrap();
    assert_eq!(p.stdout, "ONLY=this\n"); // the composition replaces the environment
    // no stdin text: the child reads EOF at once
    let p = spawn_child(&sv(&["/bin/sh", "-c", "cat; echo done"]), None, Duration::from_secs(5), None).unwrap();
    assert_eq!(p.stdout, "done\n");
    // undecodable bytes are replaced, never a crash
    let p = spawn_child(&sv(&["/bin/sh", "-c", "printf 'a\\377b'"]), None, Duration::from_secs(5), None).unwrap();
    assert_eq!(p.stdout, "a\u{fffd}b");
    let e = spawn_child(&sv(&["/nonexistent/binary"]), None, Duration::from_secs(5), None).unwrap_err();
    assert!(matches!(&e, SpawnError::Io(io) if io.kind() == std::io::ErrorKind::NotFound));
    assert!(e.to_string().contains("No such file or directory"), "{e}");
    // a timeout hands back what the child had written
    match spawn_child(&sv(&["/bin/sh", "-c", "echo partial; echo err >&2; sleep 30"]), None, Duration::from_millis(300), None) {
        Err(SpawnError::Timeout { stdout, stderr }) => assert_eq!((stdout.as_str(), stderr.as_str()), ("partial\n", "err\n")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn proc_result_shapes() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let cwd = Cwd::enter(dir.path());
    let real = std::fs::canonicalize(dir.path()).unwrap();
    let c = |code: i32, stdout: &str, stderr: &str| Completed { argv: vec![], code, stdout: stdout.into(), stderr: stderr.into() };
    assert_eq!(proc_result(&c(0, "", "")), format!("cwd: {}\nexit code: 0", real.display()));
    assert_eq!(proc_result(&c(-9, "o \n\n", "e\t\n")),
               format!("cwd: {}\nexit code: -9\n--- stdout ---\no\n--- stderr ---\ne", real.display()));
    assert_eq!(cwd_row(), format!("cwd: {}", real.display()));
    let gone = dir.path().join("gone");
    std::fs::create_dir(&gone).unwrap();
    std::env::set_current_dir(&gone).unwrap();
    std::fs::remove_dir(&gone).unwrap();
    assert_eq!(cwd_row(), "cwd: (gone)");
    drop(cwd);
    let long = "é".repeat(MAX_TOOL_RESULT_CHARS + 1);
    let t = truncate_result(&long);
    assert_eq!(t, format!("{}\n... (truncated)", "é".repeat(MAX_TOOL_RESULT_CHARS)));
    assert_eq!(truncate_result("short"), "short");
    assert_eq!(ATTACHMENT_MAX_BYTES, 3_932_160);
}

// --- recorded tables: the expected outputs, in Python's conventions ---------------------

#[test]
fn python_json_error_messages() {
    for row in rows("json_errors") {
        let text = row[0].as_str().unwrap();
        let python = row[1].as_str();
        assert_eq!(pyjson::python_json_error(text).as_deref(), python, "{text:?}");
        if let Some(msg) = python {
            // json_error() is the one callers use: serde rejected it, Python's words come back
            if let Err(e) = serde_json::from_str::<Value>(text) {
                assert_eq!(json_error(text, e), msg, "{text:?}");
            }
        }
    }
}

#[test]
fn json_error_falls_back_to_serde_wording() {
    // a text Python accepts but serde rejects (NaN): serde's message, positioned
    let e = serde_json::from_str::<Value>("NaN").unwrap_err();
    assert_eq!(json_error("NaN", e), "expected value: line 1 column 1");
}

#[test]
fn python_repr_and_dumps() {
    for row in rows("repr_str") {
        assert_eq!(pyfmt::repr_str(row[0].as_str().unwrap()), row[1].as_str().unwrap(), "{row}");
    }
    for (key, f) in [("repr", pyfmt::repr as fn(&Value) -> String), ("dumps", pyfmt::dumps),
                     ("dumps_sorted", pyfmt::dumps_sorted)] {
        for row in rows(key) {
            assert_eq!(f(&row[0]), row[1].as_str().unwrap(), "{key} {row}");
        }
    }
    for row in rows("dumps_indent") {
        assert_eq!(pyfmt::dumps_indent(&row[0], 2), row[1].as_str().unwrap(), "{row}");
    }
    for row in rows("dumps_indent_unicode") {
        assert_eq!(pyfmt::dumps_indent_unicode(&row[0], 2), row[1].as_str().unwrap(), "{row}");
    }
    for row in rows("type_name") {
        assert_eq!(pyfmt::type_name(&row[0]), row[1].as_str().unwrap(), "{row}");
    }
    for row in rows("truthy") {
        assert_eq!(pyfmt::truthy(&row[0]), row[1].as_bool().unwrap(), "{row}");
    }
    for row in rows("float_special") {
        let f = match row[0].as_str().unwrap() {
            "nan" => f64::NAN,
            "inf" => f64::INFINITY,
            _ => f64::NEG_INFINITY,
        };
        assert_eq!(pyfmt::repr_float(f), row[1].as_str().unwrap());
        // serde_json cannot hold a non-finite Number: the writer's branch is the repr's
    }
}

#[test]
fn python_text_helpers() {
    assert_eq!(pyfmt::take_chars("héllo", 2), "hé");
    assert_eq!(pyfmt::take_chars("hi", 5), "hi");
    assert_eq!(pyfmt::char_len("héllo"), 5);
    assert_eq!(pyfmt::splitlines_keepends("a\u{0b}b\u{0c}c\u{1c}d\u{85}e\u{2028}f\u{2029}g\r\n"),
               ["a\u{0b}", "b\u{0c}", "c\u{1c}", "d\u{85}", "e\u{2028}", "f\u{2029}", "g\r\n"]);
    assert_eq!(pyfmt::splitlines("a\u{2028}b\r"), ["a", "b"]);
    assert_eq!(pyfmt::oserror(&std::io::Error::from_raw_os_error(13), None), "[Errno 13] Permission denied");
    assert_eq!(pyfmt::oserror(&std::io::Error::other("custom"), Some("x")), "custom");
    assert_eq!(pyfmt::strerror(&std::io::Error::from_raw_os_error(2)), "No such file or directory");
}

#[test]
fn python_sandbox_rule_parsing() {
    let (_g, _vars) = python_world();
    let env = BTreeMap::from([("H".to_string(), "/home/h".to_string())]);
    for row in rows("rules") {
        let (source, raw) = (row[0].as_str().unwrap(), &row[1]);
        match parse_sandbox_rules(Some(raw), source, Some(&env)) {
            Ok(rules) => {
                assert_eq!(row[3], Value::Null, "Python refused {raw}: {}", row[3]);
                let got: Value = serde_json::from_str(&rules_to_json(&rules)).unwrap();
                assert_eq!(got, row[2], "{raw}");
            }
            Err(e) => assert_eq!(Value::String(e), row[3], "{raw}"),
        }
    }
    assert_eq!(parse_sandbox_rules(None, "global", None).unwrap(), vec![]);
}

#[test]
fn python_placeholder_grammars() {
    let (_g, _vars) = python_world();
    let env: BTreeMap<String, String> = [("MICA_MICROSPACE_ROOT", "/ms"), ("HOME", "/home/f"), ("X", "x1"), ("Y", "y$2"), ("E", "")]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let check = |key: &str, f: &dyn Fn(&str) -> Result<String, PlaceholderError>| {
        for row in rows(key) {
            let input = row[0].as_str().unwrap();
            match f(input) {
                Ok(out) => assert_eq!(Value::String(out), row[1], "{key} {input:?}"),
                Err(e) => {
                    let kind = match e {
                        PlaceholderError::Syntax(_) => "PlaceholderSyntaxError",
                        PlaceholderError::Undefined(_) => "UndefinedEnvVarError",
                        PlaceholderError::UnknownRoot(_) => "UnknownRootError",
                        PlaceholderError::NoValue(_) => "NoRootValueError",
                    };
                    assert_eq!(json!([kind, e.to_string()]), row[2], "{key} {input:?}");
                }
            }
        }
    };
    check("paths", &|t| expand_placeholders(t, &env));
    check("texts", &|t| expand_text_value(t, &env));
    // without a pinned root the frozen microspace stands in
    assert_eq!(expand_placeholders("$/x", &BTreeMap::new()).unwrap(), "/ms/x");
    let err: &dyn std::error::Error = &PlaceholderError::Syntax("s".into());
    assert_eq!(err.to_string(), "s");
}

#[test]
fn python_script_metadata() {
    for row in rows("timeouts") {
        let raw = if row[0].is_null() { None } else { Some(&row[0]) };
        match script_timeout(raw, Path::new("/s/x.py")) {
            Ok(n) => assert_eq!(json!(n), row[1], "{row}"),
            Err(e) => assert_eq!(Value::String(e), row[2], "{row}"),
        }
    }
    for row in rows("front_matter") {
        let text = row[0].as_str().unwrap();
        match parse_comment_front_matter(text) {
            Ok(meta) => assert_eq!(Value::Object(meta), row[1], "{text:?}"),
            Err(e) => assert_eq!(json!(e.lines().next().unwrap()), row[2], "{text:?}"),
        }
    }
    for row in rows("arguments") {
        let got = script_argument(&row[0]).map(|a| {
            json!([{"name": a.name, "description": a.description, "type": a.arg_type, "required": a.required, "items": a.items}])
        });
        assert_eq!(got.unwrap_or(Value::Null), row[1], "{}", row[0]);
    }
    for row in rows("injected") {
        let raw = if row[0].is_null() { None } else { Some(&row[0]) };
        let got: Vec<Value> = script_injected(raw).into_iter().map(|i| json!({"name": i.name, "source": i.source})).collect();
        assert_eq!(Value::Array(got), row[1], "{}", row[0]);
    }
    for row in rows("wire") {
        let raw = if row[0].is_null() { None } else { Some(&row[0]) };
        match wire_arguments(raw) {
            Ok(v) => assert_eq!(v.map(Value::Object).unwrap_or(Value::Null), row[1], "{}", row[0]),
            Err(e) => assert_eq!(Value::String(e), row[2], "{}", row[0]),
        }
    }
}

#[test]
fn python_argument_readers() {
    let table = cases()["int_arg"].clone();
    let args: Map<String, Value> = table[0].as_object().unwrap().clone();
    for row in table[1].as_array().unwrap() {
        match int_arg(&args, row[0].as_str().unwrap(), 9) {
            Ok(n) => assert_eq!(json!(n), row[1], "{row}"),
            Err(e) => assert_eq!(Value::String(e), row[2], "{row}"),
        }
    }
    for row in rows("arg_str") {
        assert_eq!(arg_str(&args, row[0].as_str().unwrap()), row[1].as_str().unwrap(), "{row}");
    }
    for row in rows("flag") {
        assert_eq!(flag(&args, row[0].as_str().unwrap()), row[1].as_bool().unwrap(), "{row}");
    }
    assert_eq!(to_int(&Value::Null).unwrap_err(),
               "int() argument must be a string, a bytes-like object or a real number, not 'NoneType'");
    assert_eq!(READ_FILE_PAGE, 500);
    assert_eq!(PROTOCOL, 1);
}

// --- curated scripts: loading and synthesis --------------------------------------------

fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p
}

#[test]
fn load_scripts_tiers_and_definitions() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let full = "# ---\n# description: does it\n# timeout: 30\n# stdin: the text\n# stdout: [a, b]\n# args:\n\
                #   - name: files\n#     arg-type: array\n#     items: {type: object}\n#     required: true\n\
                #   - name: n\n#     arg-type: array\n#     items: integer\n# injected:\n\
                #   - {name: api_key, source: credentials/x}\n# ---\n";
    write(a.path(), "full.py", full);
    write(a.path(), "bad-timeout.py", "# ---\n# description: d\n# args: []\n# timeout: soon\n# ---\n");
    write(a.path(), "notes.txt", "# ---\n# description: d\n# args: []\n# ---\n");
    write(a.path(), "_helper.py", "# ---\n# description: d\n# args: []\n# ---\n");
    std::fs::write(a.path().join("binary.py"), b"\xff\xfe# ---\n").unwrap();
    std::fs::create_dir(a.path().join("dir.py")).unwrap();
    write(b.path(), "full.py", full);
    let (scripts, warnings) = load_scripts(&[(ScriptTier::Dir(a.path().into()), "global".into())]).unwrap();
    assert_eq!(scripts.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["full"]);
    assert_eq!(warnings.len(), 2, "{warnings:?}"); // bad-timeout and the undecodable file
    assert!(warnings.iter().any(|w| w.contains("bad-timeout.py (global): curated script ")), "{warnings:?}");
    let s = &scripts[0];
    assert_eq!((s.timeout, s.stdin.as_str(), s.stdout.as_str(), s.builtin), (30, "the text", "a, b", false));
    assert_eq!(s.path, std::fs::canonicalize(a.path().join("full.py")).unwrap());
    assert_eq!(published_names(s).into_iter().collect::<Vec<_>>(), ["files", "n"]);
    let def = script_tool_definition(s);
    assert_eq!(def, json!({"type": "function", "function": {"name": "full", "description": "does it\n\nstdout: a, b", "parameters": {
        "type": "object",
        "properties": {
            "files": {"type": "array", "description": "", "items": {"type": "object"}},
            "n": {"type": "array", "description": "", "items": {"type": "integer"}},
            "stdin": {"type": "string", "description": "standard input for the script (EOF when omitted): the text"}},
        "required": ["files"]}}}));
    assert_eq!(script_tool_definition(s).to_string(), def.to_string(), "the same script, the same bytes");
    let twin = script_tool_twin(&def);
    assert_eq!(twin["function"]["name"], json!("full-unsandboxed"));
    assert!(twin["function"]["description"].as_str().unwrap().starts_with("twin of full: identical arguments"));
    assert_eq!(twin["function"]["parameters"], def["function"]["parameters"]);
    let e = load_scripts(&[(ScriptTier::Dir(a.path().into()), "global".into()), (ScriptTier::Dir(b.path().into()), "microspace".into())])
        .unwrap_err();
    assert_eq!(e.to_string(), format!(
        "error: script name collision across tiers: 'full' is curated in both global ({}) and microspace ({}) --- a name must \
         resolve to exactly one script; remove or rename one of them",
        s.path.display(), b.path().join("full.py").display()));
    // the shipped tier collides like any other
    write(b.path(), "read-file.py", "# ---\n# description: d\n# args: []\n# ---\n");
    let e = load_scripts(&[(ScriptTier::Shipped, "shipped".into()), (ScriptTier::Dir(b.path().into()), "microspace".into())])
        .unwrap_err();
    assert!(e.0.contains("'read-file' is curated in both shipped (<built into fx-microtoolbox>/read-file)"), "{e}");
    assert!(has_own_tool("read-file") && has_own_tool("web-search-unsandboxed") && !has_own_tool("deploy"));
    // the file primitives: own tools in the shipped tier, with no twin
    assert!(has_own_tool("file-rename") && !has_own_tool("file-rename-unsandboxed"));
    assert!(has_twin("read-file") && !has_twin("file-create") && !has_twin("read-file-unsandboxed") && !has_twin("deploy"));
    assert!(FILE_MODE_SCRIPTS.iter().all(|p| SHIPPED_SCRIPTS.contains(p)));
    let names: Vec<&str> = SHIPPED_SCRIPTS.iter().map(|(n, _)| *n).collect();
    assert!(names.is_sorted(), "{names:?}");
    assert_eq!(subdir_for("anything-else"), "safe-scripts");
    assert_eq!(subdir_for("run-reported-script"), "reported-scripts");
    assert!(!readable(a.path()) && !readable(&a.path().join("missing.py")) && readable(&a.path().join("full.py")));
}

#[test]
fn script_dirs_follow_the_tiers() {
    let (_g, _vars) = python_world();
    let dirs = script_dirs_for("run-unsafe-script").unwrap();
    assert_eq!(dirs, vec![(ScriptTier::Shipped, "shipped".into()),
                          (ScriptTier::Dir(PathBuf::from("/xdg/fx-agents/unsafe-scripts")), "global".into()),
                          (ScriptTier::Dir(PathBuf::from(ms_dotdir()).join("unsafe-scripts")), "microspace".into())]);
    assert_eq!(ms_dotdir(), "/st/fx-agents/anonymous/ms-ee016817e662480e");
    assert_eq!(script_dirs("safe-scripts").unwrap().len(), 2);
    assert_eq!(script_dirs_for("run-reported-script").unwrap(),
               vec![(ScriptTier::Dir(PathBuf::from("/xdg/fx-agents/reported-scripts")), "global".into()),
                    (ScriptTier::Dir(PathBuf::from(ms_dotdir()).join("reported-scripts")), "microspace".into())]);
    assert_eq!(where_label("global"), "/xdg/fx-agents/microspace.toml");
    assert_eq!(where_label("local"), "the microspace's .microspace/config.local.toml");
    assert_eq!(sandbox_failures_log(), PathBuf::from("/st/fx-agents/sandbox-failures.log"));
    assert!(microspace_frozen());
    // the frozen paths go to a child as pairs, not through this process's environment
    assert_eq!(microspace_env_pairs(), vec![(MICROSPACE_ENV_VAR, microspace_root()), (MICROSPACE_DOTDIR_ENV_VAR, ms_dotdir())]);
    assert!(agent_env_pairs("a", None).contains(&(MICROSPACE_DOTDIR_ENV_VAR, ms_dotdir())));
    assert_eq!(shipped_path("x"), PathBuf::from("<built into fx-microtoolbox>/x"));
}

#[test]
fn could_allow_network_and_rule_builders() {
    let net = SandboxRule::new("allow", "network").with_host("*", Some(443));
    assert!(could_allow_network(std::slice::from_ref(&net)));
    assert!(could_allow_network(&[SandboxRule::new("allow", "*")]));
    assert!(!could_allow_network(&[SandboxRule::new("deny", "*"), SandboxRule::new("allow", "files-read").with_path("/")]));
    let parsed = rules_from_json(r#"[{"action": "allow", "op": "network", "host": "*", "port": 443}]"#).unwrap();
    assert_eq!(parsed, vec![net]);
    let entry = SandboxEnvEntry { value: "v".into(), override_policy: "warn".into(), kind: "text".into(), source: "global".into() };
    assert_eq!(entry.clone(), entry);
}

// --- locations, clock, net -------------------------------------------------------------

#[test]
fn locations_follow_python_os_path() {
    let _g = lock();
    {
        let _v = EnvVars::set(&[("HOME", Some("")), ("XDG_CONFIG_HOME", None), ("XDG_STATE_HOME", Some("/st"))]);
        let home = home_dir(); // the password database, as Path.home() falls back
        assert!(home.is_absolute());
        assert_eq!(config_dir(), home.join(".config/fx-agents"));
        assert_eq!(state_dir(), PathBuf::from("/st/fx-agents"));
    }
    {
        let _v = EnvVars::set(&[("HOME", Some("/home/u/")), ("XDG_STATE_HOME", Some(""))]);
        assert_eq!(expanduser("~"), "/home/u"); // os.path.expanduser strips the trailing slash
        assert_eq!(expanduser("~/x"), "/home/u/x");
        assert_eq!(expanduser("~user/x"), "~user/x");
        assert_eq!(state_dir(), PathBuf::from("/home/u/.local/state/fx-agents"));
    }
    assert_eq!(normpath(Path::new("a/../../b")), PathBuf::from("../b"));
    assert_eq!(normpath(Path::new("a/..")), PathBuf::from("."));
    assert_eq!(normpath(Path::new("./a//b/")), PathBuf::from("a/b"));
    let dir = tempfile::tempdir().unwrap();
    let _cwd = Cwd::enter(dir.path());
    let real = std::fs::canonicalize(dir.path()).unwrap();
    assert_eq!(absolute(Path::new("x/../y")), PathBuf::from(format!("{}/y", std::env::current_dir().unwrap().display())));
    assert_eq!(realpath(Path::new("missing/tail")), real.join("missing/tail"));
    // os.path.realpath's answers on this tree (computed by Python 3.13): dangling
    // links resolve to what they name, loops stop where they loop
    let link = |target: &str, name: &str| std::os::unix::fs::symlink(target, real.join(name)).unwrap();
    link("target", "link");
    link("b", "a");
    link("a", "b");
    std::fs::create_dir(real.join("real")).unwrap();
    link("../real/../gone/x", "up");
    link(&real.join("real").to_string_lossy(), "abs");
    link("abs/deep", "chain");
    let d = real.display().to_string();
    let parent = real.parent().unwrap().display().to_string();
    for (p, want) in [("link/sub", format!("{d}/target/sub")), ("a/x", format!("{d}/a/x")), ("b", format!("{d}/b")),
                      ("up/y", format!("{parent}/gone/x/y")), ("chain/z", format!("{d}/real/deep/z")),
                      ("abs/missing/w", format!("{d}/real/missing/w")), ("real/../link", format!("{d}/target"))] {
        assert_eq!(realpath(&real.join(p)), PathBuf::from(want), "{p}");
    }
    let (semi, resolved) = resolve_rule_path("link/");
    assert_eq!((semi, resolved), (real.join("link").display().to_string(), real.join("target").display().to_string()));
    let _v = EnvVars::set(&[(MICROSPACE_ENV_VAR, None), (MICROSPACE_DOTDIR_ENV_VAR, None)]);
    assert_eq!(freeze_microspace(None), real.display().to_string()); // default: the cwd
    assert_eq!(freeze_microspace(Some("")), real.display().to_string());
    assert_eq!(microspace_root(), real.display().to_string());
    // freezing sets no variable here (since v7.8.0)
    assert!(std::env::var(MICROSPACE_ENV_VAR).is_err() && std::env::var(MICROSPACE_DOTDIR_ENV_VAR).is_err());
}

#[test]
fn clock_formats() {
    let t = clock::LocalTime::now();
    assert_eq!(t.iso_seconds().len(), 25);
    assert_eq!(t.ymd_hm().len(), 16);
    assert_eq!(t.hms().len(), 8);
    assert_eq!(t.ymd_hms().len(), 19);
    assert_eq!(clock::parse_stamp(&t.stamp()), Some(t.epoch));
    for bad in ["", "2026-10-14 100509+1100", "2026-10-14-1005x9+1100", "2026-10-14-250000+0000", "2026-10-14-100509*1100"] {
        assert_eq!(clock::parse_stamp(bad), None, "{bad}");
    }
    assert_eq!(clock::days_from_civil(2000, 3, 1), 11_017);
    assert_eq!(clock::days_from_civil(1969, 12, 31), -1);
    let epoch = clock::LocalTime::at(std::time::UNIX_EPOCH + Duration::from_millis(1_500));
    assert_eq!((epoch.epoch, epoch.millis), (1, 500));
}

#[test]
fn net_proxy_selection_like_requests() {
    assert_eq!(net::url_parts("http://h.com"), Some(("http".into(), "h.com".into(), 80)));
    assert_eq!(net::url_parts("https://h.com:x/p"), Some(("https".into(), "h.com:x".into(), 443)));
    assert_eq!(net::url_parts("https://[::1]:8443/"), Some(("https".into(), "::1".into(), 8443)));
    assert_eq!(net::url_parts("no scheme"), None);
    assert_eq!(net::url_parts("http://[::1/"), None);
    assert!(net::bypasses_proxy("fd00::5", 80, "fd00::/8"));
    assert!(!net::bypasses_proxy("fe80::1", 80, "fd00::/8"));
    assert!(net::bypasses_proxy("10.1.2.3", 80, "0.0.0.0/0"));
    assert!(net::bypasses_proxy("::1", 80, "::/0"));
    assert!(!net::bypasses_proxy("10.1.2.3", 80, "10.0.0.0/x,10.0.0.0/33,::/8,bad/8"));
    assert!(net::bypasses_proxy("10.1.2.3", 80, "10.1.2.3"));
    assert!(net::bypasses_proxy("Host.Example.com.", 80, " , .EXAMPLE.com"));
    let _g = lock();
    let _v = EnvVars::set(&[("http_proxy", None), ("HTTP_PROXY", Some("http://up:1")), ("https_proxy", Some("")),
                            ("HTTPS_PROXY", None), ("all_proxy", Some("http://all:2")), ("ALL_PROXY", None),
                            ("no_proxy", Some("internal.lan")), ("NO_PROXY", None)]);
    assert_eq!(net::proxy_for("http://x.com/"), Some("http://up:1".into()));
    assert_eq!(net::proxy_for("https://x.com/"), Some("http://all:2".into()));
    assert_eq!(net::proxy_for("http://a.internal.lan/"), None);
    assert_eq!(net::proxy_for("not a url"), None);
}

#[test]
fn duplicate_front_matter_keys_keep_the_last_value() {
    // PyYAML safe_load: a repeated key is not an error, the later value wins
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "dup.py", "# ---\n# args: []\n# description: d\n# args:\n#   - name: who\n# ---\n");
    let (scripts, warnings) = load_scripts(&[(ScriptTier::Dir(dir.path().into()), "global".into())]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(scripts[0].arguments.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["who"]);
    assert_eq!(yaml_to_json("a: 1\nb: 2\na: 3\n").unwrap().to_string(), r#"{"a":3,"b":2}"#);
    assert_eq!(yaml_to_json("").unwrap(), Value::Null);
}

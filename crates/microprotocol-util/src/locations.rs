//! Locations: the XDG directories and the microspace root, frozen once at
//! startup.
//!
//! The directory the harness was launched in IS the microspace, and every
//! microspace-relative value (rule paths, env values, the dotdir, the child
//! spawn's `--microspace`) expands against the frozen value --- no cwd read
//! exists after startup, so a session cannot have its grants silently rebind
//! under it. The toolbox child freezes from the `--microspace` spawn parameter
//! (the harness's own frozen value), not its cwd.

use std::env;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// the suite's directory under each XDG base (config, state, cache):
/// `$(user-config)`, `$(user-state)` and `$(user-cache)`
pub const APP_DIR: &str = "fx-agents";

/// a macrospace's config folder, what `$(macrospace-config)` names
pub const MACROSPACE_DOTDIR: &str = ".macrospace";

/// the microspace's temporary folder, under its root: `$(microspace-tmp)`
pub const TMP_DIR: &str = "tmp";

/// the frozen microspace root, pinned into the environment before any config
/// parses: both harness and toolbox expand `$/` and `${MICA_MICROSPACE_ROOT}`
/// identically.
pub const MICROSPACE_ENV_VAR: &str = "MICA_MICROSPACE_ROOT";

/// pinned beside MICROSPACE_ENV_VAR: curated scripts and file tools find the
/// dotdir (transfer/, safe-scripts/, ...) without assuming the default layout.
pub const MICROSPACE_DOTDIR_ENV_VAR: &str = "MICA_MICROSPACE_DOTDIR";

/// set by the harness for a conversation's tools: the full path of the
/// conversation's own temporary folder (`tmp/<stamp>/`). When set and non-empty,
/// `$(tmp)` and `$(microspace-tmp)` name it (`roots::Roots::from_env`); unset
/// or empty, they name the microspace's `tmp/`
///
/// The old name since the agents rename (fx-microharness `docs/agents-rename-design.md`): a
/// reader takes [`AGENT_TMP_ENV_VAR`] first and this one second ([`agent_tmp_from`]), and a
/// writer of a child's environment sets both ([`agent_env_pairs`]). The fallback is retired in
/// a later major release
pub const CONVERSATION_TMP_ENV_VAR: &str = "MICA_CONVERSATION_TMP";

/// the new name of [`CONVERSATION_TMP_ENV_VAR`]: the agent's own temporary folder
pub const AGENT_TMP_ENV_VAR: &str = "MICA_AGENT_TMP";

/// (since v7.0.0) set by the harness for an agent's tools: the full path of the microspace's own
/// `tmp/`, which `$(microspace-tmp)` names whatever the agent's own temp folder is; unset or empty,
/// it is `<microspace>/tmp`
pub const MICROSPACE_TMP_ENV_VAR: &str = "MICA_MICROSPACE_TMP";

/// (since v7.0.0) set by the harness for an agent's tools: the full path of the agent's own package
/// (`engineer.agent/`), which `$(microagent-config)` names
pub const MICROAGENT_CONFIG_ENV_VAR: &str = "MICA_MICROAGENT_CONFIG";

/// set by the harness for an agent's tools: the agent's id, its directory name in the store
/// ([`agent_store_in`]). The old name is [`CONVERSATION_ENV_VAR`]; read both with
/// [`agent_id_from`]
pub const AGENT_ENV_VAR: &str = "MICA_AGENT";

/// the old name of [`AGENT_ENV_VAR`]
pub const CONVERSATION_ENV_VAR: &str = "MICA_CONVERSATION";

/// the agent store's directory name under the dotdir since the agents rename: `agents/`
pub const AGENTS_DIR: &str = "agents";

/// the agent store's old directory name, kept as the fallback while `agents/` does not exist:
/// `convos/`. Retired in a later major release
pub const CONVOS_DIR: &str = "convos";

static MICROSPACE: RwLock<Option<String>> = RwLock::new(None);

/// the dotdir name, the only one
pub const DEFAULT_DOTDIR: &str = ".microspace";

/// the resolved dotdir per root: find_microspace_dotdir runs once per root
static DOTDIR: RwLock<Option<(String, PathBuf)>> = RwLock::new(None);

/// the macrospace per root: find_macrospace runs once per root
static MACROSPACES: RwLock<std::collections::BTreeMap<String, Option<PathBuf>>> = RwLock::new(std::collections::BTreeMap::new());

/// the home directory (`$HOME`, else the password database).
pub fn home_dir() -> PathBuf {
    if let Some(home) = env::var_os("HOME").filter(|h| !h.is_empty()) {
        return PathBuf::from(home);
    }
    passwd_home().unwrap_or_else(|| PathBuf::from("/"))
}

/// the home directory from the password database alone, never from the environment (a path an
/// agent could forge by setting its own shell's variables); None when the database has none
pub fn passwd_home() -> Option<PathBuf> {
    // SAFETY: getpwuid returns a pointer into static storage or null; we copy
    // the directory out before any other libc call can overwrite it.
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if !pw.is_null() && !(*pw).pw_dir.is_null() {
            let dir = std::ffi::CStr::from_ptr((*pw).pw_dir);
            return Some(PathBuf::from(dir.to_string_lossy().into_owned()));
        }
    }
    None
}

fn xdg_base(var: &str, default: PathBuf) -> PathBuf {
    env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or(default)
}

fn config_base() -> PathBuf {
    xdg_base("XDG_CONFIG_HOME", home_dir().join(".config"))
}

fn state_base() -> PathBuf {
    xdg_base("XDG_STATE_HOME", home_dir().join(".local").join("state"))
}

fn cache_base() -> PathBuf {
    xdg_base("XDG_CACHE_HOME", home_dir().join(".cache"))
}

pub fn config_dir() -> PathBuf {
    config_base().join(APP_DIR)
}

pub fn state_dir() -> PathBuf {
    state_base().join(APP_DIR)
}

/// nothing writes it yet; it is named so any later use agrees
pub fn cache_dir() -> PathBuf {
    cache_base().join(APP_DIR)
}

/// lock the microspace root once at startup (default: the process cwd). Since v7.8.0 it no longer
/// sets `MICA_MICROSPACE_ROOT` and `MICA_MICROSPACE_DOTDIR` in this process's environment (a
/// `set_var` is `unsafe` once threads run, and every later child inherited the values): a child gets
/// them from [`microspace_env_pairs`] (and so [`agent_env_pairs`]), an in-process reader from
/// [`microspace_root`] and [`microspace_dotdir`]. re-freezing is legitimate in tests and in the
/// spawned toolbox (its `--microspace`).
pub fn freeze_microspace(root: Option<&str>) -> String {
    let base = match root {
        Some(r) if !r.is_empty() => PathBuf::from(r),
        _ => env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    };
    let resolved = realpath(&absolute(&base)).to_string_lossy().into_owned();
    *MICROSPACE.write().expect("microspace lock") = Some(resolved.clone());
    resolved
}

/// the two path variables of the frozen microspace for a child's environment (since v7.8.0):
/// `MICA_MICROSPACE_ROOT` and `MICA_MICROSPACE_DOTDIR`; empty before the root is frozen
pub fn microspace_env_pairs() -> Vec<(&'static str, String)> {
    if !microspace_frozen() {
        return Vec::new();
    }
    vec![(MICROSPACE_ENV_VAR, microspace_root()), (MICROSPACE_DOTDIR_ENV_VAR, microspace_dotdir().to_string_lossy().into_owned())]
}

/// the microspace root frozen at startup; panicking (not falling back to cwd)
/// keeps an un-freeze a loud startup-order bug rather than a silent rebind.
pub fn microspace_root() -> String {
    MICROSPACE
        .read()
        .expect("microspace lock")
        .clone()
        .expect("microspace root not frozen --- freeze_microspace() must run first")
}

/// whether the root has been frozen (log writers stay best-effort without it)
pub fn microspace_frozen() -> bool {
    MICROSPACE.read().map(|m| m.is_some()).unwrap_or(false)
}

/// the microspace's dotdir --- per-project config, rules, scripts.
///
/// resolved by find_microspace_dotdir and memoized per root: every
/// microspace-relative value expands against the frozen answer, and a re-scan
/// could flip it under a running session.
pub fn microspace_dotdir() -> PathBuf {
    let root = microspace_root();
    let cached = DOTDIR.read().expect("dotdir lock").clone();
    match cached {
        Some((cached_root, dotdir)) if cached_root == root => dotdir,
        _ => {
            let found = find_microspace_dotdir(&root);
            *DOTDIR.write().expect("dotdir lock") = Some((root, found.clone()));
            found
        }
    }
}

/// the root's dotdir, what `$(microspace-config)` names: `$/.microspace/` when that is a
/// directory (the only accepted name), else the folder's anonymous state dir
/// (an `--anonymous` session keeps there what the dotdir would hold). Every
/// process gets the same answer from the root alone. pub: the placeholder
/// expander detects against an explicitly passed root.
pub fn find_microspace_dotdir(root: &str) -> PathBuf {
    let dotdir = PathBuf::from(root).join(DEFAULT_DOTDIR);
    if dotdir.is_dir() { dotdir } else { anonymous_state_dir(root) }
}

/// the readable part of an anonymous slug is cut to its last this-many characters
const SLUG_TAIL: usize = 200;

/// a folder's anonymous state dir, `<state dir>/anonymous/<slug>/`
/// (`$(user-state)/anonymous/...`: `$XDG_STATE_HOME/fx-agents/`, default `~/.local/state/fx-agents/`)
pub fn anonymous_state_dir(root: &str) -> PathBuf {
    state_dir().join("anonymous").join(anonymous_slug(root))
}

/// a folder's slug, readable and unique: the absolute path without its
/// leading `/`, each `/` turned to `-` and every other character outside
/// `[A-Za-z0-9._-]` to `_`, cut to its last 200 characters; then `-` and the
/// path's FNV-1a 64-bit hash (of its UTF-8 bytes, without a trailing `/`) as
/// 16 lowercase hex digits. `/Users/me/My Notes` is
/// `Users-me-My_Notes-<hash>`; the root alone is `root-<hash>`. Moved
/// unchanged from fx-microharness's `anonymous::slug`, so existing state
/// dirs stay valid
pub fn anonymous_slug(root: &str) -> String {
    let path = match root.trim_end_matches('/') {
        "" => "/",
        trimmed => trimmed,
    };
    let readable: String = path.trim_start_matches('/').chars().map(|c| match c {
        '/' => '-',
        c if c.is_ascii_alphanumeric() || "._-".contains(c) => c,
        _ => '_',
    }).collect();
    // ASCII by now, so characters and bytes agree
    let readable = &readable[readable.len().saturating_sub(SLUG_TAIL)..];
    let readable = if readable.is_empty() { "root" } else { readable };
    format!("{readable}-{:016x}", fnv1a64(path.as_bytes()))
}

/// FNV-1a, 64-bit: stable across releases and platforms, and simple to
/// reproduce in a client
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3))
}

// ---------------------------------------------------------------------------
// the agent store and the agent's environment (the agents rename, step 1)

/// the agent store under a dotdir (`$(microspace-config)`): `agents/` when it is a directory,
/// else `convos/` (also when neither exists, which is what every writer uses today). The one
/// lookup rule: every path to the store goes through here (or [`agent_store_of`] and
/// [`agent_store`], which call it), so the rename touches one place. A plain stat each call, so
/// the answer follows the disk: a caller that must not see it move keeps the result
pub fn agent_store_in(dotdir: &Path) -> PathBuf {
    let agents = dotdir.join(AGENTS_DIR);
    if agents.is_dir() { agents } else { dotdir.join(CONVOS_DIR) }
}

/// the agent store of a microspace root: [`agent_store_in`] of its dotdir (the anonymous state
/// dir for a folder with no `.microspace/`)
pub fn agent_store_of(root: &str) -> PathBuf {
    agent_store_in(&find_microspace_dotdir(root))
}

/// the agent store of the frozen microspace
pub fn agent_store() -> PathBuf {
    agent_store_in(&microspace_dotdir())
}

fn first_non_empty(env: &std::collections::BTreeMap<String, String>, keys: [&str; 2]) -> Option<String> {
    keys.iter().find_map(|k| env.get(*k).filter(|v| !v.is_empty()).cloned())
}

/// the agent id in `env`: `MICA_AGENT`, else `MICA_CONVERSATION`; an empty value is unset
pub fn agent_id_from(env: &std::collections::BTreeMap<String, String>) -> Option<String> {
    first_non_empty(env, [AGENT_ENV_VAR, CONVERSATION_ENV_VAR])
}

/// the agent's temporary folder in `env`: `MICA_AGENT_TMP`, else `MICA_CONVERSATION_TMP`; an
/// empty value is unset
pub fn agent_tmp_from(env: &std::collections::BTreeMap<String, String>) -> Option<String> {
    first_non_empty(env, [AGENT_TMP_ENV_VAR, CONVERSATION_TMP_ENV_VAR])
}

fn process_env() -> std::collections::BTreeMap<String, String> {
    [AGENT_ENV_VAR, CONVERSATION_ENV_VAR, AGENT_TMP_ENV_VAR, CONVERSATION_TMP_ENV_VAR]
        .into_iter()
        .filter_map(|k| env::var(k).ok().map(|v| (k.to_string(), v)))
        .collect()
}

/// the agent id in this process's environment ([`agent_id_from`])
pub fn agent_id() -> Option<String> {
    agent_id_from(&process_env())
}

/// the agent's temporary folder in this process's environment ([`agent_tmp_from`])
pub fn agent_tmp() -> Option<String> {
    agent_tmp_from(&process_env())
}

/// what a harness puts in a child's environment for an agent: both names of each pair, the
/// new and the old, so a child of either vintage finds them. `tmp` None leaves the tmp pair out
/// (an agent with no folder of its own). Since v7.8.0 the frozen microspace's two path variables
/// ([`microspace_env_pairs`]) come last, so a child finds them with no `set_var` in this process
pub fn agent_env_pairs(id: &str, tmp: Option<&str>) -> Vec<(&'static str, String)> {
    let mut pairs = vec![(AGENT_ENV_VAR, id.to_string()), (CONVERSATION_ENV_VAR, id.to_string())];
    if let Some(tmp) = tmp {
        pairs.push((AGENT_TMP_ENV_VAR, tmp.to_string()));
        pairs.push((CONVERSATION_TMP_ENV_VAR, tmp.to_string()));
    }
    pairs.extend(microspace_env_pairs());
    pairs
}

/// the macrospace a microspace root is in: the nearest folder strictly above
/// `root` that holds a `.macrospace/` directory, or None (a repo on its own)
pub fn find_macrospace(root: &Path) -> Option<PathBuf> {
    root.ancestors().skip(1).find(|dir| dir.join(MACROSPACE_DOTDIR).is_dir()).map(Path::to_path_buf)
}

/// the frozen microspace root's macrospace, `$(macrospace)`: found once per
/// root and memoized, as the dotdir is, so a running session never sees it move
pub fn macrospace_root() -> Option<PathBuf> {
    macrospace_of(&microspace_root())
}

/// fix the macrospace of `root` (what `macrospace_of` gives for it) to `found`, for tests: a test folder under
/// a repo's `tmp/` would otherwise find the real macrospace above it
pub fn pin_macrospace(root: &str, found: Option<PathBuf>) {
    MACROSPACES.write().expect("macrospace lock").insert(root.to_string(), found);
}

/// `macrospace_root` for an explicitly passed root (the placeholder expander's)
pub fn macrospace_of(root: &str) -> Option<PathBuf> {
    if let Some(found) = MACROSPACES.read().expect("macrospace lock").get(root) {
        return found.clone();
    }
    let found = find_macrospace(Path::new(root));
    MACROSPACES.write().expect("macrospace lock").entry(root.to_string()).or_insert(found).clone()
}

/// `$(macrospace-config)`: the macrospace's `.macrospace/`, or None
pub fn macrospace_config_dir() -> Option<PathBuf> {
    macrospace_root().map(|m| m.join(MACROSPACE_DOTDIR))
}

/// the scratch macrospace's folder name, under the state directory (`$(user-state)/scratch/`)
pub const SCRATCH_DIR: &str = "scratch";

/// the macrospace config directory whose own level (tiers 2a and 2b, the macrospace's script tier) a microspace
/// loads: [`macrospace_config_dir`], except None for the scratch macrospace, which holds no such level
/// ([`macrospace_level_dir_in`])
pub fn macrospace_level_dir() -> Option<PathBuf> {
    macrospace_level_dir_in(&macrospace_root()?, &state_dir())
}

/// `macrospace`'s `.macrospace/`, or None when `macrospace` is the scratch macrospace of the state directory `state`
/// (links resolved where they exist)
pub fn macrospace_level_dir_in(macrospace: &Path, state: &Path) -> Option<PathBuf> {
    if realpath(macrospace) == realpath(&state.join(SCRATCH_DIR)) {
        return None;
    }
    Some(macrospace.join(MACROSPACE_DOTDIR))
}

/// `$(microspace-tmp)`, also `$(tmp)`: the frozen root's `tmp/`
pub fn microspace_tmp_dir() -> PathBuf {
    PathBuf::from(microspace_root()).join(TMP_DIR)
}

/// the dotdir's final component (`.microspace`) --- error labels name it
/// without the path. before any freeze (tests formatting an error), the
/// same name.
pub fn dotdir_name() -> &'static str {
    DEFAULT_DOTDIR
}

/// the agent-readable record of sandbox denials: one line per EPERM-class
/// failure, appended by the toolbox's result finalizer. alongside the other
/// logs in the XDG state directory (never inside the microspace: a failure
/// log is machine state, not project state).
pub fn sandbox_failures_log() -> PathBuf {
    state_dir().join("sandbox-failures.log")
}

/// `os.path.abspath`: joined to the cwd when relative, then lexically normalized.
pub fn absolute(path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir().unwrap_or_else(|_| PathBuf::from("/")).join(path)
    };
    normpath(&joined)
}

/// `os.path.normpath` for absolute paths: `.` dropped, `..` popped, repeated
/// and trailing slashes collapsed.
pub fn normpath(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    let absolute = text.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|p| *p != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            p => parts.push(p),
        }
    }
    let joined = parts.join("/");
    match (absolute, joined.is_empty()) {
        (true, _) => PathBuf::from(format!("/{joined}")),
        (false, true) => PathBuf::from("."),
        (false, false) => PathBuf::from(joined),
    }
}

/// `os.path.realpath` (non-strict): every existing component's symlinks are
/// followed --- a dangling link too, to the path it names; a tail that does not
/// exist is kept as written; a symlink loop stops resolving where it loops.
pub fn realpath(path: &Path) -> PathBuf {
    let path = absolute(path);
    if let Ok(canon) = std::fs::canonicalize(&path) {
        return canon;
    }
    let mut seen = std::collections::HashMap::new();
    let (resolved, _) = join_realpath(String::new(), &path.to_string_lossy(), &mut seen);
    normpath(Path::new(&resolved))
}

/// `posixpath.join` of two strings
fn py_join(a: &str, b: &str) -> String {
    if b.starts_with('/') {
        b.to_string()
    } else if a.is_empty() || a.ends_with('/') {
        format!("{a}{b}")
    } else {
        format!("{a}/{b}")
    }
}

/// `posixpath.split`: (head without trailing slashes unless all slashes, tail)
fn py_split(p: &str) -> (String, String) {
    let i = p.rfind('/').map(|i| i + 1).unwrap_or(0);
    let (head, tail) = p.split_at(i);
    let trimmed = head.trim_end_matches('/');
    (if trimmed.is_empty() { head.to_string() } else { trimmed.to_string() }, tail.to_string())
}

/// posixpath's `_joinrealpath` (non-strict): join `rest` onto the resolved
/// `path`, following symlinks; false when a symlink loop stopped it.
fn join_realpath(mut path: String, rest: &str, seen: &mut std::collections::HashMap<String, Option<String>>)
                 -> (String, bool) {
    let mut rest = rest;
    if let Some(stripped) = rest.strip_prefix('/') {
        rest = stripped;
        path = "/".into();
    }
    while !rest.is_empty() {
        let (name, tail) = rest.split_once('/').unwrap_or((rest, ""));
        rest = tail;
        if name.is_empty() || name == "." {
            continue;
        }
        if name == ".." {
            if path.is_empty() {
                path = "..".into();
            } else {
                let (head, last) = py_split(&path);
                path = if last == ".." { py_join(&py_join(&head, ".."), "..") } else { head };
            }
            continue;
        }
        let newpath = py_join(&path, name);
        let is_link = std::fs::symlink_metadata(&newpath).map(|m| m.file_type().is_symlink()).unwrap_or(false);
        if !is_link {
            path = newpath;
            continue;
        }
        match seen.get(&newpath) {
            Some(Some(resolved)) => {
                path = resolved.clone();
                continue;
            }
            Some(None) => return (py_join(&newpath, rest), false), // a symlink loop
            None => {}
        }
        seen.insert(newpath.clone(), None);
        let target = std::fs::read_link(&newpath).map(|t| t.to_string_lossy().into_owned()).unwrap_or_default();
        let (resolved, ok) = join_realpath(path, &target, seen);
        path = resolved;
        if !ok {
            return (py_join(&path, rest), false);
        }
        seen.insert(newpath, Some(path.clone()));
    }
    (path, true)
}

/// `os.path.expanduser` for the `~` and `~/...` forms (`~user` is left as is).
pub fn expanduser(path: &str) -> String {
    if path == "~" {
        // Python strips the home's trailing separators (and falls back to the root)
        let home = home_dir().to_string_lossy().trim_end_matches('/').to_string();
        return if home.is_empty() { "/".into() } else { home };
    }
    if let Some(rest) = path.strip_prefix("~/") {
        let home = home_dir().to_string_lossy().into_owned();
        return format!("{}/{}", home.trim_end_matches('/'), rest);
    }
    path.to_string()
}

// ---- agents as packages (docs/agent-packages.md) ----

/// a package's extension: `engineer.agent`, and `notes.md.agent` beside `notes.md`
pub const PACKAGE_SUFFIX: &str = ".agent";

/// (since v7.0.0) the env var a debug build reads for [`package_suffix`]
pub const TEST_PACKAGE_SUFFIX_ENV_VAR: &str = "MICA_TEST_PACKAGE_SUFFIX";

/// The suffix the package functions here use: [`PACKAGE_SUFFIX`], except in a debug build that finds a non-empty
/// `MICA_TEST_PACKAGE_SUFFIX` starting with `.` (say `.agent-test`), which it uses instead. A release build ignores the
/// variable. A sandboxed test makes its packages with the test suffix, since the sandbox refuses any write at or under a
/// `*.agent`; the real suffix is tested only in the outside suite
pub fn package_suffix() -> String {
    if cfg!(debug_assertions) {
        if let Ok(s) = std::env::var(TEST_PACKAGE_SUFFIX_ENV_VAR) {
            if s.len() > 1 && s.starts_with('.') && !s.contains('/') {
                return s;
            }
        }
    }
    PACKAGE_SUFFIX.to_string()
}

/// the committed file in a package: who the agent is
pub const AGENT_JSON: &str = "agent.json";

/// a package's git-ignored folder: history and live state
pub const PACKAGE_CONVERSATION_DIR: &str = "conversation";

/// in `conversation/`: the keys that change as the agent works
pub const PACKAGE_META: &str = "meta.json";

/// in `conversation/`: the record's segments
pub const PACKAGE_SEGMENTS_DIR: &str = "segments";

/// in `conversation/`: the files the agent was given
pub const PACKAGE_ATTACHMENTS_DIR: &str = "attachments";

/// in `conversation/`: the claude core's session id
pub const PACKAGE_CLAUDE_SESSION: &str = "claude-session";

/// in `conversation/`: the harness's cache
pub const PACKAGE_CACHE: &str = "cache.json";

/// in `conversation/`: the lock a running agent holds
pub const PACKAGE_LOCK: &str = "mica.lock";

/// a folder of this name archives the packages under it, at any depth
pub const ARCHIVE_DIR: &str = "z_archive";

/// the `.gitignore` line (at the microspace root) that keeps every package's history out of git
/// (the real suffix's line; a test suffix is not ignored)
pub const PACKAGE_GITIGNORE_LINE: &str = "**/*.agent/conversation/";

/// the folders a scan for packages never enters, wherever they are: no package may live in one. Other
/// hidden folders, and `.microspace/` itself, are entered (a package in `.microspace/` is valid)
pub const SCAN_SKIPS: &[&str] = &[".git", "tmp", "target", "build", ".build", "node_modules"];

/// the folders of the microspace's `.microspace/` a scan never enters: `agents`, the old store (read
/// separately), and `mail`
pub const SCAN_SKIPS_IN_DOTDIR: &[&str] = &[AGENTS_DIR, "mail"];

/// a package's slug, its folder name minus `.agent`: None when the name has no such suffix or nothing before it
pub fn package_slug(folder_name: &str) -> Option<&str> {
    folder_name.strip_suffix(package_suffix().as_str()).filter(|s| !s.is_empty())
}

/// the package folder name of a name: `engineer` is `engineer.agent`, `notes.md` is `notes.md.agent`
pub fn package_name(slug: &str) -> String {
    format!("{slug}{}", package_suffix())
}

/// the folder name of an unnamed agent, `agent-HHMMSS.agent`, from its stamp
/// (`2026-11-27-103000+0800` gives `agent-103000.agent`): None for a stamp that isn't one. The name has
/// no date, so two unnamed agents started at one time of day on different days clash in one folder: the
/// maker adds `-2`, `-3`, ... before `.agent`, as [`archive_target`] does
pub fn unnamed_package_name(stamp: &str) -> Option<String> {
    let time = stamp.get(11..17).filter(|t| t.bytes().all(|b| b.is_ascii_digit()))?;
    let date_ok = stamp.len() >= 17 && stamp.as_bytes()[10] == b'-';
    date_ok.then(|| package_name(&format!("agent-{time}")))
}

/// whether a package's `path` is archived: some folder of it below the microspace `root` is named
/// [`ARCHIVE_DIR`] (the package itself being named so does not count). Only the part below `root`
/// counts, so a microspace kept under a `z_archive` folder is not archived; a path outside `root` is not
pub fn is_archived(root: &Path, path: &Path) -> bool {
    let Ok(below) = path.strip_prefix(root) else { return false };
    below.parent().is_some_and(|p| p.components().any(|c| c.as_os_str() == ARCHIVE_DIR))
}

/// the folder a folder agent's package is made in, inside its home (`<home>/agents/`); not the old store
/// ([`AGENTS_DIR`] under the dotdir), though the value is the same
pub const AGENTS_FOLDER: &str = "agents";

/// the folder a package belongs to: its parent, or the parent's parent when the parent is named
/// [`AGENTS_FOLDER`]. One level only (`agents/agents/x.agent` belongs to `agents`). A folder agent's home is
/// this folder by default (docs/agent-home.md). Every package counts; a file agent's file is still found
/// beside its package ([`file_of_package`]), never through this
pub fn package_owner(package: &Path) -> &Path {
    let parent = package.parent().unwrap_or(Path::new(""));
    if parent.file_name().is_some_and(|n| n == AGENTS_FOLDER) { parent.parent().unwrap_or(parent) } else { parent }
}

/// a package's `agent.json`
pub fn package_agent_json(package: &Path) -> PathBuf {
    package.join(AGENT_JSON)
}

/// a package's `conversation/` folder
pub fn package_conversation(package: &Path) -> PathBuf {
    package.join(PACKAGE_CONVERSATION_DIR)
}

/// a package's `conversation/meta.json`
pub fn package_meta(package: &Path) -> PathBuf {
    package_conversation(package).join(PACKAGE_META)
}

/// a package's `conversation/mica.lock`
pub fn package_lock(package: &Path) -> PathBuf {
    package_conversation(package).join(PACKAGE_LOCK)
}

/// the file a file agent's package sits beside, from its `about` (its file's name, relative to the package's folder)
pub fn file_of_package(package: &Path, about: &str) -> Option<PathBuf> {
    package.parent().map(|dir| dir.join(about))
}

/// whether a file agent is lost: it names a file (`about`) that is no file beside the package
pub fn package_is_lost(package: &Path, about: Option<&str>) -> bool {
    about.is_some_and(|a| !file_of_package(package, a).is_some_and(|f| f.is_file()))
}

/// the address an untitled name gets: lowercase, with each space a hyphen. Since 8.8.0 an untitled
/// name is already that (`untitled-1`), so it is its own address; kept for a name of the older form
/// (`Untitled 1`). For untitled names only: it is not the rule for any other name
pub fn untitled_address(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

/// the name of a detached agent: `untitled`, then `untitled-1`, `untitled-2`, ..., the first that is free
/// in `folder` (no package of that name is there) and whose address (`untitled_address`) `taken` does not
/// claim (`taken` says whether the microspace has an agent at an address). The shown name, the package
/// (`package_name(&name)`) and the address are all that name (before 8.8.0: `Untitled`, `Untitled 1`)
pub fn untitled_name(folder: &Path, taken: impl Fn(&str) -> bool) -> String {
    let free = |name: &str| !folder.join(package_name(name)).exists() && !taken(&untitled_address(name));
    std::iter::once("untitled".to_string()).chain((1..).map(|n| format!("untitled-{n}"))).find(|n| free(n)).expect("endless")
}

/// where archiving moves a package: `z_archive/` beside it, under its own
/// name, or with `-2`, `-3`, ... before `.agent` while `taken` says a package
/// of that name is there already. The name keeps its whole slug: `notes.md.agent` goes to
/// `notes.md-2.agent`, which moved back out of `z_archive` is a lost agent (its file is `notes.md`, not
/// `notes.md-2`)
pub fn archive_target(package: &Path, taken: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let name = package.file_name()?.to_str()?;
    let archive = package.parent()?.join(ARCHIVE_DIR);
    let first = archive.join(name);
    if !taken(&first) {
        return Some(first);
    }
    let suffix = package_suffix();
    let stem = name.strip_suffix(suffix.as_str()).unwrap_or(name);
    (2..).map(|n| archive.join(format!("{stem}-{n}{}", if name.ends_with(suffix.as_str()) { suffix.as_str() } else { "" }))).find(|p| !taken(p))
}

/// what a scan does with a folder
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanStep {
    /// not entered: a skipped name, one of the folders skipped in `.microspace/`, or a nested microspace
    Skip,
    /// a package: collected, never descended into
    Package,
    /// an ordinary folder: look inside
    Descend,
}

/// the scan's decision for one folder `dir` of the microspace at `root` (the real path, so a nested
/// microspace shows): `.microspace/` inside it means a nested microspace. The root itself is always
/// `Descend` (it holds its own `.microspace/`), and so is its `.microspace/`, except for the
/// [`SCAN_SKIPS_IN_DOTDIR`] folders in it. A symbolic link is `Skip`: a scan does not follow links,
/// so a link loop, or a link out of the microspace, is never walked (a package that is a link is not
/// found either)
pub fn scan_step(root: &Path, dir: &Path) -> ScanStep {
    if dir == root {
        return ScanStep::Descend;
    }
    if dir.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()) {
        return ScanStep::Skip;
    }
    let Some(name) = dir.file_name().and_then(|n| n.to_str()) else { return ScanStep::Skip };
    if package_slug(name).is_some() {
        return ScanStep::Package;
    }
    let in_dotdir = dir.parent() == Some(root.join(DEFAULT_DOTDIR).as_path());
    if SCAN_SKIPS.contains(&name) || (in_dotdir && SCAN_SKIPS_IN_DOTDIR.contains(&name)) || dir.join(DEFAULT_DOTDIR).is_dir() {
        return ScanStep::Skip;
    }
    ScanStep::Descend
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_owner_skips_one_agents_folder() {
        let owner = |p: &str| package_owner(Path::new(p)).to_path_buf();
        assert_eq!(owner("/r/fox.agent"), Path::new("/r"));
        assert_eq!(owner("/r/agents/bli-1-engineer.agent"), Path::new("/r"));
        assert_eq!(owner("/r/docs/agents/fox.agent"), Path::new("/r/docs"));
        assert_eq!(owner("/r/agents/agents/fox.agent"), Path::new("/r/agents"));
        assert_eq!(owner("/r/agents/z_archive/fox.agent"), Path::new("/r/agents/z_archive"));
    }

    #[test]
    fn package_names_and_slugs() {
        let s = package_suffix();
        assert_eq!(package_slug(&format!("engineer{s}")), Some("engineer"));
        assert_eq!(package_slug(&format!("notes.md{s}")), Some("notes.md"));
        assert_eq!(package_slug(&format!(".zshrc{s}")), Some(".zshrc"));
        assert_eq!((package_slug(&s), package_slug("agent"), package_slug(&format!("x{s}s"))), (None, None, None));
        assert_eq!(package_name("notes.md"), format!("notes.md{s}"));
        assert_eq!(unnamed_package_name("2026-11-27-103000+0800"), Some(format!("agent-103000{s}")));
        assert_eq!(unnamed_package_name("2026-11-27-10300"), None);
        assert_eq!(unnamed_package_name("2026-11-27x103000+0800"), None);
        assert_eq!(unnamed_package_name("2026-11-27-10ab00+0800"), None);
        assert_eq!(unnamed_package_name("short"), None);
    }

    #[test]
    fn a_detached_agent_is_untitled_then_the_lowest_free_number() {
        let dir = std::env::temp_dir().join(format!("mitp-untitled-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(untitled_name(&dir, |_| false), "untitled");
        std::fs::create_dir_all(dir.join(package_name("untitled"))).unwrap();
        assert_eq!(untitled_name(&dir, |_| false), "untitled-1");
        // an address the microspace has elsewhere is taken too
        assert_eq!(untitled_name(&dir, |a| a == "untitled-1"), "untitled-2");
        // a free name below a taken one is used
        std::fs::rename(dir.join(package_name("untitled")), dir.join(package_name("untitled-1"))).unwrap();
        assert_eq!(untitled_name(&dir, |_| false), "untitled");
        assert_eq!(untitled_address("Untitled 12"), "untitled-12");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn archived_is_anywhere_under_a_z_archive_folder() {
        let m = Path::new("/m");
        assert!(is_archived(m, Path::new("/m/z_archive/a.agent")));
        assert!(is_archived(m, Path::new("/m/docs/z_archive/old/a.agent")));
        assert!(!is_archived(m, Path::new("/m/docs/a.agent")));
        assert!(!is_archived(m, Path::new("/m/docs/z_archive")), "the package's own name doesn't count");
        assert!(!is_archived(m, Path::new("/m/z_archived/a.agent")));
        // only what is below the root counts: a microspace kept under a z_archive folder is not archived
        let kept = Path::new("/dev/z_archive/m");
        assert!(!is_archived(kept, Path::new("/dev/z_archive/m/docs/a.agent")));
        assert!(is_archived(kept, Path::new("/dev/z_archive/m/z_archive/a.agent")));
        assert!(!is_archived(m, Path::new("/other/z_archive/a.agent")), "a path outside the root is not archived");
    }

    #[test]
    fn package_paths() {
        let p = Path::new("/m/docs/notes.md.agent");
        assert_eq!(package_agent_json(p), PathBuf::from("/m/docs/notes.md.agent/agent.json"));
        assert_eq!(package_conversation(p), PathBuf::from("/m/docs/notes.md.agent/conversation"));
        assert_eq!(package_meta(p), PathBuf::from("/m/docs/notes.md.agent/conversation/meta.json"));
        assert_eq!(package_lock(p), PathBuf::from("/m/docs/notes.md.agent/conversation/mica.lock"));
        assert_eq!(file_of_package(p, "notes.md"), Some(PathBuf::from("/m/docs/notes.md")));
    }

    #[test]
    fn a_file_agent_is_lost_when_its_file_is_no_file_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join(package_name("notes.md"));
        std::fs::create_dir(&package).unwrap();
        assert!(package_is_lost(&package, Some("notes.md")));
        std::fs::write(dir.path().join("notes.md"), "x").unwrap();
        assert!(!package_is_lost(&package, Some("notes.md")));
        assert!(package_is_lost(&package, Some("other.md")));
        std::fs::create_dir(dir.path().join("dirnotes")).unwrap();
        assert!(package_is_lost(&package, Some("dirnotes")), "a folder is no file");
        assert!(!package_is_lost(&package, None), "a folder agent is never lost");
    }

    #[test]
    fn archiving_numbers_a_name_already_taken() {
        let s = package_suffix();
        let package = PathBuf::from(format!("/m/docs/engineer{s}"));
        let package = package.as_path();
        assert_eq!(archive_target(package, |_| false), Some(PathBuf::from(format!("/m/docs/z_archive/engineer{s}"))));
        let taken = |p: &Path| p.ends_with(format!("engineer{s}")) || p.ends_with(format!("engineer-2{s}"));
        assert_eq!(archive_target(package, taken), Some(PathBuf::from(format!("/m/docs/z_archive/engineer-3{s}"))));
        // a file agent's slug keeps its extension, so the number follows it: `notes.md-2.agent`
        assert_eq!(archive_target(Path::new(&format!("/m/notes.md{s}")), |p| p.ends_with(format!("notes.md{s}"))), Some(PathBuf::from(format!("/m/z_archive/notes.md-2{s}"))));
        assert_eq!(archive_target(Path::new("/"), |_| false), None);
    }

    #[test]
    fn a_scan_skips_what_the_design_says_and_stops_at_a_package_or_a_nested_microspace() {
        let dir = tempfile::tempdir().unwrap();
        let make = |name: &str| {
            let p = dir.path().join(name);
            std::fs::create_dir_all(&p).unwrap();
            p
        };
        let root = dir.path();
        let s = package_suffix();
        for skipped in SCAN_SKIPS {
            assert_eq!(scan_step(root, &make(skipped)), ScanStep::Skip, "{skipped}");
        }
        // hidden folders are entered, and so is `.microspace/`, except the old store and the mail
        for entered in [".cache", ".hidden", ".microspace", ".microspace/skills", "docs/agents", "docs/mail"] {
            assert_eq!(scan_step(root, &make(entered)), ScanStep::Descend, "{entered}");
        }
        for skipped in SCAN_SKIPS_IN_DOTDIR {
            assert_eq!(scan_step(root, &make(&format!(".microspace/{skipped}"))), ScanStep::Skip, "{skipped}");
        }
        assert_eq!(scan_step(root, &make(&format!(".microspace/AGENTS.md{s}"))), ScanStep::Package, "a package in .microspace/ is valid");
        assert_eq!(scan_step(root, &make(".microspace/tmp")), ScanStep::Skip, "tmp is skipped wherever it is");
        assert_eq!(scan_step(root, &make("docs")), ScanStep::Descend);
        assert_eq!(scan_step(root, &make(&format!("engineer{s}"))), ScanStep::Package);
        assert_eq!(scan_step(root, &make(&format!(".zshrc{s}"))), ScanStep::Package, "a hidden package is found");
        assert_eq!(scan_step(root, &make("z_archive")), ScanStep::Descend, "an archive is walked: its packages are listed as archived");
        let nested = make("tools/inner");
        assert_eq!(scan_step(root, &nested), ScanStep::Descend);
        std::fs::create_dir(nested.join(".microspace")).unwrap();
        assert_eq!(scan_step(root, &nested), ScanStep::Skip);
        assert_eq!(scan_step(root, Path::new("/")), ScanStep::Skip);
        // the root holds its own .microspace/ and is still walked
        std::fs::create_dir_all(root.join(".microspace")).unwrap();
        assert_eq!(scan_step(root, root), ScanStep::Descend);
        // a link is not followed: a loop, a link out of the microspace, a link to a package
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), root.join("out")).unwrap();
        std::os::unix::fs::symlink(root, root.join("docs/loop")).unwrap();
        std::os::unix::fs::symlink(root.join(format!("engineer{s}")), root.join(format!("linked{s}"))).unwrap();
        for link in ["out", "docs/loop", &format!("linked{s}")] {
            assert_eq!(scan_step(root, &root.join(link)), ScanStep::Skip, "{link}");
        }
    }

    #[test]
    // outside the sandbox: it makes real `*.agent` folders, which the sandbox refuses
    fn outside_the_gitignore_line_ignores_a_nested_packages_conversation_and_not_its_agent_json() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let git = |args: &[&str]| std::process::Command::new("git").args(args).current_dir(root).env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_SYSTEM", "/dev/null").output();
        if git(&["init", "-q"]).map_or(true, |o| !o.status.success()) {
            eprintln!("no git: skipped");
            return;
        }
        std::fs::write(root.join(".gitignore"), format!("{PACKAGE_GITIGNORE_LINE}\n")).unwrap();
        for package in ["engineer.agent", "docs/notes.md.agent", "a/b/c/deep.agent"] {
            let conversation = root.join(package).join(PACKAGE_CONVERSATION_DIR);
            std::fs::create_dir_all(&conversation).unwrap();
            std::fs::write(conversation.join(PACKAGE_META), "{}").unwrap();
            std::fs::write(root.join(package).join(AGENT_JSON), "{}").unwrap();
            let ignored = |file: &str| git(&["check-ignore", "-q", &format!("{package}/{file}")]).unwrap().status.success();
            assert!(ignored(&format!("{PACKAGE_CONVERSATION_DIR}/{PACKAGE_META}")), "{package}: the conversation is ignored");
            assert!(!ignored(AGENT_JSON), "{package}: agent.json is not");
        }
    }

    #[test]
    fn normpath_like_python() {
        assert_eq!(normpath(Path::new("/a//b/./c/../d/")), PathBuf::from("/a/b/d"));
        assert_eq!(normpath(Path::new("/")), PathBuf::from("/"));
        assert_eq!(normpath(Path::new("/..")), PathBuf::from("/"));
    }

    #[test]
    fn the_dotdir_is_the_microspace_or_else_the_anonymous_state_dir() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();

        // no .microspace/: the folder's anonymous state dir
        assert_eq!(find_microspace_dotdir(&root), state_dir().join("anonymous").join(anonymous_slug(&root)));
        assert_eq!(find_microspace_dotdir(&root), anonymous_state_dir(&root));
        // a .microspace file is not a microspace
        std::fs::write(dir.path().join(DEFAULT_DOTDIR), "").unwrap();
        assert_eq!(find_microspace_dotdir(&root), anonymous_state_dir(&root));
        std::fs::remove_file(dir.path().join(DEFAULT_DOTDIR)).unwrap();
        // with one, the one name
        std::fs::create_dir(dir.path().join(DEFAULT_DOTDIR)).unwrap();
        assert_eq!(find_microspace_dotdir(&root), dir.path().join(DEFAULT_DOTDIR));
    }

    fn env_of(pairs: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn the_store_is_agents_when_it_exists_else_convos() {
        let dir = tempfile::tempdir().unwrap();
        let dot = dir.path();
        // neither: convos/, what a writer uses today
        assert_eq!(agent_store_in(dot), dot.join("convos"));
        // convos/ only
        std::fs::create_dir(dot.join("convos")).unwrap();
        assert_eq!(agent_store_in(dot), dot.join("convos"));
        // both: the new one wins
        std::fs::create_dir(dot.join("agents")).unwrap();
        assert_eq!(agent_store_in(dot), dot.join("agents"));
        // agents/ only
        std::fs::remove_dir(dot.join("convos")).unwrap();
        assert_eq!(agent_store_in(dot), dot.join("agents"));
        // a file called agents is not a store
        std::fs::remove_dir(dot.join("agents")).unwrap();
        std::fs::write(dot.join("agents"), "").unwrap();
        assert_eq!(agent_store_in(dot), dot.join("convos"));
    }

    #[test]
    fn the_store_of_a_root_goes_through_its_dotdir() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        // no .microspace/: the anonymous state dir's store
        assert_eq!(agent_store_of(&root), anonymous_state_dir(&root).join("convos"));
        let dot = dir.path().join(DEFAULT_DOTDIR);
        std::fs::create_dir_all(dot.join("agents")).unwrap();
        assert_eq!(agent_store_of(&root), dot.join("agents"));
    }

    #[test]
    fn the_agent_id_reads_the_new_name_then_the_old() {
        assert_eq!(agent_id_from(&env_of(&[])), None, "neither");
        assert_eq!(agent_id_from(&env_of(&[("MICA_AGENT", "new")])).as_deref(), Some("new"));
        assert_eq!(agent_id_from(&env_of(&[("MICA_CONVERSATION", "old")])).as_deref(), Some("old"));
        assert_eq!(agent_id_from(&env_of(&[("MICA_AGENT", "new"), ("MICA_CONVERSATION", "old")])).as_deref(), Some("new"), "both: new wins");
        assert_eq!(agent_id_from(&env_of(&[("MICA_AGENT", ""), ("MICA_CONVERSATION", "old")])).as_deref(), Some("old"), "an empty new one is unset");
        assert_eq!(agent_id_from(&env_of(&[("MICA_AGENT", ""), ("MICA_CONVERSATION", "")])), None);
    }

    #[test]
    fn the_agent_tmp_reads_the_new_name_then_the_old() {
        assert_eq!(agent_tmp_from(&env_of(&[])), None, "neither");
        assert_eq!(agent_tmp_from(&env_of(&[("MICA_AGENT_TMP", "/n")])).as_deref(), Some("/n"));
        assert_eq!(agent_tmp_from(&env_of(&[("MICA_CONVERSATION_TMP", "/o")])).as_deref(), Some("/o"));
        assert_eq!(agent_tmp_from(&env_of(&[("MICA_AGENT_TMP", "/n"), ("MICA_CONVERSATION_TMP", "/o")])).as_deref(), Some("/n"));
        assert_eq!(agent_tmp_from(&env_of(&[("MICA_AGENT_TMP", ""), ("MICA_CONVERSATION_TMP", "/o")])).as_deref(), Some("/o"));
        assert_eq!(agent_tmp_from(&env_of(&[("MICA_AGENT_TMP", "")])), None);
    }

    #[test]
    fn the_environment_handed_to_a_child_has_both_names() {
        let mut pairs: std::collections::BTreeMap<&str, String> = agent_env_pairs("20261119-abc", Some("/ms/tmp/20261119-abc")).into_iter().collect();
        // the microspace's paths come too once it is frozen (another test may have frozen it)
        pairs.retain(|k, _| k.contains("AGENT") || k.contains("CONVERSATION"));
        assert_eq!(pairs.len(), 4);
        for name in ["MICA_AGENT", "MICA_CONVERSATION"] {
            assert_eq!(pairs[name], "20261119-abc", "{name}");
        }
        for name in ["MICA_AGENT_TMP", "MICA_CONVERSATION_TMP"] {
            assert_eq!(pairs[name], "/ms/tmp/20261119-abc", "{name}");
        }
        // and a reader of either vintage finds them
        let env: std::collections::BTreeMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
        assert_eq!(agent_id_from(&env).as_deref(), Some("20261119-abc"));
        assert_eq!(agent_tmp_from(&env).as_deref(), Some("/ms/tmp/20261119-abc"));
        // no tmp: the tmp pair is left out
        let bare = agent_env_pairs("x", None);
        assert_eq!(bare.iter().map(|(k, _)| *k).take(2).collect::<Vec<_>>(), ["MICA_AGENT", "MICA_CONVERSATION"]);
        assert!(!bare.iter().any(|(k, _)| k.ends_with("_TMP")));
    }

    /// the slug of `/Users/me/My Notes`, worked out independently (FNV-1a in Python)
    const MY_NOTES: &str = "Users-me-My_Notes-622d0cb2faf42a7d";

    #[test]
    fn a_slug_is_the_path_made_readable_plus_its_hash() {
        assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a64(b"a"), 0xaf63_dc4c_8601_ec8c);
        // pinned: fx-microharness 1.71.0's anonymous::slug gives the same, so its state dirs stay valid
        assert_eq!(anonymous_slug("/Users/me/My Notes"), format!("Users-me-My_Notes-{:016x}", fnv1a64(b"/Users/me/My Notes")));
        assert_eq!(anonymous_slug("/Users/me/My Notes"), MY_NOTES);
        assert_eq!(anonymous_slug("/Users/me/My Notes/"), MY_NOTES, "a trailing / is the same folder");
        assert_eq!(anonymous_slug("/"), format!("root-{:016x}", fnv1a64(b"/")));
        // the readable parts agree, the hashes keep them apart
        assert!(anonymous_slug("/a-b/c").starts_with("a-b-c-") && anonymous_slug("/a/b-c").starts_with("a-b-c-"));
        assert_ne!(anonymous_slug("/a-b/c"), anonymous_slug("/a/b-c"));
        assert_eq!(anonymous_slug("/tmp/café"), format!("tmp-caf_-{:016x}", fnv1a64("/tmp/café".as_bytes())));
        let deep = format!("/{}", "d/".repeat(150));
        let long = anonymous_slug(&deep);
        assert_eq!(long.len(), SLUG_TAIL + 17, "the readable part is cut to its tail: {long}");
        assert!(long.ends_with(&format!("d-d-{:016x}", fnv1a64(deep.trim_end_matches('/').as_bytes()))), "{long}");
    }

    #[test]
    fn the_dirs_are_named_fx_agents() {
        assert_eq!(APP_DIR, "fx-agents");
        assert!(cache_dir().ends_with("fx-agents"));
    }

    #[test]
    fn the_macrospace_is_the_nearest_folder_strictly_above_with_a_macrospace_dir() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        // the temp dir may itself be in a macrospace (this repo's tmp/ is): that is "none here"
        let above = find_macrospace(&base.join("probe"));
        let ms = base.join("outer/group/ms");
        std::fs::create_dir_all(ms.join(MACROSPACE_DOTDIR)).unwrap(); // its own doesn't count
        assert_eq!(find_macrospace(&ms), above);
        std::fs::create_dir_all(base.join("outer").join(MACROSPACE_DOTDIR)).unwrap();
        assert_eq!(find_macrospace(&ms), Some(base.join("outer")));
        std::fs::create_dir_all(base.join("outer/group").join(MACROSPACE_DOTDIR)).unwrap();
        assert_eq!(find_macrospace(&ms), Some(base.join("outer/group")), "the nearest");
        // a .macrospace file is not a macrospace
        let lone = base.join("lone/ms");
        std::fs::create_dir_all(&lone).unwrap();
        std::fs::write(base.join("lone").join(MACROSPACE_DOTDIR), "").unwrap();
        assert_eq!(find_macrospace(&lone), above);
        assert_eq!(find_macrospace(Path::new("/nowhere/at/all")), None);
        // memoized per root
        let root = ms.to_string_lossy().into_owned();
        assert_eq!(macrospace_of(&root), Some(base.join("outer/group")));
        std::fs::remove_dir(base.join("outer/group").join(MACROSPACE_DOTDIR)).unwrap();
        assert_eq!(macrospace_of(&root), Some(base.join("outer/group")), "frozen for the root");
    }

    #[test]
    fn the_scratch_macrospace_has_no_level_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().canonicalize().unwrap();
        let scratch = state.join(SCRATCH_DIR);
        let other = state.join("other");
        std::fs::create_dir_all(&scratch).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        assert_eq!(macrospace_level_dir_in(&scratch, &state), None);
        assert_eq!(macrospace_level_dir_in(&other, &state), Some(other.join(MACROSPACE_DOTDIR)));
        // through a link, and when the scratch folder is not made yet
        std::os::unix::fs::symlink(&scratch, state.join("via-link")).unwrap();
        assert_eq!(macrospace_level_dir_in(&state.join("via-link"), &state), None);
        let fresh = tempfile::tempdir().unwrap();
        let fresh_state = fresh.path().canonicalize().unwrap();
        assert_eq!(macrospace_level_dir_in(&fresh_state.join(SCRATCH_DIR), &fresh_state), None);
    }

    #[test]
    fn realpath_keeps_missing_tail() {
        let dir = tempfile::tempdir().unwrap();
        let real = std::fs::canonicalize(dir.path()).unwrap();
        let p = realpath(&dir.path().join("nope/deeper"));
        assert_eq!(p, real.join("nope/deeper"));
    }
}

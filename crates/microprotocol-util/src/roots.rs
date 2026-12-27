//! The path roots of config v2: `$(name)`, a root built into the suite, beside
//! `${NAME}`, an environment variable (as Make has the pair). The design is
//! fx-agents-arch's `docs/config-v2-design.md`.
//!
//! | Root                          | Means                                                         |
//! | ----------------------------- | ------------------------------------------------------------- |
//! | `$(user)`, `$(home)`          | the home folder (`HOME`); short form `~/`                     |
//! | `$(user-config)`              | `~/.config/fx-agents/` (`XDG_CONFIG_HOME` moves its base)     |
//! | `$(user-state)`               | `~/.local/state/fx-agents/` (`XDG_STATE_HOME`)                |
//! | `$(user-cache)`               | `~/.cache/fx-agents/` (`XDG_CACHE_HOME`)                      |
//! | `$(macrospace)`               | the nearest folder above the microspace with `.macrospace/`   |
//! | `$(macrospace-config)`        | the macrospace's `.macrospace/`                               |
//! | `$(microspace)`               | the microspace's folder; short form `$/`                      |
//! | `$(microspace-config)`        | its `.microspace/` (in an anonymous session, its state dir)   |
//! | `$(microspace-tmp)`            | the microspace's `tmp/`, always (below)                       |
//! | `$(tmp)`                      | the agent's own temp folder, else the microspace's `tmp/`     |
//! | `$(microagent-config)`        | the agent's own package (below)                               |
//!
//! - `$(tmp)` takes the value of `MICA_AGENT_TMP`, else `MICA_CONVERSATION_TMP`
//!   (its old name), a full path set by the harness for an agent's tools, when one
//!   is set and non-empty; unset or empty, it is the microspace's `tmp/`
//! - `$(microspace-tmp)` (since v7.0.0) is the microspace's `tmp/` whatever
//!   `MICA_AGENT_TMP` says: the value of `MICA_MICROSPACE_TMP` (set by the harness),
//!   else `<microspace>/tmp`. Until v7.0.0 it named the agent's own folder, like `$(tmp)`
//! - `$(microagent-config)` (since v7.0.0) is the agent's own package, the full
//!   path in `MICA_MICROAGENT_CONFIG` (set by the harness for an agent's tools);
//!   unset or empty, it has no value here ([`PlaceholderError::NoValue`])
//! - an unknown name is [`PlaceholderError::UnknownRoot`]; a known one with no
//!   value here (`$(macrospace)` outside a macrospace) is
//!   [`PlaceholderError::NoValue`], which a config line may tolerate
//!   (`undefined = "ok"`) and a tool path may not
//! - a root's value has no trailing `/`; what follows the `)` is kept as written
//!
//! Not re-exported from the crate root: name these as `roots::...`.

use std::collections::BTreeMap;

use crate::locations::{self, MICROSPACE_ENV_VAR};
use crate::pyfmt::repr_str;

/// a malformed or undefined placeholder. a leaf type, so each caller reports it
/// against its own config file (the leaf does not know which file a value came from).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceholderError {
    /// a '$', parenthesis or brace matching no production of the placeholder grammar
    Syntax(String),
    /// a well-formed ${NAME} with no value in the expansion environment (or
    /// a `$(user...)` root with no HOME)
    Undefined(String),
    /// a `$(name)` that is no root of the suite
    UnknownRoot(String),
    /// a known root with no value here: `$(macrospace)` outside a macrospace
    NoValue(String),
}

impl std::fmt::Display for PlaceholderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlaceholderError::Syntax(m) | PlaceholderError::Undefined(m) | PlaceholderError::UnknownRoot(m)
            | PlaceholderError::NoValue(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for PlaceholderError {}

/// (since v8.20.0) is `name` a role's folder name (`roles/<role>/`): ASCII letters, digits, `-` and `_`,
/// starting with a letter or digit, at most 64 long; so it never adds a segment or climbs out of `roles/`
pub fn is_role_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && name.len() <= 64
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// every root name, as the design lists them
pub const ROOT_NAMES: [&str; 12] = ["user", "home", "user-config", "user-state", "user-cache", "macrospace", "macrospace-config",
                                    "microspace", "microspace-config", "microspace-tmp", "microagent-config", "tmp"];

/// the roots as one expansion sees them: each value without a trailing `/`
/// (but `microspace`, as frozen); None is no value here (no `HOME`, no
/// macrospace)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roots {
    pub home: Option<String>,
    pub user_config: Option<String>,
    pub user_state: Option<String>,
    pub user_cache: Option<String>,
    pub macrospace: Option<String>,
    pub microspace: String,
    pub microspace_config: String,
    /// the agent's own temporary folder (`MICA_AGENT_TMP`, else its old name
    /// `MICA_CONVERSATION_TMP`), which `$(tmp)` and `$(microspace-tmp)` then name;
    /// None: the microspace's `tmp/`. The field keeps its name from before the rename
    pub conversation_tmp: Option<String>,
    /// (since v7.0.0) the microspace's `tmp/` from `MICA_MICROSPACE_TMP`, which `$(microspace-tmp)` names;
    /// None: `<microspace>/tmp`
    pub microspace_tmp: Option<String>,
    /// (since v7.0.0) the agent's own package, `MICA_MICROAGENT_CONFIG`, which `$(microagent-config)` names;
    /// None: no value here
    pub microagent_config: Option<String>,
}

fn non_empty<'a>(env: &'a BTreeMap<String, String>, key: &str) -> Option<&'a str> {
    env.get(key).map(String::as_str).filter(|v| !v.is_empty())
}

fn trimmed(path: &str) -> Option<String> {
    Some(path.trim_end_matches('/').to_string()).filter(|p| !p.is_empty())
}

impl Roots {
    /// the roots against `env`, as `~/` and `${NAME}` expand: `HOME` and the
    /// `XDG_*_HOME` bases from it, the microspace from its
    /// `MICA_MICROSPACE_ROOT` (else the frozen root, which must be frozen)
    pub fn from_env(env: &BTreeMap<String, String>) -> Roots {
        let home = non_empty(env, "HOME").and_then(trimmed);
        let user_dir = |var: &str, fallback: &str| {
            let base = match non_empty(env, var) {
                Some(base) => trimmed(base).unwrap_or_default(),
                None => format!("{}/{fallback}", home.as_ref()?),
            };
            Some(format!("{base}/{}", locations::APP_DIR))
        };
        let (microspace, microspace_config) = match env.get(MICROSPACE_ENV_VAR) {
            // the caller's root wins (tests, an inherited pin): detect against it
            Some(root) => (root.clone(), locations::find_microspace_dotdir(root)),
            None => (locations::microspace_root(), locations::microspace_dotdir()),
        };
        let macrospace = locations::macrospace_of(&microspace).map(|m| m.to_string_lossy().into_owned());
        Roots {
            user_config: user_dir("XDG_CONFIG_HOME", ".config"),
            user_state: user_dir("XDG_STATE_HOME", ".local/state"),
            user_cache: user_dir("XDG_CACHE_HOME", ".cache"),
            home,
            macrospace,
            microspace_config: microspace_config.to_string_lossy().trim_end_matches('/').to_string(),
            microspace,
            conversation_tmp: locations::agent_tmp_from(env).map(|p| trimmed(&p).unwrap_or_else(|| "/".into())),
            microspace_tmp: non_empty(env, locations::MICROSPACE_TMP_ENV_VAR).map(|p| trimmed(p).unwrap_or_else(|| "/".into())),
            microagent_config: non_empty(env, locations::MICROAGENT_CONFIG_ENV_VAR).map(|p| trimmed(p).unwrap_or_else(|| "/".into())),
        }
    }

    /// the roots of this process: its environment and the frozen microspace root
    pub fn current() -> Roots {
        let mut env: BTreeMap<String, String> = std::env::vars().collect();
        env.remove(MICROSPACE_ENV_VAR); // the frozen value, never an inherited one
        if non_empty(&env, "HOME").is_none() {
            env.insert("HOME".into(), locations::home_dir().to_string_lossy().into_owned());
        }
        Roots::from_env(&env)
    }

    /// the microspace without a trailing `/` (empty for the root folder)
    fn microspace_base(&self) -> &str {
        self.microspace.trim_end_matches('/')
    }

    fn default_tmp(&self) -> String {
        format!("{}/{}", self.microspace_base(), locations::TMP_DIR)
    }

    /// one root's value, without a trailing `/` (the root folder is `/`)
    pub fn value(&self, name: &str) -> Result<String, PlaceholderError> {
        let needs_home = || PlaceholderError::Undefined(format!("$({name}) needs HOME, which is unset or empty (or '/')"));
        match name {
            "user" | "home" => self.home.clone().ok_or_else(needs_home),
            "user-config" => self.user_config.clone().ok_or_else(needs_home),
            "user-state" => self.user_state.clone().ok_or_else(needs_home),
            "user-cache" => self.user_cache.clone().ok_or_else(needs_home),
            "macrospace" => self.macrospace.clone().ok_or_else(|| no_macrospace(name)),
            "macrospace-config" => {
                self.macrospace.as_ref().map(|m| format!("{m}/{}", locations::MACROSPACE_DOTDIR)).ok_or_else(|| no_macrospace(name))
            }
            "microspace" => Ok(trimmed(&self.microspace).unwrap_or_else(|| "/".into())),
            "microspace-config" => Ok(self.microspace_config.clone()),
            "microspace-tmp" => Ok(self.microspace_tmp.clone().unwrap_or_else(|| self.default_tmp())),
            "tmp" => Ok(self.conversation_tmp.clone().unwrap_or_else(|| self.default_tmp())),
            "microagent-config" => self.microagent_config.clone().ok_or_else(|| PlaceholderError::NoValue(format!(
                "$({name}) has no value here: it is the agent's own package, set by the harness ({})", locations::MICROAGENT_CONFIG_ENV_VAR))),
            _ => Err(unknown_root(name)),
        }
    }
}

fn no_macrospace(name: &str) -> PlaceholderError {
    PlaceholderError::NoValue(format!(
        "$({name}) has no value here: the microspace is in no macrospace (no folder above it has {}/)", locations::MACROSPACE_DOTDIR))
}

/// an unknown `$(name)`, with the nearest known one and the list
pub fn unknown_root(name: &str) -> PlaceholderError {
    let hint = crate::hints::nearest(name, ROOT_NAMES).map(|k| format!(" (did you mean $({k})?)")).unwrap_or_default();
    let all: Vec<String> = ROOT_NAMES.iter().map(|n| format!("$({n})")).collect();
    PlaceholderError::UnknownRoot(format!("unknown root $({name}){hint} --- the roots are {}", all.join(", ")))
}

/// the `$(name)` at the start of `text`: (name, the rest after the `)`)
pub fn split_root(text: &str) -> Result<Option<(&str, &str)>, PlaceholderError> {
    let Some(rest) = text.strip_prefix("$(") else { return Ok(None) };
    let Some(close) = rest.find(')') else {
        return Err(PlaceholderError::Syntax(format!("unterminated '$(' in {} --- expected $(name)", repr_str(text))));
    };
    let name = &rest[..close];
    if name.is_empty() || name.chars().any(|c| "$(){}/".contains(c)) {
        return Err(PlaceholderError::Syntax(format!(
            "invalid root name {} in {} --- expected $(name), a name such as microspace-config", repr_str(name), repr_str(text))));
    }
    Ok(Some((name, &rest[close + 1..])))
}

/// an agent's tool path with its leading root expanded: `$(name)`, `$/` or
/// `~/` (a bare `$(name)`, `$` or `~` too); any other path is returned as
/// written, a `$` in a file name included. An unknown name, or a root
/// with no value here is an error for this call alone
pub fn expand_tool_path(path: &str) -> Result<String, PlaceholderError> {
    expand_leading_root(path, &Roots::current())
}

/// [`expand_tool_path`] against given roots
pub fn expand_leading_root(path: &str, roots: &Roots) -> Result<String, PlaceholderError> {
    if let Some((name, rest)) = split_root(path)? {
        if !rest.is_empty() && !rest.starts_with('/') {
            return Err(PlaceholderError::Syntax(format!("a root stands alone before '/': {}", repr_str(path))));
        }
        return Ok(format!("{}{rest}", roots.value(name)?));
    }
    let short = |rest: &str, value: Result<String, PlaceholderError>| value.map(|v| format!("{v}{rest}"));
    match path {
        "$" => roots.value("microspace"),
        "~" => roots.value("user"),
        _ if path.starts_with("$/") => short(&path[1..], Ok(roots.microspace_base().to_string())),
        _ if path.starts_with("~/") => short(&path[1..], roots.value("user")),
        _ => Ok(path.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn roots() -> Roots {
        Roots::from_env(&env(&[("HOME", "/h/"), (MICROSPACE_ENV_VAR, "/nowhere/ms")]))
    }

    #[test]
    fn a_role_name_is_a_folder_name() {
        for good in ["engineer", "design-reviewer", "leadarch", "a", "0x", "a_b-c", &"a".repeat(64)] {
            assert!(is_role_name(good), "{good}");
        }
        for bad in ["", ".", "..", "../x", "a/b", "a b", "-x", "_x", "a.b", "a\0b", "é", &"a".repeat(65)] {
            assert!(!is_role_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn every_name_has_its_value_from_the_env() {
        let r = roots();
        let anonymous = locations::anonymous_state_dir("/nowhere/ms").to_string_lossy().into_owned();
        let expect = [("user", Ok("/h".to_string())), ("home", Ok("/h".into())), ("user-config", Ok("/h/.config/fx-agents".into())),
                      ("user-state", Ok("/h/.local/state/fx-agents".into())), ("user-cache", Ok("/h/.cache/fx-agents".into())),
                      ("microspace", Ok("/nowhere/ms".into())), ("microspace-config", Ok(anonymous)),
                      ("microspace-tmp", Ok("/nowhere/ms/tmp".into())), ("tmp", Ok("/nowhere/ms/tmp".into()))];
        assert!(matches!(r.value("microagent-config"), Err(PlaceholderError::NoValue(m)) if m.contains("MICA_MICROAGENT_CONFIG")));
        for (name, value) in expect {
            assert_eq!(r.value(name), value, "{name}");
        }
        for name in ["macrospace", "macrospace-config"] {
            assert!(matches!(r.value(name), Err(PlaceholderError::NoValue(m)) if m.contains("in no macrospace")), "{name}");
        }
        // the XDG bases move the user dirs; no HOME is an error, not a missing value
        let x = Roots::from_env(&env(&[("XDG_CONFIG_HOME", "/x/"), ("XDG_STATE_HOME", ""), (MICROSPACE_ENV_VAR, "/ms")]));
        assert_eq!(x.value("user-config").unwrap(), "/x/fx-agents");
        for name in ["user", "user-state", "user-cache"] {
            assert!(matches!(x.value(name), Err(PlaceholderError::Undefined(m)) if m.contains("needs HOME")), "{name}");
        }
        assert_eq!(ROOT_NAMES.len(), ROOT_NAMES.iter().filter(|n| !matches!(r.value(n), Err(PlaceholderError::UnknownRoot(_)))).count());
    }

    #[test]
    fn the_conversation_tmp_env_moves_the_agents_tmp_root_alone() {
        let with = |value: Option<&str>| {
            let mut pairs = vec![("HOME", "/h"), (MICROSPACE_ENV_VAR, "/nowhere/ms")];
            pairs.extend(value.map(|v| (locations::CONVERSATION_TMP_ENV_VAR, v)));
            Roots::from_env(&env(&pairs))
        };
        // set: a full path from the harness, a trailing '/' dropped, for both names and for a tool path
        let set = with(Some("/nowhere/ms/tmp/20261116-abc/"));
        assert_eq!(set.value("tmp").unwrap(), "/nowhere/ms/tmp/20261116-abc");
        assert_eq!(set.value("microspace-tmp").unwrap(), "/nowhere/ms/tmp", "the microspace's tmp stays the microspace's");
        assert_eq!(expand_leading_root("$(tmp)/x.txt", &set).unwrap(), "/nowhere/ms/tmp/20261116-abc/x.txt");
        assert_eq!(expand_leading_root("$(microspace-tmp)/agent-id-claims/x", &set).unwrap(), "/nowhere/ms/tmp/agent-id-claims/x");
        assert_eq!(set.value("microspace").unwrap(), "/nowhere/ms");
        // empty or unset: the microspace's tmp/, as before
        for unset in [with(Some("")), with(None)] {
            assert_eq!(unset.conversation_tmp, None);
            assert_eq!(unset.value("tmp").unwrap(), "/nowhere/ms/tmp");
            assert_eq!(unset.value("microspace-tmp").unwrap(), "/nowhere/ms/tmp");
        }
        assert_eq!(with(Some("/")).value("tmp").unwrap(), "/");
    }

    #[test]
    fn the_agent_tmp_env_wins_over_the_old_name() {
        let with = |pairs: &[(&str, &str)]| {
            let mut all = vec![("HOME", "/h"), (MICROSPACE_ENV_VAR, "/nowhere/ms")];
            all.extend_from_slice(pairs);
            Roots::from_env(&env(&all))
        };
        let new = with(&[(locations::AGENT_TMP_ENV_VAR, "/nowhere/ms/tmp/new")]);
        assert_eq!(new.value("tmp").unwrap(), "/nowhere/ms/tmp/new", "the new name alone");
        let both = with(&[(locations::AGENT_TMP_ENV_VAR, "/nowhere/ms/tmp/new"), (locations::CONVERSATION_TMP_ENV_VAR, "/nowhere/ms/tmp/old")]);
        assert_eq!(both.value("tmp").unwrap(), "/nowhere/ms/tmp/new", "both: the new name wins");
        let empty_new = with(&[(locations::AGENT_TMP_ENV_VAR, ""), (locations::CONVERSATION_TMP_ENV_VAR, "/nowhere/ms/tmp/old")]);
        assert_eq!(empty_new.value("tmp").unwrap(), "/nowhere/ms/tmp/old", "an empty new one is unset");
    }

    #[test]
    fn the_microspace_tmp_and_the_agents_package_come_from_their_env_vars() {
        let with = |pairs: &[(&str, &str)]| {
            let mut all = vec![("HOME", "/h"), (MICROSPACE_ENV_VAR, "/nowhere/ms")];
            all.extend_from_slice(pairs);
            Roots::from_env(&env(&all))
        };
        let set = with(&[(locations::MICROSPACE_TMP_ENV_VAR, "/elsewhere/tmp/"), (locations::MICROAGENT_CONFIG_ENV_VAR, "/nowhere/ms/docs/x.md.agent/"),
                         (locations::AGENT_TMP_ENV_VAR, "/nowhere/ms/tmp/a")]);
        assert_eq!(set.value("microspace-tmp").unwrap(), "/elsewhere/tmp");
        assert_eq!(set.value("tmp").unwrap(), "/nowhere/ms/tmp/a");
        assert_eq!(expand_leading_root("$(microagent-config)/agent.json", &set).unwrap(), "/nowhere/ms/docs/x.md.agent/agent.json");
        // empty is unset
        let empty = with(&[(locations::MICROSPACE_TMP_ENV_VAR, ""), (locations::MICROAGENT_CONFIG_ENV_VAR, "")]);
        assert_eq!(empty.value("microspace-tmp").unwrap(), "/nowhere/ms/tmp");
        assert!(matches!(empty.value("microagent-config"), Err(PlaceholderError::NoValue(_))));
    }

    #[test]
    fn a_macrospace_above_gives_both_macrospace_roots() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(base.join(".macrospace")).unwrap();
        std::fs::create_dir_all(base.join("group/ms/.microspace")).unwrap();
        let ms = base.join("group/ms").to_string_lossy().into_owned();
        let r = Roots::from_env(&env(&[(MICROSPACE_ENV_VAR, &ms)]));
        let b = base.to_string_lossy();
        assert_eq!(r.value("macrospace").unwrap(), b);
        assert_eq!(r.value("macrospace-config").unwrap(), format!("{b}/.macrospace"));
        assert_eq!(r.value("microspace-config").unwrap(), format!("{ms}/.microspace"));
    }

    #[test]
    fn an_unknown_name_is_named_with_a_hint() {
        let e = roots().value("user-confg").unwrap_err();
        assert!(matches!(&e, PlaceholderError::UnknownRoot(_)));
        assert!(e.to_string().starts_with("unknown root $(user-confg) (did you mean $(user-config)?) --- the roots are $(user), "), "{e}");
        assert!(!roots().value("nosuchroot").unwrap_err().to_string().contains("did you mean"));
    }

    #[test]
    fn a_tool_path_expands_its_leading_root_alone() {
        let r = roots();
        let ok = |p: &str| expand_leading_root(p, &r).unwrap();
        assert_eq!(ok("$(tmp)/x.txt"), "/nowhere/ms/tmp/x.txt");
        assert_eq!(ok("$(user-config)"), "/h/.config/fx-agents");
        assert_eq!(ok("$/docs/a.md"), "/nowhere/ms/docs/a.md");
        assert_eq!(ok("$"), "/nowhere/ms");
        assert_eq!(ok("~/x"), "/h/x");
        assert_eq!(ok("~"), "/h");
        // anything else is a path as written, a $ in a file name included
        for p in ["docs/a.md", "/abs/p", "a$b", "costs-$5.txt", "~user/x", "$x"] {
            assert_eq!(ok(p), p);
        }
        let err = |p: &str| expand_leading_root(p, &r).unwrap_err();
        assert!(matches!(err("$(macrospace)/docs/x.md"), PlaceholderError::NoValue(_)));
        assert!(matches!(err("$(nosuchroot)/x"), PlaceholderError::UnknownRoot(_)));
        assert!(matches!(err("$(tmp"), PlaceholderError::Syntax(m) if m.contains("unterminated")));
        assert!(matches!(err("$()/x"), PlaceholderError::Syntax(m) if m.contains("invalid root name")));
        assert!(matches!(err("$(tmp)x"), PlaceholderError::Syntax(m) if m.contains("stands alone")));
    }

    #[test]
    fn the_current_roots_use_the_frozen_root_never_an_inherited_pin() {
        // "/", as the other unit tests freeze it, so a parallel test sees no change
        locations::freeze_microspace(Some("/"));
        let current = Roots::current();
        assert!(current.home.is_some());
        assert_eq!(current.value("microspace").unwrap(), "/");
        // a run inside an agent inherits MICA_AGENT_TMP and MICA_CONVERSATION_TMP, and then $(tmp) is that
        if std::env::var_os(locations::CONVERSATION_TMP_ENV_VAR).is_none() && std::env::var_os(locations::AGENT_TMP_ENV_VAR).is_none() {
            assert_eq!(current.value("tmp").unwrap(), "/tmp");
        }
        assert_eq!(expand_tool_path("$/x").unwrap(), "/x");
        assert_eq!(expand_tool_path("$").unwrap(), "/");
        assert!(expand_tool_path("$(user-config)/x").unwrap().ends_with("fx-agents/x"));
    }
}

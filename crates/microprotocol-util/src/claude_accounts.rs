//! The Claude Code accounts the suite knows (docs/claude-accounts.md): one
//! definition for micl, MICA and maha.
//!
//! - **An account is a config directory:** `default` is `~/.claude`; another is
//!   `~/.claude-<name>/`, with `projects` linked to `~/.claude/projects`.
//! - **The record:** `$(user-state)/claude-accounts.json`, written only by the
//!   account commands; it holds each account's name, directory and email and
//!   which one is active, and never a token.
//! - **No file** means one account, `default`, active.
//! - **Readers and writers differ:** a reader (micl, MICA, maha) takes
//!   [`read`], which reads a missing or damaged file as the default record; a
//!   writer (the account commands) takes [`try_read_from`] and refuses on an
//!   `Err`, so a damaged file is never overwritten with `default` and the new
//!   account alone.
//! - **Names and paths come from here:** [`is_valid_name`], [`dir_for`] and
//!   [`usage_file_for`], [`spend_file_for`] and [`spend_lock_file_for`], so no
//!   repo builds a path from an unchecked name.
//! - **Unknown keys are kept** (`extra`), so a program older than a key does
//!   not lose it by rewriting the file.
//! - **The keychain service** of a directory is a name, not a secret: the name
//!   is derived here so that every program reads the same entry.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::locations::{home_dir, state_dir};

/// the name of the account `~/.claude` is
pub const DEFAULT_ACCOUNT: &str = "default";

/// what the account `default` is shown as
pub const DEFAULT_SHOWN: &str = "anthropic1";

/// the names that mean the default account: `anthropic1` (shown), `anthropic` and `default`
const RESERVED: [&str; 3] = ["anthropic1", "anthropic", "default"];

/// the stored name for `name`: `default` for `anthropic1`, `anthropic` or `default`, any other name as itself
pub fn stored(name: &str) -> &str {
    if is_reserved(name) {
        DEFAULT_ACCOUNT
    } else {
        name
    }
}

/// whether `name` is reserved for the default account (`anthropic1`, `anthropic`, `default`), so no other account may take it
pub fn is_reserved(name: &str) -> bool {
    RESERVED.contains(&name)
}

/// the name to show for the stored account `name`: `anthropic1` for `default`, any other name as itself
pub fn shown(name: &str) -> &str {
    if name == DEFAULT_ACCOUNT {
        DEFAULT_SHOWN
    } else {
        name
    }
}

/// the file name under `$(user-state)/`
pub const FILE_NAME: &str = "claude-accounts.json";

/// the keychain service of `~/.claude`
pub const KEYCHAIN_SERVICE_BASE: &str = "Claude Code-credentials";

/// one account: where its config directory is, and who it is
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Account {
    /// the account's config directory (`CLAUDE_CONFIG_DIR`)
    pub dir: String,
    /// the account's email, from `claude auth status`; absent until known
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// keys this build does not know, kept when the record is rewritten
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// the whole record of `claude-accounts.json`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Accounts {
    /// the name of the active account
    pub active: String,
    /// every account, by name
    #[serde(default)]
    pub accounts: BTreeMap<String, Account>,
    /// (since v6.22.0) when the account command last set the active account, epoch seconds, even
    /// when it was already active: a re-run is "check again now". Absent until a command writes
    /// it; an older reader keeps it in `extra`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switched_at: Option<i64>,
    /// keys this build does not know, kept when the record is rewritten
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Accounts {
    /// the record there is with no file: `default` alone, active
    fn default() -> Self {
        Accounts::single_default(&home_dir())
    }
}

impl Accounts {
    /// `default` alone, active, with its directory under `home`
    pub fn single_default(home: &Path) -> Accounts {
        let mut accounts = BTreeMap::new();
        accounts.insert(DEFAULT_ACCOUNT.to_string(), Account { dir: default_dir(home).to_string_lossy().into_owned(), ..Account::default() });
        Accounts { active: DEFAULT_ACCOUNT.to_string(), accounts, switched_at: None, extra: Map::new() }
    }

    /// the config directory of the account `name`, if it is recorded
    pub fn dir_of(&self, name: &str) -> Option<PathBuf> {
        self.accounts.get(name).map(|a| PathBuf::from(&a.dir))
    }

    /// the active account's config directory: the recorded one, else
    /// `~/.claude` (a record whose `active` names no account is read as the
    /// default, never an error)
    pub fn active_dir_in(&self, home: &Path) -> PathBuf {
        self.dir_of(&self.active).unwrap_or_else(|| default_dir(home))
    }
}

/// `~/.claude`, under `home`
pub fn default_dir(home: &Path) -> PathBuf {
    home.join(".claude")
}

/// whether `name` can be an account's name: 1 to 32 characters of lower-case
/// letters, digits and `-`, starting with a letter or digit. `default` is
/// valid (it is an account); a new account is checked with [`is_valid_new_name`]
pub fn is_valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    first_ok && name.len() <= 32 && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// whether `name` can name a NEW account: valid, and not `default`
pub fn is_valid_new_name(name: &str) -> bool {
    name != DEFAULT_ACCOUNT && is_valid_name(name)
}

/// the config directory the account `name` has under `home`: `~/.claude` for
/// `default`, else `~/.claude-<name>/`; None for an invalid name
pub fn dir_for(home: &Path, name: &str) -> Option<PathBuf> {
    if !is_valid_name(name) {
        return None;
    }
    Some(if name == DEFAULT_ACCOUNT { default_dir(home) } else { home.join(format!(".claude-{name}")) })
}

/// the file in `state` (`$(user-state)/`) that holds the usage figures of the
/// account `name` when it is not the active one: `usage-limits-<name>.json`;
/// None for an invalid name. (The active account's figures are in
/// `usage-limits.json`.)
pub fn usage_file_for(state: &Path, name: &str) -> Option<PathBuf> {
    is_valid_name(name).then(|| state.join(format!("usage-limits-{name}.json")))
}

/// the file in `state` that holds the extra-usage spend of the account `name`
/// (since v6.13.0): `usage-spend.json` for `default`, else
/// `usage-spend-<name>.json`; None for an invalid name. One rule for the
/// claude core's login (which writes it) and `fx-microharness --usage` (which
/// reads the active account's)
pub fn spend_file_for(state: &Path, name: &str) -> Option<PathBuf> {
    is_valid_name(name).then(|| {
        if name == DEFAULT_ACCOUNT {
            state.join("usage-spend.json")
        } else {
            state.join(format!("usage-spend-{name}.json"))
        }
    })
}

/// the lock file beside [`spend_file_for`]'s file (since v6.13.0):
/// `usage-spend.lock` for `default`, else `usage-spend-<name>.lock`; None for
/// an invalid name
pub fn spend_lock_file_for(state: &Path, name: &str) -> Option<PathBuf> {
    spend_file_for(state, name).map(|file| file.with_extension("lock"))
}

/// where the record is: `$(user-state)/claude-accounts.json`
pub fn path() -> PathBuf {
    state_dir().join(FILE_NAME)
}

/// the record at `file`, strictly, for a WRITER: `Ok(None)` when there is no
/// file, `Ok(Some)` when it parses, `Err` (a sentence) when it can't be read,
/// does not parse or has no account. A writer refuses on `Err` and never
/// writes over the file
pub fn try_read_from(file: &Path) -> Result<Option<Accounts>, String> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    let accounts: Accounts = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    if accounts.accounts.is_empty() {
        return Err(format!("{}: no account in it", file.display()));
    }
    Ok(Some(accounts))
}

/// the record at `file`, leniently, for a READER: the default record when it
/// is missing, empty or damaged (a damaged file must not stop an agent), the
/// parsed one otherwise. A writer uses [`try_read_from`]
pub fn read_from(file: &Path, home: &Path) -> Accounts {
    try_read_from(file).ok().flatten().unwrap_or_else(|| Accounts::single_default(home))
}

/// the record in `$(user-state)/`: see [`read_from`]
pub fn read() -> Accounts {
    read_from(&path(), &home_dir())
}

/// the active account's config directory
pub fn active_dir() -> PathBuf {
    let home = home_dir();
    read_from(&path(), &home).active_dir_in(&home)
}

/// the value for `CLAUDE_CONFIG_DIR` when a core runs the active account:
/// None for `default` (the variable is left unset, as for Claude Code alone),
/// else the recorded directory
pub fn config_dir_env() -> Option<PathBuf> {
    config_dir_env_in(&path(), &home_dir())
}

/// [`config_dir_env`] for the account file `file` and the home `home`
pub fn config_dir_env_in(file: &Path, home: &Path) -> Option<PathBuf> {
    let dir = read_from(file, home).active_dir_in(home);
    (dir != default_dir(home)).then_some(dir)
}

/// the keychain service holding the credentials of the config directory `dir`
/// (a caller passes the recorded `dir` verbatim, the string a core puts in
/// `CLAUDE_CONFIG_DIR`: nothing is trimmed, expanded or canonicalized here, so
/// `/h/.claude-work/` and `/h/.claude-work` name different services):
/// `Claude Code-credentials` for `~/.claude`, else that name with `-` and the
/// first 8 hex digits of the SHA-256 of the directory path
pub fn keychain_service(dir: &Path) -> String {
    keychain_service_in(dir, &home_dir())
}

/// [`keychain_service`] with the home directory given
pub fn keychain_service_in(dir: &Path, home: &Path) -> String {
    // compared as strings: `Path` equality would also take `/h/.claude/` for the default
    if dir.as_os_str() == default_dir(home).as_os_str() {
        return KEYCHAIN_SERVICE_BASE.to_string();
    }
    let digest = Sha256::digest(dir.to_string_lossy().as_bytes());
    let hex: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
    format!("{KEYCHAIN_SERVICE_BASE}-{hex}")
}

/// the fallback credentials file of a config directory, used when the keychain
/// has no entry
pub fn credentials_file(dir: &Path) -> PathBuf {
    dir.join(".credentials.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_account_is_shown_as_anthropic1_and_any_other_as_itself() {
        assert_eq!(shown(DEFAULT_ACCOUNT), "anthropic1");
        assert_eq!(shown("default"), "anthropic1");
        assert_eq!(shown("work"), "work");
        assert_eq!(shown(""), "");
    }

    #[test]
    fn stored_maps_the_three_aliases_to_default() {
        for n in ["anthropic1", "anthropic", "default"] {
            assert_eq!(stored(n), "default");
            assert!(is_reserved(n));
        }
        for n in ["work", "", "anthropic2", "Anthropic"] {
            assert_eq!(stored(n), n);
            assert!(!is_reserved(n));
        }
    }

    #[test]
    fn no_file_is_one_default_account_active() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Path::new("/home/x");
        let a = read_from(&tmp.path().join(FILE_NAME), home);
        assert_eq!(a.active, "default");
        assert_eq!(a.accounts.len(), 1);
        assert_eq!(a.active_dir_in(home), PathBuf::from("/home/x/.claude"));
    }

    #[test]
    fn a_recorded_active_account_gives_its_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join(FILE_NAME);
        std::fs::write(
            &file,
            r#"{"active":"work","accounts":{"default":{"dir":"/h/.claude","email":"a@x"},"work":{"dir":"/h/.claude-work","email":"w@x"}}}"#,
        )
        .unwrap();
        let a = read_from(&file, Path::new("/h"));
        assert_eq!(a.active, "work");
        assert_eq!(a.active_dir_in(Path::new("/h")), PathBuf::from("/h/.claude-work"));
        assert_eq!(a.accounts["work"].email.as_deref(), Some("w@x"));
    }

    #[test]
    fn switched_at_is_typed_left_out_when_absent_and_kept_by_an_older_reader() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join(FILE_NAME);
        let line = r#"{"active":"work","accounts":{"work":{"dir":"/h/.claude-work"}},"switched_at":1796072400}"#;
        std::fs::write(&file, line).unwrap();
        let a = read_from(&file, Path::new("/h"));
        assert_eq!((a.switched_at, a.extra.get("switched_at")), (Some(1796072400), None));
        assert_eq!(serde_json::to_string(&a).unwrap(), line);
        // an old record has none, and writes none
        let old: Accounts = serde_json::from_str(r#"{"active":"work","accounts":{}}"#).unwrap();
        assert_eq!(old.switched_at, None);
        assert_eq!(serde_json::to_string(&old).unwrap(), r#"{"active":"work","accounts":{}}"#);
        // a reader of 6.21.0 had no such field: it keeps the key in `extra` and writes it back
        #[derive(Serialize, Deserialize)]
        struct Accounts621 {
            active: String,
            #[serde(default)]
            accounts: BTreeMap<String, Account>,
            #[serde(flatten)]
            extra: Map<String, Value>,
        }
        let older: Accounts621 = serde_json::from_str(line).unwrap();
        assert_eq!(older.extra["switched_at"], 1796072400);
        assert_eq!(serde_json::to_string(&older).unwrap(), line);
    }

    #[test]
    fn an_active_name_with_no_account_reads_as_default() {
        let a = Accounts { active: "gone".into(), accounts: BTreeMap::new(), switched_at: None, extra: Map::new() };
        assert_eq!(a.active_dir_in(Path::new("/h")), PathBuf::from("/h/.claude"));
    }

    #[test]
    fn a_damaged_file_reads_as_default() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join(FILE_NAME);
        std::fs::write(&file, "{not json").unwrap();
        assert_eq!(read_from(&file, Path::new("/h")), Accounts::single_default(Path::new("/h")));
    }

    #[test]
    fn the_record_round_trips_and_holds_no_token() {
        let a = Accounts::single_default(Path::new("/h"));
        let text = serde_json::to_string(&a).unwrap();
        assert_eq!(text, r#"{"active":"default","accounts":{"default":{"dir":"/h/.claude"}}}"#);
        assert_eq!(serde_json::from_str::<Accounts>(&text).unwrap(), a);
    }

    #[test]
    fn the_keychain_service_of_the_default_dir_is_the_base_name() {
        assert_eq!(keychain_service_in(Path::new("/h/.claude"), Path::new("/h")), "Claude Code-credentials");
    }

    #[test]
    fn the_keychain_service_of_another_dir_has_eight_hex_digits_of_its_path_hash() {
        let s = keychain_service_in(Path::new("/h/.claude-work"), Path::new("/h"));
        let expected: String = Sha256::digest(b"/h/.claude-work").iter().take(4).map(|b| format!("{b:02x}")).collect();
        assert_eq!(s, format!("Claude Code-credentials-{expected}"));
        let suffix = s.strip_prefix("Claude Code-credentials-").unwrap();
        assert_eq!(suffix.len(), 8);
        assert!(suffix.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert_ne!(s, keychain_service_in(Path::new("/h/.claude-play"), Path::new("/h")));
    }

    #[test]
    fn a_writer_reads_strictly_a_missing_file_is_none_and_a_damaged_one_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join(FILE_NAME);
        assert_eq!(try_read_from(&file), Ok(None));
        std::fs::write(&file, "{not json").unwrap();
        assert!(try_read_from(&file).unwrap_err().contains(FILE_NAME));
        std::fs::write(&file, "").unwrap();
        assert!(try_read_from(&file).is_err());
        std::fs::write(&file, r#"{"active":"default","accounts":{}}"#).unwrap();
        assert!(try_read_from(&file).unwrap_err().contains("no account"));
        // a directory where the file should be is an error too, not "missing"
        let dir_as_file = tmp.path().join("d");
        std::fs::create_dir(&dir_as_file).unwrap();
        assert!(try_read_from(&dir_as_file).is_err());
        std::fs::write(&file, r#"{"active":"default","accounts":{"default":{"dir":"/h/.claude"}}}"#).unwrap();
        assert_eq!(try_read_from(&file).unwrap().unwrap().active, "default");
    }

    #[test]
    fn names_are_checked_in_one_place() {
        for ok in ["default", "work", "a", "w-2", "0x", &"a".repeat(32)] {
            assert!(is_valid_name(ok), "{ok}");
        }
        for bad in ["", "../x", "a/b", "Work", "-a", "a b", "a.b", "a_b", ".", "..", "é", &"a".repeat(33)] {
            assert!(!is_valid_name(bad), "{bad}");
            assert!(dir_for(Path::new("/h"), bad).is_none(), "{bad}");
            assert!(usage_file_for(Path::new("/s"), bad).is_none(), "{bad}");
            assert!(spend_file_for(Path::new("/s"), bad).is_none(), "{bad}");
            assert!(spend_lock_file_for(Path::new("/s"), bad).is_none(), "{bad}");
        }
        assert!(is_valid_new_name("work") && !is_valid_new_name("default"));
    }

    #[test]
    fn paths_are_built_here() {
        let home = Path::new("/h");
        assert_eq!(dir_for(home, "default"), Some(PathBuf::from("/h/.claude")));
        assert_eq!(dir_for(home, "work"), Some(PathBuf::from("/h/.claude-work")));
        assert_eq!(usage_file_for(Path::new("/s"), "work"), Some(PathBuf::from("/s/usage-limits-work.json")));
    }

    #[test]
    fn the_spend_file_and_its_lock_have_one_name_each() {
        let state = Path::new("/s");
        assert_eq!(spend_file_for(state, "default"), Some(PathBuf::from("/s/usage-spend.json")));
        assert_eq!(spend_file_for(state, "work"), Some(PathBuf::from("/s/usage-spend-work.json")));
        assert_eq!(spend_lock_file_for(state, "default"), Some(PathBuf::from("/s/usage-spend.lock")));
        assert_eq!(spend_lock_file_for(state, "work"), Some(PathBuf::from("/s/usage-spend-work.lock")));
        assert_eq!(spend_file_for(state, "w-2"), Some(PathBuf::from("/s/usage-spend-w-2.json")));
    }

    #[test]
    fn the_default_account_leaves_the_config_dir_variable_unset() {
        let home = Path::new("/h");
        let default = Accounts::single_default(home);
        assert_eq!(default.active_dir_in(home), default_dir(home));
        let mut work = default.clone();
        work.active = "work".into();
        work.accounts.insert("work".into(), Account { dir: "/h/.claude-work".into(), ..Account::default() });
        assert_ne!(work.active_dir_in(home), default_dir(home));
        // and the function a core calls, on a file
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join(FILE_NAME);
        assert_eq!(config_dir_env_in(&file, home), None, "no file: the default account");
        std::fs::write(&file, serde_json::to_string(&default).unwrap()).unwrap();
        assert_eq!(config_dir_env_in(&file, home), None, "the default account is active");
        std::fs::write(&file, serde_json::to_string(&work).unwrap()).unwrap();
        assert_eq!(config_dir_env_in(&file, home), Some(PathBuf::from("/h/.claude-work")));
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(config_dir_env_in(&file, home), None, "a damaged file reads as the default account");
    }

    #[test]
    fn keys_this_build_does_not_know_survive_a_rewrite() {
        let text = r#"{"active":"work","accounts":{"work":{"dir":"/h/.claude-work","email":"w@x","plan":"max"}},"version":2}"#;
        let a: Accounts = serde_json::from_str(text).unwrap();
        assert_eq!(a.extra["version"], 2);
        assert_eq!(a.accounts["work"].extra["plan"], "max");
        let back: Value = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
        assert_eq!(back, serde_json::from_str::<Value>(text).unwrap());
    }

    #[test]
    fn the_keychain_service_hashes_the_dir_string_as_given() {
        let home = Path::new("/h");
        assert_ne!(keychain_service_in(Path::new("/h/.claude-work/"), home), keychain_service_in(Path::new("/h/.claude-work"), home));
        // and only `home/.claude` exactly is the default
        assert_ne!(keychain_service_in(Path::new("/h/.claude/"), home), KEYCHAIN_SERVICE_BASE);
    }

    #[test]
    fn the_credentials_file_is_in_the_dir() {
        assert_eq!(credentials_file(Path::new("/h/.claude-work")), PathBuf::from("/h/.claude-work/.credentials.json"));
    }
}

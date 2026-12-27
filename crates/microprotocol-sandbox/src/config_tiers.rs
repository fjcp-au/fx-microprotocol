//! The config in four tiers: one loader over an ordered list of TOML files,
//! lowest precedence first, and the merge rules that make one config of them.
//!
//! Config v2 (fx-agents-arch `docs/config-v2-design.md`): two formats, by
//! concept, each in four files, layered user, user local, space, space local.
//!
//! | Tier | Microspace config (`fx-microspace-config`)       | Source label                  |
//! | ---- | ------------------------------------------------ | ----------------------------- |
//! | 1    | `$(user-config)/microspace.toml`                 | `global`                      |
//! | 2    | `$(user-config)/microspace.local.toml`           | `global-local`                |
//! | 2a   | `$(macrospace-config)/microspace.toml`           | `macrospace-microspace`       |
//! | 2b   | `$(macrospace-config)/microspace.local.toml`     | `macrospace-microspace-local` |
//! | 3    | `$(microspace-config)/config.toml`               | `microspace`                  |
//! | 4    | `$(microspace-config)/config.local.toml`         | `local`                       |
//!
//! Tiers 2a and 2b (since the ae-mitp-1 release) are the macrospace's own settings for every microspace in it:
//! present only in a microspace that is inside a macrospace, between the user's files and the microspace's.
//! They are of the microspace format, so they take the same keys as tier 3.
//!
//! | Tier | Macrospace config (`fx-macrospace-config`)  | Source label            |
//! | ---- | ------------------------------------------- | ----------------------- |
//! | 1    | `$(user-config)/macrospace.toml`            | `macrospace-user`       |
//! | 2    | `$(user-config)/macrospace.local.toml`      | `macrospace-user-local` |
//! | 3    | `$(macrospace-config)/config.toml`          | `macrospace`            |
//! | 4    | `$(macrospace-config)/config.local.toml`    | `macrospace-local`      |
//!
//! Every file, `.local` included, starts with its `format` and `version = 2`
//! ([`check_header`]); a file without them, or with another version, is an
//! error naming the file. A missing file is an empty tier.
//!
//! The merge rules (fx-microharness `docs/config-tiers-design.md`):
//! - tables merge key by key, recursively; a scalar or a list goes to the
//!   latest tier that sets it (a list is replaced whole, never appended)
//! - `[toolbox] rules` concatenate from the most specific tier to the least
//!   (4, 3, 2, 1); first match wins, so each file shadows the ones after it
//! - `[harness] rules` (since v4.4.0: the harness's own network rules, for the
//!   cores' traffic; `op = "network"` only, any other op is an error naming
//!   the rule) concatenate the same way, most specific tier first
//!   ([`harness_tiers`])
//! - `[toolbox.env]` rows run in tier order (1, 2, 3, 4), each seeing the rows
//!   before it; a same-named row replaces the value in place, and
//!   `NAME = { unset = true }` drops the row inherited so far
//! - `[toolbox.chrome]` (since v5.9.0: `enabled`, `allow`, `deny`; any other key
//!   is an error) resolves by [`crate::chrome_config::resolve`]: `deny` and
//!   `allow` are the union of every tier's, `enabled` the latest tier's that
//!   sets it. [`merge_settings`] still carries the section, merged as any table
//!   (a list replaced whole), for a reader that has not moved to the resolved value
//! - a tier's rule paths expand against the env rows of its own tier and the
//!   tiers below it, never above: a tier 3 `HOME` can't move a tier 1 deny
//! - every tier may set every key (no trust boundary, for now): `[mail]` of the
//!   microspace format in each of its files (tiers 1 to 4, 2a and 2b included),
//!   `[apns-config]` of the macrospace format in each of its files, and the
//!   `[mcp]` sections, whose definitions count by their own rules
//!   ([`crate::mcp_config::McpLevel`]); refused in every tier: `api-key` as a key at
//!   any depth (a header or variable name in an MCP server's `env-from` or
//!   `headers-from` is not one), and the reserved `[toolbox.env]` names
//!
//! Tier 1 is the release's shipped defaults: its first line is a header
//! carrying the sha256 of the rest of the file, so any reader can tell an
//! unedited file from an edited one ([`check_defaults`]).
//!
//! Not re-exported from the crate root: name these as `config_tiers::...`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use microprotocol_util::datacheck::{self, DataFinding};
use microprotocol_util::locations;
use crate::chrome_config;
use crate::env_lists;
use crate::mcp_config;
use crate::policy::{self, SandboxRule};
use microprotocol_util::pyfmt::{repr, repr_str};
use crate::toolbox_config::{self, SandboxEnv};

/// tier 1, `$(user-config)/microspace.toml`: the shipped defaults
pub const TIER_GLOBAL: &str = "global";
/// tier 2, `$(user-config)/microspace.local.toml`: per laptop
pub const TIER_GLOBAL_LOCAL: &str = "global-local";
/// tier 3, `$(microspace-config)/config.toml`: per repo, in git
pub const TIER_MICROSPACE: &str = "microspace";
/// tier 4, `$(microspace-config)/config.local.toml`: per laptop per repo, gitignored
pub const TIER_LOCAL: &str = "local";

/// tier 2a, `$(macrospace-config)/microspace.toml`: the macrospace's settings for every microspace in it, in git
/// (not `macrospace-user`'s kind: this is the microspace format, whose label begins `macrospace-` only to say whose file it is)
pub const TIER_MACROSPACE_MICROSPACE: &str = "macrospace-microspace";
/// tier 2b, `$(macrospace-config)/microspace.local.toml`: per laptop, gitignored; the file whose `[mcp]` and
/// `secret` OKs count (a pull never brings it)
pub const TIER_MACROSPACE_MICROSPACE_LOCAL: &str = "macrospace-microspace-local";

/// the macrospace's tier 1, `$(user-config)/macrospace.toml`
pub const TIER_MACROSPACE_USER: &str = "macrospace-user";
/// the macrospace's tier 2, `$(user-config)/macrospace.local.toml`
pub const TIER_MACROSPACE_USER_LOCAL: &str = "macrospace-user-local";
/// the macrospace's tier 3, `$(macrospace-config)/config.toml`
pub const TIER_MACROSPACE: &str = "macrospace";
/// the macrospace's tier 4, `$(macrospace-config)/config.local.toml`
pub const TIER_MACROSPACE_LOCAL: &str = "macrospace-local";

/// the `format` of every microspace config file
pub const MICROSPACE_FORMAT: &str = "fx-microspace-config";
/// the `format` of every macrospace config file
pub const MACROSPACE_FORMAT: &str = "fx-macrospace-config";
/// the one config version this release reads
pub const CONFIG_VERSION: i64 = 2;
/// the top-level keys every file starts with: not settings, so
/// [`merge_settings`] leaves them out
pub const HEADER_KEYS: [&str; 2] = ["format", "version"];
/// the microspace config's mail table (fx-macromail's: the address in
/// `config.toml`, the recipient conversation in `config.local.toml`)
pub const MAIL_TABLE: &str = "mail";

/// the key no tier may set: keys live in `$(user-config)/secrets/credentials.toml`
pub const SECRET_KEY: &str = "api-key";

/// the `[toolbox]` keys that don't merge as tables and scalars do
const TOOLBOX_CHAIN_KEYS: [&str; 4] = ["rules", "env", "env-default", "env-pass"];

/// the table of the harness's own settings (since v4.4.0): today `rules`
pub const HARNESS_TABLE: &str = "harness";

/// the `[harness]` keys that don't merge as tables and scalars do
const HARNESS_CHAIN_KEYS: [&str; 1] = ["rules"];

/// the table of a level's own settings: today `packages`, the installed folders the level loads
pub const LEVEL_TABLE: &str = "level";

/// the `[level]` key naming the installed folders a level loads (a list of paths, read per level, never merged)
pub const PACKAGES_KEY: &str = "packages";

/// one tier's file, by its source label (which names it in errors and on each
/// rule and env row it gives)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TierFile {
    pub source: String,
    pub path: PathBuf,
}

impl TierFile {
    pub fn new(source: &str, path: impl Into<PathBuf>) -> Self {
        TierFile { source: source.to_string(), path: path.into() }
    }
}

/// one tier's file, loaded and checked
#[derive(Debug, Clone, PartialEq)]
pub struct Tier {
    pub source: String,
    pub path: PathBuf,
    /// the whole file, as written (empty when the file is missing)
    pub table: Map<String, Value>,
}

impl Tier {
    /// a tier from an already-parsed table: the checks of [`load_tier`]
    /// without the read (for a copy built into a binary). An empty table is
    /// an absent file's; any other needs its header
    pub fn new(source: &str, path: impl Into<PathBuf>, table: Map<String, Value>) -> Result<Tier, String> {
        let path = path.into();
        if !table.is_empty() {
            check_header(&path, &table, format_of(source))?;
        }
        check_tier(source, &path, &table)?;
        Ok(Tier { source: source.to_string(), path, table })
    }

    /// the file's `[harness]` table (empty when absent)
    pub fn harness(&self) -> Map<String, Value> {
        match self.table.get(HARNESS_TABLE) {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        }
    }

    /// the file's `[toolbox]` table (empty when absent)
    pub fn toolbox(&self) -> Map<String, Value> {
        match self.table.get("toolbox") {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        }
    }
}

/// `$(user-config)/microspace.local.toml`, tier 2
pub fn global_local_config_file() -> PathBuf {
    locations::config_dir().join("microspace.local.toml")
}

/// the `format` a tier's file must say, by its source label
pub fn format_of(source: &str) -> &'static str {
    // by name, not by prefix: `macrospace-microspace` is of the microspace format
    if [TIER_MACROSPACE_USER, TIER_MACROSPACE_USER_LOCAL, TIER_MACROSPACE, TIER_MACROSPACE_LOCAL].contains(&source) {
        MACROSPACE_FORMAT
    } else {
        MICROSPACE_FORMAT
    }
}

/// the tier files, lowest precedence first: tiers 1 and 2 from
/// `$(user-config)/`, then, for a microspace (`dotdir` its
/// `$(microspace-config)/`) in a macrospace, tiers 2a and 2b from
/// `$(macrospace-config)/` (the macrospace is found by
/// `locations::macrospace_config_dir`, as long as the microspace root is frozen), then tiers 3 and 4.
/// None is an anonymous session: tiers 1 and 2 alone. The scratch macrospace has no level of its own, so a scratch
/// microspace gets tiers 1, 2, 3 and 4 (`locations::macrospace_level_dir`).
pub fn tier_files(dotdir: Option<&Path>) -> Vec<TierFile> {
    let macrospace = if dotdir.is_some() && locations::microspace_frozen() { locations::macrospace_level_dir() } else { None };
    tier_files_in(dotdir, macrospace.as_deref())
}

/// [`tier_files`] with the macrospace's `$(macrospace-config)/` given (None: not in a macrospace, or a caller
/// that has no use for its files): tiers 2a and 2b are added only for a microspace (`dotdir` is Some)
pub fn tier_files_in(dotdir: Option<&Path>, macrospace_config: Option<&Path>) -> Vec<TierFile> {
    let mut files = vec![TierFile::new(TIER_GLOBAL, toolbox_config::global_config_file()),
                         TierFile::new(TIER_GLOBAL_LOCAL, global_local_config_file())];
    if let (Some(_), Some(dir)) = (dotdir, macrospace_config) {
        files.push(TierFile::new(TIER_MACROSPACE_MICROSPACE, dir.join("microspace.toml")));
        files.push(TierFile::new(TIER_MACROSPACE_MICROSPACE_LOCAL, dir.join("microspace.local.toml")));
    }
    if let Some(dotdir) = dotdir {
        files.push(TierFile::new(TIER_MICROSPACE, dotdir.join("config.toml")));
        files.push(TierFile::new(TIER_LOCAL, dotdir.join("config.local.toml")));
    }
    files
}

/// the macrospace's tier files, lowest precedence first: tiers 1 and 2 from
/// `$(user-config)/`, then, in a macrospace (`config_dir` its
/// `$(macrospace-config)/`, from `locations::macrospace_config_dir`), tiers
/// 3 and 4
pub fn macrospace_tier_files(config_dir: Option<&Path>) -> Vec<TierFile> {
    let user = locations::config_dir();
    let mut files = vec![TierFile::new(TIER_MACROSPACE_USER, user.join("macrospace.toml")),
                         TierFile::new(TIER_MACROSPACE_USER_LOCAL, user.join("macrospace.local.toml"))];
    if let Some(dir) = config_dir {
        files.push(TierFile::new(TIER_MACROSPACE, dir.join("config.toml")));
        files.push(TierFile::new(TIER_MACROSPACE_LOCAL, dir.join("config.local.toml")));
    }
    files
}

/// one tier's file read and checked: a missing file is an empty tier; a
/// file without its header (an empty one too), with another version or
/// format, malformed, or with an `api-key`, a non-table `[toolbox]`, a bad
/// `[toolbox.env]` (a reserved name included) or a bad `[toolbox.chrome]` is an
/// error naming the file.
/// The file is the unit: a caller in safe mode leaves a failing tier out whole.
pub fn load_tier(file: &TierFile) -> Result<Tier, String> {
    let table = toolbox_config::load_toml(&file.path)?;
    // a missing or unreadable file is an empty tier, as load_toml has it
    if file.path.is_file() && std::fs::File::open(&file.path).is_ok() {
        check_header(&file.path, &table, format_of(&file.source))?;
    }
    Tier::new(&file.source, &file.path, table)
}

/// a file's `format` and `version` lines checked: `version = 2` and the
/// `format` given; anything else is an error naming the file
pub fn check_header(path: &Path, table: &Map<String, Value>, format: &str) -> Result<(), String> {
    let lines = format!("format  = \"{format}\"\n  version = {CONFIG_VERSION}");
    match table.get("version") {
        Some(Value::Number(n)) if n.as_i64() == Some(CONFIG_VERSION) => {}
        Some(Value::Number(n)) if n.as_i64().is_some_and(|v| v > CONFIG_VERSION) => {
            return Err(format!("error: {} is config version {n}; this release reads version {CONFIG_VERSION} only \
                                (a newer release wrote it: update)", path.display()));
        }
        Some(Value::Number(n)) if n.as_i64().is_some() => {
            return Err(format!("error: {} is config version {n}; this release reads version {CONFIG_VERSION} only",
                               path.display()));
        }
        Some(other) => {
            return Err(format!("error: {}: version must be the number {CONFIG_VERSION} (got {})", path.display(), repr(other)));
        }
        None => {
            return Err(format!("error: {} has no version line: every file starts with\n  {lines}", path.display()));
        }
    }
    match table.get("format") {
        Some(Value::String(f)) if f == format => Ok(()),
        Some(other) => Err(format!("error: {} says format = {}, but it is read as {}: it must say\n  {lines}", path.display(),
                                   repr(other), repr_str(format))),
        None => Err(format!("error: {} has no format line: every file starts with\n  {lines}", path.display())),
    }
}

/// every tier's file, in the order given; the first error stands
pub fn load_tiers(files: &[TierFile]) -> Result<Vec<Tier>, String> {
    files.iter().map(load_tier).collect()
}

/// the files [`load_tier`] would refuse, for a program's `--check-data`: one
/// finding per such file, in the order given (none when every file is current,
/// absent or empty-tiered). Read-only; the same test as the load, so a program
/// that refuses to start on a finding never disagrees with the check.
pub fn check_data(files: &[TierFile]) -> Vec<DataFinding> {
    files
        .iter()
        .filter_map(|file| load_tier(file).err().map(|message| datacheck::finding_from_error(&file.path, &message)))
        .collect()
}

fn check_tier(source: &str, path: &Path, table: &Map<String, Value>) -> Result<(), String> {
    if let Some(dotted) = find_key(table, SECRET_KEY, "") {
        return Err(format!("error: {} sets {dotted}: API keys live in {}, never in a config file", path.display(),
                           toolbox_config::credentials_file().display()));
    }
    match table.get("toolbox") {
        None | Some(Value::Object(_)) => {}
        Some(_) => return Err(format!("error: [toolbox] in {} must be a table", path.display())),
    }
    let toolbox = table.get("toolbox").and_then(Value::as_object);
    toolbox_config::parse_sandbox_env(toolbox.and_then(|t| t.get("env")), source)?;
    chrome_config::parse_chrome(toolbox.and_then(|t| t.get(chrome_config::CHROME_TABLE)), source)?;
    crate::web_search_config::parse_web_search(toolbox.and_then(|t| t.get(crate::web_search_config::WEB_SEARCH_TABLE)), source)?;
    match table.get(HARNESS_TABLE) {
        None => {}
        Some(Value::Object(harness)) => {
            policy::parse_harness_rules(harness.get("rules"), source)?;
        }
        Some(_) => return Err(format!("error: [harness] in {} must be a table", path.display())),
    }
    let packages = parse_packages(path, table)?;
    // the key belongs in the level's `config.toml`, never in a microspace-format `microspace.toml` file
    if packages.is_some() && [TIER_GLOBAL, TIER_GLOBAL_LOCAL, TIER_MACROSPACE_MICROSPACE, TIER_MACROSPACE_MICROSPACE_LOCAL].contains(&source) {
        return Err(format!("error: [level] {PACKAGES_KEY} in {} is refused: the key goes in a level's config.toml or config.local.toml", path.display()));
    }
    mcp_config::check_mcp(path, table)?;
    Ok(())
}

/// the tables of an MCP server whose names are not this check's business: `env-from` and `headers-from` hold
/// references (a name may be `api-key`), and `env` and `headers` are checked by name, in any case, by
/// [`mcp_config::check_mcp`]
const MCP_NAME_TABLES: [&str; 4] = ["env", "env-from", "headers", "headers-from"];

/// whether a dotted path is an MCP server's table: `mcp.<kind>.<name>` (a server name has no dot)
fn is_mcp_server_path(dotted: &str) -> bool {
    dotted.starts_with("mcp.") && dotted.split('.').count() == 3
}

/// the dotted path of the first `key` at any depth of `table`, leaving out the name tables of an MCP server
fn find_key(table: &Map<String, Value>, key: &str, prefix: &str) -> Option<String> {
    for (k, v) in table {
        let dotted = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
        if is_mcp_server_path(prefix) && MCP_NAME_TABLES.contains(&k.as_str()) {
            continue;
        }
        if k == key {
            return Some(dotted);
        }
        if let Some(found) = v.as_object().and_then(|inner| find_key(inner, key, &dotted)) {
            return Some(found);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// the merge

/// `over` merged onto `into`: a table into a table key by key, recursively;
/// anything else (a scalar, a list, a table over a non-table) replaces whole
pub fn merge_table(into: &mut Map<String, Value>, over: &Map<String, Value>) {
    for (key, value) in over {
        match (into.get_mut(key), value) {
            (Some(Value::Object(mine)), Value::Object(theirs)) => merge_table(mine, theirs),
            _ => {
                into.insert(key.clone(), value.clone());
            }
        }
    }
}

/// every setting of the tiers merged, latest tier winning: the whole config
/// but `[toolbox] rules` and `[toolbox.env]`, which [`tiered_chain`] gives,
/// `[mcp]`, which [`crate::mcp_config::mcp_servers`] gives (its servers merge
/// by their own tier rule), and each file's `format` and `version`
pub fn merge_settings(tiers: &[Tier]) -> Map<String, Value> {
    let mut out = Map::new();
    for tier in tiers {
        let mut table = tier.table.clone();
        table.retain(|k, _| !HEADER_KEYS.contains(&k.as_str()));
        if let Some(Value::Object(toolbox)) = table.get_mut("toolbox") {
            toolbox.retain(|k, _| !TOOLBOX_CHAIN_KEYS.contains(&k.as_str()));
        }
        if let Some(Value::Object(harness)) = table.get_mut(HARNESS_TABLE) {
            harness.retain(|k, _| !HARNESS_CHAIN_KEYS.contains(&k.as_str()));
        }
        // the packages are read per level, never merged: `level_packages`
        if let Some(Value::Object(level)) = table.get_mut(LEVEL_TABLE) {
            level.remove(PACKAGES_KEY);
        }
        // the servers' tiers do not merge as tables do: mcp_config::mcp_servers
        table.remove(mcp_config::MCP_TABLE);
        merge_table(&mut out, &table);
    }
    out
}

/// the rule chain (tier 4's rules first) and the merged env (rows in tier
/// order), each rule expanded against the rows of its tier and those below;
/// `env` is the outside environment on entry, the rows' result on exit.
/// The rules are not yet `resolved` ([`tiered_chain`] resolves them). The
/// warnings, in tier order, are for the lines left out for naming a root
/// with no value here (`$(macrospace)` outside a macrospace): a caller shows
/// them at startup
///
/// Since v7.10.0 a repo's tier (not [`env_lists::is_lists_tier`]) expands its rows against the filtered environment
/// (the env lists of the tiers), the reserved names and the rows run so far: a name the filter dropped is empty, with
/// a warning. A user's tier expands against the whole environment
pub fn sandbox_tiers(tiers: &[Tier], env: &mut BTreeMap<String, String>)
                     -> Result<(Vec<SandboxRule>, SandboxEnv, Vec<String>), String> {
    let (rules, rows, _, warnings) = sandbox_session(tiers, env)?;
    Ok((rules, rows, warnings))
}

/// [`sandbox_tiers`] with the env lists it read as well (the rules, the rows, the lists, the warnings)
pub fn sandbox_session(tiers: &[Tier], env: &mut BTreeMap<String, String>)
                       -> Result<(Vec<SandboxRule>, SandboxEnv, env_lists::EnvLists, Vec<String>), String> {
    let outside = env.clone();
    let (lists, mut warnings) = env_lists::read_env_lists(tiers);
    let (filtered, filter_warnings) = env_lists::filter_env(&outside, &lists);
    warnings.extend(filter_warnings);
    let blocked: BTreeSet<String> = outside.keys()
        .filter(|name| !filtered.contains_key(*name) && !env_lists::RESERVED.contains(&name.as_str())).cloned().collect();
    let mut rows = SandboxEnv::new();
    let mut per_tier = Vec::new();
    for tier in tiers {
        let toolbox = tier.toolbox();
        if env_lists::is_lists_tier(&tier.source) {
            toolbox_config::run_env_rows(toolbox.get("env"), &tier.source, env, Some(&outside), None, &mut rows, &mut warnings)?;
        } else {
            // the names no row has set yet are masked for this file, and put back after it
            let held: Vec<(String, String)> = blocked.iter().filter(|n| !rows.iter().any(|(k, _)| k == *n))
                .filter_map(|n| env.get(n).map(|v| (n.clone(), v.clone()))).collect();
            let masked: BTreeSet<String> = held.iter().map(|(n, _)| n.clone()).collect();
            for name in &masked {
                env.insert(name.clone(), String::new());
            }
            toolbox_config::run_env_rows(toolbox.get("env"), &tier.source, env, Some(&outside), Some((&blocked, &masked)), &mut rows, &mut warnings)?;
            for (name, value) in held {
                if env.get(&name).is_some_and(String::is_empty) && !rows.iter().any(|(k, _)| *k == name) {
                    env.insert(name, value);
                }
            }
        }
        per_tier.push(policy::parse_sandbox_rules_warned(toolbox.get("rules"), &tier.source, Some(env), &mut warnings)?);
    }
    Ok((per_tier.into_iter().rev().flatten().collect(), rows, lists, warnings))
}

/// the installed folders each level loads (`[level] packages`), in the order they load
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LevelPackages {
    pub user: Vec<PathBuf>,
    pub macrospace: Vec<PathBuf>,
    pub microspace: Vec<PathBuf>,
}

/// the file's `[level] packages` (`~/` expanded), None when absent; an error names the file: a table that is
/// not one, a list that is not folder paths, or a path that is neither absolute nor starts with `~/`
fn parse_packages(path: &Path, table: &Map<String, Value>) -> Result<Option<Vec<PathBuf>>, String> {
    let bad_list = || format!("error: [level] {PACKAGES_KEY} in {} must be a list of folder paths", path.display());
    let level = match table.get(LEVEL_TABLE) {
        None => return Ok(None),
        Some(Value::Object(level)) => level,
        Some(_) => return Err(format!("error: [level] in {} must be a table", path.display())),
    };
    let items = match level.get(PACKAGES_KEY) {
        None => return Ok(None),
        Some(Value::Array(items)) => items,
        Some(_) => return Err(bad_list()),
    };
    let mut out = Vec::new();
    for item in items {
        let s = item.as_str().filter(|s| !s.is_empty()).ok_or_else(bad_list)?;
        out.push(match s.strip_prefix("~/") {
            Some(rest) => locations::home_dir().join(rest),
            None if s.starts_with('/') => PathBuf::from(s),
            None => return Err(format!("error: [level] {PACKAGES_KEY} in {} has '{s}': a folder is an absolute path or starts with ~/", path.display())),
        });
    }
    Ok(Some(out))
}

/// each level's `[level] packages`, from the level's `config.toml` and then its `config.local.toml`
/// (`$(user-config)/`, `$(macrospace-config)/` when given, and the microspace's dotdir): the later file replaces
/// the list whole, and levels never merge. A missing file is fine; a missing folder is an error naming the key and
/// the file. The key in any microspace-format file is refused at its load (`check_tier`)
pub fn level_packages(user_config: &Path, macrospace_config: Option<&Path>, dotdir: &Path) -> Result<LevelPackages, String> {
    fn level(dir: &Path) -> Result<Vec<PathBuf>, String> {
        let mut out = Vec::new();
        for name in ["config.toml", "config.local.toml"] {
            let path = dir.join(name);
            let Some(list) = parse_packages(&path, &toolbox_config::load_toml(&path)?)? else { continue };
            if let Some(missing) = list.iter().find(|d| !d.is_dir()) {
                return Err(format!("error: [level] {PACKAGES_KEY} in {} names {}, which is not a folder", path.display(), missing.display()));
            }
            out = list;
        }
        Ok(out)
    }
    Ok(LevelPackages {
        user: level(user_config)?,
        macrospace: match macrospace_config { Some(dir) => level(dir)?, None => Vec::new() },
        microspace: level(dotdir)?,
    })
}

/// the harness's own network rules (`[harness] rules`), tier 4's first, like
/// [`sandbox_tiers`]'s chain: first match wins, so a more specific tier
/// shadows the ones after it. Each file's rules were checked at load
pub fn harness_tiers(tiers: &[Tier]) -> Result<Vec<SandboxRule>, String> {
    let mut per_tier = Vec::new();
    for tier in tiers {
        per_tier.push(policy::parse_harness_rules(tier.harness().get("rules"), &tier.source)?);
    }
    Ok(per_tier.into_iter().rev().flatten().collect())
}

/// the frozen chain, the sandbox env and the warnings of the tiers, against
/// this process's environment, the rules `resolved`; the microspace root
/// must be frozen already
pub fn tiered_chain(tiers: &[Tier]) -> Result<(Vec<SandboxRule>, SandboxEnv, Vec<String>), String> {
    let mut env = toolbox_config::environ();
    let (rules, rows, warnings) = sandbox_tiers(tiers, &mut env)?;
    Ok((toolbox_config::resolve_rules(rules)?, rows, warnings))
}

// ---------------------------------------------------------------------------
// tier 1's header

const HEADER_START: &str = "# fx-microharness ";
const HEADER_MIDDLE: &str = " shipped defaults, sha256 ";
const HEADER_END: &str = " --- do not edit: put changes in microspace.local.toml";

/// what tier 1's first line says of the file
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefaultsCheck {
    /// the body matches the header's hash: as release `version` shipped it
    Unedited { version: String, sha256: String },
    /// a header, but the body has changed since
    Edited { version: String },
    /// no header: hand-written
    NoHeader,
}

/// lowercase hex sha256 of `text`'s bytes
pub fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// tier 1's header line (no newline) for `body`, everything after it
pub fn defaults_header(version: &str, body: &str) -> String {
    format!("{HEADER_START}{version}{HEADER_MIDDLE}{}{HEADER_END}", sha256_hex(body))
}

/// the shipped file: the header line, a newline, then `body`
pub fn with_defaults_header(version: &str, body: &str) -> String {
    format!("{}\n{body}", defaults_header(version, body))
}

/// the header's (version, hash), if `line` is one; what follows the hash is
/// not checked, so the wording after it may change
fn parse_header(line: &str) -> Option<(String, String)> {
    let rest = line.trim_end_matches('\r').strip_prefix(HEADER_START)?;
    let (version, rest) = rest.split_once(HEADER_MIDDLE)?;
    let hash = rest.split(' ').next().unwrap_or("");
    let valid = !version.is_empty() && !version.contains(' ')
        && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase());
    valid.then(|| (version.to_string(), hash.to_string()))
}

/// the file split at its header: (version, hash, body), if it has one
fn split_header(text: &str) -> Option<(String, String, &str)> {
    let (first, body) = text.split_once('\n').unwrap_or((text, ""));
    parse_header(first).map(|(version, hash)| (version, hash, body))
}

/// tier 1 checked against its own header: unedited, edited or no header
pub fn check_defaults(text: &str) -> DefaultsCheck {
    match split_header(text) {
        Some((version, hash, body)) if sha256_hex(body) == hash => DefaultsCheck::Unedited { version, sha256: hash },
        Some((version, _, _)) => DefaultsCheck::Edited { version },
        None => DefaultsCheck::NoHeader,
    }
}

/// the text after the header line, or the whole text when it has none
pub fn defaults_body(text: &str) -> &str {
    split_header(text).map_or(text, |(_, _, body)| body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_round_trips_and_says_unedited() {
        let body = "[conversation]\ncompact-at-tokens = 1000\n";
        let text = with_defaults_header("1.90.0", body);
        assert!(text.starts_with("# fx-microharness 1.90.0 shipped defaults, sha256 "));
        assert_eq!(check_defaults(&text), DefaultsCheck::Unedited { version: "1.90.0".into(), sha256: sha256_hex(body) });
        assert_eq!(defaults_body(&text), body);
    }

    #[test]
    fn an_edited_body_a_bad_header_and_none_are_told_apart() {
        let text = with_defaults_header("1.90.0", "a = 1\n");
        assert_eq!(check_defaults(&text.replace("a = 1", "a = 2")), DefaultsCheck::Edited { version: "1.90.0".into() });
        assert_eq!(check_defaults("a = 1\n"), DefaultsCheck::NoHeader);
        assert_eq!(check_defaults(""), DefaultsCheck::NoHeader);
        assert_eq!(check_defaults("# fx-microharness 1.0.0 shipped defaults, sha256 nothex\n"), DefaultsCheck::NoHeader);
        assert_eq!(check_defaults(&text.to_uppercase()), DefaultsCheck::NoHeader);
        assert_eq!(defaults_body("a = 1\n"), "a = 1\n");
        // a header alone is the empty body's; a CRLF header line reads the same
        let bare = defaults_header("1.0.0", "");
        assert!(matches!(check_defaults(&bare), DefaultsCheck::Unedited { .. }));
        assert!(matches!(check_defaults(&format!("{bare}\r\n")), DefaultsCheck::Unedited { .. }));
        assert!(matches!(check_defaults(&format!("{bare}\r\nx")), DefaultsCheck::Edited { .. }));
    }

    #[test]
    fn check_data_finds_the_files_load_tier_refuses() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, text: Option<&str>| {
            let path = dir.path().join(name);
            if let Some(text) = text {
                std::fs::write(&path, text).unwrap();
            }
            TierFile::new(TIER_MICROSPACE, path)
        };
        let current = file("current.toml", Some("format = \"fx-microspace-config\"\nversion = 2\n"));
        let missing = file("missing.toml", None);
        assert!(check_data(&[current.clone(), missing.clone()]).is_empty());
        let old = file("old.toml", Some("format = \"fx-microspace-config\"\nversion = 1\n"));
        let other = file("other.toml", Some("format = \"fx-macrospace-config\"\nversion = 2\n"));
        let bare = file("bare.toml", Some("[toolbox]\n"));
        let broken = file("broken.toml", Some("format = \n"));
        let found = check_data(&[old.clone(), current, other.clone(), missing, bare.clone(), broken.clone()]);
        let paths: Vec<_> = found.iter().map(|f| f.path.clone()).collect();
        assert_eq!(paths, [old.path, other.path, bare.path, broken.path]); // in order, one per file
        assert!(found[0].reason.contains("config version 1"), "{}", found[0].reason);
        assert!(found[1].reason.contains("format"), "{}", found[1].reason);
        assert!(found[2].reason.contains("no version line"), "{}", found[2].reason);
        assert!(found.iter().all(|f| !f.reason.starts_with("error: ")));
    }

    fn table(text: &str) -> Map<String, Value> {
        match toolbox_config::toml_to_json(&toml::Value::Table(text.parse().unwrap())) {
            Value::Object(m) => m,
            _ => unreachable!(),
        }
    }

    #[test]
    fn the_header_must_say_version_2_and_the_files_format() {
        let p = Path::new("/c/config.toml");
        let check = |text: &str| check_header(p, &table(text), MICROSPACE_FORMAT);
        assert_eq!(check("format = \"fx-microspace-config\"\nversion = 2\n"), Ok(()));
        let none = check("[toolbox]\n").unwrap_err();
        assert_eq!(none, "error: /c/config.toml has no version line: every file starts with\n  format  = \"fx-microspace-config\"\n  version = 2");
        let v1 = check("format = \"fx-macrospace\"\nversion = 1\n").unwrap_err();
        assert_eq!(v1, "error: /c/config.toml is config version 1; this release reads version 2 only");
        assert!(check("version = 3\n").unwrap_err().contains("is config version 3; this release reads version 2 only (a newer release"));
        assert!(check("version = \"2\"\n").unwrap_err().ends_with("version must be the number 2 (got '2')"));
        assert!(check("version = 2\n").unwrap_err().starts_with("error: /c/config.toml has no format line: every file starts with\n  format  ="));
        let other = check("format = \"fx-macrospace-config\"\nversion = 2\n").unwrap_err();
        assert!(other.starts_with("error: /c/config.toml says format = 'fx-macrospace-config', but it is read as 'fx-microspace-config'"), "{other}");
        assert_eq!(check_header(p, &table("format = \"fx-macrospace-config\"\nversion = 2\n"), MACROSPACE_FORMAT), Ok(()));
        // by source label: the macrospace's tiers are its format
        assert_eq!(format_of(TIER_LOCAL), MICROSPACE_FORMAT);
        assert_eq!(format_of(TIER_GLOBAL), MICROSPACE_FORMAT);
        for source in [TIER_MACROSPACE_USER, TIER_MACROSPACE_USER_LOCAL, TIER_MACROSPACE, TIER_MACROSPACE_LOCAL] {
            assert_eq!(format_of(source), MACROSPACE_FORMAT, "{source}");
        }
        // Tier::new checks a non-empty table; an empty one is an absent file
        assert!(Tier::new(TIER_GLOBAL, p, table("[toolbox]\n")).unwrap_err().contains("no version line"));
        assert!(Tier::new(TIER_GLOBAL, p, Map::new()).is_ok());
    }

    #[test]
    fn merge_settings_leaves_the_header_out() {
        let tier = |text: &str| Tier::new(TIER_GLOBAL, "/t", table(text)).unwrap();
        let merged = merge_settings(&[tier("format = \"fx-microspace-config\"\nversion = 2\n[mail]\naddress = \"mitp\"\n")]);
        assert_eq!(Value::Object(merged), serde_json::json!({"mail": {"address": "mitp"}}));
    }

    #[test]
    fn the_macrospace_tiers_sit_between_the_users_and_the_microspaces_and_only_in_a_macrospace() {
        let dot = Path::new("/ma/ms/.microspace");
        let macro_dir = Path::new("/ma/.macrospace");
        let labels = |files: Vec<TierFile>| files.into_iter().map(|f| f.source).collect::<Vec<_>>();
        assert_eq!(labels(tier_files_in(Some(dot), Some(macro_dir))),
                   [TIER_GLOBAL, TIER_GLOBAL_LOCAL, TIER_MACROSPACE_MICROSPACE, TIER_MACROSPACE_MICROSPACE_LOCAL, TIER_MICROSPACE, TIER_LOCAL]);
        assert_eq!(labels(tier_files_in(Some(dot), None)), [TIER_GLOBAL, TIER_GLOBAL_LOCAL, TIER_MICROSPACE, TIER_LOCAL]);
        assert_eq!(labels(tier_files_in(None, Some(macro_dir))), [TIER_GLOBAL, TIER_GLOBAL_LOCAL], "an anonymous session reads the user's two");
        let files = tier_files_in(Some(dot), Some(macro_dir));
        assert_eq!(files[2].path, macro_dir.join("microspace.toml"));
        assert_eq!(files[3].path, macro_dir.join("microspace.local.toml"));
        // they are of the microspace format
        assert_eq!(format_of(TIER_MACROSPACE_MICROSPACE), MICROSPACE_FORMAT);
        assert_eq!(format_of(TIER_MACROSPACE_MICROSPACE_LOCAL), MICROSPACE_FORMAT);
    }

    #[test]
    fn mail_and_apns_config_merge_from_every_file_of_their_kind() {
        let micro = |source: &str, body: &str| Tier::new(source, format!("/{source}.toml"), table(&format!("format = \"fx-microspace-config\"\nversion = 2\n{body}"))).unwrap();
        let sources = [TIER_GLOBAL, TIER_GLOBAL_LOCAL, TIER_MACROSPACE_MICROSPACE, TIER_MACROSPACE_MICROSPACE_LOCAL, TIER_MICROSPACE, TIER_LOCAL];
        for (i, source) in sources.iter().enumerate() {
            let one = micro(source, &format!("[mail]\naddress = \"from-{i}\"\n"));
            assert_eq!(Value::Object(merge_settings(&[one])), serde_json::json!({"mail": {"address": format!("from-{i}")}}), "{source}");
        }
        let all: Vec<Tier> = sources.iter().enumerate().map(|(i, s)| micro(s, &format!("[mail]\nk{i} = {i}\n"))).collect();
        assert_eq!(merge_settings(&all)["mail"].as_object().unwrap().len(), sources.len(), "each file's keys arrive");
        let macro_ = |source: &str, body: &str| Tier::new(source, format!("/{source}.toml"), table(&format!("format = \"fx-macrospace-config\"\nversion = 2\n{body}"))).unwrap();
        let all: Vec<Tier> = [TIER_MACROSPACE_USER, TIER_MACROSPACE_USER_LOCAL, TIER_MACROSPACE, TIER_MACROSPACE_LOCAL]
            .iter().enumerate().map(|(i, s)| macro_(s, &format!("[apns-config]\nk{i} = {i}\n"))).collect();
        assert_eq!(merge_settings(&all)["apns-config"].as_object().unwrap().len(), 4);
    }

    const HEADER: &str = "format = \"fx-microspace-config\"\nversion = 2\n";

    fn harness_tier(source: &str, body: &str) -> Result<Tier, String> {
        Tier::new(source, format!("/{source}.toml"), table(&format!("{HEADER}{body}")))
    }

    #[test]
    fn harness_rules_merge_across_the_chain_most_specific_tier_first_and_stay_out_of_the_settings() {
        let tiers = [
            harness_tier(TIER_GLOBAL, "[harness]\nrules = [{ action = \"allow\", op = \"network\", host = \"api.global.example\", port = \"https\" }]\n").unwrap(),
            harness_tier(TIER_GLOBAL_LOCAL, "").unwrap(),
            harness_tier(TIER_MICROSPACE, "[harness]\nrules = [{ action = \"deny\", op = \"network\", host = \"api.global.example\", port = \"*\" }, \
                                            { action = \"allow\", op = \"network\", host = \"localhost\", port = 8787, private = true }]\n").unwrap(),
        ];
        let rules = harness_tiers(&tiers).unwrap();
        let shown: Vec<(&str, &str, &str, Option<u16>)> =
            rules.iter().map(|r| (r.source.as_str(), r.action.as_str(), r.host.as_deref().unwrap(), r.port)).collect();
        assert_eq!(shown, [("microspace", "deny", "api.global.example", None), ("microspace", "allow", "localhost", Some(8787)),
                           ("global", "allow", "api.global.example", Some(443))]);
        assert!(rules[1].private && !rules[2].private);
        // none at all is none, and `[toolbox] rules` are a separate chain
        assert_eq!(harness_tiers(&[harness_tier(TIER_GLOBAL, "").unwrap()]).unwrap(), vec![]);
        // the rules are a chain, not a setting; a scalar beside them still merges
        let with_scalar = harness_tier(TIER_LOCAL, "[harness]\nrules = []\nnote = \"x\"\n").unwrap();
        assert_eq!(Value::Object(merge_settings(&[tiers[0].clone(), with_scalar])), serde_json::json!({"harness": {"note": "x"}}));
    }

    #[test]
    fn a_harness_rule_with_another_op_is_a_config_error_naming_the_rule() {
        for op in ["files-read", "files-write", "files-*", "*", "bogus"] {
            let body = format!("[harness]\nrules = [{{ action = \"allow\", op = \"network\", host = \"ok.example\", port = 443 }}, \
                                {{ action = \"allow\", op = \"{op}\", path = \"/x/\" }}]\n");
            let e = harness_tier(TIER_MICROSPACE, &body).unwrap_err();
            assert!(e.contains("invalid harness rule #2") && e.contains("network rules only") && e.contains(&format!("\"{op}\"").replace('"', "'")),
                    "{op}: {e}");
            assert!(e.contains("config.toml"), "{e}");
        }
        let missing = harness_tier(TIER_LOCAL, "[harness]\nrules = [{ action = \"allow\", host = \"h.example\", port = 443 }]\n").unwrap_err();
        assert!(missing.contains("invalid harness rule #1") && missing.contains("None"), "{missing}");
        // the network rule's own checks still apply
        let no_port = harness_tier(TIER_LOCAL, "[harness]\nrules = [{ action = \"allow\", op = \"network\", host = \"h.example\" }]\n").unwrap_err();
        assert!(no_port.contains("require port"), "{no_port}");
        // the shape of the table and of the list
        assert!(harness_tier(TIER_LOCAL, "harness = 3\n").unwrap_err().contains("[harness] in /local.toml must be a table"));
        let list = harness_tier(TIER_LOCAL, "[harness]\nrules = \"x\"\n").unwrap_err();
        assert!(list.contains("[harness] rules must be a list"), "{list}");
        assert!(harness_tier(TIER_LOCAL, "[harness]\nrules = [3]\n").is_err());
    }

    #[test]
    fn level_packages_are_read_per_level_replace_whole_and_stay_out_of_the_settings() {
        let (a, b, c) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let list = |dirs: &[&tempfile::TempDir]| {
            let items: Vec<String> = dirs.iter().map(|d| format!("\"{}\"", d.path().display())).collect();
            format!("[level]\npackages = [{}]\nnote = \"x\"\n", items.join(", "))
        };
        let (user, ma, ms) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let write = |dir: &tempfile::TempDir, name: &str, body: String| std::fs::write(dir.path().join(name), body).unwrap();
        write(&user, "config.toml", list(&[&a]));
        write(&ma, "config.toml", list(&[&b, &c]));
        write(&ms, "config.toml", list(&[&a]));
        // the local file replaces the list whole
        write(&ms, "config.local.toml", list(&[&c, &b]));
        let got = level_packages(user.path(), Some(ma.path()), ms.path()).unwrap();
        assert_eq!(got.user, [a.path()]);
        assert_eq!(got.macrospace, [b.path(), c.path()]);
        assert_eq!(got.microspace, [c.path(), b.path()]);
        // no macrospace, no files: nothing
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(level_packages(empty.path(), None, empty.path()).unwrap(), LevelPackages::default());
        // the key stays out of the merged settings
        let tiers = [harness_tier(TIER_MICROSPACE, &list(&[&a])).unwrap()];
        assert_eq!(Value::Object(merge_settings(&tiers)), serde_json::json!({"level": {"note": "x"}}));
        // a missing folder refuses, naming the key and the file
        write(&ms, "config.local.toml", "[level]\npackages = [\"/no/such/folder\"]\n".into());
        let e = level_packages(user.path(), Some(ma.path()), ms.path()).unwrap_err();
        assert!(e.contains("[level] packages") && e.contains("config.local.toml") && e.contains("/no/such/folder"), "{e}");
        // the key in a microspace-format file is refused, naming the file
        for source in [TIER_GLOBAL, TIER_GLOBAL_LOCAL, TIER_MACROSPACE_MICROSPACE, TIER_MACROSPACE_MICROSPACE_LOCAL] {
            let e = harness_tier(source, &list(&[&a])).unwrap_err();
            assert!(e.contains(&format!("/{source}.toml")) && e.contains("is refused"), "{e}");
        }
        // a relative path is refused, naming the file; `~/` is expanded
        let e = harness_tier(TIER_LOCAL, "[level]\npackages = [\"rel/dir\"]\n").unwrap_err();
        assert!(e.contains("/local.toml") && e.contains("absolute path or starts with ~/"), "{e}");
        let table: Map<String, Value> = toml::from_str("[level]\npackages = [\"~/pkg\"]\n").unwrap();
        assert_eq!(parse_packages(Path::new("/x.toml"), &table).unwrap().unwrap(), [locations::home_dir().join("pkg")]);
        // the shape
        assert!(harness_tier(TIER_LOCAL, "[level]\npackages = \"x\"\n").unwrap_err().contains("must be a list of folder paths"));
        assert!(harness_tier(TIER_LOCAL, "level = 3\n").unwrap_err().contains("[level] in /local.toml must be a table"));
    }

    fn check_text(text: &str) -> Result<(), String> {
        let table: Map<String, Value> = toml::from_str(text).unwrap();
        check_tier("global", Path::new("/cfg/global.toml"), &table)
    }

    #[test]
    fn a_name_in_headers_from_or_env_from_may_be_api_key() {
        check_text("[mcp.servers.nr]\nurl = \"https://x.example/mcp\"\nheaders-from = { \"api-key\" = \"credentials/newrelic\" }\n").unwrap();
        check_text("[mcp.servers.nr]\ncommand = \"x\"\nenv-from = { \"api-key\" = \"credentials/newrelic\" }\n").unwrap();
    }

    #[test]
    fn a_secret_looking_name_in_headers_or_env_is_refused_in_any_case() {
        for header in ["Api-Key", "X-API-Key", "api-key", "Authorization"] {
            let e = check_text(&format!("[mcp.servers.nr]\nurl = \"https://x.example/mcp\"\nheaders = {{ \"{header}\" = \"abc\" }}\n")).unwrap_err();
            assert!(e.contains(header) && e.contains("headers-from"), "{e}");
        }
        let e = check_text("[mcp.servers.nr]\ncommand = \"x\"\nenv = { NR_API_KEY = \"abc\" }\n").unwrap_err();
        assert!(e.contains("NR_API_KEY") && e.contains("env-from"), "{e}");
    }

    #[test]
    fn a_server_named_env_or_headers_gets_no_pass() {
        let e = check_text("[mcp.servers.env]\nurl = \"https://x.example/mcp\"\napi-key = \"abc\"\n").unwrap_err();
        assert!(e.contains("api-key"), "{e}");
        assert!(!is_mcp_server_path("mcp.servers") && !is_mcp_server_path("mcp.servers.a.headers"));
    }

    #[test]
    fn api_key_as_a_key_of_its_own_is_still_refused() {
        let e = check_text("[inference.providers.x]\napi-key = \"abc\"\n").unwrap_err();
        assert!(e.contains("inference.providers.x.api-key") && e.contains("API keys live in"), "{e}");
    }

    #[test]
    fn find_key_names_the_dotted_path() {
        let table = serde_json::json!({"a": {"b": {"api-key": "x"}}, "c": 1});
        assert_eq!(find_key(table.as_object().unwrap(), SECRET_KEY, "").as_deref(), Some("a.b.api-key"));
        assert_eq!(find_key(&Map::new(), SECRET_KEY, ""), None);
    }
}

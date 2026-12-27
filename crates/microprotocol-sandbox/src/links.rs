//! The declared links: the table `[toolbox.links]` of the user's `microspace.local.toml`, as the harness
//! hands it to the toolbox (since v7.5.0).
//!
//! - **The idea:** the suite's own code follows no symbolic link unless it was declared, by path and by target
//!   (see `microprotocol_util::nofollow`)
//! - **The wire:** `--links` is a JSON list of [`DeclaredLink`], beside `--rules`; the toolbox leaves it out of
//!   its own checks when absent, which means no link is declared
//! - **A `within` entry** (since v7.20.0) follows a link to any direct child of a folder, for a link the installer moves
//! - **The loader** (since v8.10.0): [`load`] reads the table from the tiers and adds the suite's own links, so the
//!   harness and every toolbox profile declare the same links
//! - **A path-only entry's path** may use only roots that expand the same everywhere (`~/`, `$(user)/` and the user
//!   roots), since the fenced set is Mac-wide; a target-form entry may use any root
//! - **The gate:** a toolbox that reads `--links` reports [`TOOLBOX_FEATURE_LINKS`] in `--features`; a harness
//!   sends the argument only to one that does, since an older toolbox refuses an argument it does not know

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config_tiers::{self, Tier};

/// the feature name a toolbox reports (`--features`) when it reads `--links`
pub const TOOLBOX_FEATURE_LINKS: &str = "declared-links";

/// the feature name a toolbox reports when it reads an entry with no `target` (since v7.18.0), which matches
/// by path alone; a harness sends such an entry only to a toolbox that reports it
pub const TOOLBOX_FEATURE_PATH_ONLY_LINKS: &str = "path-only-links";

/// the feature name a toolbox reports when it reads an entry with `within` (since v7.20.0); an older reader would
/// take such an entry for a path-only one, so a harness sends it only to a toolbox that reports it
pub const TOOLBOX_FEATURE_WITHIN_LINKS: &str = "within-links";

/// the feature name a toolbox reports when it loads the links itself and fences every path-only entry it loads at
/// its start; a harness reads it to know the toolbox fences without being handed `--links`
pub const TOOLBOX_FEATURE_SELF_LOADED_LINKS: &str = "self-loaded-links";

/// the feature name a toolbox reports when it fences every `within` link a harness declares (the installer's links,
/// wow's `current` among them), not a fixed pair; a harness treats wow's `current` as fenced only with a toolbox that
/// reports it
pub const TOOLBOX_FEATURE_INSTALLER_LINKS_FENCED: &str = "installer-links-fenced";

/// the folder of the fenced set's records (a `$(user-state)/` path), so the macro harness, the harness and the
/// toolbox agree on it
pub const FENCED_RECORDS_FOLDER: &str = "$(user-state)/macroharness/fenced/";

/// the roots a path-only entry's path may use: they expand the same in every window, microspace and agent
const PATH_ONLY_ROOTS: [&str; 5] = ["user", "home", "user-config", "user-state", "user-cache"];

/// one declared link: where it is, and where it leads (when given); all absolute (the harness has expanded `~` and
/// `${NAME}`); with no target (since v7.18.0) the link is declared by its path alone, and may lead anywhere; with
/// `within` (since v7.20.0) its target, made absolute from the link's folder, must be a direct child of that folder
/// (`target` and `within` are never both given)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclaredLink {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    /// `ok` when the target may lie over a shipped secrets deny (the entry's opt-out), absent otherwise
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
}

/// the list as the `--links` argument
pub fn links_to_json(links: &[DeclaredLink]) -> String {
    serde_json::to_string(links).expect("links serialize")
}

/// the list from the `--links` argument; an entry with a path, or a target when given, that is not absolute is an error
pub fn links_from_json(text: &str) -> Result<Vec<DeclaredLink>, String> {
    let links: Vec<DeclaredLink> = serde_json::from_str(text).map_err(|e| format!("--links: {e}"))?;
    for link in &links {
        if link.target.is_some() && link.within.is_some() {
            return Err(format!("--links: '{}': a declared link has a target or a within, not both", link.path));
        }
        if link.within.as_deref().is_some_and(|w| !w.starts_with('/')) {
            return Err(format!("--links: '{}': a declared link's within is an absolute path", link.path));
        }
        if !link.path.starts_with('/') || link.target.as_deref().is_some_and(|t| !t.starts_with('/')) {
            return Err(format!(
                "--links: '{}' -> '{}': a declared link and its target are absolute paths",
                link.path,
                link.target.as_deref().unwrap_or("")
            ));
        }
    }
    Ok(links)
}

/// Claude Code's folder of an account's sessions, in its config directory: every `~/.claude-NAME/` links its own to
/// the default account's (`--add-claude-account`), so the sessions are shared
pub const CLAUDE_SESSIONS: &str = "projects";

/// where fx-microskills' installer keeps its releases, under the home folder: `current` leads to the installed one (its
/// `Layout.skills_share`)
pub const SKILLS_SHARE: &str = ".local/share/fx-microskills";

/// where wow (the way of working) installs its releases, under the home folder: `current` leads to the installed one;
/// inside the folder fx-microharness already guards, and nothing sandboxed writes there
pub const WOW_SHARE: &str = ".local/share/fx-agents/wow";

/// the second link beside `current` in [`SKILLS_SHARE`]: a harness started from the last-known-good install reads the
/// config entries through it; nothing under the user config is re-pointed, so only this link is declared (by `within`)
pub const LAST_KNOWN_GOOD_LINK: &str = "last-known-good";

/// the user config entries the installer links into `current`, each with whether it is a folder; a copy of
/// `CONFIG_LINKS` in fx-microskills' `skills/fx-agents-install/fx-agents-install.py`, the source of truth: a new config
/// link goes into both (their targets stay in `current`, in both installs)
pub const INSTALLER_LINKS: &[(&str, bool)] =
    &[("AGENTS.md", false), ("microspace.toml", false), ("SYSTEM-PROMPT.md", false), ("rules", true), ("skills", true), ("safe-scripts", true), ("unsafe-scripts", true)];

/// the declared links of `tiers` (this process's environment expands the paths), and a warning for each table or entry
/// ignored (since v8.10.0)
///
/// - **Only tier 2 counts:** the user's own `microspace.local.toml`; the table in any other file is ignored
/// - **An entry** is `"PATH" = { target = "TARGET" }` or, with no target, `"PATH" = {}` (declared by its path alone), and
///   may have `secret = "ok"`; a trailing `/` on the target (or on the path of a path-only entry) means a folder
/// - **The kind must match:** a target that is a folder without the `/`, or no folder with it, is ignored (a target
///   missing at start is kept); for a path-only entry the link's current target is judged
/// - **The suite's own links** come last: each `~/.claude-NAME/projects`, the installer's config links by target, and
///   `current` and `last-known-good` (and wow's `current`) by `within` their folder; one that is absent costs nothing
pub fn load(tiers: &[Tier]) -> (Vec<DeclaredLink>, Vec<String>) {
    load_with(tiers, &crate::toolbox_config::environ())
}

/// [`load`] with the environment given (`HOME`, `XDG_CONFIG_HOME` and the placeholders' variables)
pub fn load_with(tiers: &[Tier], env: &BTreeMap<String, String>) -> (Vec<DeclaredLink>, Vec<String>) {
    let mine = config_tiers::global_local_config_file();
    let (mut entries, mut warnings) = (Vec::new(), Vec::new());
    for tier in tiers {
        let Some(table) = tier.table.get("toolbox").and_then(|t| t.get("links")) else { continue };
        if tier.source != config_tiers::TIER_GLOBAL_LOCAL {
            warnings.push(format!("[toolbox.links] in {} is ignored: only your own {} declares links", tier.path.display(), mine.display()));
            continue;
        }
        let Some(table) = table.as_object() else {
            warnings.push(format!("[toolbox.links] in {} is ignored: it is not a table", tier.path.display()));
            continue;
        };
        for (raw, entry) in table {
            match entry_of(raw, entry, env) {
                Ok(link) => entries.push(link),
                Err(why) => warnings.push(format!("[toolbox.links] \"{}\" in {} is ignored: {why}", raw.escape_debug(), tier.path.display())),
            }
        }
    }
    entries.extend(own_links(env));
    (entries, warnings)
}

/// one entry of the table
fn entry_of(raw: &str, entry: &Value, env: &BTreeMap<String, String>) -> Result<DeclaredLink, String> {
    let Some(fields) = entry.as_object() else { return Err("an entry is a table: { target = \"...\" }, or {} for a link that may lead anywhere".into()) };
    if let Some(key) = fields.keys().find(|k| !matches!(k.as_str(), "target" | "secret")) {
        return Err(format!("unknown key {key} (an entry has target, and may have secret = \"ok\")"));
    }
    let target = match fields.get("target") {
        None => None,
        Some(Value::String(t)) => Some(t.as_str()),
        Some(_) => return Err("target is a string".into()),
    };
    let secret = match fields.get("secret") {
        None => None,
        Some(Value::String(s)) if s == "ok" => Some("ok".to_string()),
        Some(_) => return Err("secret takes only \"ok\"".into()),
    };
    if target.is_none() {
        path_only_roots_ok(raw)?;
    }
    let expand = |text: &str| -> Result<PathBuf, String> {
        let out = crate::policy::expand_placeholders(text, env).map_err(|e| format!("{text}: {e}"))?;
        if out.starts_with('/') { Ok(normalize(Path::new(&out))) } else { Err(format!("{text} is not an absolute path")) }
    };
    let path = expand(raw)?;
    if path.parent().is_none() {
        return Err("/ is not a link".into());
    }
    let expanded = target.map(expand).transpose()?;
    // the target the kind is judged against: the entry's, or the link's current one
    let (folder, judged) = match target {
        Some(t) => (t.ends_with('/'), expanded.clone()),
        None => (raw.ends_with('/'), std::fs::read_link(&path).is_ok().then(|| path.clone())),
    };
    if let Some(judged) = &judged {
        match std::fs::metadata(judged) {
            Ok(m) if m.is_dir() && !folder => return Err(format!("{} is a folder: a folder's target ends in /", judged.display())),
            Ok(m) if !m.is_dir() && folder => return Err(format!("{} is no folder: only a folder's target ends in /", judged.display())),
            _ => {}
        }
    }
    let target = expanded.map(|p| p.display().to_string());
    Ok(DeclaredLink { path: path.display().to_string(), target, within: None, secret })
}

/// a path-only entry's path must expand the same everywhere: the fenced set is Mac-wide, so `$/`, `$(tmp)/`, a
/// per-macrospace, per-microspace or per-agent root, and `${NAME}` are refused (`~/`, `$(user)/` and the user roots stay)
fn path_only_roots_ok(raw: &str) -> Result<(), String> {
    let refused = |what: &str| Err(format!("{what} expands differently per window, microspace or agent, so a path-only entry may not use it (use an absolute path, `~/`, `$(user)/` or a user root, or give a target)"));
    if raw.contains("${") {
        return refused("${NAME}");
    }
    if raw == "$" || raw.starts_with("$/") {
        return refused("`$/`");
    }
    if let Ok(Some((name, _))) = microprotocol_util::roots::split_root(raw) {
        if !PATH_ONLY_ROOTS.contains(&name) {
            return refused(&format!("`$({name})`"));
        }
    }
    Ok(())
}

/// the suite's own links: each `~/.claude-NAME/projects` to the default account's, then the installer's
fn own_links(env: &BTreeMap<String, String>) -> Vec<DeclaredLink> {
    let Some(home) = env.get("HOME").map(PathBuf::from) else { return Vec::new() };
    let shared = microprotocol_util::claude_accounts::default_dir(&home).join(CLAUDE_SESSIONS);
    let mut out: Vec<DeclaredLink> = std::fs::read_dir(&home).into_iter().flatten().flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with(".claude-")) && e.path().is_dir())
        .map(|e| to_target(&home.join(e.file_name()).join(CLAUDE_SESSIONS), &shared))
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.extend(installer_links(&home, env));
    out
}

fn to_target(path: &Path, target: &Path) -> DeclaredLink {
    DeclaredLink { path: path.display().to_string(), target: Some(target.display().to_string()), within: None, secret: None }
}

/// the installer's links that stand as links now (an absent one, or one that is no link, costs nothing): each user config
/// entry it links into `current`, by its target, and `current` by `within` its folder, since each install moves it (wow's
/// `current` too, by `within` [`WOW_SHARE`]); a source checkout's links lead elsewhere, so they still need lines of
/// their own
fn installer_links(home: &Path, env: &BTreeMap<String, String>) -> Vec<DeclaredLink> {
    // where the installer puts the user config: `$XDG_CONFIG_HOME`, else `~/.config`
    let base = env.get("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".config"));
    let config = base.join(microprotocol_util::locations::APP_DIR);
    let current = home.join(SKILLS_SHARE).join("current");
    let is_link = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
    let mut out: Vec<DeclaredLink> = INSTALLER_LINKS.iter()
        .map(|&(name, _)| to_target(&config.join(name), &current.join(name)))
        .filter(|l| is_link(Path::new(&l.path)))
        .collect();
    let wow = home.join(WOW_SHARE);
    let within = [
        (current, home.join(SKILLS_SHARE)),
        (home.join(SKILLS_SHARE).join(LAST_KNOWN_GOOD_LINK), home.join(SKILLS_SHARE)),
        (wow.join("current"), wow),
    ];
    for (link, folder) in within {
        if is_link(&link) {
            out.push(DeclaredLink { path: link.display().to_string(), target: None, within: Some(folder.display().to_string()), secret: None });
        }
    }
    out
}

/// `path` with `.` dropped and `..` taken lexically; `path` is absolute
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::from("/");
    for c in path.components() {
        match c {
            Component::Normal(name) => out.push(name),
            Component::ParentDir => {
                out.pop();
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(path: &str, target: &str) -> DeclaredLink {
        DeclaredLink { path: path.into(), target: Some(target.into()), within: None, secret: None }
    }

    #[test]
    fn links_round_trip_and_leave_the_secret_out_when_absent() {
        let list = vec![link("/a/b", "/c/d/"), DeclaredLink { secret: Some("ok".into()), ..link("/e", "/f") }];
        let text = links_to_json(&list);
        assert!(!text.contains("\"secret\":null"));
        assert_eq!(links_from_json(&text).unwrap(), list);
        assert_eq!(links_from_json("[]").unwrap(), vec![]);
    }

    #[test]
    fn a_relative_path_or_target_is_refused() {
        assert!(links_from_json(r#"[{"path":"a","target":"/b"}]"#).unwrap_err().contains("absolute"));
        assert!(links_from_json(r#"[{"path":"/a","target":"b"}]"#).unwrap_err().contains("absolute"));
        assert!(links_from_json("{").is_err());
    }

    #[test]
    fn a_path_only_entry_round_trips_and_needs_an_absolute_path() {
        let list = vec![DeclaredLink { path: "/a/b/".into(), target: None, within: None, secret: None }];
        let text = links_to_json(&list);
        assert!(!text.contains("target"));
        assert_eq!(links_from_json(&text).unwrap(), list);
        assert_eq!(links_from_json(r#"[{"path":"/a"}]"#).unwrap()[0].target, None);
        assert!(links_from_json(r#"[{"path":"a"}]"#).unwrap_err().contains("absolute"));
    }

    #[test]
    fn a_within_entry_round_trips_and_is_refused_with_a_target_or_a_relative_folder() {
        let list = vec![DeclaredLink { path: "/a/current/".into(), target: None, within: Some("/a".into()), secret: None }];
        let text = links_to_json(&list);
        assert!(!text.contains("target"));
        assert_eq!(links_from_json(&text).unwrap(), list);
        assert!(links_to_json(&[link("/x", "/y")]).find("within").is_none());
        assert!(links_from_json(r#"[{"path":"/a","target":"/b","within":"/c"}]"#).unwrap_err().contains("not both"));
        assert!(links_from_json(r#"[{"path":"/a","within":"c"}]"#).unwrap_err().contains("absolute"));
    }

    /// a tier holding `links`
    fn tier(source: &str, links: serde_json::Value) -> Tier {
        // the placeholders' roots must be frozen before the loader expands a path
        microprotocol_util::freeze_microspace(None);
        let table = serde_json::json!({ "toolbox": { "links": links } });
        Tier { source: source.into(), path: PathBuf::from(format!("/cfg/{source}.toml")), table: table.as_object().unwrap().clone() }
    }

    /// the loader over `tiers` with a home folder that holds none of the suite's links
    fn users(tiers: &[Tier]) -> (Vec<DeclaredLink>, Vec<String>) {
        let home = tempfile::tempdir().unwrap();
        let env = BTreeMap::from([("HOME".to_string(), home.path().display().to_string())]);
        load_with(tiers, &env)
    }

    #[test]
    fn the_users_own_entries_are_the_declared_links() {
        let (links, said) = users(&[tier(config_tiers::TIER_GLOBAL_LOCAL, serde_json::json!({
            "/a/rules": { "target": "/b/rules/" },
            "/a/x/../AGENTS.md": { "target": "/b/AGENTS.md", "secret": "ok" },
        }))]);
        assert!(said.is_empty(), "{said:?}");
        assert_eq!(links.len(), 2, "{links:?}");
        assert!(links.contains(&link("/a/rules", "/b/rules")), "{links:?}");
        assert!(links.contains(&DeclaredLink { secret: Some("ok".into()), ..link("/a/AGENTS.md", "/b/AGENTS.md") }), "{links:?}");
    }

    #[test]
    fn an_entry_whose_target_is_the_other_kind_is_said_and_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let (folder, file) = (dir.path().join("folder"), dir.path().join("file"));
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(&file, "x").unwrap();
        let (links, said) = users(&[tier(config_tiers::TIER_GLOBAL_LOCAL, serde_json::json!({
            "/a/folder-ok": { "target": format!("{}/", folder.display()) },
            "/a/file-ok": { "target": file.display().to_string() },
            "/a/folder-as-file": { "target": folder.display().to_string() },
            "/a/file-as-folder": { "target": format!("{}/", file.display()) },
        }))]);
        let mut kept: Vec<&str> = links.iter().map(|l| l.path.as_str()).collect();
        kept.sort();
        assert_eq!(kept, ["/a/file-ok", "/a/folder-ok"]);
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said.iter().any(|s| s.contains("folder-as-file") && s.contains("is a folder")), "{said:?}");
        assert!(said.iter().any(|s| s.contains("file-as-folder") && s.contains("is no folder")), "{said:?}");
    }

    #[test]
    fn a_path_only_entry_is_judged_by_the_links_current_target() {
        let dir = tempfile::tempdir().unwrap();
        let (folder, file) = (dir.path().join("folder"), dir.path().join("file"));
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(&file, "x").unwrap();
        let (to_folder, to_file) = (dir.path().join("to-folder"), dir.path().join("to-file"));
        std::os::unix::fs::symlink(&folder, &to_folder).unwrap();
        std::os::unix::fs::symlink(&file, &to_file).unwrap();
        let (b, c) = (to_file.display().to_string(), dir.path().join("absent"));
        let mut table = serde_json::Map::new();
        table.insert(format!("{}/", to_folder.display()), serde_json::json!({}));
        table.insert(b.clone(), serde_json::json!({ "secret": "ok" }));
        table.insert(c.display().to_string(), serde_json::json!({}));
        table.insert(to_folder.display().to_string(), serde_json::json!({}));
        table.insert(format!("{}/", to_file.display()), serde_json::json!({}));
        let (links, said) = users(&[tier(config_tiers::TIER_GLOBAL_LOCAL, Value::Object(table))]);
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said.iter().any(|s| s.contains("is a folder")), "{said:?}");
        assert!(said.iter().any(|s| s.contains("is no folder")), "{said:?}");
        assert!(links.iter().all(|l| l.target.is_none()), "{links:?}");
        assert!(links.iter().any(|l| l.path == b && l.secret.as_deref() == Some("ok")), "{links:?}");
        assert!(links.iter().any(|l| l.path == c.display().to_string()), "an absent link is kept: {links:?}");
    }

    #[test]
    fn a_path_only_path_may_use_only_roots_that_expand_the_same_everywhere() {
        let home = tempfile::tempdir().unwrap();
        let env = BTreeMap::from([("HOME".to_string(), home.path().display().to_string()), ("NAME".to_string(), "n".to_string())]);
        let path_only = |raw: &str| {
            let table = serde_json::json!({ raw: {} });
            let (links, said) = load_with(&[tier(config_tiers::TIER_GLOBAL_LOCAL, table)], &env);
            (links.iter().any(|l| l.target.is_none() && l.within.is_none() && !l.path.contains(".claude-")), said)
        };
        for raw in ["$/a", "$(tmp)/a", "$(microspace)/a", "$(microspace-config)/a", "$(macrospace)/a", "$(macrospace-config)/a", "$(microagent-config)/a", "/x/${NAME}/a"] {
            let (kept, said) = path_only(raw);
            assert!(!kept, "{raw}");
            assert!(said.iter().any(|s| s.contains("path-only entry may not use")), "{raw}: {said:?}");
        }
        for raw in ["~/a", "$(user)/b", "$(home)/b", "$(user-config)/c", "$(user-state)/d", "$(user-cache)/e", "/abs/f"] {
            let (kept, said) = path_only(raw);
            assert!(kept, "{raw}: {said:?}");
            assert!(said.is_empty(), "{raw}: {said:?}");
        }
        // the target form keeps every root
        for raw in ["$/a", "$(tmp)/a", "/x/${NAME}/a"] {
            let table = serde_json::json!({ raw: { "target": "/t/" } });
            let (links, said) = load_with(&[tier(config_tiers::TIER_GLOBAL_LOCAL, table)], &env);
            assert!(links.iter().any(|l| l.target.as_deref() == Some("/t")), "{raw}: {said:?}");
        }
    }

    #[test]
    fn a_table_in_any_other_file_is_said_and_ignored() {
        for source in [config_tiers::TIER_GLOBAL, config_tiers::TIER_MICROSPACE, config_tiers::TIER_LOCAL] {
            let (links, said) = users(&[tier(source, serde_json::json!({ "/a/rules": { "target": "/b/" } }))]);
            assert!(links.is_empty(), "{source}");
            assert_eq!(said.len(), 1, "{source}: {said:?}");
            assert!(said[0].contains("is ignored") && said[0].contains("only your own"), "{}", said[0]);
        }
    }

    #[test]
    fn a_bad_entry_is_said_and_ignored_and_the_rest_stand() {
        let (links, said) = users(&[tier(config_tiers::TIER_GLOBAL_LOCAL, serde_json::json!({
            "/ok": { "target": "/there/" },
            "/path-only": {},
            "/unknown": { "target": "/t", "follow": true },
            "relative": { "target": "/t" },
            "/relative-target": { "target": "t" },
            "/bad-secret": { "target": "/t", "secret": "yes" },
            "/not-a-table": "/t",
            "/": { "target": "/t" },
        }))]);
        let mut kept: Vec<&str> = links.iter().map(|l| l.path.as_str()).collect();
        kept.sort();
        assert_eq!(kept, ["/ok", "/path-only"]);
        assert_eq!(said.len(), 6, "{said:?}");
    }

    #[test]
    fn the_suites_own_links_count_when_they_stand_as_links() {
        let home = tempfile::tempdir().unwrap();
        let home_path = home.path().display().to_string();
        let env = BTreeMap::from([("HOME".to_string(), home_path.clone())]);
        // nothing linked yet: nothing declared
        assert!(load_with(&[], &env).0.is_empty());

        let share = home.path().join(SKILLS_SHARE);
        let version = share.join("1.2.3");
        std::fs::create_dir_all(&version).unwrap();
        let current = share.join("current");
        std::os::unix::fs::symlink(&version, &current).unwrap();
        let lkg = share.join(LAST_KNOWN_GOOD_LINK);
        std::os::unix::fs::symlink(&version, &lkg).unwrap();
        let config = home.path().join(".config").join(microprotocol_util::locations::APP_DIR);
        std::fs::create_dir_all(&config).unwrap();
        for name in ["AGENTS.md", "microspace.toml", "SYSTEM-PROMPT.md", "rules", "roles", "skills", "safe-scripts", "unsafe-scripts", "reported-scripts"] {
            std::os::unix::fs::symlink(current.join(name), config.join(name)).unwrap();
        }
        // one that is no link costs nothing, and neither does another account's absent folder
        std::fs::remove_file(config.join("skills")).unwrap();
        std::fs::create_dir(config.join("skills")).unwrap();
        std::fs::create_dir_all(home.path().join(".claude-work")).unwrap();

        let (links, said) = load_with(&[], &env);
        assert!(said.is_empty(), "{said:?}");
        let by_path = |p: &Path| links.iter().find(|l| Path::new(&l.path) == p).unwrap_or_else(|| panic!("{p:?} in {links:?}"));
        for name in ["AGENTS.md", "microspace.toml", "SYSTEM-PROMPT.md", "rules", "safe-scripts", "unsafe-scripts"] {
            let l = by_path(&config.join(name));
            assert_eq!(l.target.as_deref(), Some(current.join(name).to_str().unwrap()));
            assert!(l.within.is_none() && l.secret.is_none());
        }
        assert!(!links.iter().any(|l| Path::new(&l.path) == config.join("skills")), "{links:?}");
        // the installer no longer links these two (064216): a stale link left behind is not declared
        for name in ["roles", "reported-scripts"] {
            assert!(!links.iter().any(|l| Path::new(&l.path) == config.join(name)), "{name} in {links:?}");
        }
        let cur = by_path(&current);
        assert_eq!((cur.target.as_deref(), cur.within.as_deref()), (None, Some(share.to_str().unwrap())), "current is declared by within");
        let good = by_path(&lkg);
        assert_eq!((good.target.as_deref(), good.within.as_deref()), (None, Some(share.to_str().unwrap())), "last-known-good is declared by within");
        let sessions = by_path(&home.path().join(".claude-work").join(CLAUDE_SESSIONS));
        assert!(sessions.target.as_deref().unwrap().ends_with(&format!("/{CLAUDE_SESSIONS}")), "{sessions:?}");
    }

    #[test]
    fn wows_current_is_declared_by_within_its_own_folder() {
        let home = tempfile::tempdir().unwrap();
        let env = BTreeMap::from([("HOME".to_string(), home.path().display().to_string())]);
        let wow = home.path().join(WOW_SHARE);
        let version = wow.join("0.1.0");
        std::fs::create_dir_all(&version).unwrap();
        // absent link: nothing declared
        assert!(load_with(&[], &env).0.is_empty());
        let current = wow.join("current");
        std::os::unix::fs::symlink(&version, &current).unwrap();
        let (links, said) = load_with(&[], &env);
        assert!(said.is_empty(), "{said:?}");
        let l = links.iter().find(|l| Path::new(&l.path) == current).unwrap_or_else(|| panic!("{links:?}"));
        assert_eq!((l.target.as_deref(), l.within.as_deref()), (None, Some(wow.to_str().unwrap())));
        // a real folder named `current` is no link, so costs nothing
        std::fs::remove_file(&current).unwrap();
        std::fs::create_dir(&current).unwrap();
        assert!(load_with(&[], &env).0.is_empty());
    }

    #[test]
    fn the_wow_folder_is_fixed() {
        assert_eq!(WOW_SHARE, ".local/share/fx-agents/wow");
    }

    #[test]
    fn last_known_good_is_not_declared_while_it_is_absent() {
        let home = tempfile::tempdir().unwrap();
        let share = home.path().join(SKILLS_SHARE);
        let version = share.join("1.2.3");
        std::fs::create_dir_all(&version).unwrap();
        let current = share.join("current");
        std::os::unix::fs::symlink(&version, &current).unwrap();
        let env = BTreeMap::from([("HOME".to_string(), home.path().display().to_string())]);
        let (links, _) = load_with(&[], &env);
        assert!(links.iter().any(|l| Path::new(&l.path) == current), "{links:?}");
        assert!(!links.iter().any(|l| Path::new(&l.path) == share.join(LAST_KNOWN_GOOD_LINK)), "{links:?}");
    }

    #[test]
    fn xdg_config_home_moves_the_installers_config_links() {
        let home = tempfile::tempdir().unwrap();
        let xdg = tempfile::tempdir().unwrap();
        let current = home.path().join(SKILLS_SHARE).join("current");
        std::fs::create_dir_all(current.parent().unwrap()).unwrap();
        let config = xdg.path().join(microprotocol_util::locations::APP_DIR);
        std::fs::create_dir_all(&config).unwrap();
        std::os::unix::fs::symlink(current.join("rules"), config.join("rules")).unwrap();
        let env = BTreeMap::from([
            ("HOME".to_string(), home.path().display().to_string()),
            ("XDG_CONFIG_HOME".to_string(), xdg.path().display().to_string()),
        ]);
        let (links, _) = load_with(&[], &env);
        assert!(links.iter().any(|l| Path::new(&l.path) == config.join("rules")), "{links:?}");
    }

    #[test]
    fn the_feature_name_is_fixed() {
        assert_eq!(TOOLBOX_FEATURE_WITHIN_LINKS, "within-links");
        assert_eq!(TOOLBOX_FEATURE_SELF_LOADED_LINKS, "self-loaded-links");
        assert_eq!(TOOLBOX_FEATURE_INSTALLER_LINKS_FENCED, "installer-links-fenced");
        assert_eq!(FENCED_RECORDS_FOLDER, "$(user-state)/macroharness/fenced/");
        assert_eq!(TOOLBOX_FEATURE_PATH_ONLY_LINKS, "path-only-links");
        assert_eq!(TOOLBOX_FEATURE_LINKS, "declared-links");
    }
}

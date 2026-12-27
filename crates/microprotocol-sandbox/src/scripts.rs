//! Curated scripts: front matter, tiered loading, tool synthesis.
//!
//! Scripts resolve across the tiers in precedence order --- shipped, the
//! global config dotdir, the macrospace's config dir (in a macrospace), the
//! microspace dotdir --- and a name curated in more than one tier is a collision
//! naming both paths (fatal at startup, a tool error mid-session); a `.local`
//! directory replacing its shared twin, at one level, is the one exception.
//!
//! The SHIPPED tier is the built-in file/web tools (read-file, write-file,
//! edit-file, fetch-url, web-search, read-binary, ...), implemented inside
//! the toolbox binary, with their front matter embedded here. The global and
//! microspace tiers are script files in the dotdirs.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use microprotocol_util::locations;
use crate::config_tiers::{self, LevelPackages};
use microprotocol_util::pyjson::json_error;
use microprotocol_util::pyfmt::{dumps, py_str, repr, repr_str};

/// the one tool -> subdir mapping both the manifest and the runners share.
/// The reported tier (since v4.6.0, docs/reported-scripts.md) has its own
/// fallback primitive and directory, apart from safe and unsafe.
pub const SCRIPT_SUBDIRS: [(&str, &str); 3] = [("run-safe-script", "safe-scripts"),
                                               ("run-unsafe-script", "unsafe-scripts"),
                                               ("run-reported-script", REPORTED_SUBDIR)];

/// the reported tier's directory, at the global and microspace levels: a script in it
/// runs on the host with no prompt and has no `-unsandboxed` twin, and every run is logged
pub const REPORTED_SUBDIR: &str = "reported-scripts";

/// a tier directory's `.local` sibling (`reported-scripts` -> `reported-scripts.local`):
/// this machine's own scripts, kept out of git; a script of the same name replaces the shared one
pub fn local_subdir(subdir: &str) -> String {
    format!("{subdir}.local")
}

/// the tier a runner's scripts are curated in, as a run record names it
/// (`safe` and `unsafe` for the other two)
pub fn run_tier_for(tool: &str) -> microprotocol_util::audit::Tier {
    use microprotocol_util::audit::Tier;
    match subdir_for(tool) {
        REPORTED_SUBDIR => Tier::Reported,
        "unsafe-scripts" => Tier::Unsafe,
        _ => Tier::Safe,
    }
}

pub fn subdir_for(tool: &str) -> &'static str {
    SCRIPT_SUBDIRS.iter().find(|(t, _)| *t == tool).map(|(_, s)| *s).unwrap_or("safe-scripts")
}

/// script names that surface as tools under their own name plus their
/// -unsandboxed twins: the shipped file/web tools. a script with one of these
/// names gets NO manifest entry --- its tool definition says it all. The
/// file primitives (`FILE_MODE_SCRIPTS`) are own tools too, with no twin, and
/// the unsandboxed-only tools (`UNSANDBOXED_ONLY_SCRIPTS`) are offered only
/// under their `-unsandboxed` name: `has_own_tool` and `has_twin` say which
pub const OWN_TOOL_NAMES: [&str; 6] = ["read-file", "write-file", "edit-file", "fetch-url", "web-search", "read-binary"];

/// the shipped tier: (name, front matter) of each built-in tool, the file
/// primitives included (since v1.95.0).
pub const SHIPPED_SCRIPTS: [(&str, &str); 18] = [
    UNSANDBOXED_ONLY_SCRIPTS[0],
    UNSANDBOXED_ONLY_SCRIPTS[1],
    UNSANDBOXED_ONLY_SCRIPTS[2],
    UNSANDBOXED_ONLY_SCRIPTS[3],
    UNSANDBOXED_ONLY_SCRIPTS[4],
    UNSANDBOXED_ONLY_SCRIPTS[5],
    ("edit-file", include_str!("../shipped/edit-file.frontmatter")),
    ("fetch-url", include_str!("../shipped/fetch-url.frontmatter")),
    FILE_MODE_SCRIPTS[0],
    FILE_MODE_SCRIPTS[1],
    FILE_MODE_SCRIPTS[2],
    FILE_MODE_SCRIPTS[3],
    FILE_MODE_SCRIPTS[4],
    ("read-binary", include_str!("../shipped/read-binary.frontmatter")),
    ("read-file", include_str!("../shipped/read-file.frontmatter")),
    UNSANDBOXED_ONLY_SCRIPTS[6],
    ("web-search", include_str!("../shipped/web-search.frontmatter")),
    ("write-file", include_str!("../shipped/write-file.frontmatter")),
];

/// the file primitives (docs/file-sessions.md): (name, front matter), in
/// the shipped tier with the others. Own tools with no `-unsandboxed`
/// twin: what they do needs no host access, and the toolbox refuses a twin
/// in file mode. `file-list` and `file-search` read only, a file session's
/// `ls` and `grep` (it has no shell)
pub const FILE_MODE_SCRIPTS: [(&str, &str); 5] = [
    ("file-create", include_str!("../shipped/file-create.frontmatter")),
    ("file-duplicate", include_str!("../shipped/file-duplicate.frontmatter")),
    ("file-list", include_str!("../shipped/file-list.frontmatter")),
    ("file-rename", include_str!("../shipped/file-rename.frontmatter")),
    ("file-search", include_str!("../shipped/file-search.frontmatter")),
];

/// the shipped tools with NO sandboxed form (since v4.2.0): (name, front
/// matter), in the shipped tier with the others. The model is offered each only
/// as `<name>-unsandboxed`, never under the bare name: what they do (a Chrome
/// run) is allowed only behind the human's y/N, every call, so there is no
/// sandboxed twin to fall back on. The kind decides this, not the name's suffix:
/// see `is_unsandboxed_only`, `needs_human_approval`, `unsandboxed_only_refusal`
/// and `unsafe_tool_definitions`. They are not for a file session
/// (`is_unsandboxed_only` is how a front end of the tool list tells).
/// In name order, as `SHIPPED_SCRIPTS` is. The `chrome-…` tools (since
/// fx-microprotocol 5.7.0) drive a real, visible Chrome (arch's
/// `docs/chrome-driving-design.md`) and take no pass: see `NO_PASS_SCRIPTS`
pub const UNSANDBOXED_ONLY_SCRIPTS: [(&str, &str); 7] = [
    ("chrome-act", include_str!("../shipped/chrome-act.frontmatter")),
    ("chrome-close", include_str!("../shipped/chrome-close.frontmatter")),
    ("chrome-open", include_str!("../shipped/chrome-open.frontmatter")),
    ("chrome-read", include_str!("../shipped/chrome-read.frontmatter")),
    ("chrome-screenshot", include_str!("../shipped/chrome-screenshot.frontmatter")),
    ("chrome-tabs", include_str!("../shipped/chrome-tabs.frontmatter")),
    // the headless one-shot (`browse-website` before v6.7.0, see `RENAMED_TOOLS`)
    ("render-web-page", include_str!("../shipped/render-web-page.frontmatter")),
];

/// the harness's own tools that move into the toolbox (docs/tools-in-toolbox.md, toolbox
/// protocol 12): (name, front matter), in name order. Each runs as a toolbox built-in,
/// a child process; one whose front matter has `asks-harness: <kind>` gets the ask
/// channel (`microprotocol::tool_ask`). Apart from `SHIPPED_SCRIPTS` until the toolbox
/// and the harness that take them are released together: nothing here is offered yet.
/// The macro harness's slash tools are here (each asks with a `line`), and so is
/// `harness-command`, the one built-in every command's tool runs (never offered under its
/// own name, only run behind each command's tool); the other slash-command tools are not
/// here: they come from the harness's commands table
pub const HARNESS_TOOL_SCRIPTS: [(&str, &str); 22] = [
    ("agent-archive", include_str!("../shipped/agent-archive.frontmatter")),
    ("agent-relink", include_str!("../shipped/agent-relink.frontmatter")),
    ("agent-sleep", include_str!("../shipped/agent-sleep.frontmatter")),
    ("agent-sleep-idle", include_str!("../shipped/agent-sleep-idle.frontmatter")),
    ("agent-wake", include_str!("../shipped/agent-wake.frontmatter")),
    ("ask-human", include_str!("../shipped/ask-human.frontmatter")),
    ("ask-yes-no", include_str!("../shipped/ask-yes-no.frontmatter")),
    ("carry-on-agent", include_str!("../shipped/carry-on-agent.frontmatter")),
    ("end-agent", include_str!("../shipped/end-agent.frontmatter")),
    ("harness-command", include_str!("../shipped/harness-command.frontmatter")),
    ("list-agents", include_str!("../shipped/list-agents.frontmatter")),
    ("mail-deliver", include_str!("../shipped/mail-deliver.frontmatter")),
    ("mail-mover-restart", include_str!("../shipped/mail-mover-restart.frontmatter")),
    ("mail-recipient", include_str!("../shipped/mail-recipient.frontmatter")),
    ("microspace-list", include_str!("../shipped/microspace-list.frontmatter")),
    ("microspace-new", include_str!("../shipped/microspace-new.frontmatter")),
    ("output-show", include_str!("../shipped/output-show.frontmatter")),
    ("resume-start", include_str!("../shipped/resume-start.frontmatter")),
    ("set-pacing", include_str!("../shipped/set-pacing.frontmatter")),
    ("set-progress", include_str!("../shipped/set-progress.frontmatter")),
    ("start-agent", include_str!("../shipped/start-agent.frontmatter")),
    ("stop-agent-after-turn", include_str!("../shipped/stop-agent-after-turn.frontmatter")),
];

/// shipped tools that were renamed: (the old name, the current one). The old
/// name is no longer offered, but is still recognised for one release, so
/// anything persisted under it (a pass, an approval rule, a record) still
/// matches: `is_unsandboxed_only`, `needs_human_approval`,
/// `unsandboxed_only_refusal` and `has_own_tool` take it as the current name
/// (since v6.7.0: `browse-website` is `render-web-page`). A harness matching a
/// persisted tool name compares `current_name`s
pub const RENAMED_TOOLS: [(&str, &str); 1] = [("browse-website", "render-web-page")];

/// a tool's current name: the new name of a renamed one (`RENAMED_TOOLS`) given
/// its old bare name, and `name` as it is for any other. Bare names only: take
/// the `-unsandboxed` suffix off first, or use `current_tool_name`
pub fn current_name(name: &str) -> &str {
    RENAMED_TOOLS.iter().find(|(old, _)| *old == name).map_or(name, |(_, new)| new)
}

/// `current_name` for the name the model calls: the suffix, if any, kept
pub fn current_tool_name(name: &str) -> String {
    match name.strip_suffix(UNSANDBOXED_SUFFIX) {
        Some(base) => format!("{}{UNSANDBOXED_SUFFIX}", current_name(base)),
        None => current_name(name).to_string(),
    }
}

/// the old `-unsandboxed` twin names that are aliases for one release (since
/// v7.2.0, docs/tool-surface.md): (the alias, its base tool, the `unsandboxed`
/// value forced on the call). The twin of an unsafe script is not listed: it
/// has the suffix, so `twin_alias` finds it. `RENAMED_TOOLS` maps a name to a
/// name; this maps an alias to a base AND a value
pub const TOOL_ALIASES: [(&str, &str, bool); 16] = [
    ("run-shell-unsandboxed", "run-shell", true),
    ("read-file-unsandboxed", "read-file", true),
    ("write-file-unsandboxed", "write-file", true),
    ("edit-file-unsandboxed", "edit-file", true),
    ("read-binary-unsandboxed", "read-binary", true),
    ("fetch-url-unsandboxed", "fetch-url", true),
    ("web-search-unsandboxed", "web-search", true),
    ("release-gate-unsandboxed", "release-gate", true),
    ("run-unsafe-script-unsandboxed", "run-unsafe-script", true),
    ("chrome-open-unsandboxed", "chrome-open", true),
    ("chrome-read-unsandboxed", "chrome-read", true),
    ("chrome-act-unsandboxed", "chrome-act", true),
    ("chrome-screenshot-unsandboxed", "chrome-screenshot", true),
    ("chrome-tabs-unsandboxed", "chrome-tabs", true),
    ("chrome-close-unsandboxed", "chrome-close", true),
    ("render-web-page-unsandboxed", "render-web-page", true),
];

/// the base tool and the forced `unsandboxed` value of an old twin name: a
/// name in `TOOL_ALIASES`, or any other name ending in `-unsandboxed` (the
/// twin of a curated unsafe script, which is no fixed list). `None` for every
/// other name, and for a bare `-unsandboxed`. An explicit `false` on a call by
/// an alias is overridden by the value here, never a sandboxed run
pub fn twin_alias(name: &str) -> Option<(&str, bool)> {
    if let Some((_, base, forced)) = TOOL_ALIASES.iter().find(|(alias, _, _)| *alias == name) {
        return Some((base, *forced));
    }
    name.strip_suffix(UNSANDBOXED_SUFFIX).filter(|base| !base.is_empty()).map(|base| (base, true))
}

/// the unsandboxed-only tools that take NO pass: the harness's five-minute
/// pass for every unsandboxed call must not cover them, and an open pass must
/// not let one through, so each call asks the human (a call that opens Chrome
/// would otherwise go ungated after one `5` on an unrelated command). Every
/// name is in `UNSANDBOXED_ONLY_SCRIPTS`; ask `takes_pass`, not the list
pub const NO_PASS_SCRIPTS: [&str; 6] = [
    "chrome-act", "chrome-close", "chrome-open", "chrome-read", "chrome-screenshot", "chrome-tabs",
];

/// the read-only `chrome-…` tools a per-site read pass may cover: at a
/// per-call prompt for one of them (or for a `chrome-act` `scroll`, see
/// `read_pass_covers`) the human may answer once to approve those calls on
/// that one host until the Chrome session ends. `chrome-read` and
/// `chrome-screenshot` take a required `host` for it, as `chrome-act` does;
/// `chrome-tabs` has none (it lists every tab), so its pass is per Chrome
/// session: once any read pass is granted, `chrome-tabs` is covered until the
/// session ends. Every name is in `NO_PASS_SCRIPTS`: the read pass is a
/// different, narrower grant than the five-minute pass, and the prompt that
/// offers it is the harness's
pub const SITE_READ_PASS_SCRIPTS: [&str; 3] = ["chrome-read", "chrome-screenshot", "chrome-tabs"];

/// the `chrome-act` actions a per-site read pass covers (they change nothing
/// on the page); every other action (`click`, `type`, `key`, `select`, `back`,
/// and any this build doesn't know) always asks
pub const SITE_READ_PASS_ACTIONS: [&str; 1] = ["scroll"];

/// whether the read pass may cover this call: true for a tool of
/// `SITE_READ_PASS_SCRIPTS`, and for `chrome-act` whose `action` argument is
/// one of `SITE_READ_PASS_ACTIONS`; false for every other call (`click`,
/// `type`, `key`, `select`, `back`, an action that is absent, not a string or
/// not known, and every other tool). `name` is the bare or the
/// `-unsandboxed` name the model calls, as for `takes_pass`; `arguments` is
/// the call's arguments, an object. It says whether the call is of the
/// covered kind, not whether the human has granted the pass for this host or
/// session: that state is the harness's
pub fn read_pass_covers(name: &str, arguments: &serde_json::Value) -> bool {
    let base = name.strip_suffix(UNSANDBOXED_SUFFIX).unwrap_or(name);
    match base {
        "chrome-act" => arguments.get("action").and_then(|a| a.as_str()).is_some_and(|a| SITE_READ_PASS_ACTIONS.contains(&a)),
        _ => SITE_READ_PASS_SCRIPTS.contains(&base),
    }
}

/// whether a five-minute pass may cover a call of this tool: false for a tool
/// of `NO_PASS_SCRIPTS`, true for every other name (a curated script, another
/// shipped tool, `render-web-page`, a name that is no tool). `name` is the bare
/// name or the `-unsandboxed` name the model calls
pub fn takes_pass(name: &str) -> bool {
    let base = name.strip_suffix(UNSANDBOXED_SUFFIX).unwrap_or(name);
    !NO_PASS_SCRIPTS.contains(&base)
}

/// the display path of a shipped script (no file exists: the toolbox binary runs it)
pub fn shipped_path(name: &str) -> PathBuf {
    PathBuf::from(format!("<built into fx-microtoolbox>/{name}"))
}

/// a script with its own tool, or its -unsandboxed twin's: a shipped
/// file/web tool, its twin, or a file primitive (which has no twin).
pub fn has_own_tool(name: &str) -> bool {
    OWN_TOOL_NAMES.contains(&name.strip_suffix("-unsandboxed").unwrap_or(name)) || is_file_primitive(name)
        || name.strip_suffix(UNSANDBOXED_SUFFIX).is_some_and(is_unsandboxed_only)
}

/// (since v7.3.0) the name of the `unsandboxed` parameter every tool that runs either way takes
pub const UNSANDBOXED_PARAM: &str = "unsandboxed";

/// the suffix of a tool's unsandboxed form
pub const UNSANDBOXED_SUFFIX: &str = "-unsandboxed";

/// a shipped tool with no sandboxed form (`UNSANDBOXED_ONLY_SCRIPTS`), by its
/// BARE name: `render-web-page` and the `chrome-…` tools are, and so is the
/// old name of a renamed one (`browse-website`, see `RENAMED_TOOLS`);
/// `render-web-page-unsandboxed` (the name the model is offered and calls) is
/// not, and no other name is
pub fn is_unsandboxed_only(name: &str) -> bool {
    let name = current_name(name);
    UNSANDBOXED_ONLY_SCRIPTS.iter().any(|(n, _)| *n == name)
}

/// whether a call needs the human's y/N: an unsandboxed run, and any run of an
/// unsandboxed-only tool whatever the call says --- `base` is the tool's bare
/// name, `sandboxed` the call's flag. The kind decides, so the flag cannot turn
/// the approval off
pub fn needs_human_approval(base: &str, sandboxed: bool) -> bool {
    !sandboxed || is_unsandboxed_only(base)
}

/// the error result for a call to the bare name of an unsandboxed-only tool
/// (None for any other name): it is not offered, so it is unknown
pub fn unsandboxed_only_refusal(name: &str) -> Option<String> {
    is_unsandboxed_only(name).then(|| {
        format!("error: unknown tool {} --- it has no sandboxed form; it is offered only as {}",
                repr_str(name), repr_str(&format!("{}{UNSANDBOXED_SUFFIX}", current_name(name))))
    })
}

/// whether a tool has an `-unsandboxed` twin: the shipped file/web tools
/// do, the file primitives don't (and neither does a name that is a twin)
pub fn has_twin(name: &str) -> bool {
    OWN_TOOL_NAMES.contains(&name)
}

/// one of the file primitives (`FILE_MODE_SCRIPTS`), by its own name
pub fn is_file_primitive(name: &str) -> bool {
    FILE_MODE_SCRIPTS.iter().any(|(n, _)| *n == name)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScriptArgument {
    /// the argument's key in the run-*-script `arguments` object
    pub name: String,
    /// shown in the manifest so the model passes the right thing
    pub description: String,
    /// JSON-schema type: "string" | "integer" | "boolean" | "array"
    pub arg_type: String,
    /// required args land in the synthesized schema's required[]
    pub required: bool,
    /// array element type (array only): a type name, or a full JSON-schema object
    pub items: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InjectedArgument {
    /// the request key the harness adds before dispatch
    pub name: String,
    /// where the harness reads it from, e.g. "credentials/web-search"
    pub source: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrustedScript {
    pub name: String,
    pub description: String,
    /// resolved script path: run-*-script executes exactly this (shipped: a display path)
    pub path: PathBuf,
    /// "shipped" | "global" | "microspace" --- which tier it came from
    pub source: String,
    /// seconds; the runner kills the process group past this
    pub timeout: u64,
    pub arguments: Vec<ScriptArgument>,
    /// non-empty = the script reads standard input; the text says what it expects
    pub stdin: String,
    /// non-empty = the script writes standard output; the text says what it returns
    pub stdout: String,
    /// harness supplies, AI never sees
    pub injected: Vec<InjectedArgument>,
    /// a built-in tool of the toolbox binary (the shipped tier)
    pub builtin: bool,
    /// RETIRED (v4.6.0): `report: true`, which logged a run of a safe or unsafe script.
    /// Still parsed so an old script loads; the `reported-scripts/` directory decides now,
    /// and the toolbox ignores this. The model never sees it
    pub report: bool,
    /// RETIRED: the front matter has a `report:` key (of any value): the toolbox warns
    /// with [`report_deprecation`] and ignores it
    pub report_key: bool,
    /// front matter `always: true`: the tool is always loaded, never deferred behind tool search
    /// (default false)
    pub always: bool,
    /// front matter `when:`: the one-line "when to use it" of a deferred tool, clipped to one line
    /// of at most [`WHEN_MAX_CHARS`] characters (default empty: the harness derives one)
    pub when: String,
    /// (since v6.9.0) front matter `notify: true`: the human is notified of each run (a push to the phones
    /// and a banner on the Mac, recorded as a `notification` `alerted`). Only the **reported** tier acts on
    /// it, as the directory decides the tier, which this crate does not know: the toolbox adds a line saying
    /// the human is notified of each run to the tool's description for a reported script that has it, and ignores it
    /// on any other. Default false
    pub notify: bool,
    /// (since v7.3.0) front matter `approve: true`: every call needs the human's y/N. It raises the
    /// script's gate and never lowers it: `approve: false` and no key are the same (the tier decides).
    /// Default false
    pub approve: bool,
}

/// the longest `when:` line kept, in characters (a longer one is cut and ends in `...`)
pub const WHEN_MAX_CHARS: usize = 120;

/// one tier of curated scripts
#[derive(Debug, Clone, PartialEq)]
pub enum ScriptTier {
    /// the built-in tools compiled into the toolbox (only under unsafe-scripts)
    Shipped,
    Dir(PathBuf),
}

/// where a runner's scripts live, in precedence order: shipped, then the global
/// config dotdir, then the macrospace's (`$(macrospace-config)/`, when the microspace
/// is in a macrospace and is not anonymous), then the microspace's. A name curated at
/// two levels is a [`ScriptCollisionError`], so the order decides nothing but the
/// message. The scratch macrospace has no script tier of its own (`locations::macrospace_level_dir`).
/// Each level's `[level] packages` folders are read from the session's config files and come just before
/// the level's own; an error is a bad `[level] packages` key or a missing folder, naming the key and the file
pub fn script_dirs(subdir: &str) -> Result<Vec<(ScriptTier, String)>, String> {
    let dotdir = locations::microspace_dotdir();
    // an anonymous session keeps its state outside the folder, and the folder's macrospace plays no part
    let macrospace = if dotdir.starts_with(locations::microspace_root()) { locations::macrospace_level_dir() } else { None };
    script_dirs_loading(subdir, &locations::config_dir(), &dotdir, macrospace.as_deref())
}

/// [`script_dirs`] with the user config directory, the microspace's dotdir and the macrospace's config directory given
/// (the packages are read from those; the global script folder is still `locations::config_dir()`'s)
pub fn script_dirs_loading(subdir: &str, user_config: &Path, dotdir: &Path, macrospace_config: Option<&Path>) -> Result<Vec<(ScriptTier, String)>, String> {
    let packages = config_tiers::level_packages(user_config, macrospace_config, dotdir)?;
    Ok(script_dirs_packaged(subdir, dotdir, macrospace_config, &packages))
}

/// [`script_dirs`] with the microspace's dotdir and the macrospace's config directory given
pub fn script_dirs_in(subdir: &str, dotdir: &Path, macrospace_config: Option<&Path>) -> Vec<(ScriptTier, String)> {
    script_dirs_packaged(subdir, dotdir, macrospace_config, &LevelPackages::default())
}

/// [`script_dirs_in`] with each level's installed package folders (`[level] packages`): a level's package
/// folders come just before the level's own, labeled `<level> package`, and are laid out as a level folder is.
/// A name curated in a package and at any level is a [`ScriptCollisionError`] in `load_scripts`, naming both files
pub fn script_dirs_packaged(subdir: &str, dotdir: &Path, macrospace_config: Option<&Path>, packages: &LevelPackages) -> Vec<(ScriptTier, String)> {
    let mut tiers = Vec::new();
    if subdir == "unsafe-scripts" {
        tiers.push((ScriptTier::Shipped, "shipped".to_string()));
    }
    let mut level = |pkgs: &[PathBuf], own: PathBuf, label: &str| {
        for pkg in pkgs {
            tiers.push((ScriptTier::Dir(pkg.join(subdir)), format!("{label} package")));
        }
        tiers.push((ScriptTier::Dir(own), label.to_string()));
    };
    level(&packages.user, locations::config_dir().join(subdir), "global");
    if let Some(dir) = macrospace_config {
        level(&packages.macrospace, dir.join(subdir), "macrospace");
    }
    level(&packages.microspace, dotdir.join(subdir), "microspace");
    tiers
}

pub fn script_dirs_for(tool: &str) -> Result<Vec<(ScriptTier, String)>, String> {
    script_dirs(subdir_for(tool))
}

/// existence + readability in one probe: a stat-only check lies under the
/// sandbox profile (file-read-metadata is allowed globally).
pub fn readable(path: &Path) -> bool {
    use std::io::Read;
    match std::fs::File::open(path) {
        Ok(mut f) => {
            let mut buf = [0u8; 1];
            f.read(&mut buf).is_ok()
        }
        Err(_) => false,
    }
}

/// front-matter value as a string: a list (legal in the grammar) is joined.
pub fn meta_str(meta: &Map<String, Value>, key: &str, fallback: &str) -> String {
    match meta.get(key) {
        Some(Value::Array(items)) => items.iter().map(py_str).collect::<Vec<_>>().join(", "),
        Some(Value::String(s)) => s.clone(),
        _ => fallback.to_string(),
    }
}

fn marker_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\s*[#/]+[ \t]?").unwrap())
}

fn is_marker(line: &str) -> bool {
    line.trim().trim_start_matches(['#', '/', ' ']) == "---"
}

/// front matter inside # or // comments (optional shebang, then a '---'
/// block): comment prefixes are stripped and the block parsed as YAML. no
/// block or unterminated -> {}. invalid YAML is an error (the script is skipped).
pub fn parse_comment_front_matter(text: &str) -> Result<Map<String, Value>, String> {
    let lines: Vec<&str> = text.lines().collect();
    let Some(start) = lines.iter().position(|l| is_marker(l)) else { return Ok(Map::new()) };
    if lines[..start].iter().any(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#') && !l.trim_start().starts_with("//")) {
        return Ok(Map::new());
    }
    let Some(end) = (start + 1..lines.len()).find(|i| is_marker(lines[*i])) else { return Ok(Map::new()) };
    let block: Vec<String> = lines[start + 1..end].iter().map(|l| marker_re().replace(l, "").into_owned()).collect();
    let block = block.join("\n");
    match yaml_to_json(&block) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Ok(Map::new()),
        Err(e) => Err(format!("invalid YAML in script front matter --- {e}\n{block}")),
    }
}

/// parse one YAML document (YAML 1.1 core scalars, as PyYAML's safe_load)
pub fn yaml_to_json(text: &str) -> Result<Value, String> {
    let mut loader = YamlLoader::default();
    yaml_rust2::parser::Parser::new_from_str(text).load(&mut loader, true).map_err(|e| e.to_string())?;
    Ok(loader.docs.into_iter().next().map(|d| yaml_value(&d)).unwrap_or(Value::Null))
}

/// yaml-rust2's loader, except that a duplicate mapping key is not an error:
/// PyYAML's safe_load keeps the LAST value (at the key's first position)
#[derive(Default)]
struct YamlLoader {
    docs: Vec<yaml_rust2::Yaml>,
    stack: Vec<(yaml_rust2::Yaml, usize)>,
    keys: Vec<Option<yaml_rust2::Yaml>>,
    anchors: std::collections::HashMap<usize, yaml_rust2::Yaml>,
}

impl YamlLoader {
    fn insert(&mut self, node: yaml_rust2::Yaml, anchor: usize) {
        use yaml_rust2::Yaml;
        if anchor > 0 {
            self.anchors.insert(anchor, node.clone());
        }
        match self.stack.last_mut() {
            None => self.stack.push((node, anchor)),
            Some((Yaml::Array(items), _)) => items.push(node),
            Some((Yaml::Hash(map), _)) => {
                let slot = self.keys.last_mut().expect("a mapping has a key slot");
                match slot.take() {
                    None => *slot = Some(node),
                    Some(key) => match map.get_mut(&key) {
                        Some(existing) => *existing = node,
                        None => {
                            map.insert(key, node);
                        }
                    },
                }
            }
            Some(_) => {}
        }
    }
}

impl yaml_rust2::parser::MarkedEventReceiver for YamlLoader {
    fn on_event(&mut self, ev: yaml_rust2::parser::Event, _mark: yaml_rust2::scanner::Marker) {
        use yaml_rust2::parser::Event;
        use yaml_rust2::scanner::TScalarStyle;
        use yaml_rust2::Yaml;
        match ev {
            Event::DocumentEnd => {
                let doc = self.stack.pop().map(|(d, _)| d).unwrap_or(Yaml::BadValue);
                self.docs.push(doc);
            }
            Event::SequenceStart(anchor, _) => self.stack.push((Yaml::Array(Vec::new()), anchor)),
            Event::MappingStart(anchor, _) => {
                self.stack.push((Yaml::Hash(yaml_rust2::yaml::Hash::new()), anchor));
                self.keys.push(None);
            }
            Event::SequenceEnd | Event::MappingEnd => {
                if matches!(ev, Event::MappingEnd) {
                    self.keys.pop();
                }
                if let Some((node, anchor)) = self.stack.pop() {
                    self.insert(node, anchor);
                }
            }
            Event::Scalar(v, style, anchor, tag) => {
                let node = match (style, tag) {
                    (TScalarStyle::Plain, Some(tag)) if tag.handle == "tag:yaml.org,2002:" => match tag.suffix.as_str() {
                        "bool" => match v.as_str() {
                            "true" | "True" | "TRUE" => Yaml::Boolean(true),
                            "false" | "False" | "FALSE" => Yaml::Boolean(false),
                            _ => Yaml::BadValue,
                        },
                        "int" => v.parse::<i64>().map(Yaml::Integer).unwrap_or(Yaml::BadValue),
                        "float" => if v.parse::<f64>().is_ok() { Yaml::Real(v) } else { Yaml::BadValue },
                        "null" => if v == "~" || v == "null" { Yaml::Null } else { Yaml::BadValue },
                        _ => Yaml::String(v),
                    },
                    (TScalarStyle::Plain, None) => Yaml::from_str(&v),
                    _ => Yaml::String(v),
                };
                self.insert(node, anchor);
            }
            Event::Alias(id) => {
                let node = self.anchors.get(&id).cloned().unwrap_or(Yaml::BadValue);
                self.insert(node, 0);
            }
            _ => {}
        }
    }
}

fn yaml_value(y: &yaml_rust2::Yaml) -> Value {
    use yaml_rust2::Yaml;
    match y {
        // PyYAML (YAML 1.1) floats need a dot and a signed exponent: `1e3` stays text there
        Yaml::Real(s) if pyyaml_float_re().is_match(s) => s.replace('_', "").parse::<f64>().ok()
            .and_then(serde_json::Number::from_f64).map(Value::Number).unwrap_or_else(|| Value::String(s.clone())),
        Yaml::Real(s) => Value::String(s.clone()),
        Yaml::Integer(i) => json!(i),
        Yaml::String(s) => match s.as_str() {
            // PyYAML is YAML 1.1: these plain scalars are booleans there
            "yes" | "Yes" | "YES" | "on" | "On" | "ON" => Value::Bool(true),
            "no" | "No" | "NO" | "off" | "Off" | "OFF" => Value::Bool(false),
            _ => Value::String(s.clone()),
        },
        Yaml::Boolean(b) => Value::Bool(*b),
        Yaml::Array(items) => Value::Array(items.iter().map(yaml_value).collect()),
        Yaml::Hash(h) => Value::Object(h.iter().map(|(k, v)| (yaml_key(k), yaml_value(v))).collect()),
        Yaml::Alias(_) | Yaml::Null | Yaml::BadValue => Value::Null,
    }
}

/// PyYAML's implicit float resolver (the decimal forms; `.inf`/`.nan` have no JSON value)
fn pyyaml_float_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(?:[-+]?[0-9][0-9_]*\.[0-9_]*(?:[eE][-+][0-9]+)?|\.[0-9_]+(?:[eE][-+][0-9]+)?)$").unwrap())
}

fn yaml_key(y: &yaml_rust2::Yaml) -> String {
    match yaml_value(y) {
        Value::String(s) => s,
        other => py_str(&other),
    }
}

/// front-matter `timeout:` in seconds, default 600; an unparseable value is an
/// explicit error, not a silent fallback hiding a typo.
pub fn script_timeout(raw: Option<&Value>, path: &Path) -> Result<u64, String> {
    match raw {
        None | Some(Value::Null) => return Ok(600),
        Some(Value::Number(n)) => {
            if let Some(n) = n.as_u64().filter(|n| *n > 0) {
                return Ok(n);
            }
        }
        Some(Value::String(s)) if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) => {
            if let Ok(n) = s.parse::<u64>() {
                if n > 0 {
                    return Ok(n);
                }
            }
        }
        _ => {}
    }
    Err(format!("curated script {} has an invalid `timeout:` {} --- expected a positive integer of seconds \
                 (or remove the key for the 600 default)", path.display(), repr(raw.unwrap_or(&Value::Null))))
}

/// front-matter `report:` (RETIRED, still parsed so an old script loads), default
/// false; anything but `true` or `false` is still an explicit error (the script is
/// skipped), as it was when a typo must not leave a run unlogged.
pub fn script_report(raw: Option<&Value>, path: &Path) -> Result<bool, String> {
    match raw {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(report)) => Ok(*report),
        Some(other) => Err(format!("curated script {} has an invalid `report:` {} --- expected true or false \
                                    (or remove the key for the false default)", path.display(), repr(other))),
    }
}

/// the warning for a script whose front matter still has the retired `report:` key
/// (`TrustedScript::report_key`): the directory `reported-scripts/` makes a script reported
pub fn report_deprecation(path: &Path) -> String {
    format!("curated script {} has a `report:` key --- retired and ignored; move the script into \
             `{REPORTED_SUBDIR}/` to have its runs logged, and delete the key", path.display())
}

fn arg_name_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z][A-Za-z0-9_-]*$").unwrap())
}

fn arg_type(name: &str) -> &'static str {
    match name {
        "integer" => "integer",
        "boolean" => "boolean",
        "array" => "array",
        _ => "string",
    }
}

/// one front-matter `args:` entry; None when malformed --- skipped, not fatal.
pub fn script_argument(entry: &Value) -> Option<ScriptArgument> {
    let map = entry.as_object()?;
    let name = py_str(map.get("name")?);
    if !arg_name_re().is_match(&name) {
        return None;
    }
    // `arg-type` is the key (a block-style `type:` reads as a mypy type comment)
    let declared = map.get("arg-type").map(py_str).unwrap_or_else(|| "string".into());
    let items = match map.get("items") {
        Some(Value::Object(schema)) => Value::Object(schema.clone()),
        Some(Value::String(t)) => Value::String(arg_type(t).into()),
        None => Value::String("string".into()),
        Some(_) => Value::String("string".into()),
    };
    Some(ScriptArgument {
        name,
        description: map.get("description").map(py_str).unwrap_or_default(),
        arg_type: arg_type(&declared).into(),
        required: map.get("required").map(microprotocol_util::pyfmt::truthy).unwrap_or(false),
        items,
    })
}

pub fn script_arguments(raw: Option<&Value>) -> Vec<ScriptArgument> {
    match raw {
        Some(Value::Array(entries)) => entries.iter().filter_map(script_argument).collect(),
        _ => Vec::new(),
    }
}

/// front-matter `injected:` (list of {name, source}); malformed entries skipped.
pub fn script_injected(raw: Option<&Value>) -> Vec<InjectedArgument> {
    let Some(Value::Array(entries)) = raw else { return Vec::new() };
    entries
        .iter()
        .filter_map(|e| {
            let m = e.as_object()?;
            let name = py_str(m.get("name")?);
            let source = py_str(m.get("source")?);
            arg_name_re().is_match(&name).then_some(InjectedArgument { name, source })
        })
        .collect()
}

/// the front matter's `always:`: a boolean, absent or null is false
pub fn script_always(raw: Option<&Value>, path: &Path) -> Result<bool, String> {
    match raw {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(always)) => Ok(*always),
        Some(other) => Err(format!("curated script {} has an invalid `always:` {} --- expected true or false \
                                    (or remove the key for the false default)", path.display(), repr(other))),
    }
}

/// the front matter's `notify:` (since v6.9.0): a boolean, absent or null is false
pub fn script_notify(raw: Option<&Value>, path: &Path) -> Result<bool, String> {
    match raw {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(notify)) => Ok(*notify),
        Some(other) => Err(format!("curated script {} has an invalid `notify:` {} --- expected true or false \
                                    (or remove the key for the false default)", path.display(), repr(other))),
    }
}

/// the front matter's `approve:` (since v7.3.0): a boolean, absent or null is false
pub fn script_approve(raw: Option<&Value>, path: &Path) -> Result<bool, String> {
    match raw {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(approve)) => Ok(*approve),
        Some(other) => Err(format!("curated script {} has an invalid `approve:` {} --- expected true or false \
                                    (or remove the key for the false default)", path.display(), repr(other))),
    }
}

/// the front matter's `when:` as one line: the first non-blank line, whitespace collapsed,
/// cut to [`WHEN_MAX_CHARS`] characters (a cut ends in `...`)
pub fn clip_when(raw: &str) -> String {
    let line = raw.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= WHEN_MAX_CHARS {
        return line;
    }
    let kept: String = line.chars().take(WHEN_MAX_CHARS - 3).collect();
    format!("{}...", kept.trim_end())
}

/// a script name curated in two tiers: fatal at startup, a tool-call error
/// when met mid-session.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptCollisionError(pub String);

impl std::fmt::Display for ScriptCollisionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn script_from_meta(name: &str, path: PathBuf, source: &str, text: &str, builtin: bool) -> Result<TrustedScript, String> {
    let meta = parse_comment_front_matter(text)?;
    if !meta.contains_key("description") || !meta.contains_key("args") {
        return Err("no `description:`/`args:` front matter --- skipped; declare both (`args: []` for no arguments)".into());
    }
    let report = script_report(meta.get("report"), &path)?;
    let always = script_always(meta.get("always"), &path)?;
    let notify = script_notify(meta.get("notify"), &path)?;
    let approve = script_approve(meta.get("approve"), &path)?;
    // (since v7.3.0) the `unsandboxed` parameter is the harness's, never a script's: a key or an argument of that name is refused
    if meta.contains_key("unsandboxed") || script_arguments(meta.get("args")).iter().any(|a| a.name == UNSANDBOXED_PARAM) {
        return Err(format!("curated script {} declares its own `unsandboxed` --- refused: the parameter belongs to the harness (docs/tool-surface.md); remove it", path.display()));
    }
    Ok(TrustedScript {
        name: name.to_string(),
        description: py_str(&meta["description"]),
        timeout: script_timeout(meta.get("timeout"), &path)?,
        path,
        source: source.to_string(),
        arguments: script_arguments(meta.get("args")),
        stdin: meta_str(&meta, "stdin", ""),
        stdout: meta_str(&meta, "stdout", ""),
        injected: script_injected(meta.get("injected")),
        builtin,
        report,
        report_key: meta.contains_key("report"),
        always,
        when: clip_when(&meta_str(&meta, "when", "")),
        notify,
        approve,
    })
}

/// the scripts of one directory as (name, path) candidates, sorted by path: the
/// `.py` files that are readable and do not start with `_` (those are helpers:
/// never loaded, never listed). A missing or unreadable directory has none
fn dir_candidates(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    paths
        .into_iter()
        .filter_map(|p| {
            let stem = p.file_stem()?.to_string_lossy().into_owned();
            if stem.starts_with('_') || p.extension().and_then(|e| e.to_str()) != Some("py") || !readable(&p) {
                return None;
            }
            Some((stem, p))
        })
        .collect()
}

/// a tier directory's `.local` sibling (`reported-scripts` -> `reported-scripts.local`), in
/// the same parent: None for a path with no file name
fn local_sibling(dir: &Path) -> Option<PathBuf> {
    Some(dir.with_file_name(local_subdir(&dir.file_name()?.to_string_lossy())))
}

/// discover curated scripts (name = filename without `.py`) across the tiers in
/// precedence order; a name in two tiers is a ScriptCollisionError. files
/// starting with `_` are helpers: never loaded, never listed. any other script
/// with malformed or missing front matter is skipped and warned.
///
/// Each directory is read together with its `.local` sibling (since v4.7.0:
/// `safe-scripts.local/` beside `safe-scripts/`, at the global and the microspace
/// level alike): a `.local` script replaces a same-named one of its own level, with
/// the level's label as its source, and a name curated at two levels (or in two
/// tiers) is still a collision.
pub fn load_scripts(dirs: &[(ScriptTier, String)]) -> Result<(Vec<TrustedScript>, Vec<String>), ScriptCollisionError> {
    let mut scripts: Vec<TrustedScript> = Vec::new();
    let mut warnings = Vec::new();
    for (tier, source) in dirs {
        let candidates: Vec<(String, PathBuf, Option<&'static str>)> = match tier {
            ScriptTier::Shipped => SHIPPED_SCRIPTS.iter().map(|(n, fm)| (n.to_string(), shipped_path(n), Some(*fm))).collect(),
            ScriptTier::Dir(dir) => {
                let local = local_sibling(dir).map(|d| dir_candidates(&d)).unwrap_or_default();
                let mut shared = dir_candidates(dir);
                shared.retain(|(name, _)| !local.iter().any(|(n, _)| n == name));
                shared.into_iter().chain(local).map(|(name, path)| (name, path, None)).collect()
            }
        };
        for (name, path, embedded) in candidates {
            // the old name of a renamed shipped tool is taken for one release: a curated script by it would be
            // refused, and gated, as the tool (`is_unsandboxed_only`), so it is skipped with a warning
            if embedded.is_none() && RENAMED_TOOLS.iter().any(|(old, _)| *old == name) {
                let new = current_name(&name);
                warnings.push(format!("{} ({source}): '{name}' is the old name of the shipped tool '{new}', kept for one release: skipped; rename the script", path.display()));
                continue;
            }
            if let Some(prior) = scripts.iter().find(|s| s.name == name) {
                return Err(ScriptCollisionError(format!(
                    "error: script name collision across tiers: {} is curated in both {} ({}) and {} ({}) --- \
                     a name must resolve to exactly one script; remove or rename one of them",
                    repr_str(&name), prior.source, prior.path.display(), source, path.display())));
            }
            let loaded = match embedded {
                Some(text) => script_from_meta(&name, path.clone(), source, text, true),
                None => match std::fs::read_to_string(&path) {
                    Ok(text) => {
                        let resolved = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                        script_from_meta(&name, resolved, source, &text, false)
                    }
                    Err(e) => Err(e.to_string()),
                },
            };
            match loaded {
                Ok(script) => scripts.push(script),
                Err(e) => warnings.push(format!("{} ({source}): {e}", path.display())),
            }
        }
    }
    Ok((scripts, warnings))
}

/// the script as an OpenAI-shaped tool definition, synthesized from front
/// matter: only `args:` are visible (never `injected:`); a declared `stdin:`
/// publishes a `stdin` property carrying the declaration, and a declared
/// `stdout:` ends the description (`... \n\nstdout: <declaration>`), so the
/// definition alone says what the prompt's script manifest says. A pure
/// function of the front matter: the same scripts give the same bytes, since
/// the tool list heads every request and any change rewrites the cache.
///
/// Tool search (since v5.2.0): a definition carries the script's own two facts at its top
/// level, `when: "..."` when the front matter declares one and `always: true` when it says
/// so, each omitted when empty or false, so a script with neither is byte-identical to
/// before. Whether a tool is deferred is the harness's policy (config, core set, size): it
/// reads `always`, and writes `defer: true` with [`put_defer`] on the tools it defers.
pub fn script_tool_definition(script: &TrustedScript) -> Value {
    let mut properties = Map::new();
    for arg in &script.arguments {
        let mut schema = Map::new();
        schema.insert("type".into(), json!(arg.arg_type));
        schema.insert("description".into(), json!(arg.description));
        if arg.arg_type == "array" {
            let items = match &arg.items {
                Value::Object(_) => arg.items.clone(),
                other => json!({"type": other}),
            };
            schema.insert("items".into(), items);
        }
        properties.insert(arg.name.clone(), Value::Object(schema));
    }
    let required: Vec<&str> = script.arguments.iter().filter(|a| a.required).map(|a| a.name.as_str()).collect();
    if !script.stdin.is_empty() {
        properties.insert("stdin".into(), json!({"type": "string",
            "description": format!("standard input for the script (EOF when omitted): {}", script.stdin)}));
    }
    let description = match script.stdout.as_str() {
        "" => script.description.clone(),
        stdout => format!("{}\n\nstdout: {stdout}", script.description),
    };
    let mut definition = json!({"type": "function",
           "function": {"name": script.name,
                        "description": description,
                        "parameters": {"type": "object", "properties": properties, "required": required}}});
    if !script.when.is_empty() {
        definition["when"] = json!(script.when);
    }
    if script.always {
        definition["always"] = json!(true);
    }
    definition
}

/// mark a tool definition deferred (`defer: true` at its top level); `false` removes the key,
/// so a loaded tool's bytes are unchanged
pub fn put_defer(definition: &mut Value, defer: bool) {
    if let Some(map) = definition.as_object_mut() {
        if defer {
            map.insert("defer".into(), json!(true));
        } else {
            map.remove("defer");
        }
    }
}

/// the tool definitions the model is offered for one unsafe-class script, by
/// its kind: an unsandboxed-only tool only as `<name>-unsandboxed` (its own
/// description, not a twin's); a tool that is itself a twin, or a shipped tool
/// with no twin (the file primitives), as it is; any other, as itself then its
/// `-unsandboxed` twin
///
/// (since v7.3.0; only when a twin is made, since v7.4.1) a tool that runs either way (it has an
/// alias twin; not an unsandboxed-only one, not a twin by its own name, not a file primitive) carries the optional boolean `unsandboxed` property, default false; its twin, the alias,
/// does not (it forces true)
pub fn unsafe_tool_definitions(script: &TrustedScript) -> Vec<Value> {
    let mut definition = script_tool_definition(script);
    if script.builtin && is_unsandboxed_only(&script.name) {
        definition["function"]["name"] = json!(format!("{}{UNSANDBOXED_SUFFIX}", script.name));
        return vec![definition];
    }
    if script.name.ends_with(UNSANDBOXED_SUFFIX) {
        return vec![definition];
    }
    let twin = (!(script.builtin && !has_twin(&script.name))).then(|| script_tool_twin(&definition));
    if twin.is_some() {
        put_unsandboxed_property(&mut definition);
    }
    std::iter::once(definition).chain(twin).collect()
}

/// (since v7.3.0) add the optional boolean `unsandboxed` property (default false) to a tool definition
pub fn put_unsandboxed_property(definition: &mut Value) {
    if let Some(properties) = definition["function"]["parameters"]["properties"].as_object_mut() {
        properties.insert(UNSANDBOXED_PARAM.into(), json!({"type": "boolean",
            "description": "true: run on the host; the human approves each call (y/N). \
                            Only after 'Operation not permitted'"}));
    }
}

/// the -unsandboxed twin of a script tool definition: same parameters, name
/// suffixed, and a description that says the two things that differ.
pub fn script_tool_twin(definition: &Value) -> Value {
    let mut twin = definition.clone();
    let name = twin["function"]["name"].as_str().unwrap_or_default().to_string();
    twin["function"]["name"] = json!(format!("{name}-unsandboxed"));
    twin["function"]["description"] = json!(format!(
        "twin of {name}: identical arguments and result, executed on the host with NO sandbox, and the human \
         must approve each call with y/N. use only when the sandboxed call failed with 'Operation not permitted' \
         (EPERM) and the fix belongs outside the sandbox rules --- the sandboxed form is the default."));
    twin
}

/// the call's `arguments` object as `--name value` argv pairs: a string passes
/// verbatim; every other JSON value as its JSON text (`--flag true`).
pub fn script_flags(arguments: &Map<String, Value>) -> Vec<String> {
    arguments
        .iter()
        .flat_map(|(name, value)| {
            let text = match value {
                Value::String(s) => s.clone(),
                other => dumps(other),
            };
            [format!("--{name}"), text]
        })
        .collect()
}

/// the `arguments` a script tool call carries, normalized: an object, or a JSON
/// *string* holding one. None or {} become None; anything else is an error
/// (the shape named, so a malformed call reads as an error result).
pub fn wire_arguments(value: Option<&Value>) -> Result<Option<Map<String, Value>>, String> {
    let parsed;
    let value = match value {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(s)) => {
            parsed = serde_json::from_str::<Value>(s).map_err(|e| json_error(s, e))?;
            &parsed
        }
        Some(v) => v,
    };
    match value {
        Value::Object(map) if map.is_empty() => Ok(None),
        Value::Object(map) => Ok(Some(map.clone())),
        _ => Err("`arguments` must be an object (a JSON object, not a string of prose)".into()),
    }
}

/// names published in `args:` (for the "has no argument" error)
pub fn published_names(script: &TrustedScript) -> BTreeSet<String> {
    script.arguments.iter().map(|a| a.name.clone()).collect()
}

/// the one check of a curated-script call against its front matter, made by
/// both sides: the harness before it runs, and the toolbox (the boundary)
/// before it spawns. A call's `arguments` may name only the published
/// `args:` (an injected name too is refused: injected values travel in the
/// request's own `injected` field, never as arguments), and it may carry
/// stdin only when the script declares `stdin:`. None when it is accepted;
/// else the error result, worded for the model, which names only the
/// published arguments
pub fn script_call_error(script: &TrustedScript, arguments: &Map<String, Value>, has_stdin: bool) -> Option<String> {
    let published: Vec<&str> = script.arguments.iter().map(|a| a.name.as_str()).collect();
    let allowed = |key: &str| published.contains(&key);
    let listed = |none: &str| match published.is_empty() {
        true => none.to_string(),
        false => published.iter().map(|a| format!("`{a}`")).collect::<Vec<_>>().join(", "),
    };
    if let Some(first) = arguments.keys().filter(|k| !allowed(k)).min() {
        return Some(format!("error: {} has no argument {} --- published arguments: {}",
                            repr_str(&script.name), repr_str(first), listed("(none)")));
    }
    if has_stdin && script.stdin.is_empty() {
        return Some(format!("error: {} does not read standard input --- pass values as arguments ({})",
                            repr_str(&script.name), listed("none published")));
    }
    None
}

/// the runner request's field for a curated script's injected values
/// (`run-safe-script` / `run-unsafe-script`): an object of strings keyed by
/// the script's `injected:` names, beside `name`, `arguments` and `stdin`.
/// The harness fills it in; the model never sees or sets it
pub const INJECTED_FIELD: &str = "injected";

/// the check of a request's `injected` object against the script's
/// `injected:` declarations, made by both sides before anything spawns: a
/// key the script does not declare (any key, for a script that declares
/// none) and a value that is not a string are refused, and so is a declared
/// name the request leaves out (its source did not resolve), naming the
/// credential and where it was looked for (the human, 2026-11-07). None when
/// accepted. The messages name keys and sources, never values
pub fn injected_call_error(script: &TrustedScript, injected: &Map<String, Value>) -> Option<String> {
    let declared: Vec<&str> = script.injected.iter().map(|i| i.name.as_str()).collect();
    if let Some(first) = injected.keys().filter(|k| !declared.contains(&k.as_str())).min() {
        let listed = match declared.is_empty() {
            true => "(none)".to_string(),
            false => declared.iter().map(|d| format!("`{d}`")).collect::<Vec<_>>().join(", "),
        };
        return Some(format!("error: {} declares no injected argument {} --- declared: {listed}",
                            repr_str(&script.name), repr_str(first)));
    }
    if let Some((key, _)) = injected.iter().find(|(_, v)| !v.is_string()) {
        return Some(format!("error: {}'s injected argument {} must be a string", repr_str(&script.name), repr_str(key)));
    }
    if let Some(missing) = script.injected.iter().find(|i| !injected.contains_key(&i.name)) {
        return Some(format!("error: {} needs the injected credential {}, which did not resolve (looked for: {})",
                            repr_str(&script.name), repr_str(&missing.name), missing.source));
    }
    None
}

/// a curated script's standard input. One that declares `injected:` gets one
/// compact JSON line first --- an object of strings in declaration order ---
/// then a `\n`, then its own stdin unchanged (the line is always there, even
/// with no stdin). One that declares none gets its own stdin exactly. Check
/// the request with `injected_call_error` first: it refuses what this would
/// otherwise write as `""` (a missing or non-string value)
pub fn injected_stdin(script: &TrustedScript, injected: &Map<String, Value>, stdin: Option<&str>) -> String {
    let own = stdin.unwrap_or_default();
    if script.injected.is_empty() {
        return own.to_string();
    }
    let line: Map<String, Value> = script.injected.iter().map(|i| {
        let value = injected.get(&i.name).and_then(Value::as_str).unwrap_or_default();
        (i.name.clone(), json!(value))
    }).collect();
    format!("{}\n{own}", Value::Object(line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unsandboxed_only_tool_is_offered_only_as_its_unsandboxed_name() {
        let (scripts, warnings) = load_scripts(&[(ScriptTier::Shipped, "shipped".into())]).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let browse = scripts.iter().find(|s| s.name == "render-web-page").unwrap();
        assert!(browse.builtin);
        // the kind: the bare name is it, the offered name is an own tool, and neither has a twin
        assert!(is_unsandboxed_only("render-web-page") && !is_unsandboxed_only("render-web-page-unsandboxed"));
        assert!(!is_unsandboxed_only("fetch-url") && !is_unsandboxed_only("deploy"));
        assert!(has_own_tool("render-web-page-unsandboxed") && !has_own_tool("render-web-page"));
        assert!(!has_twin("render-web-page") && !has_twin("render-web-page-unsandboxed"));
        assert!(!is_file_primitive("render-web-page"));
        assert!(UNSANDBOXED_ONLY_SCRIPTS.iter().all(|p| SHIPPED_SCRIPTS.contains(p)));
        let names: Vec<&str> = UNSANDBOXED_ONLY_SCRIPTS.iter().map(|(n, _)| *n).collect();
        assert_eq!(names, ["chrome-act", "chrome-close", "chrome-open", "chrome-read", "chrome-screenshot", "chrome-tabs", "render-web-page"]);
        // the offered definitions: one, under the unsandboxed name, with its own description, not a twin's
        let offered = unsafe_tool_definitions(browse);
        assert_eq!(offered.len(), 1);
        let function = &offered[0]["function"];
        assert_eq!(function["name"], json!("render-web-page-unsandboxed"));
        assert_eq!(function["description"], json!(browse.description));
        assert!(!browse.description.starts_with("twin of"));
        assert!(browse.description.contains("headless Chrome") && browse.description.contains("approval"), "{}", browse.description);
        assert_eq!(function["parameters"], json!({
            "type": "object",
            "properties": {
                "url": {"type": "string", "description": "http/https URL."},
                "offset": {"type": "integer", "description": "1-based first line (default 1)."},
                "limit": {"type": "integer", "description": "max lines (default 500, cap 2000)."},
                "save_to": {"type": "string", "description": "for a large result, a path, or a folder ending / (e.g. $(tmp)/): the whole result is saved there, and you get a note with the path, size and first lines (offset and limit are refused beside it)."}},
            "required": ["url"]}));
        assert_eq!(browse.timeout, 120);
        // the other shipped tools keep their kinds: a twin pair, or one definition
        let names = |name: &str| -> Vec<String> {
            let script = scripts.iter().find(|s| s.name == name).unwrap();
            unsafe_tool_definitions(script).iter().map(|d| d["function"]["name"].as_str().unwrap().to_string()).collect()
        };
        assert_eq!(names("fetch-url"), ["fetch-url", "fetch-url-unsandboxed"]);
        assert_eq!(names("file-list"), ["file-list"]);
        // no tool of the list is offered under the bare unsandboxed-only name
        let all: Vec<String> = scripts.iter().flat_map(unsafe_tool_definitions).map(|d| d["function"]["name"].as_str().unwrap().to_string()).collect();
        assert!(!all.contains(&"render-web-page".to_string()) && all.contains(&"render-web-page-unsandboxed".to_string()));
        // a curated script's own `-unsandboxed` name stays a single definition, as before
        let mut curated = browse.clone();
        curated.name = "deploy".into();
        curated.builtin = false;
        let both: Vec<_> = unsafe_tool_definitions(&curated).iter().map(|d| d["function"]["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(both, ["deploy", "deploy-unsandboxed"]);
        curated.name = "named-unsandboxed".into();
        assert_eq!(unsafe_tool_definitions(&curated).len(), 1);
    }

    #[test]
    fn the_chrome_tools_are_unsandboxed_only_and_take_no_pass() {
        let chrome = ["chrome-open", "chrome-read", "chrome-screenshot", "chrome-act", "chrome-tabs", "chrome-close"];
        let (scripts, warnings) = load_scripts(&[(ScriptTier::Shipped, "shipped".into())]).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        for name in chrome {
            let script = scripts.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("{name} is shipped"));
            assert!(script.builtin && is_unsandboxed_only(name) && !is_unsandboxed_only(&format!("{name}-unsandboxed")), "{name}");
            assert!(has_own_tool(&format!("{name}-unsandboxed")) && !has_own_tool(name) && !has_twin(name), "{name}");
            assert!(needs_human_approval(name, true) && needs_human_approval(name, false), "{name}");
            assert!(unsandboxed_only_refusal(name).unwrap().ends_with(&format!("offered only as '{name}-unsandboxed'")), "{name}");
            let offered: Vec<_> = unsafe_tool_definitions(script).iter().map(|d| d["function"]["name"].as_str().unwrap().to_string()).collect();
            assert_eq!(offered, [format!("{name}-unsandboxed")]);
            assert!(script.description.contains("no five-minute pass"), "{name}");
            // the marker is read for the bare name and for the name the model calls
            assert!(!takes_pass(name) && !takes_pass(&format!("{name}-unsandboxed")), "{name}");
        }
        // exactly those names: no more, no fewer
        let marked: Vec<&str> = UNSANDBOXED_ONLY_SCRIPTS.iter().map(|(n, _)| *n).filter(|n| !takes_pass(n)).collect();
        let mut want = chrome.to_vec();
        want.sort_unstable();
        assert_eq!(marked, want);
        assert_eq!(NO_PASS_SCRIPTS.to_vec(), want);
        // a name with no marker still takes a pass: the other unsandboxed-only tool, a twin pair, a curated script, a stranger
        for name in ["render-web-page", "render-web-page-unsandboxed", "fetch-url", "fetch-url-unsandboxed", "run-shell", "deploy", "deploy-unsandboxed", "chrome", "chrome-other", ""] {
            assert!(takes_pass(name), "{name}");
        }
        // the per-site read pass covers the read-only calls, and scroll; every other call always asks
        for name in SITE_READ_PASS_SCRIPTS {
            assert!(NO_PASS_SCRIPTS.contains(&name), "{name}");
            assert!(read_pass_covers(name, &serde_json::json!({})) && read_pass_covers(&format!("{name}-unsandboxed"), &serde_json::json!({"host": "example.com", "action": "click"})), "{name}");
        }
        let act = |action: serde_json::Value| serde_json::json!({"action": action, "host": "example.com"});
        assert!(read_pass_covers("chrome-act", &act("scroll".into())) && read_pass_covers("chrome-act-unsandboxed", &act("scroll".into())));
        for action in ["click", "type", "key", "select", "back", "hover", "Scroll", ""] {
            assert!(!read_pass_covers("chrome-act", &act(action.into())) && !read_pass_covers("chrome-act-unsandboxed", &act(action.into())), "{action}");
        }
        for odd in [serde_json::json!({}), serde_json::json!(null), act(serde_json::Value::Null), act(1.into()), act(serde_json::json!(["scroll"]))] {
            assert!(!read_pass_covers("chrome-act", &odd), "{odd}");
        }
        for name in ["chrome-open", "chrome-close", "render-web-page", "fetch-url", "run-shell", ""] {
            assert!(!read_pass_covers(name, &act("scroll".into())), "{name}");
        }
        let arguments = |name: &str| scripts.iter().find(|s| s.name == name).unwrap().arguments.iter().map(|a| (a.name.clone(), a.required)).collect::<Vec<_>>();
        // the pass is per host: the tools that take one require it (chrome-tabs lists every tab, so it has none)
        for name in ["chrome-read", "chrome-screenshot", "chrome-act"] {
            assert!(arguments(name).contains(&("host".to_string(), true)), "{name}");
        }
        assert!(!arguments("chrome-tabs").iter().any(|(n, _)| n == "host"));
        // the descriptions say which calls the read pass can cover
        for name in ["chrome-read", "chrome-screenshot", "chrome-tabs", "chrome-act"] {
            let description = &scripts.iter().find(|s| s.name == name).unwrap().description;
            assert!(description.contains("unless he has granted the read pass") && description.contains("no five-minute pass covers it"), "{name}");
        }
        assert!(scripts.iter().find(|s| s.name == "chrome-open").unwrap().description.contains("returns at once"));
        // the arguments the design gives
        assert_eq!(arguments("chrome-open"), [("url".to_string(), true), ("new_tab".to_string(), false), ("sign_in".to_string(), false), ("purpose".to_string(), false)]);
        assert!(arguments("chrome-tabs").is_empty());
        assert_eq!(arguments("chrome-act").iter().filter(|(_, r)| *r).map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["action", "host"]);
    }

    #[test]
    fn a_call_to_the_bare_unsandboxed_only_name_is_refused_and_its_approval_comes_from_the_kind() {
        let refusal = unsandboxed_only_refusal("render-web-page").unwrap();
        assert!(refusal.starts_with("error: unknown tool 'render-web-page'"), "{refusal}");
        assert!(refusal.ends_with("offered only as 'render-web-page-unsandboxed'"), "{refusal}");
        assert_eq!(unsandboxed_only_refusal("render-web-page-unsandboxed"), None);
        assert_eq!(unsandboxed_only_refusal("fetch-url"), None);
        // the flag cannot turn the approval off for this kind; for the others it is the flag
        assert!(needs_human_approval("render-web-page", true) && needs_human_approval("render-web-page", false));
        assert!(!needs_human_approval("fetch-url", true) && needs_human_approval("fetch-url", false));
    }

    #[test]
    fn the_old_name_of_the_renamed_web_page_tool_is_still_recognised_but_not_offered() {
        // `browse-website` is `render-web-page` since v6.7.0
        assert_eq!(RENAMED_TOOLS, [("browse-website", "render-web-page")]);
        assert_eq!((current_name("browse-website"), current_name("render-web-page"), current_name("fetch-url")), ("render-web-page", "render-web-page", "fetch-url"));
        assert_eq!(current_tool_name("browse-website-unsandboxed"), "render-web-page-unsandboxed");
        assert_eq!(current_tool_name("browse-website"), "render-web-page");
        assert_eq!(current_tool_name("chrome-open-unsandboxed"), "chrome-open-unsandboxed");
        // everything that matches a persisted name still does
        assert!(is_unsandboxed_only("browse-website") && !is_unsandboxed_only("browse-website-unsandboxed"));
        assert!(has_own_tool("browse-website-unsandboxed") && !has_own_tool("browse-website"));
        assert!(needs_human_approval("browse-website", true) && needs_human_approval("browse-website", false));
        assert!(takes_pass("browse-website") && takes_pass("browse-website-unsandboxed"), "it took a pass before, and does");
        let refusal = unsandboxed_only_refusal("browse-website").unwrap();
        assert!(refusal.starts_with("error: unknown tool 'browse-website'") && refusal.ends_with("offered only as 'render-web-page-unsandboxed'"), "{refusal}");
        // but it is no shipped tool, and the model is not offered it
        let (scripts, _) = load_scripts(&[(ScriptTier::Shipped, "shipped".into())]).unwrap();
        assert!(scripts.iter().all(|s| s.name != "browse-website"));
        let all: Vec<String> = scripts.iter().flat_map(unsafe_tool_definitions).map(|d| d["function"]["name"].as_str().unwrap().to_string()).collect();
        assert!(all.iter().all(|n| !n.starts_with("browse-website")), "{all:?}");
        // a curated script by the old name is skipped with a warning, not loaded to be refused as the tool
        let dir = std::env::temp_dir().join(format!("mitp-renamed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("browse-website.py"), "# ---\n# description: mine\n# args: []\n# ---\n").unwrap();
        let (with_curated, warnings) = load_scripts(&[(ScriptTier::Shipped, "shipped".into()), (ScriptTier::Dir(dir.clone()), "microspace".into())]).unwrap();
        assert!(with_curated.iter().all(|s| s.name != "browse-website"), "skipped");
        assert!(warnings.iter().any(|w| w.contains("old name of the shipped tool 'render-web-page'")), "{warnings:?}");
        std::fs::remove_dir_all(&dir).ok();
        // every old name of a rename points at a shipped tool
        for (old, new) in RENAMED_TOOLS {
            assert!(SHIPPED_SCRIPTS.iter().any(|(n, _)| *n == new) && SHIPPED_SCRIPTS.iter().all(|(n, _)| *n != old), "{old}");
        }
    }

    #[test]
    fn a_twin_name_is_an_alias_for_its_base_with_unsandboxed_forced() {
        assert_eq!(twin_alias("run-shell-unsandboxed"), Some(("run-shell", true)));
        assert_eq!(twin_alias("chrome-read-unsandboxed"), Some(("chrome-read", true)));
        // a curated unsafe script's twin is not in the table, and still an alias
        assert!(TOOL_ALIASES.iter().all(|(a, _, _)| *a != "git-commit-unsandboxed"));
        assert_eq!(twin_alias("git-commit-unsandboxed"), Some(("git-commit", true)));
        assert_eq!((twin_alias("run-shell"), twin_alias("-unsandboxed"), twin_alias("")), (None, None, None));
        // every alias is its base plus the suffix, forces true, and its base is no alias
        for (alias, base, forced) in TOOL_ALIASES {
            assert_eq!(alias, format!("{base}{UNSANDBOXED_SUFFIX}"));
            assert!(forced && twin_alias(base).is_none(), "{alias}");
        }
        // the table is in the order the twins are listed, with no repeats
        let mut names: Vec<&str> = TOOL_ALIASES.iter().map(|(a, _, _)| *a).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), TOOL_ALIASES.len());
    }

    #[test]
    fn shipped_front_matter_parses() {
        let (scripts, warnings) = load_scripts(&[(ScriptTier::Shipped, "shipped".into())]).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(scripts.len(), SHIPPED_SCRIPTS.len());
        // the reading primitives, verbatim from fx-microtoolbox: their arguments, no twin
        let arguments = |name: &str| {
            let script = scripts.iter().find(|s| s.name == name).unwrap();
            let def = script_tool_definition(script);
            let names: Vec<String> = script.arguments.iter().map(|a| a.name.clone()).collect();
            (names, def["function"]["parameters"]["required"].clone(), script.timeout)
        };
        assert_eq!(arguments("file-list"), (vec!["path".into(), "depth".into(), "limit".into(), "ignored".into()], json!([]), 60));
        assert_eq!(arguments("file-search"),
                   (["pattern", "path", "glob", "regex", "ignore_case", "limit", "ignored"].map(String::from).to_vec(),
                    json!(["pattern"]), 120));
        assert!(["file-list", "file-search"].iter().all(|n| has_own_tool(n) && !has_twin(n) && is_file_primitive(n)));
        // read-file (docs/read-file.md): the range, pattern, context and revision arguments, optional and typed
        assert_eq!(arguments("read-file"),
                   (["path", "offset", "limit", "lines", "pattern", "context", "rev", "force"].map(String::from).to_vec(), json!(["path"]), 120));
        let read_file = scripts.iter().find(|s| s.name == "read-file").unwrap();
        let types: Vec<(&str, &str)> = read_file.arguments.iter().map(|a| (a.name.as_str(), a.arg_type.as_str())).collect();
        for (name, expected) in [("lines", "string"), ("pattern", "string"), ("context", "integer"), ("rev", "string")] {
            assert!(types.contains(&(name, expected)), "{name}: {types:?}");
        }
        assert!(read_file.description.contains("sed -n"), "{}", read_file.description);
        let edit = scripts.iter().find(|s| s.name == "edit-file").unwrap();
        assert_eq!(edit.timeout, 120);
        let def = script_tool_definition(edit);
        assert_eq!(def["function"]["parameters"]["required"], json!(["path", "expected_sha"]));
        assert_eq!(def["function"]["parameters"]["properties"]["edits"]["items"]["type"], json!("object"));
        let search = scripts.iter().find(|s| s.name == "web-search").unwrap();
        assert_eq!(search.injected, vec![InjectedArgument { name: "api_key".into(), source: "credentials/web-search".into() }]);
        let binary = scripts.iter().find(|s| s.name == "read-binary").unwrap();
        assert!(binary.stdout.starts_with("a header line"));
        let binary_description = script_tool_definition(binary)["function"]["description"].as_str().unwrap().to_string();
        assert_eq!(binary_description, format!("{}\n\nstdout: {}", binary.description, binary.stdout));
        // no stdout or stdin declared: the description is the front matter's, and no stdin property
        assert_eq!(def["function"]["description"], json!(edit.description));
        assert!(def["function"]["parameters"]["properties"].get("stdin").is_none());
        // the relative paths name the conversation's working directory, never "the current" one
        for script in &scripts {
            let text = script_tool_definition(script).to_string();
            assert!(!text.contains("current working directory"), "{}", script.name);
            assert!(!text.contains("relative to the working directory"), "{}", script.name);
        }
        let names: Vec<&str> = def["function"]["parameters"]["properties"].as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(names, ["path", "old_string", "new_string", "anchor", "edits", "expected_sha"]);
        // `anchor` is optional, on the single form and on each edit; the batch form's names the three values
        assert_eq!(def["function"]["parameters"]["properties"]["anchor"]["type"], json!("string"));
        let each = &def["function"]["parameters"]["properties"]["edits"]["items"];
        assert_eq!(each["properties"]["anchor"]["enum"], json!(["line_start", "line_end", "whole_line"]));
        assert_eq!(each["required"], json!(["old_string", "new_string"]));
        // the description says to use this tool and not sed, and what each anchor is for
        let description = def["function"]["description"].as_str().unwrap();
        for words in ["never with `sed -i`", "`perl -pi`", "shell redirect", "set `anchor` (no regex)", "with `anchor`, exactly once"] {
            assert!(description.contains(words), "{words}");
        }
        for value in ["line_start", "line_end", "whole_line"] {
            assert!(def["function"]["parameters"]["properties"]["anchor"]["description"].as_str().unwrap().contains(value), "{value}");
        }
    }

    #[test]
    fn front_matter_rules() {
        let text = "#!/usr/bin/env python\n# ---\n# description: hi\n# args:\n#   - name: x\n#     required: true\n# ---\nprint()";
        let meta = parse_comment_front_matter(text).unwrap();
        assert_eq!(meta["description"], json!("hi"));
        assert_eq!(parse_comment_front_matter("import os\n# ---\n# a: 1\n# ---").unwrap(), Map::new());
        assert_eq!(parse_comment_front_matter("# ---\n# a: 1\n").unwrap(), Map::new());
        assert!(parse_comment_front_matter("# ---\n# a: [\n# ---").is_err());
    }

    #[test]
    fn collisions_and_warnings() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        std::fs::write(a.path().join("x.py"), "# ---\n# description: d\n# args: []\n# ---\n").unwrap();
        std::fs::write(a.path().join("bad.py"), "# nothing\n").unwrap();
        std::fs::write(a.path().join("_helper.py"), "").unwrap();
        std::fs::write(b.path().join("x.py"), "# ---\n# description: d\n# args: []\n# ---\n").unwrap();
        let (scripts, warnings) = load_scripts(&[(ScriptTier::Dir(a.path().into()), "global".into())]).unwrap();
        assert_eq!(scripts.len(), 1);
        assert_eq!(warnings.len(), 1);
        let err = load_scripts(&[(ScriptTier::Dir(a.path().into()), "global".into()),
                                 (ScriptTier::Dir(b.path().into()), "microspace".into())]).unwrap_err();
        assert!(err.0.contains("script name collision across tiers: 'x'"));
    }

    #[test]
    fn the_macrospace_has_a_script_tier_between_the_global_and_the_microspace() {
        let macrospace = Path::new("/ma/.macrospace");
        let dotdir = Path::new("/ma/ms/.microspace");
        for sub in ["safe-scripts", "unsafe-scripts", "reported-scripts"] {
            let with = script_dirs_in(sub, dotdir, Some(macrospace));
            let labels: Vec<&str> = with.iter().map(|(_, l)| l.as_str()).collect();
            let want: &[&str] = if sub == "unsafe-scripts" { &["shipped", "global", "macrospace", "microspace"] } else { &["global", "macrospace", "microspace"] };
            assert_eq!(labels, want, "{sub}");
            let ScriptTier::Dir(dir) = &with[with.len() - 2].0 else { panic!() };
            assert_eq!(dir, &macrospace.join(sub));
            let without: Vec<String> = script_dirs_in(sub, dotdir, None).into_iter().map(|(_, l)| l).collect();
            assert!(!without.contains(&"macrospace".to_string()), "{sub}: {without:?}");
        }
    }

    #[test]
    fn package_folders_load_before_their_level_and_a_name_in_both_collides() {
        let pkg = tempfile::tempdir().unwrap();
        let sub = pkg.path().join("safe-scripts");
        std::fs::create_dir_all(&sub).unwrap();
        let (user_pkg, ms_pkg) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let packages = LevelPackages { user: vec![user_pkg.path().into()], macrospace: vec![pkg.path().into()], microspace: vec![ms_pkg.path().into()] };
        let dirs = script_dirs_packaged("safe-scripts", Path::new("/ma/ms/.microspace"), Some(Path::new("/ma/.macrospace")), &packages);
        let labels: Vec<&str> = dirs.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(labels, ["global package", "global", "macrospace package", "macrospace", "microspace package", "microspace"]);
        assert_eq!(dirs[2].0, ScriptTier::Dir(sub.clone()));
        // no packages is script_dirs_in
        assert_eq!(script_dirs_packaged("safe-scripts", Path::new("/d"), None, &LevelPackages::default()), script_dirs_in("safe-scripts", Path::new("/d"), None));
        // the same name in the package and its level is a collision
        let front = "# ---\n# description: d\n# args: []\n# ---\n";
        let own = tempfile::tempdir().unwrap();
        std::fs::write(sub.join("x.py"), format!("{front}pass\n")).unwrap();
        std::fs::write(own.path().join("x.py"), format!("{front}pass\n")).unwrap();
        let err = load_scripts(&[(ScriptTier::Dir(sub), "macrospace package".into()), (ScriptTier::Dir(own.path().into()), "macrospace".into())]).unwrap_err();
        assert!(err.0.contains("script name collision across tiers: 'x'"));
    }

    #[test]
    fn script_dirs_loading_reads_the_key_from_the_config_files() {
        let pkg = tempfile::tempdir().unwrap();
        let dotdir = tempfile::tempdir().unwrap();
        let config = dotdir.path().join("config.toml");
        let body = |p: &Path| format!("format = \"fx-microspace-config\"\nversion = 2\n[level]\npackages = [\"{}\"]\n", p.display());
        std::fs::write(&config, body(pkg.path())).unwrap();
        // the machine's own user config is never read: the test gives its own
        let user = tempfile::tempdir().unwrap();
        let dirs = script_dirs_loading("safe-scripts", user.path(), dotdir.path(), None).unwrap();
        let labels: Vec<&str> = dirs.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(labels, ["global", "microspace package", "microspace"]);
        assert_eq!(dirs[1].0, ScriptTier::Dir(pkg.path().join("safe-scripts")));
        // a missing folder is an error naming the key and the file
        std::fs::write(&config, body(Path::new("/no/such/folder"))).unwrap();
        let e = script_dirs_loading("safe-scripts", user.path(), dotdir.path(), None).unwrap_err();
        assert!(e.contains("[level] packages") && e.contains("config.toml") && e.contains("/no/such/folder"), "{e}");
    }

    #[test]
    fn a_script_name_at_two_levels_is_a_collision_naming_both_paths() {
        let front = "# ---\n# description: d\n# args: []\n# ---\n";
        let root = tempfile::tempdir().unwrap();
        let mut dirs = Vec::new();
        for level in ["global", "macrospace", "microspace"] {
            let dir = root.path().join(level).join("safe-scripts");
            std::fs::create_dir_all(&dir).unwrap();
            dirs.push((ScriptTier::Dir(dir), level.to_string()));
        }
        std::fs::write(root.path().join("global/safe-scripts/a.py"), front).unwrap();
        std::fs::write(root.path().join("macrospace/safe-scripts/b.py"), front).unwrap();
        assert!(load_scripts(&dirs).is_ok(), "different names at different levels load");
        // the macrospace's name also at the microspace's, and (below) at the user's `.local` directory
        std::fs::write(root.path().join("microspace/safe-scripts/b.py"), front).unwrap();
        let err = load_scripts(&dirs).unwrap_err().0;
        assert!(err.contains("'b'") && err.contains("macrospace/safe-scripts/b.py") && err.contains("microspace/safe-scripts/b.py"), "{err}");
        assert!(err.contains("macrospace (") && err.contains("microspace ("), "{err}");
        std::fs::remove_file(root.path().join("microspace/safe-scripts/b.py")).unwrap();
        let local = root.path().join("global/safe-scripts.local");
        std::fs::create_dir_all(&local).unwrap();
        std::fs::write(local.join("b.py"), front).unwrap();
        let err = load_scripts(&dirs).unwrap_err().0;
        assert!(err.contains("global/safe-scripts.local/b.py") && err.contains("macrospace/safe-scripts/b.py"), "{err}");
    }

    #[test]
    fn a_local_sibling_directory_is_read_with_its_tier_directory_at_each_level() {
        let front = |d: &str| format!("# ---\n# description: {d}\n# args: []\n# ---\n");
        for sub in ["safe-scripts", "reported-scripts", "unsafe-scripts"] {
            let root = tempfile::tempdir().unwrap();
            let put = |level: &str, dir: &str, name: &str, d: &str| {
                let dir = root.path().join(level).join(dir);
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join(format!("{name}.py")), front(d)).unwrap();
            };
            let local = local_subdir(sub);
            let dirs = ["global", "microspace"].map(|level| (ScriptTier::Dir(root.path().join(level).join(sub)), level.to_string()));
            let describe = |scripts: &[TrustedScript]| -> Vec<(String, String, String)> {
                let mut found: Vec<_> = scripts.iter().map(|s| (s.name.clone(), s.description.clone(), s.source.clone())).collect();
                found.sort();
                found
            };
            // a script only in a `.local` directory appears, at its own level
            put("global", &local, "mine", "global local");
            put("global", sub, "shared", "global shared");
            let (scripts, warnings) = load_scripts(&dirs).unwrap();
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!(describe(&scripts), [("mine".into(), "global local".into(), "global".into()),
                                            ("shared".into(), "global shared".into(), "global".into())], "{sub}");
            // it replaces a same-named one of its own level, with no collision
            put("global", &local, "shared", "global local override");
            put("microspace", &local, "only-here", "microspace local");
            let (scripts, _) = load_scripts(&dirs).unwrap();
            assert_eq!(describe(&scripts), [("mine".into(), "global local".into(), "global".into()),
                                            ("only-here".into(), "microspace local".into(), "microspace".into()),
                                            ("shared".into(), "global local override".into(), "global".into())], "{sub}");
            assert!(scripts.iter().find(|s| s.name == "shared").unwrap().path.to_string_lossy().contains(".local/"));
            // a name at two levels is still a collision, whichever of the directories holds it
            put("microspace", &local, "shared", "microspace local shadow");
            let err = load_scripts(&dirs).unwrap_err();
            assert!(err.0.contains("script name collision across tiers: 'shared'"), "{sub}: {}", err.0);
            let other = if sub == "safe-scripts" { "unsafe-scripts" } else { "safe-scripts" };
            put("microspace", other, "mine", "other tier");
            let two_tiers = [dirs[0].clone(), (ScriptTier::Dir(root.path().join("microspace").join(other)), "microspace".to_string())];
            assert!(load_scripts(&two_tiers).unwrap_err().0.contains("'mine'"), "{sub}: a name in two tiers collides");
        }
    }

    #[test]
    fn flags_and_wire() {
        let args = json!({"a": "s", "b": true, "c": ["x", "y"], "d": null});
        assert_eq!(script_flags(args.as_object().unwrap()),
                   ["--a", "s", "--b", "true", "--c", "[\"x\", \"y\"]", "--d", "null"]);
        assert_eq!(wire_arguments(Some(&json!("{\"a\": 1}"))).unwrap().unwrap()["a"], json!(1));
        assert_eq!(wire_arguments(Some(&json!({}))).unwrap(), None);
        assert!(wire_arguments(Some(&json!([1]))).is_err());
    }

    fn script(text: &str) -> TrustedScript {
        script_from_meta("tool", PathBuf::from("/x/tool.py"), "global", text, false).unwrap()
    }

    fn call(arguments: Value) -> Map<String, Value> {
        arguments.as_object().cloned().unwrap()
    }

    #[test]
    fn always_and_when_default_to_false_and_empty() {
        let plain = script("# ---\n# description: d\n# args: []\n# ---\n");
        assert!(!plain.always);
        assert_eq!(plain.when, "");
    }

    #[test]
    fn always_and_when_parse_from_the_front_matter() {
        let tool = script("# ---\n# description: d\n# args: []\n# always: true\n# when: you need to list the files\n# ---\n");
        assert!(tool.always);
        assert_eq!(tool.when, "you need to list the files");
        assert!(!script("# ---\n# description: d\n# args: []\n# always: false\n# ---\n").always);
        assert!(!script("# ---\n# description: d\n# args: []\n# always:\n# ---\n").always, "null is false");
    }

    #[test]
    fn a_non_boolean_always_skips_the_script() {
        let text = "# ---\n# description: d\n# args: []\n# always: yes please\n# ---\n";
        let err = script_from_meta("tool", PathBuf::from("/x/tool.py"), "global", text, false).unwrap_err();
        assert!(err.contains("invalid `always:`"), "{err}");
    }

    #[test]
    fn notify_defaults_to_false_and_parses_from_the_front_matter() {
        assert!(!script("# ---\n# description: d\n# args: []\n# ---\n").notify);
        assert!(script("# ---\n# description: d\n# args: []\n# notify: true\n# ---\n").notify);
        assert!(!script("# ---\n# description: d\n# args: []\n# notify: false\n# ---\n").notify);
        assert!(!script("# ---\n# description: d\n# args: []\n# notify:\n# ---\n").notify, "null is false");
    }

    #[test]
    fn a_non_boolean_notify_skips_the_script() {
        let text = "# ---\n# description: d\n# args: []\n# notify: sometimes\n# ---\n";
        let err = script_from_meta("tool", PathBuf::from("/x/tool.py"), "global", text, false).unwrap_err();
        assert!(err.contains("invalid `notify:`"), "{err}");
    }

    #[test]
    fn approve_raises_the_gate_and_a_non_boolean_is_refused() {
        assert!(script("# ---\n# description: d\n# args: []\n# approve: true\n# ---\n").approve);
        assert!(!script("# ---\n# description: d\n# args: []\n# approve: false\n# ---\n").approve);
        assert!(!script("# ---\n# description: d\n# args: []\n# ---\n").approve);
        let text = "# ---\n# description: d\n# args: []\n# approve: maybe\n# ---\n";
        let err = script_from_meta("tool", PathBuf::from("/x/tool.py"), "global", text, false).unwrap_err();
        assert!(err.contains("invalid `approve:`"), "{err}");
    }

    #[test]
    fn a_script_that_declares_its_own_unsandboxed_is_refused() {
        for text in [
            "# ---\n# description: d\n# args: []\n# unsandboxed: true\n# ---\n",
            "# ---\n# description: d\n# args:\n#   - name: unsandboxed\n#     type: boolean\n#     description: x\n# ---\n",
        ] {
            let err = script_from_meta("tool", PathBuf::from("/x/tool.py"), "global", text, false).unwrap_err();
            assert!(err.contains("declares its own `unsandboxed`"), "{err}");
        }
    }

    #[test]
    fn a_tool_that_runs_either_way_takes_the_unsandboxed_property() {
        let curated = script("# ---\n# description: d\n# args: []\n# ---\n");
        let defs = unsafe_tool_definitions(&curated);
        assert_eq!(defs.len(), 2);
        assert_eq!(defs[0]["function"]["parameters"]["properties"]["unsandboxed"]["type"], json!("boolean"));
        assert!(defs[1]["function"]["parameters"]["properties"].get("unsandboxed").is_none(), "the twin forces true");
        // the required list never gains it, and a tool that always runs unsandboxed has none
        assert_eq!(defs[0]["function"]["parameters"]["required"], json!([]));
        let (scripts, _) = load_scripts(&[(ScriptTier::Shipped, "shipped".into())]).unwrap();
        let chrome = scripts.iter().find(|s| s.name == "chrome-open").unwrap();
        assert!(unsafe_tool_definitions(chrome)[0]["function"]["parameters"]["properties"].get("unsandboxed").is_none());
        let read = scripts.iter().find(|s| s.name == "read-file").unwrap();
        assert!(unsafe_tool_definitions(read)[0]["function"]["parameters"]["properties"].get("unsandboxed").is_some());
        let list = scripts.iter().find(|s| s.name == "file-list").expect("file-list");
        let list_defs = unsafe_tool_definitions(list);
        assert_eq!(list_defs.len(), 1);
        assert!(list_defs[0]["function"]["parameters"]["properties"].get("unsandboxed").is_none());
    }

    #[test]
    fn notify_is_not_in_the_tool_definition() {
        // the tier is not known here: the toolbox words the description for a reported script
        let plain = script("# ---\n# description: d\n# args: []\n# ---\n");
        let notifying = script("# ---\n# description: d\n# args: []\n# notify: true\n# ---\n");
        assert_eq!(script_tool_definition(&plain), script_tool_definition(&notifying));
    }

    #[test]
    fn when_is_clipped_to_one_line() {
        assert_eq!(clip_when(""), "");
        assert_eq!(clip_when("  one\n  two  "), "one", "first line only");
        assert_eq!(clip_when("\n\n  a   b \t c\nz"), "a b c", "blank lines skipped, spaces collapsed");
        let exact = "x".repeat(WHEN_MAX_CHARS);
        assert_eq!(clip_when(&exact), exact, "at the limit: kept whole");
        let long = "word ".repeat(100);
        let clipped = clip_when(&long);
        assert!(clipped.chars().count() <= WHEN_MAX_CHARS, "{clipped}");
        assert!(clipped.ends_with("..."), "{clipped}");
        let wide = "é".repeat(WHEN_MAX_CHARS + 10);
        assert_eq!(clip_when(&wide).chars().count(), WHEN_MAX_CHARS, "counts characters, not bytes");
        let folded = script("# ---\n# description: d\n# args: []\n# when: >\n#   first part\n#   second part\n# ---\n");
        assert_eq!(folded.when, "first part second part");
    }

    #[test]
    fn the_definition_carries_when_and_always_only_when_set() {
        let plain = script("# ---\n# description: d\n# args: []\n# ---\n");
        let definition = script_tool_definition(&plain);
        assert!(definition.get("when").is_none() && definition.get("always").is_none() && definition.get("defer").is_none(),
                "no new keys: byte-identical to before: {definition}");
        let tool = script("# ---\n# description: d\n# args: []\n# always: true\n# when: you need it\n# ---\n");
        let definition = script_tool_definition(&tool);
        assert_eq!(definition["when"], "you need it");
        assert_eq!(definition["always"], true);
        assert_eq!(definition["function"]["name"], "tool");
    }

    #[test]
    fn put_defer_adds_and_removes_the_key() {
        let mut definition = script_tool_definition(&script("# ---\n# description: d\n# args: []\n# ---\n"));
        let before = definition.to_string();
        put_defer(&mut definition, true);
        assert_eq!(definition["defer"], true);
        put_defer(&mut definition, false);
        assert_eq!(definition.to_string(), before, "a loaded tool's bytes are unchanged");
    }

    #[test]
    fn the_retired_report_key_still_loads_and_is_flagged_for_a_warning() {
        let front = |report: &str| format!("# ---\n# description: d\n# args: []\n{report}# ---\n");
        assert!(!script(&front("")).report, "absent: not reported");
        assert!(!script(&front("# report: false\n")).report);
        assert!(!script(&front("# report:\n")).report, "a bare key is null: not reported");
        let reported = script(&front("# report: true\n"));
        assert!(reported.report);
        // the key is flagged whatever its value, so the toolbox can warn once per script
        assert!(!script(&front("")).report_key);
        for key in ["# report: true\n", "# report: false\n", "# report:\n"] {
            assert!(script(&front(key)).report_key, "{key}");
        }
        let warning = report_deprecation(Path::new("/x/tool.py"));
        assert!(warning.contains("/x/tool.py") && warning.contains("retired") && warning.contains("reported-scripts/"), "{warning}");
        // the model's tool definition is the same with or without it
        assert_eq!(script_tool_definition(&reported), script_tool_definition(&script(&front(""))));
        // a typo is an error, so the script is skipped rather than left unlogged
        for bad in ["# report: sometimes\n", "# report: 1\n", "# report: [true]\n"] {
            let err = script_from_meta("tool", PathBuf::from("/x/tool.py"), "global", &front(bad), false).unwrap_err();
            assert!(err.contains("invalid `report:`") && err.contains("/x/tool.py"), "{err}");
        }
    }

    #[test]
    fn the_reported_tier_has_its_own_primitive_directory_and_run_tier() {
        use microprotocol_util::audit::Tier;
        assert_eq!(subdir_for("run-reported-script"), "reported-scripts");
        assert_eq!(subdir_for("run-safe-script"), "safe-scripts");
        assert_eq!(subdir_for("run-unsafe-script"), "unsafe-scripts");
        assert_eq!(local_subdir(REPORTED_SUBDIR), "reported-scripts.local");
        assert_eq!(run_tier_for("run-reported-script"), Tier::Reported);
        assert_eq!(run_tier_for("run-safe-script"), Tier::Safe);
        assert_eq!(run_tier_for("run-unsafe-script"), Tier::Unsafe);
        // the directories (no shipped tier, one at each level) are tested in tests/toolbox_protocol.rs
    }

    #[test]
    fn a_call_naming_published_arguments_is_accepted_and_an_injected_name_is_not() {
        let s = script("# ---\n# description: d\n# args:\n#   - name: query\n#   - name: num\n# injected:\n#   - name: api_key\n#     source: credentials/web-search\n# stdin: the text\n# ---\n");
        assert_eq!(script_call_error(&s, &Map::new(), false), None);
        assert_eq!(script_call_error(&s, &call(json!({"query": "q", "num": 3})), true), None);
        assert_eq!(script_call_error(&s, &call(json!({"query": "q", "api_key": "k"})), false).as_deref(),
                   Some("error: 'tool' has no argument 'api_key' --- published arguments: `query`, `num`"),
                   "an injected name is not an argument");
    }

    #[test]
    fn an_unpublished_argument_is_refused_naming_the_first_and_the_published() {
        let s = script("# ---\n# description: d\n# args:\n#   - name: query\n#   - name: num\n# injected:\n#   - name: api_key\n#     source: credentials/web-search\n# ---\n");
        assert_eq!(script_call_error(&s, &call(json!({"zeta": 1, "bogus": 2, "query": "q"})), false).as_deref(),
                   Some("error: 'tool' has no argument 'bogus' --- published arguments: `query`, `num`"));
        let none = script("# ---\n# description: d\n# args: []\n# ---\n");
        assert_eq!(script_call_error(&none, &call(json!({"bogus": 1})), false).as_deref(),
                   Some("error: 'tool' has no argument 'bogus' --- published arguments: (none)"));
        // an argument is refused before stdin is looked at
        assert!(script_call_error(&none, &call(json!({"x": 1})), true).unwrap().contains("has no argument 'x'"));
    }

    #[test]
    fn stdin_to_a_script_that_declares_none_is_refused() {
        let s = script("# ---\n# description: d\n# args:\n#   - name: query\n# ---\n");
        assert_eq!(script_call_error(&s, &Map::new(), true).as_deref(),
                   Some("error: 'tool' does not read standard input --- pass values as arguments (`query`)"));
        let none = script("# ---\n# description: d\n# args: []\n# ---\n");
        assert_eq!(script_call_error(&none, &Map::new(), true).as_deref(),
                   Some("error: 'tool' does not read standard input --- pass values as arguments (none published)"));
        assert_eq!(script_call_error(&none, &Map::new(), false), None);
    }

    const TWO_INJECTED: &str = "# ---\n# description: d\n# args: []\n# injected:\n#   - name: token\n#     source: credentials/a\n\
                                #   - name: api_key\n#     source: credentials/b\n# ---\n";

    #[test]
    fn injected_values_the_script_declares_are_accepted() {
        let s = script(TWO_INJECTED);
        assert_eq!(script_call_error(&s, &Map::new(), false), None);
        assert_eq!(injected_call_error(&s, &call(json!({"token": "t", "api_key": "k"}))), None);
        assert_eq!(injected_call_error(&s, &call(json!({"token": "", "api_key": ""}))), None, "an empty value is still given");
        assert_eq!(INJECTED_FIELD, "injected");
    }

    #[test]
    fn a_missing_declared_name_is_refused_naming_the_credential_and_its_source_never_a_value() {
        let s = script(TWO_INJECTED);
        assert_eq!(injected_call_error(&s, &call(json!({"token": "secret"}))).as_deref(),
                   Some("error: 'tool' needs the injected credential 'api_key', which did not resolve (looked for: credentials/b)"));
        let err = injected_call_error(&s, &Map::new()).unwrap();
        assert!(err.contains("'token'") && err.contains("credentials/a"), "the first in declaration order: {err}");
        assert!(!err.contains("secret"));
    }

    #[test]
    fn an_undeclared_injected_key_is_refused_naming_it_never_a_value() {
        let s = script(TWO_INJECTED);
        let err = injected_call_error(&s, &call(json!({"token": "t", "zz": "secret", "other": "secret"}))).unwrap();
        assert_eq!(err, "error: 'tool' declares no injected argument 'other' --- declared: `token`, `api_key`");
        let none = script("# ---\n# description: d\n# args: []\n# ---\n");
        assert_eq!(injected_call_error(&none, &call(json!({"api_key": "secret"}))).as_deref(),
                   Some("error: 'tool' declares no injected argument 'api_key' --- declared: (none)"));
        assert_eq!(injected_call_error(&none, &Map::new()), None);
    }

    #[test]
    fn a_non_string_injected_value_is_refused() {
        let s = script(TWO_INJECTED);
        assert_eq!(injected_call_error(&s, &call(json!({"token": 7}))).as_deref(),
                   Some("error: 'tool''s injected argument 'token' must be a string"));
        assert!(injected_call_error(&s, &call(json!({"api_key": null}))).is_some());
    }

    #[test]
    fn the_injected_line_comes_first_then_the_scripts_own_stdin() {
        let s = script(TWO_INJECTED);
        let injected = call(json!({"api_key": "k\"1", "token": "t"}));
        // declaration order, compact, one line; the script's stdin after it unchanged
        assert_eq!(injected_stdin(&s, &injected, Some("line 1\nline 2")),
                   "{\"token\":\"t\",\"api_key\":\"k\\\"1\"}\nline 1\nline 2");
        // always there, even without stdin; a missing name (refused by the check) falls back to ""
        assert_eq!(injected_stdin(&s, &call(json!({"token": "t"})), None), "{\"token\":\"t\",\"api_key\":\"\"}\n");
        // the line is one line, whatever the values hold
        let multi = injected_stdin(&s, &call(json!({"token": "a\nb"})), None);
        assert_eq!(multi.lines().count(), 1, "{multi}");
        assert_eq!(serde_json::from_str::<Value>(multi.trim_end()).unwrap()["token"], "a\nb");
    }

    #[test]
    fn a_script_that_declares_no_injected_gets_its_own_stdin_exactly() {
        let none = script("# ---\n# description: d\n# args: []\n# stdin: text\n# ---\n");
        assert_eq!(injected_stdin(&none, &Map::new(), Some("abc")), "abc");
        assert_eq!(injected_stdin(&none, &Map::new(), None), "");
    }

    #[test]
    fn the_unsandboxed_property_text_is_short_and_keeps_the_approval_and_the_condition() {
        let mut definition = json!({"function": {"parameters": {"properties": {}}}});
        put_unsandboxed_property(&mut definition);
        let text = definition["function"]["parameters"]["properties"][UNSANDBOXED_PARAM]["description"].as_str().unwrap();
        assert!(text.len() <= 100, "{} chars: {text}", text.len());
        assert!(text.contains("Operation not permitted"), "{text}");
        assert!(text.contains("y/N"), "{text}");
    }
}

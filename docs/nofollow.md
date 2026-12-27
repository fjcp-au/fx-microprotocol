# No symlinks by default

Covers the shared no-follow walk (`microprotocol_util::nofollow`) and the `--links` argument that carries the user's declared links to the toolbox.
It leaves the policy, and who calls what, to the design in fx-agents-arch (`2026-11-29-no-symlinks-by-default-design.md`).


## The idea

- The suite's own code runs unsandboxed, so it follows no symlink unless the user declared it.
- A user declares a link in `[toolbox.links]` of `microspace.local.toml`, by path and target.
- Everything is refused with `LinkRefused { path, target }` otherwise.


## The walk

- It starts at `/` and opens one component at a time with `openat` and `O_NOFOLLOW`, holding a handle per level.
- At a link it follows only:
  - a **system link**: owned by root, in a folder owned by root and not group- or other-writable (macOS `/tmp`, `/var`, `/etc`)
  - a **declared link**: its path and its target both match a declaration
  - a **path-only link** (since v7.18.0): its path matches a declaration that names no target, whatever the link leads to
  - a **within link** (since v7.20.0): its path matches a declaration that names a folder, and the link's target, made absolute from the link's folder, is a direct child of that folder and itself a folder (a file or a link there is refused)
- A hop is judged on its own: a target that is itself a link, or passes through one, is judged again.
- A link inside a declared folder is judged again too.
- At most `MAX_HOPS` links are followed in one walk, and the path may be at most `MAX_DEPTH` components deep.
- Paths must be absolute and free of `..`.
- The last component is opened with `O_NONBLOCK`, then `fstat`ed: anything but a file or a folder is refused ("not a file or folder"), then `O_NONBLOCK` is cleared.
  - So a FIFO swapped in at the name, or at a declared link's target, never makes an open wait for a writer.
- Deleting never follows a link, declared or not: it unlinks the link.
- `Dir::open_root` resolves a start folder once; later opens are relative to that handle.


## The API

- `Declared`: the declared links (`none()`, `new(pairs)`, `with_path_only(pairs)` for entries whose target is optional, `with_leads(pairs)` for entries of any kind).
- `Leads`: where a declared link may lead: `To(target)`, `Anywhere`, or `Within(folder)` (since v7.20.0).
- `Dir`: a held folder, with open, read, list, create, rename, write-new and removal calls.
- `open_file`, `read_file`, `read_sole`: one-shot reads by absolute path.
- `read_sole` refuses a file with other hard links (`HardLinked`).
- `LinkRefused::link_refused(&io::Error)` and `HardLinked::hard_linked(&io::Error)` recover the detail from an error.


## The wire: `--links`

- The declarations go to the toolbox as `--links <JSON>`, a list of `DeclaredLink { path, target?, within?, secret? }` (`microprotocol_sandbox::links`).
- `path` must be absolute, and so must `target` when given.
- `target` is optional since v7.18.0: an entry with none is path-only.
- `within` is optional too, since v7.20.0: an absolute folder, never given with `target`.
- The toolbox reports the feature `within-links` (`TOOLBOX_FEATURE_WITHIN_LINKS`) when it reads one, and a harness sends such an entry only to a toolbox that reports it.
- The toolbox reports the feature `path-only-links` (`TOOLBOX_FEATURE_PATH_ONLY_LINKS`) when it reads one.
- A harness sends a path-only entry only to a toolbox that reports it.
- `could_allow_write(rules, path)` (`microprotocol_sandbox::policy`) says which allow rule could let a write reach `path`.
  - It is conservative: it ignores denies.
  - A rule that names only something below `path` does not count.
- An absent argument means none are declared.
- The toolbox reports the feature `declared-links` (`TOOLBOX_FEATURE_LINKS`).
- A harness sends `--links` only to a toolbox that reports it, because an older toolbox refuses an unknown argument.
- See [wire-policy.md](wire-policy.md): the change is additive.


## The shared loader (since v8.10.0)

- `microprotocol_sandbox::links::load(tiers)` gives `(Vec<DeclaredLink>, Vec<String>)`: the declared links, and a warning for each table or entry ignored.
- `toolbox_config::load_toolbox_links(root)` gives the same from the tiers `load_toolbox_session` reads.
- The harness and every toolbox profile load the links this way, so a process started with no `--links` still has them.
- **Only tier 2 counts:** the user's own `microspace.local.toml`; the table in any other file is ignored with a warning.
- **An entry** is `"PATH" = { target = "TARGET" }`, or `"PATH" = {}` for a link that may lead anywhere (path-only), and may have `secret = "ok"`.
- **A path-only entry's path** must expand the same in every window, microspace and agent, since the fenced set is Mac-wide:
  - allowed: an absolute path, `~/`, `$(user)/`, `$(home)/`, `$(user-config)/`, `$(user-state)/`, `$(user-cache)/`
  - ignored with a warning: `$/`, `$(tmp)/`, a `$(macrospace*)/`, `$(microspace*)/` or `$(microagent*)/` root, and `${NAME}`
  - a target-form entry keeps every root
- **Constants** beside the loader:
  - `TOOLBOX_FEATURE_SELF_LOADED_LINKS` (`self-loaded-links`): a toolbox reports it when it loads the links itself and fences every path-only entry it loads
  - `TOOLBOX_FEATURE_INSTALLER_LINKS_FENCED` (`installer-links-fenced`):
    - a toolbox reports it when it fences every declared `within` link, wow's `current` among them
    - a harness treats wow's `current` as fenced only with a toolbox that reports it
  - `FENCED_RECORDS_FOLDER` (`$(user-state)/macroharness/fenced/`): the folder of the fenced set's records, so the macro harness, the harness and the toolbox agree
- **Kind check:** a trailing `/` marks a folder (on the target, or on the path of a path-only entry).
  - A mismatch with what the target is now is warned of, and the entry ignored.
  - A path-only entry is judged by the link's current target; one with no link yet is kept.
- **The suite's own links** come last, declared in code:
  - each `~/.claude-NAME/projects`, leading to the default account's `projects`
  - each config link the installer makes (`AGENTS.md`, `rules`, `roles` (since the next release), `skills`, `safe-scripts`, `unsafe-scripts`, `reported-scripts`), leading into `current`
  - `~/.local/share/fx-microskills/current`, declared with `within` its folder, since each install moves it to a new release
  - `~/.local/share/fx-microskills/last-known-good`, declared the same way, when it stands as a link
  - `~/.local/share/fx-agents/wow/current`, declared with `within` its own folder, when it stands as a link
- An own link that is absent, or that is no link, costs nothing.
- A source checkout's links lead elsewhere, so they still need lines of their own.


## The fenced set

- A toolbox fences a path-only link: a sandboxed command cannot re-point it.
- `fenced_links` names the declared paths that are fenced, as the loader gives them.
- It is a field of the `harness` line (the harness's set for all its processes) and of `hello` (a MICA's own session).
- Both are left out when empty, and an older line without it reads as empty.
- A MICA keeps the latest `harness` line's set; the harness sends the line again when the set changes.
- Under an older harness the set is empty, so a path-only link is not followed.
- The field is a hint for the walk, not a security boundary: the toolbox's profile is.


## Tests

- Inside the sandbox a test cannot open `/` or the folders above its temp folder.
- So a test-only anchor starts the walk in the temp folder.
- A within link is tested for a direct child (followed, also when relative), a deeper folder, the folder itself and one elsewhere (refused), and a link to a file child (refused).
- A test that needs the real `/` or a hard link has the `outside_` prefix (see [testing.md](testing.md)).

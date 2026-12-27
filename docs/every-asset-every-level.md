# Every asset at every level

What the shared crates give the harnesses so that an asset can live at the user, macrospace or microspace level: the macrospace's two microspace-config files, the macrospace script tier, the `[mcp]` levels and their OKs, a clash between levels, `secret = "ok"` on a rule and the `/**/` path. The design is fx-agents-arch's `docs/2026-11-28-every-asset-every-level-design.md`. What each harness does with these (its start refusals, the seatbelt, the checks of the rules' reach) is that harness's own doc; the loaders are in [technical-design.md](technical-design.md) and the MCP section in [mcp-client.md](mcp-client.md).


## The two macrospace files of a microspace's config

A macrospace may hold `microspace.toml` and `microspace.local.toml` in its `.macrospace/`: config for every microspace in it, of the microspace format (`fx-microspace-config`).

- **The tier list of a microspace** is now `global`, `global-local`, `macrospace-microspace`, `macrospace-microspace-local`, `microspace`, `local`, lowest precedence first (`config_tiers::tier_files`)
- **Outside a macrospace, and in an anonymous folder,** the two files are not in the list; an anonymous folder has the user's two only
- **The scratch macrospace** (`$(user-state)/scratch/`, `locations::SCRATCH_DIR`) holds no level of its own: a scratch microspace gets the four files, as outside a macrospace (`locations::macrospace_level_dir`, which `tier_files` and `script_dirs` use in place of `macrospace_config_dir`; `macrospace_level_dir_in(macrospace, state)` is the form with both given)
- **`tier_files_in(dotdir, macrospace_config)`** is the same with the macrospace's config directory given, for a caller (a test, mostly) that must not read the real one; `tier_files` finds it from `locations`
- **Every key** of a microspace's config may be set in each of the six, `[mail]` included; every key of a macrospace's config in each of its four, `[apns-config]` included. The harness still checks the merged result
- **The source labels** `macrospace-microspace` and `macrospace-microspace-local` name the two files in warnings and in a rule's `source` (`policy::where_label` gives the path)


## The macrospace script tier

`scripts::script_dirs(subdir)` lists, lowest first: the shipped tier (unsafe scripts only), the user's, the macrospace's (`$(macrospace-config)/<subdir>/`, label `macrospace`), the microspace's. Each directory is read with its `.local` sibling. A folder outside a macrospace, an anonymous one, and a scratch microspace have no macrospace tier. `scripts::script_dirs_in(subdir, dotdir, macrospace_config)` is the form with both given.

A script name at two levels is a collision, `ScriptCollisionError`, which names both paths (and their levels); the start is refused. A `.local` directory replacing its shared twin of one level is not one.


## A name at two levels

A name defined at two levels refuses the start: rules, skills, scripts and MCP servers alike. The one exception is a `.local` file replacing its shared twin at its own level. In this crate:

- **Scripts:** `ScriptCollisionError`, as above
- **MCP servers:** `McpLoad.clashes` (below); `McpLoad::clash_error()` joins them into one message for the caller to refuse the start with
- **Rules and skills** are the harness's: it scans them

An MCP server in a clash is left out of `servers`, so a caller that ignores `clashes` runs none of the clashing definitions.


## The `[mcp]` levels and their OKs

A server's level is that of the file that defines it (`mcp_config::McpLevel::of(source)`):

| Level        | Files                                                                                    |
| ------------ | ---------------------------------------------------------------------------------------- |
| `User`       | `global`, `global-local`, `macrospace-user`, `macrospace-user-local`                     |
| `Macrospace` | `macrospace-microspace`, `macrospace-microspace-local`, `macrospace`, `macrospace-local` |
| `Microspace` | `microspace`, `local`                                                                    |

The user's definitions always count. A definition at a lower level counts only when a broader level's `.local` OKs it, and an OK counts in a `.local` file only (a shared file is in a cloned repository):

```toml
# $(user-config)/microspace.local.toml
[mcp]
macrospace-servers = ["notes"]
microspace-servers = [{ name = "web", in = "$(macrospace)/tools/fx-web" }]
```

- **`macrospace-servers`:** a list of server names; the user's `microspace.local.toml` only (`global-local`). It OKs what the macrospace's files define under those names
- **`microspace-servers`:** a list of `{ name, in }` tables with exactly those two keys; the user's `microspace.local.toml` or the macrospace's `microspace.local.toml`. It OKs that name for the microspace whose root is `in`: `in` is expanded (the roots, `~/`, `${NAME}`), a trailing `/` is trimmed, and it must equal `MICA_MICROSPACE_ROOT` in the environment given. The match is of strings, after the expansion and the trimming and with no canonicalising, so an `in` that is a link to the root, or differs in letter case, OKs nothing (it fails closed: the definition is dropped with the warning below). An `in` that cannot expand here (no macrospace) is another microspace's, and is skipped without a warning
- **An OK anywhere else** is ignored with a warning naming the file
- **`in` sees no microspace's env:** `in` expands against the roots and the outside environment, less any name a `[toolbox.env]` row sets or unsets in a tier above the OK's own (rule paths see the rows of their tier and those below, and so does an OK); a microspace's own row can never decide which microspace an OK names, and a name so left undefined fails closed (the OK does not count). The reserved names (the roots and the proxy, `toolbox_config::RESERVED_ENV`) stay; so a microspace row that sets `HOME` or `XDG_CONFIG_HOME` removes it, and a `~/` or `$(user-config)` `in` stops counting (it fails closed). `in` sees the caller's env less the higher tiers' rows, whether or not the OK's own tier has a row of the same name
- **The OKs count only while miha protects the files that hold them:** the user's and the macrospace's `microspace.local.toml` (tier 2b) would be agent-writable otherwise, so miha puts head-of-chain write denies on them (miha's own doc says how); without that, an agent could OK its own definition
- **A malformed OK** is an error in the file check (`Tier::new`): a wrong type, a name that is not a server name, a table with a key other than `name` and `in`, a missing `name` or `in`
- **An un-OK'd definition** (a server whose entries at that level have a `command` or a `url`) is dropped whole, with a warning: `<files>: [mcp.servers.NAME] defines a server in <level> files, which nothing OKs: dropped (<how to OK it>)`
- **A server defined at two levels** (counting the user's when its merged entry has a transport) is a clash: `error: [mcp.servers.NAME] is defined at N levels: <level> (<files>) and ...; rename or remove all but one`. The server is left out of `servers`, and the message is in `McpLoad.clashes`
- **Entries with no `command` or `url`** at a lower level are not definitions: they narrow, as before (`enabled`, `tools`, `approval = "call"`, `always`; [mcp-client.md](mcp-client.md), "Tiers")
- **The user's entry for a name a lower level defines is a floor** under that definition, applied after it, as the space rules apply: `enabled = false` holds (a space cannot switch it on again), `tools` narrow the definition's (and its own narrow the user's), `approval` only rises (the user's `call` over a definition's `none` gives `call`; `none` lowers nothing), and `trust = "sandbox"` holds over a definition's `host`; a user's `trust = "host"` does not pass to a definition that did not ask for it; the user's own `[mcp.servers.X.toolbox] rules` come before the definition's, so the user's rules decide first, both ways: a definition's allow cannot shadow the user's deny, and a user allow shadows the definition's own deny for the same path (only the user can loosen); two `tools` globs where neither matches the other narrow to none, so the server gets no tools (it fails closed). A user entry with no counted definition under it (nothing defines the name, or the definition is not OK'd) is no server: it is dropped, with a warning only when no tier defines the name at all, and it never fails the load of the other servers


## `secret = "ok"` on a rule

A `[toolbox] rules` entry of `action = "allow"` and a files op may carry `secret = "ok"`: `SandboxRule.secret` (a `bool`, true only for `secret = "ok"`, set by `with_secret_ok()`).

- **`ok` is the only value;** another value, `secret` on a deny, or on an op that is not a files op, is an error naming the rule and the file. `secrets-ok` (an earlier name of the idea) is dropped
- **It is not on the wire** (`#[serde(skip)]`): the toolbox never sees it, because the harness is the one that refuses
- **The check is the harness's** (fx-microharness): an allow that reaches a `secrets/` directory refuses the start, unless it comes from the user's own tiers and carries `secret = "ok"`. "Reaches" is miha's to decide; this crate carries the mark and the rule's `source`
- **The shipped denies** of `/**/.microspace/secrets/` and `/**/.macrospace/secrets/` are miha's shipped defaults, not this repo's


## The `/**/` path

A rule path of the form `/**/` then a relative path (`/**/.microspace/secrets/`) means that path below any directory of the file system.

- **Parsing:** `policy::PATH_ANYWHERE`, `anywhere_tail` and `anywhere_path_error`. Plain segments only: nothing after the lead may be empty, `.` or `..`, hold a `*` or a seatbelt metacharacter. A trailing `/` makes it a directory. The op `unix-sockets` refuses it
- **Nothing is resolved:** the rule's `resolved` is the path as written (`toolbox_config::resolve_rules` does no `realpath` on it). It rides the wire as any path
- **A toolbox compiles it** to a case-insensitive seatbelt regex, `/**/` as any prefix and a trailing `/` ending the match at a `/` or the path's end (`(/|$)`)
- **The feature:** a toolbox that compiles it reports `policy::TOOLBOX_FEATURE_ANYWHERE` (`path-anywhere`) in `--features`. An older toolbox reads the path as a literal one that exists nowhere, so a deny of that form would match nothing: a harness that holds such a rule must not start a toolbox without the feature (as for `TOOLBOX_FEATURE_PATTERN`)
- **A malformed path** is refused at parse and when read from the wire (`rules_from_json`)
- **Deny only, for now:** the parser refuses a `/**/` path on an allow rule (what it would grant, every such name anywhere, is too wide to reason about)
- **No `missing` or `symlink`:** the parser refuses either key on a `/**/` rule (it names no one path, so there is no link to follow and none that is missing); a rule on the wire carries the defaults, `warn`, which a checker of paths must skip for a `/**/` path


## The built-in rules of `load_toolbox_chain`

`toolbox_config::load_toolbox_chain` (and `load_toolbox_rules`, which wraps it) puts the built-in rules (denies only; `fixed_head_rules` before v7.0.0) at index 0 of the chain it builds: the first matching rule decides, so no tier, however it allows `$/**`, can shadow them. fx-microharness (miha) built the same rules for its own chain (feat/em-miha-2); it takes them from here.

- **What it denies (`files-write`):** anything at or under a `*.agent` package (the pattern `\.agent(/|$)`, as two patterns: `\.agent/` and `\.agent$`; since v7.0.0, before it only the `conversation/` folder and the folder itself), so a package can be neither made, written in, replaced nor renamed away or onto, and a link named `*.agent` cannot be made; the old store, `<dotdir>/agents/`, as a path rule with `missing = "ok"` and as two anchored any-case patterns of its real path (the folder and what is under it: the volume ignores case, and the path rule does not, so `.MICROSPACE/AGENTS/x` is refused too); and the `.microspace` folder's own path, for the folder the chain is built for (so it cannot be renamed away, written to under its new name and renamed back, nor replaced or deleted): a path rule with `missing = "ok"` and an anchored any-case pattern of its real path (left out where the path is not portable ASCII). Every folder above the dotdir, up to (not including) `/`, is denied the same way, by its exact path (a path rule with no trailing `/`, and an anchored any-case pattern), so that none can be renamed away to get round the rule on the dotdir (`mv ms ms2`, `mv ms2/.microspace ms2/.x`, write under `ms2/.x/agents/`, rename back); what is inside those folders stays as the tiers say. That a real kernel's literal rule covers only the folder's own entry is proven by mito's outside suite. Both of the dotdir's rules are this chain's own microspace only, not any `.microspace` anywhere: a sandboxed command (an inside test suite, say) may still make another one, under `tmp/` or elsewhere, and write its `agents/`. Reads are not touched; only look-alike names (`x.agents`, `x.agent-old`, `notes.agent.md`) stay writable
- **No allow, no `$/tmp/` exception (since v7.0.0):** the `$/tmp/` allow of v6.23.0 and before is gone, with its real-path resolve and its open residual (a parent folder moved into `tmp/` and back).
  - Nothing is exempt, so a package cannot be forged or changed anywhere, `tmp/` included.
  - A sandboxed test suite makes its packages with the test suffix instead, so no write of it touches a `*.agent`: see [the test suffix](#the-test-suffix).
  - An agent's own temp folder, `$/tmp/<id>/`, stays writable as the tiers say (the shipped defaults' `$/tmp/` allow; their `$/` rule is a write deny)
- **Any letter case:** each pattern spells `agent` as bracket classes (and the dotdir's pattern every letter of its path) (`[Aa][Gg]...`), so a cased variant is refused on a case-insensitive file system; no group or alternation, so nothing rests on how a toolbox reads `$` inside one. The classes are ASCII only (`pattern_error` takes no more), so they are **a second guard**: a character the file system folds to a letter but a class does not list is not covered by them. What the kernel's seatbelt really matches is for mito to prove, in its outside suite (parked there, with a hard link into the package)
- **Where it comes from:** `toolbox_config::package_patterns()` (the two patterns), `head_patterns()` (the same, for the unanchored patterns) and `toolbox_config::builtin_rules(dotdir)` (the rules, for a given `.microspace/` path; the folder need not exist, so it is in an anonymous folder's chain too)
- **The feature:** the pattern rules need a toolbox that reports `policy::TOOLBOX_FEATURE_PATTERN` (`rule-pattern`); `policy::pattern_error` is Ok for each
- **Who moves:** fx-microtoolbox (mito) picks it up with the new mitp, and its shell, viewer and editor (`load_rules`, with no `--rules`) get the head, with docs the only change; miha takes the head from mitp in place of its own copy and must not add it a second time; a test that compares a chain from `load_toolbox_chain` must skip the head (`builtin_rules(..).len()` rules; it has changed length, so a skip of a fixed number is wrong)


## The test suffix

- **What:** a debug build reads `MICA_TEST_PACKAGE_SUFFIX` (say `.agent-test`, starting with `.`, with no `/`) as the package suffix (`locations::package_suffix()`); a release build ignores it
- **Why:** the built-in rules refuse any write at or under a `*.agent`, so a sandboxed test makes its packages with another suffix
- **Who sets it:** this repo's `.cargo/config.toml` (`[env]`, not forced); a test of the real `.agent` runs in the outside suite, with the variable set to `.agent`
- **What follows it:** `package_slug`, `package_name`, `archive_target` and `microprotocol-testkit`'s fixtures; `PACKAGE_SUFFIX` stays the real one
- **Not covered by the rules:** `x.agent-test` is no `*.agent`, so the patterns do not match it, as they do not match `x.agent-old`
  - so a debug harness run for real with the variable set makes packages that neither the rules nor the `.gitignore` line cover: never set it outside tests


## What each harness must do

- **fx-microtoolbox (mito):** report `path-anywhere`; compile `/**/` as above; add the macrospace's script directories to its own listing by `script_dirs` and refuse a collision
- **fx-microharness (miha):** read the macrospace's two files (the tier list does it); refuse the start on `McpLoad::clash_error()`, on a script collision, and on a clash of rules or skills; refuse a toolbox without `path-anywhere` when a rule carries `/**/`; the "reaches a `secrets/`" check against `secret`; ship the two denies; show the OK warnings
- **fx-macroharness (maha) and macromail (mama):** read `[mail]` from any of the microspace-format files and `[apns-config]` from any of the macrospace-format ones; take the new tier list where they list tier files

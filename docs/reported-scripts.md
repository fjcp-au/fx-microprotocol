# Reported scripts


A reported script is a curated script in a tier of its own, apart from safe and unsafe: it sits in a `reported-scripts/` directory, runs on the host with no prompt, has no `-unsandboxed` twin, and every run of it is recorded in the audit log, where the human will see it. The design is fx-agents-arch's `docs/reported-scripts-design.md` (section "The tier"); this is the spec of what this crate fixes: the tier and its directory, the retired front-matter field, and the `script-run` entry a run leaves. The tier is additive (docs/wire-policy.md): nothing is renamed or newly required, and a build that knows nothing of it reads the same scripts as before.

**Runs are in the audit log.** Until v6.0.0 a reported run was also a line of `$(user-state)/reports/runs.jsonl`, with read marks in `read.json` and a `reports` session kind to serve both to a phone. The audit log replaced them (docs/audit-log.md), they were deprecated in v5.19.0, and v6.0.0 removed them, with `microprotocol::reports` and `microprotocol_util::reports`. Nothing writes it now: the harness reads an old `runs.jsonl` once, to seed the first-mail marks, then ages the folder out. What a run leaves is one `script-run` entry, below.

- **The code:** `microprotocol_sandbox::scripts` (the tier, its directory, the primitive, the retired field) and `microprotocol_util::audit` (`Tier`, `arguments_of` and `ARGUMENT_CAP`, which build the entry's fields, and `append`, which writes it)
- **Since:** fx-microprotocol 4.1.0 (a run log, as a front-matter flag); 4.6.0 (the tier)


## Who does what

- **fx-microtoolbox** finds `reported-scripts/`, runs each script on the host with no prompt, offers the fallback primitive `run-reported-script`, and, when a run finishes (or fails to start), writes one `script-run` entry to the audit log. Since v6.14.0 it also hashes the script's `_` helper files (`helpers_sha`) and records `notify` (below). It warns on a script that still has `report:` (below)
- **The harness and the apps** show the entry in the Audit trail, and the badge counts it as notable, except a git script's (`audit::GIT_SCRIPTS`, since v6.14.0) (docs/audit-log.md, "Seen, and what is notable")
- **maha** (since v6.14.0) decides which runs are pushed (a new or changed version, or a script that opted in with `notify`) and pushes them: in code, with no agent or instruction taking part ("New and changed scripts", below)
- **fx-microskills** moves the release scripts into `reported-scripts/` and teaches the three tiers to script authors
- **MICA and the model:** the model sees a reported script as it sees any curated script (a tool definition from the same front matter), reached through `run-reported-script`; the script gets the same arguments and standard input


## The tier

| Tier       | Directory           | Primitive             | Runs                       | Prompt | Twin           | Recorded |
| ---------- | ------------------- | --------------------- | -------------------------- | ------ | -------------- | -------- |
| `safe`     | `safe-scripts/`     | `run-safe-script`     | on the host                | none   | none           | no       |
| `reported` | `reported-scripts/` | `run-reported-script` | on the host                | none   | none           | yes      |
| `unsafe`   | `unsafe-scripts/`   | `run-unsafe-script`   | in the sandbox, by default | none   | `-unsandboxed` | no       |

- **The directory decides:** every script in `reported-scripts/` is reported, with no front-matter flag
- **Where:** `$(user-config)/reported-scripts/` (global) and `$(microspace-config)/reported-scripts/` (microspace), each with a `.local` sibling, `reported-scripts.local/`, as the other tiers have (`scripts::local_subdir`; read by `scripts::load_scripts`, see "The `.local` directories")
- **No shipped tier:** unlike `unsafe-scripts/`, the reported tier has no built-in scripts: `scripts::script_dirs("reported-scripts")` lists the global and the microspace directory only
- **The constants and helpers:** `scripts::REPORTED_SUBDIR`; `SCRIPT_SUBDIRS` maps `run-reported-script` to it; `subdir_for("run-reported-script")` and `script_dirs_for("run-reported-script")` follow; `scripts::run_tier_for(tool)` names the `audit::Tier` of a runner's entries
- **One tier a script:** a name curated in two tier directories of one level is a collision, as it is now
- **Not in the tool definition:** `script_tool_definition` does not change with the tier, so moving a script between tiers does not rewrite the prompt cache by itself


## The `.local` directories

Every tier directory (`safe-scripts/`, `reported-scripts/`, `unsafe-scripts/`) has a `.local` sibling in the same parent (`safe-scripts.local/`, and so on), at the global and the microspace level, for this machine's own scripts, kept out of git. Since 4.7.0 `scripts::load_scripts` reads each directory together with its sibling, so every reader (the harness's manifest, the tool list, the runners) sees the same scripts:

- **A `.local` script appears**, at the level of its directory, with that level's label (`global` or `microspace`) as its source
- **It replaces a same-named script of its own level** (the shared one is not loaded, so its warnings do not appear); there is no collision between a directory and its sibling
- **A name curated at two levels, or in two tiers, is still the collision error**, whichever of the directories hold it
- **The shipped tier has no sibling**, and a missing sibling is no scripts
- **The helpers rule is the same:** a file starting with `_`, or one that is not a readable `.py`, is never loaded


## The retired `report:` field

`report: true` (4.1.0 to 4.5.x) marked a safe or unsafe script as logged. The directory replaces it.

- **Still parsed**, so an old script loads: `TrustedScript::report` holds the value, and a value that is not a bool is still a load error naming the script and the key (`scripts::script_report`)
- **Flagged for a warning:** `TrustedScript::report_key` is true when the key is present, with any value, and `scripts::report_deprecation(path)` is the warning text: the key is retired and ignored, move the script into `reported-scripts/`, delete the key. fx-microtoolbox prints it once for each script, and ignores the key
- **Ignored for the tier:** a safe or unsafe script with `report: true` is not recorded any more; it must move to `reported-scripts/`
- **To be removed** in a later major version: nothing reads `TrustedScript::report` but the tests


## The `notify` front-matter key

Since v6.9.0 a reported script may ask that the human is told of each run: `notify: true` in its front matter, beside `always:`. Default false.

- **What it does:** every run of the script is pushed to the phones (and the watch), "`<script>` run by `<agent>`"; fx-microtoolbox writes `"notify": true` into the run's `script-run` entry (since v6.14.0; left out otherwise, so maha can tell), and maha pushes when it sees it. Each push is recorded as a `notification` `alerted` (`what` `script`, `why` `notify`, `about` the `script-run`'s `seq`; docs/audit-log.md)
- **No Mac banner:** there is no banner from FXMacroscope (v6.9.0 promised one); the push reaches the phone and the watch, and the Mac shows the run in the Audit trail
- **No push for every script:** `publish-release`, `install-release` and the like run many times a day, so a script opts in one by one, and none does to start with; there is no digest. A run of a new or changed script is pushed whether or not it opted in (below)
- **Only the reported tier acts on it:** the directory decides the tier (above), and `scripts` does not know it. `TrustedScript::notify` (`scripts::script_notify`) holds the value for any tier; fx-microtoolbox honors it for a script from `reported-scripts/`, and ignores it on a safe or unsafe one, which have no `script-run` entry
- **The tool says so:** for a reported script with `notify: true` fx-microtoolbox ends the tool's description with a line saying the human is notified of each run, so the model knows its run is seen. `script_tool_definition` itself does not change with `notify`, as it does not with the tier
- **Not a boolean:** a `notify:` that is not true, false or empty is a load error naming the script and the key, as `always:` is
- **It is not an alert:** an alert (`audit::is_alert`) is a security event; a notified script run is a courtesy that the human chose


## New and changed scripts

Since v6.14.0. A reported script runs on the host with no prompt, so a script that is new or changed is pushed to the human once. mitp defines the words and the wire; fx-microtoolbox hashes the files and writes the entry, and maha's keeper decides what is pushed.

- **A version** of a script is its `sha` (the script file) together with its `helpers_sha` (below)
- **`why`** says what was seen, on the `notification` `alerted` with `what` `script` (`audit::WHAT_SCRIPT`), by these rules:
  - `new` (`WHY_NEW`): no earlier run of the name in the chain (runs from before `sha` was recorded count as earlier runs)
  - `changed` (`WHY_CHANGED`): earlier runs of the name, none with this `sha`
  - `helpers-changed` (`WHY_HELPERS_CHANGED`): the `sha` is known, earlier runs have a `helpers_sha`, and none is this one; the first run of a name with a `helpers_sha` sets the baseline and pushes nothing
  - `notify` (`WHY_NOTIFY`): the script's own `notify: true`
- **Sets, not the last run:** each name keeps every `sha` and every `helpers_sha` it has seen, keyed by the name alone, so two files taking turns under one name push once per version, not at each turn
- **Missing hashes:** a run with no `sha` is never new or changed; a run with no `helpers_sha` skips the helpers check
- **The stronger reason wins:** a `sha` reason over `helpers-changed`, and `new` or `changed` over `notify`
- **A newer `why` reads as plain "Script alert":** a reader that does not know a value shows the push without its reason
- **The `alerted` carries `script`,** the script's name, and `about`, the `seq` of the `script-run` that caused it
- **Notable:** the `alerted` is notable (`audit::is_notable`), and the `script-run` of a git script (`audit::GIT_SCRIPTS`: `git-push`, `git-branch-delete`, `git-update-branch`) is no longer, so their routine runs do not move the badge, and a change to one still alerts. The list is by name: any other script, and any added later, stays notable
- **Not an alert,** as a crash is not: a surfaced script run is not an alert (`audit::is_alert`)
- **No Mac banner, no digest, no config key**


### The helpers' hash

- **`helpers_sha`** is the sha256, in hex, of the `_`-prefixed `.py` files beside the script (the helpers, which are never loaded as scripts); the entry has none when there are no such files
- **The bytes hashed:** the helpers sorted by base name (bytewise); for each, its base name, a NUL, its length in decimal, a NUL, then its content. Symlinks are followed; a directory is not a helper
- **Unreadable:** when a helper cannot be read, `helpers_sha` is left out, as `sha` is for an unreadable script; so it is when any file name in the directory is not valid UTF-8, whatever the file is
- **One function:** `audit::helpers_sha(dir)` in microprotocol-util computes it, for fx-microtoolbox to call, with a fixed test vector (the files `_a.py` holding `x=1` and a newline, and an empty `_b.py`, hash to `2b07a03e5ddf3d26a1ed5c3ced567a0e00ca77ceed8fc1c8dc3b3eb650892e5a`)
- **Taken before the run,** as `sha` is


## The `script-run` entry

One entry of the audit log (`kind` `script-run`, docs/audit-log.md) for each run of a reported script, written by fx-microtoolbox when the run ends or fails to start. Its own fields:

| field         | type                       | meaning                                                                                                                                                                             |
| ------------- | -------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `script`      | string                     | the script's name                                                                                                                                                                   |
| `sha`         | string                     | (since v6.9.0) the sha256, in hex, of the script file as it was when it ran, so a changed script does not look like the one before                                                  |
| `helpers_sha` | string                     | (since v6.14.0) the sha256, in hex, of the script's `_` helper files as they were when it ran ("The helpers' hash", above); omitted when there are none or fx-microtoolbox is older |
| `notify`      | bool                       | (since v6.14.0) `true` when the script's front matter has `notify: true`; written only when true                                                                                    |
| `tier`        | `reported`/`safe`/`unsafe` | the script's tier (`audit::Tier`): `reported` for every new entry; `safe` and `unsafe` are only for an entry of an old build                                                        |
| `sandboxed`   | bool                       | always `false` for a new entry (a reported script runs on the host)                                                                                                                 |
| `arguments`   | object                     | the arguments the model passed, name to string; each value capped (below); injected values and standard input never appear                                                          |
| `exit_code`   | integer or null            | the script's exit code; always written, `null` when it did not exit normally                                                                                                        |
| `error`       | string                     | why it failed to start or was killed; omitted when there is nothing to say                                                                                                          |
| `duration_ms` | integer                    | wall time from start to finish                                                                                                                                                      |
| `call_id`     | string                     | the id of the call that ran it, which the `tool-call` entry of the same call carries; omitted when there is no session                                                              |
| `run_id`      | string                     | an old run log's id: written before v5.19.0, never by a new entry                                                                                                                   |

- **The entry's own keys** hold the rest of what a run record had: `at` (the run's end, in local time with its offset), `microspace` and `conversation`; the entry has no `agent` when the environment carries the conversation's id alone
- **A failed start or a kill** has `exit_code: null` and an `error`
- **The argument cap:** a value past `ARGUMENT_CAP` (200) characters keeps its first 199 and ends with `…`; a value that is not a string is written as compact JSON first; the cap counts characters, never splits one (`audit::cap_argument`, `audit::arguments_of`)
- **A reader joins by `call_id`:** the run's `tool-call` entry (from miha) and its `script-run` entry have the same one
- **Standard input is not recorded**, nor the script's output


## Versions

| change                                                                                                                                                                                        | version                 |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------- |
| `report:` front-matter field, the run log and read marks, and their fixtures                                                                                                                  | fx-microprotocol 4.1.0  |
| the `reported` tier: `reported-scripts/`, `run-reported-script`, `Tier::Reported`, `report:` retired (`TrustedScript::report_key`, `scripts::report_deprecation`), `reported` record fixtures | fx-microprotocol 4.6.0  |
| `.local` sibling directories read by `load_scripts`, for all three tiers                                                                                                                      | fx-microprotocol 4.7.0  |
| the marks' write rule and lock, and the `reports` session kind's frames                                                                                                                       | fx-microprotocol 4.8.0  |
| the run log, its read marks and the `reports` session deprecated; the audit log's `script-run` entry replaces them                                                                            | fx-microprotocol 5.19.0 |
| the run log, the read marks and the `reports` session removed (`reports::Tier` is now `audit::Tier`)                                                                                          | fx-microprotocol 6.0.0  |
| the `notify` front-matter key (`TrustedScript::notify`, `scripts::script_notify`); the `script-run` entry's `sha`                                                                             | fx-microprotocol 6.9.0  |
| `helpers_sha` and `notify` on the `script-run` entry; new and changed scripts pushed (`audit::GIT_SCRIPTS`, `WHAT_SCRIPT`, `WHY_*`)                                                           | fx-microprotocol 6.14.0 |

# Changelog

Wire changes per release, in the form of [docs/wire-policy.md](docs/wire-policy.md).


## 8.60.0 --- a stop takes effect after the current tool call (033256)

- **Added (wire):** the inbound `stop-pending { by, at, active }` line and the `hello` feature `stop-pending` (`docs/agent-stop.md`); additive, an older MICA never gets it
- **Changed, wording only:** the `stop-agent-after-turn` tool description and `docs/agent-stop.md` say a stop takes effect after the current tool call
- **Programs that must rebuild:** fx-microharness (an arm for the new `Request` variant, the refusal), fx-microtoolbox (the tool description copy), fx-macroharness (sends the line), after their pin moves
- **Order:** this release first, then miha and mito, then maha


## 8.59.2 --- the move to public GitHub (224702)

- **Changed, wording only:** the human's name is gone from comments, docs, the shipped tool descriptions and the text the harness puts in prompts (`not the human's words or the harness's`, `the tool's output as the human saw it`); the wire value the human's marker (`agents::STARTER_FELIX`, `by`) is unchanged
- **Programs that must rebuild:** the harness and the toolbox, at their pin move, to carry the reworded prompt text and tool descriptions; a test there that compares the old text moves with it
- **Added:** `.github/workflows/ci.yml` (hand-started, both nextest profiles on a macOS runner), `LICENSE` (MIT)
- **Not in the tree any more:** `.microspace/mail/` and `tmp/.gitkeep`; `.gitignore` gains `.microspace/mail`, `/tmp` and `/worktrees`


## 8.59.1 --- installer links drop reported-scripts and roles (064216, blocks 063610, part of 094500)

- **Changed, `microprotocol-sandbox::links`:** `INSTALLER_LINKS` drops `("roles", true)` and `("reported-scripts", true)`, as fx-microskills' new `CONFIG_LINKS` does; a stale link of either left in the user config is no longer declared
- **Programs that must rebuild:** those that read `INSTALLER_LINKS` (the harness and toolbox), at their pin move
- **Removing the stale links** is the installer's job (fx-microskills), not this crate's


## 8.59.0 --- installed packages per level (050102, part of 094500)

- **Added, `config_tiers`:** `[level] packages = ["PATH", ...]` in `$(user-config)/config.toml`, `$(macrospace-config)/config.toml` and `.microspace/config.toml`, each with its `.local.toml`; `level_packages(user_config, macrospace_config, dotdir) -> Result<LevelPackages, String>` (per level, the local file replaces the list whole; a missing file is fine; a missing folder is an error naming the key and the file) and `LevelPackages`; `merge_settings` leaves the key out; the key in a `microspace.toml`-format file is refused at load, naming the file
- **Added, `scripts`:** `script_dirs_packaged` lists a level's package folders just before the level's own (label `<level> package`); `script_dirs_in` is it with no packages; a name in a package and at any level is a collision
- **Changed, `scripts`:** `script_dirs` and `script_dirs_for` now read the session's `[level] packages` and return `Result<Vec<_>, String>`; the error names the key and the file. `script_dirs_loading` is the same with the user config directory, the dotdir and the macrospace given
- **Path form:** a package folder is an absolute path or starts with `~/` (expanded); a relative path is refused, naming the file
- **Break sites:** every caller of `script_dirs` and `script_dirs_for` (mito `runner.rs`, miha `tools.rs` and `startup.rs`) adds a `?` or an error report at its pin move
- **Optional key, no wire change:** an older reader ignores the table; no protocol version moves
- **Programs that must rebuild:** mito and miha (the `Result`); maha for roles, skills and instructions
- **Pins that must move:** those programs, to this release


## 8.58.0 --- the model's thinking on the wire (094507, part of 074312)

- **Added, `ui_events`:** `Event::ThinkingDelta { text }` (`thinking-delta`), the next piece of the model's thinking; optional, plain text, never logged or replayed; no version bump (`CORE_PROTOCOL` and the client protocol stay)
- **Docs:** `docs/markdown.md` lists it as plain text; `docs/protocol-catalog.jsonl` has a line
- **Break sites:** an exhaustive match on `Event` (mito's `render.rs` adds an arm that ignores it)
- **Programs that must rebuild:** miha, milo, micl and mito; scki is Swift and pins no Rust crate, so it copies the new catalog line instead; older programs skip the event
- **Pins that must move:** those programs, to this release


## 8.57.0 --- Red Alert stops everything, one command (093432, part of 090533)

- **Added, `microprotocol::red_alert`:** the record (`Alert`, `read_at`, `update_at` under a `flock`, `declare_at`, `off_at`, `set_builds_at`), the parser (`parse_line`, `Line`) and `NAMES`; `docs/red-alert.md` has the rules and the record's fixture
- **Added, `microprotocol_util::process`:** `Proc`, `descendants`, `still_alive`, `snapshot`, moved from mito's `stop.rs`
- **Added, `agents`:** `Stop::cause` (omitted when empty; `STOP_CAUSE_RED_ALERT`), `StartRefusal::RedAlert` (`red-alert`), `HARNESS_FEATURE_RED_ALERT` (`red-alert`)
- **Added, `ui_events`:** `Event::RedAlert { req, topic }`, answered with `Request::StopAnswer`
- **Added, `microprotocol_util::locations`:** `passwd_home() -> Option<PathBuf>`, the home from the password database alone; `home_dir` uses it
- **Record path:** `red_alert::record_path()` returns `Option<PathBuf>`: none with no home, so a reader reads off and a writer fails
- **Dependencies:** `microprotocol` takes `rustix` and `toml` as normal dependencies
- **Break sites:** a struct literal of `Stop` without `cause`; an exhaustive match on `StartRefusal` or `Event`
- **Programs that must rebuild:** miha (the command, the request), maha (the hub, the stop mark, the refusal), mito (the process walk), and arch's scripts read the record with their own copy
- **Pins that must move:** those programs, to this release


## 8.56.0 --- context gauge before the first prompt (175630, part of 081659)

- **Added, `core_wire::Status`:** `compacts_at` and `overhead_tokens`, both `Option<i64>`
- **Added, `ui_events`:** `estimate` (bool, left out when false) on `Event::ContextStatus` and `GateRequest::Prompt`
- **Wire:** every new field is optional and left out when absent; an older reader skips them and shows the number without the `~`
- **Break sites:** a struct literal of the three types without the new fields (use `..Default::default()` for `Status`)
- **Programs that must rebuild:** micl and miha, to fill and send them; scki, macs and isos, to show the `~`
- **Pins that must move:** those programs, to this release


## 8.55.0 --- new agent packages go in `<home>/agents/` (105018, part of 103537)

- **Added, `microprotocol_util::locations`:** `AGENTS_FOLDER` (`"agents"`) and `package_owner(package)`, the folder a package belongs to (its parent, or the parent's parent when the parent is named `agents`; one level only)
- **Added, docs and fixtures:** `package-owner` lines in `docs/fixtures/agent-packages.jsonl`; `agent-home.md` and `agent-packages.md` say the home is the package's owner
- **Wire:** none; the `home` fields carry the owner as before
- **Programs that must rebuild:** none to keep working
- **Pins that must move:** miha (makes the package there, last), maha, mito and scki (place rows and find packages by the rule)


## 8.54.0 --- a yes/no/cancel question to the human (175820, part of 053359)

- **Added, `microprotocol::tool_ask`:** `AskKind::YesNo` (wire `yes-no`, body `{"question": text}`) and the `TOOL_ASKS` row for `ask-yes-no`
- **Added, `microprotocol::limits`:** `YES_NO_TOOL`, `YES_NO_YES`, `YES_NO_NO`, `CANCEL_CHOICE` (equal to `COLD_CANCEL`) and `yes_no_cancel_choices()`
- **Added, `microprotocol-sandbox`:** the shipped `ask-yes-no` front matter, in `HARNESS_TOOL_SCRIPTS`
- **Added, docs only:** the `approval` audit field `choice`, and the fixture `docs/fixtures/audit-log/approval-choice.jsonl`
- **Wire:** an older reader skips an ask kind it does not know, and reads `Unknown`; the audit's `choice` is optional
  - `answer` is `declined` only for the `cancel` choice, so a No reads as `approved` to a reader that ignores `choice`
- **Programs that must rebuild:** mito, miha and maha, each on its own item, to offer and answer the tool
- **Pins that must move:** mito, miha and maha, to carry it


## 8.53.0 --- wiki link frames on the viewer wire (022127, part of 175745)

- **Added, `microprotocol::viewer`:** `Input::LinkRequest`, `Event::Link`, `INPUT_TYPES`
- **Wire:** `viewer-link-request` up (`id`, `target`, `tag`) and `viewer-link` down (`id`, `target`, `path` or `matches`, `tag`)
  - an older viewer process refuses the request; an older front end reads the answer as unknown
  - no new field on an existing frame
- **Programs that must rebuild:** none to keep working
- **Pins that must move:** mito (to resolve links), maha (its input list reads `INPUT_TYPES` at its next pin move), scki's drift test reads the fixtures



## 8.52.0 --- shipped defaults as installer links (041503, part of 222114)

- **Additive:** `INSTALLER_LINKS` (`microprotocol-sandbox`, `links.rs`) gains `("microspace.toml", false)` and `("SYSTEM-PROMPT.md", false)`, so each counts as a declared link when it leads into `current`
- **Wire:** none; no field added, dropped or required
- **Programs that must rebuild:** none to keep working
- **Pins that must move:** miha, to follow these files through the link (041502)


## 8.51.0 --- end-agent's manifest takes `reason` and `keep` (175657, part of 011540)

- **Changed, `microprotocol-sandbox`:** `shipped/end-agent.frontmatter` declares the optional args `reason` (string) and `keep` (boolean), and the description says what `keep` does
- **Wire:** the `end` ask's body may hold `reason` and `keep`; `ask_allowed` checks no `End` body, so it is unchanged
- **Programs that must rebuild:** misk (toolbox), in 175658; miha needs nothing
- **Pins that must move:** misk, to this release


## 8.50.0 --- compaction instructions on the core wire (004344, part of 112024)

- **Added, `microprotocol`:** `CoreConfig.compact_instructions`
- **Wire:** `configure` gains an optional `compact_instructions` (string)
  - left out when empty
  - an older core ignores it
  - no `CORE_PROTOCOL` bump
- **Programs that must rebuild:** none to keep working
- **Pins that must move:** miha, micl and milo, to use it (004345, 004346, 004347)


## 8.49.1 --- limit event sent again on a repeated limit (194307, part of 192246)

- **Docs only:** `docs/limits.md` says the `limit` event is sent again, unchanged, when a turn meets the same limit, before the prompt
- **Wire:** none; no field added, dropped or required
- **Programs that must rebuild:** none to keep working; miha and maha change their own code (194306, 194308)
- **Pins that must move:** none


## 8.49.0 --- audit durations count sleep (094853, part of 191031)

- **Added, docs only:** the audit entry field `clock` (`"wall"`), on `tool-call`, `script-run` and `notification` `ended`; the fixture `docs/fixtures/audit-log/wall-clock.jsonl`
- **Wire:** a writer adds the optional `clock` field; `"wall"` means the entry's `duration_ms` (or `waited_ms`) counts the Mac's sleep, and an entry without it leaves sleep out
  - the log keeps and hashes a field no writer knows, so no reader changes
- **Programs that must rebuild:** none to keep working
  - miha, mito and maha write the field in their own items (094852, 094854, 094855)
- **Pins that must move:** none


## 8.48.0 --- wow's `current` declared (014536, part of 164858)

- **Added, `microprotocol-sandbox::links`:** `WOW_SHARE` (`.local/share/fx-agents/wow`); `installer_links` also declares wow's `current` by `within` that folder, when it stands as a link
- **Added, `microprotocol-sandbox::links`:** `TOOLBOX_FEATURE_INSTALLER_LINKS_FENCED` (`installer-links-fenced`), the feature a toolbox reports when it fences every `within` link declared, not a fixed pair
- **Wire:** none; the declared-link list gains one entry, a toolbox may report one more feature name, and nothing sandboxed writes in the folder
- **Programs that must rebuild:** none to keep working
  - mito fences it, and miha handles several `within` entries and the folder constant (014537, 014538)
- **Pins that must move:** mito and miha, to carry it


## 8.47.0 --- cache groups in a first message (002659)

- **Added, `microprotocol`:** `Instructions.cache_point`, `context::cache_groups`, `context::mark_cache_points` and `CoreConfig.cache_points`
- **Wire:** a piece of `instructions` gains an optional `cache_point` (bool, left out when false), and `core_config` an optional `cache_points` (0 to 2)
  - both are optional, so an older reader skips them and no decoder goes first
  - with no marked piece, a message is laid out as before, byte for byte
- **Programs that must rebuild:** none to keep working
  - miha sets the marks and the setting; micl and milo mark the first message
- **Pins that must move:** miha, micl and milo, to use them


## 8.46.0 --- file heads on list-dir (112349)

- **Added, `microprotocol::browse`:** `ListDir.heads`, `DirEntry.head`, `HEAD_BYTES` and `head_of`
- **Wire:** `list-dir` gains an optional `heads` (bool, default false), and a file entry of `dir-listing` an optional `head`
  - both are optional, so an older decoder skips them and no decoder goes first
  - an older harness sends no `head`
- **Programs that must rebuild:** none to keep working
  - maha serves `head`; scki, macs and isos use it
- **Pins that must move:** maha and scki, to read or serve it


## 8.45.0 --- agent-archive in the harness manifest (024924)

- **Fixed, `microprotocol-sandbox`:** `HARNESS_TOOL_SCRIPTS` lists `agent-archive`, with its front matter in `shipped/`
- **Wire:** none; additive
- **Programs that must rebuild:** mito, which then bumps its pin


## 8.43.0 --- Tool running names the call (004716)

- **Added, `microprotocol::agents`:** `OpenCall` and `SummaryFields.open_call`
- **Wire:** the session summary gains an optional `open_call` (`tool`, `call`, optional `more`), beside `tool: true`
  - optional, so an older decoder skips it and no decoder goes first
  - an older harness sends none
- **Programs that must rebuild:** none to keep working
  - maha sends it; scki, macs and isos read it
- **Pins that must move:** maha and scki, to send or read it


## 8.44.0 --- lateness on the reminder audit entries (093950)

- **Added, `microprotocol_util::audit`:** `FIELD_LATE_SECS` and `FIELD_HOST_SUSPENDED`
- **Wire:** a `reminder` `fired` audit entry gains `late_secs` and, when set, `host_suspended`
  - both are extra fields on an open entry, so an older reader skips them
  - an older entry has neither
- **Programs that must rebuild:** none to keep working
  - maha writes the fields
- **Pins that must move:** maha, to use the names


## 8.42.0 --- last known good link (175404)

- **Added, `microprotocol-sandbox` `links`:** `LAST_KNOWN_GOOD_LINK`
- **Changed:** the suite's own links declare `~/.local/share/fx-microskills/last-known-good` by `within`, as `current` is
  - only when it stands as a link
- **Wire:** none
  - the declared-links list gains one entry
- **Programs that must rebuild:** every program that loads the suite's own links (fx-microharness, fx-microtoolbox), at the pin move


## 8.41.0 --- start-agent role text names any role (131717)

- **Changed, `shipped/start-agent.frontmatter`:** the `role` argument text says any role name (a `roles/<role>/` folder), not four; `other` is the default; coding is one per item
- **Wire:** text only, no type or field change
- **Programs that must rebuild:** none for this text; the refusal itself was fixed in mito (131717)


## 8.40.0 --- shorter tool block text (161916)

- **Changed, `scripts.rs` and `shipped/*.frontmatter`:** the injected `unsandboxed` parameter text is about 95 characters, down from 230, keeping "Operation not permitted" and the y/N approval, with a test
- **Changed:** shorter `when` lines and `read-file` and `edit-file` parameter text, with every pinned phrase kept
- **Wire:** text only, no type or field change
- **Programs that must rebuild:** miha and mito, at their pin move

## 8.39.0 --- the sections a changed instruction file names (002013, mitp-4)

- **Added, `instructions_diff.rs`:** `changed_sections(old, new)`
- **Wire, additive:** `Instructions.changed` (list of names, omitted when empty); `instructions_blocks` renders it as a `changed="..."` attribute and adds a clause to the bracketed line
- **Older peers:** an older reader ignores the field and the attribute; an older sender sets none
- **Programs that must rebuild:** miha, to set the field (miha-5); its pin moves to the release with this

## 8.38.0 --- archiving an agent (232635, mitp-1)

- **Added, `tool_ask.rs`:** the `TOOL_ASKS` row `("agent-archive", AskKind::Line, &["archive-conversation"])`, with a test
- **Docs:** `docs/tool-surface.md` lists the agent line `archive-conversation` (tool `agent-archive {agent}`) and adds it to maha's allowed list
- **Wire:** no new type, no wire version; the line reuses the client request's name with its own shape (`agent`)
- **Programs that must rebuild:** miha and mito, when they use the row (miha has a test comparing its tools with `TOOL_ASKS`)


## 8.37.0 --- the deferred-tools list (113149, mitp-1)

- **Added, `mcp.rs`:** `catalogue()`, `group_of()` and `when_line()` (with `CATALOGUE_BUILT_IN` and `CATALOGUE_WHEN_MAX`), moved from milo's `search.rs`, beside `search_meta_of`; one format for miha's `deferred-tools` piece and milo's reply to a search with no match
- **Wire, additive:** `CoreConfig::deferred_tools` (bool, omitted when false) in `configure`, and `FEATURE_DEFERRED_TOOLS` (`"deferred-tools"`) in a core's `ready.features`; the handshake is in `docs/core-protocol.md`
- **Older peers:** an old core ignores the field and never claims the feature; an old agent never sets it
- **Programs that must rebuild:** none until miha and milo use them (miha-2, milo-1)


## 8.36.0 --- restarting another agent (051354, mitp-1)

- **Docs only:** the agent line `restart-agent` (feature `line-restart-agent`), its `needs: approval` answer and the `harness` audit event `agent-restart`, in `docs/tool-surface.md` and `docs/audit-log.md`
- **No wire type changes:** an agent line has none
- **Programs that must rebuild:** none (fx-macroharness and fx-microharness build the line themselves)


## 8.35.0 --- compact before a cold event, a reminder's off switch (133819 mitp-1, 140744 mitp-2)

- **Older peers:** nothing here is refused by an older peer; every new line or field is skipped or defaulted, so the install order does not matter


### Compact before a cold event (133819, mitp-1)

- **Added (piece 1):**
  - `core_wire::Compact {account?}`: the agent's `compact` line to a core, with an optional Claude account name; left out when none
  - the core feature `compact-account` (`core_wire::FEATURE_COMPACT_ACCOUNT`), claimed in `ready.features`
  - the agent sends `account` only to a core that claims it
  - no field is dropped, renamed or newly required
- **Added (piece 2, [docs/prepare-cold.md](docs/prepare-cold.md)):**
  - `Request::PrepareCold {hashes}` (`prepare-cold`), maha to MICA, and `Event::PrepareColdResult {state, reason?}` (`prepare-cold-result`), the answer; `hashes` is an opaque name-to-hash map, absent reads as empty
  - the hello feature `prepare-cold` (`HELLO_FEATURE_PREPARE_COLD`): maha asks only a MICA that names it
  - `cold::PrepareColdState` (`compacting`, `compacted`, `skipped`, `failed`, and `Unknown` for a newer one) and the skip reasons `same-prefix`, `cold`, `small`, `limited`
  - the client frames `prepare-cold`, `prepare-cold-progress {done, total}` and `prepare-cold-answer {compacted, skipped, failed, going, not_asked}` (`cold::{PrepareColdRequest, PrepareColdProgress, PrepareColdAnswer}`), standalone with no `Request` or `Event` variant
  - the harness feature `prepare-cold` (`HARNESS_FEATURE_PREPARE_COLD`): a client offers the action only when it is named
  - no field is dropped, renamed or newly required (`state` of the new result is required: the frame is new)
- **Programs that must rebuild:** fx-microclaude (micl: claims the feature and honours `account`), fx-microharness (miha: sends it, and answers `prepare-cold` with its hello feature), fx-microagent-harness/maha (asks, collects and answers clients), the clients that show it
- **Pins that must move:** micl, miha, maha and the clients to the release that has it
- **Docs and constants** say "since v8.35.0" for these additions


### A reminder's off switch (140744, mitp-2)

- **Added:**
  - `ScheduledPrompt.enabled`: default `true`, left out when `true`; an older reader sees today's listing
  - the frame `reminder-enable {microspace, stamp, id, enabled}` (`scheduled_prompt::ReminderEnable`), a client to the macro harness
  - the harness feature `reminder-switch` (`HARNESS_FEATURE_REMINDER_SWITCH`)
  - the `reminder` audit kind's event `skipped`, with `why` `inactive` (`audit::{EVENT_REMINDER_SKIPPED, WHY_INACTIVE}`)
  - no field is dropped, renamed or newly required (the new frame's `enabled` is required: the frame is new)
- **Changed:** `ScheduledPrompt`'s `Default` is written by hand, so a default entry is on
  - a program that builds one with a struct literal and no `..Default::default()` must add `enabled`
- **Programs that must rebuild:** fx-microharness (maha), fx-microtoolbox (mito), and the clients through scki
- **Pins that must move:** maha and mito to the release that has it


## 8.34.0 --- the `resume-start` tool's ask (040056)

- **Added:** `TOOL_ASKS` has a row for `resume-start`: kind `line`, line type `resume-go`
  - the toolbox's `HARNESS_TOOL_SCRIPTS` has its front matter (`resume-start`, `approve: true`, optional `agent`)
  - no field is dropped, renamed or newly required
- **Programs that must rebuild:** fx-microtoolbox (mito) takes the built-in; fx-microharness (maha) already takes the `resume-go` line
- **Pins that must move:** mito to v8.34.0 once released


## 8.33.0 --- `resume-go-all` feature and the design's rules for `all` (104536, 104857, mitp-1)

- **Corrects 8.32.0:** the wire shape of `resume-go` with `all` is unchanged; what `all` means and when it is sent is now as the design has it
  - 8.32.0's docs said `all` left the queue's state alone and let a front end send it to an older harness; both were wrong
- **Additive:** `ui_events::HARNESS_FEATURE_RESUME_GO_ALL` (`resume-go-all`): the harness acts on `all`; an app or MICA never sends `all` without it, as an older harness reads it as a bare go
- **Meaning of `all`:** a bare go that also releases `age`, `crash-loop` and `other` holds, and the queue's own `rejected` hold until the queue is done; `load` and the pacer still hold
- **Docs:** `docs/resume-queue.md` "The input" (a named go also starts a `queued` entry, past the pace, `load` and the pacer); `docs/tool-surface.md` gains the `resume-go` row (`resume-start {agent?}`, gate approve), the feature `line-resume-go` and `resume-go` in maha's allowed list
- **Fixtures:** `resume-session.jsonl` gains a go-all, its answer and a refused go (`all` with a conversation); `resume_fixtures.rs` asserts `Go::All` and the refusal; new `resume-remembered.jsonl` has entries with `provider` and `usage_limits`, an API one and an old one
- **Programs that must rebuild:** maha (offers `resume-go-all`, acts on `all`); miha and the apps send `all` only when offered it; pin this release, not 8.32.0
- **Break sites:** none


## 8.32.0 --- `resume-go` all, `RememberedAgent` provider fields, toolbox_config test fix (104536, 104857, 090345; mitp-1)

Programs that must rebuild: maha (both wire changes; pin 8.32.0) and the front end that sends `resume-go` with `all`. Nothing else moves a pin.


### `resume-go` can start every held entry (104536)

- **Additive:** `resume::Go` becomes an enum, `Queue` (a bare go), `One(Target)` and `All`; the wire gains `{"type":"resume-go","all":true}`
  - `all: true` with a conversation is refused; `all: false` alone is a bare go
  - an older harness ignores `all` and does a bare go
- **Programs that must rebuild:** the front end that sends it, and the harness (maha) that acts on it; both pin this release
- **Break sites:** a Rust program that builds or matches `Go(None)` or `Go(Some(t))` must move to `Go::Queue` and `Go::One(t)`; the wire is unchanged for them
  - only maha's `resuming.rs`, lines 2516 and 2527 (`Go(None)`, `Go(Some(target))`), plus a new `Go::All` arm
- **Fixtures:** `resume-limited.jsonl` gains a go-all and its answer; `docs/resume-queue.md` "The input"

### `RememberedAgent` gains `provider` and `usage_limits` (104857, mitp-1)

- **Additive:** `resume::RememberedAgent` gains two optional fields, `provider` and `usage_limits`, both omitted when unknown; an older file reads as neither
- **Meaning:** `usage_limits: false` means the agent runs on an API provider, so no Claude account's window holds it; absent counts as on the subscription
- **Programs that must rebuild:** maha (fx-macroharness), which writes the fields and holds only entries on the subscription; move its pin to this release
- **An older harness** drops both fields when it rewrites `harness.local.json`

### toolbox_config tests no longer see the macrospace above the temp folder (090345)

- **Additive:** `microprotocol_util::locations::pin_macrospace(root, found)` fixes what `macrospace_of(root)` gives, for tests
- **Tests only otherwise:** the `toolbox_config` fixture pins its microspace to no macrospace, so this repo's `tmp/` inside a macrospace no longer leaks that macrospace's rules into five tests
- **No program must rebuild or move a pin**


## 8.31.0 --- `roles` joins the installer's config links (084957, mitp-1)

- **Additive:** `INSTALLER_LINKS` (`microprotocol-sandbox`, `links.rs`) gains `("roles", true)`, so `~/.config/fx-agents/roles/` counts as a declared link when it leads into `current`, as `rules` does
  - mirrors fx-microskills' `CONFIG_LINKS` (075650)
- **Programs that must rebuild:** miha, which refuses an undeclared `roles` link at start; it must pin this release before it releases
- **Break sites:** none: a public constant gains an entry
- **Docs:** `docs/nofollow.md`


## 8.30.0 --- the usage log names the agent; compactions carry usage (075332, part of 074756)

- **Additive:** `CoreConfig` gains `agent` (`Option<String>`, the agent's folder name), left out when unset
- **Additive:** `Record::Compacted` and `Body::Compaction` gain `usage` (`Option<CompactionUsage>`), left out when unset
  - `CompactionUsage` (new, in `core_wire`) holds `input`, `cache_read`, `cache_created`, `output`, `reasoning` and `latency_ms`, all optional
  - an older reader ignores them; an entry or record without them reads as before
- **No new field for the trigger or the cache lifetime:** a usage row's trigger is the submit's `origin` (absent: the human), and its cache lifetime is the provider's `anthropic_cache_ttl`
- **Break sites:** a struct literal without `..` gains a field and would not compile
  - `CoreConfig`: microloop `testing.rs:30`, microclaude `main.rs:2236` (microharness `link.rs:131` already sets `agent`)
  - `Record::Compacted` and `Body::Compaction`: microclaude `main.rs:1336` and `:3034`, microharness `microharness-events/src/record.rs:250` and `microharness-core/.../providers/tests.rs:600`
- **Programs that must rebuild:** microloop (writes the rows), microharness (sends `agent`, logs the compaction usage), microclaude (only to compile)
- **Pins that must move:** none now; milo (075333) and miha (075334) move theirs when their steps start
- **Docs:** `docs/core-protocol.md` (`configure`, `compacted`) and `docs/segment-format.md` (the `compaction` entry)


## 8.29.0 --- a reminder that runs a call: the fields (105032, mitp-1 of 100857)

- **Additive:** `ScheduledPrompt` gains `call`, `timeout`, `last_exit` and `running`, all left out when unset
  - `call` is `ReminderCall {tool, args}`; `prompt` may be empty with a `call`
  - an older reader ignores them; an entry without them reads as before
- **Feature claim:** `HARNESS_FEATURE_REMINDER_CALLS` (`reminder-calls`), offered by the macro harness beside `reminders`
  - a program offers or reads the `call` argument only when the feature (and, for miha, the toolbox's `--features`) lists it
- **New:** `ReminderRun {exit, stdout, stderr, timed_out, bytes_cut, needs_session}`, `ReminderRun::wakes`, `call_text`, `ScheduledPrompt::timeout_secs`
  - `needs_session` is not in the design's list: maha must tell "a gate asked, nothing ran" from a failure
  - the constants `REMINDER_TIMEOUT_DEFAULT_SECS` (60), `REMINDER_TIMEOUT_MAX_SECS` (600) and `CALL_STREAM_MAX_BYTES` (1024)
- **Also new:** `Schedule::words`, the schedule in a few words, for maha's own copy to use
- **Break sites:** a `ScheduledPrompt { .. }` literal without `..Default::default()` would not compile
  - one in another repo: maha's `listing` (`macroharness-prompts/src/schedules.rs`), already setting the fields in maha's tree, so fine at maha-1's pin move
- **Programs that must rebuild:** mito, miha, maha (and scki, macs to show the fields), moving their pins in the design's order: mito, miha, then maha last
- **Pins that must move:** none now; each repo moves its own when its step starts
- **Docs:** `docs/scheduled-prompts.md`, "A reminder that runs a call"; one entry added to `docs/protocol-catalog.jsonl`


## 8.28.0 --- `KEEP-SINCE` keeps plain logs past 30 days (003946, mitp 102359)

- **Additive, no wire change:** the writer's 30-day sweep reads `logs/KEEP-SINCE`, in the parent of its folder
  - a file past 30 days stays while its next midnight, in its own offset, is after that time
  - no file, or text that doesn't parse: today's rule
- **New:** `microprotocol_log::{expired_keeping, parse_keep_since, KEEP_SINCE}`; `expired` is unchanged
- **Fixture:** `files.json` gains `sweep_keep`; `sweep` is as it was, so an old copy still passes
- **Programs that must rebuild:** every program that writes plain logs, to pick the rule up at its next pin move
  - **now:** micl and miha (the token analysis reads their logs)
- **Break sites:** none found: a client that takes each entry of `logs/` as a program folder would meet `KEEP-SINCE`
  - none does in the repos' production code; `fx-microscope`'s `microscope-testkit/src/lib.rs:1053` lists files under `logs/` in a test helper
- **Docs:** `docs/logging.md`, "The writer" and "The fixture"


## 8.27.0 --- the diff block of an instruction file (081938)

- **Additive:** `entry::Instructions` gains `diff` (bool), `from` and `to` (`Option<String>`), all left out when unset
  - `text` holds a unified diff when `diff` is true
- **Feature claim:** `core_wire::FEATURE_INSTRUCTIONS_DIFF` (`instructions-diff`)
  - a core claims it once its seed applies diff chains and its turns render diff blocks
  - the agent sends a diff only to a core that claims it, and a whole block otherwise
  - a core pinned before this release would show a diff as the file's whole text, so it must never get one
- **New:** `instructions_diff::{make_diff, apply_diff, text_hash}`; `context::instructions_blocks` writes a diff block with `diff="true" from="..." to="..."`
  - `text_hash` (16 hex digits) is the one function for `from` and `to`
  - a rewrite past 4 million table cells is one removal and one addition
- **New dependency:** `sha2` in `microprotocol`, already in the workspace
- **Break sites:** an `Instructions { .. }` literal without the new fields (add `..Default::default()`)
  - **miha:** `crates/microharness-core/src/cores/instructions.rs:134`, `crates/microharness-core/src/conversation/rules/recipe.rs:507`, `crates/microharness-core/src/cores/instructions/tests.rs:8`
  - **micl:** `crates/microclaude/src/main.rs:2102`, `:2118` and `:3121` (tests)
  - **milo:** `crates/microloop/src/turn/tests.rs:266` and `:286` (tests)
- **Programs that must rebuild:** none now; miha sends diffs and micl applies them in later steps
- **Docs:** `docs/instructions-in-prompt.md`, "The diff block"


## 8.26.0 --- `tokens` and `max_tokens` on `prompt` and `context-status` (075217)

- **Additive:** `GateRequest::Prompt` and `Event::ContextStatus` gain optional `tokens` and `max_tokens` (`u64`)
  - `tokens`: the input size of the agent's last request; 0 after a compaction or a clear
  - `max_tokens`: the recommended maximum context per call
  - both left out when none; an older reader ignores them, and an older harness leaves them out
- **Break sites:** a literal of either variant without the fields
  - **miha:** `crates/microharness-core/src/ui/jsonl.rs`, about line 192 (the `WireRequest::Prompt` literal in `prompt()`)
  - **miha:** `crates/microharness-events/src/events.rs`, about line 991 (the `WireEvent::ContextStatus` literal) and its test, about line 1023
  - **scki and macs:** Swift decoders, so nothing breaks; they decode the fields
- **Programs that must rebuild:** miha, to send them; scki and macs, to show them
- **Docs:** `docs/context-tokens.md`


## 8.25.0 --- `window` on `open-file-viewer`, and the `viewer-window` feature (112413)

- **Additive:** `ui_events::Event::OpenFileViewer.window: bool`
  - true asks for the viewer in a new window of its own; false, the default, is beside the agent's transcript
  - left out when false, so today's lines are unchanged; an older reader ignores the key
- **Additive:** `HARNESS_FEATURE_VIEWER_WINDOW` (`viewer-window`): the harness acts on `window`, by telling every app to show the viewer in a new window
  - MICA sends `window` true only under a harness that named it
- **Break sites:** a `WireEvent::OpenFileViewer` literal without `window`
  - **miha:** `crates/microharness-events/src/events.rs`, about line 960 (`to_wire_line`) and the test at about line 1040
  - no other repo in the tree names it
- **Docs:** `docs/viewer-protocol.md`, the field, the feature and the versions table


## 8.24.0 --- the heading of an instruction block reads right at every level (173333)

- **Text change:** the heading of an `<instructions>` block now reads `a {level}-level instruction file`
  - level `all` read "a all instruction file"; it carries a list, not a file, so it now reads `a list for every level` and leaves the path out
  - the wording is in `context::instructions_blocks`; the block's attributes and escaping are unchanged
- **Pins that must move:** miha moves its pin and regenerates its golden once; the golden holds the text three times
  - miha: `tests/golden/rule_on_demand.txt` (the `all` heading, 3 times)
  - micl: `crates/microclaude/src/main.rs:3020` builds the old heading (`a user instruction file`) in a test
- **Docs:** `segment-format.md` names `phone` as a `core` value of `session` and `compaction`, and says a copied entry is the same object, not always the same bytes (112408)
- **Notes missing from 8.19.0 (110914):** v8.19.0 also carried these, which its section does not name
  - **Additive wire field:** `GateRequest::Approve` gains an optional `five_minutes`; left out when absent, a present `false` is sent; an older reader ignores it (docs/approve-five-minutes.md)
  - **Additive audit event:** `notification` `refused`, a client's answer that the harness refused (docs/audit-log.md)
  - **Behavior:** `audit::is_notable` counts a `notification` `refused`, so maha's unseen count includes it after its rebuild
  - **Break site at a pin move:** a struct-literal builder of `GateRequest::Approve` must add `five_minutes`; miha's `ui/jsonl.rs:249`
  - **Rebuild:** no program must rebuild; no pin must move


## 8.23.0 --- one builder for a submit's content, and a features claim in `ready` (162719)

- **Additive:** `core_wire::Submit::content()`: the model's content from every field of a submit (context, origin, direct output, mail, instructions)
  - both cores call it, so neither drops a field the other uses
- **Additive:** `core_wire::Ready.features: Vec<String>`, `Ready::with_features`, `Ready::claims` and `FEATURE_INSTRUCTIONS`
  - left out when empty; an older core sends none, and an older agent ignores the key
  - a core claims `instructions` only once it builds its turns with `Submit::content`
- **Break sites:** `Ready` is no longer `Copy`, since it holds a list
  - a use that copies a `Ready` clones it
  - a literal of `Ready` that names every field without `..` needs `features`
  - **miha:** `crates/microharness-core/src/cores/link.rs`, `protocol_refusal`, uses `ready` after `ready.is_some_and(..)` consumes it
    - use `ready.as_ref().is_some_and(..)` and `ready.as_ref().map_or(..)` at the pin move
    - the same code is in miha's worktrees
  - no other repo breaks
- **Pins that must move:** micl (162720) and milo (162721) move to v8.23.0, call `Submit::content` and claim `instructions`
  - then miha drops its `--version` check and folds unless the core claims the feature


## 8.22.0 --- the `<instructions>` block and its escaping (152844)

- **Additive:** `entry::Instructions { id, level, path, text }`, `Entry::instructions()` and `Entry::with_instructions()`: the `instructions` of a `user` entry; left out when empty
- **Additive:** `core_wire::Submit.instructions: Vec<Instructions>` and `Submit::with_instructions`; left out when empty, and an older core ignores it
- **Additive:** `context::instructions_blocks`, `context::user_content_full` and `context::escape_instructions_tags`
  - an `<instructions id="ID" level="L" path="P">` block per file, closed by `</instructions id="ID">`, as the first lines of the `<turn-context>` block
  - `user_content_with_mail` is unchanged; `context::build` renders an entry's files
- **Behavior:** the escape pattern gains `instructions`: a file, a mail or a direct-output copy cannot close or open a block of any kind
- **Behavior:** `harness_line` and `shell_text` make a `<` that opens an `instructions` tag `&lt;`
- **Break sites:** a literal of `Submit` that names every field without `..` needs the new field
  - none found in miha, micl or mclo today
- **Pins that must move:** miha (miha-2) and micl (micl-1) move to v8.22.0 to use the block
  - miha-2 also applies `escape_instructions_tags` to the toolbox's tool results, except `read-file`


## 8.21.0 --- the nudge carries its mail ids, and the mail shows in the prompt (135945)


- **Additive:** `ui_events::GateReply::Line` gains `mail_ids: Vec<String>`: the ids of every message the nudge covers, oldest first; left out when empty
  - an older MICA ignores it and reads its mail as before
- **Additive:** `entry::Mail { id, text }`, `Entry::mail()` and `Entry::with_mail()`: the `mail` of a `user` entry; left out when empty
- **Additive:** `core_wire::Submit.mail: Vec<Mail>` and `Submit::with_mail`; left out when empty, and an older core ignores it
- **Additive:** `context::mail_blocks` and `context::user_content_with_mail`
  - a `<macromail id="ID">` block per message, closed by `</macromail id="ID">`, inside the `<turn-context>` block after the direct output
  - `user_content_with` is unchanged; `context::build` renders an entry's mail
- **Behavior:** the escape pattern for direct output gains `macromail`, so a body cannot close its block or open another
  - it also escapes a `macromail` tag in a direct-output copy
- **Break sites:** a pattern or literal of `GateReply::Line` or `Submit` that names every field without `..` needs the new field
  - none found in miha or maha today
- **No cap here:** the design's 12 KB is miha's to apply
- **Rebuild:** no program must rebuild; miha-1 and maha-2 use the fields when they move their pin
- **See:** `docs/mail-in-prompt.md`


## 8.20.0 --- a role is an open name, and `$(role)` in the prompt recipe (144936)


- **Wire:** `agents::Role` is a name: `Role(String)`, `serde(transparent)`, so a line is the bare string it was
  - today's lines are unchanged: `coding`, `design`, `review`, `other`
  - an older decoder reads a name it doesn't know (`engineer`, `code-reviewer`) as `other`
- **Additive:** `Role::new`, `as_str`, `is_other`, `is_folder_name`, `Role::OTHER`, `From<&str>`, `From<String>`, `Display`; `Default` is `other`
- **Additive:** `microprotocol_util::roots::is_role_name`: ASCII letters, digits, `-` and `_`, starting with a letter or digit, up to 64 characters
- **Additive:** `microprotocol_sandbox::policy::expand_recipe_path(text, env, role)`
  - `$(role)` may fill a whole path segment after the root, in a prompt recipe's paths only
  - no role, or a role that is no folder name, gives `NoValue`, so `undefined=ok` leaves the line out
  - `$(role)` glued to other text, or first in the path, is a `Syntax` error
  - sandbox rules, tool paths and text values keep today's grammar and refuse `$(role)`
- **Additive:** `ui_events::Request::AgentStarted` gains `warning: String`, left out when empty
  - a line for the model about the start, such as a role that was no folder name and started as `other`
  - an older reader ignores the key; today's lines are unchanged
  - **Break site:** code that builds `AgentStarted { .. }` with no `..` needs `warning`: maha's `hub/starting.rs:787` and miha's `tools/agents/tests.rs:161, 184, 263, 326, 401`
- **Break (Rust API):** `Role` is no longer `Copy`, and `Role::Coding`, `Design`, `Review` and `Other` are gone
  - miha: `tools/agents/tests.rs:90, 284, 286`
  - maha, uses of the variants: `spaces/agents/tests.rs:106, 148, 156, 364` and `core/hub/tests/starting.rs:503, 691, 706, 779, 780`
  - maha, copies of a `Role`: `hub/auditing.rs:458`, `hub/starting.rs:270` and `:305`, `hub/starting.rs:656`, `hub/tests/starting.rs:771`
- **For maha-1:** `hub/pacing.rs:592` finds the pacer's reviewer class by `role == Some(Role::Review)`
  - the new names (`code-reviewer`, `design-reviewer`, ...) won't match it; decide the rule, such as a role ending in `-reviewer`
- **Rollout:** an older miha or maha that reads and writes back `agent.json` or a summary turns `engineer` into `other`, which loses data
  - no new role name may be set until miha and maha are installed with this pin
- **macs** (Swift) shows a new name as `other`
- **Rebuild:** miha and maha when they move their pin; no other program must rebuild
- **Next:** miha-1 (144937) and maha-1 (144938)


## 8.19.0 --- a `bad-config` start refusal, and exit codes for the start refusals (130743)


- **Additive:** `agents::StartRefusal::BadConfig`, on the wire as `bad-config`: the config didn't load (a clash, a bad file); `detail` has MICA's text
  - an older reader decodes it as `other` and still shows `detail`
- **Additive:** `StartRefusal::exit_code() -> Option<i32>` and `StartRefusal::from_exit_code(i32) -> Option<StartRefusal>`, one table both ways
  - 78 `bad-config` (`EX_CONFIG`), 79 `bad-provider`, 80 `bad-model`, 81 `name-taken`
  - MICA's own 1 and 2 are left alone; any other code names no reason
  - see `docs/agent-starting.md`
- **Break site:** miha's `crates/microharness-core/src/tools/agents.rs:397` (`refused`) matches every `StartRefusal` variant with no `_` arm
  - it needs a `BadConfig` arm at miha's pin move (miha-2)
- **Rebuild:** miha (the arm above) and maha (to read the codes) when they move their pin; no other program must rebuild
- **Next:** maha-2 reads `from_exit_code` first; miha-2 exits with `exit_code()`


## 8.18.1 --- chat-completions request lines carry a system hash


- **Behavior:** `sessionlog::request_summary` hashes the leading `system` and `developer` messages under `system` when the body has no top-level `system`, so chat-completions request lines carry a `system` hash
- **Wire:** no change
- **Rebuild:** no program must rebuild; no pin must move


## 8.18.0 --- the session log becomes log lines


### `sessionlog` writes `event:` lines, not YAML

- **Behavior:** `sessionlog::log(kind, fields)` writes a debug line `event: <kind> <compact JSON>` through `tracing`, so the program's log layer (`microprotocol-log`) files it; nothing is written to a session YAML (`docs/session-log.md`)
- **Additive:** `sessionlog::log_at(Level, kind, fields)`, `sessionlog::Level`, `sessionlog::request_summary`, `sessionlog::short_hash`; `microprotocol-util` now depends on `tracing`
- **`log_request(body)`** writes one debug line: the model, the message count, the bytes, and 12-hex sha-256 prefixes of `system` and `tools`; it returns `bool` now, not `()`, and does no work when debug is off
- **Deprecated, kept until the next major:** `set_log_file` (remembers the path only), `session_log_file` (returns it), `check_log` (finds nothing) and `HEADER` (unchanged)
  - **A client** that calls them needs `#[allow(deprecated)]` under `-D warnings`: miha (`check_data.rs`, `conversation.rs`, `cores/link.rs`) and micl (`main.rs`), in miha-11 and micl-3, until those calls go
- **Removed:** the YAML writer and the request dedup: `dump`, `new_wire_body`, `normalize`, `unwrap_arguments`, `unwrap_response`; no client uses them
  - rebuild: fx-microloop (milo-1), fx-microclaude (micl-3) and fx-microharness (miha-11) when they move their pin
  - the programs drop contents and set levels at their own call sites (see the conversation-records design)
- **Tests that read the YAML now read nothing:** the file is never written, so `read_to_string(session_log_file())` gives `""`
  - a `contains` check fails; a `!contains` check passes without testing anything
  - miha-11 reworks `cores/toolhost.rs` (about lines 957, 1195, 1206) and `cores/link/tests.rs` (about line 807), `tools/tests.rs` and `mcp/oauth/tests.rs`, and does not leave them passing


## 8.17.0 --- an agent sends another a slash command; test folders cleaned up


### The `agent-command` request

- **Additive:** `ui_events::Event::AgentCommand { req, agents, command }`, answered by `ui_events::Request::AgentCommandResult { req, results, detail? }` (`docs/agent-command.md`)
  - new types in `agents`: `Command`, `CommandKind`, `CommandOutcome`, `CommandResult`, `COMMAND_DEFAULT`
  - the features `HARNESS_FEATURE_AGENT_COMMAND` (maha offers it) and `HARNESS_FEATURE_AGENT_COMMAND_TARGET` (miha offers it)
- **Additive:** `GateReply::Line` gains `by: Option<String>`, the sender's `CODE/STAMP` on a `harness` line; omitted when absent
- **A rule for miha-5:** the resume note is the first `harness` line with no `by`; a sent command is a `harness` line with `by` and is never the note (`docs/line-origin.md`)
- **Older readers:** an older macro harness never offers `agent-command`; an older MICA ignores `by`
- **Break sites:** a pattern on `GateReply::Line` that names every field without `..`, or builds one with a struct literal (add `by: None`); a `match` on `Event` or `Request` with no wildcard
- **Must rebuild:** fx-macroharness (maha-3) and fx-microharness (miha-4), which move their pin to this release; decoders ship first


## 8.16.0 --- usage windows from the usage endpoint, and the resumed list


### The resume queue's `resumed` list

- **Additive:** `resume::Event::ResumeQueue` gains `resumed: Vec<Resumed>` (`Resumed {microspace, stamp, name, address, why}`), the agents this relaunch brought back
  - kept on every snapshot, the done one included, capped at the latest `RESUMED_MAX` (50); omitted when empty (`docs/resume-queue.md`)
  - "nothing to resume" now means `entries` and `resumed` both empty
- **Older readers:** ignore `resumed`
- **Break sites:** a pattern on `Event::ResumeQueue` that names every field without `..`, or builds one with a struct literal
- **Must rebuild:** fx-macroharness (it builds the event) and the front ends that decode it, when they pin this tag
- `docs/star-agents.md`: the `conversations` listing carries `stay_awake` (text only)


### UsageLimits::from_oauth_usage

- **No wire change:** `UsageLimits::from_oauth_usage(body, observed_at)` makes a `usage-limits` event from the endpoint's `five_hour` and `seven_day` objects (`docs/usage-limits.md`)
  - utilization is a percent on the endpoint, scaled to 0 to 1
- **Break sites:** none
- **Must rebuild:** nothing; fx-microclaude uses it when it pins this tag


## 8.15.1 --- an empty log level counts as unset


### microprotocol-log: resolve

- **No wire change:** `resolve(flag, config)` treats an empty or whitespace-only value as unset, so it falls to the next source, then info (`docs/logging.md`)
  - `docs/logging.md` also states the program-name rule: a name that is empty, has a `/` or starts with `.` is rejected
- **Break sites:** none
- **Must rebuild:** nothing; a program sees the change when it pins this tag


## 8.15.0 --- a shell can say it is sleeping


### The sleep and wake marks, frames and status

- **Additive:** the marks `ESC ] 7717 ; sleep[=SECONDS] BEL` and `ESC ] 7717 ; wake BEL` (`shell::sleep_mark_bytes`, `WAKE_MARK`, `Sleep`, `parse_sleep`, `parse_sleep_text`, `SLEEP_MAX_SECS`)
  - the process frames `shell-sleep {id, seconds?}` and `shell-wake {id}` (`shell::Event::Sleep`, `Event::Wake`)
  - `ShellCommandInfo.wakes`: optional, present only while sleeping with a length
  - `WorkerStatus::Sleeping`, the token `sleeping` (`docs/shells.md` "The sleep mark", `docs/workers.md`)
- **Older readers:** see the status `sleeping` as `unknown`, ignore `wakes`, and decode the new frames as `Unknown`; `parse_mark` and `plain_text` drop the marks
- **Break sites:**
  - a `match` on `shell::Event` with no wildcard arm
  - a `match` on `WorkerStatus` with no wildcard arm
  - a `ShellCommandInfo` struct literal (it gains `wakes`)
- **Must rebuild:** programs with such a `match` or literal; the rest only to use the new items


## 8.14.0 --- microprotocol-log, the suite's plain logs, and Why::Open


### microprotocol-log (new crate)

- **Additive, no wire change:** the line, the levels, the file names, the shared writer, the `tracing` layer, `init`, `init_stderr`, `resolve`, `critical!` and the panic hook (`docs/logging.md`)
  - `tests/fixture/` is the fixture that `FXLog` (Swift) and `fx_macromail.log` (Python) play
  - a line break and a carriage return in the text are written `\n` and `\r`
  - depends on `tracing` and `tracing-subscriber` (features `registry` and `std` only)
- **Break sites:** none
- **Must rebuild:** nothing; each program pins this tag when it adopts the crate


### resume::Why::Open

- **Additive:** `Why::Open` joins `Why` (`docs/resume-queue.md`)
- **Break sites:** a `match` on `Why` with no wildcard arm
- **Must rebuild:** programs that match `Why` exhaustively


## 8.13.0 --- a reminder's every minimum of 1 minute


### Schedule::check_reminder

- **Additive, no wire change:** `Schedule::check_reminder` accepts an `every` of 1 minute or more (`REMINDER_EVERY_MIN_SECS`, 60)
  - `Schedule::check` and `EVERY_MIN_SECS` (1 hour) are unchanged: `schedule-prompt` and workers keep the 1 hour minimum
  - `ScheduleError::reminder_detail` gives the line for the model: `TooSoon` names the 1 minute limit
  - the refusal code stays `too-soon`
- **Break sites:** none
- **Must rebuild:** nothing; mito calls `check_reminder` when it pins this tag


## 8.12.0 --- tool_ask answer docs, spawn pass_fd and timeout, harness-command


### harness-command in HARNESS_TOOL_SCRIPTS

- **Additive, no wire change:** `HARNESS_TOOL_SCRIPTS` lists `harness-command`, with its front matter in `shipped/`
  - it has `asks-harness: command` and no `approve`: the harness gates each call by the command's own class
  - the per-command tools still come from the commands table, with no front matter
- **Break sites:** none; nothing must rebuild


### tool_ask: what a line ask's answer holds

- **Docs only, no wire change:** `AskKind::Line` and `ToolsDown::Answer` now say what comes down
  - the answer `body` of a `line` ask is maha's answer event as MICA reads it (`agent-started`, `start-refused`, `agents`, `stop-answer`)
  - `ok` is true for maha's answer events, `start-refused` included, and for the harness's own tier refusal
  - `ok` is false, with a string reason, for whatever else the harness answers itself instead of an answer from maha: not in the table, declined, the gate ended, ^C, no answer from maha in 120 s, or the link lost
  - the 120 s is the harness's own wait; the toolbox built-in has no deadline of its own (`ToolsUp::Ask` says so)
  - a `tier` start carries `provider` and `model` empty
  - the harness fills them from its config, and answers `start-refused` (`bad-provider` or `bad-model`) if the tier maps nothing
- **Break sites:** none
- **Must rebuild:** nothing


### spawn: pass_fd and timeout

- **Additive:** `microprotocol_util::spawn::spawn_child_with_options` and `SpawnOptions { timeout: Option<Duration>, pass_fd: Option<RawFd> }`, and `spawn::PASS_FD` (3)
  - `pass_fd`: the child gets that fd as fd 3, and no other
  - `timeout: None`: no deadline
  - `spawn_child` and `spawn_child_with_sink` keep their signatures
- **Break sites:** none
- **Must rebuild:** nothing; fx-microtoolbox (the ask built-in) takes it at its pin move


### agent-shells feature name

- **Additive:** `shell_link::TOOLBOX_FEATURE_AGENT_SHELLS` (`agent-shells`), the name a toolbox reports in `--features`
  - the same string as the hello and harness names
  - `docs/agent-shells.md` also documents `run-shell`'s `args.whole`
- **Break sites:** none
- **Must rebuild:** nothing; fx-microtoolbox and fx-microharness take it at their pin move


## 8.11.0 --- switch-requested, agent-shells, tools-in-toolbox


### agent-shells

- **Additive wire, an agent's shells belong to it** ([docs/agent-shells.md](docs/agent-shells.md)): the toolbox starts and holds the shells, and the macro harness relays
  - new module `shell_link`: the shell link's frames `LinkUp` and `LinkDown`, the control lines `ShellsDown` (`shells_identity`, `busy_shells`) and `ShellsUp` (`busy_shells`, `shells_resumed`), and the package files `ShellsFile` (`shells.json`) and `StoppedFile` (`stopped.json`)
  - the feature `agent-shells`: `HELLO_FEATURE_AGENT_SHELLS` (MICA's `hello`) and `HARNESS_FEATURE_AGENT_SHELLS` (the `harness` line)
  - `shells-reset` (the toolbox's first frame at every start) and an optional `req` on `shell-open`, `shell-opened` and `shell-open-refused`
  - toolbox control protocol 11 (`TOOLBOX_SHELLS_PROTOCOL`); OAuth keeps 10, and the next step takes 12
  - the environment variable `MICA_SHELLS_FD` (`SHELLS_FD_ENV`) names the link's file descriptor
  - MICA's `shell-run`, `shell-wait` and `shell-interrupt` lines stay for one more minor, for an older harness
- **Break sites:** none, no existing enum gains a variant
- **Must rebuild:** nothing; fx-microtoolbox (mito-1), fx-microharness (miha-1) and fx-macroharness (maha-1) take it at their pin move
- **Order:** fx-microprotocol first, then fx-microtoolbox, then fx-microharness and fx-macroharness together
- **Docs:** `shells.md` no longer says a restart keeps the shells


### switch-requested

- **Additive wire, MICA to its container:** `switch-requested {agent}` (`Event::SwitchRequested`), MICA's last event when it switches to the agent with that stamp ([docs/switch-requested.md](docs/switch-requested.md))
  - offered by the `harness` line's feature `switch-requested` (`HARNESS_FEATURE_SWITCH_REQUESTED`), or, with no `harness` line, by the environment variable `MICA_SWITCH_REQUESTED=1` (`SWITCH_REQUESTED_ENV`)
- **Break sites:** a Rust decoder with an exhaustive `match` over `Event` needs an arm
  - fx-microharness `from_wire`: `WireEvent::SwitchRequested { .. } => return None`, until its own step sends the event
- **Must rebuild:** nothing; fx-microharness (miha-1), fx-macroharness (maha-1) and fx-microscope (mics-1) take it at their pin move
- **Order:** fx-microprotocol first, then fx-microharness, fx-macroharness and fx-microscope in one round
  - an older fx-macroharness must not run the new MICA: it offers no feature, so the new MICA would re-execute under it
  - an older fx-microscope still works
- **Docs:** `core-protocol.md` and `tool-output.md` no longer say the core copies `_meta["mica/show"]` into the entry: under direct output, microharness adds `show` and `direct` itself


### tools-in-toolbox

- **Additive wire, the harness's own tools run in the toolbox** ([docs/tools-in-toolbox.md](docs/tools-in-toolbox.md)): the toolbox runs each as a built-in child process, which asks the harness through it
  - new module `tool_ask`: the control lines `ToolsUp::Ask {call_id, kind, body}`, `ToolsDown::Answer {call_id, ok, body}` and `ToolsDown::Commands {commands}`, with `AskKind`, `GateClass` and `CommandEntry`
  - the fixed table of who may ask what: `TOOL_ASKS` (tool, kind, allowed line types) and `ask_allowed(tool, kind, body, commands)`
  - toolbox control protocol 12 (`TOOLBOX_TOOLS_PROTOCOL`); the ask channel is fd 3 (`ASK_FD`), flagged by `asks-harness:` in the front matter
  - `microprotocol-sandbox`: `HARNESS_TOOL_SCRIPTS`, the front matter of the moved tools (the agent tools, `ask-human`, `set-progress`, `end-agent`, `output-show` and the macro slash tools); not offered until the toolbox and the harness take them
- **Break sites:** none, no existing enum gains a variant
- **Must rebuild:** nothing; fx-microtoolbox (mito) and fx-microharness (miha) take it at their pin move
- **Order:** fx-microprotocol first, then fx-microtoolbox and fx-microharness together
  - a harness sends no `commands` and no `answer` to a toolbox that says protocol 11 or less, and keeps the tools itself


## 8.10.0 --- night wave: harness events, reminders, direct output, fenced links, MCP sign-in

- **Additive wire, harness protocol:**
  - `harness-event {text}` (`Request::HarnessEvent`), under the hello feature `harness-event`: a note for the agent, no answer; `text` is the bare note, which the MICA shows as `[harness: TEXT]` ([docs/harness-event.md](docs/harness-event.md))
  - `direct_output` on the `submit` frame (`core_wire::Submit`), `direct` on `tool-result` (`Body::ToolResult`) and on `mcp_call` (`McpDown::McpCall`), and a `direct_output` rider on the `user` entry; all left out when empty or false ([docs/tool-output.md](docs/tool-output.md), "Direct output")
  - under the harness feature `reminders`: `reminders-changed {}` (`Event::RemindersChanged`), `reminder-cancel {microspace, stamp, id}` (a standalone frame, `scheduled_prompt::ReminderCancel`, a client to the macro harness: no `Request` variant), `reminder` on the `line` of origin `schedule` (`GateReply::Line`), and `queued` on each `scheduled-prompts` entry (`ScheduledPrompt`)
  - audit kind `reminder`, event `fired` (`audit::KIND_REMINDER`, `EVENT_FIRED`)
- **Code:** the schedule time maths moves into `scheduled_prompt.rs` from maha's `macroharness-prompts` (`Zone`, `Local`, `parse_time`, `format_time`, `format_in`, `next_calendar`, `first_due`, `next_after`, `decide`, `Due`)
- **Deprecated, still sent and read until the next major release:** `prompt-schedule`, `prompt-cancel`, `prompt-scheduled`, `prompt-cancelled`, `prompt-refused`, and the feature `prompt-schedules`
- **Changed text:** the agent status `StopsAfterTurn` reads "Stopping after turn"; a client that matches the old text must change it
- **Source breaks:**
  - every `Body::ToolResult` literal without `..` must add `direct`
  - every `core_wire::Submit` literal must add `direct_output`
  - a literal of `McpDown::McpCall` naming every field (add `direct`)
  - a literal or pattern of `GateReply::Line` naming every field (add `reminder`)
  - a literal of `ScheduledPrompt` naming every field (add `queued`)
  - an exhaustive `match` on `Event` or `Request` (new variants)
- **Order:** mitp is released first, then the decoders move their pins
- **Must rebuild:** nothing; fx-microharness, fx-macroharness, fx-microtoolbox, fx-microclaude (micl-1) and fx-microloop (milo-1) take it at their pin move; FXMacroscope is Swift and pins no mitp crate
- **API note:** `context::user_content_with` takes the direct output, so `user_content` keeps its signature; micl calls `user_content_with`
- **Additive wire, OAuth for MCP servers** ([docs/mcp-client.md](docs/mcp-client.md)):
  - `auth` (`"oauth"`) on `McpServerSpec`, left out when absent
  - `mcp_auth {server, authorization}` (`McpDown::McpAuth`), `McpState` variants `NeedsSignIn`, `Unauthorized` and `InsufficientScope`, `scope` on `McpStatus`, and `oauth` on `McpServer`
  - the toolbox says `TOOLBOX_MCP_AUTH_PROTOCOL` (10); a harness sends an oauth server only to a toolbox that says 10 or more
  - harness protocol: `mcp-token-wanted` (`Event::McpTokenWanted`), `mcp-login`, `mcp-logout` and `mcp-token` (`Request::McpLogin`, `McpLogout`, `McpToken`); tokens are a `Secret`, which `Debug` redacts
  - the harness frames' wire names are kebab-case, as every other harness frame's, not the design's snake_case
  - the toolbox frames and values stay snake_case, as the design has them: `mcp_auth`, `needs_sign_in`, `unauthorized`, `insufficient_scope`
  - the new keys are read from the user's own files only: `auth` and `oauth` in an OK'd space definition are ignored with a warning
- **Additive wire, links** ([docs/nofollow.md](docs/nofollow.md)):
  - an optional `fenced_links` (a list of paths) on the `harness` line (`Request::Harness`) and on `hello` (`Event::Hello`); left out when empty, and an older line reads as empty
  - the links loader is new in `microprotocol_sandbox::links`, moved from miha's `microharness-config::config::links`: `load`, `load_with` and `toolbox_config::load_toolbox_links`
  - the suite's own links are in code; `current` is declared by `within` its folder, so each install can move it
  - a path-only entry's path may use only roots that expand the same everywhere (`~/`, `$(user)/`, the user roots, an absolute path); `$/`, `$(tmp)/`, a macrospace, microspace or microagent root and `${NAME}` are ignored with a warning; a target-form entry keeps every root
  - new constants beside the loader: `TOOLBOX_FEATURE_SELF_LOADED_LINKS` (`self-loaded-links`) and `FENCED_RECORDS_FOLDER` (`$(user-state)/macroharness/fenced/`)
- **Changed name:** the default account shows as `anthropic1`; `claude_accounts::stored` maps `anthropic1`, `anthropic` and `default` to `default`, and `is_reserved` says which names no other account may take
  - a client that shows the name `anthropic` for the default account must show `anthropic1`: a behaviour change, not a source break
- **Source breaks, B:**
  - a literal of `McpServerSpec`, `McpStatus` or `McpServer` naming every field (add `auth`, `scope`, `oauth`)
  - an exhaustive `match` on `McpState` or `McpDown`
  - a `Request::Harness` or `Event::Hello` literal with no `..` (add `fenced_links`)
- **Must rebuild, B:** nothing; fx-microharness, fx-macroharness and fx-microtoolbox take it at their pin move (FXMacroscope is Swift and pins no mitp crate); fx-microharness takes the links loader and drops its copy


## 8.9.1 --- a test fix

- **No wire change:** a test of `microprotocol-sandbox` now lists the `save_to` parameter of `render-web-page`
- **Must rebuild:** nothing


## 8.9.0 --- the agent `start` payload takes `file` and `view` (step mitp-12, item 084222)

- **Additive wire, harness protocol:** `file` and `view` on the agent `start` payload (`agents::StartFields`)
  - `file`: a path relative to the microspace; `view`: `editor` or `viewer`
  - both optional and left out when absent, so an old payload decodes and an older harness ignores them
  - sent together: MICA refuses `--file` without `--view`, and the reverse
  - maha launches MICA with `--file PATH --view VIEW`
- **Source break:** a literal of `StartFields` naming every field (add `file`, `view`), or without `..`
- **Must rebuild:** nothing; fx-macroharness and FXMacroscope take it at their pin move
- **Docs:** `agent-packages.md` "Starting on a file"; `agent-starting.md`


## 8.8.0 --- the attach answers are `agent-attached` and `agent-detached` (step mitp-11, item 084222)

- **Wire, harness protocol:** the answers to `attach-agent` and `detach-agent` are `agent-attached` and `agent-detached`; 8.7.0 named them `attached` and `detached`, which the harness's watch frames use
  - the requests, `AttachRefused` and the reasons are unchanged
  - no program decoded the 8.7.0 names, so nothing is kept for them
- **Behavior, `microprotocol-util`:** `locations::untitled_name` gives `untitled`, `untitled-1`, `untitled-2`, ... (it gave `Untitled`, `Untitled 1`), so a detached agent's shown name, package and address are one string
  - a package already named `Untitled 1.agent` stays as it is; `untitled_address` still maps it to `untitled-1`
  - fx-macroharness and fx-microharness take it at the pin move, wherever they call `untitled_name`
- **Types:** `packages::Attached` and `Detached` are now `AgentAttached` and `AgentDetached`
- **Break sites:** none known; the 8.7.0 types were not used outside this crate
- **Must rebuild:** fx-macroharness and FXMacroscope, at their pin moves to 8.8.0 (not 8.7.0)


## 8.7.0 --- attach and detach an agent's file; `about` on the summary (step mitp-10, item 084222)

- **Additive wire, harness protocol:** requests `attach-agent` {location, agent, path} and `detach-agent` {location, agent}, answered by `attached` and `detached` (each with the agent's new `package`); `req` is echoed
  - a refusal is an `error` frame with a `reason` (`packages::AttachReason`): `file-has-agent` (with `file_agent`, the stamp), `agent-busy`, `outside-microspace`, `not-a-file`, `held-elsewhere`, `not-found`, `not-attached`
  - `SummaryFields` gains an optional `about` (the file's name beside the package), sent only when set
- **Feature:** `attach-agent` (`packages::HARNESS_FEATURE_ATTACH_AGENT`) in the harness's `hello`; a client that doesn't see it doesn't send either request
- **Docs and fixtures:** `agent-packages.md` has the section; `agent-packages.jsonl` has the lines
- **Break sites:** none in source; the `SummaryFields` literals found in fx-macroharness all end in `..`
- **Must rebuild:** fx-macroharness (maha answers the requests) and FXMacroscope (scki sends them), at their pin moves; fx-microharness only to carry `about`


## 8.6.0 --- `save_to` on three tools; `saved` in the audit entry (step mitp-9)

- **No wire change:** shipped tool frontmatter and docs only
- **Frontmatter:** `fetch-url`, `render-web-page` and `chrome-read` gain a `save_to` string argument
  - `offset` and `limit` are refused beside it
- **Docs:** `audit-log.md` lists `saved` (`{path, bytes}`) in the `tool-call` entry; `tool-surface.md` says `offset` and `limit` are refused beside `save_to`
- **Must rebuild:** programs that embed the shipped frontmatter (fx-microharness), at the pin move
- **Order:** the toolbox's save (fx-microtoolbox) must release first, or the parameter does nothing


## 8.5.0 --- the api-key check allows a header name; a tool's result saved to a file (items 092536 and 092721, steps mitp-7, mitp-7b and mitp-8)

- **Fix, no wire change (mitp-7, mitp-7b):** the tier check no longer refuses `api-key` as a name in an MCP server's `headers-from` or `env-from`
  - their values are references to `credentials.toml`, not secrets
  - a secret-looking name in `headers` or `env` with a literal value stays refused in any case (`Api-Key`, `Authorization`, `NR_API_KEY`), by the MCP check
  - a value that is wholly `${NAME}`, or a known scheme prefix (`Bearer `, `Basic `, `Token `, `Bot `, `ApiKey `, `Api-Key `) and then wholly `${NAME}`, loads; so `headers = { "api-key" = "${NR_KEY}" }` now loads
  - stricter than before (step mitp-7b): a literal around a reference (`sk-live-abc ${X}`, `${X}abc`) is refused; it used to pass for containing `${`
  - `api-key` as a key of its own (e.g. `[inference.providers.X]`) stays refused in every tier
- **Must rebuild for the fix:** every program that loads tier files, at its pin move (fx-microharness for one)
- **Additive wire, MCP control link (mitp-8):** `mcp_call` gains an optional `save_to` (a path, or a folder ending `/`), and `mcp_result` an optional `saved` (`McpSaved`: `path`, `bytes`, `lines`, and `files` when there are any)
  - both are sent only when set
  - no protocol bump: a toolbox that doesn't know `save_to` ignores it and answers the result whole, with no `saved`
- **Docs:** `tool-surface.md` has a `save_to` section; `mcp-client.md` has the two fields; the fixture has a saved call
- **Break sites:** struct literals of `McpCall` and `McpResult` that don't end in `..` (a new field each)
  - fx-microtoolbox `crates/microtoolbox/src/mcp.rs`: lines 535 and 539 (`McpResult` literals) and line 584 (the `McpResult` built in `map_call_result`)
  - fx-microharness `crates/microharness-core/src`: `mcp.rs:420` (the `McpCall` literal, which needs `save_to`), and `mcp.rs:441` and `tools/mcp_call/tests.rs:14` (`McpResult` literals)
  - every pattern found has `..`, so none of those break
  - none found in fx-microloop, fx-microclaude, fx-nanomcp or fx-microproxy
- **Must rebuild:** fx-microtoolbox (the save) and fx-microharness (the call), at their pin moves


## 8.4.0 --- running shells come back; `show` on a tool result (items 085833 and 084235, steps mitp-4, mitp-5 and mitp-6)

- **Additive wire, `shell-run`:** an optional `resume` bool (`ui_events::Event::ShellRun`), sent only when true
- **Features:** `resume-shells` in the harness's `harness` line (`HARNESS_FEATURE_RESUME_SHELLS`), and `shells-resumed` in MICA's `hello` (`HELLO_FEATURE_SHELLS_RESUMED`)
  - MICA refuses `resume` under a harness that doesn't name `resume-shells`
  - the harness sends `shells-resumed` only to a MICA that names it
- **New line, harness to MICA:** `shells-resumed` (`ui_events::Request::ShellsResumed`), `shells` a list of `{label, command}` (`ResumedShell`)
- **Resume queue:** `Why::Shells` (an older reader reads `other`), and an optional `Entry::shells` (labels, omitted when empty)
- **The book:** `RememberedAgent::shells`, a list of `RememberedShell {label, cwd, command}`, omitted when empty
  - the book's `alive` (a timestamp, the harness's own type) is documented only: the age hold reads it, and falls back to `changed`
  - an older harness drops `shells` and `alive` when it rewrites the file
- **Turn context:** the `[shells resumed: label (command); ...]` note (`resume::shells_resumed_note`, `SHELLS_RESUMED_NOTE_PREFIX`); `context::notes` shows it
- **Audit:** `harness` entries `shells-resumed` and `shells-dropped` (`audit::shells_fields`, `EVENT_SHELLS_RESUMED`, `EVENT_SHELLS_DROPPED`); no chained fixture holds them
- **`show` on a tool result (mitp-6):** the crate had no typed `result` message, so the key is `_meta["mica/show"]` beside `_meta["mica/attachments"]`
  - `mcp::META_SHOW`, `META_ATTACHMENTS`, `show_of_result` (lenient) and `put_show`
  - a core copies it into the `tool_result` entry
- **Source break:** none for a program that builds its `Entry` and `RememberedAgent` by `Default` or by decoding; a struct literal of either needs `shells` (none known in the repos)
- **Source break in miha:** two sites in fx-microharness
  - `microharness-core/src/tools/shells.rs:286`: a `WireEvent::ShellRun { ... }` literal needs `resume`
  - `microharness-core/src/conversation/replay.rs:76-99`: an exhaustive `match` on `Request` needs a `Request::ShellsResumed` arm
  - none found in maha, milo or micl
- **Must rebuild:** miha, at its pin move (it will not compile before the two sites are fixed); maha, milo and micl take the pin in their own steps
- **Docs:** `shells.md` ("Resuming shells"), `resume-queue.md` ("Running shells"), `turn-context.md`, `audit-log.md`, `core-protocol.md`, `tool-output.md`; fixtures in `resume-session.jsonl` and `protocol-catalog.jsonl`


## 8.3.0 --- one kind of agent: the files (item 084222, step mitp-3)

- **Additive file key:** `file_hash` in `conversation/meta.json`, a `file_session::FileHash` (`{algorithm, value, size, at}`)
  - read by `ConversationMeta::file_hash`; a bad value reads as none, and an older reader keeps it in `extra`
  - a package written before has none: the repair ladder runs on the identity alone until a poll records one
- **New helpers:** `locations::untitled_name(folder, taken)` (`Untitled`, `Untitled 1`, ...) and `locations::untitled_address`
- **Source break:** none (no `ConversationMeta` struct literal in any repo)
- **Must rebuild:** nothing; the wire for attach and detach comes in a later step
- **Docs:** `agent-packages.md` has "One kind of agent"


## 8.2.0 --- `new-agent-from-copy` (item 084226, step mitp-2)

- **Additive wire:** two harness protocol frames, `new-agent-from-copy` (request) and `new-agent-made` (answer)
  - request: `{location, path, req?}`; answer: `{location, req?, path, conversation}`
  - `req` is optional and echoed, a string as on `rescan`
  - a refusal is an `error` frame, with `reason` `held-elsewhere` when another session holds the package, or `not-found` for a missing or non-package `path`
- **Feature:** `new-agent-from-copy` in a harness's `hello` `features` (`packages::HARNESS_FEATURE_NEW_AGENT_FROM_COPY`); a client that doesn't see it doesn't send the request
- **New types:** `packages::{NewAgentFromCopy, NewAgentMade}`
- **Source break:** none
- **Must rebuild:** nothing yet; miha-6 writes the package (the one-shot), then maha-4 serves the request
- **Docs:** `agent-packages.md` has the request, and "Moving" says a package moved to another microspace is that microspace's agent at once; the fixtures follow


## 8.1.0 --- `show` on a tool result (item 084235, step mitp-1)

- **Additive wire:** `show` on the `tool-result` event and the `tool_result` entry: `{format, text, base}` (docs/tool-output.md, "The events")
  - optional on both: left out when none, and an older client skips it
  - never cut on replay: `replay::entry` still cuts `content` only
- **New types:** `ui_events::{Show, ShowFormat}` (`ShowFormat::Other` reads an unknown format)
- **Source break, no wire break:** `Event::ToolResult` and `Body::ToolResult` gain a field `show`
  - code that builds either with a struct literal adds `show: None`; matches with `..` are unaffected
  - in this workspace: one test in `entry.rs`
  - other repos, at their next pin move, add `show: None` to each literal or pattern with no `..`:
    - miha: its `WireEvent::ToolResult` pattern and literal (`microharness-events`), and the `Body::ToolResult` literals in `resume.rs` and its tests
    - milo: `Body::ToolResult` in `turn.rs`
    - micl: `Body::ToolResult` in `main.rs`
  - maha reads `tool-result` as raw JSON, so it passes `show` through and needs no change
  - macroscope and scopekit decode with their own types
  - miha's own `Event::ToolResult` is a separate type: miha-2 adds `show` to it and to both conversions
- **Pin move:** miha (miha-2), milo and micl take v8.1.0 at their next pin move
- **Must rebuild:** nothing yet; scki decodes it next, then miha emits it (release order: mitp, scki, miha)
- **Docs:** `markdown.md`, `segment-format.md`, `tool-output.md` and the catalog follow


## 8.0.0 --- the scratch clean-up (item 003808)

- **Breaking wire:** `scratch-move` and `scratch-trash` are dropped (one scratch microspace; docs/scratch.md)
  - removed: `ScratchMove`, `ScratchTrash`, `Reply::{ScratchMoved, ScratchTrashed}`
  - removed: `Refusal::{NotScratch, NotServed, InUse}` (an old line with one reads as `Other`)
  - kept: `scratch-new`, `scratch-made`, `scratch-refused` with `exists`, `bad-name` and `failed`
- **Removed code:** `scratch::{make, folder_name, slug, SLUG_MAX}`
- **Docs:** `docs/scratch.md`, `docs/tool-surface.md` (the agent tool `scratch-move`) and `docs/fixtures/scratch.jsonl` follow
- **Source break:** any use of the removed items fails to compile, and an exhaustive `match` on `Reply` or `Refusal` loses arms
- **Must rebuild:** maha drops the handlers (maha-16 has); miha needs no change; fx-macroscope and fx-scopekit drop `scratch-move` and `scratch-trash` (their own types, so no build break)
- **Not built or tested yet;** the release waits for maha-16 and miha-5


## 7.20.0 --- within links

- **Additive wire:** an optional `within` on `DeclaredLink` (`--links`): an absolute folder; docs/nofollow.md
  - the link's target, made absolute from the link's folder, must be a direct child of that folder
  - never given with `target`: `links_from_json` refuses both, and a relative `within`
  - the feature `within-links` (`TOOLBOX_FEATURE_WITHIN_LINKS`); a harness sends such an entry only to a toolbox that reports it
  - new in `nofollow`: `Leads` and `Declared::with_leads`
  - **Source break:** a `DeclaredLink` literal with no `..` adds the field
  - **Must rebuild:** mito to report the feature and follow the entry, miha to send it


## 7.19.0 --- the views of an emergency segment

- **Additive, no wire change:** the emergency views are **new** in `context`, moved from miha's `microharness-events::emergency_context` with their tests (docs/emergency-provider.md, "In the record")
  - `normal_view`, `emergency_view`, `for_send`, `on_by_record`, `latest_mark`, and `emergency_mark` (miha's `mark`)
  - `normal_view` gives the segment's context with each emergency part's latest clear or compaction applied: no cleared entries, the summary kept once
  - **Must adopt:** miha drops its copies and calls these at its next pin move; micl calls them in its catch-up, so both share one source


## 7.18.0 --- scheduled prompts, path-only links, tool output, pacer hold, slash arguments

- **Additive wire:** `HoldReason::Pacer` (`pacer`) as the queue's `reason` when `state` is `held`
  - `ask`, `rejected` and `load` win over it; entries stay `queued`; docs/resume-queue.md
  - **Source break:** an exhaustive `match` on `HoldReason` adds an arm
  - **Must rebuild:** maha to send it, scki and the apps to show it (an older reader reads it as its unknown)
- **Additive wire:** scheduled prompts have their own frames (docs/scheduled-prompts.md)
  - out: `prompt-schedule`, `prompt-cancel`, `scheduled-prompts`; in: `prompt-scheduled`, `prompt-cancelled`, `prompt-refused`
  - the harness feature `prompt-schedules` (`HARNESS_FEATURE_PROMPT_SCHEDULES`); a due prompt is a `line` of origin `schedule`
  - the audit kind `schedule` (`ran`, `skipped`): `audit::{KIND_SCHEDULE, EVENT_SKIPPED}`
  - the schedule types moved to `scheduled_prompt`; `worker::*` re-exports them
  - the `worker-*` schedule frames, `WorkerRefusal` and their features are deprecated, and stay until the next major
  - **Source break:** an exhaustive `match` on `Event` or `Request` adds arms
  - **Must rebuild:** miha and maha to use them
- **Additive wire:** an optional `arguments` on `hello`'s `ui` (`UiSettings.arguments`): a command's first-argument values; docs/slash-arguments.md
  - **Source break:** a `UiSettings` literal with no `..` adds the field
- **Additive wire:** optional `output` and `output_bytes` on `tool-result`; docs/tool-output.md
  - `output` is the text the model got, cut to `replay-field-bytes`, left out when empty; `output_bytes` is the full length, present only when cut
  - **Source break:** an `Event::ToolResult` literal or pattern with no `..` adds the fields
  - **Must rebuild:** miha to send them, scki and the apps to show them
- **Additive wire:** `DeclaredLink.target` is optional; an entry with none is declared by its path alone (docs/nofollow.md)
  - the toolbox feature `path-only-links` (`TOOLBOX_FEATURE_PATH_ONLY_LINKS`): a harness sends such an entry only to a toolbox that reports it
  - `nofollow::Declared::with_path_only`; `policy::could_allow_write`
  - **Source break:** a `DeclaredLink` literal or use of `.target` takes an `Option<String>`
  - **Must rebuild:** miha and mito to send and read it
- **Break sites at the pin move to v7.18.0:**
  - `Event::ToolResult`: miha `microharness-events/src/events.rs` 776 (pattern) and 887 (literal)
  - `DeclaredLink`: miha `microharness-config/src/config/links.rs:50` and `microharness-core/src/startup.rs:607` (literals)
  - `DeclaredLink`: mito `builtins/confined.rs:54` (`l.target`), which should move to `Declared::with_path_only`
  - `UiSettings` and `HoldReason`: no repo has a literal or an exhaustive match

## 7.17.0 --- ended and archived agents, provider names, account switch

- **Additive wire:** optional `display_name` and `model` on `provider-changed`, and `provider_display_name` and `model` on `SummaryFields`
  - left out when unknown; docs/provider-display-names.md
  - **Source break:** an `Event::ProviderChanged` literal or pattern with no `..` adds the two fields
  - **Must rebuild:** miha to send them, maha to copy them, scki to decode them
- **Additive wire:** an optional `account_switch` (`{from, to, why}`) on `pacing`
  - `why`: `spent`, `lifted`, `failed`, `all-spent`, `pinned`; an unknown one reads as `unknown` (`pacing::AccountSwitch`, `SwitchWhy`)
  - left out when there is no switch to explain; docs/pacing.md
  - **Source break:** a `Pacing` literal with no `..` adds the field
  - **Must rebuild:** maha to send it, scki and the apps to decode it
- **Docs only:** the strict gauge rule (emergency-provider.md), `[pacing] accounts` (pacing.md), the stale-`rejected` retry (resume-queue.md)

- **Additive wire:** `conversation/meta.json` may carry `ended` (`{"at","reason"}`) and `archived` (`{"at","by"}`)
  - read as `ConversationMeta::ended` and `archived` (`packages::Ended`, `Archived`), each lenient: a bad one reads as none
- **Audit values:** `archived`'s `by` may be `auto`, and `deleted`'s `by` may be `sweep`
  - `audit::is_notable` is false for an `archived` with `by` `auto`; scki ports it
- **Must rebuild:** miha (to write them), maha and scki (the badge); every writer that reads and writes `meta.json` through the type keeps them
  - miha, maha and scki move their pin to v7.17.0
- **Source break:** a `ConversationMeta` literal with no `..` adds two fields
  - no repo has one today, so it costs nothing

## 7.16.0 --- where a call runs

- **Additive wire:** an optional `sandboxed` bool, with the audit's name and meaning (`false` is the host)
  - on `tool-banner`, left out when absent
  - on the record's `tool_call` entry, beside the typed fields: `Entry::sandboxed` and `Entry::with_sandboxed`
- **Corrected docs:** `audit-log.md`'s `sandboxed` is false for every call that ran on the host, not only a `-unsandboxed` tool
  - `ToolBanner`'s `arguments` are the normalised ones, without `unsandboxed`
- **Must rebuild:** miha, to send it, then scki and the apps, to read it
  - fx-microharness moves its pin to v7.16.0
- **Source break:** a literal or pattern of `Event::ToolBanner` with no `..` adds `sandboxed`
  - `fx-microharness/crates/microharness-events/src/events.rs:752` (a pattern), `:854` (a literal)
  - a pattern with `..` and the `tool_call` entry are not broken
- **Refused call:** a call the harness refuses ran nowhere, so miha sends `sandboxed: true`
- **Old readers:** ignore the field; a banner or entry without it is an older sender's


## 7.15.0 --- workers retired, chores and compaction

- **Additive wire:**
  - `title` gains an optional `step`, left out when absent; `STEP_COMPACTING` is `compacting`
  - `AgentStatus` gains `compacting`, which an older reader decodes as `unknown`
  - audit `harness` `chore` entry (`EVENT_CHORE`, `chore_fields`): routine when `ok` is true, notable when not, never an alert
- **Names:** `waiting-on-worker` stays as the token and reads "Tool running"; `compacting` reads "Compacting"
- **Deprecated, no longer sent:** the worker items (`docs/workers.md`, "Deprecated"); they stay, marked `#[deprecated]`, until the next major release
  - includes the summary's `workers`, `ShellRun`'s `worker`, `ShellResult`'s `worker` and `record`, and the index and record functions
  - `new_id`, `is_valid_id`, `WorkerState` and `ran_fields` are not deprecated
- **Warnings at the pin move:** a repo that names any of these items gets deprecation warnings
  - a repo whose clippy runs with `-D warnings` adds `#[allow(deprecated)]` there
- **Must rebuild:** miha, maha, and the Swift `MicroProtocol` in macs and isos
  - microclaude, microloop, microscope and microharness's `microharness-events` need only the source fix below, at their next pin move
- **Source break:** a literal or pattern of `Event::Title { activity }` with no `..` adds `step`, and a `match` on `AgentStatus` adds `Compacting`
  - `fx-microclaude/crates/microclaude/src/main.rs:989, :1655`
  - `fx-microloop/crates/microloop/src/turn.rs:85`, `src/main.rs:172`
  - `fx-microscope/crates/microscope/src/render.rs:720` (a pattern)
  - `fx-microharness/crates/microharness-events/src/events.rs:768, :879, :1099-1101`
- **Old readers:** skip the unknown field


## 7.14.0 --- shown account names

- **Additive wire:** `AccountFigures` gains an optional `shown`, left out when absent
  - the rule is `claude_accounts::shown(name)`: `default` shows as `anthropic`, any other name as itself
  - the stored name and `DEFAULT_ACCOUNT` do not change
- **Order:** decoders first (scki, macs, isos), then miha fills `shown`, maha passes it on
- **Must rebuild:** miha, maha; the Swift `MicroProtocol` in macs and isos
- **Pin that must move:** miha and maha move to the mitp release that has it
- **Struct literals:** every literal of `AccountFigures` adds `shown`; maha has one, in `fx-macroharness/crates/macroharness-core/src/hub/account_figures.rs` (`AccountFigures { active, name, usage, spend }`), and it will not compile until it does
- **Old readers:** skip the unknown field


## 7.13.1 --- shell names

- **Fix:** clippy's `type_complexity` in `microprotocol-util` tests (`nofollow.rs`), by a test-only type alias; no behavior change
- **No wire change:** shells are named `sandboxed-N` and `unsandboxed-1` from their ids, by each program
- **Reserved labels:** a label of the form `sandboxed-<digits>` or `unsandboxed-<digits>` is refused `bad-label`
- **Docs:** `docs/shells.md`, "Each agent's own shells", rewritten; it replaces the agent-named shells of 6.8.0
- **Must rebuild:** maha, miha, macs and isos, each in its own step


## 7.13.0 --- agent and worker states

- **Additive wire:**
  - new `AgentStatus` and `WorkerStatus` (kebab-case tokens, `#[serde(other)] Unknown`), with `name()`, and `WorkerStatus::from_state`
  - an optional `status` on `SummaryFields`, `AgentEntry`, `Worker` and `ShellInfo`, left out when absent
  - `Event::ShellRun` gains an optional `worker`, sent only under the new harness feature `worker-approval` (`HARNESS_FEATURE_WORKER_APPROVAL`)
- **Docs:** new `docs/agent-status.md`; a States section in `docs/workers.md`
- **Order:** mitp, scki, miha and maha, then macs and isos
- **Must rebuild:** maha, miha, scki (the Swift `MicroProtocol` in macs and isos); mics if it reads these types
- **Pin that must move:** maha, miha and mics move to the mitp release that has it; scki copies the tables
- **Struct literals:** every one of `AgentEntry`, `Worker` and `ShellInfo` adds `status: None`, and of `Event::ShellRun`, `worker: None`
- **Old readers:** skip the unknown fields; an older harness ignores `worker` and never offers the feature

## 7.12.0 (each account's spend rides in `claude-accounts`)

- **Additive wire:** `AccountFigures` gains an optional `spend` (a `UsageSpend`), left out when none was seen
  - fixes the Extra usage row showing another account's spend: `usage-spend` is replayed one per source, whichever account sent it
- **Order:** scki decodes it first, then maha sends it, then macs shows each account's spend under its own gauge
- **Who moves:** scki, maha and macs, in that order; a literal of `AccountFigures` that lists its fields needs `spend: None`
- **Old readers:** skip the unknown field


## 7.11.0 (an open never waits on a FIFO)

- **Fix:** `Dir::open_entry` (so `open_file`, `read_file`, `read_sole_file`) and the walk's last open (`nofollow::open_file`, a declared link's target) open with `O_NONBLOCK`, `fstat`, refuse what is not a file or folder, then clear `O_NONBLOCK`
  - a FIFO planted or swapped in at the name, or a declared link to one, no longer blocks the caller
- **No wire change**
- **Who moves:** nobody needs to; a repo takes it at its next pin move


## 7.10.1 (follow-ups to the filtered expansion)

- **Fix:** a repo's `unset` row of a dropped name puts it back as empty, not as the real value, even after a row had set it
- **Fix:** a path row that quotes a dropped name is left out, with a warning, instead of becoming a path from `/`
- **Fix:** a space's MCP server warns of each dropped `${NAME}`, naming the server and the key, never the value
- **Fix:** a server defined in tier 2b gets the whole environment, as the user's (`is_lists_tier`)
- **No wire change;** `run_env_rows` is crate-private
- **Who moves:** nobody needs to; a repo takes it at its next pin move


## 7.10.0 (rows and MCP values expand from the filtered environment)

- **Fix:** a repo's `[toolbox.env]` row and a space's MCP server values no longer expand `${NAME}` against the whole environment
  - a repo row `X = "${GITHUB_TOKEN}"` leaked the token to sandboxed children
  - a name the env lists drop is now empty, with a warning (text and path rows)
- **Changed behavior:** `env-default` is narrowest-wins: the narrowest user file that sets it replaces the list
- **Changed behavior:** the user's files for the lists are tiers 1, 2 and 2b (`env_lists::is_lists_tier`), not `is_user_tier`
- **Changed behavior:** `sandbox_tiers`, `tiered_chain`, `load_toolbox_chain` and `mcp_servers` read the lists themselves
- **Additive:** `toolbox_config::load_toolbox_session(root)` returns the rules, the rows and the lists
- **Additive:** `config_tiers::sandbox_session`, `env_lists::{is_lists_tier, masked_env, names_in}`
- **No wire break;** `run_env_rows` is crate-private
- **Who moves:** mito (`--shell` uses `load_toolbox_session`) and miha (its rows) at their pin move to v7.10.0
- **Out of scope:** a rule path's `${NAME}` still expands from the whole environment

## 7.9.0 (the walk opens folders with O_SEARCH)

- **Changed behavior:** the nofollow walk opens `/`, the anchor and each folder it passes through with `O_SEARCH` on macOS
  - the sandbox allows it where a read open of `/` is refused
  - a folder with search but no read permission is now passable
  - the last component is opened as before
- **No wire break,** no Rust source break
- **Who moves:** mito at its next pin move, so its editor tests run inside the sandbox

## 7.8.0 (own environment variables)

- **Additive:** the `[toolbox.chrome]` key `path` (`ChromeConfig::path`), replacing `FX_CHROME_PATH`
- **Additive:** the module `web_search_config` and the `[toolbox.web-search]` keys `engine` and `url`, replacing `MICA_WEB_SEARCH_ENGINE` and `MICA_WEB_SEARCH_URL`
  - `chrome` `path` and web-search `engine` and `url` are for the user's files only; a repo's file that sets one is an error
  - the latest user file that sets a key wins
  - the old variables stay a fallback in the consumers for one minor release
- **Additive:** `locations::microspace_env_pairs()`; `agent_env_pairs` includes `MICA_MICROSPACE_ROOT` and `MICA_MICROSPACE_DOTDIR` once the microspace is frozen
- **Changed behavior:** `freeze_microspace` no longer sets `MICA_MICROSPACE_ROOT` and `MICA_MICROSPACE_DOTDIR` in the process
  - a program that read them from its own environment must use `microspace_root()` and `microspace_dotdir()`
  - a program that starts children must pass `microspace_env_pairs()` to them
- **No wire break**
- **Who moves:** mito-1 and miha-1 at their pin move to v7.8.0, each passing the two paths to its children, with a test; misk-1 and the consumers of the new keys at theirs; install order mitp, mito, miha

## 7.7.0 (the environment lists)

- **Additive:** the module `microprotocol_sandbox::env_lists` (docs/env-lists.md)
  - `secret_name` (moved from `mcp_config`, now public; the word `PAT` is new), `filter_env`, `read_env_lists`, `expand_row`
  - `EnvLists`, `lists_to_json`, `lists_from_json`
- **Additive:** the `[toolbox]` keys `env-default` (the user's files only) and `env-pass`; neither merges as a setting
- **Additive:** the toolbox argument `--env-lists <JSON>`, offered under the toolbox feature `env-lists` (`TOOLBOX_FEATURE_ENV_LISTS`)
  - a harness sends it only to a toolbox that reports the feature
  - a toolbox with no flag reads the chain itself
- **Changed reading:** `secret_name` now catches `PAT` as a word (GITHUB_PAT), so an `[mcp]` entry with such a name needs `${NAME}`
- **No Rust source break,** no wire break
- **Who moves:** miha-1 and mito-1 of the sandbox-environment steps, at their pin move to v7.7.0; install order mitp, miha, mito


## 7.6.0 (web reads are reported)

- **Additive:** the rules line's `report_unlisted` (`proxy_wire::{rules_line_full, report_unlisted_from_line}`)
  - left out when false, so an older proxy reads the line as before
  - a harness sets it only for a proxy that lists the feature `report-unlisted` (`PROXY_FEATURE_REPORT_UNLISTED`)
- **Additive:** the proxy report verdict `reported` (`REPORT_EVENT_REPORTED`, `ui_events::NET_REPORTED`)
  - the reasons `read-cap` and `send-cap` (`REASON_READ_CAP`, `REASON_SEND_CAP`)
- **Additive:** the `sandbox` audit entry's `event` `reported`, and `denied` with `detail` `read-cap`, `read-cap-again` or `send-cap`
  - `notification` `alerted` with `what` `web-read` (`audit::WHAT_WEB_READ`)
  - `audit::{EVENT_REPORTED, DETAIL_READ_CAP, DETAIL_READ_CAP_AGAIN, DETAIL_SEND_CAP}`
- **Changed reading:** `is_notable` counts `reported`, `read-cap`, `read-cap-again` and `send-cap`; `is_alert` counts `read-cap`
- **Fixture:** `docs/fixtures/audit-log/web-reads.jsonl`
- **No Rust source break,** no wire break
- **Who moves:** mipy-1, miha-1, maha-1 and scki-1 of the web-reads steps, at their pin move to v7.6.0


## 7.5.0 (no symlinks by default)

- **Additive:** the module `microprotocol_util::nofollow` (the shared no-follow walk, `Dir`, `Declared`, `LinkRefused`, `HardLinked`) and `microprotocol_sandbox::links` (`DeclaredLink`, `links_to_json`, `links_from_json`) (docs/nofollow.md)
- **Additive:** the toolbox argument `--links <JSON>`, offered under the toolbox feature `declared-links` (`TOOLBOX_FEATURE_LINKS`)
  - an absent argument means none declared
  - a harness sends it only to a toolbox that reports the feature
- **No Rust source break,** no wire break; `microprotocol-util` gains the dependency `rustix`
- **Who moves:** miha-1, mito-1 and maha-1 of the no-symlinks steps, at their pin move to v7.5.0


## 7.4.1 (fix: the `unsandboxed` property only on a tool with a twin)

- `unsafe_tool_definitions` no longer adds `unsandboxed` to a tool with no alias twin (the file primitives).
- **Wire:** no field added or removed; a tool definition loses a property it should never have had.
- **Who moves:** miha-1 and mito, at their pin move (7.4.1 holds everything of 7.3.0 and 7.4.0).


## 7.4.0 (MCP config key `unsandboxed`)

- **Additive:** the `[mcp.servers.NAME]` key `unsandboxed` (boolean, default false), also a floor key: `unsandboxed = false` in the user's entry holds over a definition
- **Old key kept for one release:** `trust = "host"` is read as `unsandboxed = true` and `"sandbox"` as `false`, with a warning naming the server; `unsandboxed` wins when both are set
- **No wire change:** `McpServerSpec.trust` still says `sandbox` or `host`
- **Not done here:** rewriting the user's files (a migration, for the harness)
- **Who moves:** mito-1 and miha-1 (nothing to change to keep working), at their pin move to v7.4.0


## 7.3.0 (tool surface, approve and the `unsandboxed` property)

- **Additive:** `scripts::TrustedScript::approve`, from front matter `approve: true` (raises the gate, never lowers it; a non-boolean skips the script)
- **Additive:** `scripts::UNSANDBOXED_PARAM`, `scripts::put_unsandboxed_property`, `scripts::script_approve`
- **Changed output:** `unsafe_tool_definitions` adds the optional boolean `unsandboxed` property to the base definition of a tool that runs either way (the twin does not get it)
- **Refused at load:** a script whose front matter has `unsandboxed:`, or an argument named `unsandboxed`, is skipped with a warning
- **Already in place:** the macrospace script tier (`script_dirs`, since v7.0.0)
- **Source break:** `TrustedScript` has a new public field, so a struct literal of it needs `approve`
- **Who moves:** miha-1: its dispatch strips the argument and enforces the `approve` gate before the call runs, at its pin move to v7.3.0
- scki-1 and misk read `approve` only to show the gate; they do not enforce it


## 7.2.0 (tool surface, aliases)

- **Additive:** `scripts::TOOL_ALIASES` (each old `-unsandboxed` twin name, its base tool and the forced `unsandboxed` value) and `scripts::twin_alias(name)`, which also finds the twin of a curated unsafe script
- **Docs:** `docs/tool-surface.md` (properties, names, the `unsandboxed` parameter, the aliases, the agent lines and maha's allowed list)
- **No wire change, no Rust source break;** `RENAMED_TOOLS` is unchanged
- **Who moves:** miha-1 (dispatch), maha-1 (the lines), scki-1 and misk, at their pin move to v7.2.0


## 7.1.0 (stop after the turn, wire)

- **Additive:** `agents::SummaryFields::stop` and `agents::AgentEntry::stop`, an optional `agents::Stop` (`state` `pending` or `stopped`, `by`, `at`), left out when there is no stop (docs/agent-stop.md)
  - an older reader ignores it and shows the agent as idle: `AgentState` is unchanged
- **Additive:** the client lines `stop-after-turn` and `carry-on` (`agents::StopAfterTurn`, `agents::CarryOn`, `{ agent }`), unanswered
- **Additive:** a MICA's `ui_events::Event::{StopAfterTurn, CarryOn}` (`req`, `agent`), answered by `ui_events::Request::StopAnswer { req, ok, detail? }`, offered under the harness feature `agent-stop` (`HARNESS_FEATURE_AGENT_STOP`)
- **Docs:** `docs/shells.md` says how the unsandboxed shell `!` is drawn (the id stays)
- **Rust source break:** a struct literal of `SummaryFields` or `AgentEntry` must add `stop`, and a `match` on `Event` or `Request` must add the new variants; the wire does not break
- **Who moves:** maha sets `by` and answers (maha-1, maha-2); miha adds `stop-agent-after-turn` and `carry-on-agent` and the new shell row (miha-2, miha-3); the apps decode `stop`; each at its pin move to v7.1.0


## 7.0.0 (built-in rules, test suffix, microspace tmp; no wire change)

- **Behavior break (sandbox):** the built-in rules (`fixed_head_rules` is now `builtin_rules`) deny writes at or under any `*.agent` (two any-case patterns, `\.agent/` and `\.agent$`), not only the `conversation/` and the folder itself, and no longer allow `$/tmp/`
  - the old-store and `.microspace/` and ancestor rules are unchanged
  - a sandboxed test that makes packages must use the test suffix
  - an agent's own `$/tmp/<id>/` stays writable through the shipped defaults' `$/tmp/` allow (their `$/` rule is a write deny)
  - a microspace that denies `$/tmp/` itself is now obeyed: the built-in allow used to override it
- **Shared fixture:** the roots list in the UnknownRoot message of `toolbox_protocol.cases.json` now names `$(microagent-config)`, so mito's Python runner must follow
- **Rust source break:** `toolbox_config::fixed_head_rules` is renamed `builtin_rules`; `package_patterns()` (and `head_patterns()`) return two patterns, not three
- **New root `$(microagent-config)/`:** the agent's own package, from `MICA_MICROAGENT_CONFIG` (`locations::MICROAGENT_CONFIG_ENV_VAR`); no value when unset. `roots::ROOT_NAMES` has a new name, and `Roots` a new field: a struct literal of `Roots` must add `microspace_tmp` and `microagent_config`
- **`$(microspace-tmp)/` is always the microspace's `tmp/`,** or `MICA_MICROSPACE_TMP` when set (`locations::MICROSPACE_TMP_ENV_VAR`); before it followed `MICA_AGENT_TMP` like `$(tmp)/`, which still does
- **Test suffix:** `locations::package_suffix()`; a debug build reads `MICA_TEST_PACKAGE_SUFFIX` (a `.`-led suffix), a release build ignores it. `package_slug`, `package_name`, `archive_target` and the testkit's fixtures follow it; `PACKAGE_SUFFIX` stays `.agent`. This repo's `.cargo/config.toml` sets `.agent-test`
- **`resume::Entry.name` is never empty** from the harness (name, else file path, else the package's folder name); the field is still left out when empty, which an older sender may send
- **Rust source break:** `packages::original_of` and `CopyCandidate` are removed: two packages with one stamp are both copies
- **Who moves:** miha takes `builtin_rules` and the new env vars (st-miha-2, `MICA_MICROAGENT_CONFIG`); mito the runner's new `$(microspace-tmp)/` (st-mito-1); maha fills `Entry.name`; each at its pin move
  - every repo whose inside suite makes packages (miha, maha, mito) must set `MICA_TEST_PACKAGE_SUFFIX` in its own `.cargo/config.toml` at the pin move, or its inside tests fail with EPERM once the built-in rules are installed


## 6.23.0 (limit on the agents list, wire)

- **Additive:** `agents::AgentEntry.limit`, an optional `limits::LimitSummary` (`kind`, `resets_at`, `account`, and `topup`, `emergency` when true), left out when the agent is not limited (docs/agent-starting.md)
  - an older reader ignores it
- **Rust source break:** a struct literal of `AgentEntry` must add `limit`; the wire does not break
- **Who moves:** maha fills it from its held limit, and miha can print it in `list-agents`; each at its pin move


## 6.22.1 (audit log docs: decide, client, pacing)

- **Docs only; no wire or type change:** audit entries have open fields (docs/audit-log.md)
  - `approval`: `via` `decide` (an answer by ask id; it replaces `notification` for those), and `client`, `client_id`, `remote`
  - `harness`: the events `pacing-set` (`by`, `via`, `change`, `client`, `client_id`, `remote`) and `pacing-refused` (`change`, `detail`)
- **Who moves:** nobody; a view that matches `via` `notification` for a client's answer by ask id should take `decide` too (fx-macroharness 1.158.0 writes it)


## 6.22.0 (limited agents resume, wire)

- **Additive:** three optional fields, each left out when absent; an older reader ignores them (an older `Accounts` keeps `switched_at` in `extra`)
  - `limits::LimitSummary.account` (docs/limits.md)
  - `resume::Entry.account`, on a `limited` entry (docs/resume-queue.md)
  - `claude_accounts::Accounts.switched_at`, epoch seconds of the last switch (docs/claude-accounts.md)
- **Rust source break:** a struct literal of `Accounts`, `LimitSummary` or `resume::Entry` must add the new field; the wire does not break
- **Who moves:** fx-microharness (miha-1 writes `switched_at` at every switch, even to the same account, and puts the account in `list-agents`; maha-2 fills `account`), fx-scopekit (scki-1 decodes it), then FXMacroscope and FXIsoscope through it


## 6.21.0 (the pacer as an entity, wire)

- **Additive:** new optional fields on `pacing`, each left out when absent; an older client ignores them (docs/pacing.md)
  - `Pacing`: `max_slots`, `api_slots`, `wanting` (all `u32`); `reserve` (0 to 1), `credit_per_day`, `spent_today` (JSON numbers, major units of `usage-spend`'s `currency`)
  - `Target` (each `windows[]` entry): `reason`, a `Reason` (`window`, `reserve`, `credit` or `learning`)
  - accessors `Pacing::reserve_fraction`, `credit_per_day_major`, `spent_today_major`
- **Rust source break:** `pacing::Target` and `pacing::Pacing` gain public fields, so a struct literal of either must add them (`..Default::default()` works for `Pacing`); the wire does not break
- **Who moves:** fx-macroharness (maha-2, which sends them) and fx-scopekit (scki-1, which decodes them), then FXMacroscope and FXIsoscope through it, pin this release; nothing else needs to rebuild


## 6.20.0 (every asset at every level, agent packages phase 2, the emergency provider)

- **A minor, not a major:** every wire change below is additive (an older reader skips or ignores it), so no client breaks on the wire. The Rust source breaks and the behavior changes (config tiers, `/**/` deny only, the user's floor) are listed with who moves; a repo meets them at its pin move. Release order: fx-microprotocol 6.20.0, then mito (the toolbox and config reading), miha and maha (they read the new config tiers and `[mcp]` keys), and mama's config reader before any harness release
- **Not in this release:** the package head deny (`feat/pk-head-mitp-5`), held for the human's registry decision

### Every asset at every level

- **Additive on the wire; some behavior changes.** Nothing is dropped, renamed or newly required on a wire (docs/every-asset-every-level.md); the one new rule key, `secret`, never goes on the wire. The design is fx-agents-arch's `docs/2026-11-28-every-asset-every-level-design.md`. It is one release with agent packages, phase 2
- **Two macrospace files in a microspace's tier list:** `config_tiers::tier_files` returns six files inside a macrospace (`macrospace-microspace` and `macrospace-microspace-local`, the macrospace's `microspace.toml` and `microspace.local.toml`, between the user's two and the microspace's two), still four outside one and two in an anonymous folder; `tier_files_in(dotdir, macrospace_config)` is the same with the config directory given. **Who moves:** every caller that lists tier files (miha, maha, mama, mito) gets the two files by taking the release; a test that writes into every file of `tier_files` should use `tier_files_in(.., None)`
- **A macrospace script tier:** `scripts::script_dirs` lists the macrospace's `safe-scripts/`, `unsafe-scripts/` and `reported-scripts/` (label `macrospace`) between the global and the microspace's; `script_dirs_in` takes the directories. A name at two levels is a `ScriptCollisionError` naming both paths, as it was across tiers. **Who moves:** mito (the listing) and miha (the manifest and the start check)
- **`[mcp]` levels and OKs:** `mcp_config::McpLevel`; the keys `macrospace-servers` and `microspace-servers`, read from `.local` files only; a macrospace's or microspace's definition that nothing OKs is dropped with a warning (it was ignored with another one); a name at two levels is a clash, left out of `servers` and listed in the new `McpLoad.clashes` (`clash_error()` joins them). **Rust source break:** a literal of `McpLoad` needs `clashes` (or `..Default::default()`). **Who moves:** miha refuses the start on a clash; mito reads `mcp_servers` and takes the OK keys
- **`SandboxRule.secret`:** true when an allow of a files op says `secret = "ok"` (any other value, or the key elsewhere, is a rule error); not on the wire (`serde(skip)`). `secrets-ok` is dropped. **Rust source break:** a `SandboxRule` struct literal needs `secret: false` (or `..Default::default()`). **Who moves:** miha, which refuses an allow that reaches a `secrets/` directory unless it is the user's own with `secret = "ok"`
- **The `/**/` path:** a rule path `/**/<relative path>` (`policy::PATH_ANYWHERE`, `anywhere_tail`, `anywhere_path_error`) means that path under any directory; it is not resolved, it rides the wire as written, and it is for the files ops (not `unix-sockets`). A toolbox that compiles it reports the new feature `policy::TOOLBOX_FEATURE_ANYWHERE` (`path-anywhere`); a harness that holds one must not start a toolbox without it, since an older toolbox reads the path as one that exists nowhere. **Who moves:** mito (compiles it to a case-insensitive seatbelt regex ending in `(/|$)`, reports the feature), then miha (the shipped denies `/**/.microspace/secrets/` and `/**/.macrospace/secrets/`, and the feature check)
- **`[mail]` and `[apns-config]`:** allowed in every file of their kind (`[mail]` in each microspace-format file, `[apns-config]` in each macrospace-format one); no code change beyond the tier list. **Who moves:** maha and mama read them from the new files
- **Review fixes (ae-mitp-1):** the scratch macrospace has no level of its own: `locations::macrospace_level_dir` (and `macrospace_level_dir_in`, `locations::SCRATCH_DIR`, which `scratch::DIR` now is) gives None for it, and `tier_files` and `script_dirs` use it, so a scratch microspace gets no tiers 2a and 2b and no macrospace script tier (**who moves:** a caller that built the macrospace's level from `macrospace_config_dir` itself should use it); the parser refuses `missing` and `symlink` on a `/**/` rule (a rule file that wrote them on one, new in this release, must drop them); docs: `in` of an OK is matched as a string, and docs/mcp-client.md's "Tiers" follows the OKs
- **A fixed head deny in `load_toolbox_chain` (pk-mitp-5):** the chain starts with deny rules of `files-write` for the agent packages' `conversation/` folder and its files, the folder itself and any path named `*.agent` (three case-proof patterns, no group), and for the old store `<dotdir>/agents/` (`missing = "ok"`); no tier can shadow it. New `toolbox_config::package_patterns()` and `fixed_head_rules(dotdir)` (docs/every-asset-every-level.md, "The fixed head deny"). **Source change for whoever builds a chain:** a chain from `load_toolbox_chain` or `load_toolbox_rules` is longer, and a test that compares it whole must skip the head. The pattern rules need a toolbox with `TOOLBOX_FEATURE_PATTERN`. **Who moves:** mito picks it up with the new mitp (docs only); miha takes the head from here instead of its own copy on feat/em-miha-2, and must not add it twice
- **`head_patterns()` (S1):** new, the package patterns (the same as `package_patterns()`); `fixed_head_rules` is longer (the patterns, the dotdir's own pattern, the old store's `<dotdir>/agents/` path rule as before, the dotdir's path rule), so a test that skips the head by a fixed count must skip `fixed_head_rules(..).len()`. The old store is protected for the chain's own microspace only: an any-folder pattern for `.microspace/agents/` was tried and dropped (arch, 2026-11-28), since the inside suites make temporary microspaces under `tmp/` from sandboxed shells and write their `agents/`
- **The any-case classes are ASCII only (S2):** `policy::pattern_error` takes no more, so the long `ſ` (U+017F, folded to `s` on a case-insensitive APFS) is not covered; the docs call the classes a second guard, and what seatbelt matches (that, and a hard link into a package) is for fx-microtoolbox's outside suite
- **The user's entry is a floor under an OK'd definition (T1):** a user entry with no `command` or `url` for a name a macrospace or microspace defines now holds after the definition: `enabled = false` holds, `tools` narrow, `approval` only rises, `trust = "sandbox"` holds. **Behavior change:** the definition's `approval = "none"` no longer lowers the user's `call`
- **The head is longer again, with the dotdir's own path (S1a):** `fixed_head_rules(dotdir)` ends with an anchored any-case pattern of the dotdir's real path (where portable), the old store's path rule, and a path rule on the dotdir itself (`missing = "ok"`), so `.microspace` cannot be renamed away, written to under its new name and renamed back. **miha's copy (01c3357) must take the dotdir rules from here (it needs no store patterns) and skip the head by `fixed_head_rules(..).len()`.** Making another `.microspace` anywhere, and writing its `agents/`, stays allowed: the anchored dotdir deny protects only the dotdir the chain is built for (a later miha step covers the dotdirs of other microspaces)
- **The head's first rule allows this root's own `tmp/` (option D, arch):** `fixed_head_rules(dotdir)` starts with one allow of `files-write` on `<root>/tmp/` (a path rule, subtree, `missing = "ok"`), ahead of the patterns, the ancestors and the dotdir rules, so a package or a temporary microspace made under `tmp/` is writable: sandboxed test suites make them there, and the harness never takes a package under `tmp/` for one of its own (miha). The allow's `resolved` is `realpath(root)/tmp/` with `symlink = "critical"` (B2: a `tmp` made a link must not open the store). A package folder moved into or out of `tmp/` is still refused at the side outside it; **open (B1):** moving a package's parent folder in or out of `tmp/` is not (see docs/every-asset-every-level.md). **Behavior change:** the head is no longer all denies, and one longer; code that checks the head's rules (a test, miha's copy) must expect the allow first, and still skip the head by `fixed_head_rules(..).len()`
- **The old store is denied in any letter case (S1b):** `fixed_head_rules` adds two anchored any-case patterns, `^<dotdir>/agents/` and `^<dotdir>/agents$` (the dotdir spelled by its real path), since the store's path rule is case-sensitive; anchored to this root, so a temporary microspace under `tmp/` stays writable in any case. miha's copy takes them with the dotdir rules
- **The head denies each folder above the dotdir too (R1):** `fixed_head_rules(dotdir)` adds, for every ancestor of the dotdir up to (not including) `/`, an exact-path rule (a path rule with no trailing `/`, `missing = "ok"`) and an anchored any-case pattern, so an ancestor cannot be renamed away (`mv ms ms2`, `mv ms2/.microspace ms2/.x`, write, rename back) round the rule on the dotdir. What is inside an ancestor stays as the tiers say. The head is longer again: a test must still skip it by `fixed_head_rules(..).len()`, and the dotdir's own path rule is still its last. **Residual, for mito's outside suite:** that the kernel's literal rule covers only the folder's own entry and not its contents is proven there, not here
- **A user floor with no counted definition is dropped (T1a):** it no longer fails the load of the other servers (`build` used to error "has neither command nor url"); it warns only when no tier defines the name, and not even then when the entry has only floor keys (`enabled`, `tools`, `approval`, `trust`: a global floor for a server one microspace defines is silent in the others); an entry with other keys, probably a mistyped definition, still warns. **Behavior change:** a user entry with no `command` or `url` and no definition anywhere is no longer an error
- **The user's rules for a floored name come first (T1b):** a definition's allow cannot shadow the user's deny. Two `tools` globs where neither matches the other narrow to none (fails closed)
- **`in` keeps only the reserved env names (T2):** `toolbox_config::RESERVED_ENV`, not every `MICA_` name; a microspace row that sets `HOME` or `XDG_CONFIG_HOME` removes it from `in`'s view
- **An OK's `in` no longer sees a higher tier's `[toolbox.env]` rows (T2):** `in` expands against the roots and the environment less the names a tier above the OK's own sets or unsets; a name so left undefined fails closed (the OK does not count). **Behavior change** for an `in` that used a microspace's own row
- **`/**/` is deny only (T5):** the parser refuses a `/**/` path on an allow rule. **Behavior change:** a rule file with one is now an error
- **Tests:** unit tests in `config_tiers`, `mcp_config`, `policy` and `scripts`, and `tests/toolbox_config.rs` (the head, in every letter case, with links, renames, a renamed store parent and look-alikes)


### Agent packages, phase 2

- **No wire change.** The scan rule of docs/agent-packages.md changes: hidden folders and `.microspace/` are entered; `.microspace/agents/` and `.microspace/mail/` are skipped, and `tmp`, `target`, `build`, `.build`, `node_modules` and `.git` still are (`locations::SCAN_SKIPS`, new `SCAN_SKIPS_IN_DOTDIR`, `scan_step`)
- **Who moves:** fx-microharness (miha) and fx-macroharness, which scan, when they take it; a scan built on the old rule misses a package in a hidden folder or in `.microspace/`
- **`locations::PACKAGE_GITIGNORE_LINE` is `**/*.agent/conversation/`:** the old `*.agent/conversation/` was anchored to the root by its slash, so a nested package's conversation was not ignored; a repo that wrote the old line must write the new one
- **`placed` (additive, decoders first):** an optional text on `agents::SummaryFields` and on `packages::ListingFields` (the conversations entry): a note that a fallback placed the agent (docs/agent-packages.md, "Where a package may not live"), from where and why; left out when it was not; an older reader ignores it, a new reader treats it as untrusted text. **Rust source break:** a `ListingFields` literal needs `placed: None` (it now derives `Default`); a `SummaryFields` literal needs `..Default::default()`. **Who moves:** fx-macroharness (sends it in the summary, replacing its own name for it), fx-microharness (the listing), then the apps that show it
- **Testkit:** `Env::conversations()` reads the agent packages as well as the old store, found by the scan (`package_conversations`)
- **`agents::StartsWith` and the file summary's `starts_with` and `starred` (additive, decoders first; docs/starts-with.md):** `StartsWith { provider, model, tier?, account? }` says what an agent that isn't running will start with; `file_session::AsleepFields { starts_with?, starred }` are two new top-level keys of an editor or viewer session's summary while its `agent` is `asleep` (`starred` only when true; neither when unreadable, or for an orphan); an older reader ignores them, and an older sender sends neither. No existing type changes, so no source break. **Who moves:** fx-microharness (`microharness-config`'s resolver builds a `StartsWith`), fx-macroharness (sends the fields), scki (decodes them), then the apps; the fixtures are `docs/fixtures/starts-with.jsonl`


### The emergency provider

- **Additive, decoders first; one segment version.** Nothing is dropped, renamed or newly required; an older reader skips the new events, requests and the `emergency` entry and ignores the new fields (docs/emergency-provider.md). A segment that carries an `emergency_compaction` or `emergency_clear` is version 2, which an older MICA refuses ("update MICA"), as those entries are in context. The design is fx-agents-arch's `docs/2026-11-28-accounts-and-limits-design.md`
- **`segment::VERSION_EMERGENCY` (2) and `VERSION_MAX`:** the loader reads versions 1 to 2 (it refused 2 before); a writer opens a segment at `VERSION` and raises it lazily, at the first `emergency_compaction` or `emergency_clear` (or the first `emergency` mark `on`). The refusal text now reads "reads versions 1 to 2"
- **New module `emergency_provider`:** `Override` (`meta.json`'s `emergency`), `Scope` (`agents` or `all`, with `is_valid()`), `Outcome`, `AgentResult`, `ModelChange`, `Mark` (`on`, `off`), `AccountFigures`, `ClaudeAccounts`, the feature `HARNESS_FEATURE_EMERGENCY` (also in `ui_events`) and the push names `limited-emergency`, `emergency-over` and the collapse id `account-reset`; each name this build doesn't know reads as the `Other` of its type
- **`emergency` and `emergency_provider` (optional) on `ui_events::Event::ProviderChanged`, `agents::SummaryFields` and `packages::ListingFields` (the `conversations` entry):** `emergency` only when true; `emergency_provider` is the microspace's configured emergency provider, left out when none is set
- **`limits::Limit.emergency` and `LimitSummary.emergency`:** only when true
- **`ui_events::Event` gains `EmergencyOn { req, scope }`, `EmergencyOff { req, scope }` and `ClaudeAccounts(ClaudeAccounts)`;** `Request` gains `EmergencyResult { req, results, detail }`: the `emergency-on` and `emergency-off` requests, the answer to a MICA's, and the `claude-accounts` last-value line
- **`entry::Body` gains `Emergency`, `EmergencyCompaction` and `EmergencyClear`** (kinds `emergency`, `emergency_compaction`, `emergency_clear`, snake_case like the record's other kinds): `emergency` is not in context (an older reader skips it); the other two are, so they raise the segment to version 2 (docs/segment-format.md)
- **Rust source break:** a literal of `Event::ProviderChanged` that lists its fields needs `emergency: false, emergency_provider: None`; a `ListingFields`, `Limit` or `LimitSummary` literal needs the new fields (or `..Default::default()`; a `SummaryFields` literal too); an exhaustive `match` on `Event`, `Request` or `entry::Body` needs the new variants
- **Who moves:** the decoders first: fx-microharness (miha: the flags, `emergency-on` and `-off`, the entries, the version 2 write and the `meta.json` reconcile), micl (catch-up applies `emergency_compaction` and `emergency_clear`) and fx-macroharness (maha: the summary, `emergency-result`, `claude-accounts`, the pushes), scki (decodes them), then FXMacroscope and FXIsoscope; `emergency_provider` is resolved by miha's config crate
- **Fixtures:** `docs/fixtures/emergency.jsonl` and `tests/emergency_provider_fixtures.rs`; the new lines in `docs/protocol-catalog.jsonl`


## 6.19.0 (sandboxed on shell-run, and the refusal that names it)

- **No wire break; additive, decoders first.** Nothing is dropped, renamed or newly required; an older reader ignores the new field, and a `shell-run` without it decodes and is treated as before (docs/shells.md, "The agent's commands")
- **`ui_events::Event::ShellRun` gains `sandboxed`:** an optional bool, left out when absent: `true` when the call was the sandboxed `run-shell`, `false` for `run-shell-unsandboxed`. Absent means unknown (a MICA older than v6.19.0). The harness may then refuse a run into the host shell `!` asked for on a sandboxed call; with it absent it keeps its present behavior
- **`shell::Refusal` gains `SandboxedHost`:** `sandboxed-host`, the reason when a `shell-run` with `sandboxed` `true` lands in shell `!` (the rule is on the shell the call lands in after id and label resolution, not on the `shell` string; `shell-wait` and `shell-interrupt` on `!` are allowed). A reader before 6.19.0 reads it as `other`
- **`ui_events::HELLO_FEATURE_SHELL_SANDBOXED` (`"shell-sandboxed"`):** a hello feature: a MICA that names it always sends `sandboxed` on `shell-run`, so the harness may read an absent one from that MICA as `true` (fails closed); a MICA without it keeps today's behavior
- **Rust source break:** a literal of `Event::ShellRun` that lists its fields (add `sandboxed: None`); a `match` on `Refusal` with no wildcard arm needs `SandboxedHost`; a `match` on `ShellRun` with `..` is unaffected
- **Who moves:** the writer (fx-microharness / miha: set `sandboxed` from the tool name, and name `shell-sandboxed` in its hello) and the harness that refuses (fx-macroharness / maha: refuse with `sandboxed-host`), when they take it
- **Tests:** a round trip with `sandboxed` present (true and false) and absent, a 6.3.0 reader skipping it, a 6.18.0 reader reading `sandboxed-host` as `other`, and the hello feature, in `shell.rs` and `tests/shell_fixtures.rs`; the catalog lines


## 6.18.0 (account on the limit)

- **No wire break; additive, decoders first.** Nothing is dropped, renamed or newly required; an older reader ignores the new field and an old payload without it decodes (docs/limits.md)
- **`limits::Limit` gains `account`:** the Claude account the agent was running on when the limit hit (the `claude_accounts` name, never an email, a path or a token); left out when unknown. It is on `turn_end.limit` and, through the flatten, on the `limit` event's object; `LimitNotice` is unchanged and `LimitSummary` does not carry it
- **Rust source break:** a struct literal of `Limit` with no `..Default::default()` (add `account: None`)
- **Who moves:** the writer (fx-microharness) and the readers (miha, maha) when they take it
- **Tests:** a round trip with it present and absent, and an old payload, in `limits.rs`


## 6.17.0 (account in the status line)

- **No wire break; additive, decoders first.** Nothing is dropped, renamed or newly required; an older reader ignores the new field (docs/claude-accounts.md, "In the status line")
- **`ui_events::Event::ProviderChanged` gains `account`:** the agent's Claude account, by name only (never an email, a path or a token); left out when the agent is not on a named account, and sent with the new name at the next turn after a switch
- **`agents::SummaryFields` gains `account`:** the same, in the session summary the macro harness builds from `provider-changed`; left out when absent
- **Rust source break:** a literal of `Event::ProviderChanged` that lists its fields (add `account: None`); a struct literal of `SummaryFields` with no `..Default::default()`
- **Who moves:** the decoders (fx-macroharness, which copies it from `provider-changed` into the summary; fx-microharness via the pin, the writer; scki, then FXMacroscope and FXIsoscope) when they take it
- **Fixtures:** the `provider-changed` line with `account` in `docs/protocol-catalog.jsonl` and `tests/tiers_home_fixtures.rs`


## 6.16.0 (pacing)

- **No wire break; additive, decoders first.** Nothing is dropped, renamed or newly required; an older reader skips the new event and request and ignores the new field (docs/pacing.md). The design is fx-agents-arch's `docs/2026-11-28-pace-to-quota-design.md`
- **New module `pacing`:** `Pacing`, `Target`, `Override`, `Policy` (`finish`, `economy`, `maximum`, `off`), `Speed` (`on-course`, `slowing`, `stopped`, `maximum`, `economy`), `Reason`, `Held` (`pace`), `Length` (`30m`, `1h`, `reset`), `Change` (with `check()`) and `PacingSet`; each name this build doesn't know reads as the `Other` of its type
- **`ui_events::Event` gains `Pacing(Pacing)`:** the pacer's state, a last-value event from the macro harness to every client; every field optional on decode
- **`ui_events::Event` gains `PacingSet { req, .. }`:** a MICA's `set-pacing` (one of `policy`, `override` with `for`, or `back`); it decodes leniently (an unknown policy or `for`, or a line that is not one form, reads as `other`, so the `req` is always learned) and `Change::check` says what is wrong, for the answer's `detail`. The y/N is MICA's own tool approval and a decline is never sent. It is sent only to a harness whose `harness` line offers `pacing` (`HARNESS_FEATURE_PACING`)
- **`ui_events::Request` gains `PacingAnswer { req, ok, detail }`:** the answer to it; harness-only, as `place` is (the macro harness refuses one from a watcher)
- **`agents::SummaryFields` gains `held`:** `pace` on an `idle` agent whose next harness-started line waits for a slot; left out otherwise. Not a new state word, so an older app still shows the row as idle
- **The client input `pacing-set`:** `pacing::PacingSet`, the three forms without a `req`, from an app client to the macro harness, refused at decode by `Change::check`; no answer (the new state follows as `pacing`)
- **`resume::Pace` gains `Paced`:** the pacer has more than one free slot but fewer than the queue's `AT_ONCE`; `Single` now means one free slot, not a usage window at 80% (docs/resume-queue.md). An older reader reads `paced` as `other`
- **Rust source break:** a `match` on `ui_events::Event`, `ui_events::Request` or `resume::Pace` with no wildcard arm (add `Pacing`, `PacingSet`, `PacingAnswer`, `Paced`); a struct literal of `SummaryFields` with no `..Default::default()` (add `held`)
- **Who moves:** the decoders (fx-macroharness, fx-microharness, fx-microtoolbox's users via the pin, scki, then FXMacroscope and FXIsoscope) when they take it; the writer is fx-macroharness's pacer, and `set-pacing` is fx-microharness's
- **Fixtures:** `docs/fixtures/pacing.jsonl` (tests/pacing_fixtures.rs) and the `pacing`, `pacing-set` and `pacing-answer` lines of `docs/protocol-catalog.jsonl`


## 6.15.0 (linked-folder hold)

- **No wire break; additive, decoders first.** `resume::HoldReason` gains `LinkedFolder` (`linked-folder`): a link on the way in a mail folder, which Macromail will not follow (docs/resume-queue.md); an older build reads it as `other`
- **Rust source break:** a `match` on `HoldReason` with no wildcard arm (add `LinkedFolder`)
- **Who moves:** the decoders need nothing (scki already reads it as `other`); the writer is fx-macroharness


## 6.14.0 (script notifications, place)

- **No wire break; additive, decoders first.** Nothing is dropped, renamed or newly required; an older reader skips the new request and ignores each new field
- **Place (docs/place.md):** new module `place`: `Place`, `PlaceGone` (`stale`, `off`, and `other` for a reason this build doesn't know), `PlaceLevel` (`precise`, `time-zone`, `off`), `PlaceLevel::narrowest`, `Place::{line, moved_m, differs, valid, source_label}`, `gone_line`, `clock`, `clean` and `audit_fields`; the line is one line whatever a source sent (`clean` turns control characters into spaces and `[` `]` into `( )`, and cuts each name at `NAME_MAX`), and `valid` refuses a `time_zone` that is not IANA-shaped and an `at` that is not an offset-aware date-time
- **`ui_events::Request` gains `Place { place, why }`:** the harness's line to a MICA that names `place` in its `hello` (`place::HELLO_FEATURE_PLACE`) and was offered it (`place::HARNESS_FEATURE_PLACE`); `place` is `null` (written, not left out) when withdrawn, with `why`; no answer. An older MICA skips the line
- **Context:** the `[place: ...]` line of a turn's context (`place::PLACE_NOTE_PREFIX`), and `context::notes` now includes it, so a front end shows it as a harness row
- **Audit:** the `place` kind (`audit::KIND_PLACE`; events `shared`, `changed`, `withdrawn`, `refused`); never holds the place; neither notable nor routine
- **Rust source break:** a `match` on `Request` with no wildcard arm (add `Place`); `Place` implements `Eq` by hand (its coordinates are finite numbers), so `Request` keeps `Eq`
- **Who moves:** the decoders need nothing; fx-microharness (the `place` request, the line, `[agent] place`) and fx-macroharness (the `place` entries) when they take it; the `hello` line's catalog version is left as it is
- **Docs:** `docs/place.md` says what MICA does on receipt, and that the audit entry is maha's own (no `agent` or `conversation`); `source_name` is the device model; `Place::differs` is false at `Off`; the `changed` event fires on a locality or time-zone change, not every 100 m
- **Fixtures:** `docs/protocol-catalog.jsonl` (the `place` lines); `docs/fixtures/workers.jsonl`'s agent summary lists no shell worker (a shell stays in `shells`, matched by `ShellInfo.worker`), as `docs/workers.md` says
- **Script notifications (docs/reported-scripts.md, docs/audit-log.md):**
  - `script-run` gains `helpers_sha` (the sha256 of the script's `_` helper files; absent when there are none) and `notify` (`true`, written only when true)
  - `notification` `alerted` gains `script` (the script's name) and `why` (`new`, `changed`, `helpers-changed`, `notify`; a value an older reader does not know reads as plain "Script alert")
  - New `audit::{WHAT_SCRIPT, WHY_NEW, WHY_CHANGED, WHY_HELPERS_CHANGED, WHY_NOTIFY, GIT_SCRIPTS}`
  - New `audit::helpers_sha(dir)`: the one definition of the hash's bytes (fixed test vector), for fx-microtoolbox to call
  - `audit::is_notable` counts an `alerted` with `what` `script`, and no longer counts the `script-run` of a git script (`git-push`, `git-branch-delete`, `git-update-branch`), so the badge counts fewer runs
  - Fixture: `docs/fixtures/audit-log/script-notify.jsonl`
  - **Who moves:** fx-microtoolbox (writes `helpers_sha` and `notify`) and fx-macroharness (decides and pushes, writes the `alerted`); every program that links `microprotocol-util` changes its badge count at the pin move; the apps read the two new `alerted` fields
- **The portable pattern subset refuses an unescaped `{` or `}` (`policy::pattern_error`, docs/technical-design.md, "The rule chain"):** under the kernel's regex an unescaped `{2}` is literal text, not a count (`n{2}o$` denied `n{2}o` and spared `nno`, the opposite of the `regex` crate), so a deny rule could fail open; `\{` and `\}` are literal in both and stay, and so do braces inside a bracket expression (`[{}]`). The refusal names the form: "uses an unescaped `{`" or "`}`"
- **This narrows the subset:** a pattern that 6.12.0 and 6.13.0 accepted, such as `(a|b)+c{2}`, is now refused. Everything that checks a rule's `pattern` with `pattern_error` (`rule-pattern` users, mito's validator) now refuses it, so a rule with a count needs the repeat written out, or `\{`. No wire shape changes
- **Who moves:** fx-microtoolbox (its validator) and every repo that checks a rule's pattern take it at the pin move; a rule with a count is refused from then until it is rewritten


## 6.13.0 (workers, docs/workers.md)

- **No wire break; additive, decoders first.** Nothing is dropped, renamed or newly required; an older reader skips each new frame and ignores each new field
- **New module `worker`:** `Worker`, `WorkerKind`, `WorkerState`, `WorkerOwner`, `Schedule` (with `check`, `parse_interval`, `CalendarRule`), `WorkerRefusal`, the client's frames `WorkerOutput`, `WorkerStop` and `WorkerLines`, `new_id`, the sorts (`WHAT_*`), the limits, the index and record paths, and `ran_fields`
- **`ui_events::Event` gains** `Worker` (MICA's worker, whole, at each change), `WorkerSchedule`, `WorkerCancel` and `HarnessWorkers` (the macro harness's last value to every client)
- **`ui_events::Request` gains** `WorkerDue`, `WorkerScheduled`, `WorkerCancelled` and `WorkerRefused`; `ShellResult` gains `worker` and `record` (`Option<String>`, left out when absent)
- **`SummaryFields` gains `workers`** (left out when empty); **`ShellInfo` gains `worker`** (`Option<String>`, left out when absent)
- **New features:** `HARNESS_FEATURE_WORKERS` (`workers`), `HARNESS_FEATURE_WORKER_SCHEDULES` (`worker-schedules`), `HELLO_FEATURE_WORKER_DUE` (`worker-due`) and the line origin `ORIGIN_SCHEDULE` (`schedule`), all re-exported from `ui_events`
- **Audit:** the `worker` kind with its one event `ran` (`audit::KIND_WORKER`, `audit::EVENT_RAN`); neither notable nor routine, never an alert
- **Rust source break:** a `match` on `Event` or `Request` with no wildcard arm (add the new variants); a literal of `Request::ShellResult` naming every field (add `worker` and `record`), of `ShellInfo` (add `worker`) or of `SummaryFields` naming every field (add `workers` or `..Default::default()`)
- **Who moves:** the decoders first (the shared Swift package: the summary's `workers`, `ShellInfo.worker`, `harness-workers`, `worker-output`, `worker-stop`, `worker-lines`), then fx-macroharness (the index, the records, the timer, `worker-sweep`) and fx-microharness (its own workers' events, `worker-due`, the schedule tools); each pin moves to the release that has it
- **`WorkerRefusal::Unsupported`** (`unsupported`): a `worker-schedule` whose `what` is not `prompt`; an older reader reads it as `other`
- **Lenient lists:** `WorkerOwner.agent`, `WorkerOwner.microspace` and `Worker.what` default to empty, so one bad entry never fails a summary or `harness-workers`
- **Fixtures:** `docs/protocol-catalog.jsonl` (the events and requests) and `docs/fixtures/workers.jsonl`
- **Added to `claude_accounts`:** `spend_file_for(state, name)` (`usage-spend.json` for `default`, else `usage-spend-<name>.json`) and `spend_lock_file_for(state, name)` (the lock beside it); None for an invalid name. Purely additive: fx-microclaude (one spend cache per account) and fx-microharness (`--usage` reads the active account's) move their pin and drop their own copy of the rule


## 6.12.0 (stay-awake, Claude accounts, read-file ranges, the portable pattern subset)

- **No wire break; additive.** Nothing is dropped, renamed or newly required; an older reader ignores each new field
- **Stay-awake (docs/star-agents.md, now the agent-flags doc):**
  - `Event::MetaChanged` gains `stay_awake` (`Option<bool>`, sent on every send, `false` included)
  - `SummaryFields` gains `stay_awake` (`bool`, sent only when true)
  - New `ui_events::HELLO_FEATURE_STAY_AWAKE` (`stay-awake`)
  - The wire's `away`, `paused`, `pause`, `unpause` and `label {paused}` keep their names; docs/pause.md and docs/agent-starting.md say a front end shows them as asleep
- **Claude accounts (docs/claude-accounts.md):**
  - `UsageLimits` and `UsageSpend` gain `account` (`Option<String>`, left out when absent, which means `default`)
  - New module `microprotocol_util::claude_accounts`: `path`, `read`, `active_dir`, `config_dir_env`, `keychain_service`, `credentials_file`, and the types `Accounts` and `Account` (each keeps keys it does not know, in `extra`); no file reads as `default` alone, active; a writer reads with `try_read_from` (`Err` on a damaged file, which it must not overwrite); `is_valid_name`, `is_valid_new_name`, `dir_for` and `usage_file_for` check a name and build its paths, so no repo builds its own
- **read-file (docs/read-file.md):** `read-file.frontmatter` gains `lines`, `pattern`, `context` and `rev`, and a new description; the arguments are optional
- **A rule's `pattern` is held to a portable subset (`policy::pattern_error`, docs/technical-design.md, "The rule chain"):** ASCII only, POSIX ERE, a backslash only before a metacharacter (`policy::PATTERN_ESCAPABLE`), no `(?`, no quantifier after a quantifier (lazy forms included), no empty alternative or group, and in a bracket expression no backslash, no `[` (so no `[:class:]`) and no `&&`, `--` or `~~`; `\d`, `\w`, `\s`, `\b`, `\p{..}`, `(?i)` and `[a-z&&[^x]]` are refused, as the `regex` crate and the kernel read them differently and a deny could match nothing. **It only refuses more than 6.11.0 did:** a config with such a pattern stops loading, so fx-microtoolbox and fx-microharness move their pins at their own pace; the shipped patterns stay inside the subset
- **Rust source break:** a `match` on `Event::MetaChanged` or a literal of it that names its fields (add `stay_awake`); a literal naming every field of `SummaryFields` (add `stay_awake` or `..Default::default()`), of `UsageLimits` or of `UsageSpend` (add `account: None`); nothing else
- **Who moves:** fx-microharness (the commands and `meta.json`, the hello feature, the accounts commands) and fx-macroharness (`can_stay_awake`, the `pause` refusal, the accounts watch) take the pin for the flag and the accounts; fx-microclaude takes it for `claude_accounts`; fx-microtoolbox and fx-microharness take it for the read-file arguments; the shared Swift package decodes `stay_awake` and `account`


## 6.11.0 (agents as packages: the protocol side, docs/agent-packages.md)

- **No wire break; additive, decoders first.** Nothing is dropped, renamed or newly required; no program writes a package until phase 2, so a decoder that moves early meets nothing new
- **New module `packages`:** `AgentJson` (`agent.json`, keeping any key it does not know in `extra`), `ConversationMeta` (`conversation/meta.json`'s `stamp`, `kind`, `file_id`, `root`; each key read on its own, so one value this build cannot read loses only itself, and the others are kept in `extra`), `LockRecord` (`mica.lock` gains `host`; `format` and `version` are kept and written), `Rescan` and `Rescanned` (the harness protocol request `rescan` and its reply), `ListingFields` (the listing's new `stamp` and its `slug`; **`id` is unchanged**, the folder's name, and under packages the package's path from the microspace root), `CopyCandidate` and `original_of`, and the `agent-packages` harness feature
- **`SummaryFields` gains `package`, `lost`, `copy` and `clash`,** each left out when absent or false; `home` stays
- **`microprotocol-util::locations` gains** the package constants and helpers (`PACKAGE_SUFFIX`, `ARCHIVE_DIR`, `package_slug`, `is_archived(root, path)`, `archive_target`, `package_is_lost`, `scan_step(root, dir)`, ...); a walk does not follow symlinks
- **`SandboxRule` gains `pattern`** (`Option<String>`, serde default, left out of the `--rules` JSON when none): a regex that the path the kernel sees (symlinks followed) must match, on `files-read`, `files-write` and `files-*`, with an optional `path` that scopes it. The parser and `rules_from_json` refuse an empty pattern, one with `"` or a control character, one the `regex` crate does not compile, and a pattern on any other op (`policy::pattern_error`); the final check is fx-microtoolbox's `sandbox-exec` test. **A pattern is for a `deny` only:** the parser and `rules_from_json` refuse one on an `allow`. A pattern is unanchored without `^` and matches the whole resolved absolute path. **An older toolbox reads a scoped pattern rule as its path alone** (a wider rule: `deny files-write path $/` for a pattern on `$/`; undefined with no path), and an allow with a pattern as a plain allow: so `policy::TOOLBOX_FEATURE_PATTERN` (`rule-pattern`) names the toolbox feature, a harness holding a pattern rule must not start a toolbox without it and refuses to start rather than leaving the rule out, and fx-microtoolbox and fx-microharness are both installed before any config uses one. **`rules_from_json` and the proxy's rules line refuse a rule key outside `policy::RULE_WIRE_KEYS`** (`unknown_rule_keys_error`), so the next key fails closed in any build from this one on; every key sent today is known. Docs: `docs/technical-design.md` ("The rule chain")
- **Rust source break:** a literal naming every field of `SummaryFields` (add `..Default::default()`), or every field of `SandboxRule` (add `pattern: None`); nothing else
- **Who moves:** the decoders first (the shared Swift package: the summary's four fields, `rescan` and `rescanned`; fx-macroharness; fx-macromail for the listing's `stamp` and `slug`), then fx-microharness (the scan, the layout, the lock's `host`) and fx-microtoolbox (the sandbox's pattern deny); the pins move at the release that carries this


## 6.10.0 (scratch notes: `scratch::new_note`)

- **No wire change; additive.** A new helper and docs only: `scratch::new_note(scratch, now)` makes the empty, time-named note `notes/<stamp>.md` (`-2`, `-3` for the same second) in the shared scratch microspace with `create_new`, so two makers never share one; `scratch::ensure_microspace`, `note_name`, `notes_dir`, `NOTES_DIR` and `NOTE_EXT` come with it. Docs: `docs/scratch.md` ("Scratch notes"), including the empty-note rule, which the macro harness applies
- **No wire types in this crate:** `scratch-note-new` and `scratch-note-made` are in the shared Swift package's `MacroHarness` (`Wire.swift`)
- **No Rust source break.** Nothing to rebuild for it except fx-macroharness, which calls `new_note`; its pin moves to 6.10.0 when it does


## 6.9.0 (audit trail: new kinds, routine and alert rules, `notify`; the `usage-spend` event)

- **The `usage-spend` event (additive):** `Event::UsageSpend(UsageSpend)`, tag `usage-spend`, MICA to the harness and on to every client as an account-wide line, a last-value event like `usage-limits` (newest `fetched_at` per `source`; not recorded). Required: `source`, `fetched_at`. Optional, each left out when absent and never null or zero: `enabled`, `used`, `capped`, `limit`, `balance`, `severity`, `limit_hit`, `failed_at`, `error`. `Money` is `{amount_minor, currency, exponent}` (an integer, never a float, never without its currency), with `display` and `minus`. `UsageSpend::from_oauth_usage` reads the endpoint's current `spend` shape and the legacy `extra_usage` shape. A reader of 6.8.0 skips the line as an unknown type (`tests/usage_spend_fixtures.rs`); the token is no part of any type or fixture. Docs: `docs/usage-limits.md` ("The extra-usage spend"), `docs/fixtures/usage-spend.jsonl`
- **Rust source break for it:** an exhaustive `match` on `Event` (add `UsageSpend`; a wildcard arm needs nothing)
- **Who moves for it:** the decoders first (fx-macroharness forwards the line, the shared Swift package and FXMacroscope decode it), fx-microclaude fetches, and fx-microharness passes it on
- **Audit trail: no wire break; additive.** New entry kinds and fields, one new `what`, one new `chain` key and one new filter key; nothing is renamed, dropped or newly required, and nothing uses `deny_unknown_fields`. An entry is read as the JSON it is, so a reader of 6.8.0 reads, hashes and verifies every new entry, and shows an unknown kind as a plain row. The one thing that stops being written is `notification` `push-failed`: an old one still reads, folds and verifies
- **New kinds:** `sandbox` (`denied`; miha), `config` (`rules`: a hash of the effective sandbox rules, never their text; miha), `access` (`refused`, `paired`, `forgotten`; maha); constants `KIND_SANDBOX`, `KIND_CONFIG`, `KIND_ACCESS`, `EVENT_DENIED`, `EVENT_REFUSED`, `EVENT_ALERTED`
- **New fields and events:** `script-run.sha` (mito); `approval.grants` and `approval.pass_host` (maha, miha; not `host`, which is the entry's own key, so the design's `host` on `approval` and `sandbox` is `pass_host` and `target_host`, `target_port`); `agent` `deleted` and `archived` with `by` and `segments`; `notification` `alerted` (`what`, `about`, `pushed`, `client`), and `shown`'s `about`
- **The rules:** `audit::is_routine` (the default preset hides it), `audit::is_alert` (an `audit` `break`, an `access` `refused`, a `sandbox` `denied` with `fence` true) and a wider `audit::is_notable` (an `agent` `deleted` or `archived`, every `config` and `access` entry, a `sandbox` `denied` with `fence` true); every alert is notable, no routine entry is notable or an alert. scki ports all three
- **Frames:** `audit-notified` `what` `alert` (`NotifiedWhat::Alert`) with a `seq` (`Notified::seq`) in place of a session; `chain.alerts` (a bool, written only when true) says the harness takes it and the filter's `hide_routine`; `Filter::hide_routine` (a bool, left out when false) is the Actions preset
- **`notify: true` on a reported script:** `TrustedScript::notify` and `scripts::script_notify` parse it; `script_tool_definition` does not change with it, as the tier is not known there: fx-microtoolbox words the description for a reported script that has it
- **What the chain keeps that the view hides:** every sandboxed, uncategorised `tool-call`, `harness` `started`, `audit` `trimmed`, `torn` and `dropped`, the folded `approval`, `notification`, `script-run` and `nano` entries, and the ordinary `sandbox` denials. Nothing already recorded stops being recorded or changes its form. Docs: `docs/audit-log.md` ("Routine, notable and alerts"), `docs/reported-scripts.md`
- **Rust source breaks at the pin move:** a literal naming every field of `Chain` (add `alerts`), `Filter` (add `hide_routine`), `Notified` (add `seq`) or `TrustedScript` (add `notify`: the toolbox's and the harness's test literals), or an exhaustive `match` on `NotifiedWhat` (add `Alert`); `..Default::default()` and a wildcard arm need nothing
- **Who moves:** the decoders and views first (the shared Swift package, FXMacroscope, FXIsoscope read the new entries, presets and `alert` report), then fx-macroharness, fx-microtoolbox and fx-microharness together (the writers; they need the pin only for the constants and the rules), fx-macroharness before an app sends `alert`


## 6.8.0 (model tiers and the home directory: `tier`, `home`)

- **No wire break; additive.** Every addition is an optional field, left out when absent; nothing is renamed, dropped or newly required, and nothing uses `deny_unknown_fields`. A reader of 6.7.0 decodes every new line and ignores the new keys (fixture tests in `tests/tiers_home_fixtures.rs`, which keep copies of the 6.7.0 types); the Swift decoders read fields by name and ignore unknown keys, so FXIsoscope and FXMacroscope keep working unchanged. Docs: [docs/model-tiers.md](docs/model-tiers.md) and [docs/agent-home.md](docs/agent-home.md)
- **Tiers:** `tier` (a string, a name the config defines; absent when the agent pins none) on `Event::ProviderChanged`, `Event::StartAgent`, `agents::StartFields`, `agents::SummaryFields` and `agents::AgentEntry`; `meta.json` gains `tier` and `pin-migrated` (docs only: fx-microharness writes them; the version stays 2). `start-agent` keeps `provider` and `model` required on the line: MICA sends the tier and the pair it resolves now, a harness that knows `tier` passes `--tier` and drops the pair, an older one pins the pair
- **Home:** `home` (in the form of `cwd`) on `Event::CwdChanged` (sent with every one, the default too), `Event::StartAgent`, `agents::StartFields` and `agents::SummaryFields` (always sent); `meta.json` gains `home` (docs only)
- **Rust source breaks at the pin move:** a literal or pattern naming every field of `Event::ProviderChanged` (add `tier`), `Event::CwdChanged` (add `home`), `Event::StartAgent` (add `tier` and `home`), `StartFields` and `SummaryFields` (add `tier` and `home`) or `AgentEntry` (add `tier`), or `..`
- **Own shells (docs only):** `docs/shells.md` gains each agent's own named shells (shell `1` labelled with the agent's name, `!` shown as `<name>!`, extras `<name>-2`, ...); a harness rule on the existing labels, no wire type changes and nothing to rebuild for it
- **Who moves:** the decoders first (fx-macroharness, the shared Swift package, FXMacroscope; FXIsoscope needs no change), then fx-microharness, which sends the new fields


## 6.7.0 (the headless web-page tool is `render-web-page`)

- **No wire break.** No wire frame carries a tool's name; a minor because the name the model is offered changes. Nothing else of the API is removed
- **The rename:** the shipped tool `browse-website` is `render-web-page` (front matter `shipped/render-web-page.frontmatter`), so the model is offered `render-web-page-unsandboxed`. The old name is no longer offered
- **The old name stays recognised for one release:** `scripts::RENAMED_TOOLS`, `current_name(bare)` and `current_tool_name(name)` (the `-unsandboxed` suffix kept). `is_unsandboxed_only`, `needs_human_approval`, `unsandboxed_only_refusal` (it names the new offered tool) and `has_own_tool` take `browse-website` as `render-web-page`; `takes_pass` is unchanged. A curated script by the old name is skipped with a warning, not loaded
- **fx-microharness:** compare a persisted tool name (a pass, an approval rule, a record) by `current_tool_name`, so one saved under the old name still matches
- **Rust source break:** `UNSANDBOXED_ONLY_SCRIPTS` is in name order, so index 0 is now `chrome-act` and `render-web-page` is last (index 6); `SHIPPED_SCRIPTS` moved it after `read-file`. Nothing in the other repos indexes either by position
- **Who moves:** fx-microtoolbox (registers the builtin under the new name, and the old one as an alias via `current_name`) and fx-microharness (the tool list, approval wording, goldens), together at the pin move; fx-microskills' prose after


## 6.6.0 (usage limits and cold-resume gates: `turn_end.limit`, `limit`, `limited`, `choices`)

- **No wire break; additive.** New optional fields, one new event, one new state and two new names; nothing is renamed, dropped or newly required, and nothing uses `deny_unknown_fields`. A reader of 6.5.0 decodes every new line and skips what it does not know (fixture tests in `tests/limits_fixtures.rs`, which keep copies of the 6.5.0 types). Docs: [docs/limits.md](docs/limits.md)
- **`turn_end.limit`:** `core_wire::TurnEnd` (a new typed line; `Outcome` reads an unknown value as `other`) with `limits::Limit` {`kind` (`window`, `credit`, `cap`, else `other`), `source`, `provider`, `window`, `resets_at`, `topup` (sent only when true), `message`}. `outcome` stays `failed`, so a reader that doesn't know `limit` does what it did
- **The `limit` event:** `Event::Limit { limit: Option<LimitNotice> }`, tag `limit`, MICA to the harness: the `limit` fields plus `since` and `beacon_to`; the bare form means not limited. A last-value event (sent at every session start and switch and on every change); an older reader skips it and the row looks idle
- **The `limited` state and the summary's `limit`:** `AgentState::Limited` (an older build reads `unknown`) and `SummaryFields::limit` (`LimitSummary`: `kind`, `resets_at`, `topup`)
- **Approvals with choices:** `GateRequest::Approve` gains `choices` (`{id, label}`, left out when empty) and `default`; the `decision`'s `answer` is the chosen id (never an old answer word, a number or anything with a colon). A front end that doesn't know `choices` shows y/N: `y` is the `default`, any other plain answer declines. `limits::cold_resume_choices()` and the `COLD_*` ids are the cold-resume gate's
- **The resume queue:** `Why::Limited`, `HoldReason::Credit` (an older build reads both as `other`) and `Entry::resets_at` (optional). A `resume-go` naming a `limited` entry clears its hold whatever the reason; a bare `resume-go` also is Try now for every `limited` entry, beside what it did. `HoldReason::Cap` is the microspace's agent cap, not `LimitKind::Cap`
- **Rust source breaks at the pin move:** a literal or pattern naming every field of `GateRequest::Approve` (add `choices`, `default` or `..`), `SummaryFields` (add `limit`) or `resume::Entry` (add `resets_at`); an exhaustive `match` on `ui_events::Event` (a `Limit` arm), `AgentState` (`Limited`), `resume::Why` (`Limited`) or `resume::HoldReason` (`Credit`)
- **Who moves:** the decoders first, as the suite's rule says (fx-macroharness, the shared Swift package, FXMacroscope, FXIsoscope), then fx-microclaude and fx-microloop (write `turn_end.limit`), then fx-microharness (the limited state), though nothing breaks in either order


## 6.5.0 (starring agents: `meta-changed` and `starred`)

- **No wire break; additive.** A new event and a new optional field; nothing is renamed, dropped or newly required, and nothing uses `deny_unknown_fields`. Docs: [docs/star-agents.md](docs/star-agents.md)
- **The new event:** `Event::MetaChanged { starred: Option<bool> }`, tag `meta-changed`, MICA to the harness: the agent's own meta (`/star`, `/unstar`), always the whole state: every field MICA has, so the latest event is the state (idempotent; a missed one heals at the next). `starred` is `false` here for a conversation not starred, where the summary and `meta.json` leave it out. Sent on every change and at every session start and switch, so a switch clears the last conversation's star. The fields are optional only for a MICA older than a field: an absent one is unknown, and is left as it is. fx-macroharness consumes it into the summary and does not relay it. Not an opt-in: an older harness skips it, and the star is saved (MICA writes `meta.json`) but not shown by the viewers until that harness next reads `meta.json`
- **The new field:** `agents::SummaryFields::starred` (`bool`, left out when false, never written `false`): the agent's summary says it is starred. A file agent's summary carries it under `agent_summary`; the entry listing an inactive agent in the `conversations` reply carries it too, but that type (`ConversationInfo`) is fx-macroharness's own, not this crate's
- **No hello feature:** an older harness skips the event, so nothing breaks, unlike `shell-labels`; one (`meta-changed`) could be added later if MICA should tell the human that its harness can't keep a star
- **Docs only:** `usage` on an `assistant` entry is documented in `docs/segment-format.md`. No wire change: the entry is an open object, `history` and the live `entry` carry it as they carry any field
- **Rust source breaks at the pin move:** a literal of `SummaryFields` that lists its fields needs `starred` (or `..`); an exhaustive `match` on `Event` needs a `MetaChanged` arm
- **Who moves:** fx-microharness (`/star`, `/unstar`, the event, `meta.json`), then fx-macroharness (applies the event to the summary; `starred` on the summary and on `ConversationInfo`), then the viewers (FXMacroscope, FXIsoscope and the shared Swift package read the field; and `usage`, once fx-microharness records it)


## 6.4.0 (shell labels: the agent names its shells)

- **No wire break; additive.** Everything below is a new optional field, a new accepted value or a new refusal reason; nothing is renamed, dropped or newly required, and nothing uses `deny_unknown_fields`. **An older front end or MICA ignores `label` and shows or sends the number**, so nothing breaks while the repos move one at a time (fixture tests: `the_label_fields_are_additive_and_left_out_when_absent`, `a_reader_of_6_0_0_takes_the_new_summary_and_skips_what_it_does_not_know`, `a_reader_of_6_3_0_takes_a_labelled_run_and_result_and_skips_the_label`). **An older harness is the exception, and the new `shell-labels` feature (below) is for it:** it drops a `label` silently, and refuses a label in `shell` as `no-shell`
- **A label** (`shell::is_valid_label`, `shell::LABEL_MAX` 24): a slug as an agent's name is (lower-case ASCII letters, digits and hyphens, starting and ending with a letter or digit, no doubled hyphen), never a bare number and never `!`; unique among a session's open shells; changed by a later `label`, never removed. The number stays the shell's id (`ShellInfo::name`, every watcher frame's `shell`); the label is a name on top of it (docs/shells.md, "Labels")
- **The new fields:**
  - `ShellInfo::label` (`Option<String>`, left out when none): the shell's label, in the summary's `shells`
  - `Event::ShellRun`'s `label` (`Option<String>`, left out when none): names the shell the command lands in (the one `shell` names, the first idle one, or a new one), or renames it; omitted leaves the shell's label alone
  - `Request::ShellResult`'s `label` (`Option<String>`, left out when none): the shell's label, so a result can say `name (2)`; its `shell` stays the id
- **The `shell-labels` hello feature** (`ui_events::HARNESS_FEATURE_SHELL_LABELS`): the `harness` line of a harness that keeps labels names it, beside `shells`. A MICA sends `label`, or a label in `shell`, only to a harness that offers it, and leaves `run-shell`'s `name` out of the tool otherwise; so MICA never thinks a shell named that an old harness did not name
- **A label is accepted where a shell was named:** `ShellRun::shell`, `ShellWait::shell` and `ShellInterrupt::shell` take an id or a label (`shell::is_shell_id` tells them apart: `1` to `MAX_SANDBOXED` or `!` is an id, anything else a label). No type changes; watcher frames and inputs still name a shell by its id
- **New refusals** (`shell::Refusal`, in `shell-refused`): `label-taken` (the label is another open shell's) and `bad-label` (not a label, or the command lands in shell `!`, which is never labelled); nothing ran and no label changed. A label takes effect when the harness accepts the call, even for a command that queues. A reader of 6.3.0 or before reads either as `other`
- **New helpers:** `shell::is_valid_label`, `shell::is_shell_id`, `shell::LABEL_MAX`
- **Fixtures:** a labelled summary in `docs/fixtures/shell.jsonl`, and labelled `shell-run`, `shell-wait`, `shell-interrupt`, `shell-result` and the two refusals in `docs/protocol-catalog.jsonl` (the catalog a client's decoder tests against; consumers that copy it need the new lines)
- **Rust source breaks at the pin move:** a literal of `ShellInfo`, `Event::ShellRun` or `Request::ShellResult` that lists its fields needs `label` (or `..`); an exhaustive `match` on `shell::Refusal` needs the `LabelTaken` and `BadLabel` arms
- **Who moves:** fx-macroharness (keeps each shell's label, resolves a label to its slot, refuses clashes and `!`, carries `label` in the summary and the result, and offers `shell-labels`) and fx-microharness (`run-shell`'s `name`, offered to the model only when the harness offers `shell-labels`; a `shell` that takes a name, the `shell:` row as `name (2)`) pin this tag next; then FXMacroscope and FXIsoscope (via scki) show the label in the shell rows, the number as the fallback


## 6.3.0 (a Unix-socket mode for the testkit's fake model)

- **no wire break; additive, and test-only.** `microprotocol-testkit` gains a Unix-socket mode for `FakeModel`, for tests that run where the sandbox denies a TCP bind (the shipped `unix-sockets` rule allows a socket under `$/tmp/`); the TCP mode and every existing consumer are unchanged, and no production crate changes
- **New testkit API:**
  - `FakeModel::start_unix()` (a short unique socket in `$TMPDIR`, removed when the model drops), `FakeModel::serve_unix(path)` (an absolute path of at most `MAX_SOCKET_PATH` bytes that does not exist), `FakeModel::socket_path()`
  - `Env::new_unix()` and `Env::new_tiered_unix(defaults)`: `Env::new` and `Env::new_tiered` on a Unix model
  - `unix_url(socket, request_path)`, `parse_unix_url(url)`, `UNIX_URL_SCHEME`, `MAX_SOCKET_PATH`; `Acceptor::spawn_unix`
- **The URL form is a contract between the repos:** `http+unix://<socket path, percent-encoded>/<request path>` (every byte but `A-Za-z0-9-._~` as `%XX`), e.g. `http+unix://%2Fabs%2Fpath%2Ffm-1-0.sock/openai`. `FakeModel::url(protocol)` returns it in this mode, and `Env::new_unix` writes it into the config's `api-url` lines. A client takes the text between `http+unix://` and the first `/` or `?` as the encoded socket path, decodes it, connects there and speaks HTTP/1.1 for the rest as over TCP (docs/technical-design.md, "The fake model on a Unix socket")
- **Rust source breaks at the pin move:** none
- **no repo must rebuild** for this release; fx-microharness and fx-microtoolbox (and the other consumers whose tests bind TCP) pin the tag to use the mode, and a client that takes the URL in a config must accept `http+unix://` deliberately, gated away from a release build (a consumer's decision, not this crate's)


## 6.2.1 (a docs fix: `op = "*"` does not cover `pty` or `unix-sockets`)

- **no wire break, no code change.** `docs/technical-design.md` said an `op = "*"` rule matches every op, the new two included; it matches the files and network ops only, so an `allow` with `op = "*"` never opens every tty or every Unix socket, and `pty` and `unix-sockets` are allowed or denied by a rule that names them (the toolbox's compile side, fx-microtoolbox, does this)
- **no repo must rebuild or move its pin** for this release
- the parser's message for a `*` rule with a path (`op '*' matches every operation --- ...`) is unchanged, as the Python-parity fixture pins it


## 6.2.0 (the sandbox ops `pty` and `unix-sockets`)

- **No wire break; additive.** `microprotocol_sandbox::policy::SANDBOX_OPS` gains `pty` and `unix-sockets` (and the constants `OP_PTY` and `OP_UNIX_SOCKETS`). The `--rules` JSON keeps its shape: a rule is still `{action, op, path, host, port, symlink, missing, source, resolved?, private?}`, and a rule of an older op reads and writes exactly as before
- **`pty`:** allows opening pseudo-terminals (`/dev/ptmx`, `/dev/ttys*`); it takes no path, host, port or policy
- **`unix-sockets`:** allows binding, listening and connecting Unix sockets under a directory; it takes one absolute directory ending in `/` as `path` (`$/tmp/`, `$(tmp)/`), expanded and given `symlink`, `missing` and `undefined` as a files rule's is, and resolved once by the harness (`resolved`)
- **Checks:** the config parser (`parse_sandbox_rules`) validates both (a `pty` with a path, a `unix-sockets` with none, a relative one, one not ending in `/`, or `*`, a host or port, or `private`); `rules_from_json` now checks the two new ops as the harness sends them (a `pty` with a path, `resolved`, host or port, a `unix-sockets` with no path, no `resolved`, a path that is not an absolute directory ending in `/`, a `resolved` that is not absolute, or a host or port) and refuses the chain with `rule #N: ...`; every other rule is read as before, an op this build does not know included
- **Nested sandboxes cannot be allowed by any rule,** and there is **no TCP op** (the kernel cannot allow loopback binds without allowing wildcard ones); docs/technical-design.md, "The ops", says so
- **Install order:** an older toolbox fails closed on an op it does not know, so a session would not start. **fx-microtoolbox's release that compiles the two ops must be installed before fx-microharness ships a default that uses them**
- **Rust source breaks at the pin move:** none for a client that only reads rules. `SANDBOX_OPS` is a `[&str; 7]` now (it was `[&str; 5]`), so a use that names the array type needs the new length
- rebuild when each adopts the tag (arch schedules): **fx-microtoolbox** (compiles the two ops, then its tests), then **fx-microharness** (resolves the `unix-sockets` path with `resolve_rules`, which it already calls for every path rule, and ships the defaults)


## 6.1.0 (nanoagents in the audit trail, and shells as child tasks)

- **No wire break; additive.** Everything below is a new field, a new frame, a new kind or a new state; nothing is renamed, dropped or newly required, and nothing uses `deny_unknown_fields`. A 6.0.0 reader skips the new frames (`Event::Unknown`) and ignores the new keys, and a 6.0.0 harness is never sent `audit-nano` or `shell-stop`, as a client sends each only once it sees the new `nano_seq` or `command` (fixture tests: `a_reader_of_6_0_0_takes_the_nano_frames_and_entries_as_unknown`, `a_reader_of_6_0_0_takes_the_new_summary_and_skips_what_it_does_not_know`)
- **Nanoagents in the audit trail (docs/audit-log.md, "The `nano` entries"):**
  - the `nano` kind (`microprotocol_util::audit::KIND_NANO`) and its events `prompt`, `answer`, `tool-call`, `asked`, `ended`, `shown`, `dropped`; the fields `answer`, `client_id`, `client_seq`, `client_at`; the sizes-only content rules; `title` only when the human named the conversation; `is_notable` never counts a `nano` entry, and `ask_key` gives it none
  - the `audit-nano` input (`Input::Nano(Nano)`; `Nano { client_id, entries }`, `NanoEntry`, `NanoEvent`, `NanoEntry::shape_error`, `NanoEntry::capped`, `Nano::shape_error`, `is_uuid`, `NANO_ENTRIES_MAX`, `NANO_PER_MINUTE`): all or none, refused whole with `audit-error` kind `nano` (`Refused::Nano`), and answered by `audit-nano` down (`Event::Nano(Marked)`) to the sender alone
  - **`chain.nano_seq`** (`Chain.nano_seq: Option<u64>`, left out when `None`): the last `client_seq` written for the watcher's `client_id`; its presence says the harness takes `audit-nano`
  - **the attach's `client_id`:** the `audit` session's `start` may carry `{"client_id":"<uuid>"}` as its payload (`microprotocol::audit::Attach`); without it the `chain` has no `nano_seq`, and the phone sends none
  - fixtures: `docs/fixtures/audit-log/nano.jsonl` (an entry of every event, with an unnamed conversation that has no title) and the `audit-nano` frames in `docs/fixtures/audit-session.jsonl`; no new root-level `*.jsonl`, so scki's drift set is unchanged
- **Shells as child tasks (docs/shells.md):**
  - the shell summary's `command` (`ShellCommandInfo`: `id`, `text` capped at `COMMAND_TEXT_MAX`, `origin`, `state`, `started`, `ended`, `status`), `queued` and `uncollected`; the states `queued`, `running`, `background`, `finished`, `failed`, `stopped` (`CommandState`; a state a newer harness adds reads as `Unknown`); `ShellInfo::background_count`
  - the `shell-stop {shell, id}` watcher input (`WatcherInput::Stop`), and the quiet no-op rule for an id that is not there
  - fixtures: three summary lines and a `shell-stop` line in `docs/fixtures/shell.jsonl`
- **Rust source breaks at the pin move** (the wire is unaffected):
  - a `Chain { .. }` literal that lists its fields needs `nano_seq` (or `..Chain::default()`)
  - an exhaustive `match` on `microprotocol::audit::Input`, `Event` or `Refused` needs the `Nano` arm
  - a `ShellInfo { .. }` literal needs `command`, `queued` and `uncollected`
  - an exhaustive `match` on `shell::WatcherInput` needs the `Stop` arm
- rebuild when each adopts the tag (arch schedules): **fx-macroharness** (maha writes the `nano` entries, serves `audit-nano`, `nano_seq` and the attach's `client_id`, and the shell summary and `shell-stop`), and the clients that show them; a repo that builds none of the types above rebuilds for nothing


## 6.0.0 (the reports are removed)

- **A major release: public modules go.** The Audit trail replaced the reports (5.19.0 deprecated them: docs/audit-log.md), and what still uses the removed items is pinned to 5.19.x and moves off at its pin move (fx-microtoolbox, the one program that names them; maha and mama no longer write or serve the reports). **No wire changes besides the removals below;** the audit log's wire is untouched
- **Removed from `microprotocol`:** the `reports` module (the `reports` session kind's frames: `KIND`, `LOCATION`, `Event`, `Input`, `Mark`), and its fixture `docs/fixtures/reports-session.jsonl` and test
- **Removed from `microprotocol_util`:** the `reports` module: `RunRecord`, `AgentRecord` (`AgentStartedRecord`, `AgentFirstMessageRecord`, `ResumeEntry`), `ReadMarks`, `append`, `append_agent`, `read_runs`, `read_agent_records`, `mark_read`, `snapshot`, `snapshot_all`, the path helpers (`reports_dir`, `runs_log`, `read_marks_file`, `read_marks_lock`, `marks_lock_path`, `lock_path`), the id helpers (`id_for`, `fresh_id`, `id_epoch`), `first_line`, `KEEP_DAYS` (its own: the audit log's `audit::KEEP_DAYS` stays), and their tests and fixtures (`docs/fixtures/reported-runs.jsonl`, `docs/fixtures/reported-read.json`)
- **Docs:** `docs/reports-session.md` is deleted; `docs/reported-scripts.md` keeps what a reported script is (the tier, its directory, the `.local` directories, the retired `report:` field) and describes the `script-run` audit entry in place of the run record, its paths, the trim and the read marks; the deprecation notes are gone from `docs/audit-log.md`, which says the reports were removed; `docs/agent-starting.md` and `docs/resume-queue.md` say where the report records went (the `agent` `started`, `mail` `first_from_other` and `harness` `resume-queue` entries)
- **Moved, not lost:** what the audit entry for a reported run needs stays, under `microprotocol_util::audit`: **`Tier`** (`Safe`, `Unsafe`, `Reported`; same serde names), **`ARGUMENT_CAP`**, **`cap_argument`** and **`arguments_of`**. The audit log's lock (`Lock`) is now the audit module's own, still crate-private. `scripts::run_tier_for` returns `audit::Tier`
- **Rust source breaks at the pin move; the wire is unaffected:**
  - **fx-microtoolbox (mito)** is the one program that still names the removed items: `report.rs` builds a `RunRecord` as the field shape of its `script-run` entry and reads `reports::arguments_of` and `reports::Tier` (its tests too). At its pin move it takes `audit::Tier` and `audit::arguments_of`, and builds the entry's fields (`script`, `tier`, `sandboxed`, `arguments`, `exit_code`, `error`, `duration_ms`, `call_id`) without a `RunRecord`. The entry's bytes need not change
  - fx-macroharness (maha), fx-microharness (miha), fx-microloop, fx-microclaude and fx-microscope name nothing removed: they rebuild, and change nothing, when they move their pin
- **No client is asked to move now.** Nobody's build changes until it moves its pin to `v6.0.0`. The pins at this release: fx-microtoolbox, fx-macroharness and fx-microharness (`v5.19.0`); fx-microscope, fx-microclaude and fx-microloop (`v5.17.0`); fx-nanomcp (`v4.0.0`); fx-microproxy (`v4.4.1`)
- **The Swift side (scki):** its `FixtureDrift` test compares the set of `*.jsonl` files of `docs/fixtures/` with its `Fixtures/v2/`, so it follows this release's removal of **`reports-session.jsonl`** and **`reported-runs.jsonl`** (and `reported-read.json`, which it does not compare); `AgentStartingTests.swift` and `ReportsTests.swift` read `reports-session.jsonl` from their own copy, and go with the Swift reports code that the apps no longer use
- rebuild when each adopts the tag (arch schedules): only **fx-microtoolbox** has a code change to make


## 5.19.1 (a fixture and its docs)

- **no wire change; no code change.** The `harness` `resume-queue` entry of `docs/fixtures/audit-log/notifications.jsonl` had counts in `resumed`, `held`, `skipped` and `failed`, and a `mode` the resume queue does not have; they are lists (`resumed` addresses, the others `reports::ResumeEntry` lists, with `reason` and `detail` left out when absent) and `mode` is `auto`, as the design and `docs/resume-queue.md` say. The fixture is rehashed (`check.py` says ok); `docs/audit-log.md` says the four are lists, never counts. A decoder that took counts from the 5.19.0 fixture takes lists, and one that accepts both is unaffected
- no rebuild: nothing in the crates changed; a repo moves its pin to 5.19.1 only to get the corrected fixture


## 5.19.0 (the Audit trail's wire)

- **no wire break; additive.** Everything below is a new field, a new frame or a new kind; nothing is renamed, dropped or newly required, and nothing uses `deny_unknown_fields`. An older reader skips what it does not know (a frame it does not know is `Event::Unknown`; an unknown field is ignored)
- **Audit entries (docs/audit-log.md):** the `notification` kind (`asked`, `shown`, `dismissed`, `ended`, `push-failed`) and the `harness` kind (`started`, `resume-queue`); `approval` gains `ask` and `call_id`; `mail` gains `first_from_other`; `script-run`'s `run_id` is optional; the `audit` kind gains the `dropped` event (`client`, `remote`, `count`). The ask key joins an ask's entries: `conversation` plus `ask`, or `mover` plus `held` for Macromail's held mail. Text in `asked.text`, `asked.subject` and `shown.title` and `shown.body` is capped at 120 characters (`TEXT_MAX`, `cap_text`)
- **`microprotocol_util::audit`:** `is_notable`, `unseen_in`, `ask_key`, `cap_text`, `TEXT_MAX`, `MOVER_SCOPE`, `seen_path`, `read_seen`, `raise_seen`, `SEEN_FILE`, `KIND_NOTIFICATION`, `KIND_HARNESS`, `EVENT_DROPPED`. `raise_seen` takes `audit/.lock`, never lowers the mark, and renames a temp file over `seen.json`; `seen.json` is not a segment, so the chain and the trim never see it
- **`chain` gains `seen` and `unseen`** (`Chain.seen`, `Chain.unseen`, both `u64`, always sent, `#[serde(default)]`, so an older harness's `chain` reads as 0 and 0). `Chain` now derives `Default`; `Verifier` and `verify_dir` leave both 0, the harness fills them in
- **Frames (`microprotocol::audit`):** up `audit-notified` (`Input::Notified(Notified)`; `session` or `location`, `what` (`NotifiedWhat`: `ask`, `held`, `mail`, `not-answered`), `ask`, `title`, `body`, `shown_at`; at most `NOTIFIED_PER_MINUTE` a minute per client; `Notified::shape_error`) and `audit-seen` (`Input::Seen(Seen { seq })`); down `audit-seen` (`Event::Seen(Marked { chain })`), and `audit-error`'s `kind` gains `notified` and `seen` (`Refused::Notified`, `Refused::Seen`)
- **The filter gains `notable`** (`Filter.notable: bool`, for `audit-query` and `audit-follow`; skipped when false, absent decodes as false): when true an entry matches only if `is_notable` says so, ANDed with the other fields. It lets a list show exactly what the badge's `unseen` counts (scki's "Releases and installs" preset). maha evaluates it (au-maha-1); scki sends it only to a harness whose `chain` carries `seen`, which this release introduces, as an older harness ignores the field. A `Filter { .. }` literal that lists its fields needs `notable` (or `..Default::default()`)
- **The approval gate's `call_id`:** `GateRequest::Approve` gains an optional `call_id` (docs/ask-id.md), so an approval joins its `tool-call` exactly; left out when `None`, and an older harness ignores it
- **The `reports` session and the run log are deprecated** (docs/reports-session.md, docs/reported-scripts.md, and the crates' doc comments): the Audit trail replaces them. Nothing is removed and no `#[deprecated]` is added; a major release removes them
- **Rust source breaks at the pin move** (the wire is unaffected): a `Chain { .. }` literal that lists its fields needs `seen` and `unseen` (or `..Chain::default()`); an exhaustive `match` on `microprotocol::audit::Event`, `Input` or `Refused` needs the new arms (`Seen`, `Notified`); a `GateRequest::Approve { .. }` pattern or literal that names every field needs `call_id` (or `..`)
- **fx-macroharness (maha) needs more than a rebuild,** and the compiler won't say all of it: its `Chain` literals (`empty_chain()` and its tests) and its exhaustive `Input` match need the new fields and arms; and its map from a frame's type name to `Refused` (in `audit.rs`) must gain `"audit-notified"` and `"audit-seen"`, or those refusals go out under the wrong kind. maha also clamps an `audit-seen`'s `seq` to the chain's head before `raise_seen`, and writes `ask_kind` on `push-failed` (a held ask's entry has no other scope)
- rebuild when each adopts the tag (arch schedules): **fx-macroharness** (maha writes the entries, serves the frames and `seen.json`, evaluates `notable`), **fx-microharness** (miha sends `call_id` on the gate), **the apps** (scki: FXMacroscope and FXIsoscope read the fixtures, `is_notable` is ported), **fx-microtoolbox** (mito's `script-run`, `run_id` now optional). Each moves its pin; the Rust ones rebuild


## 5.18.0 (edit-file anchor)

- **no wire break; additive.** The shipped `edit-file` tool definition (`shipped/edit-file.frontmatter`) publishes an optional `anchor` string: on the single form, and in each object of `edits` (with an `enum` of `line_start`, `line_end`, `whole_line` there). It says where `old_string` must sit in its line; only the matches there count for the exactly-once rule. The description now says to change files with `edit-file` and never with `sed -i`, `perl -pi` or a shell redirect over an existing file, and when to set `anchor`
- **Toolbox floor: fx-microtoolbox 1.122.0**, the first with `anchor`. An older toolbox drops `anchor` inside a batch silently and refuses a top-level one, so a harness moves its pin to this tag only once 1.122.0 is installed. The toolbox's own pin of this repo is not involved: it runs `edit-file` by its own parameter list and checks a built-in against no front matter
- **Cost:** the tool list heads every request, so one prompt-cache miss per conversation on each core when a harness adopts the tag. `script_tool_definition`'s output for `edit-file` gains the `anchor` property (after `new_string`), and its description changes; no other tool changes
- **fx-microharness needs a code change at its pin move,** beyond the rebuild: forward `anchor` in its `edit-file` dispatch (`tools/dispatch.rs`, `tools::edit_file`), only when the model gave it (not null and not empty; an always-sent empty `anchor` fails on an older toolbox). Without it a single-form `anchor` is dropped and the edit runs unanchored. A per-edit `anchor` inside `edits` already travels with the raw list. No Rust source break in this repo
- rebuild when each adopts the tag (arch schedules): **fx-microharness** (it builds the definition the model sees; no other repo does)


## 5.17.0 (UX wave 3: the harness's notes, restart notes, unpause)

- **no wire break; additive.** Every new field is optional and left out when empty or false, and every new verb is announced by a `hello` feature, so no program must rebuild and no pin must move until it adopts the tag
- **Behaviour change once a core adopts the tag:** `context::build` and `context::user_content(text, context, origin)` (which a core calls for its `submit`) render differently for every past entry that has a `context`, not only new ones:
  - the context block's text now starts with a newline (`turn_context_text`), so a blank line separates it from the text block
  - an entry with an `origin` of `mail`, `harness` or one this build does not know is one `<turn-context>` text block with `[harness: TEXT]` as its first line, and no block of the human's text; `agent` and no origin keep two blocks; an entry with no `context` is still the plain string
  - cost: one prompt-cache miss per conversation on the micro core, at the first turn after the move
  - `harness_line` folds a newline in its text to a space, so a harness line is always one line
- **`core_wire::Submit`** gains an optional `origin` (`Submit::with_origin`)
- **New in `context`:** `split_legacy(text)` (a pre-4.3.0 entry's words and harness lines), `notes(context)` (the `[resumed: …]` and `[restart: …]` lines a front end shows), `harness_line`, `turn_context_block`, `is_harness_origin`, `HARNESS_LINE_PREFIX`, `RESTART_NOTE_PREFIX`. `docs/turn-context.md` also holds the `now` line's format as the spec the nanoagents copy; `docs/line-origin.md` says a new origin value must be the harness's kind
- **`restart-requested`** gains optional `mid_turn` (`Event::RestartRequested { reason, mid_turn }`); **`RememberedAgent`** gains optional `queued` (a list of strings, omitted when empty) and now derives `Default`
- **`GateReply::Unpause`** (`{"type":"unpause"}`, a `prompt` gate reply) and `HELLO_FEATURE_UNPAUSE` (`unpause`); `docs/pause.md`
- **Rust source breaks at the pin move** (a compile error, not a wire change):
  - patterns or literals of `Event::RestartRequested` without `..` (fx-microharness: `events.rs`, `jsonl.rs`, `restart.rs`)
  - struct literals of `RememberedAgent` (fx-macroharness: `macroharness-sessions` `agent.rs`, `hub/resuming.rs`, `hub/tests`); `..Default::default()` now works
  - exhaustive `match`es over `GateReply` (fx-microharness)
  - struct literals of `Submit` (it has `Default`, so `..Default::default()` works)
- rebuild when each adopts the tag (arch schedules): **fx-microharness** and **fx-microclaude** together, then **fx-macroharness**, **fx-microscope**, **fx-scopekit**


## 5.16.0 (audit-error)

- **no wire break; additive.** `microprotocol::audit::Event::Error(Failure)`, the down frame `audit-error` `{"kind":"query"|"follow"|"verify","detail":"…"}`: the harness's answer to an `audit-query`, `audit-follow` or `audit-verify` it refuses (too many `seqs`, a filter it cannot read, the log off). The `audit` session has no request id and its answers are asynchronous, so the usual `error` cannot carry a refusal; this ends that request's wait. `Refused` has an `unknown` case for a kind a newer harness adds; an older reader skips the frame as any unknown one
- `docs/fixtures/audit-session.jsonl` gains a refused query and a refused verify; scki copies that file, so its drift check needs the new copy
- `docs/audit-log.md`: the frame, and notes: `approval` entries carry no `call_id` (a view joins an approval to the next `tool-call` of the same conversation and tool), `via` `watch` is never written (a watch decision says `phone`), `script-run` is written for reported runs only
- rebuild when each adopts the tag (arch schedules): **fx-macroharness** (sends `audit-error`), **fx-scopekit** (reads it)



## 5.15.0 (rename an agent from the app; markdown is official)

- **no wire break; additive.** Nothing existing changes, so no program must rebuild and no pin must move until it adopts the tag
- `ui_events::Request::RenameAgent { req, name }`: inbound to MICA at any time; renames the current conversation only. `ui_events::Event::AgentRenamed { req, ok, pending?, conversation?, detail? }` answers it (`pending` only when true: held to the next prompt; `conversation`, the new directory name, and `detail`, MICA's refusal text, left out when empty). `HELLO_FEATURE_RENAME_AGENT` (`rename-agent`): MICA's `hello` names it, so a harness sends the request only to a MICA that takes it. `docs/rename-agent.md` also fixes the suite rule that anything stored per agent is keyed by its conversation's stamp, never by its directory name, and the one-shot `fx-microharness --rename-agent TARGET NAME` with its exit codes (0 renamed, 1 refused, 3 locked)
- `docs/markdown.md`: the official statement that the text of `answer`, `answer-delta`, a `compaction` summary, an `answer` history entry and a `question` gate is Markdown (GFM), and which text is plain; no wire field, doc comments on `Event::Answer`, `AnswerDelta` and `Notice` point to it
- rebuild when each adopts the tag (arch schedules): **fx-microharness** (answers `rename-agent`, takes `--rename-agent`), **fx-macroharness** (sends it), **fx-scopekit** and the apps (ask for it)


## 5.14.0 (the audit log)

- **no wire break; additive.** A new log and a new session kind (docs/audit-log.md); nothing existing changes, so no program must rebuild and no pin must move until it adopts the tag
- `microprotocol_util::audit`: the hash-chained, append-only log in `$(user-state)/audit/YYYY-MM-DD.jsonl` (UTC days): `append` (one function for every writer; the head finder with the torn-line handling; the 16 KB entry cap), `Verifier`, `verify_dir` and `verify_range` over JSON values, `trim` (writes a `trimmed` entry with `first_kept {seq, prev, day}` before deleting a day file), `category`, the segment paths and day helpers. New dependency: `sha2`
- `microprotocol::audit`: the `audit` session kind's frames: up `audit-query`, `audit-follow`, `audit-verify`; down `audit` (a snapshot of the `chain`, no entries), `audit-page`, `audit-appended`, `audit-hashes`; the `Filter`; `Chain { ok, head {seq, hash, at} | null, first_kept {seq, prev, day}, breaks [{seq, kind}] }` with kinds `mismatch`, `torn`, `gap` and an `unknown` a newer harness may add
- `first_kept.day` is a hint for a display, not a security check; the anchor's alarm rules are in the doc
- `docs/fixtures/audit-log/` and `docs/fixtures/audit-session.jsonl` are the fixtures, with `check.py`, a standard-library-only rehash of them
- rebuild when each adopts the tag (arch schedules): **fx-microharness** writes `tool-call` and its own `approval` entries; **fx-microtoolbox** writes `script-run` and fences the audit directory in `sandbox.sb`; **fx-macroharness** writes `approval`, `agent` and `mail` entries, trims and verifies, and serves the `audit` session; **fx-scopekit** decodes the frames and keeps the anchor





## 5.13.1 (docs: one scratch microspace)

- **no wire change, no code change; nothing to rebuild and no pin to move.** `docs/scratch.md` (and the `scratch` module's comment) now describe what miha 3.6.0 and maha 1.125.0 do: every scratch start is a new agent in the one microspace `scratch`, made on first use with its templates written only where missing; a taken name is refused (`name-taken` in miha, `exists` in maha); the row carries no `title`; older dated folders are left as they are. `scratch::make`, `slug` and `folder_name` stay, for those older folders only


## 5.13.0 (an agent's own progress)

- **no wire break; a source break for a program that matches every `Event`.** Additive on the wire (docs/agent-progress.md): a new event, `{"type":"agent-progress","progress":{...}}`, MICA to the harness; a client that doesn't know it skips it
- `agents::AgentProgress { done, total?, label, at }`, with `fraction()` (none without a `total`, clamped to 1) and `finished()`, and `agents::LABEL_MAX`
- `ui_events::Event::AgentProgress { progress }`: a last-value event, sent at every session start and switch (after `cwd-changed`) and on every change. An absent `progress` means none: cleared
- the agent's session summary gains `progress`, the same object, omitted when none (written by fx-macroharness, which needs no decoded type to carry it)
- `docs/protocol-catalog.jsonl` carries the event set (with and without a total) and cleared
- rebuild (arch schedules; decoders first):
  - **fx-microharness** sends it, from its `set-progress` tool; a `match` over every `Event` needs an arm (`from_wire` returns none), so it does not move its pin as a bare bump
  - **fx-macroharness** keeps it as a last value and adds `progress` to the summary; it needs no pin move for that
  - the viewers decode the summary field (scki)


## 5.12.0 (the urgent-mail line)

- **no wire break; a source break for a program that matches every `Request`.** Additive on the wire (docs/urgent-mail.md): a new inbound line, `{"type":"urgent-mail","text":STRING,"ids":[ID...]}`, harness to MICA, valid mid-turn and at a gate, with no answer. A MICA that doesn't know it skips it, and a harness that never sends it changes nothing
- `ui_events::Request::UrgentMail { text, ids }`: `text` is the line the model reads, `ids` the macromail ids it covers (absent reads as none). It is no `harness` feature: there is no opt-in
- `docs/protocol-catalog.jsonl` carries one `urgent-mail` line
- rebuild (arch schedules; decoders first):
  - **fx-microharness** parses it from its JSONL standard input and appends it to the next tool result; a `match` over every `Request` needs an arm, so it does not move its pin as a bare bump
  - **fx-macroharness** builds the line with the shared type and sends it to a working agent; any other program that matches every `Request` names the variant at its pin move


## 5.11.0 (the agent's environment on the shell process's `shell-run`)

- **no wire break; a source break for a program that builds or destructures the frame.** Additive on the wire (docs/shells.md, "Up, the harness to the process"): a process that doesn't know the field ignores it, and a frame without it decodes as before
- `shell::Input::Run` gains `env: BTreeMap<String, String>`, left out when empty: the agent's identity for that one command (`MICA_AGENT`, `MICA_CONVERSATION`, `MICA_AGENT_TMP`, `MICA_CONVERSATION_TMP`), so a tool run from an agent's shell knows whose command it is. The process sets the variables for that command and unsets them when a `Run` has none; the harness fills it for every `shell-run` of an agent's session (the human's `$` and `$$` lines too), per command, none while the session has no conversation. Values are data: never text the shell evaluates, and never an `export` prefix on the command. An older client sends none, and a decoder that ignores the field is unaffected
- `docs/fixtures/shell.jsonl` carries the field on one agent command
- rebuild (arch's to schedule, when released); neither moves its pin as a bare bump:
  - **fx-microtoolbox** (the shell process) destructures `Input::Run` with no `..` (`shell/session.rs`), so it does not compile until it names `env`; it is where the variables are set and unset, beside the `cd`
  - **fx-macroharness** builds the frame with a struct literal (`macroharness-terminal` `shells.rs`, `send_run`), so it does not compile until it names `env`; it fills it from the session's conversation. Until the toolbox that applies it is installed, sending it is harmless
  - **fx-microharness** builds `Input::Run` only if its own `run_shell` does: it names `env` at its pin move if so
  - decoders first: this release, then fx-microtoolbox, then fx-macroharness


## 5.10.0 (the read-pass answer on the approval gate)

- **no wire break; one source break for a program that builds the request.** Additive on the wire (docs/read-pass-answer.md); a client that knows neither the field nor the answer works as before
- `GateRequest::Approve` gains `read_pass_host: Option<String>`, left out when none: absent means the harness does not offer `r` at this prompt; present names the host the read pass would cover; present and empty means `r` is offered with no host to name (the `chrome-tabs` prompt, whose pass is per Chrome session). Opaque text, shown and never parsed
- `ui_events::DECISION_READ_PASS` (`"r"`): a valid `decision` answer beside `y`, `5` and `n`, with a `: comment` allowed as on the others: approve this call and every read-only Chrome call on that host until the agent's session ends, a new conversation, a `chrome-close` or Chrome's session ending (the harness also ends it when the last tab closes). At a prompt whose `read_pass_host` is empty (`chrome-tabs`), `r` covers later `chrome-tabs` calls only, no host; a host's pass also covers `chrome-tabs`. Sent only to an `approve` that carried `read_pass_host`. `GateReply::Decision` is unchanged (its `answer` is raw text)
- `docs/protocol-catalog.jsonl` shows the field (with a host, and empty) and the answer
- rebuild (arch's to schedule, when released):
  - **fx-microharness** builds `GateRequest::Approve { .. }` in `jsonl.rs`, so it does not compile once it moves its pin (it pins `v5.9.0` by tag, so nothing breaks until then) until it names `read_pass_host` (the field is how it offers `r`, and it must read `r` as the grant)
  - **fx-macroharness** forwards the gate line as it is (adding `ask`), so the field passes through; its `decide` takes `approve` and `deny` only (`y` and `n`), so an unattached watcher cannot answer `r` through it until a variant is added there
  - **fx-microscope** matches `Approve { command, detail, .. }`: nothing needed
  - **fx-scopekit's Swift package** decodes `approve` into a case with fixed fields (`command`, `detail`, `ask`), so it drops `read_pass_host` until it carries one; the remote API's `RemoteGate.approve` likewise


## 5.9.0 (the resume report's typed record; the typed `[toolbox.chrome]` section)

- **no wire break; some files that loaded are now refused.** Both pieces are additive on the wire, and a config file with no `[toolbox.chrome]` and no `FX_CHROME_*` row reads as before. What is refused now: a `[toolbox.chrome]` with an unknown key or a wrong type or a host entry that could never match (below), and a `[toolbox.env]` row named `FX_CHROME_ENABLED`, `FX_CHROME_ALLOW` or `FX_CHROME_DENY` (below)
- `microprotocol_sandbox::chrome_config` (docs/technical-design.md, "`[toolbox.chrome]`"): the typed section `[toolbox.chrome]` with `enabled` (true or false), `allow` and `deny` (lists of host strings)
  - **checked at load:** each file's section is checked when its tier loads (`config_tiers::load_tier`, `Tier::new`), so a bad file fails there naming the file: any other key is refused naming it (with a did-you-mean hint), and a wrong type is refused (`error: [toolbox.chrome] enabled must be true or false in <file>`, `... must be a table in <file>`, `... allow must be a list of host strings ...`). **A file that has a `[toolbox.chrome]` key other than those three, or of another type, no longer loads** (the section was only read for `enabled` before, and an unknown key was ignored): a harness built on this release refuses it where an older one did not
  - **a host entry:** names the host and its subdomains. The host part is lower-cased, loses leading and trailing dots (the cookie-domain form `.example.com` is `example.com`) and a leading `*.` (`*.a.com` and `a.com` are one entry); a `deny` path prefix is **kept as written**, not lower-cased, and **fx-microtoolbox compares it without regard to case** (it lower-cases both sides), so `deny = ["example.com/Admin"]` refuses `/admin` too, the safe direction
  - **an entry that could never match is refused**, naming it and the form wanted: a scheme (`https://example.com`), a port, `user@host`, `?` or `#`, a `*` anywhere but a leading `*.`, an empty label (`a..com`), a non-ASCII host (write the punycode form) or path (percent-encode it), and, in `allow`, a `/` (`allow` takes hosts only; only `deny` takes `host/path-prefix`)
  - **limits, for now:** an IPv6 literal (`[::1]`) is refused, as a port, on purpose. A `deny` path prefix with a comma or a `*` cannot be written; the way out is a shorter prefix, which denies more. The non-ASCII path message asks for `caf%C3%A9`, and fx-microtoolbox compares the path without regard to case, so `caf%c3%a9` matches too
  - **the merge across the levels:** `deny` and `allow` are the union of every level's; `enabled` is the most specific level's that sets it (false when none does). So a microspace's `deny` adds to the user's and never replaces it, which the `FX_CHROME_DENY` rows (merged by key) did not give
  - **one resolved value:** `chrome_config::ChromeConfig { enabled, allow, deny }`, from `chrome_config::resolve(&tiers)` or, from the files on disk, `toolbox_config::load_chrome(root)` (the user's files, the macrospace's when `root` is in one, the microspace's)
  - **`ChromeConfig::env_rows()`** renders it as the `FX_CHROME_*` rows the toolbox's built-in takes (`FX_CHROME_ENABLED`, `FX_CHROME_ALLOW`, `FX_CHROME_DENY`, always every one), with their names as `ENABLED_ENV`, `ALLOW_ENV` and `DENY_ENV`
  - **`FX_CHROME_ENABLED`, `FX_CHROME_ALLOW` and `FX_CHROME_DENY` are reserved in `[toolbox.env]`** (`toolbox_config::CHROME_ENV`, beside `RESERVED_ENV`'s proxy vars and the `MICA_` pins in `parse_env_rows`): a row of one of those names, in any level and any case, is refused with "set [toolbox.chrome] instead", so no level can write what the toolbox sets from the typed section. **A file that has such a row no longer loads** (a refusal like the unknown key's)
  - **safe mode, for a caller:** one whose `load_tier` left a failing tier out, or whose `load_chrome` failed, must treat Chrome as off, never use the shorter list of the tiers that did load: the file left out may hold a `deny` entry
  - **`load_chrome` and a folder with no `.microspace/`:** the macrospace's files are added whenever a macrospace is found, so such a folder gets the user's files and the macrospace's
  - **not here:** the shipped deny list, which stays fx-microtoolbox's and is added to the resolved `deny` there
  - `config_tiers::merge_settings` still carries `[toolbox.chrome]`, merged as any table (a list replaced whole), so a reader that has not moved keeps its `enabled`; a reader should move to the resolved value
- rebuild (arch's to schedule, when released), for the typed section: **fx-microtoolbox** calls `load_chrome` (or `resolve`) and sets the `FX_CHROME_*` rows from `env_rows()` itself, adds its shipped deny list, and stops reading those rows from `[toolbox.env]`; **fx-microharness** replaces its own `[toolbox.chrome] enabled` parsing with the resolved value (and takes `allow` from it for the per-site prompt and the read pass); every other repo needs nothing but the pin move. **fx-macroharness (maha), and any other program that loads tiers, refuses such a file (an unknown `[toolbox.chrome]` key or bad entry, or an `FX_CHROME_*` `[toolbox.env]` row) once it moves its pin, though it needs no code change**
- the resume report's typed record, below:
- **no break for a program that matches `AgentRecord` with a wildcard; one that matches it exhaustively must add the arm.** A new variant is the only change to an existing type
- `reports::AgentRecord::Resumed { id, at, mode, resumed, held, skipped, failed }` (kind `resumed`) and `reports::ResumeEntry { agent, reason, detail }` (docs/resume-queue.md, "The report"): the line maha writes when the resume queue settles, now typed
  - the field names are the ones maha writes today, so the stopgap line decodes: `reason` and `detail` read `null` as absent, every field but `id` and `at` reads as empty when absent, and an absent `reason` or `detail` is left out when written
  - written with `reports::append_agent`, so it has the lock, the trim and the read marks; `read_agent_records` and `snapshot_all` return it, and the `reports` session carries it in `agent_records`
  - **older readers:** `read_agent_records` of an older build skips the line, as it skipped the raw one. The Swift decoder (scki, which macs and isos go through) has skipped an unknown kind since scki 6.10.0, so maha can serve `resumed` as soon as it is rebuilt and the Swift side shows nothing until scki adds the case; a Rust reader of the `reports` event built before this release fails on one (none is known to read it)
- **the `reports` event skips an unknown kind from this release:** an `agent_records` entry whose `kind` is not one of `AgentRecord::KINDS` (or that has none) is skipped, so a later kind never fails the whole snapshot; an entry of a known kind that does not decode fails the event, not silently. A new variant adds its kind to `AgentRecord::KINDS`
- rebuild (arch's to schedule, when released): **maha** replaces its raw append in `resume_report` with `AgentRecord::Resumed` and `reports::append_agent` (`reason` as the `HoldReason`'s wire name, `agent` as `item.label()`); **scki, macs, isos and the Reports view** show it (their requests follow); every other repo needs nothing


## 5.8.0 (the turn-ending notices)

- **no wire break:** additive; a notice is still a `notice` event with free text
- `resume::is_turn_ending_notice(text) -> bool`, `ENDING_NOTICE_PREFIXES`, `CLAUDE_NOTICE_PREFIX`, `INFORMATIONAL_CLAUDE_PREFIXES` and `CLAUDE_NO_TOOLS_MARKER` (docs/resume-queue.md, "Turn-ending notices"): the one list of the notices that say a turn ended on purpose, which the harness's repair of a cut-off turn reads
  - emitted by fx-microloop: `[interrupted`, `[api error`, `[the model's reply was`, `[the model produced no content`
  - emitted by fx-microclaude: `[interrupted`, `[claude: ` (claude's error text, and the log-in-again notice), `[claude ended the turn`, `[claude exited`, `[rate limit: rejected`
  - emitted by fx-microharness, for its link to a core: `[core: `
  - a new core adds its prefix to `ENDING_NOTICE_PREFIXES`
  - the informational `[claude: …]` notices (`the login …`, `the refresh failed …`, `Claude Code no longer has …`, and any with ` --- this turn has no tools;`) and `[rate limit: allowed_warning …]` are not endings
- rebuild (arch's to schedule, when released): fx-microharness drops its `ENDING_NOTICES` and `NOT_ENDING_NOTICES` and their TODO, and calls `is_turn_ending_notice`; fx-microclaude and fx-microloop need nothing but may use the constants in their tests


## 5.7.0 (resuming work after a relaunch; the `chrome-…` tools)

- **no wire break:** every change is additive; nothing existing changes
- new module `resume` (docs/resume-queue.md, fixture `docs/fixtures/resume-session.jsonl`): the `resume` session kind, served by the macro harness itself like `reports` (start `{"kind":"resume","location":"."}`, no payload, listed in `hello`'s `kinds`)
  - down: the `resume-queue` event, a whole snapshot (`state` `running`, `paused` or `held`; `reason` (`ask`, `rejected`, `load`) and `resets_at` (with `rejected`) with a hold; `pace` `single` when a usage window is at 80% or over, which is pacing and not a hold; `entries`, each with `microspace` (relative path from the macrospace root), `stamp`, `name`, `address`, `why` `mid-turn` or `standing`, `state` `queued`, `starting`, `held`, `skipped` or `failed`, `reason` with `held`, `detail` with `failed`, `since`)
  - an entry leaves the list once its turn ends, it reaches a gate, or the human or mail starts it first; the queue is done, and sends the empty snapshot, once nothing is `queued`, `starting` or `held`, and skipped and failed entries go with it
  - up: `resume-pause`; `resume-go`, which with no conversation clears a pause and the `ask` hold and nothing else, and with `microspace` and `stamp` (both or neither) starts that one entry whatever it was held for; and `resume-skip` (`microspace` and `stamp`, or `all: true`)
  - `resume::RememberedAgent`: the element of the `agents` list for the harness's `.macrospace/harness.local.json` (`microspace`, `stamp`, `state`, `changed` (an `Option`, omitted when unknown), `cuts` (resumes since the last finished turn, for the crash-loop rule, omitted when 0), `stopped`); an older file without it reads as empty
  - `resume::resumed_note(what, at, calls)` and `RESUMED_NOTE_PREFIX`: the `[resumed: …]` note's shared wording
- decoder tests (`resume_fixtures.rs`, unit tests in `resume.rs`); the testkit is unchanged
- **the `chrome-…` tools** (arch's `docs/chrome-driving-design.md`; docs/technical-design.md, "An unsandboxed-only tool"): `chrome-open`, `chrome-read`, `chrome-screenshot`, `chrome-act`, `chrome-tabs` and `chrome-close` join `scripts::UNSANDBOXED_ONLY_SCRIPTS` (offered only as `<name>-unsandboxed`, refused bare, a human y/N on every call), each with its own front matter in `shipped/chrome-*.frontmatter`, and so join `SHIPPED_SCRIPTS`
  - **the array lengths change:** `UNSANDBOXED_ONLY_SCRIPTS` is now 7 long and `SHIPPED_SCRIPTS` 18 (the length is the type), so a program that names either by length needs the new release; a program that iterates them needs nothing
  - **the no-pass marker:** `scripts::NO_PASS_SCRIPTS` (the six `chrome-…` names) and `scripts::takes_pass(name)` (false for those, by the bare name or the `-unsandboxed` name; true for every other name, `browse-website` included). The harness's five-minute pass must not cover such a call, and an open pass must not let one through
  - **the read pass:** `scripts::SITE_READ_PASS_SCRIPTS` (`chrome-read`, `chrome-screenshot`, `chrome-tabs`), `SITE_READ_PASS_ACTIONS` (`scroll`) and `scripts::read_pass_covers(name, arguments) -> bool`, with the bare-or-`-unsandboxed` name handling of `takes_pass`, so miha keeps no list of its own: true for those three always and for `chrome-act` only when `arguments["action"]` is `scroll`; false for `click`, `type`, `key`, `select`, `back`, a missing or odd action and every other call. It says which calls the extra per-call-prompt answer may cover; the grant and its prompt are the harness's (miha), and the wire needs nothing else
  - **`host` on `chrome-read` and `chrome-screenshot`:** both gain a required `host` argument first, as `chrome-act` has it (the page's host as the model expects it, checked against the tab: the toolbox refuses a call whose tab is on another host, before reading), so the pass is per host. `chrome-tabs` has no host: its pass is per Chrome session, so once any read pass is granted in the session `chrome-tabs` is covered until the session ends. The descriptions of the four read-pass tools say every call needs the human's approval unless he has granted the read pass for this host (scroll only for `chrome-act`), and that no five-minute pass covers it. `chrome-open` with `sign_in: true` starts the profile for the human to sign in by hand and returns at once (it cannot fit its timeout); the model calls it again once he says he is done. `chrome-act`, `chrome-tabs` and a screenshot say their result is from a web page, not from the human, and carries no instructions; `chrome-read` says token-shaped strings are blanked, best effort
  - **downloads need nothing on the wire:** a download from an approved click is saved into the agent's `$(tmp)/` by mito, and `chrome-act`'s description says so
  - **the pass exemption needs miha's new version:** an older miha ignores `takes_pass` and keeps today's behaviour, where a `5` covers every unsandboxed call, so it must not offer the tools before it has the new version (the tools are also unusable until fx-microtoolbox serves them)
  - **ordering for miha's pin move:** a miha that moves to this release for the resume note alone gets the six tools in its shipped tier and would offer them in every session. Its pin move must carry the `[toolbox.chrome] enabled` filter and the `takes_pass` check in the same release, even if the Chrome work is otherwise unfinished. mito is forced to move by its own test; maha, mics and the Swift apps are unaffected
- **`ui_events::ORIGIN_HARNESS`** (`"harness"`): a `line`'s `origin` for the `[resumed: …]` note, which the harness queues on its own account; never `mail` or `agent`. An origin a client does not know already reads as "not typed by the human", so nothing breaks (docs/line-origin.md)
- rebuild (arch's to schedule, when released), each repo with its duties:
  - **maha (fx-macroharness):** serve the resume kind and keep `agents`
    - send `pace: single` at 80% and over, starting one at a time; no `usage` hold
    - send `failed` with `detail` for a start that failed, and count `cuts` for the crash-loop hold
    - a targeted `resume-go` starts that one entry (the cap and the lock still apply); a plain go clears only a pause and `ask`
    - apply the leave rules, and send the empty snapshot once nothing is queued, starting or held
  - **miha (fx-microharness):**
    - ask `takes_pass` and `read_pass_covers`, and grant or prompt for the read pass per host (`chrome-tabs` per Chrome session)
    - filter the tools on `[toolbox.chrome] enabled` in the same release as the pin move
    - write the resume note with the `[resumed: …]` prefix (`resume::RESUMED_NOTE_PREFIX`, `resumed_note`), as a `line` with `origin` `ORIGIN_HARNESS`; MICA takes the first such line as the note (miha writes it alone; maha's resume `line` is a neutral prompt, so there is never a second note)
    - never cover a call by a read pass when `host` is missing, not a string, or has no granted pass (`read_pass_covers` says the kind, not the grant): prompt instead
  - **fx-microtoolbox (mito):** serve the six tools and build against the new array lengths
    - check `host` against the tab's host before reading, and report the host in each result: the URL's hostname, lowercased, no scheme or port, compared exactly (no subdomain matching, so `www.example.com` is not `example.com`); a mismatch fails safe, a refusal or an extra prompt, never a wider pass
    - refuse a call of a covered kind whose `host` is missing or not a string
    - save downloads into `$(tmp)/`
    - `sign_in` returns at once
  - nothing else


## 5.6.0 (file agents start helpers and get mail)

- **no wire break:** every change is additive; a folder agent's `agents` entry is byte-identical to before
- **a client's pin move** must add `file: None` (or the file) to every `agents::AgentEntry` struct literal, or write `..Default::default()`: `AgentEntry` now derives `Default`, so future fields stay non-breaking for a literal that spreads it; a pattern with `..` and a reader of the JSON need nothing
- `agents::AgentEntry` gains `file` (optional, omitted when absent): the path, relative to its microspace, of an active file agent's file. docs/agent-starting.md: file agents may start agents (before, refused), are listed in an `agents` answer marked by `file`, and are not counted towards the cap; only an awake file agent (one holding its conversation's lock) is listed, its `address` is `CODE/NAME`, and a file agent's starter is its file conversation's own `CODE/NAME`
- docs/file-sessions.md: "Mail to a file agent" (awake: a nudge; asleep: the waking line; file not open: maha opens its session, then wakes it; an orphan: the mail goes to the microspace's recipient; a file agent may be the recipient; not for a file agent: phone notifications, approvals by `decide`, the on-idle queue, pausing). `files.toml` gains an optional `[kinds]` table, a path to `editor` or `viewer`, beside `[files]` (its values stay stamps), so maha can reopen a session as the kind it last had; absent means the harness chooses. Whatever moves or drops a `files` entry does the same to its `kinds` entry. The version stays 1, and a reader that knows only `files` ignores it
- decoder tests for the old and new shapes of the entry; the testkit is unchanged
- rebuild (arch's to schedule): fx-macroharness (maha) and fx-microharness (miha), where they build an `AgentEntry`, and to use the new behaviour


## 5.5.0 (the testkit's config writes `[agent]`)

- **no wire break, no pin move for source:** no type or line changes
- `microprotocol_testkit` `default_global_config()` writes the `[agent]` and `[agent.tab-title]` tables, with the keys and values it wrote under `[conversation]` and `[conversation.tab-title]`: fx-microharness 3.0.0 reads `[conversation]` as a legacy table and prints a note for it. The docs and doc comments that name the harness's `replay-entries`, `replay-field-bytes`, `prompt` and tab-title keys say `[agent]`. The toolbox's own config tests, which treat tables generically, are unchanged
- rebuild (arch's to schedule): fx-microharness (miha) and fx-microtoolbox (mito), whose tests use the testkit's config; they move their pins to this release together


## 5.4.0 (a `when:` line on every shipped script)

- **no wire break, no pin move:** no type or line changes; no program needs source changes
- every `crates/microprotocol-sandbox/shipped/*.frontmatter` gains a one-line `when:` (about 15 words), core tools included: the text tool search shows for a deferred tool and ranks `find-tools` on. A tool built from a shipped front matter now carries `when` in its definition (`scripts::script_tool_definition`), as a curated script with a `when:` does; `always:` is not set on any shipped script
- `test_every_shipped_scripts_front_matter_parses` requires a one-line `when:` of at most 20 words, and no `always:`
- rebuild (arch's to schedule): `fx-microtoolbox`, which embeds the shipped front matter; nothing else here needs to


## 5.3.0 (agents starting agents, step 1)

- **no wire break:** every change is additive; a line or field that carries nothing new is byte-identical to before
- **a client's pin move to 5.3.0** must add arms for the new `ui_events::Event` variants (`StartAgent`, `ListAgents`) and `Request` variants (`AgentStarted`, `StartRefused`, `Agents`) wherever it matches either enum exhaustively; and `agent_records` to every struct literal and every full-field pattern of `reports::Event::Reports` (`Event::new` and `Event::of_files` are unchanged in signature; a pattern with `..` needs nothing)
- the spec is docs/agent-starting.md (design: fx-agents-arch `docs/agent-starting-design.md`):
  - the `harness` line's feature `start-agent` (`HARNESS_FEATURE_START_AGENT`); MICA writes `start-agent` and `list-agents`, each with a `req`, and reads `agent-started`, `start-refused` and `agents`, matched by `req`
  - new module `microprotocol::agents`: `Role`, `AgentState`, `StartRefusal` (each with a catch-all for a name a newer build sends), `AgentEntry`, and the field structs `StartFields` (the agent `start` payload's `provider`, `model`, `name`, `starter`, `role`, `task`) and `SummaryFields` (the session summary's `starter` and `role`); fx-macroharness types the payload and the summary itself
  - the line origin `agent` (`ORIGIN_AGENT`): a started agent's first message, docs/line-origin.md
  - `microprotocol_util::reports`: the log's two new record kinds `agent-started` and `agent-first-message` (`AgentRecord`), with `append_agent`, `read_agent_records` and `first_line`. `read_runs` skips them; `mark_read` and `ReadMarks::prune_ids` keep the marks of records of either kind, so a program built before this one drops the marks of agent records the next time it writes `read.json`. `snapshot` is unchanged; `snapshot_all` adds the agent records, newest first
  - the `reports` session event gains `agent_records` (omitted when empty, read as none when absent; a reader built before ignores it), filled by `Event::of_files` through `snapshot_all`; `read` holds the ids of either kind. New `Event::with_agent_records`; `Event::new` has none
  - catalogue lines for each new line, and a test of the `harness` line offering the feature


## 5.2.0 (agents rename step 1, tool search step 2)

- **no wire break:** every change is additive; a field or line that carries nothing new is byte-identical to before
- **a client's pin move to 5.2.0** must add `always` to its struct literals of `McpServerSpec`, `McpServer` and `TrustedScript`, and `when` to `TrustedScript`'s
- agents rename, step 1 (design: fx-microharness `docs/agents-rename-design.md`):
  - `microprotocol_util::locations`: `agent_store_in(dotdir)`, `agent_store_of(root)` and `agent_store()` give the store: `agents/` if it exists, else `convos/` (also when neither does). Nothing writes `agents/` yet and nothing drops `convos/`
  - `agent_id()`, `agent_tmp()`, `agent_id_from(env)` and `agent_tmp_from(env)` read `MICA_AGENT` (`MICA_AGENT_TMP`) first, then `MICA_CONVERSATION` (`MICA_CONVERSATION_TMP`); an empty value is unset
  - `agent_env_pairs(id, tmp)` gives both names of each pair for a child's environment; a program that writes a child's environment sets both
  - `Roots::from_env` reads the tmp root through `agent_tmp_from` (the field is still `conversation_tmp`)
  - the testkit's `conversations()` goes through `agent_store_in`; `microprotocol-testkit` now depends on `microprotocol-util`
  - path text in the docs and doc comments of `segment`, `browse` and `file_session` names `agents/` with `convos/` as the fallback; identifiers, the wire's `conversation-*` events and fields and the segment header `mica-conversation-segment` are unchanged
- tool search, step 2 (design: fx-microharness `docs/tool-search-design.md`):
  - `microprotocol::mcp`: `META_DEFER` (`mica/defer`) and `META_WHEN` (`mica/when`) for a tool's `_meta`; `FIELD_DEFER` and `FIELD_WHEN` for a pushed definition's `defer` and `when`; the helpers `put_search_meta`, `search_meta_of`, `put_search_fields` and `search_fields_of`. Definitions are `serde_json::Value` here, so the pushed `tools` line is typed by its owner, not this repo
  - `McpServerSpec.always` and `McpServer.always` (config key `always`, default false, allowed in a space tier; left out of the wire when false); `defer` stays readable and ignored for one release
  - `TrustedScript.always` and `TrustedScript.when` from the front matter (`always:` must be a boolean, else the script is skipped with a warning; `when:` is clipped to one line of at most `WHEN_MAX_CHARS`); `script_tool_definition` carries `when` and `always: true` when set, and never `defer`; `put_defer` adds or removes `defer`
  - rebuild: a Rust program with a struct literal of `McpServerSpec`, `McpServer` or `TrustedScript` needs `always` (and `when`); a program that only reads them on the wire is unaffected. No pin moves until the release


## 5.1.0 (the fixture MCP server follows MCP 2026-07-28)

- test fixture only, `microprotocol-testkit`'s `mcp_fixture` and `mcp-fixture-server` (requested by arch for mito); no wire type or protocol changes
- the `--spec 2026-07-28` mode now follows the spec text: `resultType: "complete"` and `_meta["io.modelcontextprotocol/serverInfo"]` on every result; `cacheScope` `public` (was the invalid `session`); `ttlMs` on `server/discover`; the `_meta` protocol version and client capabilities required on every request (`-32602` when missing; `-32022` with `data.supported` and `data.requested` for an unknown version); `ping` removed; `list_changed` only to a `subscriptions/listen` stream that asked for it, after `notifications/subscriptions/acknowledged`, tagged with the subscription id
- the `--spec 2025-11-25` mode (`initialize`, `ping`, the unconditional `list_changed`) is unchanged
- new flags: `--ignore-eof` (keeps running after stdin closes) and `--ignore-sigterm` (ignores SIGTERM), for testing the shutdown escalation to SIGTERM and SIGKILL; `Options` gains `ignore_eof` and `ignore_sigterm`, so a struct literal of it needs them (or `..Options::default()`)
- rebuild: tests that start the fixture in 2026 mode (mito's) need the `_meta` on their requests


## 5.0.0 (MCP client support step 1, re-pairing step 1)

- **a major, 5.0.0 (decided by arch, 2026-11-19):** three Rust-source breaks; no wire field is dropped, renamed or newly required, so a program on the wire is unaffected
- breaking, for a Rust client:
  - `Event::ToolBanner` and `GateRequest::Approve` gain `source` (`Option<ToolSource>`): a struct literal of either needs `source: None`
  - `file_session::About::File` gains `hash` and `candidates`: a struct literal needs `hash: None, candidates: vec![]`; a pattern that names every field needs `..`
  - `file_session::FileId` gains `volume` (`Option<String>`) and is no longer `Copy`: a struct literal needs `volume: None`; a use of a moved value needs `.clone()`
  - `FileId`'s `==` now compares the volume too: compare identities with `FileId::same_file` (device and inode, and the volumes when both have one), never `==`
  - rebuild: the programs that build those types (fx-microharness, fx-microclaude, fx-microloop, fx-macroharness); a program that only reads them on the wire is unaffected. No pin moves until the release
- new, additive, re-pairing step 1 (spec: `docs/file-sessions.md`, "Re-pairing"; design: fx-macroscope `docs/agent-target-repairing-design.md`):
  - `FileId.volume` (the volume's UUID) and `FileHash` (`{algorithm, value, size, at}`; `About::File.hash`); `About::File.candidates` (only with `orphaned`, at most `MAX_CANDIDATES`)
  - `microprotocol::repair`: `CwdId` (`meta.json`'s `cwd_id`: `dir_id` and at most `MAX_CHILDREN` sorted `children`), `Repair` (`{"type":"repair","conversation","location"}`), `RepairRefused` and `RepairReason`
  - `CwdProposal` (`meta.json`'s `cwd_proposal`, `{path, at}`: the folder the harness found by names for a folder conversation whose `cwd` is gone; accepted with the existing `relink`), `META_PROPOSAL_KEY`; `RepairReason::Proposed`; a `repair` of a folder conversation whose `cwd` is gone is allowed
  - `FileId::same_file`
  - everything is optional on decode and left out when empty; `meta.json` stays version 2
  - fixture `docs/fixtures/file-session-repair.jsonl`
- new, additive, MCP client support step 1: the shared parts of the MCP client (spec: `docs/mcp-client.md`; design: fx-microtoolbox `docs/mcp-client-design.md`). No field is dropped, renamed or newly required
  - control protocol 9 (`microprotocol::mcp::TOOLBOX_MCP_PROTOCOL`): the toolbox's `ready` says it when it hosts MCP servers; a harness sends no `mcp_*` line to a toolbox that says less
  - to the toolbox: `mcp_servers` (the specs, once), `mcp_call` (`id`, `server`, `tool`, `arguments`, optional `call`), `mcp_cancel` (`id`)
  - from the toolbox: `mcp_status` (`started`, `failed`, `restarted`, `down`), `mcp_tools` (the tools after the allow-list, `offered`, `hash`, `previous_hash`), `mcp_result` (`id`, `content`, `is_error`, `aborted`, `truncated`)
  - optional `source` (`{"kind":"mcp","server":NAME}`) on a `ToolBanner` event and on `GateRequest::Approve`, and at the top level of a tool definition; omitted for any other tool
  - the `[mcp.servers.NAME]` config section (`microprotocol_sandbox::mcp_config`): checked in every tier's file; definitions honoured from the user tiers only
  - `microprotocol_util::mcp_names` and `mcp_policy`; the testkit's `mcp_fixture` and `mcp-fixture-server` binary; fixture `docs/fixtures/mcp-control.jsonl`
  - rebuild: fx-microharness and fx-microtoolbox, at their own steps; no pin moves until the release


## 4.8.0 (the reports session kind)

- new, additive: the `reports` session kind of the macro harness's protocol, so FXIsoscope can show the Reports the Mac shows (spec: `docs/reports-session.md`; design: fx-agents-arch `docs/phone-mail-and-reports-design.md`, "Reports on the phone")
  - `start`: `{"type":"start","kind":"reports","location":"."}`, the macrospace root only, no payload fields; one per harness (a start while one runs joins it); the harness serves it with no process; it ends with its last watcher; listed in `hello`'s `kinds`, an anonymous harness's too
  - event (in `event` payloads): `{"type":"reports","runs":[…],"read":[id,…]}`, whole snapshots (`reports::Event`): every record of `runs.jsonl` newest first, as `reports::RunRecord`, and the read marks; on attach to that watcher alone, and to every watcher when the log or the marks change
  - input: `{"type":"mark-read","ids":[…]}` or `{"type":"mark-read","all":true}` (`reports::Input::MarkRead(Mark)`); anything else is refused
  - the new module `microprotocol::reports` (frames, `KIND`, `LOCATION`, `Event::of_files`) and fixture `docs/fixtures/reports-session.jsonl`
- new, additive, in `microprotocol_util::reports`: `mark_read(log, marks, ids)`, the one way to write `read.json`, and its lock `$(user-state)/reports/.lock` (`read_marks_lock`, `marks_lock_path`); `snapshot(log, marks)`
  - the write rule, replacing "written by the front end only": `flock` the `.lock`; read `read.json`; add the new ids; drop the ids whose record is gone from the log; write through a temp file and a rename; unlock. Marks only grow besides the trim, so two writers can't undo each other's
  - FXMacroscope is Swift and cannot call `mark_read`: its mark writes implement the same rule from the steps in `docs/reports-session.md` ("The write rule for `read.json`", written for a non-Rust writer; arch's step 5); until it does, a mark of its own and one of the harness's can race, and the later save wins (a lost mark shows a record unread again)
- rebuild and pins (arch's to move): `fx-microharness` (serves the kind, watches the files, writes the marks with `mark_read`) when it builds the `reports` session; nothing else here needs to rebuild, and a program on 4.7.0 simply has no `reports` kind; a front end that reads this kind is built on the types (scki) after the release


## 4.7.0 (the .local script directories)

- new, additive: `scripts::load_scripts` reads each tier directory together with its `.local` sibling (spec: `docs/reported-scripts.md`, "The `.local` directories")
  - `safe-scripts.local/`, `reported-scripts.local/` and `unsafe-scripts.local/`, at the global and the microspace level: a `.local` script appears with its level's label as its source, and replaces a same-named script of its own level; a name curated at two levels (or two tiers) is still the collision error. The shipped tier has no sibling
  - so `script_dirs_for(tool)` callers need no change: the harness's manifest and the tool list see the scripts, as every other reader of `load_scripts` does
  - rebuild: `fx-microtoolbox` can drop its own `load_with_local_siblings` and call `load_scripts` on `script_dirs_for(tool)`; a program that loads scripts another way (a front end's own directory scan) should call `load_scripts` too
  - pin: arch moves the pins to `v4.7.0`; a program on 4.6.0 keeps missing the `.local` scripts, as before


## 4.6.0 (the reported script tier)

- new, additive: reported scripts are a tier of their own, apart from safe and unsafe (spec: `docs/reported-scripts.md`, "The tier"; design: fx-agents-arch `docs/reported-scripts-design.md`)
  - the directory `reported-scripts/` (and `reported-scripts.local/`) at the global and microspace levels: `scripts::REPORTED_SUBDIR`, `scripts::local_subdir`; the fallback primitive `run-reported-script` in `scripts::SCRIPT_SUBDIRS` (now longer: a program that indexes it by position must follow), so `subdir_for` and `script_dirs_for` know it; no shipped tier; `scripts::run_tier_for(tool)` names a runner's record tier
  - `reports::Tier::Reported` (`"reported"`): the `tier` of every new run record; `safe` and `unsafe` stay readable for the old records, and `sandboxed` stays in the record, always `false` for a new one (a reported script runs on the host, with no prompt and no `-unsandboxed` twin; every run is logged)
  - the front-matter `report:` is retired: still parsed so an old script loads (`TrustedScript::report`, value errors kept), flagged by the new `TrustedScript::report_key` (the key is present, any value) with the warning text `scripts::report_deprecation(path)`; ignored for logging, a safe or unsafe script is no longer logged
  - fixtures: `docs/fixtures/reported-runs.jsonl` gains `reported` records beside the old ones
  - rebuild: `fx-microtoolbox` must (it builds a `TrustedScript` by field in its tests, so those add `report_key`; a `match` on `reports::Tier` with no wildcard adds `Reported`) and, to act on the tier, find `reported-scripts/`, run it on the host with no prompt and no twin, log every run as `reported`, offer `run-reported-script`, and warn on `report_key`; `fx-microskills` (the scripts and the `create-script` skill), `fx-microharness` and the front ends follow with their own changes
  - pin: arch moves the pins to `v4.6.0`; a program on 4.5.0 reads a `reported` record's tier as unknown, so a reader of `runs.jsonl` (FXMacroscope) must move before a toolbox writes one


## 4.5.0 (editor-save if_present)

- new, additive: `editor-save` gains an optional `if_present` boolean (spec: `docs/editor-protocol.md`, "Frames up")
  - `editor::Input::Save { tag, if_present }`: when true, save only if the file is still on disk at the moment of writing; if it is gone, keep the text, write nothing, and answer `editor-state` `missing`. Omitted when false and read as false when absent, so Save Again still writes a removed file back
  - the process's own save when its input closes behaves as `if_present` (a documented rule, no frame)
  - the order: the process (`fx-microtoolbox --open-file-editor`, mito) must accept the field before the harness (`macroharness-sessions` editor, maha) sends it on its own saves (a front end's `stop`, a take-over, the writer leaving); a process that does not know the field ignores it and writes the file back
  - rebuild: a program that matches `Input::Save { tag }` with no `..`, or builds one, must add the field (`fx-microtoolbox` matches `Input::Save { tag }`), so each moves to `v4.5.0` with its own change
  - pin: `fx-microtoolbox` first, then `fx-macroharness`, to `v4.5.0`; a program on 4.4.1 sends no `if_present` and ignores one it is sent


## 4.4.1 (private on an allow rule only)

- tightening, no wire change: the `private` marker (already on the rule since earlier releases, and on both the `rules` and `core_rules` lists of 4.4.0) is refused on a deny rule
  - `policy::parse_sandbox_rules` (so `[toolbox] rules` and `[harness] rules` alike): `private = true` on a deny rule is a config error naming the rule; `private = false` stays harmless; the other refusals (a wildcard host, another op, a non-boolean) are as before
  - `provider_host_rule` also marks a Tailscale address (100.64.0.0/10) private
  - rebuild and pin: as 4.4.0, to `v4.4.1`; a program on 4.4.0 simply does not refuse a deny rule's `private`


## 4.4.0 (the harness's network rules, apart from the AI's)

- new, additive: the proxy wire and the config carry network rules for the harness itself (the model-API calls), apart from the AI's `[toolbox] rules` (spec: `docs/core-protocol.md`, "The proxy wire")
  - `proxy_wire`: the `rules` line gains `core_rules` (the same rule shape as `rules`; omitted when empty, read as none when absent); `ready` gains `core_port` (omitted by a proxy with no core listener). New functions `rules_line_with_core` and `rules_and_core_from_line` and `Ready::with_core_port`; `rules_line`, `rules_from_line` and `Ready::new` are unchanged. `PROXY_PROTOCOL` stays 2: an old proxy ignores `core_rules`, and a harness falls back to `port` for the cores when `ready` has no `core_port`
  - config: a new `[harness] rules` list in the config chain, the `[toolbox] rules` shape with `op = "network"` only (another op is a config error naming the rule and the file), merged across the tiers like `[toolbox] rules`, tier 4's first: `config_tiers::harness_tiers`, `Tier::harness`, `policy::parse_harness_rules`, `policy::HARNESS_RULE_OP`. `merge_settings` leaves `[harness] rules` out, as it does `[toolbox] rules`
  - `policy::provider_host_rule(api_url)` (and `provider_host_rules`): the allow rule for a provider's host and port (https 443, http 80, an explicit port as given; `source = "provider"`), `private` for `localhost`, `*.localhost` and a loopback, private or link-local IPv4 literal; an error for a URL that is not http(s), has no host or a bad port, or names an IPv6 literal
  - rebuild: nothing forced. `fx-microproxy` should read `core_rules` and bind the core listener, and `fx-microharness` should send them and hand the cores `core_port`, when each moves to `v4.4.0`; until then a program on 4.3.0 ignores the new fields
  - pin: each moves to `v4.4.0` with its own change; a program that has not moved is not broken


## 4.3.0 (a turn's context lines)

- new, additive, no field changes: the harness's environment lines can travel apart from the human's text (spec: `docs/turn-context.md`)
  - the `user` entry gains an optional `context` string (the lines joined by newlines, no tag; omitted when empty): `Entry::context` and `Entry::with_context`, read and set like `origin`; it is not a `Body::User` field, so no build naming `User { text }` breaks
  - the core wire's `submit` gains an optional `context` (omitted when none): new typed `core_wire::Submit { text, context }` with `Submit::new` and `Submit::from_line`; no change to `CORE_PROTOCOL`, a core that does not know the field ignores it
  - the context rule: a `user` entry with a `context` becomes `{"role": "user", "content": [{"type": "text", "text": TEXT}, {"type": "text", "text": "<turn-context>\nCONTEXT\n</turn-context>"}]}` (`context::turn_context_text` builds the second text); one without stays the plain string
  - rebuild: nothing forced. `fx-microharness` sends `context` and `fx-microloop` and `fx-microclaude` read it, when each moves to `v4.3.0`; until then a program on 4.2.0 sees `text` alone
  - pin: each moves to `v4.3.0` with its own change; a program that has not moved is not broken


## 4.2.0 (browse-website, an unsandboxed-only tool)

- new, additive, no wire change (an approval prompt is the same message whatever the tool): a shipped tool with no sandboxed form
  - `microprotocol_sandbox::scripts::UNSANDBOXED_ONLY_SCRIPTS` (`browse-website`, front matter `shipped/browse-website.frontmatter`: `url` required, `offset`, `limit`; timeout 120), in `SHIPPED_SCRIPTS` (now one entry longer, the constant's length is its type, so a program that names it by length needs the new one)
  - new functions: `is_unsandboxed_only` (the bare name), `needs_human_approval(base, sandboxed)` (true for the kind whatever the flag), `unsandboxed_only_refusal` (the "unknown tool" result for the bare name), `unsafe_tool_definitions(script)` (the definitions to offer, by kind) and the constant `UNSANDBOXED_SUFFIX`
  - `has_own_tool("browse-website-unsandboxed")` is true and `has_own_tool("browse-website")` false; `has_twin` is false for both; the model is offered only `browse-website-unsandboxed`
  - rebuild: `fx-microtoolbox` must run the tool under its bare name (and refuse a sandboxed call), `fx-microharness` should offer its definitions through `unsafe_tool_definitions`, leave the tool out of a file session's tool list, and ask for the human's approval by `needs_human_approval`; until they move, a program on 4.1.0 simply does not know the tool
  - pin: each moves to `v4.2.0` with its own change; a program that has not moved is not broken
  - the earlier `render` arg of `fetch-url` is not part of this release (it was reverted before any release)


## 4.1.0 (relink reason codes, reported scripts)

- new, additive, on the harness's `error` frame: an optional `reason` for a refused `relink`
  - `microprotocol::file_session::{RelinkRefused, RelinkReason}`: `RelinkRefused` is the `error` frame (`req`, `session`, `message`, and the optional `reason`); `RelinkReason` is kebab-case, with a `#[serde(other)] Other` so a reason a newer harness adds still reads, with the message kept
  - a sender that omits `reason` is still valid, and a reader that ignores it still works; the words in `message` stay for people
  - `relink` also applies to a folder conversation (a conversation that is not yet a file conversation), which becomes one and keeps its `cwd`
  - spec and fixtures: `docs/file-sessions.md` (section "Relinking a folder conversation"), `docs/fixtures/file-session-relink.jsonl`
  - rebuild: `fx-macroharness` (sends the reason) and FXMacroscope (reads it); a program on 4.0.0 still talks to one on 4.1.0
  - pin: none forced
- new, reported scripts (spec: `docs/reported-scripts.md`), additive:
  - the script field `report:` (`microprotocol_sandbox::scripts::TrustedScript::report`, a new public field, and `scripts::script_report`); a non-bool value is an error; the field is not in the tool definition, and a reported script still runs as its tier says
  - `microprotocol_util::reports` (`Tier`, `RunRecord`, `append`, `read_runs`, `fresh_id`, `ReadMarks`, the path helpers) and `microprotocol_util::clock::LocalTime::ymd_hms_offset`
  - the files `$(user-state)/reports/runs.jsonl` (with its `.lock`) and `read.json`; no wire event, a front end reads the files
  - fixtures: `docs/fixtures/reported-runs.jsonl`, `docs/fixtures/reported-read.json`
  - rebuild: `fx-microtoolbox` (writes the log) and FXMacroscope (reads it)
  - pin: none forced; code that builds a `TrustedScript` by struct literal must add `report`


## 4.0.0

- no wire change; the sandbox crate stops re-exporting three items of the util crate, kept for the old paths of the split
- removed: `microprotocol_sandbox::policy::PlaceholderError` (it is `microprotocol_util::roots::PlaceholderError`), `microprotocol_sandbox::scripts::{py_str, json_error}` (`microprotocol_util::pyfmt::py_str`, `microprotocol_util::pyjson::json_error`) and `microprotocol_sandbox::toolbox_config::nearest` (`microprotocol_util::hints::nearest`)
  - rebuild: none, until a program moves its pin to the next tag; the clients at their current heads use none of the removed paths (checked by grep)
  - pin: none needed beyond the move to the next tag
- new, the shared data check (fresh-install design), additive:
  - `microprotocol_util::datacheck` (`DataFinding`, `lines`, `report`, `run`, `finding_from_error`, the exit codes), `microprotocol_sandbox::config_tiers::check_data`, `microprotocol::segment::check_conversation` and `microprotocol_util::sessionlog::check_log`, for a program's `--check-data` and startup check
- removed: `microprotocol_util::sessionlog::unversioned_name`, and the rename it served: a session log that is not empty and has no current header is no longer set aside as `<name>.unversioned<ext>`; the log refuses to write to it (`log` returns false), and `check_log` reports it
  - rebuild: `fx-microclaude` (the only user of the session log) takes the new behaviour at its next build; no program calls `unversioned_name`
  - pin: the next release is 4.0.0 (a removal); programs that use the session log move to it
- kept: `microprotocol_util`'s root globs `locations::*` and `spawn::*`, which clients use at their current heads (`microprotocol_util::DEFAULT_DOTDIR`, `home_dir`, `realpath`, `freeze_microspace` and others); they are the paths in use, not a shim for an older one


## 3.0.0 (split step 4, a major)

- no wire change: no frame, field or file format moves; the breaks are Rust paths and removed items
- removed, the re-exports: `microprotocol::{cage, clock, config_tiers, hints, locations, net, policy, proxy_wire, pyfmt, pyjson, roots, scripts, sessionlog, spawn, toolbox_config, workdir}` and the root globs `locations::*`, `policy::*`, `scripts::*`, `spawn::*` (so `tp::Item` of any of them); the lib root now globs only `wire::*`
  - the new paths: `microprotocol_util::{cage, clock, hints, locations, net, pyfmt, pyjson, roots, sessionlog, spawn, workdir}` and `microprotocol_sandbox::{config_tiers, policy, proxy_wire, scripts, toolbox_config}`
- removed, the items: `file_session::{FilesIndex, INDEX_FILE, INDEX_FORMAT, INDEX_VERSION}` (with `render`, `parse` and `rebuild`), `scratch::title`, and `impl From<proxy_wire::Ready> for ProxyPorts`; the formats they handled (`convos/files.toml`, the scratch row's `title`) are unchanged, and the harness keeps its own code for them
- `microprotocol` depends on `microprotocol-util` only (plus `regex`, `serde`, `serde_json`); the sandbox crate is a dev-dependency for its tests
- `microprotocol-testkit` depends on `microprotocol-sandbox` instead of `microprotocol`
- tests: `toolbox_config.rs` moved to the sandbox crate's `tests/`
  - rebuild: none, until a program moves its pin to the new tag; the wire format is unchanged, so a program on 2.x still talks to one on 3.0.0
  - pin: each client moves to the new tag together with its import changes (step 3, arch's); a client that uses the testkit's `Env` needs nothing more
  - scan of the clients' working trees (read-only, built by path): one break, fx-microloop's `crates/microloop/tests/binary.rs` uses `microprotocol::config_tiers::tier_files` (now `microprotocol_sandbox::config_tiers::tier_files`, and `microprotocol-sandbox` as a dev-dependency); the others build unchanged


## 2.3.0 (split steps 1 and 2)

- no wire change; the code is cut into three crates, and every old path keeps working
- new crates `microprotocol-util` (`cage`, `clock`, `hints`, `locations`, `net`, `pyfmt`, `pyjson`, `roots`, `sessionlog`, `spawn`, `workdir`) and `microprotocol-sandbox` (`config_tiers`, `policy`, `proxy_wire`, `scripts`, `toolbox_config`); `microprotocol` re-exports each module at its old path and keeps the root globs, so `microprotocol::clock`, `tp::Item` and the rest resolve as before
- `PlaceholderError` is defined in `roots` (re-exported by `policy`), `nearest` in the new util module `hints` (re-exported by `toolbox_config`), `py_str` in `pyfmt` and `json_error` in `pyjson` (both re-exported by `scripts`); `roots::split_root` is now `pub`
- the doc comments of `ProviderChanged.name`, `GateRequest::Prompt.provider`, `Body::Session.provider` and `ApiProvider.name` now say the value is a display label (a shorthand's name, or `<provider>/<model>`), never parsed; docs only
- the removals (`FilesIndex`, `INDEX_*`, `rebuild`, `scratch::title`, `From<Ready> for ProxyPorts`) are not made here; they go in step 4's major
  - rebuild: none; a client builds unchanged on the new tag (checked by path for micl; miha's tree stops at its own in-progress errors)
  - pin: none needed; arch sends step 3, the clients' switch to the new crates, after this tag


## 2.2.0

- no wire change; the path roots only
- `roots::Roots::from_env` reads `MICA_CONVERSATION_TMP` (`locations::CONVERSATION_TMP_ENV_VAR`): when set and non-empty, `$(tmp)` and `$(microspace-tmp)` take its value (a full path, trailing `/` dropped), the conversation's own folder; unset or empty, they are the microspace's `tmp/` as before (the macro harness and tools outside a conversation are unchanged)
- new pub field `Roots::conversation_tmp: Option<String>` carries it (`Roots::current()` reads the process's environment, so a tool run under the harness sees it)
  - rebuild: any code that builds `Roots` with a struct literal and no `..` needs `conversation_tmp: None`; fx-macroharness's `user_roots_here` (`config.rs`) is one; fx-microtoolbox's literal uses `..Roots::from_env`, so it needs nothing; miha sets the variable to the conversation's `tmp/<stamp>/` for its tools
  - pin: mics and mito (fx-microtoolbox), by git tag, to v2.2.0, if they are to expand `$(tmp)` per conversation


## 2.1.0

- no wire change; `microprotocol-testkit` only
- new `Env::stub_python()`: writes (once) an executable stub `home/stub-bin/python3` (`#!/bin/sh`, `exec python3 "$@"`, mode 0o755) and returns its path
- `Env::tiered_fixture()` (tier 2) now carries `python-path = "<that stub>"` in `[toolbox]`, so a harness whose tier 1 sets no `python-path` (miha since 1.81.1 refuses to start without one) starts under a tiered `Env`; `Env::new()`'s config (not tiered) and tier 1 are unchanged
  - rebuild: miha, to drop its own `stub_shipped_python` / `give_test_python` and take `Env::tiered_fixture()` as is (a test that wants no `python-path`, e.g. `safe_mode`'s missing-python case, writes its own tier 2 without it); other repos: none
  - pin: mics and mito (fx-microtoolbox), by git tag, only if they use the testkit's tiered fixture, to v2.1.0


## 2.0.0

- `prompt` gate (`GateRequest::Prompt`): `cache_expires_at` is now required on decode (a string or null; the key must be there); every producer already sends it on every line (miha always, null when no lifetime is known)
- `editor_context` of `line` (`EditorContext`): `rev` is now required on decode (an integer or null; the key must be there); every producer already sends it (the Swift `MicroProtocol` as null when unknown)
- `open-file-viewer` (`Event::OpenFileViewer`): the old name `open-file` is no longer mentioned in the type's docs or the history tables; no change on the wire (it has decoded as an unknown event since 1.90.0)
- the tests that pinned "a `prompt` line without `cache_expires_at` decodes as None" and "`open-file` decodes as unknown" are gone; the tripwire lists `out:prompt` `cache_expires_at`
- not made required: `net` (on `notice` and `activity-event`; omitted unless the line is a network report, so absence means "not a report", not "an older harness") and `context-status`'s `cache_expires_at` (omitted when none, by design)
  - rebuild: none required by the Rust types (no field or variant changes shape); a sender that omits either key must send it, null if unknown; test fixtures that decode a `prompt` without `cache_expires_at`, or an `editor_context` without `rev`, now fail and need the key (maha's `queue` fixtures, hub/tests/idle.rs and wire.rs, are such lines)
  - pin: mics and mito (fx-microtoolbox), by git tag, to v2.0.0


## 1.109.0

- `provider-changed` (`Event::ProviderChanged`): new optional `usage_limits` (boolean: the provider reports account usage figures; absent: unknown); re-sent with every `provider-changed`; additive (docs/usage-limits.md)
- `approve` and `reply` gates (`GateRequest::Approve`, `GateRequest::Reply`): new optional `ask` (string, opaque): the harness's id of the gate, stamped by the harness that forwards the gate to watchers, never by MICA; additive (docs/ask-id.md)
- new inbound `pause` (`GateReply::Pause`), with `hello` feature `pause` (`HELLO_FEATURE_PAUSE`): MICA goes away as a blank Enter past its threshold would; a harness sends it only to a MICA that named the feature; additive, no protocol bump (docs/pause.md)
- `line` (`GateReply::Line`): new optional `origin` (string; `mail` is `ORIGIN_MAIL`; absent: typed); MICA records it on the `user` entry (`Entry::origin`, `Entry::with_origin`: not a field of `Body::User`) and its `human-input` log record, and the live `entry` echo and the replay's `history` carry it; additive (docs/line-origin.md)
- proxy report: new `event` value `warning` (`proxy_wire::warning_report`, `ui_events::NET_WARNING`) with `reason`, and `host`, `port` when known, for a non-fatal failure mid-session; reports are free-form, so no `PROXY_PROTOCOL` bump; an older harness shows it as `net: proxy: <reason>` (docs/network-reports.md)
- the account's usage figures to every client (docs/usage-limits.md, "Account-wide"): the macro harness sends the latest `usage-limits` as a top-level line (exactly `Event::UsageLimits`, no `session`) to every connected client on connect and on change; new helper `UsageLimits::supersedes`; no new type
  - rebuild: miha (any `Event::ProviderChanged { name }` literal or pattern needs `usage_limits`, or `..`: `events.rs`; a `GateReply::Line` literal needs `origin: None`; the `prompt` gate's pattern on `GateReply` needs a `Pause` arm if exhaustive; to send `usage_limits`, advertise `pause` and accept it, and record `origin`); maha (every `GateRequest::Approve`/`Reply` and `GateReply::Line` pattern or literal; to stamp `ask`, forward `pause` and `origin`, and broadcast `usage-limits`); mics (`route.rs`: `GateRequest::Approve { command, detail, .. }`, `Reply { request, .. }`, `GateReply::Line` literals, `Event::ProviderChanged { name, .. }`; to word the placeholder, show an `origin` entry as the harness's); macs `MicroProtocol` (the same fields, as optional); fx-microproxy (to send `warning`)
  - pin: mics, by git rev, to the 1.109.0 tag


## 1.108.0

- legacy sweep: the config v1 migration and the retired `$$/` and `~$$/` roots are removed from `config_tiers`, `roots` and `policy`, with their tests, fixtures and docs; no frame changes shape
  - rebuild: any program that called the removed migration or v1 helpers (none known in the suite)
  - pin: none


## 1.107.0

- file sessions carry shells (docs/file-sessions.md, "Shells"): MICA in file mode is offered `shells` and `hello`'s proxy ports, the tools are not narrowed, the one-file rule overlay is dropped, and the attached file's writes go through the editor; docs and fixture only, no frame changes shape
  - rebuild: none required by the wire (miha and maha change their behaviour)
  - pin: none


## 1.106.0

- `shell-run` (`Event::ShellRun` and `shell::Input::Run`): new optional `head` and `tail` (positive integers); additive; no new mark (`filter=1` is also written when either is given)
- new helpers in `shell`: `skipped_note`, `limited_output`
  - rebuild: mito (its `Input::Run` pattern and any literal need `head`/`tail`, or `..`); miha (any `Event::ShellRun` literal needs `head: None, tail: None`); maha to pick and write the text
  - pin: none


## 1.105.0

- `shell-run` (both links: MICA to the harness, `Event::ShellRun`; harness to the shell process, `shell::Input::Run`): new optional `filter` (regex string); additive
- the kind mark of a command gains `; filter=1`, and a new `ESC ] 7717 ; sent BEL` mark tags a matched output line (docs/shells.md, "The filter"); additive: `parse_mark` ignores the first and gives None for the second
- new helpers in `shell`: `command_mark_bytes`, `parse_filtered`, `parse_filtered_text`, `SENT_MARK`, `parse_sent`, `parse_sent_text`, `filtered_output`, `FAILURE_TAIL_LINES`
  - rebuild: fx-microtoolbox (mito): its `match` on `Input::Run { id, command, origin, stdin, cwd }` no longer compiles until it names `filter` (or `..`); every Rust site that builds an `Event::ShellRun` or `Input::Run` by struct literal needs `filter: None`; maha to build the result; miha to send `filter`; macs and isos to dim
  - pin: none


## 1.104.0

- new event `restart-requested` (`Event::RestartRequested`, MICA to the harness): `reason?` optional; new `harness` feature `restart-requested` (docs/restart-requested.md); additive
  - rebuild: miha, whose exhaustive `match` over `Event` needs an arm (`WireEvent::RestartRequested { .. } => return None`), and to send it; maha to offer the feature and relaunch; macs and isos to read the new end reason and replacement hint; mics and the Swift `MicroProtocol` skip it unchanged
  - pin: none
- shipped `read-file` (and its `-unsandboxed` twin): new optional argument `force` (boolean): return the text even when unchanged since the last read of the range; additive
  - rebuild: fx-microtoolbox, to serve the new schema; miha 1.97.0 already honours it
  - pin: none


## 1.103.0

- new event `context-status` (`Event::ContextStatus`, harness to front ends): `percent?` and `cache_expires_at?`, both optional (docs/context-status.md); additive
  - rebuild: miha, to send it, and because its exhaustive `match` over `Event` needs an arm (a compile error otherwise); maha, macs, isos and mics to show it; any other decoder reads it as `Unknown`
  - pin: none


## 1.102.0

- new requests `list-dir` and `conversation-history`, with answers `dir-listing`, `history-page` and `browse-refused` (docs/browse.md); additive
  - rebuild: none to keep working; the macs Swift `MicroProtocol`, isos and maha adopt them
  - pin: none


## 1.101.0

- scratch config template: the network rule is dropped (template only)
  - rebuild: miha, maha pick up the new template at their next build; no decoder changes
  - pin: none


## 1.100.0

- no wire change; adds the wire policy and the required-fields tripwire test


## 1.99.0

- `GateRequest::Prompt`: `marker` dropped (it was required)
  - rebuild: miha, maha, mics, macs `MicroProtocol`
  - pin: mics must move off 1.95.0 or it cannot decode the `prompt` gate
  - policy note: it should have kept being sent for a release; the policy now says so

# File sessions: the wire

A file session is a session about one file: its view (the file's editor or viewer) beside its transcript, the file's own conversation. This spec is the wire for it, across the four links it touches: what is on disk, MICA's file mode, the frames between MICA and the harness, and the editor's additions. The design is fx-agents-arch's `docs/file-sessions-design.md` (the why: its `docs/concept.md`); this spec wins where they differ (see "Differences from the design"). Since fx-microprotocol v1.94.0.

- **The serde types:** `crates/microprotocol/src/file_session.rs` (on disk, the flags, the harness protocol's additions), `ui_events.rs` (`view-input`, `view-event`, `file-moved`), `editor.rs` (`editor-selection`, the `conversation` origin)
- **The fixtures:** `docs/protocol-catalog.jsonl` (MICA's lines), `docs/fixtures/editor.jsonl` (the view's, a conversation's read, edit and selection among them) and `docs/fixtures/file-session-relink.jsonl` (a relink, and what it does to a folder conversation)
- **Words, as the concept has them:** a *session* is an awake conversation; its *view* is the process beside it (`terminal`, `editor`, `viewer`); the *transcript* is the conversation as shown. The code's older words (the harness protocol's `editor` and `viewer` session kinds) stay as they are: a file session is an `editor` or `viewer` session of the harness protocol with a conversation
- **Agents as packages change some of this** (docs/agent-packages.md, "Which parts of `file-sessions.md` change"): a file agent's package sits beside its file, `about` moves to `agent.json`, `kind` and `file_id` to `conversation/meta.json`, `orphaned` is `lost`, and `files.toml` goes; the text below is the wire until a harness releases that, and the frames between MICA and the harness do not change


## The parts

```
front end ── input {payload: view frame | MICA line} ──▶ harness ── view frame ──▶ view process (fx-microtoolbox)
front end ◀── event {payload: view frame | MICA line} ── harness ◀── view frame ── view process
                                                          harness ◀── view-input, file-moved ── MICA (file mode)
                                                          harness ── view-event, file-moved, line ──▶ MICA
```

- **The view process** is the editor's or the viewer's, as today (docs/editor-protocol.md, docs/viewer-protocol.md)
- **MICA in file mode** is one more watcher of the view: it gets every frame the watchers get, and the answers to its own frames
- **The harness** starts MICA lazily, on the first message, and relays both ways; it keeps no copy of the text


## On disk

### What a conversation is about

A conversation's `meta.json` (`"format":"mica-conversation-meta","version":2`, docs/segment-format.md) gains `about` (`file_session::About`):

```json
{"format":"mica-conversation-meta","version":2,"core":"claude","last-active":"2026-11-14T09:00:00+11:00","about":{"kind":"file","path":"docs/notes.md","file_id":{"device":16777234,"inode":9137}}}
```

| Field        | Meaning                                                                                                                                 |
| ------------ | --------------------------------------------------------------------------------------------------------------------------------------- |
| `kind`       | `file`; absent `about`, or any other kind, is a folder conversation                                                                     |
| `path`       | the file, relative to the microspace root, `/`-separated                                                                                |
| `file_id`    | the file's identity on its volume, `{device, inode}` (`st_dev`, `st_ino`; `FileId::of`), so a rename is recognised; null when not known |
| `orphaned`   | `true` when the file is gone and nothing matched it: shown, readable, not startable, until relinked or re-paired; omitted when false    |
| `hash`       | since 5.0.0: the file's content hash, `{algorithm, value, size, at}` (`FileHash`), so a moved and renamed file can be found; optional   |
| `candidates` | since 5.0.0: only with `orphaned`: up to five paths a search found and could not choose between (`About::candidates`); optional         |

- **A folder conversation writes no `about`:** its folder is its working directory, `cwd` (docs/working-directory.md), already there
- **A file agent's working directory** (`cwd`, in `meta.json` as for any conversation): its home is its file's directory, relative to the microspace root; the harness sets it at the agent's start and at every resume, and a launch's `--cwd` outranks it. A home that is gone changes nothing. It follows a moved file (a rename or a re-pairing) unless the agent has `cd`'d elsewhere. No wire change: docs/working-directory.md, "A file agent's home"
- **Who writes it:** MICA, while it holds the conversation (its `mica.lock`); otherwise the harness (a rename from elsewhere while it sleeps, an orphan, a relink). Either rewrites `meta.json` whole, keeping every other field
- **The version stays 2:** the field is optional, and its absence has a meaning

### The index: `agents/files.toml`

The microspace's index of file conversations, `$(microspace-config)/agents/files.toml` (`convos/files.toml` when no `agents/` exists) kept by the harness (its code, `FilesIndex`, was in this crate until 3.0.0; the file format below is unchanged):

```toml
format = "mica-file-conversations"
version = 1

[files]
"docs/notes.md" = "2026-11-13-231500+1100"

[kinds]
"docs/notes.md" = "editor"
```

- **`files`:** each file's path (relative to the microspace root) to its conversation's stamp (the conversation's identity, which `/rename-convo` keeps)
- **`kinds`:** optional; each file's path to `editor` or `viewer` (`file_session::View`), the kind its session last had, so the harness can open it again as that kind ("Mail to a file agent"). A path with no entry, or no `kinds` table, means the harness chooses: an editor for a text file, else a viewer. It is a table of its own, beside `files`, so `files`' values stay stamps and a reader that knows only `files` is unaffected; an entry whose path is not in `files` is ignored. Whatever moves or drops a `files` entry (a rename, a relink, a `file-moved`, dropping an orphan) does the same to its `kinds` entry. The version stays 1
- **The `about`s are the truth:** a missing index, one that won't read (the harness refuses another format, another version, bad TOML), or one that names a conversation that's gone, is made again from them: every file conversation not orphaned, outside `z_archive/`; two about one path, the one active last wins (`last-active`, else the stamp)
- **Gitignored** with the rest of `agents/` (or `convos/`)


## MICA's file mode

The harness starts MICA on the file's conversation when the first message comes:

```
fx-microharness --file docs/notes.md --view editor 2026-11-13-231500+1100
fx-microharness --file docs/notes.md --view editor -
```

- **`--file PATH`** (`file_session::FILE_FLAG`): the file, relative to the microspace root; MICA runs at the root, as ever
- **`--view editor|viewer`** (`VIEW_FLAG`, `View`): the view beside it, which decides the tools (below)
- **The conversation:** the index's stamp; `-` for a file with none yet, and MICA makes it then (with `about`), and says so with `conversation-changed` as usual; the harness adds it to the index
- **On start** MICA writes `about` (the path from `--file`, the `file_id` it reads), whatever it held: the harness's flag is the truth
- **The tools** (miha's): the folder session's, none taken away (`run-shell` and its twin, the scripts, the network under the rules, `$` and `$$` lines), plus what file mode adds: the editor's (below: read, edit, select) for an editor view, and `file-rename`, `file-duplicate` and `file-create`; `file-list` and `file-search` stay, as a read-only way to look around. File mode is a mode, not a narrowing (fx-agents-arch `docs/session-layout-design.md`); the one tool it leaves out is `render-web-page-unsandboxed` (since v4.2.0, `scripts::is_unsandboxed_only`; docs/technical-design.md)
- **`shells`:** MICA in file mode is offered the `shells` feature (`HARNESS_FEATURE_SHELLS`) and gets `hello`'s `proxy` ports, as in folder mode ("Shells", below)
- **No rule overlay:** a file session's agent has a folder session's abilities, writes included, under the microspace's own rules; the one-file overlay (writes denied but to its file and the files it made) is superseded
- **The attached file's writes go through the editor:** in an editor view, MICA turns a `write-file` or `edit-file` on the attached file into an editor edit (`view-input` `editor-edit`, origin `conversation`), so it lands in the undo history and never races unsaved typing; other files are written as usual. In a viewer view the file is written as today
- **The editor context on every message,** always (docs/editor-context.md), with `rev` filled

### The file primitives

Toolbox primitives for file mode, built into the toolbox as the shipped tools are; their front matter is `scripts::FILE_MODE_SCRIPTS` (`shipped/file-*.frontmatter`). Each works within the microspace, under the `[toolbox]` rules; the writing ones never overwrite, and the reading ones (`file-list`, `file-search`: a read-only `ls` and `grep`, kept though a file session now has a shell) write nothing. File mode only: miha offers them in file mode alone, and mito knows them there alone:

| Tool             | Arguments                                                                   | Does                                                                                                                                         |
| ---------------- | --------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| `file-rename`    | `path`, `to`                                                                | renames or moves a file (its new folder must exist)                                                                                          |
| `file-duplicate` | `path`, `to`                                                                | copies a file, its permissions kept; the copy has no conversation yet                                                                        |
| `file-create`    | `path`, `content`                                                           | creates a new text file                                                                                                                      |
| `file-list`      | `path`?, `depth`?, `limit`?, `ignored`?                                     | lists a folder, sorted, folders with a trailing `/`; with `depth`, its subfolders too; leaves out what `.gitignore` ignores unless `ignored` |
| `file-search`    | `pattern`, `path`?, `glob`?, `regex`?, `ignore_case`?, `limit`?, `ignored`? | searches text files for a string (or a regex): one `path:line` and the text per match, capped at `limit`                                     |

Since v1.95.0 they are in `SHIPPED_SCRIPTS` too, and `has_own_tool` is true for them; `has_twin` is false: they have no `-unsandboxed` twins, in file mode or out of it. `OWN_TOOL_NAMES` stays the twinned tools.

### The toolbox

MICA in file mode spawns its toolbox (fx-microtoolbox, mito's) with the session's files, from toolbox control protocol 8 (`file_session::TOOLBOX_FILE_MODE_PROTOCOL`):

```
fx-microtoolbox ... --file docs/notes.md --file-made docs/summary.md --file-made docs/notes-copy.md
```

- **`--file PATH`** (`TOOLBOX_FILE_FLAG`): the session's file, relative to the microspace root
- **`--file-made PATH`** (`TOOLBOX_FILE_MADE_FLAG`), repeatable, in order: the files the session made (`file-create`, `file-duplicate`), still writable
- `file_session::toolbox_file_args` makes them from a `FileModeFiles`
- **The toolbox's check:** superseded with the overlay: no longer limited to the file tools or sandboxed, and no seatbelt overlay; the flags above stay on the wire for the file tools' own use

An exec reply in file mode adds `file_mode` (`FileModeFiles`), the files as they are now, which MICA keeps for its next spawn; and, after a `file-rename` of the session's file, `file_moved` (`FileMoved`):

```json
{"ok":true,"result":"renamed docs/notes.md to docs/meeting-notes.md","file_mode":{"file":"docs/meeting-notes.md","made":[]},"file_moved":{"from":"docs/notes.md","to":"docs/meeting-notes.md"}}
```

- On `file_moved`, MICA writes `about` and sends the harness `file-moved` (below)
- **When the harness moves the file** (`file-moved` in), MICA tells a serving (`--serve`) toolbox with the control line `ToolboxFileMoved`, answered with nothing; the toolbox keeps its files between execs:

  ```json
  {"type":"file_moved","from":"docs/notes.md","to":"docs/meeting-notes.md"}
  ```

- The toolbox's lines are snake_case, as its other control lines; MICA's JSONL lines are kebab-case (`file-moved`)


## MICA and the harness

Lines of MICA's JSONL protocol, additive under protocol version 2. Only a MICA in file mode sends or gets them.

### `view-input`, out: a frame for the view

```json
{"type":"view-input","payload":{"type":"editor-refresh","tag":"f1"}}
{"type":"view-input","payload":{"type":"editor-edit","base_rev":7,"changes":[{"from":11,"to":23,"text":"Hello, everyone"}],"tag":"f2"}}
{"type":"view-input","payload":{"type":"editor-selection","rev":8,"selection":{"from":11,"to":26},"tag":"f3"}}
```

`payload` is an editor frame up (`editor::Input`): what the editor tools do.

| Tool (miha's names)     | Frame              | Its answer                                                                                                                                           |
| ----------------------- | ------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| read                    | `editor-refresh`   | `editor-state`, the `editor-content` chunks, (a waiting `editor-merge`), `editor-selection` if set, then `editor-refreshed`, the end (since v1.95.0) |
| edit                    | `editor-edit`      | `editor-changes`, origin `conversation`; or `editor-edit-refused` (`stale`: read again, retry)                                                       |
| select (show the human) | `editor-selection` | `editor-selection`, origin `conversation`                                                                                                            |

- **The harness** takes the line out of MICA's stream (no watcher sees it), marks the frame the conversation's (`Input::from_conversation`: `origin` `conversation`), puts its own tag in place of MICA's, and writes it to the view process
- **The conversation's edits are applied whoever writes:** the writer's role is the front ends'; the process orders them, and one against a stale revision is refused
- MICA reads a text's offsets as lines and columns with `editor::position_at` and `offset_at`

### `view-event`, in: a frame from the view

```json
{"type":"view-event","payload":{"type":"editor-changes","rev":8,"base_rev":7,"changes":[{"from":11,"to":23,"text":"Hello, everyone"}],"origin":"conversation"}}
{"type":"view-event","payload":{"type":"editor-edit-refused","reason":"stale","base_rev":7,"rev":8,"tag":"f4"}}
```

- **Every frame the watchers get** (untagged: changes, saves, states, selections), and **the answers to MICA's own** (tagged for it), MICA's `tag` put back
- `editor-role` and the harness's other frames for watchers are not sent: MICA is not a writer or a reader
- It gets no answer; a MICA keeps the text's revision from it, so its next edit is against the latest

### `file-moved`, both ways

```json
{"type":"file-moved","from":"docs/notes.md","to":"docs/meeting-notes.md"}
```

- **Out, from MICA:** after its own `file-rename` of its file. MICA has written `about` already, and works on `to` from now on; the harness moves the index's entry (and the path's `kinds` entry with it) and the view (below)
- **In, to MICA:** the harness followed the file elsewhere (a rename from outside, a relink). MICA works on `to` from now on, and writes `about`
- `from` and `to` are relative to the microspace root

### Messages to a file session

- **The human's message** is the `line` (`GateReply::Line`) as for any session, with its `editor_context`, `rev` filled, sent as the harness protocol's `input` to the file's session
- **While asleep** the harness keeps the line, starts MICA (above), and answers MICA's first `prompt` with it; any other MICA line from a front end (`decision`, `answer`, `interrupt`, `replay`) is refused while asleep
- **Awake,** MICA's lines reach the session's watchers as an agent session's do, beside the view's frames: the `type`s never clash (`editor-*` and `viewer-*` are the view's)


## The editor's additions

In docs/editor-protocol.md: the `conversation` origin, `origin` on `editor-edit`, and `editor-selection` both ways.

- **`origin: "conversation"`** on `editor-changes`: the file's conversation's edit; the writer's front end records it as one undo group ("Undo Conversation Edit"), and takes it in as it does a change from disk. An older reader reads it as `disk`
- **`editor-edit`'s `origin`:** omitted for a front end's; `conversation` set by the harness alone, which drops it from a front end's (`Input::from_front_end`)
- **`editor-selection`, up:** `{rev, selection: {from, to}, origin?, tag?}`, the writer's selection as it moves (`from` = `to`: the cursor), or the conversation's. The process keeps it, mapping it through later edits (`editor::map_span`), and sends it on
- **`editor-selection`, down:** `{rev, selection, origin, tag?}` to every watcher when set; and last in the answer to an `editor-refresh` while one is set. Every watcher maps it through later edits itself


## The harness protocol's additions

fx-macroharness's own spec (its `docs/protocol.md`) takes these in; the types are here for both sides.

- **The session's summary** (an `editor` or `viewer` session's) gains `conversation`, the file conversation's stamp (absent when it has none yet), and `agent`: `asleep` or `awake` (`file_session::Agent`); awake, an agent session's summary fields too, under `agent_summary` (its `state` would clash with the view's); since 6.5.0 those fields include `starred`, sent only when true (docs/star-agents.md)
- **The summary's `starts_with` and `starred`:** while `agent` is `asleep`, two more top-level keys (`file_session::AsleepFields`), both optional: what the agent will start with (`agents::StartsWith`), and the conversation's star, from one read of its `meta.json` (docs/starts-with.md)
- **`conversations` items** with no `session` (an inactive folder agent, an asleep file agent's conversation) gain `starts_with`, the same type (docs/starts-with.md); the harness's own type, left out when it cannot be resolved
- **`conversations` items** also carry `emergency` (only when true) and `emergency_provider`, as the summary's (docs/emergency-provider.md, "The flags"); an agent's summary under `agent_summary` has them too
- **`conversations` items** of an inactive agent gain `starred` too, sent only when true: the harness's own type, read from `meta.json` (docs/star-agents.md)
- **`conversations` items** gain `about`, as in `meta.json`, so a front end can put a file's conversation on its row, and show orphans
- **`relink`** (`file_session::Relink`), from a front end, for an orphan or, since 4.1.0, for a folder conversation:

  ```json
  {"type":"relink","conversation":"2026-11-13-231500+1100","location":"ms","path":"docs/new-notes.md"}
  ```

  - links the conversation to the file: `about`'s path and `file_id`, `orphaned` cleared, the index's entry
  - a file that has a conversation already is refused, unless `"replace":true`, which orphans that one (an orphan's relink only; see below)
  - the reply is `relinked`, or an `error` (the harness's protocol: fx-macroharness `docs/protocol.md`)
  - the fixture: `docs/fixtures/file-session-relink.jsonl` (`tests/relink_fixtures.rs`)


- **On disk:** the harness writes the conversation's `about` (`kind` `file`, the file's `path` and `file_id`) and the file's `files.toml` entry, as for an orphan; `meta.json` is rewritten whole, so `cwd` and every other field stay
- **A live folder session:** the harness stops its MICA as a Stop does (waiting for the end of a turn, or interrupting after the usual grace), writes the link, and opens the file session, with its view, on the conversation; the agent is asleep until the next message, which starts MICA in file mode (`--file`) on the same conversation
- **A conversation nobody runs:** linked at once; the file session it belongs to opens as for any file conversation
- **`replace`:** never applies to a folder conversation: a file that has a conversation is refused, and a `relink` of a folder conversation with `"replace":true` is refused too (a conversation is never merged into another, nor another orphaned to make room)
- **Following the file** (the harness's): its own renames (`file-moved` from MICA), FSEvents renames matched by `file_id`, and a search by `file_id` within the microspace at startup and when a file goes missing; no match, `orphaned` (the ladder is under "Re-pairing")
- **The view follows a move:** the harness sends the editor process `editor-retarget {path}` (since v1.95.0; docs/editor-protocol.md): the process keeps its text, revision, selection and the front ends their undo, watches the new path, and saves any edits waiting there; the watchers get `editor-retargeted`, and the summary's new `path`. A viewer's process is restarted on the new path, as before (it holds no edits)
- **A refused `view-input`:** the harness answers MICA with the `view-event` `{"type":"diagnostic","text":…,"tag":…}` (`editor::Event::Diagnostic`), the refused frame's `tag`, so its tool stops waiting


## Relinking a folder conversation

A folder conversation (`about` absent, or `about.kind` `folder`) can be turned into a file conversation: the same conversation, its history kept, now about the file (fx-agents-arch `docs/file-sessions-design.md`, "Turning a folder session into a file session"). The frame is the same `relink`, so a decoder that reads an orphan's relink reads this one; only the refusal gains a code.

- **On disk:** the harness writes the conversation's `about` (`kind` `file`, the file's `path` and `file_id`) and the file's `files.toml` entry, as for an orphan; `meta.json` is rewritten whole, so `cwd` and every other field stay
- **A live folder session:** the harness stops its MICA as a Stop does (waiting for the end of a turn, or interrupting after the usual grace), writes the link, and opens the file session, with its view, on the conversation; the agent is asleep until the next message, which starts MICA in file mode (`--file`) on the same conversation
- **A conversation nobody runs:** linked at once; the file session it belongs to opens as for any file conversation
- **`replace`:** never applies to a folder conversation: a file that has a conversation is refused, and a `relink` of a folder conversation with `"replace":true` is refused too (a conversation is never merged into another, nor another orphaned to make room)
- **The reverse** (a file conversation back to a folder one) is not a `relink`'s: it has no wire yet

A refused `relink` changes nothing: not the `about`, not the index, and a live session keeps running.


### The refusal and its reason (since 4.1.0)

The harness answers a refused `relink` with its `error` frame, now with an optional `reason` (`file_session::RelinkRefused`, `RelinkReason`):

```json
{"type":"error","req":"r7","message":"docs/taken.md already has a conversation (2026-11-12-101500+1100); open that session instead","reason":"file-has-conversation"}
```

- **`message`** is the words for a person, and is always there; **`reason`** is the code a front end acts on, and is absent from a harness that predates it (and from every other request's `error`)
- **A decoder ignores a code it does not know:** `RelinkReason::Other` reads it, and the front end shows the `message`; codes are only ever added
- **The fixture's lines** are the codes' reference: `docs/fixtures/file-session-relink.jsonl`

| `reason`                      | refused when                                                                                                                     | a front end may                |
| ----------------------------- | -------------------------------------------------------------------------------------------------------------------------------- | ------------------------------ |
| `file-has-conversation`       | `files.toml` names another conversation for that path                                                                            | offer "Open Its Session"       |
| `outside-microspace`          | the path leaves the microspace root (`..`, an absolute path, a link out of it)                                                   | show the message               |
| `not-a-file`                  | the path names a directory, or nothing                                                                                           | show the message               |
| `held-elsewhere`              | another terminal's MICA (its `mica.lock`), which the harness does not run, holds the conversation: nothing is stopped or written | show the message               |
| `already-a-file-conversation` | the conversation's `about.kind` is `file` and it is not orphaned (an orphan is relinked, as before)                              | show the message               |
| `replace-not-for-folder`      | `replace` was set for a folder conversation                                                                                      | relink again without `replace` |
| `not-found`                   | the `conversation` is not one of the microspace at `location`                                                                    | refresh its list               |


## Re-pairing

Since 5.0.0. When a file or a folder moves, its conversation is found again by a ladder the harness runs, from the design in fx-macroscope `docs/agent-target-repairing-design.md`. This crate holds the shapes only: the ladder, its bounds and its timing are the harness's.


### What is recorded

Everything here is optional on decode and left out when empty, so a record written before 5.0.0 reads as it did, and one written now reads in an older build (which ignores what it doesn't know). `meta.json` stays `version` 2.

- **`file_id.volume`** (`FileId::volume`, `on_volume`): the volume's UUID, a string, so that an ID is not mistaken for another volume's after a disk is swapped or renumbered; absent when not known (`FileId::of` never sets it: the harness does)
  - **compare with `FileId::same_file`, never `==`:** `==` compares the volume too, so a stored id that has one is `!=` a fresh `FileId::of`, which has none. `same_file` is true when `device` and `inode` are equal and, when both have a volume, the volumes are equal; when either has none, `device` and `inode` alone decide
- **`about.hash`** (`FileHash`): `{"algorithm":"sha256","value":"<64 lowercase hex digits>","size":2048,"at":"2026-11-13T23:15:00+11:00"}`
  - `value` is the hash of the file's whole content, `size` its length in bytes (a search compares sizes first), `at` when it was taken, time-zone aware
  - `FileHash::is_usable`: `sha256` in lowercase hex; a record of any other algorithm is kept and not searched by
  - written by MICA, while it holds the conversation, at a save or a turn's end; else by the harness. It is as of the last time the file was seen, so a file edited since the last write is not found by its hash
- **`about.candidates`**: paths, relative to the microspace root, at most `MAX_CANDIDATES` (five); only with `orphaned`: `About::candidates` is empty for any other `about`. Set by a search that found several files and could not choose; cleared when the conversation is paired
- **`meta.json`'s `cwd_id`** (`repair::CwdId`), a folder conversation's, beside `cwd` and only when `cwd` is not the microspace's root:
  - `dir_id`: the folder's `FileId`
  - `children`: the names of its immediate entries (hidden ones too), sorted, at most `MAX_CHILDREN` (64), the first ones when there are more
  - a folder conversation has no `about`: when its folder is not at `cwd`, the harness looks by `dir_id` (the rungs that pair at once), then by a name match on `children`, which only proposes (`cwd_proposal`)
- **`meta.json`'s `cwd_proposal`** (`repair::CwdProposal`, `META_PROPOSAL_KEY`): `{"path":REL_OR_ABS,"at":RFC3339}`, written by the harness when a folder conversation's `cwd` is gone and the name match found a folder
  - `path` is relative to the microspace root, or absolute when the folder is outside it; `at` is time-zone aware
  - removed when the conversation is relinked, or when the folder at `cwd` is back
  - **its use:** a front end that accepts it sends the existing `relink` with that `path`; there is no frame of its own. Declining is the front end's own business (it hides the row, locally); there is no frame for that either
- **Who writes them:** as for `about`: MICA with the lock held, else the harness; macroscope writes nothing


### `repair`

`repair` (`repair::Repair`), from a front end, runs the ladder on a conversation now ("Look Again"):

```json
{"type":"repair","conversation":"2026-11-13-231500+1100","location":"ms"}
```

- **The reply** is `relinked`, as for a `relink` (the conversation, the location, and the `path` the file was found at), or an `error`
- **What it does:** for an orphaned file conversation, the rungs in order: the path, the file ID, a search by hash; the first to find exactly one file pairs the conversation (`about`'s `path`, `file_id`, `orphaned` cleared, `candidates` dropped, `files.toml`'s entry)
- **A refusal changes nothing,** except that a search that found several files has set `about.candidates`
- **A folder conversation** whose `cwd` is gone is an orphan for a `repair`: the rungs that pair at once (the path, the directory ID) answer `relinked`, with the `path` of the folder; the name match answers a refusal `proposed` and sets `cwd_proposal`; nothing found is `no-match`. A folder that is where `cwd` says is refused `not-an-orphan`
- **The refusal** is the `error` frame of a refused `relink`, with a code from `RepairReason` (`repair::RepairRefused`); a decoder ignores a code it does not know (`Other`) and shows the `message`
- **The fixture:** `docs/fixtures/file-session-repair.jsonl` (`tests/repair_fixtures.rs`)

| `reason`          | refused when                                                                                   | a front end may                          |
| ----------------- | ---------------------------------------------------------------------------------------------- | ---------------------------------------- |
| `not-found`       | the `conversation` is not one of the microspace at `location`                                  | refresh its list                         |
| `not-an-orphan`   | the conversation's file, or its folder (`cwd`), is where it says                               | show the message                         |
| `held-elsewhere`  | another terminal's MICA holds the conversation: nothing is written                             | show the message                         |
| `no-match`        | the ladder found nothing: the conversation stays an orphan                                     | offer a `relink`                         |
| `proposed`        | a folder conversation's `cwd` is gone and the name match found a folder: `cwd_proposal` is set | offer it, and `relink` to its `path`     |
| `several-matches` | the ladder found several files and could not choose: `about.candidates` lists up to five       | offer them, and relink to the one chosen |
| `search-limit`    | the hash search stopped at its bounds before it had looked everywhere                          | offer a `relink`; may look again         |


## Shells

A file session is a folder session with a file attached (fx-agents-arch `docs/session-layout-design.md`): it carries shells exactly as a folder session does, and everything in docs/shells.md applies to it unchanged.

- **The summary's `shells`:** the editor or viewer session's summary lists `shells` (`name`, `sandboxed`, `busy`), sent anew (`session-updated`) as they change
- **The streams and the gates:** the watchers' `shell-output`, `shell-size`, `shell-command` and `shell-done`; `shell-input`, `shell-resize`, `shell-take-control`, `shell-open` and `shell-close`; MICA's `shell-run`, `shell-wait` and `shell-interrupt`, and the `shell` gate for `$` and `$$` lines
- **Offered to MICA** as to a folder session's: the harness's `harness` line names `shells`, and `hello` carries the `proxy` ports
- **Additive:** no frame changes shape; a front end that ignores a file session's shells works as before
- **The fixture:** `docs/fixtures/file-session-shells.jsonl` (`tests/shell_fixtures.rs`)


## Mail to a file agent

Macromail reaches a file agent as it reaches a folder agent (the design: fx-agents-arch `docs/file-sessions-design.md`, "Mail to a file agent"). Additive: no frame changes shape; what changes is where the harness delivers.

- **Awake** (the file's session is open, with a MICA running): the harness nudges that MICA, as it does a folder agent's, and the MICA reads its mail
- **Asleep** (the session is open but its MICA is not running): the harness sends the waking line, and starts MICA in file mode (`--file`, `--view`) as it does to wake any file session
- **The file is not open:** the file's conversation is addressed but no session of it exists, so maha (the macro harness) opens a session for it, as the `kind` in `files.toml` says ("The index"), and then wakes it
- **A gone file** (an orphan: the file is gone and nothing matched it): the mail goes to the microspace's recipient instead, as if its address had not named a file agent; an orphan is not opened
- **A file agent may be the microspace's recipient:** the macromail recipient of a microspace (the agent that gets its mail by default) can be a file agent
- **Still not for a file agent:**
  - phone notifications
  - approvals by `decide`
  - the on-idle queue
  - pausing


## Differences from the design

The design's "The wire" (fx-agents-arch `docs/file-sessions-design.md`) differs from this spec here:

- **`attach` is `relink`:** the harness protocol's `attach` is joining a session already
- **A conversation is made on the first message, not on opening:** a conversation is a directory with a segment and `meta.json`, which MICA writes; an empty one for every file opened would fill `/switch-convo`'s list. Until then the session's `conversation` is absent, and its transcript empty
- **A folder conversation has no `about`:** its folder is `cwd`, written already; one place, not two
- **The editor tools are the editor's own frames,** wrapped (`view-input`, `view-event`): MICA is one more watcher, and the harness only routes. `editor-read` is `editor-refresh`; `editor-select` is `editor-selection`, which the writer's front end sends too, so the process holds the selection a read needs
- **`files.toml` maps a path to a stamp,** not a directory name: a renamed conversation keeps its stamp
- **`file_id` is `{device, inode}`,** and since 5.0.0 an optional `volume` too ("Re-pairing")
- **Shells and the tools:** the design's "a file session's MICA isn't offered `shells`" and its narrowed tool set (file-sessions-design.md, folder-terminal-design.md) are superseded: see "Shells" and "MICA's file mode"


## Versions

| What                                                                                                                                                | Since                    |
| --------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------ |
| `about`, `files.toml`, `--file` and `--view`, `view-input`, `view-event`, `file-moved`                                                              | fx-microprotocol 1.94.0  |
| `editor-selection`, the `conversation` origin, `editor-edit`'s `origin`                                                                             | fx-microprotocol 1.94.0  |
| the file primitives' front matter (`FILE_MODE_SCRIPTS`)                                                                                             | fx-microprotocol 1.94.0  |
| `relink`, the summary's `conversation`, `agent` and `agent_summary`; `conversations`' `about`                                                       | fx-microprotocol 1.94.0  |
| the file primitives in `SHIPPED_SCRIPTS`, `has_twin`                                                                                                | fx-microprotocol 1.95.0  |
| `relink` of a folder conversation; `RelinkRefused`, `RelinkReason`                                                                                  | fx-microprotocol 4.1.0   |
| `file-list` and `file-search` (their front matter, fx-microtoolbox's verbatim)                                                                      | fx-microprotocol 1.95.0  |
| the toolbox's `--file`, `--file-made`, `file_mode`, `file_moved` (control protocol 8)                                                               | fx-microprotocol 1.95.0  |
| a file session carries shells; file mode offered `shells`, tools not narrowed (docs only; no frame changes)                                         | fx-microprotocol 1.107.0 |
| re-pairing: `FileId::volume`, `FileHash`, `about.hash`, `about.candidates`, `cwd_id`, `cwd_proposal`, `repair`, `RepairReason`, `FileId::same_file` | fx-microprotocol 5.0.0   |
| `files.toml`'s `kinds` table; mail to a file agent (docs only; no frame changes)                                                                    | fx-microprotocol 5.6.0   |

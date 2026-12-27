# Agents as packages: the protocol side

The wire and the files for fx-agents-arch's `docs/2026-11-27-agent-packages-design.md`: an agent is a `<slug>.agent/` folder that lives where it works, found by a scan of the microspace. This repo holds what crosses a process boundary or sits in a file other programs read; the scan, the migration and the sandbox rule are the harness's and the toolbox's. The serde types are in `crates/microprotocol/src/packages.rs` (and `agents::SummaryFields`); the path helpers are in `crates/microprotocol-util/src/locations.rs`; the fixtures are in `docs/fixtures/agent-packages.jsonl`, read by `tests/package_fixtures.rs`.

Since the release that carries it, an addition under JSONL protocol 2 and to files on disk, under [wire-policy.md](wire-policy.md): every field is optional or defaulted, nothing is dropped or renamed (a field the packages stop using, `home`, is still read), and a reader ignores a key it doesn't know. The order is decoders first: every reader moves before any writer makes a package (phase 2, held).


## The layout

```
engineer.agent/                  a folder agent, in the folder it lives in
├── agent.json                   committed: who it is
└── conversation/                git-ignored: its history and live state
    ├── meta.json                stamp, kind, file_id, file_hash, root, pins, last-active, cwd, starred, ...
    ├── segments/                the record
    ├── attachments/
    ├── claude-session
    ├── cache.json
    └── mica.lock
```

- **Names:** the package is the agent's slug plus `.agent` (`engineer.agent`); an unnamed agent is `agent-HHMMSS.agent`, from its stamp (`locations::unnamed_package_name`, which adds `-2`, `-3` when two unnamed agents of one folder started at the same time of day on different days, as the maker of a package must, since the name is the folder's and only its time is in it); a file agent is its file's name plus `.agent`, beside the file (`notes.md.agent`)
- **The constants and paths** are in `locations`: `PACKAGE_SUFFIX`, `AGENT_JSON`, `PACKAGE_CONVERSATION_DIR` and one for each file of `conversation/`, with `package_agent_json`, `package_meta`, `package_lock` and `package_slug`
- **Ignored by one line,** `**/*.agent/conversation/` (`locations::PACKAGE_GITIGNORE_LINE`), at the microspace's root; the leading `**/` is needed, since a slash in the middle of a git pattern anchors it to the `.gitignore`'s folder, and a nested package would be committed; a new agent's `agent.json` waits for the next commit like any new file
- **The temp directory** stays `$/tmp/<stamp>/`, outside the package


## `agent.json`

`packages::AgentJson`: format `fx-agent`, version 1. It changes only on a rename or a reattach.

| Key       | Meaning                                                                                                      |
| --------- | ------------------------------------------------------------------------------------------------------------ |
| `format`  | `fx-agent`                                                                                                   |
| `version` | `1`; a reader refuses a newer one (`AgentJson::readable`)                                                    |
| `stamp`   | the identity unless `conversation/meta.json` has another (see "Finding the packages"); the only required key |
| `name`    | the name as typed; absent for an unnamed agent                                                               |
| `role`    | `agents::Role`, an open name (an older build reads an unknown one as `other`)                                |
| `starter` | an agent's address, or the human's marker (`agents::STARTER_FELIX`)                                          |
| `started` | `2026-11-27 10:30:00+08:00`                                                                                  |
| `about`   | a file agent's file: its name relative to the package's folder (`README.md`); absent for a folder agent      |

- **A file agent** is one whose `agent.json` has `about`; the file is beside the package, so `about` is normally the package's name minus `.agent`
- **A writer rewrites the object it read,** so a key a newer build added stays


## `conversation/meta.json`

The existing file (format `mica-conversation-meta`, version 2: the keys below are additive, so the version stays), read through `packages::ConversationMeta`, every key optional.

| Key                                   | Meaning                                                                                                                                                                                                    |
| ------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `stamp`                               | a copy of `agent.json`'s, so a package that lost its `agent.json` (a branch switch) is still known; a `meta.json` written before the packages has none, and the migration writes it from the folder's name |
| `kind`                                | a file agent's view, `editor` or `viewer` (`file_session::View`), moved here from `files.toml`                                                                                                             |
| `file_id`                             | a file agent's file identity (`file_session::FileId`); a save by write-and-rename changes it, which is why it is not in `agent.json`                                                                       |
| `file_hash`                           | (since v8.3.0) an attached file's last content hash (`file_session::FileHash`), so the ladder's hash search works after a relaunch; absent in a package written before                                     |
| `root`                                | the microspace root the agent last ran in, an absolute path; when it differs from the root now, the resume note says the agent has moved (`ConversationMeta::moved_from`)                                  |
| `ended`                               | (since v7.17.0) `{"at","reason"}`, written by `end-agent`: the agent's job is done; a start or resume clears it (`packages::Ended`)                                                                        |
| `archived`                            | (since v7.17.0) `{"at","by"}`, written into the moved package when it is archived, `by` the human's marker (`agents::STARTER_FELIX`) or `auto`; a start or resume clears it (`packages::Archived`)         |
| `last-active`, `cwd`, `starred`, pins | as before                                                                                                                                                                                                  |

- **A bad `ended` or `archived` is dropped on a rewrite,** as every other lenient key is: it reads as none, so the agent is never archived automatically
- **`home` is dropped:** an agent's home is where its package is, so nothing records it. A writer no longer writes `home`; a reader that finds one ignores it. `agents::SummaryFields::home` and the `home` of `cwd-changed` and `start-agent` stay as they are, a harness sends the package's folder in the summary, and a client reads them as before ([agent-home.md](agent-home.md))
- **`about`** (the old `meta.json` key for a file conversation, [file-sessions.md](file-sessions.md)) is replaced by `agent.json`'s `about`, `kind` and `file_id`; a harness migrating a conversation reads the old one


## Finding the packages

- **Where a new folder agent's package is made:** in `<home>/agents/` (`locations::AGENTS_FOLDER`), where `<home>` is its home, else the microspace root
  - the harness creates the folder when it is missing
  - **the exception:** when the scan skips `<home>/agents/` (a home of `.microspace/`, whose `agents/` is the old store), the package is made in the home itself
  - `locations::package_owner(package)` gives the folder a package belongs to: its parent, or the parent's parent when the parent is named `agents` (one level only)
  - the fixtures are the `package-owner` lines of `docs/fixtures/agent-packages.jsonl`
  - a package archived from `agents/` goes to `agents/z_archive/`
  - file agents are unchanged: the package sits beside its file

- **A scan walks the microspace** (the harness's; the rules are here so every program means the same): it skips `.git`, `tmp`, `target`, `build`, `.build` and `node_modules` wherever they are (`SCAN_SKIPS`), and `agents` (the old store, read separately) and `mail` in the microspace's own `.microspace/` (`SCAN_SKIPS_IN_DOTDIR`); it does not descend into a package, nor into a folder holding its own `.microspace/` (a nested microspace). Other hidden folders are entered, and so is `.microspace/` itself, so a package there is valid (`.microspace/AGENTS.md.agent`). `locations::scan_step(root, dir)` answers for one folder (`Skip`, `Package` or `Descend`; the root itself is always `Descend`). **A walk does not follow symlinks:** a link is skipped, so a loop, or a link out of the microspace, is never walked, and a package that is a link is not found
- **Where a package may not live:** in a skipped folder (`tmp/`, `target/`, `build/`, `.build/`, `node_modules/`, `.git/`, `.microspace/agents/`, `.microspace/mail/`) or in a nested microspace, since the scan never reaches it; an outer agent is never placed inside a nested microspace
  - a **folder agent** started or migrated there goes to the nearest folder the scan reaches: for a nested microspace, the folder that holds it
  - a **file agent** for a file there is refused at new-agent; at migration it becomes a folder agent in that nearest folder, with its stamp and history and a resume note naming its old file
  - **every fallback is reported:** in the migration report, and in a turn-context note at the agent's next resume
  - the harness does this (miha); this document only fixes which places the scan reaches
- **The result is in memory:** a map from stamp to path, never a file; `agents/files.toml` goes
- **A `.agent` with no stamp** in `agent.json` or `meta.json` is ignored. One with a `meta.json` stamp and no `agent.json` (a branch switch) is adopted, and its `agent.json` rebuilt
- **Which file wins** (item 093820; miha implements it):
  - a stamp in `conversation/meta.json` wins over the one in `agent.json`
  - for a folder agent, the name in `meta.json` wins too
  - an `agent.json` with another stamp is rebuilt from `meta.json`
  - a scan writes nothing: the rebuild happens when the harness opens the agent
- **When it runs:** maha at a microspace's open and on `rescan`; miha on its own at its start; a lookup by stamp or name that misses scans once more. Between scans a harness knows its own changes
- **Archived** is a package anywhere under a folder named `z_archive` (`locations::ARCHIVE_DIR`, `is_archived(root, path)`, which looks only at the part of `path` under the microspace's `root`, so a microspace that itself sits under a `z_archive` is not archived, and a path outside the root is not): never resumed, listed among the agents or sent mail, and it holds no name. Archiving moves the package into `z_archive/` beside it, with `-2`, `-3` before `.agent` when the name is taken (`locations::archive_target`); moving it out un-archives it. A file agent's package keeps its file's name, so `notes.md.agent` archived a second time is `notes.md-2.agent`: moved back out, that is no longer the name beside its file, so it is a lost agent until renamed


## The `rescan` request

`packages::Rescan`, a harness protocol request, as `relink` is:

```json
{"type":"rescan","location":"ms","req":"r7"}
{"type":"rescanned","location":"ms","req":"r7","agents":14,"notices":2}
```

- **`location`:** the microspace, as a session's location; `req` is echoed (optional)
- **The reply** is `rescanned` (`packages::Rescanned`): `agents` is the unarchived agents found, `notices` how many rows carry a notice (lost, copy, name clash); the harness then sends the microspace's refreshed sessions as it does at an open
- **A refusal** is an `error` frame, as for any request, with the `req` echoed; a harness that doesn't scan for packages answers `error` too, and a client falls back to its own refresh
- **The feature** `agent-packages` (`packages::HARNESS_FEATURE_PACKAGES`) in the harness's `hello` `features` says it scans; a client that doesn't see it doesn't send `rescan`
- **Sent:** by FXMacroscope coming to the front, and by a pull to refresh in FXIsoscope


## The `new-agent-from-copy` request

`packages::NewAgentFromCopy`, a harness protocol request, for a package copied by hand or by a drag:

```json
{"type":"new-agent-from-copy","location":"ms","path":"docs/Untitled.agent","req":"r8"}
{"type":"new-agent-made","location":"ms","path":"docs/Untitled.agent","req":"r8","conversation":"2026-12-02-170000+0800"}
```

- **`location`:** the microspace, as a session's location
- **`path`:** the copied package, from the microspace's root
- **`req`:** echoed (optional), a string as on `rescan`
- **The reply** is `new-agent-made` (`packages::NewAgentMade`): `conversation` is the new agent's stamp
- **What the harness does:**
  - writes a new stamp in `agent.json` and `conversation/meta.json`
  - deletes the copied `conversation/claude-session`, so the copy's core starts afresh from the record, as after a move to another machine
  - removes any copied lock record
  - then rescans
- **A refusal** is an `error` frame with the `req` echoed, and a `reason`:
  - `held-elsewhere` when another session holds the package, as for `relink`
  - `not-found` when `path` is missing or is no package
- **The feature** `new-agent-from-copy` (`packages::HARNESS_FEATURE_NEW_AGENT_FROM_COPY`) in the harness's `hello` `features` says it answers; a client that doesn't see it doesn't send the request
- **Older harnesses:** a copy made in the Finder still shows as `copy`, as before


## The attach-agent and detach-agent requests

Since 8.7.0. The shapes are `packages::{AttachAgent, AgentAttached, DetachAgent, AgentDetached, AttachRefused}`, as `new-agent-from-copy` is. The design is fx-agents-arch's `2026-12-02-one-kind-of-agent-design.md`.

- **The answers' names:** `agent-attached` and `agent-detached` (8.7.0 named them `attached` and `detached`, which the harness's watch frames already use; no program decoded those).

```json
{"type":"attach-agent","location":"ms","agent":"2026-12-02-170000+0800","path":"docs/notes.md","req":"r9"}
{"type":"agent-attached","location":"ms","req":"r9","agent":"2026-12-02-170000+0800","path":"docs/notes.md","package":"docs/notes.md.agent"}
{"type":"detach-agent","location":"ms","agent":"2026-12-02-170000+0800","req":"r10"}
{"type":"agent-detached","location":"ms","req":"r10","agent":"2026-12-02-170000+0800","package":"docs/untitled.agent"}
```

- **`location`:** the microspace, as a session's location
- **`agent`:** the agent's stamp
- **`path`:** the file, from the microspace's root
- **`req`:** echoed (optional), a string, as on `rescan`
- **`package`** in the reply is the agent's package after the rename, from the microspace's root
  - its name and address changed with it
  - the stamp did not
- **Attach:** the harness renames the package to `<file>.agent` beside the file, and sets `about`, `file_id`, `file_hash` and `kind`
  - an agent that has a file may be attached to another: the old file is left with none
- **Detach:** the harness renames the package to an `untitled` name in the same folder, and clears `about`, `file_id` and `file_hash`
- **An idle active agent** is stopped, renamed and resumed by the harness; MICA needs no new frame
- **The same file again:** attaching an agent to the file it already has is not a refusal; the harness answers `agent-attached` and changes nothing
- **The replies carry the package path only:** a client reads the refreshed summary (`package`, `about`) for the rest
- **The feature** `attach-agent` (`packages::HARNESS_FEATURE_ATTACH_AGENT`) in the harness's `hello` `features` says it answers; a client that doesn't see it doesn't send either request
- **The old requests stay** for old clients: Reattach to File… is `attach-agent`, and Make It a Folder Agent is `detach-agent`


### Refusals

- **A refusal** is an `error` frame with the `req` echoed, a `message` for a person, and a `reason` code (`packages::AttachRefused`, `AttachReason`)
- **It changes nothing:** a live agent keeps running
- **Both requests** give `agent-busy` for an agent that is working or waiting on an approval
- **A path the scan never reaches** (inside a package, `z_archive/`, a skipped folder such as `.git/`, or a nested microspace) is `outside-microspace`
- **A decoder ignores a code it doesn't know:** `AttachReason::Other` reads it, and the front end shows the `message`; codes are only ever added
- **`file_agent`** is the stamp of the file's agent, sent with `file-has-agent` only
- **The fixtures** are the reference: `docs/fixtures/agent-packages.jsonl`, the `attach` and `attach-refused` lines

| `reason`             | refused when                                                                   | a front end may                          |
| -------------------- | ------------------------------------------------------------------------------ | ---------------------------------------- |
| `file-has-agent`     | the file has another agent                                                     | offer to detach `file_agent`, then retry |
| `agent-busy`         | the agent is working, or waiting on an approval                                | show the message; retry when it is idle  |
| `outside-microspace` | the path leaves the microspace root (`..`, an absolute path, a link out of it) | show the message                         |
| `not-a-file`         | the path names a directory, or nothing                                         | show the message                         |
| `held-elsewhere`     | a session the harness does not run holds the agent                             | show the message                         |
| `not-found`          | no such agent in the microspace                                                | refresh its list                         |
| `not-attached`       | a `detach-agent` for an agent that has no file                                 | refresh its list                         |


## The session summary

`agents::SummaryFields` gains these optional fields, all left out when absent or false:

| Field     | Meaning                                                                                                                                          |
| --------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| `package` | the agent's package, its path from the microspace root, `/`-separated (`docs/engineer.agent`); omitted for an agent still in the old agent store |
| `lost`    | `true` for a file agent whose file is gone and found nowhere                                                                                     |
| `about`   | (since 8.7.0) the file attached to the agent: its name relative to the package's folder, as in `agent.json` (`notes.md`); left out when none     |
| `copy`    | `true` for a package whose stamp another already has                                                                                             |
| `clash`   | `true` for the folder agent that lost a name clash: no slug, reached by its stamp until renamed                                                  |
| `placed`  | a note, text, that a fallback placed the agent ("Where a package may not live"): from where and why; left out when it was not placed             |

- **A client** puts the row at the package's place, shows the notice of `lost`, `copy` or `clash` on the row, and keeps working on a harness that sends none of them
- **`placed`** is shown as it is, on the row or in the agent's details; a reader treats it as untrusted text (truncates it, drops control characters), as it does `tier`; it stays while the fallback is the agent's place, and the harness drops it when the package is moved on purpose
- **An older reader** ignores all of them, as it ignores any key it doesn't know
- **`orphaned`** is `lost` under the packages, and a harness may send both while a microspace is part migrated
- **`about` in `conversations`:** a plain string, the same file name as the summary's, for an agent in a package; the old `{kind, path, ...}` object ([file-sessions.md](file-sessions.md)) stays only for a conversation still in the old agent store, so a reader accepts both


### Sessions, views and agents

How a client reads views and agents together (answers of arch, 2026-12-02):

- **Viewer and editor sessions** stay in `sessions`, as kinds `viewer` and `editor`: a view only, with no agent, no `agent_summary` and no transcript
- **An awake attached agent** is a plain `agent` session; its summary carries `about` and `package`
- **Pairing by path:** nothing on the wire links a view to its agent, so a client joins them by path
  - the package's folder joined with `about`, against the view's path
  - `package` is `docs/notes.md.agent` and `about` is `notes.md`: the file is `docs/notes.md`
- **A lost agent** keeps its `about` and runs as usual; it has no file view to pair with
- **A file open with no agent** is a view session alone, with nothing marking it


### Starting on a file

A front end starts a new agent on a file in one step, with two optional fields of the agent `start` payload (`agents::StartFields`, since 8.9.0).

- **`file`:** the path relative to the microspace, `/`-separated
- **`view`:** `editor` or `viewer` (`file_session::View`), how the file opens
- **Both or neither:** MICA refuses `--file` without `--view`, and the reverse
  - a client sends the two together
  - what a harness does with one alone is its own (see fx-macroharness's `docs/protocol.md`)
- **The harness:** passes `--file PATH --view VIEW` to MICA, which makes a new package beside the file
- **Optional as a pair,** left out when absent, so an old payload still decodes and an older harness ignores them
- **Resuming** an attached agent with `--file` and `--view` is the harness's own behavior, not part of this payload


## The listing

`fx-microharness --list-convos --json` (and `--list-agents`) gives each package `packages::ListingFields`, flattened into its entry:

- **`stamp`:** the identity, always (new in the listing)
- **`id` is not changed:** it stays what each reader had, the folder's name in the old store, and under the packages the package's path from the microspace root (`engineer.agent`, `docs/README.md.agent`), unique and stable; it is never the stamp, and no reader's key changes meaning (fx-macromail's prefix match and FXMacroscope's `stamp(of: id)` read it)
- **`slug`:** the name the agent answers to: a folder agent's `name`, a file agent's path from the microspace root (`docs/README.md`); **absent or null** (as for an unnamed agent) for the agent that lost a name clash, so a name never resolves to two agents (`ListingFields::answers_to`, which takes a `stamp` or a `slug`)
- **`placed`:** the same note as the summary's (`ListingFields::placed`), left out when the agent was not placed by a fallback
- **The stamp always works** as an address's name, and mail goes by stamp, so a move or a rename misdelivers nothing already sent
- **Names:** a folder agent's name is unique among the unarchived folder agents of its microspace; a file agent is exempt. The address stays `CODE/NAME`; fx-macromail splits it at its first `/` and allows `/` and a leading `.` in a file agent's name (its change, with the pattern)
- **A clash made by hand** (two folder agents with one name): **an agent in the old store keeps the name over a package; otherwise the earliest stamp keeps it; never the one active most recently (`last-active`)**, so a mail address never moves between agents. The loser is `clash`: no slug, reachable by its stamp, with a row notice


## Lost agents and copies

- **Lost** is `orphaned` under a plainer name: a file agent (`about` set) whose file is no file beside its package (`locations::package_is_lost`). The re-pairing ladder of [file-sessions.md](file-sessions.md) (path, then file ID, then a hash search across the microspace) runs at the scan and on "Look Again"; a hit moves and renames the package beside the file and updates `about`. Otherwise the row shows `name (lost)`, with Look Again, Reattach to File… (the package moves beside the chosen file, which mustn't have an agent) and Make It a Folder Agent (renamed `<old-name>-agent.agent`, `about` removed). A lost agent still runs when opened; mail to it goes to the microspace's recipient
- **Reattach moves the package:** a lost file agent's Reattach to File… moves its package beside the chosen file, renamed to that file's name (`<file>.agent`), and updates `about` and `agent.json`; the file mustn't already have an agent, and the agent's stamp, name and conversation are unchanged
- **A copy** is a second package with a stamp the scan already has. Neither is the original (since v7.0.0; `packages::original_of` and `CopyCandidate` are gone): both are `copy`, each offered "Make a New Agent from This Copy" (a new stamp) or "Delete"
- **A layout** saved for an agent is keyed by its stamp, so a moved package keeps it


## One kind of agent

- **Every agent is a folder agent;** an attached one is a folder agent with a file attached (design 084222)
- **The flag** is `agent.json`'s `about`: set means attached; the file is beside the package, and the package is named for it (`notes.md.agent`)
- **The record of the file** is in `meta.json`: `file_id` (identity), `file_hash` (last content hash) and `kind` (the view it opens beside)
- **`file_hash`** is `file_session::FileHash`, as `about` recorded it in the old store: `{algorithm, value, size, at}`
  - it lets the ladder's hash search work after a relaunch
  - a package written before has none: the ladder runs on the identity alone until a poll records one
  - a `file_hash` of the wrong type reads as none
- **A detached agent** has no `about`, `file_id` or `file_hash`, and a name `untitled`, `untitled-1`, `untitled-2`, ... (before 8.8.0: `Untitled`, `Untitled 1`)
  - `locations::untitled_name(folder, taken)` gives the first that is free: no package of that name in the folder, and an address `taken` does not claim
  - the shown name, the package (`untitled-1.agent`) and the address are all the same string
  - `locations::untitled_address` (lowercase, spaces as hyphens) leaves it as it is, and maps an older `Untitled 1` to `untitled-1`; it is for untitled names only, not the rule for other names
- **Attach and detach rename the package,** so the agent's name, and its address, change with them
  - delivery goes by the conversation's stamp, which no rename changes, so a reply in a thread still reaches the agent
- **The wire for attach and detach** is [below](#the-attach-agent-and-detach-agent-requests)


## The lock

`conversation/mica.lock`'s payload `{format, version, pid, started}` gains `host` (`packages::LockRecord`, which keeps `format` and `version` as the file has them and writes them: `LockRecord::new`): the machine the holder runs on, the name `microprotocol_util::audit::host_name` gives. The `flock` is still what counts; the payload only names the holder and tells a stale record from a live one.

- **A record from another host is stale,** whatever its pid, and is cleared as a dead pid's is (`LockRecord::held`, `stale`), since a package moved by git or a zip carries the old machine's lock
- **`host` is a hint for clearing, not a lock:** it is consulted only by a clearer that holds the `flock`, never by a reader that takes no `flock` (FXMacroscope, fx-macromail), and never as grounds to take the lock; a stale record is cleared only after the clearer has won the `flock`. The `flock` alone says who holds a package, a record that looks stale (another host's) may be a live holder on a shared folder, and no exclusion across hosts on a shared filesystem is promised
- **`host_name` should be stable** across networks: the machine's own name (macOS: `scutil --get LocalHostName`), not the name the network's DHCP gave it, or a record would turn stale by moving between networks
- **A record with no `host`** (an older build's) counts as this host's
- **The format** `mica-conversation-lock` and version 1 stay; [segment-format.md](segment-format.md) lists the file


## Moving

- **Within a microspace:** the next scan finds the package by stamp; its address doesn't change
- **To another microspace:** it is that microspace's agent at once (from the fx-macroharness release that follows it), under its sandbox and mailbox
  - maha restarts it between turns, after renaming it if its name is taken there (the newcomer yields)
  - its address takes that microspace's code
  - a package moved out of the macrospace stops it, and it is a plain folder until moved back
  - before that release: by hand only, from the next resume
- **A copy:** `new-agent-from-copy` gives it a new stamp (see above)
- **To another machine:** `host` makes the lock stale; `root` differs, and the resume note says `[moved: this agent last ran in <root>; paths there are now under $/]`; a `claude-session` the machine doesn't have is deleted and the core starts afresh from the record; a git clone carries `agent.json` only, so the agent shows with no history


## Which parts of `file-sessions.md` change

- **`about` in `meta.json`:** moves to `agent.json`'s `about` (the file's name) with `kind` and `file_id` in `conversation/meta.json`; `orphaned`, `candidates` and `hash` are the scan's and the ladder's, kept in memory
- **`agents/files.toml`:** goes, the package beside its file replaces it; `kinds` moves into `meta.json`
- **`orphaned`** is `lost`; `relink` of a folder agent to a file renames its package to sit beside the file
- **Mail to a file agent** finds it by its path as a slug
- **Unchanged:** the frames between MICA and the harness (`view-input`, `view-event`, `file-moved`), the view, the file mode, `repair` and its refusals

[file-sessions.md](file-sessions.md) says so where each changes, and is rewritten when the harness releases phase 2.


## Where it is used

| Program                  | Does                                                                                                                      |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------- |
| fx-microharness (miha)   | owns the scan, the layout, the lock; `--list-convos --json` with `stamp` and `slug` (`id` unchanged); migration (phase 2) |
| fx-macroharness (maha)   | scans at open and on `rescan`; sends `package`, `lost`, `copy`, `clash` in the summary                                    |
| the shared Swift package | decodes the new fields and sends `rescan`; macs and isos stop reading agent folders                                       |
| fx-macromail             | reads the listing's `stamp` and `slug`; allows `/` in a file agent's name                                                 |
| fx-microtoolbox          | the sandbox's pattern deny of `conversation/mica.lock`, `cache.json` and `claude-session`                                 |


## Versions

| Addition                                                                                                                                                                                                       | Since                    |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------ |
| `packages` (`AgentJson`, `ConversationMeta`, `LockRecord`, `Rescan`, `Rescanned`, `ListingFields`; `original_of` until 6.23.0), `SummaryFields::{package, lost, copy, clash}`, the `locations` package helpers | 6.11.0                   |
| `SummaryFields::placed`, `ListingFields::placed`                                                                                                                                                               | the release after 6.17.0 |
| `ConversationMeta::file_hash`, `locations::{untitled_name, untitled_address}`                                                                                                                                  | 8.3.0                    |
| `NewAgentFromCopy`, `NewAgentMade`, `HARNESS_FEATURE_NEW_AGENT_FROM_COPY`                                                                                                                                      | 8.2.0                    |
| `AttachAgent`, `DetachAgent`, `AttachRefused`, `AttachReason`, `SummaryFields::about`, `HARNESS_FEATURE_ATTACH_AGENT`                                                                                          | 8.7.0                    |
| `AgentAttached`, `AgentDetached` (8.7.0 had `Attached` and `Detached`, which nothing decoded); `untitled_name` gives `untitled`, `untitled-1`, ...                                                             | 8.8.0                    |
| `StartFields::{file, view}`                                                                                                                                                                                    | 8.9.0                    |

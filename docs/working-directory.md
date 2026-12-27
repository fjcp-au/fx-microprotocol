# A conversation's working directory

Status: **specified** (v1.62.0; the `shell` gate v1.65.0) in `microprotocol` (the `cwd-changed` event, the `shell` gate's fields, `microprotocol::workdir`) and here; the harness, toolbox and scopes build on it. The design and the decisions behind it are fx-agents-arch's [conversation-cwd-design.md](../../fx-agents-arch/docs/conversation-cwd-design.md).

Every conversation has a working directory of its own. It persists with the conversation, the AI is told it, and every scope shows it. This doc pins the parts several repos share: the path's form, where it is kept, and the event that carries it.


## The form

One form for every repo, defined by `microprotocol::workdir`:

- A path **relative to the microspace root**, `/`-separated: `docs`, `crates/microprotocol`
- `.` is the root itself
- No `.` or `..` parts, no leading `./`, no leading or trailing `/`
- Confined to the microspace: a path that is absolute or climbs above the root has no form (a `cd` there is refused)

`microprotocol::workdir` holds the helpers:

| Item                  | What it does                                                                                  |
| --------------------- | --------------------------------------------------------------------------------------------- |
| `ROOT`                | `"."`, the root's working directory                                                           |
| `META_KEY`            | `"cwd"`, the key in `meta.json`                                                               |
| `normalise(cwd)`      | the form of a relative path, `..` resolved lexically; `None` when absolute or above the root  |
| `or_root(cwd)`        | a stored or received value, read leniently: absent, empty or not in the form reads as `.`     |
| `relative(root, dir)` | an absolute directory (a shell's final `pwd`) as a working directory; `None` outside the root |
| `resolve(root, cwd)`  | the absolute directory a working directory names                                              |
| `shown(cwd)`          | how the AI and the human see it: `$/` at the root, `$/docs/` below                            |

- `relative` compares the paths lexically, so canonicalise both or neither (macOS's `/var` is `/private/var`, and a shell's `pwd` may report either)
- `resolve` and `shown` read through `or_root`, so a value not in the form names the root, never somewhere outside it


## In `meta.json`

The conversation's `meta.json` (`"format":"mica-conversation-meta"`, [segment-format.md](segment-format.md)) gains `cwd`:

```json
{"format":"mica-conversation-meta","version":2,"core":"claude","last-active":"2026-11-06T22:44:46+11:00","cwd":"docs"}
```

- The harness writes it whenever it changes, `.` included
- A reader treats it as absent when it is missing, empty or not in the form (`workdir::or_root`), and absent means `.`: a hand-edited or damaged value reads as the root
- The version stays 2: the field is optional, a version-2 reader that does not know it ignores it, and its absence has a meaning
- **`home`** (since v6.8.0): beside `cwd`, an optional stored home in the same form; absent means the default (`.`, or a file agent's file's directory) (docs/agent-home.md)
- It belongs to the conversation, not the session, so it survives a restart, a resume and a switch, and fx-macroscope can show it for an inactive conversation
- **`cwd_id`** (since 5.0.0; `repair::CwdId`): beside `cwd`, and only when `cwd` is not the microspace's root, the working directory's identity (`dir_id`, a `FileId`) and the names of its entries (`children`, sorted, at most 64), so that a folder conversation can be re-paired when its folder moves or is renamed. Optional, and read leniently: absent or not in the form reads as no record. See [file-sessions.md](file-sessions.md), "Re-pairing"
- **`cwd_proposal`** (since 5.0.0; `repair::CwdProposal`): `{"path":REL_OR_ABS,"at":RFC3339}`, written by the harness when `cwd` is gone and a folder with the same names (`cwd_id.children`) was found; removed when the conversation is relinked, or when the folder at `cwd` is back. A front end that accepts it sends a `relink` with `path`. Optional; `meta.json` stays version 2


## A file agent's home

A folder conversation's working directory starts at its folder (`.` for the microspace's own). A file agent (docs/file-sessions.md) has no folder of its own, so it has a home: **its file's directory**, in the form above (`docs` for `docs/notes.md`; `.` for a file in the root).

- **Set by the harness** (miha), at the agent's start and at every resume
- **A launch's `--cwd` outranks it:** when the agent is started with one, that is the working directory, not the home
- **A directory that is gone changes nothing:** the working directory stays as it was
- **It follows a moved file** (a rename or a re-pairing, so the file's directory changes), unless the agent has `cd`'d elsewhere: a working directory that is no longer the home it was given is the agent's own choice, and stays
- **No wire change:** it is the same `cwd` in `meta.json`, the same `cwd-changed` event (a later move sends one; the start sends none, as the harness stores the home quietly before the hello, which carries the `cwd`) and the same `shell` gate; a reader needs nothing


## The `cwd-changed` event

An outbound event of the front-end protocol (fx-microharness's [protocol.md](../../../microagent/fx-microharness/docs/protocol.md)), additive under protocol version 2 as `narration` was:

```json
{"type":"cwd-changed","cwd":"docs"}
```

- `cwd` is the current conversation's working directory, in the form above
- Sent after every `conversation-changed`, at a session's start and on every switch (`/switch-convo`, `/new-convo`, `/convo`), so a client always knows the new conversation's directory
- Sent again whenever it changes: a top-level `cd` in `run-shell`, or the human's `$ cd` / `$$ cd`, which share it
- **Only a command that ended elsewhere than it started moves it** (the rule the harness follows): it compares where the command finished with the directory the call started in (the `cwd` sent with it), not with the conversation's current directory. A command that never moved therefore cannot undo another's `cd`; when two commands both `cd`, the last to end wins. This matters because several `run-shell` calls may be in flight at once, on sandboxed shells only, up to the existing cap (`run-shell-unsandboxed` never runs beside another call), and a call naming a shell that a call in flight also named waits for it (docs/shells.md)
- **`home`** (since v6.8.0, optional): the agent's home in the same form, sent with every `cwd-changed`, the default too (`.` for a folder agent, the file's directory for a file agent), so a front end has both together and needs no new event: `{"type":"cwd-changed","cwd":"tools/fx-x/docs","home":"tools/fx-x"}`. Absent from a MICA older than the home; a client that doesn't know it ignores it (docs/agent-home.md)
- A client that does not know the type skips it (`Event::Unknown`)
- The catalog ([protocol-catalog.jsonl](protocol-catalog.jsonl)) and the record streams ([fixtures/](fixtures/)) show it: at the root, below it, and after each switch


## The `shell` gate

The human's `$` and `$$` lines run in the front end, through the harness's `shell` gate, and they share the conversation's working directory. So the gate carries it both ways:

```json
{"type":"shell","command":"ls","shared":false,"cwd":"docs"}
{"type":"shell","command":"cd fixtures","output":"","code":0,"cwd":"docs/fixtures"}
{"type":"shell","command":"cd /tmp","output":"","code":0,"cwd_outside":"/private/tmp"}
```

- **The request's `cwd`** (`GateRequest::Shell`) is where the front end runs the line: the conversation's working directory, in the form above. It is required
- **The reply's `cwd`** (`GateReply::Shell`) is where the line's shell finished, inside the microspace, in the form above
- **The reply's `cwd_outside`** is where it finished when that is outside the microspace: the absolute `pwd -P`, for the harness to refuse (a notice to the human only)
- **Neither** (not known): the harness keeps the current directory
- The two reply fields mean what they mean on fx-microtoolbox's run-shell reply, and the harness takes both replies through the same function
- The two reply fields are omitted when None

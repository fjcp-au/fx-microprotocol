# Browsing a window's disk

The phone runs nothing and reads nothing on the Mac's disk, so two requests ask the window's harness (maha) to read for it: a folder's entries, and an asleep conversation's record. Module `microprotocol::browse`; fixture `docs/fixtures/browse.jsonl`. Design: fx-agents-arch `docs/phone-concept-design.md`. Since fx-microprotocol v1.102.0.

Additive: new requests and answers only, no change to an existing frame. A decoder that does not know them need not rebuild to keep working.


## Frames

Requests carry `req`, and each answer echoes it, as the macro harness's other requests do. Each answer goes to the requester only.

| Request                | Fields                                             | Answer         | Answer's fields                              |
| ---------------------- | -------------------------------------------------- | -------------- | -------------------------------------------- |
| `list-dir`             | `microspace`, `path?`, `dot_files?`, `heads?`      | `dir-listing`  | `microspace`, `path`, `entries`              |
| `conversation-history` | `conversation`, `microspace?`, `before?`, `limit?` | `history-page` | `conversation`, `entries`, `before?`, `more` |

A refusal to either is `{"type":"browse-refused","req":R,"reason":REASON,"message":TEXT}`.


## `list-dir`

- **`microspace`:** the base, a location as `microspaces` items carry it: relative to the macrospace's root, or absolute for a scratch or anonymous one. `.` is the macrospace's own root. The base need not hold a `.microspace/`: the Files tab walks every folder of the tree, so every folder is a base
- **`path`:** the folder, relative to the base, in working-directory form (`docs/working-directory.md`: `/`-separated, no `.` or `..` parts, no leading `/`); `.` or absent is the base itself. An absolute path or one that climbs out of the base is refused (`bad-path`)
- **`dot_files`:** `false` or absent leaves out every name starting with `.`
- **`heads`:** `false` or absent sends no `head`; `true` asks for one on each file entry
- **`entries`:** each has `name`, `kind`, `size` and `modified`, and a file may have `head`
  - `kind` is `folder`, `microspace` (a folder holding a `.microspace/`) or `file` (anything else, a link to a file included); an unknown kind reads as `other`, drawn as a file
  - `size` is a file's bytes, 0 for a folder
  - `modified` is offset-aware (`2026-11-14T21:20:05+11:00`); empty when the harness could not read it
  - `head` (only when `heads` is set) is the file's first 1024 bytes (`HEAD_BYTES`), decoded as UTF-8 with bad bytes read as U+FFFD as `String::from_utf8_lossy` does, and a character the read split dropped
    - absent for a folder and for an empty file
    - absent from an older harness: a client then has no text for the file
    - `microprotocol::browse::head_of` is the one decode, for the harness to use
    - the client owns what a head becomes (a note's title), so every front end titles a file alike
  - order: folders and microspaces first, then files, each group by name, case-insensitive
- **The bound:** the resolved folder (links followed) must lie inside the window's macrospace; in a "(no macrospace)" window, inside that window's folders. Otherwise `outside`
- **When a client asks:** when a folder is opened, on pull to refresh, and again after `microspaces-changed` or a file session's `file-moved`. The harness does no file watching for it

```json
{"type":"list-dir","req":"r2","microspace":"fx-microprotocol","path":"docs","dot_files":true}
{"type":"dir-listing","req":"r2","microspace":"fx-microprotocol","path":"docs","entries":[{"name":"fixtures","kind":"folder","size":0,"modified":"2026-11-14T21:20:05+11:00"}]}
```


## `conversation-history`

- **`conversation`:** the conversation's directory name under `agents/` (`convos/` when no `agents/` exists), as `conversations` items give it
- **`microspace`:** whose `agents/` (else `convos/`) holds it, a location as above. Optional; absent, the harness looks in the microspaces its window serves. Conversation names are timestamps, so two microspaces can hold the same one: a client that knows the microspace names it
- **`entries`:** the conversation's **current segment**, as a replay is (`docs/segment-format.md`, "Replay and the divider"): each entry as a replay's `history` event carries it, with the same field cap and without `native`. Never an earlier segment
- **Paging:** newest page first, each page's entries oldest first, so a client prepends each page it gets
  - `limit` entries wanted; 0 or absent is `[agent] replay-entries`; a page never starts inside an assistant turn, as a replay's tail does
  - `before` in the request is the previous answer's `before`; absent, the newest page
  - `before` in the answer is an opaque cursor for the next, older page; absent when `more` is false
  - `more` says whether older entries remain
- **Read from disk:** the harness reads the record; no session need run. It is for an asleep conversation; for one with a session, a client uses that session's replay
- **Refusals:** an unknown conversation, or one outside the window's bounds, is `not-found` or `outside`; a `before` the harness did not give for that conversation is `bad-cursor`

```json
{"type":"conversation-history","req":"r7","conversation":"2026-11-14-060509+1100","limit":2}
{"type":"history-page","req":"r7","conversation":"2026-11-14-060509+1100","entries":[{"kind":"user","seq":3,"at":"2026-11-14T06:10:00+11:00","text":"And the proxy?"},{"kind":"assistant","seq":4,"at":"2026-11-14T06:10:05+11:00","text":"Its own suite.","calls":0}],"before":"c3","more":true}
```


## Refusals

| `reason`       | When                                                                         |
| -------------- | ---------------------------------------------------------------------------- |
| `outside`      | the folder, or the conversation's microspace, is outside the window's bounds |
| `not-found`    | no such folder, or no such conversation                                      |
| `not-a-folder` | `path` names a file                                                          |
| `bad-path`     | `path` is absolute or climbs out of the base                                 |
| `bad-cursor`   | `before` is not a cursor given for this conversation                         |
| `failed`       | the disk said no; the message says what                                      |

A reason this build doesn't know reads as `Other`.


## Wire policy

Every field a client may omit is optional on decode (`path`, `dot_files`, `heads`, `microspace`, `before`, `limit`, an entry's `size`, `modified` and `head`); the fields a decoder requires are listed in `tests/browse.rs`, which fails when one is added (`docs/wire-policy.md`). Decoders that must rebuild: none to keep working. The macs Swift `MicroProtocol` and isos adopt the frames before they ship against them.

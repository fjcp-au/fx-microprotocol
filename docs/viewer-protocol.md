# The viewer protocol

How a viewer session's parts talk: the frames of the macro harness's `viewer` session kind, MICA's `open-file-viewer` event, and the harness's `harness` line to MICA. The serde types are `crates/microprotocol/src/viewer.rs` and `ui_events.rs`; the fixtures are `docs/fixtures/viewer.jsonl` and `docs/protocol-catalog.jsonl`. The design behind it is fx-agents-arch's `docs/viewer-sessions-design.md`. Since fx-microprotocol v1.74.0.


## The parts

- **A viewer session** is a read-only view of one file, for the human; no model sees what it shows
- **The view-file process** (`fx-microtoolbox --open-file-viewer`) reads the file under the microspace's `[toolbox]` rules, watches it, and sends it again when it changes
- **The macro harness** owns the session: it spawns the process, relays its frames to every watcher and the watchers' frames to it, untouched, and keeps no copy of the content
- **A front end** draws what it is sent, and asks for the files the document links to

```
front end  ◀── event {payload: frame} ──  harness  ◀── frame, a JSON line (stdout) ──  process
front end  ──  input {payload: frame} ──▶ harness  ──  frame, a JSON line (stdin)  ──▶ process
```

- **Harness and process:** one JSON object per line, UTF-8, `\n`-terminated, on the process's standard output (down) and standard input (up); its standard error is free text
- **Harness and front ends:** the same frames, in the harness protocol's `event` and `input` payloads
- **Additive, as every wire here:** a reader skips a frame `type` it doesn't know and ignores a field it doesn't know; `viewer::Event` decodes an unknown down frame as `Unknown`


## Starting a viewer

**From a front end,** the harness protocol's `start`, with the kind's payload (`viewer::Start`):

```json
{"type":"start","kind":"viewer","location":"_common/fx-agents-arch","payload":{"path":"docs/images/concepts.svg"}}
```

- `path`: the file, relative to the start's `location`, `/`-separated
- The location, the microspace it belongs to and what the harness refuses (a file outside every microspace, a second viewer of an open file) are the harness's own, in its protocol

**From MICA,** for `/open-file-viewer`, the `open-file-viewer` event on MICA's JSONL stream (`ui_events::Event::OpenFileViewer`):

```json
{"type":"open-file-viewer","path":"docs/images/concepts.svg"}
```

- `path`: the file, relative to the microspace root, `/`-separated, with no `.` or `..` parts. MICA has resolved it (relative to the conversation's working directory, as its file tools do) and checked that it exists inside the microspace
- `window` (optional boolean, default false; the `viewer-window` feature): true asks for the viewer in a new window of its own, in every app that shows windows; false is beside the agent's transcript. It is left out when false, so an older harness or app sees today's line
- The harness, which reads MICA's events, starts a viewer session for it in that MICA's microspace; any other client skips the event
- MICA sends it only under a harness that offers viewers (below)


## The "you're under a harness" line

A harness that spawns MICA writes one line to MICA's standard input first, before it answers any gate (`ui_events::Request::Harness`):

```json
{"type":"harness","features":["viewer"],"version":"0.17.0"}
```

- `features`: what this harness does with MICA's events. `viewer` (`HARNESS_FEATURE_VIEWER`): it starts a viewer session for each `open-file-viewer`. `viewer-window` (`HARNESS_FEATURE_VIEWER_WINDOW`, since v8.25.0): it also acts on `window` of an `open-file-viewer`, by telling every app to show the viewer in a new window. `conversation-deleted` (`HARNESS_FEATURE_CONVERSATION_DELETED`, since v1.76.0): it ends the session when MICA says its current conversation was deleted (docs/conversation-deleted.md). `editor` (`HARNESS_FEATURE_EDITOR`, since v1.90.0): it starts an editor session for each `open-file-editor`, and sends the `editors` line (docs/editor-protocol.md). `start-agent` (`HARNESS_FEATURE_START_AGENT`): it starts an agent for each `start-agent`, lists agents for each `list-agents`, and answers each by `req` (docs/agent-starting.md)
- `version`: the harness's own, for diagnostics; optional
- `fenced_links` (since v8.10.0): the path-only links fenced for the harness's processes, each as its declared path; left out when empty, and sent again whenever the set changes (docs/nofollow.md, "The fenced set")
- It answers no gate and gets no answer, as `replay` and `replay-more`
- **Without it, MICA refuses `/open-file-viewer`,** saying that viewers need the macro harness: no line means no harness (a terminal, a direct connection); a line without `viewer` means a harness that has none
- **Why a line, not an environment variable:** a variable set at spawn is inherited by everything MICA runs (its tools, a MICA started from a shell tool), each of which would believe a harness was reading its events; a line reaches the one process the harness spawned. It also names features, so MICA refuses cleanly what the harness doesn't offer instead of sending an event nobody reads


## Frames down: process to harness to front ends

`viewer::Event`. Every frame that answers a frame from a front end echoes that frame's `tag` (omitted when empty), so the harness can send the answer to the watcher that asked; a frame with no `tag` is for every watcher.

### `viewer-state`

```json
{"type":"viewer-state","state":"ok"}
{"type":"viewer-state","state":"missing","detail":{"message":"File removed"}}
{"type":"viewer-state","state":"refused","detail":{"message":"the sandbox rules refuse this file","rule":"deny read ~/.ssh/**"}}
{"type":"viewer-state","state":"too-large","detail":{"message":"61.3 MB is over the 50 MiB cap","size":61300000,"cap":52428800}}
```

Whether the file can be shown. It is the process's first frame, is sent again on every change of state, and comes first in the answer to a `viewer-refresh`.

| `state`     | Meaning                                                                              | `detail`                 |
| ----------- | ------------------------------------------------------------------------------------ | ------------------------ |
| `ok`        | the file is being shown: its content follows                                         | none                     |
| `missing`   | no such file (deleted, or never there); `ok` follows if it comes back                | `message`                |
| `refused`   | the `[toolbox]` rules refuse it                                                      | `message`, `rule`        |
| `too-large` | it is over the cap (`viewer::SIZE_CAP_BYTES`, 50 MiB)                                | `message`, `size`, `cap` |
| `error`     | anything else that stops it being read; also how a state newer than the reader reads | `message`                |

`detail` is an object, each field only when known (omitted whole when empty):

- `message`: a sentence for the human, safe to show as it is
- `rule`: for `refused`, the rule that refused it, as the sandbox words it
- `size`, `cap`: for `too-large`, the file's size and the cap, in bytes

### `viewer-content`

```json
{"type":"viewer-content","seq":2,"path":"docs/technical-design.md","media_type":"text/markdown","size":9,"sha256":"2c1f01e3…","modified":"2026-11-10T21:15:40+11:00","chunk":0,"chunks":1,"data":"IyBEZXNpZ24K"}
```

The file, in chunks.

- `seq`: which reading of the file this is: 1 for the first, one more for each change sent. The answer to a `viewer-refresh` resends the current reading under its own `seq`, so a front end that already holds that `seq` whole may drop it
- `path`: the file, relative to the microspace root
- `media_type`: what the file is (below)
- `size`: the whole file's size, in bytes
- `sha256`: the whole file's SHA-256, as lower-case hex
- `modified`: when it was last modified, RFC 3339 with its offset
- `chunk`, `chunks`: this chunk's index, from 0, and how many there are (`viewer::chunk_count`: 1 or more; an empty file is one chunk with empty `data`)
- `data`: the chunk's bytes as base64 (the standard alphabet, padded); each chunk holds up to 1 MiB of the file (`viewer::CHUNK_BYTES`), so one big file can't hold up a session's other traffic
- **Reassembly:** every chunk of a `seq` carries the same fields but `chunk` and `data`, and they come in order. A chunk of a newer `seq` before the last one finished means the file changed mid-send: drop the unfinished one
- Sent only while the state is `ok`

### `viewer-resource` and `viewer-resource-failed`

```json
{"type":"viewer-resource","id":"r1","path":"images/concepts.svg","media_type":"image/svg+xml","data":"PHN2Zy…"}
{"type":"viewer-resource","id":"r4","path":"images/big.png","media_type":"image/png","chunk":1,"chunks":2,"data":"AAAA"}
{"type":"viewer-resource-failed","id":"r2","reason":"refused","detail":{"message":"outside the microspace"},"tag":"c2"}
```

The answer to a `viewer-resource-request`: the linked file, or why not.

- `id`, `path`, `tag`: the request's, as they were sent
- `media_type`, `data`: as for the content
- `chunk`, `chunks`: as for the content, for a resource over 1 MiB; `chunk` is omitted when 0 and `chunks` when 1, so a small resource is one frame without either
- `reason`: a `viewer-state` state, never `ok`; `detail` as there. A link that leaves the microspace is `refused`
- The cap is the document's: a larger resource fails as `too-large`
- A resource the process has served is watched too: when it changes, the process sends the document again (a new `seq`), and the front end asks for its resources afresh

### `viewer-link`

```json
{"type":"viewer-link","id":"w1","target":"z/AAA.md","path":"x/y/z/AAA.md","tag":"c2"}
{"type":"viewer-link","id":"w2","target":"AAA.md","matches":["x/y/w/AAA.md","x/y/z/AAA.md"]}
{"type":"viewer-link","id":"w3","target":"nowhere.md"}
```

The answer to a `viewer-link-request`: which file a wiki link names.

- `id`, `target`, `tag`: the request's, as they were sent
- `path`: the one match, relative to the microspace root (not the document's folder, and not the work tree root links resolve within), so a front end opens it as any other path
- `matches`: instead of `path` when the target is ambiguous, two or more, sorted
- neither: no file matches
- What a match is: the process's rule, in fx-microtoolbox's `docs/technical-design.md`, "Wiki links"

### Media types

`media_type` is an IANA media type, from the file's extension and then a sniff of its first bytes. The front end picks the viewer by it. (The design's field was `type`; a frame's `type` is its name, so the field is `media_type`.)

| `media_type`                                                                     | Viewer                     |
| -------------------------------------------------------------------------------- | -------------------------- |
| `application/pdf`                                                                | PDF                        |
| `image/png`, `image/jpeg`, `image/gif`, `image/heic`, `image/tiff`, `image/webp` | image                      |
| `image/svg+xml`                                                                  | SVG (the web view)         |
| `text/html`                                                                      | HTML (the web view)        |
| `text/markdown`                                                                  | Markdown                   |
| anything else; `application/octet-stream` when the process can't tell            | the catch-all (Quick Look) |

The named ones are `viewer::TYPE_*`. The set is open: the process gives the best type it knows (a stylesheet a page links to is `text/css`), and a front end sends what it has no viewer for to the catch-all.


## Frames up: front end to harness to process

`viewer::Input`. `tag` is opaque and optional on both, echoed on the answer.

```json
{"type":"viewer-resource-request","id":"r1","path":"images/concepts.svg"}
{"type":"viewer-link-request","id":"w1","target":"z/AAA.md"}
{"type":"viewer-refresh","tag":"c2"}
```

- **`viewer-resource-request`:** a file the document links to
  - `id`: the front end's own, echoed on the answer; unique among that front end's open requests
  - `path`: relative to the document's folder, `/`-separated, as the document wrote it, percent-decoded. `..` parts are allowed (`../images/logo.svg`); the process resolves it and refuses what leaves the microspace or its rules
- **`viewer-link-request`:** which file a `[[wiki link]]` names
  - `id`: as for a resource request
  - `target`: the link's file part as written, percent-decoded, without `|label` or `#heading`; a path ending, or `$/` and a path from the root
- **`viewer-refresh`:** send the state again and, when it is `ok`, the content: for a front end that joined late or lost it. The harness keeps no copy, so a late joiner asks
- The names of the frames up are `viewer::INPUT_TYPES`
- The process refuses any other frame; there is none that writes, and none that closes


## Closing

There is no closing frame, on any of these wires.

- **Only a front end closes a viewer,** with the harness protocol's `stop` of its session: the human's own act
- **Nothing from an agent or from MICA may:** MICA has `open-file-viewer` and no counterpart, no slash command or tool closes one, and the harness never stops a viewer for an agent or when the session that opened it ends
- **The process ends** when its standard input closes, as every instance of the harness's does


## Versions

| What                                                                          | Since                   |
| ----------------------------------------------------------------------------- | ----------------------- |
| the `viewer` frames (`viewer.rs`)                                             | fx-microprotocol 1.74.0 |
| `open-file-viewer` (JSONL protocol 2, an addition; `open-file` before 1.90.0) | fx-microprotocol 1.74.0 |
| `window` on `open-file-viewer`, and the `viewer-window` feature               | fx-microprotocol 8.25.0 |
| the inbound `harness` line (JSONL protocol 2 too)                             | fx-microprotocol 1.74.0 |
| the `conversation-deleted` feature and event                                  | fx-microprotocol 1.76.0 |
| the `editor` feature (docs/editor-protocol.md)                                | fx-microprotocol 1.90.0 |

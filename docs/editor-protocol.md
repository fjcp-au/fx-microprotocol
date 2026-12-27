# The editor protocol

How an editor session's parts talk: the frames of the macro harness's `editor` session kind, MICA's `open-file-editor` event, and the harness's `editors` line to MICA. The serde types are `crates/microprotocol/src/editor.rs` and `ui_events.rs`; the fixtures are `docs/fixtures/editor.jsonl` and `docs/protocol-catalog.jsonl`. The design behind it is fx-agents-arch's `docs/editor-sessions-design.md`; this spec wins where the two differ (see "Differences from the design"). Since fx-microprotocol v1.90.0.


## The parts

- **An editor session** is a text editor on one file, for the human; no model reads or types into it
- **The editor process** (`fx-microtoolbox --open-file-editor`) holds the text: it reads the file under the microspace's `[toolbox]` rules, applies the writer's edits, numbering each state of the text with a revision (`rev`), saves (autosave), and watches the file for changes from elsewhere
- **The macro harness** owns the session: it spawns the process and relays the frames both ways, untouched, keeping no copy of the text. It also decides which watcher is the **writer**: it sends each watcher its role, and passes on the writer's edits, saves and resolves alone
- **A front end** draws the text and sends the writer's edits; it never reads or writes the file itself

```
front end  ◀── event {payload: frame} ──  harness  ◀── frame, a JSON line (stdout) ──  process
front end  ──  input {payload: frame} ──▶ harness  ──  frame, a JSON line (stdin)  ──▶ process
```

- **Harness and process:** one JSON object per line, UTF-8, `\n`-terminated, on the process's standard output (down) and standard input (up); its standard error is free text
- **Harness and front ends:** the same frames, in the harness protocol's `event` and `input` payloads
- **The harness's own frames:** `editor-role` (down, to one watcher) and `editor-take-over` (up, from one); neither reaches the process
- **Additive, as every wire here:** a reader skips a frame `type` it doesn't know and ignores a field it doesn't know; `editor::Event` decodes an unknown down frame as `Unknown`, and an unknown state, origin, reason or role as the catch-all named below


## Text and offsets

- **The text on the wire is the editor's:** UTF-8, with `\n` line ends. The process keeps the file's own line ends (LF or CRLF), its byte-order mark (if any), its final newline (or its absence) and its permissions, and converts on saving
- **Offsets are UTF-16 code units**, as Swift's text views count them: `é` is 1, `👋` is 2. An offset inside a character (between a surrogate pair's halves) is invalid
- **A change** is `{from, to, text}`: the text in `from..to` replaced with `text` (empty, or omitted, for a deletion; `from` = `to` for an insertion)
- **A step** is a list of changes, **applied in order**, each against the text the one before left (not all against the step's base). `editor::apply_changes` is the reference; `editor::utf16_len` and `editor::byte_index` convert
- **The cap:** a file over 5 MiB (`editor::SIZE_CAP_BYTES`) isn't opened
- **Chunks:** a whole text (`editor-content`, `editor-merge`, `editor-resolve`) goes in chunks of up to 1 MiB of UTF-8 (`editor::CHUNK_BYTES`), never splitting a character (`editor::chunks`); an empty text is one chunk with empty `data`. Every chunk of one text carries the same fields but `chunk` and `data`, and they come in order; a chunk 0 before the last one finished starts afresh


## Starting an editor

**From a front end,** the harness protocol's `start`, with the kind's payload (`editor::Start`):

```json
{"type":"start","kind":"editor","location":"_common/fx-agents-arch","payload":{"path":"docs/editor-sessions-design.md"}}
```

- `path`: the file, relative to the start's `location`, `/`-separated
- The requester is the editor's first watcher, and its writer. What the harness refuses (a file outside every microspace) and joins (a file with an editor open already) is its own, in its protocol

**From MICA,** for `/open-file-editor`, the `open-file-editor` event on MICA's JSONL stream (`ui_events::Event::OpenFileEditor`):

```json
{"type":"open-file-editor","path":"docs/editor-sessions-design.md"}
```

- `path`: relative to the microspace root, `/`-separated, with no `.` or `..` parts; MICA has resolved it (relative to the conversation's working directory) and checked that it exists inside the microspace
- MICA sends it only under a harness whose `harness` line names the `editor` feature (`HARNESS_FEATURE_EDITOR`); without it, `/open-file-editor` is refused, as `/open-file-viewer` is without `viewer`
- The harness starts an editor session for it with no watcher, as for `open-file-viewer`; the first watcher to attach becomes the writer


## The `editors` line to MICA

A harness offering `editor` tells each MICA it runs which files of its microspace are open in editors (`ui_events::Request::Editors`):

```json
{"type":"editors","paths":["docs/editor-protocol.md","src/editor.rs"]}
{"type":"editors","paths":[]}
```

- `paths`: the whole set, each relative to the microspace root (as `open-file-editor` names it), sorted; empty when none is open (a missing `paths` reads as empty)
- Sent after the `harness` line when an editor is open, and again whenever the set changes; it answers no gate and gets no answer
- MICA's writing tools (`edit-file`, `write-file`) add a note to their result when they write one of these files; the write goes ahead, and the editor takes it in (or merges)


## Frames down: process to harness to front ends

`editor::Event`. A frame that answers a frame from a front end echoes that frame's `tag` (omitted when empty), so the harness can send the answer to the watcher that asked; a frame with no `tag` is for every watcher.

### `editor-state`

```json
{"type":"editor-state","state":"ok","rev":1,"saved_rev":1}
{"type":"editor-state","state":"merging","detail":{"message":"Changed on disk while your edits waited"},"rev":5,"saved_rev":4}
{"type":"editor-state","state":"read-only","detail":{"message":"the sandbox rules don't let this microspace write it","rule":"deny files-write $/docs/"},"rev":7,"saved_rev":7}
```

What the editor can do now. It is the process's first frame, is sent again on every change of state, and comes first in the answer to an `editor-refresh`.

- `rev`: the text's revision: 1 for the text as first read, one more for each step of edits and each resolved merge; **0 while the process holds no text** (refused, not text, too large, missing at opening)
- `saved_rev`: the revision the file on disk holds; below `rev` while edits wait to be saved (the row's waiting mark). `editor-saved` moves it on between states
- **The content follows** whenever `rev` is above 0

| `state`       | Meaning                                                                                                             | `detail`                 | Edits |
| ------------- | ------------------------------------------------------------------------------------------------------------------- | ------------------------ | ----- |
| `ok`          | editing, saving and watching as usual                                                                               | none                     | yes   |
| `missing`     | no such file (removed, or never there); with a text held, `editor-save` writes it back (Save Again), autosave never | `message`                | yes   |
| `refused`     | the `[toolbox]` rules refuse to let it be read                                                                      | `message`, `rule`        | no    |
| `read-only`   | shown, but the rules don't let the microspace's AI write it                                                         | `message`, `rule`        | no    |
| `not-text`    | not UTF-8 text (binary, another encoding): offer a viewer                                                           | `message`                | no    |
| `too-large`   | over the 5 MiB cap: offer a viewer                                                                                  | `message`, `size`, `cap` | no    |
| `merging`     | changed on disk while edits waited: a merge waits (below), autosave paused                                          | `message`                | no    |
| `save-failed` | the last save failed; the edits are kept, and the next edit or `editor-save` tries again                            | `message`                | yes   |
| `error`       | anything else; also how a state newer than the reader reads                                                         | `message`                | no    |

`detail` is the viewer's (`viewer::Detail`): an object, each field only when known (omitted whole when empty): `message`, a sentence for the human; `rule`, the rule as the sandbox words it; `size` and `cap`, in bytes. "Edits" is `State::editable`: whether an `editor-edit` is applied in that state.

### `editor-content`

```json
{"type":"editor-content","rev":1,"path":"docs/notes.md","media_type":"text/markdown","length":8,"size":8,"sha256":"365d0b84…","modified":"2026-11-12T23:40:00+11:00","chunk":0,"chunks":1,"data":"# Notes\n"}
```

The whole text, in chunks: on opening, after a merge is resolved, and in answer to an `editor-refresh` (for a late watcher, or a writer resyncing). A front end replaces its text with it, and its undo history starts afresh.

- `rev`: the text's revision
- `path`: the file, relative to the microspace root
- `media_type`: what the file is, for the front end's highlighting (`text/markdown`, `text/x-rust`, `text/plain`); the front end may go by the extension instead
- `length`: the whole text's length in UTF-16 code units, to check the reassembly against
- `size`, `sha256`, `modified`: the file on disk as the process last read or wrote it: its size in bytes, its SHA-256 (lower-case hex) and when it was modified (RFC 3339, with its offset). They describe the file, not the text: a CRLF file's text is shorter than its size
- `chunk`, `chunks`, `data`: as above

### `editor-changes`

```json
{"type":"editor-changes","rev":2,"base_rev":1,"changes":[{"from":8,"to":8,"text":"Hello, wörld 👋\n"}],"origin":"writer"}
{"type":"editor-changes","rev":4,"base_rev":3,"changes":[{"from":21,"to":21,"text":"Agent line.\n"}],"origin":"disk"}
```

One step of edits, for every watcher: `rev` is always `base_rev` + 1, and a watcher applies the `changes` to its text at `base_rev`.

- `origin`: `writer`, the writer's `editor-edit`; `conversation`, the file's conversation's (MICA in file mode, through the harness: docs/file-sessions.md), which the writer's front end records as one undo group ("Undo Conversation Edit") and otherwise takes in as it does a change from disk; `disk`, a change on disk from elsewhere, taken in as edits so that each view keeps its cursor and scroll position (an unknown origin reads as `disk`: not the writer's)
- **The writer's own edits come back** as its confirmation: it has applied them already, and checks each `writer` step off its queue of unconfirmed edits (below)

### `editor-saved`

```json
{"type":"editor-saved","rev":3,"sha256":"2dc13e92…","modified":"2026-11-12T23:40:05+11:00"}
```

The file on disk now holds `rev`'s text (`saved_rev` = `rev`): after a save (autosave, or the answer to an `editor-save`, echoing its `tag`), and after a change from elsewhere was taken in as edits. `sha256` and `modified` are the file's.

- **Every `editor-save` is answered,** echoing its `tag`, and a harness handing over the writer's role waits for that answer:
  - `editor-saved` when it was saved, or when nothing needed saving: nothing waiting, or a `read-only` editor (nothing is written); either repeats the current revision
  - `editor-state` `save-failed` when the save failed
  - `editor-state` `merging` while a merge waits: nothing is saved until the `editor-resolve`, so neither of the others would be true
  - `editor-state` `missing` for a save with `if_present` when the file is gone: nothing is written, the text is kept
- **A disk change that only alters the line ends or the byte-order mark** sends `editor-saved` alone, for the current revision (with the file's new `sha256`): the text is the same, so there are no `editor-changes` and `rev` doesn't move

### `editor-merge`

```json
{"type":"editor-merge","yours_rev":5,"sha256":"85f8682d…","modified":"2026-11-12T23:41:00+11:00","length":41,"differences":[{"yours":{"from":0,"to":11},"disk":{"from":0,"to":8}},{"yours":{"from":24,"to":36},"disk":{"from":21,"to":41}}],"chunk":0,"chunks":1,"data":"# Notes\nHello, world\nAgent line, edited.\n"}
```

The disk's text and the differences, for the side-by-side merge: sent after `editor-state` `merging`, and again in answer to an `editor-refresh` while the merge waits. A newer one (the file changed again) replaces it.

- `yours_rev`: the editor's text the differences were worked out against (the current `rev`: no edits are applied while merging)
- `sha256`, `modified`: the disk's file; `editor-resolve` names the merge by this `sha256`
- `length`: the disk's text's length in UTF-16 code units
- `differences`: in order, never overlapping, at least one. Each is `{yours: {from, to}, disk: {from, to}}`, spans of whole lines in the two texts (starting at a line's start, ending after a `\n` or at the text's end); an empty span is where the other side's lines would go. The process works them out once, so every view shows the same ones
- `chunk`, `chunks`, `data`: the disk's text, as above; every chunk carries the same `differences`

### `editor-edit-refused`

```json
{"type":"editor-edit-refused","reason":"stale","base_rev":3,"rev":4,"tag":"e1"}
```

An `editor-edit` that was not applied, echoing its `base_rev` and `tag`; `rev` is the text's revision now.

| `reason`       | Why                                                                              |
| -------------- | -------------------------------------------------------------------------------- |
| `stale`        | `base_rev` is not the text's revision: a change from elsewhere was applied first |
| `invalid`      | a change's offsets fall outside the text, inside a character, or run backwards   |
| `not-editable` | the state takes no edits (`read-only`, `merging`, no text: the table above)      |
| `error`        | anything else; also how a newer reason reads                                     |

**The writer resyncs:** it drops its unconfirmed edits and sends `editor-refresh`, whose content replaces its text. (A writer that would rather keep them may apply them afresh, against the new text, as new edits.)

### `editor-selection`

```json
{"type":"editor-selection","rev":7,"selection":{"from":11,"to":23},"origin":"writer"}
{"type":"editor-selection","rev":8,"selection":{"from":11,"to":26},"origin":"conversation"}
```

The selection, set, for every watcher: by the writer as it moves (`origin` `writer`), or by the file's conversation, to show the human a place (`conversation`: the front end selects it and scrolls to it). Since v1.94.0.

- `selection`: `{from, to}` in `rev`'s offsets; `from` = `to` is the cursor
- **Sent only when set:** edits move the selection, and every watcher (the process too) maps it through them itself (`editor::map_span`)
- **In the answer to an `editor-refresh`,** last, while one is set (tagged, `origin` as it was set)

### `editor-role`

```json
{"type":"editor-role","role":"writer"}
{"type":"editor-role","role":"reader"}
```

**The harness's own, to one watcher:** whether it is the writer. Sent when it attaches (with the kind's catch-up) and whenever its role changes; the process never sends it. A `reader` shows the text read only, with Take Over; an unknown role reads as `reader`.

### `editor-refreshed`

```json
{"type":"editor-refreshed","rev":7,"tag":"mica/f1"}
```

**The end of an `editor-refresh`'s answer,** to the watcher that asked (its `tag`): sent last, after the state, the content, a waiting merge and a set selection, so the asker knows the answer is whole without waiting on a timer. `rev` is the text's, as the answer gave it. An older reader skips it. Since v1.95.0.

### `editor-retargeted`

```json
{"type":"editor-retargeted","from":"docs/notes.md","path":"docs/meeting-notes.md","rev":8,"tag":"h/m1"}
```

**The file moved, and the editor with it** (the answer to the harness's `editor-retarget`, to every watcher): `from` and `path` relative to the microspace root, `rev` the text's, unchanged. A front end shows the new path and keeps everything else: its text, revision, selection and undo. Any edits waiting are saved to the new path next (`editor-saved`); an `editor-state` follows if the rules there differ (a `read-only` folder). Since v1.95.0 (docs/file-sessions.md).

### `diagnostic`

```json
{"type":"diagnostic","text":"the viewer takes no editor-edit: write the file with write-file","tag":"mica/f9"}
```

**The harness's own, to the file's conversation only:** a `view-input` refused before it reached the process (a frame the view doesn't take, no view running), so MICA's tool stops waiting. `text` says why; `tag` is the refused frame's (omitted when empty). Since v1.95.0.


## Frames up: front end to harness to process

`editor::Input`. `tag` is opaque and optional on each, echoed on the answer.

```json
{"type":"editor-edit","base_rev":2,"changes":[{"from":15,"to":20,"text":"world"},{"from":20,"to":23,"text":""}]}
{"type":"editor-save","tag":"s1"}
{"type":"editor-save","tag":"h1","if_present":true}
{"type":"editor-resolve","sha256":"85f8682d…","data":"# My notes\nHello, world\nAgent line, edited.\n"}
{"type":"editor-refresh","tag":"c1"}
{"type":"editor-take-over","tag":"t1"}
{"type":"editor-selection","rev":7,"selection":{"from":11,"to":23}}
{"type":"editor-retarget","path":"docs/meeting-notes.md","tag":"h/m1"}
```

- **`editor-edit`:** the writer's step of edits, against `base_rev`. Applied when `base_rev` is the text's revision and the state takes edits: the process bumps `rev` and sends the step to every watcher as `editor-changes`, `origin` `writer`; otherwise `editor-edit-refused`
  - **The writer applies its edits at once,** keeps them in a queue until confirmed, and may send the next before the last is confirmed, against the revision it expects (`base_rev` + 1 for each sent)
  - Each edit restarts autosave's 1-second delay (`editor::AUTOSAVE_DELAY_MS`); a save in `save-failed` is tried again
  - **`origin`:** omitted for the writer's. The harness alone sets `conversation`, for the file's conversation's edit (`Input::from_conversation`), and drops any `origin` from a front end's (`Input::from_front_end`); the conversation's is applied whoever writes, and comes back as `editor-changes` origin `conversation` (docs/file-sessions.md)
- **`editor-selection`:** the writer's selection as it moves (or, with `origin` `conversation`, set by the harness alone, the file's conversation's), in `rev`'s offsets. The process keeps it, maps it through later edits, and sends it to every watcher as `editor-selection`; one for an older `rev` is mapped first, and one that falls outside the text is dropped
- **`editor-save`:** save now (⌘S, Save Again, closing); always answered (`editor-saved`, or `editor-state` `save-failed`, `merging` or, with `if_present`, `missing`: see `editor-saved`)
  - **`if_present`** (optional boolean, since 4.5.0; omitted when false): save only if the file is still on disk **at the moment of writing**, which the process checks itself, so it holds whatever its watcher has or hasn't seen yet. If the file is gone, the text and the revision are kept, nothing is written, and the answer is `editor-state` `missing` (with the `tag`). Omitted or false, the save writes a removed file back, as before (Save Again)
  - **The harness sets it on its own saves** (on a front end's `stop`, on a take-over, when the writer leaves) and passes a front end's `editor-save` on untouched; the process's own save when its input closes behaves as if it were set. Closing an editor on a file just moved to the Bin therefore doesn't put the file back
  - **Order:** the process must accept the field before the harness sends it: a process that doesn't know it ignores it, and writes the file back
- **`editor-resolve`:** the merged text, ending the merge: the whole text, in chunks (`chunk` omitted when 0 and `chunks` when 1, so a small one is a single frame). `sha256` is the `editor-merge`'s it resolves; a resolve of an older merge is dropped (the newer `editor-merge` is on its way). The process makes it the next revision, saves it, and sends `editor-content`, `editor-saved` and `editor-state` `ok` to every watcher. Keep All Mine, Take All from Disk, and a choice per difference are the front end's: each is a merged text
- **`editor-refresh`:** send the state again and, while there is a text, the content (and, while merging, the merge, and while one is set, the selection): for a late watcher, a writer resyncing, or the file's conversation reading. The harness keeps no copy, so a late joiner asks. `editor-refreshed` ends the answer
- **`editor-take-over`:** the harness's own, from a reader: make it the writer. The harness stops passing the old writer's frames, sends the process an `editor-save` of its own (with its own `tag`) and waits for the answer, whatever it is, then sends `editor-role` to both; a waiting merge passes to the new writer, which has its `editor-merge` already (a reader is sent it too). The process never sees it
- **`editor-retarget`:** the harness's own, to the process: the file moved to `path` (relative to the microspace root), by the file's conversation or from elsewhere. The process keeps its text, revision and selection, watches `path` from now on, answers `editor-retargeted` to every watcher, then saves any edits waiting to the new path (`editor-saved`). If the file at `path` differs from what it last saved, that is a change from elsewhere (below); if the rules there differ, a new `editor-state`. A front end never sends it: the harness refuses it (`Input::harness_only`)
- **Only the writer's** `editor-edit`, `editor-save`, `editor-resolve` and `editor-selection` are passed on (`Input::writer_only`); the harness drops a reader's. `editor-refresh` comes from any watcher, and the conversation's frames from the harness itself
- The process refuses any other frame


## Changes from elsewhere

The process watches the file's folder, and tells its own saves from others' by the file's SHA-256.

- **Nothing waiting** (`saved_rev` = `rev`): it reads the file, sends the difference as `editor-changes` `origin` `disk`, then `editor-saved` for the new revision
- **Edits waiting** (typed within the last second, or a failed save): `editor-state` `merging`, then `editor-merge`; autosave pauses until `editor-resolve`
- **The file removed:** `editor-state` `missing`; the text is kept. Autosave never recreates the file: only an `editor-save` (Save Again) writes it back, and not one with `if_present`, nor the process's own save at the end of its input. If the file returns, it is taken in as above and the state goes back to `ok`
- **Only the line ends or the byte-order mark changed:** `editor-saved` alone, `rev` unchanged (above)


## Closing

There is no closing frame, on any of these wires.

- **Only a front end closes an editor,** with the harness protocol's `stop` of its session: the human's own act. The harness asks the process to save first (`editor-save`), and with a merge waiting the front end resolves it first (Keep Mine and Close, Take Disk's and Close)
- **Nothing from an agent or from MICA may:** MICA has `open-file-editor` and no counterpart
- **The process ends** when its standard input closes, saving first what waits, but never recreating a file that is gone (as an `editor-save` with `if_present`)


## Differences from the design

The design's sketch (fx-agents-arch's `docs/editor-sessions-design.md`, "The wire") differs from this spec here:

- **`writer` left `editor-state`:** the process doesn't know the watchers, and the harness relays its frames untouched; the harness's own `editor-role` tells each watcher its role instead
- **`editor-merge` is flat:** the disk's `sha256`, `modified`, `length`, `chunk`, `chunks` and `data` sit at the top level, as in `editor-content`, not in a `disk` object; the differences are spans of whole lines, in UTF-16 offsets
- **`editor-resolve` names its merge** (`sha256`) and comes in chunks, as the texts down do
- **New: `editor-edit-refused`,** the answer to an edit not applied (the design's "refused if `base_rev` is stale")
- **New fields:** `length` on `editor-content` and `editor-merge`; `modified` on `editor-content` and `editor-merge`; `tag` where a frame answers one
- **`editor-saved` also follows a change from disk taken in as edits** (the file then holds that revision), and answers every `editor-save` but one in `save-failed` or `merging`
- **The cap is 5 MiB** (5,242,880 bytes), the design's "5 MB"


## Versions

| What                                                 | Since                   |
| ---------------------------------------------------- | ----------------------- |
| the `editor` frames (`editor.rs`)                    | fx-microprotocol 1.90.0 |
| `open-file-editor` (JSONL protocol 2, an addition)   | fx-microprotocol 1.90.0 |
| the inbound `editors` line and the `editor` feature  | fx-microprotocol 1.90.0 |
| `editor-selection`, the `conversation` origin        | fx-microprotocol 1.94.0 |
| `editor-retarget`, `editor-retargeted`, `diagnostic` | fx-microprotocol 1.95.0 |
| `editor-refreshed`                                   | fx-microprotocol 1.95.0 |
| `editor-save` `if_present`                           | fx-microprotocol 4.5.0  |

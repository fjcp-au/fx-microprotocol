# Editor context in the human's message


## What

The human can say "this file" or "this text" to an agent, and it knows what he means: his message carries what his editor (or viewer) shows (v1.93.0). The design: fx-agents-arch `docs/editor-context-design.md`.

- **The frame:** the prompt gate's `line` (`GateReply::Line`), front end → harness, gains an optional `editor_context`
- **The harness** writes it into the human's message as a line before `[cwd: …]`, so the core wire is unchanged: the core gets it in the `submit` text, and the conversation record keeps what the model saw
- **Absent means none:** a `line` without it is as it always was; the harness leaves it out when there is none


## The wire

An editor with a selection:

```json
{"type": "line", "text": "make this uppercase", "editor_context": {"kind": "editor", "path": "Sources/App/EditorViews.swift", "selection": {"from": {"line": 42, "column": 5}, "to": {"line": 48, "column": 20}}, "cursor": {"line": 48, "column": 20}, "text": "the selected text", "truncated_lines": null, "also_open": ["docs/README.md", "Package.swift"], "rev": null}}
```

A viewer:

```json
{"type": "line", "text": "make the arrows thicker in this file", "editor_context": {"kind": "viewer", "path": "docs/c1.svg", "selection": null, "cursor": null, "text": null, "truncated_lines": null, "also_open": [], "rev": null}}
```

| Field             | Value                                                                                                                                                                                                                          |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `kind`            | `"editor"` or `"viewer"`                                                                                                                                                                                                       |
| `path`            | the file, relative to the microspace root, `/`-separated (as `open-file-editor` names it)                                                                                                                                      |
| `selection`       | `{from, to}`, each `{line, column}`; null with nothing selected, and always for a viewer                                                                                                                                       |
| `cursor`          | `{line, column}`; null for a viewer                                                                                                                                                                                            |
| `text`            | the selected text; null with no selection, or past the cap                                                                                                                                                                     |
| `truncated_lines` | past the cap: the selection's line count, its text left out; null otherwise                                                                                                                                                    |
| `also_open`       | the microspace's other open editors, relative to its root; empty for none                                                                                                                                                      |
| `rev`             | the file's revision, as its editor session counts it (`editor-content`'s `rev`); null when not known; always filled in a file session (docs/file-sessions.md); the one field a decoder requires: send the key, null if unknown |

- **Positions** are 1-based lines and columns, as the editor's header shows them: a column counts characters (Unicode scalar values) from the line's start, as `editor::position_at` converts an editor offset
- **Every field is sent,** null (or empty) where it has no value; on decoding, a missing one reads as null, empty, or `editor` for `kind`
- **The cap:** `EDITOR_CONTEXT_TEXT_CAP`, 4096 bytes of selected text; past it the text is left out and `truncated_lines` counts the selection's lines (`EditorContext::capped`). The front end applies it before sending, and the harness again on what it receives


## Knowing the harness reads it

- **`hello`'s `features`** names `editor-context` (`HELLO_FEATURE_EDITOR_CONTEXT`) when MICA reads the field
- A front end shows its editor chip only for a MICA that names it: an older one would drop the field without a word


## What the agent sees

The harness's line (fx-microharness owns its exact text; the design's):

```
[editor: $/Sources/App/EditorViews.swift, lines 42–48 (42:5–48:20) selected:
«the selected text»]
[also open: $/docs/README.md, $/Package.swift]
[cwd: $/]
```

- No selection: `[editor: $/src/editor.rs, cursor at 120:1]`
- Past the cap: the range alone, with `(text not included: 312 lines)`
- A viewer: `[viewer: $/docs/c1.svg]`


## Fixtures

- `docs/protocol-catalog.jsonl`: a `line` with a selection, with the cursor alone, past the cap, from a viewer, and without a context; a `hello` naming `editor-context`
- `tests/protocol_fixtures.rs`: they round-trip; a `line` without a context is unchanged; a sparse context decodes; the cap

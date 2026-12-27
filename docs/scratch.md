# Scratch microspaces

A scratch microspace is a place for ad hoc conversations that belong to no project. Every conversation lives in a microspace, so a scratch conversation does too: **one microspace, `scratch`, in the scratch macrospace, holds them all** (since miha 3.6.0 and maha 1.125.0; each start is a new agent in it, not a new folder). Module `microprotocol::scratch`; design in fx-agents-arch `docs/product-backlog/20261113082941-arch-miha-mitp-maha-macs.md` (stream F).


## Locations

- **The scratch macrospace:** `$(user-state)/scratch/` (`~/.local/state/fx-agents/scratch/`), from `scratch::macrospace()`; `scratch::DIR` is the name
- **Its config:** `.macrospace/config.toml`, the `fx-macrospace-config` version 2 header and nothing else (`scratch::MACROSPACE_CONFIG`); written on first use and left alone after
- **The scratch microspace:** one folder directly in it, `scratch` (`$(user-state)/scratch/scratch/`, `scratch::WORD`), made on first use. Each start is a new agent in it, named by the `NAME` given (the agent's name, as for any agent); a name already taken by an agent of it is refused (`name-taken` in miha, `exists` in maha)
- **One microspace only:** earlier versions made a dated folder per start; that code is gone (8.0.0, in Versions). Such a folder, if any is left, is just a folder: nothing here moves, trashes or makes one
- **Locations of scratch microspaces are absolute paths**, as in an anonymous macro harness: the scratch macrospace has no root of the served macrospace's own, so no `$(scratch)` placeholder is needed
- **Is it scratch?** `scratch::is_scratch(path)`: its parent is the scratch macrospace (links resolved). MICA uses it inside one, and a macro harness uses it to mark rows. A microspace moved out is one no longer


## What the microspace holds

The scratch microspace is made on first use: the macrospace if need be (`scratch::ensure_macrospace`), then the folder, with these files, **written only where missing** (an edited file is never overwritten):

| Path                      | Content                     | Constant                     |
| ------------------------- | --------------------------- | ---------------------------- |
| `.microspace/config.toml` | the template below          | `scratch::MICROSPACE_CONFIG` |
| `.microspace/AGENTS.md`   | what a scratch space is     | `scratch::AGENTS`            |
| `tmp/`                    | empty: `TMPDIR` points here |                              |

- **The config template:** a microspace's usual rules (its `AGENTS.md`, `AGENTS.local.md`, `rules/`, `skills/` and `transfer/`, read-only `$(microspace-config)/`, all of `$/`); it adds no network rules, so `fetch-url` reaches what the user's config allows and nothing more
- **No conversation is made:** MICA starts one when it opens the microspace
- The templates live in `crates/microprotocol/scratch/`, so miha and maha write the same files


## Scratch notes (v6.10.0)

A scratch note is an empty markdown file the human makes in one step (File › New Scratch Note in FXMacroscope) and writes in an editor; it is the file of a file agent, which sleeps until the first message. Design: fx-macroscope `tmp/2026-11-27-102735+0800/132912-scratch-note-design.md`.

- **Where:** the `notes/` folder of the one scratch microspace: `$(user-state)/scratch/scratch/notes/` (`scratch::notes_dir(scratch)`, `scratch::NOTES_DIR`). A file agent needs a microspace, and this one exists and is served by every harness, with its rules; a note in the macrospace's root would have no agent
- **Made on first use:** `scratch::new_note(scratch, now)` makes the macrospace, the scratch microspace (`scratch::ensure_microspace`: its templates, each written only where missing, so the microspace is never a bare folder) and `notes/`, then the file, and returns the file's path
- **Its name is its creation time,** local with the offset, as a conversation's stamp is written, then `.md` (`scratch::note_name(now, n)`, `scratch::NOTE_EXT`): `2026-11-27-104512+0800.md`. A second note in the same second is `2026-11-27-104512+0800-2.md`, a third `-3`, and so on
- **Never shared, never overwritten:** the file is made with `create_new`, which is the claim, so two makers (two harnesses, two requests in one instant) never get one file, and a note that exists is never touched. A failure on disk (the folder unwritable, a file where `notes/` should be) is `Refusal::Failed` with the system's words
- **The new file is empty,** with no template: the note starts blank
- **Order and titles are the front end's:** newest first by the stamp in the name (a renamed note by its file's creation date); a note's title is its first line, with a markdown heading's `#`s and the spaces after them stripped, cut to 60 characters, else its time while it is empty
- **The empty-note rule (the macro harness's):** when a note's editor closes and its text is empty or only whitespace, and the note has no conversation, the harness deletes the file (not to the Trash); at start it also deletes empty notes that no editor has open (one left by a crash). A note with a conversation is kept even when empty, as the conversation is linked to it
- **Never swept by age:** a note is what the human wrote and nothing deletes it for being old (not as `tmp/` is); tidying is asked of the note's agent. Only the empty ones above go by themselves
- **No wire types here:** the request `scratch-note-new {}` and its answer `scratch-note-made {path, location, id}` are in the shared Swift package's `MacroHarness` (`Wire.swift`), not in this crate; the macro harness calls `scratch::new_note` to answer it
- **Additive:** a new helper, two constants and docs; no wire type or field changes, so no client or harness needs to move for it


## MICA: `fx-microharness --scratch [NAME]`

- `scratch::FLAG`; `NAME` optional, the new agent's name
- Makes the one scratch microspace if need be (templates written only where missing), then opens it as if launched in it, with a new conversation: a new agent in it named `NAME`.
- Refused with `--anonymous`, `--file` and a `CONVERSATION` argument: it always starts a new agent
- A taken name (`name-taken`) or a failure is printed, and MICA exits non-zero


## Front end ↔ macro harness frames

Requests carry `req`, and each answer echoes it, as the macro harness's other requests do. The types are `ScratchNew`, and `Reply` for the answers. Fixture: `docs/fixtures/scratch.jsonl`.

| Request       | Fields  | Answer         | Answer's fields               |
| ------------- | ------- | -------------- | ----------------------------- |
| `scratch-new` | `name?` | `scratch-made` | `location`, `name`, `session` |

- **`scratch-new`:** makes the one scratch microspace if need be, starts a new agent session in it with a new conversation, the requester its first watcher; `name`, when given, is the new agent's name (taken: refused, `exists`). `location` is the microspace's absolute path, the same for every scratch agent, and the answer's `name` its folder's name (`scratch`). When the harness is rooted at the scratch folder, `location` is relative to that folder instead (fx-macroharness `22baeac`): a harness's locations are relative to its root, as everywhere else in its protocol
- **Each answer goes to the requester only;** every watcher learns of the change from `microspaces-changed`


### Refusals

`{"type":"scratch-refused","req":R,"reason":REASON,"message":TEXT}`; nothing changed, except under `failed`, whose message says how far it got.

| `reason`   | When                                              |
| ---------- | ------------------------------------------------- |
| `exists`   | `scratch-new`'s `name` is taken by an agent of it |
| `bad-name` | `scratch-new`'s `name` makes no agent name        |
| `failed`   | a step failed on disk                             |

- A reason this build doesn't know reads as `Other`.
- `not-scratch`, `not-served` and `in-use` went with `scratch-move` and `scratch-trash`; an old harness's line with one reads as `Other`.


## The summary

- **The scratch macrospace is served always,** made on first use (`scratch::ensure_macrospace`), so `scratch-new` works before any scratch microspace exists
- **Its rows in `microspaces` are marked:** each item gains `"scratch": true` (omitted when false); front ends put the scratch rows last, under their own heading
- **A scratch row's display name:** `name`, the folder's. The row carries **no `title`** (it carried the name of the newest conversation until the one-microspace model, and `scratch::title` here until 3.0.0): the agents in the microspace are its rows' own, each with its name, so the one microspace's row needs none
- **Additive:** a front end that ignores `scratch` shows the row as a plain microspace, and one that still reads a `title` finds none


## Versions

- **8.0.0:** `scratch-move` and `scratch-trash` dropped, with `ScratchMove`, `ScratchTrash`, `Reply::{ScratchMoved, ScratchTrashed}`, `Refusal::{NotScratch, NotServed, InUse}`, `scratch::{make, folder_name, slug, SLUG_MAX}`. Item 003808
- **6.10.0:** scratch notes: `scratch::{new_note, note_name, notes_dir, ensure_microspace, NOTES_DIR, NOTE_EXT}` and the section above. Additive; no wire change
- **5.13.1:** one scratch microspace for every start (miha 3.6.0, maha 1.125.0): this spec rewritten for it, `scratch::make` kept for the older per-start folders, no `title` on the row. Docs only; no wire change
- **1.101.0:** the config template drops its network rule
- **1.95.0:** the module, the templates, the frames and this spec

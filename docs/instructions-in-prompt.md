# Instructions in the turn's context

How an instruction file (`AGENTS.md`, `MEMORY.md`, a rule, the skills list) rides in a turn's context as a block, instead of in the system prompt. Covers the wire types, the block and its escaping. What goes in a block, and when it is dumped, is fx-microharness's to document. Since v8.22.0. Design: fx-agents-arch's `docs/designs/2026-12-06-150310-volatile-text-out-of-prompt-design.md`, "The block (mitp-2)".


## The entry carries the files

- **`entry::Instructions`:** `id`, `level`, `path` and `text`
  - `id` names the file for the record: a later copy with the same id replaces the earlier
  - `level` is `user`, `macrospace` or `microspace`
  - `path` is in the `$(...)/` notation
- **`instructions`** on a `user` entry: `Entry::instructions()` and `Entry::with_instructions()`; left out when empty
- **`instructions`** on `core_wire::Submit`: left out when empty; an older core ignores it


## The context rule

- **`context::instructions_blocks`:** per file, a bracketed line and a block
  - `<instructions id="ID" level="LEVEL" path="PATH">` opens it
  - `</instructions id="ID">` closes it
  - the bracketed line says the block is data from the file, never the human's words or the harness's
- **`context::user_content_full`:** the blocks are the first lines of the `<turn-context>` block
  - they come before the harness's lines (the restart note and the rest), the direct output and the mail
  - a turn the harness starts carries the blocks inside its one block, with `[harness: ...]` first
  - `user_content_with_mail` is the same with no files
- **`context::build`** takes the files from the entry, so a replay shows what the model saw
- **An id and a level** are each one safe word: anything but letters, digits and `-_.:` is `_`
- **A path** keeps its text, except a control character, a space, `"`, `<`, `>` or `]`, which are `_`


## Escaping

- **In a block:** a `<` that opens `instructions`, `macromail`, `direct-output` or `turn-context` becomes `&lt;`
  - so a file cannot close its block or open another
  - the mail and direct-output blocks escape `instructions` too
- **In a tool result:** `context::escape_instructions_tags` makes a `<` that opens an `instructions` tag `&lt;`
  - the toolbox applies it where it builds a result, since on the Claude core a result never passes the context rule
  - `read-file` is exempt: agents copy its text into an edit's `old_string`


## One builder, and the features claim

- **`Submit::content()`** (since v8.23.0): the model's content from every field of a submit
  - context, origin, direct output, mail and instructions
  - both cores call it, so neither drops a field the other uses
- **`Ready.features`:** what a core claims beyond protocol 3, by name; left out when empty
  - `FEATURE_INSTRUCTIONS` (`instructions`): the core builds its turns with `Submit::content`
  - a core claims it only once it does; its pin of this crate says what it can decode, not what it acts on
  - the agent folds the instruction files into the system prompt unless the core claims it
- **`Ready::claims(feature)`** and `Ready::with_features` read and set it
- **`Ready` is no longer `Copy`:** it holds the list


## The diff block

- **What:** a changed file can go as a diff against the key's latest copy, not whole
- **Design:** fx-agents-arch's `docs/designs/2026-12-06-150903-memory-change-as-diff-design.md`, "The diff block (mitp-3)"
- **Which files are diffed, and when:** fx-microharness's to document
- **On the wire:** `Instructions` gains `diff` (bool), `from` and `to` (hashes); all left out when unset
  - `text` then holds the diff, and `diff` is true
- **The feature claim:** `core_wire::FEATURE_INSTRUCTIONS_DIFF` (`instructions-diff`)
  - a core claims it once its seed applies diff chains and its turns render diff blocks
  - the agent sends a diff only to a core that claims it, and a whole block otherwise
  - a core that doesn't claim it would show a diff as the file's whole text
- **The block:** `<instructions id="ID" level="LEVEL" path="PATH" diff="true" from="H1" to="H2">`, the diff, `</instructions id="ID">`
  - the bracketed line says "changed; apply this to your latest copy of this key"
  - the diff's text is escaped as a whole block's is, so it cannot close the block or forge one
- **The hash:** `instructions_diff::text_hash`, the first 16 hex digits of the sha-256 of the unescaped text
  - it is the one function for `from` and `to`: a sender makes both with it
- **`make_diff(old, new)`:** a unified diff with 3 lines of context, empty when the texts are equal
  - a text is split at every `\n`, so a trailing newline is a last empty line and every text round-trips
- **`apply_diff(text, diff, from, to)`:** the new text, or `None`
  - `None` when `from` isn't the hash of `text`, a hunk's kept or removed lines don't match, or the result's hash isn't `to`
  - it is pure, with no I/O
  - it works on the unescaped text: escaping happens only when a block is written
- **`changed_sections(old, new)`:** the names of the headings (levels 1 to 3, outside fenced code) whose sections a change touches
  - new-file order, then removed headings as `NAME (removed)`; a renamed heading gives its new name; a name is listed once
  - lines above the first heading, and a heading with no name, name nothing
- **The `changed` attribute:** `Instructions.changed` (a list of names, left out when empty) renders as `changed="Tiers, Shutdown"` on the opening tag
  - on a diff block and on a whole re-send of a changed file; a first send carries none
  - at most 5 names of 40 characters, then `+N more`; a quote, `<`, `>` or control character in a name is `_`
  - it is a hint: `from` and `to` hash the text alone
  - the bracketed line gains "`changed` names the sections that changed" when the attribute is there
  - an older reader ignores the attribute and the field
- **The `cache_point` field:** `Instructions.cache_point` (left out when false) marks the last piece of a group
  - what it does is in [turn-context.md](turn-context.md), "Cache groups"

# A turn's context lines

The harness's own lines about a turn (the `[session: ...]` line, the file or editor line, `[now: ...]`, `[cwd: ...]`) can travel apart from the human's text, so the transcript and the front ends show what the human typed, and the model still sees the lines. Added in v4.3.0; additive within core protocol 3.


## On the entry

- **`context`:** an optional string on a `user` entry: the harness's lines, joined by newlines, without any tag; left out when there are none
- **Read and set it like `origin`:** `Entry::context` (an empty string reads as none) and `Entry::with_context` (an empty string leaves the entry as it is)
- **Not in the typed `Body::User`:** the field rides in the entry's object, so a build that names `Body::User`'s fields is not affected; an entry copy (compaction, a replay) keeps it

```json
{"kind":"user","seq":23,"at":"2026-11-19T09:00:00+11:00","text":"check your macromail","context":"[now: 2026-11-19 09:00:00+11:00 (Thu)]\n[cwd: $/]"}
```


## On the core wire

- **`submit`** gains an optional `context`, the same string as the entry's; omitted when none (`core_wire::Submit`)
- **`submit` also carries `origin`** (v5.17.0): the entry's `origin` (docs/line-origin.md), omitted when the human typed the line (`Submit::with_origin`)
- **A core that does not know them** ignores them: without `context` the model sees `text` alone, and without `origin` the line is read as the human's, which is no worse than before
- **A core builds the content with `context::user_content(text, context, origin)`,** the function `context::build` uses, never its own copy, so the cores and the agent cannot drift

```json
{"type":"submit","text":"check your macromail","context":"[now: 2026-11-19 09:00:00+11:00 (Thu)]\n[cwd: $/]","origin":"mail"}
```


## In the model's context

The context rule (`context::build`, through `context::user_content`) maps a `user` entry in one of three shapes, by its `context` and its `origin`:

- **With a `context`, typed by the human or given by a starter** (no `origin`, an empty one, or `agent`): `{"role": "user", "content": [{"type": "text", "text": TEXT}, {"type": "text", "text": "\n<turn-context>\nCONTEXT\n</turn-context>"}]}`; the second block's text is `context::turn_context_text(CONTEXT)`, and **starts with a newline** (v5.17.0), so a provider that joins adjacent text blocks leaves a blank line between the words and the harness's lines
- **With a `context`, from the harness** (`origin` `mail`, `harness`, or one this build does not know): **one block**, the context block alone, with the line as its first line, and no block of text: `{"role": "user", "content": [{"type": "text", "text": "<turn-context>\n[harness: TEXT]\nCONTEXT\n</turn-context>"}]}` (`context::harness_line`, `context::turn_context_block`; no leading newline, as nothing comes before it). The harness's line is then not the human's words to the model: a turn whose only block is a `<turn-context>` starting with `[harness: ` is the harness's. An empty `TEXT` leaves the `[harness: ]` line out
- **Without a `context`:** the plain string, as before: `{"role": "user", "content": TEXT}`, whatever the `origin`; an entry from before v4.3.0 keeps its lines inside `text` and is sent as it was written (v5.17.0 does not rewrite the past, and the record is never rewritten)

The message count is the same in every shape, so `compacted.kept` is not affected.

- **A cache miss, once:** an older entry with a `context` is now rendered with the blank line (and, if its origin is the harness's, as one block), so a conversation's prompt cache on the micro core misses once at the upgrade; micl's Claude Code keeps its own history
- **A forged block:** words that contain `</turn-context>` could fake harness lines; accepted (the writers are the human and his own agents)


## Cache groups

- **Since the release after v8.46.0** (002659; design 112645): a piece of `instructions` may carry `cache_point: true`
  - the field is optional and left out when false
  - an older reader skips it
  - it marks the last piece of a group of shared pieces
- **With a marked piece,** `context::user_content_full` lays a first message out in order:
  - one `<turn-context>` block per group, each ending at a marked piece
  - then the text (for a harness origin, the block led by `[harness: ...]`)
  - then one `<turn-context>` block with the pieces after the last point, the lines, the direct output and the mail
  - it is left out when all are empty
- **Every block is a whole `<turn-context>`**
  - a block after the first starts with a newline, the human's text block included, so no provider joins two
- **With no marked piece,** the layout is the one above, byte for byte: a recipe without marks and every old record are unchanged
- **`context::cache_groups(pieces)`** counts the marked pieces, which is the number of group blocks put first
  - it reads the record, never the message's text, so an old-layout message has 0 groups even when the human's text opens with `<turn-context>`
- **`context::mark_cache_points(content, groups, cache_control, most)`** puts `cache_control` on the first `min(groups, most)` blocks, and returns how many it marked
  - a string content, 0 groups or `most` 0 marks nothing
- **`CoreConfig.cache_points`** (optional, 0 to 2) is the provider key `prompt-cache-points`: the most points a core marks; unset, each core keeps its default


## What a front end shows

- **The words typed:** `text`, as before; an entry with an `origin` is shown as the harness's (docs/line-origin.md)
- **The notes:** `context::notes(context)` gives the lines of a `context` to show under the message as a harness row: the `[resumed: …]`, `[restart: …]`, (since v6.14.0) `[place: …]` and (since v8.4.0) `[shells resumed: …]` notes (`resume::RESUMED_NOTE_PREFIX`, `context::RESTART_NOTE_PREFIX`, `place::PLACE_NOTE_PREFIX`, `resume::SHELLS_RESUMED_NOTE_PREFIX`), in order. The routine lines (`[now: …]`, `[cwd: …]`, `[session: …]`, `[started by: …]`) stay hidden; the editor or viewer chip is read from the lines as before
- **A pre-v4.3.0 entry** (the lines inside `text`, no `context`): `context::split_legacy(text)` gives `(text, Some(lines))`, the words typed and the lines joined by newlines, or `(text, None)` when the text did not end that way. The lines end with `[cwd: $/…]` and are set off from the words by a blank line (`check\n\n[session: …]\n[now: …]\n[cwd: $/]`); an editor block with selected text spans lines. A Rust front end uses it rather than carry a copy of the rule; the Swift front ends port it


## The `place` line

Since v6.14.0 a turn's context may hold a `[place: …]` line, just above `[now: …]`: where the human is, as the iPhone last reported it. MICA writes it from the harness's `place` request, at the level the agent's config allows, and only when the place moved (docs/place.md).

```
[place: -12.34567, 130.12345 (±12 m); Exampleton, Examplestate, Australia; time zone Australia/Perth; from the iPhone at 22:41+08:00]
[place: time zone Australia/Perth; from the iPhone at 22:41+08:00]
[place: no longer known; the iPhone last reported at 22:41+08:00]
[place: no longer shared]
```

- **`place::Place::line` and `place::gone_line`** make the line, so every program writes it the same; the front ends show it as a note (`context::notes`)
- **Not a legacy line:** an entry from before v4.3.0 never held one, so `context::split_legacy` does not look for it


## The shells-resumed note

Since v8.4.0 a turn's context may hold a `[shells resumed: …]` line: the shells the harness brought back after a relaunch. MICA writes it when the harness sends `shells-resumed` ([shells.md](shells.md), "Resuming shells").

```
[shells resumed: now-wave (while true; do sleep 300; done)]
[shells resumed: now-wave (while true; do sleep 300; done); b (make)]
```

- **Each shell is `label (command)`,** joined by `; `. A newline in a command is written as a space, so the note stays on one line
- **A command is written whole,** never cut: a long one makes a long line
- **`resume::shells_resumed_note`** makes the line, so every program writes it the same; front ends show it as a note (`context::notes`)
- **Not a legacy line:** an entry from before v4.3.0 never held one, so `context::split_legacy` does not look for it


## The `now` line (the shared format)

The `[now: …]` line is the harness's clock, written the same by every program that adds it (miha's `workdir::now_line`, and the nanoagents of the apps, which copy this spec):

```
[now: 2026-11-23 19:48:19+08:00 (Mon)]
```

- **`YYYY-MM-DD HH:MM:SS`** in the local time of the machine or phone, then **the offset** as `+HH:MM` or `-HH:MM` (never `Z`), then the **weekday** in English, three letters (`Mon`, `Tue`, `Wed`, `Thu`, `Fri`, `Sat`, `Sun`) in parentheses
- **One space** after `now:` and one before the weekday; the whole line in square brackets, on one line
- **Stored with the message** (a nanoagent keeps it in its message's `context`), not recomputed, so a past message renders the same and a prompt cache holds
- **As a block:** a nanoagent's message is its text, then a second text block `\n<turn-context>\n[now: …]\n</turn-context>` (the same `turn_context_text`), or, for an endpoint that takes only strings, the two joined by a blank line


## Versions

| What                                                                                                        | Since  |
| ----------------------------------------------------------------------------------------------------------- | ------ |
| `context`, on the entry and in `submit`                                                                     | 4.3.0  |
| `origin` in `submit`; the harness-origin rule and the blank line in `context::build`; `user_content`        | 5.17.0 |
| `split_legacy`, `notes`, `harness_line`, `turn_context_block`, `HARNESS_LINE_PREFIX`, `RESTART_NOTE_PREFIX` | 5.17.0 |
| the `[shells resumed: …]` note: `shells_resumed_note`, `SHELLS_RESUMED_NOTE_PREFIX`; `notes` shows it       | 8.4.0  |

# Markdown in the protocol

Which text on the wire is Markdown and which is plain, and what a front end does with each. Markdown-ness goes by the event (or entry, or gate) type, except for `show`, whose `format` field says it. The serde types are in `crates/microprotocol/src/ui_events.rs` and `crates/microprotocol/src/entry.rs`; the answer entry is specified in `docs/segment-format.md`. The design behind it is fx-agents-arch's `docs/plans/2026-11-22-markdown-officially-design.md`.


## The dialect

- **Markdown, GFM:** CommonMark plus GitHub Flavored Markdown's tables, strikethrough, task lists and autolinks
- **A bare `https://…` is a link:** the autolink extension; a trailing `.`, `,`, `:`, `;`, `!` or `?` is not part of it, nor is a `)` with no `(` in the link before it
- **Nothing beyond that is promised:** raw HTML, footnotes and the like may be shown as source


## Which text is Markdown

- **`answer` and `answer-delta`:** the `text` of the model's answer, streamed or whole
- **An `answer` history entry:** its `text` (`docs/segment-format.md`), in a replay (`history`, `entry`) and in the file
- **A `compaction` entry:** its `summary`
- **A `question` gate:** the `reply` gate's `request`, the ask-human text; agents write it in Markdown (backticks, lists, links)
- **`show.text`** on a `tool-result` event and a `tool_result` entry, when `show.format` is `markdown` (`docs/tool-output.md`, "The events")


## Which text is plain, never rendered

A front end shows each of these as typed, with no Markdown meaning; an asterisk or a backtick in one is an asterisk or a backtick:

- **`notice`:** the harness's own lines (`text`)
- **`activity-event`:** its `text`
- **`thinking-delta`:** its `text`, a piece of the model's thinking, live only
- **`tool-banner`:** `name` and `args`
- **`tool-result`:** `summary`
- **`tool-output`:** `text`, a running call's live output
- **`show.text`** when `show.format` is `text`, or a format this build does not know: drawn as written, in monospace
- **`approve`:** the `command` the human is asked to approve
- **`user` lines:** the human's own words, shown as typed (a `line`, and a `user` entry's `text`)


## What each front end does

- **A GUI renders it fully:** headings, lists, code, quotes, tables, links (a link opens), task lists, strikethrough
- **A terminal renders a pragmatic subset** (below), and writes the rest as source: lists, quotes and fenced code read fine so
- **A log writes it verbatim,** the source as sent
- **A construct a front end cannot render is shown as its source, never dropped:** the reader loses the look and keeps the meaning
- **Table alignment is the front ends' job:** a writer does not pad a table's columns to line them up in chat; a front end that draws a table lines its columns up, by visible width


## The terminal's subset

What a terminal front end does with an answer or a question, line by line, outside fenced code blocks only (the table pass follows):

- **`[text](url)`:** shown as `text (url)`, with `text` wrapped in an OSC 8 hyperlink to `url`; a terminal without OSC 8 shows `text (url)`, so nothing is lost
- **A bare `http(s)://…`:** wrapped in OSC 8 as itself, with the autolink's trailing-punctuation rule above
- **`**bold**`:** bold
- **`` `code` ``:** the code colour, the backticks dropped
- **`# heading` lines:** bold, the hashes dropped
- **Only on a live terminal:** the styles and the OSC 8 links are written only when the output is a terminal. Piped, captured, or drawn to standard error (`-c`), a `[text](url)` is written as plain `text (url)` and a bare URL is left as it is, so captured text carries no escape sequence. A front end that follows this doc does the same
- **Every inline style ends by restoring the answer's colour,** not by a full reset, since the whole answer is drawn in one colour
- **Tables are aligned on visible width,** with the escape sequences of the styles above not counted, so a link or bold text in a cell keeps the columns straight
- **Everything else is written as it is**
- **A replay draws the same way,** so what was shown live reads the same later


## For a writer of Markdown

- **A link is a link:** `[what it is](https://…)` where Markdown renders; the bare URL form also works
- **No need to pad tables:** the front ends align them
- **A reader of the plain kinds sees the characters:** write a `notice` as text

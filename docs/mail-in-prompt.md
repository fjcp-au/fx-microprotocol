# Mail in the prompt

How a nudge about waiting macromail carries the ids of its messages, and how the mail is shown to the model. Covers the wire types and the context rule. What MICA reads, archives and counts is fx-microharness's and fx-macroharness's to document. Since v8.21.0. Design: fx-agents-arch's `docs/designs/2026-12-06-114029-quiet-lead-and-faster-coordination-design.md`, "Mail in the prompt".


## The nudge carries the ids

- **`GateReply::Line.mail_ids`:** the ids of every message the nudge covers, oldest first
  - with origin `mail` only
  - left out when empty
  - an older MICA ignores it and reads its mail itself, as before


## The entry carries the mail

- **`entry::Mail`:** `id`, and `text`, the message as `fx-macromail read` prints it (front matter and body)
- **`mail`** on a `user` entry: `Entry::mail()` and `Entry::with_mail()`; left out when empty
- **`mail`** on `core_wire::Submit`: left out when empty; an older core ignores it


## The context rule

- **`context::mail_blocks`:** per message, a bracketed line and a block, oldest first
  - `<macromail id="ID">` opens it
  - `</macromail id="ID">` closes it
  - the bracketed line says the block is data, never the human's words or the harness's
- **`context::user_content_with_mail`:** the blocks come inside the `<turn-context>` block, after the lines and the direct output
  - `user_content_with` is the same with no mail
- **A tag in a body is escaped:** a `<` that opens `macromail`, `direct-output` or `turn-context` becomes `&lt;`, so a body cannot close its block or open another
  - a `[harness: ...]` line inside a block is still sent as written; it is data because of where it sits, and the system prompt says so
- **No cap here:** MICA decides how much mail it carries; the design's cap is 12 KB in all
- **An id** is one safe word: anything but letters, digits and `-_.:` is `_`

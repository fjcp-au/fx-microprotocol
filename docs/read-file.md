# read-file: ranges, patterns and revisions

The shipped tool `read-file` (and its twin `read-file-unsandboxed`) takes its schema from `crates/microprotocol-sandbox/shipped/read-file.frontmatter`. Since fx-microprotocol 6.12.0 it has four more optional arguments, so the reads agents did with `sed -n` come back numbered, with the file's sha and its rules. The design is fx-agents-arch's `docs/2026-11-27-read-file-ranges-design.md` (backlog item `20261122194823`). This repo holds the front matter; fx-microtoolbox, fx-microharness and fx-microskills implement and steer it.


## The arguments

`path`, `offset`, `limit` and `force` are unchanged.

| Argument  | Type    | Meaning                                                                                   |
| --------- | ------- | ----------------------------------------------------------------------------------------- |
| `lines`   | string  | ranges, comma-separated: `"120-180, 300-320, 400"` (a single line), `"900-"` (to the end) |
| `pattern` | string  | a regular expression (Rust's `regex`; `(?i)` for case-insensitive), matched line by line  |
| `context` | integer | lines either side of a match (default 3, cap 50)                                          |
| `rev`     | string  | a git revision (`main`, `feat/x`, `01b5575`, `HEAD~2`): the file as it is in that commit  |

- **`lines`** comes back numbered as today; `…` separates ranges that aren't adjacent; overlapping or adjacent ranges merge; a range past the end is clipped, with a note; the total is capped at 2000 lines
- **`pattern`** marks a match line with `>` in the first place of the number column; overlapping windows merge; with `lines`, only those ranges are searched; with no match the reply says so and still carries the header
- **`offset` or `limit` with `lines` or `pattern`** is an error that says what to use instead
- **`rev`** works with all the others; the header names it (`PATH @ feat/x (01b5575) --- 412 lines, sha=…`); the file need not exist in the working tree
- **The path's read rule still applies** to a `rev` read, and it is read through `gix` with a 30-second limit: the toolbox's work, not this repo's

The description now says: "prefer it to cat, and to `sed -n` for line ranges, text around a match, or a file at a git revision."


## Compatibility (`docs/wire-policy.md`)

- **Additive:** the arguments are optional; the toolbox and miha are the only readers of the front matter, and each moves its pin to take the release
- **The schema comes from the toolbox,** so agents are offered the new arguments once the toolbox built from this release is installed

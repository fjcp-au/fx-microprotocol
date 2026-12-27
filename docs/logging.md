# The suite's plain logs: the line, the files and the writer

- **Covers:** the `microprotocol-log` crate writes to disk: the line, the levels, the file names, the shared writer and the fixture
- **Leaves to others:**
  - why, and each program's part: fx-agents-arch's `docs/2026-12-05-better-logging-design.md`
  - the audit trail: [audit-log.md](audit-log.md)
- **Types:** `crates/microprotocol-log/src/`
- **Fixture:** `crates/microprotocol-log/tests/fixture/` (`lines.json`, `files.json`), played by `tests/fixture.rs`
- **Since:** the first release that has the crate


## The line

- **Form:** `<time> <level> pid <pid> [agent <address>] <target>: <text>`
  - time: `LocalTime::iso_millis()`, e.g. `2026-12-05T00:12:03.481+08:00`
  - level: `trace`, `debug`, `info`, `warning`, `error` or `critical` (`Level`)
  - `agent <address>`: the agent's mail address, or its name when it has none; absent outside an agent's processes
  - target: a Rust module's last parts, or a Swift logger's category
- **One line:** a line break in the text is written `\n`, a carriage return `\r` (two characters each)
- **Capped:** a line over 64 KiB keeps its first 65 496 bytes (backed off to a character boundary) and ends `… (cut, N bytes)`
  - N is the bytes dropped


## The files

- **The folder:** `$(user-state)/logs/<program>/`, made 0700 on first write; each file 0600
- **The name:** the local time of the file's first line, with its offset: `YYYY-MM-DD-HHMMSS+ZZZZ.log` (`file_name`, `parse_file_name`)
- **`current.log`:** a symbolic link, by name, to the newest file
- **A name is read with its offset:** never compare names as strings, since writers in `+0800` and `+1100` share a folder


## The writer

- **`Writer::new(dir)`:** makes nothing until the first `write_line(now, line)`
- **Each writer** opens the file `current.log` points to, with `O_APPEND`, and writes each line in one `write`
- **Before each line** it checks that `current.log` still points to its open file (device and inode), and follows a change
- **A new file** starts when:
  - the next midnight in the open file's own offset has passed, or
  - the open file has reached 10 MiB (`MAX_FILE_BYTES`)
  - every writer judges midnight the same way, whatever its own offset (`must_rotate`)
- **Rotating** takes an `flock` on `.rotate.lock` in the folder
  - under the lock it reads `current.log` again, and makes a new file only if the open one is still the newest and still due
  - it creates the file with `O_EXCL` (one of that second is written to), then swaps `current.log` to it: a new link, then `rename`
- **Thirty days:** the writer that starts a new file deletes the folder's log files older than 30 days (`expired`)
  - a file's age comes from its name, read with its offset
  - names that aren't a log file's (`current.log`, `.rotate.lock`, other files) are left alone
- **`KEEP-SINCE`:** one file, `logs/KEEP-SINCE`, in the parent of the writer's folder, keeps files past 30 days (`expired_keeping`)
  - a file goes only when it is older than 30 days and its next midnight, in its own offset, is at or before that time
  - the content is one line, trimmed, in the form of a log file's name without `.log`, e.g. `2026-12-06-000000+0800` (`parse_keep_since`)
  - it is read at each sweep, never cached
  - absent, empty, with no offset, or any text that doesn't parse counts as no file: the 30-day rule
  - an analyst moves the time past a window once it is analysed, or removes the file; the writers only read it
  - a time in the future keeps every log, new ones too: the script that writes the file refuses one
  - the old YAML session logs and the audit log are not covered
- **A write that fails** returns an error for the caller to drop: it is never the program's error


## The fixture

- **For the other languages:** `FXLog` (scki) and `fx_macromail.log` (mama) test against a copy
- **`lines.json`:**
  - `lines`: each case's `time`, `level`, `pid`, `agent`, `target` and `text` give the `line`
  - `cut`: a `text_char` repeated `text_count` times gives a line of `len` bytes ending `ends_with`
- **`files.json`:**
  - `names`: a `time` gives the file `name`
  - `rotation`: a `file` name, its `size` and `now` give whether to start a new file (`max_bytes` is the size limit)
  - `sweep`: at `now`, which of `files` are `deleted`
  - `sweep_keep`: a list of `{note, now, keep_since, files, deleted}`; `keep_since` is the file's text (or `null` for no file), so every reader parses it itself
  - it has files named in two offsets (`+0800` and `+1100`), for the rotation and the 30 days
- **Lengths are UTF-8 bytes,** not characters: Swift's `count` and Python's `len(str)` count characters, so count the encoded bytes
- **A time** is ISO with its offset; read it in that offset, whatever the machine's zone


## Start-up and the layer

- **`Options`:** the level, the agent's address (optional), and whether each line also goes to stderr
- **`init(program, options)`:**
  - writes to `$(user-state)/logs/<program>/` (`log_dir`)
  - **the program name** must be one plain folder name: a name that is empty, contains `/` or starts with `.` is rejected (an error, nothing written)
  - installs the `tracing` subscriber and the panic hook
  - call it once, first in `main`; a second call is an error and changes nothing
- **`init_stderr(options)`:** for workers and one-shot children, the same lines to stderr alone; their parent logs them
- **`subscriber(dir, options)`:** the subscriber without installing it, for tests (`tracing::subscriber::with_default`)
- **`resolve(flag, config)`:** the flag, else the config value, else info; an unknown level is an error naming the value, so the program can refuse to start
  - **an empty or whitespace-only value counts as unset,** in every implementation: the flag, the config value and `FX_LOG_LEVEL` alike (a started program passes `FX_LOG_LEVEL` to `resolve` as its `config`; an exported empty variable is common), so it falls through to the next source
- **Levels:** trace, debug, info and warn are the `tracing` levels of the same names (warn is written `warning`)
- **`error` and `critical`:**
  - `tracing::error!` is `error`
  - `critical!` is an error event with a `critical` field, written as `critical`
  - use it for a fatal error in `main`, just before the program exits
- **The target** drops its crate: `microprotocol_util::audit` is logged as `audit`
- **The text** is the message, then each other field as ` name=value`; a text value is quoted (`user="ann smith"`)
- **Below the level, nothing is built:** the layer tells `tracing` its level, so a `trace!` or `debug!` at info never formats its fields
  - a `critical` threshold still lets `error!` callsites through, since only the event says it is critical
- **The panic hook:** a panic in the main thread is `critical`, in another thread `error`, both with target `panic`; the previous hook runs after
  - the panic message goes to the file as it is, so a message that carries contents is written there
- **Libraries** use the `tracing` macros and never start a subscriber; the program does


## The audit log is another thing

- **Plain logs** say what a program did, for whoever reads the files; they rotate and are kept 30 days
- **The audit log** (`docs/audit-log.md`) is the tamper-evident record of what agents did; it is never written through this crate

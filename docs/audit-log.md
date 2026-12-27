# The audit log

A record of what agents did, that only grows and shows when it was altered: one JSON line per action, each carrying the hash of the line before it. It replaced the reports (a run log, read marks and the `reports` session), and the Audit trail took over what they showed (the badge, through `seen`; the resume report, through `harness`; a first mail from another agent, through `mail`'s `first_from_other`). The reports were deprecated in v5.19.0 and removed in v6.0.0: the `reports` modules of both crates, the `reports` session kind and its fixtures are gone, and a reported script's runs are in this log (docs/reported-scripts.md).

- **Code:** `microprotocol_util::audit` (the files, `append`, the head finder, `verify_dir`, `Verifier`, `trim`, `category`, and since v5.19.0 `is_notable`, `unseen_in`, `ask_key`, `cap_text`, `seen_path`, `read_seen`, `raise_seen`) and `microprotocol::audit` (the session's frames)
- **Writers:** miha (`tool-call`, and `approval` from its own terminal), mito (`script-run`), maha (`approval` from a client, `agent`, `mail`, `notification`, `harness`, `nano`, and the daily trim); every one calls `audit::append`
- **Readers:** maha serves the `audit` session kind to the apps; FXMacroscope and FXIsoscope read it, and the phone keeps the anchor
- **Tamper-evident, not unalterable:** the same user can change any file the harness can. The chain shows a change; the anchor, a copy of the heads kept off the machine, shows a deletion of the whole log. Neither stops anything

The design is fx-agents-arch's `docs/plans/2026-11-22-audit-log-design.md`, and for what v5.19.0 adds (notifications, the harness's own record, the seen mark) its `docs/audit-trail-design.md`; this is the spec the code and the fixtures follow.

- **Not the plain logs:** what programs say about themselves (`docs/logging.md`) goes to `$(user-state)/logs/`, never here


## The files

- **Where:** `$(user-state)/audit/YYYY-MM-DD.jsonl`, plus `audit/.lock`; `audit::audit_dir()` names the directory
- **Named by the UTC day** of the moment of writing, so a time-zone change can never make "today" name a file older than the newest; an entry's `at` stays local and offset-aware, for display
- **Append to the newest file only:** a writer opens a new file only when today's UTC day sorts after the newest file's name, so the file order and the `seq` order can't part. A clock that goes back writes to the newest file
- **Nothing is rewritten:** a write is one `O_APPEND` write of whole lines under the `flock` on `.lock`, then `fsync`
- **`chflags uappnd`** is set on a file once it is created, as a cheap guard against an accidental rewrite; a trim clears it before it deletes
- **Best effort for a caller:** a failure to log never breaks a tool call; it goes to stderr and the program's log, as an `event: audit-failed` error line


## An entry

```json
{"v":1,"seq":4,"at":"2026-11-22 21:01:33+08:00","kind":"tool-call","agent":"arch/designer-3","conversation":"2026-11-22-125428+0800","microspace":"/…/fx-agents-arch","host":"example-host","tool":"run-shell","call_id":"toolu_01b","args":{"command":"git commit -m wip"},"sandboxed":true,"outcome":"ok","duration_ms":212,"exit_code":0,"category":"commit","prev":"…","hash":"…"}
```

- **The common keys, in this order:** `v` (the format's version, 1), `seq`, `at`, `kind`, `agent`, `conversation`, `microspace`, `host`, then the kind's own fields, then `prev` and `hash`
- **`agent` and `conversation`** are left out when the writer has none (maha writing a `mail` entry); the others are always there
- **`at`:** `YYYY-MM-DD HH:MM:SS+HH:MM`, the writer's local time with its offset; `audit::at_epoch` reads it
- **`seq`** counts up from 1 across all the files, with no gap
- **Numbers are integers only** (`seq`, `duration_ms`, `exit_code`, `length`), so that re-serialising a number can't change it; `append` refuses a float
- **The kind's own fields may not use** `v`, `seq`, `at`, `kind`, `agent`, `conversation`, `microspace`, `host`, `truncated`, `prev` or `hash` (`audit::RESERVED`); `append` refuses them
- **Size:** a whole stored entry (one line, without its newline) is at most 16 KB (`ENTRY_MAX`). When the arguments push it over, the longest string values are cut, each ending in `…`, until it fits, and `"truncated": true` is set (before `prev`)
- **Unknown fields are kept:** a reader treats an entry as the JSON it is and never as a typed record, so a field a newer writer adds survives every read and every hash


### The kinds

| `kind`         | Written by                                                                           | Fields                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| -------------- | ------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `tool-call`    | miha, at the end of every tool call                                                  | `tool`, `call_id`, `args` (object, capped), `sandboxed` (a bool, written on every call: false when the call ran on the host, else true; the host means a tool given `unsandboxed: true`, a `-unsandboxed` tool, and a tool that always runs there, such as a safe or reported script, `render-web-page` or a `chrome-*` tool; the same value, since v7.16.0, as the `sandboxed` on the call's `tool-banner` and `tool_call` entry), `outcome` (`ok`, `error`, `declined`, `interrupted`), `duration_ms`, `clock` (since the next release: `"wall"` when `duration_ms` counts the Mac's sleep; an entry without it leaves sleep out), `exit_code` (only for `run-shell*`), `category` (when there is one), `saved` (since v8.6.0: an object `{path, bytes}` when the call's result went to a file by `save_to`, omitted otherwise; never the content, which is in the file; see [tool-surface.md](tool-surface.md#the-save_to-parameter)), `direct` (since the next release: `true` when the call ran with `direct_output`, omitted otherwise; see [tool-surface.md](tool-surface.md#the-direct_output-parameter)) |
| `approval`     | maha (a client answered); miha (terminal, a pass)                                    | `subject` (what was asked about, the tool's name), `answer` (`approved`, `declined`), `via` (`mac-transcript`, `phone`, `notification`, `watch`, `terminal`, `pass`), `call_id` (the call it was for, when there is one), `ask` (the gate's serial, maha's entries only; since v5.19.0), `choice` (since the release after v8.49.0: the id chosen at a gate with choices, never the text after it; `answer` is `declined` only for `cancel`), `grants` and `pass_host` (since v6.9.0: the pass the answer opened)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `script-run`   | mito, after a curated script's run                                                   | `run_id` (an old run log's `id`; optional since v5.19.0, and no writer writes it now), `script`, `sha` (since v6.9.0: the sha256 of the script file that ran), `helpers_sha` (since v6.14.0: the sha256 of its `_` helper files), `notify` (since v6.14.0: `true` when the script has `notify: true`; written only when true), `tier`, `sandboxed`, `arguments`, `exit_code`, `error`, `duration_ms`, `clock` (as on `tool-call`), `call_id` (the `tool-call` that ran it); the run's time, microspace and conversation are the entry's own                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `agent`        | maha; miha (`deleted`, `archived`)                                                   | `event` (`started`, `first-message`, `resumed`, `stopped`, `ended`, `restarted`, `renamed`, and since v6.9.0 `deleted`, `archived`), and the event's details: `by`, `role`, `model` for `started`; `reason` (`end-agent`, `closed`, `crashed`) for `ended`; `from`, `to` for `renamed`; `by`, `segments` for `deleted` and `archived` (`by` of `archived`: the human's marker (`agents::STARTER_FELIX`), an agent's address, or since v7.17.0 `auto`, the harness archiving a finished helper; of `deleted`: the human's marker, an address, or since v7.17.0 `sweep`, the removal of an archive past its keep days)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `mail`         | maha, when the mover delivers                                                        | `from`, `to`, `id`, `subject`, `urgent` (bool), `first_from_other` (bool, written only when true; since v5.19.0)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `notification` | maha, for every ask and what the clients showed                                      | `event` (`asked`, `shown`, `dismissed`, `ended`, `refused`, `alerted` since v6.9.0, `reminded` since the next release, and `push-failed`, no longer written) and the event's fields: see "The `notification` entries"                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `harness`      | maha                                                                                 | `event` (`started`, `resume-queue`, and since v6.22.1 `pacing-set`, `pacing-refused`, and since v8.4.0 `shells-resumed`, `shells-dropped`) and the event's fields: see "The `harness` entries"                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| `nano`         | maha, for what the phone's nanoagents report                                         | `event` (`prompt`, `answer`, `tool-call`, `asked`, `ended`, `shown`, `dropped`) and the event's fields: see "The `nano` entries" (since v6.1.0)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `sandbox`      | miha, for the denials of its own run                                                 | (since v6.9.0) `event` `denied` and its fields: see "The `sandbox` entries"                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `config`       | miha, when a session starts                                                          | (since v6.9.0) `event` `rules`: the effective sandbox rules changed; see "The `config` entries"                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `access`       | maha, for remote access to the harness                                               | (since v6.9.0) `event` (`refused`, `paired`, `forgotten`) and the event's fields: see "The `access` entries"                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `worker`       | maha, for each run of a scheduled worker                                             | (since v6.13.0) `event` (`ran`) and `worker`, `what`, `state`: see "The `worker` entries"                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `place`        | maha, when the agent's place is shared, changes, is withdrawn or an offer is refused | (since v6.14.0) `event` (`shared`, `changed`, `withdrawn`, `refused`) and `source_name`, `why`: see "The `place` entries"                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `audit`        | whichever writer hits it                                                             | `event`: `trimmed` (a day file deleted), `torn` (a partial last line found), `break` (a verify found a mismatch); fields below                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |

- **An `approval`'s `call_id`** is there when the gate carried one: since v5.19.0 the approval gate's `approve` may carry the call's id (`GateRequest::Approve.call_id`, docs/ask-id.md), and a view then joins the approval to its `tool-call` exactly. An entry with none (a harness or a front end of an older build, or an approval with no call) is joined to the next `tool-call` of the same conversation and the same tool, since a gated call is served alone
- **An `approval`'s `ask`** is the serial the gate had, as a string, for maha's entries; miha's own (terminal, the five-minute pass) have none, there being no notification. With the `conversation` it is the ask's key (below)
- **`via` `decide` (since v6.22.1)** is an answer by ask id (`decide`: a notification's Approve or Deny, or a Mac card's button). It replaces `notification` for those answers, which it named whatever the client was. A `decision` line (a client answering in the transcript) is still `phone` from a remote client and `mac-transcript` from a local one. A reader treats an entry with `notification` (written before v6.22.1) as it treats `decide`, and one with a `via` it does not know as `unknown`
- **An `approval`'s `client`, `client_id` and `remote`** (since v6.22.1, maha's entries only, each left out of an older entry and of miha's): `client` is `phone` for a client that registered a push token, else `mac`; `client_id` is the harness's number for the connection (an integer, not stable across harness runs); `remote` is a bool, true when the client came over the network. They name who answered, as `via` names how; they carry no name, address or token
- **`via` `watch` is never written:** the harness cannot tell a watch from a phone, so an approval decided from a watch says `phone`. A reader still accepts `watch`
- **`renamed` is the one entry of a rename:** maha writes one `agent` entry with `event` `renamed` and `from` and `to` the old and the new **directory names** (the stamp with the slug after it; not `conversation-changed`'s `id`, which is the short ID alone; the stamp, kept in `conversation`, never changes). Its `agent` is the new form. Entries written before the rename keep the old name in `agent` and are not rewritten, so a view that follows one agent through a rename joins on `conversation` (the stamp), never on `agent`
- **An `approval`'s `grants` and `pass_host`** (since v6.9.0) mark the grant of a pass, which was written as a plain `approval` before: `grants` is `five-minutes` (a `decide` `five-minutes`, or the terminal's) or `read-pass` (a Chrome read pass, with `pass_host`, the host it covers; not `host`, which is the entry's own key for the machine, in `audit::RESERVED`); both are left out of every other approval. The calls a pass later covers are `via` `pass`, as before. maha writes it for a client's answer, miha for the terminal and the read pass
- **`script-run`'s `sha`** (since v6.9.0) is the sha256, in hex, of the script file as it was when it ran, so a changed script, which runs on the host with no prompt, no longer looks like the one before
- **`script-run`'s `helpers_sha`** (since v6.14.0) is the sha256, in hex, over the sorted names and contents of the `_`-prefixed `.py` files beside the script, so a change to a helper shows as a changed version of the script; it is absent when the script has none (docs/reported-scripts.md). **`notify`** (since v6.14.0) is written only when true, so maha knows without reading the script's front matter
- **`script-run` is written for reported runs only,** by mito (docs/reported-scripts.md); a safe or unsafe script's run has its `tool-call` and no `script-run`. Its `run_id` named a record of the old run log, which is no longer written, so a new entry has none and a reader joins by `call_id`; an entry written before that may still carry it
- **One action may have two entries:** a curated script's run gets a `tool-call` from miha and a `script-run` from mito, with the same `call_id`; a view joins them, or hides the `script-run` when its `tool-call` is shown
- **Results are not stored:** only the outcome, the exit code and the duration; `conversation` and `call_id` find the call in its transcript
- **The fields of each kind are additive:** a writer may add one, and a reader ignores what it does not know


### The `notification` entries

Written by maha (since v5.19.0): what each ask was, where it was shown, and how it ended. An **ask** is what a notification is about: an approval, a question, or Macromail holding mail.

| `event`       | When                                                                                                      | Fields                                                                                                                                                                                                                                                                                                                                                                                                  |
| ------------- | --------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `asked`       | an ask begins, whether or not anything was pushed                                                         | `ask`, `ask_kind` (`approval`, `question`, `held`), `session_kind` (`agent`, `mover`), `subject` (the gate's subject, capped), `text` (the alert as pushed, capped), `category` (the push category), `pushed` (phones alerted, 0 when none), `on_screen` (bool)                                                                                                                                         |
| `shown`       | a client says it showed a notification (the `audit-notified` input, below)                                | `what` (`ask`, `held`, `mail`, `not-answered`, and since v6.9.0 `alert`), `ask` (when it is an ask's), `about` (since v6.9.0: for `what` `alert`, the `seq` of the alert entry), `session_kind`, `title`, `body` (capped), `client` (`mac` or `phone`), `client_name` (its `hello` name, when it sends one), `remote` (bool: it came over the network), `shown_at` (the client's own time, optional)    |
| `dismissed`   | a device dismissed the open ask                                                                           | `ask`, `ask_kind`, `client`                                                                                                                                                                                                                                                                                                                                                                             |
| `ended`       | the ask ends                                                                                              | `ask`, `ask_kind`, `outcome` (`answered`: a reply reached it; `withdrawn`: it ended with no reply), `where` (`mac` or `phone`; absent when withdrawn), `waited_ms`, `clock` (as on `tool-call`, for `waited_ms`)                                                                                                                                                                                        |
| `alerted`     | (since v6.9.0) a push or a banner that answers no ask: an alert, a crash, a reported script with `notify` | `what` (`alert`, `crash`, `script`), `about` (the `seq` of the entry it is about), `pushed` (phones alerted, 0 when none), `client` (`mac` or `phone`, the one that showed it; absent for a push alone), and for `what` `script` (since v6.14.0) `script` (the script's name) and `why` (`new`, `changed`, `helpers-changed`, `notify`; a value this build does not know reads as plain "Script alert") |
| `push-failed` | no longer written since v6.9.0: APNs refused a push                                                       | `ask` (when known), `ask_kind` (so a held ask's entry has its key), `device` (the first 8 hex digits of the token's SHA-256), `why`, `gone` (bool)                                                                                                                                                                                                                                                      |
| `refused`     | (since v8.19.0) a client's answer to an ask that the harness refused (docs/approve-five-minutes.md)       | `ask`, `answer` (the decision asked), `reason` (the harness's words), `client` (`mac` or `phone`)                                                                                                                                                                                                                                                                                                       |
| `reminded`    | (since the next release) an ask is still open after 2 minutes and maha pushes its alert once more         | `ask`, `ask_kind` (`approval`, `question`, `held`), `pushed` (phones alerted by the reminder), `on_screen` (bool, at the reminder)                                                                                                                                                                                                                                                                      |

- **Text is capped at 120 characters** (`audit::TEXT_MAX`, `audit::cap_text`: a longer one is cut to its first 119 characters and an ellipsis): `asked`'s `subject` and `text`, `shown`'s `title` and `body`, and an `approval`'s `subject`
- **An approval's answer is not repeated:** `ended` says *that* it was answered and *where*, and the `approval` entry says *what* (approved or declined) and *how* (`via`); a view joins them by the ask key
- **A Stop during an approval** is written as a declined `approval`, so its `ended` is `answered`
- **`alerted` is a push or banner that is no ask's:** an alert (`is_alert`, below), a crash (`agent` `ended` `crashed`, pushed as one push a minute when several crash together) or a reported script's run that is new or changed, or has `notify: true` (since v6.14.0 `what` `script` carries `script` and `why`; docs/reported-scripts.md). `about` is the `seq` of the entry that caused it, so a view folds it under that row. maha writes it when it pushes; a banner a front end posts for an alert is the front end's report, written as a `shown` (`what` `alert`, `about` the alert's `seq`)
- **`reminded` is written once per ask,** when the ask has been open 2 minutes and is not answered, withdrawn or dismissed (maha, `hub/push.rs`)
  - it repeats the ask's push to every phone, on the same collapse id, even when the ask is on screen
  - it has the ask key, so a view folds it under the ask's `asked`
  - nothing is written when pushes are off, or for the cold-resume gate
  - a reader that does not know it treats it as the JSON it is: fields are additive
- **`push-failed` is not written any more:** `asked`'s `pushed` already says how many phones were alerted, and the APNs detail goes to maha's own log. An entry already in the chain still reads as it did (it keeps its ask key, and is not notable), and a reader keeps folding it
- **No entries for the quiet end alerts and background pushes:** `ended` stands for them
- **`asked` with `pushed` 0 and `on_screen` true** says no notification went out because the person was watching: a view shows it as "Asked (on screen)"
- **`shown`'s `at` is when maha wrote it,** not when the client showed it; the client's own clock is `shown_at`, which a reader ignores when it is absent

#### The ask key

An ask's entries (`asked`, `shown` of an ask, `dismissed`, `ended`, `push-failed`, and the `approval` that answered it) share a key, which `audit::ask_key(entry)` gives:

- **For an agent:** `conversation` plus `ask`, the gate's serial as a string
- **For Macromail's held mail:** `session_kind` `mover` plus `ask` `held` (`audit::MOVER_SCOPE`); an `ended`, `dismissed` or `push-failed`, which carry `ask_kind` `held` and no `session_kind`, has the same key. That key is always the same, so **every held episode shares it**: a view folds a held ask's entries by order, from an `asked` to the next `ended`
- **No key:** an entry of another kind, one with no `ask` (a `shown` for mail waiting, an `approval` from miha), or one with no scope; `ask_key` answers `None`
- **An agent's `ask` is unique within a conversation and across harness runs,** so the pair names one ask for good, and a view folds an ask's entries under its `asked`. Held mail is the exception, as above
- **The join rules:** an `approval` joins its `tool-call` by `call_id` when it has one, else by the next-call guess above; a `script-run` joins its `tool-call` by `call_id`


### The `harness` entries

Written by maha (since v5.19.0), with no `agent` and no `conversation` (except a MICA's `pacing-set` and a `pacing-refused`, which carry the agent's own); `microspace` is the macrospace root.

| `event`          | When                                                                                  | Fields                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ---------------- | ------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `started`        | maha starts                                                                           | `version`, `pid`, `anonymous` (bool)                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `resume-queue`   | the resume queue settles                                                              | `mode` (`auto`, `ask`, `off`), `resumed` (a list of addresses), `held`, `skipped`, `failed` (lists, each `[{"agent","reason","detail"}]`)                                                                                                                                                                                                                                                                                                                  |
| `pacing-set`     | a change of the pacing was applied (since v6.22.1)                                    | `by` (the human's marker (`agents::STARTER_FELIX`) for a client's change, else the agent's address), `via` (`phone` or `mac-transcript` for a client's, `agent` for a MICA's), `change` (the line's own form: `{"policy":"finish"}`, `{"override":"maximum","for":"1h"}` or `{"back":true}`: docs/pacing.md), `client`, `client_id`, `remote` (the client that answered, as for an `approval`; for a MICA's change, the one whose `decide` yes allowed it) |
| `pacing-refused` | a MICA's `pacing-set` was refused (since v6.22.1)                                     | `change` (as above; `null` when the line could not be read), `detail` (the reason, as the `pacing-answer`'s `detail` says it). It has no `client` fields: nobody answered                                                                                                                                                                                                                                                                                  |
| `shells-resumed` | an agent's remembered shells were started again (since v8.4.0)                        | `agent` (its address, else its stamp), `shells` (a list of `{label, command}`, one per shell started)                                                                                                                                                                                                                                                                                                                                                      |
| `shells-dropped` | an agent was not found where the book says, so its shells were dropped (since v8.4.0) | `agent` (as above), `shells` (a list of `{label, command}`, one per shell dropped)                                                                                                                                                                                                                                                                                                                                                                         |
| `agent-restart`  | an agent restarted another by the `restart-agent` line (since v8.36.0)                | `by` (the caller's address), `target` (the target's address), `why` (`child` or `approved`), `reason` (the caller's, left out when none)                                                                                                                                                                                                                                                                                                                   |
| `chore`          | a macro harness chore's run ends, worked or failed (since v7.15.0)                    | `what` (`tmp-sweep`, `audit-trim`, `report-age` or `kept-mail`), `ok` (bool: true when the run worked), `detail` (one line: what it did, or why it failed)                                                                                                                                                                                                                                                                                                 |

- **The four are lists, never counts,** as the report's `ResumeEntry` had them (docs/resume-queue.md): `reason` and `detail` are left out of an entry when absent (`reason` usually with `held`, `detail` with `failed`)
- **It moved the resume report into the chain,** the last record only the reports held. `started` explains the `resumed` and `restarted` entries that follow it
- **`shells-resumed` and `shells-dropped` are one entry per agent** (`audit::shells_fields`, `EVENT_SHELLS_RESUMED`, `EVENT_SHELLS_DROPPED`): neither is routine, so the default view shows them. No fixture holds them: the chained ones are replayed through `append_to`, and a unit test checks the fields
- **A `chore` is written by maha** at the end of each run; the chores are no longer workers (docs/workers.md)
  - **Routine when `ok` is true,** so the default view hides the daily runs
  - **Notable when `ok` is false,** so a failure moves the badge; never an alert
  - **`kept-mail`:** the timer moved an ended agent's kept mail to its microbox's `archive/` before archiving the agent
    - `detail` names the agent and the ids
    - `ok` false says which couldn't be moved
  - **`detail` examples:** "removed 14 files, 2.1 GB", "permission denied: ..."
  - **An audit trim** writes its `chore` beside the `audit` `trimmed` it writes today
  - **Resume writes no `chore`:** its `resume-queue` entry and the agents' `resumed` entries record each run
  - **The pacer writes none:** `pacing-set` already records its changes


### The `sandbox` entries

Written by miha (since v6.9.0), at the end of the tool call a denial belongs to: what the sandbox refused, which was a `notice` in the transcript and a line in the toolbox's `sandbox-failures.log`, and in no chain. The agent, conversation and microspace are the call's.

| `event`    | When                                                                             | Fields                                                                                                                                                                                                                                                                                                                                          |
| ---------- | -------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `denied`   | at the end of the tool call it belongs to (one per op and target)                | `op` (`network`, `file`), `call_id` (absent for a core's own traffic), `target_host` and `target_port` (network; not `host`, the entry's own key for the machine), `detail` (file: the denial line, capped at 240 characters), `count` (how many times in the call), `unsandboxed` (bool, network only), `fence` (bool, written only when true) |
| `reported` | (since v7.6.0) at the end of the tool call it belongs to (one per op and target) | the fields of `denied` but `detail`, and `notify` (bool, written only when true: `[toolbox] web-reads` is `notify`)                                                                                                                                                                                                                             |

- **Network:** from the session proxy's reports with the verdict `denied`, which miha already receives; one entry per call, host and port (`target_host`, `target_port`)
- **File:** from the toolbox's reply, whose `sandbox_denials` lists the lines it used to write only to `sandbox-failures.log`; one entry per line. The runner can't name the rule or always the path, so `detail` keeps what the denial says
- **`fence` is true when the target is under `$(user-state)/audit/`,** the audit directory. It is best effort (miha knows the path exactly for its own file tools, and for a command checks `detail` and the command line); the fence itself is what stops the access. A fence denial is an alert and is notable; an ordinary denial is neither: agents meet them daily, and they are shown and recorded, not surfaced
- **A view joins** a `sandbox` entry to its `tool-call` by `call_id`, and folds it under it; one with no `call_id` has a row of its own


### The `config` entries

Written by miha (since v6.9.0), with the agent that started the session.

| `event` | When                                                                                               | Fields                                                                                                                                                                   |
| ------- | -------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `rules` | a session starts and the effective `[toolbox]` rules differ from the last start in this microspace | `sha` (the sha256 of the merged rules, as text in their order), `previous` (the last `sha`, absent the first time), `files` (the config files that hold rules, as paths) |

- **The chain holds the hash, not the rules:** the files are in git or on disk. miha keeps the last `sha` of each microspace in `$(user-state)/microharness/rules-seen.json`
- **Always notable,** so a change to what an agent may do moves the badge


### The `access` entries

Written by maha (since v6.9.0), with no `agent` and no `conversation`; `microspace` is the macrospace root.

| `event`     | When                                 | Fields                                                                                                                                                                                                                                             |
| ----------- | ------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `refused`   | the listener answers 401             | `remote` (the peer's address), `path` (the request's path with no query string: a client may send a token as a query parameter, so the writer strips the query in code), `count` (refusals gathered over one minute, written when the minute ends) |
| `paired`    | a phone's device token is first kept | `device` (the first 8 hex digits of the token's SHA-256), `client_name`                                                                                                                                                                            |
| `forgotten` | a device token is dropped            | `device`, `why` (`gone`, `removed`)                                                                                                                                                                                                                |

- **A token is never written,** only its short form (`device`: the first 8 hex digits of its SHA-256; entries written before maha's b374be1 keep the old form), and a refused request's bearer token is not kept at all: `remote`, `path` and the count are
- **Always notable;** `refused` is an alert (below)


### The `worker` entries

Written by maha (since v6.13.0), for each run of a scheduled worker (docs/scheduled-prompts.md): the run starts a turn that has no tool call of its own, so the entry is what shows it ran. It carries the agent and the microspace of the worker's `owner`, as any entry of an agent does. Ordinary commands add no entry beyond their `tool-call`.

| `event` | When                                   | Fields                                                                                                                                |
| ------- | -------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| `ran`   | a scheduled worker's run starts a turn | `worker` (the run's id), `what` (`prompt`, the only sort a schedule takes), `state` (how the worker stands when the entry is written) |

- **Neither notable nor routine:** it is a plain entry of the default view
- **`microprotocol_util::audit::{KIND_WORKER, EVENT_RAN}`** name the kind and the event, and `microprotocol::worker::ran_fields` makes the fields


### The `schedule` entries

- **Written by maha** (since v7.18.0), for each run of a scheduled prompt, and for missed runs it skipped (docs/scheduled-prompts.md)
- **It replaces the `worker` `ran` entry** for a prompt; the run starts a turn with no tool call of its own
- **It carries** the agent and microspace of the prompt's owner, as any entry of an agent does
- **`ran`:** a run starts a turn; fields `id` and `label`
- **`skipped`:** missed runs that were not started; fields `id`, `label` and `count`
- **Neither notable nor routine:** a plain entry of the default view
- **`audit::{KIND_SCHEDULE, EVENT_RAN, EVENT_SKIPPED}`** name the kind and the events


### The `reminder` entries

- **Written by maha** (since the next release), when a reminder fires (docs/scheduled-prompts.md, "Reminders")
- **It replaces the `schedule` entries** for new reminders; readers still show the old ones
- **`fired`:** the reminder fired and its turn was queued; fields `id`, `label` and `late_secs`, and `host_suspended` when set
  - **`late_secs`** (since v8.44.0): now minus the `next_due` it fired at, in whole seconds; 0 when on time
    - it is on every `fired` entry, for `every`, `at` and `calendar` reminders alike
    - an entry from before it has none: read it as unknown
  - **`host_suspended`** (since v8.44.0): `true` when the pass that fired it found the host had been suspended (the Mac slept)
    - absent otherwise, never `false`
- **`skipped`** (since v8.35.0): a due run was not fired, because its agent was inactive; fields `id`, `label` and `why` (`inactive`)
  - it is not the `schedule` kind's `skipped`, which has a `count`
- **It carries** the agent and microspace of the reminder's owner
- **Neither notable nor routine:** a plain entry of the default view
- **`audit::{KIND_REMINDER, EVENT_FIRED, EVENT_REMINDER_SKIPPED, WHY_INACTIVE, FIELD_LATE_SECS, FIELD_HOST_SUSPENDED}`** name the kind, the events, the `why` and the two `fired` fields


### The `place` entries

Written by maha (since v6.14.0), when the place the agents are given changes hands (docs/place.md): the place itself (its coordinates, towns and time zone) is never in the log, only that the source began sharing, or changed locality or time zone, or that the place was withdrawn or an offer refused. It is maha's own entry, one for each event, for all agents at once: it has no `agent` or `conversation`.

| `event`     | When                                                        | Fields                                         |
| ----------- | ----------------------------------------------------------- | ---------------------------------------------- |
| `shared`    | the source began sharing a place                            | `source_name` (the device's model, when known) |
| `changed`   | the place given to agents changed its locality or time zone | `source_name` (when known)                     |
| `withdrawn` | the place can no longer be given                            | `why` (`stale` or `off`)                       |
| `refused`   | a device offered a place and it was refused                 | `source_name` (the offering device)            |

- **Neither notable nor routine:** it is a plain entry of the default view
- **`microprotocol_util::audit::{KIND_PLACE}`** names the kind, `microprotocol::place::{EVENT_SHARED, EVENT_CHANGED, EVENT_WITHDRAWN, EVENT_REFUSED}` the events, and `microprotocol::place::audit_fields` makes the fields


### The `nano` entries

Written by maha (since v6.1.0), for what the phone's nanoagents did: the phone sends them in `audit-nano` frames (below) and maha stores each as an entry. The entries are the phone's word: maha checks their shape, not their truth, as it can't see a nanoagent run. A nanoagent is a chat or repo agent that runs on the phone against a provider, with no harness behind it.

Every entry has no `agent` and no `conversation`; `microspace` is the macrospace root, as for a `harness` entry. The common fields:

- **`client`** (`phone`), **`client_name`** (its `hello` name), **`remote`** (true, maha's own) and **`client_id`** (a UUID the phone keeps for its install; the frame carries it once)
- **`client_seq`** (the phone's own counter, from 1) and **`client_at`** (the phone's time when it happened, offset-aware). The entry's `at` is the moment maha wrote it
- **`nano`** (the conversation's id) and **`answer`** (the answer's number in the conversation); a `dropped` has neither
- **`title`**, only when the human named the conversation, capped at 120 characters; it is never the first message's line. An unnamed conversation has no `title`

| `event`     | When                                                                                                  | Fields                                                                                                                                                                                          |
| ----------- | ----------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `prompt`    | The human sends a message (`send`, `retry`)                                                           | `provider`, `model`, `repo` (when attached), `mode` (`chat`, `repo`, `car`), `bytes`, `retry` (bool, written when true)                                                                         |
| `answer`    | the answer ends                                                                                       | `outcome` (`done`, `cut-off`, `stopped`, `failed`), `why` (a failure's short words, capped), `bytes`, `tool_calls` (a count), `input_tokens` and `output_tokens` (when the provider says), `ms` |
| `tool-call` | a repo tool runs                                                                                      | `tool`, `path` (when it has one), `bytes` (content written, or read), `message` (`git_commit`'s, capped), `ok` (bool), `waiting` (a commit left waiting on Working Copy)                        |
| `asked`     | the push question is shown                                                                            | `ask` (the question's id), `repo`, `message` (the last commit's message, capped)                                                                                                                |
| `ended`     | the push question is answered                                                                         | `ask`, `outcome` (`allowed`, `cancelled`, `stopped`, `dismissed`, `replaced`), `waited_ms`                                                                                                      |
| `shown`     | an answer's notification goes out                                                                     | `body_bytes` (the preview's size; its text is an answer excerpt, so never stored)                                                                                                               |
| `dropped`   | **written by maha, never sent by the phone:** a frame's first `client_seq` is above the cursor plus 1 | `count` (the gap), `oldest_client_at` (the `client_at` of the first entry received after it)                                                                                                    |

- **Privacy:** prompts and answers are sizes only (`bytes`), never their text, whatever the field is called; a notification's body is `body_bytes`. The text a kind keeps (`title`, `why`, `message`) is capped at `TEXT_MAX`, as `NanoEntry::capped` does
- **One answer's entries share `nano` plus `answer`,** so a view folds a prompt, its tool calls, its push question, its notification and its answer. A retry gets a new `answer` number, with `retry` true on its `prompt`, and the cut-off answer it replaces keeps its own row
- **A declined push** is an `ended` with `cancelled`, and no `tool-call` `git_push` follows, as the tool never ran
- **Never notable:** `is_notable` never counts a `nano` entry, whatever its event, so a push, allowed or not, does not move the badge
- **No ask key:** `ask` here names the nanoagent's own question, not a harness ask, and `ask_key` answers `None` for a `nano` entry
- **`dropped` is the one `nano` entry the harness writes unasked.** It carries `client`, `client_name`, `remote` and `client_id`, and no `client_seq`. It is not the `audit` `dropped` (a rate cap)
- **Unknown events:** a reader shows a `nano` entry whose `event` it does not know as a plain row, and a field it does not know is ignored, as for every kind


### `category`

`audit::category(tool, args)` gives a tool call's category, for filtering; none for the rest.

- **From the tool's name:** `git-commit` is `commit`, `git-push` is `push`, `publish-release` is `release`, `install-release` is `install`, `start-agent` is `agent-start`
- **From the command of `run-shell` and its unsandboxed twin:** `git commit` is `commit`, `git push` is `push`, `fx-macromail send` is `mail-send`, `gh release` is `release`; the first command in the line that has one counts, and git's `-C` and `-c` options are skipped
- **Prefixes and suffixes:** an MCP prefix (`mcp__mica__git-push`) and an `-unsandboxed` suffix are ignored, and a curated script called through `run-safe-script`, `run-unsafe-script` or `run-reported-script` counts as the script


### The `audit` entries

- `{"event":"trimmed","file":"2026-08-01.jsonl","last_seq":N,"last_hash":"…","first_kept":{"seq":N+1,"prev":"<last_hash>","day":"2026-08-01"}}`: written before a file is deleted
- `{"event":"torn","file":"2026-11-22.jsonl","length":N,"sha256":"…"}`: the length and sha256 of the partial last line that was found
- `{"event":"break",…}`: a verify's finding, with fields the writer chooses; `seq` and `kind` as in a `chain` break
- `{"event":"dropped","client":"phone","remote":true,"count":31}`: since v5.19.0; maha dropped `count` `audit-notified` reports of one client because it was over the cap (`NOTIFIED_PER_MINUTE`, below), and writes this once when the minute ends. It is not notable


## The chain

```python
hash = sha256((prev + "\n" + json.dumps(entry_without_hash, sort_keys=True)).encode()).hexdigest()
```

- **`entry_without_hash`** is the whole entry as stored, without `hash`, and with `prev`; `json.dumps(…, sort_keys=True)` is Python's, with its default separators (`, ` and `: `) and `\uXXXX` escapes for everything non-ASCII, a surrogate pair for a character past U+FFFF; `microprotocol_util::pyfmt::dumps_sorted` is the same in Rust
- **`prev`** is the `hash` of the entry before, or the empty string for `seq` 1; a new file's first entry carries the previous file's last hash
- **The stored line** is compact JSON in UTF-8 (`json.dumps(entry, ensure_ascii=False, separators=(",", ":"))`), the keys in the order above; the hash does not depend on that form, only on the parsed entry
- **Verify hashes what is stored:** a verifier parses each line as a JSON value (`serde_json::Value`, never a typed entry), removes `hash` and hashes the rest, so unknown fields count


### The head, and a torn last line

- **The head** is the newest entry: `{"seq","hash","at"}`, where `at` is the head entry's `at` as it is in the entry
- **Finding it:** `append` reads the end of the newest file, from a window of 16 KB that doubles until it holds the last complete line, so any entry size finds it. The head is the last line that ends in a newline and parses to an object with a `seq` and a `hash`; a file with none (empty, or all garbage) leaves the head to the file before
- **A torn last line:** bytes after the last newline that are not a whole entry. `append` writes a newline, then an `audit` `torn` entry with their length and sha256, then its own entry, in one write; the chain carries on from the head before them
- **A last line that is a whole entry but for its newline** (its hash is right) is not torn: only the newline is added
- **Verify never fails on a torn line:** a line that is not an entry is a `torn` break at the `seq` it would have had, and the chain goes on


### Verify

`audit::verify_dir(dir)` verifies every file oldest first, `audit::Verifier` does it a line or an entry at a time (and resumes after a known head), and `audit::verify_range` takes entries.

- **`mismatch`:** the stored `hash` is not the hash of the entry, or `prev` is not the stored hash of the entry before. A break is local: the entry after a bad one links to what the bad one stored, so only the bad entry is named
- **`gap`:** `seq` is not the one before plus one (an entry is missing), or the log's first entry is past `first_kept.seq`
- **`torn`:** a line that is not an entry
- **`unknown`:** a kind a newer harness adds; a client decodes it (an `unknown` case in its enum, never sent by this build) and reads a failure only through `chain.ok`, which the harness computes
- **`ok`** is true when there is no `mismatch` and no `gap`; a `torn` break is reported but is not a failure
- **A trimmed entry** is checked to have a `first_kept` with a `seq`, a `prev` and a `day` that is a valid `YYYY-MM-DD` or empty (absent counts as empty), and to agree with itself: `first_kept.seq` is `last_seq + 1`, `first_kept.prev` is `last_hash`, and `first_kept.seq` is not past the entry's own `seq`; a bad one is a `mismatch`, and it does not move `first_kept`. Nothing else about `day` is checked
- **What the chain can't see:** entries cut off the end of the log. That is what the anchor's stored heads are for


## Retention

- **90 days:** maha deletes whole files older than that, once a day, by file name (which is UTC, so in order); `audit::trim(dir, stamp, who, keep_days, protect)` does it, and never the newest file
- **Before each deletion** it writes an `audit` `trimmed` entry (above), so the chain still starts somewhere known; the entry goes to the newest file, which may be a new one
- **`first_kept`** of the chain comes from the newest `trimmed` entry, or is `seq` 1 with an empty `prev` and an empty `day` when nothing has been trimmed. The log's first entry must be it: the same `seq` with the same `prev`; an older file a trim has written about but not yet deleted is fine
- **`first_kept.day` is a hint for a display** ("history starts after …"), **not a security check**: whoever deletes the log can write a trimmed entry, and its `day`, as well. It is empty, never absent, in what the harness sends
- **Size:** about 1 to 3 MB a day, so a few hundred MB at 90 days; maha warns past 500 MB


## Seen, and what is notable

Since v5.19.0, replacing the reports' read marks (removed in v6.0.0). One shared mark says how far the person has looked; `unseen` is what notable has come since.

- **`$(user-state)/audit/seen.json`:** `{"seen":SEQ}` (`audit::seen_path`, `audit::SEEN_FILE`), written by maha only; an absent or unreadable file reads as 0 (`audit::read_seen`)
- **`audit::raise_seen(dir, seq)`:** the **maximum wins**: a raise never lowers the mark, so the Mac and the phone can't undo each other. It takes `audit/.lock` (as an append does), writes `{"seen":N}` to a temp file (`.seen.json.tmp`), syncs it and renames it over `seen.json`, so a reader sees the old file or the new one; it answers the mark as it is after the raise, and a raise that does not exceed it writes nothing. The directory is not synced after the rename, so a crash can bring back the previous mark, which errs low (more rows shown as new)
- **`raise_seen` takes any `seq`,** and nothing lowers the mark, so one wrong `audit-seen` (a client bug, `u64::MAX`) would pin it for good and the badge would never count again. **The harness clamps `seq` to the chain's head** before it calls `raise_seen`
- **It is not a segment:** `segments` lists only `YYYY-MM-DD.jsonl`, so the chain, the verify and the trim never see it, and it is never `chflags uappnd`
- **Notable entries** (`audit::is_notable(entry)`) are what counts as new, what the reports counted, so the badge keeps its meaning:
  - every `script-run`, except (since v6.14.0) one of a git script (`audit::GIT_SCRIPTS`: `git-push`, `git-branch-delete`, `git-update-branch`), whose routine runs are too many to count; a `script-run` with no `script`, or a name not in the list, stays notable
  - (since v6.14.0) a `notification` `alerted` with `what` `script`
  - a `notification` `refused` (since v8.19.0; a client's answer the harness refused; docs/approve-five-minutes.md)
  - every `tool-call` whose `category` is `release` or `install`
  - an `agent` `started` with a `by` (one agent started another)
  - every `harness` `resume-queue`
  - (since v7.15.0) a `harness` `chore` whose `ok` is false
  - a `mail` with `first_from_other` true, which replaces the reports' `agent-first-message` record
  - an `audit` `break`, which a view also shows as the red banner
  - (since v6.9.0) an `agent` `deleted` or `archived`, except (since v7.17.0) an `archived` with `by` `auto`; every `config` entry; every `access` entry; a `sandbox` `denied` with `fence` true
  - (since v7.6.0) a `sandbox` `reported`; a `sandbox` `denied` with `detail` `read-cap`, `read-cap-again` or `send-cap`. A `notification` `alerted` with `what` `web-read` is not: its `reported` entry is
  - every other kind, and every kind this build does not know, is not notable: so no `nano` entry is, whatever its event, and an ordinary sandbox denial is not
- **The count:** `audit::unseen_in(entries, seen)` counts the notable entries with a `seq` above `seen`; maha adds it to every `chain` as `unseen` (below)
- **Marking:** opening the Audit trail sends `audit-seen` with the newest `seq` shown. There is no per-row mark and no Mark All Read: opening the trail is that
- **A client needs no follow filter to keep the badge true:** when a notable entry lands that a watcher's follow filter does not match, maha sends that watcher an `audit-appended` with no entries and a fresh `chain`


## Routine, notable and alerts

Since v6.9.0. Three rules say what a view does with an entry; none of them decides what is recorded. **Every entry is in the chain,** and one preset away in the view. The writers decide in code what goes in, and `audit::is_alert` decides what is surfaced: no instruction and no agent decides either.

| Rule                   | Says                                                                                | Used for                                                 |
| ---------------------- | ----------------------------------------------------------------------------------- | -------------------------------------------------------- |
| `audit::is_routine(e)` | the default preset (Actions) hides it                                               | the filter's `hide_routine`; a client's own default view |
| `audit::is_notable(e)` | it counts towards `unseen`, the badge                                               | `chain.unseen`; the filter's `notable`                   |
| `audit::is_alert(e)`   | it is surfaced: a push to the phones and a banner on the Mac, beyond being recorded | maha's push; a front end's banner and `audit-notified`   |

- **Routine:** a `tool-call` whose `sandboxed` is the bool `true` (miha writes it on every call), that has no `category` and whose `outcome` is `ok` or `error`; it fails towards showing, so a `tool-call` with no `sandboxed`, a `sandboxed` that is not a bool, or an outcome it does not know (`declined`, `interrupted`, or a newer writer's) is not routine and shows; a `harness` `started`; (since v7.15.0) a `harness` `chore` whose `ok` is true; an `audit` `trimmed`, `torn` or `dropped`. A folded entry (a `script-run`, an `approval`, a `notification`, a `nano`) is not routine: it shows under its row. Nothing routine is notable or an alert
- **Alerts, and only these:** an `audit` `break`; an `access` `refused` (a bad or missing bearer token); a `sandbox` `denied` with `fence` true; (since v7.6.0) a `sandbox` `denied` with `detail` `read-cap` (the first refusal by the read cap in the hour; the later ones, `read-cap-again`, are notable only). Every alert is also notable. Ordinary sandbox denials, a crash, a stop and an `end-agent` are not alerts: a crash is pushed (as an `alerted`, `what` `crash`), the rest are shown and recorded
- **A refused token** is gathered over a minute into one `access` entry with its `count`, and pushed at most once in ten minutes
- **A reported script** may opt in to a push for each run with `notify: true`, and a new or changed one is pushed (since v6.14.0; docs/reported-scripts.md); there is no banner. It is not an alert, as a crash is not; the git scripts' runs (`audit::GIT_SCRIPTS`) do not move the badge, and every other `script-run` does, as does the script's `alerted`
- **An ask is surfaced as an ask,** with its approval or answer; a usage limit is the limits design's (docs/limits.md)
- **What the chain keeps that the view hides:**
  - every sandboxed, uncategorised `tool-call`: reads, edits and sandboxed shell calls, with their outcome, exit code and duration
  - every `harness` `started`, and the `audit` `trimmed`, `torn` and `dropped` entries
  - the entries folded under a row: `approval`s, `notification`s, `script-run`s and `nano` entries
  - the ordinary `sandbox` denials, which the default preset shows but the badge does not count
  - the only thing that leaves the chain is `notification` `push-failed`, which is no longer written; the entries already written stay and still verify
- **Nothing already recorded stops being recorded or changes its form:** every field below is additive, and an entry written by an older build reads, hashes and verifies as before


## The anchor

What shows that the whole log was deleted, or its end cut off, is a copy kept off the machine.

- **Each head stored with its `at`:** the phone keeps `(seq, hash, at)` of the heads it sees; `chain.head` carries the `at`, so no second query is needed
- **Rules for the alarm** (scki implements them; they judge a trim only by what the anchor itself recorded before any tampering):
  - a returned hash that differs from a stored one
  - a stored head whose `at` is newer than (now − retention + 2 days) that comes back `null`, or falls below `first_kept.seq`
  - `null` for any stored `seq` at or above `first_kept.seq`
  - a `chain.head.seq` lower than the highest stored
  - a `first_kept.seq` that went backwards, or a `first_kept.prev` that does not match the stored hash at `first_kept.seq − 1` when it is held
  - `chain.ok` false: the banner names the `seq`s of `breaks`. The stored hashes the phone compares are the log's own `hash` strings, so a content edit that leaves every `hash` and `prev` alone passes every comparison above; only the harness's verify (a `mismatch`) shows it
  - `first_kept.seq` greater than `head.seq + 1`, which no real trim writes
- **`audit-verify`** is how it asks: the stored `seq`s in, the hashes the log holds out


### For the harness serving it

- **Cap `breaks`** in what is served: a file of garbage lines makes one `torn` break per line, and `chain` rides in every frame. An additive `breaks_total` can come later, since an unknown field is ignored
- **Verify incrementally:** `audit::verify_dir` and `audit::hashes` read every file; verify once at start, then `Verifier::resume` with each append
- **Cap the `seqs`** of one `audit-verify`


## The `audit` session

Served by maha itself, with no process, at location `.` (the macrospace root): `microprotocol::audit::KIND` and `LOCATION`. The `start` carries no payload, or, since v6.1.0, `{"client_id":"<uuid>"}` (`microprotocol::audit::Attach`): the phone's install id, so that the `chain` it is sent carries `nano_seq` (below). An attach with no `client_id` gets a chain with no `nano_seq`, and a phone that finds none sends no `audit-nano`. Old clients never start the kind.

The frames ride in the harness protocol's `event` and `input` payloads; a frame of a type a build does not know is skipped (`Event::Unknown`), and a field it does not know is ignored.


### Frames up

| `type`           | Fields                                                                                                                                                          | Answered by                                                                                                                              |
| ---------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `audit-query`    | `filter` (optional), `before` (a `seq`, optional), `limit` (optional)                                                                                           | `audit-page`, or `audit-error` with `kind` `query`                                                                                       |
| `audit-follow`   | `filter` (optional)                                                                                                                                             | nothing at once; then an `audit-appended` for each matching append (one live filter per watcher; a new follow replaces it)               |
| `audit-verify`   | `seqs` (required)                                                                                                                                               | `audit-hashes`, or `audit-error` with `kind` `verify`                                                                                    |
| `audit-notified` | `session` (a session id), `location` (a microspace) or `seq` (an alert's entry; since v6.9.0), `what`, `ask` (optional), `title`, `body`, `shown_at` (optional) | nothing on success; `audit-error` with `kind` `notified` (since v5.19.0)                                                                 |
| `audit-seen`     | `seq`                                                                                                                                                           | every watcher gets an `audit-seen` frame with the new `chain`; `audit-error` with `kind` `seen` when it can't be written (since v5.19.0) |
| `audit-nano`     | `client_id`, `entries` (at most 50, in `client_seq` order)                                                                                                      | an `audit-nano` frame down, to the sender alone; `audit-error` with `kind` `nano` (since v6.1.0)                                         |

- **`audit-notified`** is a client reporting a notification it showed; maha writes it as a `notification` `shown` entry (`microprotocol::audit::Notified`; `what` is `NotifiedWhat`)
  - **`what` `alert` (since v6.9.0)** reports the banner a front end posted for an `is_alert` entry, with that entry's `seq` in place of a session; maha checks that the `seq` names an alert entry of the chain, and writes the `shown` entry with `about` set to it. A front end sends it only to a harness whose `chain` has `alerts` true
  - `session` is required for `what` `ask`, `held` and `not-answered`; `location` for `mail` only; `seq` for `alert` only; `Notified::shape_error()` says what is missing (an empty string counts as missing), and a `what` this build does not know (`NotifiedWhat::Unknown`) is refused: every report is tied to something real
  - **maha checks what it is told:** a `session` must be a live one; `ask` must be the session's open ask or its last one; `mail` must name a microspace of the macrospace that has mail waiting, as the mover knows it; `title` and `body` are capped at 120 characters
  - **A rate cap per client:** `NOTIFIED_PER_MINUTE` (30 a minute); beyond it maha refuses the rest, and when the minute ends writes one `audit` `dropped` entry
  - maha resolves `agent`, `conversation` and `microspace` itself, and adds `client`, `client_name` and `remote` from the connection
  - who can send it: a client holding maha's bearer token; a sandboxed agent has no route, and a holder of the token could already answer approvals, so these checks guard against invented asks rather than close a new hole
- **`audit-seen`** raises the shared mark (`Seen { seq }`); the maximum wins, so a lower `seq` changes nothing and still answers. The harness clamps a `seq` above the chain's head to the head, so a wrong one can't pin the mark
- **`audit-nano`** (since v6.1.0) is the phone reporting what its nanoagents did; maha writes each entry as a `nano` entry (`microprotocol::audit::Nano`, `NanoEntry`, `NanoEvent`). Each entry is the fields of its `event` above, without the ones maha sets (`client`, `client_name`, `remote`, `client_id`), and with `event`, `client_seq`, `client_at`, `nano` and `answer`
  - **Shape:** `Nano::shape_error()` and `NanoEntry::shape_error()` say what is wrong: a `client_id` that is no UUID, more than `NANO_ENTRIES_MAX` entries, a `client_seq` that is 0 or does not rise along the frame (gaps are allowed: they are what a queue that lost entries leaves), an empty `nano`, a `client_at` that is no date-time with an offset, an `event` the phone may not send (`dropped`, or one this build does not know), an `answer` or `ended` with an `outcome` outside its list, a `tool-call` with no `tool`, an `asked` or `ended` with no `ask`, a `prompt` whose `mode` is not `chat`, `repo` or `car`. The text fields are capped at 120 characters by the harness
  - **All or none:** a frame with one entry that fails, or that would take the client over `NANO_PER_MINUTE` (300 entries a minute, separate from `NOTIFIED_PER_MINUTE`), is refused whole. **The cap counts the entries written,** after the skip of those at or below the cursor: a frame resent after a lost answer, or sent to two windows of one Mac, adds nothing to the count for what is already written, so a clean resend is never refused for it. A refused frame gets `audit-error` `nano` and writes nothing, so the resend is clean. The minute's window resets on the first frame that arrives after it, not on a timer
  - **At least once, written once:** every window of one Mac runs a maha and shares the log, so two of them may get one frame. Under `audit/.lock` the harness reads the cursor for the `client_id` (the larger of `$(user-state)/macroharness/nano-clients.json` and the last `client_seq` of that client's `nano` entries in the log, scanning back from the head only as far as the file's saved head), skips every entry at or below it, writes a `dropped` entry first when the first one left is above the cursor plus 1, appends the rest, and saves the file. A crash between the append and the save leaves a stale file, which the head check catches on the next frame
  - **The answer** is an `audit-nano` frame down to the sender alone, whose `chain.nano_seq` is the new cursor, the highest `client_seq` written for that `client_id`; a frame whose entries were all written already is answered the same way, and the phone drops what is at or below the cursor from its queue. An empty frame asks for the cursor
  - **Who can send it:** a holder of maha's bearer token, as for every input
  - **When the phone sends:** only to a harness whose `chain` carries `nano_seq`. On each attach it sets its next `client_seq` to at least `nano_seq + 1`, so a counter restored from an older backup does not skip new entries as written already


### Frames down

| `type`           | Fields                                                                       | When                                                                                  |
| ---------------- | ---------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| `audit`          | `chain`                                                                      | on attach, to that watcher alone; no entries                                          |
| `audit-page`     | `entries` (newest first), `next` (a `seq`, left out when none), `chain`      | a query                                                                               |
| `audit-appended` | `entries`, `chain`                                                           | an append that passes the watcher's follow filter                                     |
| `audit-hashes`   | `hashes` (`[{"seq":N,"hash":"<hex>"\|null},…]`, in the order asked), `chain` | a verify                                                                              |
| `audit-seen`     | `chain`                                                                      | the shared mark moved (or a raise left it as it was), to every watcher; since v5.19.0 |
| `audit-nano`     | `chain`                                                                      | the entries were written, or skipped as written already, to the sender alone; v6.1.0  |
| `audit-error`    | `kind` (`query`, `follow`, `verify`, `notified`, `seen`, `nano`), `detail`   | a request was refused                                                                 |

- **An entry** in a frame is the stored JSON, exactly as it is in the file
- **A page is `limit` entries at most** (200 when absent, never over 1000), those with a `seq` below `before` when it is given, newest first; `next` is the `before` for the next older page, and is left out when no older entry matches
- **`hashes` is an array,** because JSON has no integer keys; a `seq` no file holds has a null hash
- **`audit-error` ends the wait for a request:** the harness refuses an `audit-query`, `audit-follow`, `audit-verify`, `audit-notified`, `audit-seen` or `audit-nano` (too many `seqs`, a filter it cannot read, a report it can't resolve or over the cap, a mark it can't write, the log off) with it, because this session has no request id and its answers are asynchronous, so the usual `error` (a reply to a request) cannot carry it. `kind` names the refused request (a kind a newer harness adds reads as `unknown`, with the same meaning); `detail` is the harness's text, to be shown as it is, and may be empty. A client treats it as the answer to its oldest unanswered request of that kind (answers come in order, so "latest" is right only when one is outstanding; a client that has sent several requests of one kind matches a refusal to the oldest pending one, as it matches pages): it stops waiting, shows the text, and does not retry on its own. A refused `audit-follow` leaves the watcher's earlier follow filter as it was. An older reader skips the frame as it skips any unknown one (`Event::Unknown`), and then waits as it always did
- **The attach sends a small snapshot** and no entries, so a client needs no special case for a first frame


### `chain`

```json
{"ok":false,"head":{"seq":8,"hash":"…","at":"2026-11-22 21:10:00+08:00"},"first_kept":{"seq":1,"prev":"","day":""},"breaks":[{"seq":4,"kind":"mismatch"}],"seen":8,"unseen":0,"nano_seq":2}
```

- **`ok`:** no break other than `torn` (so false for a `mismatch`, a `gap` or an `unknown` one; the example above has a `mismatch`, hence `false`)
- **`head`:** the newest entry, `{"seq","hash","at"}`; null on an empty log
- **`first_kept`:** `{"seq","prev","day"}` as above; `day` is a string, empty when nothing has been trimmed
- **`breaks`:** `{"seq":N,"kind":"mismatch"|"torn"|"gap"}`, oldest first; a client reads a kind it doesn't know as `unknown`
- **`seen`** (since v5.19.0): the shared mark, `seen.json`'s `seq`; 0 when there is none. **`unseen`:** how many notable entries have a `seq` above it. The harness sends both in every frame; a chain from an older harness has neither, and a client decodes it as 0 (`#[serde(default)]`). `Verifier` and `verify_dir` leave both 0, as they know neither: the harness fills them in
- **`alerts`** (since v6.9.0): true when the harness takes `audit-notified` `what` `alert`; written only when true, so an older harness's chain has none and reads false, and a front end sends no alert report to it. It stands for "a 6.9.0 harness": it is also the sign that this harness takes the filter's `hide_routine`. `Verifier` and `verify_dir` leave it false; the harness fills it in
- **`nano_seq`** (since v6.1.0): the last `client_seq` written for the watcher's `client_id`, 0 when none; a number in the snapshot and in `audit-nano`, and left out when the attach named no `client_id` (or the harness predates it). Its presence says this harness takes `audit-nano`, and its value says where the phone resumes. `Verifier` and `verify_dir` leave it out (`None`); the harness fills it in


### The filter

`agents`, `microspaces`, `kinds`, `categories`, `outcomes`, `sandboxed`, `since`, `until`, `text`, (since v5.19.0) `notable` and (since v6.9.0) `hide_routine`, all optional, all ANDed; an empty list or an absent field matches everything.

- **A list** matches an entry whose field is any of its values; an entry without the field matches no list that names it
- **`sandboxed`** is a bool; an entry with none does not match
- **`since`** (at or after) and **`until`** (before) are moments in the form of an entry's `at`, compared as moments, each in its own offset
- **`text`** matches anywhere in the entry's JSON, ignoring case
- **`hide_routine`** (since v6.9.0) is a bool: when true, an entry that `audit::is_routine` says is routine does not match, ANDed with the other fields; absent or false changes nothing, and it is left out of the frame when false. It is the Actions preset, the default view, so a page is filled with entries that show; the hidden ones stay in the chain and one preset away. An older harness ignores it and shows every entry, so it is safe to send to any harness; a client sends it when the `chain` has `alerts` true (a harness that applies it, so its pages are full of rows that show), and otherwise hides routine entries itself with its own port of `is_routine`
- **`notable`** is a bool: when true, an entry matches only if `audit::is_notable` says so (see "Seen, and what is notable"), ANDed with the other fields; absent or false changes nothing, and it is left out of the frame when false. It is how a list shows exactly the set the badge's `unseen` counts, which `kinds` and `categories` can't say (they are ANDed). An older harness ignores it, so a client sends it only to a harness whose `chain` carries `seen`. Applies to `audit-query` and `audit-follow` alike; maha evaluates it, as it does the rest
- `microprotocol::audit::Filter::matches(&entry)` is the reference; maha may keep an index so the filter lists fill at once


## Fixtures

`docs/fixtures/audit-log/` holds log files and `docs/fixtures/audit-session.jsonl` a session's frames, each line `{"dir":"up"|"down","note":…,"wire":…}`; `crates/microprotocol/tests/audit_fixtures.rs` reads them, so a client's decoder can use them knowing they match the wire.

- `valid.jsonl`: a chain of every kind
- `broken.jsonl`: `valid.jsonl` with one entry changed and its hash left: a `mismatch`
- `unknown-field.jsonl`: an entry with a field no writer of this version knows, in the hash
- `non-ascii.jsonl`: non-ASCII text, a character past U+FFFF, and control characters, in arguments, paths and subjects
- `torn.jsonl`: a valid log whose last line was cut short
- `trimmed.jsonl`: a log after a trim, starting at its `first_kept`, with the `trimmed` entry
- `notifications.jsonl`: one entry of each kind v5.19.0 adds: `harness` `started` and `resume-queue`, `notification` `asked`, `shown`, `push-failed`, `dismissed` and `ended` for one approval (key `2026-11-23-100000+0800` plus `41`), an `approval` with that `ask` and its `call_id`, the same events for Macromail's held mail (key `mover` plus `held`), a `mail` with `first_from_other`, and an `audit` `dropped`; the test checks its chain, `is_notable` (only the resume queue and the first mail) and `ask_key` over it
- `alerts.jsonl` (since v6.9.0): one entry of each kind and event v6.9.0 adds, in a log of a morning: a `harness` `started`, a `config` `rules`, two sandboxed `tool-call`s (routine), a five-minute pass and a read pass (`approval` with `grants`), a `script-run` with `sha`, a network and a file `sandbox` `denied` (one joined to its call) and a fence one, an `access` `paired`, `refused` and `forgotten`, a `notification` `alerted` about the refusal, an `agent` `deleted` and `archived`, an old `notification` `push-failed`, and an `audit` `break`; the test checks its chain, each entry's fields, and `is_routine`, `is_notable` and `is_alert` over it (routine: the harness start and the two tool calls; alerts: the fence denial, the refused token and the break; every alert notable)
- `script-notify.jsonl` (since v6.14.0): a log of ten entries for the script alerts: runs of `git-update-branch` (with `helpers_sha`) and `git-push` (not notable), `publish-iphone` with `notify` (no `helpers_sha`), a failed `notarise-app` run and `publish-release`, and the `notification` `alerted`s with `what` `script` and `why` `changed`, `helpers-changed`, `notify` and `new` (one with `pushed` 0), and one `quarantined` (a `why` this build does not know); the test checks its chain, each entry's fields, `is_notable` (every entry but the two git runs) and `unseen_in`
- `web-reads.jsonl` (since v7.6.0): a `sandbox` `reported` (and one with `notify`), its `notification` `alerted` with `what` `web-read`, a `denied` for each of `read-cap`, `read-cap-again` and `send-cap`, and an ordinary denial; the test checks its chain, and `is_notable` (every entry but the push and the ordinary denial), `is_alert` (the `read-cap` denial only) and `is_routine` (none)
- `approval-choice.jsonl` (since the release after v8.49.0): three `approval` entries of an `ask-yes-no` question, with `choice` `yes`, `no` and `cancel`; the first two are `approved`, the last `declined`
- `wall-clock.jsonl` (since the next release): a `tool-call`, a `script-run` and a `notification` `ended`, each with `clock` `"wall"`
- `nano.jsonl`: one entry of each `nano` event: a repo answer in an unnamed conversation (no `title`) with tool calls, a declined push and its notification, a `dropped` for a gap of three `client_seq`s, and a named conversation with a failed answer and its retry, between a `harness` `started` and a `mail` with `first_from_other`; the test checks its chain, that no `nano` entry is notable, that every entry reads back as a `NanoEntry` with no shape error, that no text of a prompt or answer is in it, and the `dropped`'s `count`
- `audit-session.jsonl` also holds the `audit-notified` and `audit-seen` frames up, the `audit-seen` frame down, and the refusals of each; its `chain`s carry `seen` and `unseen`. Since v6.1.0 it also holds a snapshot with `nano_seq`, an `audit-nano` frame up and its answer down, and two refusals (a shape error, and the rate cap); the test checks that the `detail` of a shape refusal is `Nano::shape_error`'s text and that `nano_seq` is the last `client_seq` taken
- a 6.0.0 reader reads the new frames as it reads any it does not know: the test decodes the `audit-nano` frames with a copy of the 6.0.0 `Event`'s shape, which has no such type and skips them, and the snapshot's `chain` with its key ignored
- `check.py`: a standard-library-only Python script (`uv run docs/fixtures/audit-log/check.py`) that rehashes every file with `hashlib` and `json.dumps(sort_keys=True)`, checks each stored line is `json.dumps(entry, ensure_ascii=False, separators=(",", ":"))`, and says whether the breaks are the ones expected; the reference for a writer in another language that is not the Rust under test
- the test replays every log above that verifies (all but `broken`, `torn` and `trimmed`) through `audit::append_to` and compares the bytes, so a writer in another language can be checked against them too


## Versions

| Version | Change                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 5.14.0  | the audit log: `microprotocol_util::audit`, and the `audit` session's frames (additive)                                                                                                                                                                                                                                                                                                                                                                                |
| 5.16.0  | the `audit-error` frame (additive); notes on `approval`, `via` and `script-run`                                                                                                                                                                                                                                                                                                                                                                                        |
| 5.19.0  | the `notification` and `harness` kinds; `approval`'s `ask` and `call_id`; `mail`'s `first_from_other`; the `dropped` entry; `run_id` optional; the seen mark (`seen_path`, `raise_seen`, `is_notable`, `unseen_in`, `ask_key`, `cap_text`); `chain`'s `seen` and `unseen`; the filter's `notable`; the frames `audit-notified` and `audit-seen`, and `audit-error`'s kinds `notified` and `seen`; the gate's optional `call_id`; the reports deprecated (all additive) |
| 6.0.0   | the reports are removed (`microprotocol::reports`, `microprotocol_util::reports`, the `reports` session kind and its fixtures); `Tier`, `ARGUMENT_CAP`, `cap_argument` and `arguments_of` move to `microprotocol_util::audit`                                                                                                                                                                                                                                          |
| 6.1.0   | the `nano` kind (`prompt`, `answer`, `tool-call`, `asked`, `ended`, `shown`, `dropped`), `microprotocol::audit::{Nano, NanoEntry, NanoEvent, Attach}` and `Input::Nano`, `Event::Nano`, `Refused::Nano`; `chain`'s `nano_seq`; the start's optional `client_id`; `NANO_PER_MINUTE`, `NANO_ENTRIES_MAX`; `is_notable` never counts a `nano` entry (all additive)                                                                                                        |
| 6.9.0   | the `sandbox`, `config` and `access` kinds; `script-run`'s `sha`; `approval`'s `grants` and `pass_host`; `agent` `deleted` and `archived`; `notification` `alerted`, and `push-failed` no longer written; `audit::{is_routine, is_alert}` and a wider `is_notable`; `audit-notified` `what` `alert` with `seq`; `chain`'s `alerts`; the filter's `hide_routine`; `alerts.jsonl` (all additive)                                                                         |
| 6.13.0  | the `worker` kind (`ran`), `audit::{KIND_WORKER, EVENT_RAN}` and `worker::ran_fields` (additive)                                                                                                                                                                                                                                                                                                                                                                       |
| 6.14.0  | `script-run`'s `helpers_sha` and `notify`; `notification` `alerted`'s `script` and `why`; `audit::{WHAT_SCRIPT, WHY_NEW, WHY_CHANGED, WHY_HELPERS_CHANGED, WHY_NOTIFY, GIT_SCRIPTS}`; `is_notable` counts an `alerted` `script` and no longer a git script's `script-run`; `script-notify.jsonl`; the `place` kind (`shared`, `changed`, `withdrawn`, `refused`), `audit::KIND_PLACE` and `place::audit_fields` (additive, except that the badge counts fewer runs)    |
| 6.22.1  | `approval`: `via` `decide`, and `client`, `client_id`, `remote`; `harness`: `pacing-set` and `pacing-refused` (docs only: entries have open fields, so no type changes)                                                                                                                                                                                                                                                                                                |
| 7.6.0   | the `sandbox` `reported` event and the `read-cap`, `read-cap-again` and `send-cap` details; `notification` `alerted`'s `what` `web-read`; `is_notable` and `is_alert` count them; `web-reads.jsonl` (all additive)                                                                                                                                                                                                                                                     |
| 7.15.0  | the `harness` `chore` event (`what`, `ok`, `detail`): routine when `ok`, notable when not (`audit::EVENT_CHORE`, `CHORE_TMP_SWEEP`, `CHORE_AUDIT_TRIM`, `CHORE_REPORT_AGE`, `audit::chore_fields`; `is_routine` and `is_notable` count it)                                                                                                                                                                                                                             |
| next    | the optional `clock` (`"wall"`) on `tool-call`, `script-run` and `notification` `ended`: the figure counts sleep; `wall-clock.jsonl` (additive)                                                                                                                                                                                                                                                                                                                        |
| next    | the optional `choice` on `approval`: the id chosen at a gate with choices, and `approval-choice.jsonl` (additive)                                                                                                                                                                                                                                                                                                                                                      |

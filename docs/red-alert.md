# Red Alert: the command and its record

Covers `microprotocol::red_alert`: the words of the command, the record and the wire pieces. What each harness does with an alert is in that harness's own docs (093432).


## The words

- **Only the human's lines are parsed:** a `line` with no `origin` ([line-origin.md](line-origin.md)); a reminder, a starter's task, a mail nudge or an agent's own `/red-alert off` reaches the agent untouched
- **`parse_line(text) -> Option<Line>`:** `Line` is `Declare { topic }`, `Status` or `Off`
- **The names:** `red-alert`, `stop-everything` and `big-red-button`, each also joined (`redalert`) or as separate words (`red alert`)
- **With a slash:**
  - the first word, lower-cased, is a prefix of a name at least as long as its shortest unique prefix: `red`, `sto`, `bi`
  - `red alert`, `stop everything` and `big red button` as separate words read as the name too
  - after the name: `status` and `off` are those commands, anything else declares that topic
  - a bare name declares, with the line as typed (without the slash) as the topic
- **Without a slash:**
  - the whole message, lower-cased, with any closing `.` and `!` dropped
  - split on runs of spaces, hyphens, commas and full stops, its words spell one name, or two different names in either order
  - any other character (a `?`, a digit) or any other word is no match
  - an unmatched line goes to the agent as any line
- **`NAMES`:** the one list of names and shortest prefixes; miha's guard test checks it against its `COMMANDS`


## The record

- **Path:** `<home>/.local/state/fx-agents/red-alert.toml`, with `<home>` from the password database, never `HOME`
- **Fields:** `topic`, `started`, `by`, and `builds` (written only by `build-queue`, only while on)
- **On:** the file parses with a non-empty `topic`
- **Writes:** whole file, atomic, through `red_alert::update_at`
  - it re-reads the record under an exclusive `flock` on `red-alert.lock` beside it, so a writer keeps every field it doesn't own
  - the hub, MICA under no hub and `build-queue` all take the lock; readers take none
- **Two homes:** mitp's Rust for the harnesses, and arch's `scripts/_red_alert.py` for the Python scripts
  - the fixture below is the guard: mitp's test parses it, and arch's test holds the same text
  - **change both together:** arch's copy is the test of `_red_alert.py`


### Fixture

```toml
topic   = "the build queue is stuck"
started = "2026-12-22T20:00:00+11:00"
by      = "felix"
builds  = 2
```


## The wire

- **Stop mark:** `agents::Stop` gains `cause`, `""` or `red-alert` (`STOP_CAUSE_RED_ALERT`); an old mark reads as `""`, and "let all go" lifts only `red-alert` marks
- **Request from a MICA:** `{"type":"red-alert","req":"r1","topic":"..."}` (`ui_events::Event::RedAlert`), `declare` only, answered with `stop-answer`
- **Feature:** `HARNESS_FEATURE_RED_ALERT` (`red-alert`) in the `harness` line, as `agent-stop` is
- **Start refusal:** `StartRefusal::RedAlert` (`red-alert`): a Red Alert is on
- **Process walk:** `microprotocol_util::process` (`Proc`, `descendants`, `still_alive`, `snapshot`), moved from mito's `stop.rs`

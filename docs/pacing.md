# Pacing


The macro harness paces the agents to the quota left: it works out how many turns may run at once (slots) from each usage window's utilization, its reset and the rate the agents spend it at, and holds the start of a harness-started turn when no slot is free. The design is fx-agents-arch's `docs/2026-11-28-pace-to-quota-design.md`; this document is the wire, the types are in `microprotocol::pacing`, and the pacer, its calculation and its files are fx-macroharness's. This crate holds the shapes only.

Everything here is additive and **since v6.16.0**. Nothing is dropped, renamed or newly required: an older reader skips the new event and ignores the new field, and a name this build doesn't know reads as the `other` of its type.


## The parts

- **The state:** the `pacing` event, a last-value event from the macro harness to every client
- **The held row:** the summary's `held`, on an `idle` agent whose next harness-started line waits for a slot, or on a `limited` agent whose window limit has passed and whose try waits
- **The input:** a client's `pacing-set`, and a MICA's, which is answered
- **The resume queue's note:** `pace` on the queue's snapshot, whose meaning changed (docs/resume-queue.md)

```
macro harness  ──  event {type: "pacing", …}  ──▶  every client      (a last-value event, replayed on attach)
macro harness  ──  summary {…, "state": "idle" | "limited", "held": "pace"}  ──▶  every client
client         ──  {type: "pacing-set", …}  ──▶  macro harness       (no answer: the new state follows as `pacing`)
MICA           ──  ui {type: "pacing-set", req, …}  ──▶  macro harness  ──▶  MICA {type: "pacing-answer", req, ok}
```


## The `pacing` event

`Event::Pacing(Pacing)`. A last-value event like `usage-spend`: the whole state each time, sent at each change of policy, override, speed, slots or in use, and replayed to a client that attaches later. MICA never sends it. Every field is optional on decode, and an absent one is left out on encode.

- **`policy`:** the policy chosen
  - `finish`: spend each window's allowance, less a reserve, by its reset
  - `economy`: at most one slot, and helpers held
  - `maximum`: as many slots as the macrospace allows, until a window's budget is gone
  - `off`: the pacer shows its calculation and holds nothing (the limited state still holds)
  - a name this build doesn't know reads as `other`
- **`override`:** one for a while, with its end; absent when there is none
  - `policy`: the policy it applies
  - `until`: when it ends, in epoch seconds; the pacer falls back to `policy` then
  - `by`: who set it: the human's marker (`agents::STARTER_FELIX`), or an agent's address
- **`speed`:** how fast the agents go, as an app words it: `on-course`, `slowing`, `stopped`, `maximum` or `economy`; anything else reads as `other`
- **`slots`:** the turns that may run at once now; 0 stops new ones. It reads as 0 when absent, so **a client shows no Pace line when `speed` is `other`** (a partial or newer state), never "Stopped" from the 0
- **`in_use`:** the agents in a turn now
- **`reason`:** why the speed is what it is
  - `window`: a window's figures set it, named by `limiting_window`
  - `reserve`: a window's budget less its reserve is gone; stopped until it resets
  - `credit`: a window is rejected and the credit rule allows nothing more today
  - `policy`: the policy decides it
  - `override`: an override decides it
  - `learning`: no trusted rate yet (a start with no samples, a relaunch, a flat figure)
  - `api`: no figures at all (an API provider); the fixed number of slots
  - anything else reads as `other`
- **`limiting_window`:** the window that sets the slots (`five_hour`, `seven_day`), when one does
- **`windows`:** each window's target, in the order of the usage figures; empty (and left out) when there are no figures
  - `name`: the window, as `usage-limits` names it
  - `target`: the share to end the window at, 0 to 1 (`1 - reserve`); an app draws a line from now to it at the reset
  - `projected`: the share it is expected to reach at its reset at the present rate; absent while the rate is not trusted
  - `resets_at`: when it resets, in epoch seconds
  - `slots`: the slots this window alone allows; the least over the windows is the top-level `slots`
  - `reason` (since 6.21.0): why this window gives the slots it does: `window` (its figures), `reserve`, `credit` or `learning`; a name this build doesn't know reads as `other`, and a client treats any value outside these four (`policy`, `override` and `api` decode as themselves) as no reason. A window rejected as a whole, with no figures, may be a row with only `name` and `reason`
- **`observed_at`:** when the pacer worked it out, in epoch seconds
- **The pacer's own figures (since 6.21.0),** each left out when absent:
  - `max_slots`, `api_slots`: the config's limits (`api_slots` is the fixed number for an API provider)
  - `wanting`: the agents waiting for a slot; held, or granted and not yet in a turn, so it can exceed the number of `held: "pace"` rows
  - `reserve`: the share kept back, 0 to 1
  - `credit_per_day`: the credit rule's allowance, and `spent_today`: the extra-usage spend since the local day began (`usage-spend`'s `used` is the month's); both in major units of `usage-spend`'s `currency`

Fractions, and the two amounts, are JSON numbers, as in `usage-limits`.

```json
{"type":"pacing","policy":"finish","override":{"policy":"maximum","until":1796083200,"by":"felix"},"speed":"maximum","slots":8,"in_use":5,"reason":"override","windows":[{"name":"five_hour","target":0.9,"resets_at":1796083200}],"observed_at":1796072400}
```


## Switching accounts (since v7.17.0)

The macro harness's pacer may move the agents between Claude accounts by itself.

- **Config:** `[pacing] accounts` in the macrospace config, a list of account names, preferred first (`default`, `anthropic` or `anthropic1` for the base account)
  - fewer than two names: no switching
  - a name not in `claude-accounts.json` is logged and skipped
- **Spent:** an account is spent when it should be left for another
  - **while another account is free to move to:** the active account is spent only at 100% in a window, or when its figures are `rejected` with a reset ahead
  - **on the last free account:** the reserve holds, so it is spent at any window at or over `1 - reserve`, as the pacer gives it 0 slots
  - only `rejected` counts as a status: `allowed_warning` is not spent
  - a window whose `resets_at` is past counts as 0%
- **Move on:** when the active account is spent, to the first later account in the list that is not
- **Move back:** when an earlier account is free again, a minute after its reset (`LIFT_GRACE`)
- **No flapping:** an account left as spent is skipped until what spent it resets, plus a minute (`LIFT_GRACE`); when no reset is known, for 10 minutes (`RETRY_AFTER`)
- **The event's `reserve`** reads 0 while another account is free, since the reserve is not held then
- **The human's own switch** pins that account until it is spent
- **How:** the pacer runs `fx-microharness --claude-account NAME`, so miha stays the only writer of `claude-accounts.json`
- **What a client sees:** a new `active` account in the `claude-accounts` line ([emergency-provider.md](emergency-provider.md), "The gauge rule"), and the agents held by the old account's limit resumed
- **The pacing event:** an optional `account_switch` field, `{from, to, why}`, on `pacing` (`pacing::AccountSwitch`)
  - `from` is the active account, and `to` the one it moved to, both account names as in `[pacing] accounts`
  - they are untrusted text: a reader caps them and drops control characters, as for any account name
  - `why` is `spent` (the account's window was spent), `lifted` (a window of the account it moved to was lifted), `failed`, `all-spent`, or `pinned` (the human's own switch)
  - `failed`: the `--claude-account` run that would switch failed, so nothing moved and `to` is the account it tried
  - `all-spent`: every listed account is spent, so nothing moved and `to` is empty
  - maha sets it at a switch or a failed try, and it stays until the next one
  - a `why` this build doesn't know reads as `unknown`, not an error
  - absent when there is no switch to explain, and from an older harness; an older client ignores it
  - `reason` gains no value: it stays the closed list above


## A held agent

`agents::SummaryFields::held` (`pacing::Held`): `pace`, on an agent whose next harness-started line (a mail nudge, a scheduled prompt, a queued resume) waits for a free slot. It goes when the pacer grants one.

- **Where it appears:** on an `idle` agent, or on a `limited` agent whose window limit has passed and whose try waits
  - a credit limit never carries it: the human still has to act

- **No new state word:** an older app maps an unknown state to `unknown`, which it shows as ended; a held agent is idle, or limited, with a note
- **Absent when nothing holds it,** and from a macro harness without the pacer; a value this build doesn't know reads as `other`
- **A running turn is never held:** the pacer holds the start of a turn, not one that is running


## `pacing-set`

A client's request to the macro harness: `{"type":"pacing-set", …}`, one of three forms, and nothing else.

| form     | wire                                                    | does                                      |
| -------- | ------------------------------------------------------- | ----------------------------------------- |
| policy   | `{"type":"pacing-set","policy":"finish"}`               | chooses the policy; it stays              |
| override | `{"type":"pacing-set","override":"maximum","for":"1h"}` | a policy for a while                      |
| back     | `{"type":"pacing-set","back":true}`                     | ends the override now: back to the policy |

- **`for`:** `30m`, `1h` or `reset` (until the next reset of the five-hour window); left out, it reads as `reset`, and is written whole
- **A request that is not exactly one form is refused on decode:** none, two forms, `for` with a policy or `back`, `back` false, a policy this build doesn't know (`other` is no policy to ask for), a `for` it doesn't know; the test is `Change::check`
- **No answer:** the new state follows as a `pacing` event; a refused request is the macro harness's to drop
- **Who may:** the macro harness's rule, not this crate's: an app client may; an agent only through MICA, below

A MICA's `set-pacing` tool: `Event::PacingSet { req, … }` in the `ui` line, the same three forms with a `req`; the harness answers `Request::PacingAnswer { req, ok, detail }`. The client's `pacing-set` and MICA's differ only by the `req` and by how they decode.

- **MICA's decodes leniently:** a policy or `for` this build doesn't know reads as `other`, and a line that is not exactly one form reads as `Change::Other`, so the line always yields its `req`; the harness runs `Change::check` and answers `ok: false` with its `Err` as the `detail`, and the tool never waits for an answer that doesn't come (a newer MICA's policy is the case)
- **The client's decodes strictly,** by the same check, as it has no answer
- **Only the macro harness writes `pacing-answer`,** as only it writes `place`: it is a harness-only line, and the macro harness refuses one that comes from a watcher, as otherwise a watcher could forge `ok: true` to the model

- **Offered by the harness:** `HARNESS_FEATURE_PACING` (`pacing`) in its `harness` line; a MICA that was not offered it has no `set-pacing` tool
- **`ok`:** the change was made; the new state follows to every client as `pacing`
- **Not `ok`:** nothing changed, and `detail` says why in a line for the model (the agent is `away`, the session was not offered `pacing`); omitted when empty. A human's "no" is never an answer on the wire: see the next point
- **Always the human's y/N, and who enforces what** (the rules are the programs', never this crate's):
  - **MICA:** the y/N is MICA's ordinary tool approval, so `pacing-set` is sent only after the human said yes; MICA also refuses the `set-pacing` tool while the agent is `away`
  - **maha:** checks `away` again for itself (from the summary) and accepts `pacing-set` only from a MICA session it offered `pacing` to; it takes the setter from the session the line came on, never from the request (there is no `by` in `pacing-set`)
  - **A decline:** comes from MICA's own gate, which answers its tool call itself; a `pacing-set` is never sent for it, and maha never sends a "the human declined" `detail`, so neither program prompts a second time

```json
{"type":"pacing-set","req":"p2","override":"maximum","for":"1h"}
{"type":"pacing-answer","req":"p2","ok":false,"detail":"the agent is away"}
```


## The resume queue

The queue starts `min(AT_ONCE, free slots)` entries at a time; the 80% single-file rule is gone. Its `pace` note follows the slots: `single` for one free slot, and the new `paced` for more than one but fewer than `AT_ONCE`. The meaning of `single` changed with it; see docs/resume-queue.md.


## Older readers

- **An older app, or one that predates 6.21.0:** ignores the pacer's own figures and each window's `reason`; a client of 6.21.0 or later shows what is there and nothing for what is absent (an older harness sends none of them)
- **An older app:** ignores the `pacing` event and the `held` field, and shows a held agent as idle, or as limited when it is limited; reads `pace: paced` as `other`, and shows no note
- **An older macro harness:** sends none of it; a client shows no pacing, and draws nothing for an absent event
- **An older MICA:** never sends `pacing-set`, and skips `pacing-answer`
- **The fixtures:** `docs/fixtures/pacing.jsonl` (read by `tests/pacing_fixtures.rs`, with the older-reader tests) and the `pacing`, `pacing-set` and `pacing-answer` lines of `docs/protocol-catalog.jsonl`

# Usage limits and cold-resume gates

The wire for the design in fx-agents-arch's `docs/2026-11-26-limits-and-cold-resume-design.md` (Parts 1, 2, 4 and 5): how a core says a usage limit stopped a turn, how MICA tells its harness, how the harness shows the agent as limited, and how an approval offers more than yes and no. The serde types are in `crates/microprotocol/src/limits.rs`, with the lines that carry them in `core_wire.rs`, `ui_events.rs`, `agents.rs` and `resume.rs`; the fixtures are in `docs/protocol-catalog.jsonl` and `docs/fixtures/resume-limited.jsonl`, and `tests/limits_fixtures.rs` reads them as a reader of v6.5.0 would. Since fx-microprotocol v6.6.0, an addition under JSONL protocol 2 and core protocol 3: every field is additive, and nothing needs a `hello` feature.


## The core wire: `turn_end.limit`

```json
{"type":"turn_end","outcome":"failed","status":{"percent":41,"resendable":true},"limit":{"kind":"window","source":"claude-subscription","window":"five_hour","resets_at":1795688400,"topup":true,"message":"You've hit your session limit · resets 6:20pm (Australia/Perth)"}}
```

| Field       | Type                    | Meaning                                                                                                      |
| ----------- | ----------------------- | ------------------------------------------------------------------------------------------------------------ |
| `kind`      | string                  | `window`, `credit`, `cap`; any other value (and an absent one) reads as `other`                              |
| `source`    | string, optional        | the `usage-limits` source (`claude-subscription`) when there is one                                          |
| `provider`  | string, optional        | otherwise the provider's name (`anthropic-opus`)                                                             |
| `account`   | string, optional        | the Claude account the agent was on when the limit hit (the `claude_accounts` name, never an email or token) |
| `window`    | string, optional        | the window's name as the provider gave it (`five_hour`, `seven_day`); shown as given when unknown            |
| `resets_at` | epoch seconds, optional | when the limit lifts; absent for credit, and for a cap whose text gave none                                  |
| `topup`     | bool, sent only if true | the human can lift it sooner by topping up (extra usage is out too, or the kind is credit)                   |
| `message`   | string, optional        | the provider's own words: shown, never parsed                                                                |

- **`outcome` stays `failed`:** a reader that doesn't know `limit` does what it does today (the turn stays resendable)
- **Only a stop of any length is a limit:** a per-minute rate limit the core retries is no `limit`
- **`account`:** since v6.18.0, additive: absent when unknown, and an older reader ignores it (docs/claude-accounts.md); it rides on the `limit` event too, as the `limit` event's object is this one with `since` and `beacon_to`. The summary's `limit` (`LimitSummary`) carries it too since v6.22.0, so a row can name the account without the agent's own events
- **Types:** `core_wire::TurnEnd` (with `Outcome`, whose unknown values read as `other`) and `limits::Limit`


## The `limit` event (ui events, MICA to the harness)

```json
{"type":"limit","limit":{"kind":"window","source":"claude-subscription","window":"five_hour","resets_at":1795688400,"topup":true,"since":"2026-11-26 14:07:54+08:00","beacon_to":"arch/comms"}}
{"type":"limit"}
```

- **The object** is the `limit` above (its `account` too) with two more optional fields: `since` (when the limit was first seen, local offset) and `beacon_to` (the address MICA mailed; absent when it mailed no one, or has not yet)
- **A last-value event,** like `cwd-changed`: sent at every session start and switch and on every change, and replayed to a watcher that attaches late. The bare form means not limited, so a switch to a conversation that isn't limited clears a client's mark
- **Sent again, unchanged,** when a turn meets the same limit (no new notice, no beacon): the harness reads it as "this turn did not end answered", so a held agent stays in its resume queue
  - it is sent before the agent's prompt, ahead of the turn's close
- **Why an event, not a `title` activity:** a client that doesn't know an activity drops the line, and the harness reads an unknown activity as `working`; an event that is skipped when unknown fails safe, and the row looks idle as it does today
- **Not recorded:** it is state, so it never goes into the conversation record
- **Types:** `ui_events::Event::Limit { limit: Option<limits::LimitNotice> }`


## The summary: `limited` and `limit`

- **`agents::AgentState::Limited`** (`limited`): MICA's `limit` is set and the agent is at its prompt. An open approval or question still decides first. A build older than v6.6.0 reads it as `unknown`, in the summary's `state` and in the `agents` reply alike
- **`agents::SummaryFields::limit`** (`limits::LimitSummary`: `kind`, `resets_at`, `topup`, `emergency` (sent only when true) and, since v6.22.0, the optional `account`, left out when unknown): what a row needs for "Limited · until 18:20" or "Limited · out of credit", and for its Try now. Omitted when not limited. A file agent's summary carries it under `agent_summary`, as it carries `starred`


## Approvals with choices

```json
{"type":"approve","command":"resume on a cold cache","detail":"182k tokens to re-read uncached: the last request was 3 h 12 min ago, and the cache lasts 1 h","choices":[{"id":"send","label":"Send"},{"id":"compact","label":"Compact first"},{"id":"clear","label":"Clear context"},{"id":"cancel","label":"Cancel"}],"default":"send"}
```

- **`GateRequest::Approve` gains** `choices` (`Vec<limits::Choice>`, each `id` and `label`; omitted when empty) and `default` (the id to highlight; omitted when none; absent with choices reads as the first)
- **The answer is the chosen id:** `{"type":"decision","answer":"compact"}`; a `: comment` may ride it as it rides any answer. The audit log records the id as the decision
- **A front end that doesn't know `choices` shows y/N:** `y` is the `default` choice and any other plain answer (`n`, EOF, ctrl-C) declines; so the whole old path works, and no new gate kind is needed. A harness reading a plain answer to a gate with choices reads `y` as `default`, and a decline as no choice made, with nothing done; for the cold gate that is the `cancel` choice (`limits::COLD_CANCEL`)
- **An id is never an old answer:** it is not `y`, `n`, `show`, `r` or a number, and has no `:`, so the raw answer is never ambiguous
- **The cold-resume gate's ids** are `limits::COLD_SEND`, `COLD_COMPACT`, `COLD_CLEAR` and `COLD_CANCEL`, and its command `limits::COLD_RESUME_COMMAND`; `limits::cold_resume_choices()` gives them in order. Any other gate may offer choices of its own: an id this build doesn't know is the front end's to pass through


## The resume queue

- **`resume::Why::Limited`** (`limited`): the entry is a limited agent whose cut turn comes back when the limit lifts. A build older than v6.6.0 reads it as `other`
- **A window's entry** is `held` with `reason: rejected` and the new `resets_at` on the entry (epoch seconds, as the queue's own `resets_at`)
- **Credit and a cap** are `held` with the new `resume::HoldReason::Credit` (`credit`, read as `other` by an older build) and no `resets_at`; only a targeted `resume-go` (Try now) or a line the human types clears it
- **`resume-go` is unchanged on the wire,** and its meaning grows: naming an entry is Try now for it (it clears the entry's hold whatever the reason, a window's included, for a window lifted early by a top-up); with no entry, one bare `resume-go` both clears a pause and the `ask` hold and is Try now for every `limited` entry, held for `rejected` or `credit`. The queue's own `rejected` hold is not cleared by either. The harness's rule, not a new field (docs/resume-queue.md)
- **Types:** `resume::Entry::resets_at` is new, and optional (omitted when absent)


## Who decodes what

- **`turn_end.limit`:** fx-microharness reads the core's lines (the only reader); fx-microclaude and fx-microloop write it
- **The `limit` event:** fx-macroharness reads it from MICA, keeps the last value and folds it into the summary, and may relay it; the viewers (the shared Swift package, FXMacroscope, FXIsoscope) decode it from the harness if it does, else read the summary; the terminal front end of fx-microharness skips it. An unknown event is skipped by every reader
- **`approve.choices` and `default`:** fx-microharness (terminal front end, and the audit log), fx-macroharness (forwards the gate and answers it), the viewers; each ignores the fields until it learns them and shows y/N
- **`AgentState::Limited` and `SummaryFields::limit`:** fx-macroharness writes them; the viewers read them; fx-microharness reads the state in the `agents` reply (an older build reads `unknown`)
- **The resume queue's `limited`, `credit` and `resets_at`:** fx-macroharness writes them; the viewers read them; an older build reads the two names as `other` and skips `resets_at`
- **For the Swift decoders:** an unknown `state`, `why` or `reason` string must not fail a whole summary or queue snapshot; `default` is a Swift keyword, so its CodingKey needs backticks (`` `default` ``)
- **For fx-macroharness:** `limit` joins its last-value types, so a late watcher learns of a limit; whether it relays the event or folds it into the summary alone, as it does `meta-changed`, is its to say. The `limited` state sits below an open approval or question, so the cold gate on the lift shows as `approval`


## Rust source breaks at the pin move

- **A literal or a pattern naming every field** of `GateRequest::Approve` (add `choices` and `default`, or `..`), `agents::SummaryFields` (add `limit`) or `resume::Entry` (add `resets_at`)
- **An exhaustive `match`** on `ui_events::Event` (a `Limit` arm), `agents::AgentState` (`Limited`), `resume::Why` (`Limited`) or `resume::HoldReason` (`Credit`)

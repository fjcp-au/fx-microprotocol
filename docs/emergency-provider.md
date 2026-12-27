# The emergency provider


When Claude's quota is out, an agent can be switched to an emergency provider (`fireworks`, say) and back. This document is the wire: the types are in `microprotocol::emergency_provider`, and the fixtures in `docs/fixtures/emergency.jsonl`. The design is fx-agents-arch's `docs/2026-11-28-accounts-and-limits-design.md`. The switching, the two contexts it keeps apart, the gate, the notices, the files and the config that names the provider are the harness's (miha's and maha's); this crate holds the shapes only.

Everything here is additive and **since the emergency provider**. Nothing is dropped, renamed or newly required: an older reader skips the new events, requests and the `emergency` entry and ignores the new fields (the two context entries need segment version 2: "In the record"), and a name this build doesn't know reads as the `other` of its type. Window wording (`limited until 15:10+08:00`, `24% · resets 23:40+08:00`, `free since 15:10+08:00`) is the apps' and scki's, built from the figures here.


## The parts

- **The flags:** `emergency` and `emergency_provider` on `provider-changed`, the session summary and the `conversations` items; `emergency` on a limit
- **The override:** `meta.json`'s `emergency`, which is what the flags are worked from
- **The requests:** `emergency-on` and `emergency-off`, from a client or a MICA; a MICA's is answered with `emergency-result`
- **The accounts' figures:** the `claude-accounts` line, from the macro harness to every client
- **The record's entries:** `emergency`, `emergency_compaction` and `emergency_clear`
- **The push names:** the categories and the collapse id

```
MICA           ──  {type: "provider-changed", …, "emergency": true, "emergency_provider": "fireworks"}  ──▶  macro harness ──▶ clients (in the summary)
client         ──  {type: "emergency-on", agents | all}  ──▶  macro harness
MICA           ──  ui {type: "emergency-on", req, agents | all}  ──▶  macro harness  ──▶  MICA {type: "emergency-result", req, results}
macro harness  ──  event {type: "claude-accounts", …}  ──▶  every client      (a last-value event, replayed on attach)
```


## The flags

- **`emergency`:** the agent runs on the emergency provider now; sent only when true, never `false`
  - on `provider-changed` (`ui_events::Event::ProviderChanged`), re-sent with every one
  - on the summary (`agents::SummaryFields`), copied from `provider-changed` by the macro harness
  - on the `conversations` items (`packages::ListingFields`, an inactive agent's), from its `meta.json`
- **`emergency_provider`:** the emergency provider the agent's microspace names in its config (`fireworks`); absent when none is set, so the feature is off for that agent. The macro harness resolves it per microspace through miha's config crate, never a client
- **`Limit.emergency` and `LimitSummary.emergency`:** the limit is on the emergency provider, sent only when true. A credit-out there is a `credit` limit (`LimitKind::Credit`), with `emergency: true`

A front end shows a switched agent from `emergency`, and offers the switch from `emergency_provider` alone.


## The override

`meta.json` keeps `emergency = {provider, since, by, limit}` while an agent is switched (`emergency_provider::Override`): `provider` is the emergency provider's name, `since` the local date-time with its offset, `by` an address or the human's marker (`agents::STARTER_FELIX`). `limit` is recorded **only when the agent was limited at the switch**, so a later check of whether Claude has quota again, and `emergency-off`'s hold of an agent whose limit still lasts, can use it. Going back is the pins and config the agent had, which are never touched while the override is set.


## The requests

`emergency-on` and `emergency-off` carry a scope, flattened beside `req` (`emergency_provider::Scope`):

- **`agents`:** names in the caller's microspace, or `CODE/NAME` addresses; a client has no caller microspace, so from a client every name must be a `CODE/NAME` address, and a bare name is refused
- **`all`:** every agent of the macrospace, folder and file agents, active or not; sent only when true
- **The bare form,** for the caller itself (`/emergency-on` with no name), is not on this wire
- **A valid scope** is `all` alone, or a non-empty `agents` with no empty name and none that reads as `all` (`Scope::is_valid`); the name `all` is reserved, so no agent has it. The request decodes leniently, so an invalid scope still yields its `req` and the answer says what is wrong

From a client, the request is a line to the macro harness with no answer: the new state follows as `provider-changed` and the summary. From a MICA it is `ui_events::Event::EmergencyOn` or `EmergencyOff`, accepted only from a session the harness offered `emergency` to (`HARNESS_FEATURE_EMERGENCY`, in the `harness` line's `features`), and answered with `ui_events::Request::EmergencyResult`:

- **`req`:** the MICA's, repeated
- **`results`:** one per agent the scope named, in order (`emergency_provider::AgentResult`)
  - `agent`: its `CODE/NAME` address
  - `outcome`: `switched`, `already` (already on it, or, for `off`, not switched), `not-switched` (left as it was) or `refused`; anything else reads as `other`
  - `detail`: why it was refused or not switched; left out when empty
  - `model`: for a switch, `{from, to}`, the labels as `provider-changed` names them, so the reply names the model change
  - `resets_at`: for the switch of a limited agent, when Claude resets, in epoch seconds, so the reply says when
- **`detail`:** a line for the whole request, when it was refused as a whole (an invalid scope, no emergency provider set); left out when empty


## The accounts' figures

`ui_events::Event::ClaudeAccounts(emergency_provider::ClaudeAccounts)`, the `claude-accounts` line: every account's last figures, a last-value event like `pacing`, sent at each change and replayed to a client that attaches later. The macro harness sends it; MICA never does. It carries names and figures only (never an email, a path or a token):

- **`accounts`:** one `AccountFigures` per account of `claude-accounts.json` (docs/claude-accounts.md)
  - `name`: the account's name
  - `shown`: (since v7.14.0) the name to show, `claude_accounts::shown(name)`: `anthropic1` for `default` (`anthropic` before v8.10.0), else the name itself; left out when the sender does not fill it, and a reader then uses `shown(name)`
  - `active`: the agents run on it now; sent only when true
  - `usage`: its newest figures, the `usage-limits` event's own shape (`ui_events::UsageLimits`, its `account` the same `name`); left out when none was seen. A window is never dropped once it has reset: the reader words it as free since the reset. An account with no 5-hour window (`default`) has its weekly window alone
  - `spend`: (since v7.12.0) its newest extra-usage figures, the `usage-spend` event's own shape (`ui_events::UsageSpend`, its `account` the same `name`); left out when none was seen
    - A client shows each account's Extra usage and balance from its own `spend`, never from a `usage-spend` line of another account
    - It is replayed with the line, so a late client has every account's spend
- **`emergency_providers`:** the emergency providers the macrospace's config names, for the all-agents menus; left out when none is set

The gauge rule (strict since v7.17.0):

- **With a `claude-accounts` line seen,** the Claude subscription's gauge is the active account's `usage`, and nothing else
  - when the active account has no `usage`, the client shows no Claude gauge, and says "No figures yet for <shown name>"
  - it never falls back to the board's newest `usage-limits`: after a switch those are the old account's
- **With no `claude-accounts` line** (an older macro harness sends only `usage-limits`), the client reads `usage-limits`, as before
- **Several harnesses:** a client that joins them takes the newest `claude-accounts` line, since the record is the machine's


## In the record

Three entry kinds, snake_case like the record's others (`entry::Body`; the fields are in [segment-format.md](segment-format.md), "emergency, emergency_compaction and emergency_clear"):

- **`emergency`:** `state` `on` or `off` (`emergency_provider::Mark`), `provider`, `by`; replayed as a `history` line
- **`emergency_compaction`:** a compaction of the emergency context alone
- **`emergency_clear`:** the emergency context cleared; replayed as a `history` line

The last two drop `cache.json`. Which entries make up the emergency context is the harness's rule.

**`emergency_compaction` and `emergency_clear` are context,** not marks only: the emergency send starts from the latest summary or clear, and the normal provider drops the entries before a clear or compaction. An older reader that skipped them would put cleared or compacted entries into the main context. So, by docs/segment-format.md, "Unknown kinds":

- a segment that carries either kind is written as **version 2**, raised lazily at the first such entry (or at the first `on`); other segments stay version 1
- an older MICA refuses a version 2 segment ("update MICA") instead of reading it wrongly
- the `emergency` mark alone is not in context: an older reader skips it
- micl's catch-up must apply both kinds as miha does, so a catching-up client's context matches the agent's
- **The views live in `context`** (since v7.19.0), the one source for miha and micl
  - `for_send(entries, emergency)` picks the view: the emergency one only when the flag is set and the record says `on`
  - `emergency_view` is the entries after the latest `on` mark, with the part's latest clear or compaction applied
  - `normal_view` is the whole segment, each emergency part with its latest clear or compaction applied, and the marks and emergency kinds left out
  - `emergency_mark`, `on_by_record` and `latest_mark` read the marks
  - a compaction's summary is kept once, as a `user` entry with the compaction's `seq`
  - a segment with no emergency kind comes back whole

An older MICA (a downgrade) ignores `meta.json`'s `emergency` and the `emergency` marks, and runs on its configured provider; it refuses a version 2 segment rather than send it whole.


## Source of truth

- The marks and `meta.json`'s `emergency` can disagree: a crash between the two writes, or a downgrade that ran on
- **The marks in the segment are the source of truth;** the order of writing is the mark first, then `meta.json`; a newer MICA reconciles `meta.json` from the marks at start
- The rule is miha's; this document says whose it is


## The push names

- **`PUSH_LIMITED_EMERGENCY` (`limited-emergency`):** an agent is held by a limit and the emergency provider could carry it
- **`PUSH_EMERGENCY_OVER` (`emergency-over`):** Claude has quota again while agents are switched
- **`PUSH_ACCOUNT_RESET_COLLAPSE_ID` (`account-reset`):** the collapse id of the push that says a non-active limited account's window has reset, so a repeat of the same one replaces it

The pushes themselves are sent by maha through isos; this crate holds the strings so both sides agree.


## Compatibility

- **Rust source break:** a literal of `Event::ProviderChanged` that lists its fields needs `emergency: false, emergency_provider: None`; a `Limit`, `LimitSummary` or `ListingFields` literal without `..Default::default()` needs the new fields; a `match` on `Event`, `Request` or `entry::Body` that names every variant needs the new ones
- **Who moves:** decoders first: fx-microharness and fx-macroharness (the flags, the requests, the entries), micl (catch-up applies `emergency_compaction` and `emergency_clear`), scki (decodes them), then the apps
- **A downgrade, MICA older than maha:** `--emergency-on --agent DIR` fails on an older binary, so maha answers `refused` with a `detail` ("update MICA"), never `switched`
- **A downgrade, maha older than MICA:** the `harness` line carries no `HARNESS_FEATURE_EMERGENCY`, so the MICA offers the bare form (the agent itself) only, and sends no `emergency-on` or `emergency-off` event

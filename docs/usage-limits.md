# The usage-limits event

How a core tells the harness, and the harness tells the front ends, how much of the account's usage limits is used: for Claude, the five-hour and seven-day windows of the subscription. The serde types are in `crates/microprotocol/src/ui_events.rs` (`Event::UsageLimits`, `UsageLimits`, `UsageWindow`, `UsageOverage`); the fixtures are in `docs/protocol-catalog.jsonl`. Since fx-microprotocol v1.79.0, an addition under JSONL protocol 2 and core protocol 3.


## The event

```json
{"type":"usage-limits","source":"claude-subscription","observed_at":1794390000,"status":"allowed","resets_at":1794402600,"limiting_window":"five_hour","windows":[{"name":"five_hour","utilization":0.24,"resets_at":1794402600,"status":"allowed"},{"name":"seven_day","utilization":0.17,"resets_at":1794535200,"status":"allowed"}],"overage":{"status":"allowed","in_use":false,"resets_at":1796083200}}
```

| Field             | Type                    | Meaning                                                                                                |
| ----------------- | ----------------------- | ------------------------------------------------------------------------------------------------------ |
| `source`          | string, required        | what the figures describe: `claude-subscription` (`USAGE_SOURCE_CLAUDE_SUBSCRIPTION`); others may come |
| `observed_at`     | epoch seconds, required | when the sender saw the figures                                                                        |
| `status`          | string, optional        | the overall status: `allowed`, `allowed_warning`, `rejected`, ...                                      |
| `resets_at`       | epoch seconds, optional | when the limiting window resets                                                                        |
| `limiting_window` | string, optional        | the name of the window that limits now (Claude's `rateLimitType`)                                      |
| `windows`         | list, optional          | each window, in the provider's order; omitted when empty                                               |
| `overage`         | object, optional        | the overage state: `status`, `in_use` (bool), `resets_at`; each optional                               |
| `account`         | string, optional        | since 6.12.0: the Claude account the figures are for (docs/claude-accounts.md); absent means `default` |

Each window has a `name` (`five_hour`, `seven_day`, ...), and optionally `utilization` (the share used, 0 to 1), `resets_at` and `status`.

- **Open-ended values** (`source`, window names, statuses) are strings, passed through as the provider gave them: a client shows or skips a value it doesn't know, and never fails on one
- **Optional means absent:** a field the sender doesn't know is left out, never sent as null
- **The figures are account-wide:** every session on the account reports the same ones, so a front end showing several sessions shows the newest by `observed_at` (for the same `source` and `account`; since 6.12.0 there can be more than one account, docs/claude-accounts.md)
- **Other sources:** an API-key provider's limits would come with a `source` of their own and windows named for what they count; nothing beyond the `source` field is designed for them yet


## On each wire

- **Core → harness:** inside the core's `ui` line, like any event the core shows:

  ```json
  {"type":"ui","event":{"type":"usage-limits","source":"claude-subscription","observed_at":1794390000,"status":"allowed","resets_at":1794402600,"limiting_window":"five_hour"}}
  ```

- **Harness → front ends:** the event itself, forwarded as is
- **A last-value event:** the harness keeps the last one and sends it to a watcher that attaches later, as it does the working directory. A new session starts without one until its core sees the figures
- **Not recorded:** it is state, not part of the conversation, so it never goes into the conversation record
- A client that doesn't know the type skips it (`Event::Unknown`)


## Account-wide: to every client (v1.109.0)

The figures are the account's, not a session's, so a client that watches no session still wants them (a phone's gauge, a window with nothing open).

- **A harness-level line:** the macro harness sends every connected client, watcher or not, the same `usage-limits` event as a top-level line of its own protocol, with no `session`: `{"type":"usage-limits","source":...}`, exactly `Event::UsageLimits`, so a client decodes it as it decodes MICA's
- **On connect, and on change:** the latest figures are sent once right after the client's `hello` exchange, then again each time a newer set arrives from any session
- **Which is latest:** per `source`, the one with the greater `observed_at` (`UsageLimits::supersedes`; a tie goes to the later arrival). An older set from a slower session never replaces a newer one
- **Nothing held yet:** no line is sent until some session's core has seen figures; a client reads that as "not arrived yet", unless the provider says otherwise (below)
- **Additive:** a client that doesn't know a top-level `usage-limits` line skips it, as any line of an unknown type; the per-session events carry on as before


## Whether a provider reports (v1.109.0)

A front end can't tell "none expected from this provider" (an API key) from "not arrived yet". `provider-changed` says:

```json
{"type":"provider-changed","name":"anthropic-opus","usage_limits":true}
```

- **`usage_limits: true`:** the provider reports account usage figures (a subscription); a `usage-limits` event will come
- **`usage_limits: false`:** it does not (an API key); a front end words its placeholder "none from this provider" instead of "no figures yet"
- **Absent:** unknown (an older core), and left out; keep today's placeholder
- **Re-sent:** with every `provider-changed`, so each `/provider` switch and each conversation's pin updates it


## Where the figures come from

Claude Code's stream-json sends a `rate_limit_event` at least once per API request:

```json
{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1794402600,"rateLimitType":"five_hour","overageStatus":"allowed","overageResetsAt":1796083200,"isUsingOverage":false,"unifiedWindows":{"five_hour":{"utilization":0.24,"resetsAt":1794402600,"status":"allowed"},"seven_day":{"utilization":0.17,"resetsAt":1794535200,"status":"allowed"}}}}
```

`UsageLimits::from_claude_rate_limit(line, observed_at)` turns it into the event; it takes the whole line or its `rate_limit_info`.

- `status`, `resetsAt` and `rateLimitType` become `status`, `resets_at` and `limiting_window`
- each entry of `unifiedWindows` becomes a window, in order
- `overageStatus`, `isUsingOverage` and `overageResetsAt` become `overage`, which is left out when none of them is there
- `unifiedWindows` is undocumented: without it there are no windows, and only the top-level figures are known


## From the usage endpoint (v8.16.0)

The usage endpoint (`GET /api/oauth/usage`, the one the spend is read from) also has the windows, so a core can send figures without a turn: at its start and at an account switch.

`UsageLimits::from_oauth_usage(body, observed_at)` turns its body into the event, and answers nothing when the body holds neither window:

- **Windows:** the objects `five_hour` and `seven_day`, in that order; a null, empty or missing one is left out
- **`utilization`:** the endpoint gives a percent (`24.0` is 24%), and the event carries 0 to 1 (`0.24`)
- **`resets_at`:** the endpoint gives an ISO 8601 string (`2026-11-27T14:30:00Z`, as `docs/fixtures/usage-spend.jsonl` shows), not epoch seconds; it is read as epoch seconds, and a number is accepted too
- **A figure that can't be read** (not a number, negative, not a date) is left out, never read as zero
- **Nothing else is set:** no `status`, `limiting_window` or `overage`, which the endpoint doesn't give; the caller sets `account`
- **Windows only:** a reader merges these windows into the set it holds, and keeps the other fields (`status`, `limiting_window`, `overage`) while their reset is still ahead; swapping in the whole newest set would lose them
- **Tests:** `crates/microprotocol/tests/usage_limits_oauth.rs`


## The extra-usage spend (v6.9.0)

A second last-value event, beside `usage-limits`, for the account's extra usage (pay-as-you-go beyond the plan): whether it is on, the spend this month, the monthly cap and the prepaid balance. The windows say how much of the plan is gone; this says what the overflow costs.

```json
{"type":"usage-spend","source":"claude-subscription","fetched_at":1794390000,"enabled":true,"used":{"amount_minor":541,"currency":"USD","exponent":2},"capped":true,"limit":{"amount_minor":2000,"currency":"USD","exponent":2},"severity":"normal"}
```

- **Fields:** `source` and `fetched_at` (epoch seconds of the fetch, not of the send) are required; the rest are optional: `enabled`, `used`, `capped`, `limit`, `balance`, `severity` (the endpoint's own word, passed through), `limit_hit`, `failed_at` and `error`
- **Money:** `{"amount_minor":541,"currency":"USD","exponent":2}` is US$5.41: an integer of minor units, its ISO 4217 currency and the exponent that makes it major units. Never a float, and never an amount without its currency. `Money::display` words it for a person (`US$5.41`, `-US$0.05`, `JPY 500`); `Money::minus` gives the headroom (`limit` less `used`) and answers nothing when the unit differs, so a client never subtracts across currencies
- **Optional means absent:** a figure the endpoint did not give, or gave in a shape that can't be read safely, is left out. Nothing is sent as null and nothing is read as zero; a client shows "unknown" for an absent figure
- **`capped`:** true when a monthly cap is set (`limit` is then there), false when the endpoint says there is none (a null limit), absent when that is not known
- **`balance`:** present only when the endpoint gives a non-null one, which it often does not. Absent means unknown, never zero, and the cap is never shown as a balance
- **`limit_hit`:** the spend has reached the cap: the legacy `spend_limit_reached`, or `used` at or over `limit` in one unit
- **A failed fetch:** `failed_at` and `error` (one of `unauthorised`, `rate-limited`, `network`, `bad-response`; never a body or a header) are set on the earlier figures, which keep their `fetched_at`; a client shows the figures as stale. `UsageSpend::failed` makes that of a held set
- **Account-wide, like the limits:** sent as a harness-level line with no `session`, on connect and on change; the newest by `fetched_at` per `source` wins (`UsageSpend::supersedes`; a tie goes to the later arrival). Nothing is sent until figures have been fetched
- **Not recorded:** state, not conversation: it never goes into the conversation record or the audit chain
- **Additive:** a client that doesn't know the type skips it (`Event::Unknown`; the fixtures keep a 6.8.0 reader that does)

`UsageSpend::from_oauth_usage(body, fetched_at)` turns the body of the usage endpoint (`GET /api/oauth/usage`) into the event, and answers nothing when the body holds neither shape:

- **The current shape:** an object `spend` with `enabled`, `used`, `limit` (null means no cap), `balance` and `severity`; each money is `{amount_minor, currency, exponent}`
- **The legacy shape:** an object `extra_usage`, read only when there is no `spend` object: `is_enabled`, `used_credits` and `monthly_limit` in cents (exponent 2; `0` or null means no cap), `currency` and `spend_limit_reached`. Cents sent as a whole float (`541.0`) are read; a fraction of a cent is dropped, not rounded
- **A money that can't be read is dropped:** one missing its currency, with an exponent past 6, with an amount that is not a whole number of minor units, or of the wrong type; a legacy amount without a `currency` has none to carry. The currency is never guessed. On the legacy shape a cap that is set stays `capped: true` when its money is dropped for want of a currency; on the current shape a `limit` that can't be read leaves `capped` absent
- **The checks are the writer's:** `Money` read off the wire does not repeat them, so a reader still guards: an exponent of 40 or an empty currency from another writer decodes, and `Money::display` copes with it (an absurd exponent is shown as raw units)
- **`capped: true` with no `limit`** means a cap that is set but can't be read (a legacy body with no currency): a chart shows "capped, amount unknown", not an uncapped account
- `docs/fixtures/usage-spend.jsonl` holds each case: the body, the `fetched_at` and the event it makes (or null)

The token the endpoint is called with is no part of any of this: it is not a field of any type, never on the wire, and never in a fixture or a doc example (a test checks the fixtures for it). fx-microclaude fetches and keeps the last answer in `$(user-state)/usage-spend.json`: the event's fields with two more keys, `next_after` (epoch seconds before which it does not fetch again) and `backoff` (seconds). `UsageSpend` decodes that file as it is, as it ignores keys it does not know.


## Versions

| Version | Change                                                                                                      |
| ------- | ----------------------------------------------------------------------------------------------------------- |
| 8.16.0  | `UsageLimits::from_oauth_usage`: the endpoint's two windows as `usage-limits`                               |
| 1.109.0 | The account-wide `usage-limits` line and `provider-changed.usage_limits`                                    |
| 6.9.0   | The `usage-spend` event: `UsageSpend`, `Money` and `UsageSpend::from_oauth_usage`; account-wide, last value |

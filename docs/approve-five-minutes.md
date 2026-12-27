# The gate says whether five minutes are offered

- **Covers:** the `approve` request's `five_minutes` and the `notification` `refused` audit event
- **Leaves to others:** the harnesses' and apps' use of them, in their own designs


## `five_minutes` on `approve`

- **`GateRequest::Approve`** gains an optional `five_minutes` boolean
  - `true`: a `5` answer opens the five-minute pass
  - `false`: a `5` approves this call alone (a tool's own y/N, `set-pacing`, the Chrome gates)
- **Absent** (an older micro harness): a reader falls back to its own rules, as before
- **Sent when present:** `false` is written, not dropped as a default
- **A relay** that re-encodes the request must keep it; one that forwards the line as it is needs nothing
- **Required later:** it becomes required at mitp's next major, and the readers' fallbacks go then
- **No change to the answer:** the client still sends `5`; the harness that opens the pass decides what it means


## The `refused` audit event

- **A `notification` entry** with `event` `refused`: a client's answer to an ask that the harness refused
- **Fields:**
  - `ask`: the ask's id
  - `answer`: the decision asked
  - `reason`: the harness's words
  - `client`: `mac` or `phone`
- **Its ask key** is the ask's, as for every `notification` entry of an ask
- **Notable, not an alert:** `audit::is_notable` is true, `audit::is_alert` false
- **An older reader** treats it as an event it does not know: not notable
- **The same word, another kind:** an `access` `refused` (a bad bearer token) is a different entry, and still an alert

See also [audit-log.md](audit-log.md) and [ask-id.md](ask-id.md).

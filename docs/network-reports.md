# Network reports: the `net` field

How a session-proxy report reaches a front end as structure, not just text. The serde type is `ui_events::NetReport`; the examples are in `docs/protocol-catalog.jsonl`. The harness side is fx-microharness's `docs/protocol.md`, "Network reports: the `net` field". Since fx-microprotocol v1.90.0.


## The field

Each session-proxy report goes to the front ends as a `notice` and an `activity-event` (the `net: ...` lines). Both carry the report as `net`, and so does the `notice` entry that records it (live in `entry` and `history`, and in the segment file: docs/segment-format.md). A client that doesn't know the field draws the text as before.

```json
{"type":"notice","text":"net: DENIED uploads.github.com:443 --- denied by the sandbox network rules","voice":"harness","blank_after":false,"severity":"warning","net":{"call":"toolu_01G","verdict":"denied","host":"uploads.github.com","port":443,"rule":"{ action = \"allow\", op = \"network\", host = \"uploads.github.com\", port = 443 }","reason":"denied by the sandbox network rules"}}
{"type":"activity-event","text":"net: allowed crates.io:443 × 12","net":{"call":"toolu_01H","verdict":"allowed","host":"crates.io","port":443,"count":12}}
```

| Field          | Type            | Meaning                                                                                                                                                                                                                                                          |
| -------------- | --------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `call`         | string          | the tool call that made the request, as the `call` on its `tool-banner` and `tool-result`; omitted outside any call (a core's own traffic, a `$` run)                                                                                                            |
| `verdict`      | string          | `allowed`, `denied`, `reported` (v7.6.0: let through and reported, an unlisted web read), `fatal` (the proxy's own failure) or `warning` (a non-fatal failure mid-session, v1.109.0): `ui_events::NET_*`. A value a client doesn't know reads as a proxy message |
| `host`, `port` | string, integer | the request's endpoint; omitted on a `fatal`, and on a `warning` when not known                                                                                                                                                                                  |
| `unsandboxed`  | boolean         | `true` for an unsandboxed child's request; omitted when false                                                                                                                                                                                                    |
| `rule`         | string          | on a denial no allow matched: the rule that would allow it, as an inline TOML table to paste into a `[toolbox] rules` list (a Copy Rule button); omitted on any other report                                                                                     |
| `reason`       | string          | the proxy's reason, as in the text; omitted when empty                                                                                                                                                                                                           |
| `count`        | integer         | on a count line (`... × N`): N, the run's total, its first report (sent before, without `count`) included. A run is one call's: the same report for another call starts a new one                                                                                |

- **Attach by `call`, never by order:** a report is the running call's, or the call that ended under half a second earlier; with the claude core, a call's reports can come before its `tool_call` entry in the record
- **The proxy's `warning` (v1.109.0):** a session proxy's report `{"event":"warning","reason":...,"host"?,"port"?}` (`proxy_wire::warning_report`) for a failure that is not the proxy's end, such as a connection it could not get a thread for at accept time, before the host is known; the harness shows it as a warning-severity line and files it like any report. No proxy protocol bump: reports are free-form, and a harness that does not know the event shows it as `net: proxy: <reason>`
- **The proxy's `reported` (v7.6.0):** the report `{"event":"reported","host","port"}` (`proxy_wire::REPORT_EVENT_REPORTED`, `ui_events::NET_REPORTED`) for a request no rule allows, when the rules line has `report_unlisted` true
  - the harness sets it only for a proxy that lists `report-unlisted` in `--features` (`PROXY_FEATURE_REPORT_UNLISTED`)
  - a `denied` report's `reason` is `read-cap` or `send-cap` when a cap refused it (`REASON_READ_CAP`, `REASON_SEND_CAP`)
- **Additive within JSONL protocol 2:** no `hello` feature and no protocol bump; every field but `verdict` is omitted when absent, and a line without `net` is byte for byte as before

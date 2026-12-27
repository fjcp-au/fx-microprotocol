# The agent's place


Where the human is, as a device of theirs reports it, so an agent knows the time zone, the town and the weather it is asked about. Added in v6.14.0; additive.

- **Who:** maha (the macro harness) takes a place from a source (the iPhone) and hands it to the harness; the harness hands it to MICA; MICA writes it into a turn's context
- **`place` is harness-only:** the iPhone's own wire to maha (the `place`, `place-offered`, `place-source` and `place-changed` frames) is maha's and the apps', not this repo's; this repo holds the harness-to-MICA request, the context line and the audit entry
- **A harness-only line:** `Request::Place` is written only by the harness (maha), and maha refuses one from a watcher, as it does `harness`, `editors` and `urgent-mail`; MICA takes it only from a harness that offered `place`, and only after naming `place` in its `hello`
- **No answer:** the `place` request is answered by nothing; an older MICA skips it


## The request

`ui_events::Request::Place`, written by the harness to a MICA whose `hello` names `place` (`place::HELLO_FEATURE_PLACE`) and that was offered it in the `harness` line (`place::HARNESS_FEATURE_PLACE`):

```json
{"type":"place","place":{"lat":-12.34567,"lon":130.12345,"accuracy_m":12,"locality":"Exampleton","region":"Examplestate","country":"Australia","time_zone":"Australia/Perth","at":"2026-11-27T22:41:07+08:00","source":"iphone","source_name":"iPhone 17 Pro"}}
{"type":"place","place":null,"why":"stale"}
```

- **When:** at each change of the place the harness holds
- **`place`:** the place, or `null` when it is withdrawn (the one `null` on this wire; `why` then says why)
- **`why`:** `stale` (the source has not reported for too long) or `off` (the human stopped sharing); a reason this build doesn't know reads as `other`. A request with both a `place` and a `why` is a place: MICA ignores the `why`
- **The place** (`place::Place`):

| Field         | Type   | Meaning                                                                                     |
| ------------- | ------ | ------------------------------------------------------------------------------------------- |
| `lat`         | number | degrees north (south is negative)                                                           |
| `lon`         | number | degrees east (west is negative)                                                             |
| `accuracy_m`  | number | the radius, in metres, within which the source puts the place                               |
| `locality`    | string | the town or suburb; left out when not known                                                 |
| `region`      | string | the state or province; left out when not known                                              |
| `country`     | string | the country; left out when not known                                                        |
| `time_zone`   | string | the IANA name (`Australia/Perth`)                                                           |
| `at`          | string | when the source took it: an offset-aware date-time                                          |
| `source`      | string | what reported it: `iphone`                                                                  |
| `source_name` | string | the device's model (`iPhone 17 Pro`), not a name the human gave it; left out when not known |

- **Required:** `lat`, `lon`, `accuracy_m`, `time_zone`, `at` and `source`; a place missing one is no place
- **`Place::valid()`** says whether a place is one a context may carry: the coordinates on the Earth, a `time_zone` of the shape of an IANA name (letters, digits and `_`, `+`, `-`, `/` only, at most `place::NAME_MAX` characters), and an `at` that is an offset-aware date-time as `worker::is_date_time` reads it (`2026-11-27T22:41:07+08:00`, or `Z`; no fraction of a second)
- **A source this build doesn't know** reads as written, and the line names it by its `source_name`, or else by its `source`
- **`source` is the harness's to set:** it says what kind of device reported the place, as the harness knows it; MICA takes it as written


### What MICA does on receipt

- **It takes a `place` only** after a `harness` line that named `place`; one that arrives otherwise is skipped
- **It ignores a place that is not `valid()`,** and keeps the last one it holds
- **A `null` place withdraws it:** with a `why`, for that reason; with none, it reads as `off`. A `why` beside a place is ignored
- **It never writes a place to its stderr,** or to a log of its own; the session log's events never carry a request body or a turn's context, so the line it gave the model is not in a log ("Privacy in MICA", below)


## The context line

MICA writes a `[place: ...]` line into a turn's context (docs/turn-context.md), just above `[now: ...]`, at the level the agent's config allows (`place::PlaceLevel`: `precise`, `time-zone` or `off`). `Place::line(level)` makes it, and `place::gone_line(why, last)` makes the line for a withdrawal:

```
[place: -12.34567, 130.12345 (±12 m); Exampleton, Examplestate, Australia; time zone Australia/Perth; from the iPhone at 22:41+08:00]
[place: time zone Australia/Perth; from the iPhone at 22:41+08:00]
[place: no longer known; the iPhone last reported at 22:41+08:00]
[place: no longer shared]
```

- **`precise`:** the coordinates to five decimals, the accuracy, the town, region and country as far as they are known (the segment is left out when none is), the time zone, and the source and time of the report
- **`time-zone`:** the time zone and the source and time alone: no coordinates and no names
- **`off`:** no line (`line` gives none)
- **The time** is the time of day and the offset of `at` (`place::clock`), not the date; a space for the `T`, as the audit log writes it, reads too
- **One line, whatever a source sent:** the names, the zone, the device and a time `clock` cannot read go through `place::clean`: a control character (a newline too) becomes a space, `[` and `]` become `(` and `)`, and each is cut at `place::NAME_MAX` characters. So a name cannot end the line early (`context::notes` needs it to end with `]`) or start another, such as a forged `[now: ...]` or `[harness: ...]` line
- **A withdrawal:** `stale` gives `no longer known` with the last report's time (when MICA still holds the last place); `off`, and a reason this build doesn't know, give `no longer shared`
- **The front ends** show the line under the message as a harness row (`context::notes` includes lines that start with `place::PLACE_NOTE_PREFIX`)


### When a line is added

A line is not written every turn: a still agent carries one, and the model reads the place from the earlier turn. MICA adds a new line when:

- the place **moved over 100 m** (`place::MOVED_M`, `Place::moved_m`, the great-circle distance from the place last shown), or its **locality** or **time zone** changed (`Place::differs`; at the `time-zone` level only the zone counts)
- the place was **withdrawn**
- it is the **first message** of a session that has a place
- the context was **compacted** (the earlier line went into the summary)
- the **conversation was switched**

The `[place: ...]` line and the rule are MICA's; this repo holds the pieces (`line`, `gone_line`, `moved_m`, `differs`) so that every MICA writes the same line.


### Which level

The level is the agent's `[agent] place` (MICA's config). Where more than one level of config sets it, the narrowest wins: `PlaceLevel::narrowest` (`off` is narrower than `time-zone`, which is narrower than `precise`), so that every reader agrees.


### Privacy in MICA

- **No stderr:** MICA never prints a place to stderr
- **At `off`,** nothing of the place reaches the conversation, the log or stderr
- **A line given to the model is not in a log:** a request leaves one debug line with its size and hashes, never its body (docs/session-log.md); the conversation holds what the model was told


## The audit entry

The `place` kind (`microprotocol_util::audit::KIND_PLACE`; docs/audit-log.md, "The `place` entries"), written by maha: `event` `shared`, `changed`, `withdrawn` (with `why`) or `refused` (with the offering device's `source_name`). It never holds a place: no coordinates, names or time zone reach the log. `place::audit_fields` makes the fields.


## Compatibility

- **Older MICA:** its `hello` doesn't name `place`, so the harness sends none
- **Older harness:** sends none; MICA writes no line
- **Older readers of an entry:** read `place` as an unknown kind, as for any
- **Rust source:** a `match` on `ui_events::Request` with no wildcard arm needs the new variant

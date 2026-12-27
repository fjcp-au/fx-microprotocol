# Prepare cold: compacting before a cold cache event

Covers the wire of 133819: the macro harness asks each agent to compact while its cache is warm, before an install that changes the prompt or tools.
Leaves the account switch (`compact` with `account`, [core-protocol.md](core-protocol.md)), the decision to ask, and the UI to the harness, the core and the clients.


## The idea

- **A cold event** is an install or restart that loads a new prompt prefix or tool list, so every agent pays to write its whole context again
- **Compacting first** shrinks that context while the cache is still warm
- **maha asks, MICA decides:** maha sends `prepare-cold` with the installed build's prefix hashes, and MICA compacts or says why not
- **Everything is gated by a feature:** a MICA or a client that doesn't name it is never sent the frame


## On MICA's link

- **`prepare-cold {hashes}`** (maha to MICA, `Request::PrepareCold`, since v8.35.0)
  - `hashes` maps a name to a hash: the installed build's prefix hashes, as `fx-microharness --prompt-hashes` prints them
  - miha sends two keys, `system` and `tools`, both strings
  - this crate treats them as opaque; MICA compares them with its own
  - absent reads as empty
  - sent only to a MICA whose `hello` names `prepare-cold` (`HELLO_FEATURE_PREPARE_COLD`)
- **`prepare-cold-result {state, reason?}`** (MICA to maha, `Event::PrepareColdResult`)
  - `state` is `compacting`, `compacted`, `skipped` or `failed`; an unknown state decodes as `Unknown`
  - `compacting` is followed by `compacted` or `failed`
  - `reason` comes with `skipped`: `same-prefix` (the hashes match), `cold` (the cache has gone), `small` (under the compaction threshold) or `limited` (the account is at its limit)
  - `reason` is a string, so a new one needs no new type


## On a client's link

- These are standalone frames, like `reminder-enable`: no `Request` or `Event` variant
- **`prepare-cold`** (client to maha, `cold::PrepareColdRequest`): no fields
- **`prepare-cold-progress {done, total}`** (maha to clients, `PrepareColdProgress`): "compacting N of M" while any agent is still going
- **`prepare-cold-answer {compacted, skipped, failed, going, not_asked}`** (maha to the client that asked, `PrepareColdAnswer`)
  - `skipped` maps a reason to a count
  - `failed`, `going` and `not_asked` are left out when 0
  - `not_asked` counts agents whose MICA doesn't name `prepare-cold`
- A client offers the action only when the `harness` line names `prepare-cold` (`HARNESS_FEATURE_PREPARE_COLD`)

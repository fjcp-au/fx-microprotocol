# Wire compatibility policy

The crates here are decoded by programs built at different times: miha, maha,
mics (which pins this repo by git rev) and the Swift `MicroProtocol` in macs. A
sender and a decoder from different releases must still talk.


## What is breaking

- dropping a field
- renaming a field
- making an optional field required
- adding a required field (an older sender does not send it)


## Rules

- a new field is optional: `#[serde(default)]`, or an `Option`
- a removed field keeps being sent, with a harmless value, for at least one
  release after every decoder in the suite has stopped requiring it
- only then may the sender drop it; the entry for that release says so
- a rename is an add plus a later removal, never a swap
- a wire change says in the changelog which programs must rebuild, and whether
  a pin must move

Why: 1.99.0 dropped `marker` from `GateRequest::Prompt`; microscope 1.9.0
(pinned at 1.95.0, where it was required) could not decode MICA 1.92.1's
`prompt` gate, and the apps failed to start.


## The tripwire

`only_the_listed_fields_are_required_on_decode` (`tests/protocol_fixtures.rs`)
decodes the catalog with each field removed in turn and compares the fields
that then fail against `REQUIRED_FIELDS`. A new required field fails the test
until it is listed, which forces the question this policy asks. It does not
catch a removed field: no old decoder lives in this tree, so that rests on the
policy and the changelog.


## Changelog form

`CHANGELOG.md` lists, per release, its wire changes. For each change:

- what changed (type, field, kind: added, dropped, renamed, now required)
- decoders that must rebuild (miha, maha, mics, macs `MicroProtocol`)
- pin that must move (mics, by git rev), or "none"

A release with no wire change says "no wire change".

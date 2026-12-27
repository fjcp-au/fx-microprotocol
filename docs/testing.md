# Testing


## Where the tests run

The suite is split into two by test name, as two nextest profiles in `.config/nextest.toml`; both inherit the `ci` profile, so each test is bounded and a hang is named and killed:

- **`inside`:** every test but the outside ones; runs inside the sandbox, with no prompt: `release-gate` (the plain call) runs it
- **`outside`:** the tests that must run outside the sandbox; `release-gate-unsandboxed` runs them, behind the human's y/N

The split is a naming convention: a test whose name starts with `outside_` (the function's name, the last path segment; a module named `outside_...` does not count, e.g. `cage::tests::outside_seatbelt_accepts_the_profile`) runs outside the sandbox. The `inside` profile's `default-filter` is `not test(/(^|::)outside_[^:]*$/)` and the `outside` profile's is `test(/(^|::)outside_[^:]*$/)`, so the two partition the suite. A new test that needs to run outside the sandbox gets the `outside_` prefix, and a comment that says why.

An outside test fails (it never skips) where it cannot run, so it cannot read as a pass inside the sandbox.

`.microspace/release-gate.toml` names the profiles (`inside-profile`, `outside-profile`). The gate checks the partition on every call; `.config/check-partition.sh` is a second guard that lists the tests under `ci`, `inside` and `outside`, and fails if the two suites together are not the full list or share a test.


## What runs outside the sandbox, and why

| Test                                                                       | Why it must run outside the sandbox                                                                                             |
| -------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| `cage::tests::outside_seatbelt_accepts_the_profile`                        | runs `sandbox-exec` on the generated profile; a seatbelt cannot nest inside the sandbox                                         |
| `microprotocol-testkit` `tests::outside_where_bind_works_the_model_serves` | binds a TCP port for the fake model; the sandbox denies `bind` (the fake model is TCP by design: its consumers reach it by URL) |
| `process::tests::outside_the_snapshot_sees_this_process_below_its_parent`  | lists every process of the machine (`proc_listallpids`); the sandbox denies the listing                                         |

Every other test runs inside the sandbox: the process-group kill tests, the Python-parity fixtures, the fixture files, and the config and policy parsers. No test here uses a pty.


## Running them

```bash
cargo nextest run --workspace --profile inside    # what release-gate runs
cargo nextest run --workspace --profile outside   # what release-gate-unsandboxed adds
.config/check-partition.sh                        # the two suites cover the whole suite exactly
```

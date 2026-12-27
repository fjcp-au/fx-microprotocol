# Memory

- 2026-12-11: `build-queue` takes `command` (claim/free), `size` is an int. `git-merge-ff` merges into the branch you are on: `git-switch` to main first. `git-rebase` has `op` (rebase, add, rebase-continue) and `onto`; fix conflicts with `edit-file`, then `add`, then `rebase-continue` with `push`.
- 2026-12-11: `release-gate` quick-mode `filter` is a nextest filterset: `test(resume)`, not `resume`. `Cargo.toml` cannot be changed by `sed -i`; use `edit-file`.
- 2026-12-11: the sandbox's default TMPDIR (`/var/folders`) is not writable, so `toolbox_config` tests fail EPERM; run them with `TMPDIR=$MICA_AGENT_TMP`.
- 2026-12-11: each parallel branch adds a "Next" section at the top of CHANGELOG, so expect conflicts on rebase; keep both. At release, rename them into one `## X.Y.Z` section with `###` subsections.
- 2026-12-17: `stage-move pass` passes whatever stage the item is in now, and a mail's stage may be stale: read the item's tags in `fx-agents-arch/docs/product-backlog/` first (a reviewer's pass once closed build-test with no build).

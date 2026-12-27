#!/bin/sh
# Check that the nextest `inside` and `outside` profiles (the tests that run inside the sandbox
# and outside it) partition the whole suite: together they list exactly the tests the `ci`
# profile lists, and none is in both.
# Lists only (no tests run); needs cargo-nextest. Run from the repo root.
set -eu

dir=$(mktemp -d "${TMPDIR:-/tmp}/partition.XXXXXX")
trap 'rm -rf "$dir"' EXIT

# no pipe, so a failing `cargo nextest list` stops the script (sh has no pipefail)
list() {
    cargo nextest list --workspace --profile "$1" --message-format oneline > "$dir/$1.raw" 2>"$dir/$1.err" ||
        { echo "check-partition: cargo nextest list failed for profile $1:" >&2; cat "$dir/$1.err" >&2; exit 1; }
    sort "$dir/$1.raw" > "$dir/$2"
}

list ci      all
list inside  inside
list outside outside

sort -u "$dir/inside" "$dir/outside" > "$dir/union"
comm -12 "$dir/inside" "$dir/outside" > "$dir/both"

[ -s "$dir/all" ] || { echo "check-partition: the full list is empty" >&2; exit 1; }

if ! cmp -s "$dir/all" "$dir/union"; then
    echo "check-partition: tests in neither profile, or in one but not the full list:" >&2
    diff "$dir/all" "$dir/union" >&2 || true
    exit 1
fi
if [ -s "$dir/both" ]; then
    echo "check-partition: tests in both profiles:" >&2
    cat "$dir/both" >&2
    exit 1
fi

echo "check-partition: ok ($(wc -l < "$dir/inside" | tr -d ' ') inside, $(wc -l < "$dir/outside" | tr -d ' ') outside, $(wc -l < "$dir/all" | tr -d ' ') in all)"

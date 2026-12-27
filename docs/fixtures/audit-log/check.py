#!/usr/bin/env -S uv run --script
"""
Rehash the audit-log fixtures with the standard library alone, and say what breaks.
A reference for a writer in another language that is not the Rust under test.
"""

import hashlib
import json
import sys
from pathlib import Path

type Break = tuple[int, str]

EXPECTED: dict[str, list[Break]] = {
    "broken.jsonl": [(4, "mismatch")],
    "torn.jsonl":   [(4, "torn")],
}


def main() -> int:
    paths = [Path(arg) for arg in sys.argv[1:]] or sorted(Path(__file__).parent.glob("*.jsonl"))
    failures = 0
    for path in paths:
        found = check(path)
        expected = EXPECTED.get(path.name, [])
        print(f"{path.name}: {'ok' if found == expected else 'WRONG'} {found}")
        failures += found != expected
    return 1 if failures else 0


def check(path: Path) -> list[Break]:
    breaks: list[Break] = []
    prev: str | None = None
    seq = 0
    for line in path.read_text(encoding="utf-8").split("\n"):
        if not line:
            continue
        try:
            entry = json.loads(line)
        except json.JSONDecodeError:
            breaks.append((seq + 1, "torn"))
            continue
        seq = entry["seq"]
        body = {key: value for key, value in entry.items() if key != "hash"}
        digest = hashlib.sha256((entry["prev"] + "\n" + json.dumps(body, sort_keys=True)).encode()).hexdigest()
        stored = json.dumps(entry, ensure_ascii=False, separators=(",", ":"))
        if digest != entry["hash"] or stored != line or (prev is not None and prev != entry["prev"]):
            breaks.append((seq, "mismatch"))
        prev = entry["hash"]
    return breaks


if __name__ == "__main__":
    sys.exit(main())

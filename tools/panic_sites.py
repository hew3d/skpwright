#!/usr/bin/env python3
"""Find panic sites that no clippy lint catches in the non-test code of the
skpwright crate.

Scanned: every line of a file under crates/skpwright/src before its first
`#[cfg(test)]`, except the test-only files below. Two patterns count:

- `assert!(`, `assert_eq!(`, `assert_ne!(`. `debug_assert` is not matched.
- `[&` followed by an identifier inside brackets after a name: a map index
  such as `map[&key]`, which panics on a missing key.

Comment lines are skipped. Exits 1 and lists each site as `path:line` when
any is found, 0 otherwise. Stdlib only.
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / "crates" / "skpwright" / "src"

# Files that hold test code only; their `#[cfg(test)]` is not on the first line.
TEST_ONLY = {
    "validate_tests.rs",
    "carried/moves_tests.rs",
    "carried/tests.rs",
    "stream_file/builds_tests.rs",
    "growth.rs",
}

PATTERNS = [
    (re.compile(r"(?<!\w)assert(?:_eq|_ne)?!\("), "assert"),
    (re.compile(r"[A-Za-z0-9_)\]]\[&[A-Za-z_]"), "map index"),
]


def non_test_lines(path):
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if line.strip().startswith("#[cfg(test)]"):
            return
        yield number, line


def main():
    sites = []
    for path in sorted(SRC.rglob("*.rs")):
        rel = path.relative_to(SRC).as_posix()
        if rel in TEST_ONLY:
            continue
        for number, line in non_test_lines(path):
            code = line.strip()
            if code.startswith("//"):
                continue
            for pattern, kind in PATTERNS:
                if pattern.search(line):
                    sites.append((path.relative_to(ROOT).as_posix(), number, kind, code))
    for rel, number, kind, code in sites:
        print(f"{rel}:{number}: {kind}: {code[:120]}")
    if sites:
        print(f"panic_sites: {len(sites)} site(s) in non-test code", file=sys.stderr)
        return 1
    print("panic_sites: none in non-test code")
    return 0


if __name__ == "__main__":
    sys.exit(main())

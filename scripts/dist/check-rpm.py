#!/usr/bin/env python3
"""Fail unless an .rpm installs exactly the named files with these contents.

    check-rpm.py <package.rpm> <installed path>=<source file>...

Reads the package header, which holds a SHA-256 for every file.
"""

import hashlib
import struct
import sys

BASENAMES, DIRINDEXES, DIRNAMES = 1117, 1116, 1118
FILEDIGESTS, FILEDIGESTALGO, SHA256 = 1035, 5011, 8


def header(data, offset):
    """The header structure at `offset`: its values by tag, and its end."""
    if data[offset:offset + 3] != b"\x8e\xad\xe8":
        sys.exit("check-rpm: no header where one was expected")
    count, size = struct.unpack_from(">II", data, offset + 8)
    store = offset + 16 + 16 * count
    values = {}
    for i in range(count):
        tag, kind, at, n = struct.unpack_from(">IIII", data, offset + 16 + 16 * i)
        if kind == 4:  # 32-bit integers
            values[tag] = list(struct.unpack_from(">%dI" % n, data, store + at))
        elif kind == 8:  # an array of strings
            strings = data[store + at:store + size].split(b"\0")[:n]
            values[tag] = [s.decode() for s in strings]
    return values, store + size


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    with open(sys.argv[1], "rb") as f:
        data = f.read()
    # A 96-byte lead, the signature header padded to 8 bytes, the header.
    _, end = header(data, 96)
    values, _ = header(data, (end + 7) // 8 * 8)
    if values.get(FILEDIGESTALGO) != [SHA256]:
        sys.exit("check-rpm: the file digests are not SHA-256")
    found = {
        values[DIRNAMES][d] + name: digest
        for d, name, digest in zip(
            values[DIRINDEXES], values[BASENAMES], values[FILEDIGESTS]
        )
    }
    wanted = {}
    for argument in sys.argv[2:]:
        path, source = argument.split("=", 1)
        with open(source, "rb") as f:
            wanted[path] = (source, hashlib.sha256(f.read()).hexdigest())
    problems = []
    for path in sorted(set(found) | set(wanted)):
        if path not in found:
            problems.append("lacks " + path)
        elif path not in wanted:
            problems.append("holds an unexpected " + path)
        elif found[path] != wanted[path][1]:
            problems.append("%s is not %s" % (path, wanted[path][0]))
    if problems:
        sys.exit("\n".join("check-rpm: " + p for p in problems))
    print("check-rpm: %d files as expected" % len(found))


main()

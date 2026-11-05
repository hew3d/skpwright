#!/usr/bin/env python3
"""SHA-256 manifest of the same-session saves a years-run directory holds
(`SKPWRIGHT_YEARS_DIR`, docs/DEVELOPMENT.md): every .skp under saves/<year>/
and v8run/<release>/, as `<sha256>  <relpath>` lines with relative paths,
sorted. The committed manifest is corpus/years-run.sha256; tests/years.rs
checks the files it reads against it, so the external evidence is pinned
without committing its bytes.

  python3 -I tools/years_manifest.py write <years-run> [manifest]
  python3 -I tools/years_manifest.py check <years-run> [manifest]

`write` defaults to corpus/years-run.sha256 beside this script's repo;
`check` exits 1 naming each file that differs, is missing or is extra."""
import hashlib, os, sys

DEFAULT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..",
                       "corpus", "years-run.sha256")


def scan(root):
    """The .skp files (any case of the extension) under saves/ and v8run/,
    symbolic links neither followed nor listed. Exits if either directory
    is missing or the root holds no file."""
    out = {}
    for top in ("saves", "v8run"):
        base = os.path.join(root, top)
        if not os.path.isdir(base):
            sys.exit(f"{root}: no `{top}` directory")
        for dirpath, dirs, names in os.walk(base):
            dirs.sort()
            for n in names:
                p = os.path.join(dirpath, n)
                if n.lower().endswith(".skp") and not os.path.islink(p):
                    rel = os.path.relpath(p, root).replace(os.sep, "/")
                    with open(p, "rb") as f:
                        out[rel] = hashlib.sha256(f.read()).hexdigest()
    if not out:
        sys.exit(f"{root}: no .skp files under saves/ and v8run/")
    return out


def main(argv):
    if len(argv) < 3 or argv[1] not in ("write", "check"):
        sys.exit(__doc__)
    found = scan(argv[2])
    path = argv[3] if len(argv) > 3 else DEFAULT
    if argv[1] == "write":
        with open(path, "w", newline="\n") as f:
            for rel in sorted(found):
                f.write(f"{found[rel]}  {rel}\n")
        print(f"{len(found)} files -> {path}")
        return 0
    want = {}
    with open(path) as f:
        for line in f:
            h, rel = line.rstrip("\n").split("  ", 1)
            want[rel] = h
    bad = 0
    for rel in sorted(set(want) | set(found)):
        if rel not in found:
            print(f"missing: {rel}")
        elif rel not in want:
            print(f"extra: {rel}")
        elif found[rel] != want[rel]:
            print(f"differs: {rel}")
        else:
            continue
        bad += 1
    print(f"{bad} problems" if bad else f"{len(found)} files match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

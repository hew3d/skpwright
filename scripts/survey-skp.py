#!/usr/bin/env python3
"""Survey a directory tree of .skp files: find, identify, verify, report.

usage: survey-skp.py <root> [--bin PATH] [--out DIR] [--timeout SECS]

For every .skp under <root> (case-insensitive, recursive) it runs
`skpwright id` and `skpwright verify`, then writes report.md and
results.csv to --out (default: the current directory). Exit status is 0
when every file verifies, 1 otherwise. Stdlib only. The files are read,
never modified or uploaded.
"""
import argparse
import csv
import collections
import os
import subprocess
import sys
import time

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def run(cmd, timeout):
    t = time.monotonic()
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
        out = (p.stdout + p.stderr).strip()
        return p.returncode, out, time.monotonic() - t
    except subprocess.TimeoutExpired:
        return -1, f"timed out after {timeout}s", time.monotonic() - t


def parse_id(text):
    info = {}
    for line in text.splitlines():
        k, _, v = line.partition(" ")
        info.setdefault(k.strip(), v.strip())
    return info


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("root")
    ap.add_argument("--bin", default=os.path.join(REPO, "target/release/skpwright"))
    ap.add_argument("--out", default=".")
    ap.add_argument("--timeout", type=int, default=300)
    a = ap.parse_args()

    root = os.path.abspath(os.path.expanduser(a.root))
    files = sorted(
        os.path.join(d, f)
        for d, _, fs in os.walk(root)
        for f in fs
        if f.lower().endswith(".skp") and not f.startswith("._")
    )
    if not files:
        sys.exit(f"no .skp files under {root}")
    os.makedirs(a.out, exist_ok=True)

    rows = []
    for i, path in enumerate(files, 1):
        rel = os.path.relpath(path, root)
        rc_id, out_id, _ = run([a.bin, "id", path], a.timeout)
        info = parse_id(out_id) if rc_id == 0 else {}
        rc_v, out_v, secs = run([a.bin, "verify", path], a.timeout)
        # verify prints one status line prefixed by "skpwright: <path>: "
        detail = out_v.replace(path, "<file>").splitlines()
        detail = detail[0] if detail else ""
        detail = detail.removeprefix("skpwright: <file>: ")
        rows.append(
            {
                "file": rel,
                "folder": os.path.dirname(rel) or ".",
                "bytes": os.path.getsize(path),
                "version": info.get("version", ""),
                "release": info.get("release") or ("2026 container" if "container" in info else ""),
                "classes": info.get("classes", ""),
                "id_ok": rc_id == 0,
                "verify_ok": rc_v == 0,
                "verify_rc": rc_v,
                "seconds": round(secs, 2),
                "detail": detail if rc_v != 0 else "",
                "id_error": "" if rc_id == 0 else out_id.replace(path, "<file>"),
            }
        )
        print(f"[{i}/{len(files)}] {'ok  ' if rc_v == 0 else 'FAIL'} {rel}", file=sys.stderr)

    with open(os.path.join(a.out, "results.csv"), "w", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=list(rows[0]))
        w.writeheader()
        w.writerows(rows)

    ok = [r for r in rows if r["verify_ok"]]
    bad = [r for r in rows if not r["verify_ok"]]
    unid = [r for r in rows if not r["id_ok"]]
    by_rel = collections.Counter(r["release"] or "unidentified" for r in rows)
    by_ver = collections.Counter(r["version"] or "unidentified" for r in rows)
    ok_rel = collections.Counter(r["release"] or "unidentified" for r in ok)
    folders = collections.defaultdict(list)
    for r in rows:
        folders[r["folder"]].append(r)

    L = []
    L.append(f"# .skp survey of `{root}`\n")
    L.append(f"- Files found: **{len(rows)}** in {len(folders)} folders "
             f"({sum(r['bytes'] for r in rows) / 1e6:.1f} MB)")
    L.append(f"- Identified from the header: **{len(rows) - len(unid)}** / {len(rows)}")
    L.append(f"- Verified (every record reads and reproduces): **{len(ok)}** / {len(rows)}")
    L.append(f"- Failed verification: **{len(bad)}**\n")

    L.append("## By release\n")
    L.append("| release | files | verified | failed |")
    L.append("|---|---:|---:|---:|")
    for k, n in sorted(by_rel.items()):
        L.append(f"| {k} | {n} | {ok_rel[k]} | {n - ok_rel[k]} |")

    L.append("\n## By header version\n")
    L.append("| version | files |")
    L.append("|---|---:|")
    for k, n in sorted(by_ver.items()):
        L.append(f"| `{k}` | {n} |")

    L.append("\n## Failures\n")
    if not bad:
        L.append("None.")
    else:
        L.append("| file | version | release | result |")
        L.append("|---|---|---|---|")
        for r in bad:
            L.append(f"| {r['file']} | `{r['version']}` | {r['release']} | {r['detail'] or r['id_error']} |")
        kinds = collections.Counter(
            " ".join(w if not w.isdigit() and not w.startswith("0x") else "N" for w in r["detail"].split())
            for r in bad
        )
        L.append("\nFailure shapes (numbers and offsets collapsed):\n")
        for k, n in kinds.most_common():
            L.append(f"- {n} × `{k}`")

    L.append("\n## By folder\n")
    L.append("| folder | files | verified |")
    L.append("|---|---:|---:|")
    for f, rs in sorted(folders.items()):
        L.append(f"| {f} | {len(rs)} | {sum(r['verify_ok'] for r in rs)} |")

    L.append("\n## All files\n")
    L.append("| file | KB | version | release | classes | verify |")
    L.append("|---|---:|---|---|---:|---|")
    for r in rows:
        L.append(f"| {r['file']} | {r['bytes'] // 1024} | `{r['version']}` | {r['release']} "
                 f"| {r['classes']} | {'ok' if r['verify_ok'] else 'FAIL'} |")

    with open(os.path.join(a.out, "report.md"), "w") as fh:
        fh.write("\n".join(L) + "\n")
    print(f"{len(ok)}/{len(rows)} verified; report in {a.out}", file=sys.stderr)
    sys.exit(0 if not bad else 1)


if __name__ == "__main__":
    main()

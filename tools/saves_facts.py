#!/usr/bin/env python3
"""Facts about the 2021-and-later saves a local collection holds, and the
pinned list of the confirmed ones (hashes only), which `tests/saves21.rs` reads under
`SKPWRIGHT_SAVES21_DIR`.

  python3 -I tools/saves_facts.py COLLECTION EXTRACTOR OUTDIR
      [--list corpus/saves-2021-2025.sha256]

COLLECTION holds `.skp` files and, optionally, `MANIFEST.tsv` (path,
source, origin_url, license, size_bytes, sha256, skp_version); with it
only the files it names are read. EXTRACTOR is the built `facts` example.
OUTDIR receives `tables.json` (every table, and a row per file) and
`rows.tsv`. `tools/build_table.py` turns the tables of the collection and
of `corpus/` into the conformance check's build table. `--list` writes the
confirmed saves of releases 2021 to 2025 that are not committed under
`corpus/` (matched by sha256), one bare SHA-256 per line, in relative-path
order, and no paths: `tests/saves21.rs` finds each file by its hash in the
collection's `MANIFEST.tsv`.

A file is a confirmed save when its last save-history application string
is `SketchUp Client (Windows|Mac|MacQt) V` with V the header's version, or
`SketchUp Web`; every ZIP local header needs version 0x2d and holds a
20-byte extra field; the file verifies with no foreign stream; and its
first member is `meta/model_thumbnail.png`. Files of the `testup-2` test
fixtures never count, nor do the files in `WRITER_OUTPUT`, which another
tool wrote although they pass those checks.

The collection's files are untrusted data: they are parsed, never run."""
import collections
import hashlib
import io
import json
import os
import re
import struct
import subprocess
import sys
import xml.etree.ElementTree as ET
import zipfile
import zlib

MAJORS = range(21, 28)
LISTED = range(21, 26)
# Another `.skp` tool's writer output, excluded by name. `blank_v23.skp` of
# the same project passes every check and stays: nothing shows it was not
# saved by SketchUp, and it contributes no (parent, tag) pair of its own.
WRITER_OUTPUT = ("written_spike.skp", "style_watermark.skp")
# What reading one file may raise. A file that raises one of these is a
# rejected row, and the run goes on.
# zipfile raises RuntimeError for a read of an encrypted member.
FILE_ERRORS = (zipfile.BadZipFile, KeyError, IndexError, ValueError, struct.error,
               NotImplementedError, OSError, EOFError, zlib.error, RecursionError,
               RuntimeError)
# The build the writer targets for each release from 2021 on.
TARGETS = {
    "2021": "21.1.332 r11 desktop",
    "2022": "22.0.354 r13 desktop",
    "2023": "23.1.315 r13 desktop",
    "2024": "24.0.594 r14 desktop",
    "2025": "25.0.634 r17 desktop",
    "2026": "26.2.0 r17 web",
    "2027": "27.0.267 r18 desktop",
}
META_CONTAINERS = {0x64, 0x78, 0xC8, 0xC9, 0xCA}
ALLOWED = {
    "MIT": "MIT",
    "Apache-2.0": "Apache-2.0",
    "BSD-2-Clause": "BSD-2-Clause",
    "BSD-3-Clause": "BSD-3-Clause",
    "CC0-1.0": "CC0-1.0",
    "https://creativecommons.org/publicdomain/zero/1.0/": "CC0-1.0",
    "CC-BY-4.0": "CC-BY-4.0",
    "cc-by-4.0": "CC-BY-4.0",
    "https://creativecommons.org/licenses/by/4.0/": "CC-BY-4.0",
    "GPL-3.0": "GPL-3.0",
}
# (name, [(parent, tag)]): the gated records of the build table.
RECORD_RULES = [
    ("paint-flag", [(0x733C, 0x7382)]),
    ("child-marker", [(0x1388, 0x139E)]),
    ("zero-63/root", [(0x01F4, 0x0063)]),
    ("zero-63/01f9", [(0x01F9, 0x0063)]),
    ("zero-63/1770", [(0x1770, 0x0063)]),
    ("zero-63/1771", [(0x1771, 0x0063)]),
    ("box-flag", [(0x34BC, 0x34CE)]),
    ("ambient-occlusion-7383", [(0x733C, 0x7383)]),
    ("ambient-occlusion-7385", [(0x733C, 0x7385)]),
    ("ambient-occlusion-7386", [(0x733C, 0x7386)]),
    ("container-flag", [(0x1388, 0x139F)]),
    ("section-210/0210", [(0x01F4, 0x0210)]),
    ("section-210/7918", [(0x0210, 0x7918)]),
    ("section-210/7919", [(0x7918, 0x7919)]),
    ("section-213/0213", [(0x01F4, 0x0213)]),
    ("section-213/0214", [(0x01F4, 0x0214)]),
    ("section-213/7d64", [(0x0213, 0x7D64)]),
    ("section-213/7d65", [(0x7D64, 0x7D65)]),
    ("section-213/7389", [(0x733C, 0x7389)]),
    ("section-213/738a", [(0x733C, 0x738A)]),
    ("section-213/738b", [(0x733C, 0x738B)]),
    ("27/0211", [(0x01F4, 0x0211)]),
    ("27/0215", [(0x01F4, 0x0215)]),
    ("27/0218", [(0x01F4, 0x0218)]),
    ("27/13a4", [(0x1388, 0x13A4)]),
    ("27/7388", [(0x733C, 0x7388)]),
    ("27/738c", [(0x733C, 0x738C)]),
    ("27/7d82", [(0x0215, 0x7D82)]),
    ("unexplained-32ce", [(0x32C8, 0x32CE)]),
]


def meta_records(data):
    """`meta.dat` as [(tag, bytes | children)], or None when it does not
    frame."""
    out, o = [], 0
    while o < len(data):
        if o + 6 > len(data):
            return None
        tag, n = struct.unpack_from("<HI", data, o)
        body = data[o + 6:o + 6 + n]
        if len(body) != n:
            return None
        if tag in META_CONTAINERS:
            kids = meta_records(body)
            if kids is None:
                return None
            out.append((tag, kids))
        else:
            out.append((tag, body))
        o += 6 + n
    return out


def child(records, tag):
    return next((b for t, b in records if t == tag), None)


def meta_facts(data):
    top = meta_records(data)
    if not top or top[0][0] != 0x64:
        return None
    top = top[0][1]
    m = {"order": [f"{t:02x}" for t, _ in top]}
    for t, b in top:
        if t == 0x78 or t in (0x67, 0x68):
            continue
        m[f"{t:02x}"] = b.hex()
    history = []
    node = child(top, 0x78)
    for t in (0xC8, 0xC9):
        node = child(node or [], t)
    for t, e in node or []:
        if t != 0xCA:
            continue
        cd = child(e, 0xCD)
        cc = child(e, 0xCC)
        history.append({
            "shape": ",".join(f"{k:02x}" for k, _ in e),
            "app": (child(e, 0xCB) or b"").decode("utf-8", "replace"),
            "time": int.from_bytes(cc, "little") if cc else None,
            "cd": cd.hex() if cd is not None else None,
        })
    m["history"] = history
    return m


def text(hexed):
    return bytes.fromhex(hexed or "").decode("utf-8", "replace")


def u16(hexed):
    return None if hexed is None else int.from_bytes(bytes.fromhex(hexed), "little")


def local_headers(data, infos):
    """(version needed, extra length) of every local header."""
    out = set()
    for i in infos:
        o = i.header_offset
        if data[o:o + 4] != b"PK\x03\x04":
            out.add((None, None))
            continue
        need = struct.unpack_from("<H", data, o + 4)[0]
        extra = struct.unpack_from("<H", data, o + 28)[0]
        out.add((need, extra))
    return sorted(out, key=str)


def local_name(tag):
    """`{…/schemas/sketchup/1.0/material}texture` as `material:texture`."""
    m = re.match(r"\{([^}]*)\}(.*)$", tag)
    if not m:
        return tag
    return m.group(1).rstrip("/").rsplit("/", 1)[-1] + ":" + m.group(2)


def xml_sets(blob):
    """The element and `element@attribute` names, style item ids and
    item ids with their variant types."""
    root = ET.fromstring(blob)
    names, items, typed = set(), set(), set()
    for e in root.iter():
        n = local_name(e.tag)
        names.add(n)
        names.update(f"{n}@{local_name(a)}" for a in e.attrib)
        if n.endswith(":item") and e.get("id") is not None:
            items.add(int(e.get("id")))
            for v in e.iter():
                if local_name(v.tag).endswith(":variant"):
                    typed.add(f"{e.get('id')}:{v.get('type')}")
    return names, items, typed


def zip_facts(data):
    f = {}
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        infos = sorted(z.infolist(), key=lambda i: i.header_offset)
        names = [i.filename for i in infos]
        f["members"] = names
        f["local"] = local_headers(data, infos)
        start = infos[0].header_offset
        f["pre_zip"] = data[start - 13:start - 4].hex()
        xml = {"material": [set(), set(), set()], "style": [set(), set(), set()]}
        f["xml_errors"] = []
        for i in infos:
            kind = i.filename.rsplit("/", 1)[-1]
            if kind not in ("material.xml", "style.xml") or i.file_size > 1 << 24:
                continue
            try:
                for acc, got in zip(xml[kind[:-4]], xml_sets(z.read(i))):
                    acc.update(got)
            except (ET.ParseError, ValueError, zipfile.BadZipFile) as e:
                f["xml_errors"].append(f"{i.filename}: {e}")
        for k, (n, items, typed) in xml.items():
            f[k + "_names"] = sorted(n)
            f[k + "_count"] = sum(x.endswith("/" + k + ".xml") for x in names)
            if k == "style":
                f["style_items"] = sorted(items)
                f["style_typed"] = sorted(typed)
        f["meta"] = meta_facts(z.read("meta/meta.dat")) if "meta/meta.dat" in names else None
    return f


def header_label(data):
    """The version of the header's second string record, without braces.
    None for a file that is not a SketchUp header; ValueError for one that
    starts like a header and is cut short."""
    magic = b"\xff\xfe\xff"
    o = 0
    out = []
    for _ in range(2):
        if len(data) < o + 3 and magic.startswith(data[o:]):
            raise ValueError("truncated header")
        if data[o:o + 3] != magic:
            return None
        if len(data) < o + 4 or len(data) < o + 4 + 2 * data[o + 3]:
            raise ValueError("truncated header")
        n = data[o + 3]
        out.append(data[o + 4:o + 4 + 2 * n].decode("utf-16-le", "replace"))
        o += 4 + 2 * n
    return out[1].strip("{}") if out[0] == "SketchUp Model" else None


def major_of(label):
    m = re.match(r"(\d+)\.", label or "")
    return int(m.group(1)) if m else None


def manifest(root):
    path = os.path.join(root, "MANIFEST.tsv")
    if not os.path.isfile(path):
        return None
    with open(path, encoding="utf-8") as f:
        head = f.readline().rstrip("\n").split("\t")
        return {r["path"]: r for r in
                (dict(zip(head, line.rstrip("\n").split("\t"))) for line in f)}


def paths(root, listed):
    if listed is not None:
        return sorted(listed)
    out = []
    for d, dirs, names in os.walk(root):
        dirs.sort()
        for n in names:
            p = os.path.join(d, n)
            if n.lower().endswith(".skp") and not os.path.islink(p):
                out.append(os.path.relpath(p, root).replace(os.sep, "/"))
    return sorted(out)


def source_of(path):
    parts = path.split("/")
    return "/".join(parts[:3 if parts[0] != "github" else 2])


def committed():
    """sha256 of every `.skp` file under the repository's `corpus/`."""
    corpus = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "corpus")
    out = set()
    for p in paths(corpus, None):
        with open(os.path.join(corpus, p), "rb") as f:
            out.add(hashlib.sha256(f.read()).hexdigest())
    return out


def classify(row):
    """The reasons a file is not a confirmed save; empty for one."""
    why = []
    if "testup-2" in row["path"]:
        why.append("testup-2 fixture")
    if row["path"].rsplit("/", 1)[-1] in WRITER_OUTPUT:
        why.append("writer output")
    meta = row.get("meta")
    history = meta["history"] if meta else []
    app = history[-1]["app"] if history else None
    m = re.fullmatch(r"SketchUp Client \((?:Windows|Mac|MacQt)\) (\S+)", app or "")
    if not (app == "SketchUp Web" or (m and m.group(1) == row["label"])):
        why.append("no history" if app is None else
                   "app 'SketchUp'" if app == "SketchUp" else
                   "app empty" if app == "" else
                   "app of another version" if m else "app other")
    if "members" not in row:
        why.append("unreadable archive")
        return why
    if row["local"] != [(0x2D, 20)]:
        why.append("foreign zip local header")
    if row.get("verify") is not True:
        why.append("verify fails")
    if row.get("foreign"):
        why.append("foreign streams")
    if row["members"][:1] != ["meta/model_thumbnail.png"]:
        why.append("first member is not the model thumbnail")
    if any(d.startswith("EarlierCopy") for d in row.get("diagnostics", [])):
        why.append("earlier copy")
    return why


def has(row, parent, tag):
    return f"{parent:04x}/{tag:04x}" in row["tags"]


def parent_present(row, parent):
    return parent == 0x01F4 or any(k.endswith(f"/{parent:04x}") for k in row["tags"])


def rule_values(row):
    """Each rule of the build table as this file shows it: True, False, or
    None where the file has nothing that could hold the record."""
    meta = row["meta"]
    v = {"meta-79": "79" in meta, "is-live": row.get("is_live") if row.get("model_properties") else None}
    for name, keys in RECORD_RULES:
        parent, tag = keys[0]
        v[name] = True if has(row, parent, tag) else False if parent_present(row, parent) else None
    v["layer-preview"] = row.get("layer_preview")
    faces, bit = row.get("face_bit_40") or (0, 0)
    v["face-bit-40"] = bit > 0 if faces else None
    cds = [e["cd"] is not None for e in meta["history"]]
    v["history-build"] = all(cds) if all(cds) or not any(cds) else "mixed"
    return v


def version_key(label):
    return tuple(int(x) for x in label.split("."))


def build_key(row):
    return f"{row['label']} r{row['revision']} {row['line']}"


def build_order(key):
    label, rev, line = key.split()
    return version_key(label), rev, line


def counted(values):
    """{value: count} with values as strings, most frequent first."""
    c = collections.Counter(values)
    return {str(k): n for k, n in sorted(c.items(), key=lambda kv: (-kv[1], str(kv[0])))}


def per_file_counts(rows, field):
    c = collections.Counter()
    for r in rows:
        c.update(r[field])
    return {str(k): c[k] for k in sorted(c)}


def writer_rows(t, confirmed):
    """Per target release, what the confirmed saves of its build hold:
    rule values, style item ids, XML names, history, thumbnails and pairs.
    A build with no confirmed save here is left out."""
    out = {}
    for year, b in TARGETS.items():
        rs = [r for r in confirmed if build_key(r) == b]
        if not rs:
            continue
        n = len(rs)
        ids = collections.Counter(i for r in rs for i in r["style_items"])
        out[year] = {
            "build": b,
            "confirmed": n,
            "sources": len({source_of(r["path"]) for r in rs}),
            "allowed": sum(r["allowed"] is not None for r in rs),
            "rules": {k: counted(r["rules"][k] for r in rs) for k in rs[0]["rules"]},
            "m76": sorted({u16(r["meta"].get("76")) for r in rs}),
            "m77": sorted({u16(r["meta"].get("77")) for r in rs}),
            "style_item_ids_in_all": sorted(i for i, c in ids.items() if c == n),
            "style_item_ids_in_some": {str(i): c for i, c in sorted(ids.items()) if c < n},
            "material_xml_names": t["material_names_by_build"][b]["names"],
            "style_xml_names": t["style_names_by_build"][b]["names"],
            "last_app": t["history"][b]["last_app"],
            "new_cd": t["history"][b]["last_cd"],
            "history_shape": t["history"][b]["shapes"],
            "carried_cd": t["history"][b]["carried_cd_by_app"],
            "thumbnails": t["thumbnails_by_build"][b],
            "pairs": t["tags_by_build"][b],
        }
    return out


def tables(rows, files):
    confirmed = [r for r in rows if not r["why"]]
    builds = collections.defaultdict(list)
    for r in confirmed:
        builds[build_key(r)].append(r)
    order = sorted(builds, key=build_order)
    t = {}
    t["majors"] = {
        str(m): {
            "files": sum(r["major"] == m for r in rows),
            "confirmed": sum(r["major"] == m for r in confirmed),
            "confirmed_distinct_sha256": len({r["sha256"] for r in confirmed if r["major"] == m}),
            "rejected": counted("; ".join(r["why"]) for r in rows if r["major"] == m and r["why"]),
        }
        for m in MAJORS
    }
    t["builds"] = {
        b: {
            "n": len(rs),
            "distinct_sha256": len({r["sha256"] for r in rs}),
            "sources": len({source_of(r["path"]) for r in rs}),
            "allowed": sum(r["allowed"] is not None for r in rs),
        }
        for b, rs in ((b, builds[b]) for b in order)
    }

    names = ["meta-79", "is-live"] + [n for n, _ in RECORD_RULES] + ["layer-preview", "face-bit-40", "history-build"]
    t["rules_by_build"] = {
        b: {n: counted(r["rules"][n] for r in builds[b]) for n in names} for b in order
    }
    t["rules_summary"] = {}
    for n in names:
        on = [r for r in confirmed if r["rules"][n] not in (False, None)]
        off = [r for r in confirmed if r["rules"][n] is False]
        first = min(on, key=lambda r: version_key(r["label"]), default=None)
        last_off = max(off, key=lambda r: version_key(r["label"]), default=None)
        t["rules_summary"][n] = {
            "with": len(on),
            "without": len(off),
            "first_with": first and f"{first['label']} r{first['revision']}",
            "last_without": last_off and f"{last_off['label']} r{last_off['revision']}",
            "revisions_with": counted(r["revision"] for r in on),
            "revisions_without": counted(r["revision"] for r in off),
        }
    t["record_values"] = {}
    for key in ["733c/7382", "34bc/34ce", "733c/7383", "733c/7385", "733c/7386", "1388/139e",
                "1388/139f", "01f4/0063", "01f9/0063", "1770/0063", "1771/0063"]:
        t["record_values"][key] = {
            "lengths": counted(x for r in confirmed for x in r["tags"].get(key, [0, [], []])[1]),
            "values_files": counted(x for r in confirmed for x in r["tags"].get(key, [0, [], []])[2]),
        }

    t["meta_by_build"] = {
        b: {tag: counted(u16(r["meta"].get(tag)) for r in builds[b])
            for tag in ("73", "74", "76", "77")}
        | {"75_equals_header": counted(text(r["meta"].get("75")) == r["label"] for r in builds[b])}
        | {tag: counted(r["meta"].get(tag) for r in builds[b])
           for tag in ("69", "70", "71", "72", "79")}
        for b in order
    }
    t["meta_tag_order"] = counted(" ".join(r["meta"]["order"]) for r in confirmed)
    t["pre_zip"] = counted(
        f"{r['pre_zip'][:14]} rr{r['pre_zip'][16:]} (rr = revision: {int(r['pre_zip'][14:16], 16) == r['revision']})"
        for r in confirmed)

    t["history"] = {}
    for b in order:
        rs = builds[b]
        last = [r["meta"]["history"][-1] for r in rs]
        older = [e for r in rs for e in r["meta"]["history"][:-1]]
        t["history"][b] = {
            "entries_per_file": counted(len(r["meta"]["history"]) for r in rs),
            "shapes": counted(e["shape"] for r in rs for e in r["meta"]["history"]),
            "last_app": counted(e["app"] for e in last),
            "last_cd": counted(e["cd"] for e in last),
            "carried_cd_by_app": counted(f"{e['app']} => {e['cd']}" for e in older),
        }
    t["app_strings"] = counted(e["app"] for r in confirmed for e in r["meta"]["history"])
    by_app = collections.defaultdict(collections.Counter)
    for r in confirmed:
        hist = r["meta"]["history"]
        line = "25+" if (r["major"] >= 25) else "pre-25"
        for i, e in enumerate(hist):
            kind = "new (last)" if i + 1 == len(hist) else "carried"
            by_app[f"{line} {kind} | {e['app']}"][str(e["cd"])] += 1
    t["cd_by_app"] = {k: dict(v.most_common()) for k, v in sorted(by_app.items())}

    unit_names = {0: "inches", 1: "feet", 2: "millimetres", 3: "centimetres", 4: "metres", None: "?"}
    t["unit_spellings"] = {
        "confirmed": counted(f"{unit_names[r.get('length_unit')]} => {text(r['meta'].get('6d'))!r}"
                             for r in confirmed),
    }
    t["unit_spellings_by_build"] = {
        b: counted(f"{unit_names[r.get('length_unit')]} => {text(r['meta'].get('6d'))!r}"
                   for r in builds[b]) for b in order
    }
    t["meta_6f"] = {
        "by_major_line": counted(
            f"{r['major']} {r['line']} {'empty' if not r['meta'].get('6f') else 'set'}"
            for r in confirmed),
        "set": [{"path": r["path"], "build": build_key(r), "source": source_of(r["path"]),
                 "value": text(r["meta"]["6f"])}
                for r in confirmed if r["meta"].get("6f")],
    }

    for k in ("material", "style"):
        t[f"{k}_names_by_build"] = {
            b: {"files_with_xml": sum(r[f"{k}_count"] > 0 for r in builds[b]),
                "names": per_file_counts(builds[b], f"{k}_names")} for b in order
        }
    t["style_items_by_build"] = {b: per_file_counts(builds[b], "style_items") for b in order}
    t["style_typed_by_build"] = {b: per_file_counts(builds[b], "style_typed") for b in order}
    t["xml_name_first"] = {}
    for k in ("material", "style"):
        all_names = sorted({n for r in confirmed for n in r[f"{k}_names"]})
        for n in all_names:
            on = [r for r in confirmed if n in r[f"{k}_names"]]
            first = min(on, key=lambda r: version_key(r["label"]))
            t["xml_name_first"][f"{k} {n}"] = f"{first['label']} ({len(on)} files)"

    t["tags_by_build"] = {
        b: {k: n for k, n in sorted(collections.Counter(k for r in builds[b] for k in r["tags"]).items())}
        for b in order
    }
    # Leaf records whose set of payload lengths differs between revisions.
    lens = collections.defaultdict(lambda: collections.defaultdict(set))
    for r in confirmed:
        for k, (_, ls, _) in r["tags"].items():
            lens[k][r["revision"]].update(ls)
    fixed = {k: v for k, v in lens.items() if 0 < len(set().union(*v.values())) <= 6}
    t["fixed_lengths"] = {
        "tags_checked": len(fixed),
        "differing_between_revisions": {
            k: {str(rev): sorted(s) for rev, s in sorted(v.items())}
            for k, v in sorted(fixed.items()) if len({frozenset(s) for s in v.values()}) > 1
        },
    }

    t["member_order"] = counted(
        " ".join(dict.fromkeys(
            re.sub(r"^(materials|styles|thumbnails|watermarks|classifications|scene_thumbnails|environments|hatchpatterns)/.*", r"\1/*", n)
            for n in r["members"]))
        for r in confirmed)
    t["thumbnails_by_build"] = {
        b: counted(sum(n.startswith("meta/") and n.endswith("thumbnail.png") for n in r["members"])
                   for r in builds[b]) for b in order
    }
    t["checks_confirmed"] = {
        "n": len(confirmed),
        "verify": sum(r["verify"] is True for r in confirmed),
        "repack": sum(r.get("repack") is True for r in confirmed),
        "rewrite": sum(r.get("rewrite") is True for r in confirmed),
        "rewrite_failures": {r["path"]: str(r.get("rewrite")) for r in confirmed if r.get("rewrite") is not True},
        "parsed": sum("parse_error" not in r for r in confirmed),
        "diagnostics": counted(d for r in confirmed for d in r.get("diagnostics", [])),
        "unknown_records": [r["path"] for r in confirmed
                            if any('class: "unknown ' in d for d in r.get("diagnostics", []))],
        "files_with_diagnostics": {r["path"]: len(r["diagnostics"])
                                   for r in confirmed if r.get("diagnostics")},
        "min_revision": counted(f"{r['major']}: {r.get('min_revision')}" for r in confirmed),
    }
    t["files"] = [
        {k: r.get(k) for k in ("path", "sha256", "license", "allowed", "size", "label", "major",
                               "revision", "line", "why", "rules", "length_unit", "model_properties",
                               "min_revision", "source", "diagnostics")}
        | ({"unit_name": text(r["meta"].get("6d")), "m76": u16(r["meta"].get("76")),
            "m77": u16(r["meta"].get("77")), "history": r["meta"]["history"],
            "source_path_set": bool(r["meta"].get("6f")), "style_items": r["style_items"],
            "thumbnails": sum(n.startswith("meta/") and n.endswith("thumbnail.png") for n in r["members"])}
           if r.get("meta") else {})
        for r in rows
    ]
    t["writer_rows"] = writer_rows(t, confirmed)
    t["collection"] = files
    return t


def main(argv):
    args = argv[1:]
    out_list = None
    if "--list" in args:
        i = args.index("--list")
        out_list = args[i + 1]
        del args[i:i + 2]
    if len(args) != 3:
        sys.exit(__doc__)
    root, extractor, outdir = args
    listed = manifest(root)
    rows, unreadable_header, truncated = [], 0, []
    for rel in paths(root, listed):
        full = os.path.join(root, rel)
        if os.path.islink(full) or not os.path.isfile(full):
            continue
        with open(full, "rb") as f:
            head = f.read(1024)
        try:
            label = header_label(head)
        except ValueError as e:
            with open(full, "rb") as f:
                data = f.read()
            truncated.append({
                "path": rel, "sha256": hashlib.sha256(data).hexdigest(), "size": len(data),
                "label": None, "major": None, "license": (listed or {}).get(rel, {}).get("license"),
                "source": source_of(rel), "allowed": None, "line": "other", "revision": None,
                "meta": None, "rules": None, "tags": {}, "why": [str(e)]})
            continue
        if label is None:
            unreadable_header += 1
            continue
        if major_of(label) not in MAJORS:
            continue
        with open(full, "rb") as f:
            data = f.read()
        entry = (listed or {}).get(rel, {})
        row = {"path": rel, "sha256": hashlib.sha256(data).hexdigest(), "size": len(data),
               "label": label, "major": major_of(label), "license": entry.get("license"),
               "source": source_of(rel)}
        row["allowed"] = ALLOWED.get(row["license"])
        if entry and entry.get("sha256") != row["sha256"]:
            sys.exit(f"{rel}: hash differs from MANIFEST.tsv")
        try:
            row.update(zip_facts(data))
        except FILE_ERRORS as e:
            row["zip_error"] = f"{type(e).__name__}: {e}"
        rows.append(row)

    os.makedirs(outdir, exist_ok=True)
    listing = os.path.join(outdir, "list.txt")
    with open(listing, "w", encoding="utf-8") as f:
        f.writelines(r["path"] + "\n" for r in rows)
    out = subprocess.run([extractor, root, listing], check=True, capture_output=True).stdout
    facts = {o["path"]: o for o in map(json.loads, out.decode("utf-8").splitlines())}
    for r in rows:
        r.update(facts[r["path"]])
        r.setdefault("tags", {})
        meta = r.get("meta")
        app = meta["history"][-1]["app"] if meta and meta["history"] else ""
        r["line"] = "web" if app == "SketchUp Web" else "desktop" if app.startswith("SketchUp Client (") else "other"
        r["revision"] = u16(meta.get("74")) if meta else None
        r["why"] = classify(r)
        if not r["why"] and (r["meta"] is None or r["revision"] is None or "tree_error" in r):
            r["why"] = ["no readable meta.dat or model.dat"]
        r["rules"] = rule_values(r) if meta and "members" in r else None

    files = {
        "manifest": listed is not None,
        "files_of_majors_21_to_27": len(rows),
        "headers_not_read": unreadable_header,
        "headers_truncated": len(truncated),
    }
    rows.extend(truncated)
    t = tables(rows, files)
    with open(os.path.join(outdir, "tables.json"), "w", encoding="utf-8") as f:
        json.dump(t, f, indent=1, sort_keys=False)
    columns = ["path", "sha256", "license", "allowed", "size", "label", "revision", "line", "why"]
    rule_names = ["meta-79", "is-live"] + [n for n, _ in RECORD_RULES] + ["layer-preview", "face-bit-40", "history-build"]
    with open(os.path.join(outdir, "rows.tsv"), "w", encoding="utf-8") as f:
        f.write("\t".join(columns + rule_names) + "\n")
        for r in rows:
            values = [r.get(c) for c in columns[:-1]] + ["; ".join(r["why"])]
            values += [(r["rules"] or {}).get(n) for n in rule_names]
            f.write("\t".join("" if v is None else str(v) for v in values) + "\n")
    if out_list:
        in_corpus = committed()
        lines = sorted((r["path"], r["sha256"]) for r in rows
                       if not r["why"] and r["major"] in LISTED and r["sha256"] not in in_corpus)
        with open(out_list, "w", encoding="utf-8", newline="\n") as f:
            f.writelines(f"{h}\n" for _, h in lines)
    for m, v in t["majors"].items():
        print(m, v["files"], "files,", v["confirmed"], "confirmed")


if __name__ == "__main__":
    main(sys.argv)

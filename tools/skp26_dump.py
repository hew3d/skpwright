#!/usr/bin/env python3
"""One fact per line about a 2021-and-later `.skp` file, for diffing one
save against another.

    python3 -I tools/skp26_dump.py FILE

Printed, in this order:

    header   the version label of the header
    member   the ZIP members, in the order of their local headers
    meta     the records of `meta/meta.dat`, in file order, by path of
             tags; the history is left to the lines below
    history  the save-history entries: application, time (0xcc) and the
             number (0xcd), `-` where an entry has none
    style    each `styles/<folder>/style.xml`, by folder name, with its
             name and description
    item     the style's items in document order: id, variant type, value
    watermarks, watermark, image
             the watermark list of an item that holds one
    matblock, matattr
             each `material.xml` with attribute dictionaries: the hash of
             the block as written, and its attributes in document order

Strings are written as JSON strings, so a value never spans lines. The
file is parsed, never run."""
import hashlib
import json
import os
import re
import sys
import xml.etree.ElementTree as ET

# `-I` leaves the script's own directory out of the path.
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from saves_facts import local_name, meta_records  # noqa: E402
from skp26 import header_strings, open_zip  # noqa: E402

HISTORY_PATH = (0x64, 0x78)


def q(s):
    return json.dumps(s, ensure_ascii=False)


def members(z):
    return [i.filename for i in sorted(z.infolist(), key=lambda i: i.header_offset)]


def meta_lines(records, path=()):
    for tag, body in records:
        here = path + (tag,)
        name = "/".join(f"{t:02x}" for t in here)
        if here == HISTORY_PATH:
            continue
        if isinstance(body, list):
            yield from meta_lines(body, here)
            continue
        line = f"meta {name} len={len(body)} hex={body.hex()}"
        if body and all(32 <= c < 127 for c in body):
            line += f" text={q(body.decode('ascii'))}"
        yield line


def child(records, tag):
    return next((b for t, b in records if t == tag), None)


def history_lines(records):
    node = records
    for tag in (0x64, 0x78, 0xC8, 0xC9):
        node = child(node, tag) or []
    for n, (_, entry) in enumerate(e for e in node if e[0] == 0xCA):
        app = (child(entry, 0xCB) or b"").decode("utf-8", "replace")
        cc, cd = child(entry, 0xCC), child(entry, 0xCD)
        time = "-" if cc is None else int.from_bytes(cc, "little")
        number = "-" if cd is None else cd.hex()
        yield f"history {n} app={q(app)} time={time} cd={number}"


def attrs(element):
    return "".join(f" {local_name(k)}={q(v)}" for k, v in element.attrib.items())


def compact(element):
    """An element and what it holds, on one line, without indentation."""
    text = (element.text or "").strip()
    inner = "".join(compact(c) for c in element)
    if text:
        inner = text + inner
    name = local_name(element.tag)
    head = name + "".join(f" {local_name(k)}={q(v)}" for k, v in element.attrib.items())
    return f"<{head}>{inner}</{name}>" if inner else f"<{head}/>"


def local(element):
    return local_name(element.tag).rsplit(":", 1)[-1]


def watermark_lines(folder, item, wmlist):
    images = next((e for e in wmlist if local(e) == "screenimages"), None)
    entries = [] if images is None else list(images)
    yield f"watermarks {folder} item={item}{attrs(wmlist)} entries={len(entries)}"
    for n, entry in enumerate(entries):
        yield f"watermark {folder} {n}{attrs(entry)}"
        for image in entry.iter():
            if local(image) == "image":
                yield f"image {folder} {n}{attrs(image)}"


def style_lines(name, blob):
    folder = q(name.split("/")[1])
    root = ET.fromstring(blob)
    for style in root:
        if local(style) != "style":
            continue
        yield f"style {folder}{attrs(style)}"
        for item in style:
            if local(item) != "item":
                continue
            ident = item.get("id")
            for variant in item:
                head = f"item {folder} {ident} type={variant.get('type')}"
                wmlists = [e for e in variant if local(e) == "wmlist"]
                if wmlists:
                    yield head
                    yield from watermark_lines(folder, ident, wmlists[0])
                elif len(variant):
                    yield f"{head} value={q(''.join(compact(c) for c in variant))}"
                else:
                    yield f"{head} value={q((variant.text or '').strip())}"


BLOCK = re.compile(
    rb"<(?:\w+:)?AttributeDictionaries\b[^>]*?(?:/>|>.*</(?:\w+:)?AttributeDictionaries>)",
    re.DOTALL)


def material_lines(name, blob):
    found = BLOCK.search(blob)
    if not found:
        return
    folder = q(name.split("/")[1])
    block = found.group(0)
    yield f"matblock {folder} len={len(block)} sha256={hashlib.sha256(block).hexdigest()}"
    for element in ET.fromstring(blob).iter():
        if local(element) != "AttributeDictionary":
            continue
        dictionary = q(element.get("name", ""))
        for a in element.iter():
            if local(a) != "Attribute":
                continue
            value = "".join(a.itertext()).strip()
            yield (f"matattr {folder} {dictionary} {q(a.get('key', ''))}"
                   f" type={a.get('type')} value={q(value)}")


def dump(data):
    """The lines of one file."""
    strings, _ = header_strings(data)
    yield f"header {strings[1] if len(strings) > 1 else '?'}"
    z = open_zip(data)
    names = members(z)
    for n, name in enumerate(names):
        yield f"member {n:02d} {name}"
    if "meta/meta.dat" in names:
        records = meta_records(z.read("meta/meta.dat"))
        if records is None:
            yield "meta unreadable"
        else:
            yield from meta_lines(records)
            yield from history_lines(records)
    for name in sorted(names):
        if name.startswith("styles/") and name.endswith("/style.xml"):
            yield from style_lines(name, z.read(name))
    for name in sorted(names):
        if name.startswith("materials/") and name.endswith("/material.xml"):
            yield from material_lines(name, z.read(name))


def main(argv):
    if len(argv) != 2:
        sys.exit(__doc__)
    with open(argv[1], "rb") as f:
        data = f.read()
    for line in dump(data):
        print(line)


if __name__ == "__main__":
    main(sys.argv)

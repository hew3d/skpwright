#!/usr/bin/env python3
"""Fill the fuzz corpora from the committed files, and write the dictionary.

fuzz/corpus/{parse,roundtrip,use}/ get every .skp under corpus/ and probes/
smaller than 300 KB behind framing byte 0, and the model.dat of each such
archive file behind framing byte 1. Behind framing byte 2 and an entry
index they get the other entries of the template, the hatch pattern and
environment entries of two further templates, and the entries of the same
kinds in the other archive files. A seed longer than the targets'
-max_len is left out. The generated files of GENERATED go to `parse` alone.
The `edit` target's input is not a file but a list
of calls, so it gets files of random bytes. The run also needs
-len_control=0: without the flag, an eleven-minute run left 292 of the 302
editing functions unreached.

fuzz/corpus/json/ gets what `skpwright json` prints for each seed file and
each generated file, and the same with the packed values of the carried
section behind a 0 byte, if the CLI is built: the binary SKPWRIGHT_CLI names, else target/release or
CARGO_TARGET_DIR's. Without it the step is skipped with a message.

fuzz/skp.dict gets the class names of the stream files' version maps, the
two-byte record tags of the archive files and the element and attribute
names of their XML entries.

Usage: python3 tools/fuzz_seeds.py
"""
import base64
import hashlib
import io
import os
import re
import struct
import subprocess
import zipfile
import zlib
from pathlib import Path
from random import Random

ROOT = Path(__file__).resolve().parent.parent
TARGETS = ("parse", "roundtrip", "use")
MAX_SEED = 300_000
MAX_LEN = 400_000  # the targets' -max_len
# The file the framing bytes 1 and 2 wrap into, as in the shared module.
TEMPLATE = ROOT / "corpus" / "2027" / "n-style-edge-colour-restored.skp"
# Where framing byte 2 finds the hatch pattern and environment entries, as
# EXTRA and EXTRA_TEMPLATES in the shared module.
EXTRA = 0xE0
EXTRA_TEMPLATES = (
    (ROOT / "corpus" / "2027" / "i-hatch-texture.skp", "hatchpatterns/"),
    (ROOT / "corpus" / "2027" / "g-env.skp", "environments/"),
)
# Files of crates/skpwright/tests/data/hostile/ whose records name one another
# in a way no file of the corpus does.
GENERATED = ("gen-deep-folders-*-2020.bin", "gen-shared-*-2017.bin")
# A start tag and the attribute names within one.
ELEMENT = re.compile(rb"<([A-Za-z_][\w.:-]*)((?:\s+[\w.:-]+\s*=\s*\"[^\"<>]*\")*)")
ATTRIBUTE = re.compile(rb'([\w.:-]+)\s*=\s*"[^"<>]*"')
# A UTF-16 string record: FF FE FF, a length in characters, the characters.
STRING = re.compile(rb"\xff\xfe\xff(.)((?:[\x20-\x7e]\x00)+)", re.DOTALL)
CLASS_NAME = re.compile(r"C[A-Z][A-Za-z0-9]+")


def entries(data):
    """The (name, content) entries of an archive file that can be read, in
    directory order; None for another file."""
    at = data.find(b"PK\x03\x04", 0, 200)
    if at < 0:
        return None
    out = []
    try:
        with zipfile.ZipFile(io.BytesIO(data[at:])) as archive:
            for info in archive.infolist():
                try:
                    out.append((info.filename, archive.read(info)))
                except (zipfile.BadZipFile, NotImplementedError, zlib.error, RuntimeError):
                    pass
    except (zipfile.BadZipFile, NotImplementedError):
        return None
    return out


def kind(name):
    """What an entry holds, as far as its reader goes."""
    top = name.split("/")[0]
    base = name.rsplit("/", 1)[-1]
    if base in ("meta.dat", "material.xml", "style.xml"):
        return base
    return f"{top}.{base.rsplit('.', 1)[-1].lower()}"


def xml_names(content, found):
    if not content.lstrip().startswith(b"<"):
        return
    for element in ELEMENT.finditer(content):
        found.add(element.group(1))
        found.update(ATTRIBUTE.findall(element.group(2)))


def records(payload):
    """The (tag, payload) records that tile `payload` exactly, or None."""
    out, at = [], 0
    while at < len(payload):
        if at + 6 > len(payload):
            return None
        tag, size = struct.unpack_from("<HI", payload, at)
        if at + 6 + size > len(payload):
            return None
        out.append((tag, payload[at + 6 : at + 6 + size]))
        at += 6 + size
    return out


def tags_of(payload, found):
    pending = [payload]
    while pending:
        for tag, child in records(pending.pop()) or ():
            found.add(tag)
            pending.append(child)


def class_names(data, found):
    for match in STRING.finditer(data):
        name = match.group(2)[: 2 * match.group(1)[0]].decode("utf-16le")
        if CLASS_NAME.fullmatch(name):
            found.add(name)


def quoted(token):
    return '"' + "".join(f"\\x{byte:02x}" for byte in token) + '"'


def cli():
    """The built command-line binary, or None."""
    named = os.environ.get("SKPWRIGHT_CLI")
    if named:
        path = Path(named)
    else:
        target = Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target")
        path = target / "release" / ("skpwright.exe" if os.name == "nt" else "skpwright")
    return path.resolve() if path.is_file() else None


def section_seed(text):
    """The document `text` without its carried section, a 0 byte, and the
    packed values of the section, which the `json` body seals again; None for
    a document without one. As `json_input` of tests/robustness.rs."""
    text = text.rstrip()
    before, key, rest = text.rpartition(b',"carried":"')
    if not key:
        return None
    section, _, after = rest.partition(b'"')
    # Before the values: the format, the checksum, the build and the roster.
    return before + after + b"\0" + base64.b64decode(section)[36:]


def json_seeds(files):
    """Write the JSON of each of `files` that reads into fuzz/corpus/json/."""
    binary = cli()
    if binary is None:
        print(
            "no seeds for json: the CLI is not built "
            "(cargo build --release -p skpwright-cli, or set SKPWRIGHT_CLI)"
        )
        return
    directory = ROOT / "fuzz" / "corpus" / "json"
    directory.mkdir(parents=True, exist_ok=True)
    count = 0
    for path in files:
        ran = subprocess.run([binary, "json", path], capture_output=True)
        if ran.returncode != 0:
            continue
        stem = "_".join(path.relative_to(ROOT).parts)
        for name, seed in (
            (f"{stem}.json", ran.stdout),
            (f"{stem}.section", section_seed(ran.stdout)),
        ):
            if seed is not None and len(seed) <= MAX_LEN:
                (directory / name).write_bytes(seed)
                count += 1
    print(f"{count} seeds for json")


def edit_seeds():
    """600 files of 50 to 3000 bytes, the same on every run."""
    directory = ROOT / "fuzz" / "corpus" / "edit"
    directory.mkdir(parents=True, exist_ok=True)
    random = Random(0)
    for index in range(600):
        seed = random.randbytes(random.randint(50, 3000))
        (directory / f"random-{index:03}").write_bytes(seed)


def main():
    edit_seeds()
    dirs = [ROOT / "fuzz" / "corpus" / target for target in TARGETS]
    for directory in dirs:
        directory.mkdir(parents=True, exist_ok=True)
    names, tags, xml, count = set(), set(), set(), 0
    # The entry index of framing byte 2 counts the entries but model.dat.
    template = [
        (name, content)
        for name, content in entries(TEMPLATE.read_bytes())
        if name != "model.dat"
    ]
    first_of_kind = {}
    for index, (name, _) in enumerate(template):
        first_of_kind.setdefault(kind(name), index)
    extras = [
        (name, content)
        for path, prefix in EXTRA_TEMPLATES
        for name, content in entries(path.read_bytes())
        if name.startswith(prefix)
    ]
    for index, (name, _) in enumerate(extras, EXTRA):
        first_of_kind.setdefault(kind(name), index)
    seen = set()

    def write(name, seed):
        if len(seed) > MAX_LEN:
            return 0
        for directory in dirs:
            (directory / name).write_bytes(seed)
        return 1

    def entry_seed(index, content):
        digest = hashlib.sha1(content).hexdigest()[:16]
        if (index, digest) in seen:
            return 0
        seen.add((index, digest))
        return write(f"entry-{index}-{digest}", bytes([2, index]) + content)

    for index, (_, content) in enumerate(template):
        count += entry_seed(index, content)
    for index, (_, content) in enumerate(extras, EXTRA):
        count += entry_seed(index, content)
    files = sorted((ROOT / "corpus").rglob("*.skp")) + sorted(
        (ROOT / "probes").rglob("*.skp")
    )
    for path in files:
        data = path.read_bytes()
        held = entries(data)
        model = None
        if held is None:
            class_names(data, names)
        else:
            for name, content in held:
                if name == "model.dat":
                    model = content
                    tags_of(model, tags)
                    continue
                xml_names(content, xml)
                if len(content) < MAX_SEED and kind(name) in first_of_kind:
                    count += entry_seed(first_of_kind[kind(name)], content)
        if len(data) >= MAX_SEED:
            continue
        stem = "_".join(path.relative_to(ROOT).parts)
        count += write(f"raw-{stem}", b"\x00" + data)
        if model is not None:
            count += write(f"dat-{stem}", b"\x01" + model)
    hostile = ROOT / "crates" / "skpwright" / "tests" / "data" / "hostile"
    generated = [path for pattern in GENERATED for path in sorted(hostile.glob(pattern))]
    for path in generated:
        seed = b"\x00" + path.read_bytes()
        if len(seed) <= MAX_LEN:
            (ROOT / "fuzz" / "corpus" / "parse" / f"raw-{path.stem}").write_bytes(seed)
    lines = ["# Written by tools/fuzz_seeds.py.", "# Class names."]
    lines += [quoted(name.encode("utf-16le")) for name in sorted(names)]
    lines += [quoted(name.encode("ascii")) for name in sorted(names)]
    lines.append("# Record tags.")
    lines += [quoted(struct.pack("<H", tag)) for tag in sorted(tags)]
    lines.append("# XML element and attribute names.")
    lines += [quoted(name) for name in sorted(xml)]
    (ROOT / "fuzz" / "skp.dict").write_text("\n".join(lines) + "\n")
    print(f"{count} seeds per target, {len(generated)} more for parse, {len(names)} classes, {len(tags)} tags, {len(xml)} XML names")
    json_seeds(files + generated)


if __name__ == "__main__":
    main()

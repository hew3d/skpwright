# Write support

How OpenSKP writes `.skp` files: the guarantees, the layering, and the
evidence each part rests on. The format itself is specified in
[`SKP_FORMAT.md`](SKP_FORMAT.md); consuming the API is in
[`SDK.md`](SDK.md). This document is the design record for the writer
and the contract its tests enforce.

## Goals

1. **Lossless round trip of a 2026 file.** Reading a file and writing it
   back reproduces it byte for byte, including after the caller re-encodes
   every archive entry from its decoded content (nothing is smuggled
   through as an opaque copy of the original file). Byte identity is
   between a file and its own round trip; a file authored from a model is
   not byte-identical to what SketchUp would save from the same model, and
   is not meant to be.
2. **Authoring a 2026 file from a `Model`.** Any `Model` — one read from a
   2017 or 2026 file, or one built by another program — writes as a 2026
   file that OpenSKP reads back equivalent, and that SketchUp opens.
3. **Surgical edits.** A file can be changed in one place (a colour, a
   transform, a name, a coordinate) with every other byte untouched.
4. **2017 support.** The same three goals for the 2017 container, with the
   honest limits its undecoded regions impose (below).

A `.skp` written by OpenSKP must be indistinguishable, to SketchUp, from
one SketchUp saved. The clean-room rule holds for writing exactly as for
reading: every byte the writer emits is justified by observed files or by
public zlib/ZIP/PNG behaviour, never by the Trimble SDK.

## Two layers

`Model` is a projection: it exposes what the format has been decoded to
mean and drops the rest (undecoded records, thumbnails, the archive's
entry order, compressed streams). Byte identity is therefore impossible
from `Model` alone, and the writer is built in two layers:

| layer | type | what it holds | guarantee |
|---|---|---|---|
| document | `Document` (2026), `Document17` | the whole file, losslessly: header bytes, every archive entry (raw stream and decoded content), the full `model.dat` record tree | `Document::open(b).write() == b` |
| model | `Model` | the decoded meaning | `Model::parse(Document::from_model(m).write()) ≡ m` |

The document layer is the substrate. Reading stays as it is: `Model::parse`
is unchanged, and `Document::model()` produces the same `Model` from the
tree. Authoring builds a `Document` from a `Model` and then uses the same
serializer as the round trip, so there is one writer, not two.

## The 2026 container

### What the file is

Two UTF-16 header string records, 13 bytes, and a ZIP archive
(`SKP_FORMAT.md` §16.1). Every fact below comes from the 74 files of
`corpus/2026/` and `corpus/third-party/theater-2026.skp` (1,224 archive
entries).

### The archive, reproduced exactly

Every entry is DEFLATE-compressed with a fixed layout; the writer emits
it as observed, and the corpus test re-packs every entry from its decoded
bytes and requires the original file back:

- **Local header**: version needed 45 (4.5), method 8, time 0, date
  `0x0020`, CRC-32 and sizes, no data descriptor, and a 20-byte extra
  field: ZIP64 extended information (`0x0001`, length 16) holding two
  zero u64s. Entry names are UTF-8 with no flag bit 11.
- **General-purpose flags**: `0x0006` (fastest compression) on `.dat` and
  `.xml` entries, `0x0000` on `.png`, `.jpg` and `.skc` entries.
- **Central directory**: version made by 0, version needed 20, the same
  flags/method/CRC/sizes, no extra field, no comment, external attributes
  0; entries in the same order as the local headers, which follow the
  order of the model (thumbnails, `meta/meta.dat`, materials, watermarks,
  definition thumbnails, styles, scene thumbnails, classifications,
  `model.dat` last).
- **End of central directory**: one disk, counts, size, offset, no
  comment. Offsets count from the archive's first byte (0x41), not the
  file's.

**Compression is stock zlib**, reproduced bit for bit:

- Flag `0x0006` entries are zlib level 1 (`deflate_fast`, memLevel 8):
  every `.dat` and `.xml` stream in the corpus, up to the 7.6 MB
  `model.dat` of theater-2026, is reproduced by zlib 1.2.12 at level 1
  with the input given in one call.
- Flag `0x0000` entries are zlib level 0 (stored blocks). Block lengths
  are 65,531 bytes: zlib's stored path sizes each block by the space left
  in the caller's output buffer, which is 65,536 bytes, and finishes with
  an empty final block when the input ran out on a non-finishing call.
  Entries under 65,531 bytes are one final block.

OpenSKP ships its own encoder for exactly these two configurations
(`deflate.rs`): `deflate_fast` with zlib's hash chains, lazy-match
parameters `{4, 4, 8, 4}`, 16 K-symbol block flushing and its tree
construction (`build_tree`, `gen_bitlen` with the overflow rule,
`gen_codes`, the static/dynamic/stored block choice), and `deflate_stored`
driven with a 65,536-byte output buffer. The corpus is the oracle: every
one of the 1,224 streams must come back identical, and the tests fail on
the first that does not. `miniz_oxide` remains the decoder only; no
compression dependency is added.

### The record tree

`model.dat` is `u16 tag | u32 length | payload` records (§16.2). The
document layer parses it into a tree where every record is either a leaf
(its payload bytes) or a container (its children), and serializes the
tree back by concatenation. The tree is lossless by construction; the
only freedom is which records are treated as containers, and the writer
makes the same choice as the reader (a container is a tag the reader
descends into). A record the reader does not know stays a leaf and is
written back verbatim — a newer release's additions survive an edit.

The reader's `Rec`/`Node` borrow the bytes; the document's tree owns
them. `read26.rs` gains no second code path: it reads through an entry
source that both the file's archive and the in-memory document
implement, so `Document::model()` and `Model::parse` are one function.

### `meta/meta.dat`

The same record format (§16.1). Fields, from the 74 files:

| tag | value |
|---|---|
| `0x0075` | version string `26.2.0` |
| `0x0076`, `0x0077`, `0x0073`, `0x0074` | u16 26, 1, 1, 17 |
| `0x0066` | model GUID, 16 bytes, new on every save |
| `0x0067`, `0x0068` | image records (`0x2328`: type 4 = PNG, path) for `meta/model_thumbnail.png` and `meta/preview_thumbnail.png` |
| `0x0069`, `0x0070` | u8 1; `0x0071`, `0x0072`, `0x0079` u8 0; `0x006a`–`0x006c`, `0x006e` empty |
| `0x006d` | `Inches` |
| `0x006f` | the saving process's temporary path (`/tmp/<uuid>.skp`); per save |
| `0x0078` | a table (`0x00c8` > `0x00c9`, `0x00ca`, `0x00cb` `Pre SU 2021`, `0x00cc` u32 save time, `0x00cd` u64) whose only varying field is the save time |

A round trip keeps the record verbatim. Authoring writes a fresh GUID,
the current time, and a temporary path of the same shape.

### The 13 header bytes

`56 46 46 08 00 01 00 11 00` and 4 bytes that differ per file
(§16.16). They are not the CRC-32, CRC-32C, Adler-32, FNV, Murmur3 or
xxHash32 of the archive, of any entry, of the central directory, of the
GUID or of the header; two saves of the same model differ in them. A
round trip keeps them; authoring writes 4 random bytes, and whether
SketchUp checks them is an **open acceptance question** (below).

### Authoring from a `Model`

`Document::from_model` emits every top-level section of §16.3 in the
observed order, filling decoded fields from the `Model` and every
undecoded field with the constant the corpus shows. An entity keeps its
persistent id (so scene references written from the model still name
it); materials, layers, fonts, styles, scenes, watermarks, line styles,
definition containers and vertices without an id are numbered after the
highest persistent id, each id written as narrow as its value (§16.2),
with `0x01f5` past the last. A 2017 file can reuse a persistent id
inside definitions: where ids collide, the model's own entity is the one
scene references and anchors resolve to, vertices never satisfy a scene
reference, and instance paths resolve through instances only.

| section | source |
|---|---|
| attribute dictionaries `0x0209`, option sets `0x0200` | `Model::attributes`, `units`, `animation`, `geo_located` — `UnitsOptions`, `PageOptions`, `SlideshowOptions`, `GeoReference` and the generic dictionaries |
| camera `0x01fa`, rendering `0x01fb`, shadows `0x0204`, axes `0x01fc` | the typed settings; undecoded records at their constant values |
| line styles `0x0208` | the twelve stock patterns of every file |
| materials `0x01f7` | one `0x32c8` per material plus its `materials/<folder>/material.xml` and image entry; folder names as SketchUp derives them (`*N` → `_N`), shared images referenced by archive path |
| layers `0x01f8` | one `0x3c8c` per layer with its embedded `Layer_<name>` colour material and XML |
| fonts, text and dimension defaults | `Model::fonts`, `text_defaults`, `dimension_defaults` |
| definitions `0x01f9` | one `0x157c` per definition: its entity container, GUID, name, kind, timestamp, behaviour; no thumbnail (`0x1585` omitted) |
| the model's entities `0x01f6` | the root run |
| styles `0x0206`, watermarks `0x0203` | `Model::styles` and their `styles/<name>/style.xml`, written from the rendering-option item table (§16.10); watermark images as entries |
| scenes `0x0207` | `Model::scenes` with their saved parts |
| `0x0205` classification, `0x020e`, `0x020c`, the constant records | omitted (classification) or constant |

An entity container is written from a `GeometryRun`: vertices from the
mesh, edges with their flags and curve membership, faces with loops
rebuilt from the rings (outer forward, holes reversed back to storage
order) and their texture placement in the attribute set, then
components, groups, images, guides, section planes, curves, texts and
dimensions, the `0x138e` order list and the `0x13a0` bounding box.

Material XML is written with the observed element set and attribute
order; the `<mat:pbrMR>` block takes the values identical across all 323
observed materials. Thumbnails are not required for reading, and the
writer emits a small valid PNG for `meta/model_thumbnail.png` and
`meta/preview_thumbnail.png` (a PNG encoder is a CRC-32 and stored
DEFLATE, both already here) so `meta/meta.dat` references entries that
exist. Whether SketchUp accepts a file without definition and scene
thumbnails or without the classification entry is verified in
acceptance, not assumed.

### What `Model` must carry for the round trip

The model-level guarantee is checked with the equivalence harness of
`tests/read26.rs` (geometry by content, scene, appearance, UVs,
materials, layers, scenes, guides, definitions, instances, settings).
Everything that harness compares must survive `Model → Document → Model`,
which closes these gaps in `Model` (API additions; 0.5.0):

- **Curves**: a run's `curves` (plain and arc, with the arc frame) and
  each edge's curve membership, so `curve_members` and `Topology::curves`
  round-trip instead of degrading to loose edges.
- **Guide points** and **placed images**: today counts only
  (`Topology::construction_points`, `images_placed`); the run gains the
  points and the image placements, and `Definition` gains its kind
  (component, group, image) with the source path an image definition
  keeps.
- **Section planes**: name and symbol alongside the plane.
- **Materials**: the JPEG quality field (§16.6) and the archive image
  path, so shared images stay shared.
- **Texts/dimensions**: each carries its owning definition (`def_index`)
  and its anchor the instance path to an entity inside a group
  (`Anchor::path`, read on 2026 files, derived from the placement tree
  when a 2017 model has none); the candidates (`0x55f7`, `0x5bd1`) are
  written at their observed values.
- **Vertices** keep their persistent ids (`Mesh::vertex_pids`), which
  anchors name.

Anything `Model` still does not expose (thumbnails, classification, the
undecoded bits of §16.16) is exactly what the document layer preserves;
it is dropped only on the model-level path, and that is documented as
such.

## The 2017 container

One MFC `CArchive` stream with a single global store map (§3). The walk
decodes the model section exactly, but the pre-model region (thumbnails,
attribute dictionaries, view and option managers, the material manager)
and the document tail (shadow record, scenes, axes, annotation defaults,
the style manager with its watermark images) are read by signature
scans, not walked object by object. Two consequences shape the design:

- A verbatim region can be copied but not edited structurally: its
  objects consume store-map slots, and every back-reference after it is
  an absolute slot number.
- Authoring therefore requires writing **every** object in the file
  through one slot-assigning archive writer, so that every reference is
  computed rather than copied.

### Tier 1: lossless copy and in-place edits (done)

`Document17::open` keeps the bytes and the walk's field offsets (the
walk records each entity's coordinate and drawbase offsets); `write()`
returns the bytes unchanged. Same-length edits are typed setters on
fields whose layout is exact: vertex coordinates, instance transforms,
the hidden flag, and a solid material's colour and opacity. Entities are
addressed by persistent id; a 2017 file can reuse an id inside
definitions (§10.10), and such an id is refused rather than resolved to
one of its entities. Each setter is verified by writing the file and
reading it back on the continuous walk with zero desync
(`tests/write17.rs`), and SketchUp Make 2017 opens an edited file.

### Tier 2: authoring (not started)

Every object type the file needs is written by the archive writer
(`carchive` gains a `Writer`: class declarations on first use, class
refs, back-refs, the `7F FF` big-tag escape, string escalation, one
running slot counter). The model section is fully decoded (§5–§10) and
writes directly from a `Model`. The regions outside it are written from
their decoded layouts (§4, §10.6–§10.11: root header, CThumbnail with
CCamera and CDib, attribute dictionaries, CCamera + rendering options
block, shadow record, material manager, root tail, CViewPage records,
axes, annotation defaults with CSkFont, CSkpStyle items and CWatermark),
with every undecoded byte at the constant the evidence shows.

The pre-model region of the smallest corpus file (`empty.skp`, 7.5 KB
before the model section, mostly thumbnail PNG) is framed object by
object as part of this work, and any object whose extent or slot use
cannot be established is a blocking finding, recorded in
`SKP_FORMAT.md` §15, not a byte copy.

Acceptance is local: SketchUp 2017 is installed on the development
machine and the evidence repository's AppleScript drivers open a file,
detect its error sheet, and export COLLADA. A file OpenSKP writes must
open without a dialog and export the same geometry, materials and UVs
as the original's `.dae`.

## Verification

Every claim above is a test; the corpus is the oracle throughout.

| test | what it proves |
|---|---|
| `deflate.rs` unit tests | each of the 1,224 corpus streams re-encodes to its original bytes (level 1 and stored); every stream inflates back with `miniz_oxide` |
| `doc26.rs` unit tests | `Document::open(b).write() == b` for every 2026 file, twice: with the original streams, and after invalidating every entry so it re-encodes from decoded content; the tree serializes back to `model.dat` after being fully parsed; a stored (method 0) entry is re-encoded rather than copied |
| `tests/write26.rs` | `Model::parse(Document::from_model(&Model::parse(f)).write())` is equivalent to `Model::parse(f)` under the `read26.rs` harness, for every 2017 and 2026 corpus file and theater; written files read with zero diagnostics; a model with dangling indices or an unclosed face ring is refused with a message |
| `tests/edit26.rs` | one-field edits change only the intended record; the rest of `model.dat` and every other entry are byte-identical |
| `tests/write17.rs` | tier 1: copies are identical; each setter round-trips on the continuous walk with zero desync and converts to 2026 with the edit; an id the file reuses across definitions is refused |
| `tests/resave26.rs` (opt-in) | SketchUp's re-save of a written file reads equivalent to it, through the same harness |
| acceptance (SketchUp) | 2017: SketchUp Make 2017 driven locally through the accessibility API. 2026: files opened in the SketchUp web app and re-saved; the re-save is compared to the file OpenSKP wrote |

Fuzz-shaped hardening carries over from the reader: the document layer
refuses what the reader refuses (unframeable `model.dat`, bad CRCs,
implausible sizes) and never panics on hostile input.

## API surface

```rust
// Lossless document (2026)
let mut doc = openskp::Document::open(&bytes)?;      // or Document::read(path)
let model = doc.model()?;                            // the same Model as Model::parse
doc.set_material_color("Wall", [200, 30, 30], 1.0)?; // a surgical edit
let out = doc.write()?;                              // Vec<u8>

// Authoring
let doc = openskp::Document::from_model(&model)?;
std::fs::write("out.skp", doc.write()?)?;
model.write("out.skp")?;                             // the same, in one call

// 2017
let mut d17 = openskp::Document17::open(&bytes)?;
d17.set_vertex(pid, [x, y, z])?;                     // same-length edit
let out = d17.write();
```

The CLI gains `openskp write <in> <out>` (any input, 2026 output — which
is also the 2017→2026 conversion) and `openskp copy <in> <out>` (the
lossless document round trip, re-encoding every entry). The C ABI gains
`openskp_write(model, path)`.

## What SketchUp accepts

Established by opening files in the SketchUp web app: single-change
variants of `box.skp`, then whole files OpenSKP wrote, each re-saved by
SketchUp and the re-save compared to the written file with the same
equivalence harness the reader tests use (`tests/resave26.rs`, opt-in
through `OPENSKP_RESAVE_PAIRS`). SketchUp's re-save of an unmodified
corpus file reads equivalent to that file, so the comparison is a sound
oracle.

- The 4 per-file header bytes are not checked: a file with them
  replaced opens.
- `classifications/*.skc`, definition thumbnails and scene thumbnails
  are optional; `meta/meta.dat` and the two `meta/` thumbnails written by
  OpenSKP are accepted.
- Ids need only be unique; OpenSKP keeps persistent ids and numbers the
  rest after them.
- A file is refused as "not a SketchUp model" when a face loop is
  inconsistent: use *k* names the edge from ring[k−1] to ring[k], forward
  when that edge's start vertex is ring[k]. The model's own container
  carries no entity id.
- A curve is dropped silently when its first/last edge records do not
  match its chain: members run in the edges' own start-to-end direction
  from the edge whose start vertex is a chain end.
- A style record's `0x6b70` lists the ids of its watermark records; the
  `<name>_1` style document carries the style's own name.
- A texture image is stored under the basename of the texture's name
  (2017 files keep the path the image was loaded from in the name).

A converted `feature-pack.skp` (a 2017 file with a distorted texture,
an image, a dynamic component, guides, a section plane, texts, a
dimension and scenes) re-saved by SketchUp reads back equivalent to the
file OpenSKP wrote, with the exceptions the reader tests already allow
for SketchUp's own conversion.

## Phases

1. **zlib-exact DEFLATE and the ZIP writer** — corpus re-pack identity. Done.
2. **Lossless `Document`** — tree, entries, `open`/`write`/`model`, the
   round-trip tests, `openskp copy`. Done.
3. **Authoring** — `Document::from_model`, XML and PNG writers, the
   `Model` additions, `openskp write`, the equivalence tests over the
   whole corpus, SketchUp acceptance of a set of written files. Done.
4. **Surgical edits** — typed setters over the tree with the
   one-field-changes-one-record tests. Done.
5. **2017 tier 1** — `Document17` copy and setters. Done.
6. **2017 tier 2** — the archive writer, region by region, against
   SketchUp 2017 locally. Not started; the prerequisite is framing the
   pre-model region and the document tail object by object (§4).

Each phase ends with the full gate (`cargo test --workspace --release`,
`scripts/verify.sh`) and an adversarial review before the next begins.

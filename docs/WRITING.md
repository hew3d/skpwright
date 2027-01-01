# Write support

How Skpwright writes `.skp` files: the guarantees, the layering, and the
evidence each part rests on. The format itself is specified in
[`SKP_FORMAT.md`](SKP_FORMAT.md); consuming the API is in
[`SDK.md`](SDK.md). This document is the design record for the writer
and the contract its tests enforce.

## Goals

1. **Lossless round trip of a 2026-container file.** Reading a file and writing it
   back reproduces it byte for byte. The writer reproduces a file
   SketchUp saved from its parts too, after every archive entry is encoded
   again from its decoded content. Byte identity is
   between a file and its own round trip; a file authored from a model is
   not byte-identical to what SketchUp would save from the same model, and
   is not meant to be.
2. **Authoring a 2026 file from a `Model`.** Any `Model` — one read from a
   stream-container or 2026 file, or one built by another program — writes
   as a 2026 file that Skpwright reads back equivalent, and that SketchUp
   2027 and the SketchUp web app opened and re-saved with matching
   content. The same `Model` writes as any release 2021 to 2027: the
   file one build of that year saves, with that build's label, revision
   and record set (spec §16.27).
3. **Surgical edits.** A file can be changed in one place (a color, a
   transform, a name, a coordinate) with every other byte untouched.
4. **The stream container, releases 3 to 2020.** The same three goals for the
   stream container, as a peer of the 2026 container: a lossless round
   trip and surgical edits of a file of any release 3 to 8 and 2013 to
   2020, and authoring from a `Model` as any of those releases. Release
   2017 is the one SketchUp 2017 and every later release open, so a 2026
   file or a model built by another program can be finished in SketchUp
   Make 2017; the other releases are written by the same code with the
   per-release rules of `SKP_FORMAT.md` §14.

A `.skp` written by Skpwright must be indistinguishable, to SketchUp, from
one SketchUp saved. The clean-room rule holds for writing exactly as for
reading: every byte the writer emits is justified by observed files or by
public zlib/ZIP/PNG behavior, never by the Trimble SDK.

## Two layers

`Model` is a projection: it exposes what the format has been decoded to
mean and drops the rest (undecoded records, thumbnails, the archive's
entry order, compressed streams). Byte identity is therefore impossible
from `Model` alone, and the writer is built in two layers:

| layer | type | what it holds | guarantee |
|---|---|---|---|
| document | `ArchiveDocument` (releases 2021 to 2027), `StreamDocument` (releases 3 to 2020) | the whole file, losslessly: header bytes, every archive entry (raw stream and decoded content), the full `model.dat` record tree; for the stream container every object of the stream | `Document::parse(b)?.to_bytes()? == b` |
| model | `Model` | the decoded meaning | `Model::parse(m.to_bytes(options)?.bytes) ≡ m`, for a release of either container |

The document layer is the substrate. Reading stays as it is: `Model::parse`
is unchanged, and `Document::model()` produces the same `Model` from the
tree. Authoring builds a document from a `Model` and then uses the same
serializer as the round trip, so there is one writer, not two.

The stable API has one type for the document layer, `Document`, which
holds an `ArchiveDocument` or a `StreamDocument` and offers what both
can do (`docs/SDK.md`, "Writing"). The two inner types are in
`skpwright::unstable`, behind the `unstable` feature, and this document
describes the layer by their names. `Document::as_archive` and
`Document::as_stream`, with the same feature, return the inner document.

The model layer has two types as well. The readers produce and the
writers take a `RawModel`: structs with public fields, meters beside
inches, and the file's own linkage by slot and index. The stable
`Model` wraps one and reaches it through handles, views and mutators
(`docs/SDK.md`, "Handles, views and values"). No call of `Model`
changes what a writer does with a given `RawModel`, so a model read
and not changed writes the bytes it wrote before `Model` had calls.
This document describes the writers, and where it names a field of
the model (`Model::features`, `Definition::point_m`, `GeometryRun`),
the field is `RawModel`'s, in `skpwright::unstable::raw`.

## The 2026 container

### What the file is

Two UTF-16 header string records, 13 bytes, and a ZIP archive
(`SKP_FORMAT.md` §16.1). The facts below come from the files of
`corpus/2026/` and `corpus/third-party/theater-2026.skp` (1,224 archive
entries); what the saves of 2021 to 2025 (`corpus/2021/` to
`corpus/2025/`) and of 2027 do differently is named where it applies.

### The archive, reproduced exactly

Every entry is DEFLATE-compressed with a fixed layout; the writer emits
it as observed, and the corpus test re-packs every entry from its decoded
bytes and requires the original file back:

- **Local header**: version needed 45 (4.5), method 8, time 0, date
  `0x0020`, CRC-32 and sizes, no data descriptor, and a 20-byte extra
  field: ZIP64 extended information (`0x0001`, length 16) holding two
  zero u64s. Entry names are UTF-8 with no flag bit 11.
- **General-purpose flags**: `0x0006` (fastest compression) on `.dat` and
  `.xml` entries, `0x0000` on `.png`, `.jpg` and `.skc` entries. Files
  saved by SketchUp 2027 add two cases (`SKP_FORMAT.md` §16.1): every
  entry under `environments/` is `0x0000`, its `environment.xml`
  included, and `hatchpatterns/*/hatchpattern.xml` is `0x0002` (maximum
  compression).
- **Central directory**: version made by 0, version needed 20, the same
  flags/method/CRC/sizes, no extra field, no comment, external attributes
  0, internal attributes 1 on `.xml` entries whose flags are not 0 (the
  stored `environment.xml` has 0); entries in the same order as the local
  headers, which follow the order of the model (thumbnails,
  `meta/meta.dat`, hatch patterns, materials, watermarks, definition
  thumbnails, styles, scene thumbnails, classifications, `model.dat`
  last). SketchUp 2027 places `environments/` between the styles and the
  classifications; the writer places it after the classifications.
- **End of central directory**: one disk, counts, size, offset, no
  comment. Offsets count from the archive's first byte (0x41), not the
  file's.

**An archive another writer laid out** is written back as it was read
while nothing is edited: an unedited `Document` holds the bytes it was
opened from (the last of two files back to back) and `write` returns
them, so `skpwright copy` gives the input back (`tests/other_zips.rs`).
After an edit or `repack` the archive is written whole as above: every
local header and central record is SketchUp's, with no data descriptor
and no comment, the local entries are in directory order, and only the
compression-level bits of the flags are kept. An untouched DEFLATE entry
keeps its compressed stream; an entry stored without compression is
compressed. `verify` writes the archive from its parts in the same way,
so it reports such a file as not reproducing. A file another writer laid
out is not a confirmed save
(`SKP_FORMAT.md` §16) and is evidence for no layout.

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

- Flag `0x0002` entries (`hatchpatterns/*/hatchpattern.xml`) are zlib
  level 9 (`deflate_slow`, parameters `{32, 258, 258, 4096}`, the same
  64 KiB output buffer). Every one in the corpus (25 streams) re-encodes to its original bytes, so
  a changed definition is written back at level 9 with flags `0x0002`.
  Only flags `0x0004`, which no file seen uses, is still carried as the
  stream it was read with.

Skpwright ships its own encoder for exactly three configurations
(`deflate.rs`): `deflate_fast` with zlib's hash chains, lazy-match
parameters `{4, 4, 8, 4}`, 16 K-symbol block flushing and its tree
construction (`build_tree`, `gen_bitlen` with the overflow rule,
`gen_codes`, the static/dynamic/stored block choice), `deflate_slow` (lazy
matching, 4096-deep chains, the too-far rule for 3-byte matches) for level
9, and `deflate_stored`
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
them. `archive_read.rs` gains no second code path: it reads through an entry
source that both the file's archive and the in-memory document
implement, so `Document::model()` and `Model::parse` are one function.

### `meta/meta.dat`

The same record format (§16.1). Fields, from the files of `corpus/2026`:

| tag | value |
|---|---|
| `0x0075` | version string `26.2.0` |
| `0x0076`, `0x0077`, `0x0073` | u16 26, 1, 1 |
| `0x0074` | u16 17: the model revision (`SKP_FORMAT.md` §16.27) |
| `0x0066` | model GUID, 16 bytes, new on every save |
| `0x0067`, `0x0068` | image records for `meta/model_thumbnail.png` and `meta/preview_thumbnail.png`: `0x2328` holding the type (4 = PNG, 1 = JPEG, by the entry's bytes), the path and, for a JPEG, quality 90 (`0x232c`). The JPEG form is a candidate, not from `corpus/2026`: 5 of 267 confirmed saves outside the corpus (`corpus/saves-2021-2025.sha256`) hold it, all `{25.0.634}` |
| `0x0069`, `0x0070` | u8 1; `0x0071`, `0x0072`, `0x0079` u8 0; `0x006a`–`0x006c`, `0x006e` empty for a new model, and the strings a read file held otherwise. `0x0070` is the row's value, 0 at one row (`{26.2.243}`), and the value read for a file written at its own build |
| `0x006d` | the length unit, spelled in the singular but for inches: `Inches`, `Feet`, `Millimeter`, `Centimeter`, `Meter` |
| `0x006f` | the saving process's temporary path (`/tmp/<uuid>.skp`); per save |
| `0x0078` | the save history (`0x00c8` > `0x00c9` > `0x00ca` ×N, oldest first): per entry `0x00cb` the application, `0x00cc` u32 its save time, `0x00cd` u64; `Pre SU 2021` then `SketchUp Web` in every file here (§16.27) |

The other releases hold other values in five of these fields, and the
writer takes them from the row of the build it writes (§16.27):

| release | `0x0075` | `0x0076`, `0x0077` | `0x0074` | `0x0070` | appended history entry | `0x00cd` |
|---|---|---|---|---|---|---|
| 2021 | `21.1.332` | 21, 1 | 11 | 1 | `SketchUp Client (Windows) 21.1.332` | none |
| 2022 | `22.0.354` | 22, 0 | 13 | 1 | `SketchUp Client (Windows) 22.0.354` | none |
| 2023 | `23.1.315` | 23, 2 | 13 | 1 | `SketchUp Client (Windows) 23.1.315` | none |
| 2024 | `24.0.594` | 24, 1 | 14 | 1 | `SketchUp Client (Windows) 24.0.594` | none |
| 2025 | `25.0.634` | 24, 2 | 17 | 1 | `SketchUp Client (Windows) 25.0.634` | on every entry |
| 2026 | `26.2.0` | 26, 1 | 17 | 1 | `SketchUp Web` | on every entry |
| 2027 | `27.0.267` | 26, 3 | 18 | 1 | `SketchUp Client (MacQt) 27.0.267` | on every entry |

`0x0079` is absent only at revision 8, which no release is written at. No history
entry holds `0x00cd` before `{25.0.571}`, and every entry holds it from
there on. Its value follows the row (§16.27). A web row writes the web
app's hash of the application string, keeping the low byte of a number
the entry was read with. A desktop row writes the value desktop saves of
its platform hold for the string, again with the low byte of a number
read; a carried number whose string no such save holds is written as
read, and an entry with no number and no such value gets the web app's
hash (a candidate).

A round trip keeps the record verbatim. Authoring writes a fresh GUID,
the current time, the row's version fields, the unit's spelling, and the
model's save history with this save recorded as SketchUp records one:
the last entry's time updated when it names the row's application, an
entry appended otherwise; a model without a history gets `Pre SU 2021`
and the row's entry. `0x006f` is a temporary path of the observed shape
at 2026 and 2027 and empty at 2021 to 2025, where a save holds the path
it was saved to and the writer has none.

### The 13 header bytes

`56 46 46 08 00 01 00`, the u16 revision (`11 00` in a `{26.2.0}` file;
the row's in any other, `0b 00` for 2021 to `12 00` for 2027; §16.27)
and the integrity word (§16.15): a checksum of
the archive's entries that SketchUp 2027 verifies on opening. A round
trip keeps the word; `Document::write` computes it afresh for a document
that was built or edited. A file with a wrong word opens, after a warning
dialog. Neither the version label nor the revision byte enters the word.
One rule gives the word of every entry layout, and no entry is special
in it, so an edited save with one thumbnail is written like any other.
No confirmed save has no thumbnail or no `meta/meta.dat`; the word
computed for those layouts is a candidate (§16.16). The word is written
only into a header that ends in the 13 bytes.

### The revision

SketchUp 2027 opened the files tried of revision 18 or lower, whatever
the version label said (§16.27). It refused a hand-edited file of 19 or
above (the web app accepted it); no real file above 18 exists. Skpwright
reads any revision (one above 18 as 18, with a diagnostic).

The stable API names a target by release: `WriteOptions::release`,
2027 when none is named. `Model::write`, `Model::to_bytes` and
`Document::from_model` take the options, and for a release from 2021 to
2027 they write the row of that release in the build table (§16.27),
with the row's label, revision, meta fields, history entry, gated
records, and `material.xml` and `style.xml` names. The rows are
`{21.1.332}` (revision 11), `{22.0.354}` (13), `{23.1.315}` (13),
`{24.0.594}` (14), `{25.0.634}` (17), `{26.2.0}` (17) and `{27.0.267}`
(18).

A model read from a file of 2021 to 2027 and written at that file's
release is the exception: it takes the file's own build row, with the
file's label and layout, so the values kept at the own row alone
survive. A label and revision the table lists on one line only is that
row, whatever line the last history entry suggests. A build the table
does not list takes a stand-in: a row of its release with its model
revision, on its side of every label gate, of its own line where there
is one, and of those the highest label not above the file's. The file
keeps its own label and its save history as read. With no stand-in, as
for a label its revision contradicts (`corpus/2027/rev-ver-25.skp`),
the release's public row is written and keeps what it has a place for.
The public row is also taken where it holds something of the model that
the own row cannot, and loses nothing the own row keeps: a model set
live, read from a build without that setting.

A row says what a model built new is written as at that build. It does
not say what a file of that build holds: saves of one build differ in
meta `0x70`, in the option sets they hold, in the items of a style
document and in which faces carry bit `0x40`. A file read keeps its own
value of each through what the model carries ("Values carried from a
read file"), so nothing a file holds depends on its row being exactly
right.

Seven rows are not public: the desktop builds of 2026, `{26.0.248}`,
`{26.0.428}`, `{26.1.185}`, `{26.1.188}`, `{26.1.189}`, `{26.2.242}`
and `{26.2.243}`, measured on confirmed saves outside the corpus
(§16.27). A model is written at one of them only when it was read from
a file of that build and is written at release 2026. No release names
one, no content chooses one, and none stands in for a label the table
does not list: `{26.0.433}` and `{26.1.0}` take `{26.2.0}`, as before.
A new model written at one of these rows would hold the option sets of
`{26.2.0}`.

Inside the crate, and for a caller with the `unstable` feature, an
archive write names its target in one of three ways
(`unstable::ArchiveTarget`, taken by `Model::to_archive` and
`ArchiveDocument::from_model_for`):

- **By release** (`Release(r)`): the row of that release, as above.
  This is the form the stable API uses.
- **By content** (`ByContent`, what `ArchiveDocument::from_model`
  does): `{26.2.0}` at revision 17 with the web app's meta
  fields, or `{27.0.267}` at revision 18 with SketchUp 2027's when the
  model holds a feature first seen in SketchUp 2027
  (`Model::min_revision`, `Feature::since`) or was read from a file of
  revision 18. A default section fill style set on a scene alone is not
  such a feature: the setting is the display settings', and a scene's is
  written off with a note. The header label is the row's, also for a
  model read from a `{26.x}` desktop save. The choice of 18 for those features is a convention:
  SketchUp 2027 opens a revision-17 file with a hatch pattern. No stable
  call writes by content.
- **By revision** (`Revision(r)`): 17 or 18 exactly. 17 leaves out what
  only 18 holds, with a note per kind of thing left out. Any other
  revision is an error.

A row drops what its build does not hold. A feature, a style setting or
a material property that carried content adds a note for its kind
(`release 2021 does not hold hatch patterns; 1 left out`). The records
the build table gates (an empty marker, a flag at its constant, an empty
section) are written or left out by the row with no note: they are not
the model's content. A `Document` edited in place keeps the file's
revision and build: none of its setters adds a record its file lacks.

### Authoring from a `Model`

`ArchiveDocument::from_model` emits every top-level section of §16.3 in
the observed order, filling decoded fields from the `Model` and every
undecoded field with the value the model carries for it from the file it
was read from, or else with the constant the corpus shows. An entity
keeps its persistent id (so scene references written from the model
still name it); materials, layers, fonts, styles, scenes, watermarks,
line styles, definition containers and vertices without an id are
numbered after the highest persistent id, each id written as narrow as
its value (§16.2), with `0x01f5` past the last. When the next id would be `u32::MAX`, in either container, new ids come
from the ids below the highest that nothing in the model holds or names,
and the file's next id stays one past the highest id written. The ids
the model holds are written unchanged. No file is written with the id
`u32::MAX`, since no id can follow it: at a release that stores ids,
whatever holds it is written with a free id, every reference to it in
the file is written with that id, and the write gives a
`RenumberedPersistentId` note. In a stream-container file a definition
that shares `u32::MAX` with another holder is written without an id.
The model in memory keeps `u32::MAX`. A stream-container file
can reuse a persistent id inside definitions: where ids collide, the
model's own entity is the one scene references and anchors resolve to,
vertices never satisfy a scene reference, and instance paths resolve
through instances only.

| section | source |
|---|---|
| attribute dictionaries `0x0209`, option sets `0x0200` | `Model::dictionaries` for the dictionaries; `units` and `animation` for `UnitsOptions`, `PageOptions` and `SlideshowOptions`. `Model::attributes`, the list of option-set entries a reader fills, is not written. A model with no dictionaries at all gets a `GeoReference` from `geo_located` and from the geo-location keys a caller put in `attributes`. The row decides which sets are written and in what order (below) |
| camera `0x01fa`, rendering `0x01fb`, shadows `0x0204`, axes `0x01fc` | the typed settings. An undecoded record is written with the value the file held while its owner is as read, else with its constant ("Values carried from a read file", below) |
| line styles `0x0208` | the twelve stock patterns of every file |
| hatch patterns `0x0211`, environments `0x0210`, procedure registry `0x0215`, coordinate reference system `0x0218` | `Model::features`. A row of 2027 writes `0x0211`, `0x0215` and `0x0218` for every model, empty without the feature; no other row writes them |
| materials `0x01f7` | one `0x32c8` per material plus its `materials/<folder>/material.xml` and image entry; a folder as read while the owner's name is as read, else derived from the name (`SKP_FORMAT.md` §16.6), shared images referenced by archive path |
| layers `0x01f8` | one `0x3c8c` per layer with its embedded `Layer_<name>` color material and XML |
| fonts, text and dimension defaults | `Model::fonts`, `text_defaults`, `dimension_defaults` |
| definitions `0x01f9` | one `0x157c` per definition: its entity container, GUID, name, kind, timestamp, behavior; no thumbnail (`0x1585` omitted) |
| the model's entities `0x01f6` | the root run |
| styles `0x0206`, watermarks `0x0203` | `Model::styles` and their `styles/<name>/style.xml`, written from the rendering-option item table (§16.10); watermark images as entries, one for each distinct image, which a second record names by its path alone (`0x232d`). The description is the document's `desc` and the record's `0x6b6e` is empty, as in saves |
| scenes `0x0207` | `Model::scenes` with their saved parts; the selected scene `0x6d62` only when `Model::selected_scene` names one |
| `0x0205` classification, `0x020e`, `0x020c`, the constant records | classification is omitted. A constant record is written with the value the file held while its owner is as read, else with its constant |

An entity container is written from a `GeometryRun`: vertices from the
mesh, edges with their flags and curve membership, faces with loops
rebuilt from the rings (the outer loop counter-clockwise about the
face's stored normal and the holes clockwise; a ring that runs the other
way is turned, as the stream writer turns it; a loop whose uses, as read
from a file of either container, are not those its ring gives is written
with the uses read) and their texture
placements in the attribute set, in list order after the dictionaries.
An edge's placements go in its attribute set the same way, and an edge
that has placements and no dictionary gets a set for them. Then
components, groups, images, guides, section planes, curves, texts and
dimensions, the `0x138e` order list and the `0x13a0` bounding box.

**Option sets.** For a model that carries none as read at the row
written, the sets and their order are the row's (§16.12). A model read
from a file and written at that file's own build holds the sets the
file held, in the file's order, while their content is as read. Every
desktop row written for a release, 2021 to 2025, holds five:
`UnitsOptions`, `PageOptions`, `SlideshowOptions`, `NamedOptions` and an
empty `PrintOptions`. The 2027 row holds `NamedOptions`, `PageOptions`,
`PrintOptions`, `SlideshowOptions`, `UnitsOptions`. A web row, 2026
among them, holds four: `PageOptions`, `NamedOptions`,
`SlideshowOptions`, `UnitsOptions`. The desktop rows of 2026 write the
web row's four for a model that carries none: their saves hold two other
orders, which only a file read keeps. A row with one or two saves
follows them, and a row with none takes the desktop five (a candidate).

**The active style.** A style's document holds the style's own
settings, the active style's included. A model read from a stream file
is the exception: its active style is written with the model's display
settings, which is what SketchUp's conversion of a 2017 file stores
(`corpus/2017/match-photo.skp` and its twin in `corpus/2026`). A model
built in code or read from an archive file can therefore hold an active
style that differs from the display settings; seven committed saves
hold that state with no current-settings record.

**Style documents.** At 2026 and 2027 every style document holds items
7015 and 7016: the style's own values, or the display settings' section
fill and fill color for a document that has none (a candidate for a
style that is not the active one). At 2027 the current-settings document
also takes item 7020 from the display settings' default section fill
style and item 7019 from their section hatch, and every named style's
document holds 7020 = 0. Without a hatch, item 7019 is the default
block in black in every document, whatever the fill color. The rows of
2026 write neither 7019 nor 7020. A style without a watermark holds
`<n0:wmlist count="0"/>` at every row; at a web row that is a candidate,
since the web app adds its own watermark to every save. A carried item
8101 or 8104 is written at every row of 2024 and later. A stream
release has no form for the value type of item 8104, and a write to
one leaves it out with a note naming the style.

**Display settings.** At 2027 every display-settings record, the
model's and each scene's, holds the section hatch `0x7388` and the
default fill style `0x738c`. Without a hatch `0x7388` holds default
values with the record's own fill color. With one, the hatch's color
field is the section fill color: the two are one setting in every
save, so `section_fill_color` wins and a hatch that named another
color adds a note.

**Entry order.** `matched_photos/` follows `materials/` and
`environments/` follows `styles/`, as saves place them (§16.1). Inside
a material's folder the images come first, then `material.xml`, then
the preview; inside an environment's, the image, `environment.xml`, the
preview.

Material XML is written with the observed element set and attribute
order; the `<mat:pbrMR>` block takes the values identical across all 323
materials of the 2026 corpus, or the material's `PbrMaterial` in
`Model::features`. Both documents follow the build: `material.xml` has
`workflow` and an image's `file_name` from 2023, `pbrPromoState` and the
`pbrMR` block on every material from 2025 and `roughness_texture_invert`
from 2026; `style.xml` holds the 52 items of 2021 and 2022, item 4007
from 2023 and the items 8100 to 8104 from 2024 as the row's saves hold
them (§16.27). A material's attribute dictionaries are written into its
`material.xml`, where saves hold them, and not into `model.dat`
(§16.6). Thumbnails are not required for reading. The writer
writes `meta/model_thumbnail.png` and `meta/preview_thumbnail.png` at
every row: the model's own previews where it carries them, else a small
valid PNG (a PNG encoder is a CRC-32 and stored DEFLATE, both already
here) so `meta/meta.dat` references entries that exist. A preview that
is a JPEG is kept at 2025, the one release whose saves hold one, and
replaced by the placeholder elsewhere, with a note. A material's or a
layer's preview is written only when the model carries one from a read
file (below): the writer renders none. Whether SketchUp accepts a file without definition and scene
thumbnails or without the classification entry is verified in
acceptance, not assumed.

### What `Model` must carry for the round trip

The model-level guarantee is checked with the equivalence harness of
`tests/read_archive.rs` (geometry by content, scene, appearance, UVs,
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
  path, so shared images stay shared. The 2021+ writer writes a GIF as
  it writes a JPEG: type 1 in the image record, quality 70 where none
  was read, and an entry whose name ends in `.jpg` whatever the texture
  name: a `.gif` or `.jpeg` extension is replaced, and `.jpg` is added
  to any other name that does not end in it. The web app's download
  stores GIF bytes that way (`SKP_FORMAT.md` §8.2). A stream file
  written from the same model holds the GIF as subtype 5.
- **Texts/dimensions**: each carries its owning definition (`def_index`)
  and its anchor the instance path to an entity inside a group
  (`Anchor::path`, read on 2026 files, derived from the placement tree
  when a stream-container model has none); the candidates (`0x55f7`, `0x5bd1`) are
  written at their observed values.
- **Vertices** keep their persistent ids (`Mesh::vertex_pids`), which
  anchors name, and their attribute dictionaries (`Owner::Vertex`), which
  extensions that anchor data to a point on a surface write.

Anything `Model` still does not expose (the undecoded bits of §16.16)
is exactly what the document layer preserves; it is dropped only on
the model-level path, and that is documented as such.

### Post-2017 features

`Model::features` (`SDK.md`) carries what only the 2026 container
holds: hatch patterns, layer folders and line styles, physically
based materials, environments, the coordinate reference system, snaps,
procedures and the newer page settings (`SKP_FORMAT.md` §16.17 to
§16.26). `ArchiveDocument::from_model` writes them, and `Document::model()`
reads them back to an equal `Features`, for every file of `corpus/2027`
(`tests/post2017_*.rs`).

- **Nothing without a use, except what the build always writes.** A
  model whose features are empty writes no `hatchpatterns/` or
  `environments/` entry, no `0x32cf`, `0x3c91`, `0x4460`, `0x1969`,
  `0x139d` or `0x1588` record, and the constant `pbrMR` block in every
  material document. A row of 2027 still writes the five records every
  2027 save holds: the sections `0x0211`, `0x0215` and `0x0218`, empty,
  and `0x7388` and `0x738c` at their defaults in every display-settings
  record. A file written with only those reads back with no feature in
  use. Every other row writes none of the five. The reader returns empty `Features` for every
  stream-container file and for every 2026 file that uses none, and the
  JSON document of such a model has none of the features' keys.
- **References are indices, checked first.** Every reference in
  `Features` is an index into a list of the model (a hatch pattern, a
  material, a layer, a page, a definition, an environment, a folder) and
  `Model::write` refuses a model in which one is out of range, before it
  writes anything: a hatch pattern, material, instance, layer, line
  style (past the twelve stock styles), page, definition or environment
  that does not exist; a layer folder naming a layer that does not exist
  or nested more than 64 deep; a texture or image path that leaves its
  folder (`..`, a leading `/`, a backslash); an attribute name that is
  not an XML name, that repeats in one attribute list, or that repeats
  one the writer writes itself (`xmlns` among them); a physically based
  slot path or an environment image path given as a whole entry name
  that points into another folder, or that names `material.xml` (a slot
  may name another material's folder when it holds the image to put
  there, which must be the member's own where that is a texture or a
  material's preview); an
  image path or an environment name XML cannot carry; two entries whose names differ by case
  alone; a coordinate reference system holding a record of its
  own tags out of place; two sets of properties for one material, page or
  procedure; a page that does not save its environment property but names
  an environment or sets its flags; a page that hides layer folders
  without saving its hidden layers; a non-finite page time; a snap or a
  procedure naming a definition that has no map index; definitions that
  place each other through a procedure's result. The message names the
  reference.
- **Ids.** Hatch patterns take the first free ids, before the materials,
  as SketchUp allocates them; environments and layer folders are numbered
  after the highest id as the other records are, and a snap keeps its
  persistent id.
- **Archive entries.** A pattern's definition and preview go in
  `hatchpatterns/<name>/` and `<name>_1/`, an environment's settings,
  image and preview in `environments/<name>/`, a physically based
  material's maps beside its `material.xml`; pattern and environment folder
  names replace the characters a material's does (`SKP_FORMAT.md` §16.6)
  and are de-duplicated with a number. Images are written
  as held. A pattern or environment that holds no preview gets no preview
  entry and no preview record (SketchUp's own files always have one; the
  list item reads without it). The XML documents are written in the order
  and with the attribute formats of SketchUp's own: for the files of
  `corpus/2027` the hatch pattern, environment and material documents
  equal the entries read, character for character.
- **Flags.** A hatch pattern's definition is written with flags `0x0006`,
  not SketchUp's `0x0002`: the encoder reproduces levels 0 and 1 only,
  and every level is valid DEFLATE. `environment.xml` is `0x0000`, as in
  SketchUp's files. An entry read with `0x0002` is carried as read.
- **By release.** Saves hold the current-settings style record, its
  modified flag and layer line styles from 2021, layer folders and the
  newer page settings from 2022, physically based materials from 2025,
  and every other feature from 2027. A write to an earlier release
  leaves the feature out with a note per kind. At 2025 a physically
  based material is written without `roughness_texture_invert`, its
  occlusion texture and the attributes the reader does not type, with a
  note counting the materials. At 2026 it is written without its
  occlusion texture alone, with a note of its own. A material whose block is at the defaults
  apart from `pbrPromoState` takes no note.
- **The stream container.** `StreamDocument::from_model` writes none of
  `features`: the stream container has no place for them. Each kind that
  the model holds adds a note (`hatch patterns are not stored by release
  2017; 2 written without them`), as does a section plane's name and
  symbol before 2018 (`section plane names are not stored by release 2017;
  …`). Of the post-2017 layouts only the section plane's name and symbol
  (from 2018), the dash patterns and a layer's line style (from 2019) and
  the layer folders of 2020 exist in the stream container (`SKP_FORMAT.md` §14.5).

### Values carried from a read file

A file holds values the public model has no field for. A model read
from a file carries them in a hidden field, `RawModel::carried`,
which is in no comparison or C structure, and which no stable
call returns; the JSON document holds it as its opaque `carried`
section. One rule governs every
value: the reader stores it beside the position and name of the thing
that owns it and a fingerprint of that owner's fields, and the writer
uses it only while an owner with the same name is at that position and
its fingerprint is unchanged. Otherwise the writer writes the row's
default, and a row or a container that has no place for a value leaves
it out. A face's plane is the exception to the key: its fingerprint
alone finds it.

A constant is carried under the same rule with a wider owner for
entities. The value of a scene, a material, a layer, a style or a
definition belongs to that thing. A watermark's value belongs to the
style that lists it; when that style is removed, it passes to the next
style that lists the watermark, or to the current view. Two watermark
records with the same name and image are written to a 2021+ file as one, so where their
values differ, neither is kept: the constant is written and the values
are reported. The value of an entity belongs to every entity of its kind
in the same group or component, because most kinds have no name and no
fingerprint of their own: it is written as read while that whole list is
unchanged, and dropped when any entity of the kind is added, removed or
edited there. It is counted while the list still holds an entity; when
the last one is removed, the value goes with it.

A value kept for one entity of a list follows that entity through
`move_instance` and `move_image`. While the entity is in another
container the value is not written, and the write counts it in
`CarriedValueReplaced`. Moved back, it is written again only when the
list is as read, the entity's place included. A move appends to the end
of a list, so only an entity that was last in its list returns to its
place.

Three constants of a stream file have an owner of their own. An image's
subtype belongs to what holds the image, and for a material to the image
alone: another edit of the material keeps it. The tail count of releases
2018 to 2020 belongs to the section planes of the model and of every
definition: their number and the name and symbol of each, in order. Once
they changed, the count written is one plus their number, not the larger
of that and the count read, with the note. A null view photo belongs to
the name and the photo of the selected scene.

A value that is not written as read is counted, while its owner is still
in the model. Each write gives one note per family of values, of kind
`CarriedValueReplaced` with the `CarriedFamily` and the summed count: "2
display records of the file read are not in the written file as read:
their owners changed, or the target has no place for them". Four cases
give no count: the value written in its place is equal to the one read,
the value is the one the writer gives an owner that carries nothing, the
value is a definition's own layer record at an archive write, or the
owner is no longer in the model: a value goes with a removed scene,
material, layer, style or definition, and with the last entity of its
kind in a group or component. That record is
content SketchUp does not use and its own conversion drops (2,589 of
them are carried, from 30 files of the corpus); a stream write puts it
back byte for byte.

Both readers fill the field. A stream file gives the face planes, the
entity order, a scene's thumbnail flag, a material's stored transparency
and a layer color's stored values, which the archive writer uses too,
and the stream-only values of the table's last rows. A model built in
code carries nothing.

The calls of `Model` keep each value with its owner. A value is keyed
by its owner's position, and adding, removing or moving an entity
changes positions, so each such call moves the keys with the owners:
removing one material leaves every other material its preview, and a
moved instance keeps the stored blocks of its dictionaries. A setter
given the value its getter returns changes nothing, so it costs no
carried value. A removed owner's values go with it. Three cases follow
from the fingerprints. A material's preview shows its hatch pattern,
so changing or removing the pattern drops the preview. The current
settings' text and old colors belong to the active style, and removing
that style drops both. `set_attributes` keeps the stored block of a
dictionary given back unchanged in its place and drops the blocks past
the new number of dictionaries.

| value | owner whose state it follows | written when not carried |
|---|---|---|
| the camera byte `0x34ce` | the camera, of the view, a scene or a definition | 0 |
| the paint-tool flag `0x7382` | the display settings, of the view or a scene | 0 |
| the meta strings `0x006a`, `0x006b`, `0x006c`, `0x006e` | the model | empty |
| option-set names, order, f32 and text pairs | `attributes`, `units` and `animation` | the row's sets |
| the line-style color `0x407b` | the model | `00000000` at 2021 to 2025, `000000ff` at 2026 and 2027 (candidates by majority) |
| a material's preview and a layer's | every field of the material, its physically based properties and the content of its hatch pattern | none |
| a material's `AttributeDictionaries` block, as text | all of the material's dictionaries | generated from the model |
| a material's unused `trans` and its image's entry name | the material | 1; the texture name |
| the `file_name` of a material's image, where it is not the one of the texture name | the material's image and texture name | the texture name |
| a material's mark `0x32ca`, where it is not the one derived | the material | 1 for a layer's color material and for one a placed image has, else 0 |
| a model or definition without `0x139e`, a definition without `0x1585`, a dimension without `0x59da` | the model's or the definition's content; the definition; the dimension | the row's record. Kept at the file's own build row alone |
| a watermark image's `file_name` and `id` | the watermark and its image | the entry's name; a free place number in the list (a candidate) |
| the type of a style color item (4 or 5) | the style document | 4 |
| a style's and the current settings' `0x6b6e` text | the description | empty |
| the stored current-settings document | the display settings and the section hatch | generated |
| the stored bytes of a dictionary's nested block `0x36b0` | the owner, that dictionary and its children | generated from `Dictionary::children` |
| a face's plane `0x0dad` | the face's persistent id, vertices and normal | the offset midway between the face's vertices |
| a scene's thumbnail flag: `0x7157`, or the first thumbnail byte of a stream scene | the scene's name and its thumbnail, or that it has none | 1. A stream scene with a thumbnail is written with 1; another flag it held is counted as an undecoded field |
| the display records `0x7384` and `0x7387` | the view's display settings and the active style's items 8101 and 8104 | nothing; they are written at the file's own row alone |
| the display records whose values the current-settings document overrides | the view's display settings | the settings' values |
| the GUID `0x6b6d` of the current-settings record | the active style and the record | the active style's |
| the folder `0x32cc` of a material and of a layer color material | the owner's name | derived from the name (`SKP_FORMAT.md` §16.6) |
| a material's stored transparency and flag | the material's name, colors and opacity | derived from the opacity |
| a layer color's opacity, flag and promo state | the layer's name and color | opacity 0 for `Layer0` and 0.5 for any other layer, flag clear; the promo state where the row holds the attribute |
| the `AttributeDictionaries` block of a layer color's material, as text (it has no public owner) | the layer | none |
| the background byte of a stream file's watermark record | the watermark and the style or view that lists it | 1 before the model in the list, 0 after it |
| the order of a container's entities (`0x138e`; the `entities` list of a stream file) | the entities, by their places in the model's lists | edges, faces, instances, then the annotations; an entity the list does not name follows in that order |
| a curve's first and last edge `0x4a3b`, `0x4a3c` | the curve, while both edges are its members: as read while the curve has the members read; after an edit of them, while the pair can be its ends (the first an edge the getter can start from; two different edges, at the two chain ends or, on a closed curve, neighbors) | derived |
| a full circle's end angle equal to its start, bit for bit (-0.0 beside 0.0 stays), and an arc's stored plane offset | the arc | 2π; the computed offset |
| a container's flags and box, a face's flag bit `0x40`, a text's `0x55fe`, a text without `0x55ff` | the container's content; the face; the text | worked out again; the bit clear, and a bit read written at every row whose saves may hold one (the rows of 2027 and the desktop rows of 2026 but `{26.2.243}`); the writer's `0x55fe`; `0x55ff` present at every row but the file's own |
| meta `0x70` and `0x77`, the dimension word `0x5fc5`, a procedure without `0x7ec6`, a style without `0x6b70`, a watermark without `0x2eee` and `0x2eef`, the entry name of a definition thumbnail | the model; the dimension defaults; the procedure; the style; the watermark; the definition's name and image | the row's value or record. Kept at the file's own build row alone |
| the items a style document holds or lacks against its row, `fittingType`, `stretchType` and item 5001 included | the style | the row's items. Kept at the file's own build row alone; an edited style takes the row's, with a `StyleSettings` note |
| the `0xcd` of each save-history entry of a file of a desktop build | the entry, written at that build | the value the row gives the entry (`SKP_FORMAT.md` §16.27) |
| a model thumbnail or preview that is a JPEG | the image itself | the image, at the rows of 2025 and at any row of the release read; elsewhere a flat placeholder, with a `JpegPreview` note |
| stream files: a definition's own layer list and the 43 bytes after its timestamp, a guide line's four tail bytes, a loop's convexity byte, a saved style's items, the option sets, an empty attribute container of releases 4 to 6 | the definition; the guide line; the face and the loop's place; the style; the model's options; the owner | the writer's encoding of the model (`stream_defaults.rs`). The reader keeps a field only where the file differs from that |
| stream files: the definitions that a definition's own space lists | the definition; those listed are followed | an empty list, counted as an undecoded field. It is also left out where it names a definition that holds the lister |
| stream files: the 8-bit form of every string (`SKP_FORMAT.md` §2) | the file, at the release read | UTF-16. A character past `U+00FF` gives the whole file the UTF-16 form, counted as an undecoded field |
| stream files: the material that the drawing base of a definition's space names | the definition, and the material, which it follows | null, counted as an undecoded field |
| stream files: the quality of a JPEG that a material shares with the one that holds it | the material | the quality of the image it is written with; 70 without one. An archive-container file stores it for the material |
| 2021+ files: an attribute record whose set is empty (`0x05dd` > `0x36b1`), at any row of the container | the owner, while it has no dictionary | no record |
| stream files: which record a watermark was read from and its persistent id, 0 included, where several records have its name and image, and which of two equal records the current view's own list names | the watermark: the id follows its name and image, the record all it holds | one record for the watermarks that are equal; the first id of the name and image, for one record |
| stream files: which of several equal image records a material or a watermark holds | the material's name and its image; the watermark | one record for all that is equal |
| a loop's edge uses, in either container, where the edges or the direction bytes are not those its vertices give | the face, whatever else of it changes; the loop's vertices and its own edges, each by its persistent id and its ends | the uses the vertices give. For a loop that does not close there are none: its face is left out |
| stream files: an edge without ends, which the model does not list | the container's content; the edge's place in the stored list | nothing: the edge is left out |
| stream files: the edges of a container that no entity list names | the container's content and its edges | the edges are listed with the others |
| stream files: a camera's up vector that leans more than 1e-3 into its line of sight | the camera: eye, target and up | the vector squared to the line of sight |
| stream files of 2018 to 2020: a scene's saved word, where it is not the one derived | the scene's `saved` and `stream_flags` | the derived word (`SKP_FORMAT.md` §10.10) |
| stream files: the name, GUID and strokes of the current-settings record, where they are not the active style's | the active style and the record | the active style's |
| stream files: a definition's persistent id that another object holds too | the definition | none: the other holder keeps the id |
| stream files: which plane of a list is active, where that plane has persistent id 0 | the container (the model or the definition) and its section planes: their number, their order and each one's own values, not their ids | no active plane |
| stream files: the 179-byte display block and the class inventory of the early build of release 7 | the view's display settings | release 7's block of 187 bytes |
| records and archive entries the catalogue does not hold | none: they belong to the file | left out |
| a record, an XML value or a stream field the writers write as a constant (`UNDECODED.md`, rows marked "constant") | The owner of a scene's, material's, layer's, style's or definition's value is that thing; the owner of an entity's value is every entity of its kind in the same group or component. The value the file held is written while its owner is as read and the target is the container it was read from | the constant, with a `CarriedValueReplaced(Constant)` note that counts the values |

Some of these have conditions of their own.

- **Option sets, 2021+.** At the file's own build the sets written are
  those read, present or absent as the file had them and in its order,
  while what they hold is unchanged. This keeps the empty
  `PrintOptions` and the orders of the desktop builds of 2026, which no
  row writes. At any other row the row decides which sets exist: a
  five-set row adds an empty `PrintOptions` to a source that held four,
  and a four-set row leaves a carried `PrintOptions` out, with a note
  when it held pairs. There the order read is kept only when the source
  was saved on the row's line, desktop or web, with exactly the row's
  set names. A model whose units are engineering (format 2) writes
  `UnitsOptions` with format 0 and unit 1, as the conversion does.
- **Option sets, stream.** A stream file's sets are carried whole: each
  set's name, its place and its pairs, `NamedOptions` and `AxisOptions`
  pairs included, an empty set as an empty set, and an empty list as
  no set at all. They are written back while the model's options are
  as read and the target is the release the file was read from. A
  write to another stream release holds the sets the writer gives that
  release, and a write to the 2021+ container the row's; either adds
  one `CarriedValueReplaced(OptionSet)` note. The stream note counts
  sets, not pairs: one for a file whose `NamedOptions` held eight
  `Print.*` pairs. The pairs are not moved into the `NamedOptions` of
  another release or container. An edit of `units` or `animation`, or
  `set_attributes` on the model, drops the carried sets. `Model::units`
  of a stream file is read from `UnitsOptions` alone, whatever
  `NamedOptions` repeats.
- **Previews.** Skpwright renders no image. Every thumbnail and preview
  in a written file is an image the model holds, read from the file or
  set by the caller, and a stored one is kept while the image itself is
  as read. An edit of the geometry therefore leaves the stored preview
  in place: the written file shows the model as it looked when SketchUp
  last saved it. A model without a thumbnail or a preview gets a flat
  placeholder. A JPEG model thumbnail
  or preview is written at the rows of 2025, whose confirmed saves hold
  one, and at any row of the release the file was read from while it is
  the image read; elsewhere the placeholder is written with a note. A
  material's preview is written at rows of 2024 and later, a layer's
  only at the rows whose saves hold one. The fingerprint is checked a
  second time after the row has dropped what it does not hold: a
  material that lost a physically based property or its hatch there
  loses its preview too. A material with an image named `thumbnail.jpg`
  gets none.
- **Geometry the model does not hold as stored.** Two stream values
  are tied to a container's edges, so an edit of any edge there drops
  them: the edges without ends and the set of edges no list names. The
  container's fingerprint covers the geometry of what it places, so an
  edit inside a placed definition also drops
  the edges without ends and the unlisted set of every container that
  places it. A dropped value is counted under
  `CarriedValueReplaced(UndecodedField)`, once for a container's
  unlisted set and not per edge, and a write to the 2021+ container
  counts both. Faces with the same vertices and plane are told apart by
  their order in the model; after one of them is removed the later ones
  can take each other's carried values. The uses of their loops are not
  among those.
- **A loop's stored uses, both containers.** They stay with their face
  and are written while the loop runs over the vertices read and each
  edge they name has the persistent id and the ends read. An edit of
  another edge, or of another loop of the face, leaves them. When the
  loop itself changed, a loop that closes is written with the uses its
  vertices give. One that does not close has no such uses: the write
  leaves its face out, as `Model::remove_face` would, and keeps the
  edges. The model is not changed. Either way the face is counted once
  under `CarriedValueReplaced(UndecodedField)`, as is a face that was
  removed. Reversing a face changes its loops, so a reversed face with
  a loop that does not close is left out, with that note. A loop built
  in code that does not close is refused.
- **The current style, stream.** The name, GUID and strokes read are
  written while the active style and the record are as read. An edit of
  the active style's name or strokes reaches the record. Written to the
  2021+ container they are counted once under
  `CarriedValueReplaced(WorkingStyle)`. No note counts a dropped
  definition id or active-plane place.
- **A camera's up vector.** Both writers store the up vector squared
  against the view direction: the part of it along that direction is
  taken out and the rest brought to unit length. The view is the same
  before and after, because only the part of up perpendicular to the
  direction sets the camera's roll. No note is raised for it. A lean of
  1e-3 or less, in the dot product of the two unit vectors, is written
  as held. A camera read from a stream file keeps its stored bits,
  whatever the lean, while its eye, target and up are unchanged. An up
  vector that is not finite is replaced, with a `CameraUpVector` note.
- **The active section plane, stream.** Which plane is active, where
  that plane has persistent id 0, belongs to its container: the model
  or one definition. It is written while that container's section-plane
  list is as read, which means the same number of planes in the same
  order, each with the values it was read with. A plane's persistent
  id is left out of the comparison, so an id given when a scene saves
  the plane does not drop it. A plane added, removed, reordered or
  changed in that container does. An edit of the container's geometry
  or of another container does not, and neither does removing or
  reordering other definitions. A new definition, or a copy of one that
  was read, carries nothing.
- **Material dictionaries.** After an edit the block is generated from
  the model. Entries of a type the reader does not map are then lost,
  with a note counting them. A `material.xml` that is not UTF-8 is
  diagnosed and its block is not carried. The fingerprint covers the
  children of every dictionary, and an element the reader ignores
  inside an `AttributeDictionary` counts as an entry it does not map.
- **Nested blocks.** The stored bytes go back while the fingerprint
  holds, so an unedited rewrite is byte for byte. After an edit of the
  dictionary or a child, a move or a rename of the owner, the block is
  generated from the children the model holds, in the form of
  `SKP_FORMAT.md` §16.8, and a dictionary without children gets the
  empty `0x36b0`. Records the model does not read inside a block are in
  the stored bytes alone: a generated block and a stream-container file
  lose them, with one note counting the dictionaries. The carry is keyed
  by position, so the count includes a dictionary that was removed. A
  block read past the depth limit and left unedited is written back
  whole; once edited it holds the 16 levels the model has. Every write
  of a model whose read cut dictionaries at the limit, to either
  container, adds one note with the number of owners cut. The note does
  not tell which blocks went back whole, so it also appears on a write
  that lost nothing.
- **Watermark images.** A watermark keeps its `file_name` and `id` when
  another watermark of its list is added or removed. Watermarks that
  change order lose them: after a swap, or a move of one past the
  others, every watermark the move crossed is written with the
  defaults.
- **Watermarks without an image.** A watermark whose image the model does
  not hold is left out of a file of either container, with a
  `WatermarkWithoutImage` note for each list it is in.
- **Face planes.** SketchUp's own conversion of a stream file keeps a
  plane as the file stored it: 317 of the 318 planes of
  `corpus/2026/house.skp` are in `corpus/2017/house.skp` bit for bit. So
  the writer keeps them. A plane is found by the
  face's persistent id, its normal and the coordinates of its loops, and
  not by the face's place in its list: removing a face leaves the planes
  of the others. A face that is built in code, or whose vertices or
  normal changed, has no carried plane.
- **Records and entries the reader does not know.** A catalogue
  (`archive_catalogue.rs`) lists every (parent, tag) pair of `model.dat`
  and `meta/meta.dat` and every entry-name pattern that a committed file
  holds or the writer writes. Three kinds of content outside it are
  carried: a child of `0x01f4`, or of a settings section directly under
  it (the camera, rendering options, axes, option sets, shadow info and
  the model's behavior); a child of the top record `0x0064` of
  `meta.dat`; and an archive entry whose name matches no pattern. A
  carried record is written after every known child of its parent and a
  carried entry last before `model.dat`, each in the order read. They go
  back at the file's own row and at a row of a higher model revision.
  Any other row and every stream release leaves them out, and so does a
  write in which a persistent id read from the file has a new value,
  since a record might name it. The web app opens a file with such
  content and its download holds none of it (`SKP_FORMAT.md` §17.7). An
  unknown record anywhere else is not carried: it is one
  `Diagnostic::Skipped`, and so is an entry in a known folder that
  nothing in the file names.

Dictionary values of the time, eight-byte, vector and direction types
(`0x38ac`, `0x38af`, `0x38b4`, `0x38b5`; `SKP_FORMAT.md` §16.8) are
model content, not carried values: `Value::Time`, `Bytes8`, `Vector` and
`Direction`, read from and written to both containers. Three losses
remain, each with a note counting the values. A 32-bit float
(`Value::Float`, stream type `0x05`) has no known record in the 2026
container and is left out of one. A transform (`Value::Transform`,
stream type `0x14`) has none either, and no stream file before release
8 is known to hold one: it is left out of a 2026-container file and of
a stream file below release 8, and written to a stream file from
release 8. A material's dictionaries live in `material.xml`, where only
the integer, double, bool, text and array codes are known, so a value
of any other type on a material is left out of a 2026-container file.
In an array, the value left out goes alone and the other elements stay.
A value of a type the reader does not know reads as `Nil`, with
`Diagnostic::UnreadValue`, and is written as an empty value.

Nested dictionaries are model content: `Dictionary::children`, filled
by both readers and written by both writers at every level.

| read from | written to | nested dictionaries |
|---|---|---|
| 2026 container | 2026 container | the stored block while the dictionary, its children and its owner are as read; otherwise a block generated from `children` |
| 2026 container | stream container | a `CAttributeContainer` of `CAttributeNamed` on each dictionary that has children (`SKP_FORMAT.md` §10.5) |
| stream container | 2026 container | generated blocks; a material's as nested elements in its `material.xml` |
| stream container | stream container | as read, level for level |

A stream writer gives a nested dictionary and its container no
persistent id, zero in the 4 bytes and the dictionary's flag as the
trailing u32, and stores the objects inline in the order real files
use: `corpus/2017/attr-nested.skp`, rebuilt from its model at release
2017, holds the nested records of the original. Each level gets what a
top-level dictionary gets: the array depth limit, the empty-key rule
and the loss counts.

Three things are left out, each with a note. Dictionaries nested more
than 16 levels below the owner's own are counted in one note per write.
A writer cuts such a model before it copies or walks a dictionary, so
the stack a write needs does not grow with the nesting depth.
A stream release without attribute dictionaries leaves out all of them,
and its count includes the children. A material's dictionaries go to
`material.xml` at every level, which holds no flag: a non-zero
`Dictionary::flag` there, on a dictionary or a child, is counted in a
note. The nested XML form is witnessed for a 2027 save alone
(`SKP_FORMAT.md` §16.6) and is written at every row from 2021. A
dictionary read from a material's `model.dat` record stays in the
record unless it is moved, with its children in a block.

Style descriptions and material dictionaries are model content too: a
stream-container write of an archive-read model holds them.

### What a 2026-container file written from a model leaves behind

A lossless rewrite (`Document`) keeps everything below. A file written
from a `Model` does not.

**Not carried by a `Model`.** Written at the default, or left out:

| what | written as |
|---|---|
| a constant that names another object or follows from a value the model holds, but for those kept (`UNDECODED.md`), the type and the texture flag of a layer's textured material, a string that is not valid UTF-16, the differing values of two watermark records written as one | the value the writer derives. A file with another value reads with a `Skipped` diagnostic and the write counts it in `UnreadRecords` |
| an option set other than the five the rows hold | left out |
| images attached to a style beyond its strokes and watermarks | left out |
| a scene thumbnail that is not a PNG | left out |
| a layer's line style beyond the twelve stock ones | the default line style, with a note naming the layer |
| a model preview that is a JPEG, at any release but 2025 | the placeholder PNG, with a note |
| a sketchy style's items 6000 to 6004, 7006 and 7007, which one build of 2021 holds, at release 2021 | left out, with a note |
| a file of two archives end to end (the reader reads the last) | that one archive |

**Held by a `Model`, with no place in the container.**

| what | written as |
|---|---|
| a definition's point (`DefinitionRef::point`), which a stream file stores | left out |
| a named style's default section fill style, on | off, with a note |

**Where a written file differs from a save of its release.**

- At 2021 to 2025, `0x006f` is empty. Most saves hold the saved file's
  path, and some hold nothing.
- At 2025, both thumbnails are written. Of the seven confirmed
  `{25.0.634}` saves, all outside the corpus, five hold one thumbnail.
- At 2021 to 2025, `matched_photos/` follows the materials, the order
  of the 2026 and 2027 saves; no save of those releases with the folder
  has been seen.
- At 2026, a physically based material is written without its
  occlusion texture, with a note counting the materials. No save of
  2021 to 2026 in the corpus holds one, and a model with one is written
  by content as `{27.0.267}`.

## The stream container

One MFC `CArchive` stream with a single store map (`SKP_FORMAT.md` §3):
classes are declared where an object of them is first written, every
object takes the next slot, and every reference is a slot number. A
region of such a file cannot be copied into another file, because the
slots its references name belong to the file it came from. Writing a
stream-container file therefore means writing every object of it through
one writer that assigns the map — which in turn means knowing every byte of the
format, not only the model section the reader walks.

### The whole-file grammar

`SKP_FORMAT.md` §4 lists the file from the header to its last byte as
records, as release 2017 writes it; §14 derives every other release from
that layout as delta rules. The implementation holds the grammar once,
parameterized by release:

- **The codec** (`stream_ar.rs`) reads and writes with the same calls. A
  field method takes `&mut` to a value and fills it from the stream or
  emits it, so a record layout is one function and the two directions
  cannot disagree. The codec owns what records share: the slot counter,
  class declaration at first use, back-references, the big-tag escape
  past slot 0x7FFF, string length escalation, the presence-masked
  persistent id.
- **The typed document** (`stream_file.rs`) is every class that occurs as an
  object, and the document-level fields between objects, as structs.
  Decoded fields are typed; fields that are not understood are kept as
  the bytes they hold. A pointer is null, a new object, or a reference
  to an object by identity — a slot only when written.

`File17::read` refuses a class without a layout, a reference that names
no object, a field it cannot frame, and bytes left after the last
record. `File17::write` assigns the store map anew. Reading a file and
writing it back reproduces it byte for byte: every release-2017 corpus file, a
test of every build. Measured once on files that are not part of the
repository (the opt-in run of the same test, `docs/DEVELOPMENT.md`):
320 of 323 further release-2017 files, from one-change SketchUp Make 2017
saves to a 464 MB model of 13.5 million slots. The three that do not
read hold a structure that is not decoded (below), and are refused
rather than misread. `StreamDocument::verify` runs this check on any file.

That identity is what makes the grammar trustworthy as a writer: the
layouts that write an authored file are the ones that reproduce
SketchUp's own files.

### Tier 1: lossless copy and in-place edits

`StreamDocument::open` keeps the bytes and the continuous walk's field
offsets; `write()` returns the bytes unchanged. Same-length edits are
typed setters on fields whose layout is exact: vertex coordinates,
instance transforms, the hidden flag, and a solid material's color and
opacity. Entities are addressed by persistent id; a stream-container file can reuse
an id inside definitions (§10.10), and such an id is refused rather
than resolved to one of its entities. Each setter is verified by writing
the file and reading it back on the continuous walk with zero desync
(`tests/write_stream.rs`), and SketchUp Make 2017 opens an edited file.

### Tier 2: authoring from a `Model`

`StreamDocument::from_model(&model, release)` builds the typed document
from a `Model` (`stream_build.rs`) and writes it, as release 2017 or any
other release the grammar holds. The document is built in stream order,
because an object is written where it is first mentioned:

| object | written | referred back to by |
|---|---|---|
| texture image | inside the first material that uses it | materials and watermarks sharing the image |
| definition | in the model's definition list, after the definitions it places | every instance |
| vertex | inside the first edge that ends on it | later edges |
| curve, arc | inside its first member edge | later member edges |
| edge | as an element of its entity list | the edge uses of faces |
| loop, edge use | inside their face | each other (a use names its loop) |
| font | inside the first text or dimension that uses it | later annotations, the document's defaults and font list |
| style | inside the first scene that names it, else in the style list | later scenes, the style list, the active-style pointer |
| watermark | inside the first style that lists it; equal ones are one object, but for those a stream file held as several records | the current view's list |

Conventions the builder follows, each measured on SketchUp's files:

- A face's outer loop runs counter-clockwise about the plane normal, a
  hole clockwise; a use's direction byte is 0 along its edge and 1
  against it; a loop is flagged convex only when every corner turns the
  same way by a clear margin (§6.3).
- Every definition carries its own copy of the default layer and names
  it as its active layer.
- A definition stores no thumbnail image and the camera of an empty
  view, as every group's definition and some components' do.
- Persistent ids are kept where the model has them and they are free;
  the root header holds the next id after the highest.
- A length read from a file is written as the inches the file stored,
  while the model still holds the value read. Any other length is
  written as the very inches the reader turns into the model's meters:
  the quotient, or the neighboring value when the quotient misses by
  the last bit.

Every field the model does not carry takes the value SketchUp writes in
a default document (`corpus/2017/empty.skp`): the display settings
block, the annotation default blocks, the option sets, the style items.

### What a stream-container file holds, and what is written

The inventory below is the contract of the writer: what a file written
from a `Model` carries, what it leaves behind, and what is not known.

**Written from the model.** Geometry: vertices, edges with their soft,
smooth and hidden flags and layers, faces with holes, front and back
materials, layers and texture placements (for each, both projective
matrices, the pins and flags; at most four pins a side, with a
`TexturePins` note for the rest), the texture
placements of edges, welded curves and arcs with their frames. A face
or an edge holds a list of placements, written in order after its
dictionaries; a release without attribute containers leaves them out
and counts the placements in the `ReleaseLacks(TexturePosition)`
note. Structure:
component, group and image definitions with name, description, source
path, GUID, timestamp, behavior and kind; instances with transform,
name, painted material, layer and hidden flag; placed images. Helpers:
guide lines, guide points, section planes and each list's active one,
the model's and every definition's; 3D polylines. Annotations: leader
and screen texts (a hidden leader too), linear dimensions, with anchors to vertices, edges and faces and
the instance paths leading to them, a path that names no entity
included; radial dimensions on an edge of
their arc or circle; fonts, sized in points or in model units. Appearance: solid and textured materials with image, applied
size, color, opacity and JPEG quality; shared images stored once;
layers with color and visibility. Document: camera (with the 2D pan and zoom of two-point perspective
and the aspect ratio Match Photo holds it to), display settings
(every field of `RenderingOptions`), shadow settings, units, animation,
geo-location, axes, annotation defaults, anti-aliased textures; styles
with their settings and watermarks, the active style, the current
settings and their watermarks (and, for a model read from the 2026
container, the working style's stored document while the display settings
are unedited), a sketchy style's strokes; scenes with
each saved property (camera, style and display settings, shadows,
axes, hidden entities, hidden layers, active section planes) and a
Match Photo scene's photo.

**Carried by a `Model` as well.** Attribute dictionaries of the model,
of its display settings and of every kind of object; the layer, material and visibility of
every drawing element, and whether it casts and receives shadows; a
placement's GUID and whether it is locked; the colorize type; the view direction
a text was placed from; the previews of the document, the definitions
and the scenes; the classification schemas; which scene is selected,
which layer is active and which material is the current paint; the
relationships between entities of a list, the model's own list
included; the time a watermark image was loaded, which keeps two
watermarks that differ in nothing else apart; a stream-container
definition's undecoded point (`Definition::point_m`, which a 2026 file
has no place for); a guide point's undecoded byte; the
2026 top-level `0x020d` (`Model::app_session_count`).

**The view's matched photo** is not held by the model. A stream write
names the photo of the selected scene, or none; a 2021+ write names that
of the last scene that has a photo (`0x0202`, a candidate).

**In the format, read by the grammar, not carried by a `Model`.** A
file written from a model leaves these out or writes the default; a
lossless rewrite of a file (`File17`) keeps them. None changes what
SketchUp shows or what it writes back when it re-saves the file, which
is why the public model has no field for them. Where a row says "as
read", the hidden field carries the value ("Values carried from a read
file"):

| what | written as |
|---|---|
| a transparency the flag does not apply | as read while the material's name, colors and opacity are as read; else the effective transparency |
| an image's GUID | fresh |
| the stored plane offset of a built or edited face | the offset midway between the face's vertices |
| the loop flag SketchUp clears on some loops of curves | as read while the face is as read; else whether the ring is convex |
| a definition's own layer list: the copy of the default layer with its ids, name, color and transparency, a null active layer, an empty list | as read while the definition is as read; else one layer, the model's default layer's, with the transparency 0.5 at releases 2018 to 2020. A list of two or more layers, or a layer with an attribute container or a line style, is not kept: the writer's own is written, with a note |
| the option sets: which exist, their order and the pairs outside the unit, page and slideshow keys | as read at the release read while the options are as read; else the writer's sets for the release |
| a loop's edge uses where the vertices do not give them | as read while the loop and its own edges are as read; else those the vertices give, or no face where the loop read does not close ("Values carried from a read file") |
| an edge without ends, the edges no list names | as read while the container's edges are as read ("Values carried from a read file") |
| a camera's leaning up vector, a scene word of 2018 to 2020, the current style's own name, GUID and strokes, a definition id another object holds, an active plane with id 0 | as read while the owner is as read; else the writer's value |
| the display block of the early build of release 7 (`SKP_FORMAT.md` §14.6) | 179 bytes, with the file's class inventory, while the display settings are as read at release 7; else release 7's 187 |
| the persistent id counter | one past the highest id written |
| a full circle's end angle, equal to its start in some files | as read, bit for bit, while the arc is as read; else 2π |
| the template a document was started from (`doc_name`) | empty |
| the option-set format version | 2, a default document's; 3 with an empty `PrintOptions` at releases 2018 to 2020, as every save of those releases holds |
| the flag set when the current settings differ from the active style | the source's; after an edit of `Model::rendering`, set only where a style setting differs from the active style. An edit of the active style's own scalar settings sets it; an edit of a watermark, a stroke or the section hatch alone does not (for the hatch a candidate, `corpus/2027/g-render-hatch.skp`) |
| a scene with neither a thumbnail nor its flag | the flag as read while the scene's name is as read; else the flag set, no thumbnail |
| whether the paint tool was active at save time (2026 `0x7382`) | not active; as read for a model read from an archive file |
| the order of a list's top-level entities: SketchUp interleaves edges, faces and back-references in the order they were made (`0x138e` in 2026) | the order read; an entity the list read does not name follows as edges, then faces, then instances, images, guides, polylines, sections and annotations |

Every length is written as the inch value its reader turns back into
the very meters, and a vertex as the inches the file stored while they
still give its meters (`Mesh::vertices_in`), so vertices keep their
bits. A camera's eye, target and parallel height, the axes origin, a
pushpin leader's offset, a definition's point, a guide, a guide point,
an anchor, a dimension's offset, an arc's center, axes and radius, a
polyline's points, a font's height, the fog's distances and a snap's
position are read with the inches the file stores and written back as
those until they are edited. A watermark is written with the time its
image was loaded, a 0 the file holds too, and the record of its name and
image in a 2021+ file with the time of the record read; a new image has
the time of writing. A solid material's color
alpha is written as the model holds it; a file of 2021 or later has no
place for one, and a write there notes an alpha the opacity does not
give.

**Releases 2018 to 2020.** The grammar writes the layouts of
`SKP_FORMAT.md` §14.5: a section plane's name and symbol from the model
(a note counts the planes whose names an earlier release cannot hold),
the planes of a model read from a file before 2018 numbered, every style
holding items 4007, 7015 and 7016 (at their unset values where it has no
setting),
the tail count as one plus the number of section planes unless one is
carried, the twelve
built-in dash patterns for 2019 and 2020 (a layer's line-style pointer
written null unless the layer names a style, in which case the object is
written inline at its first user and the list back-references it), the
bytes the three releases add to the display settings at the values a
default document shows (`ff 00 00 00 00`, `01`, `00`), and the 16 bytes
of 2020 as three zero bytes, an empty string, the layer-folder list and
five zero bytes (the 2026 folder flag "hidden on new pages" has no byte
there and is dropped with a note). Class
records declare the version map's schema numbers, not the four that
SketchUp 2027 declares otherwise. Models written as 2018, 2019 and 2020
open in SketchUp 2027 and re-save with matching content.

**In a 2026 file, without a stream-container counterpart.** Dropped when
a 2026 model is written as release 2017: the split of hidden geometry from hidden
objects (one setting in 2017), scene property bits past 64, `Model::features`
(with a note per kind), and the records `SKP_FORMAT.md` §16.16 lists as
undecoded. Area and volume units, section fill and its color, and the
style items a later SketchUp adds are written: a 2017 file holds them
when a later SketchUp saved it, and SketchUp 2017 ignores what it does
not know (§10.8, §16.12). A style item whose 2026 value type has no
2017 form is left out with a note, unless it holds the value every
2026 file gives it.

**Not decoded** (`SKP_FORMAT.md` §15): the undecoded bytes inside
decoded records, which are written at the values of a default
document, and the fields a `Model` carries without knowing their
meaning (a definition's flag and point, a guide point's byte).

**Never observed.** What the format may hold that no file at hand
does, and that is therefore neither read nor written:

- attribute value types other than the eleven of §10.5, image subtypes
  other than those of §8.2, anchor kinds other than those of §10.1;
- whatever SketchUp writes for features the corpus does not exercise.
  A feature is exercised when a corpus file or evidence pair isolates
  it; `corpus/2017/README.md` is the list.

### What SketchUp Make 2017 accepts

Established by opening files in SketchUp Make 2017, saving each again
from SketchUp and comparing the save with the file that was written,
under the reader's equivalence harness (`tests/resave_stream.rs`, opt-in
through `SKPWRIGHT_RESAVE17_PAIRS`). SketchUp's save of one of its own
files reads equivalent to that file (feature-pack, theater-2017), so
the comparison is a sound oracle: a difference is the writer's.

Each choice the writer makes that no SketchUp save does was tried
alone, in a file SketchUp saved with that one choice applied
(`SKPWRIGHT_VARIANTS_DIR=<dir> cargo test -p skpwright --release --features unstable --lib
variants` writes them, with a control). SketchUp opens every one
without a dialog:

- no classification schema (SketchUp's own save of such a file stores
  none either);
- flat placeholder images as the document's two thumbnails;
- no thumbnail image on a component definition;
- scenes that store no thumbnail (flags `01 00`);
- a model and definitions without attribute dictionaries;
- texts and dimensions without a material;
- entity lists that hold every edge before the first face.

One requirement was found. SketchUp takes the start vertex of the first
member edge it reads for an arc's start: a circle whose first member
lies elsewhere is opened with its frame turned to that edge (the same
circle, another x axis). The writer therefore gives the member edges of
an arc the places they hold in the order of their parameter from the
arc's start. Where that order is no directed chain, because the arc's
angles are not those of its edges, and the model's own order is a
chain from the end nearest the arc's start, the model's order is kept.
SketchUp Make 2017 opens an arc whose angles are not those of its
edges and takes the two angles again from the ends of the chain. The
web app dropped the curve in two probes of three (spec §17.5).

A definition that places itself is written as a back-reference to the
definition whose body is still open (spec §7.2). SketchUp Make 2017
crashes on that file, so a checked write refuses the model
("What SketchUp does with invalid content").

Files written from corpus models of both containers — among them
feature-pack, house, house-plus and the theater benchmark converted
from its 2026 file — open, and SketchUp's save of each reads equivalent
to the written file.

A file written as release 3 is the exception. SketchUp Make 2017 opens
it, and its save keeps every edge but not every curve. The curves lost
in the files tried are open curves whose edges run both ways, with the
end vertex of an edge at both free ends of the chain; their edges come
back in no curve. SketchUp does the same to a release 3 file it saved
itself (`corpus/3/attr-nested.skp` keeps 86 of its 88 curves; spec
§14.4), and the writer stores the end pointers that file stores, so no
choice of the writer's would keep them.

## Verification

Every claim above is a test; the corpus is the oracle throughout.

| test | what it proves |
|---|---|
| `deflate.rs` unit tests | each of the 1,224 corpus streams re-encodes to its original bytes (level 1, level 9 and stored; the 2027 corpus included); every stream inflates back with `miniz_oxide` |
| `archive_doc.rs` unit tests | `ArchiveDocument::open(b).write() == b` for every 2026 file, twice: with the original streams, and after invalidating every entry so it re-encodes from decoded content; the tree serializes back to `model.dat` after being fully parsed; a stored (method 0) entry is re-encoded rather than copied |
| `tests/write_archive.rs` | `Model::parse(ArchiveDocument::from_model(&Model::parse(f)).write())` is equivalent to `Model::parse(f)` under the `read_archive.rs` harness, for every 2017 and 2026 corpus file and theater; written files read with zero diagnostics; a model with dangling indices or an unclosed face ring is refused with a message |
| `tests/edit_archive.rs` | one-field edits change only the intended record; the rest of `model.dat` and every other entry are byte-identical |
| `tests/write_stream.rs` | stream container, tier 1: copies are identical; each setter round-trips on the continuous walk with zero desync and converts to 2026 with the edit; an id the file reuses across definitions is refused |
| `stream_file.rs` unit tests | the whole-file grammar: every release-2017 corpus file reads to its last byte and writes back identical through a store map assigned anew; with `SKPWRIGHT_WRITE_MODELS`, every local release-2017 file too, a file with an undecoded structure counted and named |
| `tests/author_stream.rs` | stream container, tier 2: `StreamDocument::from_model` (release 2017) of every 2017 and 2026 corpus model and both theater files reads on the continuous walk with zero desync and no fallback, equivalent to its source under the reader's harness; opt-in, every local model writes, passes the grammar and reads back with the same shape |
| `tests/author_built.rs` | a model built in code, with no ids and no file behind it, writes to both containers and reads back; so does an empty model |
| `tests/post2017_hatch.rs`, `post2017_layers_render.rs`, `post2017_pbr_env.rs`, `post2017_pages_misc.rs` | the files of `corpus/2027`: the authored values read as typed; `ArchiveDocument::open(b).write() == b`; model to file to model gives an equal `Features`; the side files written equal SketchUp's; a model without features writes none of the records below 2027, and at 2027 only the five every save holds; a reference that names nothing is refused; the JSON names the features. A few single-option files that are not in the corpus run when the authoring folder exists |
| `tests/revision_archive.rs` | the model revision (§16.27): 17 for every file of `corpus/2026`, 18 for every SketchUp 2027 file; the `rev-` files read at their stamped revision, a revision above 18 (the corpus file and a synthetic one with an unknown record) as 18 with its diagnostic; `ArchiveTarget::ByContent` picks 17 or 18 by content and keeps a file's own revision; `ArchiveTarget::Revision(R17)` leaves each kind of revision-18 feature out with a note; only 17 and 18 are written; the save history read, carried and recorded |
| `tests/saves_committed.rs` | every committed save of 2021 to 2025: its hash, label, revision and line are the ones its README states; it verifies, repacks and rewrites through the record tree to itself, reads with no unknown record, and converts to a stream release |
| `tests/saves21.rs` (opt-in, `SKPWRIGHT_SAVES21_DIR`) | the 267 saves of `corpus/saves-2021-2025.sha256`: each is present with its hash, reads whole and repacks byte for byte with no unknown record; a rebuild keeps its previews, option sets, meta strings and nested dictionaries. `tests/integrity_word.rs` and `tests/nested_dictionaries.rs` have a part under the same variable |
| `tests/carried_values.rs`, `carried_option_sets.rs`, `carried_style_values.rs`, `carried_memory.rs`, `material_thumbnails.rs`, `nested_dictionaries.rs`, `face_planes.rs` | each carried value is written back while its owner is as read, and the row default after an edit, a rename, a reorder or a removal; a row drops what it does not hold; a face's plane is written bit for bit to both containers |
| `tests/typed_values.rs`, `other_zips.rs`, `xml_characters.rs` | time, eight-byte, vector and direction values read from the 2026 container and written to both; an archive another writer laid out is written back byte for byte, and as a valid archive after an edit; a character XML cannot carry is counted in a note |
| `tests/material_dictionaries.rs`, `style_description.rs`, `modified_flag.rs` | material dictionaries are read from and written to `material.xml`, once; a description is read from `desc` and written there; the modified flag follows an edit of the active style |
| `tests/records_27.rs`, `style_items_27.rs`, `row_values.rs`, `archive_members.rs`, `archive_layout.rs` | what a row writes for a model that carries nothing: the five records of 2027, the style items of 2026 and 2027, option sets, line-style color and meta values per row, the entry order and the entry names |
| `tests/history_numbers.rs`, `integrity_word.rs` | the history numbers of web and desktop rows; the integrity word of every archive file of the corpus and of an edited file with one thumbnail |
| `tests/conformance_self.rs` | the conformance check itself: every committed save of 2021 to 2027 conforms to its own row of the build table |
| `tests/rebuild_years.rs` | each committed save of 2021 to 2025 rebuilt from its model at its own row, and at every row with identical rules: the file conforms, reads back to the content it was written from and keeps its rule values; a file written for each release 2021 to 2027 from the 2017 corpus models conforms; a row drops what it does not hold, with its note |
| `tests/archive_releases.rs` | `Release` for 2021 to 2027: a year names one and a bare number does not, a label of major 21 to 27 names one, `Model::release()` for files of both containers, and no stream layout answers for one |
| `tests/defects_years.rs` | cases the saves of 2021 to 2025 raised: only a material with a set `pbrMR` block is physically based, a by-content write of an old save stays at revision 17, each unit is spelled as saves spell it |
| `tests/mutation_builds.rs` (`--features mutation`) | the mutation matrix over the build table (`DEVELOPMENT.md`): each value of each row made wrong fails the rebuild check of a committed save, or is listed by name with its reason |
| `tests/resave_archive.rs` (opt-in) | SketchUp's re-save of a written file reads equivalent to it, through the same harness |
| `tests/resave_stream.rs` (opt-in) | SketchUp Make 2017's save of a written release-2017 file reads equivalent to it and passes the whole-file grammar |
| acceptance (SketchUp) | release 2017: SketchUp Make 2017 driven locally through the accessibility API, for in-place edits and for written files. 2026: files opened in the SketchUp web app and re-saved; the re-save is compared to the file Skpwright wrote. Releases 2018 to 2020 and the post-2017 features: files written by Skpwright opened and re-saved in SketchUp 2027, whose content matched the written files apart from the thumbnails it regenerates. Releases 2021 to 2025: the committed saves, files written for each release and rebuilds of committed saves at their own row opened in the SketchUp web app with no error; each download matched its upload in content apart from what the app changes on any re-save (§16.28). The current output went through the web app as well: `box.skp` and `house.skp` written for 2026 and 2027, one committed save of each release 2021 to 2025 and `theater-2026.skp` rebuilt at their own rows, files with material and layer previews, an edited file with one thumbnail and one with none, and files with nested dictionaries and watermarks. All opened with no error or integrity warning, and each download matched its control in content. A written 2017 model's download differs from the download of the 2017 file itself in one thing, an empty `SU_DefinitionSet` dictionary the app adds to each definition when it converts a stream file. Three files with nested dictionaries written from `corpus/2017/attr-nested.skp` opened the same way: the model written for 2027, that file written back as 2017, and `corpus/2027/attr-nested.skp` with `a` of each `outer` changed from 1 to 7. Each download holds every level on the model, the face and the material, and the third holds 7 in all three. A written environment is kept in the download; the app showed no environment panel to check it on screen |

Fuzz-shaped hardening carries over from the reader: the document layer
refuses what the reader refuses (unframeable `model.dat`, bad CRCs,
implausible sizes) and never panics on hostile input.

## API surface

The stable API, which `docs/SDK.md` documents in full:

```rust
use skpwright::{Document, Model, Release, WriteEnv, WriteOptions};

// Lossless document, a file of either container
let mut doc = Document::parse(&bytes)?;              // or Document::read(path)
let model = doc.model()?;                            // the same Model as Model::parse
doc.set_material_color("Wall", [200, 30, 30], 1.0)?; // a surgical edit
doc.set_vertex(pid, [x, y, z])?;                     // meters
doc.verify(&bytes)?;                                 // fails after an edit: the bytes differ
let out = doc.to_bytes()?;                           // Vec<u8>

// Authoring: release 2027 unless the options name another
model.write("out.skp", &WriteOptions::default())?;
let options = WriteOptions::new().release(Release::R2017);
let notes = model.write("out-2017.skp", &options)?;  // what the file could not take
let written = model.to_bytes(&WriteOptions::new().release(Release::R2023))?;
let doc = Document::from_model(&model, &options)?;   // the document before its bytes are taken
for note in doc.notes() { /* the same notes */ }

// The save time and seed from the caller instead of the system
let env = WriteEnv::new(unix_time, seed);
let written = model.to_bytes(&WriteOptions::new().release(Release::R2017).env(env))?;
```

With the `unstable` feature, the inner documents and the other two
target forms:

```rust
use skpwright::unstable::{ArchiveDocument, ArchiveTarget, Revision, StreamDocument};

// Archive container, a file of any release 2021 to 2027
let mut ad = ArchiveDocument::open(&bytes)?;
let mut root = ad.tree()?;                           // the record tree of model.dat
ad.set_tree(&root);
let out = ad.write()?;
let raw = model.as_raw();                            // unstable::raw::RawModel
let ad = ArchiveDocument::from_model(raw)?;          // by content
let ad = ArchiveDocument::from_model_for(raw, ArchiveTarget::Revision(Revision::R17))?;
let (bytes, notes) = raw.to_archive(ArchiveTarget::ByContent)?;

// Stream container, a file of any release 3 to 2020
let mut sd = StreamDocument::open(&bytes)?;
sd.set_vertex(pid, [x, y, z])?;                      // same-length edit
sd.verify()?;                                        // the whole-file grammar
let out = sd.write();
let sd = StreamDocument::from_model_with(raw, Release::R2017, env)?;
for note in sd.notes() { /* what the file could not take */ }
```

Authoring reads the system clock for the save time and draws entropy
for GUIDs and the per-file header bytes. `WriteEnv` supplies both
instead: the same model, time and seed write the same bytes, and a
caller without a system clock (WebAssembly in a browser, where the
standard library's clock panics) passes its own. Without one, such a
target writes time 0 and a counter-derived seed.

The CLI has `skpwright convert <in> [<out>]` (a file, or every file
under a directory, written as release 2027 or as the
release `--to` names: 3 to 8 or a year from 2013 to 2027),
`skpwright copy <in>
<out>` (the lossless round trip for either container, re-encoding every
entry or record under `--repack`) and `skpwright verify <file>`
(either container held to everything known of its format, and with
`--records` the file's records as text). The C ABI has
`skpwright_write(model, path)` (2027, the default), `skpwright_write_target(model,
path, name)` and `skpwright_write_release(model, path, release)` (any
release 3 to 8 or 2013 to 2027, by name or by number) and
`skpwright_write_buffer` (the same bytes in memory).

A model built by another program starts from `Model::new()` and is
filled through its calls, which assign persistent ids and keep every
reference valid. A `RawModel` built field by field may leave ids 0,
which the writers assign, and `validate` refuses one whose indices do
not fit together before either writer runs.

## What SketchUp accepts

Established by opening files in the SketchUp web app: single-change
variants of `box.skp`, then whole files Skpwright wrote, each re-saved by
SketchUp and the re-save compared to the written file with the same
equivalence harness the reader tests use (`tests/resave_archive.rs`, opt-in
through `SKPWRIGHT_RESAVE_PAIRS`). SketchUp's re-save of an unmodified
corpus file reads equivalent to that file, so the comparison is a sound
oracle.

- The integrity word is checked by SketchUp 2027 (§16.15): a file with a
  wrong one opens after a "failed file integrity checks" warning.
- `classifications/*.skc`, definition thumbnails and scene thumbnails
  are optional; `meta/meta.dat` and the two `meta/` thumbnails written by
  Skpwright are accepted.
- Ids need only be unique; Skpwright keeps persistent ids and numbers the
  rest after them, or from the free ids below the highest once the next
  would be `u32::MAX`.
- A loop that is as read is written with its uses as read. Any other
  loop is written with uses derived from its ring, which chain: use *k*
  names the edge from ring[k−1] to ring[k]. A face read with a loop that
  does not close is left out once that loop is not as read.
- The model's own container carries no entity id. That SketchUp refuses
  a file whose own container carries one is a candidate, no witness.
- A curve is dropped silently when its first/last edge records do not
  match it. The two records name the ends of the chain: for a plain
  open curve the ends reached from the member stored first, through its
  start vertex and then its end vertex; for a plain closed curve that
  member and the other member at its start vertex; for an arc the edges
  at its start and end angle (spec §6.4). SketchUp's own conversions
  hold that pair. The web app also keeps an open curve whose two ends
  are named the other way round, and writes them back as given.
- An arc is also dropped, its edges kept, when its radius is not the
  length of its x axis, and in two of three probes whose angles were
  not those of the chain's ends, whichever edges its records name (spec
  §17.5). An elliptical or a sheared arc is kept.
- A face's loop wound against its stored normal is opened with the
  normal taken from the loop (one file, a candidate; spec §17.6). Both
  writers turn the loop to agree with the normal unless a file was read
  with it so and the loop is as read, which `validate` reports.
- A style record's `0x6b70` lists the ids of its watermark records; the
  `<name>_1` style document carries the style's own name.
- A texture image is stored under the basename of the texture's name
  (stream-container files keep the path the image was loaded from in the name).

A converted `feature-pack.skp` (a release-2017 file with a distorted texture,
an image, a dynamic component, guides, a section plane, texts, a
dimension and scenes) re-saved by SketchUp reads back equivalent to the
file Skpwright wrote, with the exceptions the reader tests already allow
for SketchUp's own conversion.

The web app also opened, with no error, the committed saves of 2021 to
2025, a file written for each of those releases from `house.skp`, and a
committed save of each rebuilt at its own row. It saves `{27.0.0}` at
revision 18 whatever it opened, so each download was compared with its
upload by content. They match apart from what the app changes when it
re-saves an untouched save too: the snap length, bit `0x200` of a
scene's saved-property flags, and a few settings of single files
(§16.28).

### What SketchUp does with invalid content

A model can hold content SketchUp would not create, and each SketchUp
does something different with it: keeps it, changes it without a word,
or fails to open the file. Spec §17 records what SketchUp Make 2017 and
the web app did with one condition at a time, from probe files whose
hashes and results are in `probes/manifest.json`.

No file that opened showed a dialog. The two SketchUps disagree on
these conditions:

| condition | Make 2017 | web app |
|---|---|---|
| an edge of 1e-3 in or shorter | merges it away | keeps it |
| a face on three collinear points | removes it | keeps it |
| an infinite camera eye | replaces it | keeps it, and draws nothing |
| a texture size of zero or NaN | keeps it | makes it 1 by 1 in |
| two materials of one name | keeps both | renames the second |
| two layers of one name | renames the second | keeps both |
| an arc whose angles are not those of its chain's ends | takes the angles again from the chain | drops the curve in two probes of three |

Both split a face more than about 2e-3 in off its plane, recompute a
normal that leans from its loop, remove an edge of no length, a guide
of zero direction and an instance or guide holding NaN, and rename the
second of two definitions with one name. Both crash on a NaN vertex
and on a definition that places itself.

`Model::validate` reports these conditions for a model, each with one
effect per container. A write through `Model::write`,
`Model::to_bytes` or `Document::from_model` is checked against them:
it fails on a condition the target container's SketchUp does not open,
and adds a note for each kind SketchUp changes.
`WriteOptions::unchecked()` writes without the check (`docs/SDK.md`,
"Check a model against SketchUp" and "Write a model"). The writers
themselves refuse none of these conditions: a refusal in a writer
stands only on something no file can encode.

Each effect was seen at one release of its container, 2017 and the
latest, and is applied to the container's other releases by
extrapolation.

## Phases

1. **zlib-exact DEFLATE and the ZIP writer** — corpus re-pack identity. Done.
2. **Lossless `Document`** — tree, entries, `open`/`write`/`model`, the
   round-trip tests, `skpwright copy`. Done.
3. **Authoring** — `ArchiveDocument::from_model`, XML and PNG writers, the
   `Model` additions, `skpwright convert`, the equivalence tests over the
   whole corpus, SketchUp acceptance of a set of written files. Done.
4. **Surgical edits** — typed setters over the tree with the
   one-field-changes-one-record tests. Done.
5. **Stream container, tier 1** — `StreamDocument` copy and setters. Done.
6. **Stream container, tier 2** — the whole-file grammar with its byte-identical
   round trip, authoring from a `Model`, `skpwright convert`, acceptance
   by SketchUp Make 2017. Done.
7. **Every release** — the per-release rules of `SKP_FORMAT.md` §14 in
   one grammar, `Model::write` for releases 3 to 2017, the checkpoint
   sets and the mutation test over them. Done.
8. **Releases 2018 to 2020 and the post-2017 features** — the rules of
   `SKP_FORMAT.md` §14.5 in the same grammar, `Model::features` and its
   reader and writer for the 2026 container (§16.17 to §16.26), the
   `corpus/2027` files and their tests. Done.
9. **Releases 2021 to 2025** — the build table of `SKP_FORMAT.md`
   §16.27 and the writer that follows it, `Model::write` for 2021 to
   2027, the saves of `corpus/2021` to `corpus/2025`, the conformance and
   rebuild checks and the mutation matrix over the table. Done.

Each phase ends with the full gate (`cargo test --workspace --release
--exclude skpwright-api-tests`, `cargo test --release -p
skpwright-api-tests`, `scripts/verify.sh`) and an adversarial review
before the next begins.

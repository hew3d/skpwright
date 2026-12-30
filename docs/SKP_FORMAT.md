# The SketchUp `.skp` File Format

This document specifies the SketchUp `.skp` releases 3 through 2020 and
the files SketchUp 2021 to 2027 save, in the two containers they use:
the stream container of releases 3 to 8 and 2013 to 2020 (one MFC
`CArchive` stream, §2–§14) and the 2026 container (a ZIP archive holding a
self-describing record tree, §16; observed from `{21.0.339}` to
`{27.0.267}`, `corpus/2021/` to `corpus/2027/`). §2–§13 give the stream
container's layout as release 2017 writes it; §14 derives every other
release of it from that layout as delta rules. The specification is established by
clean-room reverse engineering. Every statement derives from observing
`.skp` files, SketchUp's own exports of them (COLLADA, or a model dump
scripted in its Ruby console), or public knowledge of Microsoft MFC
`CArchive` serialization and the ZIP format — never from the Trimble SDK.
Facts that rest on a single observed instance are marked **candidate**;
unknown regions are listed in §15 (stream container) and §16.16 (2026).
§17 records what SketchUp does with a file that holds invalid content.
§18 lists what files outside the corpus hold that a rewrite does not
keep.

To read files current SketchUp saves, start at §16; it is self-contained
apart from the entity semantics it shares with the stream-container
sections (§5–§10), which it cites. To read a file of any release 3 to
2020, start at §2 and read §14 for the release's deltas. Section numbers are
stable citation anchors and are not reordered.

Together with the Kaitai Struct grammar [`ksy/skp.ksy`](../ksy/skp.ksy)
(the deterministic header and the formal record-type catalog), this
specification is sufficient to implement an independent reader. The Rust
implementation in [`crates/skpwright`](../crates/skpwright) is the
reference; the corpus in [`corpus/`](../corpus) is the evidence base.

**Anchors.** Headings carry bracketed labels like `[§4s]`. These are stable
citation anchors used throughout the repository's source comments and
match the section numbering of the original decode log; the full index is
in [Appendix B](#appendix-b-anchor-index).

## 1. Conventions

- All multi-byte integers are **little-endian**. `u8`/`u16`/`u32` are
  unsigned integers; `f64` is IEEE-754 double precision.
- Offsets are hexadecimal and, where given, refer to the named corpus
  file.
- Coordinates and all dimensional values are **f64 inches**;
  `1 m = 39.37007874015748"`.
- A *record* is a serialized object body; a *slot* is an index in the MFC
  store map (§3.2); *pid* is SketchUp's per-entity persistent id.
- A file named in backquotes is a corpus file (`corpus/2017`,
  `corpus/2026`). "SketchUp Make 2017 pairs" and "web-app pairs" are the
  one-change pairs of `corpus/pairs`, whose README maps each to the
  section it pins.

## 2. Container and header

A stream-container `.skp` file (any release 3 to 2020; the version string
varies by release) is a fixed header followed by **one uncompressed MFC
`CArchive` object stream**; it is not CFBF/OLE2 and not ZIP. Files saved
by the 2026 container keep the header's string records and replace
the stream with a ZIP archive (§16).

Layout (offsets from `empty.skp`; all 2017 files match):

```
0x00  FF FE FF 0E + "SketchUp Model" (UTF-16LE)   document-type string record
0x20  FF FE FF 0A + "{17.3.116}"    (UTF-16LE)   version string record
0x38  16 bytes                                    model GUID (per model)
0x48  FF FE FF 00                                 string record, empty in every file
0x4C  u32                                         doc id / save seed (per-save noise)
0x50  …                                           MFC CArchive object stream
```

The offsets follow from the version string's length: a `{17.0.1}` file
has its stream at 0x4C. The string at 0x48 is empty in every file of
releases 3 to 2017 in the corpus; in the files of `corpus/2018` to
`corpus/2020`, which have the 2013–2016 header shape (the GUID at 0x34,
the string at 0x44), it holds a 122-character path, the document
SketchUp saved the copy from, so the stream starts at 0x140.

**The version string** is `{A.B.C}`: `A` is the release, and `B.C` is
the minor and build number of the SketchUp that saved the file, which
varies within a release. In the stream container the layout follows `A`
alone (in the 2026 container the model revision, §16.27, is the gate
whatever the string): 99 third-party files of 27 distinct strings, none
of the files in the corpus, read whole
under the one grammar of their release and write back byte for byte (the
2026-container ones verify as archive and record tree; 6.0.1099 and
6.4.245; 7.0.8656, 7.0.10247, 7.0.10248, 7.1.4871, 7.1.6859 and
7.1.6860; 8.0.1, 8.0.3117 and 8.0.4811; 15.1.104, 15.1.106 and 15.3.329;
16.0.19912, 16.1.1449 and 16.1.1451; 17.0.1, 17.1.174, 17.2.2554 and
17.2.2555; 20.0.373 and 20.2.172; and in the 2026 container 21.0.0,
22.0.353, 26.2.0 and 26.2.242). The corpus holds `{17.3.116}` and the
one string the tool writes for each release (§14.3). None of those 99
files differs in layout from the others of its release. Of 7,948 stream
files outside the corpus four do, and each is told by its own bytes, not
by `B.C`: one stores its strings in the 8-bit form (below), and three
list class versions in `CVersionMap` that are not their release's
(§14.6).

**The 8-bit string form.** One stream file outside the corpus (1 of
7,948, labeled `{3.1.33}`) holds no UTF-16 string. Every string record
(the header's, the class names in the version map, the strings in every
record) is the 8-bit record of §2.1, so the file opens

```
0x00  0E + "SketchUp Model" (8-bit)   document-type string record
0x0F  08 + "{3.1.33}"       (8-bit)   version string record
0x18  16 bytes                        model GUID
0x28  00                              string record, empty
0x29  u32                             doc id / save seed
0x2D  …                               MFC CArchive object stream
```

and its version map lists `09 "CArcCurve" 01 00 00 00`. Class tags and
their `<len:u16>` ASCII names (§2.1, §3.1) are as in every file: `FF FF 00 00
0B 00 "CVersionMap"` at 0x2D. A reader tells the form by the first 15
bytes. Everything else in the file is the release 3 layout (§14.4) with
the one rule of §14.6. **Candidate** throughout: one file, and no
committed file is in this form. The grammar reads and writes it; the
continuous walk, the byte scans and `ksy/skp.ksy` know only the UTF-16
form, so a file in the 8-bit form that the grammar refuses is not read.

**Bytes after the last record.** A stream-container file may hold bytes
after its last record: in one third-party file of release 7
(`{7.1.6860}`), 282 bytes from 0x26ee6 to the end of the file at 0x27000,
a multiple of 4096. From 0x26eec they are a third copy of the style
items the file holds (the others start at 0x26241 and 0x26cec, so this one
is 0x200 bytes after the second) and end inside an item. The six bytes
before 0x26eec are the end of a word whose first two bytes belong to the
last record, then the count `02 00 00 00` that precedes the items in
the other two copies. The bytes therefore read as the remnant of a longer
earlier save, written over from the start of the file.
That reading is a candidate (one file). The reader keeps fewer than 4096
such bytes of a file whose length is a multiple of 4096 and the writer
puts them back; anywhere else bytes left over are an error, because they
mean a layout read too little.

- The 16-byte value at 0x38 (0x34 in the 2013–2016 files and 0x32 in releases 3 to 8, whose version strings are shorter) identifies the MODEL, not the format: it is
  kept across re-saves of one model (`empty.skp`/`empty-2.skp` share
  `b9a4f057…`) and differs between models. The files in `corpus/3` to
  `corpus/8` and `corpus/2013` to `corpus/2016` come from save-copy,
  which gives every copy a fresh GUID; the ten boxes share none with
  each other or with `corpus/2017/box.skp`. SketchUp 2026's web-app
  conversion does not carry it into the 2026 container (`corpus/2026`).
- The first new-class record in the stream is always `CVersionMap`
  (its record at 0x50 in a `{17.3.116}` file).

### 2.1 String records

Two string encodings appear throughout:

- **UTF-16 string record:** `FF FE FF <len:u8>` then `len` UTF-16LE code
  units. Per public MFC `CString` behavior, the length escalates: a length
  byte of `0xFF` is followed by a `u16` length, and a `u16` of `0xFFFF` by
  a `u32` (observed in practice for names over 255 characters —
  `corpus/2017/long-name.skp`).
- **8-bit string record** (the 8-bit form of §2 only): `<len:u8>` then
  `len` bytes, one character each. It is the UTF-16 record without its
  `FF FE FF`. Every string of the one file in this form is shorter than
  255 bytes and holds no byte of 0x80 or above, so two things are
  unwitnessed. The length escalation is read as public MFC `CString`
  behavior gives it: `FF` and a `u16` for a length below 0xFFFE, `FF FF
  FF` and a `u32` from there, and `FF FE` after the first `FF` refused,
  being the UTF-16 marker. A byte of 0x80 or above has an unknown code
  page: the reader keeps it as the code unit of the same value, writes
  it back as read and reports the count
  (`Diagnostic::UnknownCodePage`).
- **ASCII string (class names):** `<len:u16>` then `len` ASCII bytes.

### 2.2 Save-to-save noise [§3]

Re-saving an unchanged model changes only: the doc id at 0x4C and the
embedded thumbnail PNGs (re-rendered each save, with different lengths).
The entire object payload after the preview region is byte-identical
across saves — the serialization is deterministic, which is what makes
minimal-pair byte differencing viable.

Byte diffs align only for same-length in-place edits (e.g. a material
color). Structural additions shift all later offsets and renumber the
store map, so structural comparisons must anchor on known constants
(typed exact coordinates searched as f64 inches) or use a record-level
walk.

## 3. The MFC CArchive object layer

### 3.1 Tag protocol

The stream is a graph of objects connected by MFC pointer serialization.
At every object position one of the following appears:

| form | encoding | meaning |
|---|---|---|
| null | `00 00` | null object pointer |
| new class | `FF FF <schema:u16> <namelen:u16> <name:ascii>` | defines a class lazily at first use; the first instance's body follows |
| class ref | `u16` with bit 15 set: `0x8000 \| slot` | new object of an already-defined class |
| object back-ref | `u16` with bit 15 clear | reference to an existing object by store-map slot |
| big-tag escape | `FF 7F` then `u32` | either form above for slots ≥ 0x7FFF |

### 3.2 One shared store map [§4s]

The whole payload from 0x50 is **one archive with a single 1-based store
map**. Every new-class record and every new object consumes one slot of
the same running counter; back-references anywhere in the file (topology
pointers, material references, definition references) are indexes into
this global map.

Consequences:

- **Class tags are per-file.** Classes are defined lazily in
  serialization order, so the same class gets different tags in different
  files. A parser must learn tags from each file's own stream, never
  hardcode them.
- **A reader that starts at the model section must calibrate the slot
  base per file.** The number of slots consumed before the model
  section varies (thumbnails, attribute dictionaries, materials,
  imported images). Two structural anchors make calibration
  deterministic: the layer list is followed by an object pointer to the
  **active layer**, which on every corpus file is the default layer
  in the slot directly after the `CLayer` class slot (single-layer
  files: `base = pointer − 2`); in multi-layer files the second list
  layer's class-ref gives the `CLayer` class slot directly. The active
  layer is any layer of the list: local production models name a
  layer the user added, with the default layer hidden, and a
  calibration by this pointer stops on them (the grammar of §4 reads
  the pointer as what it is). A reader
  that walks the stream from 0x50 (§4) counts the slots and needs no
  calibration.
- A writer assigns the map: a class is declared where an object of it is
  first written, every object takes the next slot, and a reference is
  the slot its target received. Nothing in a file names a slot that was
  not assigned this way.

### 3.3 The class inventory: CVersionMap

`CVersionMap` (always the first record) enumerates the file's complete
class list with per-class schema numbers — 58 classes in 2017
([Appendix A](#appendix-a-class-catalog)). Schema numbers vary between
SketchUp releases (e.g. `CArcCurve` declares schema 2 in 2013/14 but 3 in
2017), so body readers must be keyed by `(class, schema range)` and
degrade safely on an unexpected schema.

The schema a new-class record declares is the version map's, with two
observed exceptions: files of release 17.0 (`{17.0.1}`, as the 3D
Warehouse serves them) declare `CComponentDefinition` with schema 11
against the map's 10 (the body is the one of §7.1), and the files of
releases 2018 to 2020 declare four classes with a schema other than their
map entry's (§14.5). No layout reads a declared schema.

## 4. Document layout [§4s]

The archive is read from 0x50 to the last byte of the file as the
records below, in this order. Nothing lies between them: every 2017
corpus file reproduces byte for byte when these records are read and
written back through a store map assigned anew (`StreamDocument::verify`),
and so do the production models of the opt-in test
(`docs/DEVELOPMENT.md`).

```
CVersionMap                 object (§3.3)
5 × u32                     2, 1200, 6, the next persistent id to give out, 0
                            (the first three only before 2017: §14 R4)
<pointer>                   CDib: a thumbnail (PNG)
15 bytes                    01 00 00 00, then zeros (14 before 2017: §14 R2)
option sets                 utf16 (empty), u32 2, u32 count, count × set:
                            utf16 name, then keys and values as an attribute
                            dictionary's (§10.5), ended by an empty key
<pointer>                   CAttributeContainer holding `ModelProperties`
<pointer>                   CDib: the preview image (PNG)
<pointer>                   CCamera: the current view (§10.6)
display settings            an entity preamble, then the 206 bytes of §10.7
8 bytes                     00 00 00 00 01 00 00 00
THE MODEL                   an entity container (below)
shadow settings             §10.9 (the document's record ends with the
                            use-the-sun byte)
entity preamble             the scene list's (§5.1, below)
u32 count, count × <pointer>   the scenes: CViewPage objects (§10.10)
<pointer>                   the selected scene
the axes                    §10.10, 110 bytes
70 bytes                    zeros (69 before 2017: §14 R2)
<pointer>                   CSkFont: the default dimension font
61 bytes                    dimension defaults (§10.11; 60 before 2017: §14 R2)
<pointer>                   CSkFont: the default leader-text font
22 bytes                    text defaults (§10.11)
<pointer>                   CSkFont: the default screen-text font
3 bytes, u32 count, count × <pointer>   the fonts (2 bytes before 2017: §14 R2)
entity preamble, u32 count, count × <pointer>   from 2019: the line-style
                            list's preamble and its CCustomLineStyle objects (§14.5)
<pointer>                   the current view's matched photo (a CBackgroundImage,
                            §10.10; null in every file but a Match Photo view's)
                            It refers to the object a scene holds. Every
                            committed Match Photo file has one scene with a
                            photo, selected, and names that photo
                            (`corpus/2017/match-photo.skp`, `4e 0a` at
                            0x13125). Candidates, from SketchUp Make 2017
                            saves that are not committed: with two photo
                            scenes it is the selected one's, and it is null
                            after the view is moved off the match. Also a
                            candidate: null when the selected scene has no
                            photo or no scene is selected. The writer names
                            the selected scene's photo; it does not tell a
                            moved view from the model.
entity preamble             the style list's (§5.1, below)
u32 count, count × <pointer>   the styles: CSkpStyle objects (§10.8)
<pointer>                   the active style
<pointer>                   CSkpStyle: the current settings
u32                         1 while the current settings differ from the active style
                            (3 bytes before 2017: §14 R2)
u32 count, count × <pointer>   the current view's watermarks, laid out as
                            style item 5001 (§10.8)
u32                         0
u8                          anti-aliased textures (§10.11)
u32 count, count × <pointer>   classification schemas: CSchemaZipFile objects
```

An **entity container** is what the model and every definition (§7.1)
share:

```
entity preamble             §5.1; the model's attribute pointer holds its
                            dictionaries (`GeoReference`, …)
drawing-element base        §5.2
entity preamble             the material list's (§5.1, below)
u32 count, count × <pointer>   materials: CMaterial objects (§8.1); none in a
                            definition
<pointer>                   the current material (null in a definition)
entity preamble             the layer list's (§5.1, below)
u32 count, count × <pointer>   layers: CLayer objects (§8.3); a definition holds
                            one, its own copy of the default layer
<pointer>                   the active layer: the one new entities are drawn
                            on, shown whatever its hidden flag says
u32 count, count × <pointer>   definitions: CComponentDefinition objects;
                            none in a definition
u32 count, count × <pointer>   THE ENTITY LIST
u32 count, count × <pointer>   CRelationship objects (§7.1)
<pointer>                   the list's active section plane (§10.3)
```

The material list, the layer list, the scene list, the line-style list
and the style list each open with an entity preamble (§5.1) of their own:
`00 00 00` (the attribute pointer alone, `00 00`, before 2017; nothing
in release 3), whose attribute pointer holds the list's dictionaries
(§16.8). `corpus/2020/settings-dictionaries.skp` (a dictionary `d` whose
entry `k` names its owner on each) holds them inline there: the entry
values `materials` at 0x270b, `layers` at 0x278e, `pages` at 0x126f3,
`line-styles` at 0x13080 and `styles` at 0x136aa; `corpus/2019` holds the
same file but the layer folder. Without dictionaries their zero bytes
look like parts of their neighbors: the scene list's like the last byte
of the document's shadow record and a u16, the line-style and style
lists' like zero runs around the matched-photo pointer (§14.5).

Every definition of the file is in the model's definition list, written
after the definitions it places, so an instance always refers back to
its definition. A `CSchemaZipFile` (schema 1) is a utf16 path, a utf16
name (`IFC 2x3` in every file SketchUp Make 2017 saves) and a u32 length
with that many bytes of a ZIP archive.

A reader that starts at the model section finds it by the `CLayer`
new-class record and calibrates the slot base (§3.2); the entity list
ends where the relationship count begins.

Stream files outside the corpus vary the layout above in six ways. Two
have an authored witness in `corpus/2017`: pairs in `NamedOptions`
(`print-scale.skp`) and a relationship of the model
(`component-glued.skp`). The other four are **candidates**: no
committed file holds them. The files that witness all six are pinned by
hash in `corpus/real-files.sha256` and each rule is held by a synthetic
test (§18).

- **The root words.** `2, 1200, 6` are the committed files' values, not
  constants. The third word is 1 in 314 files labeled `{8.0.16846}` and
  3 in 54 more with that label; it is mostly 2 or 4 in files of releases
  2013 to 2016, mostly 2 at 2018 and mostly 0 at 2019 and 2020. The
  first word is 1 in some files. The second is 1252 in one file, the
  8-bit file of §2; that it is a code page is an inference from that
  file alone.
- **Option sets.** A `NamedOptions` set can hold pairs: the `Print.*`
  keys of a model's print settings in 123 files, a `LengthFormat` in 15
  and a `SuppressUnitsDisplay` in 9. Two files, of releases 3 and 5,
  hold a fifth set, `AxisOptions`, with the key `DisplayAxes`. A
  `PrintOptions` set can be present and empty, or absent. Which sets a
  file holds is content of the file: the grammar writes back the sets
  read, an empty one included. `corpus/2017/print-scale.skp`, saved by
  SketchUp Make 2017 with Fit View to Page off and a print scale of 1
  in to 20 in, holds eight `Print.*` pairs in the set named at 0xb0c:
  `ComputeSizeFromScale` and `FitToPage` (bool), `NumberOfPages` (i32),
  and `Height`, `LineWeight`, `SizeInModel`, `SizeInPrint` and `Width`
  (f32). `FitToPage` is 0 at 0xb81, `SizeInModel` 20.0 at 0xc22 and
  `SizeInPrint` 1.0 at 0xc4d. The pairs are witnessed; what each key
  means is a **candidate**, authored once. The `LengthFormat` and
  `SuppressUnitsDisplay` pairs and the `AxisOptions` set stay
  candidates with no committed file.
- **Unit keys in two sets.** Where `NamedOptions` repeats a unit key,
  its value differs from the one in `UnitsOptions` in 9 files. The
  reader takes the unit keys from `UnitsOptions` alone. Which of the two
  SketchUp obeys is not established.
- **A definition's layer list.** The list can be empty (the fourth
  definition of the 8-bit file, §14.6). Its layer can hold nonzero
  persistent ids (at most 112 files), a name other than `Layer0` with a
  transparency of 0.0 (3 files), and the active-layer pointer after it
  can be null (at most 178 files; §5.3).
- **A definition listed inside a definition.** One file lists a
  definition in another definition's own definition list, not in the
  model's. All 10 of its definitions are present.
- **Relationships of the model.** The model's own container uses its
  relationship list too: 654 records in 226 files. By the classes of
  the two entities they are a face and an instance (518 records in 178
  files), two instances (59), a group and an instance (32), a face and
  a group (23), two groups (10), a face and an image (4) and 8 others.
  Every pointer resolves to an entity with a nonzero persistent id.
  `corpus/2017/component-glued.skp` holds one: a 2 m square with a
  component that glues to horizontal faces placed on it, the list's
  count 1 at 0x13516 and the record's two pointers at 0x13530, a face
  and the instance. Its COLLADA export is
  `corpus/model/component-glued.dae`. That a glued instance is what
  such a record stands for is a **candidate**, authored once; the 2021+
  container stores the same pair for one (§16.25). What the other
  pairings mean is not established (§7.1).

## 5. Entity structure

### 5.1 Entity preamble [§4i]

Every entity body begins:

```
<attribute pointer>   nullable MFC object pointer (§3.1) — the entity's
                      CAttributeContainer; null (00 00) for plain entities
<mask:u8>             bitmask of which pid bytes are stored
<pid bytes>           popcount(mask) bytes, ascending significance
```

The mask records which little-endian bytes of the pid are nonzero; zero
bytes are omitted and never stored (the encoding is canonical). Examples:
mask `0x03` = two low bytes stored (the common case for pid ≤ 0xFFFF);
`0x07` = three bytes (pid > 0xFFFF); `0x02` = pid ≡ 0 (mod 256) with the
low byte omitted.

Release 2017 only (§14 R1): before 2017 the preamble is the attribute
pointer alone, with neither mask nor pid bytes.

Pids are a global allocator sequence: monotonically increasing with
occasional large jumps. They are not contiguous and not a count.

Scanner pitfalls (for tools that pattern-match entity headers): an MFC
new-class record for any 7-character class name (`FF FF … 07 00 43 …`)
mimics a mask-0x07 header — exclude tag `0xFFFF`; the big-tag escape word
`FF 7F` mimics mask 0x01 — no genuine pid ≤ 0xFF occurs in practice.

### 5.2 Drawing-element base ("drawbase") [§4q]

Drawable entities (edges, faces, instances, groups, dimensions, …) follow
the preamble with a fixed 10-byte block:

```
<pointer>     the material: a CMaterial object (null = none)      [§4n]
u8            hidden flag (1 = entity hidden)
u8            casts shadows (1 on every element but a placed image,
              unless cleared in Entity Info: 336 edges of a
              third-party component carry 0)
u8            receives shadows (1 on every observed element)
u8            soft flag (edges)
u8            smooth flag (edges)
u8            locked flag (instances and groups; 0 elsewhere)
<pointer>     the layer: a CLayer object (null = the default layer)
```

The three flags are pinned by one-change pairs against
`box-component.skp` [0x125f7]: `box-component-no-cast.skp` clears the
first byte, `box-component-no-receive-shadows.skp` the second and
`box-component-locked.skp` sets the byte after the smooth flag; nothing
else in the entity changes. They are the 2026 flags `0x02`, `0x04` and
`0x20` (§16.4), split one byte each.

The two pointers are object pointers (§3.1): ten bytes while both
targets sit below slot 0x7FFF, which materials and layers do in every
observed file, since they are written before the entities. On instances
and groups, the material is a material painted on the instance, which
default-material faces beneath it inherit (§9.4). Edges, texts and
dimensions carry a material too (an edge's color under "color by
material"; feature-pack.skp's annotations).

### 5.3 Entity-list framing [§4h]

Every entity list — each definition's list and the model root's — is
immediately preceded by a `u32` count of its **top-level** elements
(inline children such as an edge's vertices or a face's loops are pool
objects, not list elements). A 1 m box list declares 18 = 12 edges + 6
faces; a file of 2,703 boxes declares exactly 48,654.

A **definition's** list is preceded by the fields of its entity
container (§4): the pointer to the definition's active layer — its own
copy of the default layer, one slot after the definition when the
definition carries no attribute dictionaries, null on some definitions
of third-party models — and the u32 count of its definition list, 0.
(An earlier reading took the pointer for a declared map index.)

An element of a list is an object pointer: an object written there, or
a reference to one written earlier — an edge that a face of the list
already holds in one of its edge uses.

An edge can be in no entity list. One stream file outside the corpus
holds 27 edges of one definition that are written inline in face edge
uses and that the definition's list (8,154 elements) does not name
(**candidate**: one file; `corpus/real-files.sha256` does not pin it,
and two files made by editing a record tree hold the case for the
tests). The reader gives the model these edges like any other. What
SketchUp does with an edge that no list names is not observed (§18).

## 6. Geometry kernel [§4c–§4f]

SketchUp geometry is a half-edge kernel: `CVertex`, `CEdge`, `CEdgeUse`
(the half-edge), `CLoop`, `CFace`, with curve records grouping edges.
Topology pointers use the new-or-backref protocol of §3.1: the first
object to mention a vertex embeds it inline; later objects back-reference
its slot.

### 6.1 CVertex (schema 0)

```
preamble (§5.1)
3 × f64        x, y, z in inches
```

### 6.2 CEdge (schema 2)

```
preamble + drawbase (soft/smooth in the flag bytes)
<endpoint pointer> ×2 CVertex objects, start then end (inline or back-ref)
<curve pointer>       null | CCurve | CArcCurve object pointer
```

Both endpoint pointers can be null (**candidate**: 6 edges in 2 stream
files outside the corpus, both `{17.2.2555}`). Each of the six has a
null curve, material and layer, no attribute container and both shadow
flags set. No edge use names one, and the entity list of the
definition that holds them holds exactly three such edges and nothing
else. The model does not list an edge without ends; the stream writer
puts each back at its place in the list while its container is as read
(`docs/WRITING.md`). No 2021+ file is known to hold one (§16.4).

### 6.3 CFace (schema 3)

```
preamble        (a textured face's attribute pointer holds an inline
                 CAttributeContainer whose child is the face's
                 CFaceTextureCoords — §9)
drawbase        ([0..2) = front material slot)
4 × f64         plane [A, B, C, D] — unit normal + offset
u32             loop count (1 + number of holes)
CLoop × count   outer loop first, then inner (hole) loops
<pointer>       the back material: a CMaterial object (null = none)
```

`CLoop` (schema 1): preamble, u8 (1 on the outer loop, 0 on a hole), u8
(1 on a convex loop; 0 on every loop with a reflex or straight corner),
then a null-terminated list of `CEdgeUse` objects. `CEdgeUse` (schema
1): preamble, edge object pointer, direction byte, parent-loop
back-reference.

The uses follow the loop: each use starts where the one before it ended.
A use runs along its edge, from the edge's start vertex to its end
vertex, when its direction byte is 0, and against it when the byte is 1.
The outer loop runs counter-clockwise about the plane normal and a hole
clockwise (15,729 loops of box, house, feature-pack, face-with-hole and
theater-2017, none otherwise). `corpus/2017/face-with-hole.skp` holds
the outer loop's flag `01` at 0x124d1 and the hole's `00` at 0x12502.
SketchUp Make 2017's content dumps (`corpus/truth`) give the loops the
same way: each of the 631 holes of the 310 dumped files runs clockwise
about the face normal the dump gives, and none of the 63,667 outer
loops does.

Stream files outside the corpus hold loops and faces the committed
files do not. Each rule below is a **candidate**, pinned
by `corpus/real-files.sha256` where a witness is named there and held
by a synthetic test (`crates/skpwright/tests/rings.rs`, `diagnosis.rs`).

- **The outer loop is the flagged one.** The loop whose first u8 is 1
  is the outer loop when exactly one loop of the face has it; where
  none or several do, the loop of the greatest area is. In 14 files the
  flagged loop has less area than a hole of its face, on slivers whose
  areas are rounding noise. One face stores its outer loop after a
  hole, so "outer loop first" is the usual order and not a rule.
- **A loop can go out and back along one edge.** Four faces in four
  files (`{17.1.174}`, `{17.2.2555}`, `{18.0.16975}`) have a loop in
  which one edge is used twice in succession, with direction bytes 1
  then 0: a spur from the ring to a vertex no other use reaches, 0.006
  to 0.05 inch long. Every use of such a loop still starts where the
  one before it ended, so the ring is found by the direction bytes.
  Shared vertices do not give it, because the spur's edge fits two ways.
  SketchUp Make 2017 does not put an edge drawn into a face into the
  face's loop, so how these loops arise is not known.
- **A loop can have two uses.** One file (`{15.0.1}`) holds a hole that
  is one edge used twice, with bytes `0, 0`, and a hole of two edges
  that share a vertex, each used twice in succession, with bytes
  `1, 1, 0, 1`. Neither bounds an area. The second does not chain by
  its direction bytes, the one exception seen to the rule that each use
  starts where the one before it ended, so a reader that fails to
  close a ring by the bytes falls back to the shared vertices. The
  bytes of such a loop do not follow from its vertices.
- **A loop that closes neither way** is held by no file seen, and the
  rules for one are held by synthetic tests
  (`crates/skpwright/tests/loop_uses_across.rs`). Both readers keep one
  of three or more uses as stored and give, for each use, the vertex
  the use before it ends at; one of fewer uses leaves the face out with
  a diagnostic.
- **A face can have no loop.** One file holds seven consecutive face
  records with a plane, a null back material and a loop count of 0. The
  reader leaves such a face out with a diagnostic (§18).

### 6.4 Curve records

- **CCurve** (schema 4, freehand/welded curves): preamble + u8 + u32
  member-edge count. It owns no children — member edges are ordinary list
  elements that refer to it; the first edge written holds it.
- **CArcCurve** (schema 3): the CCurve fields (preamble, u8, u32
  member-edge count) + 14 × f64 — center, normal, x axis, start angle,
  end angle, y axis (§16.4 gives the 2026 frame). An arc or circle is a
  set of straight edges whose curve pointers share one `CArcCurve`.

The member edges of a curve need not be adjacent in the list, nor in
chain order (249 of the 1,516 curves of box, house, feature-pack and the
arc and curve corpus files are neither).

A curve has a first and a last edge, though releases 4 to 2020 store
neither. They are the pair the rule of §14.4 (`curve_has_ends`) gives
from the stored order: for a plain open curve, the two ends of the
chain reached from the member stored first, through its start vertex
and then through its end vertex; for a plain closed curve, that member
and the other member at its start vertex; for an arc, the edges at its
start and end angle. Two observations fix this. The first edge in
SketchUp Make 2017's content dump is the first of that pair for every
curve of the dumped files of releases 4 to 2017 (`corpus/truth`). And
each conversion of a 2017 corpus file, with `theater-2026`, stores that
pair in `0x4a3b` and `0x4a3c` for every curve of its original (§16.4).
A release 3 file differs for some curves (§14.4).

The dumps give a closed arc an end angle one turn greater than the
stored one, in all 455 cases of the dumped files: 4π where the file
stores 0 and 2π (`corpus/2017/annotation-order.skp`: start at 0x1e8cb,
end `18 2d 44 54 fb 21 19 40` at 0x1e8d3), 2π where it stores 0 and 0.
The conversion stores one turn for the same arc (`model.dat` of
`corpus/2026/annotation-order.skp`: end 2π at 0x34b5), so the added
turn is in what SketchUp reports and not in what it writes. Why it
reports it is not known (**candidate** for the rule).

## 7. Components, groups, and instances

### 7.1 CComponentDefinition (schema 10) [§4s]

```
entity container  (§4): preamble (the attribute pointer may be non-null:
                  attribute dictionaries on e.g. 3D-Warehouse components),
                  drawbase (below), an empty material list, one layer (the
                  definition's copy of the default layer), an empty
                  definition list, the entity list, the relationships and
                  the active section plane
16 bytes          GUID
utf16             name
utf16             description
utf16             source path (library provenance; empty on authored files)
u32               UNIX timestamp (publish/save date) [0x1581]
u8                0 or 1                     [0x1582]: equal to the
                  2026 field on all 144 definitions of one conversion,
                  set on every definition by another; meaning undecoded
3 f64             a point, inches: zero on most definitions; (360, 0,
                  96) on a group of `house`, (59.5, 42, −1.5625) and
                  (−121, 0, 84) on its window and door components. Not
                  the axes origin: Change Axes leaves it at zero
                  (`component-axes-moved`). Not the insertion point
                  either: SketchUp Make 2017's content dump of
                  `house` reports that as zero for the window
                  component. The 2026 conversion drops it (no
                  counterpart); meaning undecoded
                  (`Definition::point_m`)
3 bytes           zero in every observed definition (2 before 2017: §14 R2)
u8                glues to a surface          [0x1b5b]
u8                cuts an opening             [0x1b5c]
u32               glue plane                  [0x1b59]
u8                bits: 1 always faces the camera, 2 shadows face the sun
                                              [0x1b5d, 0x1b5e]
u32               [0x1b5a]
u32               kind: 0 component, 1 group, 2 image   [0x1583]
CThumbnail        object (§10.6)
```

A definition's drawbase can name a material. Four files outside the
corpus hold 10 drawbases with a material pointer that is not null: all
10 belong to definitions, none to the model's own space, and each
pointer resolves to a material of its file (**candidate**).

The 43 bytes between the timestamp and the thumbnail have this length
in all 3,872 definitions of the corpus and the production models (42
before 2017: §14 R2).

The insertion point in the content dumps (`corpus/truth`) is zero on
3,057 of the 3,098 dumped definitions and below 1e-6 in on the rest,
whatever point the file stores.

`CRelationship` (schema 0): preamble + two object pointers. A
container lists its relationships by count: none on nearly every
definition, one on a few, two on a definition of a third-party
apartment model. The model's own container lists them too: one in
`corpus/2017/component-glued.skp`, at 0x13516, and 654 in 226 stream
files outside the corpus (§4).
Both pointers name entities of the same list: in
`attributes.skp` and `feature-pack.skp`, the two group placements of
the dynamic blind's definition. The 2026 form is `0x639c` (§16.4),
with the same pair. (Earlier readings took the count for a flag and the
container's last pointer, the active section plane, for a link to the
next relationship.)

A definition's persistent id can be one that another object of the
file holds too: an entity, or an object written earlier (**candidate**:
9 stream files outside the corpus, one pinned by
`corpus/real-files.sha256`). The file stores the id on both, and the
stream writer writes it on both while the definition is as read.

The component behavior (brackets: the 2026 record, §16.5) is
pinned by SketchUp Make 2017 pairs editing the stock figure's
behavior (Components ▸ Edit), and decodes to the 2026 values for
all 191 component definitions of the corpus models.

### 7.2 CComponentInstance (schema 5) and CGroup (schema 1) [§4o]

Byte-identical layout — a group is a component instance with an
anonymous definition:

```
preamble + drawbase   (drawbase material = instance-painted material, §9.4)
<definition ref>      MFC object pointer to the CComponentDefinition: a
                      back-reference on every observed instance (u16;
                      big-tag escape on large maps), since the model's
                      definition list precedes every placement (§4)
13 × f64              transform
utf16                 instance name (often empty)
16 bytes              GUID
```

Candidate: a definition that places itself. An instance in the entity
list of the definition it names refers to a definition whose body is
still open. The archive gives an object its slot before its body
(§3.1), so the reference is an ordinary back-reference to that slot.
Skpwright writes such a file and its grammar reads it whole and writes
it back byte for byte, but no committed stream file holds a
self-placement, and SketchUp Make 2017 crashes on the one probe that
does (§17.4), so no save of SketchUp's confirms the layout.

### 7.3 Transform semantics [§4e]

The 13 f64 values are: 9 values of a 3×3 matrix in **row-major order
under the column-vector convention** (`p' = M·p`; values [0..3) are the
matrix's first row), then the translation (x, y, z) in inches, then a
homogeneous weight (1.0). Non-uniform scale and mirroring (negative
determinant) live in the 3×3. World placement composes parent × local
down the instance tree.

## 8. Appearance

### 8.1 CMaterial [§4e, §4f]

The material manager's list is `<count:u32>` + count tagged records —
record 0 is the `CMaterial` new-class declaration, later records
class-refs — and each record opens with the §5.1 entity preamble (a
non-null attribute pointer carries renderer-plugin dictionaries, e.g.
V-Ray's "VRayInfo"/"VRayPlugins"; pids are stored on some files). The
body after the preamble:

Brackets give the 2026 `material.xml` attribute (§16.6) with the
same value in the conversions of `theater`, `feature-pack`,
`house-plus` and `box` (103 materials).

Solid material:

```
utf16 name      (library/bundled names are bracketed: "[Wood Floor Light]")
u8    0         (no texture)
u8    0
4 bytes         RGBA, one byte each, in that order     [colorRed/Green/Blue]
                (the alpha byte is the opacity × 255, truncated, in
                house-plus.skp's *14 and *15, 127 at 50%; feature-pack's
                *4 holds 255 at 50%, so readers take the opacity from
                the transparency below)
utf16           texture path (empty in every observed file)
u32             type: 0 solid                          [type]
u32             colorize type                          [colorizeType]
f64             transparency 0..1 — one minus the opacity SketchUp
                shows (0.8 is 20% opaque); it applies ONLY when the
                use-transparency flag is set       [trans]
1 byte          use-transparency flag: stale values persist with the
                flag clear and render opaque (attributes.skp's *2 and *4
                both store 0.5; only flag-set *4 exports as transparent)
                                                       [useTrans]
```

Textured material:

```
utf16 name
u8    1                    has-texture flag
<pointer>                  nullable object pointer: the texture's own
                           attribute container (null on every authored
                           file; a "VRayTextureHelper" dictionary on a
                           third-party house's "Two Sided" material)
u8                         (0 observed; absent before 2017: §14 R3)
<texture image>            an MFC object pointer: EITHER an inline CDib
                           object (class ref + body, §8.2), OR a back-ref
                           to the owning material's CDib GLOBAL map slot —
                           image data is deduplicated across materials
                           sharing a texture (house.skp: "[Wood Floor
                           Light]1" refs 23, the slot after "[Wood Floor
                           Light]" at 22) [§4s]
f64 × 2                    applied texture size: width, height in inches
                           [texture xScale, yScale]
utf16                      texture filename        [textureFilename]
4 bytes                    the texture's average color RGBA [texture avgColor]
1 byte                     1 on the material of a placed image (§10.4),
                           0 on every other
4 bytes                    a second color RGBA     [colorRed/Green/Blue]
utf16                      empty in every observed file
u32                        type: 1 textured, 2 a colorized texture,
                           whose two colors above both hold the tint
                                                           [type]
u32                        colorize type           [colorizeType]
f64                        transparency 0..1, as for solids [trans]
1 byte                     use-transparency flag, as for solids
                           (house.skp's "[Translucent Glass Tinted]"
                           stores 0.52 flag-set; house.dae exports it
                           as an RGB_ZERO transparent color 0.52, where
                           0 is opaque, so the glass is 48% opaque;
                           flag-clear materials read opaque) [useTrans]
```

The eight theater materials with colorize type 1 are the only ones whose
u32 is 1. The two colors of a texture that is not colorized can differ by
one in a channel: `corpus/2017/house.skp` holds 203, 176, 126 at 0x1742a
and 204, 176, 127 at 0x1742f, and the `material.xml` of that material in
`corpus/2026/house.skp` holds the first as `avgColor` and the second as
`colorRed/Green/Blue`. For a colorized texture both places hold the tint,
which the conversion writes as `colorRed/Green/Blue`; its `avgColor` is a
value neither place holds (`feature-pack`'s `*1`: 204, 165, 165 at
0x120c3 and 0x120c8 of the 2017 file, `avgColor` 192, 192, 192 in the
2026 one). Every other field matches exactly.

The color of a textured material is the first of the two, alpha
included. SketchUp Make 2017's content dumps (`corpus/truth`) report
203, 176, 126 for that material of `house`, and 112, 112, 112, 136 for
`TextureWithAlpha` of `corpus/2017/png-texture.skp`, which holds
`70 70 70 88` at 0x4513 and `70 70 70 ff` at 0x4518. Every textured
material of the dumps reports its first color. On a colorized texture
the two are equal, so the dumps do not say which one SketchUp takes
there.

The record ends at the flag byte; the next record's tag follows
directly. The material region's slot arithmetic is therefore exact on an
archive walk: the `CLayer` class occupies slot `base + 1` (§3.2), so
the slots the material list consumes count back from there.

### 8.2 CDib (schema 3)

```
u32  subtype    the image format: 1 = JPEG, 2 = BMP, 3 = TIFF,
                4 = PNG, 7 = TGA
u32  length
<length bytes>  raw image data
u32             (JPEG only) the quality setting, 70 or 99 observed
                (the 2026 `0x32cd`, §16.6)
```

5: a GIF (candidate; one file outside the corpus, 19ee8676, at 0x4415a9,
stored with no quality word). In the 2021+ container no SketchUp save
seen holds a `.gif` entry. The web app opens a file whose GIF texture is
stored under a `.gif` entry, and its download stores the same bytes,
unconverted, under an entry whose name ends in `.jpg` (**candidate**; a
2027 conversion of one stream file outside the corpus). A reader tells
the format by the entry's bytes, not its name. The writer writes a GIF
there as it writes a JPEG: the entry takes the texture name, ending in
`.jpg` whatever that name ends in, and the image record states type 1.

The quality belongs to the image object: a definition thumbnail stored
as a JPEG carries it as a material's texture does, and a material that
refers back to another's image has none of its own.

Used for material textures, preview thumbnails, and definition
thumbnails.

The payload is the image file as it was imported. Subtypes 1 and 4 are
the corpus's; 2, 3 and 7 are observed on material textures of local
third-party and production models only (the payloads open with `BM`,
with `II*\0`, and with a TGA header of no identifier, no color map
and true color), and no corpus file holds one.

### 8.3 CLayer (schema 2) [§4s]

```
preamble
utf16   display name                                   [0x3c8d]
u8      hidden flag                                    [0x3c8e]
u16     0 in every observed layer
<pid>   a second §5.1 presence-masked pid field (mask 0 on authored files;
        2–3 bytes on a third-party house whose layers a plugin stamped);
        release 2017 only (§14 R1)
utf16   internal name ("Layer_<name>")                 [0x3c8f material name]
2 bytes 00 01 in every observed layer
4 bytes RGBA layer color                              [colorRed/Green/Blue]
utf16   empty in every observed layer
u32     type (0)                                       [type]
u32     colorize type (0)                              [colorizeType]
f64     color transparency (0.5 or 0.0 observed)       [trans]
u8      use-transparency flag (0)                      [useTrans]
u32     the layer's page behavior: 0 by default, 1 once      [0x3c90]
        set (`corpus/2020/layer-pagebehavior.skp`, SketchUp
        2027's 2018–2020 saves; 0 in every 2017 file, §16.18)
ptr     releases 2019 and 2020 only: the layer's line style, an object
        pointer, null when it names none (§14.5)
```

After the internal name comes the solid-material body of the layer's
color (§8.1). The brackets name the 2026 layer record and its
embedded material document (§16.6). The layers of `theater`,
`feature-pack`, `house-plus` and `box` (99, 40 of them hidden) decode
to their conversions field for field (891 checks).

A definition's own copy of the default layer (§4) holds a transparency
of its own. In the committed files of releases 2018 to 2020 every copy
holds 0.5 with the flag clear, 504 copies in 57 files
(`corpus/2018/instance-scaled.skp`: 0.0 in the model's `Layer0` at
0x4f05, 0.5 in the definition's copy at 0x5005). The files of
`corpus/2017/` are mixed, 526 copies at 0.5 and 113 at 0.0
(`box-component.skp` 0.5 at 0x277e, `instance-scaled.skp` 0.0 at
0x4dd3). The 2026 container holds no record for the copy. In stream
files outside the corpus the copy also varies in its ids and name, and
a definition can hold no layer at all (§4; **candidates**).

### 8.4 Material and layer binding [§4n]

Drawbase material/layer fields hold **global map slots**. Materials
occupy consecutive slots in manager order; a material's own texture
`CDib` consumes the following slot. The first user material's slot equals
the `CMaterial` class slot + 1. Layer slot 0 always denotes the default
layer. (Byte-scanning readers that cannot track slots can fall back to
relative order — sorted distinct references zipped against file-order
materials — but slot arithmetic is exact on a full walk.)

## 9. UV mapping: CFaceTextureCoords [§4r, §4u, §4v]

A face painted with a texture in its default position writes **no**
`CFaceTextureCoords` (FTC) record — absence means identity mapping. A
repositioned/rotated/skewed/pinned texture attaches an FTC to the face
through the face's attribute container (§6.3).

### 9.1 Record body (schema 4) [§4u]

```
preamble
u32                  (0 in every observed instance)
24 × f64             two blocks: FRONT k0..k11, BACK k12..k23.
                     k0..k8 (resp. k12..k20) = a row-major 3×3 projective
                     matrix; k9..k11 (k21..k23) = 3 trailing values (zero
                     on user faces; semantics unknown)
u32 front pin count, then count × pin
u32 back  pin count, then count × pin
u32, u32             flags (pattern tracks which sides are painted;
                     semantics unconfirmed)
```

One pin is 4 × f64, all inches:
`(anchor_u, anchor_v, face_x, face_y)` — a texture-space point and the
face-local point it is pinned to. The pins and the matrix are two
encodings of the same mapping (the matrix reproduces every observed pin
list to ≤ 1e-13"); after a pin-fit the stored anchors are re-normalized
so the anchor span equals the face span.

A side holds four pins at most. No file examined stores a count above
4, and the reader takes a larger one for a misread. A placement with
more than four pins on a side, written to this container, keeps the
first four; the write reports the rest as lost
(`NoteKind::TexturePins`, `docs/WRITING.md`).

A holder can have more than one record, and an edge can be a holder.
Both are **candidates**: no committed file holds either, one witness of
each is pinned by `corpus/real-files.sha256`, and the rules are held by
synthetic tests (`crates/skpwright/tests/placements.rs`).

- **Several records on a face.** A face's attribute container can hold
  up to four FTC records, one after another, each a whole record with
  both sides. Among stream files outside the corpus, 776 faces in 25
  files hold more than one: 743 hold two, 31 three and 2 four. No two
  records of one face are equal bit for bit.
- **Records on an edge.** An edge's attribute container can hold FTC
  records of the same class and layout: 7,258 edges in 85 files, 68 of
  them (in 5 files) with more than one and at most five. None of these
  records has a pin. Four in five are on edges that are both soft and
  smooth, and most of the edges have no textured material.

Every one of these records has a null attribute pointer, persistent id
0 and a leading u32 of 0. Which record of several SketchUp applies,
what a record on an edge does, and how SketchUp comes to write either
are not established: attempts to author each in SketchUp Make 2017
produced neither. The reader keeps every record in file order. One
reading of the flags is a candidate from these files alone: bit 0 of a
side's flag word set for a positioned texture, bit 1 for a projected
one, with the side's trailing triple as the direction of projection.

### 9.2 The face-local frame [§4v]

Both sides share one 2D frame derived from the face's **front** plane
normal `n`:

```
if |n_z| = 1:  v = (0, 1, 0)                    (horizontal faces)
else:          v = normalize(Z − (Z·n)·n)       (world Z projected onto the plane)
u = v × n
local(P) = (P·u, P·v)      for P on the face, in inches
```

### 9.3 The UV formula [§4v]

The 3×3 block `K` maps texture space (inches) to the face-local frame as
a row-vector homogeneous product: `[t_u, t_v, 1] · K = [x', y', w]`,
face-local point = `(x'/w, y'/w)`. The projective (third-column) terms
are real — pinned arrangements use them.

Per-vertex UV for a painted side, with the material's applied size
(W, H) inches (§8.1):

```
[x_l, y_l, 1] · K⁻¹ = [t_u', t_v', w']
uv = ( t_u'/w' / W ,  t_v'/w' / H )
```

Faces without an FTC use the identity: `uv = (x_l / W, y_l / H)`.

A pure "scale by N×" applied through fixed pins is stored as the
material's applied size, not as an FTC — scale-via-size and warp-via-FTC
are separate mechanisms.

*Informative:* SketchUp's own COLLADA exporter bakes projectively-pinned
textures into per-face images with bounding-box UVs, and its second
(unpainted-side) copy of each face mirrors the painted side's texture in
U. These are exporter behaviors, not format semantics.

### 9.4 Instance material inheritance [§4v]

A material slot in a group/instance drawbase (§5.2) is a material painted
on the instance. Faces below it whose own material is the default render
with the nearest ancestor's instance material (a face's own non-default
material always wins). UVs for such faces use the identity mapping under
the inherited material's applied size unless the face carries its own
FTC.

## 10. Annotations and document entities

### 10.1 CDimensionLinear (schema 6) + CSkFont (schema 1) [§4k]

Brackets give the 2026 field (§16.13) with the same value in the
conversions of `feature-pack` and `house-plus` (three dimensions):

```
CDimensionLinear:
  preamble + drawbase   (the material slot binds the dimension's material)
  utf16                 text override (empty = automatic text)   [0x59d9]
  <font>                CSkFont object (inline first, back-ref thereafter) [0x59da]
  u8                    0                                        [0x59db] (candidate)
  u32                   1                                        [0x59dc] (candidate)
  2 × <anchor>          start, end                               [0x5bcd, 0x5bce]
  3 f64                 plane normal                             [0x5bcf]
  3 f64                 x axis                                   [0x5bd0]
  u32                   variant: 1 or 2 (the frame, §16.13)       [0x5bd1]
  f64                   offset of the dimension line, inches     [0x5bd2]
  f64                   0 in every authored pair; nonzero on     [0x5bd3]
                        some user models' dimensions (undecoded,
                        carried as read)
  u32                   text position                            [0x5bd4]

<anchor>:
  u32                   kind                                     [0x5209]
  u32                   4 in every observed anchor
  3 f64                 point (zero on a vertex anchor)          [0x520a]
  object reference      the anchored entity                      [0x53fd]
  object reference      a second entity; null on a vertex anchor
  u32 n, n references   instance path to the entity              [0x53fe]
  u32 n, n references   instance path to the second entity       [0x520c]

CSkFont:
  preamble (mask 0 on authored files; third-party dimension fonts carry pids)
  utf16 name ("Tahoma")                                          [0x5015]
  u8, u8                bold, italic (0 in every file)           [0x5016, 0x5017] (candidate order)
  u32                   size in points                           [0x5018]
  u8                    sized in model units (the font dialog's Height) [0x5019]
  f64                   that height, inches (10.0 until set)     [0x501a]
```

The text position is 3, the dialog's Outside (§10.11), in each of the
16 linear dimensions of the dumped files of releases 6 to 2017.
SketchUp Make 2017's content dumps (`corpus/truth`) report an aligned
text position of 2 for all of them, beside a second position value, 1,
that no decoded byte holds. So a stored 3 is reported as 2. What a
stored 0 and 1 are reported as is a **candidate**: no dumped file holds
a dimension set to Above or to Centered.

Anchor kinds: 0 no anchor (SketchUp draws a dimension end of kind 0 at
the origin, whatever its point, so a writer gives a point kind 1); 1 a
point in space, the point its coordinates; 2 a vertex, the point zero;
4 an edge's midpoint, naming the edge with the point zero
(`anchors/dim-midpoint`, the Dimension tool's midpoint inference); 5 a
point on an edge, the point's x the edge parameter; 9 where two edges
meet (below); 10 an arc's center, naming the curve (**candidate**: seen
on a production model, where SketchUp draws that end at the arc's
center); 12 names no entity and holds an instance path, each step of
which names one instance (**candidate**: 24 anchors in 4 stream files
outside the corpus, one pinned by `corpus/real-files.sha256`; none in
the 2021+ saves counted in §16.13). What a kind 12 anchor attaches to
is not established; the path is kept.

A text or a dimension belongs to the entity list its own record is
written in. Two dimensions of one stream file outside the corpus hold
the persistent ids of two dimensions of another definition, so a reader
that places an annotation by its id moves it (**candidate**: one file;
`crates/skpwright/tests/diagnosis.rs`).

An anchor of kind 9 (dimensions of a production model) names two
entities, each with a path of three instances: two edges, the end of the
dimension where their lines meet. The production model's 2017 save and
its 2026 save name the same two edges through the same paths (the 2026
form in `0x520b` and `0x520c`, §16.13). The SketchUp web app does not
open a 2026 file holding a kind 9 anchor without its second entity, so a
writer that cannot name it leaves the annotation out. The
references in anchors and instance paths are object references
(§3.1) and escalate to `7F FF` + u32 on large store maps (§11). The
fields observed with only one value (arrow, alignment, bold, italic)
are paired by order and are **candidates**. Dimensions attach to model
geometry through their anchors and store no endpoint coordinates. An
instance path names the placing instances from the entity list the
annotation is in down to the entity's definition, as in the 2026
container (§16.13): `anchors/dim-second-instance` (a dimension drawn
between two corners of the second of two placements of one component)
holds a one-entry path on each anchor naming that second placement,
which is how a dimension on a definition placed more than once tells
its placement apart.
`text-font-height` (a SketchUp Make 2017 leader-text font set to a
model height, left at the 10 inches the dialog offers) holds a second
font with the u8 set; its twin's `0x5019` is 1 and `0x501a` 10.0.
`text-font-height-3in` sets that height to 3 inches: the f64 becomes
3.0 in both containers.

### 10.2 CText (schema 9) [§4k]

Leader text and screen text share one layout (`text.skp`,
`feature-pack`, `house-plus`; brackets as in §10.1):

```
preamble + drawbase                                              [0x07d0]
<font>            CSkFont object (inline or back-ref)            [0x55f9]
2 f64             screen position as fractions of the view       [0x55f2, 0x55f3]
<anchor>          as §10.1; kind 0 for screen text               [0x55f4]
3 f64             leader offset                                  [0x55f5]
3 f64             view direction when placed                     [0x55f7]
u32               leader: 0 none, 1 view-based, 2 pushpin         [0x55fd]
u32               1                                              [0x55fb] (candidate)
u8, u8            1, 0                                           [0x55f6, 0x55f8] (candidate)
u32               arrow (3 closed in every file)                 [0x55fa] (candidate)
u8                leader shown: 0 when hidden                    [0x55fc]
utf16             the text content                               [0x55f1]
u8                0
u32               1 in the leader-hidden pair, else 0 (candidate) [0x55fe]
```

`text-leader-hidden` (Entity Info ▸ Leader ▸ Hidden on the leader text
of `text.skp`) clears the leader-shown byte and sets the u32; the leader
kind keeps its value (2, pushpin). Its twin changes `0x55fc` and `0x55fe`
the same way (`Text::leader_hidden`).

The 11 bytes before the string are `01 00 00 00 01 00 03 00 00 00 01`
on every text with the default arrow and a shown leader; they hold the
arrow and the leader-shown byte, so a reader walks the fields rather
than searching for them.

### 10.3 Construction geometry [§4l, §4w]

**CConstructionPoint** (schema 0): preamble + drawbase + 3 × f64 position
+ 3 × f64 reference (tape-measure anchor) point + u8 [`0x426f`] (`01` in
the corpus instances, `guide-point-tape` among them, a point from the
Tape Measure; 0 in a third-party bathroom model's mid-definition points,
whose next entity's class-ref pins the extent; undecoded, carried as
`GuidePoint::flag`). In feature-pack.skp the
section plane's new-class record follows the u8 directly;
construction-point.skp's point is the last root entity, so a u32 reading
there only swallows root-tail zeros.

**CConstructionLine** (schema 1, guides): preamble + drawbase + 3 × f64
anchor + 3 × f64 unit direction + 2 × f64 line-parameter bounds (±1.0e30
exactly = the infinite-guide sentinel) + 4 bytes, zero in every file up
to 2017 (feature-pack.skp: the guide point's new-class record follows
directly). In releases 2018 to 2020 the first two hold the guide's dash
pattern, the u16 mask of §16.4's `0x426b`, and stay zero in a guide whose
pattern was never set: `corpus/2018/guide-stipple.skp` holds `33 33 00 00`
at 0x12575, `88 88` at 0x125ca, `f0 f0` at 0x1261f and `47 1c` at 0x12674.

**CSectionPlane** (schema 2): preamble + drawbase + 4 × f64 plane
(A, B, C, D), nothing after (releases 2018 to 2020 add a name and a
symbol, §14.5); the plane is in the owning entity list's local frame
(unit normal + offset, inches). The record carries no active
flag — an active and a deactivated plane serialize identically
(section-plane-deactivated.skp); which root plane cuts is the root tail's
first pointer (§4l). feature-pack.skp's plane
(0, 1, 0, 0) — the front face of the authored box — is followed directly
by a CText new-class record; in section-plane.skp and house-plus.skp the
plane is the last root entity and the four zero bytes behind it open the
root tail; a third-party house's mid-definition planes are followed
directly by the definition tail.

A definition's list names its own active plane the same way, in its
container's last pointer (§4). The plane a list names as active can
have persistent id 0, in the model's list or in a definition's
(**candidate**: 3 stream files outside the corpus, one pinned by
`corpus/real-files.sha256`, its plane in a definition). It is still the
list's active plane: the pointer names the object, not the id.

### 10.4 CImage (schema 1) [§4l]

The instance layout of §7.2: preamble + drawbase + an object pointer
to the image's definition (a back-ref word; the `7F FF` + u32 escape on
large maps) + the 13 × f64 transform + utf16 name (empty) + 16-byte
GUID, nothing after: in house-plus.skp the next root entity's new-class
record starts immediately behind the GUID. The pointer resolves to the
`CComponentDefinition` holding the image's face (feature-pack.skp's
"Image"), whose 2026 twin is the definition of kind 2 the `0x1f40`
placement refers to (§16.4, §16.5); the GUID is the placement's, equal
to the twin's `0x1968`.

### 10.5 Attribute dictionaries [§4s, §4t]

**CAttributeContainer** (schema 0): preamble + child objects until a null
tag. **CAttributeNamed** (schema 1): preamble + 4 bytes + utf16
dictionary name + entries `[utf16 key + type:u8 + value]` terminated by
an empty-string key, + u32.

A dictionary holds dictionaries of its own through its preamble. The
preamble's attribute pointer, null on a dictionary without children,
leads to a `CAttributeContainer` whose children are `CAttributeNamed`
objects, and each of those can hold a container in turn. The pointer
is the first thing in the body, so a dictionary's children are stored
before its own pid mask, 4 bytes, name and entries. `corpus/2017/attr-nested.skp`
holds three trees, each object inline at its first use:

| owner | objects, by the offset of the class tag |
|---|---|
| model | `outer` 0x24c9, its container 0x24cb, `inner` 0x24d0, its container 0x24d2, `leaf` 0x24d7 with a null pointer at 0x24d9 |
| top face | the face's container 0x120b2, `outer` 0x120b7, its container 0x120b9, `inner` 0x120be |
| material `attr-mat` | the material's container 0x25aa, `outer` 0x25af, its container 0x25b1, `inner` 0x25b6 |

In the model's tree `leaf` ends with its empty key at 0x24f9 and its u32
at 0x24fd, the null tag at 0x2501 ends the container of `inner`, and
only then come the pid mask of `inner` (0x2503), its 4 bytes (0x2504),
its name (0x2508) and its entry. The container of `outer` ends with the
null tag at 0x252d, before the name of `outer` at 0x2534.

A nested dictionary and the container that holds it have no persistent
id (pid mask 0), the 4 bytes are 0 and the u32 after the entries is 0:
in this file and in each of the 22,938 nested dictionaries of 6 files
outside the corpus, saved by releases 2015 to 2017. A top-level
dictionary's u32 can be 1 (this file, 0x24c5, the dictionary before
`outer`). The deepest nesting in those files is three levels below the
owner's own dictionaries.

Value types: `0x00` nil (no bytes), `0x04` i32, `0x05` f32 (the
`Print.*` keys of a model's print settings), `0x06` f64, `0x07` bool
(u8), `0x09` u32 seconds since 1970-01-01 UTC (the `ShadowTime`,
`SunRise` and `SunSet` keys of a `ShadowInfo` dictionary: a third-party
bedroom holds 2002-06-21 13:30, SketchUp's default shadow time, in each
of three definitions), `0x0A` utf16 string, `0x0B` typed array (u32
count, then per element a type u8 + value, recursive), `0x0C` an 8-byte
scalar, `0x11` a 3 × f64 point/vector (a plugin dictionary on a
third-party house), `0x12` a 3 × f64 direction (the `SunDirection` of
a `ShadowInfo` dictionary, a unit vector).

`0x14` is 13 × f64 (104 bytes after the type byte). **Candidate**: 1
stream file outside the corpus holds one, a release 8 file
(`{8.0.11752}`), under the key `Transform` of a dictionary named
`Paste`. The values are `1 0 0 0 1 0 0 0 1`, then 10.83, 7.223 and −0.63
(rounded), then 1.0: the shape of an instance transform (§7.3), nine
values of a row-major 3×3, three of translation and a scalar. The matrix
is the identity, so the order of the nine is not shown, and neither is
the unit of the three or the meaning of the thirteenth. Of 7,947 stream
files outside the corpus 8 hold a dictionary named `Paste`, and this is
the only value of the type in any of them; no committed file holds one.
The reader takes the type at every stream release. The writer writes it
from release 8 and leaves it out below, with a note; that releases
after 8 hold it is unwitnessed, and no SketchUp has opened a written
file that holds one. The 2026 container has no known record for it
(§16.8).

Dictionaries carry model options (units, snap settings), geo-location,
and dynamic-component parameters.

### 10.6 View records

**CThumbnail** (schema 1): preamble + CCamera object + nullable CDib.
Every definition ends with one (§7.1): a component's holds a PNG or
JPEG and the camera it was rendered with; a group's or an image's — and
some components' — holds no image and the camera of an empty view (at
(0, 0, 1) looking along +Z, up +Y, 30° field of view). The document's
own camera (§4) is the **saved view** (it matches the COLLADA export's
"Last_Saved_SketchUp_View" camera). **CCamera** (schema 5): no preamble — 137 raw bytes,
u16 (1), utf16 description, 33-byte tail. Each field is the 2026
camera record in brackets (§16.9):

```
body +0    3 f64   eye            [0x34bd]      tail +0   f64  image width, 0 unset [0x34c9]
     +24   3 f64   target         [0x34be]           +8   u8   two-point perspective [0x34ca]
     +48   3 f64   up             [0x34bf]           +9   f64  2D zoom (1.0 unzoomed) [0x34cb]
     +72   f64     [0x34c0] (1.0; 0 in a thumbnail)  +17  f64  2D pan x [0x34cc]
     +80   f64     [0x34c1] (1000.0; 0 in a thumbnail) +25  f64  2D pan y [0x34cd]
     +88   u8      perspective    [0x34c2]
     +89   f64     field of view, degrees [0x34c4]
     +97   f64     parallel-projection view height [0x34c3]
     +105  24 bytes (zero in every observed camera)
     +129  f64     aspect ratio the view is held to; 0 = the window's [0x34c5]
```

SketchUp Make 2017 pairs switching to parallel projection and to
two-point perspective pin `+88`, `+97` and tail `+8`. In two-point
perspective the Pan and Zoom tools move the image in 2D:
`camera-two-point-pan` stores the pan (−0.1042, −0.0590, fractions of
the view) at tail `+17`/`+25`, `camera-two-point-zoom` the zoom 0.8182
at tail `+9`, and their twins the same values in `0x34cc`/`0x34cd` and
`0x34cb`. Match Photo holds the view to its image's aspect ratio:
`match-photo` stores 1.3333 (640 × 480) at `+129`, its twin in
`0x34c5`. The document camera of every corpus model decodes to its
2026 conversion's values field for field. Scene records (`CViewPage`) are in §10.10.
A camera's up vector need not be square to its line of sight: 8 stream
files outside the corpus, all of release 7.0, hold one that leans by
more than 1e-3 in the dot product of the two unit vectors (**candidate**;
one pinned by `corpus/real-files.sha256`). The reader keeps the vector
as stored. A writer squares an up vector that leans by more than 1e-3,
which is what SketchUp makes of one on opening; the stream writer
writes the stored vector back while the camera is as read (§16.16 has
the 2021+ case).
**CRelationship** (schema 0): see §7.1.

### 10.7 Rendering options

The document's display settings (the `CRenderingOptions` object,
**candidate** attribution) follow its current-view CCamera (§10.6):
after the camera's 33-byte tail comes an entity preamble (§5.1:
`00 00 00` on every authored file; a release-17.0 component carries a
renderer plugin's dictionary there) and then fixed fields at these
offsets from that point
(+0). Each field is the 2026 rendering-option record in brackets
(§16.10), which gives its meaning:

| offset | type | field | offset | type | field |
|---|---|---|---|---|---|
| +0 | u32 | face style [`0x733d`] | +109 | u32 | [`0x7364`] |
| +4 | u8 | X-ray [`0x733e`] | +113 | u32 | edge type [`0x7342`] |
| +5 | u8 | material transparency [`0x733f`] | +117 | u8 | model axes [`0x7343`] |
| +6 | u8 | jitter [`0x734b`] | +118, +119 | u8 | [`0x7344`], [`0x7345`] |
| +7 | u32 | edges [`0x7341`] | +120 | u8 | guides hidden [`0x7346`] |
| +11 | RGBA | background [`0x7357`] | +121 | RGBA | sky [`0x7365`] |
| +15 | RGBA | edge color [`0x7358`] | +125 | u32 | [`0x7366`] |
| +19 | RGBA | selected [`0x7359`] | +129 | RGBA | ground [`0x7367`] |
| +23 | RGBA | guides color [`0x735b`] | +133 | u8 | sky shown [`0x7368`] |
| +27 | u8 | shadows displayed [`0x6599`, §16.11] | +134 | u8 | ground shown [`0x7369`] |
| +28 | u8 | component axes [`0x7349`] | | | |
| +29 | u8 | color by layer [`0x7347`] | +135 | u8 | ground from below [`0x736a`] |
| +30 | u8 | textures [`0x7340`] | +136 | u32 | ground transparency [`0x736b`] |
| +31 | u32 | edge color mode [`0x7348`] | +140 | RGBA | active section [`0x7370`] |
| +35 / +36 | u8 / u32 | extension / length [`0x734d` / `0x734e`] | +144 | RGBA | inactive section [`0x7371`] |
| +40 / +41 | u8 / u32 | profiles / width [`0x734f` / `0x7350`] | +148 | RGBA | section cut [`0x7372`] |
| +45 / +46 | u8 / u32 | depth cue / width [`0x7351` / `0x7352`] | +152 | u32 | section cut width [`0x7374`] |
| +50 / +51 | u8 / u32 | endpoints / length [`0x7353` / `0x7354`] | +156 | u32 | section bits [`0x7375`] |
| +55 | 1 byte | undecoded | +160 | u32 | transparency quality [`0x7377`] |
| +56 | u8 | hidden geometry [`0x7380` and `0x7381`] | +164 | u8 | [`0x7379`] |
| +57 | 4 bytes | undecoded | +165 | f64 | [`0x737a`] |
| +61 | RGBA | front face [`0x735c`] | +173 | u8 | [`0x737b`] |
| +65 | RGBA | back face [`0x735d`] | +174 | RGBA | locked [`0x735a`] |
| +69 | f64 | fade rest of model [`0x736c`] | +178 | u8 | watermarks [`0x735e`] |
| +77 | f64 | fade similar components [`0x736d`] | +179 | f64 | [`0x7378`] |
| +85 | u8 | hide rest of model [`0x736e`] | +187 | u8 | back edges [`0x7356`] |
| +86 | u8 | hide similar components [`0x736f`] | +188 / +189 | u8 / f64 | background photo / opacity [`0x737c` / `0x737d`] |
| +87 | u8 | fog [`0x735f`] | +197 / +198 | u8 / f64 | foreground photo / opacity [`0x737e` / `0x737f`] |
| +88 | RGBA | fog color [`0x7360`] | +206 | 8 bytes | undecoded (`00 00 00 00 01 00 00 00`) |
| +92 | u8 | fog uses background [`0x7361`] | | | |
| +93 / +101 | f64 | fog start / end [`0x7362` / `0x7363`] | | | |

The f64 at +179 is 0.5 in 2015 and 2016 saves and 0.65 in 2017 saves
of one model (§14). The u32 at +113 is 1 under a sketchy-edge style and
0 otherwise: `corpus/2017/style-sketchy.skp` holds 1 at 0x2a36 and
`corpus/2017/box.skp` 0 at 0x2249, and their 2026 twins hold `0x7342` 1
and 0 (the record at 0x54b in both).

A fog color of four zero bytes is one never chosen:
`corpus/2017/box.skp` holds `00 00 00 00` at 0x2230. SketchUp Make
2017's content dumps (`corpus/truth`) report the background color for
it while fog uses the background, 204, 204, 201 for `box` and 18, 52,
86 for `pairs/make2017/style-background-color`. With fog not using the
background and no color chosen (`pairs/make2017/style-fog-on-usebg-off`)
the dump reports 204, 204, 201 too, which is that file's background, so
whether that is the background or a fixed default is a **candidate**.

Evidence: each position was found by a one-change pair saved in
SketchUp Make 2017 (Styles, Fog, View ▸ Component Edit, Model Info ▸
Components), and all 64 fields decode to the same values as the
2026 records in the web app's conversion of every such pair (54
one-change pairs) and of `box`, `feature-pack`, `house-plus` and
`theater`. The section-fill settings
(`0x7373`, `0x7376`) have no 2017 counterpart.

### 10.8 Styles and watermarks

A **CSkpStyle** (schema 1) body is a keyed item list, the 2017 form of
the 2026 style document (§16.14):

```
preamble         §5.1, `00 00 00` in every observed file
16 bytes         GUID (carried over as 0x6b6d)
utf16            empty in every observed file
u32              3 in every observed file
utf16            name
utf16            description
u32 N            item count (47 in every 2017 corpus style, 49 in `corpus/pairs/probe/style-f32-8.skp`)
N × item         u32 item id | u32 value count | value × count
value            u32 type | payload: 1 → u8, 4 → u32, 5 → RGBA, 6 → f32, 7 → f64
```

Item ids and value types are the 2026 `<sty:item id>` and
`<t:variant type>` of the same setting; a color is a u32 of its RGBA
bytes (type 4) in the corpus and four bytes (type 5) in styles of older
origin. Type 6 is a four-byte float: items 8102 and 8103 (ambient
occlusion distance and intensity, §16) hold it in a file a newer release
wrote as release 8; `corpus/pairs/probe/style-f32-8.skp` adds those two items
(2.5 and 0.8) after the last item of `box.skp`'s style, and a third-party
file with the same items (10.0 and 0.0) was the first observed. Item 1013 holds the strokes of a sketchy-edge style in a
layout of its own:

```
u32  1013
u32  2            the count of the two numbers
f64               dropout length (0.0–0.02 observed)   [dropoutLength]
f64               fade factor (1.0–2.1 observed)       [fadeFactor]
u32               width: 8, 12, 16 or 24; the height of the images
                  in most styles                       [width]
u8                halo on                              [useHalo]
u32               halo length, 1–10 observed           [haloLength]
u32  variants     the images stored for each length: 1, 2 or 3 [numProtos]
u32  count, count × u32    the stroke lengths in pixels, ascending
                           (8, 16, 32 … 512)
u32  count, count × <pointer>   CDib objects (PNG), variants × lengths:
                           the variants of the first length first, each
                           as wide as its length
```

Brackets name the attribute of the 2026 style document's `<nprEdge>`
(§16.14) that holds the same value: `style-sketchy` (the "Marker Thin"
style of SketchUp Make 2017's Sketchy Edges collection applied to
`box.skp`) and its twin agree field for field, and the twin stores the
images as `Stroke_<variant>_<length>.png` in the image order above.
Eleven styles of two local production files hold the item too. The
2026 document adds items 1016, 4007, 7015–7018 and 8100–8107. A 2017
file a later SketchUp saved holds some of them too, in id order among
the others: 1016 (u8 1) after 1015, and 7015 (u8, section fill) and
7016 (u32 color) after 7014, in the styles and the current settings
of two local production files. A `Model` keeps every item the
rendering options do not name as `Style::items`, by id and typed value,
and writes it back to either container.

Every style of the committed 2018 to 2020 files holds items 4007, 7015
and 7016, at `00 00 00 00`, `00` and `00 00 00 ff` while unset; the
writer gives a style without the setting these values at those releases.
No committed file of releases 3 to 2017 holds item 4007. The writer
writes a set horizon color at those releases too, where they hold styles
(**candidate**: no committed file shows what SketchUp of those releases
does with the item).

Item 5001 (the watermark list) holds object references instead of typed
values: each non-null reference is a CWatermark, and a single null
reference marks the model. The entries before it are background
watermarks and the entries after it are overlays. The value count
includes the null, and it is 0 when the style has no watermarks. The
2026 list (`<wmlist>`, type 13) keeps the same order and writes
the null as `<screenimage name="<MODEL SPACE>"/>`.

The style manager stores, in order (§4):

- a u32 style count and that many CSkpStyle records;
- a reference to the active style;
- a CSkpStyle holding the current settings. In every committed file
  its GUID and name are the active style's, and it becomes the 2026
  `0x697b` (`<name>_1`). It is a record of its own: in 187 stream files
  outside the corpus, each listing one style, its GUID is neither that
  style's nor the active style's, in 8 its name differs and in 1 its
  strokes (**candidates**, four files pinned by
  `corpus/real-files.sha256`);
- a u32 that is 1 while the current settings differ from the saved
  active style (an edit or an added watermark) and 0 once the style is
  updated;
- the current view's watermark list: a u32 count and that many
  references, laid out as item 5001.

A style that a scene (`CViewPage`) references first appears inline in
that scene record (`feature-pack`, `house-plus`), and the manager list
refers back to it. A watermark is written in the first style that
lists it; a watermark whose image another already holds refers back to
that image.

A **CWatermark** (schema 1) body; brackets give the 2026
`<screenimage>` attribute and `0x2ee0` record (§16.14):

```
preamble         §5.1; a persistent id on a third-party component
u8               0 in every observed file
utf16            source file path          [info_filename, 0x2ee1]
u32              UNIX time the image was loaded [info_time, 0x2ee3]
u32              position: 3×3 grid, row-major from top left, 4 = center [position, 0x2ee5]
u8               tiled                     [tiled, 0x2ee7]
u8               stretched                 [stretched, 0x2ee8]
u8               keep aspect ratio         [maintainAR, 0x2ee9]
u8               background                [background, 0x2eea]
u8               create mask               [intensForAlpha, 0x2eec]
f64              blend                     [alphaScale, 0x2eed]
f64              scale, 0–1 (the wizard's 0–100 slider) [scale, 0x2eeb]
utf16            name                      [name, 0x2ee4]
CDib             the image (§8.2); watermarks of the same image share one object
```

Tiled and stretched both 0 means positioned. The conversion derives
the 2026 fitting type (`0x2eee`: 0 tiled, 1 stretched,
2 positioned) and stretch type (`0x2eef`: 1 = stretched with its aspect
ratio kept), and it clears keep-aspect-ratio outside stretched mode,
where the wizard hides the control.

The list position orders a watermark, not its background byte. In 18
stream files outside the corpus a record's byte disagrees with the side
of the model marker its list puts it on, 19 records in all
(**candidate**: no committed file). The reader takes the side from the
list and keeps the byte as stored.

Two watermarks that agree in every field but the load time are two
records. `corpus/2017/watermark-times.skp` holds such a pair, one in
each of two styles, made from `watermark-source.png`: the load times
are `0x6b30bd98` at 0x11c21 and `0x6b30bd19` at 0x129f9, 127 seconds
apart, and position, flags, blend, scale and name are equal. 13 stream
files outside the corpus hold such a pair too, one of them pinned by
`corpus/real-files.sha256`. Seven more stream files outside the corpus
hold separate records that agree in every field, the load time and the
persistent id included: 22 records beyond the first of their kind. In
one of the seven, three of those records each hold their own copy of
the image. In five other files, records of one name and image hold
different persistent ids. Neither the fields nor the id says whether
two list entries are one record; the reference does. In one of the
seven the current view's own list names the saved style's record, and
the current style names an equal record of its own (**candidates**: no
committed file). A list that holds only the model marker says what an
empty list says; 43 files write it so.

Evidence: SketchUp Make 2017 pairs that create a style, update a style,
and add watermarks through the wizard, with one setting changed in each
(background, blend, mask, aspect ratio, tiled and positioned scale, and
grid positions 1, 3, 5 and 9). One file holds two overlays and another
holds an overlay and a background. The style-creation and style-update
pairs pin the manager's layout. The web app converted 85 SketchUp Make
2017 pairs (every pair behind §10.7–§10.10) plus `box`,
`feature-pack`, `house-plus` and `theater`. In every conversion, the
current-settings record and the active style decode to both 2026
style documents value for value (8,188 values plus each watermark
list), because the conversion copies the current settings into the
saved style. The watermark fields equal the converted
`<screenimage>` attributes in all 14 watermark pairs.
`tools/skptool.py styles` prints these records.

### 10.9 Shadow info

The document's shadow settings, and those of each scene that saves
them (§10.10), are one fixed record. Brackets give the 2026 shadow
info field (§16.11):

```
3 bytes          00 00 00 in every observed file
u32              date and time, UNIX seconds      [0x6591]
u8               daylight saving                  [0x6592]
utf16            city                             [0x6593]
utf16            country                          [0x6594]
f64              longitude                        [0x6595]
f64              latitude                         [0x6596]
f64              time-zone offset, hours          [0x6597]
3 f64            north direction, (0, 1, 0) unless turned [0x6598]
u8               north direction displayed        [0x659a]
u8               shadows on faces                 [0x659b]
u8               shadows on the ground            [0x659c]
u8               shadows from edges               [0x659d]
u32              light, 0–100                     [0x659e]
u32              dark, 0–100                      [0x659f]
u8               use the sun for shading          [0x65a0]
u8               0 in every observed scene's record; absent from the
                 document's
```

Whether shadows are displayed is rendering-options byte +27 (§10.7),
not part of this record. The document's own record is the first in the
file; the scene list's preamble follows its use-the-sun byte (§4). In
`corpus/2020/settings-dictionaries.skp` the dictionary of that
preamble starts where a scene's record holds its last byte (the entry
value `pages` at 0x126f3), and the record's own dictionary sits in its
leading three bytes, its preamble (`shadow` at 0x12655).

Evidence: SketchUp Make 2017 pairs from the Shadows panel (date, time,
light, dark, use sun for shading, and with shadows displayed: on faces,
on the ground, from edges) and View ▸ Shadows. Across the web app's
conversion of every 2017 pair and of `box`, `feature-pack`,
`house-plus` and `theater` (89 files), each field equals its 2026
counterpart (1,424 values). The daylight-saving byte, the north vector
and the north-displayed byte are pinned by a probe: a 2017 file written
with each set (1, (0.6, 0.8, 0), 1) converts in the web app to `0x6592`
1, `0x6598` (0.6, 0.8, 0) and `0x659a` 1, and the web app draws the
turned north line. Their meanings follow the `TempShadowInfo` keys
(`DaylightSavings`, `NorthAngle`, `DisplayNorth`, §16.11) and, for
`0x659a`, the web app's True North toggle, which sets it.

### 10.10 Scenes

A scene (**CViewPage**, schema 12) body stores only the properties the
scene saves. The u32 flags select them:

```
preamble         §5.1, `00 00 00` on authored files
utf16            name                               [0x6f55]
utf16            description                        [0x6f56]
u32              properties saved                   [0x7149] (bits as §16.15)
if bit 1:  CCamera object (§10.6)                   [0x714a]
if bit 2:  preamble | the 206 rendering fields at §10.7's +0…+205 [0x714d]
           | CSkpStyle reference (§10.8)            [0x714c]
if bit 4:  shadow info (§10.9)                      [0x714e]
if bit 8:  axes, 110 bytes                          [0x714f]
if bit 16: u32 n | n object references             [0x714b]
if bit 32: u32 n | n object references             [0x7150]
if bit 64: u32 n | n object references             [0x7151]
u8               included in animation              [0x7152]
f64              the page's own transition time, −1 for the   [0x7154]
                 model's (3.0 and 4.0 in 2027's 2020 saves of
                 pages so set; `corpus/2020/page-times.skp`)
f64              the page's own delay, −1 for the model's      [0x7155]
<pointer>        the scene's matched photo: null, or a CBackgroundImage
                 object (Match Photo, below)
u8, u8           thumbnail flag; thumbnail inline   [0x7157]
if 01 01:  u8 (1) | u32 length | PNG image          [0x7158]
```

For releases 2018 to 2020 the writer derives the word of §16.15: bit
512 on every page, and bits 128 and 256 beside bit 16, the two that
split hidden geometry. A file need not hold them: in 8 stream files
outside the corpus, labeled `{18.0.x}` and `{20.0.0}`, a scene holds
127 where that derivation gives 1023, or 1 where it gives 513
(**candidate**; one file pinned by `corpus/real-files.sha256`). The
reader keeps the word as stored.

**CBackgroundImage** (schema 10), the photo of a Match Photo scene:

```
<preamble>
<string>         the path the image was loaded from         [0x2af9]
u32  0                                                      [0x2afa]
<pointer>        CDib: the image                            [0x2afb > 0x2328]
u32, u32         the image's width and height in pixels     [0x2afc, 0x2afd]
u32  0                                                      [0x2afe]
u32              a time, UNIX seconds                       [0x2aff]
u8   1                                                      [0x2906]
f64  1.0         a scale                                    [0x2907]
u32  count, count × 3 f64   points in the image: x and y from 0 to 1,
                 and 0.0; 12 in the files observed (the ends of the
                 perspective bars and of the horizon among them) [0x2908]
36 bytes         zero: 3 f64, f64, u32                      [0x2909, 0x290a, 0x290b]
```

Brackets give the 2026 record (§16.15). `match-photo` (Camera ▸ Match
New Photo on `box.skp` with a 640 × 480 PNG, accepted as placed) and
one local file hold the object; the twin of `match-photo` holds every
field with the same value. Which point is which, and the constant
fields, are not decoded.


The flags `01 00` and `00 00` store no image: the five scenes of a
production model carry `01 00` and nothing after it. The first byte is
therefore a flag of its own and does not say whether an image follows.
It equals the 2026 record `0x7157` in the three pairs read
(**candidate**): `scene-no-camera.skp` holds `00 00` at 0x12937 and its
twin `0x7157` 0 at 0x1c721, `match-photo.skp` and its twin hold 0 too,
and `scene-properties.skp` holds `01 01` at 0x129f9 and its twin 1 at
0x1c832. The flag is not always 1 beside an image either: one confirmed
save outside the corpus holds `0x7157` 0 in scenes with a thumbnail.
(The reference
that follows the last scene is the document's selected scene, §4; an
earlier reading took it for a shared thumbnail.)

The axes are a drawing element: a preamble with a null attribute
pointer and pid mask 0, then a drawbase (§5.2). Next come the origin and
the x, y and z axis directions (4 × 3 f64, `0x4651`–`0x4654`), and a u8
that on a scene's axes equals the scene's "model axes" rendering option
(§10.7, byte 117) and is 0 on the model's. SketchUp Make 2017 trusts
the byte: a file whose scenes carried 1 beside a rendering option of 0
came back from a re-save with both set (a five-scene model with the
axes hidden). Where a scene saves no rendering options the byte follows
the model's option (1 in a matched-photo model showing its axes). Bits
128 and above add no fields. The three
lists match the 2026 id lists in length. The bit-16 list holds the
hidden entities (**candidate**), the bit-32 list the hidden layers
(references to CLayer objects: 1, 3, 3 and 4 in a third-party bathroom
model's four scenes, matching its conversion's `0x7150` lists), and the
bit-64 list the active section planes. The scenes added through the Scenes
panel in these pairs save bits 1–64 only and store no thumbnail. The
2026 scene record omits the same fields when their property is not
saved.

Evidence: SketchUp Make 2017 pairs from the Scenes panel. Each clears
one more property than the previous one (camera, shadow, active section
planes, axes, animation, style and fog; the panel keeps the choices for
the next new scene). Further pairs add a scene without its
hidden-geometry or visible-layer property, add one with a description,
and add one with shadows displayed. With the scenes of `feature-pack`
and `house-plus`, every field of all 13 scenes decodes to the web app's
conversion (985 checks), including the hidden-entity and
section-plane lists.

### 10.11 Document tail and annotation defaults

The document's shadow record (§10.9) is followed by a u16 (0 in every
observed file), the u32 scene count and the scene records (§10.10).
After them — or directly after the count when the model has none — the
document continues (§4 lists the whole tail):

```
object ref       the selected scene (null when there is none)
110 bytes        the model axes, laid out as a scene's (§10.10)    [0x01fc]
70 bytes         0 in every observed file
object           CSkFont: the default dimension font                [0x5fb5]
61 bytes         dimension defaults                                 [0x5fb4]
object ref       CSkFont: the default leader-text font              [0x57e5]
22 bytes         text defaults                                      [0x57e4]
object ref       CSkFont: the default screen-text font              [0x57e6]
3 bytes          0 in every observed file
u32 n, n refs    the fonts (one, the dimension font, in every corpus file)
pointer, 3 bytes  the current view's matched photo, null in every
                 observed file but a Match Photo view's (§4), then 0
```

The font objects are the usual archive objects: an inline CSkFont on
first appearance (inside the first text or dimension of the file that
uses it), a back-reference afterwards, or null. Within the fixed
blocks:

| block | offset | type | field |
|---|---|---|---|
| dimension defaults | +0 | u8 | text aligned to the dimension line [`0x5fb6`] |
| | +14 | u32 | arrow: 0 none, 1 slash, 2 dot, 3 closed, 4 open [`0x5fbb`] |
| | +22 | u8 | Expert Dimension Settings ▸ Highlight non-associated dimensions [`0x5fbd`]: on, SketchUp prefixes the text of a dimension not anchored to vertices with `~` and highlights it in the color at +23 [`0x5fbe`] (255, 0, 0 by default) |
| | +27 | u8 | Show radius/diam prefix, 1 by default [`0x5fbf`] |
| | +28 | u8 | Hide when foreshortened [`0x5fc0`] |
| | +37 | u8 | Hide when too small [`0x5fc2`] |
| | +46 | RGBA | color [`0x5fc4`] |
| | +54 | u32 | text position: 0 above, 1 centered, 3 outside [`0x5fc6`] |
| text defaults | +0 | u32 | leader: 1 view based, 2 pushpin (the default) [`0x57ea`] |
| | +9 | u32 | arrow, same values [`0x57e7`] |
| | +14 | RGBA | leader text color [`0x57ec`] |
| | +18 | RGBA | screen text color [`0x57ed`] |

The other bytes of both blocks are undecoded: among them the f64 at +29
(0.6) and at +38 (10.0) of the dimension defaults, each after one of the
two hide switches, which the dialog's sliders beside those switches did
not change when moved from the keyboard. After the style
manager's watermark list (§10.8) come a u32 (0) and the byte of Model
Info ▸ Rendering's anti-aliased textures [`0x020c`] — byte 12 after
the current settings' style record in a file without watermarks. The
classification schemas close the file (§4). Model Info ▸ Animation and
Geo-location write attribute dictionaries (§10.5): `ShowTransition`,
`TransitionTime`, `SlideTime`, `LoopSlideshow`, and `UsesGeoReferencing`
with `Latitude` and `Longitude` in degrees (§16.12).

Evidence: SketchUp Make 2017 pairs from Model Info's Dimensions (align
to the line, color, both endpoints, text above and centered; aligned with
the position left at its default, Outside, in `dimension-defaults-outside`,
and set to Above in `dimension-defaults-above`); for +22, a user's house
model carrying 1 whose dimensions anchored at edge midpoints and free
points show `~` in SketchUp, where a copy with that one byte cleared
shows none of them, and its 2026 save carrying `0x5fbd` 1; Text (both
endpoints, both colors), Rendering, Components, Animation and
Geo-location pages, each converted by the web app; every decoded value
equals its 2026 record. The text endpoint "Closed Arrow" is the
default (arrow 3), so that pair changes nothing. SketchUp 2027 pairs
from Model Info ▸ Text (Leader: View Based) and Expert Dimension
Settings (each switch alone), saved in both containers: in the 2026
container `corpus/2027/n-text-leader-viewbased.skp` (`0x57ea` 1 at
0x10a8 of `model.dat`), `n-dim-no-prefix` (`0x5fbf` 0 at 0x1132),
`n-dim-hide-foreshortened` (`0x5fc0` 1 at 0x1139), `n-dim-hide-small`
(`0x5fc2` 1 at 0x114e) and `n-dim-highlight` (`0x5fbd` 1 at 0x1121),
each changing that record alone; in the stream container the four
leader and expert changes together, `corpus/2020/annotation-defaults.skp`
(dimension defaults from 0x12696: +27 0 at 0x126b1, +28 1 at 0x126b2,
+37 1 at 0x126bb; text defaults from 0x126d5, leader 1) and
`corpus/2019/annotation-defaults.skp` (0x12672, 0x12673, 0x1267c,
0x12696), against the same model's other 2019 and 2020 saves
(`settings-dictionaries.skp`, `edge-dashes-off.skp`), which hold the
defaults; the one-change 2026 files tell the four bytes apart.
`corpus/5/box.skp` holds the leader 2 at the start of its
18-byte text defaults (0xf8fc).

### 10.12 CDimensionRadial (schema 2)

The Dimension tool on an arc's or a circle's edge draws a radial
dimension (`dimension-radius-arc` on `arc.skp`, `dimension-radial` on
`circle.skp`; brackets: the 2026 record, §16.13):

```
preamble + drawbase   (the material slot binds the dimension color)  [0x59d8 > 0x07d0]
utf16                 text override (empty = automatic text)   [0x59d9]
<font>                CSkFont object                           [0x59da]
u8                    text aligned to the line                 [0x59db]
u32                   arrow                                    [0x59dc]
object reference      an edge of the measured arc or circle    [0x5dc1]
f64                   the leader's angle on the curve, radians [0x5dc3]
f64                   the leader end's offset from the curve   [0x5dc4]
u8                    1 a diameter (the circle), 0 a radius (the arc) [0x5dc5]
14 f64                only when the edge reference is null: an arc,
                      laid out as a CArcCurve's (§6.4)
```

The reference names a `CEdge`, not the curve: the circle's measured
edge keeps its persistent id 4772 in both containers. The two f64 place
the leader. The first is an angle `a` in the frame of the edge's arc
curve, from its x axis towards its y axis (§6.4); the second, `b`, is
negative outward. The leader end lies on that radius at `r − b` from
the center:

```
end = center + (r − b) · (cos a · x̂ + sin a · ŷ)
```

The 2026 conversion counts that point in the container's bounds
(§16.4). The values are 1.4028 and −76.546 on the circle and 0.7083
and −92.406 on the arc, whose ends are (−94.876, 16.089) and (−65.446,
72.919) inches: the circle's end gives the bounds' minimum x, the arc's
its minimum x and maximum y, as SketchUp wrote them. `dimension-radial-2`,
authored after the rule was found, reads 4.3711 and −79.211; the rule
puts its end at (93.191, −33.103), and its twin's bounds reach exactly
there. A radial dimension lives in the entity list like a linear one;
each of these files ends its root list with it.

A radial dimension whose edge reference is null holds an arc in the
edge's place: after the diameter byte come the 14 f64 of a `CArcCurve`
(§6.4), in inches in the frame of the dimension's entity list. From the
edge reference:

```
+0    00 00    the null edge reference
+2    f64      the leader's angle
+10   f64      the leader end's offset
+18   u8       diameter or radius
+19   3 f64    center
+43   3 f64    normal
+67   3 f64    x axis, scaled by the radius
+91   f64      start angle
+99   f64      end angle
+107  3 f64    y axis
+131           the next record
```

No corpus file holds such a record. The counts are over a collection
of stream files outside the corpus (not the 267 pinned saves, which
are of the other container). 90 of its files hold radial dimensions,
309 records, and the grammar reads each file whole. 249 records name an
edge. 60, in 26 files of releases 7 to 20 (`{7.1}` to `{20.0}`), have a
null edge and this layout.

In 42 of the 60 (21 files, releases 7, 8 and 14 to 17) the arc is not
the default one described below. 40 of them have a positive radius, a
unit normal and `y = normal × x` to within 1e-6. One has radius 0 and
both axes zero with a center off the origin, normal +z and angles 0 and
2π. One has a y axis whose length differs from its x axis's. Neither a
positive radius nor `y = normal × x` is therefore a rule of the record.

One more such record is in a third-party 2017 model that is not in the
collection (`{17.1.173}`, 920,694 bytes, the dimension in a component
definition's entity list; the record at 0x981be, after the class
definition at 0x981a5): pid 2761, edge `00 00` at 0x981d7,
leader (1.0249, 0.6626), radius byte 0 at 0x981e9, then from 0x981ea
the 14 f64: center (0.7330, 0, 1.7550), normal (0, 1, 0), x axis
(0, 0, 4), angles 0 and π/2, y axis (4, 0, 0). This is a quarter arc
of radius 4, and `y = normal × x` holds. The 14 f64 span 112 bytes,
0x981ea to 0x98259, so the next record, a `CDimensionLinear`, starts
at 0x9825a, the byte after the 14th f64 (at 0x98252).

With a null edge the arc may be the default one: center (0, 0, 0),
normal (0, 0, 1), x axis (0, 0, 0), angles 0 and 2π
(`18 2d 44 54 fb 21 19 40`), y axis (0, 0, 0), so radius 0. Every zero
is positive zero, and the 112 bytes are the same in all 18 such
records. They are in 8 stream files outside the corpus, releases 8 to
20: one labeled `{8.0.4811}` (1 record), three `{16.0.19912}` (2
each), and one each of `{16.1.1451}` (4), `{17.2.2555}` (2),
`{17.3.116}` (4) and `{20.0.363}` (1). The three `{16.0.19912}` files
hold the same two leaders, and the `{16.1.1451}` and `{17.3.116}` files
the same four, so the 18 records are 10 distinct ones. Their leader
values are finite and non-zero (angles 0.018 to 5.99, offsets −0.83 to
5.77), and the diameter byte takes both values. Three of the 8 files
also hold a null-edge record with another arc. A default arc has no
axes for the leader's angle to turn in, so the rule above places no
leader end.

Every radial dimension of the corpus (`dimension-radial`,
`dimension-radial-2`, `dimension-radius-arc` and `annotation-order` of
every release) names an edge and holds no arc. Read without the arc,
the 112 bytes after the diameter byte were taken for records.

In the `{17.1.173}` model the dimension's list holds no edges. The
group that holds it is placed at (−0.7330, 0, −1.7550) inches, which
puts the arc's center on the origin of the list that places the group.
Three component definitions of the model hold quarter arcs of radius 4
centered on their own origin, with the same normal, x axis and angles.
That arc is therefore likely a copy of an arc in another entity list,
which the edge reference cannot name: it has no instance path (unlike a
linear dimension's anchors, §10.1). Which edit leaves a dimension
without its edge, when SketchUp stores the default arc, and how the
2026 container stores either (no `0x5dc2` has been seen) are not known.
The layout is a **candidate**: no committed file holds a null edge, and
a test holds the rule on a file made from `dimension-radius-arc`.

### 10.13 CPolyline3d (schema 0)

The Freehand tool with Shift held draws a 3D polyline, a chain of
points that is not model geometry (`polyline3d`, a stroke on `box.skp`):

```
preamble + drawbase                                             [0x4844 > 0x07d0]
u32 n, n × 3 f64      the points, inches                        [0x4845]
```

The twin stores the same eight points. (The Line tool's polylines are
plain edges, `polyline.skp`.)

## 11. Scale escalations [§4t]

Behaviors that only appear once the store map or pid space grows:

- Object/class references to slots ≥ 0x7FFF use the `FF 7F` big-tag
  escape + u32 (§3.1).
- So does the pointer to a definition's active layer, which earlier
  readings took for a u16 field with its own escalation (§5.3).
- String records escalate their length field at 255 characters (§2.1).
- Pids beyond 0xFFFF store three or four bytes under the presence mask
  (§5.1).

A reader validated only on small files will pass every minimal test and
still fail on real models unless these four paths are exercised.

## 12. Template content [§4m]

Every save from the default 2017 template seeds ~1,400 entities (the
template's scale-figure component) before any user drawing. Template
content is ordinary model content: it parses identically, its definitions
simply have no placed instances when unused. Parsers must not bake in
template-specific constants (pid baselines, fixed class tags, fixed slot
bases).

## 13. Persistent-id space

Pids are u32 in practice (up to 24 bits observed), allocated globally
with jumps (§5.1). Consecutive drawn entities usually get consecutive
pids, which minimal-pair authoring exploits, but nothing in the format
guarantees it.

## 14. Version scope

### 14.1 Releases and the base layout

A file names its release in the header version string (§2): `{3.0.1}` …
`{8.0.1}`, `{13.0.1}` … `{16.0.1}`, `{17.x}`, `{18.0.1}`, `{19.0.1}`,
`{20.0.1}` and, in the 2026 container, `{21.x}` … `{27.x}`. SketchUp
saves releases 3 to 2020 as the stream container and releases 2021 to
2027 as the 2026 container (§16; `corpus/2021/` to `corpus/2027/`).
There are no releases 9 to 12.

The base is the 2017 layout of §3–§13. A release from 2013 to 2016 is
that layout minus or plus the delta rules of §14.2, a release from 3
to 8 is the 2013 layout minus or plus those of §14.4, and a release from
2018 to 2020 is that layout plus those of §14.5; the whole-file
grammar (`crates/skpwright/src/stream_file.rs`, with the predicates and version
maps in `release.rs`) takes each rule as one release-dependent field. A
release's version map (Appendix C) fixes which classes the file lists;
it is the first thing read and identifies the release's schemas. Three
rules read the file's own map in place of the release, for builds whose
map is not their release's (§14.6).

Where an entry below says a difference was measured on all 92 pairs, the
pairs are same-session saves of every `corpus/2017` file in the two
releases; the corpus commits the checkpoint set of each release
(`corpus/README.md`). The rules of §14.5 were measured on the checkpoint
sets only. Evidence cites offsets in committed files only;
the few structures no committed file holds are marked † and cited in
the external same-session saves, pinned by `corpus/years-run.sha256`
(SHA-256 per file). Offsets are in the committed file of the release
named first.

### 14.2 Delta rules, 2013 to 2016

Each rule gives the layout difference from the 2017 base, the first
release that differs, and the evidence. "From 2014" means 2014, 2015 and
2016 differ from 2013 and 2017 as stated; "before 2017" means 2013 to
2016.

| rule | topic | differs in | state |
|---|---|---|---|
| R1 | persistent ids | before 2017 | decoded |
| R2 | constant runs, ten sites | before 2017 | decoded; site 3 places candidate; site 9 from release 7 |
| R3 | texture byte | before 2017 | decoded |
| R4 | root words | before 2017 | decoded |
| R5 | header | every release | version string, model GUID, save seed |
| R6 | instance GUID | 2014 to 2016 have it; 2013 lacks it | decoded |
| R7 | classification schema list | 2014 to 2017 have it; 2013 lacks it | decoded |
| R8 | version map | every release | decoded |

R1 to R4 were measured on `corpus/2016/box.skp` against `corpus/2017/box.skp` and,
as a same-session check, on all 92 pairs of files written from one
open document (every hunk accounted for by the rules in all 92; the
committed pair also differs by float jitter in the camera, around
0x2146, which is session noise). 2013 to 2015 follow the same rules
(all 92 files of each release reproduce byte for byte from the grammar,
the check being the round-trip test in `stream_file.rs`). Offsets below are in the
committed 2016 file, then the 2017 file, of the file named.

- **R1, persistent ids.** Every entity preamble of §5.1 is
  `<attribute pointer>` alone: the `<pid mask> <pid bytes>` fields are
  absent, and so is the second pid of `CLayer` (§8.3). In the box
  that is 1146 `00` (mask 0), 6 `02 xx` and 1476 `03 xx xx` bytes
  missing from 2016; larger files add `06 xx xx` and `07 xx xx xx`
  masks (`house.skp`: 440 of the latter). A 2016 id is the store-map
  slot (unique within the file, not stable across saves).
- **R2, constant runs.** A constant run of n bytes in 2017 is n − 1
  bytes before 2017: the 2017 run ends in one zero byte the
  older releases do not write. The ten sites, in file order:
  1. the run after the document thumbnail (§4), 15 bytes → 14
     (`corpus/2016/box.skp` 0xeea, 2017 0xef6);
  2. the two zero runs of every entity container (§4; the model and
     each definition) before the material list and before the layer
     list, 3 → 2 each. At the root of the box the run is `00 00 01 01
     00 00 00 00 00 00 00 01 00 00 00 ff ff` from 0x24f8 in 2016 and
     `00 00 00 01 01 00 00 00 00 00 00 00 01 00 00 00 ff ff` from
     0x250c in 2017 (the `01 00 00 00` is the material count, `ff ff`
     opens `CMaterial`); the definition that holds the template's
     scale figure shows the same two bytes before its layer count
     (0x2e37, 0x2e58). A byte diff slides an inserted zero along a
     zero run, so a diff places these anywhere in the run. Both runs
     are the lists' entity preambles (§4), and the byte 2016 lacks is
     the persistent-id mask (R1);
  3. the 3 zero bytes after a definition's point (§7.1) → 2, so the
     43-byte block after the timestamp is 42 bytes (**candidate**
     for the exact place: bounded within +1..+27 of the block, the
     point and the flags before it being fixed-width; the grammar
     puts it after the point);
  4. the u16 0 before the scene list (§4) → one byte (`corpus/
     2016/match-photo.skp` scene count at 0x10eed, 2017 at 0x124c6;
     three zero bytes between the shadow pair `50 00 00 00 2d 00 00
     00` and the count in 2016, four in 2017). With the byte before it
     these are the scene list's entity preamble (§4), whose id mask
     2016 lacks (R1);
  5. the 70 zero bytes after the axes (§4) → 69 (`corpus/2016/
     box.skp`: the maximal zero run is 70 bytes at 0x10e0f, 71 at
     0x123e9 in 2017, the neighboring byte being a zero too);
  6. the 61 bytes of dimension defaults (§10.11) → 60 (box 0x10e83,
     0x1245f);
  7. the 3 bytes before the font list (§4) → 2 (box 0x10ed9, 0x124b6);
  8. the 3 zero bytes after the current view's matched-photo pointer
     (§4), which precede the style list → 2 (box 0x10ee1, 0x124bf: the
     null pointer and the run, 5 bytes in 2017 and 4 before; when the
     view holds a matched photo the pointer is not null, `corpus/2017/
     match-photo.skp` 0x13125 `4e 0a`, slot 2638, the scene's
     `CBackgroundImage` declared at 0x1262f, then `00 00 00` and the
     style count). The run is the style list's entity preamble (§4),
     whose id mask 2016 lacks (R1);
  9. the u32 that is 1 while the current settings differ from the
     active style (§10.8) → 3 bytes, and the u32 0 after the view's
     watermark list stays whole. A file without watermarks holds eleven
     zero bytes there either way (box 0x11675, 0x12c57, the position of
     the anti-aliased-textures byte); the copies of
     `corpus/pairs/make2017/style-wm-pos-9.skp` saved as releases 7, 8,
     2013, 2014, 2015 and 2016 (`corpus/pairs/make2017-older/`) list a
     null and one watermark in the view, so the three bytes
     (`00 00 00`) precede the count (`02 00 00 00`) and a whole zero
     word follows the last reference, in all six. Which of the two words is
     short in releases 3 to 6, which hold no list, is not observable
     (**candidate**: the style-changed word).
- **R3, texture byte.** The byte after a textured material's
  attribute pointer (§8.1) is absent: `corpus/2016/annotation-order.
  skp` has `01 | 00 00 | 03 80` after the material name ending at
  0x8154, the 2017 file `01 | 00 00 | 00 | 03 80` after the name
  ending at 0x8171.
- **R4, root words.** After the version map the 2016 model has three
  u32 (`2`, `1200`, `6`); 2017 has two more, the next persistent id
  and `0` (8 bytes, at 0x7c3 in the 2016 file).
- **Candidate pattern.** Each byte of R2 and R3 that 2017 holds extra
  follows a null pointer or ends a zero run; they may all be the
  presence-mask byte of an inline preamble with pid 0 (§5.1), which
  the older releases lack entirely. Unproven: site 3 fits it
  less clearly, and the grammar does not rely on it.
- The display-settings f64 at +179 of the 206-byte block (§10.7,
  `0x7378`) holds 0.5 in these saves and 0.65 in the 2017 saves of
  the same model (0x227b in 2016, 0x228b in 2017), read as the x-ray
  opacity: a writer default, not a layout change.
- **R5, header.** The version string and the model GUID differ by
  release (save-copy assigns each copy a fresh GUID), and in a few
  pairs the header save seed. 2015 against 2016 over all 92 pairs
  `corpus/2015/<name>.skp` against `corpus/2016/<name>.skp` (saves of one
  open document) differ only in these and in one version-map entry (R8).
- **R6, instance GUID (from 2014).** Every component instance, group and
  image (§7.2) holds a 16-byte GUID after its name; 2013 holds none and
  the next record follows the name directly. In
  `corpus/2014/instance-scaled.skp` the GUIDs are at 0x62f4, 0x6380 and
  0x640c, each after the transform's last f64 and the empty name `ff fe
  ff 00`; in `corpus/2013/instance-scaled.skp` the next record follows
  the name at 0x6288, 0x6304 and 0x6380. The values equal the instance
  GUIDs of the same-session 2017 save in all 2014 files, so the field is
  decoded. It is present for images as well as instances and groups.
- **R7, classification schema list (from 2014).** The last thing in the
  file is the anti-aliased-textures byte (§4) and, from 2014, a
  classification-schema list after it; 2013 files end at that byte. In
  `corpus/2014/box.skp` the byte is at 0x11675, a u32 count (`1`) at
  0x11676 and the class declaration `ff ff 01 00 0e 00 CSchemaZipFile`
  at 0x1167a; the object holds a UTF-16 path string ending
  `Classifications`, the name `IFC 2x3`, a u32 length (59619, at
  0x11742) and a ZIP archive (`PK\x03\x04` at 0x11746, its first entry
  `document.xml`) that runs to the end of the file (131113). The
  object is identical in all 92 files of 2014, and the 2017 files hold
  the same object (`corpus/2017/box.skp`: the count at 0x12c58). The
  object is not before the scene list, as an earlier reading had it:
  the scene list precedes the anti-aliased-textures byte in every
  release. `corpus/2013/box.skp` ends at that byte (71178 bytes, no
  count). The size difference of a 2014 file from its 2013 twin is
  this tail (4 + 59827 bytes), the 108 bytes of R8 and the GUIDs of R6.
- **R8, version map.** The map lists the same classes in the same
  order in every release but for the differences in Appendix C, which
  are by release, newest first:
  - 2016 against 2017: `CEntity` 3 → 5 (the u32 at 0x38f in the 2016
    box, 0x393 in 2017) and `CSketchUpModel` 25 → 26 (0x64b, 0x64f).
  - 2015 against 2016: `CSketchUpModel` 24 in 2015 and 25 in 2016 (the
    u32 at 0x64b, both files), a pair of equal size with no other byte
    different apart from R5.
  - 2014 against 2015: `CArcCurve` 2 → 3 (the u32 at 0x73) as the only
    change; the committed `corpus/2014/box.skp` and
    `corpus/2015/box.skp` show the same map difference. A schema bump
    with no byte change in 92 files: whether it shows in a layout this
    corpus does not exercise is open.
  - 2013 against 2014: the three classes `CSchemaFile` (1),
    `CSchemaFilterFile` (0) and `CSchemaZipFile` (1) are absent (108
    bytes inserted at 0x54c in the 2014 box, the values at 0x569, 0x593
    and 0x5b7), `CComponentInstance` is 4 in 2013 and 5 from 2014 (u32
    at 0x1c5) and `CSketchUpModel` is 22 and 24 (0x5df in 2013, 0x64b
    in 2014). `CArcCurve` is 2 in 2013 (1 in releases 3 to 8).
  - The root words (R4) are three u32 in 2013 to 2016 alike.

Besides these rules, the version string and GUID, no hunk differs
between a 2013 and a 2014 pair: every other byte of the object stream
is identical. The display-settings f64 and the x-ray opacity default
are writer defaults, not layout changes (see the note after R4).

### 14.3 Per release

The strings in the table are the ones the tool writes for each release;
files saved by SketchUp carry other minor and build numbers (§2).

| release | version string | support |
|---|---|---|
| 3 | `{3.0.1}` | read and write via the shared grammar: the 2013 layout with every rule of §14.4 |
| 4 to 7 | `{4.0.1}` … `{7.0.1}` | read and write via the shared grammar: the 2013 layout with the rules of §14.4 each names |
| 8 | `{8.0.1}` | read and write via the shared grammar: the 2013 layout under another version string and `CArcCurve` schema |
| 2013 | `{13.0.1}` | read and write via the shared grammar: 2017 base with R1 to R5, R8; no R6, R7 |
| 2014 | `{14.0.1}` | read and write via the shared grammar: R1 to R8 |
| 2015 | `{15.0.1}` | read and write via the shared grammar: R1 to R8; map differs from 2016 by `CSketchUpModel` |
| 2016 | `{16.0.1}` | read and write via the shared grammar: R1 to R8 |
| 2017 | `{17.x}` | the base layout, §2–§13 and §15 |
| 2018 | `{18.0.1}` | read and write via the shared grammar: the 2017 layout with the rules of §14.5 |
| 2019 | `{19.0.1}` | read and write via the shared grammar: 2018 plus the rules of §14.5 that name 2019 |
| 2020 | `{20.0.1}` | read and write via the shared grammar: 2019 plus the rules of §14.5 that name 2020, minus the dash pattern's second id |
| 2021 | `{21.1.332}` | read and write in the 2026 container (§16) at the build the string names: revision 11 (§16.27; `corpus/2021/`) |
| 2022 | `{22.0.354}` | read and write in the 2026 container: revision 13 (§16.27; `corpus/2022/`) |
| 2023 | `{23.1.315}` | read and write in the 2026 container: revision 13 (§16.27; `corpus/2023/`) |
| 2024 | `{24.0.594}` | read and write in the 2026 container: revision 14 (§16.27; `corpus/2024/`) |
| 2025 | `{25.0.634}` | read and write in the 2026 container: revision 17 (§16.27; `corpus/2025/`) |
| 2026 | `{26.2.0}` | read and write in the 2026 container: revision 17, the web app's build (`corpus/2026/`) |
| 2027 | `{27.0.267}` | read and write in the 2026 container: revision 18 (`corpus/2027/`) |

The 2026 container is a ZIP archive after the leading string records,
holding a self-describing record tree. A file whose string records are
followed by a ZIP archive is read as §16 whatever its version string.

For 2013 to 2016 and for releases 3 to 8 the grammar reproduces every
committed file, and every file of the same-session sets (92 per
release), byte for byte; that is asserted by the round-trip test in
`stream_file.rs`, which also holds the ten files of each of 2018, 2019 and
2020. A release 3 to 8 file also reads to the same content as its
2013 save but for the content differences of §14.4 (release 3's vertex
and edge order is compared by content, not record by record). For 2013 to 2016 the model-level test is
separate: each file reads equivalent to its 2017 twin (geometry,
scene, materials, layers, UVs, scenes, guides, document settings) but
for the persistent ids (R1) and the x-ray opacity default.
`SKPWRIGHT_YEARS_DIR` extends the checks to the full same-session sets
(`docs/DEVELOPMENT.md`).

### 14.4 Releases 3 to 8

Releases 3 to 8 are the 2013 layout (§14.2) minus or plus the rules
below, one release-dependent field each; the grammar
(`crates/skpwright/src/stream_file.rs`, predicates in `release.rs`) reads and
writes every one of them. R1 to R5 and R8 of §14.2 hold in all six (no
persistent ids, constant runs one byte shorter, no texture byte,
header and version map by release), R6 and R7 do not (no instance GUID,
no classification schemas); R4 differs in 3 to 5, see `root_words`.
Release 8 is the 2013 layout exactly; the rules below say how each
earlier release departs from it.

The header of releases 3 to 8 has the shape of 2013's with a shorter
version string, so the model GUID is at 0x32 and every later header
offset is 2 bytes lower; `CVersionMap` is at 0x50.

Rules are named for the field the grammar makes release-dependent. "In"
lists the releases whose layout differs from release 8's; offsets are in
the committed file of the first release named, from `corpus/<release>/`
unless marked †, which is the same-session save of a 2017 corpus model
that the checkpoint set does not hold, in the pinned external evidence
(`corpus/years-run.sha256`; same-name file, `SKPWRIGHT_YEARS_DIR` layout
of `docs/DEVELOPMENT.md`). A rule was measured on all 92 files of
each release it names. The files of releases 3 to 8 reproduce byte for
byte from the grammar (92 same-session files and the ten of each
checkpoint set per release), and each reads to the same records as its
2013 save but for the fields the rules name, so the table is exhaustive
for the 92-file corpus; structures the corpus does not exercise are not
claimed.

| rule | topic | in |
|---|---|---|
| `root_words` | root words | 3 to 5 |
| `scene_has_thumbnail` | scene thumbnail flags | 3 to 7 |
| `photo_tail_len` | zero run ending a matched photo | 3 to 7 |
| `thumbnail_run_len` | run after the document thumbnail | 3 to 6 |
| `has_option_sets` / `option_sets_after_axes` | option sets and preview | 3 to 6 |
| `rendering_len` | display-settings block length (187 in 7, 179 in 6) | 6, 7 |
| `attribute_has_tail` | dictionary tail word | 4 to 6 |
| `definition_has_extra` | behavior extra word | 3 to 6 |
| `photo_has_size` | matched-photo fields | 6 |
| `has_view_watermarks` | view watermarks, anti-aliasing byte | 6 |
| `camera_tail_len` | camera tail | 4, 5 |
| `rendering_parts` | display-settings block, parts | 3 to 5 |
| `rendering_tail_len` | bytes after the document's block | 3 to 5 |
| `font_tail_len` | font tail | 3 to 5 |
| `has_screen_text` | screen text color and font | 3 to 5 |
| `has_styles` | styles and the document tail | 3 to 5 |
| `texture_image_object` | texture image in place | 3 to 5 |
| `dib_has_quality` | JPEG quality word | 3 to 5 |
| `dimension_has_font` | dimension font, alignment, arrow | 3 to 5 |
| `dimension_has_text_position` | linear dimension text position | 3 to 5 |
| `scene_has_photo` | scene photo pointer | 3 to 5 |
| `drawbase_has_locked` | locked byte | 3, 4 |
| `instance_has_name` | instance name | 3, 4 |
| release 3 only | `has_attributes`, `camera_is_object`, `space_run_len`, `definition_has_bits`, `layer_has_words`, `curve_has_ends`, `has_selected_scene`, `scene_has_pair`, `guide_has_tail`, `options_tail_len`, `dimension_defaults_range` | 3 |

Each transition below names the version-map changes that come with it
(Appendix C). A schema number is the release's own label; no layout
reads it.

**Release 7 to 8** (rules in 3 to 7; `CBackgroundImage` 9 → 10,
`CRenderingOptions` 35 → 36, `CViewPage` 11 → 12, the u32 at 0x109,
0x549, 0x6d3 of both box files).

- **`rendering_len`, release 7: 187 bytes.** The display-settings block
  (§10.7) of release 8 is 206 bytes; release 7 ends it at +186. Release 8
  adds the 19 bytes `00 01 <f64 1.0> 01 <f64 0.8>` at +187: the
  back-edges byte (+187) and the match-photo settings (+188 to +205).
  `corpus/8/box.skp`: the document's block starts at 0x215a and the 19
  bytes are at 0x2215; every scene that stores display settings gains
  the same bytes. The only body difference in 85 of 92 pairs.
- **`scene_has_thumbnail`.** A release 7 scene ends with its matched-photo
  pointer. Release 8 adds the thumbnail flags (§10.10): `00 00` after
  the scene (`corpus/8/match-photo.skp`: the zero run before the
  selected-scene pointer `4b 0a` at 0x11996 ends `00 00`), and `01 01 01
  <u32 length> <PNG>` for a scene with a thumbnail
  (`corpus/8/annotation-order.skp`: the two scenes' flags at 0x110bda
  and 0x112679, PNGs at 0x110be1 and 0x112680; `corpus/7/` holds
  neither, its scenes end `00 00` after the two f64 −1, at 0x110bb2 and
  0x110e3e). Every pair with scenes shows it.
- **`photo_tail_len`: 32 bytes, 36 in release 8.** The zero run that
  ends a `CBackgroundImage` (§10.10). `corpus/7/match-photo.skp`: the
  photo's points end at 0x11954, the zeros run from 0x11955 to 0x1197c
  and the selected-scene pointer `4b 0a` begins at 0x1197d (8 of the 40
  bytes are the last point's z); release 8 has the pointer at 0x11996 after 46 zero bytes
  (the 36, the last z, and the thumbnail flags). **Candidate** for the
  4 bytes' place inside the run: the bytes are equal either way.

**Release 6 to 7** (rules in 3 to 6; `CAttributeNamed` 0 → 1,
`CBackgroundImage` 1 → 9, `CComponentBehavior` 4 → 5, `CRenderingOptions`
32 → 35, `CSketchUpModel` 18 → 22; `CViewPage` keeps 11).

- **`thumbnail_run_len` (§4, R2 site 1).** The run after the document
  thumbnail is 14 bytes from release 7 (to 2016); 10 bytes in 4 to 6
  (`01 00 00 00` and six zero bytes: `corpus/4/box.skp` 0xde4,
  `corpus/6/box.skp` 0xe7c); 7 bytes in release 3 (`01 00 00 00` and
  three zeros, `corpus/3/box.skp` 0xd18).
- **`has_option_sets` / `option_sets_after_axes` (§4, §10.5).** From
  release 7 the empty string after the run is followed by the option
  sets, the `ModelProperties` container and the preview image, then the
  camera (`corpus/7/box.skp` 0xe7c: run, `ff fe ff 00`, `02 00 00 00`,
  `04 00 00 00` sets). In 3 to 6 there is none of the three: the camera
  follows the empty string, and the option sets (version `2`, 4 sets)
  sit inside the zero run after the axes, after its first 63 bytes
  (`corpus/6/box.skp`: the axes' shown flag, their last byte, at 0xf6b4,
  zero bytes 0xf6b5 to 0xf6f3, the version at 0xf6f4, 6 zero
  bytes after the sets, the dimension font declared at 0xf98a; the same
  in all 92 files of 4, 5 and 6). **Candidate** for the split of the
  run, the run being all zero. Release 3 keeps 4 zero bytes after the
  sets, not 6 (`options_tail_len`: `corpus/3/box.skp` 0xd654, then the
  dimension font).
- **`rendering_len`, release 6: 179 bytes.** The block ends before the
  x-ray opacity (+179): `corpus/6/box.skp` block from 0xf49 to 0xffb,
  then `00 00 00 00 01 00 00 00` from 0xffc. The model reads the fields
  past +178 as the default document's.
- **`attribute_has_tail` (§10.5).** No u32 after a dictionary's entries
  in 4 to 6 (`CAttributeNamed` 0): `ff fe ff 00` and the next object
  (`corpus/6/box.skp` 0x1057, `ff fe ff 00 09 80`), where release 7 has
  `ff fe ff 00 00 00 00 00 07 80` (`corpus/7/box.skp` 0x2246).
- **`definition_has_extra` (§7.1).** No u32 between a definition's
  behavior bits and its kind (`CComponentBehavior` 4): the template
  figure's definition ends `01` and four fewer bytes before `CThumbnail`
  than release 7's; a group's definition (`box-group.skp`†, `years-run.sha256`)
  ends `01 00 00 00`.
- **`photo_has_size` (§10.10, `CBackgroundImage` 1).** The photo is path,
  `01`, f64 scale, the points, then the image: no zero words, size,
  time or trailing zero run. `corpus/6/match-photo.skp`: object declared
  at 0xf8ce, path ends 0xf933, `01`, f64 1.0, 12 points from 0xf941,
  `CDib` at 0xfa61.
- **`has_view_watermarks` (§4).** No view watermark list and no
  anti-aliased-textures byte; every release 6 file ends with the
  style-changed u32 and three zero bytes (`01 00 00 00` in the three
  files whose style is changed, among the committed ones
  `corpus/6/match-photo.skp`) against 12 bytes in 7, whose last byte
  is the anti-aliasing flag (0 in `corpus/7/render-aa-off.skp` only, at 0x115f4, where
  `corpus/7/box.skp` holds `01`).
  **Candidate** for which bytes are the run. One early build of release
  7 has the list without the byte (§14.6).

**Release 5 to 6** (rules in 3 to 5; the map gains `CBackgroundImage`,
`CSkpStyle`, `CSkpStyleManager` and `CWatermarkManager`, bumps `CCamera`
4 → 5, `CDib` 2 → 3, `CDimension` 0 → 1, `CDimensionLinear` 4 → 6,
`CRenderingOptions` 28 → 32, `CSkFont` 0 → 1, `CSketchUpModel` 12 → 18,
`CTextStyle` 4 → 5, `CTexture` 4 → 6 and `CViewPage` 9 → 11).

- **`camera_tail_len` (§10.6).** 8 zero bytes after the description, not
  33: no two-point-perspective byte, 2D zoom or pan
  (`corpus/5/box.skp` camera declared at 0xdf2, empty description at
  0xe8a, display settings' preamble at 0xe96). A camera read from 3 to 5
  is unzoomed.
- **`rendering_parts` (§10.7), release 5 (`CRenderingOptions` 28).** The
  block holds the 2017 offsets +0..+86 and +121..+177 (144 bytes): no
  fog (+87..+108), no axes and guides switches (+109..+120) and no
  watermark switch (+178). `corpus/5/box.skp`: block from 0xe98, the
  fade `00 .. e0 3f` at +77, two hide bytes, the sky color `c6 cd d0
  ff` at 0xeef, the locked color `ff 00 00 ff` ending it at 0xf27.
- **`rendering_tail_len` (§4).** 4 zero bytes after the document's
  block, not `00 00 00 00 01 00 00 00` (`corpus/5/box.skp` 0xf28 to
  0xf2b, then the model's attribute container at 0xf2c).
- **`font_tail_len` (§10.1, `CSkFont` 0).** 6 bytes after the name (bold,
  italic, u32 size); no model-height byte or height
  (`corpus/5/box.skp`: the font declared at 0xf899, "Tahoma" ending at
  0xf8b8, then `00 00 0c 00 00 00` and the dimension defaults `00 01 05
  00 00 00 0a …`; `corpus/6/box.skp` holds `00` and the f64 10 `00 00 00
  00 00 00 24 40` between them, from 0xf9af).
- **`has_screen_text` (§10.11, `CTextStyle` 4).** The text defaults are 18
  bytes, no screen text color, and no screen font follows
  (`corpus/5/box.skp`: text defaults from 0xf8fc, `00 00 01 00 00 00 47
  0a` from 0xf90e).
- **`has_styles` (§4, §10.8).** The file ends with the font list
  (`corpus/5/box.skp` is 0xf916 bytes long, ending with the font
  reference `47 0a` at 0xf914); no
  style list, active style, current settings or view watermarks; a
  scene's display settings are not followed by a style pointer
  (`corpus/5/annotation-order.skp`: the first scene's block ends with the
  locked color `ff 00 00 ff` at 0xc24a3 and the shadow settings follow,
  the city name `ff fe ff 0c` at 0xc24ae; `corpus/6/annotation-order.skp`
  ends the block with `01` at 0xc345e and declares `CSkpStyle` at
  0xc345f).
- **`texture_image_object` (§8.1, `CTexture` 4).** No texture attribute
  pointer and no `CDib` object: a byte `01`, then the image's subtype,
  length and data in place (`corpus/5/annotation-order.skp`: `01 01 01 00 00 00 40 46 00 00` after
  the name "Wood Floor Light" ending at 0x41fb, JPEG at 0x4205;
  `corpus/6/annotation-order.skp` has the JPEG at 0x42e0 after `01 00 00
  03 80 01 00 00 00 40 46 00 00`).
- **`dib_has_quality` (§8.2, `CDib` 2).** No quality word after a JPEG;
  the f64 120 of the applied size follows the 17984 bytes
  (`corpus/5/annotation-order.skp`: the JPEG ends `ff d9` at 0x8845 and
  the f64 follows; `corpus/6/annotation-order.skp` holds `46 00 00 00`
  at 0x8920 first).
- **`dimension_has_font` (§10.11, `CDimension` 0).** No font, alignment
  byte or arrow word after a dimension's text, linear or radial
  (`corpus/5/annotation-order.skp`: class declared at 0xc1a9e, text at
  0xc1ac0, the first anchor at 0xc1ac4; `corpus/6/annotation-order.skp`
  holds a font pointer `2b 6d`, `00` and `01 00 00 00` between them,
  class declared at 0xc2a08, text at 0xc2a2a).
- **`dimension_has_text_position` (`CDimensionLinear` 4).** No text
  position word at the end (`corpus/5/annotation-order.skp`: the offset f64 at 0xc1b50, a zero
  f64, the next object (`CImage`) declared at 0xc1b60;
  `corpus/6/annotation-order.skp` holds `03 00 00 00` at 0xc2ad1 after
  them).
- **`scene_has_photo` (§10.10, `CViewPage` 9).** No matched-photo pointer
  after the two f64; one more byte instead, `01` in every scene of the 92
  files, before the animation byte (`corpus/5/annotation-order.skp`: the second scene ends `01 01` at
  0xc27d6, f64 −1, f64 −1, then the selected scene `7e 6d` at 0xc27e8;
  `corpus/6/annotation-order.skp` holds `01` at 0xc3b93, the two f64 and
  `00 00`). **Candidate**
  for which of the two bytes is the animation flag.

**Release 4 to 5** (rules in 3 and 4; `CComponentInstance` 3 → 4,
`CDrawingElement` 8 → 9, `CRenderingOptions` 25 → 28, the u32 at 0x19b,
0x325, 0x521 in both box files).

- **`drawbase_has_locked` (§5.2).** No locked byte before the layer
  pointer of any drawing element (`corpus/5/annotation-order.skp` instance
  declared at 0xa386a: `00 01 01` and five zero bytes up to the layer
  pointer `96 57` at 0xa3905; `corpus/4/annotation-order.skp` instance
  declared at 0xa0547: `00 00 01 01` and four zero bytes up to the layer
  pointer at 0xa05e1). The box shows it at its first edge: declared at
  0x1682 in release 5 with five zero bytes after `01 01`, at 0x1671 in
  release 4 with four.
- **`instance_has_name` (§7.2).** No name string after the transform of
  an instance, group or image (`corpus/4/annotation-order.skp` instance declared at 0xa0547,
  transform ending 0xa064b, six zero bytes follow;
  `corpus/5/annotation-order.skp` declared at 0xa386a, transform ending
  0xa396f, then the empty name `ff fe ff 00` and the same six zero
  bytes).
- **`rendering_parts`, release 4 (`CRenderingOptions` 25).** +0..+44,
  +56..+86 and +121..+173 (129 bytes): no depth cue or endpoints
  (`00 04 00 00 00 00 07 00 00 00 00` at 0xec5 of the release 5 box) and
  no locked color (`ff 00 00 ff` at 0xf24 of release 5). **Candidate**
  for the first gap's place by a byte, its edges being zero bytes.

**Release 3 to 4** (the map gains `CAttribute`, `CAttributeContainer`,
`CAttributeNamed`, `CCamera`, `CFaceTextureCoords` and `CPageList` and
bumps `CComponentBehavior` 3 → 4, `CConstructionLine` 0 → 1, `CCurve`
3 → 4, `CEntity` 2 → 3, `CLayer` 1 → 2, `CRenderingOptions` 22 → 25,
`CSketchUpModel` 10 → 12, `CThumbnail` 0 → 1 and `CViewPage` 6 → 9;
45 classes become 51). Release 3 differs from release 4 in:

- **`has_attributes` (§5.1).** No attribute-container pointer opens any
  preamble, and there are no dictionaries or texture placements
  (`CFaceTextureCoords` lives in a face's attribute container). The
  display settings start with the face style (`corpus/3/box.skp`
  0xda4).
- **`camera_is_object` (§10.6).** No `CCamera` object: a camera's first
  129 body bytes stand in place of the pointer (no tag, no slot), the
  second triple being the unit view direction, not the target
  (`corpus/3/box.skp` 0xd3b: (−0.123, 0.952, −0.282), the direction to
  the release 4 file's target). The model reads the target one inch
  along it. SketchUp works out a target on opening the file: its content
  dump of `corpus/3/box.skp` gives one 41.27 in from the eye, along the
  stored direction.
- **`rendering_parts`, release 3 (`CRenderingOptions` 22).** +0..+44,
  +56..+86, +121..+124 and +129..+173 (125 bytes): the 4 bytes between
  the sky and ground colors are absent too (`corpus/3/box.skp`: sky
  `c6 cd d0 ff` then ground `d2 d0 b9 ff` at 0xdf4).
- **`space_run_len` (§4, §7.1).** No zero run after a definition's
  point or before the font list; the list preambles of an entity
  container and the scene list's are absent with the attribute pointer
  (`has_attributes`: the model's drawing base at 0xe25, the material
  count at 0xe2e). A release 3 definition holds 35 bytes after its timestamp,
  3 fewer than release 4's (the template figure's definition of `corpus/3/box.skp`: the timestamp
  at 0xa47d and the thumbnail class at 0xa4a4, `corpus/4/box.skp` 38
  bytes from 0xc337 to 0xc361). **Candidate** for which bytes are absent.
- **`definition_has_bits` (`CComponentBehavior` 3).** No behavior byte
  (the template figure's definition of `corpus/3/box.skp`: `01` and 34
  zero bytes after the timestamp at 0xa47d, the thumbnail class at
  0xa4a4).
- **`layer_has_words` (`CLayer` 1).** No u16 after the hidden byte and no
  u32 at the end (`corpus/3/box.skp`: `Layer0` at 0xe84; the layer ends
  17 bytes after its empty string, 21 in release 4).
- **`curve_has_ends` (`CCurve` 3).** Two edge pointers head a curve,
  before its byte and member count, each written inline where new. A
  curve of one edge names it twice (`corpus/3/box.skp`: curve declared
  at 0xfa2, `0d 00 0d 00` at 0xfae, slot 13 being the edge declared at
  0xf4f). A longer curve names the two ends of its chain, in an order
  set by its first stored edge, the member with the lowest slot: the
  first pointer is the end reached from that edge through its start
  vertex, the second the end reached through its end vertex
  (`corpus/3/render-aa-off.skp`: 0x7874, twelve edges that run one way,
  the first pointer written new and the second a back-reference to the
  edge the curve is read in; 0x16fd and 0x5b75, edges that run both
  ways). A closed curve names its first stored edge, then the other
  member at that edge's start vertex (0x1ad7). An arc names the edges at
  its start and end angle, which is the same pair
  (`corpus/3/annotation-order.skp`: 0x4842e, an open arc; 0x385d9, a
  full circle; `arc.skp`†, `years-run.sha256`: `f2 09 0c 80` at 0xccd6).
  All 2,039 curves of the release 3 set store that pair, 1,018 of them
  with two or more edges. No file holds a closed curve that is not an
  arc and whose edges all run one way, or an arc whose edges run against
  its sweep; for those the rule is a **candidate**. SketchUp drops a
  curve whose pointers are not its ends (a written file re-saved by
  SketchUp Make 2017). It also drops some curves whose pointers are
  their ends, from a file it saved itself: `corpus/3/attr-nested.skp`,
  opened in SketchUp Make 2017 and saved as release 2017, keeps 86 of
  its 88 curves. The two it loses are open curves whose edges run both
  ways, and each free vertex of their chains is the end vertex of its
  edge (first pointers at 0x171a and 0x5889); their edges are in the
  saved file, in no curve. The file's six other open curves whose edges
  run both ways are kept: five have a start vertex at both free ends
  (0xffd, 0x12e3, 0x3e83, 0x424a, 0x5392) and one has one of each
  (0x5b92). Its closed curve is kept too (0x1af4). That SketchUp drops
  exactly this shape is a **candidate**: two curves show it. The
  content dumps of the release 3 set (`corpus/truth/3`) agree. Each of
  the 11 files loses the same two curves of the template figure, and
  none of the 1,931 open curves the dumps keep has an end vertex at
  both free ends. The dumps add a second **candidate**: for one kept
  curve, the figure's six-edge curve whose edges run both ways,
  SketchUp starts at the other end from the first pointer. The
  first pointer of `corpus/3/box.skp` names the edge at x = 7.632 in,
  and the dump's first edge is the one at x = 6.295 in, the end whose
  free vertex is the start vertex of its edge. In the release 4 file,
  which stores no pointers, the dump starts the same curve at x =
  7.632. A release 3 file of four open curves, one for each combination
  of free vertices, would settle both.
- **The scene list's preamble (§4, `has_attributes`).** The document's
  shadow record holds 13 bytes after the north vector in every release, a
  scene's 14; the scene list's entity preamble follows the document's,
  and release 3 has none. `corpus/3/match-photo.skp`: the document's
  record `50 00 00 00 2d 00 00 00` at 0xd433 ends `00` and the scene
  count follows at 0xd43c; `corpus/4/match-photo.skp` holds `00 00`, the
  preamble's attribute pointer, before the count at 0xf387. A scene's
  record is in `scene-no-camera.skp`† (`years-run.sha256`: times at
  0xd2af and 0xd3c1). That the two bytes are a preamble shows in
  `corpus/2020/settings-dictionaries.skp` (§4).
- **`has_selected_scene` (§4).** No `CPageList`, so no selected-scene
  pointer; the scene count `00 00 00 00` at 0xd317 of
  `corpus/3/box.skp` is followed by the model axes.
- **`scene_has_pair` (§10.10, `CViewPage` 6).** No two f64 after the
  animation byte (`corpus/3/match-photo.skp`: the scene declared at 0xd440 ends with
  `01 01 01` at 0xd55b and the model axes follow, `00 00 00` and the
  shadow bytes `01 01` at 0xd561; `corpus/4/match-photo.skp` holds the
  two f64 −1 at 0xf4c5 and the selected-scene pointer `47 0a` at 0xf4d5
  after `01 01 01` at 0xf4c2).
- **`guide_has_tail` (§10.3, `CConstructionLine` 0).** A guide line ends
  with its direction, no bounds or four tail bytes (`corpus/3/annotation-order.skp`: line
  declared at 0xa2812, the next object, a `CConstructionPoint`, at
  0xa2862; `corpus/4/annotation-order.skp` holds −1e30 at 0xbdf8b, 1e30
  at 0xbdf93 and four zero bytes before its next object at 0xbdf9f); it
  reads as unbounded (±1e30, the bounds of the release 4 save).
- **`dimension_defaults_range` (§10.11).** The dimension defaults are the
  first 58 of the 2017 bytes (ending `ff 03 00 00 00` before the text
  font pointer at 0xd6b5 of `corpus/3/box.skp`); the run before the font
  list is absent as well.

**Content, not layout.** These differences are what SketchUp writes
for the release, not fields the layout drops (the record and model
comparisons set them aside; a writer keeps what the model holds):

- No `dynamic_attributes` dictionary is written into releases 3 to 6
  (none in any `box.skp` of 4 to 6 against one in 7, 8 and 2013; release
  3 has no dictionaries at all).
- The camera's aspect ratio (+129 of the body) is 0 in releases 3 to 5
  (`match-photo.skp`, both cameras) and 4:3 from 6.
- Release 3 writes no scene hidden layers (`two-scenes.skp`†,
  `years-run.sha256`).
- Release 3 orders a definition's vertices and edges differently from
  later releases (`box.skp`, the template figure's definition) and
  rounds the view direction in its last bit; records differ in order
  and not in content.

**Model-level defaults for fields a release lacks.** A reader gives the
`Model` the value of the default document for what the file cannot hold,
so releases read alike: no preview image or `ModelProperties` (3 to 6),
`anti_aliased_textures` unset (3 to 6), no styles, active style or style
watermarks (3 to 5), no matched photos (3 to 5: photo width, height and
time 0 in 6), no screen font or color and no JPEG qualities (3 to 5),
dimension fonts, alignment and text positions at their defaults and
arrows 1 (3 to 5), fonts without model height, no two-point perspective,
a camera unzoomed (zoom 1), no dictionaries (3), instance names empty,
nothing locked (3 and 4), depth-cue, endpoint and locked-color settings
at the default document's but for the endpoints length, which is 5 (3
and 4), x-ray opacity and the fields past +178 as the default document's
(6), `back_edges` false and the photo settings on at 1.0 and 0.8 (7),
scene thumbnails none (3 to 7), a guide unbounded (3), a camera target
one inch along its direction (3), dictionary flags and `Behavior::extra`
0 (3 to 6). A writer for the release says what it drops in a note and
writes the rest.

Two of these values are not the default document's, because SketchUp
Make 2017 reports another for a file that cannot hold the field
(`corpus/truth`). The endpoints length (+51, §10.7) of a release 3 or 4
file is 5, where the default document holds 7: all 21 dumped files of
the two releases report 5, and a release 5 file, which stores it,
reports what it holds (7 in `corpus/5/box.skp`). The arrow of a
dimension, linear or radial, of releases 3 to 5 is 1, the value a new
dimension has from release 6: `annotation-order` of each of the three
releases reports 1 for its linear and for its radial dimension. The text
position of those dimensions is a **candidate**: the model reads 0, and
the dumps do not settle it (§10.1).

Three more things SketchUp does on opening an older file show in the
dumps and are not read from the file. A release 3 file gains a model
dictionary `GSU_ContributorsInfo`, which none of the 11 files holds. A
file of releases 3 to 5 gains a style named `Style`. And the template
figure's definition reports shadows facing the sun in the release 5
files alone, though its behavior byte is `01` in releases 4, 5 and 6
(`corpus/4/box.skp`, `corpus/5/box.skp`, `corpus/6/box.skp`: the same
bytes from the definition's timestamp to its thumbnail). What sets it
for release 5 is not known (**candidate**: one definition, in 9
files).

**Candidates.** The grammar fixes a place or a reading for each of
these, and the corpus cannot tell it from another: the place of the 4
bytes of `photo_tail_len`, the split of the zero run around the option
sets (`option_sets_after_axes`), the
scene byte of `scene_has_photo`, and the zero bytes of `space_run_len`,
of `rendering_parts` (release 4's first gap) and of
`has_view_watermarks`.

**Byte probes of the checkpoint set.** The 273-character description of
`long-name.skp` is present byte for byte in every release, behind the
escalated length prefix of §11 (`ff fe ff ff 11 01`), and the file holds
two more occurrences of that prefix than `box.skp` in every release. PNG
signatures (`89 50 4e 47`): `box.skp` holds two in releases 3 to 6 and
three in 7 and 8; `match-photo.skp` holds two in 3 to 5, three in 6 and
four in 7 and 8, so it exceeds `box.skp` by one from release 6 on
(`CBackgroundImage` enters the map there). From release 6 to 7 every
file gains one signature (the preview image, `has_option_sets`); from 7
to 8 only `annotation-order.skp` changes, gaining two, which are the
scene thumbnails of `scene_has_thumbnail`.

**Release 8 (`{8.0.1}`) against 2013.** `corpus/8/box.skp` (71176 bytes)
has the same 55 classes plus the terminator and against the same-session
2013 save differs in the version string, the GUID, the header save seed
and one schema number: `CArcCurve` 1 (u32 at 0x71) against 2 (0x73 in
the 2013 file). The same holds on all 92 pairs (equal bodies; each 2
bytes shorter). Reopened in SketchUp, the 92 release 8 files describe
the same model as their 2017 originals in every field of
`corpus/model/<name>.json` except the last digit of two scene
up-vectors; what the dump does not cover (styles, shadow and display
settings, attributes, thumbnails) is unchecked. The `box` model is
54991, 63014, 63766, 65958 and 71157 bytes in releases 3 to 7 (71176 in
8). Releases 9 to 12 are not offered as save targets and are
unobserved.

### 14.5 Releases 2018 to 2020

Releases 2018, 2019 and 2020 are the 2017 layout of §2–§13 plus the
rules below, one release-dependent field each; the grammar
(`crates/skpwright/src/stream_file.rs`, predicates in `release.rs`) reads and
writes every committed file of the three releases byte for byte. A rule
holds from the release that introduces it through 2020 unless the table
says otherwise. The header has the shape of 2013–2016's (§2) and each
committed release holds one fixed version string (`{18.0.1}`,
`{19.0.1}`, `{20.0.1}`); saves of other builds carry other strings (§2).

The evidence is the checkpoint set of each release (`corpus/2018`,
`corpus/2019`, `corpus/2020`; eleven files each, `corpus/README.md`): the
2017 models of the same names, opened in SketchUp 2027 and written with
its save-copy option for the release. Offsets are in `box.skp` of the
release named first unless a file is named; the 2017 file of the same
name is the control, and the files of a release agree on every constant
below. Those files carry a document path in the header (§2), so a
version map or object sits 0xf0 bytes later than in the 2017 file.

| rule | topic | in |
|---|---|---|
| `section_has_names` | name and symbol of a section plane | 2018 to 2020 |
| `has_tail_count` | the u32 that ends the file | 2018 to 2020 |
| `rendering_parts` | display-settings block of 211, 212 and 213 bytes | 2018 (5 bytes), 2019 (1), 2020 (1) |
| `layer_has_style` | the line-style pointer that ends a layer | 2019, 2020 |
| `has_line_styles` | the list of dash patterns | 2019, 2020 |
| `line_style_has_second_id` | a dash pattern's second id | 2019 only |
| `space_has_groups` | the layer-folder list and fixed bytes after a space's active layer | 2020 |

**Version map.** Appendix C lists every entry. Against the release
before, the schema numbers that change are (offsets of the u32 in the
committed box; the 2017 box holds 2018's five entries at 0x19d, 0x1c9,
0x54f, 0x5dd and 0x64f):

- 2018: `CComponentDefinition` 10 → 11 (0x28d), `CComponentInstance`
  5 → 6 (0x2b9), `CRenderingOptions` 36 → 37 (0x63f), `CSectionPlane`
  2 → 3 (0x6cd), `CSketchUpModel` 26 → 28 (0x73f). No release lists 27.
- 2019: `CLayer` 2 → 3 (0x545), `CRenderingOptions` 38 (0x691),
  `CSketchUpModel` 29 (0x791), and two classes the map did not list:
  `CCustomLineStyle` 2 (0x37d) and `CLineStyleManager` 1 (0x591). The map
  lists 60 classes against 58.
- 2020: `CCustomLineStyle` 3 (0x37d), `CLayerManager` 4 → 7 (0x585),
  `CRenderingOptions` 39 (0x6af), `CSkpStyle` 1 → 2 (0x7eb),
  `CViewPage` 12 → 13 (0x8a5), and the new `CLayerGroup` 2 (0x563). The
  map lists 61 classes.

`CComponentDefinition`, `CComponentInstance`, `CSketchUpModel`,
`CLayerManager`, `CSkpStyle`, `CViewPage` and `CLineStyleManager` change
no byte the grammar reads: their schema bumps come with no layout
difference in the eleven files, as `CArcCurve`'s did in 2015 (§14.2 R8).
`CLayerGroup` holds the layer folders (see `space_has_groups`).

**Declared schemas.** The new-class record of four classes names a schema
that differs from its map entry (§3.3): `CLayer` is declared 3 in 2018
(record at 0x270e; the map says 2, and the 2018 layer has no field the
2017 layer lacks), `CSkpStyle` 2 in 2018 and 2019 (records at 0x126e1,
0x12d23; the map says 1), and `CCustomLineStyle` 4 in 2019 and 2020
(0x12736, 0x12775; the map says 2 and 3). A writer declares the map's
numbers, and the files it writes open in SketchUp 2027.

#### 2017 → 2018

- **Section planes** (`section_has_names`). A `CSectionPlane` ends with
  two string records (§2.1) after its four f64: the name and the symbol.
  `corpus/2018/section-plane.skp` holds `Section 1` at 0x12e28 and `1` at
  0x12e3e (2019: 0x12e7f, 0x12e95; 2020: 0x12ebe, 0x12ed4); in the 2017
  file the plane ends at 0x12bfd, where four zero bytes open the root
  tail. `annotation-order.skp` holds the same two strings (2018:
  0x11f2e7, 0x11f2fd). The 2026 container stores the same two fields
  (§16.4); the grammar's reader puts them in `SectionPlane::name` and `symbol`
  (the continuous walk leaves them empty).
  A file before 2018 holds neither, and the writers number the planes of
  a model read from one (**candidate**). Four committed 2026 twins of a
  2017 file hold one section plane: `section-plane.skp`,
  `annotation-order.skp` and `feature-pack.skp` name it `Section 1`,
  symbol `1`, and `house-plus.skp` names it `Section 2`, symbol `2`, so
  SketchUp's number does not follow from the planes of the file alone.
- **File end** (`has_tail_count`). The tail count follows the
  classification-schema list and ends the file: at 0x218ce in `box.skp`
  (value 1), at 0x221f9 in `section-plane.skp` and at 0x132866 in
  `annotation-order.skp` (value 2 in both). The tail count is a u32. 575 of 606 files of releases 2018
  to 2020 outside the corpus store 1 + the number of section planes. The
  other 31 store more, and none stores less: 28 hold no section plane and
  store 2 to 32, and 3, which look like saves of one model, hold planes
  numbered 7, 8 and 9 and store 11, which fits only if a plane numbered
  10 was deleted. One reading fits all 606: one more than the highest
  number a section plane of the model was ever given, which deleting a
  plane does not lower. It is a candidate: every section plane in the
  committed files of releases 2018 to 2020 is numbered 1, where both
  readings give 2. The writer keeps the stored value while the section
  planes are as read, and otherwise writes 1 + their count, with a note.
- **Display settings** (`rendering_parts`). The block of §10.7 is 211
  bytes: five bytes are inserted at +160, before the transparency-quality
  u32 (`00 00 00 00`) and the u8 `01` of +164. They are the section fill
  color (RGBA, `00 00 00 ff` in a new model) and the section fill switch
  (`00`), the 2026 records `0x7373` and `0x7376`: in SketchUp 2027's saves
  of one-change models for 2020, changing the section fill color changes
  the first byte and turning the fill on the last, and the transparency
  quality moves to +167 (that block's offsets, 2018 to 2020 saves alike
  up to the later insertions below). `box.skp` (block at 0x237a, the 2017
  block at 0x21d8) holds `00 00 00 ff 00 00 00 00 00 01` from +160 in a
  save of a model made in 2027; the saves of the 2017 corpus hold `ff 00
  00 00 00` there, which the readers take as unset.

#### 2018 → 2019

- **Layers** (`layer_has_style`). An object pointer ends a `CLayer`
  (§8.3), after the u32 that was last: the layer's line style, a
  `CCustomLineStyle` (below). In `corpus/2018/layers.skp` the first layer's
  last fields are 21 zero bytes after its empty string (0x2be5, up to the
  next object); `corpus/2019/layers.skp` has 23 (0x2c38). The pointer is
  null (0) when the layer names no style, as in all 174 layers of the
  eleven files of 2019 and of 2020 that name none. A layer that names a
  style holds the object inline, written where the pointer is: the
  new-class definition at the first use in the file, then the object, as
  any first reference in the stream (§3). A second layer that uses a style
  already written holds a back-reference to it. Measured in
  `corpus/2019/layer-linestyle.skp` and `corpus/2020/layer-linestyle.skp`.
  The 2026 container stores the same field as a reference to a dash
  pattern (§16.18).
- **Dash patterns** (`has_line_styles`). After the fonts and in front of
  the current view's matched-photo pointer (§4) the file lists the twelve
  built-in dash patterns, `CCustomLineStyle` objects: the list's entity
  preamble (`00 00 00`), a u32 count (12) and the 12 objects; then come
  the matched-photo pointer and the style list's preamble. In
  `corpus/2019/box.skp`: the preamble at 0x1272f, the count at 0x12732,
  the first object at 0x1274c and the last at 0x12c7e. Where a file of
  2017 holds the photo pointer, a file of 2019 holds the list's
  preamble: `corpus/2019/match-photo.skp` has `00 00 00` at 0x133a9
  before the count and the back-reference `4f 0a` to the scene's
  `CBackgroundImage` at 0x13994, after the last pattern and in front of
  the style list's preamble at 0x13996 (in
  `corpus/2020/match-photo.skp` the back-reference is at 0x13998 and the
  preamble at 0x1399a); in
  `corpus/2019/settings-dictionaries.skp` the list's preamble holds the
  list's dictionary (the entry value `line-styles` at 0x12fe8). An object is

  ```
  <preamble>   attribute pointer (00 00) + the persistent id (§5.1)
  u16, <pid>   0, then the preamble's id again (2019 only)
  utf16        name
  utf16        pattern: dash and gap lengths, comma separated, gaps negative
  3 × f64      1.0, 1.0, 1.0 in every pattern
  ```

  The first object is `00 00 03 f5 12 | 00 00 03 f5 12 | "Solid Basic" |
  "16.0" | 1.0 1.0 1.0` (0x1274c). The ids are 0x12f5 to 0x1300, in this
  order, and every second id equals the first:

  | id | name | pattern |
  |---|---|---|
  | 0x12f5 | Solid Basic | `16.0` |
  | 0x12f6 | Short dash | `6.0, -6.0` |
  | 0x12f7 | Dash | `12.0, -6.0` |
  | 0x12f8 | Dot | `1.0, -6.0` |
  | 0x12f9 | Dash dot | `12.0, -6.0, 1.0, -6.0` |
  | 0x12fa | Dash double-dot | `12.0, -6.0, 1.0, -6.0, 1.0, -6.0` |
  | 0x12fb | Dash triple-dot | `12.0, -6.0, 1.0, -6.0, 1.0, -6.0, 1.0, -6.0` |
  | 0x12fc | Double-dash dot | `12.0, -6.0, 12.0, -6.0, 1.0, -6.0` |
  | 0x12fd | Double-dash double-dot | `12.0, -6.0, 12.0, -6.0, 1.0, -6.0, 1.0, -6.0` |
  | 0x12fe | Double-dash triple-dot | `12.0, -6.0, 12.0, -6.0, 1.0, -6.0, 1.0, -6.0, 1.0, -6.0` |
  | 0x12ff | Long-dash dash | `36.0, -10.0, 12.0, -10.0` |
  | 0x1300 | Long-dash double-dash | `36.0, -10.0, 12.0, -10.0, 12.0, -10.0` |

  The names and patterns equal the twelve line styles of the 2026
  container (§16.14, `corpus/2027/f-hatch-pattern.skp`), with the same
  ids. The first object's record declares the class (schema 4, see
  above); the next eleven refer back to it. Model features index into
  this list: index 0 is Solid Basic, 1 Short dash, 2 Dash, 3 Dot, and so
  on in the table's order. A style that a layer names (`Layers` above) is
  written once, inline at its first user among the layers, which come
  earlier in the file than this list; the list then holds a
  back-reference to that object at the style's index instead of writing it
  again, and the object of the class declaration moves to that layer
  (`layer-linestyle.skp` of 2019 and 2020).
- **Display settings** (`rendering_parts`). One byte is inserted at +7,
  in front of the edges u32 (`box.skp`: block at 0x23cc, the byte at
  0x23d3), making the block 212 bytes: Styles ▸ Edit ▸ Edge Settings ▸
  Dashes, 1 by default, the 2026 record `0x734c` (§16.10). Turning
  Dashes off in SketchUp 2027 and saving as 2019 changes that byte to 0
  (`corpus/2019/edge-dashes-off.skp`: block at 0x2354, the byte at 0x235b;
  `annotation-defaults.skp` of the same model holds 1 there), and the same
  byte, at 0x2379, in the 2020 save; the 2026 save
  (`corpus/2027/n-ro-dashes-off.skp`) changes `0x734c` to 0 at 0x5bc of
  `model.dat`. Candidate: a sweep of the Model Info and Styles panel
  settings, each saved as 2019, found no other that changes the byte (the
  sweep files are not committed).

#### 2019 → 2020

- **Active layer** (`space_has_groups`). Sixteen bytes follow the active
  layer pointer of the model and of every definition: three zero bytes, an
  empty string record (`ff fe ff 00`), the list of top-level layer folders
  (a u32 count, then that many object pointers to `CLayerGroup` objects)
  and five zero bytes. `box.skp`: the model's active layer pointer `13 00`
  at 0x27e4 and the 16 bytes from 0x27e6 (an empty list, count 0),
  followed by the definition count (`01 00 00 00`, 0x27f6); the
  definition's at 0x316a (pointer `1e 00`; a definition holds no
  definitions, so its count is 0). Without folders the 16 bytes are the
  same in every file. The block is there when the file's map lists
  `CLayerGroup`, which one build labeled 2020 does not (§14.6). A
  `CLayerGroup` object is

  ```
  <preamble>   attribute pointer + pid mask + persistent id (§5.1)
  utf16        name
  u32, ptr ×N  the child folders (CLayerGroup objects)
  u32, ptr ×N  the layers directly in the folder (back-references)
  u8           1 when the folder is hidden, else 0
  ```

  The first folder in the file carries the class definition; a later
  folder is a new object of the class. The layer pointers are
  back-references to layer objects already written. Both lists are in the
  order SketchUp lists the folders and layers. A layer's own visibility is
  not folded into its folder's byte (a hidden layer in a visible folder
  gives 0). Measured in `corpus/2020/layer-folder.skp` (a folder and a
  hidden subfolder), `layer-folders-two.skp` (two top-level folders, the
  second hidden), `layer-folder-hidden.skp` (one hidden folder) and
  `layer-folders-nested.skp` (three levels). The folder's 2026 flag
  "hidden on new pages" (§16.18) has no byte here and is dropped when a
  2026 model is written as 2020.
- **Dash patterns** (`line_style_has_second_id`). The u16 and the id that
  repeat the preamble are gone: an object is `00 00 03 f5 12 | "Solid
  Basic" | …`, the first at 0x1278b (2019: the name at 0x12756, 2020:
  0x12790). The list is otherwise as in 2019 (count at 0x12771, last
  object at 0x12c86, list ends at 0x12d1e).
- **Display settings** (`rendering_parts`). One byte is inserted at +57
  of the 2017 numbering, after the hidden-geometry switch (+56): the
  hidden-objects switch, the 2026 record `0x7381` (turning "hidden
  objects" on alone sets it; hidden geometry alone sets +56), making the
  block 213 bytes (`box.skp`: block at 0x23ea, that u32 at 0x241e).

The three releases leave unchanged the root words (`2, 1200, 6` followed by the
next id and `0`, R4), the constant runs (R2), the texture byte (R3) and
the classification-schema object (R7). They hold persistent ids (R1).
What the grammar does not know of 2018 to 2020 is the meaning of the
inserted display-settings bytes, and whether the schema bumps of the classes listed above
accompany layouts the eleven files do not exercise.

### 14.6 Builds whose layout is not their release's

The rules of §14.2 to §14.5 follow the release the label names. Every
committed stream file (372) lists its release's column of Appendix C in
`CVersionMap`, and so do 7,941 of 7,948 stream files outside the corpus.
The seven others:

| files | label | map | read |
|---|---|---|---|
| 3 | `{15.0.0}` | release 2014's: `CArcCurve` 2, where 2015 lists 3 | whole, by release 2015's rules; the number comes with no layout (§14.2 R8) |
| 1 | `{7.0.4591}` | release 7's with `CRenderingOptions` 32, `CBackgroundImage` 6, `CSketchUpModel` 21 | the early build of release 7, below |
| 1 | `{20.0.0}` | release 2019's with `CCustomLineStyle` 3, `CRenderingOptions` 39 | the intermediate build labeled 2020, below |
| 1 | `{21.0.0}` | release 2020's with `CLayerGroup` 3, `CViewPage` 14 | the stream build labeled 21, below |
| 1 | `{99.1.0}` | release 2018's | refused by the grammar: the label names no release. Relabeled as 2018, the body reads whole |

Three files therefore hold a layout that is not their label's, and each
says so in its map. The grammar reads the map where it decides these
rules, and keeps every other rule on the release:

| rule | asks | answer |
|---|---|---|
| `space_has_groups` | whether the map lists `CLayerGroup` | the group block follows a space's active layer (§14.5) when it does |
| `group_run_len` | the version of `CLayerGroup` | the block ends in six zero bytes from 3, else five |
| `early_build` | release 7 and `CRenderingOptions` below 35 | the display settings are release 6's and the file has no final byte |
| `view_has_aa_byte` | release 7 or later, and not the early build | the file ends in the anti-aliased-textures byte |
| `empty_layers_have_active` | the release alone | release 3 stores no active-layer pointer after an empty layer list |

Each rule is a **candidate** resting on one file, and no committed file
holds any of the structures. The files are pinned by hash in
`corpus/builds.sha256` with the 8-bit file of §2 and the file of §10.5's
type `0x14`, five in all, and read by an opt-in test
(`docs/DEVELOPMENT.md`). Positions below are relative to a structure.
A model read from one of these files and written to a release is written
by that release's ordinary rules: the writer makes none of these builds.
The early build of release 7 is the exception. Written back at release
7 while its display settings are as read, the file keeps its own class
inventory and its 179-byte display block, since a reader sizes the
block from the inventory.

**The early build of release 7** (`{7.0.4591}`; 1 of 303 release 7
stream files outside the corpus, the other 302 listing 35, 9 and 22).
The map is release 7's (55 classes, `CAttributeNamed` 1,
`CComponentBehavior` 5) except three numbers that lie between release
6's and 7's: `CRenderingOptions` 32 (release 6: 32), `CBackgroundImage`
6 (1) and `CSketchUpModel` 21 (18).

- **Display settings.** The block is the 179 bytes of release 6
  (`rendering_len`, §14.4), not 187: the display settings and what
  follows them up to the model's space take 8 bytes fewer than in a
  regular release 7 file. The model reads the fields past +178 as the
  default document's, as in release 6.
- **No final byte.** The file ends one byte early. A regular release 7
  file ends in the anti-aliased-textures byte (§14.4,
  `has_view_watermarks`); this one ends in 12 zero bytes, and the
  setting reads as unknown. The view's watermark list, which release 7
  introduces with the byte, is present.

The three class numbers separate the files of releases 6 and 7 alike,
so the file does not say which of them the layout follows. The rule
takes `CRenderingOptions`, the class of the display settings, and
applies at release 7 only. Whether the missing byte follows that number
or the 179-byte block is not shown either: both are absent in the one
file and present in every other.

**The intermediate build labeled 2020** (`{20.0.0}`; 1 of 152 stream
files labeled 20 outside the corpus, the other 151 listing
`CLayerGroup` 2). The map is release 2019's 60 classes with two of
2020's numbers, `CCustomLineStyle` 3 and `CRenderingOptions` 39. It
does not list `CLayerGroup`, and `CLayerManager` 4, `CSkpStyle` 1 and
`CViewPage` 12 are 2019's. The file is release 2020's layout without
the group block: after the model's active-layer pointer comes the
definition count (`01 00 00 00`) and the definition's class tag, where a
regular file has the 16 bytes of §14.5 between them. The dash patterns
and the 213-byte display settings are 2020's, as `CCustomLineStyle` 3
and `CRenderingOptions` 39 say. `CLayerManager`, `CSkpStyle` and
`CViewPage` change no byte the grammar reads (§14.5). Presence by the
map gives the release's own answer for every other file: none of the
7,793 stream files labeled below 20 outside the corpus lists
`CLayerGroup`.

**The stream build labeled 21** (`{21.0.0}`; 1 of 7,948). Releases 2021
and later are the 2026 container (§16), and this is the only stream file
outside the corpus labeled 21 to 27. The map is release 2020's 61
classes with `CLayerGroup` 3 and `CViewPage` 14. The file reads whole
and reproduces under release 2020's rules with one difference: the
group block is 17 bytes, its closing run six zero bytes where 2020 has
five. The model and each of the 10 definitions hold one, 11 in all, and
the sixth byte is zero in each. What it stores is unknown; the reader
keeps it and writes it back. The file holds no scene and no layer
folder, so what `CViewPage` 14 and `CLayerGroup` 3 change in those
objects, if anything, is unwitnessed: they are read as 2020's.

The grammar reads a stream body labeled 21 only when its map is this
one, entry for entry, and refuses any other stream body labeled 21 or
later. The reader reports the label as stored and names no release for
the file.

**Release 3: no active layer after an empty layer list**
(`empty_layers_have_active`). The 8-bit file of §2 is release 3's layout
except in one definition, its fourth, whose layer list is empty (count
0). The first three definitions hold one layer each, followed by a
2-byte back-reference to it as the active layer. In the fourth, 14 zero
bytes lie between the end of the drawing-element base and the entity
count, where the material count (4 bytes), the current material (2),
the layer count (4), the active-layer pointer (2) and the definition
count (4) would take 16. Read without the pointer, the file reads whole
and reproduces. No other stream file at hand has a space with an empty
layer list, in the corpus or among the 7,793 labeled below 20 outside
it, so the rule's scope is an assumption in both directions: that every
release 3 file omits the pointer, and that every later release stores
it. The one file does not say whether the omission belongs to release
3, to its build or to the 8-bit form.

## 15. Known unknowns

Every byte of a 2017 file is framed (§4); what follows is framed and
not understood, or understood and not decoded. None of it blocks reading
geometry. Anchors refer to the owning section.

Every structure a file at hand holds has a layout. What is framed and
not understood inside two of them:

- **CBackgroundImage** (schema 10), a scene's matched photo: which
  point of the twelve is which, the u8 and the 36 bytes after them,
  constant in both files that hold the object (§10.10).
- **CConstructionPoint** (schema 0): the u8 after the points (§10.3).

Classes the version map lists that no observed file holds as objects:
CAttribute, CComponent, CComponentBehavior, CConstructionGeometry,
CDefinitionList, CDimension, CDimensionStyle, CDrawingElement,
CEntity, CFontManager, CLayerManager, CMaterialManager, CPageList,
CRelationshipMap, CRenderingOptions, CSchemaFile, CSchemaFilterFile,
CShadowInfo, CSketchCS, CSketchUpModel, CSketchUpPage,
CSkpStyleManager, CTextStyle, CTexture, CWatermarkManager: base classes
and managers whose fields the stream holds inline (§4).

Unknown bytes inside otherwise-exact records:

- The sixth byte that ends the group block of the stream build labeled
  21; what the three class numbers of the early build of release 7
  mark (§14.6).
- Attribute value type `0x14`: the order of the nine matrix values, the
  unit of the three and the meaning of the thirteenth (§10.5).
- The root header's first three u32, which vary between files, the 15
  bytes after the first thumbnail and the 8 bytes after the display
  settings (§4).
- CFaceTextureCoords: the leading u32; the per-side trailing f64 triples;
  the two flag u32s; which record SketchUp applies where a face holds
  several, and what a record on an edge does (§9.1).
- Which value SketchUp obeys where `NamedOptions` and `UnitsOptions`
  hold one unit key with two values (§4).
- Geometry SketchUp was not shown: a loop with a spur, an edge without
  ends, an edge no entity list names and a face with no loop (§5.3,
  §6.2, §6.3).
- A hole's winding is kept as stored and not checked: no finding names a
  hole that runs counter-clockwise about the normal, and SketchUp was not
  shown one (§6.3, §17.6).
- An occlusion map at a build whose row has none: a write for 2025 or
  2026 leaves it out, with a note.
- Custom line styles are not read into the model.
- CComponentDefinition: the byte after the timestamp, the point after
  it, and the u32 after the behavior (§7.1).
- CMaterial: the colorize type; the texture's attribute-container
  pointer beyond the one plugin dictionary observed (§8.1).
- CCamera: body bytes 105–128, tail `+0`, and the fields marked
  undecoded in §16.9 (§10.6).
- CLayer: the two bytes after the internal name; the second pid field's
  role; the color transparency, which the flag never applies (§8.3).
- CCurve's u8; what a CRelationship means, in a definition or in the
  model's own list (§6.4, §7.1).
- What SketchUp's content dumps show and no stored value explains: the
  turn added to a closed arc's end angle (§6.4), the curves a release 3
  file loses and the one it starts at its other end (§14.4), the sun
  flag of a release 5 definition (§14.4), and what a dimension's second
  text position is (§10.1).
- The last two bytes of CConstructionLine's 4-byte tail (§10.3).
- Which of the two places SketchUp displays the X-ray opacity from. The
  web app's download of `corpus/2013/box.skp`
  (`corpus/pairs/webapp/box-from-2013.skp`) holds 0.5 in `0x7378` and
  0.65 in item 2008 of its current-settings document, so the display
  settings (§10.7, +179) and the current style's item (§10.8) convert
  separately.
- CDimensionLinear and CText: the constant fields and single-valued
  candidates marked in §10.1 and §10.2; the anchor's u32 (4); what an
  anchor of kind 12 attaches to, and anchor kinds other than those
  §10.1 lists; what the second entity of an anchor is.
- CDib subtypes 0, 5 and 6, if any exist, and the type a 2026 file
  gives an image that is not a JPEG or a PNG (§8.2, §16.6).
- CSkpStyle: the empty string and the u32 (3); CWatermark: the u8 (0) —
  constant in every file (§10.8).
- Rendering options: the undecoded bytes of §10.7's table.
- Shadow info: the fields that are constant in every file (§10.9).
- CViewPage: the two f64 (§10.10).
- The document tail: the 70 zero bytes, the bytes around the font list
  and the undecoded bytes of the annotation defaults (§10.11).

CSectionPlane and CImage extents are pinned by a directly following
record (feature-pack.skp, house-plus.skp).

Narrow-oracle semantics: the horizontal-face frame rule (§9.2) is
validated on exact ±Z normals; behavior within ~1e-9 of ±Z is untested.
Instance-material inheritance beyond observed child-wins cases is
unproven.

## 16. The SketchUp 2026 container

Evidence: the files of `corpus/2026/` and
`corpus/third-party/theater-2026.skp`, each the SketchUp web app's
conversion of the same-named 2017 file (`{26.2.0}`), plus two third-party
production models converted the same way and kept outside the
repository. The files of `corpus/2027/` (`{27.0.267}`) are SketchUp 2027
saves, each the same base model with one feature added or one setting
changed (`corpus/2027/README.md`); they pin everything added after 2017,
§16.17 to §16.26, and the format is otherwise the one of the 2026 files.
Its `rev-` files, SketchUp files with one version field changed, pin the
model revision (§16.27).

The files of `corpus/2021/` to `corpus/2025/` are saves of SketchUp 2021
to 2025 and of the web app in those years, made by third parties and
committed whole and unmodified (each directory's README gives a file's
origin, license and hash). They pin what differs from one build to the
next (§16.27). A count in this section may also run over the 267
confirmed saves outside the corpus, which
`corpus/saves-2021-2025.sha256` pins by hash; a claim cites a corpus
file wherever one holds the fact. The corpus holds one build of 2026,
the web app's. A count for the others runs over 92 confirmed saves of
2026 outside the corpus, 28 of the web app and 64 of seven desktop
builds, which `corpus/saves-2026.sha256` pins by hash; it is cited as
"N of 92". A **confirmed save** is a file with
all four marks of SketchUp's own writer:

- the last entry of its save history (§16.27) names `SketchUp Client
  (Windows)`, `(Mac)` or `(MacQt)` followed by the version of the header
  string, or `SketchUp Web`;
- every ZIP local header has version-needed `0x2d` and a 20-byte extra
  field;
- the integrity word (§16.15) checks, and every compressed entry is the
  stream zlib gives for its content at the entry's level (§16.1);
- the first entry is `meta/model_thumbnail.png`.

A file that fails one of them is read like any other and is evidence for
no layout: a header string can be copied by any tool. Neither is a file
that holds an earlier whole copy of itself (§16.1), whatever its marks. Third-party files
have no COLLADA export and no content dump; what they pin is checked by
reproducing them byte for byte and by the rebuild of §16.27.

Persistent ids survive the web app's conversion of a 2017 file (renumbered only where
the 2017 file held duplicates), so every field below is pinned to the
value the 2017 decode gives for the same entity. `tools/skp26.py` is the
instrument; `crates/skpwright/tests/read_archive.rs` checks every corpus pair
equivalent, and the COLLADA-oracle tests run on the 2026 files as well as
on their originals.

Settings the corpus files do not vary are pinned by **one-change pairs**:
`box.skp` saved twice with exactly one setting changed, either edited in
the SketchUp web app and downloaded, or edited in SketchUp Make 2017
(Save A Copy) and converted by the web app; each pair is diffed record
by record. A style setting also appears in the style document
(`styles/*/style.xml`) as `<sty:item id="N">`; tables give that id in
brackets. Colors are 4 bytes R, G, B, A (`12 34 56 FF` for RGB
18, 52, 86); `style.xml` writes the same four bytes as a signed i32.

### 16.1 Container

```
0x00  FF FE FF 0E + "SketchUp Model"     string record (§2.1)
0x20  FF FE FF 08 + "{26.2.0}"           version string record ({27.0.267}: FF FE FF 0A …)
0x34  13 bytes                            56 46 46 08 00 01 00 + u16 revision (11 00; §16.27) + the integrity word (§16.15)
0x41  ZIP archive                         PK\x03\x04 …, EOCD at the end
```

The 13 bytes follow the version string record, so they start at 0x34
after an 8-character string and at 0x38 after a 10-character one
(`corpus/2021/tool_holder_4.skp`, `{21.1.0}`, at 0x34;
`corpus/2021/Clip2040_v1.skp`, `{21.1.332}`, at 0x38). Their first seven
bytes are the same in every committed file of `corpus/2021/` to
`corpus/2027/` and in all 267 confirmed saves outside the corpus
(`corpus/saves-2021-2025.sha256`); the revision runs from 8 to 18
(`08 00` at 0x3f of `corpus/2021/battery_door.skp`).

ZIP offsets count from the archive's first byte. Entries are
stored or DEFLATE-compressed with valid CRC-32s:

| entry | contents |
|---|---|
| `model.dat` | the model: a record tree (§16.2) |
| `meta/meta.dat` | the same record format (§16.2) with one-byte tag values: a `0x64` container holding `0x75` the version string (`26.2.0`), `0x76` u16 (26), `0x77`/`0x73` u16 (1, 1), `0x74` u16 the model revision (17; §16.27), `0x66` the model GUID (16 bytes, new on every save), `0x67`/`0x68` the two preview image records, and last `0x78` the save history (§16.27); a `{27.0.267}` file holds `27.0.267`, 26, 3, 1, 18. The values of each build, and the records between `0x68` and `0x78`, follow the table |
| `materials/<name>/material.xml` | one per material and per layer (`Layer_<name>`); §16.6 |
| `materials/<name>/<image>` | texture images, byte-identical to the 2017 embedded images; a physically based material's maps are re-encoded PNGs (§16.20) |
| `hatchpatterns/<name>/hatchpattern.xml`, `hatchpatterns/<name>_1/thumbnail.jpg` | a hatch pattern's definition, and its preview (§16.17) |
| `environments/<name>/environment.xml`, `sky.hdr`, `thumbnail.jpg` | an environment's settings, image and preview (§16.21) |
| `thumbnails/<definition>.png`, `meta/*_thumbnail.png`, `scene_thumbnails/*.png` | preview images |
| `styles/*/style.xml`, `watermarks/*`, `classifications/*.skc` | display and classification assets |

The 2017 header's per-model GUID (§2) is not carried over: the
conversion writes a new GUID into `meta/meta.dat` (`0x66`), and the 2017
value appears nowhere in the archive.

The records of `meta/meta.dat` come in one order in every committed file
of `corpus/2021/` to `corpus/2027/` and in all 267 confirmed saves
outside the corpus: `0x75`, `0x76`, `0x77`, `0x73`, `0x74`, `0x66`,
`0x67`, `0x68`, `0x69`, `0x6a`, `0x6b`, `0x6c`, `0x6e`, `0x71`, `0x79`,
`0x72`, `0x6d`, `0x70`, `0x6f`, `0x78`. Offsets below are in the
decompressed entry.

| tag | contents |
|---|---|
| `0x75`, `0x76`, `0x77`, `0x74` | the version string without braces, two u16 and the model revision; they follow the build (§16.27). `0x75` is at 0x6; `0x76`, `0x77` and `0x74` are at 0x14, 0x1c and 0x2c after an 8-character version (`corpus/2021/Clip2040_v1.skp`) and at 0x12, 0x1a and 0x2a after a 6-character one (`corpus/2021/tool_holder_4.skp`) |
| `0x73` | u16, 1 in every corpus file. The web app refuses a file that holds 1000 (§16.27) |
| `0x67`, `0x68` | each `0x2328` {`0x2329` the image type, `0x232a` the archive path}: `meta/model_thumbnail.png` and `meta/preview_thumbnail.png`, type 4 (PNG) |
| `0x69` | u8 1 in every corpus file (undecoded) |
| `0x6a`, `0x6b` | strings, empty in every corpus file but one, a template, where they read as its name and description (`corpus/2024/startup_seed.skp`: `Plan View` at 0xb9, a sentence about the template at 0xc8; **candidate**). Non-empty in 29 and 22 of 267 confirmed saves outside the corpus |
| `0x6c`, `0x6e` | empty in every corpus file; `0x6c` is empty in all 267 confirmed saves outside the corpus and `0x6e` holds text in one (undecoded) |
| `0x71`, `0x72` | u8 0 in every corpus file (undecoded) |
| `0x79` | u8 0; absent at revision 8 and present from revision 11 (§16.27; `corpus/2021/Clip2040_v1.skp` at 0xda, where `corpus/2021/battery_door.skp` holds `0x72`) |
| `0x6d` | the name of the model's length unit, singular but for inches: `Inches`, `Feet`, `Millimeter`, `Centimeter`, `Meter` (`corpus/2021/Clip2040_v1.skp` 0xe8 `Millimeter`; `corpus/2022/paraspigoli.skp` 0xe6 `Centimeter`; `corpus/2022/minecraft_torch.skp` 0xe6 `Meter`; `corpus/2025/genuine_count_2.skp` 0xe8 `Inches`; `corpus/2026/units-engineering.skp` 0xe6 `Feet`). Outside the corpus: 214 `Millimeter`, 27 `Meter`, 18 `Inches`, 8 `Centimeter` of 267 confirmed saves |
| `0x70` | u8 1 in every corpus file, and 0 in some saves of six builds outside the corpus (below; undecoded) |
| `0x6f` | a string: the path the file was saved to, on the saving machine. A desktop save holds a local path, a web-app save a path under `/files/offline/` or `/tmp/`. It can be empty (`corpus/2023/openskptestcube_1_2023.skp` at 0xfa; `corpus/2024/OVHD_PANEL_SUPPORT.skp` at 0xff) |

Each entry's general-purpose flag word records the zlib level it was
written at. In the files of `corpus/2027/` (every entry method 8):

| flags | level | entries |
|---|---|---|
| `0x0006` | 1 | `model.dat`, `meta/meta.dat`, `materials/*/material.xml`, `styles/*/style.xml` |
| `0x0000` | 0 (stored blocks) | PNG and JPEG entries, `classifications/*.skc`, and everything under `environments/`, `environment.xml` included |
| `0x0002` | 9 (maximum) | `hatchpatterns/*/hatchpattern.xml` |

The files of `corpus/2021/` to `corpus/2025/` hold the same flags for
the same kinds of entry, and all 267 confirmed saves outside the corpus
write back byte for byte from their entries' content at these levels.

The entries are listed in this order: `meta/model_thumbnail.png`,
`meta/preview_thumbnail.png`, `meta/meta.dat`, `hatchpatterns/`,
`materials/`, `matched_photos/`, `watermarks/`, `thumbnails/`, `styles/`,
`environments/`, `classifications/`, and `model.dat` last
(`corpus/2027/i-hatch-texture.skp`, `g-env.skp`, `g-pbr-full.skp`;
`corpus/2026/match-photo.skp`; `corpus/2022/minecraft_torch.skp` for
`watermarks/` and `thumbnails/`). No confirmed save of 2021 to 2025
holds `matched_photos/`, so its place there is a **candidate** taken
from the 2026 file. No file holds `environments/` together with
`scene_thumbnails/`, or `matched_photos/` together with `hatchpatterns/`,
so the order within each pair is unobserved.

Inside a material's folder the texture images come first, then
`material.xml`, then `thumbnail.jpg`
(`corpus/pairs/webapp/box-mat-alu.skp`, `materials/[Aluminum]/`). Inside
an environment's folder the image comes first, then `environment.xml`,
then `thumbnail.jpg` (`corpus/2027/g-env.skp`).

A level-9 stream (all 25 in the corpus) is
reproduced by zlib 1.2.12 at level 9, and by this project's encoder
(`docs/WRITING.md`).

A file can hold one thumbnail: no `meta/preview_thumbnail.png`, and
`meta/meta.dat` as the second entry (5 of 267 confirmed saves outside
the corpus, all `{25.0.634}`, and 9 of 92, all `{26.2.243}`; no corpus
file). The bytes under `meta/model_thumbnail.png` can be a JPEG
(`ff d8 ff e0`), which `0x67` then declares as type 1 with a quality
`0x232c` of 90 (5 of 267, all `{25.0.634}` saves of one author;
**candidate**). Four files of 2026 outside the corpus hold a JPEG there
too.

Meta `0x70` is 0 in saves of six builds, and each of the six also has
saves that hold 1 (**candidate**: every corpus file holds 1):

| build | saves with 0, among the 267 or the 92 | thumbnails in those saves |
|---|---|---|
| `{21.1.0}` web | 2 of 5 | two |
| `{21.1.298}` | 1 of 3 | two |
| `{22.0.0}` web | 15 of 39 | two |
| `{22.1.0}` web | 4 of 18 | two |
| `{25.0.634}` | 5 of 7 | one |
| `{26.2.243}` | 9 of 11 | one |

Every save with one thumbnail holds 0, and a save with 0 can hold two,
so the value is not the thumbnail count. What it records is not known.
One save of each build is pinned by `corpus/real-files.sha256`.

A file that holds two whole `.skp` files end to end, each with its own
header and archive, is read as the last of them (**candidate**: 2 files
outside the corpus hold two; one holds two different saves and the web
app shows the second, the other two identical ones). Such a file is not
a confirmed save.

### 16.2 The record tree

`model.dat` is a single record; every record is

```
u16 tag | u32 length | payload[length]
```

and a container's payload is exactly a sequence of child records. Tags
are **type-scoped**: one tag has one meaning wherever it appears, so the
structure is self-describing and a reader skips unknown records by
length. Leaf payloads are not self-describing — an all-zero f64 triple
also tiles as four empty tag-0 records — so a reader descends only into
tags known to be containers.

The web app opens a file that holds a record no build writes, added
last under `0x01f4` or under the top record of `meta/meta.dat`, and one
that holds an archive entry no build writes. Its download holds none of
the three (§17.7).

- **Ids**: an id is stored as a little-endian unsigned integer exactly
  as wide as its value needs (1–3 bytes observed; theater-2026 reaches
  3). This replaces every 2017 scale escalation (§11).
- **Id lists** (`0x138e`): repeated `<width:u8> <id>`.
- **Strings**: raw UTF-8, length from the record.
- **Numbers**: `f64` little-endian; transforms are 13 f64 exactly as in
  2017 (§7.3), coordinates f64 inches.

### 16.3 Top-level sections (children of `0x01f4`)

| tag | contents |
|---|---|
| `0x0209` | model attribute dictionaries (§16.8) |
| `0x0200` | option sets (§16.12) |
| `0x01f5` | `0x03e8 > 0x03e9`: the next persistent id to allocate (above every id in the file; ids need only be unique — a written file with fresh ids past the model's opens) |
| `0x01fa` | camera `0x34bc` (§16.9) |
| `0x01fb` | rendering options `0x733c` (§16.10) |
| `0x0204` | shadow info `0x6590` (§16.11) |
| `0x01fc` | `0x4650`: drawing element and four f64 triples `0x4651`–`0x4654` holding (0,0,0), (1,0,0), (0,1,0), (0,0,1) in every observed file — the model axes (**candidate**; never moved in the evidence) |
| `0x0208` | line styles `0x4074 > 0x4075 > 0x4076` ×N (§16.14) |
| `0x0211` | hatch patterns `0x7d00 > 0x7d01 > 0x7d0a` ×N (§16.17); an empty `0x7d01` when there are none |
| `0x01f7` | materials: `0x30d4 > 0x30d5 > 0x32c8` ×N, and `0x30d6` the current paint material id (§16.6) |
| `0x01f8` | layers: `0x3a98 > 0x3a99 > 0x3c8c` ×N; `0x3a9a` the current layer id; `0x3a9b > 0x3e80` the layer-folder root (§16.6, §16.18) |
| `0x01fd` | fonts: `0x4e20 > 0x4e21 > 0x5014` ×N (§16.13) |
| `0x01fe` | text defaults `0x57e4` (§16.13) |
| `0x01ff` | dimension defaults `0x5fb4` (§16.13) |
| `0x0203` | watermarks `0x2cec > 0x2ced > 0x2ee0` ×N (§16.14) |
| `0x01f9` | definitions: `0x1770 > 0x1771 > 0x157c` ×N (§16.5) |
| `0x01f6` | the model's own entities: one entity container `0x1388` (§16.4) |
| `0x0206` | styles `0x6978` (§16.14) |
| `0x0207` | scenes `0x6d60` (§16.15) |
| `0x0205` | classification: `0x6784` {`0x6785` source path, `0x6786` name, `0x6787` archive entry} |
| `0x020e` | a behavior record `0x1b58` for the model itself (all fields 0 in every observed file; §16.5) |
| `0x020c` | u8: anti-aliased textures (Model Info ▸ Rendering; the 2017 flag is in §10.11) |
| `0x0210` | environments `0x7918` {`0x7919` the list, `0x791a` the current environment} (§16.21); an empty `0x7919` when there are none. Present from `{25.0.571}` (`corpus/2025/genuine_count_2.skp` at 0x194a), absent before (§16.27) |
| `0x020f` (u32 0) | constant in every file of `corpus/2021/` to `corpus/2027/` (undecoded) |
| `0x0214` (u8 0), `0x0213 > 0x7d64 > 0x7d65` | constant where present (undecoded): in every `{26.2.0}` and `{27.0.267}` corpus file (`corpus/2026/box.skp` at 0x1c138 and 0x1c223) and in no save of 2021 to 2025 (§16.27). The one save of `{26.0.248}` and the one of `{26.0.428}` among the 92 hold `0x0214` and no `0x0213` (**candidate**) |
| `0x020d` | u32: 1 in every file the web app saved right after loading (the thirteen conversions of `corpus/2026` added with `match-photo`, each after a reload), 2 and 3 in corpus files it converted later in one session (`feature-pack`, `house-plus`): state of the app session, not of the model; carried as `Model::app_session_count` |
| `0x0201` | matched photos `0x2904` ×N (§16.15); empty when there are none |
| `0x0202` | the id of a matched photo; present only when one exists (`match-photo`: its one photo) |
| `0x020a` (the string `meta/meta.dat`) | constant in every file of `corpus/2021/` to `corpus/2027/`; the first section |
| `0x0063` (u32 0) | constant where present: the first record of `0x01f4` from revision 12 (`corpus/2022/Camera_holder_Magician.skp` at 0x6), absent at revisions 8 and 11 (`corpus/2021/Clip2040_v1.skp`; §16.27). The same word is the first record of `0x01f9`, `0x1770` and `0x1771`, the definition list (0x10b6, 0x10c6 and 0x10d6 of the same file) |
| `0x0215` | the procedure registry `0x7d82` ×N (§16.26); an empty `0x7d82` when there are none |
| `0x0218` | the coordinate reference system `0x7e90` (§16.23); an empty `0x7e90` when none is set |

`0x0210`, `0x0211`, `0x0215` and `0x0218` are the last sections of a 2027
file, in the order `0x0206`, `0x0210`, `0x0213`, `0x0207`, `0x0205`,
`0x020e`, `0x020f`, `0x0215`, `0x0218` (`corpus/2027/g-crs.skp`; `0x0211`
follows `0x0208`). `0x0211`, `0x0215` and `0x0218` are absent from all 91
files of `corpus/2026` (and from `theater-2026.skp`); every SketchUp 2027 file of `corpus/2027` holds
all four, empty when the feature is unused (`rev-r74-0-box.skp` is a
web-app file with one field changed, §16.27). `0x0210 > 0x7918 > 0x7919` is empty in the
2026 files and in every save of 2025 (`corpus/2025/`, and 13 of 13
`{25.0.x}` saves among the 267 confirmed saves outside the corpus).

A file of 2021 to 2025 holds the same sections in the same order, less
those its build does not write: `0x0063`, `0x0210`, `0x0213` and
`0x0214` by the rules of §16.27, and `0x0211`, `0x0215` and `0x0218`,
which no save before 2027 holds. `corpus/2021/battery_door.skp`
(`{21.0.339}`) holds none of the seven.

### 16.4 Entities

Common headers:

| tag | meaning |
|---|---|
| `0x05dc` | entity base: persistent id `0x05de`; attribute container `0x05dd` when present |
| `0x07d0` | drawing element: entity base, material ref `0x07d1`, layer ref `0x07d2`, flags byte `0x07d3` |

Material and layer refs are the ids of the material/layer records; an
absent layer ref is the default layer. For a face, `0x07d1` is the
**front** material. Flags `0x07d3`: `0x01` hidden, `0x02` casts
shadows, `0x04` receives shadows, `0x08` soft, `0x10` smooth, `0x20`
locked; the record is omitted when the byte would be 0. Bit `0x40` is
undecoded: 36 faces in 18 files of `corpus/2027/` hold it
(`g-def-thumbcam.skp`: `46` at 0x1b75e). No committed file of another
release does, but desktop saves of 2026 do (37 of 92; by build in
§16.27, a **candidate** for 2026 with six saves pinned by
`corpus/real-files.sha256`). It is a value of the face and not of the
build: a save that holds it has it on some faces only, from 1 of 508 to
27 of 30, and one build has 10 saves with it and 14 without. Hidden,
soft and
smooth are pinned across 33,041 theater edges and 13,268 faces; casts,
receives and locked by one-change pairs on a component instance (web-app
edits of `box.skp`) and by the 2026 saves of the three `box-component`
variants of §5.2, which carry the same three changes.

An entity container `0x1388` (the model's, or a definition's) holds a
drawing-element header (its id is the id instances refer to) and pools:

| pool | item | fields |
|---|---|---|
| `0x1389` vertices | `0x09c4` | entity base, point `0x09c5` (3 f64) |
| `0x138a` edges | `0x0bb8` | drawing element, start vertex `0x0bb9`, end vertex `0x0bba`, owning curve `0x0bbb` (when a curve member) |
| `0x138b` faces | `0x0dac` | drawing element, plane `0x0dad` (a, b, c, d), loops `0x0dae`, back material `0x0daf` |
| `0x138c` components | `0x1964` | instance (§16.5) |
| `0x138d` groups | `0x1d4c` | wraps one `0x1964` instance |
| `0x1390` images | `0x1f40` | wraps one `0x1964` placement of an image definition |
| `0x1391` guide lines | `0x4269` | base `0x4268`, 8 f64 `0x426a` (point, unit direction, parameter bounds), the dash pattern `0x426b` (u16 mask: `0xffff` solid, `0x3333` `-`, `0x8888` `.`, `0xf0f0` `_`, `0x1c47` `-.-`; `corpus/2027/j-guide-stipple.skp`). In releases 2018 to 2020 it is the first two bytes of the guide's four tail bytes (`corpus/2020/guide-stipple.skp`), zero in a guide never set |
| `0x1392` guide points | `0x426c` | base `0x4268`, point `0x426d`, tape-measure anchor `0x426e`, the 2017 u8 `0x426f` (§10.3) |
| `0x1393` section planes | `0x445c` | drawing element, plane `0x445d` (4 f64), name `0x445e`, symbol `0x445f`, hatch pattern id `0x4460` when one is set (§16.19) |
| `0x1394` | — | id of the active section plane (present only while one is active; read as `GeometryRun::active_section`) |
| `0x1395` 3D polylines | `0x4844` | drawing element, points `0x4845` (n × 3 f64, inches; §10.13) |
| `0x1396` curves | `0x4a38` | entity base, member-edge count `0x4a39` (sums equal the edges carrying `0x0bbb`), `0x4a3a` u8 0, first and last member edge `0x4a3b` / `0x4a3c`. They are the pair of §6.4: each conversion of a 2017 corpus file, with `theater-2026`, stores for every curve the pair that rule gives from the stored order of its original (11,225 curves), and the first is the edge SketchUp's content dump of the original starts the curve with. An arc's are the edges at its start and end angle (`0x4c2d`), whichever way they run and wherever their storage starts (`corpus/2021/battery_door.skp`: a full circle whose first edge is not its first stored one). The direction of the member edges does not decide the pair: the web app kept all 88 curves of the template figure with the two ends of three open curves named in either order, and its download names them in the order given (`probes/curve-ends-before-web.skp`, `probes/curve-ends-after-web.skp`). SketchUp drops a curve whose two edges do not match it (a written file re-saved, `docs/WRITING.md`), and an arc whose angles are not those of its chain's ends whichever edges are named (§17.5) |
| `0x1397` arc curves | `0x4c2c` | curve `0x4a38`, arc frame `0x4c2d` (16 f64): center, unit normal, plane offset (−normal·center), the radius-scaled x axis, the y axis (normal × x), the radius, and the start and end angles from the x axis (radians; a full circle ends at 0 or 2π). The 2017 body (§6.4) holds center, normal, x, start, end, y |
| `0x1398` texts | `0x55f0` | §16.13 |
| `0x1399` dimensions | `0x5bcc` | §16.13 |
| `0x139a` radial dimensions | `0x5dc0` | §16.13 |
| `0x138e` | — | id list of the container's top-level entities, in order; absent from a container with none (`empty`) |
| `0x13a0` | — | the container's bounding box: min and max corners (6 f64, inches), present exactly when bit 0 of `0x139f` is set. It is the box around the vertices; the 3D polyline points; the guide points (the point, not the tape anchor: `construction-point`) and the guide lines' anchor points (`guide`); the leader end of each radial dimension (§10.12) and of each pushpin text (its anchor plus the leader offset); both ends of each linear dimension's line (the anchors moved by the offset, `0x5bd1`, §16.13); and, for each placed instance, group and image, the eight corners of the placed definition's box under the placement transform. Section planes and screen texts do not count. All 1,481 containers of the 2026 corpus and theater-2026 match this to within 1e-6 inch; where placement transforms are composed, the values differ in the last few bits |
| `0x139f` | — | u8 bit set, present from `{24.0.594}` (`corpus/2024/OVHD_PANEL_SUPPORT.skp` at 0x2680) and absent before (`corpus/2024/formulas.skp`, `{24.0.553}`; §16.27). Bit 0: the container holds entities and is in the model — the root, or a definition placed from the root directly or through other placements; SketchUp caches the bounds `0x13a0` of exactly those containers. An unplaced definition, a definition placed only inside unplaced ones, and an empty root have it clear (all 1,481 containers of the 2026 corpus and theater-2026). Values: 1 on 632 of the 728 corpus containers, 0 on 87, 3 on 7, 5 on 2; theater-2026 holds 753 more, 720 with 1 and 33 with 0. Bits 1 and 2 appeared when a text and a section plane were first created (web-app pairs; `house-plus` holds 5, `feature-pack` 1); they do not follow the container's content, the definition flag or the kind (`feature-pack` holds texts and section planes with 1, a root with neither holds 3), so they record history, and their meaning is **undecoded**. Carried as `GeometryRun::container_flags`; a writer derives bit 0 |
| `0x139d` snaps | `0x7530` | §16.25 |
| `0x13a4` | — | in the entity container of a procedure's definition: `0x13ec > 0x1388`, an entity container holding the result (§16.26) |
| `0x139b`, `0x139e` | — | `0x139b > 0x639f > 0x63a0`: the container's relationships, `0x639c` ×N {`0x639d`, `0x639e` the two related entities' ids} (§7.1; empty `0x63a0` when there are none); an empty `0x139e`, present from `{21.1.331}` (`corpus/2021/Clip2040_v1.skp` at 0x12848) and absent before (`corpus/2021/SpacerConnector.skp`, `{21.1.299}`; §16.27) |

`annotation-order` holds every list in its root container:
`0x1395` comes between the guide points `0x1392` and the section
planes `0x1393`, and `0x139a` after the linear dimensions `0x1399`, as
the table lists them. `0x138e` follows the order the entities were made
in (there, edges and faces interleaved, the image after the texts and
dimensions, the circle, polyline and radial dimension last).

A face's loops: `0x0dae > 0x1194` (loop) `> 0x1195 > 0x0fa0` (edge use:
edge id `0x0fa1`, direction byte `0x0fa2`). The first loop is the outer
boundary. Each use names an edge and a direction byte: 0 runs the edge
from its start vertex to its end vertex, 1 from its end to its start,
the same sense as the stream container's byte (section 6.3;
`corpus/2017/box.skp` at 0x11fa9 and its 2026 twin's `model.dat` at
0x1bcff hold 01 for the same use). Every loop then runs as the stream
container stores it (§6.3): the outer loop counter-clockwise about the
plane normal, as the COLLADA export winds it, and a hole clockwise
(`face-with-hole` of 2026, the two theater files and every committed
save of 2021 to 2025). Equivalently, use *k* names the edge from
ring[k−1] to ring[k], and its direction byte is 1 when that edge's start
vertex is ring[k]. SketchUp does not require a loop's uses to chain end
to start. The web app opened a 2027 file holding two loops that do not,
with no error or integrity warning (`probes/`, `proto-27`). A loop
wound against the face normal is read and written as the file holds it
(§17.6). The model's own container carries no `0x05de` id in its entity
base; every definition's does.

A loop of two uses is read where both run between the same two vertices,
whichever way each does; the ring is those two vertices, or one vertex
twice where the edge has no length. One edge used twice is such a loop,
in either direction and at any length. Both readers keep it and both
writers write it; `Model::validate` reports its face as
`FaceWithoutArea`. The reading rule is a **candidate** that no SketchUp
save witnesses: none of the 267 or of the 92 confirmed saves holds a
loop of fewer than three uses, the stream container does (§6.3), and the
rule is held by files Skpwright wrote
(`crates/skpwright/tests/followup.rs`, `audit_fixes.rs`). The web app
drops the one such loop it was shown (below). Two uses that join no
loop leave the face out with a diagnostic. No save among the 267 or the 92 holds an edge without both
ends either; the reader leaves one out with a diagnostic.

A loop can enclose no area. Two such loops are seen on one face: one of
two uses of the same edge in the same direction, and one of four uses
over two edges, the first edge used twice in the same direction and the
second once each way. Both readers keep such a loop and both writers
write it with the uses as stored, in either container. The SketchUp web
app opens a file that holds them with no error or warning, and its
download omits both: the face is stored with 14 holes and comes back
with 12 from a release 2015 file, from its same-release rewrite, and
from the same model written as a 2027 file. Seen on one file outside the
corpus (709f7b47); a candidate.

### 16.5 Definitions and instances

A definition `0x157c`:

| tag | meaning |
|---|---|
| `0x1388` | its entity container (§16.4); the container's id is what instances refer to |
| `0x157d` | GUID (16 bytes); rewritten whenever the definition's details are edited, and by the conversion for definitions whose entities were renumbered |
| `0x157e` / `0x157f` / `0x1580` | name / description / source path |
| `0x1581` | u32 UNIX time: the 2017 tail's timestamp (§7.1), equal in all 892 definitions of the converted corpus models |
| `0x1582` | u8 0/1 on every kind of definition: the 2017 u32 after the timestamp (§7.1); meaning undecoded |
| `0x1583` | kind: 0 component, 1 group, 2 image (pinned against the instances that place each of 949 definitions) |
| `0x1585` | thumbnail: `0x251c` holding `0x251d` camera (a `0x34bc` record, §16.9) and `0x251e > 0x2328` image {`0x2329` type (1 JPEG, 4 PNG — the 2017 `CDib` subtype, §8.2), `0x232a` archive path (`thumbnails/<definition>.png` or `.jpg`; the record, not the name, links the two), `0x232c` JPEG quality (JPEG only)} |
| `0x1b58` | behavior (below) |

A definition whose `0x1585` holds no `0x251e` has no image, even where
an entry of `thumbnails/` has the definition's name. In 1 of 267
confirmed saves outside the corpus one definition holds such a record,
and the record of another definition names the entry called after the
first (**candidate**; no corpus file).

Behavior `0x1b58` (one-change pairs on a web-app component):

| tag | meaning |
|---|---|
| `0x1b5b` | u8: glues to a surface |
| `0x1b59` | u32 glue plane: 0 any, 1 horizontal, 2 vertical, 3 sloped (reset to 0 when gluing is turned off) |
| `0x1b5c` | u8: cuts an opening (kept when gluing is off) |
| `0x1b5d` | u8: always faces the camera (set on the stock "Chris" figure) |
| `0x1b5e` | u8: shadows face the sun |
| `0x1b5a` | u32: 0, except `0x7A` and `0x7F` on two dynamic components (theater, feature-pack) — the same value as the 2017 field after the behavior bits (§7.1); meaning undecoded, carried as `Behavior::extra` |

An instance `0x1964`: drawing element (material ref = the instance's
paint, inherited as in §9.4), name `0x1965`, transform `0x1966` (13 f64,
§7.3), definition ref `0x1967` (the definition container's id), GUID
`0x1968`, and the id of a hatch pattern `0x1969` when the instance has one
(§16.17).

A definition made by a procedure holds one more record, `0x1588`
(§16.26), after `0x1582`.

### 16.6 Materials and layers

A material record `0x32c8`: entity base (the id faces refer to), name
`0x32cc` — the archive folder name: the material name with `* < > :`
and path separators replaced by `_` (2017's unnamed `*N` becomes `_N`,
`<Beige>` `_Beige_`), then a suffix on a collision, compared without case;
the texture image is stored under the basename of
`textureFilename`, which keeps the path a 2017 file recorded — and:

| tag | meaning |
|---|---|
| `0x32ca` | u8: 1 when the material belongs to another entity (every layer color, 166 of them; both image entities' `Image1`), else 0. One confirmed save outside the corpus holds 1 for a material that is on a face and on no image |
| `0x32cb` | empty in every observed file |
| `0x32cd` | u32 JPEG quality (0–100): 44, 53, 70, 80, 90, 92 and 99 observed, 70 the most common. Two library textures whose images use the standard scaled quantization tables store exactly those tables' quality (92); imported images with standard tables of quality 75–100 store 70, so the field is a quality setting rather than a measurement of the image. It is the "u32 after JPEG texture payloads" of 2017, value for value (§8.1). The quality record 0x32cd is present on every JPEG-textured material seen. On a PNG-textured material it is present with value 0 in `corpus/2026/png-texture.skp` and `corpus/2026/image.skp` and absent in `corpus/2027/g-pbr-full.skp`; what decides is not known (a candidate: the two 2026 files are the web app's conversions of stream files, the 2027 file was authored there). The writer omits it for a PNG it places, writes 70 for a JPEG or GIF that states none, and keeps what a read file stores |
| `0x32ce` | `0x2134`: archive path of the material's thumbnail, a `thumbnail.jpg` in the material's folder that follows `material.xml`. The web-app saves of `corpus/pairs/webapp/` hold it (`box-mat-alu.skp`: at model.dat 0xee5 and 0xf4b on listed materials, at 0xff3 and 0x1089 on layer color materials). Of the 267 confirmed saves outside the corpus, 13 of the 33 of 24.x and 9 of the 13 of 25.x hold one and none of 2021 to 2023; no rule for which files hold it is known (§16.16) |
| `0x32cf` | id of a hatch pattern, present only on a material that uses one (§16.17) |

The folder is not always what the name alone gives, so it is state of the
record. `corpus/2025/material_folder_names_2025.skp` holds, by material
name: `a/b` in `a_b`, `a_b` in `a_b_1`, `a:b` in `b_1`, `a*b` in `a_b_2`,
`a?b` in `a_b_3`, `.` in `.`, and 200 `x` in 58 `x`; its layer color
materials lie in `Layer_a_b`, `Layer_a_b_1` to `Layer_a_b_4`, `Layer_.`,
and for the 200-`x` layer in `Layer_` and 54 `x`. Candidates from this one
file: a collision is numbered `_1`, `_2`; a material's folder is cut at 58
and a layer color material's at 60, `Layer_` included. The names that
reach a cut are ASCII, so whether these count characters, UTF-16 units or
bytes is not known.

Its `material.xml` holds the rest, on one `<mat:material>` element:

- `name`: the original name (`*N` kept; SketchUp shows such a name as
  `Material<N>`: all 113 of them in the content dumps of the stream
  files, `corpus/truth`);
- `colorRed`/`colorGreen`/`colorBlue`; `trans` is the transparency, as
  in §8.1: the opacity is one minus `trans` when `useTrans` is `1`, else
  1. No separate color alpha is stored for a solid material (a 2017
  file's stored alpha byte is not carried over; §8.1): `*4` of
  `corpus/2017/feature-pack.skp` holds 255 at 0xc1fb and `*14` of
  `corpus/2017/house-plus.skp` 127 at 0xc561, both at an opacity of 0.5,
  and their conversions hold the same attributes but for the name and
  the color. A textured material keeps the alpha of its first color in
  `avgColor`, and none for its second. A layer's color alpha does not
  survive conversion to this container either: the layer is written
  opaque (`layer_alpha.rs`);
- `hasTexture="1"` with `<mat:texture textureFilename xScale yScale
  avgColor>`: the applied size in inches is (`xScale`, `yScale`);
  `avgColor` packs the average color as `0xAABBGGRR`. For a colorized
  texture (`type="2"`) the color 2017 files store (and exporters emit)
  is the tint `colorRed/Green/Blue` instead. For any other,
  `colorRed/Green/Blue` and `avgColor` are two values that can differ by
  rounding (`corpus/2026/house.skp` at 0x17429: 204, 176, 127 and 203,
  176, 126, as the two colors of the same material in
  `corpus/2017/house.skp`), and `avgColor`, with its alpha, is the
  material's color, as the first color is in a stream file (§8.1). That
  is a **candidate** for this container: it is taken from the stream
  originals, and no report by SketchUp of a 2021+ file's color was
  observed;
- `<mat:image path>`: `./<file>` relative to the material's folder, or
  archive-rooted (`materials/<other>/<file>`) when another material owns
  the bytes. Two materials with identical images can also each hold
  their own copy (1 of 267 confirmed saves outside the corpus);
- `colorizeType` (1 only on a library glass material), `workflow` (0),
  `pbrPromoState` (0; 2 on layer colors created in the web app) and a
  `<mat:pbrMR>` block (`enable_metalness`, `enable_roughness`,
  `enable_normal`, `enable_occlusion`, `roughness_texture_invert`,
  `metallicFactor`, `roughnessFactor`, `normalMapStyle`, `normalScale`,
  `occlusionStrength`, `baseColorFactor`) whose values are identical in
  all 323 materials of the 2026 corpus. SketchUp 2027 varies them
  (§16.20). A file before 2025 holds fewer of these names (§16.20).

A `trans` beside `useTrans="0"` is unused and kept as written, with or
without a `<mat:pbrMR>` block (`corpus/2021/Bloc_parebaignoire_TO_STL.skp`,
`materials/image/material.xml`: `trans="0.5" useTrans="0"` at 0x137, no
block).

A layer color material holds a thumbnail in web-app saves (`24.0.0` web
5 of 5 layer materials, `26.2.0` web 100 of 437) and in some saves of
the desktop builds 26.1.188, 26.1.189, 26.2.242 and 26.2.243 (29 of
their 49 saves among the 92, §16.27). No save of a desktop build of
2021 to 2025 or of 2027 holds one (0 of 133 layer materials at 25.x, 0
of 160 at `27.0.267`).

A material's attribute dictionaries are in the document and not in
`model.dat`: an `<n0:AttributeDictionaries count>` element inside
`<mat:material>`, in the namespace
`http://sketchup.google.com/schemas/1.0/types` that the element declares
with an `xmlns:n0` attribute, holding `<n0:AttributeDictionary name
count>` and `<n0:Attribute key type>` elements
(`corpus/2022/minecraft_torch.skp`, `materials/Ty_Red/material.xml`:
the declaration at 0x15c, the element at 0x199, two dictionaries of a
renderer). The `xmlns:` attribute is a namespace declaration and no
property of the material. No material record of `model.dat` holds a
dictionary in any archive file of the corpus. A layer color material's
document can hold the element too (**candidate**: 0 of 267 and 1 of 92,
a desktop save of 2026; `crates/skpwright/tests/diagnosis.rs`). The
model has no owner for the block, and it is kept as text.

An `<n0:AttributeDictionary>` has a `name` and a `count` and no type.
An `<n0:Attribute>` holds its value as text, with a `type` code:

| `type` | value | witness |
|---|---|---|
| 4 | integer | `corpus/2022/minecraft_torch.skp` |
| 6 | float | `corpus/2027/attr-nested.skp`, `materials/attr-mat/material.xml`, 0x506 (`2.5`); 58 of 267 confirmed saves outside the corpus hold a block |
| 7 | bool, `0` or `1` | `corpus/2023/test_axes.skp` |
| 10 | string, always in a CDATA section | `corpus/2022/minecraft_torch.skp`, `corpus/2022/paraspigoli.skp` |
| 11 | array, a `count` and nested `<value type="4">` elements | no corpus file |

The meanings are read from the shapes of the values, and the codes are
those of the value records of §16.8 (**candidate** for 11, which no
corpus file holds). A carriage return inside a CDATA section is
stored raw (3 blocks, none in a corpus file);
what SketchUp reads back from it is unmeasured. No file holds a value
with `]]>` in it or a string inside an array, so the writer's forms for
both, a split CDATA section and a CDATA element, are **candidates**. So
is an array at a `{21.x}` build: the first save with one is `{22.0.354}`.

An `<n0:AttributeDictionary>` holds its nested dictionaries as a child
`<n0:AttributeDictionaries count>` element, placed before its own
`<n0:Attribute>` elements. Its `count` counts its own entries and not
the nested dictionaries. `corpus/2027/attr-nested.skp`,
`materials/attr-mat/material.xml`: the outer list at 0x438, `outer` at
0x463 with `count="1"`, its nested list at 0x49b, `inner` at 0x4ca with
`b` at 0x506, and `a` of `outer` after the nested list, at 0x588. The
file is the web app's conversion of `corpus/2017/attr-nested.skp`
(§10.5), so the form is that of a 2027 save; no save of 2021 to 2026
shows one. Of 2,521 archive files examined, in the corpus and outside
it, this is the only one whose `AttributeDictionary` holds an element
other than `Attribute`. The document holds no counterpart of a
dictionary's `0x36b7` (§16.8).

The texture image's entry name is the basename of `textureFilename`.
Where that name has no extension the entry has the image's own (1 of
267 confirmed saves outside the corpus).

`0x30d6` (in `0x01f7`) is the current paint material's id (web-app pair:
selecting a material for painting).

A material's hatch pattern is a reference in the material record, and its
physically based properties are in `material.xml` alone (§16.17, §16.20).

A layer record `0x3c8c`: entity base, name `0x3c8d`, hidden byte
`0x3c8e` (0 = visible; 40 hidden theater layers agree), `0x3c8f`
embedding a `0x32c8` material record whose XML (`Layer_<name>`) holds
the layer color (web-app pair: changing a tag's color rewrites only
that XML), `0x3c90` (u32, the layer's page behavior, 0 in every 2026
file; the 2017 layer's trailing u32, §8.3), and `0x3c91`, the id of a
dash pattern, when the layer names one. The layer-folder root
`0x3a9b > 0x3e80` {`0x3e81`, `0x3e83`, `0x3e84` empty; `0x3e82`, `0x3e85`
u8 0} is empty in the 2026 files; a file with folders fills it
(§16.18). The root is in every file from `{21.0.339}`
(`corpus/2021/battery_door.skp` at 0xf08, empty).

### 16.7 Texture placement

As in 2017 (§9), a face's texture placement lives in its attribute
container: `0x05dd > 0x36b1 > 0x36b2 > 0x2710`, with `0x2711` (front)
and `0x2712` (back) each holding `0x2713`: flags u32 `0x2714`, the 3×3
projective matrix `0x2715` (9 f64, §9.1), 3 f64 `0x2716`, and pins
`0x2717 > 0x2718` {anchor `0x2719` (2 f64), face point `0x271a` (2 f64)}.
Values are identical to the 2017 `CFaceTextureCoords` of the same face
(2,961 textured theater faces); the 2017 per-face flag pair is (front
`0x2714`, back `0x2714`). The record opens with a `0x36b0`, empty in
every placement examined.

As in the stream container (§9.1), a face can hold several placements
and an edge can hold one. Both are **candidates**: no committed file
holds either, and one witness of each is pinned by
`corpus/real-files.sha256`.

- One `0x36b2` of a face can hold two `0x2710`, one after the other: 1
  face in 1 of 267 confirmed saves outside the corpus, and 14 faces in
  4 of 92.
- An edge's attribute record can hold a placement, at
  `0x0bb8 > 0x07d0 > 0x05dc > 0x05dd > 0x36b1 > 0x36b2 > 0x2710`: 2,272
  edges in 6 of 267 and 3 edges in 1 of 92. None of them has a pin and
  none holds two.

Which placement of two SketchUp applies, and what one on an edge does,
is not established. A `0x36b0` that is not empty, on an edge's placement
or on a face's second, is reported and not kept
(`Diagnostic::Skipped`, class `undecoded placement`); no file examined
holds one.

### 16.8 Attributes

An object without dictionaries holds no `0x05dd`, or holds one whose
`0x36b1` is empty; the two forms say the same. 4 of 267 confirmed saves
outside the corpus, and 4 of the 92 of 2026, hold the empty form on
definitions or on faces (**candidate**; no corpus file).

An attribute set `0x36b1 > 0x36b2 > 0x36b3` holds a dictionary: name
`0x36b4`, and `0x36b5` with alternating key `0x36b6` / typed value
`0x38a4` records. A typed value is one child: `0x38a7` i32, `0x38a9`
f64, `0x38aa` bool (1 byte), `0x38ad` string, `0x38ae` array. Option
sets (`0x61ac`) use the same values with key tag `0x61ad`.

Four more value types hold plain data. Each is one of the stream
container's value types (§10.5) with the same payload
(`corpus/2025/attribute_bool_time_2025.skp` holds all four, the first of
each at the model.dat offset given, under the keys `timestamp`,
`length`, `point` and `vector`):

| tag | stream type | payload | offset |
|---|---|---|---|
| `0x38ac` | `0x09` | 4 bytes, a u32: a time in seconds since 1970 | 0x1347 |
| `0x38af` | `0x0C` | 8 bytes; an f64 in every file seen, a length in inches by the keys that hold it (**candidate**) | 0x1255 |
| `0x38b4` | `0x11` | 24 bytes, three f64: a point or vector | 0x12f7 |
| `0x38b5` | `0x12` | 24 bytes, three f64: a direction | 0x1363 |

The correspondence is the SketchUp web app's: it converts a stream file
that holds one value of each of the four stream types, in a model
dictionary and in a definition's, to these four tags with every payload
byte unchanged. That pair is not in the corpus. The four occur alone and
as elements of an array. Among the 267 confirmed saves outside the
corpus, 1, 2, 11 and 1 files hold them. No record is known for the
stream type `0x05`, the f32.

A dictionary can hold dictionaries of its own. `0x36b3` has four
children: `0x36b0`, the nested dictionaries; the name `0x36b4`; the
entries `0x36b5`; and `0x36b7`, 0 in every file (undecoded). `0x36b0`
comes first and is empty on a dictionary without children. On one with
children it holds `0x05dc > 0x05dd > 0x36b1 > 0x36b2`, and in that one
`0x36b3` per child, each with the same four children: the layout of the
dictionary itself, recursively, with no id (`0x05de`) and no reference
to a record outside the block.

`corpus/2027/attr-nested.skp` holds two such blocks (model.dat offsets
of the records):

| owner | records |
|---|---|
| model | `outer` `0x36b3` 0x1b92b, its `0x36b0` 0x1b931 (172 bytes); `inner` `0x36b3` 0x1b94f, its `0x36b0` 0x1b955 (82 bytes); `leaf` `0x36b3` 0x1b973, its empty `0x36b0` 0x1b979 |
| top face | `outer` `0x36b3` 0x1bee3, its `0x36b0` 0x1bee9 (90 bytes); `inner` `0x36b3` 0x1bf07, its empty `0x36b0` 0x1bf0d |

Every `0x36b7` in the two trees is 0. The file is the SketchUp web
app's conversion of `corpus/2017/attr-nested.skp`, whose stream layout
is in §10.5. The conversion keeps every level: three on the model, two
on the face, and two on the material, which are in its `material.xml`
(§16.6) and not in `model.dat`.

4 of 267 confirmed saves outside the corpus hold blocks. In one of
them, 2 dictionaries without children hold a `0x36b0` of 24 bytes,
`0x05dc > 0x05dd > 0x36b1` with the `0x36b1` empty, where every other
such dictionary holds the empty `0x36b0`. It reads as no children
(**candidate**; no corpus file).

The model's `ModelProperties` (`0x0209`) holds `IsLive` in every file
from revision 11 (`corpus/2021/Clip2040_v1.skp`, the key at 0xb0) and in
none of revision 8 (`corpus/2021/battery_door.skp`, whose dictionary
holds its other keys; 0 of 85 revision 8 saves among the 267 confirmed
saves outside the corpus, 182 of 182 later ones). A 2017 file's lacks
it, and both SketchUp's conversion and a
web-app save of a file without it add it as false, in key order.

Dictionaries sit in the entity base `0x05dc > 0x05dd` of the record
that owns them: after the id (`0x05de`) where the record has one, and
leading the record, in a base without an id, where it has none. Besides
the objects of the drawing, these records hold them (one-change files
`corpus/2027/j-attr-*.skp`, each a dictionary `d` with `k` = `v`): the
current style settings (`0x0206 > 0x6978 > 0x697b > 0x6b6c`, not the
list entry `0x6979 > 0x6b6c`, which stayed without), the axes (`0x01fc >
0x4650 > 0x07d0`), the shadow settings (`0x0204 > 0x6590`), a line style
(`0x4076`), a page (`0x7148 > 0x6f54`) and its display settings
(`0x7148 > 0x714d > 0x733c`), a layer folder (`0x3e80` below the root)
and a hatch pattern (`0x7d0a`). So do (`corpus/2027/n-attr-*.skp`, the
model.dat offset of the `0x05dd` record in brackets) a style of the list
(`0x6979 > 0x6b6c`, `n-attr-style-entry` [0x1c0c9]), a page's shadow
settings (`0x7148 > 0x714e > 0x6590`, `n-attr-page-shadow` [0x1c5fb]) and
axes (`0x7148 > 0x714f > 0x4650 > 0x07d0`, `n-attr-page-axes` [0x1c70c]),
and the lists themselves, in an entity base without an id that leads
the list record (after its `0x0063` word in the definition list): the
materials `0x01f7 > 0x30d4` [0xf34], the layers `0x01f8 > 0x3a98`
[0xf74] (where a dictionary set on the layer collection lands, not on
the root folder `0x3a9b > 0x3e80`), the definitions `0x01f9 > 0x1770`
[0x11c9], the pages `0x0207 > 0x6d60` [0x1c19e], the styles `0x0206 >
0x6978` [0x1c0b5], the line styles `0x0208 > 0x4074` [0x993], the hatch
patterns `0x0211 > 0x7d00` [0xf22] and the environments `0x0210 >
0x7918` [0x1c17a]. The library reads them as the owners `CurrentStyle`,
`Style`, `Axes`, `ShadowInfo`, `LineStyle`, `Scene`, `SceneRendering`,
`SceneShadowInfo`, `SceneAxes`, `LayerFolder` (pre-order),
`HatchPattern`, `Materials`, `Layers`, `Definitions`, `Scenes`,
`Styles`, `LineStyles`, `HatchPatterns` and `Environments`.

The stream container holds the same dictionaries in the preambles
(§5.1) of the same objects: the current settings' and the listed
styles' `CSkpStyle`, the axes, the shadow record, each
`CCustomLineStyle`, each `CViewPage` and its display, shadow and axes
records, each `CLayerGroup`, and the list preambles of §4
(`corpus/2020/settings-dictionaries.skp` and its 2019 save, one
dictionary on each, entry values `current-style` at 0x136ea, `style`
at 0x1295a, `axes` at 0x12f0c, `shadow` at 0x12655, `line-style` at
0x1311f, `page` at 0x1273a, `page-rendering` at 0x12830,
`page-shadow` at 0x12d99, `page-axes` at 0x12e42, `folder` at 0x284a).
In a 2019 `CCustomLineStyle` the u16 of the second id (§14.5) is an
attribute pointer as well: SketchUp 2027's 2019 save of a line style
with a dictionary writes a back-reference to the preamble's container
there (`corpus/2019/settings-dictionaries.skp`: `6d 0a` at 0x130b1,
before the second id `03 f6 12`), and SketchUp 2027 refuses to open that
save ("Unexpected file format"). A 2019 file with 0 there opens, and
SketchUp 2027 reads every other dictionary of it but not the line
style's; the writer writes 0. The 2020 layout has no second id.

No stream record is known to hold the dictionaries of the definition,
hatch-pattern and environment lists or of a hatch pattern; a stream
write notes those as lost, with what a release has no record for (line
styles before 2019, layer folders before 2020, styles before 6).

### 16.9 Camera

`0x34bc` — the model's current view (`0x01fa`), each scene's camera
(`0x714a`), and each definition thumbnail's camera (`0x251c > 0x251d`):

| tag | type | meaning |
|---|---|---|
| `0x34bd` / `0x34be` / `0x34bf` | 3 f64 | eye, target, up (inches; eye and target match the COLLADA camera node) |
| `0x34c2` | u8 | perspective (0 = parallel projection) |
| `0x34c3` | f64 | parallel-projection view height, inches |
| `0x34c4` | f64 | field of view, degrees (the COLLADA `yfov`) |
| `0x34ca` | u8 | two-point perspective |
| `0x34c0` / `0x34c1` | f64 | 1.0 / 1000.0 in a view's or scene's camera, 0 / 0 in a definition thumbnail's (undecoded; `Camera::undecoded`) |
| `0x34c5` | f64 | the aspect ratio the view is held to (Match Photo: its image's); 0 = the window's |
| `0x34cb` | f64 | 2D zoom in two-point perspective (1.0 unzoomed) |
| `0x34cc` / `0x34cd` | f64 | 2D pan in two-point perspective, fractions of the view |
| `0x34c9` | f64 | the camera's image width in model units (inches), 0 while unset (`corpus/2027/j-camera-width.skp`; in a stream-container file the first f64 of the camera tail, `corpus/2020/camera-width.skp`) |
| `0x34c6` / `0x34c7` | u8 | 1 / 0 (undecoded) |
| `0x34ce` | u8 | 0 in every corpus file but `corpus/third-party/theater-2026.skp`, which holds 1 in 31 of its 753 records (the first at 0x37699), and 1 in 11 of the 267 confirmed saves outside the corpus (undecoded). Present from `{22.0.353}` (`corpus/2022/Camera_holder_Magician.skp` at 0x510) and absent before (`corpus/2022/v_slot_RPI_mount.skp`, revision 12; §16.27) |
| `0x34c8` | — | empty (undecoded) |

In a definition's thumbnail camera, `0x34c0` / `0x34c1` are 0 / 0 for a
definition that has none of its own, 1.0 / 1000.0 for the stock `Chris`
figure, and 0.1 / 2.0 for the component whose thumbnail camera was set
(`corpus/2027/g-def-thumbcam.skp`: 0x1b900, 0x1b90e; the stock figure's
at 0x1b511, 0x1b51f). That camera was set from (20, 20, 20) to the
origin with up (0, 0, 1) and is stored with eye (20, 20, 20), target
(0, 0, 0), field of view 30 (`0x34c4`, 0x1b923) and the up vector turned
square to the view direction, (−0.408, −0.408, 0.816) (`0x34bf`,
0x1b8e2); the meaning of 0.1 and 2.0 is **candidate** (clipping
distances).

Evidence: web-app pairs switching to parallel projection (`0x34c2`
1 → 0, `0x34c3` 133 → 264.96), to two-point perspective and setting the
field of view (35 → 80); the twins of `camera-two-point-pan`,
`camera-two-point-zoom` and `match-photo` for the 2D pan, zoom and
aspect ratio (§10.6).

### 16.10 Rendering options

`0x733c` — the model's display settings (`0x01fb`) and each scene's
(`0x714d`). When the model's settings hold attribute dictionaries (a
renderer's, §10.7), the record opens with an entity base `0x05dc`
that has no id, only the dictionaries `0x05dd` (§16.8): a web-app save
of a 2017 file with one dictionary there. One record per setting, in
this order:

| tag | type | meaning [style item] |
|---|---|---|
| `0x733d` | u32 | face style: 0 wireframe, 1 hidden line, 2 shaded, 5 monochrome [2001] |
| `0x733e` | u8 | X-ray [2004] |
| `0x733f` | u8 | material transparency [2005] |
| `0x7340` | u8 | textures (shaded vs shaded with textures) [2007] |
| `0x7341` | u32 | edges [1000]: 0 off, 1 on, 2 the display mode `j-ro-edge-mode-2` sets (the 2017 block's +7 holds it too) |
| `0x7342` | u32 | the edge type: 0 lines, 1 sketchy strokes (style item 1001; `corpus/2027/j-ro-edge-type-1.skp`); 1 under every sketchy-edge style |
| `0x7343` | u8 | model axes [7008] |
| `0x7344` / `0x7345` | u8 | text displayed / dimensions displayed (`j-ro-display-text-off`, `j-ro-display-dims-off`); +118 / +119 of the 2017 block |
| `0x7346` | u8 | guides **hidden** (inverted) [7012] |
| `0x7347` | u8 | color by layer [7011] |
| `0x7348` | u32 | edge color: 0 by material, 1 all same, 2 by axis [1002] |
| `0x7349` | u8 | component axes shown while editing (Model Info ▸ Components) |
| `0x7380` | u8 | hidden geometry [7017] |
| `0x7381` | u8 | hidden objects [7010, 7018]; a 2017 file's single "hidden geometry" setting converts to both |
| `0x734b` | u8 | jitter [1012] |
| `0x734c` | u8 | Edge Settings ▸ Dashes, 1 by default; style item 1016 (`n-ro-dashes-off`, 0 at 0x5bc; the byte at +7 of a 2019 block, §14.5) |
| `0x734d` / `0x734e` | u8 / u32 | extension / its length [1004 / 1005] |
| `0x734f` / `0x7350` | u8 / u32 | profiles / their width [1006 / 1007] |
| `0x7351` / `0x7352` | u8 / u32 | depth cue / its width [1008 / 1009] |
| `0x7353` / `0x7354` | u8 / u32 | endpoints / their length [1010 / 1011] |
| `0x7355` | u8 | draw profiles only (`j-ro-profiles-only`) |
| `0x7356` | u8 | back edges [1015] |
| `0x7357` | RGBA | background [4000] |
| `0x7358` | RGBA | edge color [1014] |
| `0x7359` / `0x735a` / `0x735b` | RGBA | selected / locked / guides color [7000 / 7001 / 7002] |
| `0x735c` / `0x735d` | RGBA | front / back face color [2002 / 2003] |
| `0x735e` | u8 | watermarks [5000] |
| `0x735f` | u8 | fog |
| `0x7360` | RGBA | fog color |
| `0x7361` | u8 | fog uses the background color |
| `0x7362` / `0x7363` | f64 | fog start / end distance (−1 = unset) |
| `0x7364` | u32 | 1 (undecoded) |
| `0x7365` | RGBA | sky [4001] |
| `0x7366` | RGBA | horizon color [4007]; `00 00 00 00` while unset (§16.22) |
| `0x7367` | RGBA | ground [4003] |
| `0x7368` / `0x7369` | u8 | sky / ground shown [4002 / 4004] |
| `0x736a` | u8 | ground visible from below [4006] |
| `0x736b` | u32 | ground transparency, 0–100 [4005] |
| `0x736c` / `0x736d` | f64 | component editing: fade the rest of the model / fade similar components, opacity 0–1 (Model Info ▸ Components) |
| `0x736e` / `0x736f` | u8 | component editing: hide the rest of the model / hide similar components |
| `0x7370` / `0x7371` | RGBA | active / inactive section plane color [7003 / 7004] |
| `0x7372` / `0x7373` | RGBA | section cut / section fill color [7005 / 7016] |
| `0x7388` | container | the section hatch settings `0x7d0a` (2027 files only; §16.17, §16.22) |
| `0x738c` | u8 | default section fill style enabled [7020] (2027 files only; §16.22) |
| `0x7374` | u32 | section cut width [7014] |
| `0x7375` | u32 | bits: 1 section planes, 2 section cuts [7013] |
| `0x7376` | u8 | section fill [7015] |
| `0x7377` | u32 | transparency quality: 0 faster, 2 nicer [2006] |
| `0x7378` | f64 | [2008]: 0.65 in the default style, 0.5 in theater's (**candidate**: X-ray opacity; the control is disabled in SketchUp Make 2017) |
| `0x7379` / `0x737b` | u8 | 1 (undecoded) |
| `0x737a` | f64 | 0.3491 (20° in radians; undecoded) |
| `0x737c` / `0x737d` | u8 / f64 | Match Photo background photo / its opacity [8000 / 8001] |
| `0x737e` / `0x737f` | u8 / f64 | Match Photo foreground photo / its opacity [8002 / 8003] |
| `0x7382` | u8 | 1 when the paint tool was active at save time (no style item; not a setting). 1 in 8 of the 22 files of `corpus/2021/` to `corpus/2025/` that hold the record and in 103 of 182 among the 267 confirmed saves outside the corpus |
| `0x7383` | u8 | ambient occlusion on [8100] |
| `0x7384` | u8 | undecoded. One corpus file holds it: `corpus/2024/startup_seed.skp`, 1 at 0x83c. The value is that of the file's style item 8101 (**candidate** for the item's record; other saves of 2024 and 2025 hold the item and no record) |
| `0x7385` | f32 | ambient occlusion distance [8102], 10.0 by default |
| `0x7386` | f32 | ambient occlusion intensity [8103], 0 by default |
| `0x7387` | u16 | undecoded. The same file alone holds it, 32 (`20 00`) at 0x857, the value of its style item 8104 (**candidate**, as for `0x7384`) |
| `0x738b` | u8 | ambient occlusion color in use [8105] |
| `0x7389` | f32 | ambient occlusion multiplier [8107], 1.0 by default |
| `0x738a` | RGBA | ambient occlusion color [8106], opaque black by default |

`0x7388` and `0x738c` are absent from the 2026 files and present in every
`0x733c` of a 2027 file, the model's and each scene's
(`corpus/2027/g-page-folders.skp`, 3 of 3; §16.22); the ambient occlusion and horizon records are present in
both, at their defaults in the 2026 files.

The last seven records arrive with the build (§16.27). A `{21.0.339}`
file holds the 68 records from `0x733d` to `0x737f`
(`corpus/2021/battery_door.skp`). `0x7382` comes at revision 11
(`corpus/2021/Clip2040_v1.skp` at 0x797, value 0;
`corpus/2021/SpacerConnector.skp` at 0x797, value 1). `0x7383`, `0x7385`
and `0x7386` come at `{24.0.0}` (`corpus/2024/OVHD_PANEL_SUPPORT.skp` at
0x7af, 0x7b6 and 0x7c0; absent in
`corpus/2023/openskptestcube_1_2023.skp`). `0x738b`, `0x7389` and
`0x738a` are in every `{26.2.0}` and `{27.0.267}` corpus file
(`corpus/2026/box.skp` at 0x7ac, 0x7b3 and 0x7bd) and in no save of 2021
to 2025.

Evidence: every bracketed setting has a SketchUp Make 2017 pair (Styles
▸ Edit, one control each) converted by the web app, changing exactly
that record and that style item; fog, the section fill and component
editing come from web-app pairs; the face-style values and
`0x7342` from applying the web app's built-in styles; the component
axes and the two fade opacities from SketchUp Make 2017 Model Info ▸
Components pairs; the ambient occlusion, horizon, section fill and hatch
records from the one-change files of `corpus/2027` (§16.22). The same
settings in a 2017 file are laid out in §10.7.

### 16.11 Shadow info

`0x6590` — the model's (`0x0204`) and each scene's (`0x714e`):

| tag | type | meaning |
|---|---|---|
| `0x6591` | u32 | date and time, UNIX seconds |
| `0x6592` | u8 | daylight saving (§10.9 probe; the 2017 key `DaylightSavings`) |
| `0x6593` / `0x6594` | UTF-8 | city / country |
| `0x6595` / `0x6596` | f64 | longitude / latitude |
| `0x6597` | f64 | time-zone offset, hours (web pair: UTC−9:30 → −9.5) |
| `0x6598` | 3 f64 | north direction, (0, 1, 0) unless turned (§10.9 probe) |
| `0x6599` | u8 | shadows displayed |
| `0x659a` | u8 | north direction displayed (the web app's True North toggle) |
| `0x659b` / `0x659c` / `0x659d` | u8 | shadows on faces / on the ground / from edges |
| `0x659e` / `0x659f` | u32 | light / dark (0–100) |
| `0x65a0` | u8 | use the sun for shading |

The 2017 file holds these settings in a binary record (§10.9), with
the displayed flag in the rendering options, and each field equals its
2026 counterpart in every conversion. It also carries a
`TempShadowInfo` option set (`City`, `Country`, `Dark`,
`DaylightSavings`, `DisplayNorth`, `DisplayOnAllFaces`,
`DisplayOnGroundPlane`, `DisplayShadows`, `EdgesCastShadows`,
`Latitude`, `Light`, `Longitude`, `NorthAngle`, `TZOffset`,
`UseSunForAllShading`). That set did not change in any shadow pair, so
it is not the live source for these settings.

### 16.12 Option sets

`0x0200 > 0x61a8 > 0x61a9 > 0x61aa` ×N: name `0x61ab`, and `0x61ac`
holding alternating key `0x61ad` / typed value `0x38a4` records (§16.8).
The keys are self-describing: `PageOptions` (`ShowTransition`,
`TransitionTime`), `NamedOptions` (empty), `SlideshowOptions`
(`LoopSlideshow`, `SlideTime`), `PrintOptions` (empty) and
`UnitsOptions`:

| key | values (web-app pairs) |
|---|---|
| `LengthFormat` | 0 decimal, 1 architectural, 3 fractional |
| `LengthUnit` | 0 inches, 1 feet, 2 millimeters, 3 centimeters, 4 meters |
| `LengthPrecision`, `AreaPrecision`, `VolumePrecision`, `AnglePrecision` | decimal places (fractions: 1/2^n) |
| `LengthSnapEnabled` / `LengthSnapLength` | bool / f64 inches, whatever `LengthUnit` says |
| `AngleSnapEnabled` / `SnapAngle` | bool / f64 degrees |
| `AreaUnit` | 0 in², 1 ft², 2 mm², 3 cm², 4 m², 5 yd² |
| `VolumeUnit` | 0 in³, 1 ft³, 2 mm³, 3 cm³, 4 m³, 5 yd³, 6 liters, 7 US gallons |
| `SuppressUnitsDisplay`, `ForceInchDisplay` | bool |

The snap length is stored in inches. Files with other display units
hold round lengths of those units, converted:

| file | display | stored f64 | length | offset |
|---|---|---|---|---|
| `corpus/2017/single-line.skp` | meters | 0.003937007874015748 | 0.1 mm (1/254 in) | 0xd3d |
| `corpus/2017/units-engineering.skp` | engineering (decimal feet) | 0.0012 | 0.0001 ft | 0x10cf |
| `corpus/2021/SpacerConnector.skp` | millimeters | 0.03937007874015748 | 1 mm | 0x1c0 of `model.dat` |
| `corpus/2022/minecraft_torch.skp` | meters | 0.3937007874015748 | 1 cm | 0x2b3 of `model.dat` |

A change of display unit in the web app leaves the number as it was: the
`unit-decin`, `-decft`, `-mm`, `-cm` and `-m` files of
`corpus/pairs/webapp` all hold 1.0. The web app sets the length from a
list of presets and takes no typed value. Its 1 mm preset, chosen in a
model that displays millimeters, stored 0.03937007874015748, the number
`SpacerConnector.skp` holds. That model is not in the corpus.

2017 files carry `UnitsOptions` too. Those SketchUp 2017 saved lack
the area and volume keys, and the conversion fills those in
inconsistently; a 2017 file a later SketchUp saved holds all four, in
this order after `ForceInchDisplay` (third-party components saved as
2017), and SketchUp Make 2017 opens such a file, ignores the keys and
drops them on save (a box written with them and re-saved). `LengthFormat` 2
(engineering, feet with decimals) exists only in 2017 files: the
conversion writes format 0 with `LengthUnit` 1 and keeps the precision
and, to one unit in the last place, the snap length (`corpus/2026`'s twin
holds 0.0012000000000000001).

The animation keys are Model Info ▸ Animation: `ShowTransition` (bool),
`TransitionTime` (seconds), `SlideTime` (seconds each scene is shown),
`LoopSlideshow` (bool). `GeoReference` holds `UsesGeoReferencing`
(bool), `Latitude` and `Longitude` (degrees), `GeoReferenceNorthAngle`,
`LocationSource` (`Manual` after Model Info ▸ Geo-location ▸ Set Manual
Location, which sets the first three) and `ModelTranslationX` / `Y`.
Both sets carry over from 2017 files unchanged.

Which sets a file holds, and their order, follow the build that saved it
and not the model. Four orders occur (the model.dat offsets are those of
the set names):

| sets, in order | builds | witness |
|---|---|---|
| `PageOptions`, `NamedOptions`, `SlideshowOptions`, `UnitsOptions` | the web app, 2021 to 2026 | `corpus/2026/box.skp` (0x10b, 0x171, 0x18f, 0x1f4), `corpus/2021/tool_holder_4.skp` |
| `NamedOptions`, `PageOptions`, `SlideshowOptions`, `UnitsOptions` | desktop `{21.0.392}`, `{21.1.298}`, `{21.1.331}`, `{22.0.353}`; by one or two saves each `{22.0.315}`, `{23.0.366}`, `{24.0.483}`, `{24.0.595}` | `corpus/2022/Camera_holder_Magician.skp` (0x10b, 0x129, 0x18f, 0x1f4), `corpus/2024/test_export.skp` |
| `UnitsOptions`, `PageOptions`, `SlideshowOptions`, `NamedOptions`, `PrintOptions` | every other desktop build of 2021 to 2025 | `corpus/2021/Clip2040_v1.skp` (0x101, 0x30e, 0x374, 0x3d9, 0x3f7), `corpus/2025/SU_File.skp` |
| `NamedOptions`, `PageOptions`, `PrintOptions`, `SlideshowOptions`, `UnitsOptions` | `{27.x}` | `corpus/2027/n-base.skp` (0x10b, 0x129, 0x18f, 0x1ad, 0x212) |

Of the 267 confirmed saves outside the corpus, 164 hold the five sets of
the third row, 75 the first row's four and 28 the second row's. Every
save of the desktop builds `{21.1.332}`, `{22.0.354}`, `{23.1.315}`,
`{24.0.594}` and `{25.0.634}` holds the five (9, 29, 6, 3 and 7 saves,
corpus files included). Every `PrintOptions` set is empty. At `{27.x}`
the order of the fourth row is in 138 of 140 confirmed saves; the other
two hold `PageOptions`, `UnitsOptions`, `SlideshowOptions`,
`PrintOptions`, `NamedOptions`. A build with no save of its own, or with
saves that disagree, is taken to hold the third row's five
(**candidate**). A few saves hold `Print.*` keys inside `NamedOptions`,
some with f32 values.

The desktop builds of 2026 hold two orders, and every save of a build
agrees (**candidate**: no committed file; counts of 92):

| sets, in order | builds | saves |
|---|---|---|
| the second row's four | `{26.0.428}`, `{26.1.188}`, `{26.2.242}`, each saved on macOS | 1, 25 and 11 |
| `PageOptions`, `UnitsOptions`, `SlideshowOptions`, `NamedOptions`, `PrintOptions` | `{26.0.248}`, `{26.1.185}`, `{26.1.189}`, `{26.2.243}`, each saved on Windows | 1, 13, 2 and 11 |

The 28 web saves of `{26.2.0}` hold the first row's four. No other
build holds the order of the Windows builds. The sets and their order
are therefore not a property of the release: the writer
keeps those a file was read with at the file's own build and gives a
new model the sets of the row written (`docs/WRITING.md`).

### 16.13 Text, dimensions and fonts

A font `0x5014` (in `0x01fd`): entity base, family `0x5015`, bold
`0x5016`, italic `0x5017`, size in points `0x5018` (u32), sized in model
units `0x5019` (u8) and that height in inches `0x501a` (f64, 10.0 until
set; §10.1). Changing a text's font creates a new font record.

An anchor `0x5208`: kind `0x5209` (0 none, 1 a free point, 2 a vertex,
5 a point on an edge, 7 a point on a face; §16.25), point or parameter
`0x520a` (3 f64; for kind 5 the first is the edge parameter), and the anchored entity `0x520b > 0x53fc` {entity id
`0x53fd`, instance path `0x53fe` (an id list, §16.2: the placing
instances from the model down to the entity's definition, empty for a
model entity; SketchUp drops a text or dimension anchored inside a
group without it)}; `0x520c` has the same shape and names the second
entity of an anchor on where two edges meet (kind 9, §10.1), empty for
every other kind observed. Kinds 3 and 4 occur in 1 and 4 of 267
confirmed saves outside the corpus and are not decoded here (4 is an
edge's midpoint in the stream container, §10.1). Kind 12, an instance
path with no entity, is in none of the 267 or the 92.

A text `0x55f0`:

| tag | meaning |
|---|---|
| `0x07d0` | drawing element; its material is the text color |
| `0x55f1` | the text |
| `0x55f2` / `0x55f3` | f64: screen position as fractions of the view (screen text) |
| `0x55f4` | anchor `0x5208` (kind 0 for screen text) |
| `0x55f5` | 3 f64: leader offset — model space for a pushpin leader, screen space for a view-based one |
| `0x55f7` | 3 f64: the view direction when the text was placed (**candidate**) |
| `0x55f9` | font id |
| `0x55fa` | arrow: 0 none, 1 slash, 2 dot, 3 closed, 4 open |
| `0x55fc` | u8: leader shown (0 when hidden) |
| `0x55fd` | leader: 0 none (screen text), 1 view-based, 2 pushpin |
| `0x55fe` | u32: 1 in the pairs that hide a leader (web-app pairs, and the twin of `text-leader-hidden`, §10.2). A **candidate**, and not `0x55fc` inverted: `corpus/2027/h-text-attached.skp` holds `0x55fc` 0 at 0x1c179 and `0x55fe` 0 at 0x1c18a, and the four texts of `corpus/2024/formulas.skp` hold the same two values (the first at 0xe490 and 0xe4a1) |
| `0x55f6`, `0x55f8`, `0x55fb`, `0x55ff` | u8 1, u8 0, u32 1, empty (undecoded). The four texts of `corpus/2024/formulas.skp` (`{24.0.553}`) hold no `0x55ff`; the other 78 texts of the corpus hold it. Whether the build decides that is a **candidate** |

A dimension `0x5bcc`:

| tag | meaning |
|---|---|
| `0x59d8` | base: drawing element, text override `0x59d9`, font id `0x59da`, text aligned to the dimension line `0x59db` (0 = aligned to the screen), arrow `0x59dc` (text's values) |
| `0x5bcd` / `0x5bce` | start / end anchor `0x5208` |
| `0x5bcf` / `0x5bd0` | 3 f64: plane normal / x axis |
| `0x5bd2` | f64: offset of the dimension line, inches |
| `0x5bd4` | u32 text position: 0 above, 1 centered, 3 outside (2 not observed) |
| `0x5bd1` | u32: which way the basis lies — 1: the x axis `0x5bd0` runs along the measured line and the dimension line is offset along normal × x axis; 2: the frame is turned a quarter turn, the measured line runs along normal × x axis and the offset is along −x axis. The line's ends, the two anchors moved by the offset, are the dimension's contribution to the container's bounds, which pins the rule (`dimension`, `mixed-definition`, `feature-pack`; the second dimension of `dimension` and of `house-plus` store 2). The 2017 u32 after the basis (§10.1) |
| `0x5bd3` | f64: 0 in every authored pair, nonzero on some dimensions of user models (undecoded, carried as read) |

A radial dimension `0x5dc0` (§10.12):

| tag | meaning |
|---|---|
| `0x59d8` | base, as a linear dimension's |
| `0x5dc1` | the id of an edge of the measured arc or circle |
| `0x5dc3` / `0x5dc4` | f64: the leader's angle on the curve and its end's offset (§10.12) |
| `0x5dc5` | u8: 1 a diameter, 0 a radius |

No `0x5dc2` is written in either twin.

Defaults for new texts `0x57e4` (`0x01fe`): leader-text and
screen-text fonts `0x57e5` / `0x57e6`, arrow `0x57e7` (the text values),
leader text color `0x57ec`, screen text color `0x57ed`, leader
`0x57ea` (1 view based, 2 pushpin); `0x57e8` (1), `0x57e9` (0) and
`0x57eb` (1) are undecoded. Defaults for
new dimensions `0x5fb4` (`0x01ff`): font `0x5fb5`, aligned to the line
`0x5fb6`, arrow `0x5fbb`, color `0x5fc4`, text position `0x5fc6`, and
the Expert Dimension Settings: highlight non-associated dimensions
`0x5fbd` with its color `0x5fbe`, show radius/diam prefix `0x5fbf`,
hide when foreshortened `0x5fc0`, hide when too small `0x5fc2`;
`0x5fb7`–`0x5fba`, `0x5fbc`, `0x5fc1`, `0x5fc3` and `0x5fc5` are
undecoded. The 2017 layout of both, and the one-change files, are §10.11.

Evidence: web-app pairs creating a screen text, a leader text on an
edge and a dimension, then changing each font, style, arrow, leader and
alignment control with "update all" (the web app also rewrites the
defaults with every dimension); SketchUp Make 2017 Model Info ▸ Text and
Dimensions pairs for the default arrows, colors, alignment and text
position, converted by the web app.

### 16.14 Styles, line styles and watermarks

Styles `0x6978` (`0x0206`): `0x6979` lists style records `0x6b6c`
{entity base, GUID `0x6b6d`, description `0x6b6e`, name `0x6b6f`, the
ids of the style's watermark records `0x6b70` (`box`: its one `0x2ee0`
record's id)}. The description record is empty and the text is the
`desc` attribute of the style's document: `0x6b6e` is empty in the
style records of all 25 files of `corpus/2021/` to `corpus/2025/`, 24
of which hold text in `desc`, and in 294 of the 295 style records of
the 267 confirmed saves outside the corpus (`corpus/2026/box.skp`:
`desc=` at 0x130 of `style.xml`). `0x697a` is the active style id, `0x697b` a
style record for the active style's current settings (`<name>_1`),
and `0x697c` a u8: 1 while the current settings (`0x697b`) differ from
the active style in a setting the style holds, the 2026 form of the
stream's u32 after the current settings (§10.8). In `corpus/2027` it is
1 where a style setting was changed: `g-render-ao`, `j-ao-vals`,
`j-horizon`, `j-sec-defaultfill`, `j-sec-fillcolor`, `g-render-hidden`,
`g-render-hatch`, `i-render-hatch`, `j-ro-edge-mode-2` and
`j-ro-edge-type-1` (the flag is the byte at 0x1c167 in the single-option files),
`n-style-edge-colour` (1 at 0x1c167) and `n-ro-dashes-off` (1 at
0x1c19d). It is 0
where the setting changed has no style item: `j-ro-display-text-off`,
`j-ro-display-dims-off`, `j-ro-profiles-only` and `n-ro-fog` (fog). It
compares the settings rather than records an edit: the edge color
changed and changed back before saving leaves it 0
(`n-style-edge-colour-restored`, 0 at 0x1c167), as does the change
followed by updating the style (`n-style-edge-colour-updated`). It is 0
in every 2026 file of the web app, including the conversions of 2017
files whose stream flag is set. The stream's u32 follows the same
rule: 1 in `corpus/2019/edge-dashes-off.skp` (0x134d8; 0x134dc in the
2020 save), 0 at the same place in `annotation-defaults.skp`, whose
changes no style holds. Each style's settings are
its `styles/<name>/style.xml` (§16.10). A sketchy-edge style's strokes
are item 1013 there, a type-13 variant `<nprEdge dropoutLength
fadeFactor width useHalo haloLength numProtos>` with its `<lengths>`
and `<images>` (`<image id path file_name>`, `./Stroke_<variant>_<length>.png`),
whose files sit beside the document (§10.8; `style-sketchy`). A color item
is variant type 4 or, in styles of older origin, type 5; both hold the
RGBA bytes as a signed integer (`corpus/2021/Clip2040_v1.skp`, item 2003
`-4476252`).

The items a style document holds follow the build that saved it. Offsets
are in the named style's `style.xml`, at the `<sty:item>` element.

| items | held by |
|---|---|
| 1000 to 1002, 1004 to 1012, 1014 to 1016, 2001 to 2008, 4000 to 4006, 5000, 5001, 7000 to 7005, 7008, 7010 to 7018, 8000 to 8003 | every file: the 52 items of a 2021 or 2022 document (`corpus/2021/battery_door.skp`) |
| 4007 | from `{23.0.0}` (`corpus/2023/Mesa.skp` at 0xb42; absent in `corpus/2022/Outlet_Lock.skp`) |
| 8100, 8102, 8103 | from `{24.0.0}` (`corpus/2024/OVHD_PANEL_SUPPORT.skp`, 8100 at 0x131d; absent in `corpus/2023/openskptestcube_1_2023.skp`) |
| 8101 (type 1, `1`) | saves of 2024 and 2025: every file of `corpus/2024/` and `corpus/2025/` (`OVHD_PANEL_SUPPORT.skp` at 0x136e). Among the confirmed saves outside the corpus the web line of `{24.0.0}` lacks it, and so does one of the two `{24.0.594}` saves there |
| 8104 (type 3, `32`) | some saves of 2024 and 2025: `corpus/2024/OVHD_PANEL_SUPPORT.skp` (0x1462), `startup_seed.skp`, `test_export.skp` and `corpus/2025/SU_File.skp` (`{25.0.575}`); not `corpus/2024/formulas.skp` (`{24.0.553}`), the five `{25.0.571}` files or the two `{24.0.594}` saves outside the corpus |
| 8105 to 8107 | every `{26.2.0}` and `{27.0.267}` corpus file; of the 267 confirmed saves outside the corpus, one, of `{24.0.483}` |
| 7019, 7020 | SketchUp 2027's saves (§16.22); in none of the 183 style documents of `corpus/2026` |
| 1013 | a style with sketchy strokes, at any build |
| 6000 to 6004, 7006, 7007 | 1 of 267 confirmed saves outside the corpus, a `{21.0.339}` save with a sketchy style (**candidate**; undecoded) |

Items 8101 and 8104 are in no `{26.2.0}` or `{27.0.267}` corpus file and
no 2017 conversion; what they set is undecoded. Within one build some
saves hold 8104 and others lack it (`{24.0.594}`, above), so the two
items are taken to follow the style and not the build (**candidate**).
The desktop saves of 2026 show the same. Saves that hold the item in
some style, of the 92:

| build | 8101 | 8104 |
|---|---|---|
| `{26.0.248}`, `{26.0.428}` | 1 of 1 each | none |
| `{26.1.185}` | 13 of 13 | 13 of 13 |
| `{26.1.188}` | 6 of 25 | none |
| `{26.1.189}` | 1 of 2 | none |
| `{26.2.242}` | 10 of 11 | 4 of 11 |
| `{26.2.243}` | 10 of 11 | none |
| `{26.2.0}` web | 0 of 28 | none |

All 7 `{25.0.634}` saves among the 267 hold 8101, and one of them lacks
it in 2 of its 3 style documents. An item therefore belongs to the
style document that holds it: a style read from a file keeps its own
set of items, `fittingType`, `stretchType` and item 5001 included,
while the style is as read.

A `desc` attribute that is present and empty is the description, also
where `0x6b6e` holds text (**candidate**: one file outside the corpus,
labeled `{25.0.575}`; no save among the 267 or the 92 has an empty
`desc` beside a `0x6b6e` with text;
`crates/skpwright/tests/style_description.rs`).

A current display setting with a style item is held twice: in the
display settings of `model.dat` (`0x01fb > 0x733c`, §16.10) and as that
item of the current-settings document (`<name>_1`). The two are equal in
the `{26.x}` and `{27.x}` corpus files with one view that were checked
(`corpus/2026/box.skp`, `corpus/2027/j-sec-fillcolor.skp`), but the
equality is not a rule of the format: eight committed saves disagree.
Records are at their offset in `model.dat`, items at the `<sty:item>`
element of the `_1` document; a color item is the RGBA bytes as a signed
integer.

| saves | records | items |
|---|---|---|
| `corpus/2022/v_slot_RPI_mount.skp` | edge color `0x7358` 00 00 00 00 at 0x5c7, background `0x7357` 00 00 00 00 at 0x5bd | 1014 `-16777216` (opaque black) at 0x4f2, 4000 `-1` (white) at 0x895 |
| `corpus/2023/test_axes.skp`, `corpus/2024/test_export.skp` | section fill `0x7376` 0 at 0x725, its color `0x7373` 00 00 00 ff at 0x707 | 7015 `1` at 0x107b, 7016 `-12632257` (3f 3f 3f) at 0x10cc |
| `attribute_bool_time_2025`, `genuine_annotations_2025`, `genuine_count_2` and `material_folder_names_2025` in `corpus/2025` | `0x7373` 3f 3f 3f ff at 0x725 | 7016 `-16777216` (black) at 0x10c4 |
| `corpus/2025/genuine_scenes_2025.skp` | `0x7373` 26 26 26 ff at 0x725 | 7016 `-16777216` at 0x10c4 |

In `test_export.skp` the style's own document holds the items' values
too. The web app's save of that file, at `{27.0.0}`, keeps all four
values, so a `{27.x}` file can hold them unequal. SketchUp is taken to
display the document's value (a candidate, below), so a reader takes,
for each setting whose item the current-settings document holds, the
item's value, and keeps the record's to write back while the settings
are unchanged; a setting whose item the document lacks is the record's.

A stroke image (`<image>` under item 1013) and a watermark image carry
`file_name` only in later saves, and a watermark's `<screenimage>`
carries `fittingType` and `stretchType` only there:
`corpus/2021/tool_holder_4.skp` (0xbe6) and `corpus/2023/Mesa.skp`
(0xc63) hold a watermark with none of the three, `corpus/2026/box.skp`
(0xc63) one with all of them. Among the confirmed saves outside the
corpus the watermark image's `file_name` is first seen at `{23.1.0}` and
the other names at `{25.0.634}`; before that a stroke image is named by
`path` alone.

A style with no watermark holds `<n0:wmlist count="0"/>`, an element
with no child, in a desktop save (every desktop save of `corpus/2021/`
to `corpus/2025/`, and `corpus/2027/f-hatch-pattern.skp` at 0xc63). A
web-app save holds two entries, the `<MODEL SPACE>` separator and the
app's own watermark, so the empty list at a web build is a
**candidate**. The list's elements take the prefix `n0:` or `n1:`,
whichever the document binds to the namespace
(`corpus/pairs/webapp/box-sty-airbrush.skp`: four documents use `n1:`).

A watermark's `<image>` has an `id`, a `path` and, in later saves, a
`file_name`. The ids of one document differ from image to image
(`corpus/pairs/make2017-web/d17-wm-two-overlay.skp`: 1, 2 and 3 at
0xe22, 0x1007 and 0x11cd of the `_1` document); other saves hold values
that are not positions, and the rule is undecoded. The web app's own
watermark has `file_name="my_sketchup_watermark.png"` under the entry
`watermarks/SketchUp.png` (`corpus/2026/box.skp`, 0xe10). A watermark
whose name holds a colon is stored under the part of the name after the
last colon (**candidate**: 1 of 267 confirmed saves outside the
corpus).

Which of the two places the application displays is a **candidate**
from one file: `corpus/2025/genuine_scenes_2025.skp` holds section
fill color 000000 (item 7016) in both style documents and 262626 in
`model.dat`, and a web-app re-save gives its scenes 000000 and the current
settings 262626. Written anew with 262626 in the `_1` document alone, its
scenes come back from the web app with 262626; with that one value set to
000000 they come back with 000000. The application so displays from the
style documents.

Line styles (`0x0208 > 0x4074 > 0x4075`) `0x4076` ×N: entity base, name
`0x4077`, dash pattern `0x4078` (text: comma-separated lengths,
negative for gaps), `0x407a` / `0x4079` (f64 1.0), color `0x407b`,
`0x407c` (u8 0). The color is `00 00 00 00` in saves of 2021 to 2025
(`corpus/2021/battery_door.skp` at 0x92c; 21 of the 25 files of
`corpus/2021/` to `corpus/2025/`, 243 of 267 confirmed saves outside the
corpus) and `00 00 00 ff` in those of 2026 and 2027
(`corpus/2026/box.skp` at 0x973). The same twelve stock patterns appear in every file, with
the ids 0x12f5 to 0x1300 in the files of `corpus/2027`
(`f-hatch-pattern.skp`: the id fields at 0x9a5 to 0xe9b). A layer names one by id (`0x3c91`, §16.18). The stream
container lists the same twelve, by name and pattern, from release 2019
(§14.5).

A watermark (`0x0203 > 0x2cec > 0x2ced`) `0x2ee0`: entity base, then
fields matching by value the attributes of the style document's
`<screenimage>`: `0x2ee1` source file name, `0x2ee2` found flag,
`0x2ee3` file time, `0x2ee4` name, `0x2ee5` position (u32), `0x2ee6 >
0x2328` image {type `0x2329`, path `0x232a`}, `0x2ee7` tiled, `0x2ee8`
stretched, `0x2ee9` keep aspect ratio, `0x2eee` fitting type, `0x2eef`
stretch type, `0x2eea` background, `0x2eeb` scale (f64), `0x2eec`
intensity-as-alpha, `0x2eed` alpha scale (f64). `0x2cee` is a u32: 1
where a watermark of the view is a background one
(`corpus/pairs/make2017-web/d17-wm-background.skp` at 0x1307 and
`d17-wm-overlay-background.skp` at 0x13f5) and 0 in the other 424
archive files of the corpus, `d17-wm-two-overlay.skp` among them
(**candidate**, from the two files).
The 2017 watermark pairs pin each field. Their meanings, the fitting
and stretch types the conversion derives, and the 3×3 position grid
are given in §10.8. The found flag is 0 in every file. Two watermarks
of one image share one archive entry, and the second names it by
`0x2ee6 > 0x232d`, the path alone, in place of `0x2328`
(`corpus/pairs/make2017-web/d17-wm-two-overlay.skp`: `Watermark1` holds
`0x2328` and `Watermark2` holds `0x232d` at 0x1296, both naming
`watermarks/Watermark1.png`). The web app adds
its own "SketchUp" watermark (`/Resources/my_sketchup_watermark.png`,
stretched, scale 0.1845) to every file it saves, so a converted file
carries one watermark more than its 2017 original.

### 16.15 Scenes

`0x6d60` (`0x0207`): `0x6d61` lists scenes `0x7148`; `0x6d62` is the
selected scene's id. A file with scenes and no selected one holds no
`0x6d62`: the web app's conversion of `corpus/3/match-photo.skp`, which
has one scene and none selected, holds `0x6d61` alone. That download is
not in the corpus, and no corpus file shows the case. A scene
`0x7148`:

| tag | meaning |
|---|---|
| `0x6f54` | base: entity base, name `0x6f55`, description `0x6f56` |
| `0x7149` | u32 properties saved: 1 camera, 2 style and rendering options, 4 shadow info, 8 axes, 16 hidden geometry (the 2017 property), 32 hidden layers, 64 active section planes, 128 hidden geometry, 256 hidden objects, 512 environment, 1024 point cloud data, 2048 set in every page of a 2027 file and cleared by no control (§16.24). Converting a 2017 scene sets 128 and 256 to its bit 16 and always sets 512; other bits carry over (`0x7F` → `0x3FF`, `0x0FFF` → `0x0FFF`, `0x0FEF` → `0x0E6F`, `0x0FDF` → `0x0FDF`) |
| `0x714a` | camera `0x34bc` (§16.9) |
| `0x714b` | id list, present while bit 16 is set: the drawing elements hidden on the page (§16.24) |
| `0x714c` | style id |
| `0x714d` | rendering options `0x733c` (§16.10) |
| `0x714e` | shadow info `0x6590` (§16.11) |
| `0x714f` | axes `0x4650` (§16.3) |
| `0x7150` | hidden layer id list, present while bit 32 is set (1, 3, 3 and 4 layers in a third-party bathroom model's scenes, as its 2017 original) |
| `0x7159` | id list, present while bit 32 is set: the layer folders hidden on the page, empty when there are none (§16.24) |
| `0x7151` | id list: active section planes |
| `0x7152` | u8: included in animation |
| `0x7153` | display name: the name, or `(name)` when excluded from animation in a converted file; SketchUp 2027 stores the plain name (§16.24) |
| `0x7154` / `0x7155` | f64 seconds: the page's own transition time and delay, −1 = the model's (§16.24) |
| `0x715a` | the id of the page's environment, present only with one (§16.24) |
| `0x7156` | the id of the scene's matched photo `0x2904` |
| `0x7157` | u8: 1 when the scene has a thumbnail (`0x7158` present). **Incomplete**: it also holds 1 with no `0x7158` (`corpus/2023/Mesa.skp` at 0x493f of `model.dat`) |
| `0x7158` | `0x2134`: thumbnail archive path. Or `0x2135`: the PNG inline, with no archive entry (**candidate**). The evidence is not in the corpus: a web-app download of a file with an empty-named scene holds the record at 0x1e213 of `model.dat`, 2189 bytes. That the empty name is what selects the form is an inference from that download |
| `0x715b` | `0x7b0f`–`0x7b16`: u8, u8, u32, f32 1.0, f32 1.0, u8, u32, u32; present while bit 512 is set, in a file from `{25.0.571}` (`corpus/2025/genuine_scenes_2025.skp` at 0x2a84); `0x7b0f` and `0x7b10` are 1 on a page with an environment (§16.24), the rest undecoded |
| `0x715c` | empty (undecoded); in every page of a `{26.2.0}` or `{27.0.267}` file (`corpus/2026/two-scenes.skp` at 0x1db71 and 0x1e187) and in no page of 2025 (`corpus/2025/genuine_scenes_2025.skp`) |

The record holds `0x714a` only while bit 1 is set, `0x714c` and
`0x714d` only while bit 2 is set, `0x714e` only while bit 4 is set,
`0x714f` only while bit 8 is set, and `0x7151` only while bit 64 is
set; `0x715a` and `0x715b` go with bit 512. The 2017 record works the
same way (§10.10).

Bit 512 means the environment only from `{25.0.571}`, the first build
with an environment section (§16.3). An earlier page holds no `0x715b`
whatever the bit. The words seen before 2025 among the confirmed saves
outside the corpus are `0x1ff` and `0xffff` in `{21.0.x}` saves and
`0xfff` in desktop saves of 2022 and 2023; web-app saves of those years
hold 1 (`corpus/2023/Mesa.skp`, `01 00 00 00` at 0x47ff;
`corpus/2022/minecraft_torch.skp` at 0x4bef6). What the bit
records there is not known (§16.16). A page's display name `0x7153` can
be empty (`Mesa.skp` at 0x491d, `minecraft_torch.skp` at 0x4c00d); an
empty one is no name of its own, and the page shows under its name
`0x6f55`.

A matched photo `0x2904` (in `0x0201`): entity base, then `0x2905 >
0x2af8` {source path `0x2af9`, `0x2afa` (u32 0), the image `0x2afb >
0x2328` {type `0x2329`, archive path `0x232a`, `matched_photos/<file>`},
width `0x2afc`, height `0x2afd`, `0x2afe` (u32 0), time `0x2aff`}, then
`0x2906` (u8 1), scale `0x2907`, the points `0x2908` (n × 3 f64) and
`0x2909` (3 f64), `0x290a` (f64) and `0x290b` (u32), zero: the fields
of the 2017 `CBackgroundImage` in order (§10.10). The Match Photo scene
of `match-photo` saves the camera and the axes (bits 1, 8 and 512), so
it holds no style id.

Evidence: web-app pairs toggling each "properties to save" control,
editing the name and description, and excluding a scene from animation;
SketchUp Make 2017 pairs adding a scene with and without its hidden
geometry and visible-layer properties, and a Match Photo scene,
converted by the web app.

**The integrity word.** The u32 that ends the 13 header bytes is a
checksum SketchUp 2027 verifies on opening: a file whose word is wrong
(for instance a good file with the word of another) opens after a
"failed file integrity checks" warning. It is, with the zip entries
`e[0] … e[n-1]` in archive order and `crc` the CRC-32 (IEEE, the zip's
own entry checksum) of an entry's uncompressed content:

```
word(i) = NOT crc(e[i])       i even
word(i) = crc(e[i]) − 42      i odd (mod 2³²)
table   = word(0) word(2) word(4) … word(1) word(3) …   (u32 LE, evens first, then odds)
word    = CRC-32(table)
```

No entry is special: the rule does not depend on the number of entries
or on where `meta/meta.dat` sits. The header's version string and
revision byte are not covered: `corpus/2027/rev-ver-25.skp` (label
`{25.0.000}`) and `rev-hdr-99.skp` (revision byte 99) keep the word of
`f-hatch-pattern.skp`, from which they differ only there. Recompressing
or storing an entry changes nothing; changing any entry's content,
adding an entry or reordering entries changes the word.
Why SketchUp builds its checksum from this table is not known.

The rule holds for every build back to `{21.0.339}`, with no constant of
the build in it. It gives the stored word of all 424 archive files of
the corpus and of all 267 confirmed saves outside it, the 5 with one
thumbnail included, where `meta/meta.dat` is the second entry (§16.1).
A file with no thumbnail, and one with no `meta/meta.dat`, is in no
confirmed save, so the rule there is a **candidate**. `Document::write`
computes the word for a document that was edited or built, when the
header ends in the 13 bytes of §16.1, and writes an unedited document
back as it was.

### 16.16 Known unknowns

- The 13 header bytes after the version string: `VFF`, u16 8 and u16 1
  (1000 in one file outside the corpus, whose meta `0x73` is 1000 too), the
  revision (§16.27), then the integrity word (§16.15, reproduced
  exactly; why it is built so is not known).
- `meta/meta.dat`: `0x73`, `0x76` and `0x77` (`0x76` and `0x77` did not
  change whether SketchUp 2027 opened a file, §16.27; `0x73` values
  other than 1 and 1000 are untested); `0x69`, `0x6c`, `0x6e`, `0x71`,
  `0x72` and `0x79` (§16.1); `0x70`, which is 0 in some saves of six
  builds and follows neither the build nor the number of thumbnails
  (§16.1); the function behind the save-history u64 `0xcd` of a desktop
  save (§16.27), and what an entry carried from an earlier save holds
  there in a file of 2025, since no confirmed save of 2025 has more than
  one entry; and the highest revision that SketchUp 2026, the web app
  and each release of 2021 to 2025 open.
- Skpwright keeps a loop that encloses no area and SketchUp drops it on
  open (§16.4).
- The integrity word of a file with no thumbnail or with no
  `meta/meta.dat` (§16.15): no confirmed save has either layout. A few
  files that are not confirmed saves hold a word the rule does not give;
  what wrote them is not known.
- Whether a model preview that is a JPEG (§16.1) is accepted by a build
  other than `{25.0.634}`, the one whose confirmed saves hold one.
- A file that holds two `.skp` files end to end (§16.1): how SketchUp
  comes to write one, and whether every build reads the last.
- Top level: the constant sections listed in §16.3; the model-axes
  reading of `0x01fc` (never moved); which photo `0x0202` names when a
  file holds more than one.
- Materials: which files hold the thumbnail path `0x32ce` (§16.6). It is
  in web-app saves, in some desktop saves of 2024 and 2025 and in none
  of 2021 to 2023, and no property of the file or the material separates
  those that hold it.
- Material folders (§16.6): why `a:b` lies in `b_1` while the layer
  color material of the layer `a:b` does not; why the two cuts differ;
  their unit; and what a cut name that collides with another becomes.
- Attributes: what the eight bytes of a `0x38af` value hold when they
  are not an f64 length, the record of an f32 value (stream type
  `0x05`), the codes `material.xml` gives the value types beyond the
  five of §16.6, the nested-dictionary record's `0x36b7`, and what
  SketchUp reads back from a carriage return in a material dictionary's
  text (§16.6, §16.8).
- The camera's `0x34ce` (§16.9): its meaning, and when it is 1.
- Containers: the meaning of `0x139f`'s bits 1 and 2; `0x139e`; what a
  relationship means; whether a placed container whose entities give no
  extent (only section planes or screen texts) keeps bit 0 and bounds —
  no file holds one, and the writer sets the bit and writes no bounds.
  Definitions: `0x1582`.
- Camera fields marked undecoded in §16.9, and the meaning of a
  definition thumbnail camera's `0x34c0` / `0x34c1` (0.1 / 2.0 once set).
- Rendering options marked undecoded in §16.10, and the candidate
  `0x7378` (X-ray opacity cannot be changed in SketchUp Make 2017). The unit of the ambient occlusion distance (7.5 is stored
  as 7.5, with no unit conversion), and the record that holds the
  draw-horizon flag (the horizon color file leaves it at its default).
- Texts: `0x55f6`, `0x55f8`, `0x55fb`, `0x55ff`, what `0x55fe` holds,
  the `0x55f7` reading. Faces: bit `0x40` of `0x07d3`, which desktop
  saves of 2026 and saves of 2027 hold on some faces (§16.4, §16.27);
  which placement of two it applies, and what a placement on an edge
  does (§16.7). Display settings: `0x7384` and `0x7387` (§16.10).
  Dimensions: `0x5bd3`, text position 2. Text defaults `0x57e8`,
  `0x57e9`, `0x57eb`; dimension defaults `0x5fb7`–`0x5fba`, `0x5fbc`,
  `0x5fc1` and `0x5fc3` (0.6 and 10.0, each after one of the hide
  switches; the sliders beside them, moved from the keyboard, change
  neither), `0x5fc5`, which one file outside the corpus, labeled
  `{24.0.598}` and not a confirmed save, holds as `00 00 00 00` where
  the writers write `00 00 00 ff`. Anchors: the kinds other than 0, 1,
  2, 5, 7 and 9, the attachments of a dimension to an edge or a face,
  and the unit and frame of `0x520a` on a face (§16.25). Fonts:
  `0x501a`, 10.0 on the default font and 1.0 on a 14-point bold Arial.
- Matched photos: `0x2906`, `0x2909`–`0x290b`, which point is which.
- Guide points: `0x426f`, 1 on every point the Tape Measure made (the
  2017 u8 of §10.3).
- Scenes: which of `0x7b0f` and `0x7b10` is "has an environment" and
  which "uses it" (both 1 whenever a page holds an environment), the other
  fields of `0x715b`, `0x715c`, whether `0x7159` lists a folder the page
  hides or a folder whose layers it hides, and the point cloud bit 1024
  (a page option; no corpus file holds point cloud data). What bit 512 of
  `0x7149` records before `{25.0.571}`, where no environment exists
  (§16.15): it is set in desktop saves and clear in web-app saves of 2022
  and 2023, and the web app sets it on a re-save (§16.28). A file saved
  with a group or component open holds no record of the open path.
- Layers: the values of `0x3c90` other than 0 and 1, a layer with a
  dash pattern of its own, folders nested deeper than two levels, and a
  line-style list that differs from the twelve stock styles in number,
  order or name (no corpus file holds one).
- Styles: what items 8101 and 8104 set, and items 6000 to 6004, 7006 and
  7007 (§16.14); the rule behind a watermark image's `id`; the text one
  confirmed save holds in the current-settings description record; why the current settings of `model.dat` and the two
  style documents can differ, and which the application reads for each
  setting (§16.14, one file).
- Hatch patterns: a texture hatch in the section hatch settings (what
  fills `0x7d0d` and `0x7d12`), several `textureName` elements, a
  pattern line with an odd number of dash entries, equal or illegal names
  for the archive folder, and whether `0x7d15` and `0x7d0b` can differ.
  `hatchpattern.xml` is zlib level 9 (flags `0x0002`); it is
  reproduced byte for byte by zlib's `deflate_slow` with a 64 KiB output
  buffer (§16.1).
- Environments in a file before 2027: none is in use in any save of
  2025 or 2026 examined, so whether those releases can hold one, and a
  page environment with it, is open (§16.21).
- The camera's up vector: two saves outside the corpus hold one that is
  not square to the view direction, by 3.7e-4 and 7.1e-4 in the dot
  product of the two unit vectors (**candidate** tolerance 1e-3, under
  which the reader keeps the vector as stored); why SketchUp stored them
  so is not known.
- Physically based materials: the meaning of `pbrPromoState`,
  `roughness_texture_invert`, the `pbrMR` scale and `baseColorFactor`
  (none varied), `workflow` values past 1, and the unused `trans` of 0.5
  on a material made in SketchUp 2027.
- Environments: which of `ibl_enabled`, `skybox_enabled` and
  `shadow_light_enabled` follows which of the three options that were
  switched off together (§16.21), the shadow light position, and what an
  environment thumbnail depends on. A diffusion image and an overlay
  leave no trace: `corpus/2027/n-diffusion-image.skp` (a diffusion image
  added, its opacity set to 0.3) and `n-overlay.skp` (an overlay
  registered and enabled) hold the `model.dat`, style documents and
  other entries of `n-base.skp` byte for byte (only `meta.dat` differs,
  as between two saves of one model), and their saves as 2020
  (`corpus/pairs/save2020`) equal that of the base apart from the 16-byte
  id at 0x34 and the byte at 0xc4 of the header.
- Coordinate reference system: the units of the eastings, northings and
  height (§16.23).
- Snap `0x7535` (2 in every sample); procedures: `0x7ec4`, `0x7ec5`, the
  operand roles of a subtract and the meaning of each Copy Along
  parameter (the files hold the tool's defaults; SketchUp stores the
  parameters as one JSON string, §16.25, §16.26).
- `UnitsOptions` `LengthFormat` 2 (engineering) is not offered by the web
  app and does not survive conversion (§16.12), so whether a 2026
  file can hold it is unknown.
- Builds with no file: revisions 9, 10, 15 and 16 are in no confirmed
  save, and no file of `{25.0.634}`, the build written for 2025, is in
  the corpus (§16.27).

### 16.17 Hatch patterns

Evidence: the hatch files of `corpus/2027/` (`f-hatch-pattern`,
`i-hatch-attrs`, `i-hatch-two`, `i-hatch-texture`, `f-material-hatch`,
`f-section-hatch`, `g-group-hatch`, `i-group-hatch2`, `g-render-hatch`,
`i-render-hatch`); offsets are in the decompressed `model.dat`. A hatch
pattern is a model-wide definition that a material, a section plane, a
group or component instance, and the rendering options can use. The list
item in `model.dat` holds only the name and the preview's path; the
color, scales, rotation and lines are in an archive entry.

The list is the top-level section `0x0211` (§16.3), always present:
`0x0211 > 0x7d00 > 0x7d01`, the last empty when there are no patterns
(12 bytes at 0xf10 in every file without one). `0x7d01` is the plain
concatenation of items, in authoring order (`i-hatch-two.skp`: items at
0xf22 and 0xf7b, ids 0x1303 and 0x1304). An item `0x7d0a`:

| tag | meaning |
|---|---|
| `0x05dc > 0x05de` | the pattern's persistent id; the first free id of the file (0x1303), so the next-id record `0x01f5` rises with it |
| `0x7d15` | name (UTF-8, no terminator) |
| `0x7d0b` | the same text again; equal to `0x7d15` in every file |
| `0x7d10 > 0x2134` | archive path of the preview, `hatchpatterns/<name>_1/thumbnail.jpg`; absent when the pattern has no preview |

`f-hatch-pattern.skp`: the list at 0xf10 (113 bytes), the item at 0xf22 (95
bytes), the id `03 13` at 0xf34, `Hatch One` at 0xf3c and 0xf4b.

**References.** A pattern is named by its id in four places; none holds
more than the id, and a record that uses no pattern has no such field.

| tag | in | evidence |
|---|---|---|
| `0x32cf` | a material record `0x32c8`, last child | `f-material-hatch.skp`: `03 13` at 0xffc; the record is 49 bytes, 8 more than without it |
| `0x4460` | a section plane `0x445c`, after the symbol | `f-section-hatch.skp`: `03 13` at 0x1c0fe (§16.19) |
| `0x1969` | an instance `0x1964` (the group's, not its definition's), after the GUID | `g-group-hatch.skp`: `03 13` at 0x1c508; the instance is 181 bytes, 8 more than a plain one's 173 |
| `0x7388 > 0x7d0a` | the rendering options (below) | `g-render-hatch.skp`, `i-render-hatch.skp` |

A pattern may be listed and unused (`i-hatch-two.skp`).

**The definition**: `hatchpatterns/<name>/hatchpattern.xml`, found by the
item's name. The preview's folder is `<name>_1`, the pairing styles show
too (`styles/[…]` and `styles/[…]_1`), and it is per pattern
(`i-hatch-two.skp`: `Alpha`, `Alpha_1`, `Beta`, `Beta_1`). Equal names and
names with path characters are not observed. The document is one
element:

```xml
<hatchpatternDocument xmlns="http://sketchup.com/schemas/sketchup/1.0/hatchpattern" xmlns:hp="…same…">
  <hp:hatchpattern name="Hatch One" colorRed="200" colorGreen="30" colorBlue="30" hasTexture="0" xScale="2" yScale="3" rotationAngle="0.5" hasPat="1" patName="…" patData="AAA0Qg…"/>
</hatchpatternDocument>
```

| attribute | meaning |
|---|---|
| `name` | the item's name |
| `colorRed`, `colorGreen`, `colorBlue` | fill color, decimal bytes; 255 by default |
| `hasTexture` | 1 with a texture (below) |
| `xScale`, `yScale` | decimal, shortest form (`2`, `1.5`); 1 by default |
| `rotationAngle` | degrees (`i-hatch-attrs.skp`: 30 typed, `30` stored); 0 by default |
| `hasPat` | 1 when the pattern has line data |
| `patName`, `patData` | with line data only: the path of the `.pat` file as it was given (a path, not the pattern's name), and the lines |

`f-hatch-pattern.skp`: color (200, 30, 30), scales 2 and 3, rotation 0.5;
the document is 567 bytes. The color, scales and rotation appear
nowhere in `model.dat` except in the rendering options' copy.

**Lines.** `patData` is base64 of little-endian f32 values, per line:
angle in degrees, x origin, y origin, shift, offset, the number N of dash
pairs (an f32), then N pairs of (dash, gap). Dash and gap lengths are
magnitudes: the sign of a `.pat` gap is dropped. A line without a dash
list is stored as one pair (1, 0). Authored `45, 0,0, 0,0.25` is `45 0 0 0
0.25 1 1 0` (32 bytes). A three-line file
(`0, 0,0, 0,0.5, 0.25,-0.25`; `90, 0.1,0, 0,0.5`;
`45, 0,0, 0.3,0.3, 0.2,-0.1,0.05,-0.05`) is 26 values (104 bytes):
`0 0 0 0 0.5 1 0.25 0.25`, `90 0.1 0 0 0.5 1 1 0`, `45 0 0 0.3 0.3 2 0.2
0.1 0.05 0.05` (`i-hatch-two.skp`, pattern `Beta`; the same bytes at
0x775 of `i-render-hatch.skp`). The values do not depend on the color,
scale or rotation.

**Texture.** With `hasTexture="1"` (`i-hatch-texture.skp`) the element has
a child `<textureName id="1" path="./tex.png" file_name="…"/>`, `path`
relative to the entry's folder and `file_name` the source path as given;
the line data stays. The image is the entry `hatchpatterns/Tex/tex.png`,
a re-encoded PNG (167 bytes, 4×4, 8-bit RGB, from a 125-byte RGBA
source). The list item has no texture field. Several `textureName`
children are not observed.

**Preview.** `thumbnail.jpg` is a baseline JPEG of 256×256 pixels (8011,
7611 and 1678 bytes in three files), the fill color with thin lines.

**Rendering options.** The section hatch of the display settings is the
record `0x733c > 0x7388 > 0x7d0a`, present in every 2027 file with
defaults and, with a pattern assigned, also listed in `0x0211` (the
rendering options hold an inline copy, not a reference). The record is
the binary form of style item 7019 (variant type 13,
`hatch_pattern_settings`, §16.22). Its children, in order:

| tag | type | meaning |
|---|---|---|
| `0x7d0c` | RGBA | fill color; the same value as the section fill color `0x7373` |
| `0x7d0d`, `0x7d12` | empty | texture slots; empty in every file (**candidate**) |
| `0x7d0e`, `0x7d0f` | f32 | x and y scale, 1.0 by default |
| `0x7d14` | f32 | rotation, degrees |
| `0x7d11` | bytes | the lines, as `patData` decodes; absent without line data |
| `0x7d13` | UTF-8 | the `.pat` path (`patName`); empty without line data |

`i-render-hatch.skp` (color (1, 2, 3), scales 1.5 and 2.5, rotation 15):
`0x7d0c` `01 02 03 ff` at 0x741, `0x7d0e` 1.5 at 0x757, `0x7d0f` 2.5 at
0x761, `0x7d14` 15.0 at 0x76b, `0x7d11` (104 bytes) at 0x775. In
`g-render-hatch.skp` (a default pattern) the color of the pattern, white,
replaces the black default in both `0x7d0c` (0x741) and `0x7373` (0x72b):
the hatch color and the section fill color are one setting, written
twice (`j-sec-fillcolor.skp` changes both together). A hatch leaves
`0x7376` and `0x738c` as they were.

### 16.18 Layer folders, line styles and page behavior

Evidence: `f-layer-folder`, `k-folder-hidden`, `k-folder-newpages`,
`f-layer-linestyle`, `k-layer-ls-all`, `f-layer-pagebehavior` and
`g-page-folders` in `corpus/2027/`.

**Layers stay one list.** `0x01f8 > 0x3a98 > 0x3a99` holds every `0x3c8c`
in creation order, and folder membership is not a field of the layer.
A layer record is `0x05dc`, `0x3c8d` name, `0x3c8e` hidden, `0x3c8f` color
material, `0x3c90`, and `0x3c91` last when present.

**Folders.** The folder root `0x3a9b > 0x3e80` has no id and no name; every
folder below it is a `0x3e80`:

| tag | type | meaning |
|---|---|---|
| `0x05dc > 0x05de` | id | the folder's id; absent from the root |
| `0x3e81` | UTF-8 | name; empty on the root |
| `0x3e83` | container of `0x3e80` | subfolders |
| `0x3e84` | id list (§16.2) | the layers directly in the folder |
| `0x3e82` | u8 | 1 when the folder is not visible |
| `0x3e85` | u8 | 1 when the folder is not visible on new pages |

In that order. An empty root is `0x3e81`, `0x3e83`, `0x3e84` empty and
`0x3e82`, `0x3e85` `00` (zeroed, not absent), as in every 2026 file.
`f-layer-folder.skp` (Folder A holding layer `InA` and the subfolder
Sub B, which is not visible and holds `InB`; layer `Loose` in none):
the root at 0x111c, Folder A at 0x112e (117 bytes, `0x3e84` = `02 04 13` at
0x1198), Sub B at 0x1156 (`0x3e84` = `02 07 13` at 0x1181, `0x3e82` = 1 at
0x118a). The root's own `0x3e84` stays empty and a layer in no folder is
listed nowhere. A hidden folder does not change its layers' `0x3c8e`.
`k-folder-hidden.skp` (one empty folder, not visible) sets `0x3e82` alone
(0x102b), `k-folder-newpages.skp` sets `0x3e85` alone (0x1032).

**Line style.** `0x3c91` (2 bytes, an id) names the dash pattern of a
layer, a `0x4076` of §16.14. `f-layer-linestyle.skp`: layer `Dashed` has
`f7 12` (0x12f7, `Dash`) at 0x104e and layer `Dots` `f8 12` (`Dot`) at
0x10bc; the line style list is unchanged and `material.xml` has no field
for it. `k-layer-ls-all.skp` gives twelve layers the twelve stock styles
in order, ids 0x12f5 to 0x1300 (0x1046 to 0x14d8): the first, `Solid
Basic`, is written like the rest. A layer with no `0x3c91` names none.

**Page behavior.** `0x3c90` is a u32 on every layer, 0 by default.
`f-layer-pagebehavior.skp`: 1 on layer `PB` (0x103c), 0 on `Layer0`
(0xfda). 1 is a non-default behavior for new pages (**candidate**: only
the value 1 is authored).

The 2017 layer's trailing u32 (§8.3) is at the same place and 0 in every
file; the stream container of releases 2019 and 2020 adds the line-style
pointer to the layer (§14.5).

**Releases.** Folders and layer line styles are older than the 2027
files that pin them. The folder root is in every file from `{21.0.339}`
(§16.6), empty. Of the 267 confirmed saves outside the corpus
(`corpus/saves-2021-2025.sha256`), 6 hold folders (5 of 2022, 1 of 2025)
and 4 hold a layer with a line style (one of `{21.0.339}`, two of 2023,
one of 2025), and the web app shows the folders and the dashed layers of
such saves. No file of `corpus/2021/` to `corpus/2025/` holds either, so
the first releases, 2022 for folders and 2021 for a layer's line style,
rest on those counts. Every file of `corpus/2021/` to `corpus/2025/`
lists the twelve stock line styles.

### 16.19 Section planes (name, symbol, hatch)

Evidence: `g-sections-two` and `f-section-hatch`. A section plane
`0x445c` (§16.4), in the order written:

| tag | type | meaning |
|---|---|---|
| `0x07d0` | drawing element | the id; `0x07d3` is 6 (casts and receives shadows) in every plane |
| `0x445d` | 4 × f64 | plane A, B, C, D, inches |
| `0x445e` | UTF-8 | name; `Section <n>` by default |
| `0x445f` | UTF-8 | symbol, any string; the creation number by default |
| `0x4460` | id | the plane's hatch pattern (§16.17); absent without one |

`g-sections-two.skp`: planes A (name `A`, symbol `1`, 0x1c083, 0x1c08a)
and B (`B`, `2`, 0x1c0d8, 0x1c0df) in `0x1393` at 0x1c030; the last made,
B, is the active plane (`0x1394` = `04 13` at 0x1c12e), and the page
saved with them lists it (`0x7151`, §16.24). `f-section-hatch.skp`: a
plane through (0, 0, 20) with default name `Section 1` (0x1c0e8) and
symbol `1` (0x1c0f7), and `0x4460` = `03 13` at 0x1c0fe; the plane record
is 95 bytes, 8 more than the same plane without a hatch. A model with
no section plane has no `0x1393`. The stream container holds the name and
symbol from release 2018 (§14.5); only the 2026 container has a hatch.

### 16.20 Physically based materials

Evidence: the `m-` files, `f-material-pbr` and `g-pbr-full` in
`corpus/2027/`. A material's physically based properties are in its
`material.xml` and nowhere in `model.dat`: the material record `0x32c8`
is the plain four-child record of §16.6 (`g-pbr-full.skp`: 40 bytes at
0xf62, no more than a plain material's). Texture images are further
entries of the material's folder.

The `mat:material` element carries `workflow` (0 classic, 1
metallic-roughness), `pbrPromoState` and `trans` among its attributes
(§16.6), and holds the `mat:pbrMR` element (`xScale="1" yScale="1"`) with
these children, in this order:

| element | default | meaning |
|---|---|---|
| `enable_metalness`, `enable_roughness` | 0 | the map is in use |
| `roughness_texture_invert` | 0 | never set (**candidate**: inverts the roughness map) |
| `enable_normal`, `enable_occlusion` | 0 | the map is in use |
| `metallic_texture`, `roughness_texture`, `normal_texture`, `occlusion_texture` | absent | an empty element per slot that holds an image: `id`, `path` (`./<entry>`), `file_name` (the source's file name) |
| `metallicFactor`, `roughnessFactor` | 1 | |
| `normalMapStyle` | 1 | 1 DirectX, 0 OpenGL |
| `normalScale`, `occlusionStrength` | 1 | |
| `baseColorFactor` | 4294967295 | 0xFFFFFFFF whatever the color |

A slot without an image has no element (it is omitted, not zeroed). Real
numbers print as the shortest eight-digit form of an f32: 0.7 stored as
`0.69999999`, 0.75 as `0.75`.

What each file shows (`m-plain` is the baseline: a material `P` of color
(100, 150, 200) with nothing set):

| file | change | stored |
|---|---|---|
| `m-metal` | metallic factor 0.25 | `metallicFactor` 0.25; workflow stays 0 |
| `m-rough`, `m-nscale`, `m-aostr` | roughness factor 0.75, normal scale 2.5, occlusion strength 0.9 | each alone; workflow stays 0 |
| `m-normal_style_opengl` | OpenGL normal map style | `normalMapStyle` 0 |
| `m-en-metalness` | metalness map enabled, no image | `enable_metalness` 1 and workflow 1 |
| `m-tex-metallic`, `m-tex-roughness`, `m-tex-normal` | one image in a slot | workflow 1, that slot's enable flag 1, `id="1"`, `path="./tex.png"`, one PNG entry |
| `m-alpha` | opacity 0.4 | `trans="0.59999999999999998" useTrans="1"`; no physically based property |
| `g-pbr-full` | all four slots from one source, DirectX, factors 0.7 and 0.3, normal scale 0.6, occlusion strength 0.4 | `tex.png`, `tex_1.png`, `tex_2.png`, `tex_3.png`; ids 1 to 4 in slot order; 1398-byte document |

Setting a factor alone leaves the workflow 0; any image or enable flag
sets it to 1. The element's `id` numbers the slots that hold an image, in
slot order (`m-tex-normal`: the normal slot is `id="1"`). In a material
that also has a base texture, whose `mat:image` is `id="1"`, the web app
gives a slot another id: it rewrites a normal slot uploaded as `id="1"`
beside such an image as `id="2"`. A slot's `path` can also be a whole
entry name in another material's folder,
`materials/<other>/<file>`, as a `mat:image` path can (§16.6): the web
app opens a file in which one material's normal slot names the image of
another's and writes the path back unchanged, with one entry for the
image (**candidate**: both observations are of files built outside
SketchUp and re-saved by the web app, not in the corpus; what SketchUp
writes when one image is assigned to two materials' slots is unknown).
The same source
stored in several slots gets one entry per slot, named `tex.png`,
`tex_1.png`, … The images are re-encoded: for a 4×4 RGBA source, the
metallic, roughness and occlusion maps are 8-bit gray PNGs (120 bytes,
byte-identical to each other) and the normal map an 8-bit RGB PNG (124
bytes). `hasTexture` stays 0: the maps are not the base texture. A
material made in SketchUp 2027 has `pbrPromoState="2"` and `trans="0.5"`
with `useTrans="0"` (an unused value, not an opacity), where `Default`
has 0 and 1.

**By build.** The names arrive in three steps, each on every material of
a file from that build on:

| names | first build | present | absent |
|---|---|---|---|
| `workflow` | `{23.1.0}` | `corpus/2023/openskptestcube_1_2023.skp` (`{23.1.315}`), `materials/QFT_COLOR_TRI/material.xml` at 0xff | `corpus/2023/Mesa.skp` (`{23.0.0}`), `corpus/2021/Clip2040_v1.skp` `materials/_1/material.xml` |
| `pbrPromoState`, `mat:pbrMR` | `{25.0.571}` | `corpus/2025/genuine_count_2.skp`, `materials/CountMat0/material.xml` at 0x15f and 0x18a | every file of `corpus/2024/` |
| `roughness_texture_invert` | a build of 2026 | `corpus/2026/box.skp`, `materials/Default/material.xml` at 0x21b | the block of `corpus/2025/genuine_count_2.skp` |

Among the 267 confirmed saves outside the corpus, a texture's
`<mat:image>` carries `file_name` from `{23.1.0}`, and a metallic,
roughness or normal map is first in use at `{25.0.634}`; no file of
`corpus/2021/` to `corpus/2025/` holds a texture or a map. An occlusion
map is in the 2027 files alone.

Since every material of 2025 and later holds the block, the block is no
sign of a physically based material. A material is one when its `pbrMR`
holds a value other than the defaults of the table or a map.
`pbrPromoState` alone makes none: `CountMat0` holds 2 over a block of
defaults.

### 16.21 Environments

Evidence: `g-env`, `k-env-flags`, `k-env-two`, `k-env-same-name`,
`g-page-env`. The environment section is `0x0210 > 0x7918` (§16.3):

```
0x7918
  0x7919                     the list
    0x7b0c                   one environment ×N
      0x05dc > 0x05de        id
      0x7b0d                 name (UTF-8)
      0x7b0e > 0x2134        archive path of the preview, environments/<name>/thumbnail.jpg
  0x791a                     id of the current environment
```

`0x7b0c` holds no setting: the settings, the image and the preview are
archive entries. `0x791a` is absent while no environment is current
(`g-page-env.skp`: an environment added and never made current), and the
section with no environment is `0x7918` holding an empty `0x7919`.
`g-env.skp`: the section at 0x1c168 (95 bytes), the item at 0x1c17a, the
name `MySky` at 0x1c194, the preview path at 0x1c1a5, `0x791a` = `03 13`
at 0x1c1cb. `k-env-two.skp`: items at 0x1c17a and 0x1c1bf (`A1`, `B1`),
`0x791a` = `04 13` at 0x1c20a. An environment made without a name is named
after its image file (`sky`); a second one that cannot take the first
one's name is named so too (`k-env-same-name.skp`: `Same`, then `sky`,
neither current).

**Entries.** `environments/<name>/environment.xml`, `sky.hdr` (the image,
byte for byte the source: 77 bytes, `#?RADIANCE`, 4×2) and `thumbnail.jpg`
(a baseline JPEG, 512×256, 2701 bytes, identical in `g-env`, `k-env-flags`,
`k-env-two` and `g-page-env` whatever the settings). All three are stored
(flags `0x0000`, §16.1). The document uses the namespace
`http://sketchup.com/schemas/sketchup/1.0/environment`:

```xml
<env:environment name="MySky" description="" ibl_enabled="1" rotation_angle="0.5" skybox_enabled="1" skybox_gain="0.69999999" reflection_gain="1" shadow_light_enabled="0" shadow_light_positionX="0" shadow_light_positionY="0" ibl_filename="sky.hdr">
  <ibl_image id="1" path="./sky.hdr" file_name="sky.hdr"/>
</env:environment>
```

| attribute | evidence |
|---|---|
| `name`, `description` | `MySky`; `d1` in `k-env-flags` |
| `rotation_angle` | 0.5 typed, `0.5` stored; 0 by default |
| `skybox_gain` | the skydome exposure: 0.7 typed, `0.69999999` stored; 1 by default |
| `reflection_gain` | the reflection exposure: 0.3 typed (`k-env-flags`), `0.30000001` stored |
| `ibl_enabled`, `skybox_enabled`, `shadow_light_enabled` | 1, 1, 0 by default; 0, 0, 0 in `k-env-flags`, where the sun link, the use as sky and the use for reflections were switched off together. Which attribute follows which option is not separated (**candidate**) |
| `shadow_light_positionX`, `shadow_light_positionY` | 0, 0 in every file |
| `ibl_filename`, `ibl_image` | the image's file name; `id` 1, `path` `./<file>` |

Page environments are §16.24.

**Releases.** The section `0x0210 > 0x7918 > 0x7919` is in every file
from `{25.0.571}` (`corpus/2025/genuine_count_2.skp` at 0x194a, 0x1950
and 0x1956; absent in `corpus/2024/OVHD_PANEL_SUPPORT.skp`), and its
list is empty in every save of 2025 and 2026 examined: `corpus/2025/`,
`corpus/2026/`, and the 13 saves of 25.x among the 267 confirmed saves
outside the corpus. An environment in use is seen in SketchUp 2027's
files alone, so 2027 as the first release that holds one is a
**candidate**.

### 16.22 Rendering options added after 2017

Evidence: `g-render-ao`, `j-ao-vals`, `j-horizon`, `j-sec-fillcolor`,
`j-sec-defaultfill`, `g-render-hidden`, `g-render-hatch` and
`i-render-hatch`, each against the base file; every record named is in
`0x01f4 > 0x01fb > 0x733c` and the same value is in the style document
`styles/[…]_1/style.xml` as the item named. The records `0x7383` to
`0x738b` and `0x7366` exist at their defaults in the 2026 files (revision 17: present in
`corpus/2026/box.skp`); the section records `0x7388` and `0x738c` are new.
`0x7366` is in every file from `{21.0.339}`
(`corpus/2021/battery_door.skp`), `0x7383`, `0x7385` and `0x7386` come at
`{24.0.0}`, and `0x738b`, `0x7389` and `0x738a` with the 2026 files
(§16.10). The names of the ambient occlusion records rest on
`g-render-ao.skp` and `j-ao-vals.skp`; no save of 2024 or 2025 in the
corpus holds one off its default.

**Ambient occlusion.** `g-render-ao.skp` (on, distance 2.5, intensity 0.8,
multiplier 1.5, color in use, color (10, 20, 30)) changes six records
and no other:

| tag | type | value | offset | style item |
|---|---|---|---|---|
| `0x7383` | u8 | 0 → 1 | 0x802 | 8100 (type 1) |
| `0x7385` distance | f32 | 10.0 → 2.5 (`00 00 20 40`) | 0x809 | 8102 (type 6) |
| `0x7386` intensity | f32 | 0 → 0.8 (`cd cc 4c 3f`) | 0x813 | 8103 (type 6, `0.80000001`) |
| `0x738b` color in use | u8 | 0 → 1 | 0x81d | 8105 (type 1) |
| `0x7389` multiplier | f32 | 1.0 → 1.5 (`00 00 c0 3f`) | 0x824 | 8107 (type 6) |
| `0x738a` color | RGBA | `00 00 00 ff` → `0a 14 1e ff` | 0x82e | 8106 (type 4, −14806006) |

`j-ao-vals.skp` sets distance 7.5, intensity 0.25 and multiplier 2.0
without turning the option on: `0x7385` `00 00 f0 40`, `0x7386` `00 00 80
3e`, `0x7389` `00 00 00 40`, `0x7383` still 0. The distance is stored as
typed, with no unit conversion. Style items 8101 and 8104 are in no
2027 file; saves of 2024 and 2025 hold them (§16.14).

**Horizon.** `0x7366` is an RGBA color (style item 4007, type 4):
`j-horizon.skp` (color (90, 80, 70)) changes it and nothing else, from `00
00 00 00` to `5a 50 46 ff` at 0x6b0; the style item is −12169126.

**Section fill.** `0x7376` (section fill, item 7015), `0x7373` (fill color,
item 7016) and `0x7372` (section cut color, item 7005) are as in §16.10;
`j-sec-fillcolor.skp` (fill (11, 22, 33), cut (44, 55, 66)) sets `0x7373`
`0b 16 21 ff` (0x72b), `0x7372` `2c 37 42 ff` (0x721) and the hatch
settings' `0x7d0c` (0x741) to the fill color. The two are equal in the
display settings of every confirmed `{27.x}` save (183 of 183). `0x738c` (u8, 0 by default)
is the default section fill style flag, item 7020 (type 1):
`j-sec-defaultfill.skp` sets it alone, at 0x77b. In the record order,
`0x7388` and `0x738c` follow `0x7373`, and the ambient occlusion
records come last: `…0x7372, 0x7373, 0x7388, 0x738c, 0x7374, …, 0x7382,
0x7383, 0x7385, 0x7386, 0x738b, 0x7389, 0x738a`.

A scene's display settings hold both records too. In all 71 scene
records of the confirmed `{27.x}` saves, `0x7388` holds the default
values with that record's own fill color and `0x738c` is 0. None of
those files has a hatch or the default fill style set in the model's
own settings, and every scene's fill color is black, so whether a scene
can hold its own hatch, color or flag is a **candidate**.

**Hidden geometry and objects.** `0x7380` and `0x7381` (§16.10) are the
only settings `g-render-hidden.skp` changes (0x5ad, 0x5b4; items 7017,
7010 and 7018). Item 7010 of the current-settings document is 1 when
either record is 1. `corpus/2021/Bloc_parebaignoire_TO_STL.skp` holds
`0x7380` 1 (the record at 0x55f), `0x7381` 0 (0x566) and item 7010 `1`;
`corpus/pairs/webapp/box-disp-hiddenobj.skp` holds 0 (0x589), 1 (0x590)
and `1`. The item is 0 in the 348 archive files of the corpus where both
records are 0 and 1 in the 74 where both are 1.

**Style items.** Item 7019 (variant type 13) is
`<n1:hatch_pattern_settings colorRed colorGreen colorBlue hasTexture
xScale yScale rotationAngle hasPat [patName patData]/>` in the
namespace of the hatch document, the text form of `0x7388 > 0x7d0a`
(§16.17); `patName` and `patData` appear with `hasPat="1"`. It sits
between items 7018 and 7020. The current-settings document holds the
display settings' hatch, and item 7020 holds their `0x738c`. Without a
hatch pattern the item is the default block in black, whatever the
section fill color: `j-sec-fillcolor.skp` holds `colorRed="0"
colorGreen="0" colorBlue="0"` at 0x1260 beside a fill color of (11,
22, 33). A named style's document holds that black block and 7020 = 0
in all 140 confirmed `{27.x}` saves, including those whose
current-settings document holds 1.

**Modified-style flag.** `0x0206 > 0x6978 > 0x697c` is 1 in exactly the
files listed in §16.14 (the byte is at 0x1c167 in the single-option files,
the tag at 0x1c161) and 0 in every other 2027 file, and the `_1` style
document is the one that changes; it is 1 while the current settings
differ from the active style in a style setting (§16.14).

**The current-settings record.** `0x0206 > 0x6978 > 0x697b > 0x6b6c` holds a
name (`0x6b6f`, the folder of its `styles/<name>/style.xml`, the active
style's name with `_1` unless it was renamed), a description `0x6b6e` that is
normally empty, as in a list record (§16.14: the text is the `desc`
attribute of the document) and, in the list's sibling `0x697c`, the
modified flag. `Features::current_style` carries them while any differs
from the plain copy: `corpus/2027/j-ro-*.skp` and `j-sec-*.skp` set the
flag; a style renamed in the Styles panel renames this record and its
document and leaves the list entry as it was (measured by renaming the active style in SketchUp 2027: only this record's name and its document change).

### 16.23 Coordinate reference system

Evidence: `g-crs.skp`. The section is `0x0218 > 0x7e90` (§16.3); an empty
`0x7e90` means no system is set. With one set (name `TestCRS`,
description `a crs`, eastings 500000, northings 4000000, height 12.5,
scale 0.9996, x axis (0.6, 0.8), map zone `Zone 10`), the record is 121
bytes at 0x1c285:

| tag | type | meaning | payload offset |
|---|---|---|---|
| `0x7e91` | f64 | eastings, 500000.0 | 0x1c291 |
| `0x7e92` | f64 | northings, 4000000.0 | 0x1c29f |
| `0x7e93` | f64 | height, 12.5 | 0x1c2ad |
| `0x7e94`, `0x7e95` | f64 | x axis: the 2D vector (0.6, 0.8), not an angle | 0x1c2bb, 0x1c2c9 |
| `0x7e96` | f64 | scale, 0.9996 | 0x1c2d7 |
| `0x7e97` | UTF-8 | name | 0x1c2e5 |
| `0x7e98` | UTF-8 | description | 0x1c2f2 |
| `0x7e99` | UTF-8 | geodetic datum (`corpus/2027/j-crs-datum.skp`: `NAD83`) | |
| `0x7e9a` | UTF-8 | vertical datum (`j-crs-vert.skp`: `NAVD88`) | |
| `0x7e9b` | UTF-8 | map projection (`j-crs-proj.skp`: `UTM`) | |
| `0x7e9c` | UTF-8 | map zone | 0x1c2fd |
| `0x7e9d` | UTF-8 | map unit: `METRE`, `foot` or `US survey foot` (`j-crs-unit-feet.skp`, `j-crs-unit-us_survey_feet.skp`) | |
| `0x7e9e` | f64 | the unit in meters: 1, 0.3048, 0.3048006096 | |
| `0x7e9f` | UTF-8 | `tgl_id` (`j-crs-tgl.skp`: `tgl-1`) | |
| `0x7ea0` | UTF-8 | calibration file name (`j-crs-cal.skp`: `cal.txt`) | |

Eastings, northings and height are stored as typed, not converted to
inches (**candidate**: meters). A system set with only a name and
nothing else holds a scale of 0.0254 and the other numbers zero
(`j-crs-*.skp` set eastings 1, northings 2, height 3 and scale 1 first).
The records a field leaves unset are absent, the description and the
map zone included (`j-crs-vert.skp` holds neither). The section has no archive
entry.

### 16.24 Scene additions

Evidence: `g-page-folders`, `g-page-elemvis`, `g-sections-two`,
`g-page-env`, `k-page-anim-off`, `k-page-times`, `k-page-hidden-off`,
`k-page-hidden_geometry-off`, `k-page-camera-off`, `k-page-env-only` and
`k-page-env-use-off`. A page SketchUp 2027 creates holds, in order,
`0x6f54`, `0x7149`, `0x714a`, `0x714b`, `0x714c`, `0x714d`, `0x714e`,
`0x715b`, `0x714f`, `0x7150`, `0x7159`, `0x7151`, `0x7152`, `0x7153`,
`0x7154`, `0x7155`, `0x715c`, `0x7157`; with an environment `0x715a`
follows `0x714e`.

**Saved properties** (`0x7149`, bits in §16.15). A new page holds `0x0FFF`.
Switching one of a page's options off clears its bit and drops the record
that bit stands for. `k-page-camera-off.skp`: `0x0FFE` (0x1c1cc), no
`0x714a`. `k-page-env-use-off.skp`: `0x0DFF` (0x1c211). The two hidden
options are not independent: the plain "hidden" option clears 16, 128 and
256 together (`k-page-hidden-off.skp`: `0x0E6F`, 0x1c1cc, and no `0x714b`),
and the hidden-geometry option clears 128 alone
(`k-page-hidden_geometry-off.skp`: `0x0F7F`, with `0x714b` still
present). The one-option files for style, rendering options, shadow info,
axes, hidden layers, hidden objects, section planes and point cloud data
are not in the repository; each clears its own bit of the list in §16.15,
except that the style and rendering options share bit 2 (clearing either
clears it and drops `0x714d`) and cannot be told apart. Bit 2048 is set in
every 2027 page and no option clears it.

**Hidden geometry.** `0x714b` is the list of drawing elements hidden on
the page, present (empty by default) while bit 16 is set.
`g-page-elemvis.skp`: `02 b1 12` at 0x1c2e3, the id of the cube's first
face.

**Hidden layers and folders.** `0x7150` lists the layers hidden on the
page and `0x7159` the layer folders hidden on it. `g-page-folders.skp`,
page `S2` (page `S1` holds both empty): `0x7150` = `02 04 13` at 0x1ce5f
(layer `InA`, 0x1304) and `0x7159` = `02 03 13` at 0x1ce68 (Folder A, the
folder holding `InA`). That the folder is listed because all its layers
are hidden is a **candidate**: one sample.

**Animation and times.** `0x7152` is 0 when the page is left out of the
animation (`k-page-anim-off.skp`, 0x1c79d), and `0x7153` keeps the plain
name `S1` (0x1c7a4), where the web-app saves of §16.15 show `(S1)`. `0x7154` is the page's own transition time and `0x7155` its delay,
in seconds, −1 for the model's own: `k-page-times.skp` (1.25 s and 3.5 s)
holds 1.25 at 0x1c7b0 and 3.5 at 0x1c7be.

**Active section planes.** `0x7151` = `02 04 13` at 0x1c855 in
`g-sections-two.skp` (plane B).

**Environment.** `0x715a` is the id of the page's environment (§16.21);
`0x715b` holds, with `0x7b0f` and `0x7b10` set to 1, the state of a page
that has one. `g-page-env.skp`: `0x715a` = `03 13` at 0x1c6f4, `0x715b` at
0x1c6fc (71 bytes), `0x7b0f` and `0x7b10` at 0x1c702 and 0x1c709;
`k-page-env-only.skp` is the same with the environment merely assigned.
A page with no environment has `0x7b0f` = `0x7b10` = 0 and no `0x715a`.
`k-page-env-use-off.skp` assigns an environment and then switches the
page's option off: bit 512 clears, and both `0x715a` and `0x715b` are
gone while the environment stays in `0x0210`. Which of `0x7b0f` and
`0x7b10` means which is **candidate** (no file sets one without the
other); `0x7b11` to `0x7b16` are unchanged by an environment.

### 16.25 Snaps, attachments and glue

Evidence: `h-snap`, `h-dim-attached`, `h-text-attached`, `h-text-font`,
`h-glued`.

**Snaps.** A container `0x139d` in an entity container (`h-snap.skp`:
0x1c030, after the pools of §16.4) holds snaps `0x7530`, whose ids are
also in `0x138e`. For a snap at (1, 2, 3) inches with direction (0, 0, 1) and x
axis (1, 0, 0):

| tag | type | value | offset |
|---|---|---|---|
| `0x07d0` | drawing element | id 0x1303, `0x07d3` = 6 | 0x1c03c |
| `0x7531` | 3 × f64 | position, inches: (1, 2, 3) | 0x1c05d |
| `0x7532` | 3 × f64 | direction (0, 0, 1) | 0x1c07b |
| `0x7533` | 3 × f64 | (0, −1, 0), not authored: the x axis crossed with the direction (**candidate**) | 0x1c099 |
| `0x7534` | 3 × f64 | x axis (1, 0, 0) | 0x1c0b7 |
| `0x7535` | u32 | 2 (**candidate**: a snap kind; one sample) | 0x1c0d5 |

A model without snaps has no `0x139d`.

**Anchors.** An anchor `0x5208` (§16.13) of a text or dimension has kind
`0x5209`: 1 for a free point, whose `0x520a` holds the typed point and whose
`0x53fc` has only the empty `0x53fe` (`h-text-font.skp`: kind 1 at 0x1c111,
(5, 5, 5) inches at 0x1c11b); 2 for a dimension end attached to a vertex;
7 for a text attached to a face.

- `h-dim-attached.skp`: a linear dimension with both ends attached to the
  two vertices of the first edge. Both ends have kind 2 (0x1c0be, 0x1c11e),
  a `0x520a` of 24 zero bytes (the position comes from the attachment) and
  `0x520b > 0x53fc > 0x53fd` the vertex id, 0x12aa (0x1c0f2) and 0x12ab
  (0x1c152), the edge's `0x0bb9` and `0x0bba`.
- `h-text-attached.skp`: the text `Note` attached to the first face at (5,
  5, 0) inches: kind 7 (0x1c0c5), `0x53fd` the face id, 0x12b1 (0x1c0f9),
  and `0x520a` (0.127, 0.127, 0) at 0x1c0cf. 0.127 is the authored 5
  inches expressed in meters, so a point on a face is stored in meters
  (**candidate**, one sample).

Attachments to an edge or a face of a dimension are not observed.

**Fonts.** `h-text-font.skp` (Arial, 14 points, bold) adds the font record
`0x5014` of §16.13 at 0x1099 (id 0x1305; `0x5016` bold = 1 at 0x10be,
`0x5018` = 14 at 0x10cc, `0x501a` = 1.0 at 0x10dd) beside the default font
(Tahoma, bold 0, size 12, `0x501a` = 10.0 at 0x1091); the text's `0x55f9`
= `05 13` at 0x1c1a7. `0x501a`'s meaning is unknown.

**Glue.** A component with glue on (`h-glued.skp`, definition `GL`) has
`0x1b58 > 0x1b5b` = 1 (0x1b92e; the first definition's is 0, 0x1b483) and
glue plane `0x1b59` 0. An instance glued to the cube's bottom face is an
ordinary instance (id 0x130b, identity transform) and a relationship
`0x139b > 0x639f > 0x63a0 > 0x639c` (0x1c62c): `0x639d` the face's id,
0x12b1 (0x1c638), `0x639e` the glued instance's id, 0x130b (0x1c640).
The target comes first. The glue plane or direction is not stored on the
instance; whether a tilted glue changes the transform is unknown.

### 16.26 Procedures

Evidence: `proc-solid-union`, `proc-solid-subtract` (Solid Tools applied
to two 40-inch cubes, `Group1` at the origin and `Group2` 20 inches along
x). A procedure's result is stored as geometry; the records below say how
it was made.

**Registry.** `0x0215 > 0x7d82` {`0x7d83` `SU.SolidTools`, `0x7d84`
`SketchUp Native Solid Tools Procedure`} per procedure kind in use
(`proc-solid-union.skp`: 0x1e08a, 62 bytes; the names at 0x1e09c and
0x1e0af). The section is `0x0215` with an empty `0x7d82` in a file with
none.

**Structure.** The root holds one component instance of a definition
named `Procedural - Solid Tools` (kind 0), not the two groups. That
definition's container holds the operands as group instances of
`Group1` and `Group2` in `0x138d` (identity transforms, in operand
order), and the result in a new record `0x13a4 > 0x13ec > 0x1388`
(0x1d74b, 310 bytes): an entity container with a drawing element, `0x138d`
holding the result group's instance, `0x138e`, `0x139f` = 1 and a
bounding box `0x13a0`. The result is a group definition: `Union` in
`proc-solid-union.skp`, `Group2#2` in `proc-solid-subtract.skp` (the
target's name and a suffix: **candidate**).

**Definition record.** `0x1588` sits in the procedure's definition between
`0x1582` and `0x1583` (0x1d8e6, 121 bytes in the union file):

| tag | type | meaning |
|---|---|---|
| `0x7ec2 > 0x7ec3` | UTF-8 | the registry's name, `SU.SolidTools` |
| `0x7ec4` | u32 | 1 in both files (**candidate**: a version) |
| `0x7ec5` | u32 | 0 in both files (**candidate**: flags) |
| `0x7ec6` | UTF-8 | JSON parameters |

The parameters are `{"operation":"union","preserve_target_structure":true,"reverse":false}`
(70 bytes at 0x1d91f) and the same with `"subtract"` (73 bytes at
0x1d922). `preserve_target_structure` and `reverse` are at their defaults
in both files. The operand definitions and the result carry nothing
special, and the procedure is not redone on a read. A model with no
procedure has no `0x1588` and an empty registry.

**Copy Along and Follow Me.** Evidence: `proc-copyalong-entire`,
`proc-copyalong-corners`, `proc-copyalong-segment`, `proc-followme` (the
group or the profile and the path selected beforehand, then Procedures ▸
Copy Along or Follow Me; SketchUp's pick of the operands by clicking in the
viewport was not driven). The structure is the Solid Tools one: a
component instance of `Procedural - Copy Along` or `Procedural - Follow
Me`, the operand (the copied group) inside the procedure's definition and
the results in `0x13a4 > 0x13ec > 0x1388`, one placed instance per copy
(9 for Entire Path and Each Segment, 2 for On Corners; transforms
translate along the path and turn at its corner). The registry names are
`SU.CopyAlong` (`SketchUp Native Copy Along Procedure`) and `SU.Extrude`
(`SketchUp Native Extrude Procedure`). Copy Along's JSON parameters are
`{"count":8,"distance":10.0,"distribution":"gap","exact_spacing":false,
"gap":12.0,"margin_mode":"absolute","orientation":"stairlike",
"placement_mode":"entire_curve","smooth_corners":false}`, with
`placement_mode` `corners` and `segments` for the other two items;
Follow Me's parameter string is empty. SketchUp's parameter setter takes
any value for any key (`count`, `distribution` `count`, `distance`, `fill`,
`orientation` `follow`, `fixed`, `stairlike`, `margin_mode`
`relative`, `smooth_corners`, `exact_spacing`), so the accepted values are
not a closed set known from files.

### 16.27 Model revision and save history

Evidence: `corpus/2026/box.skp` (the web app, `{26.2.0}`) and
`corpus/2027/f-hatch-pattern.skp` (SketchUp 2027, `{27.0.267}`, a hatch
pattern), the `rev-` files of `corpus/2027` derived from them, and
SketchUp 2027 (`27.0.267`) opening each file and saving it again
(`corpus/2027/README.md`). A `rev-` file differs from its source only in
the field its name gives: the header bytes rewritten in place, or the
records of `meta/meta.dat` rewritten at the same length with the
integrity word recomputed (§16.15; `crates/skpwright/examples/stamp.rs`).
The builds of 2021 to 2025 come from the files of `corpus/2021/` to
`corpus/2025/` and from counts over the 267 confirmed saves outside the
corpus (`corpus/saves-2021-2025.sha256`; §16).

**The revision.** `meta/meta.dat` `0x74` is a u16, the model revision:
17 in every file of `corpus/2026` and in `theater-2026.skp`, 18 in every
SketchUp 2027 file (the record at 0x2a of `box.skp`'s `meta.dat`, at
0x2c of `f-hatch-pattern.skp`'s), and 8, 11, 12, 13, 14 or 17 in a save
of 2021 to 2025 (**Builds**, below). The header repeats it as the u16 before the
integrity word (0x3b in `box.skp`, 0x3f in `f-hatch-pattern.skp`). The
revision decides whether SketchUp 2027 opens the file:

| file | changed | SketchUp 2027 |
|---|---|---|
| `rev-r74-0-box.skp` | `0x74` 17 → 0 (header byte 17) | opens |
| `rev-r74-17-hatch.skp` | `0x74` and header byte 18 → 17 | opens, the hatch pattern kept |
| `rev-r74-19-refused.skp` | `0x74` 18 → 19 | desktop refuses: the file does not open (the web app accepted it) |
| `rev-hdr-99.skp` | header byte 18 → 99 | opens |
| `rev-ver-25.skp` | header label `{27.0.267}` → `{25.0.000}` | opens, the hatch pattern kept |
| `rev-r76-99.skp` | `0x76` 26 → 99 | opens |
| `rev-r77-9.skp` | `0x77` 3 → 9 | opens |

Saves of `rev-r74-0-box.skp`, `rev-r74-17-hatch.skp` and `rev-ver-25.skp`
by SketchUp 2027 were observed to write revision 18 and `{27.0.267}`, but
those saves are not committed; the committed saves are of the unmodified
sources (`rev-resave-box.skp`, `rev-resave-hatch.skp`).

The same experiment on files not committed widens each row: `0x74` 0, 1,
5, 10, 14 and 16 on `box.skp` open; 19, 20, 40 and 99 on
`f-hatch-pattern.skp` are refused, with or without the header byte
changed alike; header bytes 19, 20, 40 and 99 open; header labels
`{21.0.0}`, `{25.0.0}`, `{28.0.0}` and `{99.0.0}` on `box.skp` and
`{21.0.000}`, `{25.0.000}`, `{28.0.000}` and `{99.0.000}` on
`f-hatch-pattern.skp` open, the hatch pattern kept; `0x76` 21, 27, 99 and
`0x77` 1, 9 open; `0x75` `25.0.267` with `0x76` 25 opens. None of these
files is in the corpus.

**Candidates** (one application observed, SketchUp 2027): it opens the
revisions it was tried with (0, 1, 5, 10, 14, 16, 17 and 18), and refuses
19, 20, 40 and 99; that it opens every revision up to its own and refuses
every newer one is inferred. The header label, the header byte, `0x75`,
`0x76` and `0x77` did not change whether the file opened in the files
tried above (`0x73` was not varied in them).
`rev-r74-17-hatch.skp` holds a hatch pattern at revision 17;
SketchUp 2027 opens it and keeps the pattern, so for SketchUp 2027 the
revision does not gate a hatch pattern. Which revisions the
applications of 2021 to 2026 and the web app refuse is not known
(§16.16).

Meta `0x73` is a second gate. Every file seen to open holds 1
there. A file that opens is refused as created in a newer version once
the value is 1000, and a file refused with 1000 opens once it is 1 (two
files, each changed in that one value; `probes/`). Values other than 1
and 1000 are untested.

**Builds.** The container has one layout from 2021 to 2027. No record of
fixed shape changes its length between revision 8 and revision 18; files
differ in which records they hold, in a few values of `meta/meta.dat`,
in the shape of a save-history entry and in the names their XML
documents use (§16.14, §16.20). The reader has no branch on the revision:
it reads a record where one is present.

What a file holds follows the build that saved it, and the revision
alone does not say: revision 17 names two record sets (`{25.0.x}` and
`{26.2.0}`), `0x139f` arrives inside revision 14 and `0x139e` inside
revision 11. A **row** is one build on one line: a version label, a
revision, and the desktop application or the web app, told apart by the
last history entry. The confirmed saves give 42 rows: 35 from the
corpus and the 267, and seven desktop builds of 2026 from the 92
(`corpus/saves-2026.sha256`).

A release is written as one row. For 2021 to 2025 it is the highest
desktop build of the year that at least three confirmed saves hold (9,
29, 6, 3 and 7 saves, corpus files included); 2026 is the web app's
build and 2027 the build of `corpus/2027`.

| release | label | revision | line | `0x76`, `0x77` | `0x70` | application of the history entry | its `0xcd` | corpus file of the build |
|---|---|---|---|---|---|---|---|---|
| 2021 | `{21.1.332}` | 11 | desktop | 21, 1 | 1 | `SketchUp Client (Windows) 21.1.332` | none | `corpus/2021/Clip2040_v1.skp` |
| 2022 | `{22.0.354}` | 13 | desktop | 22, 0 | 1 | `SketchUp Client (Windows) 22.0.354` | none | `corpus/2022/Outlet_Lock.skp` |
| 2023 | `{23.1.315}` | 13 | desktop | 23, 2 | 1 | `SketchUp Client (Windows) 23.1.315` | none | `corpus/2023/openskptestcube_1_2023.skp` |
| 2024 | `{24.0.594}` | 14 | desktop | 24, 1 | 1 | `SketchUp Client (Windows) 24.0.594` | none | `corpus/2024/OVHD_PANEL_SUPPORT.skp` |
| 2025 | `{25.0.634}` | 17 | desktop | 24, 2 | 1 | `SketchUp Client (Windows) 25.0.634` | `0x20a8516f5cae893a` | none; `corpus/2025/` holds `{25.0.571}` and `{25.0.575}`, which have the same rules |
| 2026 | `{26.2.0}` | 17 | web | 26, 1 | 1 | `SketchUp Web` | `0x06ac60d8` | `corpus/2026/box.skp` |
| 2027 | `{27.0.267}` | 18 | desktop | 26, 3 | 1 | `SketchUp Client (MacQt) 27.0.267` | `0xb46a5c8db7a41a4f` | `corpus/2027/f-hatch-pattern.skp` |

The web app's saves of 2027 are a build of their own: `{27.0.0}`,
revision 18, web line, `0x76`, `0x77` = 26, 4 and the application
`SketchUp Web` (`corpus/2027/attr-nested.skp`, `0x77` at meta 0x1a, and
`corpus/pairs/webapp/box-from-2013.skp`). A row for it is a
**candidate** from these two saves.

No file of `{25.0.634}` is in the corpus: none of the 7 confirmed saves
of that build is under a license the corpus admits. All 7, and
the one `{25.0.660}` save, agree with the six files of `corpus/2025/` on
every rule below, on the order of the meta records and on the shape of
the history entry. `0x70` is 0 in the 5 of the 7 that hold one thumbnail
and 1 in the 2 that hold two, the layout the row is written in (§16.1).
The application
string is the Windows one of each build; a save on macOS names
`SketchUp Client (Mac)` with the same version
(`corpus/2022/Camera_holder_Magician.skp`, `SketchUp Client (Mac)
22.0.353` at meta 0x1e0). For eight rows the Windows string is not
taken from a confirmed save: every confirmed save of `{21.0.392}`,
`{21.1.298}`, `{21.1.331}`, `{22.0.315}`, `{22.0.353}`, `{23.0.366}`,
`{24.0.483}` and `{24.0.595}` was made on macOS, and the row writes
`(Windows)` all the same. Three rows of 2026 write `(Mac)`, the only
form their saves hold (below). `{27.0.267}` is the one build saved on
both platforms among the confirmed saves, 36 on macOS and 1 on Windows.
A file read keeps its own history strings whatever its row writes.

The rules. Each is a record, or a set of records, that a build writes or
does not. Offsets are record starts in the decompressed `model.dat`, or
in `meta/meta.dat` where marked meta; the counts run over the 267
confirmed saves outside the corpus, first those of the build named and
later, then the earlier ones.

| rule | records | first build | held from it; before it | present | absent |
|---|---|---|---|---|---|
| meta-79 | meta `0x79`, u8 0 | revision 11 | 182 of 182; 0 of 85 | `corpus/2021/Clip2040_v1.skp` meta 0xda | `corpus/2021/battery_door.skp` (revision 8) |
| paint-flag | `0x733c > 0x7382`, u8 (§16.10) | revision 11 | 182 of 182; 0 of 85 | `Clip2040_v1.skp` 0x797 (0), `corpus/2021/SpacerConnector.skp` 0x797 (1) | `battery_door.skp` |
| is-live | the key `IsLive` in `ModelProperties` (§16.8) | revision 11 | 182 of 182; 0 of 85 | `Clip2040_v1.skp` 0xb0 | `battery_door.skp` |
| child-marker | `0x1388 > 0x139e`, empty (§16.4) | `{21.1.331}` | 165 of 165; 4 of 102 | `Clip2040_v1.skp` 0x12848 | `SpacerConnector.skp` (`{21.1.299}`) |
| zero-63 | `0x0063`, u32 0, first in `0x01f4`, `0x01f9`, `0x1770` and `0x1771` (§16.3) | revision 12 | 153 of 153; 0 of 114 | `corpus/2022/Camera_holder_Magician.skp` 0x6, 0x10b6, 0x10c6, 0x10d6 | `Clip2040_v1.skp` |
| box-flag | `0x34bc > 0x34ce`, u8 (§16.9) | `{22.0.353}`, revision 13 | 112 of 112; 0 of 155 | `Camera_holder_Magician.skp` 0x510, `corpus/2022/Outlet_Lock.skp` 0x52d | `corpus/2022/v_slot_RPI_mount.skp` (revision 12) |
| ambient-occlusion | `0x733c > 0x7383` u8, `0x7385` f32, `0x7386` f32 (§16.10) | `{24.0.0}` | 46 of 46; 0 of 221 | `corpus/2024/OVHD_PANEL_SUPPORT.skp` 0x7af, 0x7b6, 0x7c0 | `corpus/2023/openskptestcube_1_2023.skp` |
| container-flag | `0x1388 > 0x139f`, u8 (§16.4) | `{24.0.594}` | 15 of 15; 0 of 252 | `OVHD_PANEL_SUPPORT.skp` 0x2680 | `corpus/2024/formulas.skp` (`{24.0.553}`) |
| section-210 | `0x01f4 > 0x0210 > 0x7918 > 0x7919` (§16.21) | `{25.0.571}` | 13 of 13; 0 of 254 | `corpus/2025/genuine_count_2.skp` 0x194a, 0x1950, 0x1956 | `OVHD_PANEL_SUPPORT.skp` |
| history-build | `0xcd` on every history entry | `{25.0.571}` | 13 of 13; 0 of 254 | `corpus/2025/attribute_bool_time_2025.skp` meta 0x166 | `corpus/2024/test_export.skp` |
| page-715b | `0x7148 > 0x715b` on a page that saves the environment (§16.15) | `{25.0.571}` | not counted | `corpus/2025/genuine_scenes_2025.skp` 0x2a84 | `corpus/2023/Mesa.skp` (its one page, the flags at 0x47ff) |
| section-214 | `0x01f4 > 0x0214`; `0x733c > 0x7389`, `0x738a`, `0x738b` | a build of 2026 | 0 of 267 | `corpus/2026/box.skp` 0x1c138; 0x7b3, 0x7bd, 0x7ac | `corpus/2025/SU_File.skp` |
| section-213 | `0x01f4 > 0x0213 > 0x7d64 > 0x7d65` | `{26.1.185}`; absent from the one save of `{26.0.248}` and the one of `{26.0.428}` among the 92 (**candidate**) | 0 of 267 | `corpus/2026/box.skp` 0x1c223 | `SU_File.skp` |
| page-715c | `0x7148 > 0x715c`, empty | a build of 2026 | not counted | `corpus/2026/two-scenes.skp` 0x1db71, 0x1e187 | `genuine_scenes_2025.skp` |
| records-27 | `0x01f4 > 0x0211`, `0x01f4 > 0x0215 > 0x7d82`, `0x01f4 > 0x0218`, `0x733c > 0x7388`, `0x733c > 0x738c` | `{27.0.267}` | 0 of 267 | `corpus/2027/n-base.skp` 0xf10, 0x1c273 and 0x1c279, 0x1c27f, 0x72f, 0x775 | `corpus/2026/box.skp` |
| material-thumbnail | `0x32c8 > 0x32ce` on a listed material (§16.6); a file of the build may hold none | `{24.0.0}` | 18 of 46; 0 of 221 | `corpus/pairs/webapp/box-mat-alu.skp` 0xee5 | `corpus/2023/openskptestcube_1_2023.skp` |
| layer-preview | `0x32ce` on a layer's color material (§16.6); a file of the build may hold none | `24.0.0` web, `26.2.0` web and the desktop builds `26.1.188`, `26.1.189`, `26.2.242` and `26.2.243` | 5 of 267, all of 2024; 29 of the 49 desktop saves of those four builds among the 92 | `box-mat-alu.skp` 0xff3 | `corpus/2027/n-base.skp` |
| face-bits | bit `0x40` of a face's `0x07d3` may be set (§16.4) | the desktop builds of 2026 but `26.2.243`, and every row of 27 | 0 of 267; 37 of 92 | `corpus/2027/g-def-thumbcam.skp` 0x1b75e | `corpus/2026/box.skp` |

The four saves that hold `0x139e` before `{21.1.331}` are web-app saves
labeled `{21.1.0}`, 4 of the 5 with that label. The fifth, a
confirmed web-app save outside the corpus, holds it in none of its 7
containers; why is not known. The records of
records-27 follow the build and not the model: all 140 confirmed
`{27.x}` saves hold them, 21 of those not conversions of one model, and
a file whose model uses none of the features holds the three sections
empty, `0x7388` with default values and `0x738c` 0 (§16.3, §16.22).
`0x13a4` follows the model's content and is no rule of the table. The
two preview rules and face-bits are on where a save of the row holds
the record or the bit; a file of such a row may hold none. Face-bits is
on at `{27.0.0}` web as at every row of 27, though neither of its two
saves holds a bit (**candidate**).

The 42 rows. Down to `{26.2.0}` web each group holds the rules of the
group above and its own. The desktop rows of 2026 do not nest: each is
listed with what separates it from `{26.2.0}` web. A row marked * is a
**candidate**: fewer than three confirmed saves hold it.

| builds | revision | `0x76`, `0x77` | rules added |
|---|---|---|---|
| `21.0.339`, `21.0.391`, `21.0.392` | 8 | 21, 0 | none |
| `21.1.298`, `21.1.299` | 11 | 21, 1 | meta-79, is-live, paint-flag |
| `21.1.0` web, `21.1.331`, `21.1.332` | 11 | 21, 1 | child-marker |
| `22.0.0` web, `22.0.315`*, `22.0.316`* | 12 | 22, 0 | zero-63 |
| `22.0.353`, `22.0.354` | 13 | 22, 0 | box-flag |
| `22.1.0` web | 13 | 22, 2 or 3 | |
| `23.0.0` web*, `23.0.366`*, `23.0.397`*, `23.0.419` | 13 | 22, 5 | |
| `23.1.0` web, `23.1.315`, `23.1.340`* | 13 | 23, 2 | |
| `23.2.0` web | 13 | 23, 3 | |
| `24.0.0`*, `24.0.0` web, `24.0.483`*, `24.0.484`, `24.0.553`* | 14 | 24, 1 | ambient-occlusion, material-thumbnail; layer-preview at `24.0.0` web |
| `24.0.594`, `24.0.595`* | 14 | 24, 1 | container-flag |
| `25.0.571`, `25.0.575`*, `25.0.634`, `25.0.660`* | 17 | 24, 2 | section-210, history-build, page-715b |
| `26.2.0` web | 17 | 26, 1 | section-214, section-213, page-715c, layer-preview |
| `26.0.248`*, `26.0.428`* | 17 | 25, 3 | the web row's less section-213 and layer-preview; face-bits |
| `26.1.185` | 17 | 25, 4 | the web row's less layer-preview; face-bits |
| `26.1.188`, `26.1.189`* | 17 | 25, 4 | the web row's; face-bits |
| `26.2.242` | 17 | 26, 1 | the web row's; face-bits |
| `26.2.243` | 17 | 26, 1 | the web row's |
| `27.0.267` | 18 | 26, 3 | those of `26.2.0` web; records-27, face-bits |

The seven desktop builds of 2026, by the 92 confirmed saves outside the
corpus. None has a committed file, so every value below is a
**candidate**:

| label | saves | saved on | `0x70` | `0xcd` of its own entry | saves with a face bit | saves with a layer preview |
|---|---|---|---|---|---|---|
| `26.0.248`* | 1 | Windows | 1 | `0x28af443e0ccc89ef` | 1 of 1 | 0 |
| `26.0.428`* | 1 | macOS | 1 | `0xaeb3918985f4947f` | 1 of 1 | 0 |
| `26.1.185` | 13 | Windows | 1 | `0xe440c081aeb76785` | 13 of 13 | 0 |
| `26.1.188` | 25 | macOS | 1 | `0x579a1e1c9759d556` | 10 of the 24 with faces | 20 |
| `26.1.189`* | 2 | Windows | 1 | `0xe44e5881aec2f428`; the other save `…29` | 2 of 2 | 1 |
| `26.2.242` | 11 | macOS | 1 | `0xbb2d79ec27afde0e` | 10 of 11 | 4 |
| `26.2.243` | 11 | Windows | 0 in 9, 1 in 2 | `0x006aa49a40f3e38e` in 10, `…8f` in 1 | 0 of 11 | 4 |

Every one of the 64 holds revision 17, `0x79` 0, `IsLive` and
section-214. No save of `26.0.x` or `26.1.x` holds a page, so page-715b
and page-715c are unwitnessed at those five rows and taken from the web
row (**candidate**). The 27 web saves with faces hold no face bit. The
row of `26.2.243` writes `0x70` 0, the value of 9 of its 11 saves; every
other row writes 1.

These seven rows describe a build and are never chosen for a model: a
file is written at one only when the model was read from a file of that
build. A release of 2026 is still written as `{26.2.0}` web, and a
label of 2026 with no row (`{26.0.433}`, `{26.1.0}`) still takes the web
row as its stand-in.

Twenty-two rows have a corpus file: `21.0.339`, `21.0.391`, `21.0.392`,
`21.1.299`, `21.1.0` web,
`21.1.332`, `22.0.0` web, `22.0.353`, `22.0.354`, `22.1.0` web, `23.0.0`
web, `23.0.366`, `23.1.315`, `23.1.340`, desktop `24.0.0`, `24.0.553`,
`24.0.594`, `24.0.595`, `25.0.571`, `25.0.575`, `26.2.0` and `27.0.267`
(the READMEs of `corpus/2021/` to `corpus/2025/` name each file's label
and the rules it shows). No confirmed save holds revision 9, 10, 15 or
16.

`0x73` is 1 and `0x75` is the header label without its braces in every
row. `0x76` and `0x77` are not the label's numbers: a `{23.0.x}` save
holds 22 and 5, a `{25.0.x}` save 24 and 2 (`corpus/2023/Mesa.skp` meta
0x12 and 0x1a; `corpus/2025/SU_File.skp` meta 0x14 and 0x1c). Web-app
saves labeled `{22.1.0}` hold `0x77` 2 or 3, 9 saves each among the 267
(`corpus/2022/paraspigoli.skp` holds 2, meta 0x1a). A label that ends in
`.0` is a web-app save, except that desktop builds also write `{21.1.0}`
and `{24.0.0}` (`corpus/2024/startup_seed.skp`, whose last history entry
is `SketchUp Client (Windows) 24.0.0`).

**What a release holds.** The features of §16.17 to §16.26 were pinned
on SketchUp 2027's files, and six of them are older. The first release
whose confirmed saves hold each:

| feature | first release | evidence |
|---|---|---|
| the current-settings style record `0x697b` and its modified flag `0x697c` (§16.14) | 2021 | `corpus/2021/battery_door.skp` 0x1e1ab and 0x1e1ee (flag 0); the flag is 1 in `corpus/2023/faceup_testing_model_1.skp` (0xbe0f) |
| a layer's line style (§16.18) | 2021 | 4 of 267 confirmed saves outside the corpus, the earliest `{21.0.339}` |
| layer folders (§16.18) | 2022 | 6 of 267, the earliest of 2022 |
| a page's hidden folders, display name and times (§16.24) | 2022 | `corpus/2022/minecraft_torch.skp`: `0x7153` at 0x4c00d, `0x7154` and `0x7155` at 0x4c013 and 0x4c021; set to a value of their own in 1 of 267, a `{22.0.353}` save |
| physically based materials (§16.20) | 2025 | the `pbrMR` block from `{25.0.571}`; a map in use from `{25.0.634}` among the 267 |
| the other thirteen (hatch patterns, environments and page environments, the coordinate reference system, snaps, procedures, a layer's page behavior, the default section fill style) | 2027 | `corpus/2027`; none in any save of 2021 to 2026 examined |

For environments 2027 is a **candidate** (§16.21). The writer takes a
feature of the first six as held by revision 17 and the others as
needing revision 18 (`Feature::since`). SketchUp 2027's save
of `box.skp` (`rev-resave-box.skp`) writes revision 18 and `{27.0.267}`
and adds the sections `0x0211`, `0x0215` and `0x0218` (§16.3) empty when
the model does not use them.

**Reading.** The reader takes `0x74` (the header byte when the record is
missing) and records a header byte that differs as a diagnostic. A
revision above 18 is read as 18: the record tree describes itself
(§16.2), so what a newer revision adds is skipped as unknown records and
counted in the diagnostic. `rev-r74-19-refused.skp` reads whole. SketchUp
2027 desktop refuses such a hand-edited file (the web app accepted it);
no real file above 18 exists.

**Writing.** A file is written as a release or by content. As a release
it takes that release's row: the label, the revision in `0x74` and in
the header, `0x76`, `0x77` and `0x70`, the rules, the history entry and
the XML names and style items of the build. A model read from a file of
2021 to 2027 and written at that file's release takes the file's own
build instead, with its label (`docs/WRITING.md`, "The revision"). A row
says what a model built new is written as at that build. A file read
keeps its own values where they differ from its row's: meta `0x70` and
`0x77`, the option sets it holds and their order, the items of each
style document, the face bits and, at a desktop build of 2026, the
`0xcd` of its history entries. A
release that does not hold something the model has leaves it out. By content a file is
`{26.2.0}` (revision 17) or, only when the model holds a feature first
seen in 2027, `{27.0.267}` (revision 18); no other row is chosen by
content, and a default section fill style set on a scene alone does not
count. The label is the row's, also for a model read from a `{26.x}`
desktop save and written at revision 17. A row of 27 writes the records
of records-27 for every model. `docs/WRITING.md` gives what the writer
does with each value a file held that the model has no field for.

**How a written file is checked.** No application of 2021 to 2025 opened
a written file. The evidence for those rows is of three other kinds.

- Conformance to the row. A written file reads back with the content of
  the model, apart from what the row does not hold. Every rule has the
  row's value. The file holds no parent and tag pair that is absent from
  every confirmed save of 2021 to 2027, and none whose rule is off at
  the row. Its 13 header bytes, the order of its meta records, the shape
  of its history entries, its XML names, its style items and the order
  of its archive entries are the row's, and it verifies. Every file of
  `corpus/2021/` to `corpus/2025/` is rebuilt from its model at its own
  row and at each row with the same rules, and must also keep the value
  it held for every rule (`crates/skpwright/tests/rebuild_years.rs`).
  Equality of bytes or of record trees is not the standard: ids are
  renumbered and entities reordered. Third-party files have no COLLADA
  export or content dump to compare against.
- The mutation matrix. One rule of one row is given a wrong value, and
  the rebuild check of some corpus file must then fail, for every rule
  and every row (`crates/skpwright/tests/mutation_builds.rs`). A pair no
  corpus file can catch is listed there by name with the reason.
- The SketchUp web app, which saves `{27.0.0}` at revision 18. It opened
  two files of each of `corpus/2021/` to `corpus/2025/`, the 2017
  `house.skp` written as each release of 2021 to 2025, and one corpus
  file of each year rebuilt at its own row, all with no error. Each
  download held the content of the file uploaded, apart from what the
  app changes on any save (§16.28). With the per-row
  option sets, style items, history numbers and member order of this
  section it opened, with no error or integrity warning, `box.skp` and
  `house.skp` written at `{26.2.0}` and `{27.0.267}` and one corpus file
  of each year rebuilt at its own row, and each rebuild's download held
  the content of its control. The check cannot show the order of the
  option sets, which the app rewrites (§16.28).

Where a written file differs from the saves of its row:

- `0x6f` is written empty at the rows of 2021 to 2025. Most saves hold a
  path there (among the 267: 107 of 114 of 2021, 89 of 90 of 2022, 15 of
  17 of 2023, 32 of 33 of 2024, 8 of 13 of 2025).
- Two thumbnails are written at every row; 5 of the 7 `{25.0.634}` saves
  and 9 of the 11 `{26.2.243}` saves hold one. A JPEG preview is kept at
  the rows of 2025, and at any row of the release the model was read
  from while the image is the one read; elsewhere it is left out with a
  note (§16.1).
- A custom line style, a style image other than a stroke or a watermark,
  a scene thumbnail that is not a PNG and an attribute of `mat:material`
  the reader has no field for are left out. No confirmed save holds any
  of them.

**Save history.** `0x78 > 0xc8 > 0xc9` holds one entry `0xca` per
application that saved the model, oldest first: `0xcb` the application
(string), `0xcc` u32 the save time (seconds since 1970), `0xcd` a u64
that follows from the application string and the application that
wrote the file. `0xcd` is on no entry of a file saved before
`{25.0.571}` and on every entry of a file saved from it on: 0 of 254
and 13 of 13 among the 267 confirmed saves outside the corpus
(`corpus/2024/test_export.skp`, two entries of `0xcb` and `0xcc` alone;
`corpus/2025/attribute_bool_time_2025.skp`, `0xcd` at meta 0x166).

| `0xcb` | `0xcd` | in |
|---|---|---|
| `Pre SU 2021` | `0x6bef0ae6` (web-app files), `0x235ec0de44058c27` (SketchUp 2027 files) | the first entry of every file in `corpus/2026`, `corpus/2027` and `theater-2026.skp` except `rev-resave-box.skp`: models made before the 2026 container |
| `SketchUp Web` | `0x06ac60d8` | the last entry of every web-app file |
| `SketchUp Client (MacQt) 27.0.267` | `0xb46a5c8db7a41a4f` | the last entry of every SketchUp 2027 file |
| `SketchUp Client (Windows) 25.0.571` | `0x778b43b4c931b848` | the one entry of the five `{25.0.571}` files of `corpus/2025` (`attribute_bool_time_2025.skp`, meta 0x166) |
| `SketchUp Client (Windows) 25.0.575` | `0x7798dbb4c93d44ec` | `corpus/2025/SU_File.skp`, meta 0x174 (one file: **candidate**) |
| `SketchUp Client (Windows) 25.0.634` | `0x20a8516f5cae893a` | 6 of the 7 `{25.0.634}` saves among the 267 confirmed saves outside the corpus; the seventh holds `0x20a8516f5cae893b` |
| `SketchUp Client (Windows) 25.0.660` | `0x013d4d45ae09cc2a` | the one `{25.0.660}` save among the 267 (**candidate**) |

The web app's value is a hash of the application string. `H(app)` is
MurmurHash2 in 32 bits (multiplier `0x5bd1e995`, shift 24, seed 0) over
the UTF-16LE bytes of the string, without a terminator, and the upper
four bytes of the u64 are 0. All 182 history entries of `corpus/2026`
hold `H` of their string: `0x06ac60d8` for `SketchUp Web`, `0x6bef0ae6`
for `Pre SU 2021`. The web app gives `H(app)` to its own entry and to an
entry it carries that had no `0xcd`. An entry it carries with a value
`v` gets `(H(app) & ~0xff) | (v & 0xff)`: the low byte is kept and the
rest replaced (84 carried entries of files the web app saved again,
compared with the files uploaded; those downloads are not in the
corpus).

A desktop save follows the same form with another function, `D`. Each
application string has one value per saving platform, Windows or macOS,
and entries of one string on one platform differ in the low byte alone.
A desktop save of a file with carried entries writes `(D(app) & ~0xff) |
(v & 0xff)`: `rev-resave-box.skp`, SketchUp 2027's save of `box.skp`,
turns `0x6bef0ae6` into `0x235ec0de44058ce6` and `0x06ac60d8` into
`0xd4011a64e46081d8`, and keeps the entries' times (1790350883,
1790350914). `D` is undecoded: it is known only as the values saves
hold, and the 64-bit MurmurHash of the same bytes does not give them.

A history lists the builds a model passed through
(`corpus/2022/Outlet_Lock.skp`: Windows 21.0.332, Mac 22.0.353, Windows
22.0.403, Windows 22.0.354, from meta 0x152), and a web-app save of an
older model starts with `Pre SU 2021` (`corpus/2021/tool_holder_4.skp`,
meta 0x179).

A save by the application of the last entry updates that entry's time
(`rev-resave-hatch.skp`: the second entry's time 1793835798 → 1793910168,
nothing appended, no `0xcd` changed); a save by another application
appends an entry (`rev-resave-box.skp`: `Pre SU 2021`, `SketchUp Web`,
then `SketchUp Client (MacQt) 27.0.267`).

The writer carries a model's history and records its own save the same
way; a model without one gets the two entries of a converted model. A
row before `{25.0.571}` writes no `0xcd`. A web row writes the web
app's values. A desktop row that writes `0xcd` gives a carried entry
`(D & ~0xff) | (v & 0xff)` when a save of the row's own platform holds
a value for the string, and the value as read when none does. An entry
without a number gets `D`, or `H(app)` where no desktop save holds the
string (**candidate**). The values for the rows of 2025 other than each
build's own entry come from Windows saves of 2026 and 2027, since no
confirmed save of 2025 carries an entry of another application
(**candidate**). The number of an entry depends on the platform of the
save, and a row does not name one (**candidate**): the values the table
holds for carried entries of 2026 are Windows ones and those of
`{27.0.267}` macOS ones, and saves of both builds exist from the other
platform. A model read from a desktop build and written at that build
therefore keeps the `0xcd` of every entry that is as read.

### 16.28 What a web-app save changes

Evidence: ten files of `corpus/2021/` to `corpus/2025/`, two of each
year (`battery_door`, `tool_holder_4`; `minecraft_torch`, `paraspigoli`;
`Mesa`, `faceup_testing_model_1`; `OVHD_PANEL_SUPPORT`, `test_export`;
`genuine_annotations_2025`, `genuine_scenes_2025`), each opened in the
SketchUp web app from the device and downloaded again with nothing
edited. The downloads are not in the repository.

Every download is `{27.0.0}` at revision 18. It holds the records and
sections of 2027 that the original lacks (§16.27), each at its default;
the ambient occlusion and horizon style items; `IsLive` where the
original had none (§16.8); new previews; and the app's own watermark,
added to a desktop save and moved and rescaled in a web-app save
(position 2 → 7, scale 0.205 → 0.1845; §16.14). The geometry, materials,
layers, definitions and scenes come back as uploaded.

Two values of the model change with no edit:

| value | change | files |
|---|---|---|
| `LengthSnapLength` of `UnitsOptions` (§16.12) | a new length | 7 of the 10: 3.937e-8 → 0.03937 in `battery_door` (the key at 0x185 of its `model.dat`), 0.003937 → 0.03937 in `OVHD_PANEL_SUPPORT` and `test_export`, 0.0003937 → 0.03937 in `tool_holder_4`, 0.003937 → 0.3937 in `faceup_testing_model_1`, 0.0625 → 1.0 in the two files of 2025. `Mesa`, `minecraft_torch` and `paraspigoli` keep theirs. No rule for the new value is known |
| bit `0x200` of a page's saved properties `0x7149` (§16.15) | set: 1 → 513 | `corpus/2023/Mesa.skp` (0x47ff) and `corpus/2022/minecraft_torch.skp` (0x4bef6), the two files of the ten with a page that has it clear |

Two more changes were seen in one file each (**candidates**):

- `corpus/2023/faceup_testing_model_1.skp` holds a modified style: the
  flag `0x697c` is 1 (0xbe0f), and the named style's document holds
  model axes on and profile width 1 (items 7008 at 0xe76 and 1007 at
  0x331) where its `_1` copy and `model.dat` hold off and 2 (`0x7343` at
  0x573, `0x7350` at 0x5db). In the download both documents hold off and
  2 and the flag is 0: the save wrote the working copy's values into the
  named style.
- `corpus/2025/genuine_scenes_2025.skp`: the section fill color
  `0x7373` of its second and third page, `2a 2a 2a ff` at 0x2ef3 and
  0x34c0, comes back `00 00 00 ff`, the value of item 7016 in both style
  documents (§16.14).

The option sets come back in the app's own order whatever the file
held: `PageOptions`, `NamedOptions`, `SlideshowOptions`, `UnitsOptions`,
with an empty `PrintOptions` dropped. The download of
`corpus/2021/Clip2040_v1.skp`, which holds five sets with `UnitsOptions`
first (§16.12), has those four. Pairs inside a set are kept: eight
`Print.*` pairs in the `NamedOptions` of one save outside the corpus
came back whole. A stream file the app converts gains an empty
`SU_DefinitionSet` dictionary (`Price`, `Size`, `Url`) on each
definition (`corpus/2026/box.skp` holds it; `corpus/2017/box.skp` does
not).

A comparison of a file with the web app's save of it leaves out the snap
length, bit `0x200` and the order of the option sets, and nothing else
of the model.

## 17. What SketchUp does with an invalid model

A file can hold content SketchUp itself would not create: a face off its
plane, an edge of no length, a number that is not finite. This section
records what SketchUp Make 2017 and the SketchUp web app did with one
such condition at a time. The evidence is a set of probe files written
by Skpwright, listed with their hashes in `probes/manifest.json`, and
SketchUp's own save of each.

### 17.1 Method

A probe is the plain square face of 39.37 in at the origin, or the box
of that edge, with one condition added and nothing else. Each probe is
written twice: as release 2017 (`<name>-2017.skp`), opened in SketchUp
Make 2017, and as the latest release (`<name>-latest.skp`), opened in
the web app from the device. `cargo run --release -p skpwright
--features unstable --example probes -- write <dir>` writes them with a
fixed save time and seed, so the same bytes come out each time; the
probe files are not committed.

SketchUp's copy is a Save A Copy As from Make 2017 and a Download from
the web app, with nothing edited. Skpwright reads the copy and tests
whether the condition is still there. One of four effects follows:

| effect | observation |
|---|---|
| `Refused` | the file did not open, or SketchUp crashed |
| `Altered` | the file opened and a dialog was shown, or SketchUp's copy no longer holds the condition |
| `Kept` | the file opened with no dialog and SketchUp's copy holds the condition |
| `NotObserved` | the probe was not written, or was not run in that SketchUp |

The controls (`c1-square`, `c1-box`, `c2-mirrored`, `c3-down`) opened
in both with no dialog, and each copy compares equal to its probe in
content. No file that opened showed a dialog or a warning, in either
SketchUp, so every `Altered` below is a silent change.

The `d8` probes are made another way: each is a committed file,
`corpus/2027/n-style-edge-colour-restored.skp`, with one record or one
archive entry added, and `d8-control` is that file unchanged. They exist
for the latest release only (§17.7).

Each observation is of one SketchUp at one release of its container.
What another release of the same container does is not observed.

A copy that shows a change is committed as `probes/<probe>-make2017.skp`
or `probes/<probe>-web.skp`. A copy that keeps the condition is named in
the manifest by hash.

### 17.2 The probes

Each hash is of the file SketchUp was shown, which a later writer may no
longer produce.

| probe | holds | SHA-256 | opened in | effect | what SketchUp did | save |
|---|---|---|---|---|---|---|
| `p01-1e-6-2017` | a square face, one corner lifted 1e-6 in | `692cd882cafedaaf885933c64426572fd9d5c44b3507a3c114106adb32da10b3` | Make 2017 | `Kept` | No difference. |  |
| `p01-1e-6-latest` | a square face, one corner lifted 1e-6 in | `55752907983875ee9546fe179144a96f46f0ae01c8f87861a87a3efc8faa38c8` | web app | `Kept` | No difference. |  |
| `p01-1e-4-2017` | the same, lifted 1e-4 in | `28ce7d9d8a6eabb4d15d0b783801d8b606a31bcdf766927f8950d08ce47fd8d0` | Make 2017 | `Kept` | No difference. |  |
| `p01-1e-4-latest` | the same, lifted 1e-4 in | `1e351c6d539078fd81a2b04a712736834bcf1fec4c604cd1d66e8f4e96527132` | web app | `Kept` | No difference. |  |
| `p01-1e-3-2017` | the same, lifted 1e-3 in | `09f809606bb1038913ac6f26970bea85476e6a82fd64533e76fc842846b7cdb3` | Make 2017 | `Kept` | No difference. |  |
| `p01-1e-3-latest` | the same, lifted 1e-3 in | `856cb9ca4a4567a4b53f091c5e56ce2b0972c93f2c2cad4d5ea601c2e5331957` | web app | `Kept` | No difference. |  |
| `p01-1e-2-2017` | the same, lifted 1e-2 in | `1b567b8df6354b9a0471253a5c312af70bd2403aa529e32fe485ad465fd6222e` | Make 2017 | `Altered` | The square is split into two triangles (4 vertices, 5 edges, 2 faces). | `p01-1e-2-make2017.skp` |
| `p01-1e-2-latest` | the same, lifted 1e-2 in | `7fcce323651173b9f066642c31abf123c6a149fc7a4c650e2295d9cae7896a61` | web app | `Altered` | The square is split into two triangles (4 vertices, 5 edges, 2 faces). | `p01-1e-2-web.skp` |
| `p01-0.1-2017` | the same, lifted 0.1 in | `7cf46ca8cd23eb1e808d806293cfc791ed4b2503a011a9452e689ab58be1aa6c` | Make 2017 | `Altered` | The square is split into two triangles (4 vertices, 5 edges, 2 faces). | `p01-0.1-make2017.skp` |
| `p01-0.1-latest` | the same, lifted 0.1 in | `eea7ca2ed6becce4d52db013c80f200fdd06aea1d53657ab5defde8ff5c60a56` | web app | `Altered` | The square is split into two triangles (4 vertices, 5 edges, 2 faces). | `p01-0.1-web.skp` |
| `p01-1-2017` | the same, lifted 1 in | `9dd638c944349af3b8e492475d878f77301e9da26084ee9d1de7e0a8f50f21db` | Make 2017 | `Altered` | The square is split into two triangles (4 vertices, 5 edges, 2 faces). | `p01-1-make2017.skp` |
| `p01-1-latest` | the same, lifted 1 in | `1e48243736f8577112bfecaeadcab11809112c42e779042be21b3544b060cef8` | web app | `Altered` | The square is split into two triangles (4 vertices, 5 edges, 2 faces). | `p01-1-web.skp` |
| `p01-1e-3-far-2017` | the 1e-3 in case, the square moved 1e6 in along x | `8ebf882cf58aee0e3aa6a9c90ba05afd511a21181501087356e18fbf57a5cec8` | Make 2017 | `Kept` | No difference. |  |
| `p01-1e-3-far-latest` | the 1e-3 in case, the square moved 1e6 in along x | `925ca4143da6a3af9806e205843cb248b18eb8553a42e9243ab98082b413f690` | web app | `Kept` | No difference. |  |
| `p02-bowtie-2017` | a face whose outer loop crosses itself, lobes of unequal area | `822fa5f831dde1537e37b8b1fe27271ae4cacf863db486982215e4142b67099a` | Make 2017 | `Kept` | No difference. |  |
| `p02-bowtie-latest` | a face whose outer loop crosses itself, lobes of unequal area | `278373a1a0bf47cb5968092401bf3433207ed90e2f5d08e4580524c35914c564` | web app | `Kept` | No difference. |  |
| `p03-beside-2017` | a face with a hole beside it | `f9d1cf4e5efa5560cb703a151ff758106c3eaf3bd38b22b06c90f87b550dadf1` | Make 2017 | `Kept` | No difference. |  |
| `p03-beside-latest` | a face with a hole beside it | `12d94e11baa3e7feff6709ef0e790ed65a8986c53534e25432ac203b4b535f61` | web app | `Kept` | No difference. |  |
| `p03-across-2017` | a face with a hole across its boundary | `59f1b196f274c094bc1a788c5864423e8040105faba63a2aca4598eecd4735ac` | Make 2017 | `Kept` | No difference. |  |
| `p03-across-latest` | a face with a hole across its boundary | `85bcb7dd803f7cb1834e0b843609a63eb2a5071de87ffc1b4e894c8f48833288` | web app | `Kept` | No difference. |  |
| `p04-same-2017` | two faces on one loop | `318bca1316a1abde149b4ea79b3ccdcf6c9cadba06fd951fe0315b703cfbc477` | Make 2017 | `Kept` | No difference; both faces are kept. |  |
| `p04-same-latest` | two faces on one loop | `aa60ae23380825b2980f4d2d9cdf53f309187b83b53c681dd82aa3aa8f1d3a38` | web app | `Kept` | No difference; both faces are kept. |  |
| `p04-reversed-2017` | two faces on one loop, the second reversed | `6d3bac095c537d66281257a1e46fd1e64622c033c6a496d4fa8fca129aeb8193` | Make 2017 | `Kept` | No difference; both faces are kept. |  |
| `p04-reversed-latest` | two faces on one loop, the second reversed | `fab390c97a9a8555e6690f9e8bcfd5c891ec86924facedbaaaa091701b385fd3` | web app | `Kept` | No difference; both faces are kept. |  |
| `p05-1e-9-2017` | an edge of 1e-9 in on the end of a 39.37 in edge | `e648ed5cd342fc7070bd870a667793b5c7dbd0176ce350d87a2d92f46b545c13` | Make 2017 | `Altered` | The short edge is merged away (5 vertices and 5 edges to 4 and 4). | `p05-1e-9-make2017.skp` |
| `p05-1e-9-latest` | an edge of 1e-9 in on the end of a 39.37 in edge | `eeeac8cb8c27aef4b0392a580c440e03bf472817b6348f49a5d563a5d5a13433` | web app | `Kept` | No difference; the short edge is kept. |  |
| `p05-1e-6-2017` | the same, 1e-6 in | `51d44db4ac17515aa10eadb2bfe8947508730abde6fba79e59b553d081c016d7` | Make 2017 | `Altered` | The short edge is merged away (5 vertices and 5 edges to 4 and 4). | `p05-1e-6-make2017.skp` |
| `p05-1e-6-latest` | the same, 1e-6 in | `7bbd589ed78845bdd7f246513569d5f721a43862f408477f7612d286e351e460` | web app | `Kept` | No difference; the short edge is kept. |  |
| `p05-1e-4-2017` | the same, 1e-4 in | `b57856fac2c2894ac39e219c637770d91611e3f74743fce99ff580e78f1f4258` | Make 2017 | `Altered` | The short edge is merged away (5 vertices and 5 edges to 4 and 4). | `p05-1e-4-make2017.skp` |
| `p05-1e-4-latest` | the same, 1e-4 in | `23b8fec10a9dd1ed95f9ad9d0b8b01e4839fa577e9f00e97869496a7047f3598` | web app | `Kept` | No difference; the short edge is kept. |  |
| `p05-1e-3-2017` | the same, 1e-3 in | `6db3ce11e27cf266d3ae82c67fa591b3f3dbf3d7d531e806c8f371884e43b720` | Make 2017 | `Altered` | The short edge is merged away (5 vertices and 5 edges to 4 and 4). | `p05-1e-3-make2017.skp` |
| `p05-1e-3-latest` | the same, 1e-3 in | `533c4252824746e41135f92b78aa69d114cecb4f1ff727a3bf75b79bc2f0ac3e` | web app | `Kept` | No difference; the short edge is kept. |  |
| `p05-1e-2-2017` | the same, 1e-2 in | `436e0d973372e7ccdbd730a3ba5d996ac387764fe6352df64e652c99af6c7fd7` | Make 2017 | `Kept` | No difference; the short edge is kept. |  |
| `p05-1e-2-latest` | the same, 1e-2 in | `229000bb8bf75f91b481a3603c88f2cbae920812a53ebcb1201c5a6be21cec7b` | web app | `Kept` | No difference; the short edge is kept. |  |
| `p06-edge-2017` | an edge whose two ends are one vertex | `bce53c358b45d97ce7f5c744be20d0d580779397e35ab7355c8768d7969345fb` | Make 2017 | `Altered` | The zero-length edge is removed (5 edges to 4). | `p06-edge-make2017.skp` |
| `p06-edge-latest` | an edge whose two ends are one vertex | `7d9eba5f203fe5d0eeff7e0c01c9c39c3b2d4fc9568898f789114503f228b443` | web app | `Altered` | The zero-length edge is removed (5 edges to 4). | `p06-edge-web.skp` |
| `p07-vertices-2017` | two vertices with bit-equal points, each on its own edge | `06386e68fbb5a7a59d3c734eaddfa76a0e7b1516ff2cd2d8e82b78168b9dddd8` | Make 2017 | `Kept` | No difference. |  |
| `p07-vertices-latest` | two vertices with bit-equal points, each on its own edge | `6b05bd70aca640baf9bcf93ecb81f3a9d82d167819a4a79264e45c64cf0fbbcd` | web app | `Kept` | No difference. |  |
| `p08-collinear-2017` | a face on three collinear points | `b93eff53cb0013197f34f123201e94301317539a9b48fddb05b464328145ffc7` | Make 2017 | `Altered` | The face without area is removed (2 faces to 1). | `p08-collinear-make2017.skp` |
| `p08-collinear-latest` | a face on three collinear points | `c3c7aa1add0bc8788d8cf49743d00e7b306ad00b90baf70efa378e34ab841ae4` | web app | `Kept` | No difference; both faces are kept. |  |
| `p09-0.001deg-2017` | a square face whose stored normal is 0.001° off its loop | `95aac56b3fffd7eb037462ddd45e99161ab0569d7c21cb464a49b82cc6c89d3a` | Make 2017 | `Kept` | No difference; the stored normal is kept. |  |
| `p09-0.001deg-latest` | a square face whose stored normal is 0.001° off its loop | `017351e0c865dda9ba1e5331592cab1513e7afeb3c44f650d6e7f32f736cf6ac` | web app | `Kept` | No difference; the stored normal is kept. |  |
| `p09-0.1deg-2017` | the same, 0.1° | `5606462fe43f38c4e7e1a82ea7ab9f51ff8862d42044af436a1f295c6a003a0b` | Make 2017 | `Altered` | The stored normal is recomputed to [0, 0, 1]; the content comparison, which does not look at normals, reports no other difference. | `p09-0.1deg-make2017.skp` |
| `p09-0.1deg-latest` | the same, 0.1° | `c737236fb06907e21dabe7fa6c232e586979f63da152767266051a5b2ef283f1` | web app | `Altered` | The stored normal is recomputed to [0, 0, 1]; the content comparison, which does not look at normals, reports no other difference. | `p09-0.1deg-web.skp` |
| `p09-1deg-2017` | the same, 1° | `df5b21b55977373ed968057aaf7c5b00adddba0c7494703521adbcfcbd1f2af7` | Make 2017 | `Altered` | The stored normal is recomputed to [0, 0, 1]; the content comparison, which does not look at normals, reports no other difference. | `p09-1deg-make2017.skp` |
| `p09-1deg-latest` | the same, 1° | `b334906d9af98c658b06080ce19ee32a3aa9a031eecd0b4c364017140ef2cb44` | web app | `Altered` | The stored normal is recomputed to [0, 0, 1]; the content comparison, which does not look at normals, reports no other difference. | `p09-1deg-web.skp` |
| `p09-5deg-2017` | the same, 5° | `870b42d4402e532d83159fb8bd486abe1d7605f1352c0cab6cb43d1357791c64` | Make 2017 | `Altered` | The stored normal is recomputed to [0, 0, 1]; the content comparison, which does not look at normals, reports no other difference. | `p09-5deg-make2017.skp` |
| `p09-5deg-latest` | the same, 5° | `8e12fd640666dd5912141c4381c087b2948b6935eaa6ca924f64ad67c0ee09da` | web app | `Altered` | The stored normal is recomputed to [0, 0, 1]; the content comparison, which does not look at normals, reports no other difference. | `p09-5deg-web.skp` |
| `p09-30deg-2017` | the same, 30° | `6e551e33beb1b10d942cfc83b41745894555f25d02b58102513cb67830b5ad04` | Make 2017 | `Altered` | The stored normal is recomputed to [0, 0, 1]; the content comparison, which does not look at normals, reports no other difference. | `p09-30deg-make2017.skp` |
| `p09-30deg-latest` | the same, 30° | `1c8cdfe08598953bc659aa7822bbf245077f38a173fa7fbd079e7e8e731fba52` | web app | `Altered` | The stored normal is recomputed to [0, 0, 1]; the content comparison, which does not look at normals, reports no other difference. | `p09-30deg-web.skp` |
| `p09-opposite-2017` (withdrawn, §17.6) | a stored normal opposite the loop | `4b706558b4d67cfbc5c277149c784d4cb3a60d35bb8240275da4ec8fa833ab42` | Make 2017 | `Kept` | No difference; the normal [0, 0, -1] is kept. |  |
| `p09-opposite-latest` (withdrawn, §17.6) | a stored normal opposite the loop | `116f418ebb734b55fc46c65aead689e15af361d1927025df7836d4abdc4b1520` | web app | `Altered` | The stored normal is recomputed to [0, 0, 1]; the content comparison, which does not look at normals, reports no other difference. | `p09-opposite-web.skp` |
| `p10-vertex-2017` | NaN in a vertex | `4d23a43ee484e190f6d8a0815399da1f024d9b27e17164f5866c66e0662fcea0` | Make 2017 | `Refused` | SketchUp crashed; there is no save. Dialog: "SketchUp quit unexpectedly. Click Reopen to open the application again. Click Report to see more detailed information and send a report to Apple." |  |
| `p10-vertex-latest` | NaN in a vertex | `f3c51fdfb83310f47b4a156cd38cfabea7f980ba696732abe2a441a5b216c5ba` | web app | `Refused` | SketchUp crashed; there is no save. Dialog: "It looks like we're having issues. Our team has been notified. If you'd like to help, tell us what happened below." |  |
| `p10-instance-2017` | NaN in an instance transform | `ac1ed98dc8d73d245770241e1fe8271b8d7266c55d4d69750c03a56e09236e0e` | Make 2017 | `Altered` | The instance is removed and its definition kept. | `p10-instance-make2017.skp` |
| `p10-instance-latest` | NaN in an instance transform | `e74dce2e7ef22605dd2ccf101b716b84df45c29b980f290a7d96be9e88969a31` | web app | `Altered` | The instance is removed and its definition kept; nothing is drawn. | `p10-instance-web.skp` |
| `p10-guide-2017` | NaN in a guide point | `4349b6fad7b0fc589dd74ed0f887158dbee2e4b654431ef172ab2247ca63530c` | Make 2017 | `Altered` | The guide and the guide bounds are removed. | `p10-guide-make2017.skp` |
| `p10-guide-latest` | NaN in a guide point | `19a01e938bd54e43f77d03053bbe035ab679e9a9ba67847b6e1b1b109a9c671c` | web app | `Altered` | The guide and the guide bounds are removed. | `p10-guide-web.skp` |
| `p10-camera-2017` | infinity in the camera eye | `2cf84f51d9a1a3ff217a2c4f1453b4b5e4516db9ca9c4a921a1d4a214312f5c7` | Make 2017 | `Altered` | The eye [0, 0, 1] replaces the infinite eye, and the up vector changes. | `p10-camera-make2017.skp` |
| `p10-camera-latest` | infinity in the camera eye | `4f80bbca9ed582667c1d92023b96627398db8cc3b416875d9a633f210f561d2f` | web app | `Kept` | The infinite eye is kept; the view shows no model (white and gray quadrants). The one reported difference compares identical infinite values. |  |
| `p10-camera-up-2017` | NaN in the camera up vector | not written | | `NotObserved` | The writer's file does not hold the condition. | |
| `p10-camera-up-latest` | NaN in the camera up vector | not written | | `NotObserved` | The writer's file does not hold the condition. | |
| `p10-texture-size-2017` | NaN in a texture applied size | `0fc8e53a5f2f886b150214c0ba01eaae5e81d96e5fede3b4810c2559dd612a96` | Make 2017 | `Kept` | No difference; the NaN size is kept. The face draws dark gray. |  |
| `p10-texture-size-latest` | NaN in a texture applied size | `49f2edc40e8ac68f7f7cf416df873c554a9f60d91153d5c0725dc67f7c004f70` | web app | `Altered` | The NaN applied size becomes 1 by 1 inch, and the physically based material entry is dropped. The face draws dark gray. | `p10-texture-size-web.skp` |
| `p10-dimension-2017` | NaN in a dimension start point | `d71efea3839acbbc91c6351ddb39c16d3b7f28b4bb36437c16fe04e89203518a` | Make 2017 | `Kept` | The NaN anchor is kept and the dimension is not drawn. The one reported difference is NaN not comparing equal to NaN. |  |
| `p10-dimension-latest` | NaN in a dimension start point | `19c375f593c56755ce20c75054de7f3697bcb2ebf268c5375f27729a8b4c9bed` | web app | `Kept` | The NaN anchor is kept and the dimension is not drawn. The one reported difference is NaN not comparing equal to NaN. |  |
| `p10-text-2017` | NaN in a text anchor point | `5f99d210555bd91eddd1bdf6608c6f8eeff3594271a7c635798be82062cc8ea5` | Make 2017 | `Kept` | The NaN anchor is kept and the text is not drawn. The one reported difference is NaN not comparing equal to NaN. |  |
| `p10-text-latest` | NaN in a text anchor point | `8231154ce10709498f367b18daf33c0e948cdd7bc50afb7d22940f16a0623410` | web app | `Kept` | The NaN anchor is kept and the text is not drawn. The one reported difference is NaN not comparing equal to NaN. |  |
| `p11-one-axis-2017` | an instance scaled by zero on one axis | `bf58c4c6a98b193fc1af1aca49b58b4326de0cc151735a9c7c8855efadf3f2d6` | Make 2017 | `Kept` | No difference. |  |
| `p11-one-axis-latest` | an instance scaled by zero on one axis | `3ce837ea3210d3f95194acc12d0b813ec0abcc75a804ef890f326ed9b021bf96` | web app | `Kept` | No difference. |  |
| `p11-all-axes-2017` | an instance scaled by zero on all three axes | `710788698ed176e01cd739171fb4db34c45ae2527a73f353c2c37868166ac8e9` | Make 2017 | `Kept` | No difference. |  |
| `p11-all-axes-latest` | an instance scaled by zero on all three axes | `c5af9ea2fb468e9ad1b5fdb32180af0e4177fdf5c09b9cc2e8a313a1a5dadccb` | web app | `Kept` | No difference; nothing is drawn. |  |
| `p12-self-2017` | a definition that places itself once | `40268fbfedfa49e5b77b38161e02459e041be390a67d4251045a01e209ce59d8` | Make 2017 | `Refused` | SketchUp crashed (stack overflow while building the Outliner tree, the Outliner palette being open); there is no save. Dialog: "SketchUp quit unexpectedly. Click Reopen to open the application again. Click Report to see more detailed information and send a report to Apple." |  |
| `p12-self-latest` | a definition that places itself once | `e6a42232bf2a28737df8fa6793ce814626b48249601befe035bcdb375153d28f` | web app | `Refused` | The web app reported a crash; there is no save. Dialog: "It looks like we're having issues. Our team has been notified. If you'd like to help, tell us what happened below." |  |
| `p13-control-chars-2017` | a definition, a layer and a material named with a tab, a newline and U+0001 | `2bff64f1eee1a5ec8cc780d04524aaa57705c85840b56767ffa600a7db00ec1e` | Make 2017 | `Kept` | No difference; names keep tab, newline and U+0001 where the file holds them. |  |
| `p13-control-chars-latest` | a definition, a layer and a material named with a tab, a newline and U+0001 | `78921c89e618987c82b4760a179d1a0b53ae8a0c15d65ccef23e9cb35cc9b707` | web app | `Kept` | No difference; names keep tab, newline and U+0001 where the file holds them. |  |
| `p14-duplicate-2017` | two definitions, two layers and two materials of one name | `7e29364df2f6b9f8449f3d524049010b537a9224e111611992cce3b7c6929c83` | Make 2017 | `Altered` | The second definition is renamed 'TWIN DEFINITION#1' and the second layer 'Twin layer0'; both materials keep one name. | `p14-duplicate-make2017.skp` |
| `p14-duplicate-latest` | two definitions, two layers and two materials of one name | `fe42881addd4604046674cb4a0c1b2f984fca1b1c23ce5bb4899b12dae65f2b2` | web app | `Altered` | The second definition and the second material take a '#1' suffix; both layers keep one name. | `p14-duplicate-web.skp` |
| `p15-zero-size-2017` | a textured material with an applied size of zero | `63ef3f300c9e2c739cac77c5751dfe9d8645f1f18863345629859c64ca0749f3` | Make 2017 | `Kept` | No difference; the size [0, 0] is kept. |  |
| `p15-zero-size-latest` | a textured material with an applied size of zero | `5903ac15741665255599f333360d35dcbbdf7daf648d17e73902906c84df9160` | web app | `Altered` | The size [0, 0] becomes 1 by 1 inch. The face draws dark gray. | `p15-zero-size-web.skp` |
| `p16-guide-2017` | a guide of zero direction | `e246a3dccabc4ce4bde41c2fccc823590d9c85d175e8ccbc503dc9c9d4c5a536` | Make 2017 | `Altered` | The guide is removed. | `p16-guide-make2017.skp` |
| `p16-guide-latest` | a guide of zero direction | `31c053c24424383fef328b12a8660b94b1f1cf6336cf06268b4a09fe9b90e28a` | web app | `Altered` | The guide is removed. | `p16-guide-web.skp` |
| `p16-section-2017` | a section plane of zero normal | `74d5a3390e47d549de656e98506618f2f77837da4ffd1dee1be2aa88ba2415ae` | Make 2017 | `Kept` | No difference. |  |
| `p16-section-latest` | a section plane of zero normal | `a101462780026cd75b3988b4f104cc91f611f2f2946262a6fab03ed93af854f8` | web app | `Kept` | No difference. |  |
| `p17-offset-2017` | a quarter circle of 12 edges, the arc frame moved 1% of the radius along x | `4c943533aa967ca906d8941918c8233ed3be3190059b195d5a299919fa263f9d` | Make 2017 | `Altered` | The arc's center and axes, the vertices and the edges are kept; the start and end angles are taken again from the ends of the edge chain (0..1571 to 0..1581 mrad). | `p17-offset-make2017.skp` |
| `p17-offset-latest` | a quarter circle of 12 edges, the arc frame moved 1% of the radius along x | `6c139c6c006cc9d6f8a5be7524c4fa0d35254b0223313a8e4ff3662724c7c78f` | web app | `Altered` | The curve is dropped and its edges kept. | `p17-offset-web.skp` |
| `p17-far-end-2017` | a half circle of 4 edges, the arc from 2.9 to 6.04 rad over edges from 0 to π | `92f8dd46e8ae4e8d74fe341eee6cc17637f232dcffae7b77596e42e9c9cc91c1` | Make 2017 | `Altered` | The arc's center and axes, the vertices and the edges are kept; the start and end angles are taken again from the ends of the edge chain (2900..6042 to 0..3142 mrad). | `p17-far-end-make2017.skp` |
| `p17-far-end-latest` | a half circle of 4 edges, the arc from 2.9 to 6.04 rad over edges from 0 to π | `f24efa3839d6261f516e2dfc247a88ad2d1d64f58ec86bb5b7bb6307e4286692` | web app | `Altered` | The curve is dropped and its edges kept. | `p17-far-end-web.skp` |
| `p17-inside-2017` | the same edges, the arc from 0.6 to 3.74 rad | `197dacc383ca93da340bbc5bd6248b02b673656ebb5a13359a64cb856453e457` | Make 2017 | `Altered` | The arc's center and axes, the vertices and the edges are kept; the start and end angles are taken again from the ends of the edge chain (600..3742 to 0..3142 mrad). | `p17-inside-make2017.skp` |
| `p17-inside-latest` | the same edges, the arc from 0.6 to 3.74 rad | `a16767802ad2922e73e9a3fd354fc5b83923f8f8f1db520dc1f01c1c8a29b30d` | web app | `Kept` | No difference; the arc is kept as written. |  |
| `p18-elliptical-2017` | an elliptical arc, y axis 0.6 times the x axis | `e120d0d73b899932572aa3ace97ac51950e67da33c45fbbd9cdb0c142a0ce8ed` | Make 2017 | `Kept` | No difference beyond floating-point noise of about 1e-14. |  |
| `p18-elliptical-latest` | an elliptical arc, y axis 0.6 times the x axis | `1ed36578af5eca822829e62d8611cc7a02a5eff6adfc99a04c261f4be8d828e4` | web app | `Kept` | No difference. |  |
| `p18-sheared-2017` | a sheared arc, axes 60° apart | `5759c0d377aacf5f294a7af3a1f315b2d741dec56020fda1ab590bc9c8939623` | Make 2017 | `Kept` | No difference beyond floating-point noise of about 1e-14. |  |
| `p18-sheared-latest` | a sheared arc, axes 60° apart | `09dba2ce6d35a9a3e49258728f23197f80c5bb0419673de75739e466ce906227` | web app | `Kept` | No difference. |  |
| `p19-radius-2017` | an arc whose radius is 10% longer than its x axis | not written | | `NotObserved` | The stream container stores no arc radius, so a release 2017 file cannot hold the condition. | |
| `p19-radius-latest` | an arc whose radius is 10% longer than its x axis | `40abd6cbefc747a273263cffe10d285ef35020128c849e72ce16e7bb0feb461d` | web app | `Altered` | The curve is dropped and its edges kept. | `p19-radius-web.skp` |
| `c1-square-2017` | control: the plain square | `67b67d0b6c388885e5dc8374f6bc306fa1bcbe123f316950934b66ed4efbb032` | Make 2017 | `Kept` | No difference. |  |
| `c1-square-latest` | control: the plain square | `d334fc89d083cbb2aafd88025c3783fc8f4bdca8fc6265db5931221cc8007136` | web app | `Kept` | No difference. |  |
| `c1-box-2017` | control: the plain box | `932d78e70878fa5cea558cb8b07c113f3106d2fee4059813bae20eb47da4721f` | Make 2017 | `Kept` | No difference. |  |
| `c1-box-latest` | control: the plain box | `06944cdef8bcb952c8fac6218256f5017fd0caeb7df0d937c6fd493a9364e30a` | web app | `Kept` | No difference. |  |
| `c2-mirrored-2017` | control: a mirrored instance | `5ee62fa64197b5907c003c859f246b8e3059520456cf1a5b0b8bcf271cef6b96` | Make 2017 | `Kept` | No difference; the mirrored placement is kept. |  |
| `c2-mirrored-latest` | control: a mirrored instance | `5f77b8e757a243ddb9f804c45e1bfae90c972c63af593c823b8481c15c4378e2` | web app | `Kept` | No difference; the mirrored placement is kept. |  |
| `c3-down-2017` | control: the square with its normal down | `f72bd26098ed505b5fc5013045d59dd361f635aed5bed138c8668344c0dec8b2` | Make 2017 | `Kept` | No difference; the normal [0, 0, -1] is kept. |  |
| `c3-down-latest` | control: the square with its normal down | `c69c39e951e0fbefcaa566c7a2bf0c0ba3c401609075e389b36b8be5c021bb44` | web app | `Kept` | No difference; the normal [0, 0, -1] is kept. |  |
| `d8-control-latest` | control: `corpus/2027/n-style-edge-colour-restored.skp`, byte for byte | `901107e1c56d32037a3498772392e6a44b50778221739123aa16e52dc0aa3281` | web app | `Kept` | No difference. |  |
| `d8-entry-latest` | the same file with an entry `extra/unknown.bin` added, 16 bytes `00` to `0f` | `3ac9aecf2700a1e98361acd5c82bb151ea5b03ac489b952ec6bd42f6a5d2af5a` | web app | `Altered` | No difference in model content; the entry is not in the download. | `d8-entry-web.skp` |
| `d8-record-latest` | the same file with a record `0x7fff` added last under `0x01f4`, 4 bytes `01 02 03 04` | `2663c012c17c7e6e23fc3556a47ded975f031ee9407e161bd1965d33528626fc` | web app | `Altered` | No difference in model content; the record is not in the download. | `d8-record-web.skp` |
| `d8-meta-latest` | the same file with that record added last under the top record `0x0064` of `meta/meta.dat` | `1cc4b8a3ef6bac722cf3f857c88fd9c394de6083fa4f2233040312e6fa035cfe` | web app | `Altered` | No difference in model content; the record is not in the download. | `d8-meta-web.skp` |

### 17.3 Faces, edges and vertices

**A face off its plane** is kept while it is nearly flat and split into
triangles past that. With one corner of the square lifted by *h*, the
other vertices lie *h*/2 from the plane through the loop's first vertex
with the loop's own normal. Both SketchUps kept *h* = 1e-3 in (5e-4 in
by that measure) and split *h* = 1e-2 in (5e-3 in) into two triangles.
The square moved 1e6 in from the origin behaves as the one at the
origin, so the limit is a length and does not scale with the
coordinates. `corpus/third-party/theater-2017.skp` holds a face that
measures 1.94e-3 in (persistent id 21201), so the limit lies between
1.94e-3 and 5e-3 in.

**A short edge** is merged into its neighbor by Make 2017 and kept by
the web app. Make 2017 merged the edges of 1e-3 in and shorter and kept
the one of 1e-2 in. The shortest edge of a committed stream file is
1.0056e-3 in (`corpus/third-party/theater-2017.skp`, persistent id
54837), 0.56% longer than the longest edge Make 2017 merged. The web
app kept every length down to 1e-9 in.

**An edge whose two ends are one vertex** is removed by both. **Two
vertices at one point**, each on its own edge, are kept by both and not
merged.

**A face that bounds no area**, here three collinear points, is removed
by Make 2017 and kept by the web app.

**A loop that crosses itself**, **a hole outside its face or across its
boundary** and **two faces on one loop** are kept by both. The web app
shades one lobe of the bow-tie as a back face.

**A stored normal that leans from its loop** is kept when the lean is
small and replaced by the loop's normal otherwise. Both SketchUps kept
a normal 0.001° off and recomputed 0.1°, 1°, 5° and 30°. The angle is
not what decides: `corpus/2021/tool_holder_4.skp` holds a triangle
whose stored normal is 6.29° off its loop (persistent id 90660; its
longest edge is 4.6e-3 in), and
`corpus/third-party/theater-2017.skp` holds slivers 1.27° off. Measured
as a length, the greatest |(*v* − *v*₀) · (*s* − *m*)| over the outer
loop's vertices *v*, with *s* the stored normal and *m* the loop's, both
unit, the kept probe is 6.9e-4 in, the recomputed 0.1° probe 0.069 in,
and the greatest value in a committed file 1.25e-3 in
(`theater-2017.skp`, persistent id 20134). That the length is the
quantity SketchUp tests is a **candidate**: it fits the six probes and
every committed file, and no probe varied the size of the face.

### 17.4 Values, names and placements

**A value that is not finite** has a different fate in each place it
was put:

| value | Make 2017 | web app |
|---|---|---|
| a vertex coordinate (NaN) | crashes, 2 runs of 2 | crashes, 2 runs of 2 |
| an instance transform (NaN) | removes the instance, keeps the definition | the same |
| a guide point (NaN) | removes the guide | removes the guide |
| the camera eye (infinity) | replaces the eye and the up vector | keeps it, and draws no model |
| a texture's applied size (NaN) | keeps it | makes the size 1 by 1 in and drops the material's physically based entry |
| a dimension's start point, a text's anchor point (NaN) | keeps it, and draws neither | the same |

A NaN in the camera's up vector was not probed: both writers replace
one and no file Skpwright writes holds it.

**An instance scaled by zero**, on one axis or on all three, is kept by
both. **A mirrored instance** is kept by both.

**A definition that places itself** crashes both, in 2 runs of 2 each.
In Make 2017 the crash report shows unbounded recursion while the
Outliner's tree is built, and the Outliner palette was open in both
runs; the file was not tried with the palette closed. The web app shows
its crash form ("It looks like we're having issues.") and offers no
download. The stream layout of the probe is itself a candidate (§7.2).

**A name with a tab, a newline and U+0001** is kept by both, on a
definition, a layer and a material.

**Two things of one name** are renamed by kind:

| kind | Make 2017 | web app |
|---|---|---|
| definitions | renames the second | renames the second (`#1`) |
| layers | renames the second | keeps both |
| materials | keeps both | renames the second (`#1`) |

**A texture with an applied size of zero** is kept by Make 2017. The
web app makes the size 1 by 1 in, as it does for a NaN size.

**A guide of zero direction** is removed by both. **A section plane of
zero normal** is kept by both.

**A classification schema whose archive is not a ZIP archive** (the
three bytes `01 02 03`, under the name `IFC`) is gone from Make 2017's
save (`probes/built-every-kind-make2017.skp`). The web app was not
given it, and no probe shows what either does with a ZIP archive.

### 17.5 Arcs

An arc's start and end angle should be the parameters of the two ends
of its chain of edges on the arc's own frame (§6.4). Three probes hold
angles that are not.

Make 2017 keeps the center, the axes, the vertices and the edges of all
three, and takes the start and end angle again from the ends of the
chain: 0..1.571 becomes 0..1.581 rad for the moved frame, and both
ranges over the half circle become 0..π. The radius of the moved frame
is not corrected, so its start point stays 0.39 in from the chain.
Committed files agree with that: their arcs' angles lie within 7.95e-4
rad of the chain's ends (the greatest is in
`corpus/2021/tool_holder_4.skp`, persistent id 120573), while the
start points of arcs in the two theater files lie up to 2.67 in from
their chains.

The web app drops the curve of `p17-offset` (an end angle 0.01 rad off)
and of `p17-far-end` (2.9 rad off) and keeps the edges of both as plain
edges. It keeps `p17-inside` (0.6 rad off) exactly as written. No rule
in one number fits the three; what the web app tests is not known.

Which edges the curve record names as its first and last (§16.4) does
not decide it. `p17-far-end` was given to the web app twice, once
naming the two edges the angles pick, which lie inside the chain, and
once naming the chain's two end edges. The download of each holds the 4
edges and 5 vertices and no curve (`probes/p17-far-end-picked-web.skp`,
`probes/p17-far-end-ends-web.skp`).

**An arc that is not circular**, with a short y axis or with axes 60°
apart, is kept by both, frame and angles as written.

**A radius that is not the length of the x axis** exists in the 2026
container only (§16.4); a stream file stores no radius. The web app
drops the curve and keeps its edges.

### 17.6 A loop wound against its normal

Both of Skpwright's readers give a face's loop as stored, also where it
runs against the stored normal. `p09-opposite` was
meant to hold a normal opposite its loop and is withdrawn from the
series, because the two files written for it did not hold the same
face:

- The release 2017 file held the loop turned to agree with the normal
  (0, 0, −1): an ordinary face that looks down. Make 2017 kept it.
- The latest-release file held the loop as given, wound against that
  normal. The web app's copy holds the normal (0, 0, 1): it kept the
  winding and took the normal from it.

The control `c3-down`, the square with loop and normal both downward,
is kept by both, so the web app does not turn a downward face up. One
file shows the web app preferring the winding, which makes it a
**candidate**. Skpwright's two writers now both turn a loop of a model
built in code to agree with the stored normal, so the generator no
longer makes either file (a loop read from a file is written as read);
the manifest keeps their hashes and observations under `earlier_file`,
and the web app's copy is `probes/p09-opposite-web.skp`.

### 17.7 Content no build writes

Three probes add content to a SketchUp 2027 save that no build is known
to write: an archive entry `extra/unknown.bin`, a record `0x7fff` last
under `0x01f4` of `model.dat`, and the same record last under the top
record `0x0064` of `meta/meta.dat`. The web app opened each with no
dialog, and each download compares equal to the control's in model
content. None of the three downloads holds what was added, so the web
app reads past such content and does not write it back. The manifest
lists the three under the kind `Unrecognized`, which is a kind of probe
and not a finding `Model::validate` makes.

Nothing was probed deeper in the tree, in an older release, or in Make
2017, which does not read the container.

## 18. Real files beyond the corpus

The corpus is small and mostly authored. A collection of third-party
files that are not committed, 7,948 of the stream container and several
hundred of the 2021+ container, shows what files in use hold beyond it.
Each file is read, written back at its own release and compared with
the original value by value (`docs/DEVELOPMENT.md`, "The census").

A rule that only these files show is a **candidate** in the section
that states it, with the number of files that hold it. A collection
file is never named and no path it stores is quoted.
`corpus/real-files.sha256` pins 44 of them by hash, the witnesses of
the rules, each with a tag for its rule; an opt-in test reads them
(`crates/skpwright/tests/real_files.rs`). Each rule is also held by a
test that runs without the collection, on a file made from a corpus
file. The counts for releases 2021 to 2025 and for 2026 run over the
two sets of confirmed saves of §16.

### 18.1 What a rewrite does not keep

A file read and written at its own release keeps what the sections
above describe, with these exceptions. Each is content or layout of
some real file that the written file does not hold as read.

- **A face stored with no loop** (§6.3) is not written back. The reader
  leaves it out with a diagnostic, and the model reads in part. One
  file, seven faces.
- **A definition listed inside another definition's list** (§4) is
  written in the model's list. Every definition is present; its place
  differs. One file.
- **An edge that no entity list names** (§5.3) stays out of the list
  only in a stream file and only while the edges of its container are
  as read. After an edit there, the writer lists it. What SketchUp does
  with such an edge, listed or not, is not observed.
- **An edge without ends** (§6.2) is kept in a stream file while its
  container is as read. The 2021+ container is not known to hold one
  and a file written in it leaves the edge out.
- **A loop's stored uses** where its vertices do not give them (§6.3)
  are kept while the loop and its own edges are as read. After an edit
  of those the writer derives the uses from the vertices, or leaves the
  face out where the loop does not close.
- **Which of two edges a loop names** is lost where the vertices cannot
  tell them apart. A derived use names the first edge between its two
  vertices, so of two edges that join the same two vertices the second
  is never named. Two different edges without length at one vertex, in
  one ring, lose which edge each use named on a stream write.
- **Pairs of `NamedOptions` and `AxisOptions`** (§4) are kept at the
  release the file was read from. A write to another release or to the
  other container holds the sets the writer gives a new file, and one
  note counts the sets left out. The `Print.*` pairs are not moved into
  the `NamedOptions` of a 2021+ file, though saves of that container
  hold such pairs (§16.12).
- **A definition's layer list of two or more layers**, or one whose
  layer has an attribute container or a line style, is replaced by the
  writer's own, with a note.
- **The place of a texture placement among the dictionaries** of its
  holder (§9.1, §16.7) is not kept: placements are written after the
  dictionaries, in their own order.
- **An edge id that two edges share** as stored is given to one of
  them, and the other gets a new id.
- **Archive entry names** of a 2021+ file can differ where no name the
  model returns changes and every reference resolves to the same bytes.
- **A preview** is the image the file holds or a flat placeholder.
  Skpwright renders none: a file without a thumbnail gains the
  placeholder, and an edited model keeps the image it was read with.

A file of a build with no row and no confirmed save is written at the
nearest row of its release (§16.27), so the meta values and the records
that row adds are the row's and not the file's:

| label | files outside the corpus | seen to differ |
|---|---|---|
| `{21.0.0}` | 23 | meta `0x77` |
| `{21.0.394}` | 1 | meta `0x77` |
| `{24.0.598}` | 1 | |
| `{26.0.433}` | 13 | `0x0213` is added |
| `{26.1.0}` | 9 | |
| `{27.0.277}` | 2 | |

None of the 49 is a confirmed save, so none is evidence for a row.

Five files of the collection are not compared. Three read in part: one
holds an entry in a material folder that the reader does not recognize,
one holds three attribute values of a type that is not read, and one
states a revision of 1000. Two are refused: one whose archive entry runs
past the end of the file, and one labeled `{99.1.0}` (§14.6).

## Appendix A. Class catalog

The complete 2017 class inventory — exactly the 58 classes `CVersionMap`
declares (the map does not list itself). *Coverage* is the reference
implementation's read tier: **Full** = complete body reader with exact
slot bookkeeping; **Skip** = exact-extent consumption, contents not
modeled; **Resync** = no body knowledge (scan to the next plausible
header); **manager** = pre-model document/manager record the entity walk
never meets (signature-based extractors recover any needed content).
*Whole file* is the class's place in the whole-file grammar that reads
and writes every byte (§4, `StreamDocument::verify`): **object** = an
archive object with a layout, read and written; **inline** = a base
class or manager that no file holds as an object, its fields being part
of the stream or of another record; **undecoded** and **unobserved** =
§15. This table is machine-checked against `CVersionMap` by
`crates/skpwright/tests/class_tiers.rs`.

| class | schema | where it lives | coverage | whole file | notes |
|---|---|---|---|---|---|
| CVertex | 0 | inline in CEdge bodies | Full | object | 3 × f64 inches (§6.1) |
| CEdge | 2 | entity lists | Full | object | soft/smooth flags decoded (§6.2) |
| CEdgeUse | 1 | inline in CLoop | Full | object | the half-edge (§6.3) |
| CLoop | 1 | inline in CFace | Full | object | outer and convex flags + null-terminated edge-use list (§6.3) |
| CFace | 3 | entity lists | Full | object | plane + loops + front/back materials (§6.3) |
| CCurve | 4 | referenced by edges | Full | object | member count only; owns no children (§6.4) |
| CArcCurve | 3 | referenced by arc edges | Full | object | CCurve fields + 14-f64 arc frame; schema 3 only (§6.4) |
| CComponentInstance | 5 | entity lists | Full | object | def pointer + 13-f64 transform (§7.2) |
| CGroup | 1 | entity lists | Full | object | byte-identical to CComponentInstance (§7.2) |
| CDimension | 1 | (base class) | Resync | inline | never observed standalone |
| CDimensionLinear | 6 | entity lists | Full | object | exact layout; two-entity anchors (§10.1) |
| CDimensionRadial | 2 | entity lists | Full | object | a curve's radius or diameter, by one of its edges or by the arc it holds (§10.12) |
| CText | 9 | entity lists | Full | object | both variants; exact layout (§10.2) |
| CSectionPlane | 2 | entity lists | Full | object | plane equation in the list's local frame; exact extent (§10.3) |
| CImage | 1 | entity lists | Full | object | instance layout: definition pointer + transform (§10.4) |
| CConstructionLine | 1 | entity lists | Full | object | guides (§10.3) |
| CConstructionPoint | 0 | entity lists | Full | object | typed-dimension proven (§10.3) |
| CConstructionGeometry | 0 | (base class) | Resync | inline | never observed standalone |
| CPolyline3d | 0 | entity lists | Full | object | a chain of points; the Line tool's polylines are plain edges (§10.13) |
| CFaceTextureCoords | 4 | face attribute containers | Full | object | matrices + pins (§9) |
| CAttribute | 0 | (base class) | Resync | inline | never observed standalone |
| CAttributeNamed | 1 | attribute containers | Full | object | typed key/values; nested dictionaries in its preamble's container (§10.5) |
| CAttributeContainer | 0 | entity preambles, document | Full | object | children until null (§10.5) |
| CComponentDefinition | 10 | the model's definition list | Full | object | an entity container + provenance, behavior, kind, thumbnail (§7.1) |
| CComponentBehavior | 5 | definition records | manager | inline |  |
| CComponent | 11 | definition-record family | manager | inline |  |
| CDefinitionList | 0 | manager | manager | inline |  |
| CMaterial | 12 | material manager | Full | object | archive-walked list record (§8.1) |
| CMaterialManager | 4 | manager | manager | inline | count-prefixed list (§8.4) |
| CTexture | 6 | inside materials | manager | inline | applied size decoded (§8.1) |
| CDib | 3 | textures, thumbnails | Full | object | subtype + length + payload, + quality after a JPEG (§8.2) |
| CLayer | 2 | layer list + definitions | Full | object | §8.3 |
| CLayerManager | 4 | manager | manager | inline |  |
| CFontManager | 0 | manager | manager | inline |  |
| CSkFont | 1 | dimension/text bodies | Full | object | name + fixed tail (§10.1) |
| CSkpStyle | 1 | scenes, the style list | manager | object | keyed style items; item 1013 the strokes (§10.8) |
| CSkpStyleManager | 2 | manager | manager | inline |  |
| CTextStyle | 5 | style region | manager | inline |  |
| CDimensionStyle | 4 | style region | manager | inline |  |
| CPageList | 1 | manager | manager | inline | scene names by signature (§10.6) |
| CSketchUpPage | 1 | pages | manager | inline | never observed; scenes are CViewPage (§10.10) |
| CViewPage | 12 | the scene list | manager | object | scenes (§10.10) |
| CCamera | 5 | views, thumbnails | Full | object | eye/target/up/projection/field of view (§10.6) |
| CRenderingOptions | 36 | document options | manager | inline |  |
| CShadowInfo | 7 | document options | manager | inline | the shadow record is §10.9 (**candidate** attribution) |
| CBackgroundImage | 10 | scenes | manager | object | a scene's matched photo: path, image, size, time, points (§10.10) |
| CWatermark | 1 | style item 5001 | manager | object | §10.8 |
| CWatermarkManager | 2 | manager | manager | inline |  |
| CRelationship | 0 | entity containers | Full | object | preamble + two pointers; listed by count in a container (§7.1) |
| CRelationshipMap | 0 | manager | manager | inline |  |
| CSketchCS | 0 | document | manager | inline | never observed |
| CSketchUpModel | 26 | document root | manager | inline | root list found structurally (§4) |
| CThumbnail | 1 | previews, definition tails | Full | object | camera + nullable dib (§10.6) |
| CSchemaFile | 1 | schema plumbing | manager | inline |  |
| CSchemaFilterFile | 0 | schema plumbing | manager | inline |  |
| CSchemaZipFile | 1 | the end of the file | manager | object | a classification schema: path, name, ZIP bytes (§4) |
| CEntity | 5 | (base of everything) | Resync | inline | the §5.1 preamble is its footprint |
| CDrawingElement | 9 | (base of drawables) | Resync | inline | the 10-byte drawbase (§5.2) |

Releases 2019 and 2020 add three classes to the map, which this table
(the 2017 inventory) does not list: `CCustomLineStyle` (2019; a dash
pattern, held as an object, §14.5), `CLineStyleManager` (2019; inline) and
`CLayerGroup` (2020; a layer folder, §14.5).

## Appendix B. Anchor index

Citation anchors used in source comments, mapped to this document:

| anchor | topic | section |
|---|---|---|
| §3 | save-to-save noise | 2.2 |
| §4c | vertex record | 6.1 |
| §4d | topology model, entity header | 5.1, 6 |
| §4e | materials; instance transform | 7.3, 8.1 |
| §4f | textured materials, face interior | 6.3, 8.1 |
| §4h | entity-list framing, definition prelude | 5.3 |
| §4i | entity preamble, pid presence mask | 5.1 |
| §4j | root-list anchor after the thumbnail | 4 |
| §4k | dimensions, fonts, text | 10.1, 10.2 |
| §4l | root tail; annotation body extents | 4, 10.3, 10.4 |
| §4m | template independence | 12 |
| §4n | material/layer binding | 8.4 |
| §4o | in-list instance body | 7.2 |
| §4p | transform convention | 7.3 |
| §4q | drawbase: hidden flag, layer ref | 5.2 |
| §4r | FTC slot localization | 9 |
| §4s | single archive, store map, document layout | 3.2, 4 |
| §4t | scale escalations, CCurve, CRelationship | 6.4, 11 |
| §4u | FTC body + pin lists | 9.1 |
| §4v | UV formula, face frame, inheritance | 9.2–9.4 |
| §4w | construction lines | 10.3 |
| §4x | third-party benchmark (validation, not format) | — |
| §5 | known unknowns | 15 |


## Appendix C. Version maps, 3 to 2020

The schema number each release's `CVersionMap` lists per class (§14.2
R8, §14.4, §14.5). `-` means the class is not listed. Generated from the
code of record (`crates/skpwright/src/release.rs`) by a throwaway script;
each release's column is also what the committed
`corpus/<release>/box.skp` lists. Classes with one schema number in all
fourteen releases are not repeated.

|class|3|4|5|6|7|8|2013|2014|2015|2016|2017|2018|2019|2020|
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
|CArcCurve|1|1|1|1|1|1|2|2|3|3|3|3|3|3|
|CAttribute|-|0|0|0|0|0|0|0|0|0|0|0|0|0|
|CAttributeContainer|-|0|0|0|0|0|0|0|0|0|0|0|0|0|
|CAttributeNamed|-|0|0|0|1|1|1|1|1|1|1|1|1|1|
|CBackgroundImage|-|-|-|1|9|10|10|10|10|10|10|10|10|10|
|CCamera|-|4|4|5|5|5|5|5|5|5|5|5|5|5|
|CComponentBehavior|3|4|4|4|5|5|5|5|5|5|5|5|5|5|
|CComponentDefinition|10|10|10|10|10|10|10|10|10|10|10|11|11|11|
|CComponentInstance|3|3|4|4|4|4|4|5|5|5|5|6|6|6|
|CConstructionLine|0|1|1|1|1|1|1|1|1|1|1|1|1|1|
|CCurve|3|4|4|4|4|4|4|4|4|4|4|4|4|4|
|CCustomLineStyle|-|-|-|-|-|-|-|-|-|-|-|-|2|3|
|CDib|2|2|2|3|3|3|3|3|3|3|3|3|3|3|
|CDimension|0|0|0|1|1|1|1|1|1|1|1|1|1|1|
|CDimensionLinear|4|4|4|6|6|6|6|6|6|6|6|6|6|6|
|CDrawingElement|8|8|9|9|9|9|9|9|9|9|9|9|9|9|
|CEntity|2|3|3|3|3|3|3|3|3|3|5|5|5|5|
|CFaceTextureCoords|-|4|4|4|4|4|4|4|4|4|4|4|4|4|
|CLayer|1|2|2|2|2|2|2|2|2|2|2|2|3|3|
|CLayerGroup|-|-|-|-|-|-|-|-|-|-|-|-|-|2|
|CLayerManager|4|4|4|4|4|4|4|4|4|4|4|4|4|7|
|CLineStyleManager|-|-|-|-|-|-|-|-|-|-|-|-|1|1|
|CPageList|-|1|1|1|1|1|1|1|1|1|1|1|1|1|
|CRenderingOptions|22|25|28|32|35|36|36|36|36|36|36|37|38|39|
|CSchemaFile|-|-|-|-|-|-|-|1|1|1|1|1|1|1|
|CSchemaFilterFile|-|-|-|-|-|-|-|0|0|0|0|0|0|0|
|CSchemaZipFile|-|-|-|-|-|-|-|1|1|1|1|1|1|1|
|CSectionPlane|2|2|2|2|2|2|2|2|2|2|2|3|3|3|
|CSkFont|0|0|0|1|1|1|1|1|1|1|1|1|1|1|
|CSketchUpModel|10|12|12|18|22|22|22|24|24|25|26|28|29|29|
|CSkpStyle|-|-|-|1|1|1|1|1|1|1|1|1|1|2|
|CSkpStyleManager|-|-|-|2|2|2|2|2|2|2|2|2|2|2|
|CTextStyle|4|4|4|5|5|5|5|5|5|5|5|5|5|5|
|CTexture|4|4|4|6|6|6|6|6|6|6|6|6|6|6|
|CThumbnail|0|1|1|1|1|1|1|1|1|1|1|1|1|1|
|CViewPage|6|9|9|11|11|12|12|12|12|12|12|12|12|13|
|CWatermarkManager|-|-|-|2|2|2|2|2|2|2|2|2|2|2|

The other 24 classes keep one schema number in all fourteen releases, as listed in Appendix A; the version map of a release is its class list in alphabetical order plus the terminator `End-Of-Version-Map`. Release 3 lists 45 classes, 4 and 5 list 51, 6 to 2013 list 55, 2014 to 2018 list 58, 2019 lists 60 and 2020 lists 61.

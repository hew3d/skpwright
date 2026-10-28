# The SketchUp `.skp` File Format

This document specifies every SketchUp `.skp` release, 3 through 2017 and
2026, in the two containers they use: the stream container of releases 3
to 8 and 2013 to 2017 (one MFC `CArchive` stream, §2–§14) and the 2026
container that current SketchUp writes (a ZIP archive holding a
self-describing record tree, §16). §2–§13 give the stream container's
layout as release 2017 writes it; §14 derives every other release of it
from that layout as delta rules. The specification is established by
clean-room reverse engineering. Every statement derives from observing
`.skp` files, SketchUp's own exports of them (COLLADA, or a model dump
scripted in its Ruby console), or public knowledge of Microsoft MFC
`CArchive` serialization and the ZIP format — never from the Trimble SDK.
Facts that rest on a single observed instance are marked **candidate**;
unknown regions are listed in §15 (stream container) and §16.16 (2026).

To read files current SketchUp saves, start at §16; it is self-contained
apart from the entity semantics it shares with the stream-container
sections (§5–§10), which it cites. To read a file of any release 3 to
2017, start at §2 and read §14 for the release's deltas. Section numbers are
stable citation anchors and are not reordered.

Together with the Kaitai Struct grammar [`ksy/skp.ksy`](../ksy/skp.ksy)
(the deterministic header and the formal record-type catalogue), this
specification is sufficient to implement an independent reader. The Rust
implementation in [`crates/openskp`](../crates/openskp) is the reference;
the corpus in [`corpus/`](../corpus) is the evidence base.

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

A stream-container `.skp` file (any release 3 to 2017; the version string
varies by release) is a fixed header followed by **one uncompressed MFC
`CArchive` object stream**; it is not CFBF/OLE2 and not ZIP. Files saved
by SketchUp 2026 keep the header's string records and replace the stream
with a ZIP archive (§16).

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
has its stream at 0x4C.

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
([Appendix A](#appendix-a-class-catalogue)). Schema numbers vary between
SketchUp releases (e.g. `CArcCurve` declares schema 2 in 2013/14 but 3 in
2017), so body readers must be keyed by `(class, schema range)` and
degrade safely on an unexpected schema.

The schema a new-class record declares is the version map's, with one
observed exception: files of release 17.0 (`{17.0.1}`, as the 3D
Warehouse serves them) declare `CComponentDefinition` with schema 11
against the map's 10. The body is the one of §7.1.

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
shadow settings             §10.9
u16                         0 (one byte before 2017: §14 R2)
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
<pointer>, 3 bytes          the current view's matched photo (a CBackgroundImage,
                            §10.10; null in every file but a Match Photo view's),
                            then zeros (2 before 2017: §14 R2)
u32 count, count × <pointer>   the styles: CSkpStyle objects (§10.8)
<pointer>                   the active style
<pointer>                   CSkpStyle: the current settings
u32                         1 while the current settings differ from the active style
u32 count, count × <pointer>   the current view's watermarks, laid out as
                            style item 5001 (§10.8)
u32                         0 (3 bytes before 2017: §14 R2)
u8                          anti-aliased textures (§10.11)
u32 count, count × <pointer>   classification schemas: CSchemaZipFile objects
```

An **entity container** is what the model and every definition (§7.1)
share:

```
entity preamble             §5.1; the model's attribute pointer holds its
                            dictionaries (`GeoReference`, …)
drawing-element base        §5.2
3 bytes                     zeros (2 before 2017: §14 R2)
u32 count, count × <pointer>   materials: CMaterial objects (§8.1); none in a
                            definition
<pointer>                   the current material (null in a definition)
3 bytes                     zeros (2 before 2017: §14 R2)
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

Every definition of the file is in the model's definition list, written
after the definitions it places, so an instance always refers back to
its definition. A `CSchemaZipFile` (schema 1) is a utf16 path, a utf16
name (`IFC 2x3` in every file SketchUp Make 2017 saves) and a u32 length
with that many bytes of a ZIP archive.

A reader that starts at the model section finds it by the `CLayer`
new-class record and calibrates the slot base (§3.2); the entity list
ends where the relationship count begins.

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
dimensions carry a material too (an edge's colour under "colour by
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
theater-2017, none otherwise).

### 6.4 Curve records

- **CCurve** (schema 4, freehand/welded curves): preamble + u8 + u32
  member-edge count. It owns no children — member edges are ordinary list
  elements that refer to it; the first edge written holds it.
- **CArcCurve** (schema 3): the CCurve fields (preamble, u8, u32
  member-edge count) + 14 × f64 — centre, normal, x axis, start angle,
  end angle, y axis (§16.4 gives the 2026 frame). An arc or circle is a
  set of straight edges whose curve pointers share one `CArcCurve`.

The member edges of a curve need not be adjacent in the list, nor in
chain order (249 of the 1,516 curves of box, house, feature-pack and the
arc and curve corpus files are neither).

## 7. Components, groups, and instances

### 7.1 CComponentDefinition (schema 10) [§4s]

```
entity container  (§4): preamble (the attribute pointer may be non-null:
                  attribute dictionaries on e.g. 3D-Warehouse components),
                  drawbase, an empty material list, one layer (the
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
                  (`component-axes-moved`). The 2026 conversion drops
                  it (no counterpart); meaning undecoded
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

The 43 bytes between the timestamp and the thumbnail have this length
in all 3,872 definitions of the corpus and the production models (42
before 2017: §14 R2).

`CRelationship` (schema 0): preamble + two object pointers. A
container lists its relationships by count: none on nearly every
definition, one on a few, two on a definition of a third-party
apartment model. Both pointers name entities of the same list: in
`attributes.skp` and `feature-pack.skp`, the two group placements of
the dynamic blind's definition. The 2026 form is `0x639c` (§16.4),
with the same pair. (Earlier readings took the count for a flag and the
container's last pointer, the active section plane, for a link to the
next relationship.)

The component behaviour (brackets: the 2026 record, §16.5) is
pinned by SketchUp Make 2017 pairs editing the stock figure's
behaviour (Components ▸ Edit), and decodes to the 2026 values for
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
4 bytes                    colour RGBA (what exporters emit as the
                           material's diffuse colour) [colorRed/Green/Blue]
1 byte                     1 on the material of a placed image (§10.4),
                           0 on every other
4 bytes                    the texture's average colour RGBA [texture avgColor]
utf16                      empty in every observed file
u32                        type: 1 textured, 2 a colourised texture,
                           whose two colours above both hold the tint
                           (SketchUp Make 2017 takes the second for the
                           material's colour)               [type]
u32                        colorize type           [colorizeType]
f64                        transparency 0..1, as for solids [trans]
1 byte                     use-transparency flag, as for solids
                           (house.skp's "[Translucent Glass Tinted]"
                           stores 0.52 flag-set; house.dae exports it
                           as an RGB_ZERO transparent colour 0.52, where
                           0 is opaque, so the glass is 48% opaque;
                           flag-clear materials read opaque) [useTrans]
```

The eight theater materials with colorize type 1 are the only ones whose
u32 is 1. The conversion recomputes some texture average colours. Three
`house-plus` textures differ by one in a channel, and one `feature-pack`
texture's average is re-derived from its image. Every other field
matches exactly.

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

The quality belongs to the image object: a definition thumbnail stored
as a JPEG carries it as a material's texture does, and a material that
refers back to another's image has none of its own.

Used for material textures, preview thumbnails, and definition
thumbnails.

The payload is the image file as it was imported. Subtypes 1 and 4 are
the corpus's; 2, 3 and 7 are observed on material textures of local
third-party and production models only (the payloads open with `BM`,
with `II*\0`, and with a TGA header of no identifier, no colour map
and true colour), and no corpus file holds one.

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
4 bytes RGBA layer colour                              [colorRed/Green/Blue]
utf16   empty in every observed layer
u32     type (0)                                       [type]
u32     colorize type (0)                              [colorizeType]
f64     colour transparency (0.5 or 0.0 observed)       [trans]
u8      use-transparency flag (0)                      [useTrans]
u32     0 in every observed layer                      [0x3c90] (candidate)
```

After the internal name comes the solid-material body of the layer's
colour (§8.1). The brackets name the 2026 layer record and its
embedded material document (§16.6). The layers of `theater`,
`feature-pack`, `house-plus` and `box` (99, 40 of them hidden) decode
to their conversions field for field (891 checks).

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

Anchor kinds: 0 no anchor (SketchUp draws a dimension end of kind 0 at
the origin, whatever its point, so a writer gives a point kind 1); 1 a
point in space, the point its coordinates; 2 a vertex, the point zero;
4 an edge's midpoint, naming the edge with the point zero
(`anchors/dim-midpoint`, the Dimension tool's midpoint inference); 5 a
point on an edge, the point's x the edge parameter; 9 where two edges
meet (below); 10 an arc's center, naming the curve (**candidate**: seen
on a production model, where SketchUp draws that end at the arc's
center).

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
u32               1 when the leader is hidden, else 0            [0x55fe]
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
exactly = the infinite-guide sentinel) + 4 zero bytes (feature-pack.skp:
the guide point's new-class record follows directly).

**CSectionPlane** (schema 2): preamble + drawbase + 4 × f64 plane
(A, B, C, D), nothing after; the plane is in the owning entity list's
local frame (unit normal + offset, inches). The record carries no active
flag — an active and a deactivated plane serialize identically
(section-plane-deactivated.skp); which root plane cuts is the root tail's
first pointer (§4l). feature-pack.skp's plane
(0, 1, 0, 0) — the front face of the authored box — is followed directly
by a CText new-class record; in section-plane.skp and house-plus.skp the
plane is the last root entity and the four zero bytes behind it open the
root tail; a third-party house's mid-definition planes are followed
directly by the definition tail.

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
body +0    3 f64   eye            [0x34bd]      tail +0   f64  [0x34c9]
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
| +4 | u8 | X-ray [`0x733e`] | +113 | 4 bytes | undecoded |
| +5 | u8 | material transparency [`0x733f`] | +117 | u8 | model axes [`0x7343`] |
| +6 | u8 | jitter [`0x734b`] | +118, +119 | u8 | [`0x7344`], [`0x7345`] |
| +7 | u32 | edges [`0x7341`] | +120 | u8 | guides hidden [`0x7346`] |
| +11 | RGBA | background [`0x7357`] | +121 | RGBA | sky [`0x7365`] |
| +15 | RGBA | edge colour [`0x7358`] | +125 | u32 | [`0x7366`] |
| +19 | RGBA | selected [`0x7359`] | +129 | RGBA | ground [`0x7367`] |
| +23 | RGBA | guides colour [`0x735b`] | +133 | u8 | sky shown [`0x7368`] |
| +27 | u8 | shadows displayed [`0x6599`, §16.11] | +134 | u8 | ground shown [`0x7369`] |
| +28 | u8 | component axes [`0x7349`] | | | |
| +29 | u8 | colour by layer [`0x7347`] | +135 | u8 | ground from below [`0x736a`] |
| +30 | u8 | textures [`0x7340`] | +136 | u32 | ground transparency [`0x736b`] |
| +31 | u32 | edge colour mode [`0x7348`] | +140 | RGBA | active section [`0x7370`] |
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
| +88 | RGBA | fog colour [`0x7360`] | +206 | 8 bytes | undecoded (`00 00 00 00 01 00 00 00`) |
| +92 | u8 | fog uses background [`0x7361`] | | | |
| +93 / +101 | f64 | fog start / end [`0x7362` / `0x7363`] | | | |

The f64 at +179 is 0.5 in 2015 and 2016 saves and 0.65 in 2017 saves
of one model (§14).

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
u32 N            item count (47 in every corpus style)
N × item         u32 item id | u32 value count | value × count
value            u32 type | payload: 1 → u8, 4 → u32, 5 → RGBA, 7 → f64
```

Item ids and value types are the 2026 `<sty:item id>` and
`<t:variant type>` of the same setting; a colour is a u32 of its RGBA
bytes (type 4) in the corpus and four bytes (type 5) in styles of older
origin. Item 1013 holds the strokes of a sketchy-edge style in a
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
7016 (u32 colour) after 7014, in the styles and the current settings
of two local production files. A `Model` keeps every item the
rendering options do not name as `Style::items`, by id and typed value,
and writes it back to either container.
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
- a CSkpStyle holding the current settings. Its GUID and name are the
  active style's, and it becomes the 2026 `0x697b` (`<name>_1`);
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
u32              position: 3×3 grid, row-major from top left, 4 = centre [position, 0x2ee5]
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
u8               0 in every observed file
```

Whether shadows are displayed is rendering-options byte +27 (§10.7),
not part of this record. The document's own record is the first in the
file.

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
f64              −1 in every observed file          [0x7154]
f64              −1 in every observed file          [0x7155]
<pointer>        the scene's matched photo: null, or a CBackgroundImage
                 object (Match Photo, below)
u8, u8           has a thumbnail; thumbnail inline  [0x7157]
if 01 01:  u8 (1) | u32 length | PNG image          [0x7158]
```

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
production model carry `01 00` and nothing after it. (The reference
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
| | +22 | u8 | mark dimensions not anchored to vertices [`0x5fbd`]: on, SketchUp prefixes their text with `~` and highlights them in the colour at +23 [`0x5fbe`] (255, 0, 0 by default). An Expert Dimension Settings switch; which, by its label, is a **candidate** |
| | +46 | RGBA | colour [`0x5fc4`] |
| | +54 | u32 | text position: 0 above, 1 centred, 3 outside [`0x5fc6`] |
| text defaults | +9 | u32 | arrow, same values [`0x57e7`] |
| | +14 | RGBA | leader text colour [`0x57ec`] |
| | +18 | RGBA | screen text colour [`0x57ed`] |

The other bytes of both blocks are undecoded. After the style
manager's watermark list (§10.8) come a u32 (0) and the byte of Model
Info ▸ Rendering's anti-aliased textures [`0x020c`] — byte 12 after
the current settings' style record in a file without watermarks. The
classification schemas close the file (§4). Model Info ▸ Animation and
Geo-location write attribute dictionaries (§10.5): `ShowTransition`,
`TransitionTime`, `SlideTime`, `LoopSlideshow`, and `UsesGeoReferencing`
with `Latitude` and `Longitude` in degrees (§16.12).

Evidence: SketchUp Make 2017 pairs from Model Info's Dimensions (align
to the line, colour, both endpoints, text above and centred; aligned with
the position left at its default, Outside, in `dimension-defaults-outside`,
and set to Above in `dimension-defaults-above`); for +22, a user's house
model carrying 1 whose dimensions anchored at edge midpoints and free
points show `~` in SketchUp, where a copy with that one byte cleared
shows none of them, and its 2026 save carrying `0x5fbd` 1; Text (both
endpoints, both colours), Rendering, Components, Animation and
Geo-location pages, each converted by the web app; every decoded value
equals its 2026 record. The text endpoint "Closed Arrow" is the
default (arrow 3), so that pair changes nothing.

### 10.12 CDimensionRadial (schema 2)

The Dimension tool on an arc's or a circle's edge draws a radial
dimension (`dimension-radius-arc` on `arc.skp`, `dimension-radial` on
`circle.skp`; brackets: the 2026 record, §16.13):

```
preamble + drawbase   (the material slot binds the dimension colour)  [0x59d8 > 0x07d0]
utf16                 text override (empty = automatic text)   [0x59d9]
<font>                CSkFont object                           [0x59da]
u8                    text aligned to the line                 [0x59db]
u32                   arrow                                    [0x59dc]
object reference      an edge of the measured arc or circle    [0x5dc1]
f64                   the leader's angle on the curve, radians [0x5dc3]
f64                   the leader end's offset from the curve   [0x5dc4]
u8                    1 a diameter (the circle), 0 a radius (the arc) [0x5dc5]
```

The reference names a `CEdge`, not the curve: the circle's measured
edge keeps its persistent id 4772 in both containers. The two f64 place
the leader. The first is an angle `a` in the frame of the edge's arc
curve, from its x axis towards its y axis (§6.4); the second, `b`, is
negative outward. The leader end lies on that radius at `r − b` from
the centre:

```
end = centre + (r − b) · (cos a · x̂ + sin a · ŷ)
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
`{8.0.1}`, `{13.0.1}` … `{16.0.1}`, `{17.x}` and `{26.x}`. Releases 9 to 12
and 2018 to 2025 are not offered as save targets and are unobserved.

The base is the 2017 layout of §3–§13. A release from 2013 to 2016 is
that layout minus or plus the delta rules of §14.2, and a release from 3
to 8 is the 2013 layout minus or plus those of §14.4; the whole-file
grammar (`crates/openskp/src/file17.rs`, with the predicates and version
maps in `release.rs`) takes each rule as one release-dependent field. A
release's version map (Appendix C) fixes which classes the file lists;
it is the first thing read and identifies the release's schemas.

Where an entry below says a difference was measured on all 92 pairs, the
pairs are same-session saves of every `corpus/2017` file in the two
releases; the corpus commits the checkpoint set of each release
(`corpus/README.md`). Evidence cites offsets in committed files only;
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
| R2 | constant runs, ten sites | before 2017 | decoded; site 3 and 9 places candidate |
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
the check being the round-trip test in `file17.rs`). Offsets below are in the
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
     zero run, so a diff places these anywhere in the run;
  3. the 3 zero bytes after a definition's point (§7.1) → 2, so the
     43-byte block after the timestamp is 42 bytes (**candidate**
     for the exact place: bounded within +1..+27 of the block, the
     point and the flags before it being fixed-width; the grammar
     puts it after the point);
  4. the u16 0 before the scene list (§4) → one byte (`corpus/
     2016/match-photo.skp` scene count at 0x10eed, 2017 at 0x124c6;
     three zero bytes between the shadow pair `50 00 00 00 2d 00 00
     00` and the count in 2016, four in 2017). The u16 is shortened
     to a byte, not absent;
  5. the 70 zero bytes after the axes (§4) → 69 (`corpus/2016/
     box.skp`: the maximal zero run is 70 bytes at 0x10e0f, 71 at
     0x123e9 in 2017, the neighbouring byte being a zero too);
  6. the 61 bytes of dimension defaults (§10.11) → 60 (box 0x10e83,
     0x1245f);
  7. the 3 bytes before the font list (§4) → 2 (box 0x10ed9, 0x124b6);
  8. the 3 zero bytes after the current view's matched-photo pointer
     (§4), which precede the style list → 2 (box 0x10ee1, 0x124bf: the
     null pointer and the run, 5 bytes in 2017 and 4 before; when the
     view holds a matched photo the pointer is not null, `corpus/2017/
     match-photo.skp` 0x13125 `4e 0a`, slot 2638, the scene's
     `CBackgroundImage` declared at 0x1262f, then `00 00 00` and the
     style count);
  9. the u32 0 before the anti-aliased-textures byte → 3 bytes (box
     0x11675, 0x12c57, the position of that byte; **candidate** for
     which of the two zero words before it, this one or the
     watermark count that precedes it, is the shorter: the bytes are
     equal either way).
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
  the older releases lack entirely. Unproven: sites 3 and 9 fit it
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
| 2026 | `{26.x}` | the container every current release writes: a ZIP archive after the leading string records, holding a self-describing record tree; §16 specifies it (`corpus/2026/`). Releases 2018–2025 are unobserved; a file whose string records are followed by a ZIP archive is read as §16 |

For 2013 to 2016 and for releases 3 to 8 the grammar reproduces every
committed file, and every file of the same-session sets (92 per
release), byte for byte; that is asserted by the round-trip test in
`file17.rs`. A release 3 to 8 file also reads to the same content as its
2013 save but for the content differences of §14.4 (release 3's vertex
and edge order is compared by content, not record by record). For 2013 to 2016 the model-level test is
separate: each file reads equivalent to its 2017 twin (geometry,
scene, materials, layers, UVs, scenes, guides, document settings) but
for the persistent ids (R1) and the x-ray opacity default.
`OPENSKP_YEARS_DIR` extends the checks to the full same-session sets
(`docs/DEVELOPMENT.md`).

### 14.4 Releases 3 to 8

Releases 3 to 8 are the 2013 layout (§14.2) minus or plus the rules
below, one release-dependent field each; the grammar
(`crates/openskp/src/file17.rs`, predicates in `release.rs`) reads and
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
(`corpus/years-run.sha256`; same-name file, `OPENSKP_YEARS_DIR` layout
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
| `definition_has_extra` | behaviour extra word | 3 to 6 |
| `photo_has_size` | matched-photo fields | 6 |
| `has_view_watermarks` | view watermarks, anti-aliasing byte | 6 |
| `camera_tail_len` | camera tail | 4, 5 |
| `rendering_parts` | display-settings block, parts | 3 to 5 |
| `rendering_tail_len` | bytes after the document's block | 3 to 5 |
| `font_tail_len` | font tail | 3 to 5 |
| `has_screen_text` | screen text colour and font | 3 to 5 |
| `has_styles` | styles and the document tail | 3 to 5 |
| `texture_image_object` | texture image in place | 3 to 5 |
| `dib_has_quality` | JPEG quality word | 3 to 5 |
| `dimension_has_font` | dimension font, alignment, arrow | 3 to 5 |
| `dimension_has_text_position` | linear dimension text position | 3 to 5 |
| `scene_has_photo` | scene photo pointer | 3 to 5 |
| `drawbase_has_locked` | locked byte | 3, 4 |
| `instance_has_name` | instance name | 3, 4 |
| release 3 only | `has_attributes`, `camera_is_object`, `space_run_len`, `definition_has_bits`, `layer_has_words`, `curve_has_ends`, `model_shadow_tail_len`, `has_selected_scene`, `scene_has_pair`, `guide_has_tail`, `options_tail_len`, `dimension_defaults_range` | 3 |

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
  behaviour bits and its kind (`CComponentBehavior` 4): the template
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
  **Candidate** for which bytes are the run.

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
  fade `00 .. e0 3f` at +77, two hide bytes, the sky colour `c6 cd d0
  ff` at 0xeef, the locked colour `ff 00 00 ff` ending it at 0xf27.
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
  bytes, no screen text colour, and no screen font follows
  (`corpus/5/box.skp`: text defaults from 0xf8fc, `00 00 01 00 00 00 47
  0a` from 0xf90e).
- **`has_styles` (§4, §10.8).** The file ends with the font list
  (`corpus/5/box.skp` is 0xf916 bytes long, ending with the font
  reference `47 0a` at 0xf914); no
  style list, active style, current settings or view watermarks; a
  scene's display settings are not followed by a style pointer
  (`corpus/5/annotation-order.skp`: the first scene's block ends with the
  locked colour `ff 00 00 ff` at 0xc24a3 and the shadow settings follow,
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
  no locked colour (`ff 00 00 ff` at 0xf24 of release 5). **Candidate**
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
  along it.
- **`rendering_parts`, release 3 (`CRenderingOptions` 22).** +0..+44,
  +56..+86, +121..+124 and +129..+173 (125 bytes): the 4 bytes between
  the sky and ground colours are absent too (`corpus/3/box.skp`: sky
  `c6 cd d0 ff` then ground `d2 d0 b9 ff` at 0xdf4).
- **`space_run_len` (§4, §7.1).** No zero runs in an entity container
  (the model's drawing base at 0xe25, the material count at 0xe2e),
  none after a definition's point, none before the scene list or the
  font list. A release 3 definition holds 35 bytes after its timestamp,
  3 fewer than release 4's (the template figure's definition of `corpus/3/box.skp`: the timestamp
  at 0xa47d and the thumbnail class at 0xa4a4, `corpus/4/box.skp` 38
  bytes from 0xc337 to 0xc361). **Candidate** for which bytes are absent.
- **`definition_has_bits` (`CComponentBehavior` 3).** No behaviour byte
  (the template figure's definition of `corpus/3/box.skp`: `01` and 34
  zero bytes after the timestamp at 0xa47d, the thumbnail class at
  0xa4a4).
- **`layer_has_words` (`CLayer` 1).** No u16 after the hidden byte and no
  u32 at the end (`corpus/3/box.skp`: `Layer0` at 0xe84; the layer ends
  17 bytes after its empty string, 21 in release 4).
- **`curve_has_ends` (`CCurve` 3).** Two edge pointers head a curve,
  before its byte and member count: the edge the curve is read in and the
  last edge, written inline where new (`corpus/3/box.skp`: curve
  declared at 0xfa2, `0d 00 0d 00` at 0xfae, slot 13 being the edge
  declared at 0xf4f; `arc.skp`†, `years-run.sha256`: arc declared at
  0xccc7, `f2 09 0c 80` at 0xccd6, the first edge a back-reference and
  the last new). Both
  pointers are confirmed only on single-edge curves and on `arc.skp`;
  for a longer curve the second is taken as the last edge in stream
  order (**candidate**).
- **`model_shadow_tail_len` (§10.9).** The document's shadow record holds
  13 bytes after the north vector, a scene's 14. `corpus/3/match-photo.skp`: the document's record
  `50 00 00 00 2d 00 00 00` at 0xd433 ends `00` and the scene count
  follows at 0xd43c; `corpus/4/match-photo.skp` holds `00 00` and the
  byte before the scene list, the count at 0xf387. A scene's record is in
  `scene-no-camera.skp`† (`years-run.sha256`: times at 0xd2af and
  0xd3c1). **Candidate** for the absent byte.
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

**Model-level defaults for fields a release lacks.** A reader gives
the `Model` the value of the default document for what the file cannot
hold, so releases read alike: no preview image or `ModelProperties`
(3 to 6), `anti_aliased_textures` unset (3 to 6), no styles, active style
or style watermarks (3 to 5), no matched photos (3 to 5: photo width,
height and time 0 in 6), no screen font or colour and no JPEG qualities
(3 to 5), dimension fonts, alignment, arrows and text positions at their
defaults (3 to 5), fonts without model height, no two-point perspective,
a camera unzoomed (zoom 1), no dictionaries (3), instance names empty,
nothing locked (3 and 4), depth-cue, endpoint and locked-colour settings
at the default document's, x-ray opacity and the fields past +178 as the
default document's (6), `back_edges` false and the photo settings on at
1.0 and 0.8 (7), scene thumbnails none (3 to 7), a guide unbounded (3), a
camera target one inch along its direction (3), dictionary flags and
`Behaviour::extra` 0 (3 to 6). A writer for the release says what it
drops in a note and writes the rest.

**Candidates.** The grammar fixes a place or a reading for each of
these, and the corpus cannot tell it from another: the place of the 4
bytes of `photo_tail_len`, the split of the zero run around the option
sets (`option_sets_after_axes`), the absent byte of `model_shadow_tail_len` (13 against 14), the
scene byte of `scene_has_photo`, the zero bytes of `space_run_len`, of
`rendering_parts` (release 4's first gap) and of `has_view_watermarks`,
and the second end pointer of a multi-edge `curve_has_ends`.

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

- The root header's u32 1200 and 6, the 15 bytes after the first
  thumbnail and the 8 bytes after the display settings (§4).
- CFaceTextureCoords: the leading u32; the per-side trailing f64 triples;
  the two flag u32s (§9.1).
- CComponentDefinition: the byte after the timestamp, the point after
  it, and the u32 after the behaviour (§7.1).
- CMaterial: the colorize type; the texture's attribute-container
  pointer beyond the one plugin dictionary observed (§8.1).
- CCamera: body bytes 105–128, tail `+0`, and the fields marked
  undecoded in §16.9 (§10.6).
- CLayer: the two bytes after the internal name; the second pid field's
  role; the colour transparency, which the flag never applies (§8.3).
- CCurve's u8; what a CRelationship means (§6.4, §7.1).
- CConstructionLine's 4-byte tail (§10.3).
- CDimensionLinear and CText: the constant fields and single-valued
  candidates marked in §10.1 and §10.2; the anchor's u32 (4); anchor
  kinds other than 0, 2, 5 and 7; what the second entity of an anchor
  is.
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
repository. Persistent ids survive the conversion (renumbered only where
the 2017 file held duplicates), so every field below is pinned to the
value the 2017 decode gives for the same entity. `tools/skp26.py` is the
instrument; `crates/openskp/tests/read26.rs` checks every corpus pair
equivalent, and the COLLADA-oracle tests run on the 2026 files as well as
on their originals.

Settings the corpus files do not vary are pinned by **one-change pairs**:
`box.skp` saved twice with exactly one setting changed, either edited in
the SketchUp web app and downloaded, or edited in SketchUp Make 2017
(Save A Copy) and converted by the web app; each pair is diffed record
by record. A style setting also appears in the style document
(`styles/*/style.xml`) as `<sty:item id="N">`; tables give that id in
brackets. Colours are 4 bytes R, G, B, A (`12 34 56 FF` for RGB
18, 52, 86); `style.xml` writes the same four bytes as a signed i32.

### 16.1 Container

```
0x00  FF FE FF 0E + "SketchUp Model"     string record (§2.1)
0x20  FF FE FF 08 + "{26.2.0}"           version string record
0x34  13 bytes                            56 46 46 08 00 01 00 11 00 + 4 per-file bytes (undecoded)
0x41  ZIP archive                         PK\x03\x04 …, EOCD at the end
```

ZIP offsets count from the archive's first byte (0x41). Entries are
stored or DEFLATE-compressed with valid CRC-32s:

| entry | contents |
|---|---|
| `model.dat` | the model: a record tree (§16.2) |
| `meta/meta.dat` | the same record format (§16.2) with one-byte tag values: a `0x64` container holding `0x75` the version string (`26.2.0`), `0x76` u16 (26), `0x77`/`0x73`/`0x74` u16 (1, 1, 17), `0x66` the model GUID (16 bytes, new on every save), and `0x67` the archive entry table |
| `materials/<name>/material.xml` | one per material and per layer (`Layer_<name>`); §16.6 |
| `materials/<name>/<image>` | texture images, byte-identical to the 2017 embedded images |
| `thumbnails/<definition>.png`, `meta/*_thumbnail.png`, `scene_thumbnails/*.png` | preview images |
| `styles/*/style.xml`, `watermarks/*`, `classifications/*.skc` | display and classification assets |

The 2017 header's per-model GUID (§2) is not carried over: the
conversion writes a new GUID into `meta/meta.dat` (`0x66`), and the 2017
value appears nowhere in the archive.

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
| `0x01f7` | materials: `0x30d4 > 0x30d5 > 0x32c8` ×N, and `0x30d6` the current paint material id (§16.6) |
| `0x01f8` | layers: `0x3a98 > 0x3a99 > 0x3c8c` ×N; `0x3a9a` the current layer id; `0x3a9b > 0x3e80` the layer-folder root (§16.6) |
| `0x01fd` | fonts: `0x4e20 > 0x4e21 > 0x5014` ×N (§16.13) |
| `0x01fe` | text defaults `0x57e4` (§16.13) |
| `0x01ff` | dimension defaults `0x5fb4` (§16.13) |
| `0x0203` | watermarks `0x2cec > 0x2ced > 0x2ee0` ×N (§16.14) |
| `0x01f9` | definitions: `0x1770 > 0x1771 > 0x157c` ×N (§16.5) |
| `0x01f6` | the model's own entities: one entity container `0x1388` (§16.4) |
| `0x0206` | styles `0x6978` (§16.14) |
| `0x0207` | scenes `0x6d60` (§16.15) |
| `0x0205` | classification: `0x6784` {`0x6785` source path, `0x6786` name, `0x6787` archive entry} |
| `0x020e` | a behaviour record `0x1b58` for the model itself (all fields 0 in every observed file; §16.5) |
| `0x020c` | u8: anti-aliased textures (Model Info ▸ Rendering; the 2017 flag is in §10.11) |
| `0x0214` (u8 0), `0x020f` (u32 0), `0x0210 > 0x7918`, `0x0213 > 0x7d64` | constant in every observed file (undecoded) |
| `0x020d` | u32: 1 in every file the web app saved right after loading (the thirteen conversions of `corpus/2026` added with `match-photo`, each after a reload), 2 and 3 in corpus files it converted later in one session (`feature-pack`, `house-plus`): state of the app session, not of the model; carried as `Model::app_session_count` |
| `0x0201` | matched photos `0x2904` ×N (§16.15); empty when there are none |
| `0x0202` | the id of a matched photo; present only when one exists (`match-photo`: its one photo) |
| `0x0063` (u32 0), `0x020a` (the string `meta/meta.dat`) | constant in every observed file |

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
locked; the record is omitted when the byte would be 0. Hidden, soft and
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
| `0x1391` guide lines | `0x4269` | base `0x4268`, 8 f64 `0x426a` (point, unit direction, parameter bounds) |
| `0x1392` guide points | `0x426c` | base `0x4268`, point `0x426d`, tape-measure anchor `0x426e`, the 2017 u8 `0x426f` (§10.3) |
| `0x1393` section planes | `0x445c` | drawing element, plane `0x445d` (4 f64), name `0x445e`, symbol `0x445f` |
| `0x1394` | — | id of the active section plane (present only while one is active; read as `GeometryRun::active_section`) |
| `0x1395` 3D polylines | `0x4844` | drawing element, points `0x4845` (n × 3 f64, inches; §10.13) |
| `0x1396` curves | `0x4a38` | entity base, member-edge count `0x4a39` (sums equal the edges carrying `0x0bbb`), `0x4a3a` u8 0, first and last member edge `0x4a3b` / `0x4a3c` in chain order: the members run in the edges' own start-to-end direction from the edge whose start vertex is a chain end (a closed chain from its first edge). SketchUp drops a curve whose ends do not match its chain (a written file re-saved, `docs/WRITING.md`) |
| `0x1397` arc curves | `0x4c2c` | curve `0x4a38`, arc frame `0x4c2d` (16 f64): centre, unit normal, plane offset (−normal·centre), the radius-scaled x axis, the y axis (normal × x), the radius, and the start and end angles from the x axis (radians; a full circle ends at 0 or 2π). The 2017 body (§6.4) holds centre, normal, x, start, end, y |
| `0x1398` texts | `0x55f0` | §16.13 |
| `0x1399` dimensions | `0x5bcc` | §16.13 |
| `0x139a` radial dimensions | `0x5dc0` | §16.13 |
| `0x138e` | — | id list of the container's top-level entities, in order; absent from a container with none (`empty`) |
| `0x13a0` | — | the container's bounding box: min and max corners (6 f64, inches), present exactly when bit 0 of `0x139f` is set. It is the box around the vertices; the 3D polyline points; the guide points (the point, not the tape anchor: `construction-point`) and the guide lines' anchor points (`guide`); the leader end of each radial dimension (§10.12) and of each pushpin text (its anchor plus the leader offset); both ends of each linear dimension's line (the anchors moved by the offset, `0x5bd1`, §16.13); and, for each placed instance, group and image, the eight corners of the placed definition's box under the placement transform. Section planes and screen texts do not count. All 1,481 containers of the 2026 corpus and theater-2026 match this to within 1e-6 inch; where placement transforms are composed, the values differ in the last few bits |
| `0x139f` | — | u8 bit set. Bit 0: the container holds entities and is in the model — the root, or a definition placed from the root directly or through other placements; SketchUp caches the bounds `0x13a0` of exactly those containers. An unplaced definition, a definition placed only inside unplaced ones, and an empty root have it clear (all 1,481 containers of the 2026 corpus and theater-2026). Values: 1 on 632 of the 728 corpus containers, 0 on 87, 3 on 7, 5 on 2; theater-2026 holds 753 more, 720 with 1 and 33 with 0. Bits 1 and 2 appeared when a text and a section plane were first created (web-app pairs; `house-plus` holds 5, `feature-pack` 1); they do not follow the container's content, the definition flag or the kind (`feature-pack` holds texts and section planes with 1, a root with neither holds 3), so they record history, and their meaning is **undecoded**. Carried as `GeometryRun::container_flags`; a writer derives bit 0 |
| `0x139b`, `0x139e` | — | `0x139b > 0x639f > 0x63a0`: the container's relationships, `0x639c` ×N {`0x639d`, `0x639e` the two related entities' ids} (§7.1; empty `0x63a0` when there are none); an empty `0x139e`, constant in every observed file |

`annotation-order` holds every list in its root container:
`0x1395` comes between the guide points `0x1392` and the section
planes `0x1393`, and `0x139a` after the linear dimensions `0x1399`, as
the table lists them. `0x138e` follows the order the entities were made
in (there, edges and faces interleaved, the image after the texts and
dimensions, the circle, polyline and radial dimension last).

A face's loops: `0x0dae > 0x1194` (loop) `> 0x1195 > 0x0fa0` (edge use:
edge id `0x0fa1`, forward flag `0x0fa2`). The first loop is the outer
boundary. Each use contributes its edge's start vertex when forward,
else its end vertex; outer rings then match the 2017 mesh (and COLLADA)
winding exactly, and inner loops run opposite to it. Equivalently, use
*k* names the edge from ring[k−1] to ring[k] and is forward when that
edge's start vertex is ring[k]; SketchUp refuses a file whose loops
break this ("not a SketchUp model", `docs/WRITING.md`). The model's
own container carries no `0x05de` id in its entity base; every
definition's does.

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
| `0x1b58` | behaviour (below) |

Behaviour `0x1b58` (one-change pairs on a web-app component):

| tag | meaning |
|---|---|
| `0x1b5b` | u8: glues to a surface |
| `0x1b59` | u32 glue plane: 0 any, 1 horizontal, 2 vertical, 3 sloped (reset to 0 when gluing is turned off) |
| `0x1b5c` | u8: cuts an opening (kept when gluing is off) |
| `0x1b5d` | u8: always faces the camera (set on the stock "Chris" figure) |
| `0x1b5e` | u8: shadows face the sun |
| `0x1b5a` | u32: 0, except `0x7A` and `0x7F` on two dynamic components (theater, feature-pack) — the same value as the 2017 field after the behaviour bits (§7.1); meaning undecoded, carried as `Behaviour::extra` |

An instance `0x1964`: drawing element (material ref = the instance's
paint, inherited as in §9.4), name `0x1965`, transform `0x1966` (13 f64,
§7.3), definition ref `0x1967` (the definition container's id), GUID
`0x1968`.

### 16.6 Materials and layers

A material record `0x32c8`: entity base (the id faces refer to), name
`0x32cc` — the archive folder name: the material name with `* < > :`
and path separators replaced by `_` (2017's unnamed `*N` becomes `_N`,
`<Beige>` `_Beige_`) and a numeric suffix on a collision (`[Wood Floor
Light]1`); the texture image is stored under the basename of
`textureFilename`, which keeps the path a 2017 file recorded — and:

| tag | meaning |
|---|---|
| `0x32ca` | u8: 1 when the material belongs to another entity (every layer colour, 166 of them; both image entities' `Image1`), else 0 |
| `0x32cb` | empty in every observed file |
| `0x32cd` | u32 JPEG quality (0–100), present only on JPEG-textured materials: 44, 53, 70, 80, 90, 92 and 99 observed, 70 the most common. Two library textures whose images use the standard scaled quantisation tables store exactly those tables' quality (92); imported images with standard tables of quality 75–100 store 70, so the field is a quality setting rather than a measurement of the image. It is the "u32 after JPEG texture payloads" of 2017, value for value (§8.1) |
| `0x32ce` | `0x2134`: archive path of the material's thumbnail |

Its `material.xml` holds the rest, on one `<mat:material>` element:

- `name`: the original name (`*N` kept);
- `colorRed`/`colorGreen`/`colorBlue`; `trans` is the transparency, as
  in §8.1: the opacity is one minus `trans` when `useTrans` is `1`, else
  1. No separate colour alpha is stored (a 2017 file's
  stored alpha byte is not carried over; §8.1);
- `hasTexture="1"` with `<mat:texture textureFilename xScale yScale
  avgColor>`: the applied size in inches is (`xScale`, `yScale`);
  `avgColor` packs the average colour as `0xAABBGGRR`. For a colourised
  texture (`type="2"`) the colour 2017 files store (and exporters emit)
  is the tint `colorRed/Green/Blue` instead;
- `<mat:image path>`: `./<file>` relative to the material's folder, or
  archive-rooted (`materials/<other>/<file>`) when another material owns
  the bytes;
- `colorizeType` (1 only on a library glass material), `workflow` (0),
  `pbrPromoState` (0; 2 on layer colours created in the web app) and a
  `<mat:pbrMR>` block (`enable_metalness`, `enable_roughness`,
  `enable_normal`, `enable_occlusion`, `roughness_texture_invert`,
  `metallicFactor`, `roughnessFactor`, `normalMapStyle`, `normalScale`,
  `occlusionStrength`, `baseColorFactor`) whose values are identical in
  all 323 observed materials.

`0x30d6` (in `0x01f7`) is the current paint material's id (web-app pair:
selecting a material for painting).

A layer record `0x3c8c`: entity base, name `0x3c8d`, hidden byte
`0x3c8e` (0 = visible; 40 hidden theater layers agree), `0x3c8f`
embedding a `0x32c8` material record whose XML (`Layer_<name>`) holds
the layer colour (web-app pair: changing a tag's colour rewrites only
that XML), and `0x3c90` (u32 0 in every observed file; the 2017 layer's trailing u32, §8.3). The layer-folder
root `0x3a9b > 0x3e80` {`0x3e81`, `0x3e83`, `0x3e84` empty; `0x3e82`,
`0x3e85` u8 0} never varies: folders and per-tag dash patterns are
paid-only features the free web app cannot create.

### 16.7 Texture placement

As in 2017 (§9), a face's texture placement lives in its attribute
container: `0x05dd > 0x36b1 > 0x36b2 > 0x2710`, with `0x2711` (front)
and `0x2712` (back) each holding `0x2713`: flags u32 `0x2714`, the 3×3
projective matrix `0x2715` (9 f64, §9.1), 3 f64 `0x2716`, and pins
`0x2717 > 0x2718` {anchor `0x2719` (2 f64), face point `0x271a` (2 f64)}.
Values are identical to the 2017 `CFaceTextureCoords` of the same face
(2,961 textured theater faces); the 2017 per-face flag pair is (front
`0x2714`, back `0x2714`).

### 16.8 Attributes

An attribute set `0x36b1 > 0x36b2 > 0x36b3` holds a dictionary: name
`0x36b4`, and `0x36b5` with alternating key `0x36b6` / typed value
`0x38a4` records. A typed value is one child: `0x38a7` i32, `0x38a9`
f64, `0x38aa` bool (1 byte), `0x38ad` string, `0x38ae` array. Option
sets (`0x61ac`) use the same values with key tag `0x61ad`.

The model's `ModelProperties` (`0x0209`) holds `IsLive` in every 2026
file; a 2017 file's lacks it, and both SketchUp's conversion and a
web-app save of a file without it add it as false, in key order.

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
| `0x34c9` | f64 | 0 (undecoded) |
| `0x34c6` / `0x34c7` / `0x34ce` | u8 | 1 / 0 / 0 (undecoded) |
| `0x34c8` | — | empty (undecoded) |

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
| `0x7341` | u32 | edges [1000] |
| `0x7342` | u32 | 0; 1 under every sketchy-edge style (**candidate**: stroke-image edges) |
| `0x7343` | u8 | model axes [7008] |
| `0x7344`, `0x7345` | u8 | 1 (undecoded) |
| `0x7346` | u8 | guides **hidden** (inverted) [7012] |
| `0x7347` | u8 | colour by layer [7011] |
| `0x7348` | u32 | edge colour: 0 by material, 1 all same, 2 by axis [1002] |
| `0x7349` | u8 | component axes shown while editing (Model Info ▸ Components) |
| `0x7380` | u8 | hidden geometry [7017] |
| `0x7381` | u8 | hidden objects [7010, 7018]; a 2017 file's single "hidden geometry" setting converts to both |
| `0x734b` | u8 | jitter [1012] |
| `0x734c` | u8 | 1 (undecoded) |
| `0x734d` / `0x734e` | u8 / u32 | extension / its length [1004 / 1005] |
| `0x734f` / `0x7350` | u8 / u32 | profiles / their width [1006 / 1007] |
| `0x7351` / `0x7352` | u8 / u32 | depth cue / its width [1008 / 1009] |
| `0x7353` / `0x7354` | u8 / u32 | endpoints / their length [1010 / 1011] |
| `0x7355` | u8 | 0 (undecoded) |
| `0x7356` | u8 | back edges [1015] |
| `0x7357` | RGBA | background [4000] |
| `0x7358` | RGBA | edge colour [1014] |
| `0x7359` / `0x735a` / `0x735b` | RGBA | selected / locked / guides colour [7000 / 7001 / 7002] |
| `0x735c` / `0x735d` | RGBA | front / back face colour [2002 / 2003] |
| `0x735e` | u8 | watermarks [5000] |
| `0x735f` | u8 | fog |
| `0x7360` | RGBA | fog colour |
| `0x7361` | u8 | fog uses the background colour |
| `0x7362` / `0x7363` | f64 | fog start / end distance (−1 = unset) |
| `0x7364` | u32 | 1 (undecoded) |
| `0x7365` | RGBA | sky [4001] |
| `0x7366` | u32 | 0 (undecoded) |
| `0x7367` | RGBA | ground [4003] |
| `0x7368` / `0x7369` | u8 | sky / ground shown [4002 / 4004] |
| `0x736a` | u8 | ground visible from below [4006] |
| `0x736b` | u32 | ground transparency, 0–100 [4005] |
| `0x736c` / `0x736d` | f64 | component editing: fade the rest of the model / fade similar components, opacity 0–1 (Model Info ▸ Components) |
| `0x736e` / `0x736f` | u8 | component editing: hide the rest of the model / hide similar components |
| `0x7370` / `0x7371` | RGBA | active / inactive section plane colour [7003 / 7004] |
| `0x7372` / `0x7373` | RGBA | section cut / section fill colour [7005 / 7016] |
| `0x7374` | u32 | section cut width [7014] |
| `0x7375` | u32 | bits: 1 section planes, 2 section cuts [7013] |
| `0x7376` | u8 | section fill [7015] |
| `0x7377` | u32 | transparency quality: 0 faster, 2 nicer [2006] |
| `0x7378` | f64 | [2008]: 0.65 in the default style, 0.5 in theater's (**candidate**: X-ray opacity; the control is disabled in SketchUp Make 2017) |
| `0x7379` / `0x737b` | u8 | 1 (undecoded) |
| `0x737a` | f64 | 0.3491 (20° in radians; undecoded) |
| `0x737c` / `0x737d` | u8 / f64 | Match Photo background photo / its opacity [8000 / 8001] |
| `0x737e` / `0x737f` | u8 / f64 | Match Photo foreground photo / its opacity [8002 / 8003] |
| `0x7382` | u8 | 1 when the paint tool was active at save time (no style item; not a setting) |
| `0x7383`, `0x738b` | u8 | 0 (undecoded) |
| `0x7385` / `0x7389` | f32 | 10.0 / 1.0 (undecoded) |
| `0x7386` | u32 | 0 (undecoded) |
| `0x738a` | RGBA | `00 00 00 FF` (undecoded) |

Evidence: every bracketed setting has a SketchUp Make 2017 pair (Styles
▸ Edit, one control each) converted by the web app, changing exactly
that record and that style item; fog, the section fill and component
editing come from web-app pairs; the face-style values and
`0x7342` from applying the web app's built-in styles; the component
axes and the two fade opacities from SketchUp Make 2017 Model Info ▸
Components pairs. The same settings in a 2017 file are laid out in
§10.7.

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
(`LoopSlideshow`, `SlideTime`) and `UnitsOptions`:

| key | values (web-app pairs) |
|---|---|
| `LengthFormat` | 0 decimal, 1 architectural, 3 fractional |
| `LengthUnit` | 0 inches, 1 feet, 2 millimetres, 3 centimetres, 4 metres |
| `LengthPrecision`, `AreaPrecision`, `VolumePrecision`, `AnglePrecision` | decimal places (fractions: 1/2^n) |
| `LengthSnapEnabled` / `LengthSnapLength` | bool / f64 in the display unit |
| `AngleSnapEnabled` / `SnapAngle` | bool / f64 degrees |
| `AreaUnit` | 0 in², 1 ft², 2 mm², 3 cm², 4 m², 5 yd² |
| `VolumeUnit` | 0 in³, 1 ft³, 2 mm³, 3 cm³, 4 m³, 5 yd³, 6 litres, 7 US gallons |
| `SuppressUnitsDisplay`, `ForceInchDisplay` | bool |

2017 files carry `UnitsOptions` too. Those SketchUp 2017 saved lack
the area and volume keys, and the conversion fills those in
inconsistently; a 2017 file a later SketchUp saved holds all four, in
this order after `ForceInchDisplay` (third-party components saved as
2017), and SketchUp Make 2017 opens such a file, ignores the keys and
drops them on save (a box written with them and re-saved). `LengthFormat` 2
(engineering, feet with decimals) exists only in 2017 files: the
conversion writes format 0 with `LengthUnit` 1 and keeps the precision
and snap length.

The animation keys are Model Info ▸ Animation: `ShowTransition` (bool),
`TransitionTime` (seconds), `SlideTime` (seconds each scene is shown),
`LoopSlideshow` (bool). `GeoReference` holds `UsesGeoReferencing`
(bool), `Latitude` and `Longitude` (degrees), `GeoReferenceNorthAngle`,
`LocationSource` (`Manual` after Model Info ▸ Geo-location ▸ Set Manual
Location, which sets the first three) and `ModelTranslationX` / `Y`.
Both sets carry over from 2017 files unchanged.

### 16.13 Text, dimensions and fonts

A font `0x5014` (in `0x01fd`): entity base, family `0x5015`, bold
`0x5016`, italic `0x5017`, size in points `0x5018` (u32), sized in model
units `0x5019` (u8) and that height in inches `0x501a` (f64, 10.0 until
set; §10.1). Changing a text's font creates a new font record.

An anchor `0x5208`: kind `0x5209` (0 none, 2 a vertex, 5 a point on an
edge), point or parameter `0x520a` (3 f64; for kind 5 the first is the
edge parameter), and the anchored entity `0x520b > 0x53fc` {entity id
`0x53fd`, instance path `0x53fe` (an id list, §16.2: the placing
instances from the model down to the entity's definition, empty for a
model entity; SketchUp drops a text or dimension anchored inside a
group without it)}; `0x520c` has the same shape and names the second
entity of an anchor on where two edges meet (kind 9, §10.1), empty for
every other kind observed.

A text `0x55f0`:

| tag | meaning |
|---|---|
| `0x07d0` | drawing element; its material is the text colour |
| `0x55f1` | the text |
| `0x55f2` / `0x55f3` | f64: screen position as fractions of the view (screen text) |
| `0x55f4` | anchor `0x5208` (kind 0 for screen text) |
| `0x55f5` | 3 f64: leader offset — model space for a pushpin leader, screen space for a view-based one |
| `0x55f7` | 3 f64: the view direction when the text was placed (**candidate**) |
| `0x55f9` | font id |
| `0x55fa` | arrow: 0 none, 1 slash, 2 dot, 3 closed, 4 open |
| `0x55fc` | u8: leader shown (0 when hidden) |
| `0x55fd` | leader: 0 none (screen text), 1 view-based, 2 pushpin |
| `0x55fe` | u32: 1 when the leader is hidden, else 0 (web-app pairs, and the twin of `text-leader-hidden`, §10.2) |
| `0x55f6`, `0x55f8`, `0x55fb`, `0x55ff` | u8 1, u8 0, u32 1, empty (undecoded) |

A dimension `0x5bcc`:

| tag | meaning |
|---|---|
| `0x59d8` | base: drawing element, text override `0x59d9`, font id `0x59da`, text aligned to the dimension line `0x59db` (0 = aligned to the screen), arrow `0x59dc` (text's values) |
| `0x5bcd` / `0x5bce` | start / end anchor `0x5208` |
| `0x5bcf` / `0x5bd0` | 3 f64: plane normal / x axis |
| `0x5bd2` | f64: offset of the dimension line, inches |
| `0x5bd4` | u32 text position: 0 above, 1 centred, 3 outside (2 not observed) |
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
leader text colour `0x57ec`, screen text colour `0x57ed`; `0x57e8` (1),
`0x57e9` (0), `0x57ea` (2) and `0x57eb` (1) are undecoded. Defaults for
new dimensions `0x5fb4` (`0x01ff`): font `0x5fb5`, aligned to the line
`0x5fb6`, arrow `0x5fbb`, colour `0x5fc4`, text position `0x5fc6`;
`0x5fb7`–`0x5fba`, `0x5fbc`, `0x5fbe`–`0x5fc3` and `0x5fc5` are undecoded; `0x5fbd` marks dimensions not anchored to vertices (§10.11). The
2017 layout of both is §10.11.

Evidence: web-app pairs creating a screen text, a leader text on an
edge and a dimension, then changing each font, style, arrow, leader and
alignment control with "update all" (the web app also rewrites the
defaults with every dimension); SketchUp Make 2017 Model Info ▸ Text and
Dimensions pairs for the default arrows, colours, alignment and text
position, converted by the web app.

### 16.14 Styles, line styles and watermarks

Styles `0x6978` (`0x0206`): `0x6979` lists style records `0x6b6c`
{entity base, GUID `0x6b6d`, description `0x6b6e`, name `0x6b6f`, the
ids of the style's watermark records `0x6b70` (`box`: its one `0x2ee0`
record's id)}; `0x697a` is the active style id, `0x697b` a
style record for the active style's current settings (`<name>_1`),
and `0x697c` a u8. That u8 is 0 in every file, including the
conversions of 2017 files whose unsaved-changes flag is set. Reading
it as that flag (§10.8) is a **candidate**. Each style's settings are
its `styles/<name>/style.xml` (§16.10). A sketchy-edge style's strokes
are item 1013 there, a type-13 variant `<nprEdge dropoutLength
fadeFactor width useHalo haloLength numProtos>` with its `<lengths>`
and `<images>` (`<image id path file_name>`, `./Stroke_<variant>_<length>.png`),
whose files sit beside the document (§10.8; `style-sketchy`).

Line styles (`0x0208 > 0x4074 > 0x4075`) `0x4076` ×N: entity base, name
`0x4077`, dash pattern `0x4078` (text: comma-separated lengths,
negative for gaps), `0x407a` / `0x4079` (f64 1.0), colour `0x407b`,
`0x407c` (u8 0). The same twelve stock patterns appear in every file.

A watermark (`0x0203 > 0x2cec > 0x2ced`) `0x2ee0`: entity base, then
fields matching by value the attributes of the style document's
`<screenimage>`: `0x2ee1` source file name, `0x2ee2` found flag,
`0x2ee3` file time, `0x2ee4` name, `0x2ee5` position (u32), `0x2ee6 >
0x2328` image {type `0x2329`, path `0x232a`}, `0x2ee7` tiled, `0x2ee8`
stretched, `0x2ee9` keep aspect ratio, `0x2eee` fitting type, `0x2eef`
stretch type, `0x2eea` background, `0x2eeb` scale (f64), `0x2eec`
intensity-as-alpha, `0x2eed` alpha scale (f64). `0x2cee` is a u32 (0).
The 2017 watermark pairs pin each field. Their meanings, the fitting
and stretch types the conversion derives, and the 3×3 position grid
are given in §10.8. The found flag is 0 in every file. The web app adds
its own "SketchUp" watermark (`/Resources/my_sketchup_watermark.png`,
stretched, scale 0.1845) to every file it saves, so a converted file
carries one watermark more than its 2017 original.

### 16.15 Scenes

`0x6d60` (`0x0207`): `0x6d61` lists scenes `0x7148`; `0x6d62` is the
selected scene's id. A scene `0x7148`:

| tag | meaning |
|---|---|
| `0x6f54` | base: entity base, name `0x6f55`, description `0x6f56` |
| `0x7149` | u32 properties saved: 1 camera, 2 style and fog, 4 shadows, 8 axes, 16 hidden geometry (the 2017 property), 32 visible layers, 64 active section planes, 128 hidden geometry, 256 hidden objects; bits 512–2048 have no control. Converting a 2017 scene sets 128 and 256 to its bit 16 and always sets 512; other bits carry over (`0x7F` → `0x3FF`, `0x0FFF` → `0x0FFF`, `0x0FEF` → `0x0E6F`, `0x0FDF` → `0x0FDF`) |
| `0x714a` | camera `0x34bc` (§16.9) |
| `0x714b` | id list, present while the hidden-geometry bits are set (the hidden entities, **candidate**) |
| `0x714c` | style id |
| `0x714d` | rendering options `0x733c` (§16.10) |
| `0x714e` | shadow info `0x6590` (§16.11) |
| `0x714f` | axes `0x4650` (§16.3) |
| `0x7150` | hidden layer id list, present while bit 32 is set (1, 3, 3 and 4 layers in a third-party bathroom model's scenes, as its 2017 original) |
| `0x7159` | id list, present while bit 32 is set; empty in every observed file |
| `0x7151` | id list: active section planes |
| `0x7152` | u8: included in animation |
| `0x7153` | display name: the name, or `(name)` when excluded from animation |
| `0x7154` / `0x7155` | f64 −1 (**candidate**: per-scene transition time and delay, −1 = model default) |
| `0x7156` | the id of the scene's matched photo `0x2904` |
| `0x7157` | u8: 1 when the scene has a thumbnail (`0x7158` present) |
| `0x7158` | `0x2134`: thumbnail archive path |
| `0x715b` | `0x7b0f`–`0x7b16`: u8, u8, u32, f32 1.0, f32 1.0, u8, u32, u32 (undecoded) |
| `0x715c` | empty (undecoded) |

The record holds `0x714a` only while bit 1 is set, `0x714c` and
`0x714d` only while bit 2 is set, `0x714e` only while bit 4 is set,
`0x714f` only while bit 8 is set, and `0x7151` only while bit 64 is
set. The 2017 record works the same way (§10.10).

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

### 16.16 Known unknowns

- The 13 header bytes after the version string: `VFF`, u16 8, u16 1,
  u16 17 in every observed file, then a u32 that differs per file and is
  not the CRC-32, CRC-32C, Adler-32, FNV, Murmur3 or xxHash32 of the
  archive, of any entry, of the central directory, of the GUID or of the
  header; SketchUp opens a file with it replaced (`docs/WRITING.md`).
- Top level: the constant sections listed in §16.3; the model-axes
  reading of `0x01fc` (never moved); which photo `0x0202` names when a
  file holds more than one.
- Containers: the meaning of `0x139f`'s bits 1 and 2; `0x139e`; what a
  relationship means; whether a placed container whose entities give no
  extent (only section planes or screen texts) keeps bit 0 and bounds —
  no file holds one, and the writer sets the bit and writes no bounds.
  Definitions: `0x1582`.
- Camera fields marked undecoded in §16.9.
- Rendering options marked undecoded in §16.10, and the candidates
  `0x7342` and `0x7378` (X-ray opacity cannot be changed in SketchUp
  Make 2017).
- Texts: `0x55f6`, `0x55f8`, `0x55fb`, `0x55ff`, the `0x55f7` reading.
  Dimensions: `0x5bd3`, text position 2. Text defaults `0x57e8`–`0x57eb`; dimension defaults
  `0x5fb7`–`0x5fba`, `0x5fbc`, `0x5fbe`–`0x5fc3`, `0x5fc5`.
- Matched photos: `0x2906`, `0x2909`–`0x290b`, which point is which.
- Guide points: `0x426f`, 1 on every point the Tape Measure made (the
  2017 u8 of §10.3).
- Scenes: property bits 16 and 512, `0x7154`/`0x7155`,
  `0x715b`, `0x715c`.
- Layers `0x3c90` and the layer-folder root (paid-only features).
- `UnitsOptions` `LengthFormat` 2 (engineering) is not offered by the web
  app and does not survive conversion (§16.12), so whether a 2026
  file can hold it is unknown.
- Releases 2018–2025: unobserved. `detect_container` accepts any file
  whose string records are followed by a ZIP archive, so the reader
  applies §16 to them; untested.

## Appendix A. Class catalogue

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
`crates/openskp/tests/class_tiers.rs`.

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
| CDimensionRadial | 2 | entity lists | Full | object | a curve's radius or diameter, by one of its edges (§10.12) |
| CText | 9 | entity lists | Full | object | both variants; exact layout (§10.2) |
| CSectionPlane | 2 | entity lists | Full | object | plane equation in the list's local frame; exact extent (§10.3) |
| CImage | 1 | entity lists | Full | object | instance layout: definition pointer + transform (§10.4) |
| CConstructionLine | 1 | entity lists | Full | object | guides (§10.3) |
| CConstructionPoint | 0 | entity lists | Full | object | typed-dimension proven (§10.3) |
| CConstructionGeometry | 0 | (base class) | Resync | inline | never observed standalone |
| CPolyline3d | 0 | entity lists | Full | object | a chain of points; the Line tool's polylines are plain edges (§10.13) |
| CFaceTextureCoords | 4 | face attribute containers | Full | object | matrices + pins (§9) |
| CAttribute | 0 | (base class) | Resync | inline | never observed standalone |
| CAttributeNamed | 1 | attribute containers | Full | object | typed key/values (§10.5) |
| CAttributeContainer | 0 | entity preambles, document | Full | object | children until null (§10.5) |
| CComponentDefinition | 10 | the model's definition list | Full | object | an entity container + provenance, behaviour, kind, thumbnail (§7.1) |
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


## Appendix C. Version maps, 3 to 2017

The schema number each release's `CVersionMap` lists per class (§14.2
R8, §14.4). `-` means the class is not listed. Generated from the code of
record (`crates/openskp/src/release.rs`) by a throwaway script; each
release's column is what the committed `corpus/<release>/box.skp`
lists. Classes with one schema number in all eleven releases are not
repeated.

|class|3|4|5|6|7|8|2013|2014|2015|2016|2017|
|---|---|---|---|---|---|---|---|---|---|---|---|
|CArcCurve|1|1|1|1|1|1|2|2|3|3|3|
|CAttribute|-|0|0|0|0|0|0|0|0|0|0|
|CAttributeContainer|-|0|0|0|0|0|0|0|0|0|0|
|CAttributeNamed|-|0|0|0|1|1|1|1|1|1|1|
|CBackgroundImage|-|-|-|1|9|10|10|10|10|10|10|
|CCamera|-|4|4|5|5|5|5|5|5|5|5|
|CComponentBehavior|3|4|4|4|5|5|5|5|5|5|5|
|CComponentInstance|3|3|4|4|4|4|4|5|5|5|5|
|CConstructionLine|0|1|1|1|1|1|1|1|1|1|1|
|CCurve|3|4|4|4|4|4|4|4|4|4|4|
|CDib|2|2|2|3|3|3|3|3|3|3|3|
|CDimension|0|0|0|1|1|1|1|1|1|1|1|
|CDimensionLinear|4|4|4|6|6|6|6|6|6|6|6|
|CDrawingElement|8|8|9|9|9|9|9|9|9|9|9|
|CEntity|2|3|3|3|3|3|3|3|3|3|5|
|CFaceTextureCoords|-|4|4|4|4|4|4|4|4|4|4|
|CLayer|1|2|2|2|2|2|2|2|2|2|2|
|CPageList|-|1|1|1|1|1|1|1|1|1|1|
|CRenderingOptions|22|25|28|32|35|36|36|36|36|36|36|
|CSchemaFile|-|-|-|-|-|-|-|1|1|1|1|
|CSchemaFilterFile|-|-|-|-|-|-|-|0|0|0|0|
|CSchemaZipFile|-|-|-|-|-|-|-|1|1|1|1|
|CSkFont|0|0|0|1|1|1|1|1|1|1|1|
|CSketchUpModel|10|12|12|18|22|22|22|24|24|25|26|
|CSkpStyle|-|-|-|1|1|1|1|1|1|1|1|
|CSkpStyleManager|-|-|-|2|2|2|2|2|2|2|2|
|CTextStyle|4|4|4|5|5|5|5|5|5|5|5|
|CTexture|4|4|4|6|6|6|6|6|6|6|6|
|CThumbnail|0|1|1|1|1|1|1|1|1|1|1|
|CViewPage|6|9|9|11|11|12|12|12|12|12|12|
|CWatermarkManager|-|-|-|2|2|2|2|2|2|2|2|

The other 27 classes keep one schema number in all eleven releases, as listed in Appendix A; the version map of a release is its class list in alphabetical order plus the terminator `End-Of-Version-Map`. Release 3 lists 45 classes, 4 and 5 list 51, 6 to 2013 list 55, 2014 to 2017 list 58.

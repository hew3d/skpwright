meta:
  id: skp
  title: SketchUp model (.skp) — clean-room grammar of the stream container, releases 3 to 8 and 2013 to 2020 (the 2026 container is specified in docs/SKP_FORMAT.md §16)
  file-extension: skp
  endian: le
  encoding: UTF-16LE
doc: |
  A stream-container .skp (releases 3 to 8 and 2013 to 2020) = an
  uncompressed Microsoft MFC `CArchive` serialization stream. The layout
  below is release 2017 (v17.3.116); every other release of the container
  is this grammar with release-dependent fields (the `release` instance and
  the `if: _root.release >= N` conditionals; SKP_FORMAT §14). The 2026
  container (a ZIP archive) is specified in ../docs/SKP_FORMAT.md §16.
  Reverse-engineered clean-room from authored files + their COLLADA
  exports (see ../docs/SKP_FORMAT.md). No Trimble SDK used.

  THE SINGLE-ARCHIVE MODEL (SKP_FORMAT §4s): the entire payload from offset
  0x50 is ONE MFC CArchive with a single shared 1-based store map (classes
  and objects share one running index). The pre-model region (thumbnails,
  cameras, attribute dictionaries, materials + their CDibs) varies per file,
  so the number of pre-model slots is CALIBRATED per file (walk2.rs §4s:
  the definition-list header opens with an object pointer to the default
  layer = CLayer-class slot + 1). The model section then reads:

    <count:u32>  layer list            count × CLayer
    <layer-ptr:u2> <count:u32>         definition list (CComponentDefinition
                                       objects; purged slots = null tags)
    CComponentDefinition ×N            trailing defs, back-to-back class-refs
    <count:u32>  ROOT entity list      the model's own entities
    00×4 u32 00 u32 00 <utf16 …>       the §4l root-record tail

  Escalations seen only at scale (§4t): object/class refs past 0x7FFF slots
  use the MFC big-tag escape (0x7FFF + u32); string records escalate at 255
  chars (see str_rec); the §4h decl field is u2 with 0x7FFF→u4 escalation.

  WHAT THIS SPEC PARSES: the fixed header (string records, model GUID, doc
  id) and the first class-definition record, then exposes the remainder raw.
  The body-record TYPES below formally document every byte layout decoded to
  date — the §4s entity preamble, CVertex/CEdge/CFace/CLoop/CEdgeUse, the
  §4v CFaceTextureCoords projective blocks + pin lists, CCurve,
  CRelationship, CConstructionLine, CLayer, materials/CDib, the 13-f64
  instance transform.

  WHAT KAITAI CANNOT DO HERE: the entity stream is a stateful MFC object
  graph — objects carry an implicit running map index and refer to earlier
  objects by that index (back-references), classes are defined lazily inline
  at first use, and child pointers are either inline objects or back-refs
  depending on serialization history. Sequencing it requires a stateful
  `ReadObject` walker, which is outside Kaitai's declarative model. That
  RELEASES: the grammar below is the 2017 layout. The `release` instance
  of the root gives the release (13 to 20 for `{13.0.1}` … `{20.0.1}`, the
  digit for `{3.0.1}` … `{8.0.1}`); fields that a release before 2017
  lacks are conditional on it (`if: _root.release >= 17`, the persistent
  ids of §5.1 and the second CLayer id of §8.3) or, from 2014, on `>= 14`
  (the instance GUID, R6). SKP_FORMAT §14 lists every release
  difference (R1 to R8). The constant-run deltas (R2), the texture byte
  (R3), the root words (R4) and the classification-schema list (R7: from
  2014 the last object of the file, after the anti-aliased-textures
  byte, absent in 2013) are not modeled here: the structures that hold
  them (the document archive, entity containers, definitions, textured
  materials, the file tail) are not in this grammar, which stops at the
  header and the version map; the Rust grammar (`stream_file.rs`) covers
  them. The rules that give a release 3 to 8 file its own shape
  (SKP_FORMAT §14.4) are modeled only where they change a record this
  grammar holds (`>= 4`, `>= 5`, `>= 6` below; the layer's u16 of
  releases 2019 and 2020, `>= 19`, SKP_FORMAT §14.5). Not modeled: the
  object-less camera of release 3, the texture's in-place image before
  release 6, the curve end pointers of release 3, the display-settings
  block lengths, the zero-run lengths and the option sets' place before
  release 7.

  walk lives in ../crates/skpwright (walk2.rs, the shipped reader) with
  ../tools/contwalk.py as the RE prototype.
seq:
  - id: model_tag
    type: str_rec
    doc: 'always "SketchUp Model"'
  - id: version
    type: str_rec
    doc: 'e.g. "{17.3.116}"'
  - id: model_guid
    size: 16
    doc: per model; kept across re-saves of the same model
  - id: doc_name
    type: str_rec
    doc: usually empty
  - id: doc_id
    type: u4
    doc: per-save id/seed (the only varying field this early)
  - id: first_class
    type: new_class_def
    doc: first MFC class definition; always CVersionMap
  - id: rest
    size-eos: true
    doc: remainder of the MFC CArchive object stream (walk with crates/skpwright)
instances:
  release:
    value: >-
      version.value.substring(1, 2) == "1"
      ? version.value.substring(1, 3).to_i
      : version.value.substring(1, 2).to_i
    doc: |
      The release of a CArchive file by its version string: the number
      after `{` (`{16.0.1}` is 16, `{8.0.1}` is 8). Not meaningful for
      the 2026 container (`{26.x}`, §16), which this grammar does not
      read.
types:
  # ---- framing primitives ----
  str_rec:
    doc: |
      UTF-16LE string record: FF FE FF <len> then len UTF-16LE chars.
      The length ESCALATES (§4t): a u1 below 0xFF; 0xFF = read a u2;
      u2 0xFFFF = read a u4 (observed: >255-char definition names and
      warehouse figure descriptions).
    seq:
      - id: magic
        contents: [0xff, 0xfe, 0xff]
      - id: len8
        type: u1
      - id: len16
        type: u2
        if: len8 == 0xff
      - id: len32
        type: u4
        if: len8 == 0xff and len16 == 0xffff
      - id: value
        type: str
        size: n_chars * 2
    instances:
      n_chars:
        value: 'len8 < 0xff ? len8 : (len16 < 0xffff ? len16 : len32)'
  new_class_def:
    doc: 'MFC new-class tag: FF FF <schema:u2> <name_len:u2> <ascii name>'
    seq:
      - id: magic
        contents: [0xff, 0xff]
      - id: schema
        type: u2
      - id: name_len
        type: u2
      - id: name
        type: str
        size: name_len
        encoding: ASCII
  entity_preamble:
    doc: |
      Every entity body starts with this (§4s, superseding §4i's "00 00
      lead bytes"): a NULLABLE MFC OBJECT POINTER (the entity's attribute
      container — 00 00 null tag for plain entities; textured faces carry
      an inline CAttributeContainer here holding the CFaceTextureCoords),
      then the pid presence mask + the stored pid bytes. Mask bit k set =
      pid byte k stored (low-to-high); clear bits are zero and omitted.
      THIS TYPE COVERS THE NULL-POINTER CASE ONLY — a non-null pointer is
      an inline object or back-ref the stateful walker must read first.
    seq:
      - id: attr_ptr_null
        contents: [0x00, 0x00]
        if: _root.release >= 4
        doc: absent in release 3 (no attribute classes; SKP_FORMAT §14.4 `has_attributes`)
      - id: pid_mask
        type: u1
        if: _root.release >= 17
        doc: absent before 2017 (SKP_FORMAT §14 R1)
      - id: pid_bytes
        if: _root.release >= 17
        size: >
          (pid_mask & 1) + ((pid_mask >> 1) & 1)
          + ((pid_mask >> 2) & 1) + ((pid_mask >> 3) & 1)
  drawing_element_base:
    doc: |
      The 10-byte CDrawingElement base after the preamble (§4q). The
      matref is a GLOBAL archive slot on the §4s continuous map; on
      INSTANCES (CGroup/CComponentInstance) it is a material painted on
      the instance, inherited by default-material faces below it (§4v
      addendum).
    seq:
      - id: material_ref
        type: u2
        doc: front material slot, 0 = none
      - id: hidden
        type: u1
        doc: per-entity hidden flag (§4q)
      - id: unknown1
        size: 2
      - id: soft
        type: u1
        doc: CEdge soft flag (edges only)
      - id: smooth
        type: u1
        doc: CEdge smooth flag (edges only)
      - id: unknown2
        size: 1
        if: _root.release >= 5
        doc: the locked flag (§5.2); absent before release 5 (§14.4 `drawbase_has_locked`)
      - id: layer_ref
        type: u2
        doc: layer slot, 0 = default layer
  # ---- value types ----
  vec3_inches:
    doc: 3 f64 in inches (1 m = 39.37007874015748 in)
    seq:
      - id: x
        type: f8
      - id: y
        type: f8
      - id: z
        type: f8
  rgba:
    doc: material color, one byte each, direct order (NOT BGRA)
    seq:
      - id: r
        type: u1
      - id: g
        type: u1
      - id: b
        type: u1
      - id: a
        type: u1
  transform:
    doc: |
      Instance transform = 13 f64: 3x3 rotation/scale ROW-major, then
      translation (inches), then homogeneous w (=1.0). Column-vector
      convention p' = M·p; reproduces the COLLADA 4x4 as
      M[r][c] = rot[r*3+c], T = translation. Scale and mirroring
      (negative determinant) live in the 3x3 (§4t Tier C2).
    seq:
      - id: rot
        type: f8
        repeat: expr
        repeat-expr: 9
      - id: translation
        type: vec3_inches
      - id: w
        type: f8
  # ---- entity bodies (each follows a class tag + entity_preamble) ----
  cvertex_body:
    doc: CVertex schema 0 — final.
    seq:
      - id: pos
        type: vec3_inches
  cedge_body:
    doc: |
      CEdge schema 2 — base, then THREE MFC object pointers the stateful
      walker reads: endpoint v0, endpoint v1 (inline CVertex or back-ref),
      and the associated curve (CCurve/CArcCurve; null for a straight
      edge — the member-edge association direction for curves, §4t).
    seq:
      - id: base
        type: drawing_element_base
  cface_body:
    doc: |
      CFace schema 3 — base (front material in `material_ref`), plane
      (unit normal A,B,C + offset D), loop_count, then loop_count MFC
      loop pointers, then a trailing u2 BACK material slot. A textured
      face's preamble attr pointer holds its CFaceTextureCoords.
    seq:
      - id: base
        type: drawing_element_base
      - id: plane
        type: f8
        repeat: expr
        repeat-expr: 4
      - id: loop_count
        type: u4
  cloop_body:
    doc: |
      CLoop schema 1 = 5-byte base then a null-terminated list of CEdgeUse
      pointers (ends at wNullTag 0x0000).
    seq:
      - id: base
        size: 5
  cedgeuse_body:
    doc: |
      CEdgeUse schema 1 (after a 3-byte pid-less preamble) = edge pointer
      (back-ref u2) + direction u1 (loop traversal sense) + parent
      pointer (the owning CLoop — every edge-use is a loop-alignment
      oracle, §4t).
    seq:
      - id: edge_ref
        type: u2
      - id: direction
        type: u1
      - id: parent_ref
        type: u2
  cftc_pin:
    doc: |
      One §4u texture pin: the texture-space anchor (inches) and the
      face-local point it is pinned to (inches, §4v frame). The side's
      projective matrix reproduces every pin exactly:
      [anchor_u, anchor_v, 1] · K = face (homogeneous).
    seq:
      - id: anchor_u
        type: f8
      - id: anchor_v
        type: f8
      - id: face_x
        type: f8
      - id: face_y
        type: f8
  cftc_body:
    doc: |
      CFaceTextureCoords schema 4 — SOLVED (§4u layout, §4v semantics).
      After the entity preamble: u4, then TWO 12-f64 side blocks. Each
      block = a row-major 3×3 PROJECTIVE matrix mapping texture space
      (inches) to the face-local frame ([t_u, t_v, 1] · K, row-vector) +
      3 trailing f64s (zero on user faces, TBD). Then the front and back
      pin lists and two flag u4s ((1,0) affine-era / (0,1) pin-era
      observed, TBD).

      Face-local frame (§4v, shared by both sides, from the FRONT plane
      normal n): if |n_z| == 1 then v = +Y, else v = normalize(Z − (Z·n)n);
      u = v × n; local(P) = (P·u, P·v) inches. Per-vertex UV =
      [x_l, y_l, 1] · K⁻¹ → (t/w) / material applied size. No FTC =
      identity placement.
    seq:
      - id: unknown
        type: u4
        doc: 0 in every instance
      - id: front_matrix
        type: f8
        repeat: expr
        repeat-expr: 9
      - id: front_extra
        type: f8
        repeat: expr
        repeat-expr: 3
      - id: back_matrix
        type: f8
        repeat: expr
        repeat-expr: 9
      - id: back_extra
        type: f8
        repeat: expr
        repeat-expr: 3
      - id: front_pin_count
        type: u4
      - id: front_pins
        type: cftc_pin
        repeat: expr
        repeat-expr: front_pin_count
      - id: back_pin_count
        type: u4
      - id: back_pins
        type: cftc_pin
        repeat: expr
        repeat-expr: back_pin_count
      - id: flags
        type: u4
        repeat: expr
        repeat-expr: 2
  ccurve_body:
    doc: |
      CCurve schema 4 (§4t) — welded/freehand curve: u1 flag + u4
      member-edge count. NO owned children: member edges are ordinary
      list/loop elements whose curve pointers back-ref this record.
    seq:
      - id: flag
        type: u1
      - id: member_count
        type: u4
  crelationship_body:
    doc: 'CRelationship schema 0 (§4t, definition tails): a single u4.'
    seq:
      - id: value
        type: u4
  cconstructionline_body:
    doc: |
      CConstructionLine schema 1 (§4w, guide.skp): after preamble +
      drawing_element_base — anchor point, unit direction, and the two
      line-parameter bounds (±1e30 exactly = infinite guide), + 4B tail
      (zeros observed; pinned where the next record follows directly).
    seq:
      - id: point
        type: vec3_inches
      - id: direction
        type: vec3_inches
      - id: bound_lo
        type: f8
        if: _root.release >= 4
        doc: bounds and tail are absent in release 3 (SKP_FORMAT §14.4 `guide_has_tail`)
      - id: bound_hi
        type: f8
        if: _root.release >= 4
      - id: tail
        size: 4
        if: _root.release >= 4
  cconstructionpoint_body:
    doc: |
      CConstructionPoint schema 0 (§4l): position + reference point + u1
      (pinned by a following new-class record, feature-pack.skp).
    seq:
      - id: position
        type: vec3_inches
      - id: reference
        type: vec3_inches
      - id: tail
        type: u1
  clayer_body:
    doc: |
      CLayer schema 2 (SKP_FORMAT §8.3): after the preamble — display name,
      hidden flag, internal "Layer_<name>" string, then the solid-material
      body of the layer color (§8.1) and a trailing u4.
    seq:
      - id: name
        type: str_rec
      - id: hidden
        type: u1
        doc: 0 or 1
      - id: zero
        type: u2
        if: _root.release >= 4
        doc: 0 in every observed layer; absent in release 3 (§14.4 `layer_has_words`)
      - id: pid_mask
        type: u1
        if: _root.release >= 17
        doc: |
          the second §5.1 presence mask (0 on authored files); absent
          before 2017 (SKP_FORMAT §14 R1)
      - id: pid_bytes
        if: _root.release >= 17
        size: >
          (pid_mask & 1) + ((pid_mask >> 1) & 1)
          + ((pid_mask >> 2) & 1) + ((pid_mask >> 3) & 1)
      - id: internal_name
        type: str_rec
      - id: w16
        type: u2
        doc: 00 01 in every observed layer
      - id: color
        type: rgba
      - id: s2
        type: str_rec
        doc: empty in every observed layer
      - id: material_type
        type: u4
        doc: 0 (solid)
      - id: colorize_type
        type: u4
      - id: opacity
        type: f8
        doc: color transparency, one minus the opacity (0.5 or 0.0 observed)
      - id: use_opacity
        type: u1
      - id: tail
        type: u4
        doc: 0 in every observed layer (the 2026 0x3c90)
      - id: style
        type: u2
        if: _root.release >= 19
        doc: |
          releases 2019 and 2020 only: the layer's line style, an object
          pointer (a CCustomLineStyle), null when the layer names none;
          read here as the null case (SKP_FORMAT §14.5)
  ccamera_body:
    doc: |
      CCamera schema 5 (SKP_FORMAT §10.6): NO preamble — 137-byte body,
      u2 (1), description string, 33-byte tail.
    seq:
      - id: eye
        type: vec3_inches
      - id: target
        type: vec3_inches
      - id: up
        type: vec3_inches
      - id: f72
        type: f8
        doc: 1.0 in every observed camera
      - id: f80
        type: f8
        doc: 1000.0 in every observed camera
      - id: perspective
        type: u1
      - id: fov_deg
        type: f8
      - id: parallel_height
        type: f8
      - id: reserved
        size: 32
      - id: w
        type: u2
      - id: description
        type: str_rec
      - id: tail_f0
        type: f8
      - id: two_point
        type: u1
        if: _root.release >= 6
        doc: the 25 bytes from here are absent before release 6 (SKP_FORMAT §14.4 `camera_tail_len`)
      - id: tail_f9
        type: f8
        if: _root.release >= 6
      - id: tail_f17
        type: f8
        if: _root.release >= 6
      - id: tail_f25
        type: f8
        if: _root.release >= 6
  cdib:
    doc: |
      Embedded raster (schema 3) = u4 format (1=JPEG, 4=PNG) + u4 length +
      raw image bytes. Used for thumbnails and material textures.
    seq:
      - id: format
        type: u4
        doc: 1=JPEG, 4=PNG
      - id: length
        type: u4
      - id: image
        size: length
  material_solid:
    doc: solid CMaterial (SKP_FORMAT §8.1)
    seq:
      - id: name
        type: str_rec
      - id: no_texture
        type: u2
        doc: 0
      - id: color
        type: rgba
      - id: texture_path
        type: str_rec
        doc: empty in every observed file
      - id: material_type
        type: u4
        doc: 0 (solid)
      - id: colorize_type
        type: u4
      - id: opacity
        type: f8
        doc: transparency, one minus the opacity; applies only when use_opacity is set
      - id: use_opacity
        type: u1
  material_textured:
    doc: |
      Textured CMaterial (SKP_FORMAT §8.1), inline-image form: name +
      has-texture u4(1) + the CDib class tag + inline CDib. A JPEG
      (format 1) payload is followed by its u4 quality; a PNG (format 4)
      payload is not.

      SHARED-image form (§4s addendum 2): has-texture u4(1) + a u2
      OBJECT BACK-REF to an earlier material's CDib, then the same fields
      from applied_width_in on (house.skp's "[Wood Floor Light]1").
    seq:
      - id: name
        type: str_rec
      - id: has_texture
        type: u4
      - id: dib_class_tag
        type: u2
        doc: class-ref to the CDib class slot
      - id: dib
        type: cdib
      - id: jpeg_quality
        type: u4
        if: dib.format == 1 and _root.release >= 6
        doc: the 2026 0x32cd; absent before release 6 (SKP_FORMAT §14.4 `dib_has_quality`)
      - id: applied_width_in
        type: f8
      - id: applied_height_in
        type: f8
      - id: filename
        type: str_rec
      - id: texture_avg_color
        type: rgba
        doc: the texture's average color (the tint of a colorized texture)
      - id: sep
        type: u1
      - id: color
        type: rgba
        doc: the material color (the tint of a colorized texture)
      - id: s2
        type: str_rec
        doc: empty in every observed file
      - id: material_type
        type: u4
        doc: 1 (textured)
      - id: colorize_type
        type: u4
      - id: opacity
        type: f8
      - id: use_opacity
        type: u1
  component_instance_body:
    doc: |
      CComponentInstance schema 5 / CGroup schema 1 — IDENTICAL layouts
      (§4s: a group is an instance of an anonymous definition). After
      preamble + drawing_element_base (whose material_ref is the
      INSTANCE-painted, inheritable material): an MFC OBJECT POINTER to
      the definition (byte-identical to a u2 back-ref below 0x8000 slots;
      big maps escalate 7F FF + u4, and an instance whose definition is
      not yet serialized INLINES it here — §4t), the 13-f64 transform,
      the instance name string, and a 16-byte GUID.
    seq:
      - id: base
        type: drawing_element_base
      - id: def_ref
        type: u2
        doc: the definition's GLOBAL map slot (small-map case)
      - id: xform
        type: transform
      - id: name
        type: str_rec
        if: _root.release >= 5
        doc: absent before release 5 (SKP_FORMAT §14.4 `instance_has_name`)
      - id: guid
        size: 16
        if: _root.release >= 14
        doc: the 2017 save's instance GUID; absent in 2013 and before, where the next record follows the name (SKP_FORMAT §14 R6)
  component_definition:
    doc: |
      CComponentDefinition schema 10 (§4s/§4t) — the stateful shape:
      preamble (attr pointer may be non-null: GSU/GeoReference dicts) +
      22B base + u4 layer-count + that many layer objects (each def
      carries its own Layer0 copy) + the §4h prelude
      <decl:u2, 0x7FFF→u4 escalated> <u4 0> <count:u4> (decl−1 = the
      declared GLOBAL slot; the READ-side slot is what def-refs carry —
      purged def-list slots shift the writer's numbering) + count
      entities + tail: u4 relationship-count + CRelationship objects +
      u2 + GUID(16) + name + description + string + u4 UNIX timestamp +
      42–47B mid-tail (not pinned) + CThumbnail object (camera +
      nullable CDib preview).
    seq:
      - id: opaque
        size: 0
        doc: fully stateful — documented above, decoded in crates/skpwright
  cversionmap_entry:
    doc: |
      CVersionMap body = a list of these (class name + schema) terminated
      by the sentinel entry name "End-Of-Version-Map". Enumerates every
      class in the file (58 in the 2017 corpus).
    seq:
      - id: class_name
        type: str_rec
      - id: schema
        type: u4

//! Fields of a stream file that do not hold what the writer writes there
//! ([`crate::constants::STREAM`]). The collector gathers them object by
//! object while the file is read ([`Found::object`]), by the slot of the
//! object; once the model is built they are given their owners and kept, or
//! reported as lost ([`settle`]).
//!
//! An object's fields are reported at the object's offset, a field of the
//! file or of a display settings block at its own.

#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]

use std::collections::{HashMap, HashSet};

use crate::budget::Budget;
use crate::carried::constants::{ConstKey, ConstOwner, Reader, TableId, STROKES};
use crate::carried::Site;
use crate::constants::{self, stream_literal, EntityKind, Handling, OwnerKind, StreamField as F};
use crate::release::Release;
use crate::stream_ar::S16;
use crate::stream_file::{Body, Dib, Drawbase, File17, Ptr, StyleVal, ITEM_WATERMARKS};
use crate::{Owner, RawModel};

/// A field that holds another value than the one written.
pub(crate) struct Odd {
    field: F,
    /// The slot of the object that holds it; 0 for the file.
    slot: u32,
    /// Its place among those of its kind there: 1 for the anchor of a
    /// dimension's end.
    place: u32,
    at: usize,
    value: Vec<u8>,
    /// Part of the field is a reference or a string the row does not hold.
    lost: bool,
}

/// What a collector gathers.
pub(crate) struct Found {
    release: Release,
    /// What an edge, a face and a texture placement hold: the objects a file
    /// has most of.
    locked: u8,
    soft: u8,
    smooth: u8,
    ftc_zero: u32,
    odd: Vec<Odd>,
    /// The slot of each arc, its offset and the number of members it states.
    arcs: Vec<(u32, usize, u32)>,
    /// The first byte of each loop read since the last face, which holds
    /// them all.
    loops: Vec<u8>,
    /// The slot and offset of each face that does not hold one loop with the
    /// byte 1, and that byte of its loops.
    rings: Vec<(u32, usize, Vec<u8>)>,
    /// The slot and offset of each textured material, and its `Texture17.c`.
    textures: Vec<(u32, usize, u8)>,
    /// Of each scene that saves its axes: its slot and offset, whether it
    /// saves its display settings, and the visibility it holds.
    axes: Vec<(u32, usize, bool, u8)>,
    /// The slot and offset of each line style.
    line_styles: Vec<(u32, usize)>,
    /// The slot and offset of each watermark, and its background byte.
    watermarks: Vec<(u32, usize, u8)>,
    /// Where the file holds its own fields.
    places: Vec<(F, usize)>,
    /// The slot and offset of each space whose drawing base names a
    /// material, and that material's slot.
    space_materials: Vec<(u32, usize, Option<u32>)>,
}

/// The bytes of a drawing base the table names: hidden, casts, receives,
/// soft, smooth, locked.
fn base_bytes(d: &Drawbase) -> [u8; 6] {
    [
        d.hidden,
        d.casts_shadows,
        d.receives_shadows,
        d.soft,
        d.smooth,
        d.locked,
    ]
}

/// The three bytes of `Space.groups` before its string and the count after
/// its list.
fn group_bytes(g: &([u8; 3], S16, Vec<Ptr>, [u8; 6])) -> [u8; 7] {
    let mut out = [0; 7];
    out[..3].copy_from_slice(&g.0);
    out[3..].copy_from_slice(&g.3[..4]);
    out
}

/// Whether `text` is all of `held`, which may not be valid UTF-16.
fn is_whole(held: &S16, text: &str) -> bool {
    held.0.iter().copied().eq(text.encode_utf16())
}

impl Found {
    pub(crate) fn new(release: Release) -> Found {
        let byte = |f| stream_literal(f, release).map_or(0, |b| b.first().copied().unwrap_or(0));
        Found {
            release,
            locked: byte(F::DrawbaseLocked),
            soft: byte(F::DrawbaseSoft),
            smooth: byte(F::DrawbaseSmooth),
            ftc_zero: u32::from_le_bytes(constants::stream_bytes(F::FtcZero, release)),
            odd: Vec::new(),
            arcs: Vec::new(),
            loops: Vec::new(),
            rings: Vec::new(),
            textures: Vec::new(),
            axes: Vec::new(),
            line_styles: Vec::new(),
            watermarks: Vec::new(),
            places: Vec::new(),
            space_materials: Vec::new(),
        }
    }

    /// The file's own field `field` begins at `at`.
    pub(crate) fn place(&mut self, field: F, at: usize) {
        self.places.push((field, at));
    }

    /// Take the bytes of `field` where they are not the literal; `held` may
    /// be longer than what the release stores.
    fn bytes(&mut self, field: F, (slot, at): (u32, usize), place: u32, held: &[u8]) {
        let Some(literal) = stream_literal(field, self.release) else {
            return;
        };
        let value = held.get(..literal.len()).unwrap_or(held);
        if value != literal {
            self.push(field, (slot, at), place, value, false);
        }
    }

    /// Take the word before an object's second id where it is neither the
    /// literal nor a back-reference to the attribute container the object's
    /// own preamble names (§16.8).
    fn second_pointer(&mut self, field: F, o: (u32, usize), held: u16, own: &Ptr) {
        if own.id() != Some(u32::from(held)) {
            self.bytes(field, o, 0, &held.to_le_bytes());
        }
    }

    /// Take the string of `field` where it is not the literal. One that is
    /// not valid UTF-16 cannot be written back.
    fn text(&mut self, field: F, place: (u32, usize), held: &S16) {
        let same = |l: &[u8]| held.0.iter().copied().eq(l.iter().map(|&b| u16::from(b)));
        if stream_literal(field, self.release).is_some_and(|l| !same(l)) {
            let text = held.text();
            let lost = !is_whole(held, &text);
            self.push(field, place, 0, text.as_bytes(), lost);
        }
    }

    fn push(&mut self, field: F, (slot, at): (u32, usize), place: u32, value: &[u8], lost: bool) {
        self.odd.push(Odd {
            field,
            slot,
            place,
            at,
            value: value.to_vec(),
            lost,
        });
    }

    /// Take what differs in `body`, the object at slot `id` and offset `at`.
    pub(crate) fn object(&mut self, body: &Body, id: u32, at: usize) {
        let plain =
            |d: &Drawbase| (d.soft, d.smooth, d.locked) == (self.soft, self.smooth, self.locked);
        match body {
            Body::Vertex(_) | Body::EdgeUse(_) => {}
            Body::Loop(l) => self.loops.push(l.c[0]),
            Body::Edge(e) if e.drawbase.locked == self.locked => {}
            Body::Face(f) if plain(&f.drawbase) && matches!(self.loops[..], [1]) => {
                self.loops.clear();
            }
            Body::Ftc(f) if f.zero == self.ftc_zero => {}
            _ => self.compare(body, (id, at)),
        }
    }

    fn drawbase(&mut self, d: &Drawbase, o: (u32, usize)) {
        self.bytes(F::DrawbaseSoft, o, 0, &[d.soft]);
        self.bytes(F::DrawbaseSmooth, o, 0, &[d.smooth]);
        self.bytes(F::DrawbaseLocked, o, 0, &[d.locked]);
    }

    fn compare(&mut self, body: &Body, o: (u32, usize)) {
        let word = u32::to_le_bytes;
        match body {
            Body::Edge(e) => self.bytes(F::DrawbaseLocked, o, 0, &[e.drawbase.locked]),
            Body::Face(f) => {
                self.drawbase(&f.drawbase, o);
                let loops = std::mem::take(&mut self.loops);
                if loops != [1] {
                    self.rings.push((o.0, o.1, loops));
                }
            }
            // The lock of an instance and an image is a setting.
            Body::Instance(i) => {
                self.bytes(F::DrawbaseSoft, o, 0, &[i.drawbase.soft]);
                self.bytes(F::DrawbaseSmooth, o, 0, &[i.drawbase.smooth]);
            }
            Body::Ftc(f) => self.bytes(F::FtcZero, o, 0, &word(f.zero)),
            Body::Curve(c) => self.bytes(F::CurveB, o, 0, &[c.b]),
            Body::ArcCurve(c) => {
                self.bytes(F::ArcCurveHead0, o, 0, &c.head[..1]);
                let members = u32::from_le_bytes([c.head[1], c.head[2], c.head[3], c.head[4]]);
                self.arcs.push((o.0, o.1, members));
            }
            Body::Polyline(p) => self.drawbase(&p.drawbase, o),
            Body::SectionPlane(s) => self.drawbase(&s.drawbase, o),
            Body::GuidePoint(g) => self.drawbase(&g.drawbase, o),
            Body::GuideLine(g) => self.drawbase(&g.drawbase, o),
            Body::RadialDimension(d) => self.drawbase(&d.drawbase, o),
            Body::Dimension(d) => {
                self.drawbase(&d.drawbase, o);
                self.bytes(F::AnchorFour, o, 0, &word(d.start.four));
                self.bytes(F::AnchorFour, o, 1, &word(d.end.four));
            }
            Body::Text(t) => {
                self.drawbase(&t.drawbase, o);
                self.bytes(F::AnchorFour, o, 0, &word(t.anchor.four));
                self.bytes(F::TextOne, o, 0, &word(t.one));
                self.bytes(F::TextA, o, 0, &[t.a]);
                self.bytes(F::TextB, o, 0, &[t.b]);
                let tail = [t.tail[0], t.tail[2], t.tail[3], t.tail[4]];
                self.bytes(F::TextTail, o, 0, &tail);
                if t.tail[1] != u8::from(t.leader_shown == 0) {
                    self.push(F::TextTailHidden, o, 0, &t.tail[1..2], false);
                }
            }
            Body::AttrNamed(a) => self.bytes(F::AttrNamedFour, o, 0, &a.four),
            Body::Dib(d) => {
                self.subtype(d, o);
                if d.subtype == 1 {
                    self.bytes(F::DibQuality, o, 0, &word(d.quality));
                }
            }
            Body::Camera(c) => {
                self.bytes(F::CameraOne, o, 0, &c.one.to_le_bytes());
                self.bytes(F::CameraBody, o, 0, &c.body[105..129]);
            }
            Body::Material(m) => {
                self.text(F::MaterialEmpty, o, &m.empty);
                match &m.texture {
                    None => self.bytes(F::MaterialSolidB, o, 0, &[m.solid_b]),
                    Some(t) => {
                        // One that holds its image in place has no such byte.
                        match &t.embedded {
                            None => self.bytes(F::TextureB, o, 0, &[t.b]),
                            Some(d) => self.subtype(d, o),
                        }
                        self.textures.push((o.0, o.1, t.c));
                        if t.attrs != Ptr::Null {
                            self.push(F::TextureAttrs, o, 0, &[], true);
                        }
                    }
                }
            }
            Body::Layer(l) => {
                self.second_pointer(F::LayerZero, o, l.zero, &l.pre.attrs);
                self.bytes(F::LayerTwo, o, 0, &l.two);
                self.text(F::LayerEmpty, o, &l.empty);
                self.bytes(F::LayerKind, o, 0, &word(l.kind));
                self.bytes(F::LayerColorize, o, 0, &word(l.colorize));
                if l.internal != crate::stream_defaults::layer_internal(&l.name) {
                    let held = l.internal.text();
                    let lost = !is_whole(&l.internal, &held);
                    self.push(F::LayerInternal, o, 0, held.as_bytes(), lost);
                }
            }
            Body::LineStyle(l) => {
                self.line_styles.push(o);
                self.second_pointer(F::LineStyleZero, o, l.zero, &l.pre.attrs);
                let scales = l.scales.map(f64::to_le_bytes).concat();
                self.bytes(F::LineStyleScales, o, 0, &scales);
                if self.release.line_style_has_second_id() && l.pid2 != l.pre.pid {
                    self.push(F::LineStylePid2, o, 0, &word(l.pid2), true);
                }
            }
            Body::Def(d) => {
                self.space(&d.space, o);
            }
            Body::Scene(s) => {
                self.bytes(F::SceneOne, o, 0, &[s.one]);
                if s.flags & 4 != 0 {
                    self.bytes(F::ShadowTail, o, 0, &s.shadow.tail[13..]);
                }
                if s.flags & 8 != 0 {
                    self.axes_base(&s.axes.drawbase, F::AxesDrawbaseScene, o);
                    let shows = s.flags & 2 != 0;
                    self.axes.push((o.0, o.1, shows, s.axes.shown));
                }
                // A scene without a thumbnail is written with the second
                // flag clear, one with a thumbnail with the kind 1.
                if s.thumb_flags == [1, 1] && !s.thumb.0.is_empty() {
                    if s.thumb_kind != 1 {
                        self.push(F::SceneThumbKind, o, 0, &[s.thumb_kind], true);
                    }
                } else if s.thumb_flags[1] != 0 {
                    self.push(F::SceneThumbFlag, o, 0, &s.thumb_flags[1..], true);
                }
            }
            Body::Style(s) => {
                self.bytes(F::StyleThree, o, 0, &word(s.three));
                self.text(F::StyleEmpty, o, &s.empty);
            }
            Body::Watermark(w) => {
                self.bytes(F::WatermarkZero, o, 0, &[w.zero]);
                self.watermarks.push((o.0, o.1, w.background));
            }
            Body::BackgroundImage(b) => {
                self.bytes(F::PhotoZero, o, 0, &word(b.zero));
                self.bytes(F::PhotoZero2, o, 0, &word(b.zero2));
                self.bytes(F::PhotoOne, o, 0, &[b.one]);
                self.bytes(F::PhotoTail, o, 0, &b.tail);
            }
            Body::Vertex(_)
            | Body::EdgeUse(_)
            | Body::Loop(_)
            | Body::VersionMap(_)
            | Body::Thumbnail(_)
            | Body::AttrContainer(_)
            | Body::Relationship(_)
            | Body::Font(_)
            | Body::LayerGroup(_)
            | Body::SchemaZip(_) => {}
        }
    }

    /// The model's own space, or a definition's.
    fn space(&mut self, s: &crate::stream_file::Space, o: (u32, usize)) {
        self.bytes(F::SpaceGroups, o, 0, &group_bytes(&s.groups));
        self.bytes(F::SpaceGroupsTail, o, 0, &s.groups.3[4..]);
        if !s.groups.1 .0.is_empty() {
            self.push(F::SpaceGroups, o, 0, s.groups.1.text().as_bytes(), true);
        }
        let held = base_bytes(&s.drawbase);
        if held != base_bytes(&Drawbase::default()) {
            self.push(F::SpaceDrawbase, o, 0, &held, false);
        }
        if s.drawbase.layer != Ptr::Null {
            self.push(F::SpaceDrawbase, o, 0, &[], true);
        }
        if s.drawbase.material != Ptr::Null {
            let material = s.drawbase.material.id();
            self.space_materials.push((o.0, o.1, material));
        }
    }

    /// Take the subtype of an image where its first bytes do not tell it.
    fn subtype(&mut self, d: &Dib, o: (u32, usize)) {
        let known = crate::archive_xml::known_image_format(&d.data.0);
        if known.map(|f| f.0) != Some(d.subtype) && !d.data.0.is_empty() {
            self.push(F::DibSubtype, o, 0, &d.subtype.to_le_bytes(), false);
        }
    }

    /// The drawing base of an axes record. Its material and its layer are
    /// references.
    fn axes_base(&mut self, d: &Drawbase, field: F, o: (u32, usize)) {
        self.bytes(field, o, 0, &base_bytes(d));
        if d.material != Ptr::Null || d.layer != Ptr::Null {
            self.push(field, o, 0, &[], true);
        }
    }

    /// Take what differs in the fields `f` holds itself.
    fn file(&mut self, f: &File17) {
        let places = self.places.clone();
        let of = |field: F| {
            let held = places.iter().find(|x| x.0 == field);
            (0, held.map_or(0, |x| x.1))
        };
        let word = u32::to_le_bytes;
        self.text(F::DocType, of(F::DocType), &f.doc_type);
        self.bytes(F::B15, of(F::B15), 0, &f.b15);
        self.text(F::OptionsName, of(F::OptionsName), &f.options_name);
        // The words of the root block follow one another.
        for (k, field) in [(0, F::Root0), (1, F::Root1), (4, F::Root4)] {
            let at = of(F::Root0).1.saturating_add(4_usize.saturating_mul(k));
            if let Some(&root) = f.root.get(k) {
                self.bytes(field, (0, at), 0, &word(root));
            }
        }
        self.bytes(F::Z70, of(F::Z70), 0, &f.z70);
        self.bytes(F::FontsPre, of(F::FontsPre), 0, &f.fonts_pre);
        self.bytes(F::Zero, of(F::Zero), 0, &word(f.zero));
        let held = constants::dimension_unmodelled(&f.dimension_defaults);
        self.bytes(F::DimensionDefaults, of(F::DimensionDefaults), 0, &held);
        let held = constants::text_unmodelled(&f.text_defaults);
        self.bytes(F::TextDefaults, of(F::TextDefaults), 0, &held);
        let axes = of(F::AxesDrawbaseModel);
        self.bytes(F::AxesShownModel, axes, 0, &[f.axes.shown]);
        self.axes_base(&f.axes.drawbase, F::AxesDrawbaseModel, axes);
        self.space(&f.space, of(F::SpaceDrawbase));
    }
}

/// The owners of the slots of what is no entity: whose the object is, its
/// place in a list of the owner's, and the owner its row names.
type Slots = HashMap<u32, Vec<(ConstOwner, u32, OwnerKind)>>;

/// What was gathered, with the owners of the slots.
pub(crate) struct Gathered {
    found: Found,
    slots: Slots,
    /// The owners of a watermark, and of its image, after the first.
    sharing: HashMap<u32, Vec<(ConstOwner, u32)>>,
    /// The layers a definition's own copy of `Layer0` is, which are carried
    /// whole.
    copies: HashSet<u32>,
    /// The face or edge each texture placement asked for belongs to.
    faces: HashMap<u32, u32>,
    /// Each material whose JPEG is written with another object, or has a
    /// quality above 100, so that the material does not hold it: its index,
    /// the slot of the image and the quality.
    qualities: Vec<(usize, u32, u32)>,
    tail_count: u32,
}

/// The parts of a file read that the owners are found in.
pub(crate) struct Parts<'a> {
    pub(crate) file: &'a File17,
    pub(crate) records: &'a HashMap<u32, Body>,
    /// The slots of `records`, in order.
    pub(crate) ids: &'a [u32],
    /// The slots of the definitions, in the model's order.
    pub(crate) definitions: Vec<u32>,
    /// The slots of the listed styles, in the model's order.
    pub(crate) styles: &'a [u32],
    /// Each object that names an attribute container, and the container.
    pub(crate) attributes: &'a [(u32, u32)],
    /// The display settings fields that hold another value.
    pub(crate) rendering: Vec<(crate::stream_ar::Constant, &'a [u8])>,
    /// Whether the definition's copy of `Layer0` is carried.
    pub(crate) carried_copy: &'a dyn Fn(u32) -> bool,
}

/// Compare the file's own fields and find the owners of what was gathered,
/// but for entities, which the model places.
pub(crate) fn gather(mut found: Found, p: &Parts<'_>) -> Gathered {
    let f = p.file;
    found.file(f);
    for (c, value) in &p.rendering {
        let field = match c.slot {
            0 => F::RenderingView(c.off17),
            _ => F::RenderingScene(c.off17),
        };
        found.push(field, (c.slot, c.at), 0, value, false);
    }
    let object = |ptr: &Ptr| p.records.get(&ptr.id()?);
    let scenes: Vec<_> = (f.scenes.iter())
        .filter_map(|ptr| match object(ptr)? {
            Body::Scene(s) => Some((ptr.id()?, &**s)),
            _ => None,
        })
        .collect();
    // The view's photo is written as the selected scene's.
    let shown = (scenes.iter())
        .find(|(id, _)| Some(*id) == f.selected_scene.id())
        .and_then(|(_, s)| match object(&s.photo)? {
            Body::BackgroundImage(_) => s.photo.id(),
            _ => None,
        });
    if f.view_photo.id() != shown {
        let at = place_of(&found, F::ViewPhoto);
        let held = f.view_photo.id();
        let value = held.unwrap_or(0).to_le_bytes();
        found.push(F::ViewPhoto, (0, at), 0, &value, held.is_some());
    }
    // A definition keeps the material of its space (`carried::OpaqueField`);
    // the model's own space is stored before the materials.
    for (slot, at, material) in std::mem::take(&mut found.space_materials) {
        let held = material.and_then(|id| p.records.get(&id));
        if slot == 0 || !matches!(held, Some(Body::Material(_))) {
            found.push(F::SpaceDrawbase, (slot, at), 0, &[], true);
        }
    }
    line_styles(&mut found, p);
    watermark_sides(&mut found, p);
    let mut out = Gathered {
        found,
        slots: HashMap::new(),
        sharing: HashMap::new(),
        copies: HashSet::new(),
        faces: HashMap::new(),
        qualities: Vec::new(),
        tail_count: f.tail_count,
    };
    let materials: Vec<_> = (p.ids.iter())
        .filter_map(|id| match p.records.get(id)? {
            Body::Material(m) => Some((*id, m.texture.as_ref().and_then(|t| t.image.id()))),
            _ => None,
        })
        .collect();
    if f.release.dib_has_quality() {
        for (k, &(id, image)) in materials.iter().enumerate() {
            let Some(image) = image else { continue };
            if crate::stream_read::own_quality(id, image, p.records).is_some() {
                continue;
            }
            if let Some(Body::Dib(d)) = p.records.get(&image) {
                if d.subtype == 1 {
                    out.qualities.push((k, image, d.quality));
                }
            }
        }
    }
    let derived = !(out.found.axes.is_empty() && out.found.textures.is_empty());
    if out.found.odd.is_empty() && !derived {
        return out;
    }

    let mut slots: Slots = HashMap::new();
    let mut add = |ptr: Option<u32>, owner, place, row| {
        if let Some(id) = ptr {
            slots.entry(id).or_default().push((owner, place, row));
        }
    };
    for (k, &(id, image)) in materials.iter().enumerate() {
        for id in [Some(id), image] {
            add(id, ConstOwner::Material(k), 0, OwnerKind::Material);
        }
    }
    let layers = f.space.layers.iter();
    let layers = layers.filter(|ptr| matches!(object(ptr), Some(Body::Layer(_))));
    for (k, ptr) in layers.enumerate() {
        add(ptr.id(), ConstOwner::Layer(k), 0, OwnerKind::Layer);
    }
    for (k, ptr) in f.line_styles.iter().enumerate() {
        add(ptr.id(), ConstOwner::File, ordinal(k), OwnerKind::File);
    }
    let view = ConstOwner::Camera(Site::View);
    add(f.camera.id(), view, 0, OwnerKind::Camera);
    for (k, &(id, s)) in scenes.iter().enumerate() {
        let owner = ConstOwner::Scene(k);
        add(Some(id), owner, 0, OwnerKind::Scene);
        if s.flags & 1 != 0 {
            let camera = ConstOwner::Camera(Site::Scene(k));
            add(s.camera.id(), camera, 0, OwnerKind::Camera);
        }
        add(s.photo.id(), owner, 0, OwnerKind::Scene);
        if let Some(Body::BackgroundImage(b)) = object(&s.photo) {
            add(b.image.id(), owner, 0, OwnerKind::Scene);
        }
    }
    for (k, id) in p.definitions.iter().enumerate() {
        let Some(Body::Def(d)) = p.records.get(id) else {
            continue;
        };
        let owner = ConstOwner::Definition(k);
        add(Some(*id), owner, 0, OwnerKind::Definition);
        if let Some(Body::Thumbnail(t)) = object(&d.thumbnail) {
            let camera = ConstOwner::Camera(Site::Definition(k));
            add(t.camera.id(), camera, 0, OwnerKind::Camera);
            add(t.image.id(), owner, 0, OwnerKind::Definition);
        }
        if let [copy] = &d.space.layers[..] {
            out.copies
                .extend(copy.id().filter(|_| (p.carried_copy)(*id)));
        }
    }
    add(f.thumbnail.id(), ConstOwner::File, 0, OwnerKind::File);
    add(f.preview.id(), ConstOwner::File, 1, OwnerKind::File);
    // A watermark, and its image, belong to the first style that lists it,
    // or to the current settings, and to the next where that one is gone.
    let mut listed: HashMap<u32, ConstOwner> = HashMap::new();
    let current = f.current_style.id();
    let styles = (p.styles.iter().enumerate()).map(|(k, &id)| (ConstOwner::Style(k), Some(id)));
    for (owner, id) in styles.chain([(ConstOwner::File, current)]) {
        let Some(Body::Style(s)) = id.and_then(|id| p.records.get(&id)) else {
            continue;
        };
        add(id, owner, 0, OwnerKind::Style);
        let values = (s.items.iter().filter(|i| i.id == ITEM_WATERMARKS)).flat_map(|i| &i.values);
        let marks = values.filter_map(|v| match v {
            StyleVal::Ptr(ptr) => match object(ptr)? {
                Body::Watermark(w) => Some((ptr.id()?, w)),
                _ => None,
            },
            _ => None,
        });
        for (k, (mark, w)) in marks.enumerate() {
            for id in [Some(mark), w.image.id()].into_iter().flatten() {
                match listed.insert(id, owner) {
                    None => add(Some(id), owner, ordinal(k), OwnerKind::Style),
                    Some(last) if last != owner => {
                        let others = out.sharing.entry(id).or_default();
                        others.push((owner, ordinal(k)));
                    }
                    Some(_) => {}
                }
            }
        }
        let strokes = s.items.iter().filter_map(|i| i.strokes.as_deref());
        let images = strokes.flat_map(|st| &st.images);
        for (k, ptr) in images.enumerate() {
            add(
                ptr.id(),
                owner,
                STROKES.saturating_add(ordinal(k)),
                OwnerKind::Style,
            );
        }
    }
    out.slots = slots;
    let odd = out.found.odd.iter().filter(|o| o.field == F::FtcZero);
    let placements: HashSet<u32> = odd.map(|o| o.slot).collect();
    if !placements.is_empty() {
        let mut past = HashSet::new();
        let faces: HashMap<u32, u32> = p.attributes.iter().map(|&(o, c)| (c, o)).collect();
        for (id, b) in p.records {
            let (Body::AttrContainer(c), Some(&face)) = (b, faces.get(id)) else {
                continue;
            };
            let held = c.dictionaries.iter().filter_map(Ptr::id);
            let held = held.filter(|id| !matches!(p.records.get(id), Some(Body::AttrNamed(_))));
            for (nth, id) in held.enumerate().filter(|(_, id)| placements.contains(id)) {
                out.faces.insert(id, face);
                // The value is kept for the first placement of a holder.
                if nth > 0 {
                    past.insert(id);
                }
            }
        }
        for odd in out.found.odd.iter_mut().filter(|o| o.field == F::FtcZero) {
            odd.lost |= past.contains(&odd.slot);
        }
    }
    out
}

/// Where the file holds its own field `field`.
fn place_of(found: &Found, field: F) -> usize {
    let held = found.places.iter().find(|x| x.0 == field);
    held.map_or(0, |x| x.1)
}

/// Compare the names and patterns of the line styles. The writer writes the
/// stock ones in their order: one past them is lost, and so is another order
/// of them.
fn line_styles(found: &mut Found, p: &Parts<'_>) {
    let names = constants::stream_per_ordinal(F::LineStyleName);
    let patterns = constants::stream_per_ordinal(F::LineStylePattern);
    let offsets: HashMap<u32, usize> = found.line_styles.iter().copied().collect();
    let all: Vec<_> = (p.file.line_styles.iter())
        .filter_map(|ptr| match p.records.get(&ptr.id()?)? {
            Body::LineStyle(l) => Some((ptr.id()?, &**l)),
            _ => None,
        })
        .collect();
    if all.is_empty() {
        return;
    }
    let list = place_of(found, F::LineStyleCount);
    if all.len() > names.len() {
        let held = ordinal(all.len()).to_le_bytes();
        found.push(F::LineStyleCount, (0, list), 0, &held, true);
    }
    let first = all.get(..names.len()).unwrap_or(&all);
    let texts: Vec<[String; 2]> = (first.iter())
        .map(|(_, l)| [l.name.text(), l.pattern.text()])
        .collect();
    let places: Vec<Option<usize>> = (texts.iter())
        .map(|[name, _]| names.iter().position(|s| *s == name.as_bytes()))
        .collect();
    let distinct: HashSet<usize> = places.iter().flatten().copied().collect();
    let reordered =
        distinct.len() == names.len() && !places.iter().copied().eq((0..names.len()).map(Some));
    if reordered {
        found.push(F::LineStyleOrder, (0, list), 0, &[], true);
    }
    let styles = first.iter().zip(&texts).zip(&places);
    for (k, (((id, l), [name, pattern]), &named)) in styles.enumerate() {
        // Under another order a style is written at its stock place.
        let place = named.filter(|_| reordered).unwrap_or(k);
        let (Some(&stock_name), Some(&stock_pattern)) = (names.get(place), patterns.get(place))
        else {
            continue;
        };
        for (field, held, stock) in [
            (F::LineStyleName, name, stock_name),
            (F::LineStylePattern, pattern, stock_pattern),
        ] {
            if held.as_bytes() != stock {
                let at = offsets.get(id).copied().unwrap_or(list);
                let stored = match field {
                    F::LineStyleName => &l.name,
                    _ => &l.pattern,
                };
                let lost = reordered || !is_whole(stored, held);
                found.push(field, (*id, at), 0, held.as_bytes(), lost);
            }
        }
    }
    let past: HashSet<u32> = all.iter().skip(first.len()).map(|x| x.0).collect();
    found.odd.retain(|o| !past.contains(&o.slot));
    for odd in &mut found.odd {
        if odd.field == F::LineStyleScales {
            odd.lost |= reordered;
        }
    }
}

/// Compare the background byte of each watermark with the side of the lists
/// it is on: the backgrounds come before the null that stands for the model,
/// the overlays after it (§10.8).
fn watermark_sides(found: &mut Found, p: &Parts<'_>) {
    let held = std::mem::take(&mut found.watermarks);
    if held.is_empty() {
        return;
    }
    let mut sides: HashMap<u32, [bool; 2]> = HashMap::new();
    for id in p.styles.iter().copied().chain(p.file.current_style.id()) {
        let Some(Body::Style(s)) = p.records.get(&id) else {
            continue;
        };
        for item in s.items.iter().filter(|i| i.id == ITEM_WATERMARKS) {
            let mut background = true;
            for v in &item.values {
                let StyleVal::Ptr(ptr) = v else { continue };
                match ptr.id().map(|id| (id, p.records.get(&id))) {
                    Some((id, Some(Body::Watermark(_)))) => {
                        let [front, back]: &mut [bool; 2] = sides.entry(id).or_default();
                        *(if background { back } else { front }) = true;
                    }
                    _ => background = false,
                }
            }
        }
    }
    for (id, at, byte) in held {
        let listed = sides.get(&id).copied().unwrap_or_default();
        if (0u8..)
            .zip(listed)
            .any(|(side, listed)| listed && byte != side)
        {
            found.push(F::WatermarkBackground, (id, at), 0, &[byte], false);
        }
    }
}

/// Of the entities the model holds in one list, the container of each, by the
/// index of its definition, and its place among those there. One of a
/// definition the model lacks is `None`.
type Listed = Vec<Option<(Option<usize>, usize)>>;

/// Where the entities of the model are.
struct Lists<'a> {
    model: &'a RawModel,
    /// The first definition of each map index.
    definitions: HashMap<usize, usize>,
    guides: Option<Listed>,
    texts: Option<Listed>,
    dimensions: Option<Listed>,
    radials: Option<Listed>,
}

impl<'a> Lists<'a> {
    fn of(model: &'a RawModel) -> Lists<'a> {
        let mut definitions = HashMap::new();
        for (i, d) in model.definitions.iter().enumerate() {
            if let Some(map) = d.map_index {
                definitions.entry(map).or_insert(i);
            }
        }
        Lists {
            model,
            definitions,
            guides: None,
            texts: None,
            dimensions: None,
            radials: None,
        }
    }

    /// The kind of the list `owner` is in, its container and its place among
    /// those of its kind there, as the model holds them.
    fn entity(&mut self, owner: Owner) -> Option<(EntityKind, Option<usize>, usize)> {
        let (model, definitions) = (self.model, &self.definitions);
        let container = |def_index: Option<usize>| match def_index {
            None => Some(None),
            Some(map) => definitions.get(&map).map(|&i| Some(i)),
        };
        let placed = |kind, run: usize, i| {
            let def_index = model.geometry.get(run)?.def_index;
            Some((kind, container(def_index)?, i))
        };
        let list = |all: &mut dyn Iterator<Item = Option<usize>>| -> Listed {
            let mut counts: HashMap<Option<usize>, usize> = HashMap::new();
            all.map(|def_index| {
                let of = container(def_index)?;
                let next = counts.entry(of).or_default();
                let place = *next;
                *next = next.saturating_add(1);
                Some((of, place))
            })
            .collect()
        };
        let (kind, all, i) = match owner {
            Owner::Edge(r, i) => return placed(EntityKind::Edge, r, i),
            Owner::Face(r, i) => return placed(EntityKind::Face, r, i),
            Owner::Curve(r, i) => return placed(EntityKind::Curve, r, i),
            Owner::Instance(r, i) => return placed(EntityKind::Instance, r, i),
            Owner::Image(r, i) => return placed(EntityKind::Image, r, i),
            Owner::SectionPlane(r, i) => return placed(EntityKind::SectionPlane, r, i),
            Owner::GuidePoint(r, i) => return placed(EntityKind::GuidePoint, r, i),
            Owner::Polyline(r, i) => return placed(EntityKind::Polyline, r, i),
            Owner::Guide(i) => {
                let all = &mut model.guides.iter().map(|x| x.def_index);
                (
                    EntityKind::Guide,
                    self.guides.get_or_insert_with(|| list(all)),
                    i,
                )
            }
            Owner::Text(i) => {
                let all = &mut model.texts.iter().map(|x| x.def_index);
                (
                    EntityKind::Text,
                    self.texts.get_or_insert_with(|| list(all)),
                    i,
                )
            }
            Owner::Dimension(i) => {
                let all = &mut model.dimensions.iter().map(|x| x.def_index);
                let held = self.dimensions.get_or_insert_with(|| list(all));
                (EntityKind::Dimension, held, i)
            }
            Owner::RadialDimension(i) => {
                let all = &mut model.radial_dimensions.iter().map(|x| x.def_index);
                let held = self.radials.get_or_insert_with(|| list(all));
                (EntityKind::RadialDimension, held, i)
            }
            _ => return None,
        };
        let (container, place) = (*all.get(i)?)?;
        Some((kind, container, place))
    }
}

/// What the model says of the object at a slot.
#[derive(Default)]
pub(crate) struct Place {
    pub(crate) owner: Option<Owner>,
    /// Of a face, where its outer loop is stored among its loops.
    pub(crate) outer: usize,
}

/// The places asked for, by slot.
pub(crate) type Places = HashMap<usize, Place>;

/// A place in a list read from a file as an ordinal. A list is no longer
/// than the file's `u32` counts, so none saturates.
fn ordinal(k: usize) -> u32 {
    u32::try_from(k).unwrap_or(u32::MAX)
}

/// The row of `field` where `kind` owns the value, or the field's first.
// bound: the fields passed are the table's own, and each has a row.
#[allow(clippy::panic)]
fn row_of(field: F, kind: Option<OwnerKind>) -> (usize, &'static constants::StreamConstant) {
    let rows = || (constants::STREAM.iter().enumerate()).filter(|(_, r)| r.field == field);
    let held = rows().find(|(_, r)| Some(r.owner) == kind);
    match held.or_else(|| rows().next()) {
        Some(found) => found,
        None => panic!("no stream row for {field:?}"),
    }
}

impl Gathered {
    /// The slots of the objects whose place in the model is asked for.
    pub(crate) fn asked(&self) -> Places {
        let odd = self.found.odd.iter().map(|o| self.face(o.slot));
        let arcs = self.found.arcs.iter().map(|a| a.0);
        let rings = self.found.rings.iter().map(|r| r.0);
        (odd.chain(arcs).chain(rings))
            .map(|s| (s as usize, Place::default()))
            .collect()
    }

    /// The face or edge a texture placement belongs to; any other object
    /// itself.
    fn face(&self, slot: u32) -> u32 {
        self.faces.get(&slot).copied().unwrap_or(slot)
    }

    /// The owner of the object at `slot` that `is` one asked for.
    fn owner<T>(&self, slot: u32, is: impl Fn(ConstOwner) -> Option<T>) -> Option<T> {
        self.slots.get(&slot)?.iter().find_map(|x| is(x.0))
    }

    /// Compare what the writer works out from the model.
    fn derived(&mut self, model: &RawModel, places: &Places) {
        let mut members: HashMap<usize, Vec<u32>> = HashMap::new();
        for (slot, at, held) in std::mem::take(&mut self.found.arcs) {
            let place = places.get(&(slot as usize)).and_then(|p| p.owner);
            let Some(Owner::Curve(run, i)) = place else {
                continue;
            };
            let Some(r) = model.geometry.get(run) else {
                continue;
            };
            let counts =
                (members.entry(run)).or_insert_with(|| crate::stream_build::curve_members(r));
            if counts.get(i).is_some_and(|&n| n != held) {
                let held = held.to_le_bytes();
                (self.found).push(F::ArcCurveCount, (slot, at), 0, &held, true);
            }
        }
        // The writer sets the byte on the outer loop alone.
        for (slot, at, held) in std::mem::take(&mut self.found.rings) {
            let place = places.get(&(slot as usize));
            let Some(outer) = place.filter(|p| p.owner.is_some()).map(|p| p.outer) else {
                continue;
            };
            for (k, &c) in held.iter().enumerate() {
                if c != u8::from(k == outer) {
                    (self.found).push(F::LoopOuter, (slot, at), ordinal(k), &[c], true);
                }
            }
        }
        for (slot, at, shows, held) in std::mem::take(&mut self.found.axes) {
            let scene = self.owner(slot, |o| match o {
                ConstOwner::Scene(k) => model.scenes.get(k),
                _ => None,
            });
            let ours = |s| u8::from(crate::stream_build::scene_axes_shown(model, s, shows));
            if scene.is_some_and(|s| ours(s) != held) {
                (self.found).push(F::AxesShownScene, (slot, at), 0, &[held], true);
            }
        }
        let textures = std::mem::take(&mut self.found.textures);
        if !textures.is_empty() {
            let shown = crate::stream_build::image_materials(model);
            for (slot, at, held) in textures {
                let index = self.owner(slot, |o| match o {
                    ConstOwner::Material(k) => Some(k),
                    _ => None,
                });
                if index.is_some_and(|k| u8::from(shown.contains(&k)) != held) {
                    (self.found).push(F::TextureC, (slot, at), 0, &[held], false);
                }
            }
        }
        let held = self.tail_count;
        let read = self.found.places.iter().find(|x| x.0 == F::TailCount);
        if let Some(&(_, at)) = read {
            if held != crate::stream_build::tail_count(model) {
                (self.found).push(F::TailCount, (0, at), 0, &held.to_le_bytes(), false);
            }
        }
    }

    /// Hand what was gathered to `reader`, each value by its owner in
    /// `model`; `places` holds the entity of each slot
    /// [`asked`](Self::asked) for. Any number of owners can have one object,
    /// so each copy of a value is charged; it ends where `budget` does, which
    /// the caller sees.
    pub(crate) fn settle(
        mut self,
        model: &RawModel,
        places: &Places,
        reader: &mut Reader,
        budget: &Budget,
    ) {
        self.derived(model, places);
        let mut lists = Lists::of(model);
        let (row, _) = row_of(F::DibQualityMaterial, None);
        // The offset of the quality of each image, the first of its slot.
        let mut offsets = HashMap::new();
        if !self.qualities.is_empty() {
            let odd = self.found.odd.iter();
            for o in odd.filter(|o| o.field == F::DibQuality) {
                offsets.entry(o.slot).or_insert(o.at);
            }
        }
        for (k, image, quality) in std::mem::take(&mut self.qualities) {
            if budget
                .copy(size_of::<ConstKey>().saturating_add(4))
                .is_err()
            {
                return;
            }
            let at = offsets.get(&image).copied().unwrap_or(0);
            let key = ConstKey {
                table: TableId::Stream(row),
                owner: ConstOwner::Material(k),
                ordinal: 0,
            };
            reader.keep(key, at, &quality.to_le_bytes());
        }
        for odd in std::mem::take(&mut self.found.odd) {
            if budget.spent().is_some() {
                return;
            }
            // The reader clears the pointer of a carried copy.
            if self.copies.contains(&odd.slot) && odd.field != F::LayerZero {
                continue;
            }
            let mut kept = false;
            let (first, usual) = row_of(odd.field, None);
            if !odd.lost && usual.handling == Handling::Carry {
                let key = |row: usize, owner: ConstOwner, ordinal: u32| ConstKey {
                    table: TableId::Stream(row),
                    owner,
                    ordinal,
                };
                let copy = size_of::<ConstKey>().saturating_add(odd.value.len());
                let mut keep = |keys: &[ConstKey]| {
                    kept = true;
                    let charged = budget.copy(copy).is_ok();
                    if charged {
                        reader.keep_shared(keys, odd.at, &odd.value);
                    }
                    charged
                };
                match usual.owner {
                    _ if odd.slot == 0 => {
                        let (row, _) = row_of(odd.field, Some(OwnerKind::File));
                        keep(&[key(row, ConstOwner::File, odd.place)]);
                    }
                    OwnerKind::Entities(_) => {
                        let held = places.get(&(self.face(odd.slot) as usize));
                        let owner = held.and_then(|p| p.owner);
                        let held = owner.and_then(|owner| lists.entity(owner));
                        if let Some((kind, container, at)) = held {
                            let at = match (odd.field, kind) {
                                // Two anchors each.
                                (F::AnchorFour, EntityKind::Dimension) => {
                                    ordinal(at).saturating_mul(2).saturating_add(odd.place)
                                }
                                _ => ordinal(at),
                            };
                            keep(&[key(first, ConstOwner::Entities { container, kind }, at)]);
                        }
                    }
                    _ => {
                        for &(owner, place, kind) in self.slots.get(&odd.slot).into_iter().flatten()
                        {
                            // The material holds it, or it is kept above.
                            if odd.field == F::DibQuality && kind == OwnerKind::Material {
                                keep(&[]);
                                continue;
                            }
                            let (row, _) = row_of(odd.field, Some(kind));
                            let mut keys = vec![key(row, owner, place)];
                            if kind == OwnerKind::Style && place < STROKES {
                                let others = self.sharing.get(&odd.slot).into_iter().flatten();
                                keys.extend(others.map(|&(owner, place)| key(row, owner, place)));
                            }
                            if !keep(&keys) {
                                return;
                            }
                        }
                    }
                }
            }
            if !kept {
                reader.report(usual.class, odd.at, odd.value.len());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::{patch_constant, read_constant};
    use crate::{CarriedFamily, Diagnostic, NoteKind};

    fn corpus(name: &str) -> Vec<u8> {
        let path = format!("{}/../../corpus/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read(path).unwrap()
    }

    /// `model` written as `release`, and how many constants the write lost.
    fn written(model: &RawModel, release: Release) -> (Vec<u8>, usize) {
        let built = crate::stream_build::from_model_for(model, release).unwrap();
        let lost = (built.notes.iter())
            .filter(|n| n.kind() == NoteKind::CarriedValueReplaced(CarriedFamily::Constant))
            .map(|n| n.count().unwrap_or(1))
            .sum();
        (built.file.write().unwrap(), lost)
    }

    fn patched(bytes: &[u8], class: &str, nth: usize, value: &[u8]) -> RawModel {
        RawModel::parse(&patch_constant(bytes, class, nth, value).unwrap()).unwrap()
    }

    /// The owners of the constants held.
    fn owners(model: &RawModel) -> Vec<(ConstOwner, u32)> {
        let keys = model.carried.constant_keys();
        keys.map(|k| (k.owner, k.ordinal)).collect()
    }

    /// The classes of the values said to be lost.
    fn lost(model: &RawModel) -> Vec<&str> {
        (model.diagnostics.iter())
            .filter_map(|d| match d {
                Diagnostic::Skipped { class, .. } => Some(class.as_str()),
                _ => None,
            })
            .collect()
    }

    /// Every value `class` has in `bytes`.
    fn held(bytes: &[u8], class: &str) -> Vec<Vec<u8>> {
        (0..)
            .map_while(|k| read_constant(bytes, class, k).ok())
            .collect()
    }

    const WATERMARK: &str = "constant Watermark17.zero";
    const QUALITY: &str = "constant Dib.quality";

    /// A JPEG of its own content.
    fn jpeg(n: u8) -> Vec<u8> {
        vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, n, 0xFF, 0xD9]
    }

    /// A release that does not store the field, or stores another length of
    /// it, takes no value, and the write counts it.
    #[test]
    fn a_value_is_written_where_the_release_stores_the_field() {
        for (name, class, value, takes, lacks) in [
            (
                "2017/box.skp",
                "constant Drawbase.locked",
                &[1][..],
                Release::R5,
                Release::R4,
            ),
            (
                "2019/box.skp",
                "constant LineStyle17.scales",
                &[7; 24],
                Release::R2019,
                Release::R2018,
            ),
            (
                "2020/box.skp",
                "constant Space.groups.3[4..6]",
                &[1, 0],
                Release::R2020,
                Release::R2019,
            ),
            (
                "2017/box.skp",
                "constant File17.z70",
                &[1; 70],
                Release::R2017,
                Release::R2016,
            ),
            (
                "2017/box.skp",
                "constant Camera17.one",
                &[3, 0],
                Release::R4,
                Release::R3,
            ),
        ] {
            let m = patched(&corpus(name), class, 0, value);
            assert_eq!(owners(&m).len(), 1, "{class}");
            let (bytes, n) = written(&m, takes);
            assert_eq!((held(&bytes, class)[0].as_slice(), n), (value, 0));
            let (bytes, n) = written(&m, lacks);
            assert!(!held(&bytes, class).contains(&value.to_vec()), "{class}");
            assert_eq!(n, 1, "{class} at {lacks:?}");
        }
    }

    /// The word before the second id of a layer or a line style is an
    /// attribute pointer: 0 or the container of the object's own preamble is
    /// as expected, another object is reported. The writer writes 0.
    #[test]
    fn a_second_pointer_names_its_owners_container_alone() {
        let mut m = RawModel::parse(&corpus("2017/layers.skp")).unwrap();
        for k in [1, 2] {
            m.dictionaries.push(crate::Attributes {
                owner: Owner::Layer(k),
                dictionaries: vec![crate::Dictionary::new("d")],
            });
        }
        let layers_file = written(&m, Release::R2017).0;
        let styles_file = corpus("2019/settings-dictionaries.skp");
        // The container of each layer and line style, in file order.
        let containers = |bytes: &[u8]| {
            let (f, held) = File17::collect(bytes).unwrap();
            let own = |list: &[Ptr]| -> Vec<Option<u32>> {
                (list.iter())
                    .map(|p| match &held.records[&p.id().unwrap()] {
                        Body::Layer(l) => l.pre.attrs.id(),
                        Body::LineStyle(l) => l.pre.attrs.id(),
                        _ => None,
                    })
                    .collect()
            };
            (own(&f.space.layers), own(&f.line_styles))
        };
        let layers = containers(&layers_file).0;
        let styles = containers(&styles_file).1;
        for (file, class, own) in [
            (&layers_file, "constant Layer17.zero", layers),
            (&styles_file, "constant LineStyle17.zero", styles),
        ] {
            let (k, slot) = (own.iter().enumerate())
                .find_map(|(k, id)| Some((k, (*id)?)))
                .expect("an owner with a dictionary");
            let word = u16::try_from(slot).unwrap().to_le_bytes();
            let m = patched(file, class, k, &word);
            assert_eq!(lost(&m), Vec::<&str>::new(), "{class}: its own");
            assert_eq!(owners(&m), []);
            let release = m.release().unwrap();
            let (bytes, n) = written(&m, release);
            assert_eq!((held(&bytes, class)[k].as_slice(), n), (&[0, 0][..], 0));
            // The same container named by another owner.
            let other = (0..own.len()).find(|&j| own[j] != Some(slot)).unwrap();
            let m = patched(file, class, other, &word);
            assert_eq!(lost(&m), [format!("{class} holds another value")]);
            assert_eq!(owners(&m), []);
            let (bytes, _) = written(&m, release);
            assert!(held(&bytes, class).iter().all(|v| v == &[0, 0]));
        }
    }

    /// The pointer of a definition's own copy of `Layer0` is reported too,
    /// and the rest of the copy carried.
    #[test]
    fn a_definitions_layer_keeps_no_pointer() {
        let file = corpus("2017/box-component.skp");
        let class = "constant Layer17.zero";
        for k in 0..held(&file, class).len() {
            let m = patched(&file, class, k, &[1, 0]);
            assert_eq!(lost(&m), [format!("{class} holds another value")]);
            let (bytes, _) = written(&m, Release::R2017);
            assert!(held(&bytes, class).iter().all(|v| v == &[0, 0]), "{k}");
        }
    }

    /// A watermark a style and the current settings share is one object, the
    /// style's; one the current settings alone list is the file's.
    #[test]
    fn a_shared_watermark_is_the_styles() {
        let file = corpus("pairs/make2017/style-wm-pos-9.skp");
        let m = patched(&file, WATERMARK, 0, &[1]);
        assert_eq!(owners(&m), [(ConstOwner::File, 0)]);
        let mut edited = m.clone();
        edited.styles[0].description = "changed".into();
        assert_eq!(held(&written(&edited, Release::R2017).0, WATERMARK), [[1]]);
        edited.watermarks[0].blend = 0.25;
        let (bytes, n) = written(&edited, Release::R2017);
        assert_eq!((held(&bytes, WATERMARK), n), (vec![vec![0]], 1));

        let mut shared = RawModel::parse(&file).unwrap();
        shared.styles[0].watermarks = shared.watermarks.clone();
        let (file, _) = written(&shared, Release::R2017);
        let mut m = patched(&file, WATERMARK, 0, &[1]);
        assert_eq!(owners(&m), [(ConstOwner::Style(0), 0)]);
        let (bytes, n) = written(&m, Release::R2017);
        assert_eq!((held(&bytes, WATERMARK), n), (vec![vec![1]], 0));
        m.styles[0].description = "changed".into();
        let (bytes, n) = written(&m, Release::R2017);
        assert_eq!((held(&bytes, WATERMARK), n), (vec![vec![0]], 1));
    }

    /// Each stroke image of a style, and of the current settings, has its own
    /// quality, and so has the preview.
    #[test]
    fn the_qualities_of_stroke_images_and_the_preview_are_kept() {
        let mut m = RawModel::parse(&corpus("2017/style-sketchy.skp")).unwrap();
        m.preview = Some(jpeg(0));
        for style in &mut m.styles {
            let images = style.strokes.iter_mut().flat_map(|s| &mut s.images);
            for (k, image) in images.enumerate() {
                *image = jpeg(1 + k as u8);
            }
        }
        let (file, _) = written(&m, Release::R2017);
        let n = held(&file, QUALITY).len();
        assert!(n >= 3, "{n} images");
        let mut seen = Vec::new();
        for k in 0..n {
            let value = 80u32.to_le_bytes();
            let m = patched(&file, QUALITY, k, &value);
            assert_eq!(lost(&m), Vec::<&str>::new());
            seen.extend(owners(&m));
            let (bytes, n) = written(&m, Release::R2017);
            let kept = held(&bytes, QUALITY);
            assert_eq!((kept[k].as_slice(), n), (&value[..], 0), "image {k}");
            assert_eq!(kept.iter().filter(|v| **v == value).count(), 1);
        }
        assert!(seen.contains(&(ConstOwner::File, 1)), "{seen:?}");
        assert!(seen.contains(&(ConstOwner::File, STROKES)), "{seen:?}");
        assert!(seen.contains(&(ConstOwner::Style(0), STROKES)), "{seen:?}");
    }

    /// The quality of a JPEG materials share is that of the material it is
    /// written in, which the model holds: it is written back.
    #[test]
    fn a_shared_jpeg_keeps_the_quality_the_model_holds() {
        let mut m = crate::Model::parse(&corpus("2017/box.skp")).unwrap();
        for name in ["one", "two"] {
            m.add_textured_material(name, jpeg(4), [1.0, 1.0]).unwrap();
        }
        let options = crate::WriteOptions::new().release(Release::R2017);
        let file = m.to_bytes(&options).unwrap().bytes;
        let value = 80u32.to_le_bytes();
        let class = "constant material Dib.quality";
        let m = patched(&file, class, 0, &value);
        let qualities: Vec<_> = (m.materials.iter())
            .filter_map(|m| match m {
                crate::Material::Textured { jpeg_quality, .. } => Some(*jpeg_quality),
                _ => None,
            })
            .collect();
        assert_eq!(qualities, [Some(80), None]);
        assert_eq!(lost(&m), Vec::<&str>::new());
        let (bytes, n) = written(&m, Release::R2017);
        assert_eq!((held(&bytes, class), n), (vec![value.to_vec()], 0));
    }

    /// The qualities of the materials' images `bytes` holds, one for each
    /// image object, and the one each material shows once read.
    fn qualities(bytes: &[u8]) -> (Vec<Vec<u8>>, Vec<Option<u32>>) {
        let m = RawModel::parse(bytes).unwrap();
        let shown = (m.materials.iter()).filter_map(|m| match m {
            crate::Material::Textured { jpeg_quality, .. } => Some(*jpeg_quality),
            _ => None,
        });
        (
            held(bytes, "constant material Dib.quality"),
            shown.collect(),
        )
    }

    /// The quality of a shared image is each material's: it outlives the one
    /// that holds it, an edit of the other leaves the image shared, and the
    /// 2021+ container stores it for each. None of that is unusual.
    #[test]
    fn a_shared_quality_is_that_of_each_material() {
        let mut m = crate::Model::parse(&corpus("2017/box.skp")).unwrap();
        for name in ["one", "two"] {
            m.add_textured_material(name, jpeg(4), [1.0, 1.0]).unwrap();
        }
        let file = written(&m.raw, Release::R2017).0;
        let value = 80u32.to_le_bytes();
        let class = "constant material Dib.quality";
        let file = patch_constant(&file, class, 0, &value).unwrap();
        let read = crate::Model::parse(&file).unwrap();
        let unusual = |d: &&Diagnostic| matches!(d, Diagnostic::UnusualValue { .. });
        assert_eq!(read.diagnostics().iter().filter(unusual).count(), 0);
        let named = |m: &crate::Model, name: &str| {
            let mut all = m.materials();
            all.find(|&id| m.material(id).unwrap().name() == name)
                .unwrap()
        };

        let mut m = read.clone();
        let (one, two) = (named(&m, "one"), named(&m, "two"));
        m.material_mut(two).unwrap().set_opacity(0.5).unwrap();
        let (bytes, n) = written(&m.raw, Release::R2017);
        assert_eq!((held(&bytes, class), n), (vec![value.to_vec()], 0));

        let mut m = read.clone();
        m.remove_material(one).unwrap();
        let (bytes, n) = written(&m.raw, Release::R2017);
        assert_eq!((held(&bytes, class), n), (vec![value.to_vec()], 0));

        let options = crate::WriteOptions::new().release(Release::R2027);
        let out = read.to_bytes(&options).unwrap();
        let kind = NoteKind::CarriedValueReplaced(CarriedFamily::Constant);
        assert!(
            out.notes.iter().all(|n| n.kind() != kind),
            "{:?}",
            out.notes
        );
        assert_eq!(qualities(&out.bytes).1, [Some(80); 2]);
        // A release without qualities says so of them all, once.
        assert_eq!(written(&read.raw, Release::R5).1, 0);
    }

    /// Two image records equal in all a record holds stay two, whichever
    /// material is first; an image that is edited is one of its own.
    #[test]
    fn equal_image_records_stay_apart() {
        let class = "constant material Dib.quality";
        let mut m = crate::Model::parse(&corpus("2017/box.skp")).unwrap();
        for (name, quality) in [("one", 70), ("two", 80), ("three", 70)] {
            m.add_textured_material(name, jpeg(4), [1.0, 1.0]).unwrap();
            if let Some(crate::Material::Textured { jpeg_quality, .. }) = m.raw.materials.last_mut()
            {
                *jpeg_quality = Some(quality);
            }
        }
        // `three` shares the image of `one`; the patch makes `two` its equal.
        let file = written(&m.raw, Release::R2017).0;
        assert_eq!(held(&file, class).len(), 2);
        let file = patch_constant(&file, class, 1, &70u32.to_le_bytes()).unwrap();
        let mut read = RawModel::parse(&file).unwrap();
        assert_eq!(held(&written(&read, Release::R2017).0, class).len(), 2);
        read.materials.reverse();
        assert_eq!(held(&written(&read, Release::R2017).0, class).len(), 2);
    }

    /// Two image records of equal bytes stay two under materials of one name.
    #[test]
    fn equal_images_of_materials_of_one_name_stay_apart() {
        let class = "constant material Dib.quality";
        let mut m = crate::Model::parse(&corpus("2017/box.skp")).unwrap();
        for (name, quality) in [("one", 70), ("two", 80)] {
            m.add_textured_material(name, jpeg(4), [1.0, 1.0]).unwrap();
            if let Some(crate::Material::Textured { jpeg_quality, .. }) = m.raw.materials.last_mut()
            {
                *jpeg_quality = Some(quality);
            }
        }
        let file = written(&m.raw, Release::R2017).0;
        let mut file = patch_constant(&file, class, 1, &70u32.to_le_bytes()).unwrap();
        let [first, second] = ["one", "two"].map(|name| {
            let units = name.encode_utf16().flat_map(u16::to_le_bytes);
            [0xff, 0xfe, 0xff, 3].into_iter().chain(units).collect()
        }) as [Vec<u8>; 2];
        let at: Vec<usize> = (0..file.len())
            .filter(|&i| file[i..].starts_with(&second))
            .collect();
        assert!(!at.is_empty(), "the name is stored");
        for i in at {
            file[i..i + first.len()].copy_from_slice(&first);
        }
        let mut read = RawModel::parse(&file).unwrap();
        let one = |m: &&crate::Material| matches!(m, crate::Material::Textured { name, .. } if name == "one");
        let named = read.materials.iter().filter(one);
        assert_eq!((named.count(), held(&file, class).len()), (2, 2), "premise");
        assert_eq!(held(&written(&read, Release::R2017).0, class).len(), 2);
        read.materials.reverse();
        assert_eq!(held(&written(&read, Release::R2017).0, class).len(), 2);
    }

    /// An image whose subtype is kept is not taken for a JPEG, whatever the
    /// one written before it was.
    #[test]
    fn an_image_of_a_kept_subtype_is_not_noted_as_unknown() {
        let mut m = crate::Model::parse(&corpus("2017/box.skp")).unwrap();
        for (name, byte) in [("one", 1), ("two", 2)] {
            m.add_textured_material(name, jpeg(4), [1.0, 1.0]).unwrap();
            if let Some(crate::Material::Textured { image_bytes, .. }) = m.raw.materials.last_mut()
            {
                *image_bytes = Some(vec![byte; 30]);
            }
        }
        for release in [Release::R2017, Release::R5] {
            let unknown = |m: &RawModel| {
                let built = crate::stream_build::from_model_for(m, release).unwrap();
                (built.notes.iter())
                    .find(|n| n.kind() == NoteKind::UnknownImageFormat)
                    .and_then(|n| n.count())
            };
            assert_eq!(unknown(&m.raw), Some(2), "{release:?}");
            let mut read = RawModel::parse(&written(&m.raw, release).0).unwrap();
            assert_eq!(unknown(&read), None, "{release:?}: as read");
            // The first is another image now, the second is as read.
            let first = read.materials.iter_mut().find_map(|m| match m {
                crate::Material::Textured { image_bytes, .. } => Some(image_bytes),
                _ => None,
            });
            *first.unwrap() = Some(vec![3; 30]);
            assert_eq!(unknown(&read), Some(1), "{release:?}: edited");
        }
    }

    /// The quality of an image is that of every watermark on it, of one
    /// style too.
    #[test]
    fn watermarks_on_one_image_share_its_quality() {
        let mut m = RawModel::parse(&corpus("pairs/make2017/style-wm-pos-9.skp")).unwrap();
        m.watermarks[0].image_bytes = Some(jpeg(1));
        let mut other = m.watermarks[0].clone();
        other.name = "other".into();
        m.watermarks.push(other);
        let class = "constant Dib.quality";
        let (file, _) = written(&m, Release::R2017);
        let of_jpeg = |b: &[u8]| held(b, class).len();
        let images = of_jpeg(&file);
        let value = 96u32.to_le_bytes();
        let k = (0..images)
            .find(|&k| {
                let m = patched(&file, class, k, &value);
                owners(&m)
                    .iter()
                    .any(|o| o.1 < STROKES && o.0 == ConstOwner::File)
            })
            .unwrap();
        let m = patched(&file, class, k, &value);
        let (bytes, n) = written(&m, Release::R2017);
        assert_eq!((of_jpeg(&bytes), n), (images, 0));
        assert_eq!(held(&bytes, class)[k], value);
    }

    /// The lock of a space has no place before release 5; the other bytes do.
    #[test]
    fn a_space_lock_is_counted_where_it_is_not_stored() {
        let class = "constant Space.drawbase";
        for (value, lost) in [([1, 1, 1, 0, 0, 0], 0), ([1, 1, 1, 0, 0, 1], 1)] {
            let m = patched(&corpus("2017/box.skp"), class, 0, &value);
            let (bytes, n) = written(&m, Release::R4);
            assert_eq!((held(&bytes, class)[0][0], n), (1, lost));
        }
    }

    /// Of other section planes the tail count read is not written, the
    /// model's own is, and the note counts it.
    #[test]
    fn the_tail_count_goes_by_the_section_planes() {
        let class = "constant File17.tail_count";
        let mut m = patched(&corpus("2018/section-plane.skp"), class, 0, &[9, 0, 0, 0]);
        let (bytes, n) = written(&m, Release::R2018);
        assert_eq!((held(&bytes, class)[0][0], n), (9, 0));
        let run = (m.geometry.iter_mut()).find(|r| !r.sections.is_empty());
        run.unwrap().sections[0].symbol = "7".into();
        let (bytes, n) = written(&m, Release::R2018);
        assert_eq!((held(&bytes, class)[0][0], n), (2, 1));
    }

    /// Of a face with a hole, the first byte of each loop is compared with
    /// the loop's place, the outer one being set.
    #[test]
    fn the_loops_of_a_face_with_a_hole_are_compared() {
        let class = "constant Loop17.c[0]";
        let file = corpus("2017/face-with-hole.skp");
        let usual = held(&file, class);
        assert_eq!(lost(&RawModel::parse(&file).unwrap()), Vec::<&str>::new());
        for (k, v) in usual.iter().enumerate() {
            let m = patched(&file, class, k, &[v[0] ^ 1]);
            assert_eq!(lost(&m), [format!("{class} holds another value")]);
        }
    }

    /// A definition's own copy of `Layer0` is carried whole.
    #[test]
    fn a_definitions_layer_is_not_reported_twice() {
        let file = corpus("2017/box-component.skp");
        let class = "constant Layer17.kind";
        let n = held(&file, class).len();
        assert!(n >= 2, "a copy beside the list");
        let value = 9u32.to_le_bytes();
        let mut kept = 0;
        for k in 0..n {
            let m = patched(&file, class, k, &value);
            assert_eq!(lost(&m), Vec::<&str>::new());
            kept += owners(&m).len();
            let (bytes, lost) = written(&m, Release::R2017);
            assert_eq!((held(&bytes, class)[k].as_slice(), lost), (&value[..], 0));
        }
        assert_eq!(kept, 1, "the layer of the list alone");
    }

    /// `m` without its first style.
    fn without_style(m: &RawModel) -> RawModel {
        let mut m = crate::Model::parse(&written(m, Release::R2017).0).unwrap();
        let style = m.styles().next().unwrap();
        m.remove_style(style).unwrap();
        (*m.raw).clone()
    }

    /// A watermark a removed style shares with the current settings stays,
    /// and so do its byte and the quality of its image.
    #[test]
    fn a_shared_watermark_outlives_the_style() {
        let mut shared = RawModel::parse(&corpus("pairs/make2017/style-wm-pos-9.skp")).unwrap();
        shared.watermarks[0].image_bytes = Some(jpeg(1));
        shared.styles[0].watermarks = shared.watermarks.clone();
        let (file, _) = written(&shared, Release::R2017);
        let count = held(&file, QUALITY).len();
        let quality = 80u32.to_le_bytes();
        let mut marks = (0..count).filter(|&k| {
            let m = patched(&file, QUALITY, k, &quality);
            owners(&m) == [(ConstOwner::Style(0), 0)]
        });
        let mark = marks.next_back().expect("the watermark's image");
        for (class, k, value) in [(WATERMARK, 0, &[1][..]), (QUALITY, mark, &quality)] {
            let read = patched(&file, class, k, value);
            assert_eq!(owners(&read), [(ConstOwner::Style(0), 0)], "{class}");
            let mut m = without_style(&read);
            assert_eq!(m.watermarks.len(), 1);
            assert_eq!(owners(&m), [(ConstOwner::File, 0)], "{class}");
            let (bytes, n) = written(&m, Release::R2017);
            assert!(held(&bytes, class).iter().any(|v| v == value), "{class}");
            assert_eq!(n, 0, "{class}");
            // It is the current settings' now, and follows them.
            let mut edited = m.clone();
            edited.watermarks[0].blend = 0.25;
            edited.watermarks[0].image_bytes = Some(jpeg(2));
            assert_eq!(written(&edited, Release::R2017).1, 1, "{class}");
            m.watermarks.clear();
            assert_eq!(written(&m, Release::R2017).1, 0, "{class}");
        }
    }

    /// An image a material shares with a watermark has the quality the
    /// material holds, and keeps it without the material.
    #[test]
    fn a_watermarks_quality_outlives_the_material_that_shares_its_image() {
        let mut m = RawModel::parse(&corpus("pairs/make2017/style-wm-pos-9.skp")).unwrap();
        m.watermarks[0].image_bytes = Some(jpeg(1));
        let mut m = crate::Model::parse(&written(&m, Release::R2017).0).unwrap();
        m.add_textured_material("one", jpeg(1), [1.0, 1.0]).unwrap();
        let (file, _) = written(&m.raw, Release::R2017);
        let class = "constant material Dib.quality";
        let value = 80u32.to_le_bytes();
        let bytes = patch_constant(&file, class, 0, &value).unwrap();
        let mut m = crate::Model::parse(&bytes).unwrap();
        assert_eq!(lost(&m.raw), Vec::<&str>::new());
        let (bytes, n) = written(&m.raw, Release::R2017);
        assert_eq!((held(&bytes, class), n), (vec![value.to_vec()], 0));
        for id in m.materials().collect::<Vec<_>>() {
            m.remove_material(id).unwrap();
        }
        let (bytes, n) = written(&m.raw, Release::R2017);
        assert!(held(&bytes, QUALITY).contains(&value.to_vec()));
        assert_eq!(n, 0);
    }

    /// A stroke image is written as an object of its own, so one that names a
    /// material's image keeps the quality beside the material's.
    #[test]
    fn a_strokes_quality_is_kept_beside_the_material_that_shares_its_image() {
        let source = corpus("2017/style-sketchy.skp");
        let mut m = crate::Model::parse(&source).unwrap();
        m.add_textured_material("one", jpeg(1), [1.0, 1.0]).unwrap();
        let (file, _) = written(&m.raw, Release::R2017);
        let class = "constant material Dib.quality";
        let value = 80u32.to_le_bytes();
        let file = patch_constant(&file, class, 0, &value).unwrap();
        let mut f = File17::read(&file).unwrap();
        let image = (f.space.materials.iter())
            .find_map(|p| match &p.obj()?.body {
                Body::Material(m) => m.texture.as_ref()?.image.id(),
                _ => None,
            })
            .expect("the material's image");
        let stroke = (f.styles.iter_mut())
            .find_map(|p| match p {
                Ptr::New(o) => match &mut o.body {
                    Body::Style(s) => s.items.iter_mut().find_map(|i| i.strokes.as_mut()),
                    _ => None,
                },
                _ => None,
            })
            .expect("strokes");
        stroke.images[0] = Ptr::Ref(image);
        let m = RawModel::parse(&f.write().unwrap()).unwrap();
        assert_eq!(lost(&m), Vec::<&str>::new());
        assert_eq!(owners(&m), [(ConstOwner::Style(0), STROKES)]);
        let (bytes, n) = written(&m, Release::R2017);
        assert_eq!((held(&bytes, class), n), (vec![value.to_vec()], 0));
        let kept = held(&bytes, QUALITY);
        assert_eq!(kept.iter().filter(|v| **v == value).count(), 1);
    }

    /// A string that is not valid UTF-16 cannot be written back: it is
    /// reported as lost, not as kept.
    #[test]
    fn a_string_of_an_unpaired_surrogate_is_reported() {
        let odd = || S16(vec![0xD800]);
        type Edit = fn(&mut Body, S16) -> bool;
        let cases: [(&str, &str, Edit); 3] = [
            ("2017/box.skp", "constant Layer17.empty", |b, s| {
                let Body::Layer(l) = b else { return false };
                l.empty = s;
                true
            }),
            ("2017/box.skp", "constant Style17.empty", |b, s| {
                let Body::Style(l) = b else { return false };
                l.empty = s;
                true
            }),
            ("2019/box.skp", "constant LineStyle17.name", |b, s| {
                let Body::LineStyle(l) = b else { return false };
                l.name = s;
                true
            }),
        ];
        for (name, class, edit) in cases {
            let mut f = File17::read(&corpus(name)).unwrap();
            let all = (f.space.layers.iter_mut())
                .chain(&mut f.styles)
                .chain(&mut f.line_styles);
            let mut done = false;
            for p in all {
                if let Ptr::New(o) = p {
                    done |= !done && edit(&mut o.body, odd());
                }
            }
            assert!(done, "{class}");
            let m = RawModel::parse(&f.write().unwrap()).unwrap();
            assert_eq!(lost(&m), [format!("{class} holds another value")]);
            assert_eq!(owners(&m), [], "{class}");
        }
        let mut f = File17::read(&corpus("2017/box.skp")).unwrap();
        f.doc_type = odd();
        let m = RawModel::parse(&f.write().unwrap()).unwrap();
        assert_eq!(lost(&m).len(), 1);
        assert_eq!(owners(&m), []);
    }

    /// The word of a holder's first texture placement is kept, on a face and
    /// on an edge; that of a later one has no place and is reported.
    #[test]
    fn the_word_of_a_later_placement_is_reported() {
        let class = "constant Ftc17.zero";
        for on_edge in [false, true] {
            let mut m = RawModel::parse(&corpus("2017/box.skp")).unwrap();
            let run = (m.geometry.iter())
                .position(|r| r.mesh.faces.len() == 6)
                .unwrap();
            for f in m.geometry.iter_mut().flat_map(|r| &mut r.mesh.faces) {
                f.textures = Box::default();
            }
            let two = vec![crate::FaceTexture::identity(); 2];
            if on_edge {
                m.edge_textures.insert(Owner::Edge(run, 3), two);
            } else {
                m.geometry[run].mesh.faces[2].textures = two.into();
            }
            let bytes = written(&m, Release::R2017).0;
            assert_eq!(held(&bytes, class).len(), 2);

            let m = patched(&bytes, class, 0, &[5, 0, 0, 0]);
            assert_eq!((owners(&m).len(), lost(&m).len()), (1, 0));
            let (back, count) = written(&m, Release::R2017);
            assert_eq!((held(&back, class)[0][0], count), (5, 0));

            let m = patched(&bytes, class, 1, &[5, 0, 0, 0]);
            assert_eq!(owners(&m), []);
            assert_eq!(lost(&m), [format!("{class} holds another value")]);
        }
    }

    /// Many materials whose images hold a quality the materials do not.
    #[test]
    fn the_shared_qualities_of_many_materials_are_kept_in_linear_time() {
        let make = |n: usize| {
            let mut m = crate::Model::new();
            m.add_material("m", crate::Color::new(1, 2, 3, 255))
                .unwrap();
            let mut m = m.into_raw();
            m.materials = vec![m.materials[0].clone(); n];
            let mut found = Found::new(Release::R2017);
            for k in 0..n {
                let slot = k as u32 + 1;
                found.push(F::DibQuality, (slot, k + 100), 0, &[50, 0, 0, 0], false);
            }
            let gathered = move || {
                let mut again = Found::new(Release::R2017);
                for o in &found.odd {
                    again.push(o.field, (o.slot, o.at), o.place, &o.value, o.lost);
                }
                Gathered {
                    found: again,
                    slots: HashMap::new(),
                    sharing: HashMap::new(),
                    copies: HashSet::new(),
                    faces: HashMap::new(),
                    qualities: (0..n).map(|k| (k, k as u32 + 1, 50)).collect(),
                    tail_count: 0,
                }
            };
            (m, Some(gathered()))
        };
        crate::growth::assert_near_linear(4_000, make, |(m, gathered)| {
            let mut reader = Reader::new();
            let budget = crate::budget::unlimited();
            let gathered = gathered.take().unwrap();
            gathered.settle(m, &Places::new(), &mut reader, budget);
            let mut carried = std::mem::take(&mut m.carried);
            reader.finish(m, &mut carried);
            assert!(carried.shared_quality(m.materials.len() - 1).is_some());
        });
    }
}

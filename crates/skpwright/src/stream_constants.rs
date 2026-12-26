//! Fields of a stream file that do not hold what the writer writes there
//! ([`crate::constants::STREAM`]). The collector gathers them object by
//! object while the file is read ([`Found::object`]), by the slot of the
//! object; once the model is built they are given their owners and kept, or
//! reported as lost ([`settle`]).
//!
//! An object's fields are reported at the object's offset, a field of the
//! file or of a display settings block at its own.

use std::collections::{HashMap, HashSet};

use crate::carried::constants::{ConstKey, ConstOwner, Reader, TableId, STROKES};
use crate::carried::Site;
use crate::constants::{self, stream_literal, EntityKind, Handling, OwnerKind, StreamField as F};
use crate::release::Release;
use crate::stream_ar::S16;
use crate::stream_file::{Body, Drawbase, File17, Ptr, StyleVal, ITEM_WATERMARKS};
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
    /// Where the file holds its own fields.
    places: Vec<(F, usize)>,
    /// The slots of the images whose quality a material holds.
    modelled: HashSet<u32>,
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
        let byte = |f| stream_literal(f, release).map_or(0, |b| b[0]);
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
            places: Vec::new(),
            modelled: HashSet::new(),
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
        let value = &held[..literal.len().min(held.len())];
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
                    self.push(F::TextTailHidden, o, 0, &t.tail[1..2], true);
                }
            }
            Body::AttrNamed(a) => self.bytes(F::AttrNamedFour, o, 0, &a.four),
            Body::Dib(d) if d.subtype == 1 => {
                self.bytes(F::DibQuality, o, 0, &word(d.quality));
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
                        if t.embedded.is_none() {
                            self.bytes(F::TextureB, o, 0, &[t.b]);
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
                    self.push(F::LayerInternal, o, 0, held.as_bytes(), true);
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
            Body::Watermark(w) => self.bytes(F::WatermarkZero, o, 0, &[w.zero]),
            Body::BackgroundImage(b) => {
                self.bytes(F::PhotoZero, o, 0, &word(b.zero));
                self.bytes(F::PhotoZero2, o, 0, &word(b.zero2));
                self.bytes(F::PhotoOne, o, 0, &[b.one]);
                self.bytes(F::PhotoTail, o, 0, &b.tail);
            }
            Body::Vertex(_)
            | Body::EdgeUse(_)
            | Body::Loop(_)
            | Body::Dib(_)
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
        if s.drawbase != Drawbase::default() {
            self.push(F::SpaceDrawbase, o, 0, &base_bytes(&s.drawbase), true);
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
            let at = of(F::Root0).1 + 4 * k;
            self.bytes(field, (0, at), 0, &word(f.root[k]));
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
    /// The face each texture placement asked for belongs to.
    faces: HashMap<u32, u32>,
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
        let (at, held) = (
            place_of(&found, F::ViewPhoto),
            f.view_photo.id().unwrap_or(0),
        );
        found.push(F::ViewPhoto, (0, at), 0, &held.to_le_bytes(), true);
    }
    line_styles(&mut found, p);
    shared_images(&mut found, p);
    let mut out = Gathered {
        found,
        slots: HashMap::new(),
        sharing: HashMap::new(),
        copies: HashSet::new(),
        faces: HashMap::new(),
        tail_count: f.tail_count,
    };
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
    let materials =
        (p.ids.iter()).filter(|id| matches!(p.records.get(id), Some(Body::Material(_))));
    for (k, &id) in materials.enumerate() {
        add(Some(id), ConstOwner::Material(k), 0, OwnerKind::Material);
    }
    let layers = f.space.layers.iter();
    let layers = layers.filter(|ptr| matches!(object(ptr), Some(Body::Layer(_))));
    for (k, ptr) in layers.enumerate() {
        add(ptr.id(), ConstOwner::Layer(k), 0, OwnerKind::Layer);
    }
    for (k, ptr) in f.line_styles.iter().enumerate() {
        add(ptr.id(), ConstOwner::File, k as u32, OwnerKind::File);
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
                    None => add(Some(id), owner, k as u32, OwnerKind::Style),
                    Some(last) if last != owner => {
                        let others = out.sharing.entry(id).or_default();
                        others.push((owner, k as u32));
                    }
                    Some(_) => {}
                }
            }
        }
        let strokes = s.items.iter().filter_map(|i| i.strokes.as_deref());
        let images = strokes.flat_map(|st| &st.images);
        for (k, ptr) in images.enumerate() {
            add(ptr.id(), owner, STROKES + k as u32, OwnerKind::Style);
        }
    }
    out.slots = slots;
    let odd = out.found.odd.iter().filter(|o| o.field == F::FtcZero);
    let placements: HashSet<u32> = odd.map(|o| o.slot).collect();
    if !placements.is_empty() {
        let faces: HashMap<u32, u32> = p.attributes.iter().map(|&(o, c)| (c, o)).collect();
        for (id, b) in p.records {
            let (Body::AttrContainer(c), Some(&face)) = (b, faces.get(id)) else {
                continue;
            };
            let held = c.dictionaries.iter().filter_map(Ptr::id);
            (out.faces).extend(held.filter(|d| placements.contains(d)).map(|d| (d, face)));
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
        let held = (all.len() as u32).to_le_bytes();
        found.push(F::LineStyleCount, (0, list), 0, &held, true);
    }
    let first = &all[..all.len().min(names.len())];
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
    for (k, ((id, l), [name, pattern])) in first.iter().zip(&texts).enumerate() {
        // Under another order a style is written at its stock place.
        let place = places[k].filter(|_| reordered).unwrap_or(k);
        for (field, held, stock) in [
            (F::LineStyleName, name, names[place]),
            (F::LineStylePattern, pattern, patterns[place]),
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
    let past: HashSet<u32> = all[first.len()..].iter().map(|x| x.0).collect();
    found.odd.retain(|o| !past.contains(&o.slot));
    for odd in &mut found.odd {
        if odd.field == F::LineStyleScales {
            odd.lost |= reordered;
        }
    }
}

/// The qualities of images a material holds: the reader keeps that of an
/// image written inside a material, for every material that shares it, and
/// here for anything else that does; any other is lost.
fn shared_images(found: &mut Found, p: &Parts<'_>) {
    if !found.odd.iter().any(|o| o.field == F::DibQuality) {
        return;
    }
    let mut held: HashMap<u32, bool> = HashMap::new();
    for (&id, b) in p.records {
        let Body::Material(m) = b else { continue };
        let Some(image) = m.texture.as_ref().and_then(|t| t.image.id()) else {
            continue;
        };
        let modelled = crate::stream_read::own_quality(id, image, p.records).is_some();
        *held.entry(image).or_default() |= modelled;
    }
    for o in found.odd.iter_mut().filter(|o| o.field == F::DibQuality) {
        match held.get(&o.slot) {
            Some(true) => {
                found.modelled.insert(o.slot);
            }
            Some(false) => (o.field, o.lost) = (F::DibQualityMaterial, true),
            None => {}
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
                *next += 1;
                Some((of, *next - 1))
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

/// The row of `field` where `kind` owns the value, or the field's first.
fn row_of(field: F, kind: Option<OwnerKind>) -> usize {
    let rows = || (constants::STREAM.iter().enumerate()).filter(|(_, r)| r.field == field);
    let held = rows().find(|(_, r)| Some(r.owner) == kind);
    match held.or_else(|| rows().next()) {
        Some((i, _)) => i,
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

    /// The face a texture placement belongs to; any other object itself.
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
                    (self.found).push(F::LoopOuter, (slot, at), k as u32, &[c], true);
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
                    (self.found).push(F::TextureC, (slot, at), 0, &[held], true);
                }
            }
        }
        let (release, held) = (self.found.release, self.tail_count);
        if release.has_tail_count() && held != crate::stream_build::tail_count(model) {
            let at = place_of(&self.found, F::TailCount);
            (self.found).push(F::TailCount, (0, at), 0, &held.to_le_bytes(), true);
        }
    }

    /// Hand what was gathered to `reader`, each value by its owner in
    /// `model`; `places` holds the entity of each slot
    /// [`asked`](Self::asked) for.
    pub(crate) fn settle(mut self, model: &RawModel, places: &Places, reader: &mut Reader) {
        self.derived(model, places);
        let mut lists = Lists::of(model);
        for odd in std::mem::take(&mut self.found.odd) {
            // The reader clears the pointer of a carried copy.
            if self.copies.contains(&odd.slot) && odd.field != F::LayerZero {
                continue;
            }
            let mut kept = false;
            let first = row_of(odd.field, None);
            if !odd.lost && constants::STREAM[first].handling == Handling::Carry {
                let key = |row: usize, owner: ConstOwner, ordinal: u32| ConstKey {
                    table: TableId::Stream(row),
                    owner,
                    ordinal,
                };
                let mut keep = |keys: &[ConstKey]| {
                    reader.keep_shared(keys, odd.at, &odd.value);
                    kept = true;
                };
                match constants::STREAM[first].owner {
                    _ if odd.slot == 0 => {
                        let row = row_of(odd.field, Some(OwnerKind::File));
                        keep(&[key(row, ConstOwner::File, odd.place)]);
                    }
                    OwnerKind::Entities(_) => {
                        let held = places.get(&(self.face(odd.slot) as usize));
                        let owner = held.and_then(|p| p.owner);
                        let held = owner.and_then(|owner| lists.entity(owner));
                        if let Some((kind, container, at)) = held {
                            let at = match (odd.field, kind) {
                                // Two anchors each.
                                (F::AnchorFour, EntityKind::Dimension) => 2 * at as u32 + odd.place,
                                _ => at as u32,
                            };
                            keep(&[key(first, ConstOwner::Entities { container, kind }, at)]);
                        }
                    }
                    _ => {
                        for &(owner, place, kind) in self.slots.get(&odd.slot).into_iter().flatten()
                        {
                            let row = row_of(odd.field, Some(kind));
                            let mut keys = vec![key(row, owner, place)];
                            if kind == OwnerKind::Style && place < STROKES {
                                let others = self.sharing.get(&odd.slot).into_iter().flatten();
                                keys.extend(others.map(|&(owner, place)| key(row, owner, place)));
                            }
                            keep(&keys);
                        }
                    }
                }
            }
            // The material holds that of an image nothing else has.
            let modelled = odd.field == F::DibQuality && self.found.modelled.contains(&odd.slot);
            if !kept && !modelled {
                let class = constants::STREAM[first].class;
                reader.report(class, odd.at, odd.value.len());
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
}

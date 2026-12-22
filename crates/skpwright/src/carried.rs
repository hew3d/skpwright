//! What reading a 2026-container file keeps for writing it again: the
//! values that have no place in the public model.
//!
//! One rule governs every value. The reader stores it beside a key (the
//! owner's index in its `Model` list) and a fingerprint of the owner's
//! fields as read. The writer uses it only while an owner at that index has
//! the same fingerprint ([`Carried::matching`], taken on the model handed
//! to the writer, before anything is left out for a release); otherwise it
//! writes the default of the build and says nothing. A value of the model
//! as a whole has no key, and no fingerprint where no edit bears on it. A
//! fingerprint of image bytes takes their length and CRC-32, never a copy.
//! A release without the record of a value drops it
//! ([`Carried::drop_for`]), and a material preview is also dropped where
//! the release leaves out something it shows
//! ([`Carried::drop_changed_previews`]).
//!
//! A face's plane ([`Planes`]) differs in two ways: a stream-container file
//! gives it too, and the writers of both containers use it. Its key is the
//! fingerprint itself, so that a face keeps its plane wherever an edit of the
//! model moves it, and it is compared where the face is written.
//! The stream-container writer uses no other value.
//!
//! A call that changes a [`Model`] brings the keys up to date with it: a
//! value whose owner moved, or whose fingerprint takes in something that
//! the call changed beside its owner, goes on matching; one whose owner the
//! call was asked to change does not; one whose owner is gone is dropped
//! ([`Carried::cut`], [`Model::carry`]). A material's hatch pattern counts
//! as its own content, since its preview shows it.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fmt::{self, Debug, Write};
use std::hash::{BuildHasherDefault, DefaultHasher, Hasher};
use std::sync::Arc;

use crate::archive_tree::Record;
use crate::builds::{Row, BOX_FLAG, HISTORY_BUILD, LAYER_PREVIEW, MATERIAL_THUMBNAIL, PAINT_FLAG};
use crate::features::{
    Features, HatchPattern, HatchTexture, LayerFolder, PbrMaterial, PbrTexture, RenderHatch,
};
use crate::remove::Removal;
use crate::settings::{Camera, RoValue};
use crate::{
    bounded_dictionaries, Animation, Attribute, Cut, Dictionary, GeometryRun, Layer, Material,
    MeshFace, Model, Owner, RawModel, RenderingOptions, SaveEntry, Style, Units, Watermark,
    WorkingStyle,
};

/// A hash of an owner's fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Print(u64);

impl Print {
    /// Of the `Debug` text of `fields`, which tells apart any two values
    /// of a field, `-0.0` and `0.0` included, and holds a NaN equal to
    /// itself.
    pub(crate) fn of(fields: &(impl Debug + ?Sized)) -> Print {
        struct Sink(DefaultHasher);
        impl Write for Sink {
            fn write_str(&mut self, s: &str) -> fmt::Result {
                self.0.write(s.as_bytes());
                Ok(())
            }
        }
        let mut sink = Sink(DefaultHasher::new());
        // The sink takes every write.
        let _ = write!(sink, "{fields:?}");
        Print(sink.0.finish())
    }

    /// Of a camera and the name of its owner, empty for the view's.
    fn camera(name: &str, camera: &Camera) -> Print {
        Print::of(&(name, camera))
    }

    /// Of rendering settings and the name of their owner, empty for the
    /// view's.
    fn paint(name: &str, ro: &RenderingOptions) -> Print {
        Print::of(&(name, Print::rendering(ro)))
    }

    /// Of rendering settings, as [`RenderingOptions::same_bits`] compares
    /// them.
    fn rendering(ro: &RenderingOptions) -> Print {
        let bits: Vec<_> = ro
            .values()
            .into_iter()
            .map(|(_, v)| match v {
                Some(RoValue::F64(f)) => (Some(f.to_bits()), None),
                Some(RoValue::F32(f)) => (Some(u64::from(f.to_bits())), None),
                v => (None, v),
            })
            .collect();
        Print::of(&bits)
    }
}

/// The plane `[A, B, C, D]` (inches) of each face as read, which the model
/// holds only in part: it has no offset `D`, and the stream reader
/// normalizes `[A, B, C]`. Kept under a hash of the face's persistent id,
/// vertices and normal, so that a built or edited face finds none.
#[derive(Debug, Clone, Default)]
pub(crate) struct Planes(HashMap<u64, [f64; 4], BuildHasherDefault<DefaultHasher>>);

impl Planes {
    /// Of the bits of `face`'s loops in order, as `vertices` place them.
    pub(crate) fn print(face: &MeshFace, vertices: &[[f64; 3]]) -> u64 {
        let mut hash = DefaultHasher::new();
        hash.write_u32(face.pid);
        for v in face.normal {
            hash.write_u64(v.to_bits());
        }
        for ring in std::iter::once(&face.outer).chain(&face.holes) {
            hash.write_usize(ring.len());
            for p in ring.iter().filter_map(|&i| vertices.get(i as usize)) {
                for v in p {
                    hash.write_u64(v.to_bits());
                }
            }
        }
        hash.finish()
    }

    /// The plane read for `face`, while its vertices and normal are as read.
    pub(crate) fn get(&self, face: &MeshFace, vertices: &[[f64; 3]]) -> Option<[f64; 4]> {
        if self.0.is_empty() {
            return None;
        }
        self.0.get(&Planes::print(face, vertices)).copied()
    }

    /// `print` is that of the face `plane` was read for.
    pub(crate) fn read(&mut self, print: u64, plane: [f64; 4]) {
        self.0.entry(print).or_insert(plane);
    }

    /// The face of `print` has another one, with the plane it had.
    fn follow(&mut self, print: u64, now: u64) {
        if let Some(&plane) = self.0.get(&print) {
            self.0.insert(now, plane);
        }
    }
}

/// A value beside the fingerprint of its owner as read.
#[derive(Debug, Clone)]
struct Kept<T> {
    print: Print,
    value: T,
}

/// The note for `count` dictionaries whose nested blocks hold records that
/// the model does not read and that a write leaves out.
pub(crate) fn unknown_note(count: usize) -> String {
    format!(
        "records the model does not read in the nested blocks of {count} dictionaries are left out, the blocks not being written as read"
    )
}

/// Keep the entries whose owner `now` still has the fingerprint.
fn retain<K: Ord, T>(map: &mut BTreeMap<K, Kept<T>>, now: impl Fn(&K) -> Option<Print>) {
    map.retain(|key, kept| now(key) == Some(kept.print));
}

/// Where each of the values read from a list belongs in the list as it is
/// now. `was` holds the place and fingerprint each was read with, in order of
/// place, `now` the fingerprints of the list. The values unmoved at the start
/// or, counted from the end, at the end stay there; the others pair with
/// equal fingerprints so that as many as can do so without crossing
/// ([`in_order`]), and what is left pairs in order. A value whose pair
/// crosses another has no place: a reordered list keeps nothing of what
/// changed order.
fn places(was: &[(usize, Print)], now: &[Print]) -> Vec<Option<usize>> {
    let mut out = vec![None; was.len()];
    let mut used = vec![false; now.len()];
    for (k, &(i, print)) in was.iter().enumerate() {
        if now.get(i) != Some(&print) {
            break;
        }
        out[k] = Some(i);
        used[i] = true;
    }
    let last = was.last().map_or(0, |w| w.0 + 1);
    for (k, &(i, print)) in was.iter().enumerate().rev() {
        let at = (i + now.len()).checked_sub(last);
        let Some(at) = at.filter(|&at| out[k].is_none() && !used[at] && now[at] == print) else {
            break;
        };
        out[k] = Some(at);
        used[at] = true;
    }
    for (k, at) in in_order(was, now, &out, &used) {
        out[k] = Some(at);
        used[at] = true;
    }
    // The places left, by fingerprint.
    let mut left: HashMap<u64, VecDeque<usize>> = HashMap::new();
    for (at, print) in now.iter().enumerate().filter(|&(at, _)| !used[at]) {
        left.entry(print.0).or_default().push_back(at);
    }
    for (k, &(_, print)) in was.iter().enumerate() {
        if out[k].is_none() {
            out[k] = left.get_mut(&print.0).and_then(VecDeque::pop_front);
        }
    }
    // A pair crosses another if an earlier value went further on, or a later
    // one less far.
    let mut furthest = None;
    let crossed_before: Vec<bool> = out
        .iter()
        .map(|&at| {
            let crossed = at.is_some() && furthest > at;
            furthest = furthest.max(at);
            crossed
        })
        .collect();
    let mut nearest = usize::MAX;
    for (at, crossed) in out.iter_mut().zip(crossed_before).rev() {
        if let Some(place) = *at {
            if crossed || nearest < place {
                *at = None;
            }
            nearest = nearest.min(place);
        }
    }
    out
}

/// The longest sequence of (value, place) pairs of equal fingerprint, both
/// ascending, among the values and places not yet paired: an earlier value
/// is preferred. Empty for lists too long to compare pair by pair.
fn in_order(
    was: &[(usize, Print)],
    now: &[Print],
    paired: &[Option<usize>],
    used: &[bool],
) -> Vec<(usize, usize)> {
    let values: Vec<usize> = (0..was.len()).filter(|&k| paired[k].is_none()).collect();
    let places: Vec<usize> = (0..now.len()).filter(|&at| !used[at]).collect();
    let width = places.len() + 1;
    let cells = (values.len() + 1).saturating_mul(width);
    if cells > 1 << 20 {
        return Vec::new();
    }
    let same = |i: usize, j: usize| was[values[i]].1 == now[places[j]];
    // `longest[i * width + j]`: of the values from `i` and places from `j`.
    let mut longest = vec![0u32; cells];
    for i in (0..values.len()).rev() {
        for j in (0..places.len()).rev() {
            longest[i * width + j] = if same(i, j) {
                longest[(i + 1) * width + j + 1] + 1
            } else {
                longest[(i + 1) * width + j].max(longest[i * width + j + 1])
            };
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < values.len() && j < places.len() {
        if same(i, j) {
            pairs.push((values[i], places[j]));
            (i, j) = (i + 1, j + 1);
        } else if longest[(i + 1) * width + j] >= longest[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

/// The owner of a camera or of rendering settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Site {
    View,
    Scene(usize),
    Definition(usize),
}

/// A style document: a saved style's, by its index, or (`None`) that of
/// the current settings (`<name>_1`), whose watermarks are the model's.
pub(crate) type Document = Option<usize>;

/// A material's `<n0:AttributeDictionaries>` block as read.
#[derive(Debug, Clone)]
pub(crate) struct MaterialBlock {
    /// The block as it stood, written again while the material at its
    /// index has the dictionaries it reads as. `None` when it cannot be
    /// written back.
    pub(crate) text: Option<String>,
    /// Values of the block that are not in the model's dictionaries.
    pub(crate) unread: usize,
    /// How many of the material's dictionaries are the block's; any after
    /// them are its record's.
    pub(crate) held: usize,
}

/// What a watermark's `<n0:image>` says beyond the model.
#[derive(Debug, Clone)]
pub(crate) struct WatermarkImage {
    pub(crate) file_name: Option<String>,
    pub(crate) id: Option<u32>,
}

/// What a textured material's XML says of its image.
#[derive(Debug, Clone)]
pub(crate) struct ImageSource {
    /// The entry the path names, in this material's folder or another's.
    pub(crate) path: String,
    pub(crate) file_name: String,
    /// The path is in the material's own folder.
    pub(crate) own: bool,
}

/// Values of a material's XML that the model has no place for.
#[derive(Debug, Clone)]
pub(crate) struct MaterialSource {
    /// The unused `trans`, where it is not the 1 written without one.
    pub(crate) trans: Option<f64>,
    pub(crate) image: Option<ImageSource>,
}

/// A material's source beside the image read with it.
#[derive(Debug, Clone)]
struct ReadSource {
    source: MaterialSource,
    image: Option<(usize, u32)>,
}

/// The name of a material, which its source belongs to: the paths are
/// those read, whatever becomes of the images.
fn name_print(material: &Material) -> Print {
    let (Material::Solid { name, .. } | Material::Textured { name, .. }) = material;
    Print::of(name)
}

/// Of the image a textured material holds.
fn material_image_print(material: &Material) -> Option<(usize, u32)> {
    match material {
        Material::Textured { image_bytes, .. } => image_bytes.as_deref().map(image_print),
        Material::Solid { .. } => None,
    }
}

/// The kind of an owner and what tells it from another of its kind.
type OwnerPrint = (String, Option<Print>);

/// The [`OwnerPrint`] of each owner asked for, taken once.
#[derive(Default)]
struct OwnerPrints(HashMap<Owner, OwnerPrint>);

impl OwnerPrints {
    fn of(&mut self, model: &RawModel, owner: Owner) -> &OwnerPrint {
        self.0.entry(owner).or_insert_with(|| {
            let mut kind = format!("{owner:?}");
            kind.truncate(kind.find('(').unwrap_or(kind.len()));
            (kind, owner_identity(model, owner))
        })
    }
}

/// The dictionaries of an owner as a print takes them: cut at the nesting
/// limit, with what the cut leaves out. A tree nested past the limit is none
/// that was read, and the stack a print needs does not grow with its depth.
type Printed = (Vec<Dictionary>, Cut);

/// What the nested block of a dictionary belongs to: the dictionary and its
/// owner. Its own flag is stored beside the block (`0x36b7`), not in it, so
/// a change to the flag alone keeps the block.
fn nested_print((kind, identity): &OwnerPrint, dictionary: &Dictionary) -> Print {
    let (mut own, cut) = bounded_dictionaries([dictionary]);
    own.iter_mut().for_each(|d| d.flag = 0);
    Print::of(&(kind, identity, own, cut))
}

/// The dictionaries of each owner, in the order the model holds them.
fn by_owner(model: &RawModel) -> HashMap<Owner, Vec<&Dictionary>> {
    let mut held: HashMap<Owner, Vec<&Dictionary>> = HashMap::new();
    for a in &model.dictionaries {
        held.entry(a.owner).or_default().extend(&a.dictionaries);
    }
    held
}

/// The persistent id, name or guid of an owner, so that a block does not
/// follow its index to another one. An owner without any of them is taken
/// with every field and the length of its list, and a change to either
/// gives up the block. `None` for the model's settings and lists, of which
/// there is one each.
fn owner_identity(model: &RawModel, owner: Owner) -> Option<Print> {
    fn entity<T: Debug>(list: &[T], index: usize, pid: impl Fn(&T) -> u32) -> Option<Print> {
        let x = list.get(index)?;
        Some(match pid(x) {
            0 => Print::of(&(x, list.len())),
            id => Print::of(&id),
        })
    }
    // A list of a run, beside the run's definition.
    let placed = |r: usize, id: &dyn Fn(&GeometryRun) -> Option<Print>| {
        let run = model.geometry.get(r)?;
        Some(Print::of(&(run.def_index, id(run))))
    };
    match owner {
        Owner::Material(i) => model.materials.get(i).map(name_print),
        Owner::Layer(i) => model.layers.get(i).map(|l| Print::of(&l.name)),
        Owner::Definition(i) => model.definitions.get(i).map(|d| {
            let len = d.guid.is_empty().then_some(model.definitions.len());
            Print::of(&(&d.name, &d.guid, len))
        }),
        Owner::Scene(i)
        | Owner::SceneRendering(i)
        | Owner::SceneShadowInfo(i)
        | Owner::SceneAxes(i) => model.scenes.get(i).map(|s| Print::of(&s.name)),
        Owner::Style(i) => model.styles.get(i).map(|s| Print::of(&(&s.name, &s.guid))),
        Owner::HatchPattern(i) => model
            .features
            .hatch_patterns
            .get(i)
            .map(|p| Print::of(&p.name)),
        Owner::LayerFolder(i) => {
            let mut all = Vec::new();
            pre_order(&model.features.layer_folders, &mut all);
            all.get(i).map(|f| Print::of(&(f, all.len())))
        }
        Owner::Face(r, i) => placed(r, &|run| entity(&run.mesh.faces, i, |x| x.pid)),
        Owner::Edge(r, i) => placed(r, &|run| entity(&run.mesh.edges, i, |x| x.pid)),
        Owner::Vertex(r, i) => placed(r, &|run| {
            let m = &run.mesh;
            Some(match m.vertex_pids.get(i) {
                Some(&id) if id != 0 => Print::of(&id),
                _ => Print::of(&(m.vertices.get(i)?, m.vertices.len())),
            })
        }),
        Owner::Curve(r, i) => placed(r, &|run| entity(&run.curves, i, |x| x.pid)),
        Owner::Instance(r, i) => placed(r, &|run| entity(&run.placed, i, |x| x.pid)),
        Owner::Image(r, i) => placed(r, &|run| entity(&run.images, i, |x| x.pid)),
        Owner::SectionPlane(r, i) => placed(r, &|run| entity(&run.sections, i, |x| x.pid)),
        Owner::GuidePoint(r, i) => placed(r, &|run| entity(&run.guide_points, i, |x| x.pid)),
        Owner::Polyline(r, i) => placed(r, &|run| entity(&run.polylines, i, |x| x.pid)),
        Owner::Guide(i) => entity(&model.guides, i, |x| x.pid),
        Owner::Text(i) => entity(&model.texts, i, |x| x.pid),
        Owner::Dimension(i) => entity(&model.dimensions, i, |x| x.pid),
        Owner::RadialDimension(i) => entity(&model.radial_dimensions, i, |x| x.pid),
        // A line style's place is its identity: the stock styles are fixed.
        Owner::LineStyle(_)
        | Owner::Model
        | Owner::RenderingOptions
        | Owner::CurrentStyle
        | Owner::Axes
        | Owner::ShadowInfo
        | Owner::Materials
        | Owner::Layers
        | Owner::Definitions
        | Owner::Scenes
        | Owner::Styles
        | Owner::LineStyles
        | Owner::HatchPatterns
        | Owner::Environments => None,
    }
}

/// The layer folders, a folder before its own, as `Owner::LayerFolder`
/// numbers them.
fn pre_order<'a>(list: &'a [LayerFolder], out: &mut Vec<&'a LayerFolder>) {
    for f in list {
        out.push(f);
        pre_order(&f.folders, out);
    }
}

/// A material's name and dictionaries, which its block belongs to.
fn material_print(material: &Material, dictionaries: &Printed) -> Print {
    let (Material::Solid { name, .. } | Material::Textured { name, .. }) = material;
    Print::of(&(name, dictionaries))
}

/// What a material's preview shows: every field of the material and of its
/// entries in the features, and its dictionaries. Image bytes go by their
/// length and CRC-32.
fn material_preview_print(
    material: &Material,
    dictionaries: &Printed,
    features: &Features,
    index: usize,
) -> Print {
    let (pbr, hatch) = material_features(features, index, false);
    let own = match material {
        Material::Solid {
            name,
            rgba,
            opacity,
            colorize_type,
        } => Print::of(&(name, rgba, opacity, colorize_type)),
        Material::Textured {
            name,
            texture,
            applied_size_in,
            jpeg_quality,
            image_bytes,
            avg_rgba,
            colorized,
            texture_avg_rgba,
            colorize_type,
            opacity,
        } => {
            let colour = (avg_rgba, texture_avg_rgba, colorized, colorize_type);
            let image = image_bytes.as_deref().map(image_print);
            Print::of(&(
                name,
                colour,
                opacity,
                texture,
                applied_size_in,
                jpeg_quality,
                image,
            ))
        }
    };
    Print::of(&(own, pbr, hatch, dictionaries))
}

/// The entries of the material at `index` in the features: its physically
/// based properties, and the content of its hatch pattern, which the
/// pattern's place in the list is no part of. With `content_only`, without
/// properties that hold nothing but what the application records about a
/// plain material (`pbrPromoState`, the unused `trans`).
fn material_features(
    features: &Features,
    index: usize,
    content_only: bool,
) -> (Vec<Print>, Vec<Option<Print>>) {
    let pbr = features
        .material_pbr
        .iter()
        .filter(|(m, p)| *m == index && (!content_only || p.has_content()))
        .map(|(_, p)| pbr_print(p))
        .collect();
    let hatch = features
        .material_hatch
        .iter()
        .filter(|(m, _)| *m == index)
        .map(|&(_, h)| features.hatch_patterns.get(h).map(hatch_print))
        .collect();
    (pbr, hatch)
}

/// What a hatch pattern draws. The path of its `.pat` file and its own
/// preview are no part of that; a new field does not compile until it is
/// taken or passed over here.
fn hatch_print(p: &HatchPattern) -> Print {
    let HatchPattern {
        name,
        color,
        x_scale,
        y_scale,
        rotation,
        pat_name: _,
        lines,
        texture,
        thumbnail: _,
    } = p;
    let texture = texture
        .as_ref()
        .map(|HatchTexture { png, .. }| image_print(png));
    Print::of(&(name, color, x_scale, y_scale, rotation, lines, texture))
}

/// Of physically based properties, every field: a new one does not compile
/// until it is taken here.
fn pbr_print(p: &PbrMaterial) -> Print {
    let PbrMaterial {
        workflow,
        promo_state,
        trans_unused,
        enable_metalness,
        enable_roughness,
        enable_normal,
        enable_occlusion,
        roughness_texture_invert,
        metallic_factor,
        roughness_factor,
        normal_map_style,
        normal_scale,
        occlusion_strength,
        base_color_factor,
        scale,
        metallic,
        roughness,
        normal,
        occlusion,
        other_material_attrs,
        other_pbr_attrs,
        other_elements,
    } = p;
    let slots = [metallic, roughness, normal, occlusion].map(|slot| {
        slot.as_ref().map(
            |PbrTexture {
                 id,
                 path,
                 file_name,
                 png,
                 other_attrs,
             }| { Print::of(&(id, path, file_name, image_print(png), other_attrs)) },
        )
    });
    let flags = (
        enable_metalness,
        enable_roughness,
        enable_normal,
        enable_occlusion,
        roughness_texture_invert,
    );
    let factors = (
        metallic_factor,
        roughness_factor,
        normal_map_style,
        normal_scale,
        occlusion_strength,
        base_color_factor,
        scale,
    );
    let others = (other_material_attrs, other_pbr_attrs, other_elements);
    Print::of(&(
        workflow,
        promo_state,
        trans_unused,
        flags,
        factors,
        slots,
        others,
    ))
}

/// Of image bytes: their length and CRC-32.
fn image_print(bytes: &[u8]) -> (usize, u32) {
    (bytes.len(), crate::zip::crc32(bytes))
}

/// What a watermark's image file name belongs to: the watermark's name and
/// image and, in a saved style, the style's guid, since the styles of a
/// model commonly hold the same watermark.
fn watermark_print(guid: Option<&str>, watermark: &Watermark) -> Print {
    let image = watermark.image_bytes.as_deref().map(image_print);
    Print::of(&(guid, &watermark.name, image))
}

/// What the text of a saved style's record belongs to.
fn style_text_print(style: &Style) -> Print {
    Print::of(&(&style.guid, &style.description))
}

/// What the text of the current-settings record belongs to: the active
/// style and the description of the current settings.
fn current_text_print(
    styles: &[Style],
    active: Option<usize>,
    features: &Features,
) -> Option<Print> {
    let index = active?;
    let style = styles.get(index)?;
    let description = features
        .current_style
        .as_ref()
        .map_or(&style.description, |c| &c.description);
    Some(Print::of(&(index, &style.guid, description)))
}

/// What the preview of a layer's color material shows.
fn layer_preview_print(layer: &Layer) -> Print {
    Print::of(&(&layer.name, layer.rgba))
}

/// The attributes, units and animation of a model, which the option sets
/// hold between them.
fn options_print(attributes: &[Attribute], units: &Units, animation: &Animation) -> Print {
    Print::of(&(attributes, units, animation))
}

/// Hashed the same way in every map, so that two reads of a file hold the
/// blocks in one order.
type NestedBlocks = HashMap<(Owner, usize), Kept<NestedBlock>, BuildHasherDefault<DefaultHasher>>;

/// A dictionary's nested block as read.
#[derive(Debug, Clone)]
pub(crate) struct NestedBlock {
    pub(crate) payload: Vec<u8>,
    /// It holds records that the dictionary's children do not.
    pub(crate) unknown: bool,
    /// It matches, and its fingerprint is to be taken anew when the change
    /// under way is done ([`Model::carry`]).
    loose: bool,
}

/// What reading a file keeps for writing it again. Not API: see
/// [`RawModel::carried`](crate::RawModel::carried).
#[doc(hidden)]
#[derive(Debug, Clone, Default)]
pub struct Carried {
    /// The face planes (§5.2, §16.4 `0x0dad`), shared by the copies a writer
    /// takes.
    planes: Arc<Planes>,
    /// The current-settings style document beside the settings read with
    /// it.
    working: Option<Box<WorkingStyle>>,
    /// The names of the styles read with their style documents.
    documented: Vec<String>,
    /// The camera byte `0x34ce` (§16.9), where it is not 0.
    cameras: BTreeMap<Site, Kept<u8>>,
    /// The paint-tool flag `0x7382` (§16.10), where it is not 0.
    paint_flags: BTreeMap<Site, Kept<u8>>,
    /// The strings `0x6a`, `0x6b`, `0x6c` and `0x6e` of `meta.dat`
    /// (§16.1).
    meta_strings: [Vec<u8>; 4],
    /// The option sets `0x61aa` (§16.12) in file order, each beside its
    /// name; the fingerprint is of the model's options.
    option_sets: Option<Kept<Vec<(String, Record)>>>,
    /// The color `0x407b` of each line style, in list order (§16.14).
    line_colours: Vec<[u8; 4]>,
    /// The save-history entries read without a number `0xcd` (§16.27),
    /// which [`SaveEntry::build`] cannot tell from 0.
    unnumbered: BTreeMap<usize, Kept<()>>,
    /// The dictionary block of each material's document.
    material_blocks: BTreeMap<usize, Kept<MaterialBlock>>,
    /// The preview (`0x32ce`, §16.6) of each material that has one.
    material_previews: BTreeMap<usize, Kept<Vec<u8>>>,
    /// The preview of each layer's color material that has one.
    layer_previews: BTreeMap<usize, Kept<Vec<u8>>>,
    /// The active style's own settings as read, for the modified flag
    /// (§16.14), by its index; the fingerprint is its guid.
    active_style: BTreeMap<usize, Kept<RenderingOptions>>,
    /// The `file_name` and `id` of each watermark image of a style document
    /// (§16.14), by document and place in its list.
    watermark_images: BTreeMap<(Document, usize), Kept<WatermarkImage>>,
    /// The items of each style document that hold a color as variant type
    /// 5 (§16.14); the fingerprint is the style's guid.
    old_colours: BTreeMap<Document, Kept<BTreeSet<u32>>>,
    /// The text `0x6b6e` of each saved style record that has one.
    style_texts: BTreeMap<usize, Kept<String>>,
    /// The text `0x6b6e` of the current-settings record (`0x697b`).
    current_text: Option<Kept<String>>,
    /// The payload of the nested block (`0x36b0`, §16.8) of a dictionary,
    /// by its owner and its place in the owner's dictionaries.
    nested: NestedBlocks,
    /// What each material's XML says beyond the model.
    material_sources: BTreeMap<usize, Kept<ReadSource>>,
    /// The name of the material whose folder each slot path read as a whole
    /// entry name lies in (§16.20), by the path.
    slot_owners: Arc<BTreeMap<String, String>>,
}

/// The dictionaries of the material at `index`.
fn material_dictionaries(model: &RawModel, index: usize) -> Printed {
    bounded_dictionaries(
        model
            .dictionaries
            .iter()
            .filter(|a| a.owner == Owner::Material(index))
            .flat_map(|a| &a.dictionaries),
    )
}

// ---- reading
impl Carried {
    pub(crate) fn read_styles(&mut self, documented: Vec<String>, working: Option<WorkingStyle>) {
        self.documented = documented;
        self.working = working.map(Box::new);
    }

    /// `name` is that of the scene or definition the camera belongs to.
    pub(crate) fn read_camera(&mut self, site: Site, name: &str, camera: &Camera, byte: u8) {
        if byte != 0 {
            let print = Print::camera(name, camera);
            self.cameras.insert(site, Kept { print, value: byte });
        }
    }

    /// `name` is that of the scene the settings belong to.
    pub(crate) fn read_paint_flag(
        &mut self,
        site: Site,
        name: &str,
        ro: &RenderingOptions,
        byte: u8,
    ) {
        if byte != 0 {
            let print = Print::paint(name, ro);
            self.paint_flags.insert(site, Kept { print, value: byte });
        }
    }

    pub(crate) fn read_slot_owners(&mut self, owners: BTreeMap<String, String>) {
        self.slot_owners = Arc::new(owners);
    }

    pub(crate) fn read_planes(&mut self, planes: Planes) {
        self.planes = Arc::new(planes);
    }

    pub(crate) fn read_meta_strings(&mut self, strings: [Vec<u8>; 4]) {
        self.meta_strings = strings;
    }

    /// `attributes`, `units` and `animation` are what was read, from
    /// these sets among others.
    pub(crate) fn read_option_sets(
        &mut self,
        sets: Vec<(String, Record)>,
        attributes: &[Attribute],
        units: &Units,
        animation: &Animation,
    ) {
        if !sets.is_empty() {
            let print = options_print(attributes, units, animation);
            self.option_sets = Some(Kept { print, value: sets });
        }
    }

    pub(crate) fn read_line_colours(&mut self, colours: Vec<[u8; 4]>) {
        self.line_colours = colours;
    }

    pub(crate) fn read_unnumbered(&mut self, index: usize, entry: &SaveEntry) {
        let print = Print::of(entry);
        self.unnumbered.insert(index, Kept { print, value: () });
    }

    /// The nested blocks of the dictionaries of `model`, each by its owner
    /// and the dictionary's place among the owner's.
    pub(crate) fn read_dictionaries(
        &mut self,
        model: &RawModel,
        blocks: Vec<(Owner, usize, Vec<u8>, bool)>,
    ) {
        let mut prints = OwnerPrints::default();
        let held = by_owner(model);
        for (owner, index, payload, unknown) in blocks {
            if let Some(d) = held.get(&owner).and_then(|d| d.get(index)) {
                let print = nested_print(prints.of(model, owner), d);
                let value = NestedBlock {
                    payload,
                    unknown,
                    loose: false,
                };
                self.nested.insert((owner, index), Kept { print, value });
            }
        }
    }

    pub(crate) fn read_material_source(
        &mut self,
        index: usize,
        material: &Material,
        source: MaterialSource,
    ) {
        let print = name_print(material);
        let image = material_image_print(material);
        self.material_sources.insert(
            index,
            Kept {
                print,
                value: ReadSource { source, image },
            },
        );
    }

    /// `dictionaries` are those the block reads as.
    pub(crate) fn read_material_block(
        &mut self,
        index: usize,
        material: &Material,
        dictionaries: &[Dictionary],
        block: MaterialBlock,
    ) {
        let print = material_print(material, &bounded_dictionaries(dictionaries));
        self.material_blocks.insert(
            index,
            Kept {
                print,
                value: block,
            },
        );
    }

    /// `dictionaries` are those of the material, and `features` those of
    /// the model it was read from.
    pub(crate) fn read_material_preview(
        &mut self,
        index: usize,
        material: &Material,
        dictionaries: &[Dictionary],
        features: &Features,
        jpeg: Vec<u8>,
    ) {
        let dictionaries = bounded_dictionaries(dictionaries);
        let print = material_preview_print(material, &dictionaries, features, index);
        self.material_previews
            .insert(index, Kept { print, value: jpeg });
    }

    pub(crate) fn read_layer_preview(&mut self, index: usize, layer: &Layer, jpeg: Vec<u8>) {
        let print = layer_preview_print(layer);
        self.layer_previews
            .insert(index, Kept { print, value: jpeg });
    }

    /// `watermark` is the one at `index` of the list of `document`; `guid`
    /// is that of a saved style, `None` for the current settings.
    pub(crate) fn read_watermark_image(
        &mut self,
        document: Document,
        guid: Option<&str>,
        index: usize,
        watermark: &Watermark,
        image: WatermarkImage,
    ) {
        let print = watermark_print(guid, watermark);
        self.watermark_images.insert(
            (document, index),
            Kept {
                print,
                value: image,
            },
        );
    }

    /// `guid` is that of the style the document belongs to.
    pub(crate) fn read_old_colours(&mut self, document: Document, guid: &str, ids: BTreeSet<u32>) {
        if !ids.is_empty() {
            let print = Print::of(guid);
            self.old_colours
                .insert(document, Kept { print, value: ids });
        }
    }

    /// `style` is the one at `index`, and `text` that of its record.
    pub(crate) fn read_style_text(&mut self, index: usize, style: &Style, text: String) {
        if !text.is_empty() {
            let print = style_text_print(style);
            self.style_texts.insert(index, Kept { print, value: text });
        }
    }

    pub(crate) fn read_current_text(
        &mut self,
        styles: &[Style],
        active: Option<usize>,
        features: &Features,
        text: String,
    ) {
        if let Some(print) = current_text_print(styles, active, features) {
            if !text.is_empty() {
                self.current_text = Some(Kept { print, value: text });
            }
        }
    }

    pub(crate) fn read_active_style(
        &mut self,
        index: usize,
        guid: &str,
        settings: RenderingOptions,
    ) {
        let print = Print::of(guid);
        self.active_style.insert(
            index,
            Kept {
                print,
                value: settings,
            },
        );
    }
}

// ---- following a change

/// Give the values of a map the keys `to` says; `None` drops one.
fn rekey<K: Ord, T>(map: &mut BTreeMap<K, T>, to: impl Fn(K) -> Option<K>) {
    let held = std::mem::take(map).into_iter();
    *map = held.filter_map(|(k, v)| Some((to(k)?, v))).collect();
}

/// Whether the fingerprint of an owner takes in more than an id or a name:
/// every field, or the length of its list.
fn is_fragile(model: &RawModel, owner: Owner) -> bool {
    match owner {
        Owner::LayerFolder(_) => true,
        Owner::Definition(i) => model.definitions.get(i).is_some_and(|d| d.guid.is_empty()),
        _ => crate::ids::pid_at(model, owner) == Some(0),
    }
}

impl Carried {
    /// Whether the text of the current-settings record matches.
    pub(crate) fn has_current_text(&self, model: &RawModel) -> bool {
        self.current_text.as_ref().is_some_and(|k| {
            Some(k.print) == current_text_print(&model.styles, model.active_style, &model.features)
        })
    }

    /// Key what was read of the current view's watermarks by where they are
    /// now, before one is removed. What has no place keeps its key.
    pub(crate) fn place_watermarks(&mut self, list: &[Watermark]) {
        let mut read = Vec::new();
        self.watermark_images.retain(|&(document, i), kept| {
            if document.is_none() {
                read.push((i, kept.clone()));
            }
            document.is_some()
        });
        let now: Vec<Print> = list.iter().map(|w| watermark_print(None, w)).collect();
        let was: Vec<(usize, Print)> = read.iter().map(|(i, k)| (*i, k.print)).collect();
        let mut unplaced = Vec::new();
        for ((i, kept), place) in read.into_iter().zip(places(&was, &now)) {
            match place {
                Some(place) => drop(self.watermark_images.insert((None, place), kept)),
                None if i < now.len() => unplaced.push((i, kept)),
                None => {}
            }
        }
        for (i, kept) in unplaced {
            self.watermark_images.entry((None, i)).or_insert(kept);
        }
    }

    /// `taken` was taken out of a model, which is `model` now: the values
    /// of what is gone are dropped, the others move with their owners.
    /// `styles` are the names of the styles that are gone, `active` says
    /// that the active one is among them, and `text` that the text of the
    /// current settings matched before.
    pub(crate) fn cut(
        &mut self,
        taken: &Removal,
        model: &RawModel,
        styles: &[String],
        active: bool,
        text: bool,
    ) {
        // Most removals take out entities of a container alone.
        if !taken.scenes.is_empty() || !taken.definitions.is_empty() {
            let site = |site: Site| {
                Some(match site {
                    Site::View => Site::View,
                    Site::Scene(i) => Site::Scene(taken.scenes.moved(i)?),
                    Site::Definition(i) => Site::Definition(taken.definitions.moved(i)?),
                })
            };
            rekey(&mut self.cameras, site);
            rekey(&mut self.paint_flags, site);
        }
        if !taken.materials.is_empty() {
            let material = |i| taken.materials.moved(i);
            rekey(&mut self.material_blocks, material);
            rekey(&mut self.material_previews, material);
            rekey(&mut self.material_sources, material);
        }
        if !taken.layers.is_empty() {
            rekey(&mut self.layer_previews, |i| taken.layers.moved(i));
        }
        if !taken.styles.is_empty() || !taken.watermarks.is_empty() {
            let style = |i| taken.styles.moved(i);
            let document = |d: Document| match d {
                None => Some(None),
                Some(i) => style(i).map(Some),
            };
            rekey(&mut self.active_style, style);
            rekey(&mut self.style_texts, style);
            rekey(&mut self.old_colours, document);
            rekey(&mut self.watermark_images, |(d, i)| match d {
                None => Some((None, taken.watermarks.moved(i)?)),
                Some(_) => Some((document(d)?, i)),
            });
        }
        if active {
            // Both belong to the active style.
            self.current_text = None;
            self.old_colours.remove(&None);
        } else if text {
            let now = current_text_print(&model.styles, model.active_style, &model.features);
            if let (Some(kept), Some(now)) = (&mut self.current_text, now) {
                kept.print = now;
            }
        }
        // Of two styles with one name the other may be the one read.
        self.documented
            .retain(|n| !styles.contains(n) || model.styles.iter().any(|s| s.name == *n));
        self.move_nested(|owner| taken.owner(owner));
    }

    /// Give the nested blocks the owners `to` says; `None` drops one.
    pub(crate) fn move_nested(&mut self, to: impl Fn(Owner) -> Option<Owner>) {
        let held = std::mem::take(&mut self.nested).into_iter();
        self.nested = held
            .filter_map(|((owner, index), kept)| Some(((to(owner)?, index), kept)))
            .collect();
    }

    /// Of the dictionaries of `owner`, those at `gone` (ascending) were
    /// taken out and `left` are left.
    pub(crate) fn cut_dictionaries(&mut self, owner: Owner, gone: &[usize], left: usize) {
        if !self.nested.keys().any(|k| k.0 == owner) {
            return;
        }
        let held = std::mem::take(&mut self.nested).into_iter();
        self.nested = held
            .filter_map(|((o, i), kept)| {
                if o != owner {
                    return Some(((o, i), kept));
                }
                let i = gone.binary_search(&i).err().map(|n| i - n)?;
                (i < left).then_some(((o, i), kept))
            })
            .collect();
    }

    /// The nested blocks that match and are not loose yet, of the owners
    /// `pick` takes.
    fn matching_nested(
        &self,
        model: &RawModel,
        pick: impl Fn(Owner) -> bool,
    ) -> Vec<(Owner, usize)> {
        let mut picked: Vec<_> = (self.nested.iter())
            .filter(|(key, kept)| !kept.value.loose && pick(key.0))
            .collect();
        if picked.is_empty() {
            return Vec::new();
        }
        let mut prints = OwnerPrints::default();
        let held = by_owner(model);
        picked.retain(|(&(owner, index), kept)| {
            let d = held.get(&owner).and_then(|d| d.get(index));
            d.is_some_and(|d| nested_print(prints.of(model, owner), d) == kept.print)
        });
        picked.into_iter().map(|(&key, _)| key).collect()
    }

    /// Take the fingerprints of the loose blocks anew.
    fn settle_nested(&mut self, model: &RawModel) {
        let mut prints = OwnerPrints::default();
        let held = by_owner(model);
        for (&(owner, index), kept) in self.nested.iter_mut().filter(|x| x.1.value.loose) {
            kept.value.loose = false;
            if let Some(d) = held.get(&owner).and_then(|d| d.get(index)) {
                kept.print = nested_print(prints.of(model, owner), d);
            }
        }
    }

    /// Whether the option sets match.
    pub(crate) fn has_option_sets(&self, model: &RawModel) -> bool {
        let now = || options_print(&model.attributes, &model.units, &model.animation);
        self.option_sets.as_ref().is_some_and(|k| k.print == now())
    }

    /// The attributes changed beside what a call was asked to change.
    pub(crate) fn keep_option_sets(&mut self, model: &RawModel) {
        if let Some(kept) = &mut self.option_sets {
            kept.print = options_print(&model.attributes, &model.units, &model.animation);
        }
    }

    /// A style named `old` is named `new`; `shared` where another one still
    /// has the old name.
    pub(crate) fn rename_style(&mut self, old: &str, new: &str, shared: bool) {
        if let Some(at) = self.documented.iter().position(|n| n == old) {
            if shared {
                self.documented.push(new.into());
            } else {
                self.documented[at] = new.into();
            }
        }
    }

    /// The material at `position` of `materials`, which hold its old name
    /// `old` still, gets the name `new`.
    pub(crate) fn rename_material(
        &mut self,
        materials: &[Material],
        position: usize,
        old: &str,
        new: &str,
    ) {
        if !self.slot_owners.values().any(|n| n == old) {
            return;
        }
        // Of several materials with one name, the folder tells which is
        // meant.
        let mut named = materials.iter().map(crate::edit::material_name);
        let shared = named.by_ref().filter(|n| *n == old).nth(1).is_some();
        let folder = shared.then(|| {
            let mut names = crate::archive_build::FolderNames::default();
            crate::archive_build::material_folders(materials, &mut names).swap_remove(position)
        });
        for (path, owner) in Arc::make_mut(&mut self.slot_owners) {
            let within = |f: &String| {
                let rest = path.strip_prefix("materials/");
                rest.and_then(|r| r.strip_prefix(f.as_str()))
                    .is_some_and(|r| r.starts_with('/'))
            };
            if owner == old && folder.as_ref().is_none_or(within) {
                *owner = new.into();
            }
        }
    }

    /// The face of the fingerprint `print` ([`Planes::print`]) has the
    /// fingerprint `now`.
    pub(crate) fn follow_plane(&mut self, print: u64, now: u64) {
        if self.planes.0.contains_key(&print) {
            Arc::make_mut(&mut self.planes).follow(print, now);
        }
    }
}

impl Model {
    /// Make a change after which every nested block that matched still
    /// does, whatever of its owner's fields or list the change bears on.
    /// The change moves the keys of owners that move itself
    /// ([`Carried::move_nested`]).
    pub(crate) fn carry<R>(&mut self, change: impl FnOnce(&mut Model) -> R) -> R {
        self.carry_of(is_fragile, change)
    }

    /// As [`carry`](Self::carry), for a call asked to change `owner`: its
    /// blocks match only if they do so by themselves.
    pub(crate) fn carry_but<R>(&mut self, owner: Owner, change: impl FnOnce(&mut Model) -> R) -> R {
        self.carry_of(|m, o| o != owner && is_fragile(m, o), change)
    }

    /// As [`carry`](Self::carry), for a change of the persistent id of
    /// `owner`; a face keeps its plane too.
    pub(crate) fn carry_id<R>(&mut self, owner: Owner, change: impl FnOnce(&mut Model) -> R) -> R {
        let print = |m: &RawModel| match owner {
            Owner::Face(r, i) => {
                let mesh = &m.geometry.get(r)?.mesh;
                Some(Planes::print(mesh.faces.get(i)?, &mesh.vertices))
            }
            _ => None,
        };
        let was = print(&self.raw);
        let out = self.carry_of(|m, o| o == owner || is_fragile(m, o), change);
        if let (Some(was), Some(now)) = (was, print(&self.raw)) {
            if was != now && !self.raw.carried.planes.0.is_empty() {
                self.raw.carried.follow_plane(was, now);
            }
        }
        out
    }

    fn carry_of<R>(
        &mut self,
        pick: impl Fn(&RawModel, Owner) -> bool,
        change: impl FnOnce(&mut Model) -> R,
    ) -> R {
        let raw = &*self.raw;
        if raw.carried.nested.is_empty() {
            return change(self);
        }
        let loose = raw.carried.matching_nested(raw, |o| pick(raw, o));
        if !loose.is_empty() {
            let raw = &mut *self.raw;
            for key in loose {
                if let Some(kept) = raw.carried.nested.get_mut(&key) {
                    kept.value.loose = true;
                }
            }
        }
        // A change within a change leaves the settling to the outer one.
        let outer = !std::mem::replace(&mut self.tables.carrying, true);
        let out = change(self);
        if outer {
            self.tables.carrying = false;
            if (self.raw.carried.nested.values()).any(|k| k.value.loose) {
                self.edit_carried(|carried, m| carried.settle_nested(m));
            }
        }
        out
    }

    /// Change what is carried beside the model it is carried for.
    pub(crate) fn edit_carried<R>(&mut self, f: impl FnOnce(&mut Carried, &RawModel) -> R) -> R {
        let raw = &mut *self.raw;
        let mut carried = std::mem::take(&mut raw.carried);
        let out = f(&mut carried, raw);
        raw.carried = carried;
        out
    }
}

// ---- checking

impl Carried {
    /// Whether every position a kept value is keyed by is one the model
    /// holds; whether its owner is still as read is not asked.
    pub(crate) fn check_positions(&self, model: &RawModel) -> Result<(), String> {
        fn within<'a>(
            keys: impl Iterator<Item = &'a usize>,
            len: usize,
            what: &str,
        ) -> Result<(), String> {
            for &i in keys {
                if i >= len {
                    return Err(format!("carried {what} is keyed {i}, past a list of {len}"));
                }
            }
            Ok(())
        }
        let (materials, styles) = (model.materials.len(), model.styles.len());
        for site in self.cameras.keys().chain(self.paint_flags.keys()) {
            match site {
                Site::View => {}
                Site::Scene(i) => within([i].into_iter(), model.scenes.len(), "scene camera")?,
                Site::Definition(i) => within(
                    std::iter::once(i),
                    model.definitions.len(),
                    "definition camera",
                )?,
            }
        }
        within(self.material_blocks.keys(), materials, "material block")?;
        within(self.material_previews.keys(), materials, "material preview")?;
        within(self.material_sources.keys(), materials, "material source")?;
        within(
            self.layer_previews.keys(),
            model.layers.len(),
            "layer preview",
        )?;
        within(self.active_style.keys(), styles, "active style")?;
        within(self.style_texts.keys(), styles, "style text")?;
        within(
            self.unnumbered.keys(),
            model.save_history.len(),
            "save number",
        )?;
        let documents = self.old_colours.keys();
        let documents = documents.chain(self.watermark_images.keys().map(|k| &k.0));
        within(documents.flatten(), styles, "style document")?;
        for &(owner, position) in self.nested.keys() {
            let held: usize = model
                .dictionaries
                .iter()
                .filter(|a| a.owner == owner)
                .map(|a| a.dictionaries.len())
                .sum();
            if position >= held {
                return Err(format!(
                    "carried nested block {position} of {owner:?}, which holds {held} dictionaries"
                ));
            }
        }
        Ok(())
    }
}

// ---- writing

impl Carried {
    /// What of this holds for `model`: the values whose owner is as read.
    /// The current-settings document is compared where it is written
    /// ([`unedited`](Self::unedited)).
    pub(crate) fn matching(&self, model: &RawModel) -> Carried {
        let mut c = self.clone();
        retain(&mut c.cameras, |site| {
            let (name, camera) = match *site {
                Site::View => ("", model.camera.as_ref()),
                Site::Scene(i) => {
                    let s = model.scenes.get(i)?;
                    (s.name.as_str(), s.camera.as_ref())
                }
                Site::Definition(i) => {
                    let d = model.definitions.get(i)?;
                    (d.name.as_str(), d.thumbnail_camera.as_ref())
                }
            };
            camera.map(|c| Print::camera(name, c))
        });
        retain(&mut c.paint_flags, |site| {
            let (name, ro) = match *site {
                Site::View => ("", model.rendering.as_ref()),
                Site::Scene(i) => {
                    let s = model.scenes.get(i)?;
                    (s.name.as_str(), s.rendering.as_ref())
                }
                Site::Definition(_) => return None,
            };
            ro.map(|r| Print::paint(name, r))
        });
        let options = options_print(&model.attributes, &model.units, &model.animation);
        if c.option_sets.as_ref().is_some_and(|k| k.print != options) {
            c.option_sets = None;
        }
        retain(&mut c.unnumbered, |&i| {
            model.save_history.get(i).map(Print::of)
        });
        retain(&mut c.active_style, |&i| {
            model.styles.get(i).map(|s| Print::of(s.guid.as_str()))
        });
        retain(&mut c.material_previews, |&i| {
            model.materials.get(i).map(|m| {
                let d = material_dictionaries(model, i);
                material_preview_print(m, &d, &model.features, i)
            })
        });
        c.follow_watermarks(model);
        retain(&mut c.old_colours, |&document| {
            let style = document.or(model.active_style)?;
            model.styles.get(style).map(|s| Print::of(s.guid.as_str()))
        });
        retain(&mut c.style_texts, |&i| {
            model.styles.get(i).map(style_text_print)
        });
        let now = current_text_print(&model.styles, model.active_style, &model.features);
        if c.current_text
            .as_ref()
            .is_some_and(|k| Some(k.print) != now)
        {
            c.current_text = None;
        }
        retain(&mut c.material_sources, |&i| {
            model.materials.get(i).map(name_print)
        });
        c.retain_nested(model);
        retain(&mut c.layer_previews, |&i| {
            model.layers.get(i).map(layer_preview_print)
        });
        // A block no longer as read keeps its count of unread values, for
        // the note about them.
        for (&i, kept) in &mut c.material_blocks {
            let now = model
                .materials
                .get(i)
                .map(|m| material_print(m, &material_dictionaries(model, i)));
            if now != Some(kept.print) {
                kept.value.text = None;
            }
        }
        c
    }

    /// Move what was read of each watermark image to the place its watermark
    /// has now in the list of its document ([`places`]).
    fn follow_watermarks(&mut self, model: &RawModel) {
        let mut documents: BTreeMap<Document, Vec<(usize, Kept<WatermarkImage>)>> = BTreeMap::new();
        for ((document, i), kept) in std::mem::take(&mut self.watermark_images) {
            documents.entry(document).or_default().push((i, kept));
        }
        for (document, read) in documents {
            let (guid, list) = match document {
                Some(s) => match model.styles.get(s) {
                    Some(style) => (Some(style.guid.as_str()), &style.watermarks),
                    None => continue,
                },
                None => (None, &model.watermarks),
            };
            let now: Vec<Print> = list.iter().map(|w| watermark_print(guid, w)).collect();
            let was: Vec<(usize, Print)> = read.iter().map(|(i, k)| (*i, k.print)).collect();
            for ((_, kept), place) in read.into_iter().zip(places(&was, &now)) {
                if let Some(place) = place {
                    self.watermark_images.insert((document, place), kept);
                }
            }
        }
    }

    /// Keep the nested blocks whose dictionary and owner are as read.
    fn retain_nested(&mut self, model: &RawModel) {
        let mut prints = OwnerPrints::default();
        let held = by_owner(model);
        self.nested.retain(|&(owner, index), kept| {
            held.get(&owner)
                .and_then(|d| d.get(index))
                .is_some_and(|d| nested_print(prints.of(model, owner), d) == kept.print)
        });
    }

    /// Drop the material previews that no longer show their material:
    /// `written` is `model` without what the row written leaves out.
    pub(crate) fn drop_changed_previews(&mut self, model: &RawModel, written: &RawModel) {
        self.material_previews.retain(|&i, _| {
            material_features(&model.features, i, true)
                == material_features(&written.features, i, true)
        });
    }

    /// Drop the values whose record the build `row` does not hold.
    pub(crate) fn drop_for(&mut self, row: &Row) {
        if !row.has(BOX_FLAG) {
            self.cameras.clear();
        }
        if !row.has(PAINT_FLAG) {
            self.paint_flags.clear();
        }
        if !row.has(HISTORY_BUILD) {
            self.unnumbered.clear();
        }
        if !row.has(MATERIAL_THUMBNAIL) {
            self.material_previews.clear();
        }
        if !row.has(LAYER_PREVIEW) || !row.has(MATERIAL_THUMBNAIL) {
            self.layer_previews.clear();
        }
    }

    /// The nested block of the dictionary at `index` of those of `owner`,
    /// where one is carried.
    pub(crate) fn nested_block(&self, owner: Owner, index: usize) -> Option<&NestedBlock> {
        self.nested.get(&(owner, index)).map(|k| &k.value)
    }

    /// How many of the blocks that `matched`, these held to a model, no
    /// longer has held records that the model does not.
    pub(crate) fn unknown_dropped(&self, matched: &Carried) -> usize {
        self.nested
            .iter()
            .filter(|(key, k)| k.value.unknown && !matched.nested.contains_key(key))
            .count()
    }

    /// How many carried blocks hold records the model does not read. A
    /// stream write never writes a block as read, so each of these loses
    /// its records, edited or not.
    pub(crate) fn unknown_count(&self) -> usize {
        self.nested.values().filter(|k| k.value.unknown).count()
    }

    /// What was read of the XML of `material`, the one at `index`.
    fn source(&self, index: usize, material: &Material) -> Option<&ReadSource> {
        self.material_sources
            .get(&index)
            .filter(|k| k.print == name_print(material))
            .map(|k| &k.value)
    }

    /// The unused `trans` of `material`.
    pub(crate) fn unused_trans(&self, index: usize, material: &Material) -> Option<f64> {
        self.source(index, material)?.source.trans
    }

    /// Where the image of `material` was read from.
    pub(crate) fn image_source(&self, index: usize, material: &Material) -> Option<&ImageSource> {
        self.source(index, material)?.source.image.as_ref()
    }

    /// The `file_name` read for the image of `material`, while it holds
    /// the image read with it.
    pub(crate) fn image_file_name(&self, index: usize, material: &Material) -> Option<&str> {
        let read = self.source(index, material)?;
        if read.image != material_image_print(material) {
            return None;
        }
        read.source.image.as_ref().map(|i| i.file_name.as_str())
    }

    pub(crate) fn has_slot_owners(&self) -> bool {
        !self.slot_owners.is_empty()
    }

    /// The owner read for the slot path `path`, wherever an edit of the
    /// model has put the slot.
    pub(crate) fn slot_owner(&self, path: &str) -> Option<&str> {
        self.slot_owners.get(path).map(String::as_str)
    }

    pub(crate) fn planes(&self) -> &Arc<Planes> {
        &self.planes
    }

    /// The camera byte of the camera at `site`; 0 where none is carried.
    pub(crate) fn camera_byte(&self, site: Site) -> u8 {
        self.cameras.get(&site).map_or(0, |k| k.value)
    }

    /// The paint-tool flag of the settings at `site`; 0 where none is
    /// carried.
    pub(crate) fn paint_flag(&self, site: Site) -> u8 {
        self.paint_flags.get(&site).map_or(0, |k| k.value)
    }

    /// The meta strings, empty where none were read.
    pub(crate) fn meta_strings(&self) -> &[Vec<u8>; 4] {
        &self.meta_strings
    }

    /// The option sets as read; empty where none are carried.
    pub(crate) fn option_sets(&self) -> &[(String, Record)] {
        self.option_sets.as_ref().map_or(&[], |k| &k.value)
    }

    pub(crate) fn line_colour(&self, index: usize) -> Option<[u8; 4]> {
        self.line_colours.get(index).copied()
    }

    /// Whether the history entry at `index` was read without a number.
    pub(crate) fn had_no_number(&self, index: usize) -> bool {
        self.unnumbered.contains_key(&index)
    }

    pub(crate) fn material_block(&self, index: usize) -> Option<&MaterialBlock> {
        self.material_blocks.get(&index).map(|k| &k.value)
    }

    pub(crate) fn material_preview(&self, index: usize) -> Option<&[u8]> {
        self.material_previews.get(&index).map(|k| &k.value[..])
    }

    pub(crate) fn layer_preview(&self, index: usize) -> Option<&[u8]> {
        self.layer_previews.get(&index).map(|k| &k.value[..])
    }

    /// The settings read for the style at `index`, when it was the active
    /// one.
    pub(crate) fn active_style(&self, index: usize) -> Option<&RenderingOptions> {
        self.active_style.get(&index).map(|k| &k.value)
    }

    /// What was read of the image of the watermark at `index` of the list
    /// of `document`.
    pub(crate) fn watermark_image(
        &self,
        document: Document,
        index: usize,
    ) -> Option<&WatermarkImage> {
        self.watermark_images
            .get(&(document, index))
            .map(|k| &k.value)
    }

    /// The color items of `document` held as variant type 5.
    pub(crate) fn old_colours(&self, document: Document) -> Option<&BTreeSet<u32>> {
        self.old_colours.get(&document).map(|k| &k.value)
    }

    /// The record text of the saved style at `index`, empty where none is
    /// carried.
    pub(crate) fn style_text(&self, index: usize) -> &str {
        self.style_texts.get(&index).map_or("", |k| &k.value)
    }

    /// The text of the current-settings record, empty where none is
    /// carried.
    pub(crate) fn current_text(&self) -> &str {
        self.current_text.as_ref().map_or("", |k| &k.value)
    }

    pub(crate) fn has_document(&self, style: &str) -> bool {
        self.documented.iter().any(|n| n == style)
    }

    /// The stored document while the current settings and the hatch of
    /// the display settings are still the ones read with it.
    pub(crate) fn unedited(
        &self,
        current: Option<&RenderingOptions>,
        hatch: Option<&RenderHatch>,
    ) -> Option<&WorkingStyle> {
        self.working
            .as_deref()
            .filter(|w| w.is_as_read(current) && hatch == w.hatch_as_read.as_ref())
    }

    /// What was read, once the current settings have been edited. The
    /// hatch is left out: the modified flag compares the other settings.
    pub(crate) fn edited(&self, current: Option<&RenderingOptions>) -> Option<&WorkingStyle> {
        self.working.as_deref().filter(|w| !w.is_as_read(current))
    }

    /// For a release without the hatch of the display settings: cleared as
    /// in the features, so that doing so is no edit.
    pub(crate) fn drop_render_hatch(&mut self) {
        if let Some(w) = self.working.as_deref_mut() {
            w.hatch_as_read = None;
        }
    }

    /// For a release without the default section fill style: cleared as
    /// in the current settings, so that doing so is no edit.
    pub(crate) fn drop_default_section_fill_style(&mut self) {
        if let Some(w) = self.working.as_deref_mut() {
            w.settings.default_section_fill_style = None;
            if let Some(r) = w.as_read.as_mut() {
                r.default_section_fill_style = None;
            }
        }
    }
}

#[cfg(test)]
mod tests;

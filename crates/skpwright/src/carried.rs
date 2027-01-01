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
//! What a layer color's material stores beside its color ([`LayerColour`])
//! is also read from both containers and written to both; the
//! stream-container writer compares it where the layer is written. A scene's
//! thumbnail flag is shared in the same way. The stream-container writer uses
//! no other value.
//!
//! A call that changes a [`Model`] brings the keys up to date with it: a
//! value whose owner moved, or whose fingerprint takes in something that
//! the call changed beside its owner, goes on matching; one whose owner the
//! call was asked to change does not; one whose owner is gone is dropped
//! ([`Carried::cut`], [`Model::carry`]). A material's hatch pattern counts
//! as its own content, since its preview shows it.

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

pub(crate) mod absent;
pub(crate) mod constants;
pub(crate) mod entities;
pub(crate) mod file_values;
pub(crate) mod loop_uses;
pub(crate) mod lost;

use crate::stream_file::{Entry, OptionSet};
use crate::{CarriedFamily, Note, NoteKind};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt::{self, Debug, Write};
use std::hash::{BuildHasherDefault, DefaultHasher};
use std::sync::Arc;

pub use loop_uses::HeldLoops;
pub(crate) use loop_uses::LoopUses;

use crate::archive_tree::Record;
use crate::builds::{Row, BOX_FLAG, HISTORY_BUILD, LAYER_PREVIEW, MATERIAL_THUMBNAIL, PAINT_FLAG};
use crate::features::{
    Features, HatchPattern, HatchTexture, LayerFolder, PbrMaterial, PbrTexture, RenderHatch,
};
use crate::pack::{pack_arc, pack_enum, pack_newtype, pack_struct, Pack, Packer, Unpacker};
use crate::remove::Removal;
use crate::settings::{Camera, RoValue};
use crate::sip::Sip13;
use crate::{
    bounded_dictionaries, Animation, Attribute, Cut, Dictionary, GeometryRun, Layer, Material,
    MeshFace, Model, Owner, RawModel, RenderingOptions, SaveEntry, Scene, Style, Units, Watermark,
    WorkingStyle,
};

/// Records `(tag, bytes)` as read.
type Records = Vec<(u16, Vec<u8>)>;

/// A hash of an owner's fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Print(u64);

impl Print {
    /// Of the `Debug` text of `fields`, which tells apart any two values
    /// of a field, `-0.0` and `0.0` included, and holds a NaN equal to
    /// itself.
    pub(crate) fn of(fields: &(impl Debug + ?Sized)) -> Print {
        struct Sink(Sip13);
        impl Write for Sink {
            fn write_str(&mut self, s: &str) -> fmt::Result {
                self.0.write(s.as_bytes());
                Ok(())
            }
        }
        let mut sink = Sink(Sip13::new());
        // The sink takes every write.
        let _ = write!(sink, "{fields:?}");
        Print(sink.0.finish())
    }

    /// The hash itself, to key a map by.
    pub(crate) fn value(self) -> u64 {
        self.0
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

impl Print {
    /// The fingerprint of a number that [`value`](Self::value) gave.
    pub(crate) fn of_value(value: u64) -> Print {
        Print(value)
    }
}

/// The plane `[A, B, C, D]` (inches) of each face as read, which the model
/// holds only in part: it has no offset `D`, and the stream reader
/// normalizes `[A, B, C]`. Kept under the face's key ([`FaceKeys`]): a hash
/// of its persistent id, vertices and normal, so that a built or edited face
/// finds none, and its ordinal among the faces of that hash.
#[derive(Debug, Clone, Default)]
pub(crate) struct Planes(HashMap<u64, [f64; 4], BuildHasherDefault<DefaultHasher>>);

impl Planes {
    /// Of the bits of `face`'s loops in order, as `vertices` place them.
    pub(crate) fn print(face: &MeshFace, vertices: &[[f64; 3]]) -> u64 {
        let mut hash = Sip13::new();
        hash.write_u32(face.pid);
        for v in face.normal {
            hash.write_u64(v.to_bits());
        }
        for ring in std::iter::once(&face.outer).chain(&face.holes) {
            hash.write_u64(ring.len() as u64);
            for p in ring.iter().filter_map(|&i| vertices.get(i as usize)) {
                for v in p {
                    hash.write_u64(v.to_bits());
                }
            }
        }
        hash.finish()
    }

    /// The plane read for the face of `key`.
    pub(crate) fn get(&self, key: u64) -> Option<[f64; 4]> {
        self.0.get(&key).copied()
    }

    /// Whether more than one face of the fingerprint `print` was read. Both
    /// readers read a plane for every face.
    fn shares(&self, print: u64) -> bool {
        self.0.contains_key(&FaceKeys::key(print, 1))
    }

    /// `key` is that of the face `plane` was read for.
    pub(crate) fn read(&mut self, key: u64, plane: [f64; 4]) {
        self.0.entry(key).or_insert(plane);
    }

    /// The face of `print` has another one, with the plane it had.
    fn follow(&mut self, print: u64, now: u64) {
        if let Some(&plane) = self.0.get(&print) {
            self.0.insert(now, plane);
        }
    }
}

/// The key of each face of a model for the values read for it: its
/// [`Planes::print`] with its ordinal among the faces of that print, counted
/// over the runs in order and the faces of each in order. Faces of one print
/// are coincident and share an id; once one is removed, those after it take
/// the ordinal before theirs, and may take each other's values.
#[derive(Default)]
pub(crate) struct FaceKeys(HashMap<u64, u32, BuildHasherDefault<DefaultHasher>>);

impl FaceKeys {
    /// The key of the face at `ordinal` of those of `print`: `print` itself
    /// for the first.
    fn key(print: u64, ordinal: u32) -> u64 {
        match ordinal {
            0 => print,
            n => Print::of(&(print, n)).0,
        }
    }

    /// The keys of the faces of `mesh`, that of the next run.
    pub(crate) fn run(&mut self, mesh: &crate::Mesh) -> Vec<u64> {
        (mesh.faces.iter())
            .map(|f| self.next(Planes::print(f, &mesh.vertices)))
            .collect()
    }

    /// The key of the next face, whose print is `print`.
    pub(crate) fn next(&mut self, print: u64) -> u64 {
        let ordinal = self.0.entry(print).or_default();
        let key = FaceKeys::key(print, *ordinal);
        *ordinal = ordinal.saturating_add(1);
        key
    }

    /// The keys of the faces of each run of `model`, by which to find what
    /// was read for them. Where one face of a print was read, a copy
    /// made of it since has its key, and its values.
    pub(crate) fn of(model: &RawModel) -> Vec<Vec<u64>> {
        let mut keys = FaceKeys::default();
        let planes = &model.carried.planes;
        let mut key = |print| match planes.shares(print) {
            true => keys.next(print),
            false => print,
        };
        (model.geometry.iter())
            .map(|run| {
                let faces = run.mesh.faces.iter();
                faces
                    .map(|f| key(Planes::print(f, &run.mesh.vertices)))
                    .collect()
            })
            .collect()
    }
}

/// Two values of an arc that the writers work out (§6.4, §16.4): the plane
/// offset of a 2021+ arc frame as read, and whether the end angle is
/// stored equal to the start, a full circle's other spelling.
#[derive(Debug, Clone, Default)]
pub(crate) struct Arcs {
    offsets: HashMap<u64, f64, BuildHasherDefault<DefaultHasher>>,
    circles: HashSet<u64, BuildHasherDefault<DefaultHasher>>,
}

impl Arcs {
    /// What the plane offset belongs to: the center and normal.
    fn offset_print(pid: u32, arc: &crate::Arc) -> u64 {
        let bits = |v: [f64; 3]| v.map(f64::to_bits);
        Print::of(&(pid, bits(arc.center_m), bits(arc.normal))).0
    }

    /// What the spelling of a full circle belongs to: the angles. Releases
    /// without persistent ids tell arcs apart by their circles: center,
    /// radius and normal.
    fn circle_print(pid: u32, arc: &crate::Arc) -> u64 {
        let bits = |v: [f64; 3]| v.map(f64::to_bits);
        let circle =
            (pid == 0).then(|| (bits(arc.center_m), arc.radius_m.to_bits(), bits(arc.normal)));
        Print::of(&(pid, arc.start_rad.to_bits(), arc.end_rad.to_bits(), circle)).0
    }

    /// The offset read for the arc, while its center and normal are.
    pub(crate) fn offset(&self, pid: u32, arc: &crate::Arc) -> Option<f64> {
        if self.offsets.is_empty() {
            return None;
        }
        self.offsets.get(&Arcs::offset_print(pid, arc)).copied()
    }

    /// The end angle to write: the start where the circle was stored so and
    /// its angles are as read.
    pub(crate) fn end(&self, pid: u32, arc: &crate::Arc) -> f64 {
        if !self.circles.is_empty() && self.circles.contains(&Arcs::circle_print(pid, arc)) {
            arc.start_rad
        } else {
            arc.end_rad
        }
    }

    /// As [`Arcs::end`], bit for bit: the stored end where that is known,
    /// which can differ from the start in the sign of a zero, and which
    /// tells an arc from another of its print that was stored otherwise.
    pub(crate) fn stored_end(&self, pid: u32, arc: &crate::Arc) -> f64 {
        let held = [arc.start_rad, arc.end_rad];
        match arc.twins.angles.current(&held) {
            Some([start, end]) if start != end => end,
            Some([_, end]) if self.end(pid, arc) == end => end,
            _ => self.end(pid, arc),
        }
    }

    /// Every offset read is kept, not only one that differs from the
    /// computed one: the two can differ in their last bits.
    pub(crate) fn read_offset(&mut self, pid: u32, arc: &crate::Arc, offset: f64) {
        self.offsets
            .entry(Arcs::offset_print(pid, arc))
            .or_insert(offset);
    }

    pub(crate) fn read_equal_angles(&mut self, pid: u32, arc: &crate::Arc) {
        self.circles.insert(Arcs::circle_print(pid, arc));
    }

    /// How many circles read with equal angles no arc of `model` is.
    pub(crate) fn circles_lost(&self, model: &RawModel) -> usize {
        if self.circles.is_empty() {
            return 0;
        }
        let held: HashSet<u64> = (model.geometry.iter())
            .flat_map(|run| &run.curves)
            .filter_map(|c| c.arc.as_ref().map(|a| Arcs::circle_print(c.pid, a)))
            .collect();
        self.circles.iter().filter(|c| !held.contains(c)).count()
    }

    /// The arc of the id `was` has the id `now`.
    fn follow(&mut self, was: u32, now: u32, arc: &crate::Arc) {
        if let Some(&v) = self.offsets.get(&Arcs::offset_print(was, arc)) {
            self.offsets.insert(Arcs::offset_print(now, arc), v);
        }
        if self.circles.remove(&Arcs::circle_print(was, arc)) {
            self.circles.insert(Arcs::circle_print(now, arc));
        }
    }
}

/// The records of a 2021+ text that the writer works out (§16.13): the word
/// `0x55fe` and the presence of the empty record `0x55ff`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TextRecords {
    /// The persistent id of the text read.
    pub(crate) pid: u32,
    pub(crate) word: Option<u32>,
    pub(crate) tail: bool,
}

/// The fingerprint of a text for its [`TextRecords`]: its own fields, its
/// content included, and not what it shares with other drawing elements.
pub(crate) fn text_print(x: &crate::Text) -> u64 {
    Print::of(&(
        (x.pid, x.def_index, &x.content, &x.anchor, x.arrow),
        (x.screen_position, x.leader_offset, x.view_direction),
        (x.leader, x.leader_hidden),
    ))
    .0
}

/// Values of the 2021+ container that the model has no field for and the
/// writer works out, each under the fingerprint of its owner as read.
#[derive(Debug, Clone, Default)]
pub(crate) struct AsRead {
    /// The bits of a face's flags `0x07d3` that the reader does not name,
    /// under its key ([`FaceKeys`]).
    faces: HashMap<u64, u8, BuildHasherDefault<DefaultHasher>>,
    /// Under [`text_print`].
    texts: HashMap<u64, TextRecords, BuildHasherDefault<DefaultHasher>>,
    /// The box `0x13a0` of each entity container, `None` where it has none,
    /// under the container's print (`archive_build::container_prints`), which
    /// covers its flags `0x139f` too.
    containers: HashMap<u64, Option<[f64; 6]>, BuildHasherDefault<DefaultHasher>>,
    /// The payload of a box that is not six f64 values, under the same
    /// print: a known record of an unexpected length, written back as read
    /// while the container is (R19.6).
    odd_boxes: HashMap<u64, Vec<u8>, BuildHasherDefault<DefaultHasher>>,
}

impl AsRead {
    /// The unnamed flag bits read for the face of `key`.
    pub(crate) fn face_bits(&self, key: u64) -> u8 {
        self.faces.get(&key).copied().unwrap_or(0)
    }

    pub(crate) fn text(&self, x: &crate::Text) -> Option<TextRecords> {
        if self.texts.is_empty() {
            return None;
        }
        self.texts.get(&text_print(x)).copied()
    }

    /// How many faces of `model` hold unnamed flag bits read here.
    pub(crate) fn faces_with_bits(&self, model: &RawModel) -> usize {
        if self.faces.is_empty() {
            return 0;
        }
        let keys = FaceKeys::of(model);
        let bits = keys.iter().flatten().map(|&key| self.face_bits(key));
        bits.filter(|&bits| bits != 0).count()
    }

    /// How many texts of `model` hold records read here.
    pub(crate) fn texts_held(&self, model: &RawModel) -> usize {
        model.texts.iter().filter_map(|x| self.text(x)).count()
    }

    pub(crate) fn has_containers(&self) -> bool {
        !self.containers.is_empty()
    }

    /// The box read for the container of `print`: `Some(None)` where it had
    /// none.
    pub(crate) fn container(&self, print: u64) -> Option<Option<[f64; 6]>> {
        self.containers.get(&print).copied()
    }

    pub(crate) fn read_face_bits(&mut self, key: u64, bits: u8) {
        self.faces.entry(key).or_insert(bits);
    }

    pub(crate) fn read_text(&mut self, x: &crate::Text, records: TextRecords) {
        self.texts.entry(text_print(x)).or_insert(records);
    }

    pub(crate) fn read_container(
        &mut self,
        print: u64,
        bounds: Option<[f64; 6]>,
        odd: Option<Vec<u8>>,
    ) {
        self.containers.insert(print, bounds);
        if let Some(odd) = odd {
            self.odd_boxes.insert(print, odd);
        }
    }

    /// The payload of the box read for the container of `print` where it is
    /// not six f64 values.
    pub(crate) fn odd_box(&self, print: u64) -> Option<&[u8]> {
        self.odd_boxes.get(&print).map(Vec::as_slice)
    }

    /// The container of `before` is one of `after` without a face that is not
    /// written.
    fn outlast(&mut self, before: u64, after: u64) {
        if let Some(&bounds) = self.containers.get(&before) {
            self.containers.insert(after, bounds);
        }
        if let Some(odd) = self.odd_boxes.get(&before).cloned() {
            self.odd_boxes.insert(after, odd);
        }
    }

    /// Whether the records the writer gives the text of `model` with the
    /// id of `read` are those read.
    /// `texts` are the first of each id but 0.
    fn written_alike(&self, texts: &HashMap<u32, &crate::Text>, read: &TextRecords) -> bool {
        texts.get(&read.pid).is_some_and(|x| {
            let (word, tail) = self
                .text(x)
                .map_or((Some(x.leader_hidden as u32), true), |r| (r.word, r.tail));
            (word, tail) == (read.word, read.tail)
        })
    }

    /// How many faces and texts with a value read here are no longer in
    /// `model` as read, or for a text are written other than read. A container's values are worked out again and not
    /// counted.
    pub(crate) fn lost(&self, model: &RawModel) -> usize {
        let mut lost = 0usize;
        if !self.faces.is_empty() {
            let held: HashSet<u64> = FaceKeys::of(model).into_iter().flatten().collect();
            lost = lost.saturating_add(self.faces.keys().filter(|k| !held.contains(k)).count());
        }
        if !self.texts.is_empty() {
            let held: HashSet<u64> = model.texts.iter().map(text_print).collect();
            let mut by_pid = HashMap::new();
            for x in model.texts.iter().filter(|x| x.pid != 0) {
                by_pid.entry(x.pid).or_insert(x);
            }
            let changed = (self.texts.iter())
                .filter(|(k, read)| !held.contains(k) && !self.written_alike(&by_pid, read));
            lost = lost.saturating_add(changed.count());
        }
        lost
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
pub(crate) fn unknown_note(count: usize) -> Note {
    Note::counted(
        NoteKind::CarriedValueReplaced(CarriedFamily::NestedBlock),
        count,
        format!(
            "records the model does not read in the nested blocks of {count} dictionaries are left out, the blocks not being written as read"
        ),
    )
}

/// The note of a write that leaves out `count` carried display records.
pub(crate) fn display_record_note(count: usize) -> Note {
    Note::counted(
        NoteKind::CarriedValueReplaced(CarriedFamily::DisplayRecord),
        count,
        format!(
            "{count} display records of the file read are not in the written file as read: their owners changed, or the target has no place for them"
        ),
    )
}

/// Of the view's settings and the active style's items 8101 and 8104, whose
/// values the records `0x7384` and `0x7387` equal (**candidate**). `None`
/// without settings.
fn display_print(ro: Option<&RenderingOptions>, active: Option<&Style>) -> Option<Print> {
    let items: Vec<_> = active
        .into_iter()
        .flat_map(|s| &s.items)
        .filter(|i| matches!(i.id, 8101 | 8104))
        .collect();
    ro.map(|r| Print::of(&(Print::rendering(r), items)))
}

/// The print of the camera at `site`, `None` where `model` has none.
fn camera_print(model: &RawModel, site: Site) -> Option<Print> {
    let (name, camera) = match site {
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
}

/// [`display_print`] of what `model` holds.
fn model_display_print(model: &RawModel) -> Option<Print> {
    let active = model.active_style.and_then(|i| model.styles.get(i));
    display_print(model.rendering.as_ref(), active)
}

/// Keep the entries whose owner `now` still has the fingerprint.
fn retain<K: Ord, T>(map: &mut BTreeMap<K, Kept<T>>, now: impl Fn(&K) -> Option<Print>) {
    map.retain(|key, kept| now(key) == Some(kept.print));
}

/// The guid and the watermarks of a document: a saved style's own, without a
/// guid those of the current settings.
fn watermark_list(model: &RawModel, document: Document) -> Option<(Option<&str>, &[Watermark])> {
    Some(match document {
        Some(i) => {
            let style = model.styles.get(i)?;
            (Some(style.guid.as_str()), &style.watermarks)
        }
        None => (None, &model.watermarks),
    })
}

/// The value of each watermark by its document and place.
type OfWatermarks<T> = BTreeMap<(Document, usize), Kept<T>>;

/// Key the values `held` of the current view's watermarks by where these are
/// in `list`, as `places` says. What has no place keeps its key.
fn place_current<T: Clone>(
    held: &mut OfWatermarks<T>,
    list: &[Watermark],
    places: impl Fn(&[(usize, Kept<T>)], Option<&str>, &[Watermark]) -> Vec<Option<usize>>,
) {
    let mut read = Vec::new();
    held.retain(|&(document, i), kept| {
        if document.is_none() {
            read.push((i, kept.clone()));
        }
        document.is_some()
    });
    let places = places(&read, None, list);
    let mut unplaced = Vec::new();
    for ((i, kept), place) in read.into_iter().zip(places) {
        match place {
            Some(place) => drop(held.insert((None, place), kept)),
            None if i < list.len() => unplaced.push((i, kept)),
            None => {}
        }
    }
    for (i, kept) in unplaced {
        held.entry((None, i)).or_insert(kept);
    }
}

/// Move the value of each watermark to the place the watermark has now in the
/// list of its document, as `places` says.
fn follow_watermarks<T>(
    held: &mut OfWatermarks<T>,
    model: &RawModel,
    places: impl Fn(&[(usize, Kept<T>)], Option<&str>, &[Watermark]) -> Vec<Option<usize>>,
) {
    let mut documents: BTreeMap<Document, Vec<(usize, Kept<T>)>> = BTreeMap::new();
    for ((document, i), kept) in std::mem::take(held) {
        documents.entry(document).or_default().push((i, kept));
    }
    for (document, read) in documents {
        let Some((guid, list)) = watermark_list(model, document) else {
            continue;
        };
        let places = places(&read, guid, list);
        for ((_, kept), place) in read.into_iter().zip(places) {
            if let Some(place) = place {
                held.insert((document, place), kept);
            }
        }
    }
}

/// Where the values `read` from a list of watermarks, that of the style
/// `guid`, belong in `list`, by name and image ([`places`]).
fn places_by_name<T>(
    read: &[(usize, Kept<T>)],
    guid: Option<&str>,
    list: &[Watermark],
) -> Vec<Option<usize>> {
    let now: Vec<Print> = list.iter().map(|w| watermark_print(guid, w)).collect();
    let was: Vec<(usize, Print)> = read.iter().map(|(i, k)| (*i, k.print)).collect();
    places(&was, &now)
}

/// The first record read of each whole watermark, by its print.
type KnownRecords = HashMap<Print, WatermarkRecord>;

fn known_records(read: &[(Print, WatermarkRecord, Print)]) -> KnownRecords {
    let read = read.iter().rev();
    read.map(|&(_, record, whole)| (whole, record)).collect()
}

/// [`places_by_name`] of the records kept of watermarks, which have their
/// name and image in common. A record belongs to a watermark equal to it in
/// all, the one at its place before another. Those left belong to the
/// watermarks edited since, which equal none of `known`.
fn record_places(
    read: &[(usize, Kept<(WatermarkRecord, Print)>)],
    guid: Option<&str>,
    list: &[Watermark],
    known: &KnownRecords,
) -> Vec<Option<usize>> {
    let wholes: Vec<Print> = list.iter().map(whole_watermark_print).collect();
    let mut out = vec![None; read.len()];
    let mut used = vec![false; list.len()];
    for (out, (i, kept)) in out.iter_mut().zip(read) {
        if wholes.get(*i) == Some(&kept.value.1) {
            *out = Some(*i);
            if let Some(used) = used.get_mut(*i) {
                *used = true;
            }
        }
    }
    // The places left of each watermark, the first last.
    let mut free: HashMap<Print, Vec<usize>> = HashMap::new();
    for (at, (whole, used)) in wholes.iter().zip(&used).enumerate().rev() {
        if !used {
            free.entry(*whole).or_default().push(at);
        }
    }
    for (out, (_, kept)) in out.iter_mut().zip(read).filter(|(out, _)| out.is_none()) {
        *out = free.get_mut(&kept.value.1).and_then(Vec::pop);
    }
    let was: Vec<(usize, Print)> = (out.iter().zip(read))
        .filter(|(out, _)| out.is_none())
        .map(|(_, (at, kept))| (*at, kept.print))
        .collect();
    // The print of a whole watermark is that of no name and image.
    let now: Vec<Print> = (list.iter().zip(&wholes))
        .map(|(w, whole)| {
            if known.contains_key(whole) {
                *whole
            } else {
                watermark_print(guid, w)
            }
        })
        .collect();
    let left = out.iter_mut().filter(|out| out.is_none());
    for (out, place) in left.zip(places(&was, &now)) {
        *out = place;
    }
    out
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
    for (slot, &(i, print)) in out.iter_mut().zip(was) {
        if now.get(i) != Some(&print) {
            break;
        }
        *slot = Some(i);
        if let Some(taken) = used.get_mut(i) {
            *taken = true;
        }
    }
    let last = was.last().map_or(0, |w| w.0.saturating_add(1));
    for (slot, &(i, print)) in out.iter_mut().zip(was).rev() {
        let at = i.saturating_add(now.len()).checked_sub(last);
        let Some(at) = at.filter(|&at| {
            slot.is_none() && used.get(at) == Some(&false) && now.get(at) == Some(&print)
        }) else {
            break;
        };
        *slot = Some(at);
        if let Some(taken) = used.get_mut(at) {
            *taken = true;
        }
    }
    for (k, at) in in_order(was, now, &out, &used) {
        if let Some(slot) = out.get_mut(k) {
            *slot = Some(at);
        }
        if let Some(taken) = used.get_mut(at) {
            *taken = true;
        }
    }
    // The places left, by fingerprint.
    let mut left: HashMap<u64, VecDeque<usize>> = HashMap::new();
    let free = (now.iter().zip(&used).enumerate()).filter(|&(_, (_, &taken))| !taken);
    for (at, (print, _)) in free {
        left.entry(print.0).or_default().push_back(at);
    }
    for (slot, &(_, print)) in out.iter_mut().zip(was) {
        if slot.is_none() {
            *slot = left.get_mut(&print.0).and_then(VecDeque::pop_front);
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
    let values: Vec<usize> = (paired.iter().enumerate())
        .filter_map(|(k, pair)| pair.is_none().then_some(k))
        .collect();
    let places: Vec<usize> = (used.iter().enumerate())
        .filter_map(|(at, &taken)| (!taken).then_some(at))
        .collect();
    let width = places.len().saturating_add(1);
    let cells = values.len().saturating_add(1).saturating_mul(width);
    if cells > 1 << 20 {
        return Vec::new();
    }
    let print = |k: usize| was.get(k).map(|w| w.1);
    // The cell of the values from `i` and places from `j`.
    let cell = |i: usize, j: usize| i.saturating_mul(width).saturating_add(j);
    // `longest[cell(i, j)]`, filled a row at a time from the last, which
    // is of no value and stays zero, as the last column does.
    let mut longest = vec![0u32; cells];
    let mut rows = longest.chunks_exact_mut(width).rev();
    let mut below = rows.next();
    for (row, &k) in rows.zip(values.iter().rev()) {
        let Some(under) = below else { break };
        let value = print(k);
        let (mut right, mut diagonal) = (0, 0);
        let filled = row.iter_mut().zip(under.iter()).zip(&places).rev();
        for ((length, &down), &at) in filled {
            *length = if value == now.get(at).copied() {
                u32::saturating_add(diagonal, 1)
            } else {
                down.max(right)
            };
            (right, diagonal) = (*length, down);
        }
        below = Some(row);
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while let (Some(&k), Some(&at)) = (values.get(i), places.get(j)) {
        let (next_i, next_j) = (i.saturating_add(1), j.saturating_add(1));
        if print(k) == now.get(at).copied() {
            pairs.push((k, at));
            (i, j) = (next_i, next_j);
        } else if longest.get(cell(next_i, j)) >= longest.get(cell(i, next_j)) {
            i = next_i;
        } else {
            j = next_j;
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

/// The load times a file holds of one watermark name and image, which the
/// saved styles and the current view can list at a time each.
#[derive(Debug, Clone, Default)]
struct WatermarkTimes {
    /// Of the watermarks of the model.
    listed: BTreeSet<u32>,
    /// Of the one record of a 2021+ file (`0x2ee3`).
    record: Option<u32>,
}

/// Which record of a stream file (§10.8) the watermark at a place of a list
/// was, where the file holds several of one name and image.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WatermarkRecord {
    /// What tells the record from the others: its slot.
    pub(crate) slot: u32,
    pub(crate) pid: u32,
    /// How many image records of the same bytes are before its own.
    pub(crate) copy: u32,
    /// Of a watermark of the current style: the slot of the record the view's
    /// own list names in its place, which is equal and can be another.
    pub(crate) viewed: Option<u32>,
}

/// Which of the image records of the same bytes that of each material is,
/// asked in the order of the materials.
pub(crate) struct ImageCopies<'a> {
    read: &'a HashMap<Print, Vec<u32>>,
    /// How many materials of a name and image have been asked for.
    given: HashMap<Print, usize>,
}

impl ImageCopies<'_> {
    /// That of the next material of the name `name` with the image `bytes`:
    /// 0 for the first record, and for one the file did not hold. Of more
    /// materials than the file held, the last share a record.
    pub(crate) fn next_of(&mut self, name: &str, bytes: &[u8]) -> u32 {
        if self.read.is_empty() {
            return 0;
        }
        let print = image_holder_print(name, bytes);
        let Some(copies) = self.read.get(&print) else {
            return 0;
        };
        let given = self.given.entry(print).or_default();
        let copy = copies.get(*given).or(copies.last());
        *given = given.saturating_add(1);
        copy.copied().unwrap_or(0)
    }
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
    /// The transparency and flag as stored.
    pub(crate) stored: Option<Transparency>,
    pub(crate) image: Option<ImageSource>,
    /// The two colors of a colorized texture read from a stream file whose
    /// places differ.
    pub(crate) stream_places: Option<([u8; 4], [u8; 4])>,
}

/// What a material stores of its transparency (§8.1, §16.6): the stream
/// container's `opacity` and `use_opacity`, the archive's `trans` and
/// `useTrans`, one value in each.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Transparency {
    pub(crate) value: f64,
    pub(crate) flag: u8,
}

/// What a material's stored transparency belongs to: its name, colors and
/// opacity.
fn transparency_print(material: &Material) -> Print {
    match material {
        Material::Solid {
            name,
            rgba,
            opacity,
            ..
        } => Print::of(&(name, opacity, rgba)),
        Material::Textured {
            name,
            avg_rgba,
            texture_avg_rgba,
            colorized,
            opacity,
            ..
        } => Print::of(&(name, opacity, avg_rgba, texture_avg_rgba, colorized)),
    }
}

/// What a layer color's material stores beside its color (§9, §16.6): the
/// stream container's `opacity` and `use_opacity`, the archive's `trans`
/// and `useTrans`, one value in each. Unused while the flag is clear.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LayerColour {
    /// The stream `opacity`, which the archive holds as the same number in
    /// `trans`.
    pub(crate) opacity: f64,
    pub(crate) flag: u8,
    /// `pbrPromoState`, which a stream file and an archive file before 2025
    /// do not hold.
    pub(crate) promo: Option<u32>,
}

/// A material's source beside the image read with it.
#[derive(Debug, Clone)]
struct ReadSource {
    source: MaterialSource,
    image: Option<(usize, u32)>,
    /// Of the texture's name.
    texture: Print,
}

/// The name of a material, which its source belongs to: the paths are
/// those read, whatever becomes of the images.
fn texture_print(material: &Material) -> Print {
    match material {
        Material::Solid { .. } => Print::of(&()),
        Material::Textured { texture, .. } => Print::of(texture),
    }
}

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

/// The tint and the second color of a colorized texture that states both.
fn colorized_places(material: &Material) -> Option<([u8; 4], [u8; 4])> {
    match material {
        Material::Textured {
            colorized: true,
            avg_rgba,
            texture_avg_rgba,
            ..
        } => avg_rgba.zip(*texture_avg_rgba),
        _ => None,
    }
}

/// The kind of an owner and what tells it from another of its kind.
type OwnerPrint = (String, Option<Print>);

/// The [`OwnerPrint`] of each owner asked for, taken once.
#[derive(Default)]
struct OwnerPrints {
    owners: HashMap<Owner, OwnerPrint>,
    /// The identity of each layer folder, as `Owner::LayerFolder` numbers
    /// them, taken together.
    folders: Option<Vec<Print>>,
}

impl OwnerPrints {
    fn of(&mut self, model: &RawModel, owner: Owner) -> &OwnerPrint {
        let folders = &mut self.folders;
        self.owners.entry(owner).or_insert_with(|| {
            let mut kind = format!("{owner:?}");
            kind.truncate(kind.find('(').unwrap_or(kind.len()));
            let identity = match owner {
                Owner::LayerFolder(i) => folders
                    .get_or_insert_with(|| folder_identities(&model.features.layer_folders))
                    .get(i)
                    .copied(),
                _ => owner_identity(model, owner),
            };
            (kind, identity)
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
        // Of the folders together ([`folder_identities`]).
        Owner::LayerFolder(_) => None,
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

/// Each layer folder with every field and the number of folders, a folder
/// before its own, as `Owner::LayerFolder` numbers them. A folder's own
/// folders enter by their hashes, so that each is read once.
fn folder_identities(list: &[LayerFolder]) -> Vec<Print> {
    fn walk(list: &[LayerFolder], out: &mut Vec<u64>) -> Vec<u64> {
        let mut here = Vec::with_capacity(list.len());
        for f in list {
            let LayerFolder {
                name,
                hidden,
                hidden_on_new_pages,
                layers,
                folders,
            } = f;
            let at = out.len();
            out.push(0);
            let below = walk(folders, out);
            let print = Print::of(&(name, hidden, hidden_on_new_pages, layers, below)).value();
            if let Some(slot) = out.get_mut(at) {
                *slot = print;
            }
            here.push(print);
        }
        here
    }
    let mut all = Vec::new();
    walk(list, &mut all);
    let len = all.len();
    all.into_iter().map(|p| Print::of(&(p, len))).collect()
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
    let own = constants::material_print(material);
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
pub(crate) fn image_print(bytes: &[u8]) -> (usize, u32) {
    (bytes.len(), crate::zip::crc32(bytes))
}

/// What a watermark's image file name belongs to: the watermark's name and
/// image and, in a saved style, the style's guid, since the styles of a
/// model commonly hold the same watermark.
pub(crate) fn watermark_print(guid: Option<&str>, watermark: &Watermark) -> Print {
    let image = watermark.image_bytes.as_deref().map(image_print);
    watermark_print_of(guid, &watermark.name, image)
}

/// [`watermark_print`] of a watermark's name and the [`image_print`] of its
/// image.
pub(crate) fn watermark_print_of(
    guid: Option<&str>,
    name: &str,
    image: Option<(usize, u32)>,
) -> Print {
    Print::of(&(guid, name, image))
}

/// What the place of a material's image among equal ones belongs to.
pub(crate) fn image_holder_print(name: &str, image: &[u8]) -> Print {
    Print::of(&(name, image_print(image)))
}

/// Of all a watermark holds but its side, which its place in a list decides.
pub(crate) fn whole_watermark_print(watermark: &Watermark) -> Print {
    let mut w = watermark.clone();
    w.background = false;
    let image = w.image_bytes.take().as_deref().map(image_print);
    Print::of(&(w, image))
}

/// What a style record's items belong to (§10.8): the style's settings,
/// items, strokes and watermarks, and its guid; not its name.
pub(crate) fn style_items_print(style: &Style) -> Print {
    let watermarks: Vec<_> = (style.watermarks.iter())
        .map(|w| {
            let mut w = w.clone();
            let image = w.image_bytes.take().as_deref().map(image_print);
            (w, image)
        })
        .collect();
    let strokes = style.strokes.as_ref().map(|st| {
        let mut st = st.clone();
        let images: Vec<_> = std::mem::take(&mut st.images)
            .iter()
            .map(|b| image_print(b))
            .collect();
        (st, images)
    });
    let settings = Print::rendering(&style.settings);
    Print::of(&(&style.guid, settings, &style.items, watermarks, strokes))
}

/// The active style by its index and [`style_items_print`], which the
/// current style of a stream file belongs to as well as the display
/// settings (rulings R14.1).
pub(crate) fn active_print(
    styles: &[Style],
    active: Option<usize>,
) -> (Option<usize>, Option<Print>) {
    let style = active.and_then(|i| styles.get(i));
    (active, style.map(style_items_print))
}

/// What the GUID of the current-settings record belongs to: the active
/// style and the current-settings record the model holds (rulings R14.2).
fn current_guid_print(
    styles: &[Style],
    active: Option<usize>,
    features: &Features,
) -> Option<Print> {
    let index = active?;
    let style = styles.get(index)?;
    Some(Print::of(&(index, &style.guid, &features.current_style)))
}

/// What the name, GUID and strokes of a stream file's current style belong
/// to: the active style and the current-settings record as
/// [`current_guid_print`] has them, or where no style is active the first
/// style, whose place the writer gives the record.
fn current_identity_print(
    styles: &[Style],
    active: Option<usize>,
    features: &Features,
) -> Option<Print> {
    match active {
        Some(_) => current_guid_print(styles, active, features),
        None => {
            let first = styles.first().map(|s| &s.guid);
            Some(Print::of(&(first, &features.current_style)))
        }
    }
}

/// The name and the strokes of `style`, each apart.
fn name_and_strokes(style: Option<&Style>) -> [Print; 2] {
    let (name, strokes) = (style.map(|s| &s.name), style.map(|s| &s.strokes));
    [Print::of(&name), Print::of(&strokes)]
}

/// The name, GUID and strokes of a current style's record, each `None`
/// where it is the active style's.
#[derive(Debug, Clone)]
pub(crate) struct CurrentIdentity {
    /// Of the active style as read ([`name_and_strokes`]): once one is
    /// changed the record takes it from the style.
    style: [Print; 2],
    pub(crate) name: Option<String>,
    pub(crate) guid: Option<String>,
    pub(crate) strokes: Option<Option<crate::Strokes>>,
}

/// What a camera's up vector as read belongs to: the bits of the camera's
/// eye, target and up.
fn up_print(camera: &Camera) -> Print {
    let bits = |v: [f64; 3]| v.map(f64::to_bits);
    Print::of(&(bits(camera.eye_m), bits(camera.target_m), bits(camera.up)))
}

/// What the stored word of the scene at `index` belongs to: its saved
/// properties and stream flags, and whether it saves the environment, which
/// a setter changes without changing the word.
///
/// `unsaved` holds the scenes that do not save the environment
/// ([`RawModel::unsaved_environments`]).
fn word_print(model: &RawModel, index: usize, unsaved: &HashSet<usize>) -> Option<Print> {
    let scene = model.scenes.get(index)?;
    let unsaved = unsaved.contains(&index);
    Some(Print::of(&(scene.saved.0, scene.stream_flags, unsaved)))
}

/// The camera of `site` in `model`.
fn camera_at(model: &RawModel, site: Site) -> Option<&Camera> {
    match site {
        Site::View => model.camera.as_ref(),
        Site::Scene(i) => model.scenes.get(i)?.camera.as_ref(),
        Site::Definition(i) => model.definitions.get(i)?.thumbnail_camera.as_ref(),
    }
}

/// What the text of a saved style's record belongs to.
/// What a scene's thumbnail flag belongs to: its name and its thumbnail.
fn scene_flag_print(name: &str, thumbnail: Option<&[u8]>) -> Print {
    Print::of(&(name, thumbnail.map(image_print)))
}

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

/// The keys of the pairs of option sets, by the name of the set.
pub(crate) type OptionPairs = HashMap<String, HashSet<String>>;

/// The attributes, units and animation of a model, which the option sets
/// hold between them.
/// The keys of the pairs of an option set record (`0x61aa`).
pub(crate) fn option_keys(set: &Record) -> impl Iterator<Item = String> + '_ {
    (set.get(0x61AC).into_iter())
        .flat_map(|pairs| pairs.children())
        .filter(|r| r.tag == 0x61AD)
        .filter_map(|r| match &r.body {
            crate::archive_tree::Body::Leaf(key) => Some(String::from_utf8_lossy(key).into_owned()),
            crate::archive_tree::Body::Kids(_) => None,
        })
}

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

/// An undecoded field of the stream container (D7): a value a stream file
/// holds that the model has no field for. The stream reader keeps it only
/// where the file's value is not the one the writer writes without it
/// ([`crate::stream_defaults`], of the model as read); the stream writer
/// writes it back while its owner is as read, and its own value once the
/// owner changed. The archive has no place for any of them: an archive write
/// counts every one under [`CarriedFamily::UndecodedField`], as a stream
/// write counts each it replaces.
///
/// A field of a per-model owner is keyed by the owner's index in its list
/// and guarded by the owner's fingerprint ([`OpaqueField::owner`]); a field
/// of an entity is keyed by the entity's fingerprint, as face planes are.
///
/// Adding a field: a variant here and in [`OpaqueField::ALL`]; its default
/// in `stream_defaults.rs`; the file's value gathered in
/// `stream_read::Read17::opaque` and kept in `model.rs` (`keep_opaque` for an
/// owner, the run builder for an entity); and its use at its site in
/// `stream_build.rs`, through `Builder::opaque` or `Builder::opaque_entity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum OpaqueField {
    /// A definition's own layer list (§7.1): its one layer, whole but for
    /// its attribute container and line style (rulings R2.4), or none, and
    /// whether its active layer is null.
    DefinitionLayer,
    /// The 43 bytes `Def17.mid` (§7.1), where the writer's encoding of the
    /// definition's flag, point, behavior and kind differs.
    DefinitionMiddle,
    /// An edge whose two vertices are null (§6.2), which the model does not
    /// list: the fingerprint is that of its container
    /// (`archive_build::container_prints`), the place its own in the
    /// container's entity list, counted over every record of it.
    EdgeWithoutVertices,
    /// The four bytes after a guide line's bounds (§10.3), which the reader
    /// turns into a dash pattern.
    GuideTail,
    /// The convexity byte of a face's loop (§6.3), where the writer's own
    /// flag differs; the reader keeps no such flag. The other byte, the
    /// outer loop's, follows the loop's place.
    LoopConvex,
    /// The edge uses of a face's loop (§6.3, §16.4), where the edges and
    /// direction bytes are not those the writer finds from the loop's
    /// vertices: the number of the face ([`HeldLoops`]) stands for its
    /// fingerprint, the place is the loop's. Used while the loop and its own
    /// edges are as read.
    LoopUses,
    /// The definition list of a definition's own space (§7.1), which refers
    /// to definitions the model's list holds too: their indices, in order,
    /// which follow them. Written while the definition is as read, with
    /// those the model still holds.
    SpaceDefinitions,
    /// The material that the drawing base of a definition's space names
    /// (§5.1), which the model gives no definition. It is kept by the index
    /// of the material and follows it; written while the definition is as
    /// read and the model holds the material.
    SpaceMaterial,
    /// The items of a saved style's record (§10.8), where they are not the
    /// writer's for the style as read: the value types of its colors, or a
    /// value the settings do not hold (rulings C3). The archive goes by an
    /// item's id and value, which the style's settings and items hold.
    StyleItems,
    /// The edges of a container that no entity list names (§5.3), each
    /// stored only in the first face use that names it: the fingerprint is
    /// that of the container (`archive_build::container_prints`), the place
    /// 0; used while the edges of the run are as read too. The model lists
    /// them like any other edge.
    UnlistedEdges,
}

/// What an [`OpaqueField`] is keyed by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpaqueOwner {
    /// A definition, by its index; fingerprint [`definition_print`], and of
    /// the fields of its space that of the bytes beside them
    /// ([`constants::definition_print`]).
    Definition,
    /// An entity, by its fingerprint and a place within it.
    Entity,
    /// A saved style, by its index; fingerprint [`style_items_print`].
    Style,
}

impl OpaqueField {
    /// Every field, each once; the census of undecoded content lists them.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) const ALL: &'static [OpaqueField] = &[
        OpaqueField::DefinitionLayer,
        OpaqueField::DefinitionMiddle,
        OpaqueField::EdgeWithoutVertices,
        OpaqueField::GuideTail,
        OpaqueField::LoopConvex,
        OpaqueField::LoopUses,
        OpaqueField::SpaceDefinitions,
        OpaqueField::SpaceMaterial,
        OpaqueField::StyleItems,
        OpaqueField::UnlistedEdges,
    ];

    pub(crate) fn owner(self) -> OpaqueOwner {
        match self {
            OpaqueField::DefinitionLayer
            | OpaqueField::DefinitionMiddle
            | OpaqueField::SpaceDefinitions
            | OpaqueField::SpaceMaterial => OpaqueOwner::Definition,
            OpaqueField::EdgeWithoutVertices
            | OpaqueField::GuideTail
            | OpaqueField::LoopConvex
            | OpaqueField::LoopUses
            | OpaqueField::UnlistedEdges => OpaqueOwner::Entity,
            OpaqueField::StyleItems => OpaqueOwner::Style,
        }
    }
}

/// The value of an [`OpaqueField`] as read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum OpaqueValue {
    /// A definition's layer list.
    Layer(Box<DefinitionLayer>),
    /// A definition's layer list that is not kept: of two layers or more, or
    /// of one with an attribute container or a line style. The writer writes
    /// its own and says so.
    LayerNotKept,
    /// Bytes as stored.
    Bytes(Box<[u8]>),
    /// A style record's items.
    Items(Box<crate::stream_build::StyleItems>),
    /// An edge without vertices.
    Edge(EndlessEdge),
    /// The edge uses of a loop.
    Uses(Box<LoopUses>),
    /// A material, by its index; `None` once it was removed.
    Material(Option<usize>),
    /// Definitions, by index; `None` for one the model does not hold, or no
    /// longer.
    Definitions(Vec<Option<usize>>),
    /// The edges no entity list names.
    Unlisted(Box<UnlistedEdges>),
}

/// A definition's own layer list as stored (§7.1).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DefinitionLayer {
    /// The one layer of the list, with no attribute container, no line
    /// style and `zero` cleared; `None` for an empty list. The definitions
    /// that name one record share it.
    pub layer: Option<Arc<crate::stream_file::Layer17>>,
    /// The active layer is null rather than the layer of the list.
    pub null_active: bool,
}

/// The fields of an edge without vertices as stored: such an edge holds no
/// curve and no attribute container.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct EndlessEdge {
    pub pid: u32,
    /// As of `Entity::Edge`: hidden, the shadows, soft, smooth.
    pub flags: u8,
    /// Slots, as of an edge of a mesh.
    pub layer: u16,
    pub material: u16,
}

/// An edge without vertices to be written, in the entity list it was read
/// in.
#[derive(Debug, Clone, Copy)]
pub(crate) struct EndlessAt {
    /// The fingerprint of the list's container.
    pub print: u64,
    pub place: u32,
    pub edge: EndlessEdge,
}

/// The edges of a container that no entity list names.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UnlistedEdges {
    /// Of the edges of the run ([`entities::edges_print`]), which `places`
    /// index.
    pub edges: Print,
    /// In ascending order.
    pub places: Vec<usize>,
}

/// The edges to leave out of the entity list of a run.
#[derive(Debug, Clone)]
pub(crate) struct UnlistedAt {
    /// The fingerprint of the list's container.
    pub print: u64,
    pub places: Vec<usize>,
}

impl OpaqueValue {
    /// The bytes held, where they are `N`; else `or`.
    pub(crate) fn bytes_or<const N: usize>(&self, or: [u8; N]) -> [u8; N] {
        match self {
            OpaqueValue::Bytes(b) => (**b).try_into().unwrap_or(or),
            OpaqueValue::Layer(_)
            | OpaqueValue::LayerNotKept
            | OpaqueValue::Items(_)
            | OpaqueValue::Edge(_)
            | OpaqueValue::Uses(_)
            | OpaqueValue::Material(_)
            | OpaqueValue::Definitions(_)
            | OpaqueValue::Unlisted(_) => or,
        }
    }
}

/// The undecoded fields of a stream file (D7).
#[derive(Debug, Clone, Default)]
struct OpaqueValues {
    /// Of per-model owners, by field and the owner's index.
    owned: BTreeMap<(OpaqueField, usize), Kept<OpaqueValue>>,
    /// Of entities, by field, the entity's fingerprint and a place within
    /// it; shared by the copies a writer takes.
    entities: Arc<HashMap<(OpaqueField, u64, u32), OpaqueValue>>,
    /// In a copy [`Carried::matching`] made: the values of `owned` whose
    /// owner is no longer as read, while one is at their index.
    dropped: BTreeMap<(OpaqueField, usize), OpaqueValue>,
}

/// The fingerprint of a definition for its undecoded fields: what
/// `Def17.mid` encodes, and its name and guid.
pub(crate) fn definition_print(d: &crate::Definition) -> Print {
    Print::of(&(&d.name, &d.guid, d.kind, d.flag, d.point_m, &d.behavior))
}

/// The fingerprint of a guide line for its undecoded fields: its line and
/// its dash pattern.
pub(crate) fn guide_print(g: &crate::Guide) -> u64 {
    Print::of(&(g.point_m, g.direction, g.bounds, g.stipple)).0
}

/// The note of a write that does not write `count` carried values of
/// `family` as read.
pub(crate) fn replaced_note(family: CarriedFamily, count: usize) -> Note {
    Note::counted(
        NoteKind::CarriedValueReplaced(family),
        count,
        format!(
            "{count} {} of the file read are not in the written file as read: their owners changed, or the target has no place for them",
            family.describe()
        ),
    )
}

/// What reading a file keeps for writing it again. Not API: see
/// [`RawModel::carried`](crate::RawModel::carried).
#[doc(hidden)]
#[derive(Debug, Clone, Default)]
pub struct Carried {
    /// The watermarks a stream file holds the keep-aspect-ratio byte of
    /// set while they are not stretched (§10.8).
    hidden_aspect: HashSet<Print>,
    /// How many image records of the same bytes are before that of a
    /// watermark or of each material of one name and image, where any is.
    image_copies: HashMap<Print, Vec<u32>>,
    /// The load times read of each watermark's name and image, by its
    /// [`watermark_print`].
    watermark_times: HashMap<Print, WatermarkTimes>,
    /// The face planes (§5.2, §16.4 `0x0dad`), shared by the copies a writer
    /// takes.
    planes: Arc<Planes>,
    /// The plane offsets and circle spellings of arcs, shared as the planes
    /// are.
    arcs: Arc<Arcs>,
    /// The values of faces, texts and containers of a 2021+ file, shared as
    /// the planes are.
    as_read: Arc<AsRead>,
    /// The current-settings style document beside the settings read with
    /// it.
    working: Option<Box<WorkingStyle>>,
    /// The names of the styles read with their style documents.
    documented: Vec<String>,
    /// The camera byte `0x34ce` (§16.9), where it is not 0.
    cameras: BTreeMap<Site, Kept<u8>>,
    /// The paint-tool flag `0x7382` (§16.10), where it is not 0.
    paint_flags: BTreeMap<Site, Kept<u8>>,
    /// The scenes whose page display name `0x7153` is stored
    /// empty (§16.15); the fingerprint is of the scene's name.
    blank_page_names: BTreeMap<Site, Kept<()>>,
    /// The cameras of a stream file (§10.6) whose up vector the writers
    /// would turn upright; the fingerprint is [`up_print`].
    camera_ups: BTreeMap<Site, Kept<()>>,
    /// The saved word of each scene of a stream file of 2018 to 2020
    /// (§10.10) that is not the one the writer derives; the fingerprint is
    /// [`word_print`].
    scene_words: BTreeMap<usize, Kept<u32>>,
    /// What the current style's record of a stream file (§10.8) holds that
    /// is not the active style's; the fingerprint is [`current_guid_print`].
    current_identity: Option<Kept<CurrentIdentity>>,
    /// The persistent id of each definition of a stream file (§7.1) that an
    /// entity or an earlier object holds too; the fingerprint is
    /// [`definition_print`].
    definition_ids: BTreeMap<usize, Kept<u32>>,
    /// The place in its run's section planes of each active one of a stream
    /// file whose id is 0 (§10.3), which `GeometryRun::active_section` cannot
    /// name: by its container, the index of a definition or `None` for the
    /// model's own; the fingerprint is of the container's section planes
    /// without their ids ([`entities::Lists::sections_print`]).
    active_sections: BTreeMap<Option<usize>, Kept<usize>>,
    /// The thumbnail flag `0x7157` (§16.15), the first thumbnail byte of a
    /// stream scene (§10.10, **candidate**), of each scene where it is not
    /// the 1 the writer gives; the fingerprint is [`scene_flag_print`].
    scene_flags: BTreeMap<usize, Kept<u8>>,
    /// The records `(tag, bytes)` of the view's display settings whose
    /// values the current-settings document overrides (§16.14), as read;
    /// the fingerprint is of the view's settings.
    display_records: Option<Kept<Records>>,
    /// In a copy [`Carried::matching`] made, the records of
    /// `display_records` whose owner is no longer as read.
    display_records_dropped: Records,
    /// The records `0x7384` and `0x7387` of the view's display settings
    /// (§16.10, **candidate**), as read; the fingerprint is
    /// [`display_print`]. Written at the file's own row only.
    own_row_display: Option<Kept<Records>>,
    /// The strings `0x6a`, `0x6b`, `0x6c` and `0x6e` of `meta.dat`
    /// (§16.1).
    meta_strings: [Vec<u8>; 4],
    /// The option sets `0x61aa` (§16.12) in file order, each beside its
    /// name; the fingerprint is of the model's options.
    option_sets: Option<Kept<Vec<(String, Record)>>>,
    /// The option sets of a stream file (§10.5) as read, in file order; the
    /// fingerprint is of the model's options.
    stream_option_sets: Option<Kept<Vec<OptionSet>>>,
    /// The inventory of a release 7 file of the early build, whose display
    /// blocks are the shorter ones (§14); the fingerprint is of the view's
    /// rendering options.
    early_display: Option<Kept<Vec<(String, u32)>>>,
    /// The color `0x407b` of each line style, in list order (§16.14);
    /// `None` for a style read without one.
    line_colours: Vec<Option<[u8; 4]>>,
    /// The save-history entries read without a number `0xcd` (§16.27),
    /// which [`SaveEntry::build`] cannot tell from 0.
    unnumbered: BTreeMap<usize, Kept<()>>,
    /// The dictionary block of each material's document.
    material_blocks: BTreeMap<usize, Kept<MaterialBlock>>,
    /// The preview (`0x32ce`, §16.6) of each material that has one.
    material_previews: BTreeMap<usize, Kept<Vec<u8>>>,
    /// The preview of each layer's color material that has one.
    layer_previews: BTreeMap<usize, Kept<Vec<u8>>>,
    /// What each layer's color material stores beside its color, read from
    /// either container and written to both; the fingerprint is of the
    /// layer's name and color.
    layer_colours: BTreeMap<usize, Kept<LayerColour>>,
    /// The archive folder (`0x32cc`, §16.6) of each material; the
    /// fingerprint is of the material's name.
    material_folders: BTreeMap<usize, Kept<String>>,
    /// The archive folder of each layer's color material; the fingerprint
    /// is of the layer's name.
    layer_folders: BTreeMap<usize, Kept<String>>,
    /// The active style's own settings as read, for the modified flag
    /// (§16.14), by its index; the fingerprint is its guid.
    active_style: BTreeMap<usize, Kept<RenderingOptions>>,
    /// The `file_name` and `id` of each watermark image of a style document
    /// (§16.14), by document and place in its list.
    watermark_images: OfWatermarks<WatermarkImage>,
    /// The record of each watermark of a stream file that holds another of
    /// its name and image, by document and place in its list, beside the
    /// [`whole_watermark_print`].
    watermark_records: OfWatermarks<(WatermarkRecord, Print)>,
    /// Every one of those as read, by document and place, whatever became of
    /// the lists: the watermark's [`watermark_print`] and the same value.
    watermarks_read: Vec<(Print, WatermarkRecord, Print)>,
    /// The items of each style document that hold a color as variant type
    /// 5 (§16.14); the fingerprint is the style's guid.
    old_colours: BTreeMap<Document, Kept<BTreeSet<u32>>>,
    /// The text `0x6b6e` of each saved style record that has one.
    style_texts: BTreeMap<usize, Kept<String>>,
    /// The text `0x6b6e` of the current-settings record (`0x697b`).
    current_text: Option<Kept<String>>,
    /// The GUID `0x6b6d` of the current-settings record, where it is not
    /// the active style's (rulings R3.14); the fingerprint is
    /// [`current_guid_print`].
    current_guid: Option<Kept<[u8; 16]>>,
    /// In a copy [`Carried::matching`] made, the GUID of `current_guid`
    /// whose owner is no longer as read.
    current_guid_dropped: Option<[u8; 16]>,
    /// The payload of the nested block (`0x36b0`, §16.8) of a dictionary,
    /// by its owner and its place in the owner's dictionaries.
    nested: NestedBlocks,
    /// What each material's XML says beyond the model.
    material_sources: BTreeMap<usize, Kept<ReadSource>>,
    /// Each material's stored transparency, read from either container and
    /// written to both; the fingerprint is [`transparency_print`].
    material_transparency: BTreeMap<usize, Kept<Transparency>>,
    /// The name of the material whose folder each slot path read as a whole
    /// entry name lies in (§16.20), by the path.
    slot_owners: Arc<BTreeMap<String, String>>,
    /// The definitions read from a stream file, by index.
    stream_definitions: BTreeMap<usize, ()>,
    /// The undecoded fields of a stream file (D7).
    opaque: OpaqueValues,
    /// The entity lists and curve ends of either container, as read.
    entity_order: crate::entity_order::EntityOrder,
    /// The entry name `0x232a` of each definition thumbnail, written at the
    /// file's own row; the fingerprint is of the definition's name and
    /// image.
    thumbnail_names: BTreeMap<usize, Kept<String>>,
    /// The values held once per file, list or owner.
    pub(crate) values: file_values::FileValues,
    /// The records and entries at file level that the catalogue does not
    /// hold (design D8).
    pub(crate) unrecognized: Unrecognized,
    /// The values read where the writers emit a constant, each under its
    /// owner.
    constants: constants::Constants,
    /// What else holds an object such a value is of.
    constant_holders: constants::Holders,
}

/// The records of `model.dat` and `meta/meta.dat` at file level and the
/// archive entries that the catalogue does not hold (`archive_catalogue`,
/// design D8), as read.
/// They have no owner an edit can change: they are written back at the
/// file's own row and at a row of a higher model revision, unless a
/// persistent id read from the file was given anew, since a record might
/// name it. Elsewhere they are left out and counted.
#[derive(Debug, Clone, Default)]
pub(crate) struct Unrecognized {
    records: Vec<crate::archive_catalogue::FileRecord>,
    /// Entries of equal content share their bytes.
    entries: Vec<(String, std::sync::Arc<[u8]>)>,
    /// An entity or object read from the file was given another id.
    renewed: bool,
    /// The model revision of a file newer than any row, which the model
    /// reads as the newest: what it holds is of that revision, and no row
    /// is the file's own.
    newer: Option<u16>,
}

impl Unrecognized {
    pub(crate) fn read(
        &mut self,
        records: Vec<crate::archive_catalogue::FileRecord>,
        entries: Vec<(String, std::sync::Arc<[u8]>)>,
    ) {
        self.records = records;
        self.entries = entries;
    }

    /// The file read was of `revision`, newer than any row.
    pub(crate) fn read_newer(&mut self, revision: u16) {
        self.newer = Some(revision);
    }

    /// The revision of the file read, where newer than any row.
    pub(crate) fn newer(&self) -> Option<u16> {
        self.newer
    }

    /// The number of records and of entries held.
    pub(crate) fn counts(&self) -> (usize, usize) {
        (self.records.len(), self.entries.len())
    }

    /// An id read from the file was given anew.
    pub(crate) fn renew(&mut self) {
        self.renewed = true;
    }

    pub(crate) fn renewed(&self) -> bool {
        self.renewed
    }

    /// Leave everything out: the counts of the records and the entries.
    pub(crate) fn take(&mut self) -> (usize, usize) {
        let counts = self.counts();
        *self = Unrecognized::default();
        counts
    }

    /// Put the records in `top`, the record `0x01f4`, each after every known
    /// child of its parent and in the order read. A record whose settings
    /// section `top` does not hold is left out; the number left out.
    pub(crate) fn place_records(&self, top: &mut Record) -> usize {
        let mut lost = 0usize;
        for r in self.records.iter().filter(|r| !r.meta) {
            let parent = match r.section {
                None => Some(&mut *top),
                Some(s) => top.get_mut(s),
            };
            match parent.and_then(Record::children_mut) {
                Some(kids) => kids.push(Record::leaf(r.tag, r.bytes.clone())),
                None => lost = lost.saturating_add(1),
            }
        }
        lost
    }

    /// Put the records of `meta.dat` in `meta`, the bytes of the file, each
    /// last under its top record and in the order read.
    pub(crate) fn place_meta_records(&self, meta: &mut Vec<u8>) {
        let records = self.records.iter().filter(|r| r.meta);
        let added: Vec<u8> = records
            .flat_map(|r| Record::leaf(r.tag, r.bytes.clone()).to_bytes())
            .collect();
        if added.is_empty() {
            return;
        }
        // The top record is `u16 tag | u32 length | children` and is the
        // whole file as written.
        let length = (meta.len().checked_sub(6))
            .and_then(|n| n.checked_add(added.len()))
            .and_then(|n| u32::try_from(n).ok());
        let Some(length) = length else { return };
        if let Some(field) = meta.get_mut(2..6) {
            field.copy_from_slice(&length.to_le_bytes());
        }
        meta.extend(added);
    }

    /// Put the entries in `doc` last before `model.dat`, in the order read.
    /// One whose name the writer has used is left out; the number left out.
    /// Entries can share their content, and `doc` holds a copy for each.
    pub(crate) fn place_entries(
        &self,
        doc: &mut crate::ArchiveDocument,
        repeats: &crate::budget::Repeats,
    ) -> Result<usize, crate::Error> {
        let mut lost = 0usize;
        let mut copied = std::collections::HashSet::new();
        for (name, content) in &self.entries {
            if doc.entry(name).is_some() {
                lost = lost.saturating_add(1);
            } else {
                if !copied.insert(content.as_ptr()) {
                    repeats.charge(1, content.len())?;
                }
                doc.set_entry(name, content.to_vec());
            }
        }
        Ok(lost)
    }
}

/// The notes of a write that leaves out `records` file-level records and
/// `entries` entries the catalogue does not hold.
pub(crate) fn unrecognized_notes(records: usize, entries: usize) -> Vec<Note> {
    [
        (CarriedFamily::FileLevelRecord, records),
        (CarriedFamily::ArchiveEntry, entries),
    ]
    .into_iter()
    .filter(|&(_, n)| n > 0)
    .map(|(family, n)| replaced_note(family, n))
    .collect()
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

    /// Keeps which cameras of `model`, read from a stream file, have an up
    /// vector the writers would replace. One that is not finite is not kept:
    /// a write reports it and stores another.
    pub(crate) fn read_camera_ups(&mut self, model: &RawModel) {
        let scenes = (0..model.scenes.len()).map(Site::Scene);
        let definitions = (0..model.definitions.len()).map(Site::Definition);
        for site in [Site::View].into_iter().chain(scenes).chain(definitions) {
            let Some(camera) = camera_at(model, site) else {
                continue;
            };
            let upright = crate::archive_build::upright(camera);
            if camera.up.iter().all(|x| x.is_finite())
                && upright.map(f64::to_bits) != camera.up.map(f64::to_bits)
            {
                let print = up_print(camera);
                self.camera_ups.insert(site, Kept { print, value: () });
            }
        }
    }

    /// Keeps the saved words of the scenes of `model`, read from a stream
    /// file of 2018 to 2020, that the writer would not derive.
    pub(crate) fn read_scene_words(&mut self, model: &RawModel) {
        let unsaved = model.unsaved_environments();
        for (i, scene) in model.scenes.iter().enumerate() {
            let value = scene.saved.0;
            if model.newer_scene_word(i, true, &unsaved) == value {
                continue;
            }
            if let Some(print) = word_print(model, i, &unsaved) {
                self.scene_words.insert(i, Kept { print, value });
            }
        }
    }

    /// `name`, `guid` and `strokes` are those of the current style's record
    /// of a stream file whose styles are `styles`.
    pub(crate) fn read_current_identity(
        &mut self,
        styles: &[Style],
        active: Option<usize>,
        features: &Features,
        name: String,
        guid: String,
        strokes: &Option<crate::Strokes>,
    ) {
        let style = styles.get(active.unwrap_or(0));
        let value = CurrentIdentity {
            style: name_and_strokes(style),
            name: style.is_none_or(|s| name != s.name).then_some(name),
            guid: style.is_none_or(|s| guid != s.guid).then_some(guid),
            strokes: style
                .is_none_or(|s| *strokes != s.strokes)
                .then(|| strokes.clone()),
        };
        if value.name.is_none() && value.guid.is_none() && value.strokes.is_none() {
            return;
        }
        if let Some(print) = current_identity_print(styles, active, features) {
            self.current_identity = Some(Kept { print, value });
        }
    }

    /// Keeps the ids of the definitions of `model`, read from a stream file,
    /// that the writer would give to another holder.
    pub(crate) fn read_definition_ids(&mut self, model: &RawModel) {
        let claims = crate::ids::Claims::of(model, std::iter::empty());
        for (i, d) in model.definitions.iter().enumerate() {
            let claim = claims.definition(i);
            if claim.held != claim.kept {
                let (print, value) = (definition_print(d), claim.held);
                self.definition_ids.insert(i, Kept { print, value });
            }
        }
    }

    /// Keeps the active section planes `found` in the runs of `model`, by
    /// their places, whose id is 0.
    pub(crate) fn read_active_sections(&mut self, model: &RawModel, found: &[(usize, usize)]) {
        if found.is_empty() {
            return;
        }
        let lists = entities::Lists::of(model);
        for &(run, value) in found {
            let Some(container) = lists.container_of(model, run) else {
                continue;
            };
            if let Some(print) = lists.sections_print(model, container) {
                self.active_sections
                    .insert(container, Kept { print, value });
            }
        }
    }

    /// The id the definition at `index` was read with and another holds too;
    /// in a copy [`matching`](Self::matching) made, while it is as read.
    pub(crate) fn definition_id(&self, index: usize) -> Option<u32> {
        self.definition_ids.get(&index).map(|k| k.value)
    }

    /// The place of the active section plane of each run of `model` whose
    /// active plane has the id 0; in a copy [`matching`](Self::matching)
    /// made, while the section planes of the container are as read.
    pub(crate) fn active_sections_of(&self, model: &RawModel) -> BTreeMap<usize, usize> {
        if self.active_sections.is_empty() {
            return BTreeMap::new();
        }
        let lists = entities::Lists::of(model);
        (self.active_sections.iter())
            .filter_map(|(&container, kept)| {
                let run = lists.run_of(model, container)?;
                let unnamed = model.geometry.get(run)?.active_section == Some(0);
                unnamed.then_some((run, kept.value))
            })
            .collect()
    }

    /// Whether anything is kept by the key of a face.
    pub(crate) fn has_face_values(&self) -> bool {
        !self.planes.0.is_empty()
            || !self.as_read.faces.is_empty()
            || !self.opaque.entities.is_empty()
    }

    /// Whether the camera at `site` is written with the up vector it holds:
    /// in a copy [`matching`](Self::matching) made.
    pub(crate) fn holds_up(&self, site: Site) -> bool {
        self.camera_ups.contains_key(&site)
    }

    /// The stored word of the scene at `index`, in a copy
    /// [`matching`](Self::matching) made, while the scene is as read.
    pub(crate) fn scene_word(&self, index: usize) -> Option<u32> {
        self.scene_words.get(&index).map(|k| k.value)
    }

    /// The current style's own name, GUID and strokes; in a copy
    /// [`matching`](Self::matching) made, only while their owner is as read.
    pub(crate) fn current_identity(&self) -> Option<&CurrentIdentity> {
        self.current_identity.as_ref().map(|k| &k.value)
    }

    /// Whether `written`, what a write takes of this, lacks one of them.
    pub(crate) fn loses_identity(&self, written: &Carried) -> bool {
        let held = |c: &Carried| {
            c.current_identity().map_or([false; 3], |i| {
                [i.name.is_some(), i.guid.is_some(), i.strokes.is_some()]
            })
        };
        held(self) != held(written)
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

    /// The scene at `index`, called `name`, stores an empty display name.
    pub(crate) fn read_blank_page_name(&mut self, index: usize, name: &str) {
        let print = Print::of(&name);
        self.blank_page_names
            .insert(Site::Scene(index), Kept { print, value: () });
    }

    /// The scene at `index`, called `name` and with the image `thumbnail`,
    /// stores `flag` as its thumbnail flag.
    pub(crate) fn read_scene_flag(
        &mut self,
        index: usize,
        name: &str,
        thumbnail: Option<&[u8]>,
        flag: u8,
    ) {
        if flag != 1 {
            let print = scene_flag_print(name, thumbnail);
            self.scene_flags.insert(index, Kept { print, value: flag });
        }
    }

    /// `ro` is the view's settings as read, `records` its display records
    /// and `read` the settings they hold: a record whose value is not that
    /// of `ro`, which the current-settings document overrode, is kept.
    pub(crate) fn read_display_records(
        &mut self,
        ro: &RenderingOptions,
        read: &RenderingOptions,
        records: Records,
    ) {
        let mut tags: BTreeSet<u16> = crate::settings::RO_FIELDS
            .iter()
            .zip(ro.values().into_iter().zip(read.values()))
            .filter(|(_, ((_, a), (_, b)))| a != b)
            .map(|(f, _)| f.tag)
            .collect();
        // The edges mode has no record of its own: it is `0x7341`'s value.
        if ro.edges_mode != read.edges_mode {
            tags.insert(0x7341);
        }
        tags.remove(&0);
        let value: Vec<_> = records
            .into_iter()
            .filter(|(t, _)| tags.contains(t))
            .collect();
        if !value.is_empty() {
            let print = Print::rendering(ro);
            self.display_records = Some(Kept { print, value });
        }
    }

    /// `records` are the view's display records that the model has no
    /// setting for, `ro` the view's settings and `active` the active style,
    /// all as read.
    pub(crate) fn read_own_row_display(
        &mut self,
        ro: Option<&RenderingOptions>,
        active: Option<&Style>,
        records: Records,
    ) {
        if !records.is_empty() {
            self.own_row_display = display_print(ro, active).map(|print| Kept {
                print,
                value: records,
            });
        }
    }

    /// The thumbnail of the definition at `index` of `model` is the entry
    /// `path`. A path that is no plain name below `thumbnails/` is not kept.
    pub(crate) fn read_thumbnail_name(&mut self, model: &RawModel, index: usize, path: &str) {
        let plain = path.strip_prefix("thumbnails/").is_some_and(|name| {
            !name.contains(['/', '\\', '\0']) && !matches!(name, "" | "." | "..")
        });
        if let Some(print) = file_values::thumbnail_print(model, index).filter(|_| plain) {
            let value = path.to_string();
            self.thumbnail_names.insert(index, Kept { print, value });
        }
    }

    pub(crate) fn thumbnail_name(&self, definition: usize) -> Option<&str> {
        self.thumbnail_names
            .get(&definition)
            .map(|k| k.value.as_str())
    }

    /// Drop the entry names, for a write at another row.
    pub(crate) fn take_thumbnail_names(&mut self) {
        self.thumbnail_names.clear();
    }

    pub(crate) fn read_slot_owners(&mut self, owners: BTreeMap<String, String>) {
        self.slot_owners = Arc::new(owners);
    }

    pub(crate) fn read_planes(&mut self, planes: Planes) {
        self.planes = Arc::new(planes);
    }

    pub(crate) fn read_entity_order(&mut self, order: crate::entity_order::EntityOrder) {
        self.entity_order = order;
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

    /// `sets` are the option sets of the stream file the model was read
    /// from; there may be none.
    pub(crate) fn read_stream_option_sets(
        &mut self,
        sets: Vec<OptionSet>,
        attributes: &[Attribute],
        units: &Units,
        animation: &Animation,
    ) {
        let print = options_print(attributes, units, animation);
        self.stream_option_sets = Some(Kept { print, value: sets });
    }

    /// `map` is the inventory of a file of the early build of release 7,
    /// whose view's display settings are `rendering`.
    pub(crate) fn read_early_display(
        &mut self,
        map: Vec<(String, u32)>,
        rendering: Option<&RenderingOptions>,
    ) {
        if let Some(ro) = rendering {
            let print = Print::rendering(ro);
            self.early_display = Some(Kept { print, value: map });
        }
    }

    /// The inventory of the early build, while the view's display settings
    /// are as read: in a copy [`matching`](Self::matching) made.
    pub(crate) fn early_map(&self) -> Option<&[(String, u32)]> {
        self.early_display.as_ref().map(|k| k.value.as_slice())
    }

    /// The options of the model changed by a call that set them: the stream
    /// option sets no longer stand for them. The pairs still count as read.
    pub(crate) fn drop_stream_option_sets(&mut self) {
        if let Some(kept) = &mut self.stream_option_sets {
            kept.print = Print::of(&());
        }
    }

    pub(crate) fn read_line_colours(&mut self, colours: Vec<Option<[u8; 4]>>) {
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
        if let Some(stored) = source.stored {
            self.read_transparency(index, material, stored);
        }
        self.material_sources.insert(
            index,
            Kept {
                print,
                value: ReadSource {
                    source,
                    image,
                    texture: texture_print(material),
                },
            },
        );
    }

    pub(crate) fn read_transparency(
        &mut self,
        index: usize,
        material: &Material,
        value: Transparency,
    ) {
        let print = transparency_print(material);
        self.material_transparency
            .insert(index, Kept { print, value });
    }

    /// The stored transparency of `material`, the one at `index`, while its
    /// name, colors and opacity are as read. In an archive write, which
    /// gives the material's physically based properties `pbr`, an unused
    /// value that these hold too is theirs; a stream file has no place for
    /// theirs.
    pub(crate) fn transparency(
        &self,
        index: usize,
        material: &Material,
        pbr: Option<&crate::PbrMaterial>,
    ) -> Option<Transparency> {
        let kept = self.material_transparency.get(&index)?;
        let (Material::Solid { opacity, .. } | Material::Textured { opacity, .. }) = material;
        let theirs = kept.value.flag != 1
            && *opacity >= 1.0
            && pbr.is_some_and(|p| {
                p.trans_unused.unwrap_or(1.0).to_bits() != kept.value.value.to_bits()
            });
        (!theirs && kept.print == transparency_print(material)).then_some(kept.value)
    }

    /// The stored transparency read for the material at `index` that is no
    /// longer written as it is.
    pub(crate) fn transparency_dropped(
        &self,
        index: usize,
        material: &Material,
        pbr: Option<&crate::PbrMaterial>,
    ) -> Option<Transparency> {
        let kept = self.material_transparency.get(&index)?;
        (self.transparency(index, material, pbr).is_none()).then_some(kept.value)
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

    pub(crate) fn read_layer_colour(&mut self, index: usize, layer: &Layer, value: LayerColour) {
        let print = layer_preview_print(layer);
        self.layer_colours.insert(index, Kept { print, value });
    }

    pub(crate) fn read_material_folder(
        &mut self,
        index: usize,
        material: &Material,
        folder: String,
    ) {
        let print = name_print(material);
        let value = folder;
        self.material_folders.insert(index, Kept { print, value });
    }

    pub(crate) fn read_layer_folder(&mut self, index: usize, layer: &Layer, folder: String) {
        let print = Print::of(&layer.name);
        let value = folder;
        self.layer_folders.insert(index, Kept { print, value });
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

    /// `guid` is that of the current-settings record of a model whose
    /// styles are `styles`; it is kept where it is not the active style's.
    pub(crate) fn read_current_guid(
        &mut self,
        styles: &[Style],
        active: Option<usize>,
        features: &Features,
        guid: Option<[u8; 16]>,
    ) {
        let own = active
            .and_then(|i| styles.get(i))
            .and_then(|s| crate::archive_build::guid_bytes(&s.guid));
        if let (Some(print), Some(guid)) = (current_guid_print(styles, active, features), guid) {
            if Some(guid) != own {
                self.current_guid = Some(Kept { print, value: guid });
            }
        }
    }

    /// The current style of a stream file, where its items are not the
    /// writer's (rulings R2.6, R14.1).
    pub(crate) fn read_stream_working(&mut self, working: WorkingStyle) {
        self.working = Some(Box::new(working));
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

    pub(crate) fn read_image_copies(&mut self, copies: HashMap<Print, Vec<u32>>) {
        self.image_copies = copies;
    }

    /// Which image record that of each material is.
    pub(crate) fn material_image_copies(&self) -> ImageCopies<'_> {
        ImageCopies {
            read: &self.image_copies,
            given: HashMap::new(),
        }
    }

    /// Which of the image records of the same bytes that of `watermark` is:
    /// 0 for the first, and for one the file did not hold.
    pub(crate) fn watermark_image_copy(&self, watermark: &Watermark) -> u32 {
        if self.image_copies.is_empty() {
            return 0;
        }
        let copies = self.image_copies.get(&whole_watermark_print(watermark));
        copies.and_then(|c| c.first()).copied().unwrap_or(0)
    }

    /// `records` are those of the watermarks of `model` by document and place,
    /// kept where a name and image has several.
    pub(crate) fn read_watermark_records(
        &mut self,
        model: &RawModel,
        records: &[((Document, usize), WatermarkRecord)],
    ) {
        let mut read = Vec::with_capacity(records.len());
        let mut slots: HashMap<Print, HashSet<u32>> = HashMap::new();
        let mut wholes: HashMap<u32, Print> = HashMap::new();
        for &((document, i), record) in records {
            let Some((guid, list)) = watermark_list(model, document) else {
                continue;
            };
            if let Some(w) = list.get(i) {
                let shared = watermark_print(None, w);
                slots.entry(shared).or_default().insert(record.slot);
                let print = watermark_print(guid, w);
                let whole = whole_watermark_print(w);
                wholes.insert(record.slot, whole);
                let value = (record, whole);
                read.push(((document, i), shared, Kept { print, value }));
            }
        }
        for (_, _, Kept { value, .. }) in &mut read {
            let (record, whole) = value;
            let differs = |slot: &mut u32| wholes.get(slot) != Some(whole);
            record.viewed.take_if(differs);
        }
        read.retain(|(_, shared, _)| slots.get(shared).is_some_and(|s| s.len() > 1));
        read.sort_by_key(|r| r.0);
        for (place, shared, kept) in read {
            let (record, whole) = kept.value;
            self.watermarks_read.push((shared, record, whole));
            self.watermark_records.insert(place, kept);
        }
    }

    /// Give each watermark of `model` the record it was read from: one equal
    /// to a record read is of that, wherever it is listed now, and an edited
    /// one is of its own unless another watermark is equal to that still.
    fn follow_watermark_records(&mut self, model: &RawModel) {
        if self.watermarks_read.is_empty() {
            return;
        }
        let known = &known_records(&self.watermarks_read);
        let records = &mut self.watermark_records;
        follow_watermarks(records, model, |read, guid, list| {
            record_places(read, guid, list, known)
        });
        let mut held = HashSet::new();
        let documents = (0..model.styles.len()).map(Some).chain([None]);
        for document in documents {
            let Some((guid, list)) = watermark_list(model, document) else {
                continue;
            };
            for (i, w) in list.iter().enumerate() {
                let whole = whole_watermark_print(w);
                let own = (records.get(&(document, i))).filter(|k| k.value.1 == whole);
                if let Some(own) = own {
                    held.insert(own.value.0.slot);
                } else if let Some(&record) = known.get(&whole) {
                    held.insert(record.slot);
                    let print = watermark_print(guid, w);
                    let value = (record, whole);
                    records.insert((document, i), Kept { print, value });
                }
            }
        }
        records.retain(|&(document, i), kept| {
            let (record, whole) = &kept.value;
            let list = watermark_list(model, document).map_or(&[][..], |l| l.1);
            !held.contains(&record.slot)
                || (list.get(i)).is_some_and(|w| whole_watermark_print(w) == *whole)
        });
    }

    /// The names and images ([`watermark_print`]) of the watermarks the file
    /// held several records of.
    pub(crate) fn several_records(&self) -> HashSet<Print> {
        self.watermarks_read.iter().map(|r| r.0).collect()
    }

    /// The record the watermark at `index` of the list of `document` was
    /// read from ([`matching`](Self::matching)), and whether it is all as
    /// read.
    pub(crate) fn watermark_record(
        &self,
        document: Document,
        index: usize,
        watermark: &Watermark,
    ) -> Option<(WatermarkRecord, bool)> {
        let (record, whole) = self.watermark_records.get(&(document, index))?.value;
        Some((record, whole_watermark_print(watermark) == whole))
    }

    pub(crate) fn read_hidden_aspect(&mut self, prints: Vec<Print>) {
        self.hidden_aspect = prints.into_iter().collect();
    }

    /// Whether `watermark` was read with the hidden keep-aspect-ratio byte
    /// set.
    pub(crate) fn hidden_aspect(&self, watermark: &Watermark) -> bool {
        !self.hidden_aspect.is_empty()
            && self
                .hidden_aspect
                .contains(&watermark_print(None, watermark))
    }

    /// The times of the watermarks of `model` as read, and those of the
    /// `records` of a 2021+ file, each with its name and image. Of two
    /// records of one name and image the first counts, as one is written.
    pub(crate) fn read_watermark_times(
        &mut self,
        model: &RawModel,
        records: &[crate::archive_settings::RecordTime],
    ) {
        for w in file_values::every_watermark(model) {
            let times = self.watermark_times.entry(watermark_print(None, w));
            times.or_default().listed.insert(w.time);
        }
        for (name, image, time) in records {
            let print = watermark_print_of(None, name, *image);
            if let Some(times) = self.watermark_times.get_mut(&print) {
                times.record.get_or_insert(*time);
            }
        }
    }

    /// The times read of `watermark`'s name and image, while its own is one
    /// of them.
    fn times_as_read(&self, watermark: &Watermark) -> Option<&WatermarkTimes> {
        if self.watermark_times.is_empty() {
            return None;
        }
        (self.watermark_times.get(&watermark_print(None, watermark)))
            .filter(|t| t.listed.contains(&watermark.time))
    }

    /// The load time to write for `watermark`: its own, a 0 the file read
    /// holds too. A 0 no file gave is the time of writing.
    pub(crate) fn watermark_time(&self, watermark: &Watermark) -> u32 {
        if watermark.time != 0 || self.times_as_read(watermark).is_some() {
            watermark.time
        } else {
            crate::env::now_secs()
        }
    }

    /// `watermark` with the time to write.
    pub(crate) fn timed(&self, watermark: &Watermark) -> Watermark {
        Watermark {
            time: self.watermark_time(watermark),
            ..watermark.clone()
        }
    }

    /// The load time to write in the record of `watermark`'s name and image:
    /// that of the record read, while the watermark's time is as read.
    pub(crate) fn watermark_record_time(&self, watermark: &Watermark) -> u32 {
        self.times_as_read(watermark)
            .and_then(|t| t.record)
            .unwrap_or_else(|| self.watermark_time(watermark))
    }

    /// Key what was read of the current view's watermarks by where they are
    /// now, before one is removed. What has no place keeps its key.
    pub(crate) fn place_watermarks(&mut self, list: &[Watermark]) {
        place_current(&mut self.watermark_images, list, places_by_name);
        if self.watermark_records.is_empty() {
            return;
        }
        let known = &known_records(&self.watermarks_read);
        place_current(&mut self.watermark_records, list, |read, guid, list| {
            record_places(read, guid, list, known)
        });
    }

    /// `taken` was taken out of a model, which is `model` now: the values
    /// of what is gone are dropped, the others move with their owners.
    /// `styles` are the names of the styles that are gone, `active` says
    /// that the active one is among them, and `text` that the text of the
    /// current settings matched before. `places` is
    /// [`places_after`](Self::places_after) the model before.
    pub(crate) fn cut(
        &mut self,
        taken: &Removal,
        model: &RawModel,
        styles: &[String],
        active: bool,
        text: bool,
        places: &constants::PlacesAfter,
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
            rekey(&mut self.camera_ups, site);
            rekey(&mut self.paint_flags, site);
            rekey(&mut self.blank_page_names, site);
            rekey(&mut self.thumbnail_names, |i| taken.definitions.moved(i));
        }
        if !taken.definitions.is_empty() {
            rekey(&mut self.stream_definitions, |i| taken.definitions.moved(i));
            rekey(&mut self.definition_ids, |i| taken.definitions.moved(i));
            rekey(&mut self.active_sections, |container| match container {
                Some(i) => taken.definitions.moved(i).map(Some),
                None => Some(None),
            });
            for kept in self.opaque.owned.values_mut() {
                if let OpaqueValue::Definitions(held) = &mut kept.value {
                    for i in held {
                        *i = i.and_then(|i| taken.definitions.moved(i));
                    }
                }
            }
        }
        if !taken.definitions.is_empty() || !taken.styles.is_empty() {
            rekey(&mut self.opaque.owned, |(field, i)| match field.owner() {
                OpaqueOwner::Definition => Some((field, taken.definitions.moved(i)?)),
                OpaqueOwner::Style => Some((field, taken.styles.moved(i)?)),
                OpaqueOwner::Entity => Some((field, i)),
            });
        }
        if !taken.scenes.is_empty() {
            rekey(&mut self.scene_flags, |i| taken.scenes.moved(i));
            rekey(&mut self.scene_words, |i| taken.scenes.moved(i));
        }
        if !taken.materials.is_empty() {
            let material = |i| taken.materials.moved(i);
            rekey(&mut self.material_blocks, material);
            rekey(&mut self.material_previews, material);
            rekey(&mut self.material_sources, material);
            rekey(&mut self.material_transparency, material);
            rekey(&mut self.material_folders, material);
            for kept in self.opaque.owned.values_mut() {
                if let OpaqueValue::Material(held) = &mut kept.value {
                    *held = held.and_then(material);
                }
            }
        }
        if !taken.layers.is_empty() {
            rekey(&mut self.layer_previews, |i| taken.layers.moved(i));
            rekey(&mut self.layer_colours, |i| taken.layers.moved(i));
            rekey(&mut self.layer_folders, |i| taken.layers.moved(i));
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
            let place = |(d, i): (Document, usize)| match d {
                None => Some((None, taken.watermarks.moved(i)?)),
                Some(_) => Some((document(d)?, i)),
            };
            rekey(&mut self.watermark_images, place);
            rekey(&mut self.watermark_records, place);
        }
        if active {
            // These belong to the active style.
            self.current_text = None;
            self.current_guid = None;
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
        self.values
            .cut(|i| taken.definitions.moved(i), |i| taken.styles.moved(i));
        self.move_nested(|owner| taken.owner(owner));
        self.entity_order.cut(taken);
        self.cut_constants(taken, places);
    }

    /// Give the nested blocks the owners `to` says; `None` drops one.
    pub(crate) fn move_nested(&mut self, to: impl Fn(Owner) -> Option<Owner>) {
        self.values.move_owners(&to);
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
                let i = gone
                    .binary_search(&i)
                    .err()
                    .and_then(|n| i.checked_sub(n))?;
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
            || self
                .stream_option_sets
                .as_ref()
                .is_some_and(|k| k.print == now())
    }

    /// The attributes changed beside what a call was asked to change.
    pub(crate) fn keep_option_sets(&mut self, model: &RawModel) {
        let print = options_print(&model.attributes, &model.units, &model.animation);
        if let Some(kept) = &mut self.option_sets {
            kept.print = print;
        }
        if let Some(kept) = &mut self.stream_option_sets {
            kept.print = print;
        }
    }

    /// A style named `old` is named `new`; `shared` where another one still
    /// has the old name.
    pub(crate) fn rename_style(&mut self, old: &str, new: &str, shared: bool) {
        if let Some(at) = self.documented.iter().position(|n| n == old) {
            if shared {
                self.documented.push(new.into());
            } else if let Some(name) = self.documented.get_mut(at) {
                *name = new.into();
            }
        }
    }

    /// The material at `position` of `materials`, which hold its old name
    /// `old` still, gets the name `new`.
    pub(crate) fn rename_material(
        &mut self,
        materials: &[Material],
        layers: &[Layer],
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
        let folder = if shared {
            let mut names = crate::archive_build::FolderNames::default();
            let (folders, ..) =
                crate::archive_build::document_folders(materials, layers, self, &mut names);
            let Some(folder) = folders.into_iter().nth(position) else {
                return;
            };
            Some(folder)
        } else {
            None
        };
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

    /// The face at the ordinal `at` of the `of` faces of the fingerprint
    /// `print` in the model, each of `loops` loops, has the fingerprint `now`,
    /// which no other has. It keeps its values, and those after it theirs, at
    /// the ordinals they have now.
    fn follow_shared(&mut self, print: u64, (at, of): (u32, u32), now: u64, loops: usize) {
        let keys: Vec<u64> = (at..of).map(|n| FaceKeys::key(print, n)).collect();
        // The value at each key goes to the one before, the first to `now`.
        fn shift<T>(keys: &[u64], now: u64, mut change: impl FnMut(u64, Option<T>) -> Option<T>) {
            let mut value = None;
            for &key in keys.iter().rev() {
                value = change(key, value);
            }
            change(now, value);
        }
        if keys.iter().any(|k| self.planes.0.contains_key(k)) {
            let planes = &mut Arc::make_mut(&mut self.planes).0;
            shift(&keys, now, |k, v| match v {
                Some(v) => planes.insert(k, v),
                None => planes.remove(&k),
            });
        }
        if keys.iter().any(|k| self.as_read.faces.contains_key(k)) {
            let faces = &mut Arc::make_mut(&mut self.as_read).faces;
            shift(&keys, now, |k, v| match v {
                Some(v) => faces.insert(k, v),
                None => faces.remove(&k),
            });
        }
        let field = OpaqueField::LoopConvex;
        for place in 0..u32::try_from(loops).unwrap_or(u32::MAX) {
            let held = &self.opaque.entities;
            if !keys.iter().any(|&k| held.contains_key(&(field, k, place))) {
                continue;
            }
            let entities = Arc::make_mut(&mut self.opaque.entities);
            shift(&keys, now, |k, v| match v {
                Some(v) => entities.insert((field, k, place), v),
                None => entities.remove(&(field, k, place)),
            });
        }
    }

    /// The face of the fingerprint `print` ([`Planes::print`]), of `loops`
    /// loops, has the fingerprint `now`; it was the only one read of its own.
    /// Its values stay under `print` too while `still_held` says another face has that fingerprint: a face
    /// that shared the id and kept it keeps its values.
    pub(crate) fn follow_plane(
        &mut self,
        print: u64,
        now: u64,
        loops: usize,
        still_held: impl FnOnce() -> bool,
    ) {
        if self.planes.0.contains_key(&print) {
            Arc::make_mut(&mut self.planes).follow(print, now);
        }
        let Ok(loops) = u32::try_from(loops) else {
            return;
        };
        let field = OpaqueField::LoopConvex;
        let held: Vec<u32> = (0..loops)
            .filter(|&place| self.opaque.entities.contains_key(&(field, print, place)))
            .collect();
        if held.is_empty() && !self.as_read.faces.contains_key(&print) {
            return;
        }
        let keep = still_held();
        if let Some(&bits) = self.as_read.faces.get(&print) {
            let faces = &mut Arc::make_mut(&mut self.as_read).faces;
            if !keep {
                faces.remove(&print);
            }
            faces.insert(now, bits);
        }
        for place in held {
            let was = (field, print, place);
            if let Some(v) = self.opaque.entities.get(&was).cloned() {
                let entities = Arc::make_mut(&mut self.opaque.entities);
                if !keep {
                    entities.remove(&was);
                }
                entities.insert((field, now, place), v);
            }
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
    /// `owner`; a face keeps its plane too, and a text its records.
    pub(crate) fn carry_id<R>(&mut self, owner: Owner, change: impl FnOnce(&mut Model) -> R) -> R {
        let print = |m: &RawModel| match owner {
            Owner::Face(r, i) => {
                let mesh = &m.geometry.get(r)?.mesh;
                let face = mesh.faces.get(i)?;
                let loops = face.holes.len().saturating_add(1);
                Some((Planes::print(face, &mesh.vertices), loops))
            }
            _ => None,
        };
        let curve = |m: &RawModel| match owner {
            Owner::Curve(r, i) => {
                let c = m.geometry.get(r)?.curves.get(i)?;
                Some((c.pid, c.arc.clone()?))
            }
            _ => None,
        };
        let text = |m: &RawModel| match owner {
            Owner::Text(i) => m.texts.get(i).map(text_print),
            _ => None,
        };
        let was_text = text(&self.raw);
        let was = print(&self.raw);
        let was_arc = curve(&self.raw);
        // Among the faces of one fingerprint, its ordinal and their number.
        let shared = match (owner, was) {
            (Owner::Face(r, i), Some((print, _))) if self.raw.carried.planes.shares(print) => {
                let runs = &self.raw.geometry;
                let own = runs.get(r).and_then(|run| run.mesh.faces.get(i));
                let pid = own.map(|f| f.pid);
                let mut held = (0, 0);
                for (n, run) in runs.iter().enumerate() {
                    for (k, f) in run.mesh.faces.iter().enumerate() {
                        if Some(f.pid) == pid && Planes::print(f, &run.mesh.vertices) == print {
                            held.0 = u32::saturating_add(held.0, u32::from((n, k) < (r, i)));
                            held.1 = u32::saturating_add(held.1, 1);
                        }
                    }
                }
                Some(held)
            }
            _ => None,
        };
        let out = self.carry_of(
            |m, o| o == owner || is_fragile(m, o),
            |m| m.carry_loops(change),
        );
        if let (Some(was), Some(now)) = (was_text, text(&self.raw)) {
            if let Some(&records) = self.raw.carried.as_read.texts.get(&was) {
                // A text that shared the id and kept it keeps its records.
                let keep = self.raw.texts.iter().any(|x| text_print(x) == was);
                let texts = &mut Arc::make_mut(&mut self.raw.carried.as_read).texts;
                if !keep {
                    texts.remove(&was);
                }
                texts.insert(now, records);
            }
        }
        if let (Some((was, loops)), Some((now, _))) = (was, print(&self.raw)) {
            if let Some(shared) = shared.filter(|_| was != now) {
                (self.raw.carried).follow_shared(was, shared, now, loops);
            } else if was != now {
                let raw = &mut *self.raw;
                let geometry = &raw.geometry;
                let still_held = || {
                    geometry.iter().any(|run| {
                        let vertices = &run.mesh.vertices;
                        (run.mesh.faces.iter()).any(|f| Planes::print(f, vertices) == was)
                    })
                };
                raw.carried.follow_plane(was, now, loops, still_held);
            }
        }
        if let (Some((was, arc)), Some((now, _))) = (was_arc, curve(&self.raw)) {
            if was != now {
                Arc::make_mut(&mut self.raw.carried.arcs).follow(was, now, &arc);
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
        let raw = self.raw.changing_carried();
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
        let sites = self.cameras.keys().chain(self.paint_flags.keys());
        let sites = sites.chain(self.camera_ups.keys());
        for site in sites.chain(self.blank_page_names.keys()) {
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
        within(self.scene_flags.keys(), model.scenes.len(), "scene flag")?;
        within(self.scene_words.keys(), model.scenes.len(), "scene word")?;
        within(
            self.definition_ids.keys(),
            model.definitions.len(),
            "definition id",
        )?;
        within(
            self.active_sections.keys().flatten(),
            model.definitions.len(),
            "active section place",
        )?;
        for (&(field, i), kept) in &self.opaque.owned {
            if let OpaqueValue::Material(held) = &kept.value {
                within(held.iter(), materials, "space material")?;
            }
            let len = match field.owner() {
                OpaqueOwner::Definition => model.definitions.len(),
                OpaqueOwner::Style => model.styles.len(),
                OpaqueOwner::Entity => continue,
            };
            within(std::iter::once(&i), len, "undecoded field")?;
        }
        within(self.material_blocks.keys(), materials, "material block")?;
        within(self.material_previews.keys(), materials, "material preview")?;
        within(self.material_sources.keys(), materials, "material source")?;
        within(
            self.material_transparency.keys(),
            materials,
            "material transparency",
        )?;
        within(self.material_folders.keys(), materials, "material folder")?;
        within(
            self.layer_folders.keys(),
            model.layers.len(),
            "layer folder",
        )?;
        within(
            self.layer_previews.keys(),
            model.layers.len(),
            "layer preview",
        )?;
        within(
            self.layer_colours.keys(),
            model.layers.len(),
            "layer color material",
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
        let documents = documents.chain(self.watermark_records.keys().map(|k| &k.0));
        within(documents.flatten(), styles, "style document")?;
        self.entity_order.check(model)?;
        self.check_constants(model)?;
        let mut lengths: HashMap<Owner, usize> = HashMap::new();
        if !self.nested.is_empty() {
            for a in &model.dictionaries {
                let held = lengths.entry(a.owner).or_default();
                *held = held.saturating_add(a.dictionaries.len());
            }
        }
        for &(owner, position) in self.nested.keys() {
            let held = lengths.get(&owner).copied().unwrap_or(0);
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
        retain(&mut c.cameras, |&site| camera_print(model, site));
        retain(&mut c.camera_ups, |&site| {
            camera_at(model, site).map(up_print)
        });
        if !c.scene_words.is_empty() {
            let unsaved = model.unsaved_environments();
            retain(&mut c.scene_words, |&i| word_print(model, i, &unsaved));
        }
        retain(&mut c.definition_ids, |&i| {
            model.definitions.get(i).map(definition_print)
        });
        if !c.active_sections.is_empty() {
            let lists = entities::Lists::of(model);
            retain(&mut c.active_sections, |&container| {
                lists.sections_print(model, container)
            });
        }
        c.retain_constants(model);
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
        retain(&mut c.blank_page_names, |site| match *site {
            Site::Scene(i) => model.scenes.get(i).map(|s| Print::of(&s.name.as_str())),
            Site::View | Site::Definition(_) => None,
        });
        retain(&mut c.scene_flags, |&i| {
            let s = model.scenes.get(i);
            s.map(|s| scene_flag_print(&s.name, s.thumbnail.as_deref()))
        });
        let view = model.rendering.as_ref().map(Print::rendering);
        if c.display_records
            .as_ref()
            .is_some_and(|k| Some(k.print) != view)
        {
            c.display_records_dropped = c.display_records.take().map_or(vec![], |k| k.value);
        }
        if c.own_row_display
            .as_ref()
            .is_some_and(|k| Some(k.print) != model_display_print(model))
        {
            c.own_row_display = None;
        }
        let options = options_print(&model.attributes, &model.units, &model.animation);
        if c.option_sets.as_ref().is_some_and(|k| k.print != options) {
            c.option_sets = None;
        }
        if c.stream_option_sets
            .as_ref()
            .is_some_and(|k| k.print != options)
        {
            c.stream_option_sets = None;
        }
        if c.early_display
            .as_ref()
            .is_some_and(|k| Some(k.print) != view)
        {
            c.early_display = None;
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
        follow_watermarks(&mut c.watermark_images, model, places_by_name);
        c.follow_watermark_records(model);
        c.values.retain(model);
        c.thumbnail_names
            .retain(|&i, k| file_values::thumbnail_print(model, i) == Some(k.print));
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
        let now = current_guid_print(&model.styles, model.active_style, &model.features);
        if let Some(k) = c.current_guid.take_if(|k| Some(k.print) != now) {
            c.current_guid_dropped = Some(k.value);
        }
        let now = current_identity_print(&model.styles, model.active_style, &model.features);
        c.current_identity.take_if(|k| Some(k.print) != now);
        if let Some(k) = &mut c.current_identity {
            let style = model.styles.get(model.active_style.unwrap_or(0));
            let [name, strokes] = name_and_strokes(style);
            k.value.name.take_if(|_| k.value.style[0] != name);
            k.value.strokes.take_if(|_| k.value.style[1] != strokes);
        }
        if let Some(w) = c.working.as_deref_mut() {
            w.active_changed = w
                .active_as_read
                .is_some_and(|read| read != active_print(&model.styles, model.active_style));
        }
        retain(&mut c.material_sources, |&i| {
            model.materials.get(i).map(name_print)
        });
        c.retain_nested(model);
        c.match_opaque(model);
        retain(&mut c.material_folders, |&i| {
            model.materials.get(i).map(name_print)
        });
        retain(&mut c.layer_folders, |&i| {
            model.layers.get(i).map(|l| Print::of(&l.name))
        });
        retain(&mut c.layer_previews, |&i| {
            model.layers.get(i).map(layer_preview_print)
        });
        retain(&mut c.layer_colours, |&i| {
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
        self.drop_constants_for(row);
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

    /// The folder read for `material`, the one at `index`, while its name
    /// is as read.
    pub(crate) fn material_folder(&self, index: usize, material: &Material) -> Option<&str> {
        self.material_folders
            .get(&index)
            .filter(|k| k.print == name_print(material))
            .map(|k| k.value.as_str())
    }

    /// The folder read for the color material of `layer`, the one at
    /// `index`, while its name is as read.
    pub(crate) fn layer_folder(&self, index: usize, layer: &Layer) -> Option<&str> {
        self.layer_folders
            .get(&index)
            .filter(|k| k.print == Print::of(&layer.name))
            .map(|k| k.value.as_str())
    }

    /// Keeps that the first `count` definitions were read from a stream
    /// file.
    pub(crate) fn read_stream_definitions(&mut self, count: usize) {
        self.stream_definitions = (0..count).map(|i| (i, ())).collect();
    }

    /// Whether the definition at `index` was read from a stream file.
    pub(crate) fn read_from_stream(&self, index: usize) -> bool {
        self.stream_definitions.contains_key(&index)
    }

    /// What the color material of `layer`, the one at `index`, stored
    /// beside its color, while the layer's name and color are as read.
    pub(crate) fn layer_colour(&self, index: usize, layer: &Layer) -> Option<LayerColour> {
        self.layer_colours
            .get(&index)
            .filter(|k| k.print == layer_preview_print(layer))
            .map(|k| k.value)
    }

    /// The values read for the color material of the layer at `index`
    /// that are no longer written.
    pub(crate) fn layer_colour_dropped(&self, index: usize, layer: &Layer) -> Option<LayerColour> {
        let kept = self.layer_colours.get(&index)?;
        (kept.print != layer_preview_print(layer)).then_some(kept.value)
    }

    /// The thumbnail flag of `scene`, the one at `index`: as read while its
    /// name and thumbnail are, else 1.
    pub(crate) fn scene_flag(&self, index: usize, scene: &Scene) -> u8 {
        self.scene_flags
            .get(&index)
            .filter(|k| k.print == scene_flag_print(&scene.name, scene.thumbnail.as_deref()))
            .map_or(1, |k| k.value)
    }

    /// What was read of the XML of `material`, the one at `index`.
    fn source(&self, index: usize, material: &Material) -> Option<&ReadSource> {
        self.material_sources
            .get(&index)
            .filter(|k| k.print == name_print(material))
            .map(|k| &k.value)
    }

    /// Keeps the two places of `material`, read from a stream file, where
    /// they differ and the texture is colorized.
    pub(crate) fn read_stream_places(&mut self, index: usize, material: &Material) {
        let Some(places) = colorized_places(material).filter(|(tint, second)| tint != second)
        else {
            return;
        };
        let source = MaterialSource {
            stored: None,
            image: None,
            stream_places: Some(places),
        };
        self.read_material_source(index, material, source);
    }

    /// Whether `material` holds the two colors a stream file gave it.
    pub(crate) fn holds_stream_places(&self, index: usize, material: &Material) -> bool {
        self.source(index, material)
            .and_then(|read| read.source.stream_places)
            .is_some_and(|places| colorized_places(material) == Some(places))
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

    /// Where the image of `material` was read from, while the material holds
    /// the image and the texture name read with it.
    fn stored_image(&self, index: usize, material: &Material) -> Option<&ImageSource> {
        let read = self.source(index, material)?;
        let as_read =
            read.image == material_image_print(material) && read.texture == texture_print(material);
        read.source.image.as_ref().filter(|_| as_read)
    }

    /// The `file_name` to write for the image of `material`: the one read,
    /// where there was one.
    pub(crate) fn stored_file_name(&self, index: usize, material: &Material) -> Option<&str> {
        let image = self.stored_image(index, material)?;
        Some(image.file_name.as_str()).filter(|name| !name.is_empty())
    }

    pub(crate) fn has_slot_owners(&self) -> bool {
        !self.slot_owners.is_empty()
    }

    /// The owner read for the slot path `path`, wherever an edit of the
    /// model has put the slot.
    pub(crate) fn slot_owner(&self, path: &str) -> Option<&str> {
        self.slot_owners.get(path).map(String::as_str)
    }

    pub(crate) fn read_as_read(&mut self, values: AsRead) {
        self.as_read = Arc::new(values);
    }

    /// Give each text of `model` read without `0x55ff` that record, and
    /// return how many there are.
    pub(crate) fn add_text_tails(&mut self, model: &RawModel) -> usize {
        let bare: Vec<u64> = (model.texts.iter())
            .filter(|x| self.as_read.text(x).is_some_and(|r| !r.tail))
            .map(text_print)
            .collect();
        if !bare.is_empty() {
            let texts = &mut Arc::make_mut(&mut self.as_read).texts;
            for print in &bare {
                if let Some(records) = texts.get_mut(print) {
                    records.tail = true;
                }
            }
        }
        bare.len()
    }

    pub(crate) fn as_read(&self) -> &Arc<AsRead> {
        &self.as_read
    }

    pub(crate) fn read_arcs(&mut self, arcs: Arcs) {
        self.arcs = Arc::new(arcs);
    }

    pub(crate) fn arcs(&self) -> &Arc<Arcs> {
        &self.arcs
    }

    pub(crate) fn planes(&self) -> &Arc<Planes> {
        &self.planes
    }

    /// The entity lists and curve ends as read.
    pub(crate) fn entity_order(&self) -> &crate::entity_order::EntityOrder {
        &self.entity_order
    }

    /// Give the entities of the lists and curve ends read the owners `to`
    /// says, as [`move_nested`](Self::move_nested) does the nested blocks.
    pub(crate) fn move_listed(&mut self, to: impl Fn(Owner) -> Option<Owner>) {
        self.entity_order.move_owners(to);
    }

    /// An edit made the curve at `curve` of the run at `run`.
    pub(crate) fn make_curve(&mut self, run: usize, curve: usize) {
        self.entity_order.make_curve(run, curve);
    }

    /// Give the listed snaps the places `to` says in `features.snaps`.
    pub(crate) fn move_listed_snaps(&mut self, to: impl Fn(usize) -> Option<usize>) {
        self.entity_order.move_snaps(to);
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

    /// Whether the scene at `index` stores an empty page display name.
    pub(crate) fn blank_page_name(&self, index: usize) -> bool {
        self.blank_page_names.contains_key(&Site::Scene(index))
    }

    /// The display records of the view as read that the current-settings
    /// document overrode; empty where none are carried.
    pub(crate) fn display_records(&self) -> &[(u16, Vec<u8>)] {
        self.display_records.as_ref().map_or(&[], |k| &k.value)
    }

    /// In a copy [`matching`](Self::matching) made, the records of
    /// [`display_records`](Self::display_records) no longer carried.
    pub(crate) fn display_records_dropped(&self) -> &[(u16, Vec<u8>)] {
        &self.display_records_dropped
    }

    /// The display records written at the file's own row only; empty where
    /// none are carried.
    pub(crate) fn own_row_display(&self) -> &[(u16, Vec<u8>)] {
        self.own_row_display.as_ref().map_or(&[], |k| &k.value)
    }

    /// Take those records out, for a write to another row, and count them.
    pub(crate) fn take_own_row_display(&mut self) -> usize {
        self.own_row_display.take().map_or(0, |k| k.value.len())
    }

    /// How many of those records `model`, as read, holds, for a write that
    /// has no place for them.
    pub(crate) fn own_row_display_count(&self, model: &RawModel) -> usize {
        self.own_row_display
            .as_ref()
            .filter(|k| Some(k.print) == model_display_print(model))
            .map_or(0, |k| k.value.len())
    }

    /// The meta strings, empty where none were read.
    pub(crate) fn meta_strings(&self) -> &[Vec<u8>; 4] {
        &self.meta_strings
    }

    /// The option sets read from a stream file; empty where none are
    /// carried.
    pub(crate) fn stream_option_sets(&self) -> &[OptionSet] {
        self.stream_option_sets.as_ref().map_or(&[], |k| &k.value)
    }

    /// Whether option sets, or an empty list of them, read from a stream
    /// file are carried.
    pub(crate) fn has_stream_option_sets(&self) -> bool {
        self.stream_option_sets.is_some()
    }

    /// The pairs of `PrintOptions` read from a stream file; empty where
    /// none are carried.
    pub(crate) fn print_options(&self) -> Vec<Entry> {
        (self.stream_option_sets().iter())
            .filter(|s| s.name.text() == "PrintOptions")
            .flat_map(|s| s.entries.clone())
            .collect()
    }

    /// Whether a pair the option sets of the file held, by its set and key,
    /// is not among `written`, the keys by the name of their set. Asked of
    /// what was read, so that the pairs of a set an edit replaced count too;
    /// a pair whose value follows the model is there under its key.
    pub(crate) fn loses_option_pairs(&self, written: &OptionPairs) -> bool {
        // The name is looked up once for each set, however many it holds.
        fn lost(written: Option<&HashSet<String>>, mut keys: impl Iterator<Item = String>) -> bool {
            keys.any(|key| written.is_none_or(|w| !w.contains(&key)))
        }
        let mut sets = (self.option_sets.iter()).flat_map(|k| &k.value);
        sets.any(|(name, set)| lost(written.get(name), option_keys(set)))
            || (self.stream_option_sets().iter()).any(|s| {
                let keys = s.entries.iter().map(|e| e.key.text());
                lost(written.get(&s.name.text()), keys)
            })
    }

    /// The option sets as read; empty where none are carried.
    pub(crate) fn option_sets(&self) -> &[(String, Record)] {
        self.option_sets.as_ref().map_or(&[], |k| &k.value)
    }

    pub(crate) fn line_colour(&self, index: usize) -> Option<[u8; 4]> {
        self.line_colours.get(index).copied().flatten()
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
        self.working.as_deref().filter(|w| {
            w.is_as_read(current) && hatch == w.hatch_as_read.as_ref() && !w.active_changed
        })
    }

    /// The items of a stream file's current style as read (rulings R14.1),
    /// whatever has been edited since.
    pub(crate) fn stream_working(&self) -> Option<&crate::stream_build::StyleItems> {
        self.working.as_deref()?.stream.as_deref()
    }

    /// The GUID of the current-settings record, in a copy
    /// [`matching`](Self::matching) made, while its owner is as read.
    pub(crate) fn current_guid(&self) -> Option<[u8; 16]> {
        self.current_guid.as_ref().map(|k| k.value)
    }

    /// In a copy [`matching`](Self::matching) made, the GUID of the
    /// current-settings record whose owner is no longer as read.
    pub(crate) fn current_guid_dropped(&self) -> Option<[u8; 16]> {
        self.current_guid_dropped
    }

    /// The current-settings document or current style read, edited since
    /// or not.
    pub(crate) fn working_read(&self) -> Option<&WorkingStyle> {
        self.working.as_deref()
    }

    /// The GUID of the current-settings record read, its owner as read or
    /// not.
    pub(crate) fn current_guid_read(&self) -> Option<[u8; 16]> {
        self.current_guid().or(self.current_guid_dropped)
    }

    /// What was read, once the current settings have been edited. The
    /// hatch is left out: the modified flag compares the other settings.
    /// A stream file's current style takes no part: its modified flag is
    /// the model's.
    pub(crate) fn edited(&self, current: Option<&RenderingOptions>) -> Option<&WorkingStyle> {
        self.working
            .as_deref()
            .filter(|w| w.stream.is_none() && !w.is_as_read(current))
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

// ---- undecoded fields of the stream container (D7)

impl Carried {
    /// `value` was read for `field` of the owner at `index`, whose
    /// fingerprint is `print`, where it differs from the writer's own.
    pub(crate) fn read_opaque(
        &mut self,
        field: OpaqueField,
        index: usize,
        print: Print,
        value: OpaqueValue,
    ) {
        self.opaque
            .owned
            .insert((field, index), Kept { print, value });
    }

    /// `value` was read for `field` of the entity of fingerprint `print`, at
    /// `place` within it, where it differs from the writer's own. Of two
    /// entities with one fingerprint the first keeps its value.
    pub(crate) fn read_opaque_entity(
        &mut self,
        field: OpaqueField,
        print: u64,
        place: u32,
        value: OpaqueValue,
    ) {
        Arc::make_mut(&mut self.opaque.entities)
            .entry((field, print, place))
            .or_insert(value);
    }

    /// Keep the values of owners as read; set aside the others whose index
    /// the model still holds.
    fn match_opaque(&mut self, model: &RawModel) {
        let o = &mut self.opaque;
        for ((field, i), kept) in std::mem::take(&mut o.owned) {
            let now = match field.owner() {
                OpaqueOwner::Definition
                    if matches!(
                        field,
                        OpaqueField::SpaceDefinitions | OpaqueField::SpaceMaterial
                    ) =>
                {
                    model.definitions.get(i).map(constants::definition_print)
                }
                OpaqueOwner::Definition => model.definitions.get(i).map(definition_print),
                OpaqueOwner::Style => model.styles.get(i).map(style_items_print),
                OpaqueOwner::Entity => None,
            };
            if now == Some(kept.print) {
                o.owned.insert((field, i), kept);
            } else if now.is_some() {
                o.dropped.insert((field, i), kept.value);
            }
        }
    }

    /// The value of `field` read for the owner at `index`: in a copy
    /// [`matching`](Self::matching) made, while the owner is as read.
    pub(crate) fn opaque(&self, field: OpaqueField, index: usize) -> Option<&OpaqueValue> {
        self.opaque.owned.get(&(field, index)).map(|k| &k.value)
    }

    /// In a copy [`matching`](Self::matching) made, the value of `field`
    /// read for the owner at `index` that is no longer as read.
    pub(crate) fn opaque_dropped(&self, field: OpaqueField, index: usize) -> Option<&OpaqueValue> {
        self.opaque.dropped.get(&(field, index))
    }

    /// The value of `field` read for the entity of fingerprint `print`, at
    /// `place` within it.
    pub(crate) fn opaque_entity(
        &self,
        field: OpaqueField,
        print: u64,
        place: u32,
    ) -> Option<&OpaqueValue> {
        if self.opaque.entities.is_empty() {
            return None;
        }
        self.opaque.entities.get(&(field, print, place))
    }

    /// The persistent ids of the layers of definitions' own lists, each its
    /// own and its color material's. No other object gives one up for them,
    /// but none is given them anew.
    pub(crate) fn definition_layer_ids(&self) -> impl Iterator<Item = u32> + '_ {
        let layers = (self.opaque.owned.values()).filter_map(|k| match &k.value {
            OpaqueValue::Layer(l) => l.layer.as_ref(),
            _ => None,
        });
        layers.flat_map(|l| [l.pre.pid, l.pid2])
    }

    /// The edges without vertices carried.
    pub(crate) fn endless_edges(&self) -> impl Iterator<Item = &EndlessEdge> {
        self.opaque.entities.values().filter_map(|v| match v {
            OpaqueValue::Edge(e) => Some(e),
            _ => None,
        })
    }

    /// Give the material and the layer slot of each edge without vertices
    /// to a call, as `remove` does those of the entities the model lists.
    pub(crate) fn each_endless_slot(
        &mut self,
        material: &mut dyn FnMut(&mut u16),
        layer: &mut dyn FnMut(&mut u16),
    ) {
        if self.endless_edges().next().is_none() {
            return;
        }
        for v in Arc::make_mut(&mut self.opaque.entities).values_mut() {
            if let OpaqueValue::Edge(e) = v {
                material(&mut e.material);
                layer(&mut e.layer);
            }
        }
    }

    /// The edges without vertices of each run of `model` whose container is
    /// as read, by their places in its entity list.
    pub(crate) fn endless_of_runs(&self, model: &RawModel) -> BTreeMap<usize, Vec<EndlessAt>> {
        let mut out: BTreeMap<usize, Vec<EndlessAt>> = BTreeMap::new();
        if self.endless_edges().next().is_none() {
            return out;
        }
        let prints = crate::archive_build::container_prints(model);
        let runs: HashMap<u64, usize> = (prints.iter().enumerate()).map(|(r, &p)| (p, r)).collect();
        for (&(_, print, place), value) in self.opaque.entities.iter() {
            if let (OpaqueValue::Edge(edge), Some(&run)) = (value, runs.get(&print)) {
                let edge = *edge;
                out.entry(run)
                    .or_default()
                    .push(EndlessAt { print, place, edge });
            }
        }
        out.values_mut().for_each(|v| v.sort_by_key(|e| e.place));
        out
    }

    /// The edges no entity list names of each run of `model` whose container
    /// and edges are as read.
    pub(crate) fn unlisted_of_runs(&self, model: &RawModel) -> BTreeMap<usize, UnlistedAt> {
        let field = OpaqueField::UnlistedEdges;
        if !self.opaque.entities.keys().any(|k| k.0 == field) {
            return BTreeMap::new();
        }
        let prints = crate::archive_build::container_prints(model);
        (model.geometry.iter().zip(prints).enumerate())
            .filter_map(|(r, (run, print))| {
                let Some(OpaqueValue::Unlisted(read)) = self.opaque_entity(field, print, 0) else {
                    return None;
                };
                let now = entities::edges_print(&run.mesh, Some(r), &model.edge_textures);
                let places = read.places.clone();
                (read.edges == now).then_some((r, UnlistedAt { print, places }))
            })
            .collect()
    }

    /// How many values of entities are carried, but for the uses of loops,
    /// which [`Self::loop_uses_lost`] counts.
    pub(crate) fn opaque_entities(&self) -> usize {
        (self.opaque.entities.len()).saturating_sub(self.loop_uses())
    }

    /// How many undecoded fields of a stream file are carried, whether their
    /// owners are as read or not: what an archive write, which has no place
    /// for them, replaces. The edge uses of a loop have a place and are
    /// counted by [`Self::loop_uses_lost`]. A style's items are not among
    /// them: the archive holds an item by its id and value, and its value
    /// types are its own (rulings R14.1). Nor is a definition's own layer record, which SketchUp
    /// drops when it converts a file: the 2021+ container has one layer
    /// record for each layer of the model and none for a definition
    /// (`2017/box-component.skp` holds three `Layer17`, its 2026 twin one
    /// `0x3c8c`), and 2,589 of the 3,001 undecoded values of the 373 stream
    /// files under `corpus/`, in 30 of them, are such records.
    pub(crate) fn opaque_count(&self) -> usize {
        let o = &self.opaque;
        let uncounted = |field: &OpaqueField| {
            field.owner() == OpaqueOwner::Style || *field == OpaqueField::DefinitionLayer
        };
        let owned = o.owned.keys().chain(o.dropped.keys());
        (owned.filter(|(field, _)| !uncounted(field)).count())
            .saturating_add(self.opaque_entities())
    }

    /// The names of the option sets read, in order, where they are not those
    /// the writer gives a new model of the file's release or build.
    pub(crate) fn unusual_option_sets(&self, model: &RawModel) -> Option<String> {
        let (names, usual): (Vec<String>, Vec<&str>) = if let Some(k) = &self.stream_option_sets {
            let names = k.value.iter().map(|s| s.name.text()).collect();
            let usual = crate::stream_defaults::option_set_names(model.release()?);
            (names, usual)
        } else {
            let names = (self.option_sets().iter()).map(|(name, _)| name.clone());
            let usual = file_values::own_row(model)?.option_sets();
            (names.collect(), usual.to_vec())
        };
        (names != usual).then(|| names.join(" "))
    }

    /// The values held that are not understood, for the ledger
    /// ([`crate::undecoded`]): `add` takes the row name and the value of
    /// each owner. Of a model as read.
    pub(crate) fn undecoded(&self, add: &mut dyn FnMut(&str, String)) {
        for (&(field, _), kept) in &self.opaque.owned {
            add(&format!("opaque {field:?}"), format!("{:?}", kept.value));
        }
        for (&(field, _, _), value) in self.opaque.entities.iter() {
            add(&format!("opaque {field:?}"), format!("{value:?}"));
        }
        let mut family = |family: CarriedFamily, value: String| {
            add(&format!("carried {family:?}"), value);
        };
        for kept in self.cameras.values() {
            family(CarriedFamily::CameraByte, kept.value.to_string());
        }
        for string in self.meta_strings.iter().filter(|s| !s.is_empty()) {
            family(CarriedFamily::MetaString, format!("{string:?}"));
        }
        let records = self.own_row_display.iter().flat_map(|k| &k.value);
        for record in records.filter(|r| r.1.iter().any(|&b| b != 0)) {
            family(CarriedFamily::DisplayRecord, format!("{record:?}"));
        }
        for record in &self.unrecognized.records {
            let parent = if record.meta {
                Some(crate::archive_catalogue::META_TOP)
            } else {
                record.section
            };
            let value = format!("{:?}", (parent, record.tag, &record.bytes));
            family(CarriedFamily::FileLevelRecord, value);
        }
        for entry in &self.unrecognized.entries {
            family(CarriedFamily::ArchiveEntry, format!("{entry:?}"));
        }
        for site in self.camera_ups.keys() {
            add("camera up as read", format!("{site:?}"));
        }
        for kept in self.scene_words.values() {
            add("stream scene word", format!("{:#x}", kept.value));
        }
        for kept in self.definition_ids.values() {
            add("shared definition id", format!("{:#x}", kept.value));
        }
        for kept in self.active_sections.values() {
            add("active section place", kept.value.to_string());
        }
        if let Some(c) = self.current_identity() {
            add(
                "current style identity",
                format!("{:?} {:?} {}", c.name, c.guid, c.strokes.is_some()),
            );
        }
        for kept in self.scene_flags.values() {
            add("scene thumbnail flag", kept.value.to_string());
        }
        for set in self.stream_option_sets() {
            let name = set.name.text();
            if !matches!(
                name.as_str(),
                "PageOptions" | "SlideshowOptions" | "UnitsOptions"
            ) {
                for e in &set.entries {
                    add("stream option pair", format!("{name} {e:?}"));
                }
            }
        }
        if self.early_display.is_some() {
            add("early display block", "179".to_string());
        }
        if let Some(word) = self.values.unwritten_dimension_word() {
            add("record 0x5fc5", format!("{word:?}"));
        }
        for (row, n) in self.values.absent.undecoded() {
            for _ in 0..n {
                add(row, "absent".to_string());
            }
        }
        if self.values.eight_bit {
            add("8-bit strings", "1".to_string());
        }
        self.undecoded_constants(add);
    }
}

// ---- the packed form

pack_newtype!(Print, Planes);
pack_arc!(
    Planes,
    Arcs,
    AsRead,
    BTreeMap<String, String>,
    HashMap<(OpaqueField, u64, u32), OpaqueValue>,
);

impl<T: Pack> Pack for Kept<T> {
    fn pack(&self, p: &mut Packer) {
        self.print.pack(p);
        self.value.pack(p);
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Self> {
        Some(Kept {
            print: Pack::unpack(u)?,
            value: Pack::unpack(u)?,
        })
    }
}

pack_struct!(Arcs { offsets, circles });
pack_struct!(TextRecords { pid, word, tail });
pack_struct!(AsRead {
    faces,
    texts,
    containers,
    odd_boxes
});
pack_enum!(Site { 0 = View, 1 = Scene(at), 2 = Definition(at) });
pack_struct!(MaterialBlock { text, unread, held });
pack_struct!(WatermarkTimes { listed, record });
pack_struct!(WatermarkRecord {
    slot,
    pid,
    copy,
    viewed
});
pack_struct!(WatermarkImage { file_name, id });
pack_struct!(ImageSource {
    path,
    file_name,
    own
});
pack_struct!(MaterialSource {
    stored,
    image,
    stream_places
});
pack_struct!(Transparency { value, flag });
pack_struct!(LayerColour {
    opacity,
    flag,
    promo
});
pack_struct!(ReadSource {
    source,
    image,
    texture
});
pack_struct!(CurrentIdentity {
    style,
    name,
    guid,
    strokes
});
pack_struct!(NestedBlock {
    payload,
    unknown,
    loose
});
pack_enum!(OpaqueField {
    0 = DefinitionLayer, 1 = DefinitionMiddle, 2 = EdgeWithoutVertices, 3 = GuideTail,
    4 = LoopConvex, 5 = LoopUses, 6 = SpaceDefinitions, 7 = SpaceMaterial, 8 = StyleItems,
    9 = UnlistedEdges,
});
pack_enum!(OpaqueValue {
    0 = Layer(v), 1 = LayerNotKept, 2 = Bytes(v), 3 = Items(v), 4 = Edge(v), 5 = Uses(v),
    6 = Material(v), 7 = Definitions(v), 8 = Unlisted(v),
});
pack_struct!(DefinitionLayer { layer, null_active });
pack_struct!(EndlessEdge {
    pid,
    flags,
    layer,
    material
});
pack_struct!(UnlistedEdges { edges, places });
pack_struct!(Unrecognized {
    records,
    entries,
    renewed,
    newer
});

/// `dropped` is filled by a write alone.
impl Pack for OpaqueValues {
    fn pack(&self, p: &mut Packer) {
        let OpaqueValues {
            owned,
            entities,
            dropped: _,
        } = self;
        owned.pack(p);
        entities.pack(p);
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Self> {
        Some(OpaqueValues {
            owned: Pack::unpack(u)?,
            entities: Pack::unpack(u)?,
            dropped: BTreeMap::new(),
        })
    }
}

macro_rules! pack_carried {
    ($($f:ident),+ $(,)?) => {
        /// The fields a write alone fills are left out.
        impl Pack for Carried {
            fn pack(&self, p: &mut Packer) {
                let Carried {
                    $($f,)+
                    display_records_dropped: _,
                    current_guid_dropped: _,
                } = self;
                $($f.pack(p);)+
            }
            fn unpack(u: &mut Unpacker<'_>) -> Option<Self> {
                $(let $f = Pack::unpack(u)?;)+
                Some(Carried {
                    $($f,)+
                    display_records_dropped: Records::new(),
                    current_guid_dropped: None,
                })
            }
        }
    };
}
pack_carried!(
    hidden_aspect,
    image_copies,
    watermark_times,
    planes,
    arcs,
    as_read,
    working,
    documented,
    cameras,
    paint_flags,
    blank_page_names,
    camera_ups,
    scene_words,
    current_identity,
    definition_ids,
    active_sections,
    scene_flags,
    display_records,
    own_row_display,
    meta_strings,
    option_sets,
    stream_option_sets,
    early_display,
    line_colours,
    unnumbered,
    material_blocks,
    material_previews,
    layer_previews,
    layer_colours,
    material_folders,
    layer_folders,
    active_style,
    watermark_images,
    watermark_records,
    watermarks_read,
    old_colours,
    style_texts,
    current_text,
    current_guid,
    nested,
    material_sources,
    material_transparency,
    slot_owners,
    stream_definitions,
    opaque,
    entity_order,
    thumbnail_names,
    values,
    unrecognized,
    constants,
    constant_holders,
);

#[cfg(test)]
mod moves_tests;
#[cfg(test)]
mod tests;

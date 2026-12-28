//! A value in a place where the writer otherwise emits a constant is not
//! lost silently: a carried one is kept while its owner is as read and
//! reported as unusual; one that cannot be carried is reported as lost.
//!
//! Every case patches a committed file (or one derived from it, where no
//! committed file holds the record) with `patch_constant`, reads it, writes
//! it, changes the owner and writes it again. The sites, their usual values
//! and their owners are listed here, apart from the library's own table.
#![cfg(feature = "unstable")]

mod common;

use std::panic::{catch_unwind, AssertUnwindSafe};

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::unstable::{patch_constant, read_constant, ArchiveDocument, Record};
use skpwright::{
    Anchor, CarriedFamily, Diagnostic, DimensionData, Entities, GuideData, Model, Note, NoteKind,
    Release, TextData, Transform, WriteEnv, WriteOptions,
};

/// Whose value a site holds, and so what edit drops it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Owner {
    File,
    Scene,
    SceneCamera,
    ViewCamera,
    DefinitionCamera,
    Definition,
    Material,
    Layer,
    Style,
    Edge,
    /// A face, or an edge: the stream drawing base of either.
    Face,
    Curve,
    Instance,
    Image,
    Section,
    Guide,
    GuidePoint,
    Polyline,
    Text,
    Dimension,
    Radial,
    Snap,
}

/// The containers, the model's own and each definition's, that `holds` is
/// true of: the one of the patched entity is among them.
fn holding(m: &Model, holds: impl Fn(&Model, Entities) -> bool) -> Vec<Entities> {
    let found: Vec<Entities> = std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .filter(|&c| holds(m, c))
        .collect();
    assert!(!found.is_empty(), "a container holding the kind");
    found
}

/// Change every owner of the kind, or add an entity of it to every container
/// that holds one.
fn change(m: &mut Model, owner: Owner) {
    let root = Entities::Root;
    match owner {
        Owner::File => unreachable!("the file is always as read"),
        Owner::Scene => {
            for id in m.scenes().collect::<Vec<_>>() {
                let mut s = m.scene_mut(id).unwrap();
                s.set_description("changed").unwrap();
            }
        }
        Owner::SceneCamera => {
            for id in m.scenes().collect::<Vec<_>>() {
                if let Some(mut c) = m.scene(id).unwrap().camera() {
                    c.eye[2] += 1.0;
                    m.scene_mut(id).unwrap().set_camera(Some(c)).unwrap();
                }
            }
        }
        Owner::ViewCamera => {
            let mut c = m.camera().expect("a view camera");
            c.eye[2] += 1.0;
            m.set_camera(Some(c)).unwrap();
        }
        Owner::DefinitionCamera => {
            for id in m.definitions().collect::<Vec<_>>() {
                if let Some(mut c) = m.definition(id).unwrap().thumbnail_camera() {
                    c.eye[2] += 1.0;
                    let mut d = m.definition_mut(id).unwrap();
                    d.set_thumbnail_camera(Some(c)).unwrap();
                }
            }
        }
        Owner::Definition => {
            for id in m.definitions().collect::<Vec<_>>() {
                let mut d = m.definition_mut(id).unwrap();
                d.set_description("changed").unwrap();
            }
        }
        Owner::Material => {
            for id in m.materials().collect::<Vec<_>>() {
                m.material_mut(id).unwrap().set_opacity(0.375).unwrap();
            }
        }
        Owner::Layer => {
            for (k, id) in m.layers().collect::<Vec<_>>().into_iter().enumerate() {
                let color = skpwright::Color::new(1, 2, k as u8, 255);
                m.layer_mut(id).unwrap().set_color(color).unwrap();
            }
        }
        Owner::Style => {
            for id in m.styles().collect::<Vec<_>>() {
                let mut s = m.style_mut(id).unwrap();
                s.set_description("changed").unwrap();
            }
        }
        Owner::Edge => {
            for c in holding(m, |m, c| m.edges(c).next().is_some()) {
                m.add_edge(c, [0.0, 0.0, 9.0], [1.0, 0.0, 9.0]).unwrap();
            }
        }
        Owner::Face => {
            let ring = [[0.0, 0.0, 9.0], [1.0, 0.0, 9.0], [1.0, 1.0, 9.0]];
            for c in holding(m, |m, c| m.faces(c).next().is_some()) {
                m.add_face(c, &ring, &[]).unwrap();
            }
        }
        Owner::Curve => {
            for c in holding(m, |m, c| m.curves(c).next().is_some()) {
                let a = m.add_edge(c, [0.0, 0.0, 9.0], [1.0, 0.0, 9.0]).unwrap();
                let b = m.add_edge(c, [1.0, 0.0, 9.0], [1.0, 1.0, 9.0]).unwrap();
                m.add_curve(c, &[a, b], None).unwrap();
            }
        }
        Owner::Instance => {
            for c in holding(m, |m, c| m.instances(c).next().is_some()) {
                add_instance(m, c);
            }
        }
        Owner::Image => {
            let id = m.images(root).next().expect("an image");
            m.image_mut(id).unwrap().set_hidden(true).unwrap();
        }
        Owner::Section => {
            m.add_section_plane(root, [0.0, 0.0, 1.0, -9.0]).unwrap();
        }
        Owner::Guide => {
            m.add_guide(root, [0.0; 3], [0.0, 0.0, 1.0], GuideData::default())
                .unwrap();
        }
        Owner::GuidePoint => {
            m.add_guide_point(root, [0.0, 0.0, 9.0]).unwrap();
        }
        Owner::Polyline => {
            let points = [[0.0, 0.0, 9.0], [1.0, 0.0, 9.0], [1.0, 1.0, 9.0]];
            m.add_polyline(root, &points).unwrap();
        }
        Owner::Text => {
            let anchor = Anchor::Point([0.0, 0.0, 9.0]);
            m.add_text(root, "added", anchor, TextData::default())
                .unwrap();
        }
        Owner::Dimension => {
            m.add_dimension(
                root,
                Anchor::Point([0.0, 0.0, 9.0]),
                Anchor::Point([1.0, 0.0, 9.0]),
                DimensionData::default(),
            )
            .unwrap();
        }
        Owner::Radial => {
            let id = m.radial_dimensions(root).next().expect("a radial");
            let mut d = m.radial_dimension_mut(id).unwrap();
            d.set_text_override("changed").unwrap();
        }
        Owner::Snap => {
            let id = m.snaps().next().expect("a snap");
            let data = m.snap(id).unwrap().data();
            m.add_snap(None, data).unwrap();
        }
    }
}

/// Place in `c` the first definition it can hold.
fn add_instance(m: &mut Model, c: Entities) {
    let ids: Vec<_> = m.definitions().collect();
    let placed = ids
        .into_iter()
        .any(|d| m.add_instance(c, d, Transform::IDENTITY).is_ok());
    assert!(placed, "a definition to place");
}

/// The owners of the kind: each indexed one, or each container.
fn owners(m: &Model, owner: Owner) -> usize {
    match owner {
        Owner::Scene => m.scenes().count(),
        Owner::Definition => m.definitions().count(),
        Owner::Material => m.materials().count(),
        Owner::Layer => m.layers().count(),
        Owner::Style => m.styles().count(),
        _ => 1 + m.definitions().count(),
    }
}

/// Edit the owner `i` alone: the indexed one, or the container, the root
/// first.
fn change_one(m: &mut Model, owner: Owner, i: usize) {
    let c = i
        .checked_sub(1)
        .and_then(|k| m.definitions().nth(k))
        .map_or(Entities::Root, Entities::Definition);
    match owner {
        Owner::Scene => {
            let id = m.scenes().nth(i).unwrap();
            let mut s = m.scene_mut(id).unwrap();
            s.set_description("changed").unwrap();
        }
        Owner::Definition => {
            let id = m.definitions().nth(i).unwrap();
            let mut d = m.definition_mut(id).unwrap();
            d.set_description("changed").unwrap();
        }
        Owner::Material => {
            let id = m.materials().nth(i).unwrap();
            m.material_mut(id).unwrap().set_opacity(0.375).unwrap();
        }
        Owner::Layer => {
            let id = m.layers().nth(i).unwrap();
            let color = skpwright::Color::new(1, 2, 3, 255);
            m.layer_mut(id).unwrap().set_color(color).unwrap();
        }
        Owner::Style => {
            let id = m.styles().nth(i).unwrap();
            let mut s = m.style_mut(id).unwrap();
            s.set_description("changed").unwrap();
        }
        Owner::Edge => {
            m.add_edge(c, [0.0, 0.0, 9.0], [1.0, 0.0, 9.0]).unwrap();
        }
        Owner::Face => {
            let ring = [[0.0, 0.0, 9.0], [1.0, 0.0, 9.0], [1.0, 1.0, 9.0]];
            m.add_face(c, &ring, &[]).unwrap();
        }
        Owner::Curve => {
            let a = m.add_edge(c, [0.0, 0.0, 9.0], [1.0, 0.0, 9.0]).unwrap();
            let b = m.add_edge(c, [1.0, 0.0, 9.0], [1.0, 1.0, 9.0]).unwrap();
            m.add_curve(c, &[a, b], None).unwrap();
        }
        Owner::Text => {
            let anchor = Anchor::Point([0.0, 0.0, 9.0]);
            m.add_text(c, "added", anchor, TextData::default()).unwrap();
        }
        other => unreachable!("no case edits one {other:?}"),
    }
}

struct Case {
    row: &'static str,
    /// A corpus file, or a directory of them: its first file that holds the
    /// site.
    source: String,
    /// The occurrence in the file, from the model where it depends on how
    /// many owners come before it.
    ordinal: fn(&Model) -> usize,
    /// What the file holds before the patch, where it is one value.
    usual: Option<Vec<u8>>,
    other: Vec<u8>,
    owner: Owner,
}

const fn first(_: &Model) -> usize {
    0
}

const fn second(_: &Model) -> usize {
    1
}

const fn third(_: &Model) -> usize {
    2
}

const fn fourth(_: &Model) -> usize {
    3
}

/// The curves of the definitions are stored before the model's own.
fn after_definition_curves(m: &Model) -> usize {
    (m.definitions())
        .map(|d| m.curves(Entities::Definition(d)).count())
        .sum()
}

/// The cameras are stored the view's first, then the definitions', then the
/// scenes'.
fn after_definition_cameras(m: &Model) -> usize {
    m.definitions().count() + 1
}

fn case(row: &'static str, source: &str, usual: &[u8], other: &[u8], owner: Owner) -> Case {
    Case {
        row,
        source: source.to_string(),
        ordinal: first,
        usual: Some(usual.to_vec()),
        other: other.to_vec(),
        owner,
    }
}

fn varies(row: &'static str, source: &str, other: &[u8], owner: Owner) -> Case {
    Case {
        usual: None,
        ..case(row, source, &[], other, owner)
    }
}

fn nth(ordinal: fn(&Model) -> usize, c: Case) -> Case {
    Case { ordinal, ..c }
}

// ---------------------------------------------------------------- reading

fn corpus_dir(dir: &str) -> Vec<String> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/");
    let mut names: Vec<String> = std::fs::read_dir(format!("{root}{dir}"))
        .expect("a corpus directory")
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.ends_with(".skp"))
        .map(|n| format!("{dir}/{n}"))
        .collect();
    names.sort();
    names
}

/// Every value the site `row` holds in `file`, in file order.
fn held(file: &[u8], row: &str) -> Vec<Vec<u8>> {
    (0..)
        .map_while(|k| read_constant(file, row, k).ok())
        .collect()
}

/// The bytes of the case's source, and the occurrence it patches.
fn source(c: &Case) -> (Vec<u8>, usize) {
    let names = if c.source.ends_with(".skp") {
        vec![c.source.clone()]
    } else {
        corpus_dir(&c.source)
    };
    for name in names {
        let bytes = match name.as_str() {
            "synthetic/jpeg-preview.skp" => jpeg_preview(0x0067),
            "synthetic/jpeg-preview-68.skp" => jpeg_preview(0x0068),
            "synthetic/jpeg-thumbnail-2017.skp" => jpeg_thumbnail(),
            "synthetic/jpeg-photo-2017.skp" => jpeg_photo(),
            "synthetic/jpeg-watermark-2017.skp" => jpeg_watermark(),
            "synthetic/jpeg-shared-2017.skp" => jpeg_shared(),
            "synthetic/two-styles.skp" => two_styles(),
            _ => corpus_bytes(&name),
        };
        let Ok(model) = Model::parse(&bytes) else {
            continue;
        };
        let k = (c.ordinal)(&model);
        if read_constant(&bytes, c.row, k).is_ok() {
            return (bytes, k);
        }
    }
    panic!("no file of {} holds the site", c.source);
}

/// A JPEG by its first bytes; `n` tells one from another.
fn jpeg(n: u8) -> Vec<u8> {
    vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, n, 0xFF, 0xD9]
}

/// `name` edited and written as release 2017: no committed stream file
/// holds a JPEG outside a definition's thumbnail and the materials.
fn made(name: &str, edit: impl FnOnce(&mut Model)) -> Vec<u8> {
    let mut m = Model::parse(&corpus_bytes(name)).unwrap();
    edit(&mut m);
    write(&m, Release::R2017).0
}

fn jpeg_thumbnail() -> Vec<u8> {
    made("2017/box.skp", |m| m.set_thumbnail(Some(jpeg(1))).unwrap())
}

fn jpeg_photo() -> Vec<u8> {
    made("2017/match-photo.skp", |m| {
        let id = (m.scenes())
            .find(|&s| m.scene(s).unwrap().match_photo().is_some())
            .expect("a photo");
        let mut photo = m.scene(id).unwrap().match_photo().unwrap().clone();
        photo.image = jpeg(2);
        let mut s = m.scene_mut(id).unwrap();
        s.set_match_photo(Some(photo)).unwrap();
    })
}

fn jpeg_watermark() -> Vec<u8> {
    let watermarked = "pairs/make2017-older/style-wm-pos-9-2016.skp";
    made(watermarked, |m| {
        let id = m.watermarks().next().expect("a watermark");
        let mut mark = m.watermark(id).unwrap().data().clone();
        mark.image_bytes = Some(jpeg(3));
        let style = m.styles().next().expect("a style");
        let mut s = m.style_mut(style).unwrap();
        s.set_watermarks(vec![mark]).unwrap();
    })
}

/// A file of two list styles: no committed file holds two with item 7019.
fn two_styles() -> Vec<u8> {
    let mut m = Model::parse(&corpus_bytes(G)).unwrap();
    let first = m.styles().next().expect("a style");
    let settings = m.style(first).unwrap().settings().clone();
    m.add_style("second", settings).unwrap();
    write(&m, Release::R2027).0
}

/// Two materials with one image, which the file then holds once.
fn jpeg_shared() -> Vec<u8> {
    made("2017/box.skp", |m| {
        for name in ["one", "two"] {
            m.add_textured_material(name, jpeg(4), [1.0, 1.0]).unwrap();
        }
    })
}

/// A 2025 save whose model preview is a JPEG with its quality, held by the
/// record `tag`: no committed file holds it.
fn jpeg_preview(tag: u16) -> Vec<u8> {
    let mut d = ArchiveDocument::open(&corpus_bytes("2025/genuine_scenes_2025.skp")).unwrap();
    let meta = d.entry("meta/meta.dat").unwrap().to_vec();
    let split = |mut b: &[u8]| {
        let mut out = Vec::new();
        while b.len() >= 6 {
            let tag = u16::from_le_bytes([b[0], b[1]]);
            let len = u32::from_le_bytes(b[2..6].try_into().unwrap()) as usize;
            out.push(Record::leaf(tag, &b[6..6 + len]));
            b = &b[6 + len..];
        }
        out
    };
    let mut top = split(&meta);
    let mut fields = split(top[0].bytes().unwrap());
    let image = fields.iter_mut().find(|r| r.tag == tag).unwrap();
    let inner = split(image.bytes().unwrap());
    let mut kids = split(inner[0].bytes().unwrap());
    let path = kids.iter().find(|r| r.tag == 0x232A).unwrap().text();
    kids.retain(|r| r.tag != 0x232C);
    kids[0] = Record::u32(0x2329, 1);
    kids.push(Record::u32(0x232C, 90));
    *image = Record::kids(tag, vec![Record::kids(0x2328, kids)]);
    top[0] = Record::kids(0x0064, fields);
    d.set_entry("meta/meta.dat", top[0].to_bytes());
    d.set_entry(&path, jpeg(0));
    d.write().unwrap()
}

/// The unusual values reported: (class, count).
fn unusual(m: &Model) -> Vec<(String, usize)> {
    (m.diagnostics().iter())
        .filter_map(|d| match d {
            Diagnostic::UnusualValue { class, count, .. } => Some((class.clone(), *count)),
            _ => None,
        })
        .collect()
}

fn lost(m: &Model) -> Vec<String> {
    (m.diagnostics().iter())
        .filter_map(|d| match d {
            Diagnostic::Skipped { class, .. } if class.ends_with("holds another value") => {
                Some(class.clone())
            }
            _ => None,
        })
        .collect()
}

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7))
        .unchecked();
    let written = m.to_bytes(&options).expect("written");
    (written.bytes, written.notes)
}

/// The count of the note for carried constants not written, 0 without one.
fn replaced(notes: &[Note]) -> usize {
    let kind = NoteKind::CarriedValueReplaced(CarriedFamily::Constant);
    let found: Vec<_> = notes.iter().filter(|n| n.kind() == kind).collect();
    assert!(found.len() <= 1, "{found:?}");
    found.first().map_or(0, |n| n.count().unwrap_or(1))
}

fn occurrences(file: &[u8], row: &str, value: &[u8]) -> usize {
    held(file, row).iter().filter(|v| *v == value).count()
}

fn findings(m: &Model) -> String {
    format!("{:?}", m.validate())
}

/// The release of the other container.
fn across(release: Release) -> Release {
    if release >= Release::R2021 {
        Release::R2017
    } else {
        Release::R2027
    }
}

// ------------------------------------------------------------ the two checks

/// The patch took effect.
fn patched(c: &Case) -> (Vec<u8>, Vec<u8>, usize) {
    let (base, k) = source(c);
    if let Some(usual) = &c.usual {
        let before = read_constant(&base, c.row, k).unwrap();
        assert_eq!(&before, usual, "the premise: the usual value");
    }
    let file = patch_constant(&base, c.row, k, &c.other).expect("patched");
    assert_eq!(read_constant(&file, c.row, k).unwrap(), c.other, "patched");
    (base, file, k)
}

fn check_carried(c: &Case) {
    let (base, file, _) = patched(c);
    let base = Model::parse(&base).expect("the source reads");
    let mut m = Model::parse(&file).expect("the patched file reads");
    assert_eq!(unusual(&m), [(c.row.to_string(), 1)], "reported");
    assert_eq!(lost(&m), Vec::<String>::new(), "nothing lost");
    assert_eq!(m.read_in_part(), base.read_in_part(), "not read in part");
    assert_eq!(findings(&m), findings(&base), "no finding");
    let release = m.release().expect("a release");
    let flags = c.row.starts_with("flag bits");
    // A procedure's results exist only where procedures are stored.
    let targets = if flags && c.source != P {
        vec![Release::R2027, Release::R2021]
    } else {
        vec![release]
    };
    for target in targets {
        let (out, notes) = write(&m, target);
        assert_eq!(
            occurrences(&out, c.row, &c.other),
            1,
            "written at {target:?}: {:02x?}",
            held(&out, c.row)
        );
        assert_eq!(replaced(&notes), 0, "{target:?}: {notes:?}");
    }
    // Nothing crosses containers.
    let (_, notes) = write(&m, across(release));
    assert_eq!(replaced(&notes), 1, "the other container: {notes:?}");
    if c.owner == Owner::File {
        return;
    }
    change(&mut m, c.owner);
    let (out, notes) = write(&m, release);
    assert_eq!(
        occurrences(&out, c.row, &c.other),
        0,
        "after an edit of {:?}",
        c.owner
    );
    if let Some(usual) = &c.usual {
        assert!(occurrences(&out, c.row, usual) > 0, "the usual value");
    }
    assert_eq!(replaced(&notes), 1, "after an edit: {notes:?}");
}

fn check_reported(c: &Case) {
    let (base, file, _) = patched(c);
    let base = Model::parse(&base).expect("the source reads");
    let m = Model::parse(&file).expect("the patched file reads");
    assert_eq!(lost(&m), [format!("{} holds another value", c.row)]);
    assert_eq!(unusual(&m), Vec::new(), "not carried");
    assert!(m.read_in_part());
    let release = m.release().expect("a release");
    let (out, notes) = write(&m, release);
    assert_eq!(occurrences(&out, c.row, &c.other), 0, "not written");
    let own = write(&base, release).0;
    assert_eq!(held(&out, c.row), held(&own, c.row), "the writer's value");
    let of = |kind| notes.iter().filter(|n| n.kind() == kind).count();
    assert_eq!(of(NoteKind::UnreadRecords), 1, "{notes:?}");
    assert_eq!(of(NoteKind::ReadInPart), 1, "{notes:?}");
}

/// An edit of one owner drops the value only where the value is its own.
fn check_elsewhere(c: &Case) {
    let (_, file, _) = patched(c);
    let m = Model::parse(&file).expect("the patched file reads");
    let release = m.release().expect("a release");
    let n = owners(&m, c.owner);
    assert!(n >= 2, "two owners to tell apart, not {n}");
    let mut dropped = Vec::new();
    for i in 0..n {
        let mut m = Model::parse(&file).expect("the patched file reads");
        change_one(&mut m, c.owner, i);
        let (out, notes) = write(&m, release);
        let kept = occurrences(&out, c.row, &c.other);
        assert!(kept <= 1, "owner {i}: written {kept} times");
        assert_eq!(replaced(&notes), 1 - kept, "owner {i}: {notes:?}");
        if kept == 0 {
            dropped.push(i);
        }
    }
    assert_eq!(
        dropped.len(),
        1,
        "of {n} owners, dropped by edits of {dropped:?}"
    );
}

/// Run every case and report each failure by row and owner.
fn run(cases: Vec<Case>, check: fn(&Case)) {
    let total = cases.len();
    let failed: Vec<String> = cases
        .iter()
        .filter_map(|c| {
            let error = catch_unwind(AssertUnwindSafe(|| check(c))).err()?;
            let text = (error.downcast_ref::<String>().cloned())
                .or_else(|| error.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            let line = text.lines().take(3).collect::<Vec<_>>().join(" | ");
            Some(format!("{} [{:?}]: {line}", c.row, c.owner))
        })
        .collect();
    assert!(
        failed.is_empty(),
        "{} of {total} cases:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

// ----------------------------------------------------- the archive container

const G: &str = "2027/g-page-elemvis.skp";
const S: &str = "2025/genuine_scenes_2025.skp";
const A: &str = "2025/genuine_annotations_2025.skp";
const H: &str = "2026/house-plus.skp";
const P: &str = "2027/proc-copyalong-corners.skp";

fn le(v: u32) -> [u8; 4] {
    v.to_le_bytes()
}

fn single(v: f32) -> [u8; 4] {
    v.to_le_bytes()
}

fn double(v: f64) -> [u8; 8] {
    v.to_le_bytes()
}

/// The records of the 2021+ container held by the file, a scene, a
/// definition, a material, a layer or a style.
fn record_cases() -> Vec<Case> {
    use Owner::*;
    let degrees = 0x3FD6_5718_4AE7_4488u64.to_le_bytes();
    let file = |row, usual: &[u8], other: &[u8]| case(row, G, usual, other, File);
    let scene = |row, usual: &[u8], other: &[u8]| case(row, S, usual, other, Scene);
    let photo =
        |row, usual: &[u8], other: &[u8]| case(row, "2026/match-photo.skp", usual, other, Scene);
    vec![
        file("constant 0x01f4/0x0063", &[0; 4], &le(5)),
        file(
            "constant 0x01f4/0x020a",
            b"meta/meta.dat",
            b"meta/other.dat",
        ),
        file("constant 0x01f4/0x020f", &[0; 4], &le(5)),
        file("constant 0x01f4/0x0214", &[0], &[1]),
        file("constant 0x01f9/0x0063", &[0; 4], &le(5)),
        file("constant 0x1770/0x0063", &[0; 4], &le(5)),
        file("constant 0x1771/0x0063", &[0; 4], &le(5)),
        // The definitions' records come before the model's own.
        nth(second, file("constant 0x1388/0x139e", &[], &[1])),
        case("constant 0x1388/0x139e", G, &[], &[1], Definition),
        case("constant 0x1388/0x139e", P, &[], &[1], Definition),
        case("constant 0x13ec/0x1388/0x139f", P, &[1], &[0], Definition),
        file("constant 0x01f6/0x1388/0x07d0/0x07d3", &[6], &[7]),
        case(
            "constant 0x157c/0x1388/0x07d0/0x07d3",
            G,
            &[6],
            &[7],
            Definition,
        ),
        case(
            "constant 0x13ec/0x1388/0x07d0/0x07d3",
            P,
            &[6],
            &[7],
            Definition,
        ),
        case("constant 0x4650/0x07d0/0x07d3", S, &[6], &[7], File),
        nth(second, scene("constant 0x4650/0x07d0/0x07d3", &[6], &[7])),
        case(
            "constant 0x7530/0x07d0/0x07d3",
            "2027/h-snap.skp",
            &[6],
            &[7],
            Snap,
        ),
        // Cameras: a definition's thumbnail, the view's, a scene's.
        nth(
            second,
            case("constant 0x34bc/0x34c6", G, &[1], &[0], DefinitionCamera),
        ),
        case("constant 0x34bc/0x34c6", S, &[1], &[0], ViewCamera),
        nth(
            after_definition_cameras,
            case("constant 0x34bc/0x34c6", G, &[1], &[0], SceneCamera),
        ),
        nth(
            second,
            case("constant 0x34bc/0x34c7", G, &[0], &[1], DefinitionCamera),
        ),
        nth(
            second,
            case("constant 0x34bc/0x34c8", G, &[], &[1], DefinitionCamera),
        ),
        case("constant 0x55f0/0x55f6", A, &[1], &[0], Text),
        case("constant 0x55f0/0x55f8", A, &[0], &[1], Text),
        case("constant 0x55f0/0x55fb", A, &le(1), &le(2), Text),
        case(
            "constant 0x4a38/0x4a3a",
            "2026/curve.skp",
            &[0],
            &[1],
            Curve,
        ),
        // Line styles, by position.
        file("constant 0x4076/0x4077", b"Solid Basic", b"Solid Other"),
        file("constant 0x4076/0x4078", b"16.0", b"17.0"),
        file("constant 0x4076/0x4079", &double(1.0), &double(2.0)),
        file("constant 0x4076/0x407a", &double(1.0), &double(2.0)),
        file("constant 0x4076/0x407c", &[0], &[1]),
        case("constant 0x3c8f/0x32c8/0x32ca", G, &[1], &[0], Layer),
        case("constant 0x32c8/0x32cb", G, &[], &[1], Material),
        file("constant 0x3a9b/0x3e80/0x3e81", &[], &[1]),
        file("constant 0x3a9b/0x3e80/0x3e82", &[0], &[1]),
        file("constant 0x3a9b/0x3e80/0x3e85", &[0], &[1]),
        file("constant 0x57e4/0x57e8", &le(1), &le(2)),
        file("constant 0x57e4/0x57e9", &[0], &[1]),
        file("constant 0x57e4/0x57eb", &[1], &[0]),
        file("constant 0x5fb4/0x5fb7", &[1], &[0]),
        file("constant 0x5fb4/0x5fb8", &le(5), &le(6)),
        file("constant 0x5fb4/0x5fb9", &le(10), &le(11)),
        file("constant 0x5fb4/0x5fba", &le(1), &le(2)),
        file("constant 0x5fb4/0x5fbc", &le(10), &le(11)),
        file("constant 0x5fb4/0x5fbe", &[0xFF, 0, 0, 0xFF], &[1, 2, 3, 4]),
        file("constant 0x5fb4/0x5fc1", &double(0.6), &double(0.7)),
        file("constant 0x5fb4/0x5fc3", &double(10.0), &double(11.0)),
        case(
            "constant 0x2ee0/0x2ee2",
            "2021/tool_holder_4.skp",
            &[0],
            &[1],
            Style,
        ),
        photo("constant 0x2af8/0x2afa", &[0; 4], &le(5)),
        photo("constant 0x2af8/0x2afe", &[0; 4], &le(5)),
        photo("constant 0x2904/0x2906", &[1], &[0]),
        photo("constant 0x2904/0x2909", &[0; 24], &[1; 24]),
        photo("constant 0x2904/0x290a", &[0; 8], &double(1.0)),
        photo("constant 0x2904/0x290b", &[0; 4], &le(1)),
        scene("constant 0x715b/0x7b11", &[0; 4], &le(1)),
        scene("constant 0x715b/0x7b12", &single(1.0), &single(0.5)),
        scene("constant 0x715b/0x7b13", &single(1.0), &single(0.5)),
        scene("constant 0x715b/0x7b14", &[0], &[1]),
        scene("constant 0x715b/0x7b15", &[0; 4], &le(1)),
        scene("constant 0x715b/0x7b16", &[0; 4], &le(1)),
        case(
            "constant 0x7148/0x715c",
            "2026/two-scenes.skp",
            &[],
            &[1],
            Scene,
        ),
        file("constant 0x7d64/0x7d65", &[], &[1]),
        file("constant 0x020e/0x1b58/0x1b59", &[0; 4], &le(1)),
        file("constant 0x020e/0x1b58/0x1b5a", &[0; 4], &le(1)),
        file("constant 0x020e/0x1b58/0x1b5b", &[0], &[1]),
        file("constant 0x020e/0x1b58/0x1b5c", &[0], &[1]),
        file("constant 0x020e/0x1b58/0x1b5d", &[0], &[1]),
        file("constant 0x020e/0x1b58/0x1b5e", &[0], &[1]),
        // The rendering record: the view's, then a scene's.
        file("constant 0x733c/0x7364", &le(1), &le(2)),
        file("constant 0x733c/0x7379", &[1], &[0]),
        file("constant 0x733c/0x737a", &degrees, &double(0.5)),
        file("constant 0x733c/0x737b", &[1], &[0]),
        nth(
            second,
            case("constant 0x733c/0x7364", G, &le(1), &le(2), Scene),
        ),
        nth(second, case("constant 0x733c/0x7379", G, &[1], &[0], Scene)),
        nth(
            second,
            case("constant 0x733c/0x737a", G, &degrees, &double(0.5), Scene),
        ),
        nth(second, case("constant 0x733c/0x737b", G, &[1], &[0], Scene)),
        // A scene's hatch block, here with x scale 2.
        case("constant 0x733c/0x7388", G, &hatch(1.0), &hatch(2.0), Scene),
        case(
            "constant 0x251c/0x251e/0x2328/0x232c",
            H,
            &le(70),
            &le(80),
            Definition,
        ),
        case("constant 0x2710/0x36b0", "2026", &[], &[1], Face),
        file("constant 0x0064/0x0069", &[1], &[0]),
        file("constant 0x0064/0x0071", &[0], &[1]),
        file("constant 0x0064/0x0072", &[0], &[1]),
        file("constant 0x0064/0x0073", &[1, 0], &[2, 0]),
        file("constant 0x0064/0x0079", &[0], &[1]),
        case(
            "constant 0x0067/0x2328/0x232c",
            "synthetic/jpeg-preview.skp",
            &le(90),
            &le(80),
            File,
        ),
        case(
            "constant 0x0068/0x2328/0x232c",
            "synthetic/jpeg-preview-68.skp",
            &le(90),
            &le(80),
            File,
        ),
        // The procedure result's definition, after three plain ones.
        nth(
            fourth,
            case("constant 0x1388/0x139e", P, &[], &[1], Definition),
        ),
        nth(second, case("constant 0x32c8/0x32cb", G, &[], &[1], Layer)),
        case("constant 0x34bc/0x34c7", S, &[0], &[1], ViewCamera),
        case("constant 0x34bc/0x34c8", S, &[], &[1], ViewCamera),
        nth(
            after_definition_cameras,
            case("constant 0x34bc/0x34c7", G, &[0], &[1], SceneCamera),
        ),
        nth(
            after_definition_cameras,
            case("constant 0x34bc/0x34c8", G, &[], &[1], SceneCamera),
        ),
        // An arc curve of the model, after the definitions' curves.
        nth(
            after_definition_curves,
            case("constant 0x4a38/0x4a3a", "2026/arc.skp", &[0], &[1], Curve),
        ),
    ]
}

/// The hatch block of a scene whose section fill is black, with x scale
/// `x`.
fn hatch(x: f32) -> Vec<u8> {
    let mut b = vec![
        0x0a, 0x7d, 58, 0, 0, 0, 0x0c, 0x7d, 4, 0, 0, 0, 0, 0, 0, 0xff, 0x0d, 0x7d, 0, 0, 0, 0,
        0x12, 0x7d, 0, 0, 0, 0, 0x0e, 0x7d, 4, 0, 0, 0,
    ];
    b.extend(x.to_le_bytes());
    for (tag, value) in [(0x0fu8, 1.0f32), (0x14, 0.0)] {
        b.extend([tag, 0x7d, 4, 0, 0, 0]);
        b.extend(value.to_le_bytes());
    }
    b.extend([0x13, 0x7d, 0, 0, 0, 0]);
    b
}

/// A list style's item 7019 with the x scale `scale`.
fn hatch_item(scale: &str) -> Vec<u8> {
    format!(
        "    <sty:item id=\"7019\">\n      <t:variant type=\"13\" xmlns:n1=\"http://sketchup.com/schemas/sketchup/1.0/hatchpattern\">\n        <n1:hatch_pattern_settings colorRed=\"0\" colorGreen=\"0\" colorBlue=\"0\" hasTexture=\"0\" xScale=\"{scale}\" yScale=\"1\" rotationAngle=\"0\" hasPat=\"0\"/>\n      </t:variant>\n    </sty:item>\n"
    )
    .into_bytes()
}

/// A dictionary block of a layer color's material.
const LAYER_BLOCK: &str = "<n0:AttributeDictionaries xmlns:n0=\"http://sketchup.google.com/schemas/1.0/types\" count=\"1\"><n0:AttributeDictionary name=\"d\" count=\"0\"></n0:AttributeDictionary></n0:AttributeDictionaries>";

fn xml_cases() -> Vec<Case> {
    use Owner::*;
    let watermarked = "2021/tool_holder_4.skp";
    vec![
        // The current-settings style's watermark comes after the list
        // style's in the file: its folder ends in `_1`.
        case(
            "constant screenimage@info_found",
            watermarked,
            b"0",
            b"1",
            Style,
        ),
        nth(
            second,
            case(
                "constant screenimage@info_found",
                watermarked,
                b"0",
                b"1",
                File,
            ),
        ),
        case(
            "constant hatch_pattern_settings@hasTexture",
            G,
            b"0",
            b"1",
            File,
        ),
        case(
            "constant style item 7019",
            G,
            &hatch_item("1"),
            &hatch_item("2"),
            Style,
        ),
        case("constant material@type", G, b"0", b"3", Material),
        case("constant layer material@type", G, b"0", b"3", Layer),
        case("constant layer material@hasTexture", G, b"0", b"1", Layer),
        case("constant layer material@colorizeType", G, b"0", b"1", Layer),
        varies(
            "layer material dictionaries",
            G,
            LAYER_BLOCK.as_bytes(),
            Layer,
        ),
    ]
}

fn flag_cases() -> Vec<Case> {
    use Owner::*;
    let flag = |row, source: &str, owner| case(row, source, &[0], &[0x80], owner);
    vec![
        flag("flag bits on edge", "2026/box.skp", Edge),
        flag("flag bits on instance", "2026/box-component.skp", Instance),
        // A group, and a procedure's result.
        flag("flag bits on instance", "2026/group.skp", Instance),
        nth(second, flag("flag bits on instance", P, Instance)),
        flag("flag bits on image", "2026/image.skp", Image),
        flag("flag bits on guide", "2026/guide.skp", Guide),
        flag(
            "flag bits on guide point",
            "2026/construction-point.skp",
            GuidePoint,
        ),
        flag("flag bits on polyline", "2026/polyline3d.skp", Polyline),
        flag(
            "flag bits on section plane",
            "2026/section-plane.skp",
            Section,
        ),
        flag("flag bits on text", A, Text),
        flag("flag bits on dimension", "2026/dimension.skp", Dimension),
        flag(
            "flag bits on radial dimension",
            "2026/dimension-radial.skp",
            Radial,
        ),
    ]
}

#[test]
fn an_unusual_record_is_kept() {
    run(record_cases(), check_carried);
}

#[test]
fn an_unusual_xml_value_is_kept() {
    run(xml_cases(), check_carried);
}

#[test]
fn unknown_flag_bits_are_kept() {
    run(flag_cases(), check_carried);
}

#[test]
fn an_archive_value_that_cannot_be_carried_is_reported() {
    use Owner::*;
    let block = |x: &str| format!("<mat:pbrMR xScale=\"{x}\" yScale=\"1\"></mat:pbrMR>");
    let cases = vec![
        case("constant 0x55f0/0x55ff", A, &[], &[1], Text),
        case("constant 0x3a9b/0x3e80/0x3e84", G, &[], &[1, 4], File),
        case("constant 0x3c8f/0x32c8/0x32cd", G, &[], &le(70), Layer),
        case("constant 0x3c8f/0x32c8/0x32cf", G, &[], &[3, 19], Layer),
        case(
            "constant 0x3c8f/0x32c8/0x05dc/0x05dd",
            G,
            &[],
            &[0xb1, 0x36, 0, 0, 0, 0],
            Layer,
        ),
        case("constant image@id", H, b"1", b"7", Material),
        varies("constant layer material@workflow", G, b"5", Layer),
        varies(
            "constant layer material pbrMR",
            G,
            block("3").as_bytes(),
            Layer,
        ),
        varies(
            "constant nprEdge image@id",
            "2026/style-sketchy.skp",
            b"999",
            Style,
        ),
    ];
    run(cases, check_reported);
}

/// The list rows do not read back the value given: their effect is the
/// list's. The output holds the stock names in the stock order, as the
/// writer gives them for the unpatched file.
fn check_list_reported(c: &Case) {
    let names = if c.source.starts_with("2027/") {
        "constant 0x4076/0x4077"
    } else {
        "constant LineStyle17.name"
    };
    let (base, k) = source(c);
    let file = patch_constant(&base, c.row, k, &c.other).expect("patched");
    assert_ne!(file, base, "patched");
    let base = Model::parse(&base).expect("the source reads");
    let m = Model::parse(&file).expect("the patched file reads");
    assert_eq!(lost(&m), [format!("{} holds another value", c.row)]);
    assert_eq!(unusual(&m), Vec::new(), "not carried");
    assert!(m.read_in_part());
    let release = m.release().expect("a release");
    let (out, notes) = write(&m, release);
    let own = write(&base, release).0;
    assert!(!held(&own, names).is_empty());
    assert_eq!(held(&out, names), held(&own, names), "the writer's list");
    let of = |kind| notes.iter().filter(|n| n.kind() == kind).count();
    assert_eq!(of(NoteKind::UnreadRecords), 1, "{notes:?}");
    assert_eq!(of(NoteKind::ReadInPart), 1, "{notes:?}");
}

#[test]
fn an_archive_line_style_list_that_cannot_be_carried_is_reported() {
    use Owner::File;
    run(
        vec![
            varies("constant line style list length", G, b"Thirteenth", File),
            varies("constant line style list order", G, &[], File),
        ],
        check_list_reported,
    );
}

#[test]
fn a_stream_line_style_list_that_cannot_be_carried_is_reported() {
    use Owner::File;
    let old = "2019/layer-linestyle.skp";
    run(
        vec![
            varies("constant line style list length", old, b"Thirteenth", File),
            varies("constant line style list order", old, &[], File),
        ],
        check_list_reported,
    );
}

/// An `Entities` owner is one container's list and an indexed owner one
/// item's: editing another keeps the value.
#[test]
fn an_edit_of_another_archive_owner_keeps_the_value() {
    use Owner::*;
    run(
        vec![
            case("flag bits on edge", "2026/box.skp", &[0], &[0x80], Edge),
            case("constant 0x4a38/0x4a3a", "2026/arc.skp", &[0], &[1], Curve),
            case("flag bits on text", A, &[0], &[0x80], Text),
            case(
                "constant 0x715b/0x7b12",
                S,
                &single(1.0),
                &single(0.5),
                Scene,
            ),
            case(
                "constant material@type",
                "2026/house-plus.skp",
                b"0",
                b"3",
                Material,
            ),
            case(
                "constant 0x3c8f/0x32c8/0x32ca",
                "2026/layers.skp",
                &[1],
                &[0],
                Layer,
            ),
            case(
                "constant style item 7019",
                "synthetic/two-styles.skp",
                &hatch_item("1"),
                &hatch_item("2"),
                Style,
            ),
            case(
                "constant 0x157c/0x1388/0x07d0/0x07d3",
                "2026/nested-3-deep.skp",
                &[6],
                &[7],
                Definition,
            ),
        ],
        check_elsewhere,
    );
}

// ------------------------------------------------------ the stream container

/// (row, directory, the usual value, another, owner).
fn stream_cases() -> Vec<Case> {
    use Owner::*;
    let d = "2017";
    let new = |row, usual: &[u8], other: &[u8], owner| case(row, d, usual, other, owner);
    let photo =
        |row, usual: &[u8], other: &[u8]| case(row, "2017/match-photo.skp", usual, other, Scene);
    let styles = |row, other: &[u8]| case(row, "2019/layer-linestyle.skp", &[], other, File);
    let mut scales = double(1.0).repeat(3);
    let usual_scales = scales.clone();
    scales[..8].copy_from_slice(&double(2.0));
    let mut body = [0u8; 24];
    body[0] = 1;
    let mut tail = [0u8; 36];
    tail[0] = 1;
    let mut z70 = [0u8; 70];
    z70[0] = 1;
    let b15 = |first: u8, second: u8| {
        let mut b = [0u8; 15];
        b[0] = first;
        b[1] = second;
        b
    };
    let dimensions = [
        1, 5, 0, 0, 0, 10, 0, 0, 0, 1, 0, 0, 0, 10, 0, 0, 0, 255, 0, 0, 255, 51, 51, 51, 51, 51,
        51, 227, 63, 0, 0, 0, 0, 0, 0, 36, 64, 0, 0, 0, 255, 0, 0, 0,
    ];
    let mut other_dimensions = dimensions;
    other_dimensions[1] = 6;
    let degrees = 0x3FD6_5718_4AE7_4488u64.to_le_bytes();
    let mut out = vec![
        new("constant Material17.solid_b", &[0], &[1], Material),
        new("constant Material17.empty", b"", b"x", Material),
        new("constant Texture17.b", &[0], &[1], Material),
        new("constant Layer17.two", &[0, 1], &[1, 1], Layer),
        new("constant Layer17.empty", b"", b"x", Layer),
        new("constant Layer17.kind", &le(0), &le(1), Layer),
        new("constant Layer17.colorize", &le(0), &le(1), Layer),
        styles("constant LineStyle17.scales", &scales),
        nth(third, styles("constant LineStyle17.name", b"Solid Other")),
        nth(third, styles("constant LineStyle17.pattern", b"17.0")),
        case("constant Curve17.b", "2017/curve.skp", &[0], &[1], Curve),
        case(
            "constant ArcCurve17.head[0]",
            "2017/arc.skp",
            &[0],
            &[1],
            Curve,
        ),
        case(
            "constant Anchor17.four",
            "2017/text.skp",
            &le(4),
            &le(5),
            Text,
        ),
        case("constant Text17.one", "2017/text.skp", &le(1), &le(2), Text),
        case("constant Text17.a", "2017/text.skp", &[1], &[0], Text),
        case("constant Text17.b", "2017/text.skp", &[0], &[1], Text),
        case(
            "constant Text17.tail",
            "2017/text.skp",
            &[0; 4],
            &[1, 0, 0, 0],
            Text,
        ),
        case(
            "constant Ftc17.zero",
            "2017/texture-rotated.skp",
            &le(0),
            &le(1),
            Face,
        ),
        case("constant Scene17.one", "5", &[1], &[0], Scene),
        new("constant Style17.three", &le(3), &le(4), Style),
        new("constant Style17.empty", b"", b"x", Style),
        // Every committed watermark is listed by the current settings alone,
        // and so is the file's; a style lists the one of the derived file.
        case(
            "constant Watermark17.zero",
            "pairs/make2017-older/style-wm-pos-9-2016.skp",
            &[0],
            &[1],
            File,
        ),
        case(
            "constant Watermark17.zero",
            "synthetic/jpeg-watermark-2017.skp",
            &[0],
            &[1],
            Style,
        ),
        varies(
            "watermark background byte",
            "pairs/make2017-older/style-wm-pos-9-2016.skp",
            &[1],
            File,
        ),
        varies(
            "watermark background byte",
            "synthetic/jpeg-watermark-2017.skp",
            &[1],
            Style,
        ),
        photo("constant BackgroundImage17.zero", &le(0), &le(1)),
        photo("constant BackgroundImage17.zero2", &le(0), &le(1)),
        photo("constant BackgroundImage17.one", &[1], &[0]),
        photo("constant BackgroundImage17.tail", &[0; 36], &tail),
        case(
            "constant Shadow17.tail[13]",
            "2017/two-scenes.skp",
            &[0],
            &[1],
            Scene,
        ),
        new("constant Camera17.one", &[1, 0], &[2, 0], ViewCamera),
        new(
            "constant Camera17.body[105..129]",
            &[0; 24],
            &body,
            ViewCamera,
        ),
        case("constant Drawbase.locked", "2017/box.skp", &[0], &[1], Face),
        case(
            "constant Drawbase.soft",
            "2017/single-line.skp",
            &[0],
            &[1],
            Face,
        ),
        case(
            "constant Drawbase.smooth",
            "2017/single-line.skp",
            &[0],
            &[1],
            Face,
        ),
        case(
            "constant Space.groups.3[4..6]",
            "2020",
            &[0; 2],
            &[1, 0],
            File,
        ),
        // A JPEG's quality is its image's owner's.
        case(
            "constant Dib.quality",
            "2017/house-plus.skp",
            &le(70),
            &le(80),
            Definition,
        ),
        case(
            "constant Dib.quality",
            "synthetic/jpeg-thumbnail-2017.skp",
            &le(70),
            &le(80),
            File,
        ),
        case(
            "constant Dib.quality",
            "synthetic/jpeg-photo-2017.skp",
            &le(70),
            &le(80),
            Scene,
        ),
        case(
            "constant Dib.quality",
            "synthetic/jpeg-watermark-2017.skp",
            &le(70),
            &le(80),
            Style,
        ),
        // Release 3 holds these bytes of its camera, which is no object.
        case(
            "constant Camera17.body[105..129]",
            "3",
            &[0; 24],
            &body,
            ViewCamera,
        ),
        nth(
            second,
            case(
                "constant Camera17.one",
                "2017/two-scenes.skp",
                &[1, 0],
                &[2, 0],
                DefinitionCamera,
            ),
        ),
        nth(
            after_definition_cameras,
            case(
                "constant Camera17.body[105..129]",
                "2017/two-scenes.skp",
                &[0; 24],
                &body,
                SceneCamera,
            ),
        ),
        nth(
            second,
            case(
                "constant Space.groups.3[4..6]",
                "2020",
                &[0; 2],
                &[1, 0],
                Definition,
            ),
        ),
        case(
            "constant Anchor17.four",
            "2017/dimension.skp",
            &le(4),
            &le(5),
            Dimension,
        ),
        nth(
            second,
            case(
                "constant Anchor17.four",
                "2017/dimension.skp",
                &le(4),
                &le(5),
                Dimension,
            ),
        ),
        case("constant Axes17.shown", "2017/box.skp", &[0], &[1], File),
        case(
            "constant Axes17.drawbase",
            "2017/box.skp",
            &[0, 1, 1, 0, 0, 0],
            &[1, 1, 1, 0, 0, 0],
            File,
        ),
        nth(
            second,
            case(
                "constant Axes17.drawbase",
                "2017/two-scenes.skp",
                &[0, 1, 1, 0, 0, 0],
                &[1, 1, 1, 0, 0, 0],
                Scene,
            ),
        ),
        new(
            "constant File17.doc_type",
            b"SketchUp Model",
            b"Other",
            File,
        ),
        new("constant File17.b15", &b15(1, 0), &b15(1, 1), File),
        new("constant File17.options_name", b"", b"x", File),
        new("constant File17.root[0]", &le(2), &le(3), File),
        new("constant File17.root[1]", &le(1200), &le(1201), File),
        new("constant File17.root[4]", &le(0), &le(1), File),
        new("constant File17.z70", &[0; 70], &z70, File),
        new("constant File17.zero", &le(0), &le(1), File),
        new(
            "constant File17.dimension_defaults",
            &dimensions,
            &other_dimensions,
            File,
        ),
        new(
            "constant File17.text_defaults",
            &[1, 0, 0, 0, 0, 1],
            &[2, 0, 0, 0, 0, 1],
            File,
        ),
    ];
    // The stock styles and their scales have no one usual value to check.
    for c in &mut out {
        if c.row.starts_with("constant LineStyle17.") {
            c.usual = match c.row {
                "constant LineStyle17.scales" => Some(usual_scales.clone()),
                "constant LineStyle17.name" => Some(b"Solid Basic".to_vec()),
                _ => Some(b"16.0".to_vec()),
            };
        }
    }
    out.extend([
        varies("constant Text17.tail[1]", "2017/text.skp", &[9], Text),
        varies("constant Texture17.c", "2017", &[9], Material),
        varies("constant Layer17.internal", "2017", b"Other", Layer),
        varies(
            "constant material Dib.quality",
            "2017",
            &le(u32::MAX),
            Material,
        ),
        varies(
            "constant File17.view_photo",
            "2017/match-photo.skp",
            &le(0),
            File,
        ),
        varies(
            "constant File17.tail_count",
            "2019/layer-linestyle.skp",
            &le(7),
            File,
        ),
    ]);
    // The first image is the file's thumbnail; those of other owners are in
    // `the_subtype_of_every_image_is_kept`.
    out.push(varies("constant Dib.subtype", "2017/box.skp", &le(9), File));
    // A space's drawing base: hidden, no shadows cast, and locked.
    for base in [[1, 1, 1, 0, 0, 0], [0, 0, 1, 0, 0, 0], [0, 1, 1, 0, 0, 1]] {
        out.push(varies(
            "constant Space.drawbase",
            "2017/box.skp",
            &base,
            File,
        ));
        out.push(nth(
            second,
            varies(
                "constant Space.drawbase",
                "2017/box-component.skp",
                &base,
                Definition,
            ),
        ));
    }
    // The rendering block: the view's, then the first scene's.
    for (row, usual, other) in [
        ("constant stream rendering +55", vec![0], vec![1]),
        (
            "constant stream rendering +57",
            vec![0; 4],
            vec![1, 0, 0, 0],
        ),
        (
            "constant stream rendering +109",
            le(1).to_vec(),
            le(2).to_vec(),
        ),
        ("constant stream rendering +164", vec![1], vec![0]),
        (
            "constant stream rendering +165",
            degrees.to_vec(),
            double(0.5).to_vec(),
        ),
        ("constant stream rendering +173", vec![1], vec![0]),
    ] {
        out.push(new(row, &usual, &other, File));
        out.push(nth(
            second,
            case(row, "2017/two-scenes.skp", &usual, &other, Scene),
        ));
    }
    out.push(new(
        "constant stream rendering +206",
        &[0, 0, 0, 0, 1, 0, 0, 0],
        &[0, 0, 0, 0, 2, 0, 0, 0],
        File,
    ));
    out
}

#[test]
fn an_unusual_stream_value_is_kept() {
    run(stream_cases(), check_carried);
}

#[test]
fn a_stream_value_that_cannot_be_carried_is_reported() {
    use Owner::*;
    let old = "2019/layer-linestyle.skp";
    let pointer = [1, 0, 0, 0, 0, 0, 0];
    let cases = vec![
        varies("constant Texture17.attrs", "2017", &[1], Material),
        case("constant Layer17.zero", "2017", &[0, 0], &[1, 0], Layer),
        case(
            "constant File17.fonts_pre",
            "2017",
            &[0; 3],
            &[1, 0, 0],
            File,
        ),
        // The pointer before the name, and the count after the folders.
        case("constant Space.groups", "2020", &[0; 7], &pointer, File),
        nth(
            second,
            case(
                "constant Space.groups",
                "2020",
                &[0; 7],
                &pointer,
                Definition,
            ),
        ),
        case("constant LineStyle17.zero", old, &[0, 0], &[1, 0], File),
        varies("constant LineStyle17.pid2", old, &le(0xFFFF), File),
        varies(
            "constant ArcCurve17.head[1..5]",
            "2017/arc.skp",
            &[9; 4],
            Curve,
        ),
        varies("constant Loop17.c[0]", "2017/box.skp", &[9], Face),
        varies("constant Scene17.thumb_kind", "2017", &[9], Scene),
        varies("constant Scene17.thumb_flags[1]", "2017", &[9], Scene),
        varies("constant AttrNamed.four", "2017", &[1, 0, 0, 0], File),
        varies(
            "constant scene Axes17.shown",
            "2017/two-scenes.skp",
            &[9],
            Scene,
        ),
    ];
    run(cases, check_reported);
}

// ----------------------------------------------------------- the state matrix

/// A constant of a removed owner is not counted: what it described is gone.
#[test]
fn a_removed_owner_is_not_counted() {
    let c = case(
        "constant 0x715b/0x7b12",
        S,
        &single(1.0),
        &single(0.5),
        Owner::Scene,
    );
    let (_, file, _) = patched(&c);
    let mut m = Model::parse(&file).unwrap();
    assert_eq!(unusual(&m).len(), 1);
    for id in m.scenes().collect::<Vec<_>>() {
        m.remove_scene(id).unwrap();
    }
    let (out, notes) = write(&m, Release::R2025);
    assert_eq!(occurrences(&out, c.row, &c.other), 0);
    assert_eq!(replaced(&notes), 0, "{notes:?}");
}

/// A row that does not hold the record leaves it out and counts the value.
#[test]
fn a_record_the_row_does_not_hold_is_counted() {
    for (c, release) in [
        (
            case(
                "constant 0x715b/0x7b12",
                S,
                &single(1.0),
                &single(0.5),
                Owner::Scene,
            ),
            Release::R2021,
        ),
        (
            case(
                "constant 0x733c/0x7388",
                G,
                &hatch(1.0),
                &hatch(2.0),
                Owner::Scene,
            ),
            Release::R2026,
        ),
    ] {
        let (_, file, _) = patched(&c);
        let m = Model::parse(&file).unwrap();
        let (out, notes) = write(&m, release);
        assert_eq!(held(&out, c.row), Vec::<Vec<u8>>::new(), "{}", c.row);
        assert_eq!(replaced(&notes), 1, "{}: {notes:?}", c.row);
    }
}

// ------------------------------------------------------------- the instrument

/// A value the file's release does not store, or a record its scene does not
/// hold, is an error and never an unchanged file.
#[test]
fn a_value_the_file_does_not_store_is_not_patched() {
    let mut z70 = vec![0; 70];
    z70[69] = 1;
    let cases: [(&str, &str, Vec<u8>); 10] = [
        ("3/box.skp", "constant Drawbase.locked", vec![1]),
        ("4/box.skp", "constant Drawbase.locked", vec![1]),
        (
            "2020/layer-linestyle.skp",
            "constant LineStyle17.zero",
            vec![1, 0],
        ),
        ("2016/box.skp", "constant File17.z70", z70),
        ("3/box.skp", "constant File17.fonts_pre", vec![1, 0]),
        ("3/box.skp", "constant File17.zero", le(1).to_vec()),
        ("3/box.skp", "constant File17.view_photo", le(1).to_vec()),
        ("3/box.skp", "constant stream rendering +55", vec![1]),
        (
            "5/box.skp",
            "constant stream rendering +109",
            le(2).to_vec(),
        ),
        (
            "6/match-photo.skp",
            "constant BackgroundImage17.tail",
            vec![1; 32],
        ),
    ];
    let patched: Vec<String> = (cases.iter())
        .filter(|(name, row, value)| patch_constant(&corpus_bytes(name), row, 0, value).is_ok())
        .map(|(name, row, _)| format!("{name}: {row}"))
        .collect();
    assert_eq!(patched, Vec::<String>::new());
}

/// An image's lock is modelled: it is no unusual drawing base.
#[test]
fn a_locked_image_is_not_an_unusual_value() {
    let file = made("2017/image.skp", |m| {
        let id = m.images(Entities::Root).next().expect("an image");
        m.image_mut(id).unwrap().set_locked(true).unwrap();
    });
    let m = Model::parse(&file).unwrap();
    let id = m.images(Entities::Root).next().expect("an image");
    assert!(m.image(id).unwrap().locked(), "the premise");
    let row = "constant Drawbase.locked";
    let values = held(&file, row);
    assert!(!values.is_empty());
    assert_eq!(occurrences(&file, row, &[1]), 0, "{values:?}");
    assert_eq!(unusual(&m), Vec::new());
}

/// The view names the selected scene's photo, not the last one's: the
/// writer's own file holds nothing unusual.
#[test]
fn the_selected_scenes_view_photo_is_not_lost() {
    let file = made("2017/match-photo.skp", |m| {
        let first = m.selected_scene().expect("a selected scene");
        let photo = m.scene(first).unwrap().match_photo().cloned().unwrap();
        let second = m.add_scene("Photo two").unwrap();
        let mut s = m.scene_mut(second).unwrap();
        s.set_match_photo(Some(photo)).unwrap();
    });
    let m = Model::parse(&file).unwrap();
    assert_eq!(lost(&m), Vec::<String>::new());
}

// ------------------------------------------- kept values with their own edits

/// The source of the case `row` of the stream cases, patched with `value`.
fn patched_stream(row: &'static str, name: &str, value: &[u8]) -> (Vec<u8>, Case) {
    let c = varies(row, name, value, Owner::File);
    let (_, file, _) = patched(&c);
    (file, c)
}

/// Written at the file's release after `edit`: the value is gone and noted.
#[track_caller]
fn dropped_by(file: &[u8], c: &Case, edit: impl FnOnce(&mut Model)) {
    let mut m = Model::parse(file).expect("the patched file reads");
    let release = m.release().expect("a release");
    let (out, notes) = write(&m, release);
    assert_eq!(occurrences(&out, c.row, &c.other), 1, "as read: {notes:?}");
    assert_eq!(replaced(&notes), 0, "as read: {notes:?}");
    edit(&mut m);
    let (out, notes) = write(&m, release);
    assert_eq!(occurrences(&out, c.row, &c.other), 0, "after the edit");
    assert!(!notes.is_empty(), "a note after the edit");
}

#[test]
fn an_edit_of_the_section_planes_drops_the_tail_count() {
    let row = "constant File17.tail_count";
    let (file, c) = patched_stream(row, "2019/layer-linestyle.skp", &le(7));
    dropped_by(&file, &c, |m| {
        m.add_section_plane(Entities::Root, [0.0, 0.0, 1.0, -9.0])
            .unwrap();
    });
}

#[test]
fn selecting_another_scene_drops_the_kept_view_photo() {
    let two = made("2017/match-photo.skp", |m| {
        let first = m.selected_scene().expect("a selected scene");
        let photo = m.scene(first).unwrap().match_photo().cloned().unwrap();
        let second = m.add_scene("Photo two").unwrap();
        let mut s = m.scene_mut(second).unwrap();
        s.set_match_photo(Some(photo)).unwrap();
        m.set_selected_scene(Some(first)).unwrap();
    });
    let row = "constant File17.view_photo";
    let file = patch_constant(&two, row, 0, &le(0)).expect("patched");
    let c = varies(row, "2017/match-photo.skp", &le(0), Owner::File);
    dropped_by(&file, &c, |m| {
        let other = m.scenes().nth(1).expect("a second scene");
        assert_ne!(m.selected_scene(), Some(other));
        m.set_selected_scene(Some(other)).unwrap();
    });
}

#[test]
fn a_rename_drops_the_kept_layer_internal_name() {
    let row = "constant Layer17.internal";
    let c = varies(row, "2017", b"Other", Owner::Layer);
    let (_, file, _) = patched(&c);
    dropped_by(&file, &c, |m| {
        for (k, id) in m.layers().collect::<Vec<_>>().into_iter().enumerate() {
            let name = format!("renamed {k}");
            // The default layer keeps its name.
            let _ = m.layer_mut(id).unwrap().set_name(&name);
        }
    });
}

/// Whatever holds an image: the file, a definition, a scene, a style or a
/// material, of a release that holds it in the texture too.
#[test]
fn the_subtype_of_every_image_is_kept() {
    let row = "constant Dib.subtype";
    let mut seen = 0;
    for file in [
        corpus_bytes("2017/house-plus.skp"),
        jpeg_photo(),
        jpeg_watermark(),
        jpeg_shared(),
        corpus_bytes("5/annotation-order.skp"),
    ] {
        let release = Model::parse(&file).unwrap().release().unwrap();
        for k in (0..).take_while(|&k| read_constant(&file, row, k).is_ok()) {
            let other = patch_constant(&file, row, k, &le(9)).expect("patched");
            let m = Model::parse(&other).expect("the patched file reads");
            assert_eq!(lost(&m), Vec::<String>::new(), "{release:?} {k}");
            assert_eq!(unusual(&m), [(row.to_string(), 1)], "{release:?} {k}");
            let (out, notes) = write(&m, release);
            assert_eq!(occurrences(&out, row, &le(9)), 1, "{release:?} {k}");
            assert_eq!(replaced(&notes), 0, "{release:?} {k}: {notes:?}");
            seen += 1;
        }
    }
    assert!(seen > 10, "{seen} images");
}

/// Two materials that share one image keep its quality, above 100 too, and
/// stay one image.
#[test]
fn a_shared_images_quality_is_kept() {
    let row = "constant material Dib.quality";
    let c = varies(row, "synthetic/jpeg-shared-2017.skp", &le(200), Owner::File);
    let (_, file, _) = patched(&c);
    let m = Model::parse(&file).expect("the patched file reads");
    assert_eq!(lost(&m), Vec::<String>::new(), "carried");
    let (out, notes) = write(&m, Release::R2017);
    assert_eq!(occurrences(&out, row, &c.other), 1, "{notes:?}");
    assert_eq!(replaced(&notes), 0, "{notes:?}");
}

// ------------------------------------------- a space's drawing base material

/// What `Def17.space.drawbase.material` holds in `file`, and the ids of the
/// materials of that name.
fn space_material(file: &[u8], name: &str) -> (Vec<u32>, u32) {
    let all = leaves(file).expect("leaves");
    let held = all
        .iter()
        .filter(|l| l.path == "Def17.space.drawbase.material")
        .flat_map(|l| match &l.value {
            LeafValue::Ids(v) => v.clone(),
            other => panic!("{other:?}"),
        })
        .filter(|&v| v != 0)
        .collect();
    let id = all
        .iter()
        .find(|l| {
            l.path == "Material17.name"
                && matches!(&l.value, LeafValue::Str(s) if s.as_str() == name)
        })
        .and_then(|l| l.owner)
        .unwrap_or_else(|| panic!("no material {name}"));
    (held, id)
}

/// A release 2017 file whose one definition's space names the material
/// `kept`, which follows the material `other`. The pointer is patched in:
/// no API sets it.
fn painted_space() -> Vec<u8> {
    let base = made("2017/box-component.skp", |m| {
        for name in ["other", "kept"] {
            m.add_material(name, skpwright::Color::new(1, 2, 3, 255))
                .unwrap();
        }
    });
    let row = "constant Space.drawbase";
    // The second occurrence is the definition's; the byte that changes with
    // `casts_shadows` follows the two-byte pointer and `hidden`.
    let flagged = patch_constant(&base, row, 1, &[0, 0, 1, 0, 0, 0]).expect("patched");
    let at: Vec<usize> = (0..base.len()).filter(|&i| base[i] != flagged[i]).collect();
    assert_eq!(at.len(), 1, "the premise: one byte");
    let pointer = at[0] - 3;
    assert_eq!(base[pointer..pointer + 2], [0, 0], "the premise: null");
    let found = (1..2000u16).find_map(|slot| {
        let mut file = base.clone();
        file[pointer..pointer + 2].copy_from_slice(&slot.to_le_bytes());
        leaves(&file).ok()?;
        Model::parse(&file).ok()?;
        let (held, kept) = space_material(&file, "kept");
        (held == [kept]).then_some(file)
    });
    found.expect("a slot of the material")
}

#[track_caller]
fn space_written(file: &[u8], edit: impl FnOnce(&mut Model), kept: bool) {
    let mut m = Model::parse(file).expect("reads");
    edit(&mut m);
    let (out, notes) = write(&m, Release::R2017);
    let (held, id) = space_material(&out, "kept");
    if kept {
        assert_eq!(held, [id], "{notes:?}");
    } else {
        assert_eq!(held, Vec::<u32>::new(), "{notes:?}");
        assert!(!notes.is_empty(), "a note");
    }
}

fn material_named(m: &Model, name: &str) -> skpwright::MaterialId {
    m.materials()
        .find(|&id| m.material(id).unwrap().name() == name)
        .expect("a material")
}

#[test]
fn a_space_material_is_kept() {
    let file = painted_space();
    let m = Model::parse(&file).unwrap();
    assert_eq!(lost(&m), Vec::<String>::new(), "carried");
    assert!(!m.read_in_part());
    space_written(&file, |_| {}, true);
}

#[test]
fn a_space_material_follows_its_material() {
    let file = painted_space();
    space_written(
        &file,
        |m| {
            let id = material_named(m, "kept");
            m.material_mut(id).unwrap().set_opacity(0.375).unwrap();
        },
        true,
    );
    space_written(
        &file,
        |m| {
            let id = material_named(m, "other");
            m.remove_material(id).unwrap();
        },
        true,
    );
}

#[test]
fn a_space_material_is_dropped_with_a_note_after_an_edit() {
    let file = painted_space();
    let read = Model::parse(&file).unwrap();
    assert_eq!(lost(&read), Vec::<String>::new(), "carried");
    space_written(&file, |m| change(m, Owner::Definition), false);
    let mut m = Model::parse(&file).unwrap();
    m.remove_material(material_named(&m, "kept")).unwrap();
    let (out, notes) = write(&m, Release::R2017);
    let all = leaves(&out).expect("leaves");
    let set = all
        .iter()
        .any(|l| l.path == "Def17.space.drawbase.material" && l.value != LeafValue::Ids(vec![0]));
    assert!(!set, "the material is gone");
    assert!(!notes.is_empty(), "a note");
}

//! `Model::read_lost_content` and the persistent ids a scene stores.
//!
//! The answer is about what the model draws: entities, definitions and
//! placements, and the materials, layers and texture placement they use.
//! Document settings, styles, scenes and environments do not count.
//!
//! The diagnostics of one class each are given to the public reader through a
//! JSON document, which carries what a read reported.

use std::path::Path;

use serde_json::{json, Value};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::ArchiveDocument;
use skpwright::{Diagnostic, Entities, EntityId, Model, Release, Transform, WriteOptions};

fn corpus(rel: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn load(doc: &Value) -> Model {
    let text = doc.to_string();
    Model::from_json(&text)
        .unwrap_or_else(|e| panic!("{e}: {text:.300}"))
        .model
}

fn from_source(source: Value) -> Model {
    load(&json!({"skpwright": {"schema": 1}, "source": source}))
}

fn with_diagnostic(diagnostic: Value) -> Model {
    let m = from_source(json!({ "diagnostics": [diagnostic] }));
    assert_eq!(m.diagnostics().len(), 1);
    m
}

/// The classes of `classes` for which the answer is not `lost`.
fn wrong(classes: &[&str], lost: bool) -> Vec<String> {
    classes
        .iter()
        .filter(|class| {
            let skipped = json!({"type": "skipped", "class": class, "at": 0, "bytes": 1});
            with_diagnostic(skipped).read_lost_content() != lost
        })
        .map(|class| class.to_string())
        .collect()
}

/// The last one is a class the table does not name, as the byte scan may
/// give one.
#[test]
fn a_skipped_class_that_stands_for_geometry_or_structure() {
    let classes = [
        "geometry with no owner, placed by the reader",
        "face",
        "edge",
        "entity container",
        "damaged entity container",
        "damaged definition",
        "damaged top-level records",
        "root entity container",
        "root entity container missing",
        "damaged pool 0x01f6",
        "damaged pool 0x01f9",
        "damaged pool 0x1771",
        "unknown entity container record 0x1234",
        "unknown procedure result record 0x1234",
        "unknown snap list record 0x1234",
        "unknown 0x01f4 child record 0x1234",
        "unknown 0x1388 child record 0x1234",
        "unknown 0x1395 child record 0x1234",
        "unknown 0x139a child record 0x1234",
        // Parents that drawn content shares with settings, or whose content
        // is not decoded.
        "unknown 0x01f5 child record 0x1234",
        "unknown 0x0213 child record 0x1234",
        "unknown 0x05dc child record 0x1234",
        "unknown 0x07d0 child record 0x1234",
        "unknown 0x1b58 child record 0x1234",
        "unknown 0x36b3 child record 0x1234",
        "unknown 0x5014 child record 0x1234",
        "procedure",
        "procedure result definition",
        "procedure result without a procedure",
        "definition behavior",
        "CSomethingElse",
    ];
    assert_eq!(wrong(&classes, true), Vec::<String>::new());
}

#[test]
fn a_skipped_class_that_stands_for_a_material() {
    let classes = [
        "material",
        "material beyond the 65,535 slots a face can name",
        "material hatch reference",
        "material record dictionary x, named as one of its document block",
        "material.xml bytes that are not UTF-8",
        "material.xml attribute value of type 99",
        "material.xml element x",
        "material.xml x",
        "materials/Wood/material.xml",
        "materials/Wood/texture.png",
        // A texture slot can name an image so, and this is the class of one
        // that is missing.
        "materials/Wood/thumbnail.png",
        "materials/Wood/thumbnail.jpg",
        "unknown archive entry materials/Wood/extra.bin",
        "damaged pool 0x01f7",
        "damaged pool 0x30d4",
        "damaged pool 0x30d5",
        "constant material@type holds another value",
        "constant Material17.solid_b holds another value",
        "constant Texture17.b holds another value",
        "constant 0x32c8/0x32cb holds another value",
        "constant 0x3c8f/0x32c8/0x32cd holds another value",
        "fonts section",
    ];
    assert_eq!(wrong(&classes, true), Vec::<String>::new());
}

#[test]
fn a_skipped_class_that_stands_for_a_layer() {
    let classes = [
        "layer",
        "layer beyond the 65,535 slots an entity can name",
        "damaged pool 0x01f8",
        "damaged pool 0x3a98",
        "damaged pool 0x3a99",
        "constant layer material@type holds another value",
        "constant layer material@hasTexture holds another value",
        "constant Layer17.kind holds another value",
    ];
    assert_eq!(wrong(&classes, true), Vec::<String>::new());
}

#[test]
fn a_skipped_class_that_stands_for_a_texture_placement() {
    let classes = ["face texture", "edge texture", "undecoded placement"];
    assert_eq!(wrong(&classes, true), Vec::<String>::new());
}

/// A preview's path is a class as the file spells it, and an entry that
/// matches no known pattern holds nobody knows what.
#[test]
fn a_skipped_class_that_may_stand_for_anything() {
    let classes = [
        "unreadable archive entry x/y.bin: damaged",
        "",
        "preview/thumb",
        "thumb.png",
        "thumb.jpg",
        "thumb.jpeg",
        "thumb.hdr",
    ];
    assert_eq!(wrong(&classes, true), Vec::<String>::new());
}

#[test]
fn a_skipped_class_that_stands_for_something_else() {
    let classes = [
        "document camera",
        "display settings",
        "shadow settings",
        "styles",
        "style settings",
        "scenes",
        "scene hidden entities",
        "scene hidden layers",
        "scene active section planes",
        "scene style",
        "scene shadow settings",
        "camera section",
        "rendering section",
        "styles section",
        "attributes section",
        "environments/Sky/environment.xml",
        "environments/Sky/sky.hdr",
        "hatchpatterns/Brick/hatchpattern.xml",
        "environment.xml x",
        "dictionary flag record longer than four bytes",
        "layer folders",
        "layer folder member",
        "layer folder member list",
        "layer folder root",
        "layer folders nested too deep",
        "page layer folder",
        "layer line style",
        "page environment",
        "hatch pattern",
        "environment",
        "current environment",
        "crs",
        "rendering hatch",
        "instance hatch reference",
        "procedure kind",
        "arc angle holds another value",
        "constant Camera17.one holds another value",
        "constant LineStyle17.scales holds another value",
        "unknown 0x7158 child record 0x2135",
        "unknown meta.dat record 0x1234",
        "unknown hatch list record 0x1234",
        "unknown layer folders record 0x1234",
        "unknown environments record 0x1234",
        "unknown crs section record 0x1234",
        "unknown rendering hatch record 0x1234",
        "damaged pool 0x0210",
        "damaged pool 0x0211",
        "damaged pool 0x3a9b",
        "unknown archive entry x/y.bin",
        "material preview",
        // Nothing in the file names the entry, so nothing paints with it.
        "unknown archive entry materials/Wood/thumbnail.png",
        "unknown archive entry materials/Wood/thumbnail.jpg",
    ];
    assert_eq!(wrong(&classes, false), Vec::<String>::new());
}

#[test]
fn a_resync_a_truncation_and_a_fallback_lose_content() {
    let diagnostics = [
        json!({"type": "resync", "at": 1, "resumed_at": 2, "class": "CFace"}),
        json!({"type": "truncated", "at": 1}),
        json!({"type": "continuous_fallback", "stage": "walk", "at": 1, "detail": "x"}),
    ];
    for d in diagnostics {
        assert!(with_diagnostic(d.clone()).read_lost_content(), "{d}");
    }
}

#[test]
fn the_diagnostics_that_may_stand_for_lost_content() {
    let diagnostics = [
        json!({"type": "newer_revision", "revision": 19, "read_as": 18, "unknown_records": 0}),
        json!({"type": "newer_revision", "revision": 19, "read_as": 18, "unknown_records": 3}),
        json!({"type": "unresolved_shared_texture", "count": 1}),
        json!({"type": "material_link_fallback", "declared": 2, "extracted": 1}),
        // Placements of the second definition draw the first.
        json!({"type": "unusual_value", "class": "definition id used twice", "at": 1, "count": 1}),
    ];
    let wrong: Vec<String> = diagnostics
        .iter()
        .filter(|d| !with_diagnostic((*d).clone()).read_lost_content())
        .map(Value::to_string)
        .collect();
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn the_other_diagnostics_lose_none() {
    let diagnostics = [
        json!({"type": "unread_value", "at": 1, "bytes": 2}),
        json!({"type": "heuristic_framing", "at": 1}),
        json!({"type": "run_filtered", "start": 1, "reason": {"type": "degenerate"}}),
        json!({"type": "revision_mismatch", "meta": 18, "header": 17}),
        json!({"type": "whole_file"}),
        json!({"type": "unusual_value", "class": "another", "at": 1, "count": 1}),
    ];
    for d in diagnostics {
        assert!(!with_diagnostic(d.clone()).read_lost_content(), "{d}");
    }
}

#[test]
fn a_model_that_is_cut_short_lost_content() {
    let m = from_source(json!({"is_cut_short": true}));
    assert!(m.is_cut_short());
    assert!(m.read_lost_content());

    let d = corpus("2017/house-plus.skp");
    let m = Model::parse(&d[..d.len() / 2]).unwrap();
    assert!(m.is_cut_short());
    assert!(m.read_lost_content());
}

#[test]
fn a_model_built_in_code_or_read_whole_lost_none() {
    assert!(!Model::new().read_lost_content());
    assert!(!load(&json!({"skpwright": {"schema": 1}})).read_lost_content());
    for rel in ["2017/house.skp", "2026/house.skp"] {
        let m = Model::parse(&corpus(rel)).unwrap();
        assert!(!m.read_lost_content(), "{rel}");
    }
}

/// A box the byte scan reads, whose run the reader places.
#[test]
fn a_damaged_file_that_the_byte_scan_reads_lost_content() {
    let mut d = corpus("2017/box.skp");
    d[25_570..25_634].fill(0);
    let m = Model::parse(&d).unwrap();
    assert!(m.read_lost_content());
    let reloaded = Model::from_json(&m.to_json()).unwrap().model;
    assert!(reloaded.read_lost_content());
}

/// The one element of `geometry` that holds `key`, its first item.
fn first_of<'a>(doc: &'a mut Value, key: &str) -> &'a mut Value {
    let runs = doc["geometry"].as_array_mut().unwrap();
    let run = runs.iter_mut().find(|r| !r[key][0].is_null()).unwrap();
    &mut run[key][0]
}

/// A group and a guide point hold the id the scene hides.
#[test]
fn a_hidden_id_that_two_entities_hold_is_given_as_stored() {
    let mut built = Model::new();
    let (_, group) = built
        .add_group(Entities::Root, "g", Transform::translation([0.0; 3]))
        .unwrap();
    built
        .add_guide_point(Entities::Root, [1.0, 2.0, 3.0])
        .unwrap();
    let scene = built.add_scene("s").unwrap();
    built
        .scene_mut(scene)
        .unwrap()
        .set_hidden_entities(Some(&[EntityId::Instance(group)]))
        .unwrap();
    let pid = built.instance(group).unwrap().persistent_id();

    let mut doc: Value = serde_json::from_str(&built.to_json()).unwrap();
    first_of(&mut doc, "guide_points")["persistent_id"] = json!(pid);
    // A reference that names no element is written as its stored number.
    let raw = |n: u32| json!({ "raw": n });
    let held = doc["scenes"][0]["hidden_entities"][0].clone();
    doc["scenes"][0]["hidden_entities"] = json!([raw(999_999), held]);
    doc["scenes"][0]["active_section_planes"] = json!([raw(888_888), raw(777_777)]);
    let m = load(&doc);

    let guide = m.guide_points(Entities::Root).next().unwrap();
    assert_eq!(m.guide_point(guide).unwrap().persistent_id(), pid);
    let scene = m.scenes().next().unwrap();
    let scene = m.scene(scene).unwrap();
    assert_eq!(scene.hidden_entity_persistent_ids(), [999_999, pid]);
    assert_eq!(scene.hidden_entities().len(), 1);
    assert_eq!(
        scene.active_section_plane_persistent_ids(),
        [888_888, 777_777]
    );
    assert!(scene.active_section_planes().is_empty());
}

#[test]
fn a_scene_that_stores_no_id_gives_none() {
    let mut m = Model::new();
    let id = m.add_scene("s").unwrap();
    let scene = m.scene(id).unwrap();
    assert!(scene.hidden_entity_persistent_ids().is_empty());
    assert!(scene.active_section_plane_persistent_ids().is_empty());
}

/// In both containers the getters give what the reader holds.
#[test]
fn the_ids_of_a_read_file_are_those_stored() {
    let mut stored = 0;
    for dir in ["2017", "2026", "2027"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus")
            .join(dir);
        for entry in std::fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "skp") {
                continue;
            }
            let d = std::fs::read(&path).unwrap();
            let raw = RawModel::parse(&d).unwrap();
            let m = Model::parse(&d).unwrap();
            assert_eq!(m.scenes().count(), raw.scenes.len());
            for (id, held) in m.scenes().zip(&raw.scenes) {
                let scene = m.scene(id).unwrap();
                let at = path.display();
                assert_eq!(
                    scene.hidden_entity_persistent_ids(),
                    held.hidden_entities,
                    "{at}"
                );
                assert_eq!(
                    scene.active_section_plane_persistent_ids(),
                    held.active_section_planes,
                    "{at}"
                );
                stored += held.hidden_entities.len() + held.active_section_planes.len();
            }
        }
    }
    assert!(stored > 0, "no file stores an id");
}

/// Where the first record `tag` inside a record `parent` starts in `b`, a run
/// of `tag | u32 length | payload` records at `base`.
fn child_record(b: &[u8], base: usize, within: u16, parent: u16, tag: u16) -> Option<usize> {
    let mut records = Vec::new();
    let mut at = 0;
    while at < b.len() {
        let head = b.get(at..at + 6)?;
        let len = u32::from_le_bytes(head[2..].try_into().unwrap()) as usize;
        let payload = b.get(at + 6..(at + 6).checked_add(len)?)?;
        records.push((u16::from_le_bytes([head[0], head[1]]), at, payload));
        at += 6 + len;
    }
    records.into_iter().find_map(|(t, at, payload)| {
        if t == tag && within == parent {
            Some(base + at)
        } else {
            child_record(payload, base + at + 6, t, parent, tag)
        }
    })
}

/// `file` with `change` made to the header of the first record `tag` inside a
/// record `parent` of its `model.dat`.
fn damaged(file: &[u8], parent: u16, tag: u16, change: impl FnOnce(&mut [u8])) -> Vec<u8> {
    let mut doc = ArchiveDocument::open(file).unwrap();
    let mut dat = doc.entry("model.dat").unwrap().to_vec();
    let at = child_record(&dat, 0, 0, parent, tag)
        .unwrap_or_else(|| panic!("no {tag:#06x} in {parent:#06x}"));
    change(&mut dat[at..at + 6]);
    doc.set_entry("model.dat", dat);
    doc.write().unwrap()
}

/// `file` with `meta/meta.dat`'s `0x74` set to `revision`.
fn at_revision(file: &[u8], revision: u16) -> Vec<u8> {
    let mut doc = ArchiveDocument::open(file).unwrap();
    let mut meta = doc.entry("meta/meta.dat").unwrap().to_vec();
    let at = meta
        .windows(6)
        .position(|w| w == [0x74, 0, 2, 0, 0, 0])
        .expect("0x74")
        + 6;
    meta[at..at + 2].copy_from_slice(&revision.to_le_bytes());
    doc.set_entry("meta/meta.dat", meta);
    doc.write().unwrap()
}

/// The definition list's length is one too many, so no definition is read.
#[test]
fn a_damaged_definition_list_is_reported_as_lost_content() {
    let file = corpus("2026/house.skp");
    let whole = Model::parse(&file).unwrap();
    let file = damaged(&file, 0x1770, 0x1771, |head| {
        let len = u32::from_le_bytes(head[2..].try_into().unwrap());
        head[2..].copy_from_slice(&(len + 1).to_le_bytes());
    });
    let m = Model::parse(&file).unwrap();
    assert!(m.definition_count() < whole.definition_count());
    let listed = m
        .diagnostics()
        .iter()
        .any(|d| matches!(d, Diagnostic::Skipped { class, .. } if class == "damaged pool 0x1770"));
    assert!(listed, "{:?}", m.diagnostics());
    assert!(m.read_lost_content());
}

/// The one item of the pool `pool` of `rel` given a tag no reader knows is
/// reported as an unknown item of the other entity pools is, and at a newer
/// revision is counted.
fn an_unknown_item_is_reported(rel: &str, pool: u16, held: impl Fn(&RawModel) -> usize) {
    let file = corpus(rel);
    assert_eq!(held(&RawModel::parse(&file).unwrap()), 1, "{rel}");
    let file = damaged(&file, pool, item_tag(pool), |head| {
        head[..2].copy_from_slice(&0x7fffu16.to_le_bytes());
    });
    assert_eq!(held(&RawModel::parse(&file).unwrap()), 0, "{rel}");

    let m = Model::parse(&file).unwrap();
    let skipped: Vec<&str> = m
        .diagnostics()
        .iter()
        .filter_map(|d| match d {
            Diagnostic::Skipped { class, .. } => Some(class.as_str()),
            _ => None,
        })
        .filter(|class| class.starts_with("unknown ") && class.ends_with(" record 0x7fff"))
        .collect();
    assert_eq!(skipped.len(), 1, "{rel}: {:?}", m.diagnostics());
    assert!(m.read_lost_content(), "{rel}");

    let m = Model::parse(&at_revision(&file, 19)).unwrap();
    let counted = m.diagnostics().iter().find_map(|d| match d {
        Diagnostic::NewerRevision {
            unknown_records, ..
        } => Some(*unknown_records),
        _ => None,
    });
    assert_eq!(counted, Some(1), "{rel}: {:?}", m.diagnostics());
}

/// The tag of the items of an entity pool.
fn item_tag(pool: u16) -> u16 {
    match pool {
        0x1395 => 0x4844,
        0x139A => 0x5DC0,
        _ => unreachable!(),
    }
}

#[test]
fn an_unknown_item_of_the_polyline_pool_is_reported() {
    an_unknown_item_is_reported("2026/polyline3d.skp", 0x1395, |m| {
        m.geometry.iter().map(|g| g.polylines.len()).sum()
    });
}

#[test]
fn an_unknown_item_of_the_radial_dimension_pool_is_reported() {
    an_unknown_item_is_reported("2026/dimension-radial.skp", 0x139A, |m| {
        m.radial_dimensions.len()
    });
}

#[test]
fn every_2026_file_reads_with_no_diagnostic() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2026");
    let (mut read, mut wrong) = (0, Vec::new());
    for entry in std::fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "skp") {
            continue;
        }
        let m = Model::parse(&std::fs::read(&path).unwrap()).unwrap();
        if !m.diagnostics().is_empty() || m.read_lost_content() {
            wrong.push(format!("{}: {:?}", path.display(), m.diagnostics()));
        }
        read += 1;
    }
    assert!(read > 50, "{read} files");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `records`, a run of `tag | u32 length | payload` records, with `tail`
/// added to the payload of the first record `tag` that holds bytes; `None`
/// when `records` does not tile or holds no such record.
fn appended(records: &[u8], tag: u16, tail: &[u8]) -> Option<Vec<u8>> {
    let mut parts = Vec::new();
    let mut at = 0;
    while at < records.len() {
        let head = records.get(at..at + 6)?;
        let len = u32::from_le_bytes(head[2..].try_into().unwrap()) as usize;
        let payload = records.get(at + 6..(at + 6).checked_add(len)?)?;
        parts.push((u16::from_le_bytes([head[0], head[1]]), payload));
        at += 6 + len;
    }
    let (k, inner) = parts.iter().enumerate().find_map(|(k, &(t, payload))| {
        let inner = if t == tag && !payload.is_empty() {
            Some([payload, tail].concat())
        } else {
            appended(payload, tag, tail)
        };
        inner.map(|inner| (k, inner))
    })?;
    let mut out = Vec::new();
    for (j, &(t, payload)) in parts.iter().enumerate() {
        let payload = if j == k { &inner[..] } else { payload };
        out.extend_from_slice(&t.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(payload);
    }
    Some(out)
}

/// A written 2026 file of a scene that hides a group and has a section
/// plane active.
fn a_scene_with_id_lists() -> Vec<u8> {
    let mut m = Model::new();
    let (_, group) = m
        .add_group(Entities::Root, "g", Transform::translation([0.0; 3]))
        .unwrap();
    let plane = m
        .add_section_plane(Entities::Root, [0.0, 0.0, 1.0, 0.0])
        .unwrap();
    let scene = m.add_scene("s").unwrap();
    let mut scene = m.scene_mut(scene).unwrap();
    scene
        .set_hidden_entities(Some(&[EntityId::Instance(group)]))
        .unwrap();
    scene.set_active_section_planes(Some(&[plane])).unwrap();
    let options = WriteOptions::new().release(Release::R2026).unchecked();
    m.to_bytes(&options).unwrap().bytes
}

/// The scene record `tag` of a written file, cut short by an id declared four
/// bytes wide of which one is given, is reported as `class`; the ids before
/// the cut are kept.
fn a_cut_scene_id_list_is_reported(tag: u16, class: &str, held: fn(&Model) -> Vec<u32>) {
    let file = a_scene_with_id_lists();
    let whole = Model::parse(&file).unwrap();
    assert!(whole.diagnostics().is_empty(), "{:?}", whole.diagnostics());
    let ids = held(&whole);
    assert_eq!(ids.len(), 1, "{class}");

    let mut doc = ArchiveDocument::open(&file).unwrap();
    let dat = doc.entry("model.dat").unwrap();
    let dat = appended(dat, tag, &[4, 1]).unwrap_or_else(|| panic!("no {tag:#06x}"));
    doc.set_entry("model.dat", dat);
    let m = Model::parse(&doc.write().unwrap()).unwrap();
    assert_eq!(held(&m), ids, "{class}");
    let classes: Vec<&str> = m
        .diagnostics()
        .iter()
        .filter_map(|d| match d {
            Diagnostic::Skipped { class, .. } => Some(class.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(classes, [class], "{:?}", m.diagnostics());
    assert!(m.read_in_part());
    assert!(!m.read_lost_content());
}

fn the_scene(m: &Model) -> skpwright::SceneRef<'_> {
    m.scene(m.scenes().next().unwrap()).unwrap()
}

#[test]
fn a_cut_list_of_hidden_entities_is_reported() {
    a_cut_scene_id_list_is_reported(0x714B, "scene hidden entities", |m| {
        the_scene(m).hidden_entity_persistent_ids().to_vec()
    });
}

#[test]
fn a_cut_list_of_active_section_planes_is_reported() {
    a_cut_scene_id_list_is_reported(0x7151, "scene active section planes", |m| {
        the_scene(m).active_section_plane_persistent_ids().to_vec()
    });
}

/// The records that hold what the model does not draw: document settings,
/// styles, scenes, environments, line styles, layer folders, the procedure
/// registry and the previews of definitions.
const SETTINGS_PARENTS: &[u16] = &[
    0x0203, 0x0205, 0x0206, 0x0207, 0x0208, 0x0209, 0x0210, 0x0215, 0x01FE, 0x01FF, 0x1585, 0x2328,
    0x251C, 0x251D, 0x251E, 0x2CEC, 0x2CED, 0x2EE0, 0x2EE6, 0x34BC, 0x3A9B, 0x3E80, 0x4074, 0x4075,
    0x4076, 0x4650, 0x57E4, 0x5FB4, 0x61A8, 0x61A9, 0x61AA, 0x61AC, 0x6590, 0x6784, 0x6978, 0x6979,
    0x697B, 0x6B6C, 0x6D60, 0x6D61, 0x6F54, 0x7148, 0x714A, 0x714D, 0x714E, 0x714F, 0x7158, 0x715B,
    0x733C, 0x7918, 0x7919, 0x7B0C, 0x7B0E, 0x7D82,
];

/// The first committed archive file, the newest releases first, with a
/// record `tag` that holds bytes, an unknown record added to it.
fn with_an_unknown_record_in(tag: u16) -> Option<Vec<u8>> {
    for dir in ["2027", "2026", "2025", "2024", "2023", "2022", "2021"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus")
            .join(dir);
        let mut files: Vec<_> = std::fs::read_dir(path)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "skp"))
            .collect();
        files.sort();
        for file in files {
            let mut doc = ArchiveDocument::open(&std::fs::read(&file).unwrap()).unwrap();
            let dat = doc.entry("model.dat").unwrap();
            if let Some(dat) = appended(dat, tag, &[0xff, 0x7f, 1, 0, 0, 0, 0]) {
                doc.set_entry("model.dat", dat);
                return Some(doc.write().unwrap());
            }
        }
    }
    None
}

/// The read reports the record, and the model draws all it did.
#[test]
fn an_unknown_record_among_the_settings_loses_no_content() {
    let mut wrong = Vec::new();
    for &tag in SETTINGS_PARENTS {
        let Some(file) = with_an_unknown_record_in(tag) else {
            wrong.push(format!("{tag:#06x}: no committed file holds it"));
            continue;
        };
        let m = Model::parse(&file).unwrap();
        let class = format!("unknown {tag:#06x} child record 0x7fff");
        let reported = m
            .diagnostics()
            .iter()
            .any(|d| matches!(d, Diagnostic::Skipped { class: c, .. } if *c == class));
        if !reported || !m.read_in_part() {
            wrong.push(format!("{tag:#06x}: not reported: {:?}", m.diagnostics()));
        } else if m.read_lost_content() {
            wrong.push(format!("{tag:#06x}: counted as lost content"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A web-app save of a painted box whose listed material names a preview, the
/// folder of that material and the preview's entry.
fn a_material_with_a_preview() -> (Vec<u8>, String, String) {
    let file = corpus("pairs/webapp/box-mat-alu.skp");
    let whole = Model::parse(&file).unwrap();
    assert!(whole.diagnostics().is_empty(), "{:?}", whole.diagnostics());
    let doc = ArchiveDocument::open(&file).unwrap();
    let (folder, preview) = doc
        .entry_names()
        .into_iter()
        .filter_map(|name| {
            let folder = name.strip_prefix("materials/")?;
            let folder = folder.strip_suffix("/thumbnail.jpg")?;
            Some((folder.to_string(), name.to_string()))
        })
        .next()
        .expect("a material preview");
    (file, folder, preview)
}

/// `file` with the entry `name` added, read: the one thing it reports is that
/// nothing names the entry.
fn with_an_unnamed_entry(file: &[u8], name: &str) -> Model {
    let mut doc = ArchiveDocument::open(file).unwrap();
    assert!(doc.entry(name).is_none(), "{name}");
    doc.set_entry(name, b"\x89PNG\r\n\x1a\n".to_vec());
    let m = Model::parse(&doc.write().unwrap()).unwrap();
    let classes: Vec<&str> = m
        .diagnostics()
        .iter()
        .filter_map(|d| match d {
            Diagnostic::Skipped { class, .. } => Some(class.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(classes, [format!("unknown archive entry {name}")]);
    assert_eq!(m.diagnostics().len(), 1, "{:?}", m.diagnostics());
    assert!(m.read_in_part());
    m
}

#[test]
fn an_unnamed_preview_image_of_a_material_loses_no_content() {
    let (file, folder, _) = a_material_with_a_preview();
    let m = with_an_unnamed_entry(&file, &format!("materials/{folder}/thumbnail.png"));
    assert!(!m.read_lost_content());
}

/// The material of this file names no preview, so one of the name that
/// SketchUp gives it is unnamed.
#[test]
fn an_unnamed_jpeg_preview_of_a_material_loses_no_content() {
    let file = corpus("2026/box-one-material.skp");
    let m = with_an_unnamed_entry(&file, "materials/_1/thumbnail.jpg");
    assert!(!m.read_lost_content());
}

#[test]
fn another_unnamed_entry_of_a_material_may_be_lost_content() {
    let (file, folder, _) = a_material_with_a_preview();
    let m = with_an_unnamed_entry(&file, &format!("materials/{folder}/extra.bin"));
    assert!(m.read_lost_content());
}

/// The class is the named path, which a texture slot can name too.
#[test]
fn a_missing_preview_that_a_record_names_counts() {
    let (file, _, preview) = a_material_with_a_preview();
    let mut doc = ArchiveDocument::open(&file).unwrap();
    assert!(doc.remove_entry(&preview));
    let m = Model::parse(&doc.write().unwrap()).unwrap();
    assert_eq!(m.diagnostics().len(), 1, "{:?}", m.diagnostics());
    assert!(m.read_in_part());
    assert!(m.read_lost_content(), "{:?}", m.diagnostics());
}

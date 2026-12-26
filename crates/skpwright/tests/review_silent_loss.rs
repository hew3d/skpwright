//! Specifications for defects found in review: values that a write must
//! keep or note, and inputs a read or a ledger walk must get through.

#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::census::leaves;
use skpwright::unstable::raw::{Material, RawModel};
use skpwright::unstable::undecoded::Ledger;
use skpwright::unstable::{ArchiveDocument, Body, Record};
use skpwright::{
    CarriedFamily, CurveArc, Diagnostic, Entities, Model, Note, NoteKind, PbrMaterial, PbrTexture,
    Release, RenderingOptions, SnapData, WriteEnv, WriteOptions,
};

fn write(m: &Model, release: Option<Release>) -> (Vec<u8>, Vec<Note>) {
    let mut options = WriteOptions::new()
        .env(WriteEnv::new(1_700_000_000, 7))
        .unchecked();
    if let Some(release) = release {
        options = options.release(release);
    }
    let w = m.to_bytes(&options).expect("written");
    (w.bytes, w.notes)
}

fn has(notes: &[Note], kind: NoteKind) -> bool {
    notes.iter().any(|n| n.kind() == kind)
}

/// `file` with its record tree changed by `edit`.
fn with_tree(file: &[u8], edit: impl FnOnce(&mut Record)) -> Vec<u8> {
    let mut doc = ArchiveDocument::open(file).expect("an archive file");
    let mut top = doc.tree().expect("the record tree");
    edit(&mut top);
    doc.set_tree(&top);
    doc.write().expect("written")
}

fn tree(file: &[u8]) -> Record {
    let mut doc = ArchiveDocument::open(file).expect("an archive file");
    doc.tree().expect("the record tree")
}

/// Every record of `tag` below `r`, in file order.
fn all_below(r: &Record, tag: u16) -> Vec<&Record> {
    let mut out = Vec::new();
    if let Body::Kids(kids) = &r.body {
        for k in kids {
            if k.tag == tag {
                out.push(k);
            }
            out.extend(all_below(k, tag));
        }
    }
    out
}

fn encode(tag: u16, payload: &[u8]) -> Vec<u8> {
    let mut r = tag.to_le_bytes().to_vec();
    r.extend((payload.len() as u32).to_le_bytes());
    r.extend(payload);
    r
}

/// `depth` records of `tag`, each the only content of the one before.
fn nested(tag: u16, depth: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 * depth);
    for k in 0..depth {
        out.extend(tag.to_le_bytes());
        out.extend((6 * (depth - 1 - k) as u32).to_le_bytes());
    }
    out
}

/// Run `body` on a small stack in a process of its own: an overflow aborts
/// the process, and fails only the test `name`.
fn returns_on_a_small_stack(name: &str, body: impl FnOnce() + Send + 'static) {
    const CHILD: &str = "SKPWRIGHT_REVIEW_CHILD";
    if std::env::var(CHILD).is_ok_and(|v| v == name) {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(body)
            .expect("a thread")
            .join()
            .expect("returns");
        return;
    }
    let out = std::process::Command::new(std::env::current_exe().expect("this test"))
        .args([name, "--exact", "--include-ignored", "--nocapture"])
        .env(CHILD, name)
        .output()
        .expect("the child runs");
    assert!(
        out.status.success(),
        "{}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
}

// ------------------------------------------- F1: scenes' own display values

/// A model with a scene whose display settings differ from the view's.
fn scene_with(view: impl Fn(&mut RenderingOptions), own: impl Fn(&mut RenderingOptions)) -> Model {
    let mut m = Model::new();
    m.add_scene("s").expect("a scene");
    let mut raw = m.as_raw().clone();
    let mut settings = RenderingOptions::sketchup_default();
    view(&mut settings);
    raw.rendering = Some(settings.clone());
    own(&mut settings);
    raw.scenes[0].rendering = Some(settings);
    Model::from_raw(raw)
}

fn noted_for(m: &Model, kind: NoteKind) {
    for release in [Release::R2017, Release::R2020] {
        let (_, notes) = write(m, Some(release));
        assert!(has(&notes, kind), "{release:?}: no {kind:?}: {notes:?}");
    }
}

#[test]
fn a_scene_ambient_occlusion_of_its_own_is_noted_by_a_stream_write() {
    let m = scene_with(
        |r| r.ambient_occlusion = Some(false),
        |r| r.ambient_occlusion = Some(true),
    );
    noted_for(&m, NoteKind::AmbientOcclusionSettings);
}

#[test]
fn a_scene_default_section_fill_style_is_noted_by_a_stream_write() {
    let m = scene_with(
        |r| r.default_section_fill_style = Some(false),
        |r| r.default_section_fill_style = Some(true),
    );
    noted_for(&m, NoteKind::SceneDefaultSectionFillStyle);
}

#[test]
fn a_scene_section_fill_color_is_noted_before_2018() {
    let m = scene_with(
        |r| {
            r.section_fill = Some(true);
            r.section_fill_color = Some([0, 0, 0, 255]);
        },
        |r| r.section_fill_color = Some([255, 0, 0, 255]),
    );
    let (_, notes) = write(&m, Some(Release::R2017));
    assert!(has(&notes, NoteKind::SceneSectionFill), "{notes:?}");
}

// ------------------------------- scenes' values equal to the default (R20.1)

/// No note of `kind` for a scene that holds `own` where the view holds
/// nothing, at any of `releases`.
fn not_noted(own: impl Fn(&mut RenderingOptions), kind: NoteKind, releases: &[Release]) {
    let m = scene_with(
        |r| {
            r.ambient_occlusion = None;
            r.ambient_occlusion_distance = None;
            r.ambient_occlusion_intensity = None;
            r.ambient_occlusion_color_enabled = None;
            r.ambient_occlusion_color = None;
            r.ambient_occlusion_multiplier = None;
            r.section_fill_color = None;
        },
        own,
    );
    for &release in releases {
        let (_, notes) = write(&m, Some(release));
        assert!(!has(&notes, kind), "{release:?}: {notes:?}");
    }
}

#[test]
fn a_scene_ambient_occlusion_equal_to_the_default_gets_no_note() {
    let kind = NoteKind::AmbientOcclusionSettings;
    let releases = [Release::R2017, Release::R2020];
    not_noted(|r| r.ambient_occlusion = Some(false), kind, &releases);
    // Every value a style without the items is given.
    not_noted(
        |r| {
            r.ambient_occlusion = Some(false);
            r.ambient_occlusion_distance = Some(10.0);
            r.ambient_occlusion_intensity = Some(0.0);
            r.ambient_occlusion_color_enabled = Some(false);
            r.ambient_occlusion_color = Some([0, 0, 0, 255]);
            r.ambient_occlusion_multiplier = Some(1.0);
        },
        kind,
        &releases,
    );
}

#[test]
fn a_scene_ambient_occlusion_off_the_default_is_noted_where_the_view_holds_none() {
    let owns: [fn(&mut RenderingOptions); 2] = [
        |r| r.ambient_occlusion = Some(true),
        |r| r.ambient_occlusion_distance = Some(5.0),
    ];
    for own in owns {
        let m = scene_with(
            |r| {
                r.ambient_occlusion = None;
                r.ambient_occlusion_distance = None;
            },
            own,
        );
        noted_for(&m, NoteKind::AmbientOcclusionSettings);
    }
}

#[test]
fn a_scene_section_fill_color_equal_to_the_default_gets_no_note() {
    not_noted(
        |r| r.section_fill_color = Some([0, 0, 0, 255]),
        NoteKind::SceneSectionFill,
        &[Release::R2017],
    );
}

#[test]
fn a_scene_section_fill_color_off_the_default_is_noted_where_the_view_holds_none() {
    let m = scene_with(
        |r| r.section_fill_color = None,
        |r| r.section_fill_color = Some([255, 0, 0, 255]),
    );
    let (_, notes) = write(&m, Some(Release::R2017));
    assert!(has(&notes, NoteKind::SceneSectionFill), "{notes:?}");
}

// ----------------------------------------------- F4, F11: nesting in walks

#[test]
fn the_census_walks_deeply_nested_matched_photos() {
    returns_on_a_small_stack("the_census_walks_deeply_nested_matched_photos", || {
        let file = with_tree(&corpus_bytes("2026/box.skp"), |top| {
            let inner = nested(0x0201, 10_000);
            top.children_mut()
                .expect("a container")
                .push(Record::leaf(0x0201, inner));
        });
        // An error is an answer too; the walk only has to return.
        let _ = leaves(&file);
    });
}

#[test]
fn the_ledger_walks_deeply_nested_meta_records() {
    returns_on_a_small_stack("the_ledger_walks_deeply_nested_meta_records", || {
        let mut doc = ArchiveDocument::open(&corpus_bytes("2026/box.skp")).expect("opens");
        let meta = doc.entry("meta/meta.dat").expect("meta.dat").to_vec();
        let mut body = meta[6..].to_vec();
        body.extend(nested(0x0064, 100_000));
        doc.set_entry("meta/meta.dat", encode(0x0064, &body));
        let file = doc.write().expect("written");
        Model::parse(&file).expect("the reader takes it");
        let _ = Ledger::default().add("nested", &file);
    });
}

// ------------------------------------------------------ F5: line colours

const LINE_STYLE: u16 = 0x4076;
const LINE_COLOUR: u16 = 0x407B;

/// The colours of the line styles of `file`, in list order.
fn line_colours(file: &[u8]) -> Vec<Option<Vec<u8>>> {
    all_below(&tree(file), LINE_STYLE)
        .into_iter()
        .map(|s| {
            s.get(LINE_COLOUR)
                .and_then(Record::bytes)
                .map(<[u8]>::to_vec)
        })
        .collect()
}

#[test]
fn a_line_color_after_a_style_without_one_is_kept_or_noted() {
    const OWN: [u8; 4] = [1, 2, 3, 255];
    let file = with_tree(&corpus_bytes("2026/box.skp"), |top| {
        let list = top
            .path_mut(&[0x0208, 0x4074, 0x4075])
            .expect("the line styles");
        let styles = list.children_mut().expect("a list");
        styles[2].remove(LINE_COLOUR);
        for k in styles[5].children_mut().expect("a style") {
            if k.tag == LINE_COLOUR {
                *k = Record::leaf(LINE_COLOUR, OWN.to_vec());
            }
        }
    });
    let source = line_colours(&file);
    assert_eq!(source[2], None, "premise");
    assert_eq!(source[5].as_deref(), Some(&OWN[..]), "premise");
    let m = Model::parse(&file).expect("reads");
    let (written, notes) = write(&m, None);
    let noted = has(
        &notes,
        NoteKind::CarriedValueReplaced(CarriedFamily::LineColor),
    ) || has(&notes, NoteKind::ReadInPart);
    let kept = line_colours(&written)[5].as_deref() == Some(&OWN[..]);
    assert!(kept || noted, "{:?} {notes:?}", line_colours(&written));
}

// ------------------------------------------------- F6: newer file records

#[test]
fn records_of_a_newer_revision_are_not_written_at_an_older_one() {
    const UNKNOWN: u16 = 0x7fff;
    let file = with_tree(
        &corpus_bytes("2027/n-style-edge-colour-restored.skp"),
        |top| {
            top.children_mut()
                .expect("a container")
                .push(Record::leaf(UNKNOWN, vec![1, 2, 3, 4]));
        },
    );
    let mut doc = ArchiveDocument::open(&file).expect("opens");
    let mut meta = doc.entry("meta/meta.dat").expect("meta.dat").to_vec();
    let at = meta
        .windows(6)
        .position(|w| w == [0x74, 0, 2, 0, 0, 0])
        .expect("0x74")
        + 6;
    meta[at..at + 2].copy_from_slice(&19u16.to_le_bytes());
    doc.set_entry("meta/meta.dat", meta);
    let file = doc.write().expect("written");

    let m = Model::parse(&file).expect("reads");
    assert!(
        m.diagnostics()
            .iter()
            .any(|d| matches!(d, Diagnostic::NewerRevision { revision: 19, .. })),
        "premise: {:?}",
        m.diagnostics()
    );
    let (written, notes) = write(&m, None);
    let back = RawModel::parse(&written).expect("reads back");
    assert_eq!(back.revision(), Some(18), "premise");
    assert!(
        all_below(&tree(&written), UNKNOWN).is_empty(),
        "the record of revision 19 is in a revision-18 file"
    );
    let kind = NoteKind::CarriedValueReplaced(CarriedFamily::FileLevelRecord);
    let note = notes.iter().find(|n| n.kind() == kind);
    assert_eq!(note.and_then(Note::count), Some(1), "{notes:?}");
}

// ------------------------------------------- F7: renumbering a shared id

const FACE: [u16; 4] = [0x01f6, 0x1388, 0x138b, 0x0dac];

/// How many faces of `file` hold the drawing bit `0x40`, which no field
/// names.
fn faces_with_the_bit(file: &[u8]) -> usize {
    all_below(&tree(file), 0x0dac)
        .into_iter()
        .filter(|f| {
            f.path(&[0x07d0, 0x07d3])
                .and_then(Record::uint)
                .is_some_and(|v| v & 0x40 != 0)
        })
        .count()
}

#[test]
fn a_face_that_keeps_its_id_keeps_its_drawing_bits() {
    let file = with_tree(&corpus_bytes("2026/box.skp"), |top| {
        let flags = top
            .path_mut(&FACE)
            .and_then(|f| f.path_mut(&[0x07d0, 0x07d3]))
            .expect("the flags of a face");
        let mut bytes = flags.bytes().expect("a leaf").to_vec();
        bytes[0] |= 0x40;
        *flags = Record::leaf(0x07d3, bytes);
    });
    assert_eq!(faces_with_the_bit(&file), 1, "premise");
    let mut raw = RawModel::parse(&file).expect("reads");
    // A second face equal to the first, id included.
    let run = raw
        .geometry
        .iter_mut()
        .find(|r| r.mesh.faces.len() == 6)
        .expect("the box");
    let id = tree(&file)
        .path(&FACE)
        .and_then(|f| all_below(f, 0x05de).first().and_then(|r| r.uint()))
        .expect("its id");
    let face = run
        .mesh
        .faces
        .iter()
        .find(|f| u64::from(f.pid) == id)
        .expect("the patched face")
        .clone();
    run.mesh.faces.push(face);
    let mut m = Model::from_raw(raw);
    let (control, _) = write(&m, Some(Release::R2027));
    assert_eq!(faces_with_the_bit(&control), 2, "premise: both share it");

    assert!(m.make_persistent_ids_unique() > 0, "premise");
    let (written, notes) = write(&m, Some(Release::R2027));
    assert_eq!(faces_with_the_bit(&written), 2, "{notes:?}");
}

// --------------------------------- F8, F20: a new arc on a read model

fn arc() -> CurveArc {
    let mut a = CurveArc::default();
    a.x_axis = [10.0, 0.0, 0.0];
    a.y_axis = [0.0, 10.0, 0.0];
    a.radius = 10.0;
    a.end_rad = 1.0;
    a
}

/// The public model of a committed file.
fn read(rel: &str) -> Model {
    Model::parse(&corpus_bytes(rel)).expect("reads")
}

/// Every chain of three root edges of `m`, each in an order as given to
/// `add_curve`: every permutation of the three.
fn chains(m: &Model) -> Vec<[skpwright::EdgeId; 3]> {
    let edges: Vec<_> = m
        .edges(Entities::Root)
        .filter_map(|id| {
            let e = m.edge(id)?;
            e.curve().is_none().then(|| (id, e.ends()))
        })
        .collect();
    let mut out = Vec::new();
    for (i, a) in edges.iter().enumerate() {
        for (j, b) in edges.iter().enumerate() {
            for (k, c) in edges.iter().enumerate() {
                if i == j || j == k || i == k {
                    continue;
                }
                let touch = |x: &[skpwright::VertexId; 2], y: &[skpwright::VertexId; 2]| {
                    x.iter().any(|v| y.contains(v))
                };
                if touch(&a.1, &b.1) && touch(&b.1, &c.1) && !touch(&a.1, &c.1) {
                    out.push([a.0, b.0, c.0]);
                }
            }
        }
    }
    out
}

/// The end points of the members of the one arc of `m`'s root, in the order
/// the model holds them.
fn members(m: &Model) -> Vec<[[f64; 3]; 2]> {
    let curve = m.curves(Entities::Root).last().expect("a curve");
    m.edges(Entities::Root)
        .filter_map(|id| m.edge(id))
        .filter(|e| e.curve() == Some(curve))
        .map(|e| e.ends().map(|v| m.vertex(v).expect("a vertex").point()))
        .collect()
}

#[test]
fn an_arc_added_to_a_stream_model_is_written_in_chain_order() {
    let mut wrong = Vec::new();
    let mut tried = 0;
    for name in ["2017/box.skp", "2017/box-component.skp", "2017/house.skp"] {
        let source = read(name);
        for chain in chains(&source).into_iter().take(400) {
            let mut m = source.clone();
            if m.add_curve(Entities::Root, &chain, Some(arc())).is_err() {
                continue;
            }
            tried += 1;
            let held = members(&m);
            let back = Model::parse(&write(&m, Some(Release::R2017)).0).expect("reads back");
            if members(&back) != held {
                wrong.push((name, chain));
            }
        }
    }
    assert!(tried > 0, "premise");
    assert!(
        wrong.is_empty(),
        "{} of {tried} arcs written out of order, first {:?}",
        wrong.len(),
        wrong.first()
    );
}

const ROOT_LIST: &str = "model.dat/01f4/01f6/1388/138e";
const DEF_LIST: &str = "model.dat/01f4/01f9/1770/1771/157c/1388/138e";

/// The ids of every entity list at `path`.
fn lists(file: &[u8], path: &str) -> Vec<Vec<u32>> {
    use skpwright::unstable::census::LeafValue;
    leaves(file)
        .expect("leaves")
        .into_iter()
        .filter(|l| l.path == path)
        .map(|l| match l.value {
            LeafValue::Ids(v) => v,
            LeafValue::Int(i) => vec![i as u32],
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn an_arc_added_to_an_archive_model_leaves_the_list_slots() {
    let source = read("2026/box.skp");
    let control = lists(&write(&source, Some(Release::R2027)).0, ROOT_LIST);
    assert!(!control.is_empty(), "premise");
    let mut wrong = Vec::new();
    let mut tried = 0;
    for chain in chains(&source).into_iter().take(100) {
        let mut m = source.clone();
        if m.add_curve(Entities::Root, &chain, Some(arc())).is_err() {
            continue;
        }
        tried += 1;
        let mut after = lists(&write(&m, Some(Release::R2027)).0, ROOT_LIST);
        for (list, old) in after.iter_mut().zip(&control) {
            list.retain(|id| old.contains(id));
        }
        if after != control {
            wrong.push((chain, after));
        }
    }
    assert!(tried > 0, "premise");
    assert!(
        wrong.is_empty(),
        "{} of {tried} arcs move list slots, first {:?}\nas read {control:?}",
        wrong.len(),
        wrong.first()
    );
}

// --------------------------------------------- F21: a new snap on a read model

#[test]
fn a_new_model_snap_leaves_a_definitions_list_slots() {
    let mut m = Model::new();
    let d = m
        .add_definition("d", skpwright::DefinitionKind::Component)
        .expect("a definition");
    m.add_edge(Entities::Definition(d), [0.0; 3], [1.0, 0.0, 0.0])
        .expect("an edge");
    for x in [1.0, 2.0] {
        let mut data = SnapData::default();
        data.position = [x, 0.0, 0.0];
        m.add_snap(Some(d), data).expect("a snap");
    }
    // An edge added to the file read goes after the listed entities, so
    // the list read back has one after the snaps.
    let first = write(&m, Some(Release::R2027)).0;
    let mut again = Model::parse(&first).expect("reads");
    let d = again.definitions().next().expect("the definition");
    again
        .add_edge(Entities::Definition(d), [0.0; 3], [0.0, 1.0, 0.0])
        .expect("an edge");
    let second = write(&again, Some(Release::R2027)).0;
    let read = Model::parse(&second).expect("reads");
    let control = lists(&write(&read, Some(Release::R2027)).0, DEF_LIST);
    assert!(control.iter().any(|l| l.len() >= 4), "premise: {control:?}");

    let mut edited = read.clone();
    edited.add_snap(None, SnapData::default()).expect("a snap");
    let after = lists(&write(&edited, Some(Release::R2027)).0, DEF_LIST);
    assert_eq!(after, control);
}

// ------------------------------------------- F9: a slot owner by its folder

#[test]
fn the_material_in_whose_folder_a_slot_lies_is_in_use() {
    let solid = |name: &str| Material::Solid {
        name: name.into(),
        rgba: [1, 2, 3, 255],
        opacity: 1.0,
        colorize_type: 0,
    };
    let slot = |path: &str, png: &[u8]| {
        Some(PbrTexture {
            id: 1,
            path: path.into(),
            file_name: "map.png".into(),
            png: png.to_vec(),
            ..PbrTexture::default()
        })
    };
    let png = corpus_png();
    let mut raw = Model::new().as_raw().clone();
    raw.materials = vec![solid("Wood"), solid("Wood"), solid("Host")];
    let block = |texture| PbrMaterial {
        workflow: 1,
        metallic: texture,
        ..PbrMaterial::default()
    };
    raw.features.material_pbr = vec![
        (1, block(slot("./map.png", &png))),
        (2, block(slot("materials/Wood_1/map.png", &png))),
    ];
    raw.current_material = Some(2);
    let written = write(&Model::from_raw(raw), Some(Release::R2027)).0;

    let mut m = Model::parse(&written).expect("reads");
    let ids: Vec<_> = m.materials().collect();
    assert_eq!(ids.len(), 3, "premise");
    let paths: Vec<String> = m
        .as_raw()
        .features
        .material_pbr
        .iter()
        .filter_map(|(_, p)| p.metallic.as_ref().map(|t| t.path.clone()))
        .collect();
    assert!(
        paths.iter().any(|p| p == "materials/Wood_1/map.png"),
        "premise: {paths:?}"
    );
    assert_eq!(m.remove_unused_materials(), vec![ids[0]]);
}

/// The image of a committed textured material.
fn corpus_png() -> Vec<u8> {
    let file = common::model("2017/png-texture.skp");
    file.materials
        .iter()
        .find_map(|m| match m {
            Material::Textured { image_bytes, .. } => image_bytes.clone(),
            Material::Solid { .. } => None,
        })
        .expect("a textured material")
}

// ----------------------------------------- F10: an entry that does not read

#[test]
fn an_unknown_entry_that_does_not_read_is_reported() {
    const NAME: &str = "plugin/data.bin";
    let source = corpus_bytes("2026/box.skp");
    let mut doc = ArchiveDocument::open(&source).expect("opens");
    doc.set_entry(NAME, (0u8..64).collect());
    let mut file = doc.write().expect("written");
    // The CRC-32 of the entry, in its central-directory record.
    let at = file
        .windows(NAME.len())
        .rposition(|w| w == NAME.as_bytes())
        .expect("the name")
        - 46;
    assert_eq!(file[at..at + 4], [b'P', b'K', 1, 2], "premise");
    file[at + 16] ^= 0xFF;

    let m = Model::parse(&file).expect("the file still reads");
    let control = Model::parse(&source).expect("reads");
    assert!(
        m.diagnostics().len() > control.diagnostics().len(),
        "no diagnostic: {:?}",
        m.diagnostics()
    );
    let (_, notes) = write(&m, Some(Release::R2027));
    assert!(
        has(&notes, NoteKind::ReadInPart)
            || has(
                &notes,
                NoteKind::CarriedValueReplaced(CarriedFamily::ArchiveEntry)
            ),
        "{notes:?}"
    );
}

// ----------------------------------------- F12: a second top-level record

#[test]
fn the_census_and_ledger_take_a_second_top_level_record() {
    let mut doc = ArchiveDocument::open(&corpus_bytes("2026/box.skp")).expect("opens");
    let mut dat = doc.entry("model.dat").expect("model.dat").to_vec();
    dat.extend(encode(0x7fff, &[1, 2, 3, 4]));
    doc.set_entry("model.dat", dat);
    let file = doc.write().expect("written");
    Model::parse(&file).expect("premise: the reader takes it");
    let census = leaves(&file).map(|l| l.len());
    assert!(census.is_ok(), "census: {census:?}");
    let ledger = Ledger::default().add("two", &file);
    assert!(ledger.is_ok(), "ledger: {ledger:?}");
}

//! Values a file states that a rebuild must keep: which loop of a face is
//! the outer one, which definition a text or dimension belongs to, the
//! dictionaries of a layer color's material, the background byte of a
//! watermark record and an empty style description.
//!
//! Every case is made here from corpus files, by writing a model and
//! patching the bytes or the document that no model call can express.

#![cfg(feature = "unstable")]

mod common;
mod written;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, Leaf, LeafValue};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveDocument, ArchiveTarget, Build, Record, StreamDocument};
use skpwright::{
    Anchor, CurveArc, DefinitionKind, DimensionData, Entities, Model, Owner, RadialDimensionData,
    Release, TextData, Transform, WriteEnv, WriteOptions,
};
use written::{doc, env, styles};

const BASE: &str = "2017/blank-template-box.skp";

fn write(m: &Model, release: Release) -> Vec<u8> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0, 0))
        .unchecked();
    m.to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"))
        .bytes
}

fn parse(bytes: &[u8]) -> Model {
    Model::parse(bytes).expect("parse")
}

fn empty_base() -> Model {
    let mut m = parse(&corpus_bytes(BASE));
    m.clear(Entities::Root).unwrap();
    m.remove_unplaced_groups();
    m
}

/// The values of the leaves at `path`, in file order.
fn at_path(bytes: &[u8], path: &str) -> Vec<LeafValue> {
    leaves(bytes)
        .expect("leaves")
        .into_iter()
        .filter(|l| l.path == path)
        .map(|l| l.value)
        .collect()
}

/// `bytes` with the one byte changed to `to` that changes the `nth` leaf at
/// `path` to the integer `to` and no other leaf.
fn patch_byte(bytes: &[u8], path: &str, nth: usize, to: u8) -> Vec<u8> {
    let before: Vec<Leaf> = leaves(bytes).expect("leaves");
    let (index, was) = before
        .iter()
        .enumerate()
        .filter(|(_, l)| l.path == path)
        .nth(nth)
        .map(|(i, l)| match l.value {
            LeafValue::Int(v) => (i, v as u8),
            ref other => panic!("{path}: {other:?}"),
        })
        .unwrap_or_else(|| panic!("no {path} {nth}"));
    if was == to {
        return bytes.to_vec();
    }
    for at in 0..bytes.len() {
        if bytes[at] != was {
            continue;
        }
        let mut out = bytes.to_vec();
        out[at] = to;
        let Ok(after) = leaves(&out) else { continue };
        if after.len() != before.len() {
            continue;
        }
        let changed: Vec<usize> = (0..after.len())
            .filter(|&i| after[i] != before[i])
            .collect();
        if changed == [index] && after[index].value == LeafValue::Int(to as i128) {
            return out;
        }
    }
    panic!("no position of {path} {nth}");
}

// ------------------------------------------------------------- outer loop

type P = [f64; 3];

const fn p(x: f64, y: f64) -> P {
    [x, y, 0.0]
}

const SQUARE: [P; 4] = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)];
const HOLE: [P; 4] = [p(3.0, 3.0), p(3.0, 6.0), p(6.0, 6.0), p(6.0, 3.0)];

/// A square with a hole, stored as such (flag 1 then flag 0), whose hole
/// vertices are then moved apart until the hole encloses more than the
/// square. Returns the file and the sorted vertex indices of the square.
fn hole_larger_than_outer() -> (Vec<u8>, Vec<u32>) {
    let mut m = empty_base();
    m.add_face(Entities::Root, &SQUARE, &[&HOLE]).unwrap();
    let mut raw = RawModel::parse(&write(&m, Release::R2017)).unwrap();
    raw.carried = Default::default();
    let run = raw
        .geometry
        .iter_mut()
        .rev()
        .find(|g| g.def_index.is_none())
        .unwrap();
    let face = run.mesh.faces[0].clone();
    // About the hole's own center, 4.5 in, by 8: 24 in across.
    let center = 4.5 / skpwright::INCHES_PER_METER;
    for &v in &face.holes[0] {
        let v = v as usize;
        for i in 0..2 {
            run.mesh.vertices[v][i] = (run.mesh.vertices[v][i] - center) * 8.0 + center;
            run.mesh.vertices_in[v][i] = run.mesh.vertices[v][i] * skpwright::INCHES_PER_METER;
        }
    }
    let bytes = StreamDocument::from_model(&raw, Release::R2017)
        .unwrap()
        .write();
    assert_eq!(
        at_path(&bytes, "Loop17.c[0]"),
        [LeafValue::Int(1), LeafValue::Int(0)],
        "the source flags"
    );
    let mut outer = face.outer;
    outer.sort_unstable();
    (bytes, outer)
}

/// Whether the face's outer loop is the square: its points span 10 in.
fn outer_span(m: &Model) -> f64 {
    let id = m.faces(Entities::Root).next().expect("the face");
    let face = m.face(id).unwrap();
    let x: Vec<f64> = face.outer().points().map(|p| p[0]).collect();
    x.iter().fold(f64::MIN, |a, &b| a.max(b)) - x.iter().fold(f64::MAX, |a, &b| a.min(b))
}

#[test]
fn the_flagged_loop_is_the_outer_one() {
    let (bytes, square) = hole_larger_than_outer();

    let read = RawModel::parse(&bytes).unwrap();
    let run = read
        .geometry
        .iter()
        .rev()
        .find(|g| g.def_index.is_none())
        .unwrap();
    let mut outer = run.mesh.faces[0].outer.clone();
    outer.sort_unstable();
    assert_eq!(outer, square, "the loop stored as outer");

    let m = parse(&bytes);
    assert!((outer_span(&m) - 10.0).abs() < 1e-6, "{}", outer_span(&m));
    let again = write(&m, Release::R2017);
    for path in ["Loop17.c[0]", "EdgeUse17.dir"] {
        assert_eq!(at_path(&again, path), at_path(&bytes, path), "{path}");
    }
    let archive = parse(&write(&m, Release::R2021));
    assert!((outer_span(&archive) - 10.0).abs() < 1e-6, "2021");

    // With no loop flagged, or both, the larger area is the outer one.
    for (nth, flag) in [(0, 0), (1, 1)] {
        let patched = patch_byte(&bytes, "Loop17.c[0]", nth, flag);
        let span = outer_span(&parse(&patched));
        assert!((span - 24.0).abs() < 1e-6, "flags {flag}{flag}: {span}");
    }
}

// ------------------------------------------- annotations of duplicate ids

#[derive(Debug, Clone, Copy)]
enum Kind {
    Text,
    Linear,
    Radial,
}

/// The persistent ids and definitions of the annotations of one kind.
fn owners(m: &RawModel, kind: Kind) -> Vec<(u32, Option<usize>)> {
    match kind {
        Kind::Text => m.texts.iter().map(|x| (x.pid, x.def_index)).collect(),
        Kind::Linear => m.dimensions.iter().map(|x| (x.pid, x.def_index)).collect(),
        Kind::Radial => m
            .radial_dimensions
            .iter()
            .map(|x| (x.pid, x.def_index))
            .collect(),
    }
}

/// Two placed definitions, each with one annotation of `kind`.
fn two_definitions(kind: Kind) -> Vec<u8> {
    let mut m = empty_base();
    for name in ["First", "Second"] {
        let d = m.add_definition(name, DefinitionKind::Component).unwrap();
        let within = Entities::Definition(d);
        let arc = {
            let mut arc = CurveArc::default();
            arc.normal = [0.0, 0.0, 1.0];
            arc.x_axis = [10.0, 0.0, 0.0];
            arc.y_axis = [0.0, 10.0, 0.0];
            arc.radius = 10.0;
            arc.end_rad = std::f64::consts::PI;
            arc
        };
        let points: Vec<P> = (0..=4)
            .map(|i| {
                let a = std::f64::consts::PI * i as f64 / 4.0;
                p(10.0 * a.cos(), 10.0 * a.sin())
            })
            .collect();
        let edges: Vec<_> = points
            .windows(2)
            .map(|w| m.add_edge(within, w[0], w[1]).unwrap())
            .collect();
        m.add_curve(within, &edges, Some(arc)).unwrap();
        match kind {
            Kind::Text => {
                m.add_text(
                    within,
                    name,
                    Anchor::Point(p(1.0, 1.0)),
                    TextData::default(),
                )
                .unwrap();
            }
            Kind::Linear => {
                let (a, b) = (p(0.0, 0.0), p(5.0, 0.0));
                m.add_dimension(
                    within,
                    Anchor::Point(a),
                    Anchor::Point(b),
                    DimensionData::default(),
                )
                .unwrap();
            }
            Kind::Radial => {
                m.add_radial_dimension(within, edges[1], RadialDimensionData::default())
                    .unwrap();
            }
        }
        m.add_instance(Entities::Root, d, Transform::IDENTITY)
            .unwrap();
    }
    write(&m, Release::R2017)
}

/// A persistent id as an entity body stores it: a mask of the bytes that
/// follow, low first.
fn stored_pid(pid: u32) -> Vec<u8> {
    let mut out = vec![0];
    for (i, b) in pid.to_le_bytes().into_iter().enumerate() {
        if b != 0 {
            out[0] |= 1 << i;
            out.push(b);
        }
    }
    out
}

/// `bytes` with the second annotation's persistent id set to the first's,
/// and the definition each was in.
fn duplicate_ids(bytes: &[u8], kind: Kind) -> (Vec<u8>, Vec<Option<usize>>) {
    let before = owners(&RawModel::parse(bytes).unwrap(), kind);
    assert_eq!(before.len(), 2, "{kind:?}");
    assert_ne!(before[0].1, before[1].1, "{kind:?}: two definitions");
    let (from, to) = (stored_pid(before[1].0), stored_pid(before[0].0));
    assert_eq!(from.len(), to.len(), "{kind:?}: ids of one width");
    for at in 0..bytes.len() - from.len() {
        if bytes[at..at + from.len()] != from[..] {
            continue;
        }
        let mut out = bytes.to_vec();
        out[at..at + to.len()].copy_from_slice(&to);
        let Ok(after) = RawModel::parse(&out) else {
            continue;
        };
        let after = owners(&after, kind);
        if after.len() == 2 && after[0].0 == before[0].0 && after[1].0 == before[0].0 {
            return (out, before.iter().map(|x| x.1).collect());
        }
    }
    panic!("{kind:?}: no position of the id");
}

fn keeps_its_definition(kind: Kind) {
    let (bytes, want) = duplicate_ids(&two_definitions(kind), kind);
    let read = RawModel::parse(&bytes).unwrap();
    let got: Vec<_> = owners(&read, kind).iter().map(|x| x.1).collect();
    assert_eq!(got, want, "{kind:?}: as read");
    let again = write(&parse(&bytes), Release::R2017);
    let got: Vec<_> = owners(&RawModel::parse(&again).unwrap(), kind)
        .iter()
        .map(|x| x.1)
        .collect();
    assert_eq!(got, want, "{kind:?}: rewritten");
}

#[test]
fn a_text_with_a_duplicate_id_keeps_its_definition() {
    keeps_its_definition(Kind::Text);
}

#[test]
fn a_linear_dimension_with_a_duplicate_id_keeps_its_definition() {
    keeps_its_definition(Kind::Linear);
}

#[test]
fn a_radial_dimension_with_a_duplicate_id_keeps_its_definition() {
    keeps_its_definition(Kind::Radial);
}

// ------------------------------------------- a layer material's dictionaries

const LAYER: &str = "Layer_Exterior Walls";

const BLOCK: &str = "<n0:AttributeDictionaries count=\"1\">\n      <n0:AttributeDictionary name=\"probe\" count=\"1\">\n        <n0:Attribute key=\"i\" type=\"4\">-7</n0:Attribute>\n      </n0:AttributeDictionary>\n    </n0:AttributeDictionaries>";

/// The member and XML of each material document, by the material's name.
fn material_documents(bytes: &[u8]) -> Vec<(String, String, String)> {
    let d = doc(bytes);
    d.entry_names()
        .iter()
        .filter(|n| n.ends_with("/material.xml"))
        .map(|n| {
            let xml = String::from_utf8(d.entry(n).unwrap().to_vec()).expect("UTF-8");
            let tag = xml.find("<mat:material ").unwrap();
            let at = tag + xml[tag..].find(" name=\"").unwrap() + " name=\"".len();
            let name = xml[at..at + xml[at..].find('"').unwrap()].to_string();
            (name, n.to_string(), xml)
        })
        .collect()
}

/// The dictionary block of each document that has one, white space aside.
fn blocks(bytes: &[u8]) -> Vec<(String, String)> {
    const CLOSE: &str = "</n0:AttributeDictionaries>";
    material_documents(bytes)
        .into_iter()
        .filter_map(|(name, _, xml)| {
            let at = xml.find("<n0:AttributeDictionaries")?;
            let end = at + xml[at..].find(CLOSE)? + CLOSE.len();
            Some((name, xml[at..end].split_whitespace().collect()))
        })
        .collect()
}

/// A dictionary block in a layer color's material document is carried: a
/// layer color's material is no material of the public model, and the
/// block is not the layer's own dictionaries.
#[test]
fn a_layer_materials_dictionaries_survive_a_rebuild() {
    let source = corpus_bytes("2026/house.skp");
    let (_, member, xml) = material_documents(&source)
        .into_iter()
        .find(|d| d.0 == LAYER)
        .expect("the layer's document");
    let xml = xml
        .replacen(
            "<mat:material ",
            "<mat:material xmlns:n0=\"http://sketchup.google.com/schemas/1.0/types\" ",
            1,
        )
        .replacen(
            "</mat:material>",
            &format!("  {BLOCK}\n  </mat:material>"),
            1,
        );
    let mut d = ArchiveDocument::open(&source).unwrap();
    d.set_entry(&member, xml.into_bytes());
    let file = d.write().unwrap();
    let want = blocks(&file);
    assert!(want.iter().any(|b| b.0 == LAYER), "the patched source");

    let m = parse(&file);
    let on_layers = m
        .as_raw()
        .dictionaries
        .iter()
        .filter(|a| matches!(a.owner, Owner::Layer(_)))
        .flat_map(|a| &a.dictionaries)
        .filter(|d| d.name == "probe")
        .count();
    assert_eq!(on_layers, 0, "not the layer's own dictionaries");

    let own = ArchiveTarget::Build(Build::of_model(m.as_raw()).expect("a row"));
    for (what, target) in [
        ("own row", own),
        ("2021", ArchiveTarget::Release(Release::R2021)),
        ("2027", ArchiveTarget::Release(Release::R2027)),
        ("by content", ArchiveTarget::ByContent),
    ] {
        let written = m.as_raw().to_archive_with(target, env()).unwrap().0;
        assert_eq!(blocks(&written), want, "{what}");
        let (_, _, xml) = material_documents(&written)
            .into_iter()
            .find(|d| d.0 == LAYER)
            .unwrap();
        assert!(xml.contains("xmlns:n0="), "{what}: the prefix is bound");
    }
}

// ----------------------------------------------- a watermark's background byte

#[test]
fn a_watermarks_stored_background_byte_is_kept() {
    let source = corpus_bytes("pairs/make2017/style-wm-pos-9.skp");
    let held = at_path(&source, "Watermark17.background");
    assert!(!held.is_empty(), "a watermark record");
    let listed: Vec<bool> = parse(&source)
        .as_raw()
        .watermarks
        .iter()
        .map(|w| w.background)
        .collect();
    let mut bytes = source;
    for (nth, v) in held.iter().enumerate() {
        let LeafValue::Int(v) = v else {
            panic!("{v:?}")
        };
        bytes = patch_byte(&bytes, "Watermark17.background", nth, u8::from(*v == 0));
    }
    let m = parse(&bytes);
    let got: Vec<bool> = m.as_raw().watermarks.iter().map(|w| w.background).collect();
    assert_eq!(got, listed, "the place in the list decides");
    for release in [Release::R2017, Release::R2018] {
        let again = write(&m, release);
        assert_eq!(
            at_path(&again, "Watermark17.background"),
            at_path(&bytes, "Watermark17.background"),
            "{release:?}"
        );
    }
}

// --------------------------------------------- an empty style description

/// `file` with the `desc` of every style document emptied and the `0x6b6e`
/// of every style record set to `text`.
fn without_description(file: &[u8], text: &str) -> Vec<u8> {
    fn visit(r: &mut Record, text: &str) {
        if r.tag == 0x6B6E {
            *r = Record::string(0x6B6E, text);
        } else if let Some(kids) = r.children_mut() {
            for k in kids {
                visit(k, text);
            }
        }
    }
    let mut d = ArchiveDocument::open(file).unwrap();
    for (folder, xml) in styles(file) {
        let at = xml.find(" desc=\"").unwrap() + 7;
        let end = at + xml[at..].find('"').unwrap();
        let xml = format!("{}{}", &xml[..at], &xml[end..]);
        d.set_entry(&format!("styles/{folder}/style.xml"), xml.into_bytes());
    }
    let mut tree = d.tree().unwrap();
    visit(&mut tree, text);
    d.set_tree(&tree);
    d.write().unwrap()
}

#[test]
fn an_empty_style_description_stays_empty() {
    let file = without_description(&corpus_bytes("2026/box.skp"), "cbt_active.style");
    let m = parse(&file);
    let held: Vec<&str> = m
        .as_raw()
        .styles
        .iter()
        .map(|s| s.description.as_str())
        .collect();
    assert!(!held.is_empty());
    assert_eq!(held, vec![""; held.len()], "as read");
    assert_eq!(m.as_raw().features.current_style, None);
    for release in [Release::R2021, Release::R2026, Release::R2027] {
        let written = m
            .as_raw()
            .to_archive_with(ArchiveTarget::Release(release), env())
            .unwrap()
            .0;
        for (folder, xml) in styles(&written) {
            assert!(xml.contains(" desc=\"\""), "{release:?} {folder}");
        }
    }
}

// ------------------------------------------------------------- the ledger

#[test]
fn the_ledger_lists_the_carried_values() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/UNDECODED.md");
    let ledger = std::fs::read_to_string(path).expect("docs/UNDECODED.md");
    for row in ["layer material dictionaries", "watermark background byte"] {
        assert!(ledger.contains(&format!("\n| {row} |")), "no row `{row}`");
    }
}

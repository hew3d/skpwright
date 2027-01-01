//! What names an entity that holds `u32::MAX` still names it in the written
//! file, where it is written with another id, and the note of the write has
//! the handle the model itself gives the entity.
#![cfg(feature = "unstable")]

mod common;

use skpwright::unstable::raw::RawModel;
use skpwright::unstable::ArchiveDocument;
use skpwright::{
    Anchor, CurveArc, DimensionData, Entities, EntityId, Model, Note, NoteKind, OwnerId,
    RadialDimensionData, Release, Subject, TextData, WriteEnv, WriteOptions,
};

const TOP: u32 = u32::MAX;
const ROOT: Entities = Entities::Root;

fn env() -> WriteEnv {
    WriteEnv::new(1_800_000_000, 5)
}

/// Every release and, as `None`, by content.
fn targets() -> impl Iterator<Item = Option<Release>> {
    Release::ALL.iter().map(|&r| Some(r)).chain([None])
}

fn write(m: &Model, target: Option<Release>) -> (Vec<u8>, Vec<Note>) {
    match target {
        Some(r) => {
            let options = WriteOptions::new().release(r).env(env());
            let written = m.to_bytes(&options).unwrap();
            (written.bytes, written.notes)
        }
        None => {
            let doc = ArchiveDocument::from_model_with(m.as_raw(), env()).unwrap();
            (doc.write().unwrap(), doc.notes().to_vec())
        }
    }
}

/// The box with a circle, hidden entities, an active section plane, a
/// relationship, a text and dimensions, all naming entities of its root.
fn referring() -> (Model, Vec<EntityId>) {
    let mut m = Model::parse(&common::corpus_bytes("2017/box.skp")).unwrap();
    let a = m
        .add_edge(ROOT, [501.0, 0.0, 0.0], [500.0, 1.0, 0.0])
        .unwrap();
    let mut arc = CurveArc::default();
    arc.center = [500.0, 0.0, 0.0];
    arc.normal = [0.0, 0.0, 1.0];
    arc.x_axis = [1.0, 0.0, 0.0];
    arc.y_axis = [0.0, 1.0, 0.0];
    arc.radius = 1.0;
    arc.end_rad = std::f64::consts::FRAC_PI_2;
    m.add_curve(ROOT, &[a], Some(arc)).unwrap();
    let face = m
        .add_face(
            ROOT,
            &[[600.0, 0.0, 0.0], [610.0, 0.0, 0.0], [610.0, 9.0, 0.0]],
            &[],
        )
        .unwrap();
    let plane = m.add_section_plane(ROOT, [0.0, 0.0, 1.0, 0.0]).unwrap();
    m.set_active_section_plane(ROOT, Some(plane)).unwrap();
    let vertex = m.vertices(ROOT).last().unwrap();
    let scene = m.add_scene("refs").unwrap();
    let hidden = [EntityId::Face(face), EntityId::Edge(a)];
    (m.scene_mut(scene).unwrap())
        .set_hidden_entities(Some(&hidden))
        .unwrap();
    m.add_relationship(ROOT, EntityId::Face(face), EntityId::Edge(a))
        .unwrap();
    let on_vertex = Anchor::Vertex {
        entity: EntityId::Vertex(vertex),
        path: Vec::new(),
    };
    let on_edge = Anchor::EdgeMidpoint {
        entity: EntityId::Edge(a),
        path: Vec::new(),
    };
    m.add_text(ROOT, "t", on_edge.clone(), TextData::default())
        .unwrap();
    m.add_dimension(ROOT, on_vertex, on_edge, DimensionData::default())
        .unwrap();
    m.add_radial_dimension(ROOT, a, RadialDimensionData::default())
        .unwrap();
    let named = vec![
        EntityId::Face(face),
        EntityId::Edge(a),
        EntityId::Vertex(vertex),
        EntityId::SectionPlane(plane),
    ];
    (m, named)
}

fn pid(m: &Model, id: EntityId) -> u32 {
    match id {
        EntityId::Face(i) => m.face(i).unwrap().persistent_id(),
        EntityId::Edge(i) => m.edge(i).unwrap().persistent_id(),
        EntityId::Vertex(i) => m.vertex(i).unwrap().persistent_id(),
        EntityId::SectionPlane(i) => m.section_plane(i).unwrap().persistent_id(),
        _ => unreachable!(),
    }
}

/// `m` with the entity `id` holding `u32::MAX`, and everything that named it
/// by its id naming it so.
fn at_top(m: &Model, id: EntityId) -> Model {
    let old = pid(m, id);
    assert_ne!(old, 0);
    let vertex = matches!(id, EntityId::Vertex(_));
    let swap = |x: &mut u32| {
        if *x == old {
            *x = TOP;
        }
    };
    let mut raw = m.as_raw().clone();
    for r in &mut raw.geometry {
        if vertex {
            r.mesh.vertex_pids.iter_mut().for_each(swap);
            continue;
        }
        r.mesh.faces.iter_mut().for_each(|x| swap(&mut x.pid));
        r.mesh.edges.iter_mut().for_each(|x| swap(&mut x.pid));
        r.sections.iter_mut().for_each(|x| swap(&mut x.pid));
        r.active_section.iter_mut().for_each(swap);
        r.relationships.iter_mut().flatten().for_each(swap);
    }
    if !vertex {
        for s in &mut raw.scenes {
            s.hidden_entities.iter_mut().for_each(swap);
            s.active_section_planes.iter_mut().for_each(swap);
        }
        for d in &mut raw.radial_dimensions {
            d.edge.iter_mut().for_each(swap);
        }
    }
    let ends = raw.dimensions.iter_mut();
    let ends = ends.flat_map(|d| [&mut d.start, &mut d.end]);
    for a in raw.texts.iter_mut().map(|t| &mut t.anchor).chain(ends) {
        if (a.kind == 2) == vertex {
            a.entity.iter_mut().for_each(swap);
        }
    }
    Model::from_raw(raw)
}

/// What the references of a read file resolve to.
fn references(bytes: &[u8]) -> String {
    let m = Model::parse(bytes).unwrap();
    let scenes: Vec<_> = (m.scenes())
        .map(|s| {
            let s = m.scene(s).unwrap();
            (s.hidden_entities(), s.active_section_planes())
        })
        .collect();
    let texts: Vec<_> = (m.texts(ROOT))
        .map(|t| m.text(t).unwrap().anchor())
        .collect();
    let dimensions: Vec<_> = (m.dimensions(ROOT))
        .map(|d| {
            let d = m.dimension(d).unwrap();
            (d.start(), d.end())
        })
        .collect();
    let radials: Vec<_> = (m.radial_dimensions(ROOT))
        .map(|d| m.radial_dimension(d).unwrap().edge())
        .collect();
    format!(
        "{scenes:?} {:?} {:?} {texts:?} {dimensions:?} {radials:?}",
        m.active_section_plane(ROOT),
        m.relationships(ROOT),
    )
}

#[test]
fn what_names_the_renumbered_entity_still_resolves() {
    let (m, named) = referring();
    let mut failures = Vec::new();
    for id in named {
        let top = at_top(&m, id);
        for target in targets() {
            let want = references(&write(&m, target).0);
            let (bytes, _) = write(&top, target);
            let got = references(&bytes);
            if got != want {
                failures.push(format!("{id:?}, {target:?}:\n {want}\n {got}"));
            }
            let stored = RawModel::parse(&bytes).unwrap();
            let held = format!("{:?}{:?}", stored.geometry, stored.scenes);
            if held.contains(&TOP.to_string()) {
                failures.push(format!("{id:?}, {target:?}: u32::MAX read back"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The references are there to be compared: the control's latest file holds
/// every one of them.
#[test]
fn the_control_holds_every_reference() {
    let (m, _) = referring();
    let text = references(&write(&m, Some(Release::LATEST)).0);
    for part in ["FaceId", "EdgeId", "VertexId", "SectionPlaneId"] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

/// After a removal the model's handles are not its positions: the note has
/// the model's.
#[test]
fn the_note_names_the_entity_by_the_model_s_handle() {
    let (m, named) = referring();
    let mut m = at_top(&m, named[0]);
    let face = (m.faces(ROOT))
        .find(|&f| m.face(f).unwrap().persistent_id() == TOP)
        .unwrap();
    let first = m.faces(ROOT).next().unwrap();
    assert_ne!(first, face);
    m.remove_face(first).unwrap();
    assert_eq!(m.face(face).unwrap().persistent_id(), TOP);
    let want = Some(Subject::Owner(OwnerId::Face(face)));
    let renumbered = |notes: &[Note]| {
        let mut found = (notes.iter()).filter(|n| n.kind() == NoteKind::RenumberedPersistentId);
        (found.next().map(Note::subject), found.count())
    };
    for release in [Release::R2017, Release::LATEST] {
        let options = WriteOptions::new().release(release).env(env());
        let written = m.to_bytes(&options).unwrap();
        assert_eq!(renumbered(&written.notes), (Some(want), 0), "{release:?}");
        let document = skpwright::Document::from_model(&m, &options).unwrap();
        assert_eq!(
            renumbered(&document.notes()),
            (Some(want), 0),
            "{release:?}"
        );
    }
    let options = WriteOptions::new().release(Release::R2016).env(env());
    assert_eq!(renumbered(&m.to_bytes(&options).unwrap().notes), (None, 0));
}

//! A written anchor names what it named in the model, also where a
//! persistent id is given to more than one entity, and a path is derived
//! only from the annotation's own container.

use skpwright::unstable::raw::RawModel;
use skpwright::{
    Anchor, DefinitionKind, Diagnostic, EdgeId, Entities, EntityId, InstanceId, Model, Release,
    TextData, Transform, WriteEnv, WriteOptions,
};

const RELEASES: [Release; 4] = [
    Release::R2013,
    Release::R2017,
    Release::R2020,
    Release::LATEST,
];

fn write(m: &Model, release: Release) -> RawModel {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    RawModel::parse(&m.to_bytes(&options).unwrap().bytes).unwrap()
}

fn define(m: &mut Model, name: &str) -> Entities {
    Entities::Definition(m.add_definition(name, DefinitionKind::Component).unwrap())
}

fn place(m: &mut Model, within: Entities, what: Entities) -> InstanceId {
    let Entities::Definition(d) = what else {
        panic!("the model is not placed");
    };
    m.add_instance(within, d, Transform::IDENTITY).unwrap()
}

fn edge(m: &mut Model, within: Entities, y: f64) -> EdgeId {
    m.add_edge(within, [0.0, y, 0.0], [10.0, y, 0.0]).unwrap()
}

fn map_of(raw: &RawModel, name: &str) -> Option<usize> {
    let d = raw.definitions.iter().find(|d| d.name == name).unwrap();
    d.map_index
}

/// The place in `raw.geometry` of the run of a definition, `None` the
/// model's.
fn run_of(raw: &RawModel, name: Option<&str>) -> usize {
    let map = name.and_then(|n| map_of(raw, n));
    raw.geometry
        .iter()
        .position(|r| r.def_index == map)
        .unwrap()
}

fn edge_pid(raw: &RawModel, name: &str) -> u32 {
    raw.geometry[run_of(raw, Some(name))].mesh.edges[0].pid
}

/// The persistent id of the one placement in a container.
fn placement_pid(raw: &RawModel, name: Option<&str>) -> u32 {
    raw.geometry[run_of(raw, name)].placed[0].pid
}

/// Give every placement a persistent id to be named by.
fn number_placements(raw: &mut RawModel) {
    let placed = raw.geometry.iter_mut().flat_map(|r| &mut r.placed);
    for (i, p) in placed.enumerate() {
        p.pid = 1000 + i as u32;
    }
}

/// The anchor of the one text of `D`, as the written file reads.
fn anchor_in_d(read: RawModel) -> (Model, Entities, Anchor) {
    let m = Model::from_raw(read);
    let d = m
        .definitions()
        .find(|&d| m.definition(d).unwrap().name() == "D")
        .unwrap();
    let d = Entities::Definition(d);
    let text = m.texts(d).next().unwrap();
    let anchor = m.text(text).unwrap().anchor().clone();
    (m, d, anchor)
}

/// M1. An edge of `D` has the persistent id of an edge of `E`, a component
/// `D` places, which a writer meets first. A text in `D` on its own edge
/// names that edge.
#[test]
fn an_entity_id_used_again_names_the_entity_of_the_annotations_container() {
    let mut m = Model::new();
    let d = define(&mut m, "D");
    let e = define(&mut m, "E");
    edge(&mut m, e, 0.0);
    let own = edge(&mut m, d, 5.0);
    place(&mut m, d, e);
    place(&mut m, Entities::Root, d);
    let anchor = Anchor::EdgeMidpoint {
        entity: EntityId::Edge(own),
        path: vec![],
    };
    m.add_text(d, "own", anchor, TextData::default()).unwrap();

    let mut raw = m.as_raw().clone();
    number_placements(&mut raw);
    let reused = edge_pid(&raw, "E");
    let at = run_of(&raw, Some("D"));
    raw.geometry[at].mesh.edges[0].pid = reused;
    raw.texts[0].anchor.entity = Some(reused);
    let m = Model::from_raw(raw);

    for release in RELEASES {
        let read = write(&m, release);
        let written = &read.texts[0].anchor;
        assert!(written.path.is_empty(), "{release:?}: {written:?}");
        assert_eq!(written.entity, Some(edge_pid(&read, "D")), "{release:?}");
        let (back, d, got) = anchor_in_d(read);
        let Anchor::EdgeMidpoint { entity, .. } = got else {
            panic!("{release:?}: {got:?}");
        };
        let own = back.edges(d).next().unwrap();
        assert_eq!(entity, EntityId::Edge(own), "{release:?}");
    }
}

/// M2. The placement of `E` in `D` has the persistent id of a placement
/// inside `E`, which a writer meets first. A path through `D`'s placement
/// still goes through it.
#[test]
fn a_path_step_used_again_names_the_placement_of_the_annotations_container() {
    let mut m = Model::new();
    let d = define(&mut m, "D");
    let e = define(&mut m, "E");
    let f = define(&mut m, "F");
    let below = edge(&mut m, e, 0.0);
    place(&mut m, e, f);
    let inner = place(&mut m, d, e);
    place(&mut m, Entities::Root, d);
    let anchor = Anchor::EdgeMidpoint {
        entity: EntityId::Edge(below),
        path: vec![inner],
    };
    m.add_text(d, "below", anchor, TextData::default()).unwrap();

    let mut raw = m.as_raw().clone();
    number_placements(&mut raw);
    let step = placement_pid(&raw, Some("D"));
    let at = run_of(&raw, Some("E"));
    raw.geometry[at].placed[0].pid = step;
    raw.texts[0].anchor.path = vec![step];
    let m = Model::from_raw(raw);

    for release in RELEASES {
        let read = write(&m, release);
        let inner = placement_pid(&read, Some("D"));
        assert_eq!(read.texts[0].anchor.path, [inner], "{release:?}");
        let (_, _, got) = anchor_in_d(read);
        assert!(
            matches!(got, Anchor::EdgeMidpoint { .. }),
            "{release:?}: {got:?}"
        );
    }
}

/// A text in `D` on an edge below it, held with no path.
fn pathless_below(m: &mut Model, d: Entities, below: EdgeId, inner: InstanceId) -> RawModel {
    let anchor = Anchor::EdgeMidpoint {
        entity: EntityId::Edge(below),
        path: vec![inner],
    };
    m.add_text(d, "below", anchor, TextData::default()).unwrap();
    let mut raw = m.as_raw().clone();
    number_placements(&mut raw);
    raw.texts[0].anchor.path.clear();
    raw
}

fn check_derived_path(raw: RawModel) {
    let m = Model::from_raw(raw);
    for release in RELEASES {
        let read = write(&m, release);
        let inner = placement_pid(&read, Some("D"));
        assert_eq!(read.texts[0].anchor.path, [inner], "{release:?}");
    }
}

/// L1. `E` is placed by `D` and by `G`, which the model places before `D`
/// and a writer meets before `D`. The path derived for a text in `D` goes
/// through `D`'s placement of `E`.
#[test]
fn a_derived_path_starts_in_the_annotations_container() {
    let mut m = Model::new();
    let g = define(&mut m, "G");
    let d = define(&mut m, "D");
    let e = define(&mut m, "E");
    let below = edge(&mut m, e, 0.0);
    place(&mut m, g, e);
    let inner = place(&mut m, d, e);
    place(&mut m, Entities::Root, g);
    place(&mut m, Entities::Root, d);
    check_derived_path(pathless_below(&mut m, d, below, inner));
}

/// L1. The same for a `D` the model does not place.
#[test]
fn a_derived_path_needs_no_placement_of_the_annotations_container() {
    let mut m = Model::new();
    let d = define(&mut m, "D");
    let e = define(&mut m, "E");
    let below = edge(&mut m, e, 0.0);
    let inner = place(&mut m, d, e);
    check_derived_path(pathless_below(&mut m, d, below, inner));
}

/// L2. A guide of `D` has the persistent id of an edge of `E`, a component
/// `D` places. A text in `D` on the guide has no path.
#[test]
fn an_anchor_on_a_guide_of_its_own_container_has_no_path() {
    let mut m = Model::new();
    let d = define(&mut m, "D");
    let e = define(&mut m, "E");
    edge(&mut m, e, 0.0);
    place(&mut m, d, e);
    place(&mut m, Entities::Root, d);
    m.add_guide(d, [0.0; 3], [1.0, 0.0, 0.0], Default::default())
        .unwrap();
    m.add_text(d, "guide", Anchor::Point([0.0; 3]), TextData::default())
        .unwrap();

    let mut raw = m.as_raw().clone();
    number_placements(&mut raw);
    let reused = edge_pid(&raw, "E");
    raw.guides[0].pid = reused;
    let anchor = &mut raw.texts[0].anchor;
    (anchor.kind, anchor.entity) = (5, Some(reused));
    let m = Model::from_raw(raw);

    for release in RELEASES {
        let read = write(&m, release);
        let written = &read.texts[0].anchor;
        assert!(written.path.is_empty(), "{release:?}: {written:?}");
        assert_eq!(written.entity, Some(read.guides[0].pid), "{release:?}");
    }
}

/// A model whose greatest persistent id is one below `u32::MAX` is written at
/// every release, with no skipped record on the way back, and no two edges or
/// vertices get one id and none gets 0.
#[test]
fn a_greatest_id_just_below_the_last_is_written_at_every_release() {
    let mut m = Model::new();
    edge(&mut m, Entities::Root, 0.0);
    edge(&mut m, Entities::Root, 5.0);
    let mut raw = m.as_raw().clone();
    raw.geometry[0].mesh.edges[0].pid = u32::MAX - 1;
    let m = Model::from_raw(raw);
    for release in RELEASES {
        let options = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(1_700_000_000, 7));
        let written = m
            .to_bytes(&options)
            .unwrap_or_else(|e| panic!("{release:?}: {e}"));
        let read = RawModel::parse(&written.bytes).unwrap();
        let skipped = |d: &Diagnostic| matches!(d, Diagnostic::Skipped { .. });
        assert!(!read.diagnostics.iter().any(skipped), "{release:?}");
        let mesh = &read.geometry[0].mesh;
        let mut pids: Vec<u32> = mesh.vertex_pids.clone();
        pids.extend(mesh.edges.iter().map(|e| e.pid));
        let count = pids.len();
        assert!(!pids.contains(&0), "{release:?}: {pids:?}");
        pids.sort_unstable();
        pids.dedup();
        assert_eq!(pids.len(), count, "{release:?}: {pids:?}");
    }
}

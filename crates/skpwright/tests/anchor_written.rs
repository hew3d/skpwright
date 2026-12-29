//! What a written file holds of an anchor: both of its entities, and a
//! path only where the entity is not in the annotation's own container.

use skpwright::unstable::raw::{Anchor as RawAnchor, RawModel};
use skpwright::{
    Anchor, DefinitionKind, DimensionData, EdgeId, Entities, EntityId, InstanceId, Model, Release,
    TextData, Transform, WriteEnv, WriteOptions,
};

fn write(m: &Model, release: Release) -> RawModel {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    RawModel::parse(&m.to_bytes(&options).unwrap().bytes).unwrap()
}

/// A definition `D` with two edges of its own and two in a component `E`
/// that it places, and `D` placed in the model.
struct Built {
    m: Model,
    d: Entities,
    e: Entities,
    own: [EdgeId; 2],
    below: [EdgeId; 2],
    inner: InstanceId,
    outer: InstanceId,
}

/// Every placement has a persistent id to be named by.
fn built() -> Built {
    let mut m = Model::new();
    let corner = |m: &mut Model, within| {
        m.add_edge(within, [0.0; 3], [10.0, 0.0, 0.0]).unwrap();
        m.add_edge(within, [10.0, 0.0, 0.0], [10.0, 10.0, 0.0])
            .unwrap();
    };
    // `D` before the component it places: a writer then meets the placement
    // of `E` before it writes `E`.
    let d = m.add_definition("D", DefinitionKind::Component).unwrap();
    let e = m.add_definition("E", DefinitionKind::Component).unwrap();
    corner(&mut m, Entities::Definition(e));
    corner(&mut m, Entities::Definition(d));
    m.add_instance(Entities::Definition(d), e, Transform::IDENTITY)
        .unwrap();
    m.add_instance(Entities::Root, d, Transform::IDENTITY)
        .unwrap();

    let mut raw = m.as_raw().clone();
    let placed = raw.geometry.iter_mut().flat_map(|r| &mut r.placed);
    for (i, p) in placed.enumerate() {
        p.pid = 1000 + i as u32;
    }
    let m = Model::from_raw(raw);
    let named = |name: &str| {
        let d = m
            .definitions()
            .find(|&d| m.definition(d).unwrap().name() == name)
            .unwrap();
        Entities::Definition(d)
    };
    let (d, e) = (named("D"), named("E"));
    let edges = |within| -> [EdgeId; 2] {
        let all: Vec<EdgeId> = m.edges(within).collect();
        [all[0], all[1]]
    };
    let (own, below) = (edges(d), edges(e));
    let inner = m.instances(d).next().unwrap();
    let outer = m.instances(Entities::Root).next().unwrap();
    Built {
        m,
        d,
        e,
        own,
        below,
        inner,
        outer,
    }
}

fn meet(edges: [EdgeId; 2], paths: [Vec<InstanceId>; 2]) -> Anchor {
    let [first_path, second_path] = paths;
    Anchor::EdgesMeet {
        first: EntityId::Edge(edges[0]),
        first_path,
        second: EntityId::Edge(edges[1]),
        second_path,
        point: [10.0, 0.0, 0.0],
    }
}

/// The persistent id of the entity at `at` of the run of the definition
/// `name`.
fn edge_pid(m: &RawModel, name: &str, at: usize) -> u32 {
    let map = m
        .definitions
        .iter()
        .find(|d| d.name == name)
        .unwrap()
        .map_index;
    let run = m.geometry.iter().find(|r| r.def_index == map).unwrap();
    run.mesh.edges[at].pid
}

fn placement_pid(m: &RawModel, container: Option<&str>) -> u32 {
    let map = container.map(|name| {
        m.definitions
            .iter()
            .find(|d| d.name == name)
            .unwrap()
            .map_index
            .unwrap()
    });
    let run = m.geometry.iter().find(|r| r.def_index == map).unwrap();
    run.placed[0].pid
}

/// The anchors of the file's one text and one dimension, the dimension's
/// start.
fn anchors(m: &RawModel) -> [&RawAnchor; 2] {
    assert_eq!((m.texts.len(), m.dimensions.len()), (1, 1));
    [&m.texts[0].anchor, &m.dimensions[0].start]
}

/// A text and a dimension in `within`, both anchored at `anchor`.
fn annotate(m: &mut Model, within: Entities, anchor: Anchor) {
    m.add_text(within, "corner", anchor.clone(), TextData::default())
        .unwrap();
    m.add_dimension(
        within,
        anchor,
        Anchor::Point([0.0, 0.0, 5.0]),
        DimensionData::default(),
    )
    .unwrap();
}

const RELEASES: [Release; 4] = [
    Release::R2013,
    Release::R2017,
    Release::R2020,
    Release::LATEST,
];

/// The second entity and its path read back, from a text as from a
/// dimension.
#[test]
fn both_entities_of_a_meeting_of_edges_read_back() {
    let mut b = built();
    let paths = [vec![], vec![b.inner]];
    annotate(&mut b.m, b.d, meet([b.own[0], b.below[1]], paths));
    for release in RELEASES {
        let read = write(&b.m, release);
        let (first, second) = (edge_pid(&read, "D", 0), edge_pid(&read, "E", 1));
        let inner = placement_pid(&read, Some("D"));
        for a in anchors(&read) {
            assert_eq!(a.kind, 9, "{release:?}");
            assert_eq!(a.entity, Some(first), "{release:?}");
            assert_eq!(a.second, Some(second), "{release:?}");
            assert_eq!(a.second_path, [inner], "{release:?}");
        }
        let back = Model::from_raw(read);
        let d = back
            .definitions()
            .find(|&d| back.definition(d).unwrap().name() == "D")
            .unwrap();
        let text = back.texts(Entities::Definition(d)).next().unwrap();
        let got = back.text(text).unwrap().anchor();
        assert!(
            matches!(got, Anchor::EdgesMeet { .. }),
            "{release:?}: {got:?}"
        );
    }
}

/// An anchor on the container's own entities stores no path, in either
/// container.
#[test]
fn an_anchor_on_its_own_container_is_written_with_no_path() {
    for of_e in [false, true] {
        let mut b = built();
        let (within, edges) = if of_e { (b.e, b.below) } else { (b.d, b.own) };
        annotate(&mut b.m, within, meet(edges, [vec![], vec![]]));
        for release in RELEASES {
            let read = write(&b.m, release);
            for (i, a) in anchors(&read).into_iter().enumerate() {
                assert!(a.path.is_empty(), "{release:?} {of_e} {i}: {a:?}");
                assert!(a.second_path.is_empty(), "{release:?} {of_e} {i}");
            }
        }
    }
}

/// An anchor below the container stores the path from that container.
#[test]
fn an_anchor_below_its_container_is_written_with_the_path_from_it() {
    let mut b = built();
    let paths = [vec![b.inner], vec![b.inner]];
    annotate(&mut b.m, b.d, meet(b.below, paths));
    for release in RELEASES {
        let read = write(&b.m, release);
        let inner = placement_pid(&read, Some("D"));
        for (i, a) in anchors(&read).into_iter().enumerate() {
            assert_eq!(a.path, [inner], "{release:?} {i}: {a:?}");
            assert_eq!(a.second_path, [inner], "{release:?} {i}");
        }
    }
}

/// An annotation in the model on an entity of a definition still stores the
/// whole path.
#[test]
fn an_anchor_from_the_model_is_written_with_the_whole_path() {
    let mut b = built();
    let paths = [vec![b.outer], vec![b.outer]];
    annotate(&mut b.m, Entities::Root, meet(b.own, paths));
    for release in RELEASES {
        let read = write(&b.m, release);
        let outer = placement_pid(&read, None);
        for (i, a) in anchors(&read).into_iter().enumerate() {
            assert_eq!(a.path, [outer], "{release:?} {i}: {a:?}");
            assert_eq!(a.second_path, [outer], "{release:?} {i}");
        }
    }
}

/// Stream files may give one persistent id to placements of different
/// definitions. The id of the placement of `D` in the model is here also
/// that of a placement inside `E`, which a writer meets before `D`.
#[test]
fn a_reused_placement_id_gives_an_anchor_on_its_own_container_no_path() {
    let mut b = built();
    let f = b.m.add_definition("F", DefinitionKind::Component).unwrap();
    b.m.add_instance(b.e, f, Transform::IDENTITY).unwrap();
    annotate(&mut b.m, b.d, meet(b.own, [vec![], vec![]]));
    let mut raw = b.m.as_raw().clone();
    let map = |raw: &RawModel, name: &str| {
        let d = raw.definitions.iter().find(|d| d.name == name).unwrap();
        d.map_index
    };
    let (e, outer) = (map(&raw, "E"), placement_pid(&raw, None));
    let run = raw.geometry.iter_mut().find(|r| r.def_index == e).unwrap();
    run.placed[0].pid = outer;
    let m = Model::from_raw(raw);
    for release in RELEASES {
        let read = write(&m, release);
        for (i, a) in anchors(&read).into_iter().enumerate() {
            assert!(a.path.is_empty(), "{release:?} {i}: {a:?}");
            assert!(a.second_path.is_empty(), "{release:?} {i}");
        }
    }
}

/// A definition that places itself before the component that holds the
/// entity: the path goes through the component once, not through the
/// definition again and again.
#[test]
fn a_path_does_not_go_through_a_definition_that_places_itself() {
    let mut m = Model::new();
    let d = m.add_definition("D", DefinitionKind::Component).unwrap();
    let e = m.add_definition("E", DefinitionKind::Component).unwrap();
    for (within, placed) in [
        (Entities::Definition(d), d),
        (Entities::Definition(d), e),
        (Entities::Root, d),
    ] {
        m.add_instance(within, placed, Transform::IDENTITY).unwrap();
    }
    let edge = m
        .add_edge(Entities::Definition(e), [0.0; 3], [10.0, 0.0, 0.0])
        .unwrap();
    let edge = m.edge(edge).unwrap().persistent_id();
    let anchor = Anchor::Point([0.0; 3]);
    m.add_text(Entities::Root, "note", anchor, TextData::default())
        .unwrap();
    let mut raw = m.into_raw();
    raw.texts[0].anchor.kind = 4;
    raw.texts[0].anchor.entity = Some(edge);
    let m = Model::from_raw(raw);
    for release in RELEASES {
        // SketchUp opens no file with such a definition.
        let options = WriteOptions::new().release(release).unchecked();
        let written = RawModel::parse(&m.to_bytes(&options).unwrap().bytes).unwrap();
        let map = |name: &str| {
            let d = written.definitions.iter().find(|d| d.name == name);
            d.unwrap().map_index
        };
        let of_e = written
            .definition_links
            .iter()
            .find(|l| written.definitions[l.1].map_index == map("E"));
        let in_d = written.geometry.iter().find(|r| r.def_index == map("D"));
        let to_e = in_d
            .unwrap()
            .placed
            .iter()
            .find(|p| p.defref == of_e.unwrap().0);
        let path = [placement_pid(&written, None), to_e.unwrap().pid];
        assert_eq!(written.texts[0].anchor.path, path, "{release:?}");
    }
}

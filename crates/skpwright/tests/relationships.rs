//! Relationships pass through the public API: the pairs of a container are
//! read as handles and added back. What a relationship means is not
//! decoded.

use std::path::{Path, PathBuf};

use skpwright::unstable::raw::RawModel;
use skpwright::{
    DefinitionKind, Entities, EntityId, ErrorKind, Model, Release, Transform, WriteEnv,
    WriteOptions,
};

fn skp_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            skp_files(&path, out);
        } else if path.extension().is_some_and(|x| x == "skp") {
            out.push(path);
        }
    }
}

fn corpus() -> Vec<(String, Model)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut files = Vec::new();
    skp_files(&root, &mut files);
    files.sort();
    files
        .iter()
        .filter_map(|p| {
            let m = Model::read(p).ok()?;
            let name = p.strip_prefix(&root).unwrap().display().to_string();
            (!m.read_in_part()).then_some((name, m))
        })
        .collect()
}

/// The persistent id of an end. The committed relationships join faces and
/// placements only.
fn pid(m: &Model, e: EntityId) -> u32 {
    match e {
        EntityId::Face(f) => m.face(f).unwrap().persistent_id(),
        EntityId::Instance(i) => m.instance(i).unwrap().persistent_id(),
        other => panic!("{other:?}"),
    }
}

/// The containers in the order of the public handles, each with the
/// stored pairs of its run.
fn containers(m: &Model) -> Vec<(Entities, Vec<[u32; 2]>)> {
    let raw: &RawModel = m.as_raw();
    let pairs = |def: Option<usize>| -> Vec<[u32; 2]> {
        raw.geometry
            .iter()
            .filter(|r| r.def_index == def)
            .flat_map(|r| r.relationships.clone())
            .collect()
    };
    let mut out = vec![(Entities::Root, pairs(None))];
    for (id, d) in m.definitions().zip(&raw.definitions) {
        let held = match d.map_index {
            Some(map) => pairs(Some(map)),
            None => Vec::new(),
        };
        out.push((Entities::Definition(id), held));
    }
    out
}

/// Every stored pair of every committed file is given by the accessor, in
/// the stored order, naming the entities with the stored ids.
#[test]
fn every_committed_relationship_is_given() {
    let mut total = 0;
    for (name, m) in corpus() {
        for (within, stored) in containers(&m) {
            let got: Vec<[u32; 2]> = m
                .relationships(within)
                .into_iter()
                .map(|(a, b)| [pid(&m, a), pid(&m, b)])
                .collect();
            assert_eq!(got, stored, "{name}");
            total += got.len();
        }
    }
    assert!(total >= 20, "{total}");
}

struct Built {
    m: Model,
    within: Entities,
    face: EntityId,
    placement: EntityId,
    edge: EntityId,
}

/// A definition holding a face and a placement, so that the container of a
/// relationship is not the model.
fn built() -> Built {
    let mut m = Model::new();
    let part = m.add_definition("P", DefinitionKind::Component).unwrap();
    m.add_edge(Entities::Definition(part), [0.0; 3], [1.0, 0.0, 0.0])
        .unwrap();
    let d = m.add_definition("D", DefinitionKind::Component).unwrap();
    let within = Entities::Definition(d);
    let face = m
        .add_face(within, &[[0.0; 3], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]], &[])
        .unwrap();
    let placement = m.add_instance(within, part, Transform::IDENTITY).unwrap();
    m.add_instance(Entities::Root, d, Transform::IDENTITY)
        .unwrap();
    let edge = m.edges(within).next().unwrap();
    Built {
        m,
        within,
        face: EntityId::Face(face),
        placement: EntityId::Instance(placement),
        edge: EntityId::Edge(edge),
    }
}

fn bytes(m: &Model, release: Release) -> Vec<u8> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    m.to_bytes(&options).unwrap().bytes
}

fn d_of(m: &Model) -> Entities {
    let d = m
        .definitions()
        .find(|&d| m.definition(d).unwrap().name() == "D")
        .unwrap();
    Entities::Definition(d)
}

#[test]
fn an_added_relationship_is_given_back_and_written() {
    let mut b = built();
    assert_eq!(b.m.relationships(b.within), []);
    b.m.add_relationship(b.within, b.face, b.placement).unwrap();
    assert_eq!(b.m.relationships(b.within), [(b.face, b.placement)]);
    assert_eq!(b.m.relationships(Entities::Root), []);
    assert_eq!(b.m.as_raw().check_coherent(), Ok(()));
    for release in [Release::R2017, Release::LATEST] {
        let back = Model::from_raw(RawModel::parse(&bytes(&b.m, release)).unwrap());
        let within = d_of(&back);
        let got = back.relationships(within);
        assert_eq!(got.len(), 1, "{release:?}");
        let (a, z) = got[0];
        assert_eq!(a, EntityId::Face(back.faces(within).next().unwrap()));
        assert_eq!(
            z,
            EntityId::Instance(back.instances(within).next().unwrap())
        );
    }
}

#[test]
fn a_relationship_already_there_is_not_added_again() {
    let mut b = built();
    b.m.add_relationship(b.within, b.face, b.placement).unwrap();
    b.m.add_relationship(b.within, b.face, b.placement).unwrap();
    assert_eq!(b.m.relationships(b.within), [(b.face, b.placement)]);
}

fn refused(within: Entities, m: &mut Model, a: EntityId, b: EntityId, kind: ErrorKind) {
    let before = m.relationships(within);
    let err = m.add_relationship(within, a, b).unwrap_err();
    assert_eq!(err.kind(), kind, "{err}");
    assert_eq!(m.relationships(within), before);
}

#[test]
fn one_entity_is_not_related_to_itself() {
    let mut b = built();
    for e in [b.face, b.edge, b.placement] {
        refused(b.within, &mut b.m, e, e, ErrorKind::InvalidInput);
    }
}

#[test]
fn a_first_entity_outside_the_container_is_refused() {
    let mut b = built();
    let outside = EntityId::Instance(b.m.instances(Entities::Root).next().unwrap());
    refused(b.within, &mut b.m, outside, b.face, ErrorKind::NoSuchEntity);
}

#[test]
fn a_second_entity_outside_the_container_is_refused() {
    let mut b = built();
    let outside = EntityId::Instance(b.m.instances(Entities::Root).next().unwrap());
    refused(b.within, &mut b.m, b.face, outside, ErrorKind::NoSuchEntity);
    // Both are in one container, and it is not the one named.
    let err =
        b.m.add_relationship(Entities::Root, b.face, b.placement)
            .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NoSuchEntity, "{err}");
}

#[test]
fn a_removed_entity_is_refused() {
    let mut b = built();
    let EntityId::Edge(edge) = b.edge else {
        unreachable!()
    };
    b.m.remove_edge(edge).unwrap();
    refused(
        b.within,
        &mut b.m,
        b.edge,
        b.placement,
        ErrorKind::NoSuchEntity,
    );
    refused(
        b.within,
        &mut b.m,
        b.placement,
        b.edge,
        ErrorKind::NoSuchEntity,
    );
}

#[test]
fn a_removed_entity_takes_its_relationships() {
    let mut b = built();
    b.m.add_relationship(b.within, b.edge, b.placement).unwrap();
    let EntityId::Edge(edge) = b.edge else {
        unreachable!()
    };
    b.m.remove_edge(edge).unwrap();
    assert_eq!(b.m.relationships(b.within), []);
}

/// A stored pair whose id names no entity, or two, is not given, and stays
/// in the raw model.
#[test]
fn a_pair_that_names_no_single_entity_is_left_in_the_raw_model() {
    let mut b = built();
    b.m.add_relationship(b.within, b.face, b.placement).unwrap();
    let mut raw = b.m.as_raw().clone();
    let run = raw
        .geometry
        .iter()
        .position(|r| !r.relationships.is_empty())
        .unwrap();
    let [face, placement] = raw.geometry[run].relationships[0];
    let shared = raw.geometry[run].mesh.edges[0].pid;
    assert_ne!(shared, 0);
    raw.geometry[run].mesh.edges[1].pid = shared;
    let stored = vec![[face, 0x00ff_ffff], [shared, placement], [face, placement]];
    raw.geometry[run].relationships = stored.clone();
    let m = Model::from_raw(raw);
    let within = d_of(&m);
    let got = m.relationships(within);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(pid(&m, got[0].0), face);
    assert_eq!(pid(&m, got[0].1), placement);
    assert_eq!(m.as_raw().geometry[run].relationships, stored);
}

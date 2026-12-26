//! The id maps the census writes return: which source id each write gave
//! another id, and nothing else.
#![cfg(feature = "unstable")]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, Leaf, LeafValue, LOCAL};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveTarget, Build};
use skpwright::{Release, WriteEnv};

const ARCHIVE: &str = "2026/box.skp";
const STREAM: &str = "2017/box.skp";
const STREAM_2013: &str = "2013/box.skp";

fn env() -> WriteEnv {
    WriteEnv::new(0, 0)
}

fn owners(leaves: &[Leaf]) -> BTreeSet<u32> {
    leaves.iter().filter_map(|l| l.owner).collect()
}

/// The model with its second edge given the first edge's id.
fn with_duplicate_edge_id(bytes: &[u8]) -> (Model, u32) {
    let mut m = Model::parse(bytes).unwrap();
    let mesh = &mut m
        .geometry
        .iter_mut()
        .find(|g| g.mesh.edges.len() > 1)
        .expect("a run with two edges")
        .mesh;
    let pid = mesh.edges[0].pid;
    assert_ne!(pid, 0);
    mesh.edges[1].pid = pid;
    (m, pid)
}

#[test]
fn a_model_with_unique_ids_writes_with_an_empty_map() {
    let m = Model::parse(&corpus_bytes(ARCHIVE)).unwrap();
    let target = ArchiveTarget::Build(Build::of_model(&m).unwrap());
    let (_, _, ids) = m.to_archive_with_ids(target, env()).unwrap();
    let ids = ids.map;
    assert_eq!(ids, BTreeMap::new());

    let m = Model::parse(&corpus_bytes(STREAM)).unwrap();
    let (_, _, ids) = m.to_stream_with_ids(Release::R2017, env()).unwrap();
    let ids = ids.map;
    assert_eq!(ids, BTreeMap::new());
}

#[test]
fn an_archive_write_maps_a_duplicate_id_to_the_fresh_one_written() {
    let (m, pid) = with_duplicate_edge_id(&corpus_bytes(ARCHIVE));
    // The geometry's ids: the writer gives a fresh one above them all.
    let max = m
        .geometry
        .iter()
        .flat_map(|g| {
            let mesh = &g.mesh;
            mesh.edges
                .iter()
                .map(|e| e.pid)
                .chain(mesh.faces.iter().map(|f| f.pid))
                .chain(mesh.vertex_pids.iter().copied())
        })
        .max()
        .unwrap();
    let target = ArchiveTarget::Build(Build::of_model(&m).unwrap());
    let (bytes, _, ids) = m.to_archive_with_ids(target, env()).unwrap();
    let ids = ids.map;
    assert_eq!(ids.len(), 1, "{ids:x?}");
    let (&from, &to) = ids.iter().next().unwrap();
    assert_eq!(from, pid);
    assert!(
        to > max,
        "fresh id {to:#x} above every geometry id {max:#x}"
    );
    let written = owners(&leaves(&bytes).unwrap());
    assert!(written.contains(&pid) && written.contains(&to));
}

#[test]
fn a_stream_write_maps_a_duplicate_id_to_the_fresh_one_written() {
    let (m, pid) = with_duplicate_edge_id(&corpus_bytes(STREAM));
    let (bytes, _, ids) = m.to_stream_with_ids(Release::R2017, env()).unwrap();
    let ids = ids.map;
    assert_eq!(ids.len(), 1, "{ids:x?}");
    let (&from, &to) = ids.iter().next().unwrap();
    assert_eq!(from, pid);
    let written = leaves(&bytes).unwrap();
    let edges: BTreeSet<u32> = written
        .iter()
        .filter(|l| l.path.starts_with("Edge17."))
        .filter_map(|l| l.owner)
        .collect();
    assert!(
        edges.contains(&pid) && edges.contains(&to),
        "{pid:#x} {to:#x}"
    );
}

/// A release without ids: the map takes the slot each entity was read
/// from to the slot it was written at, and an entity's leaves are found
/// under the written slot.
#[test]
fn a_stream_write_without_ids_maps_slots() {
    let bytes = corpus_bytes(STREAM_2013);
    let m = Model::parse(&bytes).unwrap();
    let (written, _, ids) = m.to_stream_with_ids(Release::R2013, env()).unwrap();
    let ids = ids.map;
    assert!(!ids.is_empty());
    assert!(ids.iter().all(|(&s, &w)| s >= LOCAL && w >= LOCAL));
    let content = |l: &[Leaf], owner: u32| -> Vec<(String, String)> {
        l.iter()
            .filter(|x| x.owner == Some(owner) && !matches!(x.value, LeafValue::Ids(_)))
            .map(|x| (x.path.clone(), format!("{:?}", x.value)))
            .collect()
    };
    let source = leaves(&bytes).unwrap();
    let out = leaves(&written).unwrap();
    let vertices: Vec<u32> = owners(&source)
        .into_iter()
        .filter(|&o| {
            content(&source, o)
                .iter()
                .any(|(p, _)| p.starts_with("Vertex17."))
        })
        .collect();
    assert!(vertices.len() >= 8);
    for v in vertices {
        let w = *ids
            .get(&v)
            .unwrap_or_else(|| panic!("vertex {v:#x} is mapped"));
        assert_eq!(
            content(&source, v),
            content(&out, w),
            "vertex {v:#x} -> {w:#x}"
        );
    }
}

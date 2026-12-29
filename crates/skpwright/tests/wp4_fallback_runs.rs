//! A3: a definition tied to its run by `definition_links` alone, with no
//! map index, reads through handles. Final place:
//! `tests/wp4_fallback_runs.rs`.

use skpwright::unstable::raw::{
    Definition, GeometryRun, Instance, MeshEdge, MeshFace, Node, PlacedInstance, RawModel,
};
use skpwright::{Entities, Model, Transform};

fn place(defref: u32, pid: u32) -> PlacedInstance {
    PlacedInstance {
        pid,
        defref,
        transform: Transform::translation([1.0, 0.0, 0.0]).0,
        ..Default::default()
    }
}

/// D1 places D2 and holds a face; the model places D1. Neither definition
/// has a map index; the runs are keyed by the links' keys.
fn unmapped() -> RawModel {
    let mut raw = RawModel::default();
    // The model's run first, so its placement's row joins by position.
    let root = place(1, 1);
    raw.geometry.push(GeometryRun {
        placed: vec![root.clone()],
        ..Default::default()
    });
    for (at, list) in [vec![place(2, 101)], vec![]].into_iter().enumerate() {
        let key = at as u32 + 1;
        raw.definitions.push(Definition {
            name: format!("D{key}"),
            map_index: None,
            ..Default::default()
        });
        raw.definition_links.push((key, at));
        raw.geometry.push(GeometryRun {
            def_index: Some(key as usize),
            placed: list,
            ..Default::default()
        });
    }
    let mesh = &mut raw.geometry[1].mesh;
    mesh.vertices = vec![[0.0; 3], [1.0, 0.0, 0.0]];
    mesh.edges = vec![MeshEdge {
        v1: 1,
        ..Default::default()
    }];
    mesh.faces = vec![MeshFace::default()];
    raw.instances.push(Instance {
        pid: root.pid,
        definition: Some("D1".into()),
        defref: root.defref,
        offset: 0,
        translation_m: [root.transform[9] / 39.37007874015748, 0.0, 0.0],
        transform: root.transform,
        material: Some(root.material),
        name: None,
        is_group: Some(root.is_group),
        hidden: Some(root.hidden),
        layer: Some(root.layer),
        slot: None,
        guid: root.guid.clone(),
        casts_shadows: Some(root.casts_shadows),
        receives_shadows: Some(root.receives_shadows),
        locked: Some(root.locked),
    });
    raw
}

fn count(nodes: &[Node]) -> u64 {
    nodes.iter().map(|n| 1 + count(&n.children)).sum()
}

#[test]
fn unmapped_definitions_are_not_empty_and_walk_as_the_scene() {
    let raw = unmapped();
    let nodes = count(&raw.scene().unwrap());
    assert_eq!(nodes, 2);
    let m = Model::from_raw(raw);
    let d1 = m.definitions().next().unwrap();
    assert_eq!(m.instances(Entities::Definition(d1)).count(), 1);
    assert_eq!(m.faces(Entities::Definition(d1)).count(), 1);
    assert_eq!(m.walk(1000).count() as u64, nodes);
    assert_eq!(m.placement_count(1000), Some(nodes));
}

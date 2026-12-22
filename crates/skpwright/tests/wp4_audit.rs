//! D6: `placement_count` past its limit; D5: the `Debug` text of a view
//! holds its own entity, not the model.

use skpwright::unstable::raw::{
    Definition, GeometryRun, Material, MeshEdge, MeshFace, PlacedInstance, RawModel,
};
use skpwright::{Entities, Model, Transform};

fn place(defref: u32, pid: u32) -> PlacedInstance {
    PlacedInstance {
        pid,
        defref,
        transform: Transform::IDENTITY.0,
        ..Default::default()
    }
}

/// `n` definitions, each placing the next twice, and a root placing the
/// first.
fn doubling(n: u32) -> RawModel {
    let mut raw = RawModel::default();
    for key in 1..=n {
        raw.definitions.push(Definition {
            name: format!("D{key}"),
            map_index: Some(key as usize),
            ..Default::default()
        });
        raw.definition_links.push((key, key as usize - 1));
        raw.geometry.push(GeometryRun {
            def_index: Some(key as usize),
            placed: if key < n {
                vec![place(key + 1, 2 * key), place(key + 1, 2 * key + 1)]
            } else {
                Vec::new()
            },
            ..Default::default()
        });
    }
    raw.geometry.push(GeometryRun {
        placed: vec![place(1, 1)],
        ..Default::default()
    });
    raw
}

#[test]
fn a_count_past_u64_is_past_every_limit() {
    let whole = Model::from_raw(doubling(64));
    assert_eq!(whole.placement_count(u64::MAX), Some(u64::MAX));
    assert_eq!(whole.placement_count(u64::MAX - 1), None);
    let over = Model::from_raw(doubling(65));
    assert_eq!(over.placement_count(u64::MAX), None);
}

#[test]
fn the_debug_text_of_a_view_does_not_hold_the_model() {
    let mut raw = doubling(2);
    raw.materials.push(Material::Solid {
        name: "Paint".into(),
        rgba: [1, 2, 3, 255],
        opacity: 1.0,
        colorize_type: 0,
    });
    let mesh = &mut raw.geometry[0].mesh;
    mesh.vertices = vec![[0.5; 3]; 10_000];
    mesh.edges = vec![MeshEdge {
        v1: 1,
        ..Default::default()
    }];
    mesh.faces = vec![MeshFace {
        outer: vec![0, 1, 2],
        ..Default::default()
    }];
    let m = Model::from_raw(raw);
    let d = m.definitions().next().unwrap();
    let within = Entities::Definition(d);
    let i = m.instances(Entities::Root).next().unwrap();
    let face = m.face(m.faces(within).next().unwrap()).unwrap();
    let mut walk = m.walk(10);
    walk.next();
    for text in [
        format!("{:?}", m.material(m.materials().next().unwrap())),
        format!("{:?}", m.layer(m.default_layer())),
        format!("{:?}", m.definition(d)),
        format!("{:?}", m.instance(i)),
        format!("{:?}", m.vertex(m.vertices(within).next().unwrap())),
        format!("{:?}", m.edge(m.edges(within).next().unwrap())),
        format!("{:?}", face),
        format!("{:?}", face.outer()),
        format!("{:?}", walk),
    ] {
        assert!(text.len() < 600, "{} bytes: {:.200}", text.len(), text);
    }
}

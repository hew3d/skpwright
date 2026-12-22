//! Writing the 2026 container scales linearly in the number of
//! definitions: a model of thousands of same-named groups, some nested,
//! some with a duplicated or missing geometry run, writes the same bytes
//! the first run of each definition decides, in time that grows with the
//! count and not with its square.

use std::time::Instant;

use skpwright::unstable::raw::{
    Definition, GeometryRun, Mesh, MeshEdge, MeshFace, PlacedInstance, RawModel as Model,
};
use skpwright::unstable::ArchiveDocument as Document;
use skpwright::{DefinitionKind, WriteEnv};

const IDENTITY: [f64; 13] = [
    1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0,
];

/// One triangle at `x`.
fn triangle(x: f64) -> Mesh {
    Mesh {
        vertices: vec![[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 1.0, 0.0]],
        edges: [(0, 1), (1, 2), (2, 0)]
            .iter()
            .map(|&(v0, v1)| MeshEdge {
                v0,
                v1,
                ..Default::default()
            })
            .collect(),
        faces: vec![MeshFace {
            outer: vec![0, 1, 2],
            normal: [0.0, 0.0, 1.0],
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn place(defref: u32, is_group: bool) -> PlacedInstance {
    PlacedInstance {
        defref,
        transform: IDENTITY,
        is_group,
        casts_shadows: true,
        receives_shadows: true,
        ..Default::default()
    }
}

/// `n` groups all named "Group", the root placing each; every fifth
/// places the one before it. With `extras`, the model also holds a
/// second run for every seventh definition (the first run decides) and
/// a definition with no run, placed from the root.
fn groups(n: usize, extras: bool) -> Model {
    let mut m = Model::default();
    let mut root = GeometryRun {
        def_index: None,
        mesh: triangle(0.0),
        ..Default::default()
    };
    let mut runs = Vec::new();
    for i in 0..n {
        let map = i + 1;
        m.definitions.push(Definition {
            name: "Group".into(),
            kind: DefinitionKind::Group,
            map_index: Some(map),
            ..Default::default()
        });
        m.definition_links.push((map as u32, i));
        let mut run = GeometryRun {
            def_index: Some(map),
            mesh: triangle(i as f64),
            ..Default::default()
        };
        if i % 5 == 4 {
            run.placed.push(place(i as u32, true));
        }
        runs.push(run);
        root.placed.push(place(map as u32, true));
    }
    if extras {
        for i in (0..n).step_by(7) {
            runs.push(GeometryRun {
                def_index: Some(i + 1),
                mesh: triangle(-1000.0 - i as f64),
                ..Default::default()
            });
        }
        let map = n + 1;
        m.definitions.push(Definition {
            name: "Group".into(),
            kind: DefinitionKind::Group,
            map_index: Some(map),
            ..Default::default()
        });
        m.definition_links.push((map as u32, n));
        root.placed.push(place(map as u32, true));
    }
    m.geometry = runs;
    m.geometry.push(root);
    m
}

fn write(m: &Model) -> Vec<u8> {
    let env = WriteEnv::new(1_700_000_000, 7);
    Document::from_model_with(m, env).unwrap().write().unwrap()
}

/// The first run of a definition decides what is written; a later run
/// of the same definition is ignored, and a definition with no run is
/// written empty.
#[test]
fn the_first_run_of_a_definition_decides() {
    let with = groups(300, true);
    // The same model with each duplicate run removed; the run-less
    // definition stays without a run.
    let mut without = groups(300, true);
    let mut seen = std::collections::HashSet::new();
    without
        .geometry
        .retain(|r| r.def_index.is_none() || seen.insert(r.def_index));
    assert_eq!(without.geometry.len(), 301);
    assert!(with.geometry.len() > without.geometry.len());
    let a = write(&with);
    assert_eq!(a, write(&without), "a duplicate run changed the output");
    let back = Model::parse(&a).unwrap();
    assert_eq!(back.diagnostics, Vec::new());
    assert_eq!(back.definitions.len(), 301);
    // Every definition keeps the first run's triangle.
    assert!(back
        .geometry
        .iter()
        .all(|r| r.mesh.vertices.iter().all(|v| v[0] > -500.0)));
}

/// Best of three writes of `m`, in seconds.
fn best(m: &Model) -> f64 {
    (0..3)
        .map(|_| {
            let t = Instant::now();
            let bytes = write(m);
            let s = t.elapsed().as_secs_f64();
            assert!(!bytes.is_empty());
            s
        })
        .fold(f64::MAX, f64::min)
}

/// Four times the groups takes about four times as long (linear), not
/// sixteen (the cost of a scan of every run for each definition).
#[test]
fn writing_scales_linearly_in_the_number_of_groups() {
    let small = groups(4000, true);
    let large = groups(16000, true);
    let (a, b) = (best(&small), best(&large));
    let ratio = b / a;
    eprintln!("4000 groups: {a:.3} s, 16000 groups: {b:.3} s, ratio {ratio:.1}");
    assert!(
        ratio < 8.0,
        "4x the groups took {ratio:.1}x as long ({a:.3} s, {b:.3} s)"
    );
}

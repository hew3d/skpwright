//! D4: every length the API takes is written with exactly its bits, in
//! both containers. Final place: `tests/wp3_units.rs`.
//!
//! Signatures assumed beyond the design: each raw struct that holds a
//! metre field with a twin (R3.3) has, under `unstable`, a method
//! `set_<field less _m>_in` that fills the twin from inches and the metre
//! field by the reader's conversion for that field (R3.1): `Camera`
//! `set_eye_in`, `set_target_in`, `set_parallel_height_in`; `Arc`
//! `set_center_in`, `set_x_axis_in`, `set_y_axis_in`, `set_radius_in`;
//! `Guide::set_point_in`; `GuidePoint` `set_point_in`, `set_anchor_in`;
//! `Polyline::set_points_in`; `Anchor::set_point_in` (for kind 5
//! component 0 is stored as given, R3.6); `Text::set_leader_offset_in`;
//! `Dimension::set_offset_in`; `Axes::set_origin_in`;
//! `Font::set_height_in`; `Snap::set_position_in`.

#![allow(clippy::chunks_exact_to_as_chunks)]

use std::collections::HashSet;

use skpwright::unstable::raw::{
    Anchor, Arc, Axes, Camera, Curve, Dimension, Font, GeometryRun, Guide, GuidePoint, Mesh,
    MeshEdge, Polyline, RawModel, Scene, Snap, Text,
};
use skpwright::unstable::ArchiveDocument;
use skpwright::{Leader, Model, Release, Transform, WriteEnv, WriteOptions};

const INCH: f64 = 39.37007874015748;

/// 0.1, 1/3, 1e-7, 123456.789 and seeded values within 10,000 inches.
fn values(count: usize) -> Vec<f64> {
    let mut out = vec![0.1, 1.0 / 3.0, 1e-7, 123456.789];
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    while out.len() < count {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let unit = (state >> 11) as f64 / (1u64 << 53) as f64;
        out.push(unit * 2e4 - 1e4);
    }
    out
}

fn triples(v: &[f64]) -> Vec<[f64; 3]> {
    v.chunks(3)
        .map(|c| [c[0], c[1 % c.len()], c[2 % c.len()]])
        .collect()
}

/// Every 8-byte window of the file's content: the file itself for a
/// stream file, every entry for an archive.
fn windows(bytes: &[u8], release: Release) -> HashSet<u64> {
    let mut blobs: Vec<Vec<u8>> = Vec::new();
    if release >= Release::R2021 {
        let doc = ArchiveDocument::open(bytes).unwrap();
        for name in doc.entry_names() {
            blobs.push(doc.entry(name).unwrap().to_vec());
        }
    } else {
        blobs.push(bytes.to_vec());
    }
    blobs
        .iter()
        .flat_map(|b| b.windows(8))
        .map(|w| u64::from_le_bytes(w.try_into().unwrap()))
        .collect()
}

fn write(m: &RawModel, release: Release) -> Vec<u8> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    Model::from_raw(m.clone()).to_bytes(&options).unwrap().bytes
}

fn missing(m: &RawModel, release: Release, wanted: &[f64]) -> Vec<f64> {
    let held = windows(&write(m, release), release);
    wanted
        .iter()
        .copied()
        .filter(|v| !held.contains(&v.to_bits()))
        .collect()
}

/// The same model as a file-free one holds it: metres only, so the writer
/// converts them.
type Build = fn(&[f64], bool) -> (RawModel, Vec<f64>);

fn check(build: Build, v: &[f64], releases: &[Release], what: &str) {
    for &release in releases {
        let (with, wanted) = build(v, true);
        let lost = missing(&with, release, &wanted);
        assert!(
            lost.is_empty(),
            "{what} at {release:?}: {} of {} values not written, first {:?}",
            lost.len(),
            wanted.len(),
            &lost[..lost.len().min(3)]
        );
    }
}

/// Over a large set, metres alone lose bits, so the spec above exercises
/// the defect.
fn check_without_twin(build: Build, v: &[f64], release: Release, what: &str) {
    let (without, wanted) = build(v, false);
    assert!(
        !missing(&without, release, &wanted).is_empty(),
        "{what} at {release:?}: metres alone already give every bit"
    );
}

const BOTH: [Release; 2] = [Release::R2017, Release::LATEST];

fn run(m: &mut RawModel) -> &mut GeometryRun {
    m.geometry.push(GeometryRun::default());
    m.geometry.last_mut().unwrap()
}

fn vertices(v: &[f64], twin: bool) -> (RawModel, Vec<f64>) {
    let mut m = RawModel::default();
    let points = triples(v);
    let mesh = &mut run(&mut m).mesh;
    for (i, p) in points.iter().enumerate() {
        mesh.vertices.push(p.map(|c| c * 0.0254));
        mesh.vertex_pids.push(0);
        if twin {
            mesh.vertices_in.push(*p);
        }
        // Edges so that no vertex is bare.
        if i > 0 {
            mesh.edges.push(MeshEdge {
                v0: i as u32 - 1,
                v1: i as u32,
                ..Default::default()
            });
        }
    }
    (m, points.concat())
}

fn guide_points(v: &[f64], twin: bool) -> (RawModel, Vec<f64>) {
    let mut m = RawModel::default();
    let points = triples(v);
    let r = run(&mut m);
    for p in &points {
        let mut g = GuidePoint {
            point_m: p.map(|c| c * 0.0254),
            anchor_m: p.map(|c| c * 0.0254),
            ..Default::default()
        };
        if twin {
            g.set_point_in(*p);
            g.set_anchor_in(p.map(|c| c + 1.0));
        }
        r.guide_points.push(g);
    }
    let mut wanted = points.concat();
    if twin {
        wanted.extend(points.iter().flat_map(|p| p.map(|c| c + 1.0)));
    }
    (m, wanted)
}

fn polyline(v: &[f64], twin: bool) -> (RawModel, Vec<f64>) {
    let mut m = RawModel::default();
    let points = triples(v);
    let mut line = Polyline {
        points_m: points.iter().map(|p| p.map(|c| c / INCH)).collect(),
        ..Default::default()
    };
    if twin {
        line.set_points_in(points.clone());
    }
    run(&mut m).polylines.push(line);
    (m, points.concat())
}

fn guides(v: &[f64], twin: bool) -> (RawModel, Vec<f64>) {
    let mut m = RawModel::default();
    let points = triples(v);
    for p in &points {
        let mut g = Guide {
            def_index: None,
            point_m: p.map(|c| c / INCH),
            direction: [0.0, 0.0, 1.0],
            pid: 0,
            bounds: [-1e30, 1e30],
            layer: 0,
            material: None,
            hidden: false,
            casts_shadows: true,
            receives_shadows: true,
            stipple: 0xffff,
            ..Default::default()
        };
        if twin {
            g.set_point_in(*p);
        }
        m.guides.push(g);
    }
    (m, points.concat())
}

/// Scenes, each with a camera: eye, target and parallel height.
fn cameras(v: &[f64], twin: bool) -> (RawModel, Vec<f64>) {
    let mut m = RawModel::default();
    let mut wanted = Vec::new();
    for (i, c) in v.chunks_exact(7).enumerate() {
        let (eye, target) = ([c[0], c[1], c[2]], [c[3], c[4], c[5]]);
        let height = c[6].abs() + 1.0;
        let mut camera = Camera {
            eye_m: eye.map(|x| x / INCH),
            target_m: target.map(|x| x / INCH),
            up: [0.0, 0.0, 1.0],
            perspective: false,
            fov_deg: 35.0,
            parallel_height_m: height / INCH,
            two_point_perspective: false,
            description: String::new(),
            undecoded: [1.0, 1000.0],
            aspect_ratio: 0.0,
            scale_2d: 1.0,
            offset_2d: [0.0; 2],
            image_width: 0.0,
            ..Default::default()
        };
        if twin {
            camera.set_eye_in(eye);
            camera.set_target_in(target);
            camera.set_parallel_height_in(height);
        }
        wanted.extend(eye);
        wanted.extend(target);
        wanted.push(height);
        m.scenes.push(Scene {
            name: format!("Scene {i}"),
            camera: Some(camera),
            ..Default::default()
        });
    }
    (m, wanted)
}

/// One curve per 4 values, each of one edge: the arc's center, radius
/// and axes.
fn arcs(v: &[f64], twin: bool) -> (RawModel, Vec<f64>) {
    let mut m = RawModel::default();
    let mut wanted = Vec::new();
    let r = run(&mut m);
    for (i, c) in v.chunks_exact(4).enumerate() {
        let center = [c[0], c[1], c[2]];
        let radius = c[3].abs() + 1.0;
        let (x, y) = ([radius, 0.0, 0.0], [0.0, radius, 0.0]);
        let mut arc = Arc {
            center_m: center.map(|a| a * 0.0254),
            normal: [0.0, 0.0, 1.0],
            x_axis_m: x.map(|a| a * 0.0254),
            y_axis_m: y.map(|a| a * 0.0254),
            radius_m: radius * 0.0254,
            start_rad: 0.0,
            end_rad: std::f64::consts::FRAC_PI_2,
            ..Default::default()
        };
        if twin {
            arc.set_center_in(center);
            arc.set_x_axis_in(x);
            arc.set_y_axis_in(y);
            arc.set_radius_in(radius);
        }
        wanted.extend(center);
        wanted.push(radius);
        let mesh: &mut Mesh = &mut r.mesh;
        let at = mesh.vertices.len() as u32;
        for p in [
            [center[0] + radius, center[1], center[2]],
            [center[0], center[1] + radius, center[2]],
        ] {
            mesh.vertices.push(p.map(|a| a * 0.0254));
            mesh.vertices_in.push(p);
            mesh.vertex_pids.push(0);
        }
        mesh.edges.push(MeshEdge {
            v0: at,
            v1: at + 1,
            curve: Some(i as u32),
            ..Default::default()
        });
        r.curves.push(Curve {
            pid: 0,
            members: 1,
            arc: Some(arc),
        });
    }
    (m, wanted)
}

fn anchor(at: [f64; 3], twin: bool) -> Anchor {
    let mut a = Anchor {
        kind: 1,
        point_m: at.map(|c| c / INCH),
        ..Default::default()
    };
    if twin {
        a.set_point_in(at);
    }
    a
}

/// Texts with a point anchor and a pushpin leader.
fn texts(v: &[f64], twin: bool) -> (RawModel, Vec<f64>) {
    let mut m = RawModel::default();
    let mut wanted = Vec::new();
    for c in v.chunks_exact(6) {
        let (at, offset) = ([c[0], c[1], c[2]], [c[3], c[4], c[5]]);
        let mut t = Text {
            content: "t".into(),
            anchor: anchor(at, twin),
            leader: Leader::Pushpin,
            leader_offset: offset.map(|x| x / INCH),
            ..Default::default()
        };
        if twin {
            t.set_leader_offset_in(offset);
        }
        wanted.extend(at);
        wanted.extend(offset);
        m.texts.push(t);
    }
    (m, wanted)
}

fn dimensions(v: &[f64], twin: bool) -> (RawModel, Vec<f64>) {
    let mut m = RawModel::default();
    let mut wanted = Vec::new();
    for c in v.chunks_exact(7) {
        let (a, b) = ([c[0], c[1], c[2]], [c[3], c[4], c[5]]);
        let mut d = Dimension {
            pid: 0,
            def_index: None,
            text_override: String::new(),
            start: anchor(a, twin),
            end: anchor(b, twin),
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            offset_m: c[6] / INCH,
            text_position: 0,
            aligned: false,
            font: None,
            arrow: 1,
            layer: 0,
            material: None,
            hidden: false,
            casts_shadows: true,
            receives_shadows: true,
            variant: 1,
            undecoded: 0.0,
            ..Default::default()
        };
        if twin {
            d.set_offset_in(c[6]);
        }
        wanted.extend(a);
        wanted.extend(b);
        wanted.push(c[6]);
        m.dimensions.push(d);
    }
    (m, wanted)
}

#[test]
fn list_lengths_keep_their_bits() {
    let v = values(10_000);
    let lists: [(&str, Build); 8] = [
        ("vertices", vertices),
        ("guide points", guide_points),
        ("polylines", polyline),
        ("guides", guides),
        ("scene cameras", cameras),
        ("arcs", arcs),
        ("texts", texts),
        ("dimensions", dimensions),
    ];
    for (what, build) in lists {
        check(build, &v, &BOTH, what);
        check_without_twin(build, &v, Release::R2017, what);
        check_without_twin(build, &v, Release::LATEST, what);
    }
}

#[test]
fn a_kind_five_anchor_keeps_its_parameter_and_converts_its_lengths() {
    let mut a = Anchor {
        kind: 5,
        ..Default::default()
    };
    a.set_point_in([0.25, 7.0, 9.0]);
    assert_eq!(a.point_m[0], 0.25);
    assert_eq!(a.point_m[1], 7.0 / INCH);
    assert_eq!(a.point_m[2], 9.0 / INCH);
}

/// The single values: the model's camera, axes, a font and a snap.
#[test]
fn single_lengths_keep_their_bits() {
    for value in values(24) {
        let p = [value, -value, value + 1.0];
        let mut m = RawModel::default();
        let mut camera = cameras(&[1.0; 7], false).0.scenes[0]
            .camera
            .clone()
            .unwrap();
        camera.set_eye_in(p);
        camera.set_target_in(p.map(|c| c + 2.0));
        m.camera = Some(camera);
        let mut axes = Axes {
            origin_m: [0.0; 3],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
            z: [0.0, 0.0, 1.0],
            ..Default::default()
        };
        axes.set_origin_in(p.map(|c| c + 3.0));
        m.axes = Some(axes);
        let height = value.abs() + 0.5;
        let mut font = Font {
            family: "Arial".into(),
            bold: false,
            italic: false,
            size_pt: 10,
            model_height: true,
            height_m: 0.254,
            ..Default::default()
        };
        font.set_height_in(height);
        m.fonts = vec![font];
        let (d, _) = dimensions(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0], true);
        m.dimensions = d.dimensions;
        m.dimensions[0].font = Some(0);
        let mut wanted: Vec<f64> = p.to_vec();
        wanted.extend(p.map(|c| c + 2.0));
        wanted.extend(p.map(|c| c + 3.0));
        wanted.push(height);
        for release in BOTH {
            assert_eq!(
                missing(&m, release, &wanted),
                Vec::<f64>::new(),
                "{release:?}"
            );
        }
        let mut snap = Snap::default();
        snap.set_position_in(p.map(|c| c + 4.0));
        m.features.snaps = vec![snap];
        let wanted = p.map(|c| c + 4.0);
        assert_eq!(missing(&m, Release::LATEST, &wanted), Vec::<f64>::new());
    }
}

/// A twin whose metre value was edited since is not current.
#[test]
fn an_edited_metre_field_is_converted_again() {
    let (mut m, _) = guide_points(&[1.0 / 3.0, 2.0, 3.0], true);
    m.geometry[0].guide_points[0].point_m[0] = 1.0;
    let held = windows(&write(&m, Release::R2017), Release::R2017);
    assert!(!held.contains(&(1.0f64 / 3.0).to_bits()));
}

/// R7.2 is WP7's; here the transform, color and unit values.
#[test]
fn the_values_of_d2_and_d4() {
    assert_eq!(skpwright::METERS_PER_INCH, 0.0254);
    assert_eq!(skpwright::INCHES_PER_METER, INCH);
    let t = Transform::translation([1.0, 2.0, 3.0]);
    assert_eq!(t.apply([1.0, 1.0, 1.0]), [2.0, 3.0, 4.0]);
    assert_eq!(Transform::IDENTITY.apply([5.0, 6.0, 7.0]), [5.0, 6.0, 7.0]);
    let turn = Transform([
        0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 10.0, 0.0, 0.0, 1.0,
    ]);
    // Row-major 3x3, then the translation: self first, then outer.
    assert_eq!(turn.apply([1.0, 0.0, 0.0]), [10.0, 1.0, 0.0]);
    assert_eq!(
        turn.then(&t).apply([1.0, 0.0, 0.0]),
        t.apply(turn.apply([1.0, 0.0, 0.0]))
    );
    let matrix = turn.to_matrix();
    assert_eq!(matrix[0], [0.0, -1.0, 0.0, 10.0]);
    assert_eq!(matrix[1], [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(matrix[3], [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(Transform::from_matrix(matrix), turn);
    let color = skpwright::Color {
        r: 1,
        g: 2,
        b: 3,
        a: 4,
    };
    assert_eq!(color, color);
}

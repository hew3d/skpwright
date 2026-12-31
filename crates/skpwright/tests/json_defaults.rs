//! A missing key takes the value the matching `add_*` call gives (design D3):
//! for each kind that can be added, a document with each element's label and
//! its required keys loads as the model the call builds from the same
//! arguments, every other argument at its default. Held are every getter and
//! the bytes written at the latest release.

// The data of the `add_*` calls is `non_exhaustive`: it is made and then
// changed.
#![allow(clippy::field_reassign_with_default)]

#[path = "json_support/getters.rs"]
mod getters;

#[allow(dead_code)]
#[path = "json_support/doc.rs"]
mod hand;

use getters::{differences, getters};
use hand::doc;
use skpwright::{
    Anchor, Classification, Color, CurveArc, DefinitionKind, DimensionData, Entities, Environment,
    FontData, GuideData, HatchPattern, Model, ProcedureData, RadialDimensionData, RenderingOptions,
    SnapData, TextData, Transform, Watermark, WriteEnv, WriteOptions,
};

const ROOT: Entities = Entities::Root;
/// The eight bytes that make an image a PNG, and their base64.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const PNG_TEXT: &str = "iVBORw0KGgo=";
const IDENTITY: &str = "[1,0,0,0,1,0,0,0,1,0,0,0,1]";
const POINTS: [[f64; 3]; 3] = [[0., 0., 0.], [10., 0., 0.], [0., 10., 0.]];

fn written(m: &Model) -> Result<(Vec<u8>, String), String> {
    let options = WriteOptions::new().env(WriteEnv::new(0, 0)).unchecked();
    m.to_bytes(&options)
        .map(|w| (w.bytes, format!("{:?}", w.notes)))
        .map_err(|e| e.to_string())
}

/// The document of `members` gives the model `build` makes on a new one.
fn same_as(members: &str, build: impl FnOnce(&mut Model)) {
    let mut built = Model::new();
    build(&mut built);
    let text = doc(members);
    let loaded = Model::from_json(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
    assert_eq!(loaded.notes, []);
    let loaded = loaded.model;

    let mut found = differences(&getters(&built), &getters(&loaded));
    // No getter gives the runs, and an empty one is not written. Those a
    // document gives are taken as they are.
    let runs = [&built, &loaded].map(Model::geometry_run_count);
    if runs[0] != runs[1] && !members.contains(r#""geometry":"#) {
        found.push(format!("runs: built {}, loaded {}", runs[0], runs[1]));
    }
    let (want, got) = (written(&built), written(&loaded));
    assert!(want.is_ok(), "the built model is not written: {want:?}");
    if want != got {
        let size = |w: &Result<(Vec<u8>, String), String>| match w {
            Ok((bytes, notes)) => format!("{} bytes, notes {notes}", bytes.len()),
            Err(e) => e.clone(),
        };
        found.push(format!(
            "written: built {}, loaded {}",
            size(&want),
            size(&got)
        ));
        // Which part of the state differs.
        let lines = |m: &Model| {
            let text = m.to_json().replace("},", "},\n").replace(",\"", ",\n\"");
            text.lines().map(str::to_owned).collect::<Vec<_>>()
        };
        let state = differences(&lines(&built), &lines(&loaded));
        found.extend(state.into_iter().map(|l| format!("json {l}")));
    }
    assert!(found.is_empty(), "- built, + loaded:\n{}", found.join("\n"));
}

#[test]
fn a_material() {
    same_as(
        r#""materials":[{"id":"m","name":"M","color":{"r":1,"g":2,"b":3,"a":80}}]"#,
        |m| {
            m.add_material("M", Color::new(1, 2, 3, 80)).unwrap();
        },
    );
}

#[test]
fn a_textured_material() {
    same_as(
        &format!(
            r#""materials":[{{"id":"m","name":"M",
                "texture":{{"image":"{PNG_TEXT}","size":[2,3]}}}}]"#
        ),
        |m| {
            m.add_textured_material("M", PNG.to_vec(), [2., 3.])
                .unwrap();
        },
    );
}

#[test]
fn a_layer() {
    same_as(r#""layers":[{"id":"l","name":"L"}]"#, |m| {
        m.add_layer("L").unwrap();
    });
}

#[test]
fn layer_folders() {
    same_as(
        r#""layer_folders":[{"id":"o","name":"Outer","folders":[{"id":"i","name":"Inner"}]}]"#,
        |m| {
            let outer = m.add_layer_folder("Outer", None).unwrap();
            m.add_layer_folder("Inner", Some(outer)).unwrap();
        },
    );
}

#[test]
fn a_font() {
    same_as(r#""fonts":[{"id":"f"}]"#, |m| {
        m.add_font(FontData::default()).unwrap();
    });
}

#[test]
fn a_watermark() {
    same_as(r#""watermarks":[{"id":"w","name":"W"}]"#, |m| {
        let mut data = Watermark::default();
        data.name = "W".into();
        m.add_watermark(data).unwrap();
    });
}

#[test]
fn a_classification() {
    same_as(r#""classifications":[{"id":"c","name":"C"}]"#, |m| {
        let mut data = Classification::default();
        data.name = "C".into();
        m.add_classification(data).unwrap();
    });
}

#[test]
fn a_hatch_pattern() {
    same_as(r#""hatch_patterns":[{"id":"h","name":"H"}]"#, |m| {
        let mut data = HatchPattern::default();
        data.name = "H".into();
        m.add_hatch_pattern(data).unwrap();
    });
}

#[test]
fn an_environment() {
    same_as(r#""environments":[{"id":"e","name":"E"}]"#, |m| {
        let mut data = Environment::default();
        data.name = "E".into();
        m.add_environment(data).unwrap();
    });
}

#[test]
fn a_scene() {
    same_as(r#""scenes":[{"id":"s","name":"S"}]"#, |m| {
        m.add_scene("S").unwrap();
    });
}

#[test]
fn a_style() {
    same_as(r#""styles":[{"id":"s","name":"S"}]"#, |m| {
        m.add_style("S", RenderingOptions::default()).unwrap();
    });
}

#[test]
fn a_definition() {
    same_as(
        r#""definitions":[{"id":"d","name":"D","kind":"component"}]"#,
        |m| {
            m.add_definition("D", DefinitionKind::Component).unwrap();
        },
    );
}

fn instance_of(kind: &str) -> String {
    format!(
        r#""definitions":[{{"id":"d","name":"D","kind":"{kind}"}}],
           "geometry":[{{"within":"root",
             "instances":[{{"id":"i","definition":"d","transform":{IDENTITY}}}]}}]"#
    )
}

#[test]
fn an_instance_of_a_component() {
    same_as(&instance_of("component"), |m| {
        let d = m.add_definition("D", DefinitionKind::Component).unwrap();
        m.add_instance(ROOT, d, Transform::IDENTITY).unwrap();
    });
}

#[test]
fn an_instance_of_a_group() {
    same_as(&instance_of("group"), |m| {
        let d = m.add_definition("D", DefinitionKind::Group).unwrap();
        m.add_instance(ROOT, d, Transform::IDENTITY).unwrap();
    });
}

/// `add_group` names its definition itself and takes the placement's name.
#[test]
fn a_group() {
    same_as(
        &format!(
            r#""definitions":[{{"id":"d","name":"Group#1","kind":"group"}}],
               "geometry":[{{"within":"root","instances":
                 [{{"id":"i","definition":"d","transform":{IDENTITY},"name":"G"}}]}}]"#
        ),
        |m| {
            m.add_group(ROOT, "G", Transform::IDENTITY).unwrap();
        },
    );
}

fn run(lists: &str) -> String {
    format!(r#""geometry":[{{"within":"root",{lists}}}]"#)
}

#[test]
fn a_guide() {
    same_as(
        r#""guides":[{"id":"g","point":[1,2,3],"direction":[0,0,1]}]"#,
        |m| {
            m.add_guide(ROOT, [1., 2., 3.], [0., 0., 1.], GuideData::default())
                .unwrap();
        },
    );
}

#[test]
fn a_guide_point() {
    same_as(
        &run(r#""guide_points":[{"id":"p","point":[1,2,3]}]"#),
        |m| {
            m.add_guide_point(ROOT, [1., 2., 3.]).unwrap();
        },
    );
}

#[test]
fn a_section_plane() {
    same_as(
        &run(r#""section_planes":[{"id":"p","plane":[0,0,1,-3]}]"#),
        |m| {
            m.add_section_plane(ROOT, [0., 0., 1., -3.]).unwrap();
        },
    );
}

#[test]
fn a_polyline() {
    same_as(
        &run(r#""polylines":[{"id":"p","points":[[1,0,0],[7,0,0]]}]"#),
        |m| {
            m.add_polyline(ROOT, &[[1., 0., 0.], [7., 0., 0.]]).unwrap();
        },
    );
}

const ONE_EDGE: &str = r#""vertices":[{"id":"a","point":[0,0,0]},{"id":"b","point":[10,0,0]}],
    "edges":[{"id":"e","ends":["a","b"]}]"#;

#[test]
fn an_edge() {
    same_as(&run(ONE_EDGE), |m| {
        m.add_edge(ROOT, POINTS[0], POINTS[1]).unwrap();
    });
}

/// The face's vertices and edges have the ids `add_face` gives them, which
/// numbers the face first.
#[test]
fn a_face() {
    same_as(
        &run(r#""vertices":[{"id":"a","persistent_id":2,"point":[0,0,0]},
                {"id":"b","persistent_id":3,"point":[10,0,0]},
                {"id":"c","persistent_id":4,"point":[0,10,0]}],
              "edges":[{"id":"e0","persistent_id":5,"ends":["a","b"]},
                {"id":"e1","persistent_id":6,"ends":["b","c"]},
                {"id":"e2","persistent_id":7,"ends":["c","a"]}],
              "faces":[{"id":"f","persistent_id":1,"outer":["a","b","c"]}]"#),
        |m| {
            m.add_face(ROOT, &POINTS, &[]).unwrap();
        },
    );
}

/// The vertices of two edges added one after the other, the second from the
/// end of the first, and the edges, each with the id `add_edge` gives: it
/// numbers an edge before the next call's vertex.
const CHAIN_VERTICES: &str = r#"[{"id":"a","persistent_id":1,"point":[0,0,0]},
    {"id":"b","persistent_id":2,"point":[10,0,0]},
    {"id":"c","persistent_id":4,"point":[0,10,0]}]"#;

#[test]
fn a_curve() {
    let lists = format!(
        r#""vertices":{CHAIN_VERTICES},
           "edges":[{{"id":"e0","persistent_id":3,"ends":["a","b"],"curve":"k"}},
             {{"id":"e1","persistent_id":5,"ends":["b","c"],"curve":"k"}}],
           "curves":[{{"id":"k"}}]"#
    );
    same_as(&run(&lists), |m| {
        let edges = [
            m.add_edge(ROOT, POINTS[0], POINTS[1]).unwrap(),
            m.add_edge(ROOT, POINTS[1], POINTS[2]).unwrap(),
        ];
        m.add_curve(ROOT, &edges, None).unwrap();
    });
}

fn quarter() -> CurveArc {
    let mut arc = CurveArc::default();
    arc.normal = [0., 0., 1.];
    arc.x_axis = [10., 0., 0.];
    arc.y_axis = [0., 10., 0.];
    arc.radius = 10.;
    arc.end_rad = std::f64::consts::FRAC_PI_2;
    arc
}

/// One edge from (10, 0) to (0, 10) on a quarter circle about the origin.
/// `ids` gives each element the id the calls give it.
fn arc_lists(ids: bool) -> String {
    let end = std::f64::consts::FRAC_PI_2;
    let id = |n: u32| match ids {
        true => format!(r#""persistent_id":{n},"#),
        false => String::new(),
    };
    let (a, b, e, k) = (id(1), id(2), id(3), id(4));
    format!(
        r#""vertices":[{{"id":"a",{a}"point":[10,0,0]}},{{"id":"b",{b}"point":[0,10,0]}}],
           "edges":[{{"id":"e",{e}"ends":["a","b"],"curve":"k"}}],
           "curves":[{{"id":"k",{k}"arc":{{"center":[0,0,0],"normal":[0,0,1],
             "x_axis":[10,0,0],"y_axis":[0,10,0],"radius":10,
             "start_rad":0,"end_rad":{end}}}}}]"#
    )
}

fn add_arc(m: &mut Model) -> skpwright::EdgeId {
    let edge = m.add_edge(ROOT, [10., 0., 0.], [0., 10., 0.]).unwrap();
    m.add_curve(ROOT, &[edge], Some(quarter())).unwrap();
    edge
}

#[test]
fn an_arc() {
    same_as(&run(&arc_lists(false)), |m| {
        add_arc(m);
    });
}

#[test]
fn a_text() {
    same_as(
        r#""texts":[{"id":"t","content":"T","anchor":{"type":"point","value":[1,2,3]}}]"#,
        |m| {
            let at = Anchor::Point([1., 2., 3.]);
            m.add_text(ROOT, "T", at, TextData::default()).unwrap();
        },
    );
}

#[test]
fn a_dimension() {
    same_as(
        r#""dimensions":[{"id":"d","start":{"type":"point","value":[0,0,0]},
            "end":{"type":"point","value":[10,0,0]}}]"#,
        |m| {
            let (a, b) = (Anchor::Point(POINTS[0]), Anchor::Point(POINTS[1]));
            m.add_dimension(ROOT, a, b, DimensionData::default())
                .unwrap();
        },
    );
}

#[test]
fn a_radial_dimension() {
    let members = format!(
        r#"{},"radial_dimensions":[{{"id":"r","edge":"e"}}]"#,
        run(&arc_lists(true))
    );
    same_as(&members, |m| {
        let edge = add_arc(m);
        m.add_radial_dimension(ROOT, edge, RadialDimensionData::default())
            .unwrap();
    });
}

#[test]
fn a_snap() {
    same_as(r#""snaps":[{"id":"s"}]"#, |m| {
        m.add_snap(None, SnapData::default()).unwrap();
    });
}

/// `add_snap` makes no run for a snap of the model's own; the model is
/// written and read back with it all the same.
#[test]
fn a_root_snap_without_a_root_run_is_written_and_read() {
    let mut m = Model::new();
    m.add_snap(None, SnapData::default()).unwrap();
    assert_eq!(m.geometry_run_count(), 0);
    let written = m.to_bytes(&WriteOptions::new()).unwrap();
    assert_eq!(written.notes, []);
    skpwright::verify(&written.bytes).unwrap();
    let back = Model::parse(&written.bytes).unwrap();
    assert_eq!(back.diagnostics(), []);
    let snap = back.snaps().next().expect("the snap");
    assert_eq!(back.snaps().count(), 1);
    assert!(back.snap(snap).unwrap().definition().is_none());
}

#[test]
fn a_procedure() {
    same_as(
        r#""definitions":[{"id":"d","name":"D","kind":"component"}],
           "procedures":[{"id":"p","definition":"d"}],
           "model":{"procedure_kinds":[{"name":"","description":""}]}"#,
        |m| {
            let d = m.add_definition("D", DefinitionKind::Component).unwrap();
            m.add_procedure(d, ProcedureData::default()).unwrap();
        },
    );
}

#[test]
fn a_relationship() {
    let lists = format!(
        r#""vertices":{CHAIN_VERTICES},
           "edges":[{{"id":"e0","persistent_id":3,"ends":["a","b"]}},
             {{"id":"e1","persistent_id":5,"ends":["b","c"]}},
             {{"id":"e2","persistent_id":6,"ends":["c","a"]}}],
           "relationships":[["e0","e1"]]"#
    );
    same_as(&run(&lists), |m| {
        let edges: Vec<_> = (0..3)
            .map(|i| m.add_edge(ROOT, POINTS[i], POINTS[(i + 1) % 3]).unwrap())
            .collect();
        m.add_relationship(ROOT, edges[0].into(), edges[1].into())
            .unwrap();
    });
}

/// `add_image` makes a definition with its square, the material painted on
/// both sides of it, and the placement; the ids are those it gives.
#[test]
fn an_image() {
    let members = format!(
        r#""materials":[{{"id":"m","name":"Image",
             "texture":{{"image":"{PNG_TEXT}","size":[2,3]}}}}],
           "definitions":[{{"id":"d","name":"Image","kind":"image"}}],
           "geometry":[{{"within":"root","images":
               [{{"id":"i","persistent_id":10,"definition":"d","transform":{IDENTITY}}}]}},
             {{"within":"d",
               "vertices":[{{"id":"a","persistent_id":1,"point":[0,0,0]}},
                 {{"id":"b","persistent_id":2,"point":[2,0,0]}},
                 {{"id":"c","persistent_id":3,"point":[2,3,0]}},
                 {{"id":"e","persistent_id":4,"point":[0,3,0]}}],
               "edges":[{{"id":"e0","persistent_id":5,"ends":["a","b"]}},
                 {{"id":"e1","persistent_id":6,"ends":["b","c"]}},
                 {{"id":"e2","persistent_id":7,"ends":["c","e"]}},
                 {{"id":"e3","persistent_id":8,"ends":["e","a"]}}],
               "faces":[{{"id":"f","persistent_id":9,"outer":["a","b","c","e"],
                 "front_material":"m","back_material":"m"}}]}}]"#
    );
    same_as(&members, |m| {
        m.add_image(ROOT, PNG.to_vec(), [2., 3.], Transform::IDENTITY)
            .unwrap();
    });
}

/// Without `geometry` a document has the runs the calls make: one for the
/// model's own entities where one of them, a snap excepted, is given, then one for each
/// definition. A `geometry` that is given is taken as it is.
#[test]
fn absent_geometry() {
    let runs = |members: &str| {
        let loaded = Model::from_json(&doc(members)).unwrap().model;
        let written: serde_json::Value = serde_json::from_str(&loaded.to_json()).unwrap();
        let runs = written["geometry"].as_array().expect("geometry is written");
        runs.iter()
            .map(|r| r["within"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let definitions = r#""definitions":[{"id":"d","name":"D","kind":"component"},
        {"id":"e","name":"E","kind":"group"}]"#;
    let guide = r#""guides":[{"id":"g","point":[1,2,3],"direction":[0,0,1]}]"#;
    let of_both = ["definition:0", "definition:1"];

    assert_eq!(runs(r#""materials":[]"#), Vec::<String>::new());
    assert_eq!(runs(definitions), of_both);
    assert_eq!(runs(guide), ["root"]);
    // `add_snap` makes no run.
    assert_eq!(runs(r#""snaps":[{"id":"s"}]"#), Vec::<String>::new());
    assert_eq!(
        runs(&format!("{definitions},{guide}")),
        ["root", of_both[0], of_both[1]]
    );
    assert_eq!(
        runs(&format!(r#"{definitions},{guide},"geometry":[]"#)),
        Vec::<String>::new()
    );
}

/// A placement that leaves out `is_group` takes the kind of its definition.
/// Many definitions and many such placements of the last one load within the
/// bound: the lookup is logarithmic, not a scan of the links per placement.
#[test]
fn a_missing_group_flag_is_found_without_a_scan() {
    const N: usize = 400_000;
    let definitions: Vec<String> = (0..N)
        .map(|i| {
            let kind = if i + 1 == N { "group" } else { "component" };
            format!(r#"{{"id":"d{i}","name":"D{i}","kind":"{kind}"}}"#)
        })
        .collect();
    let instances: Vec<String> = (0..N)
        .map(|i| {
            format!(
                r#"{{"id":"i{i}","definition":"d{}","transform":{IDENTITY}}}"#,
                N - 1
            )
        })
        .collect();
    let text = doc(&format!(
        r#""definitions":[{}],"geometry":[{{"within":"root","instances":[{}]}}]"#,
        definitions.join(","),
        instances.join(",")
    ));

    let started = std::time::Instant::now();
    let loaded = Model::from_json(&text)
        .unwrap_or_else(|e| panic!("{e}"))
        .model;
    let elapsed = started.elapsed();

    let placed: Vec<_> = loaded.instances(ROOT).collect();
    assert_eq!(placed.len(), N);
    assert!(placed
        .iter()
        .all(|&id| loaded.instance(id).is_some_and(|i| i.is_group())));
    assert!(
        elapsed < std::time::Duration::from_secs(25),
        "loading {N} definitions and placements took {elapsed:?}"
    );
}

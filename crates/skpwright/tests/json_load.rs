//! Loading hand-written JSON (design D3, D4; rulings C1, C2, C9): what a
//! document may leave out, what is refused and with which path, and what
//! loads as held.

mod json_support;

use json_support::corpus_bytes;
#[path = "json_support/doc.rs"]
mod hand;

use hand::*;
use skpwright::{
    Entities, ErrorKind, FaceId, FaceTexture, FindingKind, JsonOptions, Model, NoteKind, Release,
    WriteEnv, WriteOptions,
};

fn point_of(m: &Model) -> Vec<[f64; 3]> {
    let face = m.faces(Entities::Root).next().expect("a face");
    m.face(face).unwrap().outer().points().collect()
}

#[test]
fn one_material_one_layer_one_face_with_only_the_required_keys() {
    let text = doc(&format!(
        r#""materials":[{RED}],"layers":[{WALLS}],{}"#,
        run(RING)
    ));
    let loaded = Model::from_json(&text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(loaded.notes, []);
    let m = &loaded.model;

    let materials: Vec<_> = m.materials().map(|id| m.material(id).unwrap()).collect();
    assert_eq!(materials.len(), 1);
    assert_eq!(materials[0].name(), "Red");
    let color = materials[0].color();
    assert_eq!([color.r, color.g, color.b, color.a], [200, 30, 30, 255]);
    let layers: Vec<_> = m
        .layers()
        .map(|id| m.layer(id).unwrap().name().to_string())
        .filter(|n| n != "Layer0")
        .collect();
    assert_eq!(layers, ["Walls"]);

    assert_eq!(m.faces(Entities::Root).count(), 1);
    assert_eq!(point_of(m), [[0., 0., 0.], [10., 0., 0.], [0., 10., 0.]]);
    let face = m.faces(Entities::Root).next().unwrap();
    let view = m.face(face).unwrap();
    assert!(view.front_material().is_none() && view.back_material().is_none());
    assert_eq!(view.holes().count(), 0);

    // The label map gives the handle of the entity made for each label.
    assert_eq!(loaded.handle("f"), Some(face.to_string().as_str()));
    assert_eq!(
        loaded.handle("red"),
        Some(m.materials().next().unwrap().to_string().as_str())
    );
    assert_eq!(loaded.handle("nothing"), None);
}

#[test]
fn a_document_with_no_source_is_a_model_built_in_code() {
    let m = load(&doc(&format!(r#""materials":[{RED}]"#)));
    let new = Model::new();
    assert_eq!(m.container(), new.container());
    assert_eq!(m.version(), "");
    assert_eq!(m.release(), None);
    assert_eq!(m.revision(), None);
    assert_eq!(m.guid(), new.guid());
    assert_eq!(m.diagnostics(), []);
    assert!(!m.read_in_part());
    m.to_bytes(&WriteOptions::new()).expect("written");
}

fn built_box() -> Model {
    let mut m = Model::new();
    let p = |x: f64, y: f64, z: f64| [x * 10.0, y * 10.0, z * 10.0];
    for ring in [
        [p(0., 0., 0.), p(0., 1., 0.), p(1., 1., 0.), p(1., 0., 0.)],
        [p(0., 0., 1.), p(1., 0., 1.), p(1., 1., 1.), p(0., 1., 1.)],
        [p(0., 0., 0.), p(1., 0., 0.), p(1., 0., 1.), p(0., 0., 1.)],
        [p(1., 0., 0.), p(1., 1., 0.), p(1., 1., 1.), p(1., 0., 1.)],
        [p(1., 1., 0.), p(0., 1., 0.), p(0., 1., 1.), p(1., 1., 1.)],
        [p(0., 1., 0.), p(0., 0., 0.), p(0., 0., 1.), p(0., 1., 1.)],
    ] {
        m.add_face(Entities::Root, &ring, &[]).unwrap();
    }
    m
}

fn written(m: &Model) -> Vec<u8> {
    let options = WriteOptions::new().env(WriteEnv::new(0, 0)).unchecked();
    m.to_bytes(&options).unwrap().bytes
}

/// Also: the loaded model counts as changed, so its meshes are those of the
/// built one.
#[test]
fn a_built_model_comes_back_from_its_json() {
    let m = built_box();
    let json = m.to_json();
    let loaded = load(&json);
    assert_eq!(loaded.to_json(), json);
    assert_eq!(written(&loaded), written(&m));
    assert_eq!(loaded.mesh_json().unwrap(), m.mesh_json().unwrap());
}

#[test]
fn a_model_with_no_byte_value_loads_under_binary_false() {
    let mut options = JsonOptions::default();
    options.binary = false;
    options.carried = false;
    let m = load(&doc(&format!(
        r#""materials":[{RED}],"layers":[{WALLS}],{}"#,
        run(RING)
    )));
    let text = m.to_json_with(&options);
    assert!(!text.contains("omitted"), "{text}");
    assert_eq!(point_of(&load(&text)), point_of(&m));
}

#[test]
fn the_default_options_are_those_of_to_json() {
    let o = JsonOptions::default();
    assert!(o.binary && o.carried);
    let m = Model::parse(&corpus_bytes("2017/box.skp")).unwrap();
    assert_eq!(m.to_json_with(&o), m.to_json());
}

#[test]
fn every_placement_of_a_face_and_an_edge_comes_back() {
    let mut m = built_box();
    let placement = |shift: f64| {
        let mut t = FaceTexture::identity();
        t.front[6] = shift;
        t
    };
    let face: FaceId = m.faces(Entities::Root).next().unwrap();
    let edge = m.edges(Entities::Root).next().unwrap();
    let on_face = vec![placement(1.0), placement(2.0), placement(3.0)];
    let on_edge = vec![placement(4.0), placement(5.0)];
    m.face_mut(face).unwrap().set_textures(on_face).unwrap();
    m.edge_mut(edge).unwrap().set_textures(on_edge).unwrap();

    let json = m.to_json();
    assert!(json.contains("\"textures\""), "{json:.200}");
    assert!(!json.contains("\"texture\":"), "one key holds them all");
    let back = load(&json);
    let first = |m: &Model| {
        let face = m.faces(Entities::Root).next().unwrap();
        let edge = m.edges(Entities::Root).next().unwrap();
        let bits = |t: &[FaceTexture]| t.iter().map(|t| t.front).collect::<Vec<_>>();
        (
            bits(m.face(face).unwrap().textures()),
            bits(m.edge(edge).unwrap().textures()),
        )
    };
    assert_eq!(first(&back), first(&m));
    assert_eq!(written(&back), written(&m));
}

#[test]
fn a_name_that_many_placements_share_is_written_once() {
    let mut m = Model::new();
    let name = "shared-definition-name".repeat(50);
    let part = m
        .add_definition(&name, skpwright::DefinitionKind::Component)
        .unwrap();
    for i in 0..200 {
        let at = skpwright::Transform::translation([f64::from(i), 0.0, 0.0]);
        m.add_instance(Entities::Root, part, at).unwrap();
    }
    assert_eq!(m.to_json().matches(&name).count(), 1);
}

#[test]
fn a_value_that_is_not_finite_is_a_string() {
    for (text, want) in [
        ("NaN", f64::NAN),
        ("Infinity", f64::INFINITY),
        ("-Infinity", f64::NEG_INFINITY),
    ] {
        let vertices = format!(r#"[{{"id":"a","point":["{text}",0,0]}}]"#);
        let json = doc(&format!(
            r#""geometry":[{{"within":"root","vertices":{vertices}}}]"#
        ));
        let m = load(&json);
        let v = m.vertices(Entities::Root).next().unwrap();
        let x = m.point(v).unwrap()[0];
        assert!(x == want || (x.is_nan() && want.is_nan()), "{x}");
        let again = m.to_json();
        assert!(again.contains(&format!("\"{text}\"")), "{again}");
    }
}

/// A NaN of other bits than the usual one keeps them (ruling B6.7).
#[test]
fn a_nan_keeps_its_bits() {
    for bits in [0x7ff8_0000_0000_0001_u64, 0xfff8_0000_0000_0000] {
        let text = format!("NaN:{bits:x}");
        let vertices = format!(r#"[{{"id":"a","point":["{text}",0,0]}}]"#);
        let json = doc(&format!(
            r#""geometry":[{{"within":"root","vertices":{vertices}}}]"#
        ));
        let m = load(&json);
        let v = m.vertices(Entities::Root).next().unwrap();
        assert_eq!(m.point(v).unwrap()[0].to_bits(), bits);
        let again = m.to_json();
        assert!(again.contains(&format!("\"{text}\"")), "{again}");
        assert_eq!(load(&again).to_json(), again);
    }
    // A single, in a dictionary's value.
    let json = doc(r#""attributes":[{"owner":"model","dictionaries":[
        {"name":"d","entries":[{"key":"k","value":{"type":"float","value":"NaN:ffc00001"}}]}]}]"#);
    let m = load(&json);
    let held = m.attributes(skpwright::OwnerId::Model);
    let skpwright::Value::Float(x) = held[0].entries[0].1 else {
        panic!("{:?}", held[0].entries);
    };
    assert_eq!(x.to_bits(), 0xffc0_0001);
    assert!(m.to_json().contains("\"NaN:ffc00001\""));
}

#[test]
fn what_is_not_a_document_of_schema_1_is_refused() {
    // The document itself is at "/".
    refused("", "/: ");
    refused("{", "/: ");
    refused("[]", "/: ");
    refused("{}", "/: ");
    refused(r#"{"skpwright":{"schema":2}}"#, "/skpwright/schema");
    refused(r#"{"skpwright":{"schema":"1"}}"#, "/skpwright/schema");
}

#[test]
fn an_unknown_key_is_refused_with_its_path() {
    refused(&doc(r#""materialz":[]"#), "/materialz");
    let color = r#"{"r":1,"g":2,"b":3,"a":4}"#;
    refused(
        &doc(&format!(
            r#""materials":[{{"id":"m","name":"M","color":{color},"colour":1}}]"#
        )),
        "/materials/0/colour",
    );
    refused(
        &doc(r#""materials":[{"id":"m","name":"M","color":{"r":1,"g":2,"b":3,"a":4,"x":5}}]"#),
        "/materials/0/color/x",
    );
    refused(
        &doc(&run(r#""outer":["a","b","c"],"holes":[],"front":1"#)),
        "/geometry/0/faces/0/front",
    );
}

#[test]
fn a_repeated_label_is_refused_with_its_path() {
    let layer = r#"{"id":"red","name":"L"}"#;
    refused(
        &doc(&format!(r#""materials":[{RED},{RED}]"#)),
        "/materials/1",
    );
    // Unique in the document, not only in its list.
    let text = doc(&format!(r#""materials":[{RED}],"layers":[{layer}]"#));
    refused(&text, "/layers/0");
}

#[test]
fn a_reserved_label_is_refused() {
    for id in ["root", "model", "materials", "scene_rendering:3"] {
        refused(
            &doc(&format!(r#""layers":[{{"id":"{id}","name":"L"}}]"#)),
            "/layers/0/id",
        );
    }
}

#[test]
fn a_reference_to_no_label_or_the_wrong_kind_is_refused() {
    for target in ["nothing", "walls"] {
        let face = format!(r#"{RING},"front_material":"{target}""#);
        refused(
            &doc(&format!(
                r#""materials":[{RED}],"layers":[{WALLS}],{}"#,
                run(&face)
            )),
            "/geometry/0/faces/0/front_material",
        );
    }
    refused(
        &doc(&run(r#""outer":["a","b","z"],"holes":[]"#)),
        "/geometry/0/faces/0/outer",
    );
}

#[test]
fn a_stored_number_that_names_nothing_loads() {
    let face = format!(r#"{RING},"front_material":{{"raw":999}}"#);
    let m = load(&doc(&run(&face)));
    let f = m.faces(Entities::Root).next().unwrap();
    assert!(m.face(f).unwrap().front_material().is_none());
    assert!(m.to_json().contains("\"raw\""));
}

#[test]
fn a_value_of_the_wrong_type_is_refused_with_its_path() {
    let material = r#"{"id":"m","name":5,"color":{"r":1,"g":2,"b":3,"a":4}}"#;
    refused(
        &doc(&format!(r#""materials":[{material}]"#)),
        "/materials/0/name",
    );
    let material = r#"{"id":"m","name":"M","color":{"r":256,"g":2,"b":3,"a":4}}"#;
    refused(
        &doc(&format!(r#""materials":[{material}]"#)),
        "/materials/0/color/r",
    );
    refused(&doc(r#""materials":{}"#), "/materials");
    refused(&doc(r#""carried":5"#), "/carried");
}

#[test]
fn an_omitted_byte_value_is_refused_with_its_path() {
    refused(
        &doc(r#""model":{"thumbnail":{"omitted":4}}"#),
        "/model/thumbnail",
    );
    refused(&doc(r#""carried":{"omitted":40}"#), "/carried");
}

#[test]
fn deleting_an_element_that_is_referred_to_fails_the_load() {
    let face = format!(r#"{RING},"front_material":"red""#);
    load(&doc(&format!(r#""materials":[{RED}],{}"#, run(&face))));
    refused(&doc(&run(&face)), "/geometry/0/faces/0/front_material");
}

/// Content the API calls refuse or change loads as held; `validate` reports
/// it and the write gate applies.
#[test]
fn content_the_api_would_change_loads_as_held() {
    let layers = r#""layers":[{"id":"x","name":"A"},{"id":"y","name":"A"}]"#;
    let m = load(&doc(layers));
    let names: Vec<_> = m
        .layers()
        .map(|id| m.layer(id).unwrap().name().to_string())
        .filter(|n| n != "Layer0")
        .collect();
    assert_eq!(names, ["A", "A"]);
    // The stream release is the one that changes a repeated layer name.
    gated(&m, FindingKind::DuplicateName, Release::R2017);

    let edges = r#"[{"id":"e0","ends":["a","b"]},{"id":"e1","ends":["b","c"]},
        {"id":"e2","ends":["c","a"]}]"#;
    let triangle = |points: [&str; 3]| {
        let [a, b, c] = points;
        doc(&format!(
            r#""geometry":[{{"within":"root",
                "vertices":[{{"id":"a","point":{a}}},{{"id":"b","point":{b}}},
                  {{"id":"c","point":{c}}}],
                "edges":{edges},"faces":[{{"id":"f",{RING}}}]}}]"#
        ))
    };
    let m = load(&triangle(["[0,0,0]", "[10,0,0]", "[0,10,0]"]));
    assert_eq!(m.validate(), [], "a triangle with its edges is sound");

    let m = load(&triangle(["[0,0,0]", "[5,0,0]", "[10,0,0]"]));
    assert_eq!(m.faces(Entities::Root).count(), 1);
    gated(&m, FindingKind::FaceWithoutArea, Release::R2017);

    // A face whose sides are no edges loads too.
    let vertices = r#"[{"id":"a","point":[0,0,0]},{"id":"b","point":[0,0,0]},
        {"id":"c","point":[0,0,0]}]"#;
    let bare = load(&doc(&format!(
        r#""geometry":[{{"within":"root","vertices":{vertices},
            "faces":[{{"id":"f",{RING}}}]}}]"#
    )));
    assert_eq!(bare.vertices(Entities::Root).count(), 3);
    assert_eq!(bare.faces(Entities::Root).count(), 1);
    assert!(kinds(&bare).contains(&FindingKind::Unwritable));

    let m = load(&triangle(["[0,0,0]", "[0,0,0]", "[0,0,0]"]));
    assert_eq!(m.vertices(Entities::Root).count(), 3);
    assert_eq!(m.faces(Entities::Root).count(), 1);
    // Both releases keep coincident vertices, so a write notes nothing.
    assert!(kinds(&m).contains(&FindingKind::CoincidentVertices));
    gated(&m, FindingKind::FaceWithoutArea, Release::R2017);

    let identity = "[1,0,0,0,1,0,0,0,1,0,0,0,1]";
    let loop_ = doc(&format!(
        r#""definitions":[{{"id":"d","name":"D","kind":"component"}}],
           "geometry":[{{"within":"d","instances":
             [{{"id":"i","definition":"d","transform":{identity}}}]}}]"#
    ));
    let m = load(&loop_);
    let d = m.definitions().next().unwrap();
    let i = m.instances(Entities::Definition(d)).next().unwrap();
    assert_eq!(m.instance(i).unwrap().definition(), Some(d));
    assert!(kinds(&m).contains(&FindingKind::SelfPlacement));
    // SketchUp refuses such a file, so the write does.
    for release in [Release::R2017, Release::LATEST] {
        let options = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(0, 0));
        let e = m.to_bytes(&options).expect_err("written");
        assert_eq!(e.kind(), ErrorKind::InvalidModel, "{e}");
    }
}

fn kinds(m: &Model) -> Vec<FindingKind> {
    m.validate().iter().map(|f| f.kind).collect()
}

/// `validate` reports `kind`, and a checked write of `release`, which
/// changes such content, notes it.
fn gated(m: &Model, kind: FindingKind, release: Release) {
    assert!(kinds(m).contains(&kind), "{kind:?}: {:?}", m.validate());
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0, 0));
    let written = m.to_bytes(&options).unwrap_or_else(|e| panic!("{e}"));
    let want = NoteKind::SketchUpAlters(kind);
    assert!(
        written.notes.iter().any(|n| n.kind() == want),
        "{kind:?}: {:?}",
        written.notes
    );
}

#[test]
fn a_dictionary_is_one_of_a_list_by_owner() {
    let m = load(&doc(r#""attributes":[{"owner":"model","dictionaries":[
            {"name":"d","entries":[{"key":"k","value":{"type":"int","value":7}}]}]}]"#));
    let held = m.attributes(skpwright::OwnerId::Model);
    let found = held.iter().find(|d| d.name == "d").expect("the dictionary");
    assert_eq!(found.entries, [("k".to_string(), skpwright::Value::Int(7))]);
}

#[test]
fn the_error_of_a_load_is_not_that_of_a_file() {
    let e = Model::from_json("not JSON").expect_err("loaded");
    assert_eq!(e.kind(), ErrorKind::InvalidInput);
}

/// A document without `links` or `map_index` gets those of one `add_*` call
/// per element (rulings C2).
#[cfg(feature = "unstable")]
#[test]
fn the_links_left_out_are_those_of_the_add_calls() {
    let blue = r#"{"id":"blue","name":"Blue","color":{"r":0,"g":0,"b":255,"a":255}}"#;
    let text = doc(&format!(
        r#""materials":[{RED},{blue}],"layers":[{WALLS}],
           "definitions":[{{"id":"d","name":"D","kind":"component"}}]"#
    ));
    let mut built = Model::new();
    let color = skpwright::Color::new;
    built.add_material("Red", color(200, 30, 30, 255)).unwrap();
    built.add_material("Blue", color(0, 0, 255, 255)).unwrap();
    built.add_layer("Walls").unwrap();
    built
        .add_definition("D", skpwright::DefinitionKind::Component)
        .unwrap();
    let links = |m: &Model| {
        let raw = m.as_raw();
        let maps: Vec<_> = raw.definitions.iter().map(|d| d.map_index).collect();
        let layers: Vec<_> = raw.layer_links.clone();
        (
            raw.material_links.clone(),
            layers,
            raw.definition_links.clone(),
            maps,
        )
    };
    assert_eq!(links(&load(&text)), links(&built));
}

/// A key is the text it stands for, however it is spelled.
#[test]
fn a_key_given_twice_in_two_spellings_is_refused() {
    for (text, path) in [
        (
            r#"{"skpwright":{"schema":2,"\u0073chema":1}}"#,
            "/skpwright/schema",
        ),
        (
            r#"{"skpwright":{"schema":1},"skpwrigh\u0074":{"schema":1}}"#,
            "/skpwright",
        ),
        (r#"{"skpwright":{"schema":1},"a\/b":1,"a/b":1}"#, "/a~1b"),
        (
            r#"{"skpwright":{"schema":1},"\ud83d\ude00":1,"😀":1}"#,
            "/😀",
        ),
    ] {
        let e = Model::from_json(text).map(drop).expect_err(text);
        assert_eq!(
            e.to_string(),
            format!("{path}: the key is given twice"),
            "{text}"
        );
    }
    // Two keys that differ only in their escapes are two keys, and an
    // escape alone changes nothing.
    let text = r#"{"skpwrigh\u0074":{"schema":1},"materials":[{"id":"r","nam\u0065":"Red","color":{"r":1,"g":2,"b":3,"a":255}}]}"#;
    let m = load(text);
    assert_eq!(
        m.material(m.materials().next().unwrap()).unwrap().name(),
        "Red"
    );
    let e = Model::from_json(r#"{"skpwright":{"schema":1},"\\n":1,"\n":1}"#);
    assert!(!e
        .map(drop)
        .expect_err("loaded")
        .to_string()
        .contains("twice"));
}

/// The bytes left out are named by their first place in the document in any
/// spelling of the key.
#[test]
fn bytes_left_out_are_found_under_an_escaped_key() {
    let text = doc(
        r#""scenes":[{"id":"s","name":"S","thumbnail":{"\u006fmitted":3}}],
           "classifications":[{"id":"c","name":"C","data":{"omitted":3}}]"#,
    );
    let e = Model::from_json(&text).map(drop).expect_err("loaded");
    assert!(
        e.to_string().starts_with("/scenes/0/thumbnail: the bytes"),
        "{e}"
    );
}

/// The id `text` gives a guide point that has none.
fn minted(text: &str) -> u32 {
    let loaded = Model::from_json(text).unwrap_or_else(|e| panic!("{e}"));
    let m = &loaded.model;
    let point = m
        .guide_points(Entities::Root)
        .find(|p| loaded.handle("new") == Some(p.to_string().as_str()))
        .expect("the point");
    m.guide_point(point).unwrap().persistent_id()
}

/// Ruling B7.2: an id nothing else has, whatever holds the others.
#[test]
fn a_minted_id_is_past_the_ids_of_what_is_no_entity() {
    const POINT: &str = r#"{"id":"new","point":[1,1,1]}"#;
    let root = format!(r#""geometry":[{{"within":"root","guide_points":[{POINT}]}}]"#);
    let side = |list: &str| format!(r#""model":{{"side_lists":{{{list}}}}},{root}"#);
    let mark = r#"{"name":"W","persistent_id":70}"#;
    let mut documents = vec![
        format!(
            r#""materials":[{{"id":"m","name":"M","color":{{"r":1,"g":2,"b":3,"a":255}},"persistent_id":70}}],{root}"#
        ),
        format!(r#""layers":[{{"id":"l","name":"L","color_material_persistent_id":70}}],{root}"#),
        format!(
            r#""scenes":[{{"id":"s","name":"S","match_photo":{{"persistent_id":70}}}}],{root}"#
        ),
        format!(r#""styles":[{{"id":"s","name":"S","watermarks":[{mark}]}}],{root}"#),
        format!(
            r#""definitions":[{{"id":"d","name":"D","kind":"component"}}],
               "procedures":[{{"id":"p","definition":"d","results":[{{"persistent_id":70,"definition":"d",
                   "transform":[1,0,0,0,1,0,0,0,1,0,0,0,1]}}]}}],{root}"#
        ),
        format!(
            r#""geometry":[{{"within":"root","vertices":[{{"id":"v","point":[0,0,0]}}],
               "guide_points":[{POINT}],"stored":{{"vertex_pids":[70,3]}}}}]"#
        ),
        side(r#""layers":[[0,[3,70]]]"#),
        side(r#""watermarks":[["12345",70]]"#),
    ];
    for list in [
        "materials",
        "styles",
        "scenes",
        "definitions",
        "fonts",
        "layer_folders",
        "line_styles",
        "photos",
        "environments",
        "hatch_patterns",
    ] {
        documents.push(side(&format!(r#""{list}":[[0,3],[1,70]]"#)));
    }
    for text in documents {
        assert_eq!(minted(&doc(&text)), 71, "{text}");
    }
}

/// A vertex whose id is under `stored` is named by that id.
#[test]
fn a_label_of_a_vertex_gives_the_id_stored_for_it() {
    let text = doc(r#""geometry":[{"within":"root",
            "vertices":[{"id":"v","point":[0,0,0]},{"id":"w","point":[1,0,0]}],
            "relationships":[["v","w"]],"stored":{"vertex_pids":[5,9,11]}}]"#);
    let json = load(&text).to_json();
    assert!(
        json.contains(r#""relationships":[["vertex:root/0","vertex:root/1"]]"#),
        "{json}"
    );
    assert_eq!(load(&json).to_json(), json);
}

/// The ids under `stored` can be fewer than the vertices, or 0.
#[test]
fn a_label_of_a_vertex_without_a_stored_id_is_refused_as_that() {
    const WHY: &str = "the vertex has no persistent id; stored.vertex_pids, if present, \
                       replaces the persistent_id of every vertex";
    for ids in ["[5]", "[5,0]"] {
        let text = |scenes: &str, more: &str| {
            doc(&format!(
                r#""scenes":[{{"id":"s","name":"S"{scenes}}}],
                   "layers":[{WALLS}],
                   "geometry":[{{"within":"root",
                       "vertices":[{{"id":"v","point":[0,0,0]}},{{"id":"w","point":[1,0,0]}}]
                       {more},"stored":{{"vertex_pids":{ids}}}}}]"#
            ))
        };
        load(&text("", ""));
        refused(
            &text("", r#","relationships":[["v","w"]]"#),
            &format!("/geometry/0/relationships/0/1: {WHY}"),
        );
        refused(
            &text(r#","hidden_entities":["w"]"#, ""),
            &format!("/scenes/0/hidden_entities/0: {WHY}"),
        );
        // What has no persistent id of its kind is still named as that.
        refused(
            &text("", r#","relationships":[["v","walls"]]"#),
            "/geometry/0/relationships/0/1: a layer cannot be named here",
        );
    }
    // The ids under `stored` replace a vertex's own, also where they are too
    // few or hold 0.
    for ids in ["[]", "[0]"] {
        refused(
            &doc(&format!(
                r#""geometry":[{{"within":"root",
                    "vertices":[{{"id":"v","point":[0,0,0],"persistent_id":7}}],
                    "relationships":[["v"]],"stored":{{"vertex_pids":{ids}}}}}]"#
            )),
            &format!("/geometry/0/relationships/0/0: {WHY}"),
        );
    }
    // A vertex can give 0 itself, with nothing under `stored`.
    refused(
        &doc(r#""geometry":[{"within":"root",
                "vertices":[{"id":"v","point":[0,0,0],"persistent_id":0}],
                "relationships":[["v"]]}]"#),
        &format!("/geometry/0/relationships/0/0: {WHY}"),
    );
}

/// A vertex of another geometry element is refused as that, with an id or
/// without.
#[test]
fn a_label_of_a_vertex_of_another_element_is_refused_as_that() {
    for id in [0, 7] {
        refused(
            &doc(&format!(
                r#""definitions":[{{"id":"d","name":"D","kind":"component"}}],
                   "geometry":[
                       {{"within":"root","vertices":[
                           {{"id":"v","point":[0,0,0],"persistent_id":{id}}}]}},
                       {{"within":"d","vertices":[{{"id":"w","point":[0,0,0]}}],
                         "relationships":[["w","v"]]}}]"#
            )),
            "/geometry/1/relationships/0/1: the vertex is of another geometry element",
        );
    }
}

/// Only a section plane of the geometry element can be its active one.
#[test]
fn the_active_section_plane_is_a_section_plane_of_the_element() {
    let text = |active: &str| {
        doc(&format!(
            r#""layers":[{WALLS}],
               "definitions":[{{"id":"d","name":"D","kind":"component"}}],
               "geometry":[
                   {{"within":"root",
                     "vertices":[{{"id":"v","point":[0,0,0],"persistent_id":5}},
                                 {{"id":"w","point":[1,0,0]}}],
                     "edges":[{{"id":"e","ends":["v","w"]}}],
                     "section_planes":[{{"id":"p","plane":[0,0,1,-3]}},
                                       {{"id":"z","plane":[0,0,1,-4],"persistent_id":0}}],
                     "active_section_plane":{active}}},
                   {{"within":"d","section_planes":[{{"id":"q","plane":[0,0,1,-3]}}]}}]"#
        ))
    };
    let m = load(&text(r#""p""#));
    assert_eq!(
        m.active_section_plane(Entities::Root),
        m.section_planes(Entities::Root).next()
    );
    for (label, why) in [
        ("v", "a vertex cannot be named here"),
        ("e", "a edge cannot be named here"),
        ("walls", "a layer cannot be named here"),
        ("q", "the section plane is of another geometry element"),
        ("z", "the section plane has no persistent id"),
    ] {
        refused(
            &text(&format!("{label:?}")),
            &format!("/geometry/0/active_section_plane: {why}"),
        );
    }
    // The stored id of what is no section plane stays a number.
    let json = load(&text(r#"{"raw":5}"#)).to_json();
    assert!(
        json.contains(r#""active_section_plane":{"raw":5}"#),
        "{json}"
    );
    assert_eq!(load(&json).to_json(), json);
    // So does any other that no section plane of the element has.
    for n in [0, 999, u32::MAX] {
        let json = load(&text(&format!(r#"{{"raw":{n}}}"#))).to_json();
        let held = format!(r#""active_section_plane":{{"raw":{n}}}"#);
        assert!(json.contains(&held), "{n}: {json}");
        assert_eq!(load(&json).to_json(), json);
    }
}

/// A section plane is named as the active one though another entity has its
/// persistent id.
#[test]
fn the_active_section_plane_is_named_beside_an_entity_with_its_id() {
    let json = load(&doc(r#""geometry":[{"within":"root",
            "vertices":[{"id":"v","point":[0,0,0]},{"id":"w","point":[1,0,0]}],
            "edges":[{"id":"e","ends":["v","w"],"persistent_id":5}],
            "section_planes":[{"id":"p","plane":[0,0,1,-3],"persistent_id":5}],
            "active_section_plane":"p"}]"#))
    .to_json();
    assert!(
        json.contains(r#""active_section_plane":"section_plane:root/0""#),
        "{json}"
    );
    assert_eq!(load(&json).to_json(), json);
}

/// Entities without an id are numbered from the gaps once none is left below
/// `u32::MAX`, past every id the document holds.
#[test]
fn entities_are_numbered_from_the_gaps_at_the_top() {
    for top in [u32::MAX - 2, u32::MAX - 1, u32::MAX] {
        let json = load(&doc(&format!(
            r#""geometry":[{{"within":"root","vertices":[
                {{"id":"v","point":[0,0,0],"persistent_id":{top}}},
                {{"id":"w","point":[1,0,0],"persistent_id":1}},
                {{"id":"x","point":[0,1,0]}},{{"id":"y","point":[1,1,0]}}],
               "edges":[{{"id":"e","ends":["x","y"]}}]}}]"#
        )))
        .to_json();
        let ids: Vec<u32> = json
            .split(r#""persistent_id":"#)
            .skip(1)
            .filter_map(|s| s.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok())
            .filter(|&id| id != 0)
            .collect();
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "{top}: {ids:?}");
        assert_eq!(
            ids.iter().filter(|&&id| id == u32::MAX).count(),
            usize::from(top == u32::MAX),
            "{top}: {ids:?}"
        );
        assert!(ids.contains(&2), "{top}: {ids:?}");
    }
}

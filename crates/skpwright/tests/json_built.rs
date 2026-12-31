//! JSON of models made through the API, and what the loader gives a
//! document that leaves its worked-out keys out: what the same `add_*` calls
//! give (C2).

/// The example that writes the committed input of the packages' tests.
#[allow(dead_code)]
#[path = "../examples/acceptance.rs"]
mod acceptance;

use serde_json::Value;
use skpwright::{
    Anchor, Color, DefinitionKind, Entities, FaceId, JsonOptions, Model, OwnerId, Release,
    RenderingOptions, Transform, WriteEnv, WriteOptions,
};

fn bytes(m: &Model, release: Release) -> Vec<u8> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0, 0))
        .unchecked();
    m.to_bytes(&options).unwrap().bytes
}

fn built() -> Model {
    let mut m = Model::new();
    let red = m.add_material("Red", Color::new(255, 0, 0, 255)).unwrap();
    let glass = m.add_material("Glass", Color::new(0, 0, 9, 80)).unwrap();
    let walls = m.add_layer("Walls").unwrap();
    m.add_layer("Roof").unwrap();
    let folder = m.add_layer_folder("Outer", None).unwrap();
    m.add_layer_folder("Inner", Some(folder)).unwrap();
    let square = |z: f64| [[0.1, 0.0, z], [7.3, 0.0, z], [7.3, 3.3, z], [0.1, 3.3, z]];
    let top = Entities::Root;
    let face: FaceId = m.add_face(top, &square(0.0), &[]).unwrap();
    m.face_mut(face)
        .unwrap()
        .set_front_material(Some(red))
        .unwrap();
    m.add_edge(top, [0.0; 3], [0.0, 0.1, 9.7]).unwrap();
    let chair = m
        .add_definition("Chair", DefinitionKind::Component)
        .unwrap();
    m.add_face(Entities::Definition(chair), &square(0.7), &[])
        .unwrap();
    for x in [1.1, 2.7, 333.333] {
        let placed = m
            .add_instance(top, chair, Transform::translation([x, 0.3, 0.0]))
            .unwrap();
        let mut placed = m.instance_mut(placed).unwrap();
        placed.set_name("Placed").unwrap();
        placed.set_layer(walls).unwrap();
        placed.set_material(Some(glass)).unwrap();
    }
    m.add_group(top, "Group", Transform::IDENTITY).unwrap();
    m.add_guide(top, [0.1, 0.2, 0.3], [1.0, 0.0, 0.0], Default::default())
        .unwrap();
    m.add_guide_point(top, [0.1, 0.2, 0.7]).unwrap();
    m.add_section_plane(top, [0.0, 0.0, 1.0, -0.3]).unwrap();
    m.add_polyline(top, &[[0.1, 0.0, 0.0], [0.7, 0.0, 0.0]])
        .unwrap();
    m.add_scene("Scene").unwrap();
    m.add_style("Style", RenderingOptions::default()).unwrap();
    let mut notes = skpwright::Dictionary::new("notes");
    notes.entries = vec![("k".into(), skpwright::Value::Float(0.1))];
    m.set_attributes(OwnerId::from(face), vec![notes]).unwrap();
    m
}

#[test]
fn a_built_model_comes_back_from_its_json() {
    let m = built();
    let json = m.to_json();
    let loaded = Model::from_json(&json).unwrap();
    assert!(loaded.notes.is_empty());
    assert_eq!(loaded.model.to_json(), json);
    for release in [Release::R3, Release::R2017, Release::R2021, Release::LATEST] {
        assert!(
            bytes(&loaded.model, release) == bytes(&m, release),
            "{release:?}"
        );
    }
}

/// `json` without the keys the loader works out.
fn bare(json: &str) -> String {
    let mut doc: Value = serde_json::from_str(json).unwrap();
    let top = doc.as_object_mut().unwrap();
    top.remove("links").unwrap();
    // The default layer comes before those of a document without links.
    let layers = top["layers"].as_array_mut().unwrap();
    assert_eq!(layers.remove(0)["id"], "layer:0");
    for d in top["definitions"].as_array_mut().unwrap() {
        d.as_object_mut().unwrap().remove("map_index").unwrap();
    }
    doc.to_string()
}

#[test]
fn the_links_left_out_are_those_of_the_same_calls() {
    let m = built();
    let mut options = JsonOptions::default();
    options.carried = false;
    let json = m.to_json_with(&options);
    let loaded = Model::from_json(&bare(&json)).unwrap().model;
    let again: Value = serde_json::from_str(&loaded.to_json_with(&options)).unwrap();
    let want: Value = serde_json::from_str(&json).unwrap();
    for key in [
        "links",
        "definitions",
        "layers",
        "materials",
        "instance_rows",
    ] {
        assert_eq!(again.get(key), want.get(key), "{key}");
    }
    assert_eq!(again, want);
}

/// `stored` counts while the key beside it holds the inches it gives.
#[test]
fn an_edited_length_wins_over_its_stored_pair() {
    let mut doc: Value = serde_json::from_str(&built().to_json()).unwrap();
    let run = &mut doc["geometry"][0];
    let count = run["vertices"].as_array().unwrap().len();
    let meters = vec![[1.0, 2.0, 3.0]; count];
    run["stored"] = serde_json::json!({ "vertices": { "meters": meters } });
    run["vertices"][0]["point"] = serde_json::json!([5.5, 6.5, 7.5]);
    // Meters that do not go with the points beside them.
    let pair = serde_json::json!({ "meters": [[1.0, 0.0, 0.0], [2.0, 0.0, 0.0]] });
    run["polylines"][0]["stored"] = serde_json::json!({ "points": pair });
    let m = Model::from_json(&doc.to_string()).unwrap().model;
    let again: Value = serde_json::from_str(&m.to_json()).unwrap();
    let run = &again["geometry"][0];
    assert_eq!(
        run["vertices"][0]["point"],
        serde_json::json!([5.5, 6.5, 7.5])
    );
    assert_eq!(
        run["polylines"][0]["points"],
        doc["geometry"][0]["polylines"][0]["points"]
    );
    assert!(run["polylines"][0].get("stored").is_none());
    assert!(run.get("stored").is_none());
}

/// The same pair where the key holds its inches is kept.
#[test]
fn a_stored_pair_that_fits_is_kept() {
    let mut doc: Value = serde_json::from_str(&built().to_json()).unwrap();
    let line = &mut doc["geometry"][0]["polylines"][0];
    // 3 inches as the other conversion gives them, 3 / 39.37007874015748
    // being 0.0762.
    let meters = 3.0 * 0.0254;
    assert_ne!(meters, 0.0762);
    line["points"] = serde_json::json!([[3.0, 0.0, 0.0], [0.0, 0.0, 0.0]]);
    line["stored"] = serde_json::json!({ "points": {
        "meters": [[meters, 0.0, 0.0], [0.0, 0.0, 0.0]],
        "twin": [
            [[3.0, 0.0, 0.0], [meters, 0.0, 0.0]],
            [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0]]
        ]
    } });
    let m = Model::from_json(&doc.to_string()).unwrap().model;
    let again: Value = serde_json::from_str(&m.to_json()).unwrap();
    let held = &again["geometry"][0]["polylines"][0];
    let pair = &held["stored"]["points"];
    assert_eq!(pair["meters"][0][0].as_f64(), Some(meters));
    assert_eq!(pair["twin"][0][1][0].as_f64(), Some(meters));
    assert_eq!(held["points"][0][0].as_f64(), Some(3.0));
}

fn corpus(name: &str) -> Model {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/");
    Model::parse(&std::fs::read(format!("{root}{name}")).unwrap()).unwrap()
}

/// What a file keeps for its containers goes by their anchors too, so an
/// anchor set through the API must load as the setter left it.
#[test]
fn a_set_anchor_without_a_point_writes_the_same_through_json() {
    for name in ["2017/text.skp", "2026/text.skp"] {
        let read = corpus(name);
        let text = read.texts(Entities::Root).next().unwrap();
        let vertex = read.vertices(Entities::Root).nth(1).unwrap();
        let at_vertex = Anchor::Vertex {
            entity: vertex.into(),
            path: vec![],
        };
        for anchor in [Anchor::None, at_vertex] {
            let mut m = read.clone();
            assert!(read.text(text).unwrap().anchor() != anchor, "{name}");
            m.text_mut(text).unwrap().set_anchor(anchor).unwrap();
            let json = m.to_json();
            let doc: Value = serde_json::from_str(&json).unwrap();
            let held = &doc["texts"][0]["anchor"]["stored"];
            let zero = serde_json::json!({ "point": { "meters": [0, 0, 0] } });
            assert_eq!(held, &zero, "{name}");
            let loaded = Model::from_json(&json).unwrap();
            assert!(loaded.notes.is_empty());
            assert_eq!(loaded.model.to_json(), json);
            for release in [Release::R2017, Release::R2026, Release::LATEST] {
                let options = WriteOptions::new()
                    .release(release)
                    .env(WriteEnv::new(0, 0))
                    .unchecked();
                let direct = m.to_bytes(&options).unwrap();
                let through = loaded.model.to_bytes(&options).unwrap();
                assert!(direct.bytes == through.bytes, "{name} {release:?}");
                assert_eq!(direct.notes, through.notes, "{name} {release:?}");
            }
        }
    }
}

#[test]
fn a_face_of_no_area_without_a_normal_loads() {
    let mut doc: Value = serde_json::from_str(&built().to_json()).unwrap();
    let run = &mut doc["geometry"][0];
    let one = run["vertices"][0]["id"].clone();
    let face = run["faces"][0].as_object_mut().unwrap();
    face.remove("normal").unwrap();
    face["outer"] = Value::Array(vec![one; 3]);
    let m = Model::from_json(&doc.to_string()).unwrap().model;
    let again: Value = serde_json::from_str(&m.to_json()).unwrap();
    assert!(again["geometry"][0]["faces"][0]["normal"].is_array());
}

#[test]
fn the_first_value_left_out_is_named() {
    let mut options = JsonOptions::default();
    options.binary = false;
    let text = corpus("2017/house.skp").to_json_with(&options);
    let e = Model::from_json(&text).unwrap_err().to_string();
    assert!(e.starts_with("/model/thumbnail: "), "{e}");
}

/// The file the generated tests of the packages read is the one the
/// acceptance example writes.
#[test]
fn the_committed_input_is_what_the_acceptance_example_writes() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("acceptance-input");
    std::fs::create_dir_all(&dir).unwrap();
    let model = acceptance::every_kind_and_radial().unwrap();
    acceptance::write_both(&dir, "input-every-kind", &model).unwrap();
    let written = std::fs::read(dir.join("input-every-kind-latest.skp")).unwrap();
    let committed = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../skpwright-apigen/tests/data/built-every-kind.skp"
    );
    // Arc points come from cos and sin, so the bytes can differ in the last
    // bit across platforms; the documents are compared with a tolerance.
    let want = bare_document(&std::fs::read(committed).unwrap());
    let got = bare_document(&written);
    if let Err(at) = agree(&want, &got, "") {
        panic!(
            "{committed} is stale ({at}): write it again with `cargo run --release -p \
             skpwright --example acceptance -- DIR` and copy input-every-kind-latest.skp"
        );
    }
}

/// The JSON of the model in `bytes`, without its carried section.
fn bare_document(bytes: &[u8]) -> Value {
    let model = Model::parse(bytes).unwrap();
    let mut options = JsonOptions::default();
    options.carried = false;
    serde_json::from_str(&model.to_json_with(&options)).unwrap()
}

/// Two floats agree within 1e-9, absolute or relative to the larger.
fn close(x: f64, y: f64) -> bool {
    if x == y {
        return true;
    }
    if !x.is_finite() || !y.is_finite() {
        return false;
    }
    let d = (x - y).abs();
    d <= 1e-9 || d <= 1e-9 * x.abs().max(y.abs())
}

/// Whether `a` and `b` agree: strings, keys, lengths and integers exactly,
/// floats by [`close`]. The first difference is named by its JSON pointer
/// under `at`.
fn agree(a: &Value, b: &Value, at: &str) -> Result<(), String> {
    match (a, b) {
        (Value::Null, Value::Null) => Ok(()),
        (Value::Bool(x), Value::Bool(y)) if x == y => Ok(()),
        (Value::String(x), Value::String(y)) => {
            if x == y {
                Ok(())
            } else {
                Err(format!("{at}: {x:?} != {y:?}"))
            }
        }
        (Value::Number(x), Value::Number(y)) => {
            let exact = !x.is_f64() && !y.is_f64();
            let same = if exact {
                x == y
            } else {
                close(
                    x.as_f64().unwrap_or(f64::NAN),
                    y.as_f64().unwrap_or(f64::NAN),
                )
            };
            if same {
                Ok(())
            } else {
                Err(format!("{at}: {x} != {y}"))
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Err(format!("{at}: length {} != {}", x.len(), y.len()));
            }
            x.iter()
                .zip(y)
                .enumerate()
                .try_for_each(|(i, (p, q))| agree(p, q, &format!("{at}/{i}")))
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
            keys.sort_unstable();
            keys.dedup();
            keys.into_iter()
                .try_for_each(|k| match (x.get(k), y.get(k)) {
                    (Some(p), Some(q)) => agree(p, q, &format!("{at}/{k}")),
                    _ => Err(format!("{at}/{k}: key on one side only")),
                })
        }
        _ => Err(format!("{at}: kinds differ")),
    }
}

/// The tolerance: a float one unit in the last place off agrees, one part in
/// a million off does not, and integers and strings must match exactly.
#[test]
fn floats_agree_within_1e9_and_integers_exactly() {
    let x = 333.333_f64;
    let ulp = f64::from_bits(x.to_bits() + 1);
    let doc = |v: f64| serde_json::json!({ "p": [[v, 1]], "s": "a" });
    assert!(agree(&doc(x), &doc(ulp), "").is_ok());
    let off = agree(&doc(x), &doc(x + 1e-6), "").unwrap_err();
    assert!(off.starts_with("/p/0/0: "), "{off}");
    assert!(agree(&doc(x), &serde_json::json!({ "p": [[x, 2]], "s": "a" }), "").is_err());
    assert!(agree(&doc(x), &serde_json::json!({ "p": [[x, 1]], "s": "b" }), "").is_err());
    assert!(agree(&doc(x), &serde_json::json!({ "p": [[x]], "s": "a" }), "").is_err());
}

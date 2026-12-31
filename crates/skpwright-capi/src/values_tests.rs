//! The generated conversions against the document, which other code writes.

use serde_json::{json, Value};
use skpwright::Model;

use crate::generated::values::{At, FromJson, ToJson};

fn path(name: &str) -> String {
    format!("{}/../../{name}", env!("CARGO_MANIFEST_DIR"))
}

/// Models from documents and from files of both containers.
fn models() -> Vec<(&'static str, Model)> {
    let mut out = Vec::new();
    for name in [
        "crates/skpwright/tests/json_fixtures/archive.json",
        "crates/skpwright/tests/json_fixtures/stream.json",
    ] {
        let text = std::fs::read_to_string(path(name)).unwrap();
        out.push((name, Model::from_json(&text).unwrap().model));
    }
    for name in [
        "corpus/2017/house.skp",
        "corpus/2025/genuine_scenes_2025.skp",
        "corpus/third-party/theater-2017.skp",
        "corpus/2017/dimension.skp",
        "corpus/2017/attr-nested.skp",
        "corpus/2027/g-pbr-full.skp",
        "corpus/2027/h-dim-attached.skp",
    ] {
        out.push((
            name,
            Model::parse(&std::fs::read(path(name)).unwrap()).unwrap(),
        ));
    }
    out
}

/// `given` is `held`, where a null is a key the document leaves out, and a
/// key it leaves out has its default.
#[track_caller]
fn agrees(given: &Value, held: &Value, at: &str) {
    match (given, held) {
        (Value::Object(g), Value::Object(h)) => {
            for (key, g) in g {
                if let Some(h) = h.get(key) {
                    agrees(g, h, &format!("{at}/{key}"));
                }
            }
        }
        (Value::Array(g), Value::Array(h)) => {
            assert_eq!(g.len(), h.len(), "{at}");
            for (i, (g, h)) in g.iter().zip(h).enumerate() {
                agrees(g, h, &format!("{at}/{i}"));
            }
        }
        (Value::Number(g), Value::Number(h)) => assert_eq!(g.as_f64(), h.as_f64(), "{at}"),
        // A reference is a label in the document and a handle here.
        (Value::String(g), Value::String(_)) if g.contains(':') => {}
        _ => assert_eq!(given, held, "{at}"),
    }
}

fn again<T: ToJson + FromJson>(v: &Value, at: &str) {
    let back = T::take(v, &At::Argument(at)).unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(&back.give(), v, "{at}");
}

/// The value of a getter against the document, and through an argument.
#[track_caller]
fn both<T: ToJson + FromJson>(v: &T, held: &Value, at: &str) {
    let given = v.give();
    if !held.is_null() {
        agrees(&given, held, at);
    }
    again::<T>(&given, at);
}

/// Every list of dictionaries in the document.
fn dictionaries(held: &Value, at: &str, seen: &mut usize) {
    match held {
        Value::Object(map) => {
            for (key, v) in map {
                let at = format!("{at}/{key}");
                match v {
                    Value::Array(list) if key == "dictionaries" => {
                        for v in list {
                            let d = skpwright::Dictionary::take(v, &At::Argument(&at))
                                .unwrap_or_else(|e| panic!("{}", e.message));
                            both(&d, v, &at);
                            *seen += 1;
                        }
                    }
                    v => dictionaries(v, &at, seen),
                }
            }
        }
        Value::Array(list) => {
            for (i, v) in list.iter().enumerate() {
                dictionaries(v, &format!("{at}/{i}"), seen);
            }
        }
        _ => {}
    }
}

#[test]
fn values_are_those_of_the_document_and_come_back() {
    let (mut seen, mut anchors) = (0, 0);
    for (name, m) in models() {
        let doc: Value = serde_json::from_str(&m.to_json()).unwrap();
        let held = &doc["model"];
        let at = |key: &str| format!("{name}: {key}");
        if let Some(v) = m.camera() {
            both(&v, &held["camera"], &at("camera"));
        }
        both(&m.axes(), &held["axes"], &at("axes"));
        both(&m.units().clone(), &held["units"], &at("units"));
        both(&m.shadows().cloned(), &held["shadows"], &at("shadows"));
        both(
            &m.rendering().cloned(),
            &held["rendering"],
            &at("rendering"),
        );
        for (i, id) in m.scenes().enumerate() {
            let (s, held) = (m.scene(id).unwrap(), &doc["scenes"][i]);
            if let Some(v) = s.camera() {
                both(&v, &held["camera"], &at("scene camera"));
            }
            if let Some(v) = s.rendering() {
                both(&v.clone(), &held["rendering"], &at("scene rendering"));
            }
        }
        for (i, id) in m.materials().enumerate() {
            let (v, held) = (m.material(id).unwrap(), &doc["materials"][i]);
            again::<skpwright::Color>(&v.color().give(), &at("color"));
            if let Some(v) = v.pbr() {
                both(&v.clone(), &held["pbr"], &at("pbr"));
            }
        }
        let listed = doc["dimensions"].as_array().into_iter().flatten();
        let listed = listed.filter(|d| d["within"].is_null() || d["within"] == "root");
        for (id, held) in m.dimensions(skpwright::Entities::Root).zip(listed) {
            let v = m.dimension(id).unwrap();
            anchors += 1;
            both(&v.start().clone(), &held["start"], &at("start"));
            both(&v.end().clone(), &held["end"], &at("end"));
        }
        dictionaries(&doc, name, &mut seen);
    }
    assert!(seen > 10 && anchors > 0, "{seen} {anchors}");
}

#[test]
fn numbers_keep_their_bits() {
    for x in [
        0.1,
        -0.0,
        f64::MAX,
        f64::MIN_POSITIVE / 8.0,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        f64::from_bits(0xFFF8_0000_0000_0001),
    ] {
        // Through text, as a package has it.
        let text = x.give().to_string();
        let v = serde_json::from_str(&text).unwrap();
        let back = f64::take(&v, &At::Argument("x")).unwrap();
        assert_eq!(back.to_bits(), x.to_bits(), "{text}");
        let single = x as f32;
        let text = single.give().to_string();
        let v = serde_json::from_str(&text).unwrap();
        let back = f32::take(&v, &At::Argument("x")).unwrap();
        assert_eq!(back.to_bits(), single.to_bits(), "{text}");
    }
    assert_eq!(0.1f32.give(), json!(0.1));
    assert_eq!(u64::MAX.give(), json!("18446744073709551615"));
    for v in [json!("7"), json!(7)] {
        assert_eq!(u64::take(&v, &At::Argument("x")).unwrap(), 7);
    }
    for v in [json!("+7"), json!(-7), json!(7.5), json!("")] {
        assert!(u64::take(&v, &At::Argument("x")).is_err(), "{v}");
    }
}

#[test]
fn a_mistake_is_named_by_its_path() {
    let refused = |v: Value| {
        let e = skpwright::Dictionary::take(&v, &At::Argument("dictionary")).unwrap_err();
        assert_eq!(e.kind, skpwright::ErrorKind::InvalidInput);
        e.message
    };
    let entry = |v: Value| json!({"name": "d", "entries": [{"key": "k", "value": v}]});
    let at = "dictionary/entries/0/value";
    assert!(refused(json!({"nam": "d"})).starts_with("dictionary/nam: "));
    assert!(refused(entry(json!({"type": "int", "value": "x"}))).starts_with(at));
    assert!(refused(entry(json!({"type": "zz"}))).starts_with(&format!("{at}/type: ")));
    assert!(refused(entry(json!({"type": "nil", "value": 1}))).starts_with(at));
}

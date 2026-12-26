//! `Model::attributes` holds the option-set entries and nothing else: every
//! int, double and bool of every option set, in stored order, with no rule
//! about size or finiteness. Dictionary entries are in `dictionaries`.
//!
//! The geo-located flag is derived from the dictionaries, a flag record of
//! more than 4 bytes is reported, and a write of a model whose read cut a
//! dictionary at the nesting limit notes it.

mod common;
mod written;

use std::collections::BTreeMap;
use std::path::PathBuf;

use common::{corpus_bytes, model};
use skpwright::unstable::raw::{AttrValue, Attribute, Attributes, RawModel as Model};
use skpwright::unstable::{Record, StreamDocument};
use skpwright::{Container, Diagnostic, Dictionary, Note, Owner, Release, Value};
use written::*;

/// The keys an option set holds, other than the `Print.*` ones.
const OPTION_KEYS: [&str; 18] = [
    "AnglePrecision",
    "AngleSnapEnabled",
    "AreaPrecision",
    "AreaUnit",
    "ForceInchDisplay",
    "LengthFormat",
    "LengthPrecision",
    "LengthSnapEnabled",
    "LengthSnapLength",
    "LengthUnit",
    "LoopSlideshow",
    "ShowTransition",
    "SlideTime",
    "SnapAngle",
    "SuppressUnitsDisplay",
    "TransitionTime",
    "VolumePrecision",
    "VolumeUnit",
];

/// What SketchUp's conversion adds to the option sets of every file.
const ADDED: [&str; 4] = ["AreaUnit", "VolumeUnit", "AreaPrecision", "VolumePrecision"];

fn is_option_key(key: &str) -> bool {
    OPTION_KEYS.contains(&key) || key.starts_with("Print.")
}

fn keys(m: &Model) -> Vec<&str> {
    m.attributes.iter().map(|a| a.key.as_str()).collect()
}

fn value<'a>(m: &'a Model, key: &str) -> &'a AttrValue {
    let found: Vec<_> = m.attributes.iter().filter(|a| a.key == key).collect();
    assert_eq!(found.len(), 1, "{key}: {:?}", keys(m));
    &found[0].value
}

/// The committed files of every release, by path below `corpus`.
fn corpus_files() -> Vec<String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut dirs: Vec<String> = (3..=8).map(|r| r.to_string()).collect();
    dirs.extend((2013..=2027).map(|y| y.to_string()));
    dirs.extend(["third-party".to_string(), "pairs".to_string()]);
    let mut out = Vec::new();
    for dir in dirs {
        for e in std::fs::read_dir(root.join(&dir)).unwrap() {
            let name = e.unwrap().file_name().into_string().unwrap();
            if name.ends_with(".skp") && !name.contains('~') {
                out.push(format!("{dir}/{name}"));
            }
        }
    }
    out.sort();
    out
}

// ---------------------------------------------------------- archive files

/// The entries of the option sets as the records hold them
/// (`0x0200 > 0x61a8 > 0x61a9 > 0x61aa > 0x61ac`), independent of the
/// reader.
fn stored_option_entries(bytes: &[u8]) -> Vec<Attribute> {
    let w = root(bytes);
    let list = only(
        only(only(&w, 0x0200, "options"), 0x61A8, "options"),
        0x61A9,
        "options",
    );
    let mut out = Vec::new();
    for set in kids(list).iter().filter(|s| s.tag == 0x61AA) {
        let mut key = None;
        for k in kids(only(set, 0x61AC, "option set")) {
            if k.tag == 0x61AD {
                key = Some(k.text());
            } else if k.tag == 0x38A4 {
                let Some(v) = kids(k).first() else { continue };
                let b = leaf(v);
                let value = match v.tag {
                    0x38A7 => AttrValue::Int(i32::from_le_bytes(b.try_into().unwrap())),
                    0x38A9 => AttrValue::F64(f64::from_le_bytes(b.try_into().unwrap())),
                    0x38AA => AttrValue::Bool(b[0] != 0),
                    _ => continue,
                };
                out.push(Attribute {
                    key: key.take().expect("a key"),
                    value,
                });
            }
        }
    }
    out
}

#[test]
fn an_archive_file_lists_its_option_set_entries_in_stored_order() {
    let mut wrong = Vec::new();
    let mut n = 0;
    for f in corpus_files() {
        let data = corpus_bytes(&f);
        let Ok(m) = Model::parse(&data) else { continue };
        if m.container != Container::Archive {
            continue;
        }
        n += 1;
        let want = stored_option_entries(&data);
        assert!(!want.is_empty(), "{f}");
        if format!("{:?}", m.attributes) != format!("{want:?}") {
            wrong.push(format!("{f}: {} vs {}", m.attributes.len(), want.len()));
        }
    }
    assert!(n >= 239, "{n} archive files");
    assert!(
        wrong.is_empty(),
        "{} of {n} files, e.g. {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(5)]
    );
}

// ----------------------------------------------------------- stream files

#[test]
fn a_stream_file_lists_option_set_keys_only() {
    let mut wrong = Vec::new();
    let mut n = 0;
    for f in corpus_files() {
        let data = corpus_bytes(&f);
        let Ok(m) = Model::parse(&data) else { continue };
        if m.container != Container::Stream {
            continue;
        }
        n += 1;
        assert!(!m.attributes.is_empty(), "{f}");
        assert!(keys(&m).contains(&"LengthPrecision"), "{f}");
        if let Some(k) = keys(&m).iter().find(|k| !is_option_key(k)) {
            wrong.push(format!("{f}: {k}"));
        }
    }
    assert!(n >= 251, "{n} stream files");
    assert!(
        wrong.is_empty(),
        "{} of {n} files, e.g. {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(5)]
    );
}

/// The keys of `box.skp`'s option sets, as stored.
const BOX_KEYS: [&str; 14] = [
    "ShowTransition",
    "TransitionTime",
    "LoopSlideshow",
    "SlideTime",
    "LengthPrecision",
    "LengthFormat",
    "LengthUnit",
    "LengthSnapEnabled",
    "LengthSnapLength",
    "AnglePrecision",
    "AngleSnapEnabled",
    "SnapAngle",
    "SuppressUnitsDisplay",
    "ForceInchDisplay",
];

#[test]
fn box_lists_the_fourteen_entries_of_its_option_sets() {
    assert_eq!(keys(&model("2017/box.skp")), BOX_KEYS);
}

#[test]
fn neither_twin_lists_a_dictionary_key() {
    for f in ["2017/box.skp", "2026/box.skp"] {
        let m = model(f);
        for k in [
            "Latitude",
            "ModelTranslationX",
            "IsLive",
            "UsesGeoReferencing",
            "IsClassified",
        ] {
            assert!(!keys(&m).contains(&k), "{f}: {k}");
        }
        for k in BOX_KEYS {
            assert!(keys(&m).contains(&k), "{f}: {k}");
        }
    }
    let m = model("2017/attr-nested.skp");
    assert!(!keys(&m).iter().any(|k| *k == "a" || *k == "b"));
}

// ------------------------------------------------------------------ twins

/// Each entry with how often it stands, a number to six decimals.
fn counted(m: &Model, skip: &[&str]) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for a in m
        .attributes
        .iter()
        .filter(|a| !skip.contains(&a.key.as_str()))
    {
        let v = match a.value {
            AttrValue::F64(x) => format!("f64 {x:.6}"),
            ref v => format!("{v:?}"),
        };
        *out.entry(format!("{} {v}", a.key)).or_insert(0) += 1;
    }
    out
}

/// Every 2017 corpus file with an archive twin has the same list, apart from
/// what SketchUp's conversion changes: it adds the area and volume keys, and
/// turns the engineering length format into another.
#[test]
fn a_stream_file_and_its_archive_twin_list_the_same_entries() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut pairs = 0;
    let mut wrong = Vec::new();
    for f in corpus_files().iter().filter(|f| f.starts_with("2017/")) {
        let name = f.strip_prefix("2017/").unwrap();
        let twin = ["2026", "2027"]
            .into_iter()
            .map(|d| format!("{d}/{name}"))
            .find(|t| root.join(t).exists());
        let Some(twin) = twin else { continue };
        let (a, b) = (model(f), model(&twin));
        pairs += 1;
        let mut skip = Vec::new();
        for k in ADDED {
            assert!(!keys(&a).contains(&k), "{f} holds {k}");
            assert!(keys(&b).contains(&k), "{twin} lacks {k}");
            skip.push(k);
        }
        if name == "units-engineering.skp" {
            assert_eq!(value(&a, "LengthFormat"), &AttrValue::Int(2));
            assert_eq!(value(&b, "LengthFormat"), &AttrValue::Int(0));
            assert_eq!(value(&a, "LengthUnit"), &AttrValue::Int(0));
            assert_eq!(value(&b, "LengthUnit"), &AttrValue::Int(1));
            skip.extend(["LengthFormat", "LengthUnit"]);
        }
        if counted(&a, &skip) != counted(&b, &skip) {
            wrong.push(f.clone());
        }
    }
    assert!(pairs >= 92, "{pairs} pairs");
    assert!(
        wrong.is_empty(),
        "{} of {pairs} pairs differ, e.g. {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(5)]
    );
}

/// The comparison of twins reports a list entry that differs.
#[test]
#[should_panic(expected = "attributes")]
fn the_twin_comparison_sees_a_changed_entry() {
    let a = model("2017/box.skp");
    let mut b = model("2026/box.skp");
    let at = b
        .attributes
        .iter()
        .position(|x| x.key == "SlideTime")
        .unwrap();
    b.attributes[at].value = AttrValue::F64(99.0);
    common::assert_equivalent_geometry(&a, &b, "box", true);
}

/// The comparison of twins reports a dictionary flag that differs.
#[test]
#[should_panic(expected = "dictionaries differ")]
fn the_twin_comparison_sees_a_changed_flag() {
    let a = model("2017/box.skp");
    let mut b = model("2026/box.skp");
    let d = b
        .dictionaries
        .iter_mut()
        .filter(|x| x.owner == Owner::Model)
        .flat_map(|x| &mut x.dictionaries)
        .find(|d| d.name == "GeoReference")
        .expect("GeoReference");
    d.flag ^= 1;
    common::assert_equivalent_geometry(&a, &b, "box", true);
}

// -------------------------------------------------- the values of a stream

/// `box.skp` written as 2017 after `edit`, and read back.
fn rewritten(edit: impl FnOnce(&mut Model)) -> (Vec<u8>, Model) {
    let mut m = model("2017/box.skp");
    edit(&mut m);
    let bytes = StreamDocument::from_model_with(&m, Release::R2017, env())
        .unwrap()
        .write();
    let back = Model::parse(&bytes).unwrap();
    (bytes, back)
}

#[test]
fn a_stream_list_keeps_numbers_of_a_million_and_more() {
    let (_, m) = rewritten(|m| {
        m.units.length_precision = 2_000_000;
        m.units.length_snap_length = 1.0e7;
        m.units.snap_angle = -1.0e6;
    });
    assert_eq!(value(&m, "LengthPrecision"), &AttrValue::Int(2_000_000));
    assert_eq!(value(&m, "LengthSnapLength"), &AttrValue::F64(1.0e7));
    assert_eq!(value(&m, "SnapAngle"), &AttrValue::F64(-1.0e6));
    assert_eq!(m.units.length_precision, 2_000_000);
    assert_eq!(m.units.length_snap_length, 1.0e7);
}

#[test]
fn a_stream_list_keeps_numbers_that_are_not_finite() {
    let (_, m) = rewritten(|m| {
        m.units.length_snap_length = f64::NAN;
        m.units.snap_angle = f64::INFINITY;
    });
    assert!(matches!(value(&m, "LengthSnapLength"), AttrValue::F64(x) if x.is_nan()));
    assert_eq!(value(&m, "SnapAngle"), &AttrValue::F64(f64::INFINITY));
    let json: serde_json::Value = serde_json::from_str(&m.to_json()).unwrap();
    for key in ["LengthSnapLength", "SnapAngle"] {
        let entry = json["attributes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e[0] == key)
            .unwrap_or_else(|| panic!("no {key}"));
        assert_eq!(entry, &serde_json::json!([key, "f64", null]));
    }
}

/// A switch is stored as a byte: any value but 0 is on.
#[test]
fn a_stream_switch_of_2_is_listed_as_on() {
    let (mut bytes, m) = rewritten(|_| {});
    assert_eq!(value(&m, "LengthSnapEnabled"), &AttrValue::Bool(true));
    let key: Vec<u8> = "LengthSnapEnabled"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let at: Vec<usize> = (0..bytes.len() - key.len())
        .filter(|&i| bytes[i..].starts_with(&key))
        .collect();
    assert_eq!(at.len(), 1);
    // The key, the type byte 7 and the value byte.
    let at = at[0] + key.len();
    assert_eq!(bytes[at..at + 2], [7, 1]);
    bytes[at + 1] = 2;
    let back = Model::parse(&bytes).unwrap();
    assert_eq!(value(&back, "LengthSnapEnabled"), &AttrValue::Bool(true));
}

// ------------------------------------------------------------ geo-located

const GEO: &str = "UsesGeoReferencing";

/// `box.skp` with no dictionary that holds the geo key, and then one of
/// `name` two levels down on the first layer holding `value`.
fn with_geo_below(file: &str, value: Value) -> Model {
    fn strip(d: &mut Dictionary) {
        d.entries.retain(|(k, _)| k != GEO);
        d.children.iter_mut().for_each(strip);
    }
    let mut m = model(file);
    m.dictionaries
        .iter_mut()
        .flat_map(|x| &mut x.dictionaries)
        .for_each(strip);
    let mut leaf = Dictionary::new("leaf");
    leaf.entries = vec![(GEO.to_string(), value)];
    let mut middle = Dictionary::new("middle");
    middle.children = vec![leaf];
    let mut top = Dictionary::new("top");
    top.children = vec![middle];
    m.dictionaries.push(Attributes {
        owner: Owner::Layer(0),
        dictionaries: vec![top],
    });
    m
}

/// The flag is set where any dictionary at any depth holds the key, in both
/// containers, and the key is not in the list.
#[test]
fn a_geo_key_in_a_child_dictionary_sets_the_flag() {
    for value in [Value::Bool(true), Value::Int(1)] {
        let m = with_geo_below("2017/box.skp", value.clone());
        let stream = StreamDocument::from_model_with(&m, Release::R2017, env())
            .unwrap()
            .write();
        let archive = write(&m, Release::R2027).0;
        for bytes in [stream, archive] {
            let back = Model::parse(&bytes).unwrap();
            assert!(back.geo_located, "{value:?} {:?}", back.container);
            assert!(!keys(&back).contains(&GEO), "{:?}", back.container);
        }
    }
    let m = with_geo_below("2017/box.skp", Value::Bool(false));
    assert!(
        !Model::parse(&write(&m, Release::R2027).0)
            .unwrap()
            .geo_located
    );
}

#[test]
fn geo_located_files_keep_the_flag_without_the_key_in_the_list() {
    for f in ["2017/geo-located.skp", "2026/geo-located.skp"] {
        let m = model(f);
        assert!(m.geo_located, "{f}");
        assert!(!keys(&m).contains(&GEO), "{f}");
        assert!(!keys(&m).contains(&"Latitude"), "{f}");
    }
}

// ----------------------------------------------- the values of an archive

/// Put `bytes` as the value of the option-set pair `key`, stored as `tag`,
/// and count the pairs changed.
fn set_option(tree: &mut Record, key: &str, tag: u16, bytes: &[u8]) -> usize {
    fn child(r: &mut Record, tag: u16) -> &mut Record {
        r.get_mut(tag).unwrap_or_else(|| panic!("no {tag:#06x}"))
    }
    let list = child(child(child(tree, 0x0200), 0x61A8), 0x61A9);
    let mut n = 0;
    for set in list.children_mut().expect("sets") {
        let pairs = child(set, 0x61AC).children_mut().expect("pairs");
        let mut found = false;
        for k in pairs {
            if k.tag == 0x61AD {
                found = k.text() == key;
            } else if k.tag == 0x38A4 && std::mem::take(&mut found) {
                assert_eq!(k.children()[0].tag, tag, "{key}");
                *k = Record::kids(0x38A4, vec![Record::leaf(tag, bytes.to_vec())]);
                n += 1;
            }
        }
    }
    n
}

/// The rules of the stream list hold for the archive's: no rule about size
/// or finiteness, and a switch is on for any byte but 0.
#[test]
fn an_archive_list_keeps_every_value() {
    let mut d = doc(&corpus_bytes("2026/box.skp"));
    let mut tree = d.tree().unwrap();
    let edits: [(&str, u16, Vec<u8>); 5] = [
        (
            "LengthPrecision",
            0x38A7,
            2_000_000i32.to_le_bytes().to_vec(),
        ),
        ("TransitionTime", 0x38A9, 1.0e7f64.to_le_bytes().to_vec()),
        ("LengthSnapLength", 0x38A9, f64::NAN.to_le_bytes().to_vec()),
        ("SnapAngle", 0x38A9, f64::INFINITY.to_le_bytes().to_vec()),
        ("LengthSnapEnabled", 0x38AA, vec![2]),
    ];
    for (key, tag, bytes) in &edits {
        assert_eq!(set_option(&mut tree, key, *tag, bytes), 1, "{key}");
    }
    d.set_tree(&tree);
    let m = Model::parse(&d.write().unwrap()).unwrap();
    assert_eq!(value(&m, "LengthPrecision"), &AttrValue::Int(2_000_000));
    assert_eq!(value(&m, "TransitionTime"), &AttrValue::F64(1.0e7));
    assert!(matches!(value(&m, "LengthSnapLength"), AttrValue::F64(x) if x.is_nan()));
    assert_eq!(value(&m, "SnapAngle"), &AttrValue::F64(f64::INFINITY));
    assert_eq!(value(&m, "LengthSnapEnabled"), &AttrValue::Bool(true));
    let json: serde_json::Value = serde_json::from_str(&m.to_json()).unwrap();
    let list = json["attributes"].as_array().unwrap();
    for key in ["LengthSnapLength", "SnapAngle"] {
        let entry = list
            .iter()
            .find(|e| e[0] == key)
            .unwrap_or_else(|| panic!("no {key}"));
        assert_eq!(entry, &serde_json::json!([key, "f64", null]));
    }
}

// ------------------------------------------------- the seeded geo-location

/// A model built without dictionaries, with the geo keys in its list, is
/// written with a `GeoReference` dictionary of the model that holds them.
#[test]
fn geo_keys_in_the_list_of_a_model_without_dictionaries_are_written() {
    let geo = [
        ("Latitude", AttrValue::F64(40.5), Value::Double(40.5)),
        ("Longitude", AttrValue::F64(-105.25), Value::Double(-105.25)),
        (
            "ModelTranslationX",
            AttrValue::F64(-18_871_519.5),
            Value::Double(-18_871_519.5),
        ),
        (
            "UsesGeoReferencing",
            AttrValue::Bool(true),
            Value::Bool(true),
        ),
    ];
    let mut m = model("2017/box.skp");
    m.dictionaries.clear();
    assert!(!m.geo_located);
    for (key, attribute, _) in &geo {
        m.attributes.push(Attribute {
            key: key.to_string(),
            value: attribute.clone(),
        });
    }
    let want: Vec<(String, Value)> = geo
        .iter()
        .map(|(key, _, value)| (key.to_string(), value.clone()))
        .collect();
    let stream = StreamDocument::from_model_with(&m, Release::R2017, env())
        .unwrap()
        .write();
    for bytes in [stream, write(&m, Release::R2027).0] {
        let back = Model::parse(&bytes).unwrap();
        let container = back.container;
        let found: Vec<&Dictionary> = back
            .dictionaries
            .iter()
            .filter(|x| x.owner == Owner::Model)
            .flat_map(|x| &x.dictionaries)
            .filter(|d| d.name == "GeoReference")
            .collect();
        assert_eq!(found.len(), 1, "{container:?}");
        assert_eq!(found[0].entries, want, "{container:?}");
        assert!(back.geo_located, "{container:?}");
    }
}

// ------------------------------------------------------------ flag record

/// The records that tile `data`, as (tag, payload).
fn split(data: &[u8]) -> Vec<(u16, &[u8])> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let tag = u16::from_le_bytes(data[at..at + 2].try_into().unwrap());
        let len = u32::from_le_bytes(data[at + 2..at + 6].try_into().unwrap()) as usize;
        out.push((tag, &data[at + 6..at + 6 + len]));
        at += 6 + len;
    }
    out
}

/// [`set_flag_record`] in the bytes of the records of a `0x36b0`, which the
/// tree holds as one leaf: the patched bytes and the records changed.
fn set_flag_bytes(data: &[u8], name: &str, payload: &[u8]) -> (Vec<u8>, usize) {
    let records = split(data);
    let hit = records
        .iter()
        .any(|&(t, b)| t == 0x36B4 && b == name.as_bytes());
    let (mut out, mut n) = (Vec::new(), 0);
    for (tag, body) in records {
        let body = match tag {
            0x36B7 if hit => {
                n += 1;
                payload.to_vec()
            }
            // The path from a block to its dictionaries, and on down.
            0x05DC | 0x05DD | 0x36B0 | 0x36B1 | 0x36B2 | 0x36B3 => {
                let (inner, changed) = set_flag_bytes(body, name, payload);
                n += changed;
                inner
            }
            _ => body.to_vec(),
        };
        out.extend(tag.to_le_bytes());
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
    }
    (out, n)
}

/// Put `payload` in the place of the `0x36b7` of the dictionary `name`, and
/// count the records changed.
fn set_flag_record(r: &mut Record, name: &str, payload: &[u8]) -> usize {
    if r.tag == 0x36B0 {
        if let Some(data) = r.bytes() {
            let (patched, n) = set_flag_bytes(data, name, payload);
            if n > 0 {
                *r = Record::leaf(0x36B0, patched);
            }
            return n;
        }
    }
    let hit = r.tag == 0x36B3 && r.get(0x36B4).is_some_and(|n| n.text() == name);
    let Some(kids) = r.children_mut() else {
        return 0;
    };
    let mut n = 0;
    if hit {
        let at = kids.iter().position(|k| k.tag == 0x36B7).expect("0x36b7");
        kids[at] = Record::leaf(0x36B7, payload.to_vec());
        n += 1;
    }
    for k in kids {
        n += set_flag_record(k, name, payload);
    }
    n
}

fn with_flag_record(bytes: &[u8], name: &str, payload: &[u8]) -> Vec<u8> {
    let mut d = doc(bytes);
    let mut tree = d.tree().unwrap();
    assert_eq!(set_flag_record(&mut tree, name, payload), 1, "{name}");
    d.set_tree(&tree);
    d.write().unwrap()
}

fn skipped(m: &Model) -> Vec<&Diagnostic> {
    m.diagnostics
        .iter()
        .filter(|d| matches!(d, Diagnostic::Skipped { .. }))
        .collect()
}

fn find<'a>(ds: &'a [Dictionary], name: &str) -> Option<&'a Dictionary> {
    ds.iter().find_map(|d| {
        if d.name == name {
            Some(d)
        } else {
            find(&d.children, name)
        }
    })
}

fn flag_of(m: &Model, name: &str) -> u32 {
    m.dictionaries
        .iter()
        .find_map(|x| find(&x.dictionaries, name))
        .unwrap_or_else(|| panic!("no dictionary {name}"))
        .flag
}

/// A file whose layer holds `probe`, with `below` inside it.
fn probe_file() -> Vec<u8> {
    let mut m = model("2026/box.skp");
    let mut top = Dictionary::new("probe");
    top.children = vec![Dictionary::new("below")];
    m.dictionaries.push(Attributes {
        owner: Owner::Layer(0),
        dictionaries: vec![top],
    });
    write(&m, Release::R2027).0
}

/// Eight bytes, the low four of them 1.
const LONG_FLAG: [u8; 8] = [1, 0, 0, 0, 9, 0, 0, 0];

#[test]
fn a_flag_record_of_more_than_four_bytes_is_read_low_and_reported() {
    let file = probe_file();
    let clean = Model::parse(&file).unwrap();
    assert!(skipped(&clean).is_empty(), "{:?}", clean.diagnostics);
    assert_eq!(flag_of(&clean, "probe"), 0);
    for name in ["probe", "below"] {
        let m = Model::parse(&with_flag_record(&file, name, &LONG_FLAG)).unwrap();
        assert_eq!(flag_of(&m, name), 1, "{name}");
        assert_eq!(skipped(&m).len(), 1, "{name}: {:?}", m.diagnostics);
    }
}

#[test]
fn a_flag_record_of_four_bytes_is_not_reported() {
    let m = Model::parse(&with_flag_record(&probe_file(), "probe", &[1, 0, 0, 0])).unwrap();
    assert_eq!(flag_of(&m, "probe"), 1);
    assert!(skipped(&m).is_empty(), "{:?}", m.diagnostics);
}

// -------------------------------------------------- the note of a cut read

/// The fragment of the note that a write adds for a model whose read cut a
/// dictionary at the nesting limit.
const CUT: &str = "nested past 16 levels";

/// The notes of `m` written to every release of both containers.
fn every_write(m: &Model) -> Vec<(String, Vec<Note>)> {
    let mut out = Vec::new();
    for r in Release::STREAM.iter().copied().filter(|r| r.grammar()) {
        let doc = StreamDocument::from_model_with(m, r, env()).unwrap();
        out.push((format!("stream {r:?}"), doc.notes().to_vec()));
    }
    for r in [
        Release::R2021,
        Release::R2022,
        Release::R2023,
        Release::R2024,
        Release::R2025,
        Release::R2026,
        Release::R2027,
    ] {
        out.push((format!("archive {r:?}"), write(m, r).1));
    }
    let doc = skpwright::unstable::ArchiveDocument::from_model_with(m, env()).unwrap();
    out.push(("archive by content".to_string(), doc.notes().to_vec()));
    out
}

fn cut_model(owners: &[Owner]) -> Model {
    let mut m = model("2017/box.skp");
    for &owner in owners {
        m.diagnostics
            .push(Diagnostic::DictionaryNesting { owner, level: 17 });
    }
    m
}

#[test]
fn every_write_of_a_model_with_a_cut_notes_it_once() {
    for (owners, count) in [
        (&[Owner::Model][..], "at 1 owner"),
        (&[Owner::Model, Owner::Layer(0)][..], "at 2 owner"),
    ] {
        for (what, notes) in every_write(&cut_model(owners)) {
            let cut: Vec<_> = notes.iter().filter(|n| n.message().contains(CUT)).collect();
            assert_eq!(cut.len(), 1, "{what}: {notes:?}");
            assert!(cut[0].message().contains(count), "{what}: {}", cut[0]);
        }
    }
}

#[test]
fn a_write_of_a_model_without_a_cut_does_not_note_one() {
    for (what, notes) in every_write(&cut_model(&[])) {
        assert!(
            !notes.iter().any(|n| n.message().contains(CUT)),
            "{what}: {notes:?}"
        );
    }
}

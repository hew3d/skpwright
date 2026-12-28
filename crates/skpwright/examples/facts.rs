//! Fact extractor for 2026-container files (releases 2021 on): one JSON
//! line per file with what the library says of it, for
//! `tools/saves_facts.py` to aggregate.
//!
//! ```text
//! cargo run --release -p skpwright --features unstable --example facts -- ROOT LIST > facts.jsonl
//! ```
//!
//! `LIST` holds one path per line, relative to `ROOT`. Each line of output
//! carries the whole-file checks (`verify`, byte reproduction by `repack`
//! and after an entry edit, the parse's diagnostics), the model facts the
//! writer's build table depends on, the face records and those with bit `0x40`,
//! and the (parent, tag) pairs of
//! `model.dat` with their payload lengths and short values.
use serde_json::{json, Map, Value};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument as Document, Body, Record};
use skpwright::Owner;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};

#[derive(Default)]
struct Tag {
    n: u64,
    lens: BTreeSet<usize>,
    vals: BTreeSet<String>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn walk(r: &Record, parent: u16, out: &mut BTreeMap<String, Tag>) {
    let t = out
        .entry(format!("{parent:04x}/{:04x}", r.tag))
        .or_default();
    t.n += 1;
    match &r.body {
        Body::Leaf(b) => {
            t.lens.insert(b.len());
            if b.len() <= 8 && t.vals.len() < 6 {
                t.vals.insert(hex(b));
            }
        }
        Body::Kids(k) => {
            for c in k {
                walk(c, r.tag, out);
            }
        }
    }
}

/// Whether each layer's color material (`0x3c8f > 0x32c8`) holds a preview
/// (`0x32ce`); the (parent, tag) pairs do not tell it from a listed
/// material's.
fn layer_materials(r: &Record, under: u16, out: &mut Vec<bool>) {
    let Body::Kids(kids) = &r.body else {
        return;
    };
    if r.tag == 0x32C8 && under == 0x3C8F {
        out.push(kids.iter().any(|k| k.tag == 0x32CE));
    }
    for k in kids {
        layer_materials(k, r.tag, out);
    }
}

/// The face records (`0x0dac`) and those whose flags `0x07d0 > 0x07d3`
/// hold bit `0x40`.
fn face_bits(r: &Record, total: &mut u64, set: &mut u64) {
    let Body::Kids(kids) = &r.body else {
        return;
    };
    if r.tag == 0x0DAC {
        *total += 1;
        if r.path(&[0x07D0, 0x07D3])
            .and_then(Record::uint)
            .is_some_and(|v| v & 0x40 != 0)
        {
            *set += 1;
        }
    }
    for k in kids {
        face_bits(k, total, set);
    }
}

fn facts(data: &[u8]) -> Result<Value, String> {
    let mut o = Map::new();
    let doc = Document::open(data).map_err(|e| e.to_string())?;
    o.insert(
        "verify".into(),
        match doc.verify(data) {
            Ok(()) => json!(true),
            Err(e) => json!(e.to_string()),
        },
    );
    o.insert("foreign".into(), json!(doc.foreign_streams()));

    let mut repacked = doc.clone();
    repacked.repack();
    o.insert(
        "repack".into(),
        match repacked.write() {
            Ok(b) => json!(b == data),
            Err(e) => json!(e.to_string()),
        },
    );
    // An edit and its undoing: the same content, the integrity word
    // computed anew.
    let mut edited = doc.clone();
    if let Some(dat) = doc.entry("model.dat") {
        let mut other = dat.to_vec();
        other.push(0);
        edited.set_entry("model.dat", other);
        edited.set_entry("model.dat", dat.to_vec());
        o.insert(
            "rewrite".into(),
            match edited.write() {
                Ok(b) => json!(b == data),
                Err(e) => json!(e.to_string()),
            },
        );
    }

    let mut tags = BTreeMap::new();
    match doc.clone().tree() {
        Ok(root) => {
            walk(&root, 0, &mut tags);
            let (mut faces, mut bit) = (0, 0);
            face_bits(&root, &mut faces, &mut bit);
            o.insert("face_bit_40".into(), json!([faces, bit]));
            let mut layers = Vec::new();
            layer_materials(&root, 0, &mut layers);
            if !layers.is_empty() {
                o.insert("layer_preview".into(), json!(layers.contains(&true)));
            }
        }
        Err(e) => {
            o.insert("tree_error".into(), json!(e.to_string()));
        }
    }
    let tags: Map<String, Value> = tags
        .into_iter()
        .map(|(k, t)| (k, json!([t.n, t.lens, t.vals])))
        .collect();
    o.insert("tags".into(), Value::Object(tags));

    match Model::parse(data) {
        Ok(m) => {
            let diags: Vec<String> = m.diagnostics.iter().map(|d| format!("{d:?}")).collect();
            o.insert("diagnostics".into(), json!(diags));
            o.insert("length_unit".into(), json!(m.units.length_unit));
            o.insert("min_revision".into(), json!(m.min_revision()));
            // The first `ModelProperties` at any depth under the model.
            fn find<'a>(
                ds: &'a [skpwright::Dictionary],
                name: &str,
            ) -> Option<&'a skpwright::Dictionary> {
                ds.iter().find_map(|d| {
                    if d.name == name {
                        Some(d)
                    } else {
                        find(&d.children, name)
                    }
                })
            }
            let props = m
                .dictionaries
                .iter()
                .filter(|a| a.owner == Owner::Model)
                .find_map(|a| find(&a.dictionaries, "ModelProperties"));
            o.insert("model_properties".into(), json!(props.is_some()));
            o.insert(
                "is_live".into(),
                json!(props.is_some_and(|d| d.entries.iter().any(|(k, _)| k == "IsLive"))),
            );
        }
        Err(e) => {
            o.insert("parse_error".into(), json!(e.to_string()));
        }
    }
    Ok(Value::Object(o))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 3 {
        eprintln!("usage: facts ROOT LIST");
        std::process::exit(2);
    }
    let root = std::path::Path::new(&a[1]);
    let list = std::fs::read_to_string(&a[2]).expect("LIST");
    for rel in list.lines().filter(|l| !l.is_empty()) {
        let value = match std::fs::read(root.join(rel)) {
            Ok(data) => catch_unwind(AssertUnwindSafe(|| facts(&data)))
                .unwrap_or_else(|_| Err("panic".into())),
            Err(e) => Err(e.to_string()),
        };
        let mut line = match value {
            Ok(Value::Object(o)) => o,
            Ok(_) => unreachable!(),
            Err(e) => Map::from_iter([("error".into(), json!(e))]),
        };
        line.insert("path".into(), json!(rel));
        println!("{}", Value::Object(line));
    }
}

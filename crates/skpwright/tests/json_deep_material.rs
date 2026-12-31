//! A material's XML dictionaries hold lists deeper than any writer takes
//! (spec §16.6). The deepest a read keeps still comes back from its JSON.
//! `to_json` and the load run on a thread of 512 KiB.
#![cfg(feature = "unstable")]

#[path = "common/build_table.rs"]
mod build_table;
mod common;
mod written;

use common::corpus_bytes;
use skpwright::unstable::ArchiveDocument as Document;
use skpwright::{Model, OwnerId, Value};

const TORCH: &str = "2022/minecraft_torch.skp";
const OPEN: &str = "<n0:AttributeDictionaries";
const CLOSE: &str = "</n0:AttributeDictionaries>";
/// The most lists a read keeps, one inside the other, in a dictionary of the
/// owner's own. Each level of dictionaries below it takes two elements.
const LISTS: usize = 78;

fn on_stack<T: Send>(size: usize, f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(size)
            .spawn_scoped(s, f)
            .unwrap()
            .join()
            .unwrap()
    })
}

/// A block with `levels` dictionaries below the top one, the innermost
/// holding an array attribute and `elements - 1` value elements, one inside
/// the other, of which `leaf` is the innermost.
fn block(levels: usize, elements: usize, leaf: &str) -> String {
    let mut value = leaf.to_string();
    for _ in 2..elements {
        value = format!("<value type=\"11\">{value}</value>");
    }
    let mut body = format!("<n0:Attribute key=\"k\" type=\"11\">{value}</n0:Attribute>");
    for _ in 0..levels {
        body = format!(
            "{OPEN}><n0:AttributeDictionary name=\"d\">{body}</n0:AttributeDictionary>{CLOSE}"
        );
    }
    format!("{OPEN}><n0:AttributeDictionary name=\"probe\">{body}</n0:AttributeDictionary>{CLOSE}")
}

/// The torch with the dictionary block of one material replaced.
fn file(new: &str) -> Vec<u8> {
    let torch = corpus_bytes(TORCH);
    let mut d = Document::open(&torch).unwrap();
    let (member, xml) = d
        .entry_names()
        .iter()
        .filter(|n| n.ends_with("/material.xml"))
        .find_map(|n| {
            let xml = String::from_utf8(d.entry(n).unwrap().to_vec()).unwrap();
            xml.contains(OPEN).then(|| (n.to_string(), xml))
        })
        .expect("a material with dictionaries");
    let at = xml.find(OPEN).unwrap();
    let end = xml.rfind(CLOSE).unwrap() + CLOSE.len();
    let xml = format!("{}{new}{}", &xml[..at], &xml[end..]);
    d.set_entry(&member, xml.into_bytes());
    d.write().unwrap()
}

/// The most lists, one inside the other, a material of `m` holds under the
/// dictionary `probe`, and how many dictionaries are above them.
fn held(m: &Model) -> (usize, usize) {
    fn lists(v: &Value) -> usize {
        match v {
            Value::Array(items) => 1 + items.iter().map(lists).max().unwrap_or(0),
            _ => 0,
        }
    }
    let mut d = m
        .materials()
        .flat_map(|id| m.attributes(OwnerId::Material(id)))
        .find(|d| d.name == "probe")
        .expect("the probe dictionary");
    let mut levels = 0;
    while let Some(child) = d.children.first() {
        d = child;
        levels += 1;
    }
    (levels, d.entries.first().map_or(0, |(_, v)| lists(v)))
}

/// The nesting of arrays and objects of a JSON text with no bracket in a
/// string.
fn nesting(json: &str) -> usize {
    let (mut open, mut most) = (0usize, 0usize);
    for c in json.chars() {
        match c {
            '[' | '{' => open += 1,
            ']' | '}' => open -= 1,
            _ => {}
        }
        most = most.max(open);
    }
    most
}

#[test]
fn the_deepest_material_dictionary_a_read_keeps_comes_back_from_its_json() {
    // An empty list, and each kind of value in the last list but one.
    let leaves = [
        "<value type=\"11\"></value>",
        "<value type=\"4\">1</value>",
        "<value type=\"6\">NaN</value>",
        "<value type=\"10\">t</value>",
    ];
    let mut most = 0;
    for levels in 0..=16 {
        for (i, leaf) in leaves.iter().enumerate() {
            // The attribute and the value elements; a scalar leaf is not a list.
            let elements = LISTS - 2 * levels;
            let lists = elements - usize::from(i != 0);
            let bytes = file(&block(levels, elements, leaf));
            let m = Model::parse(&bytes).unwrap();
            assert_eq!(held(&m), (levels, lists), "{leaf}");
            let (json, back) = on_stack(512 << 10, || {
                let json = m.to_json();
                let back = Model::from_json(&json).map(|l| l.model);
                (json, back)
            });
            let back = back.unwrap_or_else(|e| panic!("{levels} {leaf}: {e}"));
            assert_eq!(held(&back), (levels, lists));
            assert_eq!(back.to_json(), json);
            most = most.max(nesting(&json));

            // One element more is not read: the list that holds it goes, the
            // ones around it stay, and a diagnostic names it.
            let past = Model::parse(&file(&block(levels, elements + 1, leaf))).unwrap();
            let kept = LISTS - 2 * levels - 1;
            assert_eq!(held(&past), (levels, kept), "{levels} {leaf}");
            let said = format!("{:?}", past.diagnostics());
            assert!(said.contains("nested too deep"), "{said}");
        }
    }
    println!("deepest JSON nesting: {most}");
    assert!(most <= 128, "{most}");
}

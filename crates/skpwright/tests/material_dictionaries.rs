//! §16.6, §16.8: a material's attribute dictionaries sit in its
//! `materials/<folder>/material.xml`
//! (`corpus/2022/minecraft_torch.skp`, `corpus/2023/test_axes.skp`), each
//! entry with a numeric `type`, the tag of the matching `model.dat` value
//! record less `0x38a3`. A read keeps them in `Model::dictionaries` under
//! the material, and a write puts them back in the XML.

#[path = "common/build_table.rs"]
mod build_table;
mod common;
#[path = "common/conformance.rs"]
mod conformance;
mod written;

use common::{corpus_bytes, model};
use skpwright::unstable::raw::{Attributes, Material, RawModel as Model};
use skpwright::unstable::{
    ArchiveDocument as Document, ArchiveTarget, Build, Record, StreamDocument,
};
use skpwright::Note;
use skpwright::{Dictionary, Owner, Release, Value};
use written::*;

const TORCH: &str = "2022/minecraft_torch.skp";
const AXES: &str = "2023/test_axes.skp";
const OPEN: &str = "<n0:AttributeDictionaries";
const CLOSE: &str = "</n0:AttributeDictionaries>";

fn material_name(m: &Material) -> &str {
    match m {
        Material::Solid { name, .. } | Material::Textured { name, .. } => name,
    }
}

fn index_of(m: &Model, name: &str) -> usize {
    m.materials
        .iter()
        .position(|x| material_name(x) == name)
        .unwrap_or_else(|| panic!("no material {name}"))
}

/// The dictionaries of the material `name`, empty when it has none.
fn dictionaries(m: &Model, name: &str) -> Vec<Dictionary> {
    let owner = Owner::Material(index_of(m, name));
    let found: Vec<_> = m.dictionaries.iter().filter(|a| a.owner == owner).collect();
    assert!(found.len() <= 1, "{name}: one list per owner");
    found
        .first()
        .map_or_else(Vec::new, |a| a.dictionaries.clone())
}

fn entry(d: &[Dictionary], dictionary: &str, key: &str) -> Option<Value> {
    d.iter()
        .find(|d| d.name == dictionary)?
        .entries
        .iter()
        .find(|e| e.0 == key)
        .map(|e| e.1.clone())
}

fn set_dictionaries(m: &mut Model, name: &str, dictionaries: Vec<Dictionary>) {
    let owner = Owner::Material(index_of(m, name));
    m.dictionaries.retain(|a| a.owner != owner);
    if !dictionaries.is_empty() {
        m.dictionaries.push(Attributes {
            owner,
            dictionaries,
        });
    }
}

/// The member name and XML of the material called `name`.
fn material_xml(bytes: &[u8], name: &str) -> (String, String) {
    let d = doc(bytes);
    let attr = format!("<mat:material name=\"{name}\"");
    d.entry_names()
        .iter()
        .filter(|n| n.ends_with("/material.xml"))
        .find_map(|n| {
            let xml = String::from_utf8(d.entry(n).unwrap().to_vec()).expect("UTF-8");
            xml.contains(&attr).then(|| (n.to_string(), xml))
        })
        .unwrap_or_else(|| panic!("no material.xml of {name}"))
}

/// The dictionary block of a `material.xml`, from its open tag to its
/// close tag.
fn block(xml: &str) -> Option<&str> {
    let at = xml.find(OPEN)?;
    let end = at + xml[at..].find(CLOSE)? + CLOSE.len();
    Some(&xml[at..end])
}

/// The names of the materials whose XML holds a block, and the blocks.
fn blocks(bytes: &[u8]) -> Vec<(String, String)> {
    let d = doc(bytes);
    d.entry_names()
        .iter()
        .filter(|n| n.ends_with("/material.xml"))
        .filter_map(|n| {
            let xml = String::from_utf8(d.entry(n).unwrap().to_vec()).expect("UTF-8");
            let b = block(&xml)?.to_string();
            let at = xml.find("<mat:material name=\"")? + "<mat:material name=\"".len();
            let name = xml[at..at + xml[at..].find('"')?].to_string();
            Some((name, b))
        })
        .collect()
}

/// `file` with the dictionary block of the material `name` replaced.
fn with_block(file: &[u8], name: &str, new: &str) -> Vec<u8> {
    let (member, xml) = material_xml(file, name);
    let old = block(&xml).expect("a block to replace");
    let xml = xml.replace(old, new);
    let mut d = Document::open(file).unwrap();
    d.set_entry(&member, xml.into_bytes());
    d.write().unwrap()
}

/// A block holding one dictionary, `probe`, of the given attributes.
fn probe_block(attributes: &[&str]) -> String {
    format!(
        "<n0:AttributeDictionaries count=\"1\">\n      <n0:AttributeDictionary name=\"probe\" count=\"{}\">\n        {}\n      </n0:AttributeDictionary>\n    </n0:AttributeDictionaries>",
        attributes.len(),
        attributes.join("\n        ")
    )
}

/// The attributes of every code a confirmed save holds: 4, 6, 7, 10
/// and 11.
const EVERY_CODE: [&str; 6] = [
    "<n0:Attribute key=\"i\" type=\"4\">-7</n0:Attribute>",
    "<n0:Attribute key=\"d\" type=\"6\">0.25</n0:Attribute>",
    "<n0:Attribute key=\"b\" type=\"7\">1</n0:Attribute>",
    "<n0:Attribute key=\"s\" type=\"10\">\n          <![CDATA[a &amp; <b>]]>\n        </n0:Attribute>",
    "<n0:Attribute key=\"e\" type=\"10\">\n          <![CDATA[]]>\n        </n0:Attribute>",
    "<n0:Attribute key=\"a\" type=\"11\" count=\"2\">\n          <value type=\"4\">3</value>\n          <value type=\"4\">-4</value>\n        </n0:Attribute>",
];

fn every_value() -> Vec<(String, Value)> {
    [
        ("i", Value::Int(-7)),
        ("d", Value::Double(0.25)),
        ("b", Value::Bool(true)),
        // Text in CDATA is literal: nothing in it is an entity.
        ("s", Value::Text("a &amp; <b>".to_string())),
        ("e", Value::Text(String::new())),
        ("a", Value::Array(vec![Value::Int(3), Value::Int(-4)])),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect()
}

const UNMAPPED: &str = "<n0:Attribute key=\"u\" type=\"99\">42</n0:Attribute>";

/// A file whose `Ty_Red` holds `attributes` as its one dictionary.
fn torch_with(attributes: &[&str]) -> Vec<u8> {
    with_block(&corpus_bytes(TORCH), "Ty_Red", &probe_block(attributes))
}

fn rebuilt(file: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
    let m = Model::parse(file).unwrap();
    let own = ArchiveTarget::Build(Build::of_model(&m).expect("a row"));
    let at = |t| m.to_archive_with(t, env()).unwrap().0;
    vec![
        ("own row", at(own)),
        ("2021", at(ArchiveTarget::Release(Release::R2021))),
        ("2026", at(ArchiveTarget::Release(Release::R2026))),
        ("2027", at(ArchiveTarget::Release(Release::R2027))),
        ("by content", at(ArchiveTarget::ByContent)),
    ]
}

#[test]
fn a_material_reads_the_dictionaries_of_its_xml() {
    let m = model(TORCH);
    let d = dictionaries(&m, "Ty_Red");
    let names: Vec<&str> = d.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["VRayInfo", "VRayPlugins"]);
    assert_eq!(d[0].entries.len(), 4);
    assert_eq!(
        entry(&d, "VRayInfo", "class"),
        Some(Value::Text("MtlSingleBRDF".to_string()))
    );
    assert_eq!(entry(&d, "VRayInfo", "version"), Some(Value::Int(50002)));
    // Every material with a block, and no other.
    let file = corpus_bytes(TORCH);
    let with: Vec<String> = blocks(&file).into_iter().map(|b| b.0).collect();
    assert_eq!(with.len(), 12);
    for mat in &m.materials {
        let name = material_name(mat);
        let held = !dictionaries(&m, name).is_empty();
        assert_eq!(held, with.iter().any(|w| w == name), "{name}");
    }

    // Bools (type 7).
    let m = model(AXES);
    let d = dictionaries(&m, "CHANT");
    assert_eq!(
        entry(&d, "ladb_opencutlist", "edge_decremented"),
        Some(Value::Bool(true))
    );
    assert_eq!(
        entry(&d, "ladb_opencutlist", "grained"),
        Some(Value::Bool(false))
    );
    assert_eq!(
        entry(&d, "ladb_opencutlist", "std_prices"),
        Some(Value::Text("[{\"val\":\"\",\"dim\":null}]".to_string()))
    );
}

#[test]
fn every_xml_type_code_maps_to_its_value() {
    let m = Model::parse(&torch_with(&EVERY_CODE)).unwrap();
    let d = dictionaries(&m, "Ty_Red");
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].name, "probe");
    assert_eq!(d[0].entries, every_value());
    assert_eq!(m.diagnostics, vec![]);
}

#[test]
fn an_unmapped_type_code_is_reported_and_left_out() {
    let mut attributes = EVERY_CODE.to_vec();
    attributes.insert(1, UNMAPPED);
    let m = Model::parse(&torch_with(&attributes)).unwrap();
    assert_eq!(dictionaries(&m, "Ty_Red")[0].entries, every_value());
    assert!(!m.diagnostics.is_empty(), "the code 99 is reported");
}

/// XML cannot hold `]]>` in one CDATA section.
const SPLIT: &str = "<n0:Attribute key=\"s\" type=\"10\">\n          <![CDATA[a]]]]><![CDATA[>b]]>\n        </n0:Attribute>";

#[test]
fn a_value_split_across_cdata_sections_reads_whole() {
    let m = Model::parse(&torch_with(&[SPLIT])).unwrap();
    assert_eq!(
        entry(&dictionaries(&m, "Ty_Red"), "probe", "s"),
        Some(Value::Text("a]]>b".to_string()))
    );
}

/// The text of the CDATA sections of the attribute `key`, joined.
fn cdata_of(xml: &str, key: &str) -> String {
    let at = xml
        .find(&format!("key=\"{key}\""))
        .unwrap_or_else(|| panic!("no attribute {key}"));
    let body = &xml[at..at + xml[at..].find("</n0:Attribute>").unwrap()];
    let mut rest = body;
    let mut out = String::new();
    while let Some(i) = rest.find("<![CDATA[") {
        rest = &rest[i + "<![CDATA[".len()..];
        let end = rest.find("]]>").expect("CDATA closes");
        out.push_str(&rest[..end]);
        rest = &rest[end + 3..];
    }
    out
}

#[test]
fn edited_dictionaries_are_generated_from_the_model() {
    let mut m = model(TORCH);
    let text = "x]]>y ]]> <&>\n".to_string();
    let mut entries = every_value();
    entries.push(("t".to_string(), Value::Text(text.clone())));
    let edited = vec![Dictionary {
        name: "probe".to_string(),
        entries,
        flag: 0,
        children: Vec::new(),
    }];
    set_dictionaries(&mut m, "Ty_Red", edited.clone());
    for release in [Release::R2021, Release::R2026, Release::R2027] {
        let (bytes, _) = write(&m, release);
        let (_, xml) = material_xml(&bytes, "Ty_Red");
        let b = block(&xml).expect("a generated block");
        assert!(
            xml.contains("xmlns:n0=\"http://sketchup.google.com/schemas/1.0/types\""),
            "{release:?}"
        );
        // Text is CDATA, whole again once the sections are joined.
        assert_eq!(cdata_of(b, "t"), text, "{release:?}");
        assert_eq!(cdata_of(b, "s"), "a &amp; <b>", "{release:?}");
        for (key, code) in [("i", 4), ("d", 6), ("b", 7), ("s", 10), ("a", 11)] {
            assert!(
                b.contains(&format!("key=\"{key}\" type=\"{code}\"")),
                "{release:?}: {key} has type {code}\n{b}"
            );
        }
        let back = Model::parse(&bytes).unwrap();
        assert_eq!(dictionaries(&back, "Ty_Red"), edited, "{release:?}");
        assert_eq!(back.diagnostics, vec![], "{release:?}");
    }
}

/// A built dictionary on a material that had none, and on a textured one.
#[test]
fn an_added_dictionary_is_written_to_the_material_xml() {
    let added = vec![Dictionary {
        name: "added".to_string(),
        entries: vec![("k".to_string(), Value::Int(5))],
        flag: 0,
        children: Vec::new(),
    }];
    for (file, textured) in [(TORCH, false), ("2026/house.skp", true)] {
        let mut m = model(file);
        let name = m
            .materials
            .iter()
            .filter(|x| matches!(x, Material::Textured { .. }) == textured)
            .map(|x| material_name(x).to_string())
            .find(|n| dictionaries(&m, n).is_empty())
            .expect("a material without dictionaries");
        set_dictionaries(&mut m, &name, added.clone());
        let (bytes, _) = write(&m, Release::R2027);
        let (_, xml) = material_xml(&bytes, &name);
        assert!(
            block(&xml).is_some_and(|b| b.contains("name=\"added\"")),
            "{file} {name}"
        );
        assert!(xml.contains("xmlns:n0="), "{file} {name}");
        let back = Model::parse(&bytes).unwrap();
        assert_eq!(dictionaries(&back, &name), added, "{file} {name}");
    }
}

/// Values no observed type code stands for are lost, with a note.
#[test]
fn a_value_with_no_xml_type_is_noted() {
    let with = |value: Option<Value>| {
        let mut m = model(TORCH);
        let mut entries = vec![("k".to_string(), Value::Int(1))];
        entries.extend(value.map(|v| ("v".to_string(), v)));
        set_dictionaries(
            &mut m,
            "Ty_Red",
            vec![Dictionary {
                name: "probe".to_string(),
                entries,
                flag: 0,
                children: Vec::new(),
            }],
        );
        write(&m, Release::R2027)
    };
    let (_, plain) = with(None);
    let (bytes, notes) = with(Some(Value::Vector([1.0, 2.0, 3.0])));
    assert!(notes.len() > plain.len(), "a note: {notes:?}");
    let back = Model::parse(&bytes).unwrap();
    let d = dictionaries(&back, "Ty_Red");
    assert_eq!(entry(&d, "probe", "k"), Some(Value::Int(1)));
    assert_eq!(entry(&d, "probe", "v"), None);
}

#[test]
fn unedited_blocks_are_written_back_as_read() {
    for file in [TORCH, AXES] {
        let data = corpus_bytes(file);
        let source = blocks(&data);
        assert!(!source.is_empty());
        for (target, bytes) in rebuilt(&data) {
            let written = blocks(&bytes);
            for (name, b) in &source {
                let got = written.iter().find(|w| &w.0 == name).map(|w| &w.1);
                assert_eq!(got, Some(b), "{file} {name}, {target}");
                assert!(
                    material_xml(&bytes, name).1.contains("xmlns:n0="),
                    "{file} {name}, {target}"
                );
            }
            assert_eq!(written.len(), source.len(), "{file}, {target}");
        }
    }
}

/// The verbatim block keeps what the model cannot: the order, the
/// whitespace and the entries of unmapped types.
#[test]
fn an_unedited_block_keeps_its_unmapped_entries() {
    let odd = probe_block(&[
        UNMAPPED,
        "   <n0:Attribute key=\"i\"  type=\"4\">1</n0:Attribute>",
    ]);
    let data = with_block(&corpus_bytes(TORCH), "Ty_Red", &odd);
    for (target, bytes) in rebuilt(&data) {
        let (_, xml) = material_xml(&bytes, "Ty_Red");
        assert_eq!(block(&xml), Some(odd.as_str()), "{target}");
    }

    // Edited, the block is generated and the unmapped entry is lost, with
    // a note that the same edit without that entry does not give.
    let edit = |data: &[u8]| {
        let mut m = Model::parse(data).unwrap();
        let mut d = dictionaries(&m, "Ty_Red");
        assert_eq!(d.len(), 1, "the block reads");
        d[0].entries[0].1 = Value::Int(2);
        set_dictionaries(&mut m, "Ty_Red", d);
        write(&m, Release::R2027)
    };
    let (bytes, notes) = edit(&data);
    let (_, plain) = edit(&torch_with(&[
        "<n0:Attribute key=\"i\" type=\"4\">1</n0:Attribute>",
    ]));
    assert!(notes.len() > plain.len(), "a note: {notes:?}");
    let (_, xml) = material_xml(&bytes, "Ty_Red");
    let b = block(&xml).expect("a block");
    assert!(!b.contains("type=\"99\""), "{b}");
    assert!(b.contains("type=\"4\">2<"), "{b}");
}

#[test]
fn a_material_without_dictionaries_declares_no_namespace() {
    let mut m = model(TORCH);
    set_dictionaries(&mut m, "Ty_Red", Vec::new());
    let (bytes, _) = write(&m, Release::R2027);
    let (_, xml) = material_xml(&bytes, "Ty_Red");
    assert_eq!(block(&xml), None);
    assert!(!xml.contains("xmlns:n0"), "{xml}");
    for file in [TORCH, "2026/house.skp"] {
        let (bytes, _) = write(&model(file), Release::R2027);
        let d = doc(&bytes);
        for n in d.entry_names() {
            if n.ends_with("/material.xml") {
                let xml = String::from_utf8_lossy(d.entry(n).unwrap());
                assert_eq!(
                    xml.contains("xmlns:n0="),
                    block(&xml).is_some(),
                    "{file} {n}"
                );
            }
        }
    }
}

/// The attribute records (`0x36b5`) under each material record.
fn material_attribute_records(bytes: &[u8]) -> usize {
    let w = root(bytes);
    all_below(&w, 0x32C8)
        .iter()
        .map(|m| all_below(m, 0x36B5).len())
        .sum()
}

#[test]
fn a_write_holds_each_dictionary_once_and_none_in_model_dat() {
    for (target, bytes) in rebuilt(&corpus_bytes(TORCH)) {
        assert_eq!(material_attribute_records(&bytes), 0, "{target}");
        // Other owners' dictionaries stay in model.dat.
        assert!(!all_below(&root(&bytes), 0x36B5).is_empty(), "{target}");
        let (_, xml) = material_xml(&bytes, "Ty_Red");
        for name in ["VRayInfo", "VRayPlugins"] {
            let tag = format!("<n0:AttributeDictionary name=\"{name}\"");
            assert_eq!(xml.matches(&tag).count(), 1, "{target} {name}");
        }
        let back = Model::parse(&bytes).unwrap();
        let names: Vec<String> = dictionaries(&back, "Ty_Red")
            .into_iter()
            .map(|d| d.name)
            .collect();
        assert_eq!(names, ["VRayInfo", "VRayPlugins"], "{target}");
        assert_eq!(back.diagnostics, vec![], "{target}");
    }
}

fn find_mut(r: &mut Record, tag: u16) -> Option<&mut Record> {
    if r.tag == tag {
        return Some(r);
    }
    r.children_mut()?.iter_mut().find_map(|k| find_mut(k, tag))
}

/// Passes before the change: a material dictionary held in `model.dat`
/// is still read. No observed save holds one; the fixture moves a copy of
/// a definition's attribute record to the first material.
#[test]
fn a_material_dictionary_of_model_dat_is_read() {
    let data = corpus_bytes(TORCH);
    let mut d = Document::open(&data).unwrap();
    let mut tree = d.tree().unwrap();
    let attrs = all_below(&tree, 0x05DD)
        .into_iter()
        .find(|r| !all_below(r, 0x36B5).is_empty())
        .expect("an attribute record with a dictionary")
        .clone();
    let material = find_mut(&mut tree, 0x32C8).expect("a material record");
    let base = find_mut(material, 0x05DC).expect("its entity base");
    let kids = base.children_mut().unwrap();
    kids.retain(|k| k.tag != 0x05DD);
    kids.insert(0, attrs);
    d.set_tree(&tree);
    let m = Model::parse(&d.write().unwrap()).unwrap();
    assert!(
        m.dictionaries
            .iter()
            .any(|a| matches!(a.owner, Owner::Material(_))),
        "{:?}",
        m.diagnostics
    );
}

#[test]
fn a_stream_write_keeps_material_dictionaries() {
    let m = model(TORCH);
    let want = dictionaries(&m, "Ty_Red");
    assert_eq!(want.len(), 2, "read from the XML");
    let bytes = StreamDocument::from_model(&m, Release::R2017)
        .unwrap()
        .write();
    let back = Model::parse(&bytes).unwrap();
    let got = dictionaries(&back, "Ty_Red");
    assert_eq!(got.len(), 2);
    for (g, w) in got.iter().zip(&want) {
        assert_eq!((&g.name, &g.entries), (&w.name, &w.entries));
    }
}

/// One dictionary of one entry.
fn single(name: &str, key: &str, value: Value) -> Vec<Dictionary> {
    vec![Dictionary {
        name: name.to_string(),
        entries: vec![(key.to_string(), value)],
        flag: 0,
        children: Vec::new(),
    }]
}

/// The torch with `dictionaries` on `Ty_Red`, written as SketchUp 2027:
/// the bytes and the notes.
fn write_red(dictionaries: Vec<Dictionary>) -> (Vec<u8>, Vec<Note>) {
    let mut m = model(TORCH);
    set_dictionaries(&mut m, "Ty_Red", dictionaries);
    write(&m, Release::R2027)
}

fn read_red(bytes: &[u8]) -> Vec<Dictionary> {
    dictionaries(&Model::parse(bytes).unwrap(), "Ty_Red")
}

/// An array is written at every row that writes the block, and conforms
/// there, also at a row no confirmed save shows one in.
#[test]
fn a_material_array_conforms_at_2021() {
    let array = Value::Array(vec![Value::Int(3), Value::Text("t".to_string())]);
    let added = single("probe", "a", array);
    let mut m = model(TORCH);
    set_dictionaries(&mut m, "Ty_Red", added.clone());
    let row = conformance::row("21.1.332", 11, false).expect("a row");
    let (bytes, _) = write(&m, Release::R2021);
    conformance::assert_written(&m, &bytes, row, "a material array");
    let (_, xml) = material_xml(&bytes, "Ty_Red");
    assert!(block(&xml).is_some_and(|b| b.contains("<value type=\"4\">3</value>")));
    assert_eq!(read_red(&bytes), added);
}

/// XML 1.0 allows U+007F to U+009F.
#[test]
fn control_characters_xml_allows_survive_a_write() {
    let odd = "a\u{7f}b\u{80}c\u{85}d\u{9f}e";
    let text = |s: &str| Value::Text(s.to_string());
    for (what, added) in [
        ("value", single("probe", "k", text(odd))),
        (
            "array value",
            single("probe", "k", Value::Array(vec![text(odd)])),
        ),
        ("key", single("probe", odd, Value::Int(1))),
        ("dictionary name", single(odd, "k", Value::Int(1))),
    ] {
        let (bytes, _) = write_red(added.clone());
        assert_eq!(read_red(&bytes), added, "{what}");
    }
}

/// XML 1.0 has no U+FFFE and no U+FFFF, raw or as a reference.
#[test]
fn noncharacters_are_dropped_with_a_note() {
    let text = |s: String| Value::Text(s);
    let build = |what: &str, s: &str| match what {
        "value" => single("probe", "k", text(s.to_string())),
        "array value" => single("probe", "k", Value::Array(vec![text(s.to_string())])),
        "key" => single("probe", s, Value::Int(1)),
        _ => single(s, "k", Value::Int(1)),
    };
    for what in ["value", "array value", "key", "dictionary name"] {
        let (bytes, notes) = write_red(build(what, "a\u{fffe}b\u{ffff}c"));
        let (_, xml) = material_xml(&bytes, "Ty_Red");
        for bad in ["\u{fffe}", "\u{ffff}", "&#65534;", "&#65535;", "&#xFFF"] {
            assert!(!xml.contains(bad), "{what}: {bad:?} is written");
        }
        assert_eq!(read_red(&bytes), build(what, "abc"), "{what}");
        let (_, plain) = write_red(build(what, "abc"));
        assert!(notes.len() > plain.len(), "{what}: a note: {notes:?}");
    }
}

/// The text between the quotes of the first `attribute` of `block`.
fn raw_attribute<'a>(block: &'a str, element: &str, attribute: &str) -> &'a str {
    let at = block.find(element).expect("the element") + element.len();
    let at = at + block[at..].find(attribute).expect("the attribute") + attribute.len();
    &block[at..at + block[at..].find('"').expect("a closing quote")]
}

/// An XML reader turns a newline, tab or CR written raw in an attribute
/// into a space; written as a character reference it is kept.
#[test]
fn line_ends_and_tabs_in_keys_and_names_are_references() {
    let (name, key) = ("p\nq\tr\rs\r\nt", "a\nb\tc\rd\r\ne");
    let added = single(name, key, Value::Int(1));
    let (bytes, _) = write_red(added.clone());
    let (_, xml) = material_xml(&bytes, "Ty_Red");
    let b = block(&xml).expect("a block");
    for (element, attribute) in [
        ("<n0:AttributeDictionary ", "name=\""),
        ("<n0:Attribute ", "key=\""),
    ] {
        let raw = raw_attribute(b, element, attribute);
        assert!(
            !raw.contains(['\n', '\t', '\r']),
            "{element}{attribute}: written raw: {raw:?}"
        );
    }
    assert_eq!(read_red(&bytes), added);
}

/// A `material.xml` that is not UTF-8 reads from its lossy text with a
/// diagnostic, and its block is not one to write back as read.
#[test]
fn a_material_xml_that_is_not_utf8_is_reported_and_regenerated() {
    let odd = probe_block(&[
        "   <n0:Attribute key=\"s\"  type=\"10\">\n          <![CDATA[a?b]]>\n        </n0:Attribute>",
    ]);
    let file = with_block(&corpus_bytes(TORCH), "Ty_Red", &odd);
    let (member, xml) = material_xml(&file, "Ty_Red");
    let mut bytes = xml.into_bytes();
    let at = bytes.windows(3).position(|w| w == b"a?b").unwrap();
    bytes[at + 1] = 0xFF;
    let mut d = Document::open(&file).unwrap();
    d.set_entry(&member, bytes);
    let bad = d.write().unwrap();

    let text = Value::Text("a\u{fffd}b".to_string());
    let m = Model::parse(&bad).unwrap();
    assert_eq!(
        entry(&dictionaries(&m, "Ty_Red"), "probe", "s"),
        Some(text.clone())
    );
    assert!(Model::parse(&file).unwrap().diagnostics.is_empty());
    assert!(!m.diagnostics.is_empty(), "the bad byte is reported");

    let (written, _) = write(&m, Release::R2027);
    let (_, xml) = material_xml(&written, "Ty_Red");
    let b = block(&xml).expect("a block");
    assert!(!b.contains("key=\"s\"  type"), "carried as read:\n{b}");
    assert_eq!(entry(&read_red(&written), "probe", "s"), Some(text));
}

/// Real saves hold a CR as it is inside CDATA.
#[test]
fn a_carriage_return_is_written_raw_in_cdata() {
    let added = single("probe", "k", Value::Text("a\r\nb\rc".to_string()));
    let (bytes, _) = write_red(added.clone());
    let (_, xml) = material_xml(&bytes, "Ty_Red");
    let b = block(&xml).expect("a block");
    assert!(b.contains("<![CDATA[a\r\nb\rc]]>"), "{b}");
    assert_eq!(read_red(&bytes), added);
}

// --------------------------------------- a block and the material's name

/// Blocks that read as no dictionaries at all, as a material without a block
/// does: an empty one, and one holding only an attribute of an unmapped type
/// outside any dictionary. No observed save holds either.
const NO_DICTIONARIES: [&str; 2] = [
    "<n0:AttributeDictionaries count=\"0\">\n    </n0:AttributeDictionaries>",
    "<n0:AttributeDictionaries count=\"0\">\n      <n0:Attribute key=\"u\" type=\"99\">42</n0:Attribute>\n    </n0:AttributeDictionaries>",
];

/// The torch with `block` on `Ty_Red`, and a material that has none.
fn red_and_bare(block: &str) -> (Vec<u8>, String) {
    let file = with_block(&corpus_bytes(TORCH), "Ty_Red", block);
    let m = Model::parse(&file).unwrap();
    assert!(dictionaries(&m, "Ty_Red").is_empty(), "no dictionaries");
    let bare = m
        .materials
        .iter()
        .map(|x| material_name(x).to_string())
        .find(|n| n != "Ty_Red" && dictionaries(&m, n).is_empty())
        .expect("a material without dictionaries");
    (file, bare)
}

#[test]
fn a_block_does_not_move_to_a_material_swapped_into_its_place() {
    for odd in NO_DICTIONARIES {
        let (file, bare) = red_and_bare(odd);
        let mut m = Model::parse(&file).unwrap();
        let (red, other) = (index_of(&m, "Ty_Red"), index_of(&m, &bare));
        m.materials.swap(red, other);
        let (bytes, _) = write(&m, Release::R2027);
        assert_eq!(block(&material_xml(&bytes, &bare).1), None, "{odd}");
        let (_, xml) = material_xml(&bytes, "Ty_Red");
        assert!(block(&xml).is_none_or(|b| b == odd), "{xml}");
    }
}

/// Remove the material at `at`, with its dictionaries; those of later
/// materials follow them down.
fn remove_material(m: &mut Model, at: usize) {
    m.materials.remove(at);
    m.dictionaries.retain(|a| a.owner != Owner::Material(at));
    for a in &mut m.dictionaries {
        if let Owner::Material(i) = &mut a.owner {
            if *i > at {
                *i -= 1;
            }
        }
    }
}

#[test]
fn a_block_does_not_move_to_the_material_after_a_removed_one() {
    for odd in NO_DICTIONARIES {
        let m = model(TORCH);
        // A material with a block, followed by one without.
        let at = (0..m.materials.len() - 1)
            .find(|&i| {
                let with = |i: usize| !dictionaries(&m, material_name(&m.materials[i])).is_empty();
                with(i) && !with(i + 1)
            })
            .expect("such a pair");
        let owner = material_name(&m.materials[at]).to_string();
        let next = material_name(&m.materials[at + 1]).to_string();
        let file = with_block(&corpus_bytes(TORCH), &owner, odd);
        let mut m = Model::parse(&file).unwrap();
        assert!(dictionaries(&m, &owner).is_empty());
        remove_material(&mut m, at);
        let (bytes, _) = write(&m, Release::R2027);
        assert_eq!(block(&material_xml(&bytes, &next).1), None, "{odd}");
    }
}

/// Two materials whose dictionaries read the same and whose blocks differ in
/// an unmapped entry: neither gets the other's.
#[test]
fn blocks_of_equal_dictionaries_stay_with_their_materials() {
    let odd = |v: &str| {
        probe_block(&[&format!(
            "<n0:Attribute key=\"u\" type=\"99\">{v}</n0:Attribute>"
        )])
    };
    let (first, second) = (odd("1"), odd("2"));
    let names: Vec<String> = blocks(&corpus_bytes(TORCH))
        .into_iter()
        .map(|b| b.0)
        .filter(|n| n != "Ty_Red")
        .take(1)
        .collect();
    let other = names[0].as_str();
    let file = with_block(&corpus_bytes(TORCH), "Ty_Red", &first);
    let file = with_block(&file, other, &second);
    let mut m = Model::parse(&file).unwrap();
    assert_eq!(dictionaries(&m, "Ty_Red"), dictionaries(&m, other));
    let (a, b) = (index_of(&m, "Ty_Red"), index_of(&m, other));
    m.materials.swap(a, b);
    let (bytes, _) = write(&m, Release::R2027);
    for (name, wrong) in [("Ty_Red", &second), (other, &first)] {
        let (_, xml) = material_xml(&bytes, name);
        assert_ne!(block(&xml), Some(wrong.as_str()), "{name}");
    }
}

/// The torch whose `Ty_Red` has the block `probe` in its document and a
/// copy of a definition's attribute record after the id of its record, as
/// saves order the two.
fn record_beside_block() -> Vec<u8> {
    let odd = probe_block(&[
        UNMAPPED,
        "<n0:Attribute key=\"i\" type=\"4\">1</n0:Attribute>",
    ]);
    let file = with_block(&corpus_bytes(TORCH), "Ty_Red", &odd);
    let (member, _) = material_xml(&file, "Ty_Red");
    let folder = member
        .strip_prefix("materials/")
        .and_then(|f| f.strip_suffix("/material.xml"))
        .unwrap();
    let mut d = Document::open(&file).unwrap();
    let mut tree = d.tree().unwrap();
    let attrs = all_below(&tree, 0x05DD)
        .into_iter()
        .find(|r| !all_below(r, 0x36B5).is_empty())
        .expect("an attribute record with a dictionary")
        .clone();
    let material = find_material(&mut tree, folder).expect("its record");
    let base = find_mut(material, 0x05DC).expect("its entity base");
    let kids = base.children_mut().unwrap();
    kids.retain(|k| k.tag != 0x05DD);
    kids.push(attrs);
    d.set_tree(&tree);
    d.write().unwrap()
}

/// The record of a material can hold a dictionary its XML document does not.
/// An unedited rewrite keeps the document's block all the same, and both
/// dictionaries.
#[test]
fn a_record_dictionary_beside_the_block_leaves_the_block_as_read() {
    let file = record_beside_block();
    let want = dictionaries(&Model::parse(&file).unwrap(), "Ty_Red");
    assert!(want.len() > 1, "one of the document and one of the record");
    assert_eq!(want[0].name, "probe");
    for (target, bytes) in rebuilt(&file) {
        let (_, xml) = material_xml(&bytes, "Ty_Red");
        let b = block(&xml).expect("a block");
        assert!(b.contains("type=\"99\">42<"), "{target}: {b}");
        let back = Model::parse(&bytes).unwrap();
        assert_eq!(dictionaries(&back, "Ty_Red"), want, "{target}");
    }
}

/// A record dictionary under the name of one in the document's block, with
/// other entries, is kept beside it, or the read says that it is not.
#[test]
fn a_record_dictionary_named_as_one_of_the_block_is_not_lost_silently() {
    // What the record holds, read beside a block of another name.
    let mut record = dictionaries(&Model::parse(&record_beside_block()).unwrap(), "Ty_Red");
    record.retain(|d| d.name != "probe");
    let record = record.swap_remove(0);
    assert!(!record.entries.is_empty());

    // The same file, the block's dictionary renamed to the record's name.
    let file = record_beside_block();
    let (_, xml) = material_xml(&file, "Ty_Red");
    let renamed = block(&xml)
        .unwrap()
        .replace("name=\"probe\"", &format!("name=\"{}\"", record.name));
    let file = with_block(&file, "Ty_Red", &renamed);
    let m = Model::parse(&file).unwrap();
    let got = dictionaries(&m, "Ty_Red");
    assert!(
        got.iter()
            .any(|d| d.name == record.name && entry(&got, &d.name, "i") == Some(Value::Int(1))),
        "the block's dictionary is read: {got:?}"
    );
    let kept = record.entries.iter().all(|(k, v)| {
        got.iter()
            .filter(|d| d.name == record.name)
            .any(|d| d.entries.contains(&(k.clone(), v.clone())))
    });
    assert!(
        kept || !m.diagnostics.iter().all(|d| {
            matches!(d, skpwright::Diagnostic::Skipped { class, .. } if class.contains("99"))
        }),
        "the record's {:?} is dropped, and the diagnostics are {:?}",
        record.name,
        m.diagnostics
    );
}

/// The entity base `0x05dc` holds the id `0x05de` and then the attribute
/// record `0x05dd`, in a material record as in any other.
#[test]
fn a_record_dictionary_is_written_after_the_entity_id() {
    for (target, bytes) in rebuilt(&record_beside_block()) {
        let mut held = 0;
        for material in all_below(&root(&bytes), 0x32C8) {
            let tags: Vec<u16> = material
                .get(0x05DC)
                .map(|base| kids(base).iter().map(|k| k.tag).collect())
                .expect("an entity base");
            if tags.contains(&0x05DD) {
                assert_eq!(tags, [0x05DE, 0x05DD], "{target}");
                held += 1;
            }
        }
        assert_eq!(held, 1, "{target}: a material record with dictionaries");
    }
}

/// The material record (`0x32c8`) of the material in `folder`.
fn find_material<'a>(r: &'a mut Record, folder: &str) -> Option<&'a mut Record> {
    if r.tag == 0x32C8 && r.get(0x32CC).map(Record::text).as_deref() == Some(folder) {
        return Some(r);
    }
    r.children_mut()?
        .iter_mut()
        .find_map(|k| find_material(k, folder))
}

/// `file` with the prefix of the material `name`'s dictionary block
/// renamed from `n0` to `n1`: the namespace declaration and every tag of
/// the block. The prefix is arbitrary; a document may bind it to any
/// number.
fn renamed_to_n1(file: &[u8], name: &str) -> Vec<u8> {
    let (member, xml) = material_xml(file, name);
    let old = block(&xml).expect("a block to rename");
    let xml = xml
        .replace(old, &old.replace("n0:", "n1:"))
        .replace("xmlns:n0=", "xmlns:n1=");
    assert!(!xml.contains("n0:"), "every n0 tag renamed");
    let mut d = Document::open(file).unwrap();
    d.set_entry(&member, xml.into_bytes());
    d.write().unwrap()
}

/// The prefixes the element tags of `xml` use that no `xmlns:` declares.
fn undeclared_prefixes(xml: &str) -> Vec<String> {
    let mut used = std::collections::BTreeSet::new();
    for (i, _) in xml.match_indices('<') {
        let rest = xml[i + 1..].trim_start_matches('/');
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
            .collect();
        if let Some((prefix, _)) = name.split_once(':') {
            used.insert(prefix.to_string());
        }
    }
    used.into_iter()
        .filter(|p| !xml.contains(&format!("xmlns:{p}=\"")))
        .collect()
}

#[test]
fn a_renamed_dictionary_prefix_reads_the_same_dictionaries() {
    let want = dictionaries(&model(TORCH), "Ty_Red");
    assert!(!want.is_empty());
    let renamed = renamed_to_n1(&corpus_bytes(TORCH), "Ty_Red");
    let m = Model::parse(&renamed).unwrap();
    assert_eq!(dictionaries(&m, "Ty_Red"), want);
}

#[test]
fn a_renamed_block_written_as_read_declares_its_prefixes() {
    let want = dictionaries(&model(TORCH), "Ty_Red");
    let renamed = renamed_to_n1(&corpus_bytes(TORCH), "Ty_Red");
    let bytes = rebuilt(&renamed)
        .into_iter()
        .find(|r| r.0 == "own row")
        .expect("own row")
        .1;
    let (_, xml) = material_xml(&bytes, "Ty_Red");
    assert_eq!(undeclared_prefixes(&xml), Vec::<String>::new(), "own row");
    let back = Model::parse(&bytes).unwrap();
    assert_eq!(dictionaries(&back, "Ty_Red"), want, "own row");
    assert!(
        xml.contains("<n1:AttributeDictionaries"),
        "block carried as read"
    );
}

#[test]
fn a_renamed_block_regenerated_after_an_edit_declares_its_prefixes() {
    let mut edited = dictionaries(&model(TORCH), "Ty_Red");
    edited[0]
        .entries
        .push(("t".to_string(), Value::Text("edited".to_string())));
    let renamed = renamed_to_n1(&corpus_bytes(TORCH), "Ty_Red");
    let mut m = Model::parse(&renamed).unwrap();
    set_dictionaries(&mut m, "Ty_Red", edited.clone());
    for release in [Release::R2021, Release::R2026, Release::R2027] {
        let (bytes, _) = write(&m, release);
        let (_, xml) = material_xml(&bytes, "Ty_Red");
        assert_eq!(
            undeclared_prefixes(&xml),
            Vec::<String>::new(),
            "{release:?}"
        );
        // One block, not the carried one beside a regenerated one.
        assert_eq!(
            xml.matches("AttributeDictionaries").count(),
            2,
            "{release:?}"
        );
        let back = Model::parse(&bytes).unwrap();
        assert_eq!(dictionaries(&back, "Ty_Red"), edited, "{release:?}");
    }
}

/// The kind and count of the note about values of a material's dictionaries
/// the read left out, once the dictionaries have changed.
#[test]
fn note_kind_of_unread_material_values() {
    let mut m = Model::parse(&torch_with(&[UNMAPPED, EVERY_CODE[0]])).unwrap();
    set_dictionaries(&mut m, "Ty_Red", single("probe", "i", Value::Int(1)));
    let options = skpwright::WriteOptions::new()
        .release(Release::R2027)
        .env(env());
    let notes = m.to_bytes(&options).unwrap().notes;
    let found: Vec<_> = notes
        .iter()
        .filter(|n| {
            n.message()
                .contains("values or elements of a material's dictionaries are not read")
        })
        .map(|n| (n.kind(), n.count(), n.subject()))
        .collect();
    let kind = skpwright::NoteKind::CarriedValueReplaced(skpwright::CarriedFamily::MaterialBlock);
    assert_eq!(found, [(kind, Some(1), None)], "{notes:?}");
}

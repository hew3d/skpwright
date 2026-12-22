//! §16.14: a saved style's description is the `desc` attribute of its
//! `style.xml`, and its record's `0x6b6e` is empty
//! (`corpus/2026/box.skp`).

mod common;
mod written;

use common::{corpus_bytes, model};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{
    ArchiveDocument as Document, ArchiveTarget, Build, Record, StreamDocument,
};
use skpwright::Release;
use written::*;

const FILES: [&str; 4] = [
    "2026/box.skp",
    "2027/n-base.skp",
    "2022/minecraft_torch.skp",
    "2021/Clip2040_v1.skp",
];

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The `desc` of a style document, unescaped.
fn desc(xml: &str) -> String {
    let at = xml.find("<sty:style ").expect("a style element");
    let tag = &xml[at..at + xml[at..].find('>').unwrap()];
    let i = tag.find(" desc=\"").expect("desc") + 7;
    unescape(&tag[i..i + tag[i..].find('"').unwrap()])
}

/// The descriptions of the named style documents, by folder.
fn named(bytes: &[u8]) -> Vec<(String, String)> {
    styles(bytes)
        .into_iter()
        .filter(|(folder, _)| !folder.ends_with("_1"))
        .map(|(folder, xml)| (folder, desc(&xml)))
        .collect()
}

/// The `0x6b6e` text of every style record, the current settings' too.
fn record_texts(bytes: &[u8]) -> Vec<String> {
    let w = root(bytes);
    let out: Vec<String> = all_below(&w, 0x6B6E).iter().map(|r| r.text()).collect();
    assert!(out.len() > 1, "a style record and the current one");
    out
}

fn targets(m: &Model) -> Vec<(&'static str, ArchiveTarget)> {
    vec![
        (
            "own row",
            ArchiveTarget::Build(Build::of_model(m).expect("a row")),
        ),
        ("2021", ArchiveTarget::Release(Release::R2021)),
        ("2027", ArchiveTarget::Release(Release::R2027)),
        ("by content", ArchiveTarget::ByContent),
    ]
}

fn to(m: &Model, t: ArchiveTarget) -> Vec<u8> {
    m.to_archive_with(t, env()).unwrap().0
}

/// The description of the style whose folder is `name`.
fn description<'a>(m: &'a Model, name: &str) -> &'a str {
    &m.styles
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no style {name}"))
        .description
}

/// `file` with the `desc` of the document in `folder` set to the XML text
/// `raw`.
fn with_desc(file: &[u8], folder: &str, raw: &str) -> Vec<u8> {
    let mut d = Document::open(file).unwrap();
    let path = format!("styles/{folder}/style.xml");
    let xml = String::from_utf8(d.entry(&path).unwrap().to_vec()).unwrap();
    let at = xml.find(" desc=\"").unwrap() + 7;
    let end = at + xml[at..].find('"').unwrap();
    let xml = format!("{}{raw}{}", &xml[..at], &xml[end..]);
    d.set_entry(&path, xml.into_bytes());
    d.write().unwrap()
}

/// `file` with the `0x6b6e` of every saved style record set to `text`.
fn with_record_text(file: &[u8], text: &str) -> Vec<u8> {
    fn visit(r: &mut Record, text: &str, saved: bool) {
        let saved = saved || r.tag == 0x6979;
        if r.tag == 0x6B6E && saved {
            *r = Record::string(0x6B6E, text);
        } else if let Some(kids) = r.children_mut() {
            for k in kids {
                visit(k, text, saved);
            }
        }
    }
    let mut d = Document::open(file).unwrap();
    let mut tree = d.tree().unwrap();
    visit(&mut tree, text, false);
    d.set_tree(&tree);
    d.write().unwrap()
}

fn active_name(file: &[u8]) -> String {
    let m = Model::parse(file).unwrap();
    m.styles[m.active_style.unwrap()].name.clone()
}

#[test]
fn a_saved_style_reads_the_documents_description() {
    for file in FILES {
        let data = corpus_bytes(file);
        let m = model(file);
        let source = named(&data);
        assert!(!source.is_empty());
        for (name, want) in &source {
            assert!(!want.is_empty(), "{file} {name}");
            assert_eq!(description(&m, name), want, "{file} {name}");
        }
    }
}

#[test]
fn the_record_text_serves_where_the_document_has_none() {
    let data = corpus_bytes("2026/box.skp");
    let name = active_name(&data);
    let data = with_record_text(&data, "from the record");

    // The document's description wins.
    let m = Model::parse(&data).unwrap();
    assert_eq!(description(&m, &name), named(&data)[0].1);

    let empty = with_desc(&data, &name, "");
    let m = Model::parse(&empty).unwrap();
    assert_eq!(description(&m, &name), "from the record");

    let mut d = Document::open(&data).unwrap();
    assert!(d.remove_entry(&format!("styles/{name}/style.xml")));
    let m = Model::parse(&d.write().unwrap()).unwrap();
    assert_eq!(description(&m, &name), "from the record");
}

const RAW: &str = "It&apos;s &quot;a&quot; &lt;b&gt; &amp;amp; c";
const TEXT: &str = "It's \"a\" <b> &amp; c";

#[test]
fn an_apostrophe_is_decoded_and_stays_so() {
    let data = corpus_bytes("2026/box.skp");
    let name = active_name(&data);
    let data = with_desc(&data, &name, RAW);
    let data = with_desc(&data, &format!("{name}_1"), RAW);
    let m = Model::parse(&data).unwrap();
    assert_eq!(description(&m, &name), TEXT);
    for (what, t) in targets(&m) {
        let written = to(&m, t);
        for (folder, xml) in styles(&written) {
            assert_eq!(desc(&xml), TEXT, "{what} {folder}");
        }
        let back = Model::parse(&written).unwrap();
        assert_eq!(description(&back, &name), TEXT, "{what}");
        assert_eq!(back.features.current_style, None, "{what}");
    }
}

#[test]
fn the_current_styles_apostrophe_is_decoded() {
    let data = corpus_bytes("2026/box.skp");
    let name = active_name(&data);
    // Apart from the named style, so that the current one is kept.
    let data = with_desc(&data, &format!("{name}_1"), RAW);
    let m = Model::parse(&data).unwrap();
    let current = m.features.current_style.as_ref().expect("a current style");
    assert_eq!(current.description, TEXT);
    for (what, t) in targets(&m) {
        let written = to(&m, t);
        let (xml, _) = current_and_named(&written);
        assert_eq!(desc(&xml), TEXT, "{what}");
        let back = Model::parse(&written).unwrap();
        let current = back.features.current_style.expect("a current style");
        assert_eq!(current.description, TEXT, "{what}");
    }
}

#[test]
fn a_rewrite_puts_the_description_in_the_document_alone() {
    for file in FILES {
        let data = corpus_bytes(file);
        let m = model(file);
        let (current, _) = current_and_named(&data);
        for (what, t) in targets(&m) {
            let written = to(&m, t);
            assert_eq!(named(&written), named(&data), "{file} {what}");
            let (got, _) = current_and_named(&written);
            assert_eq!(desc(&got), desc(&current), "{file} {what}");
            for text in record_texts(&written) {
                assert_eq!(text, "", "{file} {what}");
            }
        }
    }
}

#[test]
fn an_edited_description_is_written_to_the_document() {
    let mut m = model("2026/box.skp");
    let active = m.active_style.unwrap();
    let name = m.styles[active].name.clone();
    m.styles[active].description = "Edited's".to_string();
    let written = to(&m, ArchiveTarget::Release(Release::R2027));
    assert_eq!(named(&written)[0].1, "Edited's");
    for text in record_texts(&written) {
        assert_eq!(text, "");
    }
    let back = Model::parse(&written).unwrap();
    assert_eq!(description(&back, &name), "Edited's");
}

#[test]
fn a_stream_write_receives_the_description() {
    let m = model("2026/box.skp");
    let data = corpus_bytes("2026/box.skp");
    let bytes = StreamDocument::from_model(&m, Release::R2017)
        .unwrap()
        .write();
    let back = Model::parse(&bytes).unwrap();
    for (name, want) in named(&data) {
        assert_eq!(description(&back, &name), want, "{name}");
    }
}

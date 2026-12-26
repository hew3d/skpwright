//! What a written 2026-container file holds, read from its bytes: records
//! of `model.dat`, style documents, members and `meta/meta.dat`.
#![allow(dead_code)]

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument as Document, ArchiveTarget, Body, Build, Record};
use skpwright::{Note, Release, WriteEnv};

pub fn env() -> WriteEnv {
    WriteEnv::new(1_800_000_000, 11)
}

/// The bytes and notes of `m` written as `release`.
pub fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    m.to_archive_with(ArchiveTarget::Release(release), env())
        .unwrap_or_else(|e| panic!("{release:?}: {e}"))
}

/// The bytes of `m` written as the web build of 24.0.0, which no release
/// names.
pub fn written_at_24_web(m: &Model) -> Vec<u8> {
    Build::rows()
        .iter()
        .find_map(|&b| {
            let (bytes, _) = m.to_archive_with(ArchiveTarget::Build(b), env()).ok()?;
            let back = Model::parse(&bytes).ok()?;
            let web = back.save_history().last()?.app == "SketchUp Web";
            (web && back.version == "{24.0.0}").then_some(bytes)
        })
        .expect("a web row of 24.0.0")
}

pub fn doc(bytes: &[u8]) -> Document {
    Document::open(bytes).expect("opens")
}

/// The root record (`0x01f4`) of `model.dat`.
pub fn root(bytes: &[u8]) -> Record {
    doc(bytes).tree().expect("model.dat")
}

pub fn kids(r: &Record) -> &[Record] {
    match &r.body {
        Body::Kids(k) => k,
        Body::Leaf(_) => &[],
    }
}

/// Every record of `tag` below `r`, in file order.
pub fn all_below(r: &Record, tag: u16) -> Vec<&Record> {
    let mut out = Vec::new();
    for k in kids(r) {
        if k.tag == tag {
            out.push(k);
        }
        out.extend(all_below(k, tag));
    }
    out
}

/// The one child of `tag`.
pub fn only<'a>(r: &'a Record, tag: u16, what: &str) -> &'a Record {
    let found: Vec<_> = kids(r).iter().filter(|k| k.tag == tag).collect();
    assert_eq!(
        found.len(),
        1,
        "{what}: records {tag:#06x} in {:#06x}",
        r.tag
    );
    found[0]
}

/// The rendering-options record of the current view.
pub fn view_rendering(root: &Record) -> &Record {
    let options = only(root, 0x01FB, "view");
    only(options, 0x733C, "view")
}

pub fn leaf(r: &Record) -> &[u8] {
    match &r.body {
        Body::Leaf(b) => b,
        Body::Kids(_) => panic!("{:#06x} is not a leaf", r.tag),
    }
}

/// The style documents as (folder, XML), in member order.
pub fn styles(bytes: &[u8]) -> Vec<(String, String)> {
    let d = doc(bytes);
    d.entry_names()
        .iter()
        .filter_map(|n| {
            let folder = n.strip_prefix("styles/")?.strip_suffix("/style.xml")?;
            let xml = String::from_utf8(d.entry(n).unwrap().to_vec()).expect("UTF-8");
            Some((folder.to_string(), xml))
        })
        .collect()
}

/// The current style's document (`<name>_1`) and the named ones.
pub fn current_and_named(bytes: &[u8]) -> (String, Vec<String>) {
    let (current, named): (Vec<_>, Vec<_>) = styles(bytes)
        .into_iter()
        .partition(|(f, _)| f.ends_with("_1"));
    assert_eq!(current.len(), 1, "one _1 document");
    assert!(!named.is_empty(), "a named document");
    (
        current.into_iter().next().unwrap().1,
        named.into_iter().map(|s| s.1).collect(),
    )
}

/// The element of style item `id`, start tag to end tag.
pub fn item(xml: &str, id: u32) -> Option<&str> {
    let at = xml.find(&format!("<sty:item id=\"{id}\">"))?;
    let close = "</sty:item>";
    let end = at + xml[at..].find(close)? + close.len();
    Some(&xml[at..end])
}

/// (variant type, text) of a scalar style item.
pub fn value(xml: &str, id: u32) -> Option<(u32, String)> {
    let i = item(xml, id)?;
    let rest = &i[i.find("variant type=\"")? + "variant type=\"".len()..];
    let kind = rest[..rest.find('"')?].parse().ok()?;
    let rest = &rest[rest.find('>')? + 1..];
    Some((kind, rest[..rest.find('<')?].to_string()))
}

/// The bytes of the top-level `meta/meta.dat` field `tag`.
pub fn meta_field(bytes: &[u8], tag: u16) -> Vec<u8> {
    fn records(mut d: &[u8]) -> Vec<(u16, &[u8])> {
        let mut out = Vec::new();
        while d.len() >= 6 {
            let tag = u16::from_le_bytes([d[0], d[1]]);
            let n = u32::from_le_bytes([d[2], d[3], d[4], d[5]]) as usize;
            out.push((tag, &d[6..6 + n]));
            d = &d[6 + n..];
        }
        out
    }
    let d = doc(bytes);
    let top = records(d.entry("meta/meta.dat").expect("meta.dat"));
    records(top[0].1)
        .into_iter()
        .find(|r| r.0 == tag)
        .unwrap_or_else(|| panic!("no meta {tag:#x}"))
        .1
        .to_vec()
}

//! Material previews of a 2026-container file, read from its bytes: record
//! `0x32c8 > 0x32ce > 0x2134` of a listed material or of a layer's color
//! material, and the member it names. Also the fixture that adds previews to
//! a file that holds none.
#![allow(dead_code)]

use std::path::PathBuf;

use skpwright::unstable::{ArchiveDocument as Document, Body, Record};

/// Text every preview of [`with_previews`] holds, in a JPEG comment.
pub const MARKER: &str = "skpwright fixture";

/// A committed file whose previews are SketchUp's own.
const PREVIEW_SOURCE: (&str, &str) = (
    "pairs/webapp/box-mat-alu.skp",
    "materials/[Aluminum]/thumbnail.jpg",
);

/// The preview of each material in list order, and of each layer's color
/// material in layer order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Previews {
    pub materials: Vec<Option<Vec<u8>>>,
    pub layers: Vec<Option<Vec<u8>>>,
}

impl Previews {
    pub fn count(&self) -> usize {
        self.materials
            .iter()
            .chain(&self.layers)
            .filter(|p| p.is_some())
            .count()
    }
}

fn kids(r: &Record) -> &[Record] {
    match &r.body {
        Body::Kids(k) => k,
        Body::Leaf(_) => &[],
    }
}

fn child(r: &Record, tag: u16) -> Option<&Record> {
    kids(r).iter().find(|k| k.tag == tag)
}

/// Every record of `tag` below `r`, in file order.
fn below<'a>(r: &'a Record, tag: u16, out: &mut Vec<&'a Record>) {
    for k in kids(r) {
        if k.tag == tag {
            out.push(k);
        }
        below(k, tag, out);
    }
}

/// The material records (`0x32c8`): the listed ones and the layers' own.
pub fn material_records(root: &Record) -> (Vec<&Record>, Vec<&Record>) {
    let mut listed = Vec::new();
    below(child(root, 0x01F7).expect("materials"), 0x32C8, &mut listed);
    let (mut holders, mut layers) = (Vec::new(), Vec::new());
    below(root, 0x3C8F, &mut holders);
    for h in holders {
        below(h, 0x32C8, &mut layers);
    }
    (listed, layers)
}

pub fn folder(record: &Record) -> String {
    child(record, 0x32CC).expect("a folder").text()
}

/// The member a preview item (`0x32ce`) names in its `0x2134`, whether the
/// record tree opens the item or hands it over as bytes.
pub fn path_of(item: &Record) -> String {
    if let Some(path) = child(item, 0x2134) {
        return path.text();
    }
    let Body::Leaf(b) = &item.body else {
        panic!("a preview item without a path");
    };
    assert!(
        b.len() >= 6 && b[..2] == [0x34, 0x21],
        "not a path: {b:02x?}"
    );
    let n = u32::from_le_bytes(b[2..6].try_into().unwrap()) as usize;
    assert_eq!(b.len(), 6 + n, "one path");
    String::from_utf8(b[6..].to_vec()).expect("UTF-8")
}

/// The previews of a file. A record that names a path other than its own
/// folder's, or a member the file lacks, is a failure.
pub fn previews(bytes: &[u8]) -> Previews {
    let mut doc = Document::open(bytes).expect("opens");
    let root = doc.tree().expect("model.dat");
    let (listed, layers) = material_records(&root);
    let read = |records: Vec<&Record>| {
        records
            .into_iter()
            .map(|r| {
                let item = child(r, 0x32CE)?;
                let path = path_of(item);
                assert_eq!(path, format!("materials/{}/thumbnail.jpg", folder(r)));
                Some(
                    doc.entry(&path)
                        .unwrap_or_else(|| panic!("no member {path}"))
                        .to_vec(),
                )
            })
            .collect()
    };
    Previews {
        materials: read(listed),
        layers: read(layers),
    }
}

/// The members `materials/<folder>/thumbnail.jpg`.
pub fn preview_members(bytes: &[u8]) -> Vec<String> {
    Document::open(bytes)
        .expect("opens")
        .entry_names()
        .iter()
        .filter(|n| n.starts_with("materials/") && n.ends_with("/thumbnail.jpg"))
        .map(|n| n.to_string())
        .collect()
}

pub fn corpus_file(rel: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// A JPEG of SketchUp's with a comment that names `n`, so that every
/// material's preview differs and each is still an image.
fn preview_jpeg(n: usize) -> Vec<u8> {
    let (file, member) = PREVIEW_SOURCE;
    let doc = Document::open(&corpus_file(file)).expect("opens");
    let jpeg = doc.entry(member).expect("a preview").to_vec();
    assert_eq!(jpeg[..2], [0xFF, 0xD8]);
    let text = format!("{MARKER} {n}");
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xFE];
    out.extend((text.len() as u16 + 2).to_be_bytes());
    out.extend(text.as_bytes());
    out.extend(&jpeg[2..]);
    out
}

/// `file` with a preview, record and member, on every listed material and
/// every layer's color material. The file must hold none.
pub fn with_previews(file: &[u8]) -> Vec<u8> {
    let mut doc = Document::open(file).expect("opens");
    assert!(preview_members(file).is_empty(), "already has previews");
    let mut root = doc.tree().expect("model.dat");
    let mut folders = Vec::new();
    fn add(r: &mut Record, under: u16, folders: &mut Vec<String>) {
        let tag = r.tag;
        if tag == 0x32C8 && matches!(under, 0x30D5 | 0x3C8F) {
            let name = folder(r);
            let path = format!("materials/{name}/thumbnail.jpg");
            r.children_mut()
                .expect("a container")
                .push(Record::kids(0x32CE, vec![Record::string(0x2134, &path)]));
            folders.push(path);
            return;
        }
        if let Some(children) = r.children_mut() {
            for k in children {
                add(k, tag, folders);
            }
        }
    }
    add(&mut root, 0, &mut folders);
    let (listed, layers) = material_records(&root);
    assert_eq!(folders.len(), listed.len() + layers.len(), "every material");
    doc.set_tree(&root);
    for (n, path) in folders.iter().enumerate() {
        doc.set_entry(path, preview_jpeg(n));
    }
    doc.write().expect("writes")
}

//! The conformance check of design decision 20: a 2026-container file held
//! to a row of the build table (`build_table.rs`).
//!
//! [`violations`] checks bytes against a row and returns one line per
//! failure, so that a mutation run can tell which rule broke.
//! [`assert_written`] adds the content equivalence of a file written from a
//! model. Both use only the reader, never the writer's table.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument as Document, Body, Record};
use skpwright::Owner;

pub use crate::build_table::{Row, Rules, CONTENT_NAMES, PAIRS, ROWS};
use crate::common;

/// The numbers of save-history entries as measured (`history/mod.rs`).
#[path = "../history/mod.rs"]
pub mod evidence;

/// The row of the table with this label, revision and line.
pub fn row(label: &str, revision: u16, web: bool) -> Option<&'static Row> {
    let label = label.trim_start_matches('{').trim_end_matches('}');
    ROWS.iter()
        .find(|r| r.label == label && r.revision == revision && r.web == web)
}

/// The line of a model read from the 2026 container: `true` for a web save,
/// by the last entry of its history.
pub fn is_web(m: &Model) -> bool {
    m.save_history()
        .last()
        .is_some_and(|e| e.app == "SketchUp Web")
}

/// The row a model was read from.
pub fn row_of(m: &Model) -> Option<&'static Row> {
    row(&m.version, m.revision()?, is_web(m))
}

/// Whether two rows have identical rule values (decisions 14 and 21): the
/// scalar rules and the required members.
pub fn identical(a: &Row, b: &Row) -> bool {
    a.rules == b.rules
        && a.material_required == b.material_required
        && a.style_required == b.style_required
        && a.items_required == b.items_required
}

/// What a file is checked as: a save of SketchUp's, or a file this crate
/// wrote from `input` (which holds the writer to decision 19 as well).
/// `Rebuilt` is `Written` with the file `input` was read from, which tells a
/// history entry without a number from one holding 0.
#[derive(Clone, Copy)]
pub enum Mode<'a> {
    Original,
    Written { input: &'a Model },
    Rebuilt { input: &'a Model, source: &'a [u8] },
}

/// The rules of the table, each with the (parent, tag) pairs that carry it.
const RECORDS: &[(&str, &[(u16, u16)])] = &[
    ("paint-flag", &[(0x733C, 0x7382)]),
    ("child-marker", &[(0x1388, 0x139E)]),
    (
        "zero-63",
        &[
            (0x01F4, 0x0063),
            (0x01F9, 0x0063),
            (0x1770, 0x0063),
            (0x1771, 0x0063),
        ],
    ),
    ("box-flag", &[(0x34BC, 0x34CE)]),
    (
        "ambient-occlusion",
        &[(0x733C, 0x7383), (0x733C, 0x7385), (0x733C, 0x7386)],
    ),
    ("container-flag", &[(0x1388, 0x139F)]),
    ("section-210", &[(0x01F4, 0x0210)]),
    (
        "section-213-0214",
        &[
            (0x01F4, 0x0214),
            (0x733C, 0x7389),
            (0x733C, 0x738A),
            (0x733C, 0x738B),
        ],
    ),
    ("section-213-0213", &[(0x01F4, 0x0213)]),
    ("page-715b", &[(0x7148, 0x715B)]),
    ("page-715c", &[(0x7148, 0x715C)]),
    // Follows content: a material may have a preview, none has to.
    ("material-thumbnail", &[(0x32C8, 0x32CE)]),
    (
        "records-27",
        &[
            (0x01F4, 0x0211),
            (0x01F4, 0x0215),
            (0x0215, 0x7D82),
            (0x01F4, 0x0218),
            (0x733C, 0x7388),
            (0x733C, 0x738C),
        ],
    ),
];

/// The payload a gated record holds in every confirmed save: its length,
/// and the largest value any of its bytes takes.
const PAYLOADS: &[((u16, u16), usize, u8)] = &[
    ((0x733C, 0x7382), 1, 1),
    ((0x733C, 0x7383), 1, 0xFF),
    ((0x733C, 0x7385), 4, 0xFF),
    ((0x733C, 0x7386), 4, 0xFF),
    ((0x733C, 0x738C), 1, 1),
    ((0x34BC, 0x34CE), 1, 1),
    ((0x1388, 0x139E), 0, 0xFF),
    ((0x1388, 0x139F), 1, 0xFF),
    ((0x01F4, 0x0063), 4, 0),
    ((0x01F9, 0x0063), 4, 0),
    ((0x1770, 0x0063), 4, 0),
    ((0x1771, 0x0063), 4, 0),
];

/// The bit of a page's saved properties (`0x7149`) under which it holds
/// `0x715b` (spec §16.16: the environment).
const PAGE_ENVIRONMENT: u64 = 0x200;

/// Records first seen in 2027 saves: no row before it holds them.
const ONLY_27: &[(u16, u16)] = &[
    (0x01F4, 0x0211),
    (0x01F4, 0x0215),
    (0x01F4, 0x0218),
    (0x1388, 0x13A4),
    (0x733C, 0x7388),
];

fn rule_on(r: &Rules, name: &str) -> bool {
    match name {
        "paint-flag" => r.paint_flag,
        "child-marker" => r.child_marker,
        "zero-63" => r.zero_63,
        "box-flag" => r.box_flag,
        "ambient-occlusion" => r.ambient_occlusion,
        "container-flag" => r.container_flag,
        "section-210" => r.section_210,
        "section-213-0214" => r.section_213_0214,
        "section-213-0213" => r.section_213_0213,
        "page-715b" => r.page_715b,
        "page-715c" => r.page_715c,
        "material-thumbnail" => r.material_thumbnail,
        "records-27" => r.records_27,
        _ => unreachable!("{name}"),
    }
}

/// The records of `model.dat`: every (parent, tag) pair, and the tags of
/// the children of every record that has any, by the record's tag.
struct Tree {
    pairs: BTreeSet<(u16, u16)>,
    instances: BTreeMap<u16, Vec<BTreeSet<u16>>>,
    /// For each layer's color material, whether it holds a preview.
    layer_materials: Vec<bool>,
    /// For each page (`0x7148`), its saved properties and child tags.
    pages: Vec<(u64, BTreeSet<u16>)>,
    /// Gated records whose payload no save holds.
    payloads: BTreeSet<String>,
}

impl Tree {
    fn of(doc: &Document) -> Result<Tree, String> {
        let root = doc
            .clone()
            .tree()
            .map_err(|e| format!("model.dat does not parse: {e}"))?;
        let mut t = Tree {
            pairs: BTreeSet::new(),
            instances: BTreeMap::new(),
            layer_materials: Vec::new(),
            pages: Vec::new(),
            payloads: BTreeSet::new(),
        };
        t.walk(&root, 0);
        Ok(t)
    }

    fn walk(&mut self, r: &Record, parent: u16) {
        self.pairs.insert((parent, r.tag));
        if let Some(&(_, len, max)) = PAYLOADS.iter().find(|p| p.0 == (parent, r.tag)) {
            let ok = matches!(&r.body, Body::Leaf(b)
                if b.len() == len && b.iter().all(|&x| x <= max));
            if !ok {
                self.payloads
                    .insert(format!("{parent:04x}/{:04x}: payload no save holds", r.tag));
            }
        }
        if let Body::Kids(kids) = &r.body {
            if (parent, r.tag) == (0x3C8F, 0x32C8) {
                self.layer_materials
                    .push(kids.iter().any(|k| k.tag == 0x32CE));
            }
            if r.tag == 0x7148 {
                let saved = kids
                    .iter()
                    .find_map(|k| match &k.body {
                        Body::Leaf(b) if k.tag == 0x7149 => {
                            Some(b.iter().rev().fold(0, |v, &x| v << 8 | u64::from(x)))
                        }
                        _ => None,
                    })
                    .unwrap_or(0);
                self.pages
                    .push((saved, kids.iter().map(|k| k.tag).collect()));
            }
            self.instances
                .entry(r.tag)
                .or_default()
                .push(kids.iter().map(|k| k.tag).collect());
            for k in kids {
                self.walk(k, r.tag);
            }
        }
    }
}

/// A record of `meta/meta.dat`: `u16 tag | u32 length | payload`.
struct Meta<'a> {
    tag: u16,
    data: &'a [u8],
}

fn meta_records(mut d: &[u8]) -> Result<Vec<Meta<'_>>, String> {
    let mut out = Vec::new();
    while !d.is_empty() {
        let head: &[u8] = d.get(..6).ok_or("meta.dat: truncated record")?;
        let tag = u16::from_le_bytes([head[0], head[1]]);
        let n = u32::from_le_bytes([head[2], head[3], head[4], head[5]]) as usize;
        let data = d.get(6..6 + n).ok_or("meta.dat: overclaiming record")?;
        out.push(Meta { tag, data });
        d = &d[6 + n..];
    }
    Ok(out)
}

/// One history entry of a file: its field tags, application and `0xcd`.
pub struct Entry {
    pub shape: Vec<u16>,
    pub app: String,
    pub build: Option<u64>,
}

/// The top-level records of `meta/meta.dat`, and the save history.
pub struct MetaDat {
    pub order: Vec<u16>,
    pub fields: BTreeMap<u16, Vec<u8>>,
    pub history: Vec<Entry>,
}

pub fn meta_dat(doc: &Document) -> Result<MetaDat, String> {
    let bytes = doc.entry("meta/meta.dat").ok_or("no meta/meta.dat")?;
    let top = meta_records(bytes)?;
    let [top] = &top[..] else {
        return Err("meta.dat: not one top record".into());
    };
    if top.tag != 0x64 {
        return Err("meta.dat: the top record is not 0x64".into());
    }
    let mut out = MetaDat {
        order: Vec::new(),
        fields: BTreeMap::new(),
        history: Vec::new(),
    };
    for r in meta_records(top.data)? {
        out.order.push(r.tag);
        out.fields.insert(r.tag, r.data.to_vec());
    }
    let child = |d: &[u8], tag: u16| -> Result<Vec<u8>, String> {
        Ok(meta_records(d)?
            .iter()
            .find(|r| r.tag == tag)
            .map(|r| r.data.to_vec())
            .unwrap_or_default())
    };
    let list = child(
        &child(
            out.fields.get(&0x78).map_or(&[][..], |v| v.as_slice()),
            0xC8,
        )?,
        0xC9,
    )?;
    for e in meta_records(&list)? {
        if e.tag != 0xCA {
            continue;
        }
        let fields = meta_records(e.data)?;
        let get = |t: u16| fields.iter().find(|f| f.tag == t).map(|f| f.data);
        out.history.push(Entry {
            shape: fields.iter().map(|f| f.tag).collect(),
            app: String::from_utf8_lossy(get(0xCB).unwrap_or_default()).into_owned(),
            build: get(0xCD).map(|b| {
                let mut x = [0u8; 8];
                x[..b.len().min(8)].copy_from_slice(&b[..b.len().min(8)]);
                u64::from_le_bytes(x)
            }),
        });
    }
    Ok(out)
}

/// Whether `written` is the number `row` writes for the carried entry
/// `entry`. `source` is the number its file holds, where that is known:
/// otherwise a `build` of 0 stands for a number of 0 and for none. A file
/// written at its `own` desktop row keeps the number it holds: a row does not
/// say on which platform its label was saved.
fn carried_number(
    row: &Row,
    own: bool,
    entry: &skpwright::SaveEntry,
    source: Option<Option<u64>>,
    written: u64,
) -> bool {
    let sources = match source {
        Some(number) => vec![number],
        None if entry.build == 0 => vec![None, Some(0)],
        None => vec![Some(entry.build)],
    };
    sources.into_iter().any(|number| {
        let want = if let (true, Some(held)) = (own, number) {
            held
        } else if row.web {
            evidence::web(&entry.app, number)
        } else {
            evidence::desktop(&entry.app, number, version(row.label)[0])
        };
        written == want
    })
}

/// Whether `row` is the desktop build `m` was read from.
fn own_desktop_row(m: &Model, row: &Row) -> bool {
    !row.web && row_of(m).is_some_and(|r| (r.label, r.revision) == (row.label, row.revision))
}

/// The spelling of meta `0x6d` for a model's length unit.
pub fn unit_name(length_unit: u32) -> &'static str {
    ["Inches", "Feet", "Millimeter", "Centimeter", "Meter"]
        .get(length_unit as usize)
        .copied()
        .unwrap_or("(no unit a save holds)")
}

/// Whether the model's properties dictionary holds `IsLive`; `None` when
/// the model has no such dictionary.
pub fn is_live(m: &Model) -> Option<bool> {
    m.dictionaries
        .iter()
        .filter(|a| a.owner == Owner::Model)
        .flat_map(|a| &a.dictionaries)
        .find(|d| d.name == "ModelProperties")
        .map(|d| d.entries.iter().any(|(k, _)| k == "IsLive"))
}

/// The element and `element@attribute` names of an XML document, prefixes
/// resolved to the last segment of their namespace, and the ids of its
/// `style:item` elements.
pub fn xml_members(xml: &str, names: &mut BTreeSet<String>, items: &mut BTreeSet<u32>) {
    // The namespaces in scope, innermost last: prefix to the last segment of
    // its URI.
    let mut scopes: Vec<BTreeMap<String, String>> = vec![BTreeMap::new()];
    let mut rest = xml;
    while let Some(i) = rest.find('<') {
        rest = &rest[i + 1..];
        if let Some(c) = rest.strip_prefix("!--") {
            rest = c.find("-->").map_or("", |e| &c[e + 3..]);
            continue;
        }
        // The text of a CDATA section is not markup, whatever it holds.
        if let Some(c) = rest.strip_prefix("![CDATA[") {
            rest = c.find("]]>").map_or("", |e| &c[e + 3..]);
            continue;
        }
        let mut quote = None;
        let end = rest
            .char_indices()
            .find(|&(_, c)| match quote {
                Some(q) => {
                    if c == q {
                        quote = None;
                    }
                    false
                }
                None if c == '"' || c == '\'' => {
                    quote = Some(c);
                    false
                }
                None => c == '>',
            })
            .map_or(rest.len(), |(i, _)| i);
        let tag = &rest[..end];
        rest = &rest[end..];
        if tag.starts_with(['?', '!']) {
            continue;
        }
        if tag.starts_with('/') {
            scopes.pop();
            continue;
        }
        let closed = tag.ends_with('/');
        let tag = tag.trim_end_matches('/');
        let name_end = tag.find(char::is_whitespace).unwrap_or(tag.len());
        let mut attrs = Vec::new();
        let mut scope = scopes.last().cloned().unwrap_or_default();
        let mut a = tag[name_end..].trim_start();
        while let Some(eq) = a.find('=') {
            let key = a[..eq].trim().to_string();
            let v = a[eq + 1..].trim_start();
            let Some(q) = v.chars().next() else { break };
            let Some(close) = v[1..].find(q) else { break };
            let value = v[1..1 + close].to_string();
            a = v[close + 2..].trim_start();
            if key == "xmlns" || key.starts_with("xmlns:") {
                let prefix = key.strip_prefix("xmlns:").unwrap_or("").to_string();
                let last = value
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or("")
                    .to_string();
                scope.insert(prefix, last);
            } else {
                attrs.push((key, value));
            }
        }
        let e = resolve(&scope, &tag[..name_end], true);
        for (k, v) in &attrs {
            names.insert(format!("{e}@{}", resolve(&scope, k, false)));
            if e.ends_with(":item") && k == "id" {
                items.extend(v.parse::<u32>().ok());
            }
        }
        names.insert(e);
        if !closed {
            scopes.push(scope);
        }
    }
}

/// `prefix:name` with the prefix replaced by its namespace; an element
/// without a prefix takes the default one.
fn resolve(scope: &BTreeMap<String, String>, name: &str, element: bool) -> String {
    match name.split_once(':') {
        Some((p, n)) => format!("{}:{n}", scope.get(p).map_or(p, |s| s.as_str())),
        None => match scope.get("") {
            Some(d) if element => format!("{d}:{name}"),
            _ => name.to_string(),
        },
    }
}

fn version(label: &str) -> Vec<u32> {
    label.split('.').map(|x| x.parse().unwrap_or(0)).collect()
}

/// The place of an archive member in the order real saves write them.
fn member_rank(name: &str) -> Option<u8> {
    let exact = [
        "meta/model_thumbnail.png",
        "meta/preview_thumbnail.png",
        "meta/meta.dat",
    ];
    if let Some(i) = exact.iter().position(|e| *e == name) {
        return Some(i as u8);
    }
    if name == "model.dat" {
        return Some(12);
    }
    let dirs = [
        "hatchpatterns/",
        "materials/",
        "matched_photos/",
        "watermarks/",
        "thumbnails/",
        "styles/",
        "scene_thumbnails/",
        "environments/",
        "classifications/",
    ];
    dirs.iter()
        .position(|d| name.starts_with(d))
        .map(|i| 3 + i as u8)
}

/// Folder pairs no confirmed save holds together: either order is allowed.
/// Nothing orders `environments/` against `scene_thumbnails/`.
/// `matched_photos/` and `hatchpatterns/` are ordered through `materials/`,
/// which saves hold after the one and before the other, so the reverse of
/// that order passes only in a file without materials.
const UNORDERED: &[(&str, &str)] = &[
    ("environments/", "scene_thumbnails/"),
    ("matched_photos/", "hatchpatterns/"),
];

/// Whether `a` may stand before `b`.
fn may_precede(a: &str, b: &str) -> bool {
    let unordered = UNORDERED.iter().any(|&(x, y)| {
        (a.starts_with(x) && b.starts_with(y)) || (a.starts_with(y) && b.starts_with(x))
    });
    unordered || member_rank(a) <= member_rank(b)
}

/// The image members the material documents name. A texture's own file may
/// be called `thumbnail.jpg`, which makes it an image and no preview.
fn texture_members(doc: &Document) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for name in doc.entry_names() {
        let Some(folder) = name.strip_suffix("/material.xml") else {
            continue;
        };
        let xml = String::from_utf8_lossy(doc.entry(name).unwrap_or_default()).into_owned();
        // Each image element's path, relative to the folder or rooted.
        for image in xml.split("<mat:image ").skip(1) {
            let element = image.split('>').next().unwrap_or_default();
            let Some(path) = element
                .split(" path=\"")
                .nth(1)
                .or_else(|| element.strip_prefix("path=\""))
                .and_then(|p| p.split('"').next())
            else {
                continue;
            };
            out.insert(match path.strip_prefix("./") {
                Some(file) => format!("{folder}/{file}"),
                None => path.to_string(),
            });
        }
    }
    out
}

/// A material record's preview (`0x32ce > 0x2134`) names
/// `thumbnail.jpg` of the record's own folder, and the two come together.
/// Neither is written where the row has no previews.
fn thumbnail_violations(doc: &Document, on: bool, out: &mut Vec<String>) -> Result<(), String> {
    fn walk(r: &Record, out: &mut Vec<(String, String)>) {
        let Body::Kids(kids) = &r.body else {
            return;
        };
        if r.tag == 0x32C8 {
            let child = |of: &Record, tag| match &of.body {
                Body::Kids(k) => k.iter().find(|k| k.tag == tag).cloned(),
                Body::Leaf(_) => None,
            };
            if let Some(item) = child(r, 0x32CE) {
                // The item's `0x2134`, whether the tree opens the item or
                // hands it over as bytes. Empty when it holds no such path.
                let path = match (&item.body, child(&item, 0x2134)) {
                    (_, Some(path)) => path.text(),
                    (Body::Leaf(b), None) if b.starts_with(&[0x34, 0x21]) && b.len() >= 6 => {
                        String::from_utf8_lossy(&b[6..]).into_owned()
                    }
                    _ => String::new(),
                };
                let folder = child(r, 0x32CC).map(|f| f.text()).unwrap_or_default();
                out.push((folder, path));
            }
        }
        for k in kids {
            walk(k, out);
        }
    }
    let root = doc
        .clone()
        .tree()
        .map_err(|e| format!("model.dat does not parse: {e}"))?;
    let mut records = Vec::new();
    walk(&root, &mut records);
    let images = texture_members(doc);
    let mut members: BTreeSet<String> = doc
        .entry_names()
        .iter()
        .filter(|n| n.starts_with("materials/") && n.ends_with("/thumbnail.jpg"))
        .map(|n| n.to_string())
        .filter(|n| !images.contains(n))
        .collect();
    if !on && !members.is_empty() {
        out.push(format!("material-thumbnail: members {members:?}"));
    }
    for (folder, path) in records {
        if path != format!("materials/{folder}/thumbnail.jpg") || !members.remove(&path) {
            out.push(format!("preview of {folder} names {path}"));
        }
    }
    if on && !members.is_empty() {
        out.push(format!("previews no record names: {members:?}"));
    }
    Ok(())
}

/// The members of each `materials/<folder>/` and `environments/<name>/`
/// stand together: the images, then the XML, then `thumbnail.jpg`.
fn folder_violations(names: &[&str], images: &BTreeSet<String>, out: &mut Vec<String>) {
    for (dir, xml) in [
        ("materials/", "material.xml"),
        ("environments/", "environment.xml"),
    ] {
        let mut folders: Vec<(&str, Vec<(usize, &str)>)> = Vec::new();
        for (i, name) in names.iter().enumerate() {
            let Some((folder, file)) = name.strip_prefix(dir).and_then(|n| n.split_once('/'))
            else {
                continue;
            };
            match folders.iter_mut().find(|f| f.0 == folder) {
                Some(f) => f.1.push((i, file)),
                None => folders.push((folder, vec![(i, file)])),
            }
        }
        for (folder, files) in folders {
            let together = files.windows(2).all(|w| w[1].0 == w[0].0 + 1);
            let at = files.iter().position(|f| f.1 == xml);
            // Only the thumbnail follows the XML, and it comes last.
            let after = at.map_or(&[][..], |i| &files[i + 1..]);
            // A texture of that name stands among the images.
            let thumbnail = files.iter().position(|f| {
                f.1 == "thumbnail.jpg" && !images.contains(&format!("{dir}{folder}/thumbnail.jpg"))
            });
            let tail = matches!(after, [] | [(_, "thumbnail.jpg")])
                && thumbnail.is_none_or(|i| i + 1 == files.len());
            if !together || !tail {
                let order: Vec<&str> = files.iter().map(|f| f.1).collect();
                out.push(format!("member order in {dir}{folder}: {order:?}"));
            }
        }
    }
}

/// The watermark list of every style document: `count` is the number of
/// its entries, and a list without a watermark is empty, without the
/// `<MODEL SPACE>` separator. A document without the item is allowed.
fn watermark_list_violations(doc: &Document, out: &mut Vec<String>) {
    for e in doc.entry_names() {
        if !(e.starts_with("styles/") && e.ends_with("/style.xml")) {
            continue;
        }
        let xml = String::from_utf8_lossy(doc.entry(e).unwrap_or_default());
        let Some(start) = xml.find(":wmlist count=\"") else {
            continue;
        };
        let rest = &xml[start + ":wmlist count=\"".len()..];
        let count: usize = rest
            .split('"')
            .next()
            .and_then(|c| c.parse().ok())
            .unwrap_or(usize::MAX);
        let entries = xml.matches(":screenimage name=\"").count();
        let separator = xml
            .matches(":screenimage name=\"&lt;MODEL SPACE&gt;\"")
            .count();
        if count != entries {
            out.push(format!(
                "{e}: watermark list counts {count}, holds {entries}"
            ));
        }
        if entries == separator && (count != 0 || xml.contains(":screenimages")) {
            out.push(format!("{e}: a list without watermarks is not empty"));
        }
    }
}

/// The XML rules over the `file` of every entry under `dir`.
#[allow(clippy::too_many_arguments)]
fn xml_violations(
    doc: &Document,
    dir: &str,
    file: &str,
    row: &Row,
    required: &[&str],
    allowed: &[&str],
    items: Option<(&[u32], &[u32])>,
    out: &mut Vec<String>,
) {
    let (mut names, mut ids) = (BTreeSet::new(), BTreeSet::new());
    let mut n = 0;
    for e in doc.entry_names() {
        if e.starts_with(dir) && e.ends_with(&format!("/{file}")) {
            let xml = String::from_utf8_lossy(doc.entry(e).unwrap_or_default());
            xml_members(&xml, &mut names, &mut ids);
            n += 1;
        }
    }
    if n == 0 {
        return;
    }
    for r in required {
        if !names.contains(*r) {
            out.push(format!("{file}: required member {r} is missing"));
        }
    }
    for x in &names {
        let content = CONTENT_NAMES
            .iter()
            .any(|(name, first)| name == x && version(first) <= version(row.label));
        if !allowed.contains(&x.as_str()) && !content {
            out.push(format!("{file}: member {x} is outside the row's set"));
        }
    }
    if let Some((required, allowed)) = items {
        for r in required {
            if !ids.contains(r) {
                out.push(format!("{file}: required item {r} is missing"));
            }
        }
        for x in &ids {
            if !allowed.contains(x) {
                out.push(format!("{file}: item {x} is outside the row's set"));
            }
        }
    }
}

/// Every way `bytes` fails `row`; empty for a conforming file.
pub fn violations(bytes: &[u8], row: &Row, mode: Mode<'_>) -> Vec<String> {
    match try_violations(bytes, row, mode) {
        Ok(v) => v,
        Err(e) => vec![e],
    }
}

fn try_violations(bytes: &[u8], row: &Row, mode: Mode<'_>) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let input = match mode {
        Mode::Original => None,
        Mode::Written { input } | Mode::Rebuilt { input, .. } => Some(input),
    };
    let written = input.is_some();
    // The numbers of the source's history, where its bytes are given.
    let numbers: Vec<Option<u64>> = match mode {
        Mode::Rebuilt { source, .. } => {
            let doc = Document::open(source).map_err(|e| format!("source: {e}"))?;
            meta_dat(&doc)?.history.iter().map(|e| e.build).collect()
        }
        _ => Vec::new(),
    };
    let doc = Document::open(bytes).map_err(|e| format!("does not open: {e}"))?;
    if let Err(e) = doc.verify(bytes) {
        out.push(format!("verify: {e}"));
    }
    let model = Model::parse(bytes).map_err(|e| format!("does not parse: {e}"))?;
    let meta = meta_dat(&doc)?;

    // The bytes before the archive.
    let start = bytes
        .windows(4)
        .position(|w| w == b"PK\x03\x04")
        .ok_or("no archive")?;
    let mut header = Vec::new();
    for s in ["SketchUp Model", &format!("{{{}}}", row.label)] {
        header.extend([0xFF, 0xFE, 0xFF, s.len() as u8]);
        header.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
    }
    header.extend([
        0x56,
        0x46,
        0x46,
        0x08,
        0x00,
        0x01,
        0x00,
        row.revision as u8,
        0,
    ]);
    if start != header.len() + 4 || bytes[..header.len()] != header[..] {
        out.push("header bytes are not the row's".into());
    }

    // meta.dat: tag order and values.
    let mut order = vec![
        0x75, 0x76, 0x77, 0x73, 0x74, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x6B, 0x6C, 0x6E, 0x71,
    ];
    if row.rules.meta_79 {
        order.push(0x79);
    }
    order.extend([0x72, 0x6D, 0x70, 0x6F, 0x78]);
    if meta.order != order {
        out.push(format!("meta tag order {:x?}", meta.order));
    }
    let field = |t: u16| meta.fields.get(&t).cloned().unwrap_or_default();
    let own_77 = match mode {
        Mode::Rebuilt { input, source } if row_of(input).is_some_and(|r| std::ptr::eq(r, row)) => {
            let doc = Document::open(source).map_err(|e| format!("source: {e}"))?;
            meta_dat(&doc)?.fields.get(&0x77).cloned()
        }
        _ => None,
    };
    let mut want = vec![
        (0x73, 1u16.to_le_bytes().to_vec()),
        (0x74, row.revision.to_le_bytes().to_vec()),
        (0x75, row.label.as_bytes().to_vec()),
        (0x69, vec![1]),
        (0x71, vec![0]),
        (0x72, vec![0]),
    ];
    if row.rules.meta_79 {
        want.push((0x79, vec![0]));
    }
    for (t, v) in want {
        if field(t) != v {
            out.push(format!("meta {t:#x} is {:x?}, not {v:x?}", field(t)));
        }
    }
    for (t, seen) in [(0x76, row.m76), (0x77, row.m77)] {
        // A rebuild at the source's own row keeps the source's `0x77`.
        let kept = t == 0x77 && own_77.as_ref() == Some(&field(t));
        if !kept && !seen.iter().any(|v| field(t) == v.to_le_bytes()) {
            out.push(format!(
                "meta {t:#x} is {:x?}, not one of {seen:?}",
                field(t)
            ));
        }
    }
    if !matches!(field(0x70)[..], [x] if row.m70.contains(&x)) {
        out.push(format!("meta 0x70 is {:x?}", field(0x70)));
    }
    let unit = model.units.length_unit;
    let name = String::from_utf8_lossy(&field(0x6D)).into_owned();
    if name != unit_name(unit) {
        out.push(format!("meta 0x6d is {name:?}, unit {unit}"));
    }
    if written && version(row.label)[0] <= 25 && !field(0x6F).is_empty() {
        out.push("meta 0x6f is not empty".into());
    }

    // History.
    let shape: &[u16] = if row.rules.history_build {
        &[0xCB, 0xCC, 0xCD]
    } else {
        &[0xCB, 0xCC]
    };
    for (i, e) in meta.history.iter().enumerate() {
        if e.shape != shape {
            out.push(format!("history entry {i} has fields {:x?}", e.shape));
        }
    }
    match meta.history.last() {
        None => out.push("no history entry".into()),
        Some(last) => {
            let app_ok = if written || row.web {
                last.app == row.app
            } else {
                last.app.starts_with("SketchUp Client (")
                    && last.app.ends_with(&format!(") {}", row.label))
            };
            if !app_ok {
                out.push(format!("last history entry is by {:?}", last.app));
            }
            if row.rules.history_build {
                // A save of the same application updates its entry, so
                // the number is the carried one's.
                let carried = input.is_some_and(|m| {
                    let before = m.save_history();
                    before.last().is_some_and(|e| {
                        let source = numbers.get(before.len() - 1).copied();
                        e.app == last.app
                            && last.build.is_some_and(|b| {
                                carried_number(row, own_desktop_row(m, row), e, source, b)
                            })
                    })
                });
                if !carried && !last.build.is_some_and(|b| row.new_cd.contains(&b)) {
                    out.push(format!("appended 0xcd is {:x?}", last.build));
                }
            }
        }
    }
    if let Some(input) = input {
        let before = input.save_history();
        let after = model.save_history();
        // A model with no history (a stream-container file) is written as
        // converted and saved once: one appended entry, after the `Pre SU
        // 2021` one such a conversion carries.
        if before.is_empty() {
            let carried = &after[..after.len().saturating_sub(1)];
            if after.is_empty()
                || carried.len() > 1
                || carried.iter().any(|e| e.app != "Pre SU 2021")
            {
                out.push(format!(
                    "history has {} entries after the first save",
                    after.len()
                ));
            }
        }
        if let Some(last) = before.last() {
            let same_app = last.app == row.app;
            let own = own_desktop_row(input, row);
            if after.len() != before.len() + usize::from(!same_app) {
                out.push(format!(
                    "history has {} entries after a save of {}",
                    after.len(),
                    before.len()
                ));
            }
            for (i, (a, b)) in before.iter().zip(after).enumerate() {
                let updated = same_app && i + 1 == before.len();
                if a.app != b.app
                    || (!updated && a.time != b.time)
                    || (row.rules.history_build
                        && !carried_number(row, own, a, numbers.get(i).copied(), b.build))
                {
                    out.push(format!("history entry {i} is not carried: {b:?}"));
                }
            }
        }
    }

    // model.dat records.
    let tree = Tree::of(&doc)?;
    for p in &tree.pairs {
        if !PAIRS.contains(p) {
            out.push(format!("record {:04x}/{:04x} is in no save", p.0, p.1));
        }
    }
    out.extend(tree.payloads.iter().cloned());
    if row.rules.page_715b
        && tree
            .pages
            .iter()
            .any(|(saved, kids)| saved & PAGE_ENVIRONMENT != 0 && !kids.contains(&0x715B))
    {
        out.push("page-715b: a page that saves the environment without 715b".into());
    }
    for (name, pairs) in RECORDS {
        let on = rule_on(&row.rules, name);
        // `0x715b` follows the page's saved properties, checked above, and
        // a preview follows the material.
        let every = on && !matches!(*name, "page-715b" | "material-thumbnail");
        for &(parent, tag) in *pairs {
            let lacking = tree
                .instances
                .get(&parent)
                .is_some_and(|v| v.iter().any(|kids| !kids.contains(&tag)));
            if every && lacking {
                out.push(format!("{name}: {parent:04x} without {tag:04x}"));
            }
            if !on && tree.pairs.contains(&(parent, tag)) {
                out.push(format!("{name}: {parent:04x}/{tag:04x} is present"));
            }
        }
    }
    if version(row.label)[0] < 27 {
        for p in ONLY_27 {
            if tree.pairs.contains(p) {
                out.push(format!("2027 record {:04x}/{:04x}", p.0, p.1));
            }
        }
    }
    thumbnail_violations(&doc, row.rules.material_thumbnail, &mut out)?;
    if !row.rules.layer_preview && tree.layer_materials.contains(&true) {
        out.push("layer-preview: a layer's colour material holds 32ce".into());
    }

    // IsLive.
    match (row.rules.is_live, is_live(&model)) {
        (true, Some(false)) => out.push("is-live: ModelProperties lacks IsLive".into()),
        (true, None) if written => out.push("is-live: no ModelProperties".into()),
        (false, Some(true)) => out.push("is-live: IsLive is present".into()),
        _ => {}
    }

    // XML. A file with materials holds their XML, and every file a style's.
    let holds = |dir: &str, file: &str| {
        doc.entry_names()
            .iter()
            .any(|n| n.starts_with(dir) && n.ends_with(file))
    };
    if !model.materials.is_empty() && !holds("materials/", "/material.xml") {
        out.push("materials without a material.xml".into());
    }
    if !holds("styles/", "/style.xml") {
        out.push("no style.xml".into());
    }
    xml_violations(
        &doc,
        "materials/",
        "material.xml",
        row,
        row.material_required,
        row.material_names,
        None,
        &mut out,
    );
    xml_violations(
        &doc,
        "styles/",
        "style.xml",
        row,
        row.style_required,
        row.style_names,
        Some((row.items_required, row.items)),
        &mut out,
    );

    watermark_list_violations(&doc, &mut out);

    // Members.
    let names = doc.entry_names();
    let known = names.iter().all(|n| member_rank(n).is_some());
    let ordered = names
        .iter()
        .enumerate()
        .all(|(i, a)| names[i + 1..].iter().all(|b| may_precede(a, b)));
    if !known || !ordered {
        out.push(format!("member order {names:?}"));
    }
    folder_violations(&names, &texture_members(&doc), &mut out);
    if written && !names.starts_with(&["meta/model_thumbnail.png", "meta/preview_thumbnail.png"]) {
        out.push("a written file does not start with two thumbnails".into());
    }
    Ok(out)
}

/// Each rule's value as a file shows it, `None` where it holds nothing that
/// could carry the record. A rebuild holds whatever its original holds, so
/// every value of the original must be shown again.
pub fn rule_values(bytes: &[u8]) -> BTreeMap<String, Option<bool>> {
    let doc = Document::open(bytes).expect("opens");
    let model = Model::parse(bytes).expect("parses");
    let meta = meta_dat(&doc).expect("meta.dat");
    let tree = Tree::of(&doc).expect("model.dat");
    let mut v = BTreeMap::new();
    v.insert("meta-79".into(), Some(meta.fields.contains_key(&0x79)));
    v.insert("is-live".into(), is_live(&model));
    v.insert(
        "history-build".into(),
        meta.history.last().map(|e| e.build.is_some()),
    );
    let layers = &tree.layer_materials;
    v.insert(
        "layer-preview".into(),
        (!layers.is_empty()).then(|| layers.contains(&true)),
    );
    for (name, pairs) in RECORDS {
        for &(parent, tag) in *pairs {
            let has_parent = tree.instances.contains_key(&parent);
            v.insert(
                format!("{name} {parent:04x}/{tag:04x}"),
                has_parent.then(|| tree.pairs.contains(&(parent, tag))),
            );
        }
    }
    v
}

/// A file written from `input` at `row`: it conforms, and reads back to the
/// content of `input`.
pub fn assert_written(input: &Model, bytes: &[u8], row: &Row, what: &str) -> Model {
    assert_mode(input, bytes, row, Mode::Written { input }, what)
}

/// [`assert_written`] for a model read from `source`, whose history numbers
/// are then held to those bytes.
pub fn assert_rebuilt(input: &Model, source: &[u8], bytes: &[u8], row: &Row, what: &str) -> Model {
    let mode = Mode::Rebuilt { input, source };
    assert_mode(input, bytes, row, mode, what)
}

fn assert_mode(input: &Model, bytes: &[u8], row: &Row, mode: Mode<'_>, what: &str) -> Model {
    let v = violations(bytes, row, mode);
    assert!(
        v.is_empty(),
        "{what}: not conforming:\n  {}",
        v.join("\n  ")
    );
    let back = Model::parse(bytes).unwrap_or_else(|e| panic!("{what}: {e}"));
    let stream = input.container == skpwright::Container::Stream;
    common::assert_equivalent_geometry(input, &back, what, stream);
    common::assert_equivalent_settings(input, &back, what, stream);
    common::assert_equivalent_curves(input, &back, what, stream);
    back
}

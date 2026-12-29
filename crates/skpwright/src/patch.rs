//! An instrument that edits one tabled value ([`crate::constants`]) of a
//! file in place, for tests and playtests (`examples/patch_constant.rs`).
//!
//! A value is the stored bytes of a record or a number, the UTF-8 text of a
//! string, an XML attribute or an XML element, and for a `flag bits on
//! <kind>` class one byte holding the bits the model does not name.

#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]

use std::collections::{HashMap, HashSet};

use crate::archive_read::tag_end;
use crate::archive_tree::{Body as Tree, Record};
use crate::archive_xml::esc_attr_uncounted;
use crate::constants::{
    ArchiveConstant, Section, StreamConstant, StreamField, Written, XmlConstant, XmlDocument,
    ARCHIVE, STREAM, XML,
};
use crate::stream_ar::S16;
use crate::stream_file::{Body, Drawbase, File17, Ptr, RENDERING_LEN};
use crate::{ArchiveDocument, Container, Error};

/// The `ordinal`-th occurrence, in the order of the file, of the tabled
/// site `class` set to `value`; the edited file.
pub fn patch_constant(
    bytes: &[u8],
    class: &str,
    ordinal: usize,
    value: &[u8],
) -> Result<Vec<u8>, Error> {
    let (file, _) = apply(bytes, class, ordinal, Some(value))?;
    Ok(file)
}

/// The value the `ordinal`-th occurrence of the site `class` holds.
pub fn read_constant(bytes: &[u8], class: &str, ordinal: usize) -> Result<Vec<u8>, Error> {
    apply(bytes, class, ordinal, None).map(|(_, held)| held)
}

fn apply(
    bytes: &[u8],
    class: &str,
    ordinal: usize,
    value: Option<&[u8]>,
) -> Result<(Vec<u8>, Vec<u8>), Error> {
    let (file, held) = if crate::detect_container(bytes) == Container::Archive {
        archive(bytes, class, ordinal, value)?
    } else {
        stream(bytes, class, ordinal, value)?
    };
    // A value the file has no place for leaves it as it was.
    if value.is_some_and(|v| v != held && file == bytes) {
        return Err(no_site(class, ordinal));
    }
    Ok((file, held))
}

fn no_site(class: &str, ordinal: usize) -> Error {
    Error::damaged(format!("no occurrence {ordinal} of `{class}` in the file"))
}

fn bad_value(class: &str) -> Error {
    Error::damaged(format!("a value of the wrong length for `{class}`"))
}

// ------------------------------------------------------------ 2021+ files

fn archive(
    bytes: &[u8],
    class: &str,
    ordinal: usize,
    value: Option<&[u8]>,
) -> Result<(Vec<u8>, Vec<u8>), Error> {
    let mut doc = ArchiveDocument::open(bytes)?;
    let xml: Vec<&XmlConstant> = XML.iter().filter(|c| c.class == class).collect();
    let held = if !xml.is_empty() {
        xml_site(&mut doc, &xml, class, ordinal, value)?
    } else {
        let rows: Vec<&ArchiveConstant> = ARCHIVE.iter().filter(|c| c.class == class).collect();
        let Some(first) = rows.first() else {
            return Err(Error::damaged(format!("no archive site `{class}`")));
        };
        if first.section == Section::MetaDat {
            let meta = doc
                .entry("meta/meta.dat")
                .ok_or_else(|| no_site(class, ordinal))?;
            let mut records = meta_records(meta, 0)?;
            let held = record_site(&mut records, &rows, class, ordinal, value)?;
            if value.is_some() {
                let out = records.iter().flat_map(Record::to_bytes).collect();
                doc.set_entry("meta/meta.dat", out);
            }
            held
        } else {
            let mut root = doc.tree()?;
            expand(&mut root, 0);
            let roots = std::slice::from_mut(&mut root);
            let held = record_site(roots, &rows, class, ordinal, value)?;
            if value.is_some() {
                doc.set_tree(&root);
            }
            held
        }
    };
    let out = match value {
        Some(_) => doc.write()?,
        None => Vec::new(),
    };
    Ok((out, held))
}

/// Read as records the containers on the way to a tabled value that the
/// record tree keeps as bytes: polylines, radial dimensions and matched
/// photos.
fn expand(record: &mut Record, depth: usize) {
    const KEPT: &[u16] = &[
        0x0201, 0x1395, 0x139A, 0x2904, 0x2905, 0x2AF8, 0x4844, 0x5DC0,
    ];
    if KEPT.contains(&record.tag) {
        if let Tree::Leaf(bytes) = &record.body {
            // Parsed under the top record's tag, which the tree descends.
            let mut parsed = Record::parse(
                0x01F4,
                bytes,
                0,
                &mut Vec::new(),
                &crate::budget::Budget::unlimited(),
            );
            parsed.tag = record.tag;
            *record = parsed;
        }
    }
    if let Some(kids) = record.children_mut().filter(|_| depth < 64) {
        for kid in kids {
            expand(kid, depth.saturating_add(1));
        }
    }
}

/// `meta.dat` as records, descending into the four that lead to a constant.
fn meta_records(bytes: &[u8], depth: usize) -> Result<Vec<Record>, Error> {
    let mut out = Vec::new();
    let mut rest = bytes;
    while let [a, b, c, d, e, f, tail @ ..] = rest {
        let tag = u16::from_le_bytes([*a, *b]);
        let length = u32::from_le_bytes([*c, *d, *e, *f]) as usize;
        let (body, after) = tail
            .split_at_checked(length)
            .ok_or_else(|| Error::damaged("meta.dat does not frame as records".into()))?;
        out.push(
            if depth < 8 && matches!(tag, 0x0064 | 0x0067 | 0x0068 | 0x2328) {
                Record::kids(tag, meta_records(body, depth.saturating_add(1))?)
            } else {
                Record::leaf(tag, body)
            },
        );
        rest = after;
    }
    Ok(out)
}

/// What an archive row matches: the path of the record it edits, or, where
/// the record may be absent, of the record that holds it.
fn target(row: &ArchiveConstant) -> (&[u16], bool) {
    match row.written {
        Written::FlagBits { .. } | Written::Absent => {
            let parent = row.path.split_last().map_or(row.path, |(_, parent)| parent);
            (parent, true)
        }
        _ => (row.path, false),
    }
}

/// The places (child indexes) of the records `rows` match, in file order.
fn places(
    records: &[Record],
    rows: &[&ArchiveConstant],
    path: &mut Vec<u16>,
    at: &mut Vec<usize>,
    out: &mut Vec<(Vec<usize>, usize)>,
) {
    for (i, r) in records.iter().enumerate() {
        path.push(r.tag);
        at.push(i);
        if let Some(k) = rows.iter().position(|row| target(row).0 == path.as_slice()) {
            out.push((at.clone(), k));
        }
        if let Tree::Kids(kids) = &r.body {
            places(kids, rows, path, at, out);
        }
        at.pop();
        path.pop();
    }
}

fn at_place<'a>(records: &'a mut [Record], at: &[usize]) -> Option<&'a mut Record> {
    let (&first, rest) = at.split_first()?;
    let record = records.get_mut(first)?;
    if rest.is_empty() {
        return Some(record);
    }
    at_place(record.children_mut()?, rest)
}

fn record_site(
    roots: &mut [Record],
    rows: &[&ArchiveConstant],
    class: &str,
    ordinal: usize,
    value: Option<&[u8]>,
) -> Result<Vec<u8>, Error> {
    if class.starts_with("constant line style list") {
        return line_style_list(roots, class, ordinal, value);
    }
    let mut found = Vec::new();
    places(roots, rows, &mut Vec::new(), &mut Vec::new(), &mut found);
    let (at, k) = found
        .into_iter()
        .nth(ordinal)
        .ok_or_else(|| no_site(class, ordinal))?;
    let row = *rows.get(k).ok_or_else(|| no_site(class, ordinal))?;
    let record = at_place(roots, &at).ok_or_else(|| no_site(class, ordinal))?;
    let (_, parent) = target(row);
    if !parent {
        let held = record.to_bytes().split_off(6);
        if let Some(v) = value {
            *record = Record::leaf(record.tag, v);
        }
        return Ok(held);
    }
    let &tag = row.path.last().ok_or_else(|| no_site(class, ordinal))?;
    let child = record.get(tag).map(|c| c.to_bytes().split_off(6));
    let kids = record
        .children_mut()
        .ok_or_else(|| no_site(class, ordinal))?;
    match row.written {
        Written::FlagBits { modelled } => {
            let old = child.and_then(|c| c.first().copied()).unwrap_or(0);
            if let Some(v) = value {
                let [v] = v else {
                    return Err(bad_value(class));
                };
                let new = (old & modelled) | (v & !modelled);
                put(kids, tag, (new != 0).then(|| vec![new]));
            }
            Ok(vec![old & !modelled])
        }
        _ => {
            if let Some(v) = value {
                put(kids, tag, (!v.is_empty()).then(|| v.to_vec()));
            }
            Ok(child.unwrap_or_default())
        }
    }
}

/// Set, add at the end or remove the leaf `tag` among `kids`.
fn put(kids: &mut Vec<Record>, tag: u16, bytes: Option<Vec<u8>>) {
    let at = kids.iter().position(|r| r.tag == tag);
    match (at, bytes) {
        (Some(i), Some(b)) => {
            if let Some(kid) = kids.get_mut(i) {
                *kid = Record::leaf(tag, b);
            }
        }
        (Some(i), None) => {
            kids.remove(i);
        }
        (None, Some(b)) => kids.push(Record::leaf(tag, b)),
        (None, None) => {}
    }
}

/// `length` appends a copy of the last line style named `value`, under an
/// id of its own; `order` swaps the styles `ordinal` and `ordinal + 1`.
fn line_style_list(
    roots: &mut [Record],
    class: &str,
    ordinal: usize,
    value: Option<&[u8]>,
) -> Result<Vec<u8>, Error> {
    let next_id = roots.iter().map(max_id).max().unwrap_or(0).checked_add(1);
    let list = roots
        .first_mut()
        .and_then(|r| r.path_mut(&[0x0208, 0x4074, 0x4075]))
        .and_then(Record::children_mut)
        .ok_or_else(|| no_site(class, ordinal))?;
    let name = |r: &Record| {
        r.get(0x4077)
            .and_then(Record::bytes)
            .map(<[u8]>::to_vec)
            .unwrap_or_default()
    };
    if class.ends_with("length") {
        let count = u32::try_from(list.len()).map_err(|_| no_site(class, ordinal))?;
        let held = count.to_le_bytes().to_vec();
        if let Some(v) = value {
            let next_id = next_id.ok_or_else(|| no_site(class, ordinal))?;
            let mut style = list.last().ok_or_else(|| no_site(class, ordinal))?.clone();
            let id = style
                .path_mut(&[0x05DC, 0x05DE])
                .ok_or_else(|| no_site(class, ordinal))?;
            *id = Record::narrow(0x05DE, next_id);
            put(
                style
                    .children_mut()
                    .ok_or_else(|| no_site(class, ordinal))?,
                0x4077,
                Some(v.to_vec()),
            );
            list.push(style);
        }
        Ok(held)
    } else {
        let next = (ordinal.checked_add(1).filter(|&n| n < list.len()))
            .ok_or_else(|| no_site(class, ordinal))?;
        let held = list.get(ordinal).map(name);
        let held = held.ok_or_else(|| no_site(class, ordinal))?;
        if value.is_some() {
            list.swap(ordinal, next);
        }
        Ok(held)
    }
}

/// The largest object id (`0x05de`) under `record`.
fn max_id(record: &Record) -> u64 {
    match &record.body {
        Tree::Kids(kids) => kids.iter().map(max_id).max().unwrap_or(0),
        Tree::Leaf(_) if record.tag == 0x05DE => record.uint().unwrap_or(0),
        Tree::Leaf(_) => 0,
    }
}

// ------------------------------------------------------------- XML values

/// The places among the entries of those that hold documents of kind
/// `kind`, in order.
fn documents(doc: &ArchiveDocument, tree: &Record, kind: XmlDocument) -> Vec<usize> {
    let current = tree
        .path(&[0x0206, 0x6978, 0x697B, 0x6B6C, 0x6B6F])
        .map(Record::text)
        .unwrap_or_default();
    let mut layers = Vec::new();
    if let Some(section) = tree.path(&[0x01F8]) {
        folders(section, &mut layers);
    }
    let layers: HashSet<String> = layers.into_iter().collect();
    (doc.entry_names().into_iter().enumerate())
        .filter(|(_, name)| {
            let style = name
                .strip_prefix("styles/")
                .and_then(|n| n.strip_suffix("/style.xml"));
            let material = name
                .strip_prefix("materials/")
                .and_then(|n| n.strip_suffix("/material.xml"));
            match kind {
                XmlDocument::CurrentStyle => style.is_some_and(|f| f == current),
                XmlDocument::ListStyle => style.is_some_and(|f| f != current),
                XmlDocument::LayerMaterial => material.is_some_and(|f| layers.contains(f)),
                XmlDocument::Material => material.is_some_and(|f| !layers.contains(f)),
            }
        })
        .map(|(at, _)| at)
        .collect()
}

/// The folder names (`0x32cc`) under `record`.
fn folders(record: &Record, out: &mut Vec<String>) {
    if record.tag == 0x32CC {
        out.push(record.text());
    }
    for child in record.children() {
        folders(child, out);
    }
}

/// The byte ranges of the occurrences of the row's element in `xml`: each
/// from its `<` to the end of its start tag, or of the whole element where
/// the row names no attribute. The document can be damaged: it is not searched
/// again for each element, and where more elements lie in one another than a
/// reader nests, the others are not listed.
fn elements(xml: &str, row: &XmlConstant) -> Vec<std::ops::Range<usize>> {
    // A textured material's type is its colorizing, not a constant.
    if (row.document, row.element, row.attribute) == (XmlDocument::Material, "material", "type")
        && textured(xml)
    {
        return Vec::new();
    }
    let mut out = Vec::new();
    // The ends of the listed elements that are not yet passed.
    let mut open: Vec<usize> = Vec::new();
    let mut list = |start: usize, end: usize| {
        open.retain(|&e| e > start);
        if open.len() <= crate::MAX_NESTING {
            open.push(end);
            out.push(start..end);
        }
    };
    if row.element == "item[7019]" {
        let close = "</sty:item>\n";
        let mut closes = xml.match_indices(close).map(|(at, _)| at).peekable();
        for (start, _) in xml.match_indices("    <sty:item id=\"7019\">") {
            while closes.next_if(|&at| at < start).is_some() {}
            if let Some(at) = closes.peek() {
                list(start, at.saturating_add(close.len()));
            }
        }
        return out;
    }
    // The element an occurrence must lie in, where the name alone does not
    // tell it from another.
    let within = match (row.element, row.document) {
        ("image", XmlDocument::Material) => Some("texture"),
        ("image", _) => Some("nprEdge"),
        _ => None,
    };
    // The end tags of the element by name, prefix included, and place.
    let mut closes: Vec<(&str, usize)> = Vec::new();
    if row.attribute.is_empty() {
        closes.extend(tags(xml).filter_map(|(at, closing, full)| {
            let after = at.saturating_add(2).saturating_add(full.len());
            let ends = closing && xml.get(after..).is_some_and(|r| r.starts_with('>'));
            (ends && local(full) == row.element).then_some((full, at))
        }));
        closes.sort_unstable();
    }
    let mut inside = within.is_none();
    for (start, closing, full) in tags(xml) {
        let name = local(full);
        if Some(name) == within {
            inside = !closing;
        }
        if closing || !inside || name != row.element {
            continue;
        }
        let Some(tag) = xml.get(start..).and_then(whole_tag) else {
            continue;
        };
        let mut end = start.saturating_add(tag).saturating_add(1);
        let closed = xml.get(..end).is_some_and(|s| s.ends_with("/>"));
        if row.attribute.is_empty() && !closed {
            let next = closes.partition_point(|&close| close < (full, end));
            if let Some((_, at)) = closes.get(next).filter(|(name, _)| *name == full) {
                end = at.saturating_add("</>".len()).saturating_add(full.len());
            }
        }
        list(start, end);
    }
    out
}

/// Each tag of `xml`: the place of its `<`, whether it is an end tag, and its
/// name with the prefix.
fn tags(xml: &str) -> impl Iterator<Item = (usize, bool, &str)> {
    xml.match_indices('<').filter_map(|(at, _)| {
        let rest = xml.get(at.checked_add(1)?..)?;
        let (closing, rest) = match rest.strip_prefix('/') {
            Some(rest) => (true, rest),
            None => (false, rest),
        };
        let len = rest.find(|c: char| c.is_whitespace() || matches!(c, '/' | '>' | '<'));
        Some((at, closing, rest.get(..len.unwrap_or(rest.len()))?))
    })
}

/// A name without its prefix.
fn local(full: &str) -> &str {
    full.rsplit(':').next().unwrap_or(full)
}

/// Where the start tag at the start of `s` ends, its `>` outside quotes;
/// `None` where another tag starts first, which one in quotes does not.
fn whole_tag(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in s.char_indices().skip(1) {
        match (quote, c) {
            (None, '>') => return Some(i),
            (None, '<') => return None,
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            _ => {}
        }
    }
    None
}

/// Whether a `material.xml` is a textured material's, as the reader takes
/// it: `hasTexture` set and a `texture` element.
fn textured(xml: &str) -> bool {
    let tag = xml
        .find("<mat:material ")
        .and_then(|at| xml.get(at..))
        .and_then(|rest| rest.get(..=tag_end(rest)?));
    let flag =
        tag.is_some_and(|t| attribute(t, "hasTexture").is_some_and(|a| t.get(a) == Some("1")));
    flag && xml.contains("<mat:texture")
}

/// The range of the value of `attribute` in a start tag.
fn attribute(tag: &str, name: &str) -> Option<std::ops::Range<usize>> {
    let key = format!(" {name}=\"");
    let start = tag.find(&key)?.checked_add(key.len())?;
    let end = start.checked_add(tag.get(start..)?.find('"')?)?;
    Some(start..end)
}

fn xml_site(
    doc: &mut ArchiveDocument,
    rows: &[&XmlConstant],
    class: &str,
    ordinal: usize,
    value: Option<&[u8]>,
) -> Result<Vec<u8>, Error> {
    let tree = doc.tree()?;
    let mut left = ordinal;
    // The entries of every row's documents, in archive order.
    let mut entries: Vec<(usize, usize)> = Vec::new();
    for (k, row) in rows.iter().enumerate() {
        let held = documents(doc, &tree, row.document);
        entries.extend(held.into_iter().map(|at| (at, k)));
    }
    entries.sort();
    for (at, k) in entries {
        let Some(&row) = rows.get(k) else {
            continue;
        };
        let Some((_, bytes)) = doc.entry_at(at) else {
            continue;
        };
        let Ok(xml) = std::str::from_utf8(bytes) else {
            continue;
        };
        let mut xml = xml.to_string();
        let mut found = elements(&xml, row);
        if row.value.is_some() && !row.attribute.is_empty() {
            found.retain(|r| {
                let tag = xml.get(r.clone());
                tag.is_some_and(|t| attribute(t, row.attribute).is_some())
            });
        }
        // An element the writer does not always write: the place for it.
        if found.is_empty() && row.attribute.is_empty() && row.value.is_none() {
            if let Some(at) = xml.find("</mat:material>") {
                found.push(at..at);
            }
        }
        let Some(range) = found.get(left).cloned() else {
            left = left.saturating_sub(found.len());
            continue;
        };
        let text = |v: &[u8]| {
            std::str::from_utf8(v)
                .map(str::to_string)
                .map_err(|_| bad_value(class))
        };
        let held = if row.attribute.is_empty() {
            let held = xml.get(range.clone()).map(str::to_string);
            let held = held.ok_or_else(|| no_site(class, ordinal))?;
            if let Some(v) = value {
                xml.replace_range(range, &text(v)?);
            }
            held
        } else {
            let tag = xml.get(range.clone());
            let tag = tag.ok_or_else(|| no_site(class, ordinal))?;
            match attribute(tag, row.attribute) {
                Some(a) => {
                    let a = range.start.saturating_add(a.start)..range.start.saturating_add(a.end);
                    let held = xml.get(a.clone()).map(crate::archive_read::unescape);
                    let held = held.ok_or_else(|| no_site(class, ordinal))?;
                    if let Some(v) = value {
                        xml.replace_range(a, &esc_attr_uncounted(&text(v)?));
                    }
                    held
                }
                None => {
                    if let Some(v) = value {
                        let slash = usize::from(tag.ends_with("/>"));
                        let at = range.end.saturating_sub(1).saturating_sub(slash);
                        let new = format!(" {}=\"{}\"", row.attribute, {
                            esc_attr_uncounted(&text(v)?)
                        });
                        xml.insert_str(at, &new);
                    }
                    String::new()
                }
            }
        };
        if value.is_some() {
            doc.set_entry_at(at, xml.into_bytes());
        }
        return Ok(held.into_bytes());
    }
    Err(no_site(class, ordinal))
}

// ----------------------------------------------------------- stream files

/// Every object pointer of an object.
fn pointers(body: &mut Body) -> Vec<&mut Ptr> {
    fn draw<'a>(d: &'a mut Drawbase, out: &mut Vec<&'a mut Ptr>) {
        out.push(&mut d.material);
        out.push(&mut d.layer);
    }
    let mut out: Vec<&mut Ptr> = Vec::new();
    macro_rules! own {
        ($($p:expr),*) => {{ $(out.push(&mut $p);)* }};
    }
    match body {
        Body::VersionMap(_) | Body::Dib(_) | Body::Camera(_) | Body::SchemaZip(_) => {}
        Body::Thumbnail(t) => own!(t.pre.attrs, t.camera, t.image),
        Body::AttrContainer(c) => {
            own!(c.pre.attrs);
            out.extend(c.dictionaries.iter_mut());
        }
        Body::AttrNamed(a) => own!(a.pre.attrs),
        Body::Material(m) => {
            own!(m.pre.attrs);
            if let Some(t) = &mut m.texture {
                own!(t.attrs, t.image);
            }
        }
        Body::Layer(l) => own!(l.pre.attrs, l.style),
        Body::Def(d) => {
            space_pointers(&mut d.space, &mut out);
            out.push(&mut d.thumbnail);
        }
        Body::Vertex(v) => own!(v.pre.attrs),
        Body::Edge(e) => {
            own!(e.pre.attrs);
            draw(&mut e.drawbase, &mut out);
            own!(e.v0, e.v1, e.curve);
        }
        Body::EdgeUse(u) => own!(u.pre.attrs, u.edge, u.parent),
        Body::Loop(l) => {
            own!(l.pre.attrs);
            out.extend(l.uses.iter_mut());
        }
        Body::Face(f) => {
            own!(f.pre.attrs);
            draw(&mut f.drawbase, &mut out);
            out.extend(f.loops.iter_mut());
            out.push(&mut f.back_material);
        }
        Body::ArcCurve(c) => {
            own!(c.pre.attrs);
            out.extend(c.ends.iter_mut());
        }
        Body::Curve(c) => {
            own!(c.pre.attrs);
            out.extend(c.ends.iter_mut());
        }
        Body::Instance(i) => {
            own!(i.pre.attrs);
            draw(&mut i.drawbase, &mut out);
            out.push(&mut i.definition);
        }
        Body::Relationship(r) => own!(r.pre.attrs, r.a, r.b),
        Body::Ftc(f) => own!(f.pre.attrs),
        Body::Font(f) => own!(f.pre.attrs),
        Body::Dimension(d) => {
            own!(d.pre.attrs);
            draw(&mut d.drawbase, &mut out);
            out.push(&mut d.font);
            for a in [&mut d.start, &mut d.end] {
                out.push(&mut a.entity);
                out.push(&mut a.second);
                out.extend(a.path.iter_mut());
                out.extend(a.second_path.iter_mut());
            }
        }
        Body::RadialDimension(d) => {
            own!(d.pre.attrs);
            draw(&mut d.drawbase, &mut out);
            own!(d.font, d.edge);
        }
        Body::Polyline(p) => {
            own!(p.pre.attrs);
            draw(&mut p.drawbase, &mut out);
        }
        Body::Text(t) => {
            own!(t.pre.attrs);
            draw(&mut t.drawbase, &mut out);
            own!(t.font, t.anchor.entity, t.anchor.second);
            out.extend(t.anchor.path.iter_mut());
            out.extend(t.anchor.second_path.iter_mut());
        }
        Body::SectionPlane(s) => {
            own!(s.pre.attrs);
            draw(&mut s.drawbase, &mut out);
        }
        Body::LineStyle(l) => own!(l.pre.attrs),
        Body::LayerGroup(g) => {
            own!(g.pre.attrs);
            out.extend(g.children.iter_mut());
            out.extend(g.layers.iter_mut());
        }
        Body::GuidePoint(g) => {
            own!(g.pre.attrs);
            draw(&mut g.drawbase, &mut out);
        }
        Body::GuideLine(g) => {
            own!(g.pre.attrs);
            draw(&mut g.drawbase, &mut out);
        }
        Body::Scene(s) => {
            own!(s.pre.attrs, s.camera, s.rendering.pre.attrs, s.style);
            own!(s.shadow.pre.attrs, s.axes.pre.attrs);
            draw(&mut s.axes.drawbase, &mut out);
            out.extend(s.hidden_entities.iter_mut());
            out.extend(s.hidden_layers.iter_mut());
            out.extend(s.section_planes.iter_mut());
            out.push(&mut s.photo);
        }
        Body::Style(s) => {
            own!(s.pre.attrs);
            for item in &mut s.items {
                for v in &mut item.values {
                    if let crate::stream_file::StyleVal::Ptr(p) = v {
                        out.push(p);
                    }
                }
                if let Some(strokes) = &mut item.strokes {
                    out.extend(strokes.images.iter_mut());
                }
            }
        }
        Body::Watermark(w) => own!(w.pre.attrs, w.image),
        Body::BackgroundImage(b) => own!(b.pre.attrs, b.image),
    }
    out
}

fn space_pointers<'a>(s: &'a mut crate::stream_file::Space, out: &mut Vec<&'a mut Ptr>) {
    out.push(&mut s.pre.attrs);
    out.push(&mut s.drawbase.material);
    out.push(&mut s.drawbase.layer);
    out.push(&mut s.materials_pre.attrs);
    out.extend(s.materials.iter_mut());
    out.push(&mut s.current_material);
    out.push(&mut s.layers_pre.attrs);
    out.extend(s.layers.iter_mut());
    out.push(&mut s.active_layer);
    out.extend(s.groups.2.iter_mut());
    out.extend(s.definitions.iter_mut());
    out.extend(s.entities.iter_mut());
    out.extend(s.relationships.iter_mut());
    out.push(&mut s.active_section);
}

/// The pointers of the file's own fields, in the order they are stored.
fn file_pointers(f: &mut File17) -> Vec<&mut Ptr> {
    let mut out: Vec<&mut Ptr> = vec![
        &mut f.version_map,
        &mut f.thumbnail,
        &mut f.properties,
        &mut f.preview,
        &mut f.camera,
        &mut f.rendering.pre.attrs,
    ];
    space_pointers(&mut f.space, &mut out);
    out.push(&mut f.shadow.pre.attrs);
    out.push(&mut f.scenes_pre.attrs);
    out.extend(f.scenes.iter_mut());
    out.push(&mut f.selected_scene);
    out.push(&mut f.axes.pre.attrs);
    out.push(&mut f.dimension_font);
    out.push(&mut f.text_font);
    out.push(&mut f.screen_font);
    out.extend(f.fonts.iter_mut());
    out.push(&mut f.view_photo);
    out.push(&mut f.styles_pre.attrs);
    out.extend(f.styles.iter_mut());
    out.push(&mut f.line_styles_pre.attrs);
    out.extend(f.line_styles.iter_mut());
    out.push(&mut f.active_style);
    out.push(&mut f.current_style);
    out.extend(f.watermarks.iter_mut());
    out.extend(f.schemas.iter_mut());
    out
}

/// Run `visit` on every object `p` writes, outer before inner, until it
/// returns a value. Without `textures`, a material's image is passed over.
fn walk<T>(
    p: &mut Ptr,
    textures: bool,
    visit: &mut dyn FnMut(&mut Body) -> Option<T>,
) -> Option<T> {
    let Ptr::New(o) = p else {
        return None;
    };
    if let Some(found) = visit(&mut o.body) {
        return Some(found);
    }
    match &mut o.body {
        Body::Material(m) if !textures => walk(&mut m.pre.attrs, textures, visit),
        body => pointers(body)
            .into_iter()
            .find_map(|p| walk(p, textures, visit)),
    }
}

fn walk_file<T>(
    f: &mut File17,
    textures: bool,
    visit: &mut dyn FnMut(&mut Body) -> Option<T>,
) -> Option<T> {
    file_pointers(f)
        .into_iter()
        .find_map(|p| walk(p, textures, visit))
}

/// The bytes of a field, read and, with `value`, replaced.
fn fixed(held: &mut [u8], value: Option<&[u8]>) -> Option<Vec<u8>> {
    let old = held.to_vec();
    if let Some(v) = value {
        if v.len() != held.len() {
            return None;
        }
        held.copy_from_slice(v);
    }
    Some(old)
}

fn byte(held: &mut u8, value: Option<&[u8]>) -> Option<Vec<u8>> {
    fixed(std::slice::from_mut(held), value)
}

fn short(held: &mut u16, value: Option<&[u8]>) -> Option<Vec<u8>> {
    let mut b = held.to_le_bytes();
    let old = fixed(&mut b, value);
    *held = u16::from_le_bytes(b);
    old
}

fn word(held: &mut u32, value: Option<&[u8]>) -> Option<Vec<u8>> {
    let mut b = held.to_le_bytes();
    let old = fixed(&mut b, value);
    *held = u32::from_le_bytes(b);
    old
}

fn string(held: &mut S16, value: Option<&[u8]>) -> Option<Vec<u8>> {
    let old = held.text().into_bytes();
    if let Some(v) = value {
        *held = S16::new(std::str::from_utf8(v).ok()?);
    }
    Some(old)
}

/// The bytes of a drawing base the release holds: hidden, casts, receives,
/// soft, smooth and, from release 5, locked.
fn base_flags(d: &mut Drawbase, release: crate::Release, value: Option<&[u8]>) -> Option<Vec<u8>> {
    let mut b = [
        d.hidden,
        d.casts_shadows,
        d.receives_shadows,
        d.soft,
        d.smooth,
        d.locked,
    ];
    let n = if release.drawbase_has_locked() { 6 } else { 5 };
    let old = fixed(b.get_mut(..n)?, value);
    [
        d.hidden,
        d.casts_shadows,
        d.receives_shadows,
        d.soft,
        d.smooth,
        d.locked,
    ] = b;
    old
}

/// The bytes at `offsets` of `block`.
fn scattered(block: &mut [u8], offsets: &[usize], value: Option<&[u8]>) -> Option<Vec<u8>> {
    let old: Option<Vec<u8>> = offsets.iter().map(|&o| block.get(o).copied()).collect();
    let old = old?;
    if let Some(v) = value {
        if v.len() != offsets.len() {
            return None;
        }
        for (&o, &b) in offsets.iter().zip(v) {
            *block.get_mut(o)? = b;
        }
    }
    Some(old)
}

fn drawbase_of(body: &mut Body) -> Option<(&mut Drawbase, bool, bool)> {
    // The base, whether it is an instance's or an image's (their lock is
    // modelled), whether an edge's.
    Some(match body {
        Body::Edge(e) => (&mut e.drawbase, false, true),
        Body::Face(f) => (&mut f.drawbase, false, false),
        Body::Instance(i) => (&mut i.drawbase, true, false),
        Body::Dimension(d) => (&mut d.drawbase, false, false),
        Body::RadialDimension(d) => (&mut d.drawbase, false, false),
        Body::Polyline(p) => (&mut p.drawbase, false, false),
        Body::Text(t) => (&mut t.drawbase, false, false),
        Body::SectionPlane(s) => (&mut s.drawbase, false, false),
        Body::GuidePoint(g) => (&mut g.drawbase, false, false),
        Body::GuideLine(g) => (&mut g.drawbase, false, false),
        _ => return None,
    })
}

/// The value of the `k`-th site of a field an object holds, or `None` where
/// it holds none.
fn object_site(
    body: &mut Body,
    field: StreamField,
    k: usize,
    file: &Facts,
    value: Option<&[u8]>,
) -> Option<Vec<u8>> {
    use StreamField as F;
    let rel = file.release;
    // Only a dimension holds two: the anchors of its start and its end.
    if let (F::AnchorFour, Body::Dimension(d)) = (field, &mut *body) {
        return match k {
            0 => word(&mut d.start.four, value),
            1 => word(&mut d.end.four, value),
            _ => None,
        };
    }
    if k > 0 {
        return None;
    }
    match (field, body) {
        (F::MaterialSolidB, Body::Material(m)) if m.texture.is_none() => {
            byte(&mut m.solid_b, value)
        }
        (F::MaterialEmpty, Body::Material(m)) => string(&mut m.empty, value),
        (F::TextureB, Body::Material(m)) if rel.texture_has_byte() => {
            byte(&mut m.texture.as_mut()?.b, value)
        }
        (F::TextureC, Body::Material(m)) => byte(&mut m.texture.as_mut()?.c, value),
        // A pointer: any value but an empty one gives the texture an empty
        // attribute container.
        (F::TextureAttrs, Body::Material(m)) if rel.texture_image_object() => {
            let t = m.texture.as_mut()?;
            let old = vec![u8::from(t.attrs != Ptr::Null)];
            if let Some(v) = value {
                t.attrs = if v.iter().all(|&b| b == 0) {
                    Ptr::Null
                } else {
                    Ptr::new(file.free_id, Body::AttrContainer(Default::default()))
                };
            }
            Some(old)
        }
        (F::LayerZero, Body::Layer(l)) if rel.layer_has_words() => short(&mut l.zero, value),
        (F::LayerTwo, Body::Layer(l)) => fixed(&mut l.two, value),
        (F::LayerEmpty, Body::Layer(l)) => string(&mut l.empty, value),
        (F::LayerKind, Body::Layer(l)) => word(&mut l.kind, value),
        (F::LayerColorize, Body::Layer(l)) => word(&mut l.colorize, value),
        (F::LayerInternal, Body::Layer(l)) => string(&mut l.internal, value),
        (F::LineStyleZero, Body::LineStyle(l)) if rel.line_style_has_second_id() => {
            short(&mut l.zero, value)
        }
        (F::LineStyleName, Body::LineStyle(l)) => string(&mut l.name, value),
        (F::LineStylePattern, Body::LineStyle(l)) => string(&mut l.pattern, value),
        (F::LineStylePid2, Body::LineStyle(l)) if rel.line_style_has_second_id() => {
            word(&mut l.pid2, value)
        }
        (F::LineStyleScales, Body::LineStyle(l)) => {
            let mut b: Vec<u8> = l.scales.iter().flat_map(|v| v.to_le_bytes()).collect();
            let old = fixed(&mut b, value);
            for (v, c) in l.scales.iter_mut().zip(b.as_chunks::<8>().0) {
                *v = f64::from_le_bytes(*c);
            }
            old
        }
        (F::CurveB, Body::Curve(c)) => byte(&mut c.b, value),
        (F::ArcCurveHead0, Body::ArcCurve(c)) => byte(&mut c.head[0], value),
        (F::ArcCurveCount, Body::ArcCurve(c)) => fixed(&mut c.head[1..5], value),
        (F::AnchorFour, Body::Text(t)) => word(&mut t.anchor.four, value),
        (F::TextOne, Body::Text(t)) => word(&mut t.one, value),
        (F::TextA, Body::Text(t)) => byte(&mut t.a, value),
        (F::TextB, Body::Text(t)) => byte(&mut t.b, value),
        (F::TextTail, Body::Text(t)) => scattered(&mut t.tail, &[0, 2, 3, 4], value),
        (F::TextTailHidden, Body::Text(t)) => byte(&mut t.tail[1], value),
        (F::FtcZero, Body::Ftc(f)) => word(&mut f.zero, value),
        (F::LoopOuter, Body::Loop(l)) => byte(&mut l.c[0], value),
        (F::SceneOne, Body::Scene(s)) if !rel.scene_has_photo() => byte(&mut s.one, value),
        (F::SceneThumbKind, Body::Scene(s))
            if rel.scene_has_thumbnail() && s.thumb_flags == [1, 1] =>
        {
            byte(&mut s.thumb_kind, value)
        }
        (F::SceneThumbFlag, Body::Scene(s))
            if rel.scene_has_thumbnail() && s.thumb_flags != [1, 1] =>
        {
            byte(&mut s.thumb_flags[1], value)
        }
        (F::ShadowTail, Body::Scene(s)) if s.flags & 4 != 0 => byte(&mut s.shadow.tail[13], value),
        (F::AxesShownScene, Body::Scene(s)) if s.flags & 8 != 0 => byte(&mut s.axes.shown, value),
        (F::AxesDrawbaseScene, Body::Scene(s)) if s.flags & 8 != 0 => {
            base_flags(&mut s.axes.drawbase, rel, value)
        }
        (F::RenderingScene(off), Body::Scene(s)) if s.flags & 2 != 0 => {
            block_field(&mut s.rendering.fields.0, file, off, value)
        }
        (F::StyleThree, Body::Style(s)) => word(&mut s.three, value),
        (F::StyleEmpty, Body::Style(s)) => string(&mut s.empty, value),
        (F::WatermarkZero, Body::Watermark(w)) => byte(&mut w.zero, value),
        (F::WatermarkBackground, Body::Watermark(w)) => byte(&mut w.background, value),
        (F::PhotoZero, Body::BackgroundImage(b)) if rel.photo_has_size() => {
            word(&mut b.zero, value)
        }
        (F::PhotoZero2, Body::BackgroundImage(b)) if rel.photo_has_size() => {
            word(&mut b.zero2, value)
        }
        (F::PhotoOne, Body::BackgroundImage(b)) => byte(&mut b.one, value),
        (F::PhotoTail, Body::BackgroundImage(b)) if rel.photo_has_size() => {
            fixed(b.tail.get_mut(..rel.photo_tail_len())?, value)
        }
        (F::CameraOne, Body::Camera(c)) if rel.camera_is_object() => short(&mut c.one, value),
        (F::CameraBody, Body::Camera(c)) => fixed(&mut c.body[105..129], value),
        (F::DrawbaseLocked, body) if rel.drawbase_has_locked() => match drawbase_of(body)? {
            (d, false, _) => byte(&mut d.locked, value),
            _ => None,
        },
        (F::DrawbaseSoft, body) => match drawbase_of(body)? {
            (d, _, false) => byte(&mut d.soft, value),
            _ => None,
        },
        (F::DrawbaseSmooth, body) => match drawbase_of(body)? {
            (d, _, false) => byte(&mut d.smooth, value),
            _ => None,
        },
        (F::SpaceGroups, Body::Def(d)) if file.groups => groups(&mut d.space.groups, value),
        (F::SpaceGroupsTail, Body::Def(d)) if file.groups => {
            fixed(&mut d.space.groups.3[4..], value)
        }
        (F::SpaceDrawbase, Body::Def(d)) => base_flags(&mut d.space.drawbase, rel, value),
        (F::AttrNamedFour, Body::AttrNamed(a)) => fixed(&mut a.four, value),
        (F::DibQuality, Body::Dib(d)) if d.subtype == 1 && rel.dib_has_quality() => {
            word(&mut d.quality, value)
        }
        (F::DibSubtype, Body::Dib(d)) => word(&mut d.subtype, value),
        (F::DibSubtype, Body::Material(m)) => {
            word(&mut m.texture.as_mut()?.embedded.as_mut()?.subtype, value)
        }
        (F::DibQualityMaterial, Body::Material(m)) if rel.dib_has_quality() => {
            let t = m.texture.as_mut()?;
            let dib = match (&mut t.image, &mut t.embedded) {
                (Ptr::New(o), _) => match &mut o.body {
                    Body::Dib(d) => d,
                    _ => return None,
                },
                (_, Some(d)) => d,
                _ => return None,
            };
            (dib.subtype == 1).then_some(())?;
            word(&mut dib.quality, value)
        }
        _ => None,
    }
}

/// The three bytes of `Space.groups` before its string and the count after
/// its list.
fn groups(held: &mut ([u8; 3], S16, Vec<Ptr>, [u8; 6]), value: Option<&[u8]>) -> Option<Vec<u8>> {
    let mut b = [0; 7];
    b[..3].copy_from_slice(&held.0);
    b[3..].copy_from_slice(&held.3[..4]);
    let old = fixed(&mut b, value);
    held.0.copy_from_slice(&b[..3]);
    held.3[..4].copy_from_slice(&b[3..]);
    old
}

/// What a site needs to know of the file.
struct Facts {
    release: crate::Release,
    parts: &'static [(usize, usize)],
    groups: bool,
    free_id: u32,
}

/// The field at offset `off` of the 2017 rendering block, in a block of the
/// file's release.
fn block_field(
    block: &mut [u8],
    file: &Facts,
    off: usize,
    value: Option<&[u8]>,
) -> Option<Vec<u8>> {
    let len = crate::constants::rendering_fields()
        .into_iter()
        .find(|f| f.0 == off)?
        .1;
    let mut start = 0;
    for &(a, b) in file.parts {
        if a <= off && off.checked_add(len)? <= b {
            let at = off.checked_sub(a)?.checked_add(start)?;
            return fixed(block.get_mut(at..at.checked_add(len)?)?, value);
        }
        start = start.checked_add(b.checked_sub(a)?)?;
    }
    None
}

/// A site among the file's own fields.
fn own_site(
    f: &mut File17,
    field: StreamField,
    file: &Facts,
    value: Option<&[u8]>,
) -> Option<Vec<u8>> {
    use StreamField as F;
    let root = |f: &mut File17, k: usize| word(f.root.get_mut(k)?, value);
    match field {
        F::DocType => string(&mut f.doc_type, value),
        F::B15 => fixed(f.b15.get_mut(..file.release.thumbnail_run_len())?, value),
        F::OptionsName => string(&mut f.options_name, value),
        F::Root0 => root(f, 0),
        F::Root1 => root(f, 1),
        F::Root4 if file.release.root_words() >= 5 => root(f, 4),
        F::Z70 => {
            let rel = file.release;
            let n = if rel.option_sets_after_axes() {
                rel.options_tail_len().saturating_add(63)
            } else {
                rel.run_len(70)
            };
            fixed(f.z70.get_mut(..n)?, value)
        }
        F::FontsPre if file.release.space_run_len() > 0 => {
            let n = file.release.run_len(3);
            fixed(f.fonts_pre.get_mut(..n)?, value)
        }
        F::Zero if file.release.has_styles() => word(&mut f.zero, value),
        F::DimensionDefaults => {
            let end = file.release.dimension_defaults_range().1;
            let offsets: Vec<usize> = [1..14, 18..22, 23..27, 29..37, 38..46, 50..54, 58..61]
                .into_iter()
                .flatten()
                .filter(|&o| o < end)
                .collect();
            scattered(&mut f.dimension_defaults, &offsets, value)
        }
        F::TextDefaults => scattered(&mut f.text_defaults, &[4, 5, 6, 7, 8, 13], value),
        F::ViewPhoto if file.release.has_styles() => {
            let old = f.view_photo.id().unwrap_or(0).to_le_bytes().to_vec();
            if let Some(v) = value {
                let id = u32::from_le_bytes(v.try_into().ok()?);
                f.view_photo = if id == 0 { Ptr::Null } else { Ptr::Ref(id) };
            }
            Some(old)
        }
        F::TailCount if file.release >= crate::Release::R2018 => word(&mut f.tail_count, value),
        F::AxesShownModel => byte(&mut f.axes.shown, value),
        F::AxesDrawbaseModel => base_flags(&mut f.axes.drawbase, file.release, value),
        F::SpaceGroups if file.groups => groups(&mut f.space.groups, value),
        F::SpaceGroupsTail if file.groups => fixed(&mut f.space.groups.3[4..], value),
        F::SpaceDrawbase => base_flags(&mut f.space.drawbase, file.release, value),
        F::RenderingView(off) if off == RENDERING_LEN => {
            let len = file.release.rendering_tail_len();
            fixed(f.rendering_tail.get_mut(..len)?, value)
        }
        F::RenderingView(off) => block_field(&mut f.rendering.fields.0, file, off, value),
        _ => None,
    }
}

/// `length` appends a copy of the last line style named `value`; `order`
/// swaps the styles `ordinal` and `ordinal + 1`.
fn line_style_file_list(
    f: &mut File17,
    field: StreamField,
    ordinal: usize,
    free_id: u32,
    value: Option<&[u8]>,
) -> Option<Vec<u8>> {
    let list = &mut f.line_styles;
    if field == StreamField::LineStyleCount {
        let held = u32::try_from(list.len()).ok()?.to_le_bytes().to_vec();
        if let Some(v) = value {
            let mut obj = list.last()?.obj()?.clone();
            obj.id = free_id;
            if let Body::LineStyle(l) = &mut obj.body {
                l.name = S16::new(std::str::from_utf8(v).ok()?);
            }
            list.push(Ptr::New(Box::new(obj)));
        }
        return Some(held);
    }
    let next = ordinal.checked_add(1).filter(|&n| n < list.len())?;
    let held = match &list.get(ordinal)?.obj()?.body {
        Body::LineStyle(l) => l.name.text().into_bytes(),
        _ => return None,
    };
    if value.is_some() {
        list.swap(ordinal, next);
    }
    Some(held)
}

fn stream(
    bytes: &[u8],
    class: &str,
    ordinal: usize,
    value: Option<&[u8]>,
) -> Result<(Vec<u8>, Vec<u8>), Error> {
    let rows: Vec<&StreamConstant> = STREAM.iter().filter(|c| c.class == class).collect();
    if rows.is_empty() {
        return Err(Error::damaged(format!("no stream site `{class}`")));
    }
    let mut f = File17::read(bytes)?;
    let mut largest = 0;
    for p in file_pointers(&mut f) {
        largest_id(p, &mut largest);
    }
    let release = f.release;
    let file = Facts {
        release,
        parts: release.rendering_parts_in(f.classes),
        groups: release.space_has_groups_in(f.classes),
        free_id: largest
            .checked_add(1)
            .ok_or_else(|| no_site(class, ordinal))?,
    };
    let mut left = ordinal;
    let mut held = None;
    // The file's own fields first, then the objects in the order they are
    // written; a class of several rows takes the first row that reaches the
    // ordinal.
    let mut tried = Vec::new();
    for row in &rows {
        if tried.contains(&row.field) {
            continue;
        }
        tried.push(row.field);
        if matches!(
            row.field,
            StreamField::LineStyleCount | StreamField::LineStyleOrder
        ) {
            held = line_style_file_list(&mut f, row.field, ordinal, file.free_id, value);
            break;
        }
        if let Some(found) = own_site(&mut f, row.field, &file, None) {
            if left == 0 {
                held = own_site(&mut f, row.field, &file, value).map(|_| found);
                break;
            }
            left = left.saturating_sub(1);
        }
        let field = row.field;
        let mut bad = false;
        let textures = field != StreamField::DibQuality;
        let found = walk_file(&mut f, textures, &mut |body| {
            let mut k = 0;
            loop {
                let old = object_site(body, field, k, &file, None)?;
                if left == 0 {
                    bad = value.is_some() && object_site(body, field, k, &file, value).is_none();
                    return Some(old);
                }
                left = left.saturating_sub(1);
                k = k.saturating_add(1);
            }
        });
        if bad {
            return Err(bad_value(class));
        }
        if found.is_some() {
            held = found;
            break;
        }
    }
    let held = held.ok_or_else(|| no_site(class, ordinal))?;
    let out = match value {
        Some(_) => f.write()?,
        None => Vec::new(),
    };
    Ok((out, held))
}

// ------------------------------------------------------- every site's value

/// The value of every occurrence of every tabled site of a file, by class,
/// for the ledger. A stream file the grammar refuses has none.
pub(crate) fn site_values(bytes: &[u8]) -> Result<Vec<(&'static str, Vec<u8>)>, Error> {
    let mut out = Vec::new();
    if crate::detect_container(bytes) == Container::Archive {
        archive_values(bytes, &mut out)?;
    } else if let Ok(mut f) = File17::read(bytes) {
        stream_values(&mut f, &mut out);
    }
    Ok(out)
}

type Targets<'a> = HashMap<&'a [u16], Vec<&'static ArchiveConstant>>;

fn archive_values(bytes: &[u8], out: &mut Vec<(&'static str, Vec<u8>)>) -> Result<(), Error> {
    let doc = ArchiveDocument::open(bytes)?;
    let (mut model, mut meta) = (Targets::new(), Targets::new());
    for row in ARCHIVE {
        if row.class.starts_with("constant line style list") {
            continue;
        }
        let map = match row.section {
            Section::ModelDat => &mut model,
            Section::MetaDat => &mut meta,
        };
        let rows = map.entry(target(row).0).or_default();
        if !rows.iter().any(|r| r.class == row.class) {
            rows.push(row);
        }
    }
    let dat = doc
        .entry("model.dat")
        .ok_or_else(|| Error::damaged("2026 container without model.dat".into()))?;
    // Every top-level record: the reader takes the first and does not refuse
    // a file for the others, so neither does the ledger.
    let mut roots = Record::parse_model_dat_all(dat)?;
    for root in &mut roots {
        expand(root, 0);
        record_values(root, &model, &mut Vec::new(), out);
        list_values(root, out);
    }
    if let Some(bytes) = doc.entry("meta/meta.dat") {
        for record in meta_records(bytes, 0)? {
            record_values(&record, &meta, &mut Vec::new(), out);
        }
    }
    if let Some(tree) = roots.first() {
        xml_values(&doc, tree, out);
    }
    Ok(())
}

fn record_values(
    record: &Record,
    targets: &Targets<'_>,
    path: &mut Vec<u16>,
    out: &mut Vec<(&'static str, Vec<u8>)>,
) {
    path.push(record.tag);
    for row in targets.get(path.as_slice()).into_iter().flatten() {
        let (_, parent) = target(row);
        let value = if parent {
            let Some(&tag) = row.path.last() else {
                continue;
            };
            let child = record.get(tag).map(|c| c.to_bytes().split_off(6));
            match row.written {
                Written::FlagBits { modelled } => Some(vec![
                    child.and_then(|c| c.first().copied()).unwrap_or(0) & !modelled,
                ]),
                // What is counted is the record, not the place for it.
                _ => child,
            }
        } else {
            Some(record.to_bytes().split_off(6))
        };
        if let Some(value) = value {
            out.push((row.class, value));
        }
    }
    if let Tree::Kids(kids) = &record.body {
        for kid in kids {
            record_values(kid, targets, path, out);
        }
    }
    path.pop();
}

/// The length and the order of the line-style list.
fn list_values(root: &Record, out: &mut Vec<(&'static str, Vec<u8>)>) {
    let Some(list) = root.path(&[0x0208, 0x4074, 0x4075]) else {
        return;
    };
    let styles = list.children();
    if styles.is_empty() {
        return;
    }
    let names: Vec<&[u8]> = styles
        .iter()
        .map(|r| r.get(0x4077).and_then(Record::bytes).unwrap_or_default())
        .collect();
    if let Ok(count) = u32::try_from(styles.len()) {
        out.push((
            "constant line style list length",
            count.to_le_bytes().to_vec(),
        ));
    }
    out.push(("constant line style list order", names.join(&0)));
}

fn xml_values(doc: &ArchiveDocument, tree: &Record, out: &mut Vec<(&'static str, Vec<u8>)>) {
    for row in XML {
        for at in documents(doc, tree, row.document) {
            let held = doc
                .entry_at(at)
                .map(|(_, bytes)| std::str::from_utf8(bytes));
            let Some(Ok(xml)) = held else {
                continue;
            };
            for range in elements(xml, row) {
                let Some(tag) = xml.get(range) else {
                    continue;
                };
                if row.attribute.is_empty() {
                    out.push((row.class, tag.as_bytes().to_vec()));
                } else if let Some(a) = attribute(tag, row.attribute) {
                    let Some(held) = tag.get(a) else {
                        continue;
                    };
                    let value = crate::archive_read::unescape(held);
                    out.push((row.class, value.into_bytes()));
                }
            }
        }
    }
}

fn stream_values(f: &mut File17, out: &mut Vec<(&'static str, Vec<u8>)>) {
    let file = Facts {
        release: f.release,
        parts: f.release.rendering_parts_in(f.classes),
        groups: f.release.space_has_groups_in(f.classes),
        // Read only: no object is made.
        free_id: 0,
    };
    let mut fields: Vec<(StreamField, &'static str)> = Vec::new();
    for row in STREAM {
        if !fields.iter().any(|(field, _)| *field == row.field) {
            fields.push((row.field, row.class));
        }
    }
    for &(field, class) in &fields {
        if let Some(value) = own_site(f, field, &file, None) {
            out.push((class, value));
        }
    }
    let names: Vec<String> = (f.line_styles.iter())
        .filter_map(|p| match &p.obj()?.body {
            Body::LineStyle(l) => Some(l.name.text()),
            _ => None,
        })
        .collect();
    if !names.is_empty() {
        if let Ok(count) = u32::try_from(names.len()) {
            out.push((
                "constant line style list length",
                count.to_le_bytes().to_vec(),
            ));
        }
        out.push((
            "constant line style list order",
            names.join("\0").into_bytes(),
        ));
    }
    // A material's image has a quality of its own site, so the other images
    // are walked apart from the materials.
    for textures in [true, false] {
        walk_file::<()>(f, textures, &mut |body| {
            for &(field, class) in &fields {
                if (field == StreamField::DibQuality) == textures {
                    continue;
                }
                let mut k = 0;
                while let Some(value) = object_site(body, field, k, &file, None) {
                    out.push((class, value));
                    k = k.saturating_add(1);
                }
            }
            None
        });
    }
}

/// The largest object id under `p`.
fn largest_id(p: &mut Ptr, largest: &mut u32) {
    let Ptr::New(o) = p else {
        return;
    };
    *largest = (*largest).max(o.id);
    for child in pointers(&mut o.body) {
        largest_id(child, largest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(element: &str) -> &'static XmlConstant {
        let mut rows = XML.iter();
        rows.find(|r| r.element == element && r.attribute.is_empty())
            .unwrap()
    }

    fn found<'a>(xml: &'a str, row: &XmlConstant) -> Vec<&'a str> {
        elements(xml, row).into_iter().map(|r| &xml[r]).collect()
    }

    /// Each occurrence ends at the first end tag after it, one in another
    /// too; one that is never closed is its start tag.
    #[test]
    fn an_element_is_taken_whole() {
        let dictionaries = row("AttributeDictionaries");
        let xml = "<a><n:AttributeDictionaries a='>'><n:AttributeDictionaries/>\
                   <n:AttributeDictionaries>x</n:AttributeDictionaries></n:AttributeDictionaries>";
        let inner = "<n:AttributeDictionaries>x</n:AttributeDictionaries>";
        let outer = xml[3..].strip_suffix("</n:AttributeDictionaries>").unwrap();
        assert_eq!(
            found(xml, dictionaries),
            [outer, "<n:AttributeDictionaries/>", inner]
        );
        assert_eq!(
            found("<m:pbrMR a=\"1\"><b/>", row("pbrMR")),
            ["<m:pbrMR a=\"1\">"]
        );
        let item = "    <sty:item id=\"7019\">x</sty:item>\n";
        let xml = format!("{item}{item}    <sty:item id=\"7019\">");
        assert_eq!(found(&xml, row("item[7019]")), [item, item]);
    }

    /// What is listed of `xml` is a small multiple of it.
    fn bounded(xml: &str) {
        for r in XML {
            let held: usize = elements(xml, r).iter().map(|r| r.len()).sum();
            assert!(held <= 20 * xml.len(), "{}: {held}", &xml[..30]);
        }
    }

    /// An archive can hold two entries of one name; each is patched in its
    /// own place.
    #[test]
    fn a_value_is_written_to_the_entry_it_was_read_from() {
        let path = "../../corpus/2026/annotation-order.skp";
        let mut bytes = std::fs::read(format!("{}/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let (from, to) = (b"[Chris_Pants]/material.xml", b"[Chris_Shirt]/material.xml");
        for at in 0..bytes.len() - from.len() {
            if bytes[at..].starts_with(from) {
                bytes[at..at + to.len()].copy_from_slice(to);
            }
        }
        let held = |bytes: &[u8]| -> Vec<Vec<u8>> {
            let doc = ArchiveDocument::open(bytes).unwrap();
            let count = doc.entry_names().len();
            (0..count)
                .map(|at| doc.entry_at(at).unwrap())
                .filter(|(name, _)| name.as_bytes().ends_with(to))
                .map(|(_, content)| content.to_vec())
                .collect()
        };
        let before = held(&bytes);
        assert_eq!(before.len(), 2);
        assert_ne!(before[0], before[1]);
        let class = "constant material@type";
        let mut changed = Vec::new();
        for k in 0.. {
            let Ok(out) = patch_constant(&bytes, class, k, b"7") else {
                break;
            };
            assert_eq!(read_constant(&out, class, k).unwrap(), b"7");
            let after = held(&out);
            let differ: Vec<usize> = (0..2).filter(|&i| after[i] != before[i]).collect();
            assert!(differ.len() < 2, "{differ:?}");
            changed.extend(differ);
        }
        assert_eq!(changed, [0, 1]);
    }

    /// The time taken grows with the document, whatever it holds.
    #[test]
    fn a_damaged_document_is_scanned_once() {
        let start = std::time::Instant::now();
        for unit in [
            "<",
            "<m:pbrMR ",
            "<m:pbrMR \"",
            "<m:pbrMR \"'",
            "<m:pbrMR>",
            "<m:AttributeDictionaries>",
            "    <sty:item id=\"7019\">",
        ] {
            for end in ["", "</m:pbrMR></m:AttributeDictionaries></sty:item>\n"] {
                bounded(&(unit.repeat(1_000_000 / unit.len()) + end));
            }
        }
        // A prefix of its own for each element, closed or not.
        let tags = |close: &str, places: &mut dyn Iterator<Item = usize>| -> String {
            places.map(|i| format!("<{close}a{i}:pbrMR>")).collect()
        };
        let open = tags("", &mut (0..60_000));
        bounded(&open);
        bounded(&(open.clone() + &tags("/", &mut (0..60_000))));
        bounded(&(open + &tags("/", &mut (0..60_000).rev())));
        // Minutes to hours where each `<` is followed to the end.
        assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
    }
}

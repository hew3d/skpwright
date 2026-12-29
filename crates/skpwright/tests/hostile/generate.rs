//! Generated hostile inputs: each function gives the bytes of one, the same
//! bytes on every run. Those under [`COMMITTED_MAX`] are kept as
//! `tests/data/hostile/gen-<name>.bin` for the packages' own tests
//! ([`committed`]).
//!
//! Where the public writer cannot reach a cap, a written file is patched so
//! that the nesting record repeats.

// Each includer uses some of the generators.
#![allow(dead_code)]

use skpwright::unstable::{ArchiveDocument, Body, Record};
use skpwright::*;

/// The largest generated file that is committed.
pub const COMMITTED_MAX: usize = 64 << 10;

/// The inflated size of the one stream of [`shared_stream`].
pub const SHARED_INFLATED: usize = 4 << 20;
/// Its directory entries, `model.dat` among them.
pub const SHARED_ENTRIES: usize = 1000;
/// The levels of the [`deep_folders_stream`] file that overflowed the stack.
pub const DEEP_FOLDERS: usize = 9_000;
/// The edges of [`big_face`].
pub const BIG_FACE_EDGES: usize = 8_000;
/// The edges of [`big_circle`].
pub const BIG_CIRCLE_EDGES: usize = 200_000;
/// The definitions of [`fan_out`], and the placements in each but the last.
pub const FAN_DEFINITIONS: usize = 12;
pub const FAN_PLACEMENTS: usize = 10;

const TEMPLATE: &[u8] = include_bytes!("../../../../corpus/2027/n-style-edge-colour-restored.skp");

fn env() -> WriteEnv {
    WriteEnv::new(1_700_000_000, 1)
}

fn write(m: &Model, release: Release) -> Vec<u8> {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    m.to_bytes(&options).expect("writing").bytes
}

fn step(k: usize) -> Transform {
    Transform::translation([80.0 * k as f64, 0.0, 0.0])
}

fn square(m: &mut Model, within: Entities) {
    let corners = [
        [0.0; 3],
        [40.0, 0.0, 0.0],
        [40.0, 40.0, 0.0],
        [0.0, 40.0, 0.0],
    ];
    m.add_face(within, &corners, &[]).expect("a face");
}

/// A square in a definition that places itself once, placed by the model:
/// the content of the probe `p12-self`.
pub fn self_placing(release: Release) -> Vec<u8> {
    let mut m = Model::new();
    let d = m
        .add_definition("Probe", DefinitionKind::Component)
        .expect("a definition");
    square(&mut m, Entities::Definition(d));
    m.add_instance(Entities::Root, d, Transform::IDENTITY)
        .expect("a placement");
    m.add_instance(Entities::Definition(d), d, step(1))
        .expect("a placement in itself");
    write(&m, release)
}

/// [`FAN_DEFINITIONS`] definitions, each placing the next
/// [`FAN_PLACEMENTS`] times; the last holds a square, the model places the
/// first.
pub fn fan_out(release: Release) -> Vec<u8> {
    let mut m = Model::new();
    let definitions: Vec<DefinitionId> = (0..FAN_DEFINITIONS)
        .map(|k| {
            m.add_definition(&format!("F{k}"), DefinitionKind::Component)
                .expect("a definition")
        })
        .collect();
    square(
        &mut m,
        Entities::Definition(definitions[FAN_DEFINITIONS - 1]),
    );
    for pair in definitions.windows(2) {
        for k in 0..FAN_PLACEMENTS {
            m.add_instance(Entities::Definition(pair[0]), pair[1], step(k))
                .expect("a placement");
        }
    }
    m.add_instance(Entities::Root, definitions[0], Transform::IDENTITY)
        .expect("a placement");
    write(&m, release)
}

/// `count` placements of one definition with a name of `length` letters, in
/// the archive container.
pub fn named_often(count: usize, length: usize) -> Vec<u8> {
    let mut m = Model::new();
    let d = m
        .add_definition(&"n".repeat(length), DefinitionKind::Component)
        .expect("a definition");
    square(&mut m, Entities::Definition(d));
    for k in 0..count {
        m.add_instance(Entities::Root, d, step(k))
            .expect("a placement");
    }
    write(&m, Release::R2027)
}

/// One face of [`BIG_FACE_EDGES`] edges whose long sides run side by side
/// at a slant, so that each overlaps every other on both axes and none
/// crosses: the check for crossing edges is quadratic on it.
pub fn big_face() -> Vec<u8> {
    let teeth = (BIG_FACE_EDGES - 2) / 2;
    let long = 1.0e5;
    let mut points = Vec::new();
    for k in 0..teeth {
        points.push([k as f64, 0.0, 0.0]);
        points.push([long + k as f64, long, 0.0]);
    }
    points.push([long + 2.0 * teeth as f64, -10.0, 0.0]);
    points.push([-10.0, -10.0, 0.0]);
    one_face(&points)
}

/// One face of [`BIG_CIRCLE_EDGES`] edges on a circle, where a sweep holds
/// about two edges open at a time.
pub fn big_circle() -> Vec<u8> {
    let n = BIG_CIRCLE_EDGES;
    let points: Vec<[f64; 3]> = (0..n)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            [1.0e5 * a.cos(), 1.0e5 * a.sin(), 0.0]
        })
        .collect();
    one_face(&points)
}

fn one_face(points: &[[f64; 3]]) -> Vec<u8> {
    let mut m = Model::new();
    m.add_face(Entities::Root, points, &[]).expect("the face");
    write(&m, Release::LATEST)
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |mut c, &b| {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = (c >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(c & 1));
        }
        c
    })
}

/// An archive of [`SHARED_ENTRIES`] directory entries that all point at one
/// deflated stream of [`SHARED_INFLATED`] zeros.
pub fn shared_stream() -> Vec<u8> {
    let start = TEMPLATE
        .windows(4)
        .position(|w| w == b"PK\x03\x04")
        .expect("the template is an archive");
    let zeros = vec![0u8; SHARED_INFLATED];
    let stream = miniz_oxide::deflate::compress_to_vec(&zeros, 9);
    let crc = crc32(&zeros).to_le_bytes();
    let packed = (stream.len() as u32).to_le_bytes();
    let size = (zeros.len() as u32).to_le_bytes();

    let mut out = TEMPLATE[..start].to_vec();
    out.extend(b"PK\x03\x04");
    out.extend([20, 0, 0, 0, 8, 0, 0, 0, 0, 0]);
    out.extend(crc);
    out.extend(packed);
    out.extend(size);
    out.extend([1, 0, 0, 0]);
    out.push(b'e');
    out.extend(&stream);

    let mut directory = Vec::new();
    for k in 0..SHARED_ENTRIES {
        let name = if k == 0 {
            "model.dat".to_string()
        } else {
            format!("{k:x}")
        };
        directory.extend(b"PK\x01\x02");
        directory.extend([20, 0, 20, 0, 0, 0, 8, 0, 0, 0, 0, 0]);
        directory.extend(crc);
        directory.extend(packed);
        directory.extend(size);
        directory.extend((name.len() as u16).to_le_bytes());
        // Extra and comment lengths, disk, attributes and the offset of the
        // one local header, all zero.
        directory.extend([0; 16]);
        directory.extend(name.as_bytes());
    }
    let offset = (out.len() - start) as u32;
    let count = (SHARED_ENTRIES as u16).to_le_bytes();
    out.extend(&directory);
    out.extend(b"PK\x05\x06");
    out.extend([0, 0, 0, 0]);
    out.extend(count);
    out.extend(count);
    out.extend((directory.len() as u32).to_le_bytes());
    out.extend(offset.to_le_bytes());
    out.extend([0, 0]);
    out
}

/// A 2027 corpus file as it is.
pub fn many_inflations() -> Vec<u8> {
    TEMPLATE.to_vec()
}

// ------------------------------------------------------------------ groups

/// `levels` groups, each inside the one before, a square in the innermost.
pub fn deep_groups(levels: usize, release: Release) -> Vec<u8> {
    let mut m = Model::new();
    let mut within = Entities::Root;
    for _ in 0..levels {
        let (definition, _) = m
            .add_group(within, "", Transform::IDENTITY)
            .expect("a group");
        within = Entities::Definition(definition);
    }
    square(&mut m, within);
    write(&m, release)
}

// ------------------------------------------------------------------ arrays

/// An integer inside `levels` arrays.
pub fn nested_array(levels: usize) -> Value {
    let mut v = Value::Int(7);
    for _ in 0..levels {
        v = Value::Array(vec![v]);
    }
    v
}

fn with_dictionary(d: Dictionary) -> Model {
    let mut m = Model::new();
    m.set_attributes(OwnerId::Model, vec![d])
        .expect("dictionaries");
    m
}

fn array_dictionary(levels: usize) -> Dictionary {
    let mut d = Dictionary::new("a");
    d.entries = vec![("v".to_string(), nested_array(levels))];
    d
}

/// One level of an array in a stream file: the type and a count of one.
const STREAM_ARRAY: [u8; 5] = [0x0b, 1, 0, 0, 0];

/// A 2017 file with a value inside `levels` arrays. The writer leaves out
/// arrays past 8 levels, so those are patched in.
pub fn deep_array_stream(levels: usize) -> Vec<u8> {
    let written = levels.min(8);
    let mut d = write(&with_dictionary(array_dictionary(written)), Release::R2017);
    let run = STREAM_ARRAY.repeat(written);
    let at = d
        .windows(run.len())
        .position(|w| w == run)
        .expect("the arrays as written");
    let more = STREAM_ARRAY.repeat(levels - written);
    d.splice(at..at, more);
    d
}

/// A 2027 file with a value inside `levels` arrays; the writer has no cap.
pub fn deep_array_archive(levels: usize) -> Vec<u8> {
    write(&with_dictionary(array_dictionary(levels)), Release::R2027)
}

// ------------------------------------------------------------ dictionaries

/// `levels` dictionaries, each inside the one before.
pub fn dictionary_chain(levels: usize) -> Dictionary {
    let mut d = Dictionary::new("d");
    d.entries = vec![("k".to_string(), Value::Int(1))];
    for _ in 1..levels {
        let mut up = Dictionary::new("d");
        up.children.push(d);
        d = up;
    }
    d
}

/// A 2017 file whose model holds `levels` nested dictionaries, at least 3.
///
/// The writer stops at 17, so the file of 3 levels is patched with the
/// bytes a fourth level adds, repeated. Each level adds two objects, so the
/// back references after the nesting move by two for each.
pub fn deep_dictionary_stream(levels: usize) -> Vec<u8> {
    patch_stream_chain(levels, |n| {
        write(&with_dictionary(dictionary_chain(n)), Release::R2017)
    })
}

/// [`deep_dictionary_stream`] with the dictionaries on a face, and bytes
/// after the last record, so that the grammar refuses the file and the walk
/// reads it.
pub fn deep_face_dictionary_refused(levels: usize) -> Vec<u8> {
    let file = patch_stream_chain(levels, |n| {
        let mut m = Model::new();
        let corners = [[0.0; 3], [40.0, 0.0, 0.0], [40.0, 40.0, 0.0]];
        let face = m.add_face(Entities::Root, &corners, &[]).expect("a face");
        m.set_attributes(OwnerId::Face(face), vec![dictionary_chain(n)])
            .expect("dictionaries");
        write(&m, Release::R2017)
    });
    refused(file)
}

/// A stream file the grammar refuses and the walk still reads: whole, with
/// bytes after its last record.
pub fn refused(mut file: Vec<u8>) -> Vec<u8> {
    file.extend([0; 2048]);
    file
}

fn patch_stream_chain(levels: usize, of: impl Fn(usize) -> Vec<u8>) -> Vec<u8> {
    let (three, four) = (of(3), of(4));
    let extra = levels.checked_sub(3).expect("at least three levels");
    // The opening of a level: two class references and a null pointer.
    const OPEN: usize = 7;
    let open_at = first_difference(&three, &four);
    let open = &four[open_at..open_at + OPEN];
    let close_at = open_at + first_difference(&three[open_at..], &four[open_at + OPEN..]);
    let close_len = four.len() - three.len() - OPEN;
    let close = &four[close_at + OPEN..close_at + OPEN + close_len];

    let mut tail = three[close_at..].to_vec();
    let after = &four[close_at + OPEN + close_len..];
    assert_eq!(tail.len(), after.len(), "the levels align");
    let mut moved = 0;
    for k in 0..tail.len() {
        if three[close_at + k] != after[k] {
            let old = u16::from_le_bytes([tail[k], tail[k + 1]]);
            assert_eq!(after[k], old.wrapping_add(2) as u8, "a back reference");
            let new = u16::try_from(usize::from(old) + 2 * extra).expect("a short reference");
            tail[k..k + 2].copy_from_slice(&new.to_le_bytes());
            moved += 1;
        }
    }
    assert!(moved < 16, "only back references differ: {moved}");

    let mut out = three[..open_at].to_vec();
    for _ in 0..extra {
        out.extend_from_slice(open);
    }
    out.extend_from_slice(&three[open_at..close_at]);
    for _ in 0..extra {
        out.extend_from_slice(close);
    }
    out.extend(tail);
    out
}

fn first_difference(a: &[u8], b: &[u8]) -> usize {
    a.iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .expect("the files differ")
}

/// The first record `tag` of the tree, depth first.
fn find(r: &Record, tag: u16) -> Option<&Record> {
    if r.tag == tag {
        return Some(r);
    }
    r.children().iter().find_map(|k| find(k, tag))
}

fn find_mut(r: &mut Record, tag: u16) -> Option<&mut Record> {
    if r.tag == tag {
        return Some(r);
    }
    match &mut r.body {
        Body::Kids(kids) => kids.iter_mut().find_map(|k| find_mut(k, tag)),
        Body::Leaf(_) => None,
    }
}

/// Rewrite `model.dat` of an archive file.
fn patch_tree(file: &[u8], patch: impl FnOnce(&mut Record)) -> Vec<u8> {
    let mut doc = ArchiveDocument::open(file).expect("the written file opens");
    let mut tree = doc.tree().expect("its tree");
    patch(&mut tree);
    doc.set_tree(&tree);
    doc.write().expect("writing the patched archive")
}

/// The records that tile `data`, as tag and payload.
fn split(mut data: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let mut out = Vec::new();
    while !data.is_empty() {
        let tag = u16::from_le_bytes([data[0], data[1]]);
        let len = u32::from_le_bytes([data[2], data[3], data[4], data[5]]) as usize;
        out.push((tag, data[6..6 + len].to_vec()));
        data = &data[6 + len..];
    }
    out
}

/// `levels` copies of the record `one`, each holding the one before in its
/// child `nest`, whose payload `block` makes. The nesting is built as bytes,
/// so no record tree is as deep as it.
fn chain_records(
    one: &Record,
    nest: u16,
    levels: usize,
    block: impl Fn(Record) -> Vec<u8>,
) -> Record {
    let slot = one
        .children()
        .iter()
        .position(|k| k.tag == nest)
        .expect("the record's place for nesting");
    let mut inner = one.clone();
    for _ in 1..levels {
        let mut up = one.clone();
        if let Body::Kids(kids) = &mut up.body {
            kids[slot] = Record::leaf(nest, block(inner));
        }
        inner = up;
    }
    inner
}

/// The first record `tag` whose child `name_tag` is `name`.
fn find_named<'a>(
    r: &'a mut Record,
    tag: u16,
    name_tag: u16,
    name: &[u8],
) -> Option<&'a mut Record> {
    let named = r.tag == tag
        && r.children()
            .iter()
            .any(|k| k.tag == name_tag && matches!(&k.body, Body::Leaf(b) if b == name));
    if named {
        return Some(r);
    }
    match &mut r.body {
        Body::Kids(kids) => kids
            .iter_mut()
            .find_map(|k| find_named(k, tag, name_tag, name)),
        Body::Leaf(_) => None,
    }
}

/// A 2027 file whose model holds `levels` nested dictionaries. The writer
/// stops at 17; the records are nested by patching.
pub fn deep_dictionary_archive(levels: usize) -> Vec<u8> {
    let file = write(&with_dictionary(dictionary_chain(1)), Release::R2027);
    patch_tree(&file, |tree| {
        let at = find_named(tree, 0x36B3, 0x36B4, b"d").expect("the dictionary");
        *at = chain_records(at, 0x36B0, levels, |d| {
            let set = Record::kids(0x36B2, vec![d]);
            let root = Record::kids(0x36B1, vec![set]);
            let attributes = Record::kids(0x05DD, vec![root]);
            Record::kids(0x05DC, vec![attributes]).to_bytes()
        });
    })
}

/// A 2027 file whose `model.dat` ends in a chain of `levels` container
/// records, one inside the other.
pub fn deep_record(levels: usize) -> Vec<u8> {
    let file = write(&Model::new(), Release::R2027);
    let mut chain = Vec::new();
    for _ in 0..levels {
        let mut up = 0x7B0C_u16.to_le_bytes().to_vec();
        up.extend((chain.len() as u32).to_le_bytes());
        up.extend(&chain);
        chain = up;
    }
    let mut doc = ArchiveDocument::open(&file).expect("the written file opens");
    let dat = doc.entry("model.dat").expect("model.dat");
    // The chain goes at the end of the root record, whose length grows.
    let mut patched = dat.to_vec();
    patched.extend(&chain);
    let len = (patched.len() - 6) as u32;
    patched[2..6].copy_from_slice(&len.to_le_bytes());
    doc.set_entry("model.dat", patched);
    doc.write().expect("writing the patched archive")
}

/// A 2027 file with `levels` layer folders, each inside the one before. The
/// API stops at 64; the records are nested by patching.
pub fn deep_folders(levels: usize) -> Vec<u8> {
    let mut m = Model::new();
    m.add_layer_folder("F", None).expect("a folder");
    let file = write(&m, Release::R2027);
    patch_tree(&file, |tree| {
        // The root folder holds the folders of the top level as bytes.
        let root = find_mut(tree, 0x3E80).expect("the root folder");
        let Body::Kids(kids) = &mut root.body else {
            panic!("the root folder is a container");
        };
        let slot = kids
            .iter_mut()
            .find(|k| k.tag == 0x3E83)
            .expect("the folders below the root");
        let Body::Leaf(below) = &slot.body else {
            panic!("the folders below the root are bytes");
        };
        let (tag, payload) = split(below).remove(0);
        let folder = Record::kids(
            tag,
            split(&payload)
                .into_iter()
                .map(|(t, p)| Record::leaf(t, p))
                .collect(),
        );
        let chain = chain_records(&folder, 0x3E83, levels, |f| f.to_bytes());
        *slot = Record::leaf(0x3E83, chain.to_bytes());
    })
}

/// Whether the tree of an archive file holds the record `tag`.
pub fn has_record(file: &[u8], tag: u16) -> bool {
    let mut doc = ArchiveDocument::open(file).expect("opens");
    find(&doc.tree().expect("a tree"), tag).is_some()
}

/// A 2027 file whose material XML nests `levels` elements inside
/// `mat:material`, itself the second element.
pub fn deep_material_xml(levels: usize) -> Vec<u8> {
    let mut m = Model::new();
    let material = m
        .add_material("m", Color::new(1, 2, 3, 255))
        .expect("a material");
    m.set_attributes(OwnerId::Material(material), vec![dictionary_chain(2)])
        .expect("dictionaries");
    let file = write(&m, Release::R2027);
    let mut doc = ArchiveDocument::open(&file).expect("the written file opens");
    let name = "materials/m/material.xml";
    let xml = String::from_utf8(doc.entry(name).expect("the material").to_vec()).expect("UTF-8");
    let end = xml.rfind("</mat:material>").expect("the material element");
    let mut patched = xml[..end].to_string();
    patched.push_str(&"<x>".repeat(levels));
    patched.push_str(&"</x>".repeat(levels));
    patched.push_str(&xml[end..]);
    doc.set_entry(name, patched.into_bytes());
    doc.write().expect("writing the patched archive")
}

// ------------------------------------------- shared records of stream files

/// The string record of `text` (§2.1).
fn stream_text(text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut out = vec![0xFF, 0xFE, 0xFF];
    if units.len() < 0xFF {
        out.push(units.len() as u8);
    } else {
        out.extend([0xFF; 3]);
        out.extend((units.len() as u32).to_le_bytes());
    }
    out.extend(units.iter().flat_map(|u| u.to_le_bytes()));
    out
}

fn u16_at(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([d[at], d[at + 1]])
}

/// Where `wanted` starts in `d`, from `from` on.
fn position(d: &[u8], from: usize, wanted: &[u8]) -> usize {
    let mut runs = d[from..].windows(wanted.len());
    from + runs.position(|w| w == wanted).expect("the bytes")
}

/// `one`, the bytes after a list, with every reference to an object after
/// the list moved by `by` slots. `more` holds the same bytes in a file whose
/// list takes `step` more slots, which shows where those references are. The
/// two files' identifiers differ too, and stay as `one` holds them.
fn moved(one: &[u8], more: &[u8], step: u16, by: usize) -> Vec<u8> {
    assert_eq!(one.len(), more.len(), "the rest aligns");
    let by = u16::try_from(by).expect("a short reference");
    let mut out = one.to_vec();
    let mut k = 0;
    while k < one.len() {
        let old = u16::from_le_bytes([one[k], *one.get(k + 1).unwrap_or(&0)]);
        if one[k] == more[k] || u16_at(more, k) != old.wrapping_add(step) {
            k += 1;
            continue;
        }
        out[k..k + 2].copy_from_slice(&(old + by).to_le_bytes());
        k += 2;
    }
    out
}

/// Where the list of the first class of `declared` starts in both files, where
/// the first element of it ends, and the tag of the second element in `two`.
/// `one` holds a list of one element, which declares the classes, and `two`
/// the same list with a second.
fn second_of(one: &[u8], two: &[u8], declared: &[&str]) -> (usize, usize, u16) {
    let mut class = (declared[0].len() as u16).to_le_bytes().to_vec();
    class.extend(declared[0].as_bytes());
    // A list is a count and its elements; a class is declared by a tag, a
    // schema and its name.
    let list = position(one, 0, &class) - 4 - 4;
    assert_eq!((one[list], two[list]), (1, 2), "the count of the list");
    let extra: usize = declared.iter().map(|name| 4 + name.len()).sum();
    let end = list + 4 + (two.len() - one.len()) + extra;
    let tag = u16_at(two, end);
    assert!(tag & 0x8000 != 0, "an element of a class already named");
    (list, end, tag)
}

/// A 2020 file with a chain of `levels` layer folders, each holding the one
/// written before it by a reference. No record lies inside another but the
/// first folder's, so the depth is in the references alone. See
/// [`folder_chain`].
pub fn deep_folders_stream(levels: usize) -> Vec<u8> {
    folder_chain(levels, 1)
}

/// The chain of [`deep_folders_stream`] with each folder naming the one
/// before it twice: `2^levels` places for `levels` records.
pub fn folder_fan_out(levels: usize) -> Vec<u8> {
    folder_chain(levels, 2)
}

/// A 2020 file with a chain of `levels` layer folders, each naming the one
/// written before it `times` times.
///
/// The first folder, `E`, holds them in its layer list, where a reader finds
/// no layer; the second entry of the model's list names the last of them.
fn folder_chain(levels: usize, times: u32) -> Vec<u8> {
    let of = |names: &[&str]| {
        let mut m = Model::new();
        for name in names {
            m.add_layer_folder(name, None).expect("a folder");
        }
        write(&m, Release::R2020)
    };
    let (one, two) = (of(&["E"]), of(&["E", "F"]));
    // The model's list: a count, then `E`, the first of its class.
    let class = position(&one, 0, b"CLayerGroup");
    let list = class - 6 - 4;
    assert_eq!((one[list], two[list]), (1, 2), "the count of the list");
    // After its name: no folders, no layers, not hidden.
    let layers = position(&one, class, &stream_text("E")) + stream_text("E").len() + 4;
    let end = layers + 4 + 1;
    let tag = u16_at(&two, end);
    assert!(tag & 0x8000 != 0, "a folder of a class already named");
    // `E` follows its class in the slots, and the chain follows `E`.
    let first = (tag & 0x7FFF) + 2;
    let last = first + u16::try_from(levels).expect("a short reference") - 1;

    let mut out = one[..layers].to_vec();
    out[list] = 2;
    out.extend((levels as u32).to_le_bytes());
    for slot in first..=last {
        out.extend(tag.to_le_bytes());
        // No attributes and no persistent id.
        out.extend([0; 3]);
        out.extend(stream_text(""));
        let times = if slot > first { times } else { 0 };
        out.extend(times.to_le_bytes());
        for _ in 0..times {
            out.extend((slot - 1).to_le_bytes());
        }
        out.extend([0; 4 + 1]);
    }
    out.push(one[layers + 4]);
    out.extend(last.to_le_bytes());
    let rest = &two[two.len() - (one.len() - end)..];
    out.extend(moved(&one[end..], rest, 1, levels));
    out
}

/// The definitions and the letters of the [`shared_layer`] file that took
/// 7.8 GB to read.
pub const SHARED_LAYER: (usize, usize) = (8_000, 500_000);

/// A 2017 file of `definitions` empty definitions more than the first, each
/// naming the first one's copy of `Layer0` as its own. The copy holds a text
/// of `letters` letters that no layer of a real file holds.
pub fn shared_layer(definitions: usize, letters: usize) -> Vec<u8> {
    let of = |names: &[&str]| {
        let mut m = Model::new();
        for name in names {
            m.add_definition(name, DefinitionKind::Component)
                .expect("a definition");
        }
        write(&m, Release::R2017)
    };
    let (one, two) = (of(&["D"]), of(&["D", "E"]));
    let (list, end, tag) = second_of(&one, &two, &["CComponentDefinition", "CThumbnail"]);
    // The first definition follows its class, and its layer follows it.
    let layer = (tag & 0x7FFF) + 2;
    // The layer's name, a byte, a word, the second persistent id (a mask of
    // the bytes that follow) and the text.
    let name = position(&one, list, &stream_text("Layer0"));
    let mask = name + stream_text("Layer0").len() + 3;
    let text = mask + 1 + one[mask].count_ones() as usize;
    assert_eq!(one[text..text + 3], [0xFF, 0xFE, 0xFF], "a string record");
    let after = text + 4 + 2 * usize::from(one[text + 3]);

    let mut definition = tag.to_le_bytes().to_vec();
    // No attributes, no persistent id; the drawing base; no materials; the
    // attributes and the persistent id of the layer list.
    definition.extend([0; 3 + 10 + 3 + 4 + 2 + 3]);
    definition.extend(1u32.to_le_bytes());
    definition.extend(layer.to_le_bytes());
    // No active layer, definitions, entities, relationships, active section
    // or identifier.
    definition.extend([0; 2 + 4 + 4 + 4 + 2 + 16]);
    // The name, the description and the source.
    definition.extend(stream_text("").repeat(3));
    // The time, the middle and no thumbnail.
    definition.extend([0; 4 + 43 + 2]);

    let mut out = one[..text].to_vec();
    out[list..list + 4].copy_from_slice(&(definitions as u32 + 1).to_le_bytes());
    out.extend(stream_text(&"x".repeat(letters)));
    out.extend(&one[after..end]);
    out.extend(definition.repeat(definitions));
    let rest = &two[two.len() - (one.len() - end)..];
    // A definition, its layer, its thumbnail and the thumbnail's camera.
    out.extend(moved(&one[end..], rest, 4, definitions));
    out
}

/// A 2017 file whose list of scenes names its one scene `more` times again.
/// The city of the scene's shadow settings has `letters` letters.
pub fn shared_scene(more: usize, letters: usize) -> Vec<u8> {
    let of = |names: &[&str]| {
        let mut m = Model::new();
        for name in names {
            let scene = m.add_scene(name).expect("a scene");
            let shadows = ShadowInfo {
                city: "x".repeat(letters),
                ..Default::default()
            };
            let mut scene = m.scene_mut(scene).expect("the scene");
            scene.set_shadows(Some(shadows)).expect("shadows");
        }
        write(&m, Release::R2017)
    };
    let (one, two) = (of(&["S"]), of(&["S", "T"]));
    let (list, end, tag) = second_of(&one, &two, &["CViewPage"]);
    // The scene follows its class.
    let scene = (tag & 0x7FFF) + 1;
    let mut out = one[..end].to_vec();
    out[list..list + 4].copy_from_slice(&(more as u32 + 1).to_le_bytes());
    out.extend(scene.to_le_bytes().repeat(more));
    out.extend(&one[end..]);
    out
}

/// A 2017 file whose list of layers names its one layer `more` times again.
/// The layer holds a text of `letters` letters where every layer SketchUp
/// writes holds an empty one, which the model carries as a constant.
pub fn shared_layer_text(more: usize, letters: usize) -> Vec<u8> {
    let one = write(&Model::new(), Release::R2017);
    let class = position(&one, 0, b"\x06\0CLayer") + 2 + 6;
    let list = class - 12 - 4;
    assert_eq!(one[list], 1, "the count of the list");
    let after_id = |mask: usize| mask + 1 + one[mask].count_ones() as usize;
    let after_text = |text: usize| {
        assert_eq!(one[text..text + 3], [0xFF, 0xFE, 0xFF], "a string record");
        text + 4 + 2 * usize::from(one[text + 3])
    };
    // The attributes, the persistent id and the name; a byte, a word, the
    // second persistent id and a text; two bytes and the color.
    let name = after_id(class + 2);
    let internal = after_id(after_text(name) + 3);
    let text = after_text(internal) + 2 + 4;
    let after = after_text(text);
    // Two words, a number, a byte and a word. The active layer follows.
    let end = after + 4 + 4 + 8 + 1 + 4;
    let layer = u16_at(&one, end);
    let mut out = one[..text].to_vec();
    out[list..list + 4].copy_from_slice(&(more as u32 + 1).to_le_bytes());
    out.extend(stream_text(&"x".repeat(letters)));
    out.extend(&one[after..end]);
    out.extend(layer.to_le_bytes().repeat(more));
    out.extend(&one[end..]);
    out
}

/// A 2017 file, refused by the grammar, whose definitions overlap for the
/// walk, which takes a definition to hold the slots up to those of the next
/// one listed.
///
/// One definition holds `inner` definitions and then `points` guide points.
/// The list names each of the inner ones, and after each the definition that
/// follows the points, so that every one of them reaches over all the points.
pub fn overlapping_definitions(inner: usize, points: usize) -> Vec<u8> {
    overlapping(inner, inner, |class, _| {
        // The class, then the points.
        let mut entities = vec![0xFF, 0xFF, 0, 0, 18, 0];
        entities.extend(b"CConstructionPoint");
        for k in 0..points {
            if k > 0 {
                entities.extend((0x8000 | class).to_le_bytes());
            }
            // No attributes and no persistent id, the drawing base, two
            // points and a byte.
            entities.extend([0; 3 + 10 + 48 + 1]);
        }
        (entities, points)
    })
}

/// The file of [`overlapping_definitions`] with one inner definition, listed
/// `times` times, that each time reaches over a placed image with a name of
/// `letters` letters.
pub fn overlapping_image(times: usize, letters: usize) -> Vec<u8> {
    overlapping(1, times, |_, inner| {
        let mut entities = vec![0xFF, 0xFF, 1, 0, 6, 0];
        entities.extend(b"CImage");
        // No attributes and no persistent id, the drawing base, the
        // definition placed, the transform, the name and the identifier.
        entities.extend([0; 3 + 10]);
        entities.extend(inner.to_le_bytes());
        entities.extend([0; 13 * 8]);
        entities.extend(stream_text(&"i".repeat(letters)));
        entities.extend([0; 16]);
        (entities, 1)
    })
}

/// The file of [`overlapping_definitions`], its list `listings` pairs long.
/// `held` gives what follows the inner definitions, entities of one class
/// that it names first, and their number, from the slots of the class and of
/// the first inner definition.
fn overlapping(
    inner: usize,
    listings: usize,
    held: impl Fn(u16, u16) -> (Vec<u8>, usize),
) -> Vec<u8> {
    let of = |names: &[&str]| {
        let mut m = Model::new();
        for name in names {
            m.add_definition(name, DefinitionKind::Component)
                .expect("a definition");
        }
        write(&m, Release::R2017)
    };
    let (one, two) = (of(&["D"]), of(&["D", "E"]));
    let (list, end, tag) = second_of(&one, &two, &["CComponentDefinition", "CThumbnail"]);
    let block = &two[end..end + two.len() - one.len()];
    // The first definition follows its class; then its layer, the class of
    // its thumbnail, the thumbnail and its camera. A definition of classes
    // already named takes four slots, its layer the second.
    const SLOTS: usize = 4;
    let first = usize::from(tag & 0x7FFF) + 1 + 5;
    let slot = |s: usize| u16::try_from(s).expect("a short reference").to_le_bytes();
    // The active layer, then the counts of the definitions, the entities and
    // the relationships, and no active section.
    let mut wanted = slot(first + 1).to_vec();
    wanted.extend([0; 4 + 4 + 4 + 2]);
    let active = position(block, 0, &wanted);
    let definition = |at: usize, held: usize, entities: &[u8]| {
        let mut out = block[..active].to_vec();
        out.extend(slot(at + 1));
        out.extend([0; 4]);
        out.extend((held as u32).to_le_bytes());
        out.extend(entities);
        out.extend(&block[active + 2 + 4 + 4..]);
        out
    };
    let inside = |k: usize| first + 2 + SLOTS * k;
    let mut entities = Vec::new();
    for k in 0..inner {
        entities.extend(definition(inside(k), 0, &[]));
    }
    let class = inside(inner);
    let short = |s: usize| u16::try_from(s).expect("a short reference");
    let (more, count) = held(short(class), short(inside(0)));
    entities.extend(more);
    let last = class + 1 + count + 2;
    let slots = last + SLOTS - first;

    let mut out = one[..end].to_vec();
    out[list..list + 4].copy_from_slice(&(2 * listings as u32 + 2).to_le_bytes());
    out.extend(definition(first, inner + count, &entities));
    for k in 0..listings {
        out.extend(slot(inside(k % inner)));
        if k == 0 {
            out.extend(definition(last, 0, &[]));
        } else {
            out.extend(slot(last));
        }
    }
    let rest = &two[two.len() - (one.len() - end)..];
    out.extend(moved(&one[end..], rest, SLOTS as u16, slots));
    refused(out)
}

/// A 2017 file, refused by the grammar, whose model lists one text inside
/// `levels` others, each in the instance path of the one around it. Of the
/// nestings the walk reads this one takes the most stack.
pub fn deep_texts_refused(levels: usize) -> Vec<u8> {
    let of = |points: usize| {
        let mut m = Model::new();
        for _ in 0..points {
            m.add_guide_point(Entities::Root, [1.0; 3])
                .expect("a guide point");
        }
        write(&m, Release::R2017)
    };
    let (one, two) = (of(1), of(2));
    let (list, _, tag) = second_of(&one, &two, &["CConstructionPoint"]);
    // The text is of the first class the list declares.
    let mut out = one[..list + 4].to_vec();
    out.extend([0xFF, 0xFF, 9, 0, 5, 0]);
    out.extend(b"CText");
    // No attributes and no persistent id, the drawing base, no font; the
    // position, the anchor's kind, a number and its point, no entity and no
    // second one; a path of one.
    let mut open = vec![0; 3 + 10 + 2 + 16 + 8 + 24 + 4];
    open.extend(1u32.to_le_bytes());
    out.extend(&open);
    for _ in 0..levels {
        out.extend(tag.to_le_bytes());
        out.extend(&open);
    }
    refused(out)
}

// ------------------------------------------------------- repeated values

/// Give `patch` the container record of each definition, in file order.
fn patch_containers(file: &[u8], mut patch: impl FnMut(usize, &mut Record)) -> Vec<u8> {
    fn each(r: &mut Record, k: &mut usize, patch: &mut dyn FnMut(usize, &mut Record)) {
        let definition = r.tag == 0x157C;
        let Body::Kids(kids) = &mut r.body else {
            return;
        };
        for kid in kids {
            if definition && kid.tag == 0x1388 {
                patch(*k, kid);
                *k += 1;
            } else {
                each(kid, k, patch);
            }
        }
    }
    patch_tree(file, |tree| each(tree, &mut 0, &mut patch))
}

/// `definitions` definitions of a 2027 file whose containers all have the id
/// of the first's, the only one with entities: what `fill` puts in it.
pub fn shared_container(definitions: usize, fill: impl FnOnce(&mut Model, Entities)) -> Vec<u8> {
    let mut m = Model::new();
    let ids: Vec<DefinitionId> = (0..definitions)
        .map(|k| {
            m.add_definition(&format!("D{k}"), DefinitionKind::Component)
                .expect("a definition")
        })
        .collect();
    fill(&mut m, Entities::Definition(ids[0]));
    let mut first = None;
    patch_containers(&write(&m, Release::R2027), |_, container| {
        let id = find_mut(container, 0x05DE).expect("the container's id");
        *id = first.get_or_insert_with(|| id.clone()).clone();
    })
}

/// The file of [`shared_container`] whose first container has a box of
/// `bytes` bytes.
pub fn shared_box(definitions: usize, bytes: usize) -> Vec<u8> {
    let file = shared_container(definitions, square);
    patch_containers(&file, |k, container| {
        if let (0, Body::Kids(kids)) = (k, &mut container.body) {
            kids.retain(|r| r.tag != 0x13A0);
            kids.push(Record::leaf(0x13A0, vec![0; bytes]));
        }
    })
}

/// The file of [`shared_container`] whose first container has one text, with
/// `bytes` bytes in the record `tag`, where every text SketchUp writes holds
/// one.
pub fn shared_text_record(definitions: usize, tag: u16, bytes: usize) -> Vec<u8> {
    let file = shared_container(definitions, |m, within| {
        m.add_text(within, "t", Anchor::None, TextData::default())
            .expect("a text");
    });
    patch_containers(&file, |k, container| {
        if k == 0 {
            *find_mut(container, tag).expect("the record") = Record::leaf(tag, vec![7; bytes]);
        }
    })
}

/// The file of [`shared_container`] whose first container has one text,
/// `content`, anchored to a vertex the file does not hold.
pub fn shared_dangling_text(definitions: usize, content: &str) -> Vec<u8> {
    let file = shared_container(definitions, |m, within| {
        m.add_text(within, content, Anchor::None, TextData::default())
            .expect("a text");
    });
    patch_containers(&file, |k, container| {
        if k == 0 {
            // The kind of an anchor on a vertex.
            *find_mut(container, 0x5209).expect("the anchor") = Record::u32(0x5209, 2);
        }
    })
}

/// The file of [`shared_container`] whose first container has `count`
/// relationships of entities it does not hold.
pub fn shared_relationships(definitions: usize, count: usize) -> Vec<u8> {
    let file = shared_container(definitions, square);
    patch_containers(&file, |k, container| {
        if k == 0 {
            let of = |k: usize| {
                let id = 1_000_000 + k as u64;
                let ends = vec![Record::narrow(0x639D, id), Record::narrow(0x639E, id)];
                Record::kids(0x639C, ends)
            };
            *find_mut(container, 0x63A0).expect("the relationships") =
                Record::kids(0x63A0, (0..count).map(of).collect());
        }
    })
}

/// A 2017 file of a style with a name of `letters` letters and `count` stroke
/// images.
pub fn many_strokes(count: usize, letters: usize) -> Vec<u8> {
    let mut raw = styled(&"s".repeat(letters));
    raw.styles[0].strokes = Some(Strokes {
        dropout_length: 0.0,
        fade_factor: 1.0,
        width: 1,
        halo: false,
        halo_length: 0,
        variants: count as u32,
        lengths: vec![1],
        images: vec![b"\x89PNG\r\n\x1a\n".to_vec(); count],
    });
    write(&Model::from_raw(raw), Release::R2017)
}

/// A 2027 file of `count` materials with a normal map in the folder of the
/// material `x`, beside an image whose name differs in case alone. Another
/// material, with a folder name of `letters` letters, holds the same map.
pub fn shared_slots(count: usize, letters: usize) -> Vec<u8> {
    let mut m = Model::new();
    let names = (0..count).map(|k| format!("u{k}"));
    let names: Vec<String> = ["x", "holder"]
        .map(String::from)
        .into_iter()
        .chain(names)
        .collect();
    for (k, name) in names.iter().enumerate() {
        let map = PbrTexture {
            path: if k == 0 { "./t.png" } else { "./T.png" }.into(),
            png: vec![0x89, b'P', b'N', b'G', (k > 0) as u8],
            ..PbrTexture::default()
        };
        let pbr = PbrMaterial {
            normal: Some(map),
            ..PbrMaterial::default()
        };
        let id = m.add_material(name, Color::new(1, 2, 3, 255));
        let mut material = m.material_mut(id.expect("a material")).expect("its id");
        material.set_pbr(Some(pbr)).expect("a normal map");
    }
    let folder = "f".repeat(letters);
    let file = patch_tree(&write(&m, Release::R2027), |tree| {
        fn rename(r: &mut Record, folder: &str) {
            if *r == Record::string(0x32CC, "holder") {
                *r = Record::string(0x32CC, folder);
            } else if let Body::Kids(kids) = &mut r.body {
                kids.iter_mut().for_each(|k| rename(k, folder));
            }
        }
        rename(tree, &folder);
    });
    let mut doc = ArchiveDocument::open(&file).expect("the written file opens");
    for name in &names[2..] {
        let xml = format!("materials/{name}/material.xml");
        let text = String::from_utf8(doc.entry(&xml).expect("the material").to_vec());
        let text = text.expect("UTF-8");
        let shared = text.replace("\"./T.png\"", "\"materials/x/T.png\"");
        assert_ne!(text, shared, "the path of the map");
        doc.set_entry(&xml, shared.into_bytes());
        assert!(doc.remove_entry(&format!("materials/{name}/T.png")));
    }
    for member in ["material.xml", "T.png"] {
        let held = format!("materials/holder/{member}");
        let bytes = doc.entry(&held).expect("the holder's").to_vec();
        assert!(doc.remove_entry(&held));
        if member == "T.png" {
            doc.set_entry("materials/x/T.png", bytes.clone());
        }
        doc.set_entry(&format!("materials/{folder}/{member}"), bytes);
    }
    doc.write().expect("writing the patched archive")
}

/// A 2027 file of `count` placements with one persistent id, the last of
/// them with a name of `letters` letters and the others without one.
pub fn shared_placement_name(count: usize, letters: usize) -> Vec<u8> {
    let mut m = Model::new();
    let d = m
        .add_definition("D", DefinitionKind::Component)
        .expect("a definition");
    square(&mut m, Entities::Definition(d));
    let mut last = None;
    for k in 0..count {
        let id = m.add_instance(Entities::Root, d, step(k));
        last = Some(id.expect("a placement"));
    }
    let last = last.expect("a placement");
    m.instance_mut(last)
        .expect("the placement")
        .set_name(&"n".repeat(letters))
        .expect("a name");
    fn each(r: &mut Record, of: &mut dyn FnMut(&mut Record)) {
        if r.tag == 0x1964 {
            of(r);
        } else if let Body::Kids(kids) = &mut r.body {
            kids.iter_mut().for_each(|k| each(k, of));
        }
    }
    let mut first = None;
    patch_tree(&write(&m, Release::R2027), |tree| {
        each(tree, &mut |r| {
            let id = find_mut(r, 0x05DE).expect("the placement's id");
            *id = first.get_or_insert_with(|| id.clone()).clone();
        });
    })
}

/// A PNG of one pixel.
const DOT: &[u8] = b"\x89PNG\x0d\x0a\x1a\x0a\x00\x00\x00\x0dIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x02\x00\x00\x00\x90wS\xde\x00\x00\x00\x0cIDATx\x9cc`db\x06\x00\x00\x0e\x00\x07\xd7o\xe4x\x00\x00\x00\x00IEND\xaeB`\x82";

/// A 2017 file of `count` materials with one image, the first of them with a
/// texture name of `letters` letters.
pub fn shared_texture(count: usize, letters: usize) -> Vec<u8> {
    let mut m = Model::new();
    for k in 0..count {
        m.add_textured_material(&format!("m{k}"), DOT.to_vec(), [1.0, 1.0])
            .expect("a material");
    }
    let mut raw = m.into_raw();
    for (k, material) in raw.materials.iter_mut().enumerate() {
        if let unstable::raw::Material::Textured { texture, .. } = material {
            let name = if k == 0 {
                "t".repeat(letters)
            } else {
                "t".into()
            };
            *texture = Some(format!("{name}.png"));
        }
    }
    write(&Model::from_raw(raw), Release::R2017)
}

/// A 2017 file of a style with `count` watermarks of one image, the first of
/// them with a name of `letters` letters.
pub fn shared_watermark(count: usize, letters: usize) -> Vec<u8> {
    let mut raw = styled("S");
    raw.styles[0].watermarks = (0..count)
        .map(|k| Watermark {
            name: match k {
                0 => "w".repeat(letters),
                _ => format!("w{k}"),
            },
            image_bytes: Some(DOT.to_vec()),
            ..Default::default()
        })
        .collect();
    write(&Model::from_raw(raw), Release::R2017)
}

/// A 2027 file of a style called `name` with `count` items with a value of a
/// type that a stream file has no place for.
pub fn style_items_left_out(count: usize, name: &str) -> Vec<u8> {
    let mut raw = styled(name);
    raw.styles[0].items = (0..count as u32)
        .map(|k| StyleItem {
            id: 100_000 + k,
            value: StyleValue::Other {
                kind: 6,
                text: "0.5".into(),
            },
        })
        .collect();
    write(&Model::from_raw(raw), Release::R2027)
}

/// A model of one style, called `name`.
fn styled(name: &str) -> unstable::raw::RawModel {
    let file = write(&Model::new(), Release::R2027);
    let mut raw = Model::parse(&file).expect("reads").into_raw();
    raw.styles.truncate(1);
    raw.active_style = Some(0);
    raw.styles[0].name = name.into();
    raw
}

/// A 2027 file of a scene called `name` that hides `count` entities the file
/// does not hold.
pub fn dangling_hidden(count: usize, name: &str) -> Vec<u8> {
    let mut m = Model::new();
    let point = m
        .add_guide_point(Entities::Root, [0.0; 3])
        .expect("a point");
    let scene = m.add_scene(name).expect("a scene");
    let mut raw = m.into_raw();
    let _ = (point, scene);
    raw.scenes[0].saved = SceneProperties(0x7F);
    raw.scenes[0].hidden_entities = vec![raw.geometry[0].guide_points[0].pid];
    patch_tree(&write(&Model::from_raw(raw), Release::R2027), |tree| {
        let hidden = find_mut(tree, 0x714B).expect("the hidden entities");
        let ids: Vec<u64> = (0..count as u64).map(|k| 1_000_000 + k).collect();
        *hidden = Record::id_list(0x714B, &ids);
    })
}

/// A 2027 file of `count` scenes that save the shadow settings and hold
/// none. The model's have a city of `letters` letters.
pub fn bare_scenes(count: usize, letters: usize) -> Vec<u8> {
    let mut m = Model::new();
    for k in 0..count {
        m.add_scene(&format!("S{k}")).expect("a scene");
    }
    let mut raw = m.into_raw();
    let shadows = raw.shadows.get_or_insert_with(Default::default);
    shadows.city = "c".repeat(letters);
    for s in &mut raw.scenes {
        s.saved = SceneProperties(0x7F);
        s.shadows = None;
    }
    write(&Model::from_raw(raw), Release::R2027)
}

/// A 2027 file with `count` directory entries more, of names no catalogue
/// has, that all point at one deflated stream of `inflated` zeros.
pub fn shared_unknown_entry(count: usize, inflated: usize) -> Vec<u8> {
    let file = write(&Model::new(), Release::R2027);
    let start = position(&file, 0, b"PK\x03\x04");
    let end = file
        .windows(4)
        .rposition(|w| w == b"PK\x05\x06")
        .expect("the end of the directory");
    let word = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().expect("four bytes"));
    let (held, length) = (u16_at(&file, end + 10), word(end + 12));
    let directory = end - length as usize;

    let zeros = vec![0u8; inflated];
    let stream = miniz_oxide::deflate::compress_to_vec(&zeros, 9);
    // The CRC, the packed size and the size.
    let mut sizes = crc32(&zeros).to_le_bytes().to_vec();
    sizes.extend((stream.len() as u32).to_le_bytes());
    sizes.extend((zeros.len() as u32).to_le_bytes());

    let mut out = file[..directory].to_vec();
    let local = (directory - start) as u32;
    out.extend(b"PK\x03\x04");
    out.extend([20, 0, 0, 0, 8, 0, 0, 0, 0, 0]);
    out.extend(&sizes);
    out.extend([5, 0, 0, 0]);
    out.extend(b"x0000");
    out.extend(&stream);
    let offset = (out.len() - start) as u32;
    out.extend(&file[directory..end]);
    for k in 0..count {
        out.extend(b"PK\x01\x02");
        out.extend([20, 0, 20, 0, 0, 0, 8, 0, 0, 0, 0, 0]);
        out.extend(&sizes);
        out.extend([5, 0]);
        out.extend([0; 12]);
        out.extend(local.to_le_bytes());
        out.extend(format!("x{k:04x}").as_bytes());
    }
    let length = (out.len() - start) as u32 - offset;
    out.extend(b"PK\x05\x06");
    out.extend([0; 4]);
    out.extend((held + count as u16).to_le_bytes().repeat(2));
    out.extend(length.to_le_bytes());
    out.extend(offset.to_le_bytes());
    out.extend([0, 0]);
    out
}

// --------------------------------------------------------------- committed

/// The generated files that are committed, by name.
pub fn committed() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("self-placing-2017", self_placing(Release::R2017)),
        ("self-placing-2027", self_placing(Release::R2027)),
        ("fan-out-2017", fan_out(Release::R2017)),
        ("fan-out-2027", fan_out(Release::R2027)),
        ("shared-stream", shared_stream()),
        ("deep-groups-64-2017", deep_groups(64, Release::R2017)),
        ("deep-groups-65-2017", deep_groups(65, Release::R2017)),
        ("deep-groups-64-2027", deep_groups(64, Release::R2027)),
        ("deep-groups-65-2027", deep_groups(65, Release::R2027)),
        ("deep-array-9-2017", deep_array_stream(9)),
        ("deep-array-10-2017", deep_array_stream(10)),
        ("deep-array-32-2027", deep_array_archive(32)),
        ("deep-array-33-2027", deep_array_archive(33)),
        ("deep-dictionary-17-2017", deep_dictionary_stream(17)),
        ("deep-dictionary-18-2017", deep_dictionary_stream(18)),
        ("deep-dictionary-17-2027", deep_dictionary_archive(17)),
        ("deep-dictionary-18-2027", deep_dictionary_archive(18)),
        ("deep-object-127-2017", deep_dictionary_stream(127)),
        ("deep-object-128-2017", deep_dictionary_stream(128)),
        ("deep-walker-199-2017", deep_face_dictionary_refused(199)),
        ("deep-walker-200-2017", deep_face_dictionary_refused(200)),
        ("deep-record-65-2027", deep_record(65)),
        ("deep-record-66-2027", deep_record(66)),
        ("deep-record-2000-2027", deep_record(2000)),
        ("deep-options-24-2027", deep_record(24)),
        ("deep-options-25-2027", deep_record(25)),
        ("deep-folders-64-2027", deep_folders(64)),
        ("deep-folders-65-2027", deep_folders(65)),
        ("deep-folders-64-2020", deep_folders_stream(64)),
        ("deep-folders-65-2020", deep_folders_stream(65)),
        ("deep-folders-2000-2020", deep_folders_stream(2000)),
        ("folder-fan-out-2020", folder_fan_out(64)),
        ("shared-layer-2017", shared_layer(200, 10_000)),
        ("shared-layer-text-2017", shared_layer_text(5_000, 10_000)),
        (
            "overlapping-definitions-2017",
            overlapping_definitions(30, 300),
        ),
        ("deep-texts-401-2017", deep_texts_refused(401)),
        ("shared-scene-2017", shared_scene(5_000, 10_000)),
        ("deep-matdict-78-2027", deep_material_xml(78)),
        ("deep-matdict-79-2027", deep_material_xml(79)),
        ("deep-matdict-100000-2027", deep_material_xml(100_000)),
    ]
}

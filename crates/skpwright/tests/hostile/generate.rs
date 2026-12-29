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
        ("deep-matdict-78-2027", deep_material_xml(78)),
        ("deep-matdict-79-2027", deep_material_xml(79)),
        ("deep-matdict-100000-2027", deep_material_xml(100_000)),
    ]
}

//! The differences named after the first collection run (design "After W1"
//! and "After the diagnosis"), each with a near miss that stays a loss. All
//! act in `compare` on leaves, or are read from a file edited here; no new
//! interface.
#![cfg(feature = "unstable")]

mod common;

#[path = "common/census.rs"]
mod census;

use census::*;
use common::corpus_bytes;
use skpwright::unstable::census::{leaves, IdMap, Leaf, LeafValue};
use skpwright::unstable::{ArchiveDocument, Body, Record};

fn read(rel: &str) -> Vec<Leaf> {
    leaves(&corpus_bytes(rel)).expect("leaves")
}

fn lost(source: &[Leaf], written: &[Leaf]) -> Vec<Difference> {
    compare(source, written, &IdMap::new(), &[])
        .into_iter()
        .filter(|d| d.class == Class::Loss)
        .collect()
}

#[track_caller]
fn no_loss(source: &[Leaf], written: &[Leaf], what: &str) {
    let d = lost(source, written);
    assert!(d.is_empty(), "{what}: {:#?}", &d[..d.len().min(5)]);
}

#[track_caller]
fn some_loss(source: &[Leaf], written: &[Leaf], what: &str) {
    assert!(
        !lost(source, written).is_empty(),
        "{what}: must still be a loss"
    );
}

fn leaf(path: &str, owner: Option<u32>, value: LeafValue) -> Leaf {
    Leaf {
        path: path.to_string(),
        owner,
        value,
    }
}

fn ids(v: &[u32]) -> LeafValue {
    LeafValue::Ids(v.to_vec())
}

fn at(l: &[Leaf], path: &str) -> usize {
    l.iter()
        .position(|x| x.path == path)
        .unwrap_or_else(|| panic!("no leaf {path}"))
}

fn first_id(l: &[Leaf], path: &str) -> u32 {
    match &l[at(l, path)].value {
        LeafValue::Ids(v) => v[0],
        other => panic!("{path}: {other:?}"),
    }
}

fn with(l: &[Leaf], i: usize, value: LeafValue) -> Vec<Leaf> {
    let mut out = l.to_vec();
    out[i].value = value;
    out
}

fn plus(l: &[Leaf], more: Leaf) -> Vec<Leaf> {
    let mut out = l.to_vec();
    out.push(more);
    out
}

/// An owner id no corpus file holds, in the range of the stand-ins.
const FAKE: u32 = 0x7abc_0000;

// ------------------------------------------------------------- B: rounding

fn one(path: &str, a: f64, b: f64) -> Class {
    let l = |v| [leaf(path, Some(7), LeafValue::Float(v))];
    let d = compare(&l(a), &l(b), &IdMap::new(), &[]);
    assert_eq!(d.len(), 1, "{path}: {d:?}");
    d[0].class
}

fn ulps(x: f64, n: u64) -> f64 {
    f64::from_bits(x.to_bits() + n)
}

/// The paths [`ROUNDING`] excuses. An entry is added only by a design
/// ruling: the readers keep the inches stored for every length held in
/// meters, so a rounding is a conversion to mend.
const RULED: [&str; 0] = [];

#[test]
fn rounding_is_excused_only_where_a_ruling_says_so() {
    assert_eq!(ROUNDING.paths, RULED);
}

/// A length held in meters is written as stored, and what is no length was
/// never converted: one unit in the last place is a loss on either.
#[test]
fn one_unit_in_the_last_place_is_a_loss() {
    let x = 39.37;
    for path in [
        "ArcCurve17.params[0]",
        "ArcCurve17.params[3]",
        "ArcCurve17.params[13]",
        "Camera17.body.eye[0]",
        "Camera17.body.height",
        "Dimension17.offset",
        "Dimension17.start.point[0]",
        "File17.axes.origin[1]",
        "File17.rendering.fog_start_m",
        "File17.rendering.fog_end_m",
        "Font17.tail.height",
        "GuideLine17.params[0]",
        "GuidePoint17.anchor[1]",
        "GuidePoint17.point[0]",
        "Polyline17.points[4]",
        "RadialDimension17.arc[0]",
        "RadialDimension17.arc[3]",
        "RadialDimension17.arc[13]",
        "Scene17.axes.origin[0]",
        "Scene17.axes.x[0]",
        "Scene17.rendering.fog_start_m",
        "Scene17.rendering.fog_end_m",
        "Text17.anchor.point[0]",
        "Text17.leader_offset[2]",
        "model.dat/01f4/01f6/1388/1397/4c2c/4c2d[0]",
        "model.dat/01f4/01f6/1388/1397/4c2c/4c2d[13]",
        "model.dat/01f4/01f6/1388/139d/7530/7531[0]",
        "model.dat/01f4/01fb/733c/7362[0]",
        "model.dat/01f4/01fb/733c/7363[0]",
        "model.dat/01f4/5bd0/5bd2[0]",
    ] {
        assert_eq!(one(path, x, ulps(x, 1)), Class::Loss, "{path}");
    }
}

/// The time an image was loaded is content: only a new image has the
/// clock's.
#[test]
fn a_changed_load_time_is_a_loss() {
    let l = |v| {
        [leaf(
            "model.dat/01f4/0203/2cec/2ced/2ee0/2ee3",
            Some(7),
            LeafValue::Int(v),
        )]
    };
    some_loss(&l(0), &l(5), "a stored 0 replaced");
}

// ------------------------------------------- added thumbnails and previews

/// `l` as a file that holds no object `id`: the references to it null, its
/// leaves and those of `also` gone.
fn without_object(l: &[Leaf], id: u32, also: &[u32]) -> Vec<Leaf> {
    l.iter()
        .filter(|x| x.owner != Some(id) && x.owner.is_none_or(|o| !also.contains(&o)))
        .map(|x| {
            let mut x = x.clone();
            if x.value == ids(&[id]) {
                x.value = ids(&[0]);
            }
            x
        })
        .collect()
}

#[test]
fn a_stream_thumbnail_or_preview_added_is_no_loss() {
    let l = read("2017/box.skp");
    for path in ["File17.thumbnail", "File17.preview"] {
        let held = without_object(&l, first_id(&l, path), &[]);
        assert!(held.len() < l.len(), "premise: {path} has leaves");
        no_loss(&held, &l, path);
        some_loss(&l, &held, "one the file held is lost");
    }
    let image = l
        .iter()
        .position(|x| x.path == "Dib.data" && x.owner == Some(first_id(&l, "File17.preview")))
        .expect("the preview's bytes");
    let changed = LeafValue::Bytes { len: 1, hash: 1 };
    some_loss(
        &l,
        &with(&l, image, changed),
        "one the file held is changed",
    );
}

#[test]
fn a_definition_thumbnail_added_is_no_loss_but_another_image_added_is() {
    let l = read("2017/box.skp");
    let thumb = l[at(&l, "Thumbnail.image")].owner.expect("an owner");
    let parts = [
        first_id(&l, "Thumbnail.camera"),
        first_id(&l, "Thumbnail.image"),
    ];
    assert!(
        l.iter()
            .any(|x| x.path == "Def17.thumbnail" && x.value == ids(&[thumb])),
        "premise: a definition holds it"
    );
    let held = without_object(&l, thumb, &parts);
    no_loss(&held, &l, "added");
    some_loss(&l, &held, "lost");

    let owner = Some(FAKE);
    let mut added = plus(&l, leaf("Material17.texture.image", None, ids(&[FAKE])));
    added.push(leaf(
        "Dib.data",
        owner,
        LeafValue::Bytes { len: 9, hash: 9 },
    ));
    some_loss(&l, &added, "a texture image added is not a thumbnail");
}

#[test]
fn an_archive_thumbnail_entry_or_record_added_is_no_loss() {
    let l = read("2027/attr-nested.skp");
    for path in [
        "meta/model_thumbnail.png",
        "meta/preview_thumbnail.png",
        "thumbnails/Chris.png",
        "meta/meta.dat/0064/0067/2328",
        "meta/meta.dat/0064/0068/2328",
    ] {
        let held: Vec<_> = l.iter().filter(|x| x.path != path).cloned().collect();
        assert!(held.len() < l.len(), "premise: {path}");
        no_loss(&held, &l, path);
        some_loss(&l, &held, "one the file held is lost");
    }
}

// --------------------------------------------- an empty 05dc added in root

const ROOT_05DC: &str = "model.dat/01f4/01f6/1388/07d0/05dc";

fn empty() -> LeafValue {
    // The FNV hash of no bytes.
    LeafValue::Bytes {
        len: 0,
        hash: 0xcbf2_9ce4_8422_2325,
    }
}

#[test]
fn an_empty_05dc_added_in_the_root_container_is_no_loss() {
    let l = read("2026/box.skp");
    let added = plus(&l, leaf(ROOT_05DC, None, empty()));
    no_loss(&l, &added, "added");
    some_loss(&added, &l, "one the file held is lost");
    let full = LeafValue::Bytes { len: 2, hash: 2 };
    some_loss(&l, &plus(&l, leaf(ROOT_05DC, None, full)), "not empty");
    for elsewhere in [
        "model.dat/01f4/01f9/1770/1771/157c/1388/07d0/05dc",
        "model.dat/01f4/01f6/1388/139e",
    ] {
        some_loss(&l, &plus(&l, leaf(elsewhere, None, empty())), elsewhere);
    }
}

// ------------------------------------------------ an empty against absent list

/// `2026/box.skp` with the first style's XML through `edit`.
fn styled(edit: impl FnOnce(&str) -> String) -> Vec<Leaf> {
    let mut doc = ArchiveDocument::open(&corpus_bytes("2026/box.skp")).unwrap();
    let name = "styles/[Architectural Design Style]/style.xml";
    let xml = String::from_utf8(doc.entry(name).expect("a style").to_vec()).unwrap();
    let new = edit(&xml);
    doc.set_entry(name, new.into_bytes());
    leaves(&doc.write().unwrap()).unwrap()
}

/// The range of the watermark item in a style document.
fn item(xml: &str) -> std::ops::Range<usize> {
    let a = xml.find("<sty:item id=\"5001\">").expect("item 5001");
    let b = a + xml[a..].find("</sty:item>").expect("its end") + "</sty:item>".len();
    a..b
}

/// The document with the watermark list holding `inner`, `count` of them.
fn list(xml: &str, count: u32, inner: &str) -> String {
    let r = item(xml);
    let old = &xml[r.clone()];
    let a = old.find("<n0:wmlist").expect("a list");
    let b = old.find("</n0:wmlist>").expect("its end") + "</n0:wmlist>".len();
    let new = format!(
        "{}<n0:wmlist count=\"{count}\"><n0:screenimages>{inner}</n0:screenimages></n0:wmlist>{}",
        &old[..a],
        &old[b..]
    );
    format!("{}{new}{}", &xml[..r.start], &xml[r.end..])
}

const MARKER: &str = "<n0:screenimage name=\"&lt;MODEL SPACE&gt;\"/>";

#[test]
fn an_empty_style_watermark_list_and_a_marker_or_no_item_are_one() {
    let real = styled(|x| x.to_string());
    let marker = styled(|x| list(x, 1, MARKER));
    let none = styled(|x| list(x, 0, ""));
    let absent = styled(|x| {
        let r = item(x);
        format!("{}{}", &x[..r.start], &x[r.end..])
    });
    no_loss(&marker, &none, "the marker alone written as an empty list");
    no_loss(&absent, &none, "no item written as an empty list");
    some_loss(&real, &none, "a watermark written as an empty list");
    some_loss(&real, &marker, "a watermark left out");
    some_loss(&real, &absent, "a list with a watermark left out");
    some_loss(&absent, &real, "a watermark added");
}

// --------------------------------------------------------------- entry names

const THUMB: &str = "thumbnails/Chris.png";

fn rename_record(r: &mut Record, from: &str, to: &str) -> bool {
    match &mut r.body {
        Body::Leaf(b) if b.as_slice() == from.as_bytes() => {
            *b = to.as_bytes().to_vec();
            true
        }
        Body::Leaf(_) => false,
        Body::Kids(k) => k.iter_mut().any(|k| rename_record(k, from, to)),
    }
}

#[test]
fn an_entry_renamed_with_its_reference_is_no_loss() {
    let bytes = corpus_bytes("2027/attr-nested.skp");
    let source = leaves(&bytes).unwrap();
    let renamed = |reference: bool| {
        let mut doc = ArchiveDocument::open(&bytes).unwrap();
        let data = doc.entry(THUMB).expect("premise").to_vec();
        assert!(doc.remove_entry(THUMB));
        doc.set_entry("thumbnails/Chris.0.png", data);
        if reference {
            let mut tree = doc.tree().unwrap();
            assert!(rename_record(&mut tree, THUMB, "thumbnails/Chris.0.png"));
            doc.set_tree(&tree);
        }
        leaves(&doc.write().unwrap()).unwrap()
    };
    no_loss(&source, &renamed(true), "renamed");
    some_loss(&source, &renamed(false), "the reference names nothing");
}

/// A texture entry and its reference renamed; every name a getter returns
/// is in the XML attributes `file_name` and `textureFilename`.
#[test]
fn a_texture_entry_is_free_to_be_renamed_only_while_names_and_bytes_hold() {
    const XML: &str = "materials/TextureWithAlpha/material.xml";
    const IMAGE: &str = "materials/TextureWithAlpha/TextureWithAlpha.png";
    const NEW: &str = "materials/TextureWithAlpha/x.png";
    let bytes = corpus_bytes("2026/png-texture.skp");
    let source = leaves(&bytes).unwrap();
    let renamed = |edit: fn(&str) -> String, spoil: bool| {
        let mut doc = ArchiveDocument::open(&bytes).unwrap();
        let mut data = doc.entry(IMAGE).expect("premise").to_vec();
        if spoil {
            *data.last_mut().unwrap() ^= 1;
        }
        assert!(doc.remove_entry(IMAGE));
        doc.set_entry(NEW, data);
        let xml = String::from_utf8(doc.entry(XML).unwrap().to_vec()).unwrap();
        let new = edit(&xml);
        assert_ne!(new, xml);
        doc.set_entry(XML, new.into_bytes());
        leaves(&doc.write().unwrap()).unwrap()
    };
    let path: fn(&str) -> String =
        |x| x.replace("path=\"./TextureWithAlpha.png\"", "path=\"./x.png\"");
    no_loss(&source, &renamed(path, false), "renamed");
    some_loss(&source, &renamed(path, true), "other bytes");
    let names: fn(&str) -> String = |x| x.replace("TextureWithAlpha.png", "x.png");
    some_loss(&source, &renamed(names, false), "a getter's name changed");
}

/// A definition that names another image as its thumbnail holds another
/// thumbnail, though both entries are previews.
#[test]
fn a_thumbnail_reference_that_finds_other_bytes_is_a_loss() {
    let bytes = corpus_bytes("2027/attr-nested.skp");
    let source = leaves(&bytes).unwrap();
    let mut doc = ArchiveDocument::open(&bytes).unwrap();
    let other = "meta/model_thumbnail.png";
    assert_ne!(doc.entry(other), doc.entry(THUMB), "premise");
    let mut tree = doc.tree().unwrap();
    assert!(rename_record(&mut tree, THUMB, other));
    doc.set_tree(&tree);
    some_loss(
        &source,
        &leaves(&doc.write().unwrap()).unwrap(),
        "repointed",
    );
}

/// `file` with the image entry `dir`/`name` moved to `dir`/`moved.ext` and
/// the XML document `dir`/`xml` naming it there: the bytes stay, the `path`
/// attribute, which a getter returns, does not.
fn with_path_changed(file: &str, dir: &str, xml: &str, name: &str) -> Vec<Leaf> {
    let mut doc = ArchiveDocument::open(&corpus_bytes(file)).unwrap();
    let (image, ext) = (format!("{dir}/{name}"), name.rsplit_once('.').unwrap().1);
    let data = doc.entry(&image).expect("premise: the image").to_vec();
    assert!(doc.remove_entry(&image));
    doc.set_entry(&format!("{dir}/moved.{ext}"), data);
    let xml = format!("{dir}/{xml}");
    let text = String::from_utf8(doc.entry(&xml).expect("premise: the XML").to_vec()).unwrap();
    let held = format!("path=\"./{name}\"");
    assert!(text.contains(&held), "premise: {held}");
    doc.set_entry(
        &xml,
        text.replace(&held, &format!("path=\"./moved.{ext}\""))
            .into_bytes(),
    );
    leaves(&doc.write().unwrap()).unwrap()
}

/// `PbrTexture::path`, `HatchTexture::path` and the environment image's
/// `path` are public: a changed one is a loss, however the bytes compare.
#[test]
fn a_changed_public_image_path_is_a_loss() {
    for (file, dir, xml, name) in [
        (
            "2027/g-pbr-full.skp",
            "materials/PbrFull",
            "material.xml",
            "tex.png",
        ),
        (
            "2027/i-hatch-texture.skp",
            "hatchpatterns/Tex",
            "hatchpattern.xml",
            "tex.png",
        ),
        (
            "2027/g-env.skp",
            "environments/MySky",
            "environment.xml",
            "sky.hdr",
        ),
    ] {
        let written = with_path_changed(file, dir, xml, name);
        some_loss(&read(file), &written, file);
    }
}

// ------------------------------------------------------ nested definition list

#[test]
fn a_nested_definition_list_written_in_the_root_list_is_an_order_difference() {
    let l = read("2017/house.skp");
    let root = at(&l, "File17.space.definitions");
    let LeafValue::Ids(all) = l[root].value.clone() else {
        panic!("ids")
    };
    let (outer, inner) = (all[0], *all.last().unwrap());
    let own = l
        .iter()
        .position(|x| x.path == "Def17.space.definitions" && x.owner == Some(outer))
        .expect("a definition's own list");
    let rest: Vec<u32> = all.iter().copied().filter(|&d| d != inner).collect();
    let nested = with(&with(&l, root, ids(&rest)), own, ids(&[inner]));
    no_loss(&nested, &l, "nested written in the root");
    some_loss(&nested, &with(&l, root, ids(&rest)), "left out of both");
    some_loss(&l, &nested, "a root definition moved into another");
    some_loss(
        &with(&nested, own, ids(&[FAKE])),
        &l,
        "the list held something else",
    );
}

/// The nested-to-root move excuses the two lists it involves, not another
/// definition's list that is only in another order (audit C4).
#[test]
fn a_reordered_definition_list_beside_a_move_is_a_loss() {
    let list = |path: &str, owner: u32, v: &[u32]| leaf(path, Some(owner), ids(v));
    let (a, b, c, d) = (FAKE + 1, FAKE + 2, FAKE + 3, FAKE + 4);
    let source = [
        list("File17.space.definitions", 0, &[a, b]),
        list("Def17.space.definitions", a, &[c]),
        list("Def17.space.definitions", b, &[c, d]),
    ];
    let moved = [
        list("File17.space.definitions", 0, &[a, b, c]),
        list("Def17.space.definitions", a, &[]),
        list("Def17.space.definitions", b, &[c, d]),
    ];
    no_loss(&source, &moved, "premise: the move alone");
    let mut reordered = moved.to_vec();
    reordered[2].value = ids(&[d, c]);
    some_loss(&source, &reordered, "another list reordered");
}

// ------------------------------------------------------------ census pairing

/// Two materials, each with its own image object (`bytes` of each).
fn textured(l: &[Leaf], images: [(u32, u64); 2], held: [u32; 2]) -> Vec<Leaf> {
    let mut out = l.to_vec();
    for (material, image) in [FAKE, FAKE + 1].into_iter().zip(held) {
        out.push(leaf(
            "Material17.texture.image",
            Some(material),
            ids(&[image]),
        ));
    }
    for (id, hash) in images {
        let own = Some(id);
        out.push(leaf("Dib.subtype", own, LeafValue::Int(4)));
        out.push(leaf("Dib.data", own, LeafValue::Bytes { len: 9, hash }));
    }
    out
}

/// Identical image bytes are one content whether shared or held twice.
#[test]
fn identical_images_shared_or_copied_are_no_loss() {
    let l = read("2017/box.skp");
    let (a, b) = (FAKE + 2, FAKE + 3);
    let copies = textured(&l, [(a, 1), (b, 1)], [a, b]);
    let mut shared = textured(&l, [(a, 1), (a, 1)], [a, a]);
    // The shared object is one: its leaves once.
    shared.truncate(shared.len() - 2);
    no_loss(&copies, &shared, "shared by the writer");
    no_loss(&shared, &copies, "copied by the writer");
    let other = textured(&l, [(a, 1), (b, 2)], [a, b]);
    some_loss(&other, &shared, "two different images written as one");
}

/// Images that trade their stand-ins are paired by content, not by number.
#[test]
fn images_that_trade_numbers_are_paired_by_content() {
    let l = read("2017/box.skp");
    let (a, b) = (FAKE + 2, FAKE + 3);
    let source = textured(&l, [(a, 1), (b, 2)], [a, b]);
    let swapped = textured(&l, [(b, 1), (a, 2)], [b, a]);
    no_loss(&source, &swapped, "numbers traded");
    some_loss(
        &source,
        &textured(&l, [(b, 1), (a, 2)], [a, b]),
        "each material shows the other's image",
    );
}

// ------------------------------------------------------- duplicate edge ids

#[test]
fn an_edge_id_that_was_not_a_duplicate_must_not_be_given_again() {
    let l = read("2017/box.skp");
    let i = at(&l, "Edge17.pre.pid");
    let owner = l[i].owner.expect("an owner");
    assert_eq!(l[i].value, ids(&[owner]), "premise: a unique id");
    some_loss(&l, &with(&l, i, ids(&[FAKE])), "a unique edge id changed");
}

// ----------------------------------------------------------- watermark lists

#[test]
fn a_null_watermark_removed_is_no_loss_but_a_watermark_removed_is() {
    let l = read("2017/box.skp");
    let i = at(&l, "File17.watermarks");
    let null = with(&l, i, ids(&[0]));
    let empty = with(&l, i, ids(&[]));
    no_loss(&null, &empty, "a null entry dropped");
    some_loss(&with(&l, i, ids(&[FAKE])), &empty, "a watermark dropped");
}

// ------------------------------------------------------- duplicate edge ids

/// The persistent id of each edge of a stream file.
fn edge_ids(bytes: &[u8]) -> Option<Vec<u32>> {
    let l = leaves(bytes).ok()?;
    let v = l.iter().filter(|x| x.path == "Edge17.pre.pid");
    Some(
        v.map(|x| match &x.value {
            LeafValue::Ids(v) => v[0],
            other => panic!("{other:?}"),
        })
        .collect(),
    )
}

/// `2017/box.skp` with one edge's stored id made another's, patched in
/// place: no write holds a duplicate.
fn stored_duplicate() -> Vec<u8> {
    let bytes = corpus_bytes("2017/box.skp");
    let held = edge_ids(&bytes).expect("leaves");
    let encode = |pid: u32| {
        let [lo, hi, a, b] = pid.to_le_bytes();
        assert!(a == 0 && b == 0 && pid != 0);
        match hi {
            0 => vec![0x01, lo],
            _ => vec![0x03, lo, hi],
        }
    };
    for (i, &from) in held.iter().enumerate().skip(1) {
        let (old, new) = (encode(from), encode(held[0]));
        let mut want = held.clone();
        want[i] = held[0];
        for at in 0..bytes.len() - old.len() {
            if bytes[at..at + old.len()] != old[..] {
                continue;
            }
            let mut out = bytes.clone();
            out.splice(at..at + old.len(), new.iter().copied());
            let mut got = match edge_ids(&out) {
                Some(got) => got,
                None => continue,
            };
            got.sort_unstable();
            let mut want = want.clone();
            want.sort_unstable();
            if got == want {
                return out;
            }
        }
    }
    panic!("no edge preamble found");
}

#[test]
fn an_edge_id_stored_twice_and_given_again_is_no_loss() {
    let bytes = stored_duplicate();
    let report = census(&bytes, false, "duplicate.skp").unwrap_or_else(|_| panic!("census"));
    let lost: Vec<_> = report
        .diffs
        .iter()
        .filter(|d| d.class == Class::Loss)
        .take(5)
        .collect();
    assert!(lost.is_empty(), "{lost:#?}");
}

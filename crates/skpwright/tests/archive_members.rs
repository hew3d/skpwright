//! What a rewrite in the 2026 container calls the images of the archive, how
//! many copies it holds, and the unused `trans` of a material (§16.6).
//!
//! - A texture whose name has no extension has the member and `file_name`
//!   `<name>.<ext>`: the extension of the image's `file_name` as read, else
//!   the one its format implies.
//! - A watermark's member takes the part of its name after the last colon.
//! - Materials of a file share an image member only where the file as read
//!   has one material's path point at another's member. A model without
//!   archive paths shares equal images.
//! - `trans` beside `useTrans="0"` is written back, with or without a
//!   `mat:pbrMR` block, and makes no material physically based.

mod common;
mod written;

use common::{corpus_bytes, model};
use skpwright::unstable::raw::{Material, RawModel as Model};
use skpwright::unstable::{ArchiveDocument as Document, ArchiveTarget, Build};
use skpwright::{Release, Watermark};
use written::*;

const HOUSE: &str = "2026/house.skp";
const BOX: &str = "2026/box.skp";
const STREAM: &str = "2017/house.skp";
/// A 2021 save: no `mat:pbrMR` block, and `trans="1" useTrans="0"`.
const OLD: &str = "2021/Bloc_parebaignoire_TO_STL.skp";

const RELEASES: [Release; 7] = [
    Release::R2021,
    Release::R2022,
    Release::R2023,
    Release::R2024,
    Release::R2025,
    Release::R2026,
    Release::R2027,
];

/// The rebuilds of `file` at its own row and at every release.
fn rebuilds(m: &Model) -> Vec<(String, Vec<u8>)> {
    let own = ArchiveTarget::Build(Build::of_model(m).expect("a row"));
    let at = |t: ArchiveTarget| {
        m.to_archive_with(t, env())
            .unwrap_or_else(|e| panic!("{t:?}: {e}"))
            .0
    };
    let mut out = vec![("own row".to_string(), at(own))];
    out.extend(
        RELEASES
            .iter()
            .map(|&r| (format!("{r:?}"), at(ArchiveTarget::Release(r)))),
    );
    out
}

/// Releases from 2021 to 2027 written from a model that has no row.
fn written_from(m: &Model) -> Vec<(String, Vec<u8>)> {
    RELEASES
        .iter()
        .map(|&r| (format!("{r:?}"), write(m, r).0))
        .collect()
}

fn name_of(m: &Material) -> &str {
    match m {
        Material::Solid { name, .. } | Material::Textured { name, .. } => name,
    }
}

fn textured(m: &Model) -> Vec<usize> {
    (0..m.materials.len())
        .filter(|&i| matches!(m.materials[i], Material::Textured { .. }))
        .collect()
}

fn image_of(m: &Model, i: usize) -> Vec<u8> {
    match &m.materials[i] {
        Material::Textured { image_bytes, .. } => image_bytes.clone().expect("an image"),
        _ => panic!("not textured"),
    }
}

fn set_texture(m: &mut Model, i: usize, name: &str) {
    match &mut m.materials[i] {
        Material::Textured { texture, .. } => *texture = Some(name.to_string()),
        _ => panic!("not textured"),
    }
}

/// The folder and XML of the material called `name`.
fn material_xml(bytes: &[u8], name: &str) -> (String, String) {
    let d = doc(bytes);
    let attr = format!("<mat:material name=\"{name}\"");
    d.entry_names()
        .iter()
        .filter_map(|n| {
            let folder = n
                .strip_prefix("materials/")?
                .strip_suffix("/material.xml")?;
            let xml = String::from_utf8(d.entry(n).unwrap().to_vec()).expect("UTF-8");
            xml.contains(&attr).then(|| (folder.to_string(), xml))
        })
        .next()
        .unwrap_or_else(|| panic!("no material.xml of {name}"))
}

/// The value of the attribute `key` of the first element `tag`.
fn attr(xml: &str, tag: &str, key: &str) -> Option<String> {
    let at = xml.find(&format!("<{tag} "))?;
    let element = &xml[at..at + xml[at..].find('>')?];
    let key = format!(" {key}=\"");
    let from = element.find(&key)? + key.len();
    Some(element[from..from + element[from..].find('"')?].to_string())
}

/// `file` with the XML of the material in `folder` changed.
fn set_xml(d: &mut Document, folder: &str, change: impl FnOnce(String) -> String) {
    let member = format!("materials/{folder}/material.xml");
    let xml = String::from_utf8(d.entry(&member).unwrap().to_vec()).expect("UTF-8");
    d.set_entry(&member, change(xml).into_bytes());
}

/// The members of the archive that hold `bytes`.
fn holding(file: &[u8], bytes: &[u8]) -> Vec<String> {
    let d = doc(file);
    d.entry_names()
        .iter()
        .filter(|n| d.entry(n) == Some(bytes))
        .map(|n| n.to_string())
        .collect()
}

// ---------------------------------------------------- texture member names

/// The member, `file_name` and `textureFilename` a textured material has in
/// `out`, and the path its XML gives.
fn texture_names(out: &[u8], material: &str, image: &[u8], what: &str) -> (String, Option<String>) {
    let (folder, xml) = material_xml(out, material);
    let path = attr(&xml, "mat:image", "path").expect("a path");
    let member = path
        .strip_prefix("./")
        .unwrap_or_else(|| panic!("{what}: {path}"));
    assert_eq!(
        doc(out).entry(&format!("materials/{folder}/{member}")),
        Some(image),
        "{what}: the image at {path}"
    );
    (member.to_string(), attr(&xml, "mat:image", "file_name"))
}

/// `house.skp` whose first textured material has a texture name without an
/// extension, and an image at `noext.jpeg`.
fn noext_fixture() -> (Vec<u8>, String) {
    let file = corpus_bytes(HOUSE);
    let m = Model::parse(&file).unwrap();
    let i = textured(&m)[0];
    let name = name_of(&m.materials[i]).to_string();
    let image = image_of(&m, i);
    let (folder, xml) = material_xml(&file, &name);
    let old = attr(&xml, "mat:image", "file_name").expect("a file_name");
    let texture = attr(&xml, "mat:texture", "textureFilename").expect("a texture");
    let mut d = doc(&file);
    assert!(d.remove_entry(&format!("materials/{folder}/{old}")));
    d.set_entry(&format!("materials/{folder}/noext.jpeg"), image);
    set_xml(&mut d, &folder, |xml| {
        xml.replace(
            &format!("textureFilename=\"{texture}\""),
            "textureFilename=\"noext\"",
        )
        .replace(
            &format!("path=\"./{old}\" file_name=\"{old}\""),
            "path=\"./noext.jpeg\" file_name=\"noext.jpeg\"",
        )
    });
    (d.write().unwrap(), name)
}

#[test]
fn a_texture_name_without_an_extension_keeps_the_extension_read() {
    let (file, name) = noext_fixture();
    let m = Model::parse(&file).unwrap();
    let i = textured(&m)[0];
    let image = image_of(&m, i);
    for (what, out) in rebuilds(&m) {
        let (member, file_name) = texture_names(&out, &name, &image, &what);
        assert_eq!(member, "noext.jpeg", "{what}");
        if let Some(f) = file_name {
            assert_eq!(f, "noext.jpeg", "{what}");
        }
        let (_, xml) = material_xml(&out, &name);
        assert_eq!(
            attr(&xml, "mat:texture", "textureFilename").as_deref(),
            Some("noext"),
            "{what}"
        );
    }
    // The release of the source writes a `file_name`.
    let (_, out) = rebuilds(&m).remove(0);
    let (_, file_name) = texture_names(&out, &name, &image, "own row");
    assert_eq!(file_name.as_deref(), Some("noext.jpeg"));
}

#[test]
fn a_texture_named_without_an_extension_takes_that_of_its_format() {
    let png = doc(&corpus_bytes(BOX))
        .entry("meta/model_thumbnail.png")
        .expect("a PNG")
        .to_vec();
    let mut m = model(STREAM);
    let i = textured(&m)[0];
    let name = name_of(&m.materials[i]).to_string();
    let jpeg = image_of(&m, i);
    for (bytes, ext) in [(jpeg, "jpg"), (png, "png")] {
        set_texture(&mut m, i, r"C:\textures\noext");
        match &mut m.materials[i] {
            Material::Textured { image_bytes, .. } => *image_bytes = Some(bytes.clone()),
            _ => unreachable!(),
        }
        let want = format!("noext.{ext}");
        for (what, out) in written_from(&m) {
            let (member, file_name) = texture_names(&out, &name, &bytes, &what);
            assert_eq!(member, want, "{what}");
            if let Some(f) = file_name {
                assert_eq!(f, want, "{what}");
            }
        }
    }
}

// ------------------------------------------------------ watermark members

fn watermarks(m: &mut Model) -> impl Iterator<Item = &mut Watermark> {
    m.styles
        .iter_mut()
        .flat_map(|s| &mut s.watermarks)
        .chain(&mut m.watermarks)
}

fn watermark_members(file: &[u8]) -> Vec<String> {
    let mut v: Vec<String> = doc(file)
        .entry_names()
        .iter()
        .filter(|n| n.starts_with("watermarks/"))
        .map(|n| n.to_string())
        .collect();
    v.sort();
    v
}

#[test]
fn a_watermark_member_takes_the_name_after_the_last_colon() {
    for (name, member) in [
        ("4:3 Frame", "watermarks/3 Frame.png"),
        ("a:b:c", "watermarks/c.png"),
    ] {
        let mut m = model(BOX);
        watermarks(&mut m).for_each(|w| w.name = name.to_string());
        for (what, out) in rebuilds(&m) {
            assert_eq!(watermark_members(&out), [member], "{what}");
            let mut back = Model::parse(&out).unwrap();
            assert!(watermarks(&mut back).all(|w| w.name == name), "{what}");
            assert!(
                watermarks(&mut back).all(|w| w.image_bytes.is_some()),
                "{what}: the image is found"
            );
        }
    }
}

/// Two names with one part after the colon still have a member each.
#[test]
fn watermarks_whose_names_end_alike_keep_their_own_images() {
    let other = doc(&corpus_bytes(BOX))
        .entry("meta/model_thumbnail.png")
        .expect("a PNG")
        .to_vec();
    let mut m = model(BOX);
    let style = (0..m.styles.len())
        .find(|&i| !m.styles[i].watermarks.is_empty())
        .expect("a style with a watermark");
    let mut first = m.styles[style].watermarks[0].clone();
    first.name = "1:x".to_string();
    let mut second = first.clone();
    second.name = "2:x".to_string();
    second.image_bytes = Some(other.clone());
    let one = first.image_bytes.clone().expect("an image");
    watermarks(&mut m).for_each(|w| w.name = "1:x".to_string());
    m.styles[style].watermarks = vec![first, second];
    for (what, out) in rebuilds(&m) {
        let members = watermark_members(&out);
        assert_eq!(members.len(), 2, "{what}: {members:?}");
        assert!(members.iter().any(|n| n == "watermarks/x.png"), "{what}");
        let back = Model::parse(&out).unwrap();
        let got: Vec<_> = back.styles[style]
            .watermarks
            .iter()
            .map(|w| (w.name.clone(), w.image_bytes.clone().expect("an image")))
            .collect();
        assert_eq!(
            got,
            [
                ("1:x".to_string(), one.clone()),
                ("2:x".to_string(), other.clone())
            ],
            "{what}"
        );
    }
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0, |c, &b| {
        (0..8).fold(c ^ u32::from(b), |c, _| {
            (c >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(c & 1))
        })
    })
}

/// `data` with four more bytes, chosen so that its CRC-32 is `target`.
fn with_crc32(mut data: Vec<u8>, target: u32) -> Vec<u8> {
    let register = !crc32(&data);
    // Run the 32 bit steps of the appended word backwards from the target.
    let before = (0..32).fold(!target, |c, _| {
        if c & 0x8000_0000 != 0 {
            ((c ^ 0xEDB8_8320) << 1) | 1
        } else {
            c << 1
        }
    });
    data.extend((before ^ register).to_le_bytes());
    assert_eq!(crc32(&data), target);
    data
}

/// A CRC-32 is not an image's identity.
#[test]
fn watermark_images_with_one_crc32_keep_their_own_bytes() {
    let other = doc(&corpus_bytes(BOX))
        .entry("meta/model_thumbnail.png")
        .expect("a PNG")
        .to_vec();
    let mut m = model(BOX);
    let style = (0..m.styles.len())
        .find(|&i| !m.styles[i].watermarks.is_empty())
        .expect("a style with a watermark");
    let mut first = m.styles[style].watermarks[0].clone();
    first.name = "first".to_string();
    let one = first.image_bytes.clone().expect("an image");
    let two = with_crc32(other, crc32(&one));
    let mut second = first.clone();
    second.name = "second".to_string();
    second.image_bytes = Some(two.clone());
    m.styles[style].watermarks = vec![first.clone(), second.clone()];
    m.watermarks = vec![first, second];
    let want = [("first".to_string(), one), ("second".to_string(), two)];
    for (what, out) in rebuilds(&m) {
        let back = Model::parse(&out).unwrap();
        for (list, got) in [
            ("style", &back.styles[style].watermarks),
            ("view", &back.watermarks),
        ] {
            let got: Vec<_> = got
                .iter()
                .map(|w| (w.name.clone(), w.image_bytes.clone().expect("an image")))
                .collect();
            let lengths: Vec<_> = got.iter().map(|w| (&w.0, w.1.len())).collect();
            assert!(got == want, "{what}: {list}: {lengths:?}");
        }
    }
}

// ------------------------------------- a texture named as the material's XML

/// Every release either refuses `m` or writes the material `name` with its
/// XML and `image` both, under names that differ by more than case.
fn assert_image_survives_or_refused(m: &Model, name: &str, image: &[u8], what: &str) {
    for r in RELEASES {
        let Ok((out, _)) = m.to_archive_with(ArchiveTarget::Release(r), env()) else {
            continue;
        };
        let (folder, _) = material_xml(&out, name);
        let prefix = format!("materials/{folder}/");
        let mut members: Vec<String> = doc(&out)
            .entry_names()
            .iter()
            .filter(|n| n.starts_with(&prefix))
            .map(|n| n.to_lowercase())
            .collect();
        members.sort();
        let count = members.len();
        members.dedup();
        assert_eq!(members.len(), count, "{what} at {r:?}: {members:?}");
        let back = Model::parse(&out).unwrap();
        let i = back
            .materials
            .iter()
            .position(|x| name_of(x) == name)
            .unwrap_or_else(|| panic!("{what} at {r:?}: no material {name}"));
        assert!(
            image_of(&back, i) == image,
            "{what} at {r:?}: the image did not survive"
        );
    }
}

#[test]
fn a_texture_called_material_xml_never_loses_its_image() {
    for texture in ["material.xml", "Material.XML", "MATERIAL.xml"] {
        let mut m = model(HOUSE);
        let i = textured(&m)[0];
        let name = name_of(&m.materials[i]).to_string();
        let image = image_of(&m, i);
        set_texture(&mut m, i, texture);
        assert_image_survives_or_refused(&m, &name, &image, texture);
    }
}

/// The name `material` takes the extension of the image's `file_name` as
/// read, here `xml`.
#[test]
fn an_extension_read_never_makes_a_texture_the_materials_xml() {
    for ext in ["xml", "XML"] {
        let (file, name) = noext_fixture();
        let (folder, xml) = material_xml(&file, &name);
        let mut d = doc(&file);
        let image = d
            .entry(&format!("materials/{folder}/noext.jpeg"))
            .unwrap()
            .to_vec();
        assert!(d.remove_entry(&format!("materials/{folder}/noext.jpeg")));
        d.set_entry(&format!("materials/{folder}/noext.{ext}"), image.clone());
        assert!(xml.contains("textureFilename=\"noext\""));
        set_xml(&mut d, &folder, |xml| {
            xml.replace("textureFilename=\"noext\"", "textureFilename=\"material\"")
                .replace("noext.jpeg", &format!("noext.{ext}"))
        });
        let m = Model::parse(&d.write().unwrap()).unwrap();
        let i = m.materials.iter().position(|x| name_of(x) == name).unwrap();
        assert_eq!(image_of(&m, i), image);
        assert_image_survives_or_refused(&m, &name, &image, ext);
    }
}

// --------------------------------------------------------- shared images

/// (material name, folder, member file) of the textured material `i`.
fn member_of(file: &[u8], m: &Model, i: usize) -> (String, String, String) {
    let name = name_of(&m.materials[i]).to_string();
    let (folder, xml) = material_xml(file, &name);
    let path = attr(&xml, "mat:image", "path").expect("a path");
    let member = path.strip_prefix("./").expect("its own").to_string();
    (name, folder, member)
}

/// The path the XML of the material `name` gives, as a member name.
fn path_of(file: &[u8], name: &str) -> String {
    let (folder, xml) = material_xml(file, name);
    let path = attr(&xml, "mat:image", "path").expect("a path");
    match path.strip_prefix("./") {
        Some(rest) => format!("materials/{folder}/{rest}"),
        None => path,
    }
}

/// Point the image of the material in `folder` at `target`, its own member
/// removed.
fn point_at(d: &mut Document, folder: &str, member: &str, target: &str) {
    assert!(d.remove_entry(&format!("materials/{folder}/{member}")));
    set_xml(d, folder, |xml| {
        let own = format!("path=\"./{member}\"");
        assert!(xml.contains(&own));
        xml.replace(&own, &format!("path=\"{target}\""))
    });
}

/// That `a` and `b` each have a member of their own folder holding `image`.
fn own_copies(out: &[u8], a: &str, b: &str, image: &[u8], what: &str) {
    let (pa, pb) = (path_of(out, a), path_of(out, b));
    assert_ne!(pa, pb, "{what}");
    for (name, path) in [(a, &pa), (b, &pb)] {
        let (folder, _) = material_xml(out, name);
        assert!(
            path.starts_with(&format!("materials/{folder}/")),
            "{what}: {name} at {path}"
        );
        assert_eq!(doc(out).entry(path), Some(image), "{what}: {path}");
    }
}

#[test]
fn equal_images_with_a_member_each_stay_apart() {
    let file = corpus_bytes(HOUSE);
    let m = Model::parse(&file).unwrap();
    let t = textured(&m);
    let (a, _, _) = member_of(&file, &m, t[0]);
    let (b, folder, member) = member_of(&file, &m, t[1]);
    let image = image_of(&m, t[0]);
    let mut d = doc(&file);
    d.set_entry(&format!("materials/{folder}/{member}"), image.clone());
    let twin = d.write().unwrap();
    let m = Model::parse(&twin).unwrap();
    assert_eq!(image_of(&m, t[1]), image);
    for (what, out) in rebuilds(&m) {
        assert_eq!(holding(&out, &image).len(), 2, "{what}");
        own_copies(&out, &a, &b, &image, &what);
    }
}

/// The paths are those read: an edit that makes two images equal does not
/// merge their members.
#[test]
fn images_made_equal_by_an_edit_stay_apart() {
    let file = corpus_bytes(HOUSE);
    let mut m = Model::parse(&file).unwrap();
    let t = textured(&m);
    let a = name_of(&m.materials[t[0]]).to_string();
    let b = name_of(&m.materials[t[1]]).to_string();
    let image = image_of(&m, t[0]);
    match &mut m.materials[t[1]] {
        Material::Textured { image_bytes, .. } => *image_bytes = Some(image.clone()),
        _ => unreachable!(),
    }
    for (what, out) in rebuilds(&m) {
        own_copies(&out, &a, &b, &image, &what);
    }
}

/// A material whose path points at an earlier or a later material's member
/// shares it; a third with an equal image of its own keeps its copy.
#[test]
fn a_member_shared_as_read_stays_shared() {
    let file = corpus_bytes(HOUSE);
    let m = Model::parse(&file).unwrap();
    let t = textured(&m);
    for (owner, user) in [(t[0], t[1]), (t[1], t[0])] {
        let (a, a_folder, a_member) = member_of(&file, &m, owner);
        let (b, b_folder, b_member) = member_of(&file, &m, user);
        let image = image_of(&m, owner);
        let target = format!("materials/{a_folder}/{a_member}");
        let mut d = doc(&file);
        point_at(&mut d, &b_folder, &b_member, &target);
        let shared = d.write().unwrap();
        let read = Model::parse(&shared).unwrap();
        assert_eq!(image_of(&read, user), image);
        for (what, out) in rebuilds(&read) {
            assert_eq!(holding(&out, &image).len(), 1, "{what}");
            assert_eq!(path_of(&out, &a), path_of(&out, &b), "{what}");
        }
    }
}

#[test]
fn a_shared_member_and_an_equal_copy_are_two_members() {
    let file = corpus_bytes(HOUSE);
    let m = Model::parse(&file).unwrap();
    let t = textured(&m);
    let (a, a_folder, a_member) = member_of(&file, &m, t[0]);
    let (b, b_folder, b_member) = member_of(&file, &m, t[1]);
    let (c, c_folder, c_member) = member_of(&file, &m, t[2]);
    let image = image_of(&m, t[0]);
    let mut d = doc(&file);
    point_at(
        &mut d,
        &b_folder,
        &b_member,
        &format!("materials/{a_folder}/{a_member}"),
    );
    d.set_entry(&format!("materials/{c_folder}/{c_member}"), image.clone());
    let fixture = d.write().unwrap();
    let read = Model::parse(&fixture).unwrap();
    for (what, out) in rebuilds(&read) {
        assert_eq!(holding(&out, &image).len(), 2, "{what}");
        assert_eq!(path_of(&out, &a), path_of(&out, &b), "{what}");
        own_copies(&out, &a, &c, &image, &what);
    }
}

/// A stream file has no archive paths, and a model built in code none
/// either. (Passes before the change.)
#[test]
fn equal_images_without_archive_paths_share_a_member() {
    let mut m = model(STREAM);
    let t = textured(&m);
    let image = image_of(&m, t[0]);
    match &mut m.materials[t[1]] {
        Material::Textured { image_bytes, .. } => *image_bytes = Some(image.clone()),
        _ => unreachable!(),
    }
    for (what, out) in written_from(&m) {
        assert_eq!(holding(&out, &image).len(), 1, "{what}");
    }
}

// ----------------------------------------------------------- unused trans

/// (`trans`, `useTrans`, whether there is a `mat:pbrMR` block) of the
/// material `name`.
fn trans_of(file: &[u8], name: &str) -> (Option<String>, Option<String>, bool) {
    let (_, xml) = material_xml(file, name);
    (
        attr(&xml, "mat:material", "trans"),
        attr(&xml, "mat:material", "useTrans"),
        xml.contains("<mat:pbrMR"),
    )
}

#[test]
fn an_unused_trans_without_a_block_is_written_back() {
    let file = corpus_bytes(OLD);
    let plain = Model::parse(&file).unwrap();
    let solid = (0..plain.materials.len())
        .find(|&i| matches!(plain.materials[i], Material::Solid { .. }))
        .expect("a solid material");
    let picked = [solid, textured(&plain)[0]];
    let mut d = doc(&file);
    let names: Vec<String> = picked
        .iter()
        .map(|&i| name_of(&plain.materials[i]).to_string())
        .collect();
    for name in &names {
        let (folder, _) = material_xml(&file, name);
        let (trans, use_trans, block) = trans_of(&file, name);
        assert_eq!((use_trans.as_deref(), block), (Some("0"), false), "{name}");
        let old = format!("trans=\"{}\" useTrans=\"0\"", trans.expect("a trans"));
        set_xml(&mut d, &folder, |xml| {
            assert!(xml.contains(&old));
            xml.replace(&old, "trans=\"0\" useTrans=\"0\"")
        });
    }
    let fixture = d.write().unwrap();
    let m = Model::parse(&fixture).unwrap();
    assert_eq!(m.materials, plain.materials, "no effect on the material");
    assert_eq!(m.features_used(), plain.features_used());
    for (what, out) in rebuilds(&m) {
        for name in &names {
            let (trans, use_trans, _) = trans_of(&out, name);
            assert_eq!(
                (trans.as_deref(), use_trans.as_deref()),
                (Some("0"), Some("0")),
                "{what}: {name}"
            );
        }
        assert_eq!(
            Model::parse(&out).unwrap().features_used(),
            plain.features_used(),
            "{what}"
        );
    }
}

/// The save's own values: every material without a block keeps its
/// `trans`, as a number.
#[test]
fn a_rewrite_keeps_every_unused_trans_of_a_save() {
    let file = corpus_bytes(OLD);
    let m = Model::parse(&file).unwrap();
    let held: Vec<(String, f64)> = m
        .materials
        .iter()
        .filter_map(|mat| {
            let name = name_of(mat);
            let (trans, use_trans, block) = trans_of(&file, name);
            let trans: f64 = trans?.parse().ok()?;
            (use_trans.as_deref() == Some("0") && !block).then(|| (name.to_string(), trans))
        })
        .collect();
    assert!(held.iter().any(|h| h.1 != 1.0), "{held:?}");
    for (what, out) in rebuilds(&m) {
        for (name, want) in &held {
            let got: Option<f64> = trans_of(&out, name).0.and_then(|t| t.parse().ok());
            assert_eq!(got, Some(*want), "{what}: {name}");
        }
    }
}

fn le16(d: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes([d[at], d[at + 1]]))
}

fn le32(d: &[u8], at: usize) -> usize {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]) as usize
}

/// `file` with its archive laid out as another ZIP library writes one: each
/// local header needs version 20 and has no extra field. Names, streams and
/// the `.skp` header are unchanged.
fn rezipped(file: &[u8]) -> Vec<u8> {
    let end = file.len() - 22;
    assert_eq!(&file[end..end + 4], b"PK\x05\x06", "no archive comment");
    let (count, size, offset) = (
        le16(file, end + 10),
        le32(file, end + 12),
        le32(file, end + 16),
    );
    let start = end - size - offset;
    let mut out = file[..start].to_vec();
    let mut directory = Vec::new();
    let mut at = start + offset;
    for _ in 0..count {
        let len = 46 + le16(file, at + 28) + le16(file, at + 30) + le16(file, at + 32);
        let mut record = file[at..at + len].to_vec();
        at += len;
        let local = start + le32(&record, 42);
        let name = &file[local + 30..local + 30 + le16(file, local + 26)];
        let data = local + 30 + name.len() + le16(file, local + 28);
        record[6..8].copy_from_slice(&20u16.to_le_bytes());
        record[42..46].copy_from_slice(&((out.len() - start) as u32).to_le_bytes());
        out.extend(b"PK\x03\x04");
        out.extend(20u16.to_le_bytes());
        // Flags, method, time, date, CRC and the two sizes.
        out.extend(&file[local + 6..local + 26]);
        out.extend((name.len() as u16).to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(name);
        out.extend(&file[data..data + le32(&record, 20)]);
        directory.extend(record);
    }
    let cd = out.len() - start;
    out.extend(&directory);
    let mut tail = file[end..].to_vec();
    tail[12..16].copy_from_slice(&(directory.len() as u32).to_le_bytes());
    tail[16..20].copy_from_slice(&(cd as u32).to_le_bytes());
    out.extend(tail);
    out
}

#[test]
fn an_unedited_document_of_another_zip_writer_is_written_byte_for_byte() {
    let source = corpus_bytes(BOX);
    let other = rezipped(&source);
    assert_ne!(other, source);
    let d = Document::open(&other).expect("opens");
    let original = Document::open(&source).unwrap();
    assert_eq!(d.entry_names(), original.entry_names());
    for n in d.entry_names() {
        assert_eq!(d.entry(n), original.entry(n), "{n}");
    }
    let written = d.write().unwrap();
    assert_eq!(written.len(), other.len(), "length");
    assert!(written == other, "bytes differ");
}

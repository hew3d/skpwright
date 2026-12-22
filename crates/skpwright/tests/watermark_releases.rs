//! One watermark across every container: `style-wm-pos-9.skp`, written
//! by SketchUp Make 2017, its saves as releases 7 to 2016, the web app's
//! save of it (the 2026 container, which releases 2021 to 2025 share),
//! and what the 2026 writer makes of each. Every one holds the same
//! watermark apart from the web app's own "SketchUp" overlay.

mod common;
mod written;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::ArchiveDocument as Document;
use skpwright::{Container, Release, Watermark};
use std::collections::BTreeSet;
use written::*;

const RELEASES: [&str; 6] = ["7", "8", "2013", "2014", "2015", "2016"];

/// The watermarks of the view that a person added.
fn own(m: &Model) -> Vec<Watermark> {
    common::own_watermarks(&m.watermarks)
}

/// The watermark with the one setting that varies between the stream
/// container's saves left out: the time its image was loaded.
fn settings(w: &Watermark) -> Watermark {
    Watermark {
        time: 0,
        ..w.clone()
    }
}

#[test]
fn one_watermark_reads_alike_in_every_release_and_in_the_2026_container() {
    let base = common::model("pairs/make2017/style-wm-pos-9.skp");
    let expected = own(&base);
    assert_eq!(expected.len(), 1, "the file holds one watermark of its own");
    assert!(expected[0].image_bytes.is_some());

    let mut others = vec![(
        "pairs/make2017-web/d17-wm-pos-9.skp".to_string(),
        Container::Archive,
    )];
    for r in RELEASES {
        others.push((
            format!("pairs/make2017-older/style-wm-pos-9-{r}.skp"),
            Container::Stream,
        ));
    }
    for (name, container) in others {
        let m = common::model(&name);
        assert_eq!(m.container, container, "{name}");
        let got = own(&m);
        assert_eq!(got.len(), 1, "{name}");
        assert_eq!(settings(&got[0]), settings(&expected[0]), "{name}");
        // The web app lists it in the active style as well; the stream
        // container's saved style is unchanged, the view alone holds it.
        let active = m.active_style.unwrap_or(0);
        let in_style = m.styles[active]
            .watermarks
            .iter()
            .any(|w| settings(w) == settings(&expected[0]));
        assert_eq!(in_style, container == Container::Archive, "{name}: style");
    }
}

#[test]
fn the_2026_writer_keeps_the_watermark_of_every_release() {
    let mut names = vec!["pairs/make2017/style-wm-pos-9.skp".to_string()];
    for r in RELEASES {
        names.push(format!("pairs/make2017-older/style-wm-pos-9-{r}.skp"));
    }
    let expected = own(&common::model(&names[0]));
    for name in names {
        let m = common::model(&name);
        let bytes = Document::from_model(&m)
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .write()
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let b = Model::parse(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(b.container, Container::Archive, "{name}");
        let got = own(&b);
        assert_eq!(got.len(), 1, "{name}");
        assert_eq!(settings(&got[0]), settings(&expected[0]), "{name}");
    }
}

/// The members under `watermarks/`, as their contents.
fn watermark_members(bytes: &[u8]) -> Vec<Vec<u8>> {
    let d = doc(bytes);
    d.entry_names()
        .iter()
        .filter(|n| n.starts_with("watermarks/"))
        .map(|n| d.entry(n).unwrap().to_vec())
        .collect()
}

/// The (persistent id, name) of each watermark record (`0x2ee0`).
fn watermark_records(bytes: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
    let root = root(bytes);
    all_below(&root, 0x2EE0)
        .iter()
        .map(|r| {
            let id = all_below(r, 0x05DE);
            (leaf(id[0]).to_vec(), leaf(only(r, 0x2EE4, "name")).to_vec())
        })
        .collect()
}

/// Both web-app saves hold two watermarks of one image and one member for
/// them.
#[test]
fn watermarks_that_share_an_image_are_written_with_one_member() {
    for file in [
        "pairs/make2017-web/d17-wm-two-overlay.skp",
        "pairs/make2017-web/d17-wm-overlay-background.skp",
    ] {
        let source = common::corpus_bytes(file);
        let m = common::model(file);
        let shared = own(&m);
        assert_eq!(shared.len(), 2, "{file}");
        assert_ne!(shared[0].name, shared[1].name, "{file}");
        assert_eq!(shared[0].image_bytes, shared[1].image_bytes, "{file}");
        let members = watermark_members(&source);
        let distinct: BTreeSet<&Vec<u8>> = members.iter().collect();
        assert_eq!(members.len(), distinct.len(), "{file}: as saved");

        for release in [Release::R2021, Release::R2026, Release::R2027] {
            let (bytes, _) = write(&m, release);
            let written = watermark_members(&bytes);
            assert_eq!(
                written.len(),
                distinct.len(),
                "{file}, {release:?}: one member for each image"
            );
            // A record for each watermark still, its id and name its own.
            let records = watermark_records(&bytes);
            let ids: BTreeSet<_> = records.iter().map(|r| &r.0).collect();
            let names: BTreeSet<_> = records.iter().map(|r| &r.1).collect();
            assert_eq!(records.len(), watermark_records(&source).len(), "{file}");
            assert_eq!(ids.len(), records.len(), "{file}, {release:?}");
            assert_eq!(names.len(), records.len(), "{file}, {release:?}");
            let back = Model::parse(&bytes).unwrap();
            let got = own(&back);
            assert_eq!(got.len(), 2, "{file}, {release:?}");
            for (g, w) in got.iter().zip(&shared) {
                assert_eq!(settings(g), settings(w), "{file}, {release:?}");
            }
        }
    }
}

/// How each watermark record names its image: the tag of the one record in
/// `0x2ee6` and the entry path. `0x2328` holds the path in its `0x232a`,
/// `0x232d` is the path itself.
fn image_records(bytes: &[u8]) -> Vec<(u16, String)> {
    let root = root(bytes);
    all_below(&root, 0x2EE0)
        .iter()
        .map(|r| {
            let image = only(r, 0x2EE6, "image");
            let [named] = kids(image) else {
                panic!("one record in 0x2ee6, not {}", kids(image).len());
            };
            let path = match named.tag {
                0x2328 => leaf(only(named, 0x232A, "path")),
                _ => leaf(named),
            };
            (named.tag, String::from_utf8(path.to_vec()).unwrap())
        })
        .collect()
}

/// The second watermark of an image names its entry by `0x232d`, the path
/// alone, as the web app's saves do (§16.14,
/// `pairs/make2017-web/d17-wm-two-overlay.skp` at `model.dat` 0x1296).
#[test]
fn a_shared_watermark_image_is_named_by_path_alone_the_second_time() {
    for file in [
        "pairs/make2017-web/d17-wm-two-overlay.skp",
        "pairs/make2017-web/d17-wm-overlay-background.skp",
    ] {
        let saved = image_records(&common::corpus_bytes(file));
        let tags: Vec<u16> = saved.iter().map(|r| r.0).collect();
        assert_eq!(tags, [0x2328, 0x232D, 0x2328], "{file}: as saved");
        assert_eq!(saved[0].1, saved[1].1, "{file}: as saved");

        let m = common::model(file);
        for release in [Release::R2021, Release::R2026, Release::R2027] {
            let (bytes, _) = write(&m, release);
            assert_eq!(image_records(&bytes), saved, "{file}, {release:?}");
            let back = Model::parse(&bytes).unwrap();
            assert_eq!(back.watermarks, m.watermarks, "{file}, {release:?}");
        }
    }
}

// ----------------------------------------------------------------- stream

fn crc_table() -> [u32; 256] {
    std::array::from_fn(|i| {
        (0..8).fold(i as u32, |c, _| {
            (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())
        })
    })
}

fn crc32(d: &[u8]) -> u32 {
    let table = crc_table();
    !d.iter().fold(!0, |c, &b| {
        table[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8)
    })
}

/// The four bytes that, appended to `d`, give the CRC-32 `target`.
fn forcing_bytes(d: &[u8], target: u32) -> [u8; 4] {
    let table = crc_table();
    // Run the register back over four bytes: the top byte of each table
    // word names its index, and the indices give the bytes going forward.
    let mut register = !target;
    let mut indices = [0usize; 4];
    for index in indices.iter_mut().rev() {
        *index = table
            .iter()
            .position(|w| w >> 24 == register >> 24)
            .expect("the top bytes are distinct");
        register = (register ^ table[*index]) << 8;
    }
    let mut register = !crc32(d);
    indices.map(|i| {
        let byte = (register ^ i as u32) as u8;
        register = table[i] ^ (register >> 8);
        byte
    })
}

/// Two images of one length and one CRC-32 are two images.
#[test]
fn a_stream_write_keeps_two_images_that_share_a_crc() {
    let mut m = common::model("pairs/make2017/style-wm-pos-9.skp");
    let first = own(&m).remove(0);
    let image = first.image_bytes.clone().unwrap();
    // Bytes past the image's end, which the file keeps with it.
    let mut one = image.clone();
    one.extend([0; 8]);
    let mut two = image;
    two.extend([1, 2, 3, 4]);
    two.extend(forcing_bytes(&two, crc32(&one)));
    assert_eq!((one.len(), crc32(&one)), (two.len(), crc32(&two)));
    assert_ne!(one, two);

    let with = |bytes: &Vec<u8>| Watermark {
        image_bytes: Some(bytes.clone()),
        ..first.clone()
    };
    m.watermarks = vec![with(&one), with(&two)];
    for release in [Release::R2013, Release::R2017] {
        let bytes = m
            .to_bytes(&skpwright::WriteOptions::new().release(release).env(env()))
            .unwrap()
            .bytes;
        let back = Model::parse(&bytes).unwrap();
        let got: Vec<_> = own(&back)
            .into_iter()
            .map(|w| w.image_bytes.expect("an image"))
            .collect();
        assert!(
            got == [one.clone(), two.clone()],
            "{release:?}: the second image reads as the first: {}",
            got.len() == 2 && got[0] == got[1]
        );
    }
}

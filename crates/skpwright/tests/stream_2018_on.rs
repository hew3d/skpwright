//! The stream releases 2018 to 2020: the tail count (1 plus the number of
//! section planes), the section planes' names and symbols, and the notes
//! for the post-2017 features those releases cannot hold.

use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::Release;

fn corpus(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel)
}

fn tail(b: &[u8]) -> u32 {
    u32::from_le_bytes(b[b.len() - 4..].try_into().unwrap())
}

fn planes(m: &Model) -> Vec<(String, String)> {
    m.geometry
        .iter()
        .flat_map(|r| &r.sections)
        .map(|s| (s.name.clone(), s.symbol.clone()))
        .collect()
}

const YEARS: [(&str, Release); 3] = [
    ("2018", Release::R2018),
    ("2019", Release::R2019),
    ("2020", Release::R2020),
];

#[test]
fn the_tail_count_is_one_plus_the_planes() {
    for (dir, r) in YEARS {
        // SketchUp's own saves.
        for (name, want) in [
            ("box.skp", 1),
            ("section-plane.skp", 2),
            ("annotation-order.skp", 2),
        ] {
            let path = corpus(&format!("{dir}/{name}"));
            let own = std::fs::read(&path).unwrap();
            assert_eq!(tail(&own), want, "{dir}/{name}");
            let m = Model::read(&path).unwrap();
            let b = m
                .to_bytes(&skpwright::WriteOptions::new().release(r))
                .unwrap()
                .bytes;
            assert_eq!(tail(&b), want, "{dir}/{name} written back");
        }
        // The 2017 originals converted to the release.
        for (name, want) in [
            ("box.skp", 1),
            ("section-plane.skp", 2),
            ("annotation-order.skp", 2),
            ("section-plane-deactivated.skp", 3),
        ] {
            let m = Model::read(corpus(&format!("2017/{name}"))).unwrap();
            let b = m
                .to_bytes(&skpwright::WriteOptions::new().release(r))
                .unwrap()
                .bytes;
            assert_eq!(tail(&b), want, "2017/{name} as {dir}");
        }
    }
}

#[test]
fn a_section_plane_keeps_its_name_and_symbol() {
    for (dir, r) in YEARS {
        let m = Model::read(corpus(&format!("{dir}/section-plane.skp"))).unwrap();
        assert_eq!(
            planes(&m),
            [("Section 1".to_string(), "1".to_string())],
            "{dir}"
        );
        let b = m
            .to_bytes(&skpwright::WriteOptions::new().release(r))
            .unwrap()
            .bytes;
        assert_eq!(planes(&Model::parse(&b).unwrap()), planes(&m), "{dir}");

        // Two named planes.
        let mut m = Model::read(corpus("2017/section-plane-deactivated.skp")).unwrap();
        let mut n = 0;
        for s in m.geometry.iter_mut().flat_map(|r| &mut r.sections) {
            n += 1;
            s.name = format!("Cut {n}");
            s.symbol = format!("C{n}");
        }
        assert_eq!(n, 2);
        let b = m
            .to_bytes(&skpwright::WriteOptions::new().release(r))
            .unwrap()
            .bytes;

        let back = Model::parse(&b).unwrap();
        assert_eq!(planes(&back), planes(&m), "{dir}");
        assert_eq!(tail(&b), 3);
    }
}

#[test]
fn a_release_before_2018_holds_no_plane_names() {
    let mut m = Model::read(corpus("2017/section-plane.skp")).unwrap();
    m.geometry
        .iter_mut()
        .flat_map(|r| &mut r.sections)
        .for_each(|s| s.name = "Cut".into());
    let b = m
        .to_bytes(&skpwright::WriteOptions::new().release(Release::R2016))
        .unwrap()
        .bytes;
    assert_eq!(
        planes(&Model::parse(&b).unwrap()),
        [(String::new(), String::new())]
    );
}

#[test]
fn the_features_a_stream_release_cannot_hold_are_noted() {
    for (file, what) in [
        ("i-hatch-attrs", "hatch patterns"),
        ("m-metal", "physically based materials"),
        ("g-env", "environments"),
        ("h-snap", "snaps"),
        ("g-crs", "coordinate reference system"),
        ("proc-solid-union", "procedures"),
    ] {
        let m = Model::read(corpus(&format!("2027/{file}.skp"))).unwrap();
        for (_, r) in YEARS.into_iter().chain([("2017", Release::R2017)]) {
            let notes = m
                .to_bytes(&skpwright::WriteOptions::new().release(r))
                .unwrap()
                .notes
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>();
            assert!(
                notes.iter().any(|n| n.contains(what)),
                "{file} as {}: {notes:?}",
                r.number()
            );
        }
    }
    // The layer features are held from the release that stores them.
    for (file, what, holds) in [
        ("k-folder-hidden", "layer folders", Release::R2020),
        ("f-layer-linestyle", "layer line styles", Release::R2019),
    ] {
        let m = Model::read(corpus(&format!("2027/{file}.skp"))).unwrap();
        for (_, r) in YEARS.into_iter().chain([("2017", Release::R2017)]) {
            let notes = m
                .to_bytes(&skpwright::WriteOptions::new().release(r))
                .unwrap()
                .notes
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>();
            assert_eq!(
                notes.iter().any(|n| n.contains(what)),
                r < holds,
                "{file} as {}: {notes:?}",
                r.number()
            );
        }
    }
    // No features, no such notes.
    let m = Model::read(corpus("2017/box.skp")).unwrap();
    let notes = m
        .to_bytes(&skpwright::WriteOptions::new().release(Release::R2019))
        .unwrap()
        .notes
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>();
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn layer_line_styles_and_folders_survive_every_stream_release_that_holds_them() {
    // SketchUp's own 2019 and 2020 saves, written back unchanged.
    for (file, years) in [
        ("layer-linestyle.skp", vec![Release::R2019, Release::R2020]),
        ("layer-folder.skp", vec![Release::R2020]),
        ("layer-folders-two.skp", vec![Release::R2020]),
        ("layer-folders-nested.skp", vec![Release::R2020]),
        ("layer-folder-hidden.skp", vec![Release::R2020]),
    ] {
        for r in years {
            let dir = format!("{}/{file}", 2000 + r.number() as u32);
            let own = std::fs::read(corpus(&dir)).unwrap();
            let m = Model::parse(&own).unwrap();
            assert!(
                !m.features.layer_folders.is_empty() || !m.features.layer_line_styles.is_empty(),
                "{dir}"
            );
            let (bytes, notes) = {
                let w = m
                    .to_bytes(&skpwright::WriteOptions::new().release(r))
                    .unwrap();
                (
                    w.bytes,
                    w.notes.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
                )
            };
            assert!(notes.is_empty(), "{dir}: {notes:?}");
            let again = Model::parse(&bytes).unwrap();
            assert_eq!(again.features, m.features, "{dir}");
            assert_eq!(again.layers, m.layers, "{dir}");
        }
    }
    // The 2026 container's model gives the same features in the stream.
    let m = Model::read(corpus("2027/k-folder-hidden.skp")).unwrap();
    let bytes = m
        .to_bytes(&skpwright::WriteOptions::new().release(Release::R2020))
        .unwrap()
        .bytes;
    let back = Model::parse(&bytes).unwrap();
    assert_eq!(
        back.features.layer_folders.len(),
        m.features.layer_folders.len()
    );
}

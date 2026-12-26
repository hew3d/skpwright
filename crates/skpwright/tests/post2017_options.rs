//! Display options and guide dash patterns that SketchUp 2027 writes
//! (single-change files authored from the box model).

use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::ArchiveDocument as Document;
use skpwright::Release;

fn write(m: &Model) -> Vec<u8> {
    Document::from_model(m).unwrap().write().unwrap()
}

fn corpus(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel)
}

fn read(rel: &str) -> Model {
    Model::read(corpus(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

#[test]
fn one_changed_display_option_shows_in_its_field() {
    let base = read("2027/f-hatch-pattern.skp").rendering.unwrap();
    assert_eq!(base.display_text, Some(true));
    assert_eq!(base.display_dimensions, Some(true));
    assert_eq!(base.profiles_only, Some(false));
    assert_eq!(base.edge_type, Some(0));
    assert_eq!(base.edges_mode, None);

    let ro = read("2027/j-ro-display-text-off.skp").rendering.unwrap();
    assert_eq!(ro.display_text, Some(false));
    assert_eq!(ro.display_dimensions, Some(true));
    let ro = read("2027/j-ro-display-dims-off.skp").rendering.unwrap();
    assert_eq!(ro.display_dimensions, Some(false));
    assert_eq!(ro.display_text, Some(true));
    let ro = read("2027/j-ro-profiles-only.skp").rendering.unwrap();
    assert_eq!(ro.profiles_only, Some(true));
    let ro = read("2027/j-ro-edge-type-1.skp").rendering.unwrap();
    assert_eq!(ro.edge_type, Some(1));
    let ro = read("2027/j-ro-edge-mode-2.skp").rendering.unwrap();
    assert_eq!(ro.edges_mode, Some(2));
    assert!(ro.edges);
}

#[test]
fn the_display_options_survive_a_write() {
    for f in [
        "j-ro-display-text-off",
        "j-ro-display-dims-off",
        "j-ro-profiles-only",
        "j-ro-edge-type-1",
        "j-ro-edge-mode-2",
    ] {
        let m = read(&format!("2027/{f}.skp"));
        let back = Model::parse(&write(&m)).unwrap();
        assert_eq!(back.rendering, m.rendering, "{f}");
    }
}

const MASKS: [u16; 4] = [0x3333, 0x8888, 0xF0F0, 0x1C47];

fn masks(m: &Model) -> Vec<u16> {
    m.guides.iter().map(|g| g.stipple).collect()
}

#[test]
fn a_guide_keeps_its_dash_pattern() {
    assert_eq!(masks(&read("2027/j-guide-stipple.skp")), MASKS);
    for y in ["2018", "2019", "2020"] {
        assert_eq!(
            masks(&read(&format!("{y}/guide-stipple.skp"))),
            MASKS,
            "{y}"
        );
    }
    // A model with a plain guide is solid.
    assert_eq!(masks(&read("2017/guide.skp")), [0xFFFF]);
    // Across containers and releases.
    let m = read("2027/j-guide-stipple.skp");
    for r in [Release::R2018, Release::R2019, Release::R2020] {
        let (bytes, notes) = {
            let w = m
                .to_bytes(&skpwright::WriteOptions::new().release(r))
                .unwrap();
            (
                w.bytes,
                w.notes.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
            )
        };
        assert!(notes.iter().all(|n| !n.contains("dash")), "{notes:?}");
        assert_eq!(masks(&Model::parse(&bytes).unwrap()), MASKS);
    }
    assert_eq!(masks(&Model::parse(&write(&m)).unwrap()), MASKS);
    // A release before 2018 stores none, and says so.
    let (bytes, notes) = {
        let w = m
            .to_bytes(&skpwright::WriteOptions::new().release(Release::R2017))
            .unwrap();
        (
            w.bytes,
            w.notes.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
        )
    };
    assert!(
        notes.iter().any(|n| n.contains("guide dash patterns")),
        "{notes:?}"
    );
    assert_eq!(masks(&Model::parse(&bytes).unwrap()), [0xFFFF; 4]);
}

#[test]
fn the_stream_releases_keep_page_times_layer_behavior_and_camera_width() {
    for y in ["2018", "2019", "2020", "2027"] {
        let (pages, behavior, width) = if y == "2027" {
            (
                "2027/k-page-times.skp",
                "2027/f-layer-pagebehavior.skp",
                "2027/j-camera-width.skp",
            )
        } else {
            (
                &*format!("{y}/page-times.skp"),
                &*format!("{y}/layer-pagebehavior.skp"),
                &*format!("{y}/camera-width.skp"),
            )
        };
        let m = read(pages);
        let extra = &m.features.scene_pages;
        assert_eq!(extra.len(), 1, "{y}");
        assert_eq!(extra[0].1.transition_s, Some(1.25), "{y}");
        assert_eq!(extra[0].1.delay_s, Some(3.5), "{y}");
        assert_eq!(read(behavior).features.layer_page_behavior, [(1, 1)], "{y}");
        assert_eq!(read(width).camera.unwrap().image_width, 50.0, "{y}");
    }
    // A page's times and a layer's behavior write to the stream and back.
    let m = read("2027/k-page-times.skp");
    let (bytes, notes) = {
        let w = m
            .to_bytes(&skpwright::WriteOptions::new().release(Release::R2019))
            .unwrap();
        (
            w.bytes,
            w.notes.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
        )
    };
    assert!(
        notes.iter().all(|n| !n.contains("page extras")),
        "{notes:?}"
    );
    assert_eq!(
        Model::parse(&bytes).unwrap().features.scene_pages,
        m.features.scene_pages
    );
    let m = read("2027/f-layer-pagebehavior.skp");
    let (bytes, notes) = {
        let w = m
            .to_bytes(&skpwright::WriteOptions::new().release(Release::R2017))
            .unwrap();
        (
            w.bytes,
            w.notes.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
        )
    };
    assert!(
        notes.iter().all(|n| !n.contains("page behaviors")),
        "{notes:?}"
    );
    assert_eq!(
        Model::parse(&bytes).unwrap().features.layer_page_behavior,
        m.features.layer_page_behavior
    );
}

#[test]
fn a_release_3_scene_has_no_invented_times() {
    let m = read("3/annotation-order.skp");
    assert!(!m.scenes.is_empty());
    assert!(m.features.scene_pages.is_empty());
}

#[test]
fn what_a_release_cannot_hold_is_noted() {
    // Page times in release 3, hidden objects before 2020.
    let mut m = read("2027/k-page-times.skp");
    let notes = m
        .to_bytes(&skpwright::WriteOptions::new().release(Release::R3))
        .unwrap()
        .notes
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>();
    assert!(notes.iter().any(|n| n.contains("page extras")), "{notes:?}");
    m = read("2027/g-render-hidden.skp");
    let ro = m.rendering.as_mut().unwrap();
    (ro.hidden_geometry, ro.hidden_objects) = (false, true);
    for r in [Release::R2017, Release::R2019] {
        let notes = m
            .to_bytes(&skpwright::WriteOptions::new().release(r))
            .unwrap()
            .notes
            .iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>();
        assert!(
            notes.iter().any(|n| n.contains("hidden_objects")),
            "{notes:?}"
        );
    }
    let (bytes, notes) = {
        let w = m
            .to_bytes(&skpwright::WriteOptions::new().release(Release::R2020))
            .unwrap();
        (
            w.bytes,
            w.notes.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
        )
    };
    assert!(
        notes.iter().all(|n| !n.contains("hidden_objects")),
        "{notes:?}"
    );
    assert!(
        Model::parse(&bytes)
            .unwrap()
            .rendering
            .unwrap()
            .hidden_objects
    );
    // The modified flag has a stream word, and a plain current-settings
    // copy makes no record, so nothing is left out.
    let m = read("2027/j-ro-edge-type-1.skp");
    assert!(m.style_modified);
    let w = m
        .to_bytes(&skpwright::WriteOptions::new().release(Release::R2020))
        .unwrap();
    assert!(
        w.notes
            .iter()
            .all(|n| !n.to_string().contains("current style")),
        "{:?}",
        w.notes
    );
    assert!(Model::parse(&w.bytes).unwrap().style_modified);
}

#[test]
fn a_camera_image_width_survives_every_stream_release_that_holds_it() {
    let m = read("2027/j-camera-width.skp");
    for r in [Release::R2017, Release::R2019, Release::R2020] {
        let bytes = m
            .to_bytes(&skpwright::WriteOptions::new().release(r))
            .unwrap()
            .bytes;
        assert_eq!(
            Model::parse(&bytes).unwrap().camera.unwrap().image_width,
            50.0
        );
    }
}

#[test]
fn copy_along_and_follow_me_procedures_read_and_survive_a_write() {
    for (file, name, placement, results) in [
        (
            "proc-copyalong-entire",
            "SU.CopyAlong",
            Some("entire_curve"),
            9,
        ),
        ("proc-copyalong-corners", "SU.CopyAlong", Some("corners"), 2),
        (
            "proc-copyalong-segment",
            "SU.CopyAlong",
            Some("segments"),
            9,
        ),
        ("proc-followme", "SU.Extrude", None, 1),
    ] {
        let m = read(&format!("2027/{file}.skp"));
        let p = &m.features.procedures;
        assert_eq!(p.len(), 1, "{file}");
        assert_eq!(p[0].name, name, "{file}");
        assert_eq!(p[0].results.len(), results, "{file}");
        match placement {
            Some(mode) => assert!(
                p[0].parameters
                    .contains(&format!("\"placement_mode\":\"{mode}\"")),
                "{file}: {}",
                p[0].parameters
            ),
            None => assert_eq!(p[0].parameters, "", "{file}"),
        }
        let back = Model::parse(&write(&m)).unwrap();
        assert_eq!(back.features.procedures, m.features.procedures, "{file}");
        let notes = m
            .to_bytes(&skpwright::WriteOptions::new().release(Release::R2020))
            .unwrap()
            .notes
            .iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>();
        assert!(
            notes.iter().any(|n| n.contains("procedures")),
            "{file}: {notes:?}"
        );
    }
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[test]
fn snaps_keep_skew_axes_and_the_third_vector_is_a_cross_product() {
    for (file, count) in [("skew", 1), ("tilt", 1), ("two", 2)] {
        let m = read(&format!("2027/j-snap-{file}.skp"));
        assert_eq!(m.features.snaps.len(), count, "{file}");
        for s in &m.features.snaps {
            let c = cross(s.x_axis, s.normal);
            for (a, b) in c.iter().zip(&s.third_axis) {
                assert!((a - b).abs() < 1e-12, "{file}: {s:?}");
            }
        }
        let back = Model::parse(&write(&m)).unwrap();
        assert_eq!(back.features.snaps, m.features.snaps, "{file}");
    }
    let s = &read("2027/j-snap-skew.skp").features.snaps[0];
    assert_eq!(s.x_axis, [0.6, 0.8, 0.0]);
    assert!((s.position_m[0] - 4.0 * 0.0254).abs() < 1e-12);
}

#[test]
fn a_coordinate_system_keeps_its_datum_projection_unit_and_names() {
    type Check = fn(&skpwright::Crs) -> bool;
    let cases: [(&str, Check); 7] = [
        ("datum", |c| c.geodetic_datum == "NAD83"),
        ("vert", |c| c.vertical_datum == "NAVD88"),
        ("proj", |c| c.map_projection == "UTM"),
        ("tgl", |c| c.tgl_id == "tgl-1"),
        ("cal", |c| c.calibration_file_name == "cal.txt"),
        ("unit-feet", |c| {
            c.map_unit == "foot" && c.map_unit_meters == Some(0.3048)
        }),
        ("unit-us_survey_feet", |c| {
            c.map_unit == "US survey foot"
                && c.map_unit_meters
                    .is_some_and(|m| (m - 0.3048006096).abs() < 1e-9)
        }),
    ];
    for (file, check) in cases {
        let m = read(&format!("2027/j-crs-{file}.skp"));
        let c = m.features.crs.as_ref().unwrap();
        assert!(check(c) && c.unknown.is_empty(), "{file}: {c:?}");
        let back = Model::parse(&write(&m)).unwrap();
        assert_eq!(back.features.crs, m.features.crs, "{file}");
    }
}

/// Model Info ▸ Text's leader and Model Info ▸ Dimensions' Expert
/// Dimension Settings (`corpus/2027/n-text-*`, `n-dim-*`; the four
/// changes together in the 2019 and 2020 `annotation-defaults.skp`).
#[test]
fn annotation_defaults_read_and_write_in_both_containers() {
    let base = read("2027/f-hatch-pattern.skp");
    let (t, d) = (
        base.text_defaults.clone().unwrap(),
        base.dimension_defaults.clone().unwrap(),
    );
    assert_eq!(t.leader, 2);
    assert!(d.radius_prefix && !d.hide_foreshortened && !d.hide_small);
    assert!(!d.highlight_non_associated);
    let one = |f: &str| {
        let m = read(&format!("2027/{f}.skp"));
        (m.text_defaults.unwrap(), m.dimension_defaults.unwrap())
    };
    assert_eq!(one("n-text-leader-viewbased").0.leader, 1);
    let (_, x) = one("n-dim-no-prefix");
    assert!(!x.radius_prefix && !x.hide_foreshortened && !x.hide_small);
    let (_, x) = one("n-dim-hide-foreshortened");
    assert!(x.radius_prefix && x.hide_foreshortened && !x.hide_small);
    let (_, x) = one("n-dim-hide-small");
    assert!(x.radius_prefix && !x.hide_foreshortened && x.hide_small);
    let (_, x) = one("n-dim-highlight");
    assert!(x.highlight_non_associated && x.radius_prefix);
    for y in ["2019", "2020"] {
        let m = read(&format!("{y}/annotation-defaults.skp"));
        let (t, d) = (
            m.text_defaults.clone().unwrap(),
            m.dimension_defaults.clone().unwrap(),
        );
        assert_eq!(t.leader, 1, "{y}");
        assert!(
            !d.radius_prefix && d.hide_foreshortened && d.hide_small,
            "{y}"
        );
        // Written to the other container and to a stream release, and
        // read back.
        let back = Model::parse(&write(&m)).unwrap();
        assert_eq!(back.text_defaults.unwrap().leader, 1, "{y} as 2026");
        assert_eq!(back.dimension_defaults, m.dimension_defaults, "{y} as 2026");
        for r in [Release::R6, Release::R2017] {
            let doc = skpwright::unstable::StreamDocument::from_model(&m, r).unwrap();
            let back = Model::parse(&doc.write()).unwrap();
            assert_eq!(
                back.text_defaults.unwrap().leader,
                1,
                "{y} as {}",
                r.number()
            );
            assert_eq!(
                back.dimension_defaults,
                m.dimension_defaults,
                "{y} as {}",
                r.number()
            );
        }
    }
}

/// Styles ▸ Edit ▸ Edge Settings ▸ Dashes (`0x734c`; the byte 2019 adds
/// to the display settings).
#[test]
fn the_dashes_switch_reads_and_writes() {
    assert_eq!(
        read("2027/f-hatch-pattern.skp").rendering.unwrap().dashes,
        Some(true)
    );
    let m = read("2027/n-ro-dashes-off.skp");
    assert_eq!(m.rendering.as_ref().unwrap().dashes, Some(false));
    let bytes = write(&m);
    let back = Model::parse(&bytes).unwrap();
    assert_eq!(back.rendering.unwrap().dashes, Some(false));
    // The current-settings document holds the switch as item 1016, as
    // SketchUp writes it.
    let doc = Document::open(&bytes).unwrap();
    let name = doc
        .entry_names()
        .into_iter()
        .find(|n| n.ends_with("_1/style.xml"))
        .unwrap()
        .to_string();
    let xml = String::from_utf8(doc.entry(&name).unwrap().to_vec()).unwrap();
    let at = xml.find("<sty:item id=\"1016\">").unwrap();
    assert!(xml[at..at + 80].contains(">0<"), "{}", &xml[at..at + 80]);
    for y in ["2019", "2020"] {
        let m = read(&format!("{y}/edge-dashes-off.skp"));
        assert_eq!(m.rendering.as_ref().unwrap().dashes, Some(false), "{y}");
        assert_eq!(
            read(&format!("{y}/box.skp")).rendering.unwrap().dashes,
            Some(true),
            "{y}"
        );
        let back = Model::parse(&write(&m)).unwrap();
        assert_eq!(back.rendering.unwrap().dashes, Some(false), "{y} as 2026");
        for (r, kept) in [
            (Release::R2018, false),
            (Release::R2019, true),
            (Release::R2020, true),
        ] {
            let doc = skpwright::unstable::StreamDocument::from_model(&m, r).unwrap();
            let noted = doc.notes().iter().any(|n| n.message().contains("dashes"));
            assert_eq!(noted, !kept, "{y} as {}: {:?}", r.number(), doc.notes());
            let back = Model::parse(&doc.write()).unwrap();
            let want = if kept { Some(false) } else { None };
            assert_eq!(
                back.rendering.unwrap().dashes,
                want,
                "{y} as {}",
                r.number()
            );
        }
    }
}

/// The current style's modified flag (`0x697c`, the stream's u32 after
/// the current settings) follows whether the current settings differ
/// from the active style: set by a style setting changed, clear once it
/// is changed back or the style is updated, untouched by a display
/// setting no style item holds (fog).
#[test]
fn the_style_modified_flag_follows_the_difference() {
    let modified = |f: &str| read(&format!("2027/{f}.skp")).style_modified;
    assert!(modified("n-style-edge-colour"));
    assert!(modified("n-ro-dashes-off"));
    assert!(!modified("n-style-edge-colour-restored"));
    assert!(!modified("n-style-edge-colour-updated"));
    assert!(!modified("n-ro-fog"));
    assert!(!modified("f-hatch-pattern"));
}

/// A diffusion image and an overlay are not stored: the files that add
/// one hold the base file's entries apart from `meta/meta.dat`.
#[test]
fn diffusion_images_and_overlays_leave_no_trace() {
    let entries = |f: &str| {
        let d = std::fs::read(corpus(&format!("2027/{f}.skp"))).unwrap();
        let doc = Document::open(&d).unwrap();
        let mut v: Vec<(String, Vec<u8>)> = doc
            .entry_names()
            .into_iter()
            .filter(|n| *n != "meta/meta.dat")
            .map(|n| (n.to_string(), doc.entry(n).unwrap().to_vec()))
            .collect();
        v.sort();
        v
    };
    let base = entries("n-base");
    assert!(base.iter().any(|(n, _)| n == "model.dat"));
    for f in ["n-diffusion-image", "n-overlay"] {
        assert!(entries(f) == base, "{f}");
    }
}

/// The 2020 saves of the files that add a diffusion image or an overlay
/// equal the 2020 save of the base apart from the 16-byte id at 0x34
/// and the byte at 0xc4 of the header (`corpus/pairs/save2020`).
#[test]
fn diffusion_images_and_overlays_leave_no_trace_in_2020_saves() {
    let base = std::fs::read(corpus("pairs/save2020/n-base.skp")).unwrap();
    for f in ["n-diffusion-image", "n-overlay"] {
        let d = std::fs::read(corpus(&format!("pairs/save2020/{f}.skp"))).unwrap();
        assert_eq!(d.len(), base.len(), "{f}");
        let diff: Vec<usize> = (0..d.len()).filter(|&i| d[i] != base[i]).collect();
        assert!(
            diff.iter().all(|&i| (0x34..0x44).contains(&i) || i == 0xc4),
            "{f}: {diff:x?}"
        );
    }
}

//! The model revision of the 2026 container (spec §16.27): read from
//! `meta/meta.dat` and cross-checked with the header, a newer revision
//! read as the newest known, the revision a written file declares, the
//! revision-17 writer leaving out what only 18 holds, and the save
//! history.

mod common;

use common::{corpus_bytes, model};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::raw::{Features, Material};
use skpwright::unstable::{ArchiveDocument as Document, ArchiveTarget, Revision};
use skpwright::{Diagnostic, Feature, PbrMaterial, SaveEntry, WriteEnv};

fn env() -> WriteEnv {
    WriteEnv::new(1_800_000_000, 11)
}

fn newer(m: &Model) -> Option<(u16, u16, usize)> {
    m.diagnostics.iter().find_map(|d| match d {
        Diagnostic::NewerRevision {
            revision,
            read_as,
            unknown_records,
        } => Some((*revision, *read_as, *unknown_records)),
        _ => None,
    })
}

fn mismatch(m: &Model) -> Option<(u16, u8)> {
    m.diagnostics.iter().find_map(|d| match d {
        Diagnostic::RevisionMismatch { meta, header } => Some((*meta, *header)),
        _ => None,
    })
}

/// A file with `meta/meta.dat`'s `0x74` set to `rev`, the rest kept.
fn stamp_meta_revision(file: &[u8], rev: u16) -> Vec<u8> {
    let mut doc = Document::open(file).unwrap();
    let mut meta = doc.entry("meta/meta.dat").unwrap().to_vec();
    let at = meta
        .windows(6)
        .position(|w| w == [0x74, 0, 2, 0, 0, 0])
        .expect("0x74")
        + 6;
    meta[at..at + 2].copy_from_slice(&rev.to_le_bytes());
    doc.set_entry("meta/meta.dat", meta);
    doc.write().unwrap()
}

#[test]
fn every_2026_file_is_revision_17_and_every_2027_file_18() {
    for (dir, rev) in [("2026", Revision::R17), ("2027", Revision::R18)] {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus")
            .join(dir);
        let mut n = 0;
        for e in std::fs::read_dir(&path).unwrap() {
            let name = e.unwrap().file_name().into_string().unwrap();
            // The `rev-` files are stamped variants (corpus/2027/README.md).
            if !name.ends_with(".skp") || name.starts_with("rev-") {
                continue;
            }
            let rel = format!("{dir}/{name}");
            let m = model(&rel);
            assert_eq!(m.revision(), Some(rev.number()), "{rel}");
            assert_eq!(mismatch(&m), None, "{rel}");
            let doc = Document::open(&corpus_bytes(&rel)).unwrap();
            assert_eq!(doc.revision(), Some(rev), "{rel}");
            n += 1;
        }
        assert!(n > 50, "{dir}: {n} files");
    }
    let t = model("third-party/theater-2026.skp");
    assert_eq!(t.revision(), Some(17));
    // A stream-container model has none.
    assert_eq!(model("2017/box.skp").revision(), None);
    assert!(model("2017/box.skp").save_history().is_empty());
}

#[test]
fn the_stamped_revision_files_read_with_their_revision() {
    // Revision 0 opens in SketchUp 2027 and reads as itself.
    let m = model("2027/rev-r74-0-box.skp");
    assert_eq!(m.revision(), Some(0));
    assert_eq!(mismatch(&m), Some((0, 0x11)));
    // Revision 17 with a hatch pattern: read as 17, the hatch kept.
    let m = model("2027/rev-r74-17-hatch.skp");
    assert_eq!(m.revision(), Some(17));
    assert_eq!(mismatch(&m), None);
    assert_eq!(m.features.hatch_patterns.len(), 1);
    // A header byte of 99 beside a meta revision of 18: the meta wins.
    let m = model("2027/rev-hdr-99.skp");
    assert_eq!(m.revision(), Some(18));
    assert_eq!(mismatch(&m), Some((18, 99)));
    assert_eq!(newer(&m), None);
    // The version label, 0x76 and 0x77 do not change the revision.
    for f in ["rev-ver-25", "rev-r76-99", "rev-r77-9"] {
        let m = model(&format!("2027/{f}.skp"));
        assert_eq!(m.revision(), Some(18), "{f}");
        assert_eq!(m.features.hatch_patterns.len(), 1, "{f}");
    }
    assert_eq!(model("2027/rev-ver-25.skp").version, "{25.0.000}");
}

#[test]
fn a_newer_revision_reads_as_the_newest_with_a_note() {
    // SketchUp 2027 refuses this file; the reader reads it as 18.
    let m = model("2027/rev-r74-19-refused.skp");
    assert_eq!(m.revision(), Some(18));
    assert_eq!(newer(&m), Some((19, 18, 0)));
    assert_eq!(m.features.hatch_patterns.len(), 1);
    let doc = Document::open(&corpus_bytes("2027/rev-r74-19-refused.skp")).unwrap();
    assert_eq!(doc.revision(), Some(Revision(19)));

    // A synthetic one: the corpus box with 0x74 = 19 and a record no
    // revision is known to hold added at the top level.
    let file = stamp_meta_revision(&corpus_bytes("2026/box.skp"), 19);
    let mut doc = Document::open(&file).unwrap();
    let mut root = doc.tree().unwrap();
    if let skpwright::unstable::Body::Kids(kids) = &mut root.body {
        kids.push(skpwright::unstable::Record::u32(0x0299, 5));
    }
    doc.set_tree(&root);
    let m = Model::parse(&doc.write().unwrap()).unwrap();
    assert_eq!(m.revision(), Some(18));
    assert_eq!(newer(&m), Some((19, 18, 1)));
    assert_eq!(mismatch(&m), Some((19, 0x11)));
    let base = model("2026/box.skp");
    assert_eq!(m.geometry.len(), base.geometry.len());
    assert_eq!(
        m.geometry[0].mesh.faces.len(),
        base.geometry[0].mesh.faces.len()
    );
}

#[test]
fn by_content_picks_the_lowest_revision_that_holds_the_model() {
    let check = |m: &Model, rev: Revision, label: &str| {
        let (bytes, _) = m.to_archive_with(ArchiveTarget::ByContent, env()).unwrap();
        let back = Model::parse(&bytes).unwrap();
        assert_eq!(back.revision(), Some(rev.number()));
        assert_eq!(back.version, label);
        assert_eq!(mismatch(&back), None);
        let doc = Document::open(&bytes).unwrap();
        assert_eq!(doc.revision(), Some(rev));
        back
    };
    // A model of the stream container without post-2017 features.
    let m = model("2017/box.skp");
    assert_eq!(m.min_revision(), 17);
    check(&m, Revision::R17, "{26.2.0}");
    // The corpus box of each revision keeps its revision.
    check(&model("2026/box.skp"), Revision::R17, "{26.2.0}");
    let h = model("2027/f-hatch-pattern.skp");
    assert_eq!(h.features_used(), vec![Feature::HatchPatterns]);
    assert_eq!(h.min_revision(), 18);
    check(&h, Revision::R18, "{27.0.267}");
    // A revision-17 file with a hatch is written at 18.
    check(
        &model("2027/rev-r74-17-hatch.skp"),
        Revision::R18,
        "{27.0.267}",
    );
    // A revision-0 file is written at 17, the lowest written.
    check(&model("2027/rev-r74-0-box.skp"), Revision::R17, "{26.2.0}");
    // A newer revision is written as 18.
    check(
        &model("2027/rev-r74-19-refused.skp"),
        Revision::R18,
        "{27.0.267}",
    );

    // A re-save keeps the file's revision unless an edit needs more: the
    // 2026 box with a hatch pattern added goes to 18.
    let mut m = model("2026/box.skp");
    m.features.hatch_patterns = h.features.hatch_patterns.clone();
    check(&m, Revision::R18, "{27.0.267}");
    // A model of SketchUp 2027 without any post-2017 feature stays at 18.
    let mut m = model("2027/f-hatch-pattern.skp");
    m.features = Default::default();
    assert_eq!(m.min_revision(), 17);
    check(&m, Revision::R18, "{27.0.267}");
}

#[test]
fn revision_17_leaves_out_what_only_18_holds() {
    let h = model("2027/f-material-hatch.skp");
    assert!(h.features.material_hatch.len() == 1);
    let (bytes, notes) = h
        .to_archive_with(ArchiveTarget::Revision(Revision::R17), env())
        .unwrap();
    let back = Model::parse(&bytes).unwrap();
    assert_eq!(back.revision(), Some(17));
    assert_eq!(back.version, "{26.2.0}");
    // What is left is the promo state of `HatchMat`, which the row holds.
    let hatched = back
        .materials
        .iter()
        .position(|m| {
            matches!(m, Material::Solid { name, .. } | Material::Textured { name, .. }
                if name == "HatchMat")
        })
        .expect("HatchMat");
    let kept = PbrMaterial {
        promo_state: 2,
        trans_unused: Some(0.5),
        ..PbrMaterial::default()
    };
    assert_eq!(back.features.material_pbr, [(hatched, kept)]);
    let rest = Features {
        material_pbr: Vec::new(),
        ..back.features.clone()
    };
    assert!(rest.is_empty(), "{rest:?}");
    assert_eq!(back.materials.len(), h.materials.len());
    for want in [
        "revision 17 does not hold hatch patterns; 1 left out",
        "revision 17 does not hold material hatch patterns; 1 left out",
    ] {
        assert!(
            notes.iter().any(|n| n.message().starts_with(want)),
            "{want}: {notes:?}"
        );
    }
    // The archive holds no hatch pattern entry and no 2027-only section.
    let doc = Document::open(&bytes).unwrap();
    assert!(doc
        .entry_names()
        .iter()
        .all(|n| !n.starts_with("hatchpatterns/")));

    // A section plane's hatch and the section hatch of the display
    // settings go with the patterns.
    for (f, want) in [
        ("f-section-hatch", "section plane hatch patterns"),
        (
            "g-render-hatch",
            "the section hatch of the display settings",
        ),
        ("h-snap", "snaps"),
        ("g-crs", "the coordinate reference system"),
        ("g-env", "environments"),
        ("proc-solid-union", "procedures"),
    ] {
        let m = model(&format!("2027/{f}.skp"));
        let (bytes, notes) = m
            .to_archive_with(ArchiveTarget::Revision(Revision::R17), env())
            .unwrap();
        assert!(
            notes.iter().any(|n| n
                .message()
                .starts_with(&format!("revision 17 does not hold {want};"))),
            "{f}: {notes:?}"
        );
        let back = Model::parse(&bytes).unwrap_or_else(|e| panic!("{f}: {e}"));
        assert_eq!(back.revision(), Some(17), "{f}");
        assert_eq!(back.min_revision(), 17, "{f}");
        assert!(
            back.rendering
                .as_ref()
                .is_none_or(|r| r.default_section_fill_style.is_none()),
            "{f}"
        );
    }

    // Revision 18 writes everything, with no note about revisions.
    let (bytes, notes) = h
        .to_archive_with(ArchiveTarget::Revision(Revision::R18), env())
        .unwrap();
    assert!(
        notes.iter().all(|n| !n.message().contains("revision")),
        "{notes:?}"
    );
    let back = Model::parse(&bytes).unwrap();
    assert_eq!(back.revision(), Some(18));
    assert_eq!(back.features.hatch_patterns, h.features.hatch_patterns);
    assert_eq!(back.features.material_hatch, h.features.material_hatch);

    // A plain model at revision 17 has nothing to leave out.
    let (_, notes) = model("2026/box.skp")
        .to_archive_with(ArchiveTarget::Revision(Revision::R17), env())
        .unwrap();
    assert!(
        notes.iter().all(|n| !n.message().contains("revision")),
        "{notes:?}"
    );
}

#[test]
fn only_revisions_17_and_18_are_written() {
    let m = model("2026/box.skp");
    for r in [0, 16, 19, 99] {
        let e = m
            .to_archive_with(ArchiveTarget::Revision(Revision(r)), env())
            .unwrap_err();
        assert!(e.to_string().contains("revision 17 or 18"), "{r}: {}", e);
        assert!(Document::from_model_for(&m, ArchiveTarget::Revision(Revision(r))).is_err());
    }
    // The 2027 box at 17: written as a 2026 file.
    let doc = Document::from_model_for(
        &model("2027/f-hatch-pattern.skp"),
        ArchiveTarget::Revision(Revision::R17),
    )
    .unwrap();
    assert_eq!(doc.version(), "{26.2.0}");
    assert_eq!(doc.revision(), Some(Revision::R17));
    assert!(!doc.notes().is_empty());
}

#[test]
fn the_save_history_is_read_and_carried() {
    // A 2017 model converted by the web app, then a SketchUp 2027 save.
    let web = model("2026/box.skp");
    let apps: Vec<&str> = web.save_history().iter().map(|e| e.app.as_str()).collect();
    assert_eq!(apps, ["Pre SU 2021", "SketchUp Web"]);
    assert_eq!(web.save_history()[1].build, 0x06ac60d8);
    let desk = model("2027/f-hatch-pattern.skp");
    let apps: Vec<&str> = desk.save_history().iter().map(|e| e.app.as_str()).collect();
    assert_eq!(apps, ["Pre SU 2021", "SketchUp Client (MacQt) 27.0.267"]);
    assert_eq!(desk.save_history()[1].build, 0xb46a_5c8d_b7a4_1a4f);
    // Every corpus file of the 2026 container starts with the entry of
    // its 2017 ancestry.
    for rel in [
        "2026/house.skp",
        "2027/g-crs.skp",
        "third-party/theater-2026.skp",
    ] {
        let m = model(rel);
        assert_eq!(m.save_history()[0].app, "Pre SU 2021", "{rel}");
        assert!(m.save_history().len() >= 2, "{rel}");
    }

    // SketchUp 2027 saving a web-app file appends its entry; saving its
    // own updates the last entry's time.
    let resaved = model("2027/rev-resave-box.skp");
    let apps: Vec<&str> = resaved
        .save_history()
        .iter()
        .map(|e| e.app.as_str())
        .collect();
    assert_eq!(
        apps,
        [
            "Pre SU 2021",
            "SketchUp Web",
            "SketchUp Client (MacQt) 27.0.267"
        ]
    );
    assert_eq!(resaved.revision(), Some(18));
    assert_eq!(resaved.save_history()[1].time, web.save_history()[1].time);
    let resaved = model("2027/rev-resave-hatch.skp");
    assert_eq!(resaved.save_history().len(), 2);
    assert_eq!(resaved.save_history()[0], desk.save_history()[0]);
    assert!(resaved.save_history()[1].time > desk.save_history()[1].time);

    // The writer does the same: a write by the application of the last
    // entry updates its time; a write by another appends one.
    let (bytes, _) = web
        .to_archive_with(ArchiveTarget::ByContent, env())
        .unwrap();
    let back = Model::parse(&bytes).unwrap();
    assert_eq!(back.save_history().len(), 2);
    assert_eq!(back.save_history()[0], web.save_history()[0]);
    assert_eq!(back.save_history()[1].time, 1_800_000_000);
    let (bytes, _) = web
        .to_archive_with(ArchiveTarget::Revision(Revision::R18), env())
        .unwrap();
    let back = Model::parse(&bytes).unwrap();
    // The carried entries keep their application and time and take the
    // numbers SketchUp 2027 gave them when it saved this file again.
    let oracle = model("2027/rev-resave-box.skp");
    let want: Vec<SaveEntry> = web
        .save_history()
        .iter()
        .zip(oracle.save_history())
        .map(|(e, saved)| SaveEntry {
            build: saved.build,
            ..e.clone()
        })
        .collect();
    assert_eq!(back.save_history()[..2], want[..]);
    assert_eq!(
        back.save_history()[2],
        SaveEntry {
            app: "SketchUp Client (MacQt) 27.0.267".into(),
            time: 1_800_000_000,
            build: 0xb46a_5c8d_b7a4_1a4f,
        }
    );
    // A model without a history gets the one of a converted model.
    let (bytes, _) = model("2017/box.skp")
        .to_archive_with(ArchiveTarget::ByContent, env())
        .unwrap();
    let apps: Vec<String> = Model::parse(&bytes)
        .unwrap()
        .save_history()
        .iter()
        .map(|e| e.app.clone())
        .collect();
    assert_eq!(apps, ["Pre SU 2021", "SketchUp Web"]);
}

#[test]
fn the_stamped_files_round_trip_and_edits_keep_the_revision() {
    for f in [
        "rev-r74-19-refused",
        "rev-r74-17-hatch",
        "rev-r74-0-box",
        "rev-hdr-99",
        "rev-ver-25",
        "rev-r76-99",
        "rev-r77-9",
    ] {
        let file = corpus_bytes(&format!("2027/{f}.skp"));
        let mut doc = Document::open(&file).unwrap();
        assert_eq!(doc.write().unwrap(), file, "{f}");
        let rev = doc.revision();
        let pid = doc.model().unwrap().geometry[0].mesh.faces[0].pid;
        doc.set_hidden(pid, true).unwrap();
        let edited = doc.write().unwrap();
        assert_eq!(Document::open(&edited).unwrap().revision(), rev, "{f}");
    }
}

fn malformed(m: &Model) -> Vec<&str> {
    m.diagnostics
        .iter()
        .filter_map(|d| match d {
            Diagnostic::MalformedMeta { detail } => Some(detail.as_str()),
            _ => None,
        })
        .collect()
}

/// `box.skp` with `meta/meta.dat` replaced (at least four bytes, so the
/// integrity word can be recomputed).
fn with_meta(meta: Vec<u8>) -> Vec<u8> {
    let mut doc = Document::open(&corpus_bytes("2026/box.skp")).unwrap();
    doc.set_entry("meta/meta.dat", meta);
    doc.write().unwrap()
}

#[test]
fn a_damaged_meta_dat_reads_with_a_diagnostic_and_never_panics() {
    let rec = |tag: u16, body: &[u8]| {
        let mut v = tag.to_le_bytes().to_vec();
        v.extend((body.len() as u32).to_le_bytes());
        v.extend(body);
        v
    };
    let mut overclaim = 0x78u16.to_le_bytes().to_vec();
    overclaim.extend(0xFFFF_FFFFu32.to_le_bytes());
    overclaim.extend([1, 2, 3, 4]);
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("garbage", vec![0xFF; 64], "does not parse"),
        (
            "missing 0x74",
            rec(0x64, &rec(0x66, &[0; 16])),
            "no model revision",
        ),
        (
            "0x74 of one byte",
            rec(0x64, &rec(0x74, &[18])),
            "holds 1 bytes",
        ),
        (
            "0x74 of 65535 bytes",
            rec(0x64, &rec(0x74, &vec![0; 65535])),
            "holds 65535 bytes",
        ),
        (
            "0x78 overclaiming",
            rec(0x64, &[rec(0x74, &[18, 0]), overclaim].concat()),
            "damaged",
        ),
        (
            "0x78 junk",
            rec(0x64, &[rec(0x74, &[18, 0]), rec(0x78, &[9; 9])].concat()),
            "save history",
        ),
    ];
    for (name, meta, want) in cases {
        let file = with_meta(meta);
        let m = Model::parse(&file).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert!(
            malformed(&m).iter().any(|d| d.contains(want)),
            "{name}: {:?}",
            malformed(&m)
        );
        // The geometry is untouched; without a usable 0x74 the header byte
        // (17 in box.skp) is the revision.
        assert_eq!(
            m.geometry.len(),
            model("2026/box.skp").geometry.len(),
            "{name}"
        );
        if name.starts_with("0x78") {
            assert_eq!(m.revision(), Some(18), "{name}");
        } else {
            assert_eq!(m.revision(), Some(17), "{name}");
        }
        // Informational: not a desync, and visible in the JSON.
        assert!(m.diagnostics.iter().all(|d| !d.is_desync()), "{name}");
        assert!(m.to_json().contains("malformed_meta"), "{name}");
    }
    // A sound file reports none.
    assert!(malformed(&model("2026/box.skp")).is_empty());
    assert!(malformed(&model("2027/f-hatch-pattern.skp")).is_empty());
}

#[test]
fn the_json_shows_a_clamped_revision_and_a_header_mismatch() {
    let m = model("2027/rev-r74-19-refused.skp");
    let json = m.to_json();
    assert!(json.contains("\"revision\":18"), "{json:.200}");
    assert!(json.contains("newer_revision"));
    let m = model("2027/rev-hdr-99.skp");
    assert!(m.to_json().contains("revision_mismatch"));
    // Nothing is added to the JSON of an ordinary file.
    assert!(!model("2026/box.skp").to_json().contains("\"diagnostics\""));
}

#[test]
fn removing_an_entry_never_leaves_a_stale_integrity_word() {
    let word = |b: &[u8]| {
        let at = b.windows(4).position(|w| w == b"PK\x03\x04").unwrap();
        b[at - 4..at].to_vec()
    };
    // Before meta.dat, which moves off the third place, and after it
    // (`integrity_word.rs` checks the value).
    for (rel, name) in [
        ("2026/box.skp", "meta/preview_thumbnail.png"),
        (
            "2027/f-hatch-pattern.skp",
            "hatchpatterns/Hatch One_1/thumbnail.jpg",
        ),
    ] {
        let file = corpus_bytes(rel);
        let mut doc = Document::open(&file).unwrap();
        assert!(doc.remove_entry(name));
        let out = doc.write().unwrap();
        assert_ne!(word(&out), word(&file), "{rel}: the word is recomputed");
        Document::open(&out).unwrap();
    }
}

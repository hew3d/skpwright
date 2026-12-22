//! Phase 5.2 / 5.3 / 5.4 acceptance on the existing corpus:
//! - 5.2 template independence: blank-template-box parses with zero
//!   template assumptions (Phase 0.6 removed the constants; this pins the
//!   behavior).
//! - 5.3 older versions: the release 3..8 and 2013..2016 boxes parse without panic — header-level
//!   identification + extractors work; a release the grammar holds (2015,
//!   2016) is read whole by it, the others are diagnosed degradation until
//!   their layouts are decoded. Files of the 2026 container are identified
//!   and read by their own reader.
//! - 5.4 long strings: the MFC length escalation decodes real >255-char
//!   strings (proves Phase 0.5 on authored data).

use std::path::PathBuf;

fn corpus_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/2017")
        .join(name)
}

fn corpus(name: &str) -> Vec<u8> {
    std::fs::read(corpus_path(name)).unwrap()
}

#[test]
fn blank_template_box_is_template_independent() {
    let m = skpwright::unstable::raw::RawModel::parse(&corpus("blank-template-box.skp")).unwrap();
    assert_eq!(m.diagnostics.iter().filter(|d| d.is_desync()).count(), 0);
    assert!(
        m.materials.is_empty(),
        "the ubiquitous Default material is TEMPLATE content, not a format constant"
    );
    assert_eq!(m.geometry.len(), 1);
    let r = &m.geometry[0];
    assert_eq!(r.frame, Some(18), "structurally framed");
    assert_eq!(
        (r.topology.vertices, r.topology.edges, r.topology.faces),
        (8, 12, 6)
    );
    assert_eq!(r.resolved.0, r.resolved.1, "100% back-refs");
    // By construction: a 1 m box drawn from the origin — the mesh vertex
    // set is exactly the metre-cube corners.
    let mut got: Vec<[i64; 3]> = r
        .mesh
        .vertices
        .iter()
        .map(|p| {
            [
                (p[0] * 1e7).round() as i64,
                (p[1] * 1e7).round() as i64,
                (p[2] * 1e7).round() as i64,
            ]
        })
        .collect();
    got.sort();
    let mut want = Vec::new();
    for x in [0i64, 10_000_000] {
        for y in [0i64, 10_000_000] {
            for z in [0i64, 10_000_000] {
                want.push([x, y, z]);
            }
        }
    }
    want.sort();
    assert_eq!(got, want, "the authored unit-metre cube");
}

#[test]
fn pre_2017_versions_parse_with_diagnosed_degradation() {
    for (file, version) in [
        ("../3/box.skp", "{3.0.1}"),
        ("../4/box.skp", "{4.0.1}"),
        ("../5/box.skp", "{5.0.1}"),
        ("../6/box.skp", "{6.0.1}"),
        ("../7/box.skp", "{7.0.1}"),
        ("../8/box.skp", "{8.0.1}"),
        ("../2013/box.skp", "{13.0.1}"),
        ("../2014/box.skp", "{14.0.1}"),
        ("../2015/box.skp", "{15.0.1}"),
        ("../2016/box.skp", "{16.0.1}"),
    ] {
        let d = corpus(file);
        let m =
            skpwright::unstable::raw::RawModel::parse(&d).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert_eq!(m.version, version, "{file}");
        // Extractors keep working at header/record level.
        assert!(
            m.materials.iter().any(
                |mat| matches!(mat, skpwright::unstable::raw::Material::Solid { name, .. } if name == "Default")
            ),
            "{file}: Default material extracted"
        );
        assert!(
            m.layers.iter().any(|l| l.name == "Layer0"),
            "{file}: Layer0 extracted"
        );
        let grammar = skpwright::Release::of_version(version).is_some_and(|r| r.grammar());
        if grammar {
            // A release the grammar holds is read whole, by the grammar.
            assert!(
                matches!(
                    m.diagnostics.first(),
                    Some(skpwright::Diagnostic::WholeFile)
                ),
                "{file}: {:?}",
                m.diagnostics
            );
            assert!(m.diagnostics.iter().all(|d| !d.is_desync()), "{file}");
        }
        // Degradation on the other bodies is allowed but must be RECORDED,
        // not silent: any surviving junk runs come with diagnostics.
        // (No assertion on counts — their full decode is future work.)
    }
}

/// Every SketchUp 2026 save in the corpus (corpus/2026 plus the
/// third-party benchmark's 2026 conversion) is identified from its header
/// as the post-2017 ZIP container and read by the post-2017 reader — never
/// walked as a 2017 stream (no continuous-walk or fallback diagnostics).
#[test]
fn post_2017_container_identifies_and_reads() {
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(corpus_path("../2026"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("skp"))
        .collect();
    files.push(corpus_path("../third-party/theater-2026.skp"));
    assert!(files.len() >= 4, "2026 corpus glob looks wrong: {files:?}");
    for p in &files {
        let d = std::fs::read(p).unwrap();
        let (version, guid) = skpwright::unstable::header_info(&d)
            .unwrap_or_else(|| panic!("{}: header not identified", p.display()));
        assert_eq!(version, "{26.2.0}", "{}", p.display());
        assert_eq!(guid, None, "{}: no model GUID in this header", p.display());
        assert_eq!(
            skpwright::detect_container(&d),
            skpwright::Container::Archive,
            "{}",
            p.display()
        );
        let m = skpwright::unstable::raw::RawModel::parse(&d)
            .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        assert_eq!(m.version, version);
        assert!(
            m.diagnostics.is_empty(),
            "{}: {:?}",
            p.display(),
            m.diagnostics
        );
        assert!(!m.geometry.is_empty(), "{}", p.display());
    }
}

/// A damaged 2026-container file is an error, never a panic or a silently
/// different model: every truncation loses the ZIP end-of-directory record
/// that must end the file, and every flipped byte inside the compressed
/// model fails inflation or its CRC-32.
#[test]
fn damaged_post_2017_files_fail_cleanly() {
    let d = std::fs::read(corpus_path("../2026/box.skp")).unwrap();
    for cut in (0..d.len())
        .step_by(d.len() / 97)
        .chain([d.len() - 1, d.len() - 22])
    {
        assert!(
            skpwright::unstable::raw::RawModel::parse(&d[..cut]).is_err(),
            "truncated to {cut}"
        );
    }
    // model.dat is the archive's last entry: its compressed bytes follow
    // its local header, the first "model.dat" name in the file.
    let at = d
        .windows(9)
        .position(|w| w == b"model.dat")
        .expect("model.dat entry")
        + 9;
    for off in [40, 200, 900, 2000] {
        let mut bad = d.clone();
        bad[at + off] ^= 0x5A;
        assert!(
            skpwright::unstable::raw::RawModel::parse(&bad).is_err(),
            "byte flipped at {}",
            at + off
        );
    }
}

#[test]
fn long_name_escalated_strings_decode() {
    let d = corpus("long-name.skp");
    // u16-escalated string records: FF FE FF FF <len:u16> <utf16>.
    let mut found = Vec::new();
    let mut i = 0;
    while i + 6 < d.len() {
        if d[i..i + 4] == [0xFF, 0xFE, 0xFF, 0xFF] {
            if let Some((n, at)) = skpwright::unstable::mfc_strlen(&d, i) {
                if (255..0xFFFF).contains(&n) && at + n * 2 <= d.len() {
                    let units: Vec<u16> = d[at..at + n * 2]
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| u16::from_le_bytes(*c))
                        .collect();
                    if let Ok(s) = String::from_utf16(&units) {
                        found.push(s);
                    }
                }
            }
        }
        i += 1;
    }
    // The two authored strings (name 262 chars, description 273) decode
    // through the escalation; template boilerplate may add more.
    assert!(
        found
            .iter()
            .any(|s| s.len() == 262 && s.starts_with("This is a component")),
        "authored 262-char component name decodes"
    );
    assert!(
        found
            .iter()
            .any(|s| s.len() == 273 && s.starts_with("The description of this component")),
        "authored 273-char description decodes"
    );
}

/// The header GUID identifies the MODEL: re-saves of one model share it
/// (empty/empty-2), a save-copy of a model gets a fresh one (the 3 to 8 and 2013 to
/// 2016 twins of box.skp, distinct from the original and from each other),
/// distinct models differ, and a parsed model carries it.
#[test]
fn header_guid_is_per_model() {
    let guid = |p: std::path::PathBuf| {
        skpwright::unstable::header_info(&std::fs::read(&p).unwrap())
            .unwrap()
            .1
            .unwrap_or_else(|| panic!("{}: no model GUID", p.display()))
    };
    let box_guid = guid(corpus_path("box.skp"));
    // Save-copy (the 3 to 8 and 2013 to 2016 twins) assigns every copy a fresh GUID.
    let mut seen = std::collections::HashSet::from([box_guid.clone()]);
    for v in ["3", "4", "5", "6", "7", "8", "2013", "2014", "2015", "2016"] {
        let g = guid(corpus_path(&format!("../{v}/box.skp")));
        assert!(seen.insert(g), "box save-copied as {v} repeats a GUID");
    }
    assert_eq!(
        guid(corpus_path("empty.skp")),
        guid(corpus_path("empty-2.skp"))
    );
    assert_ne!(guid(corpus_path("empty.skp")), box_guid);
    assert_ne!(guid(corpus_path("house.skp")), box_guid);

    let mut m = skpwright::unstable::raw::RawModel::parse(&corpus("box.skp")).unwrap();
    assert_eq!(m.model_guid.as_deref(), Some(box_guid.as_str()));
    assert!(m
        .to_json()
        .contains(&format!("\"model_guid\":\"{box_guid}\"")));

    // A model without a header GUID (any other container) serializes null.
    m.model_guid = None;
    let j = m.to_json();
    assert!(
        j.contains("\"model_guid\":null"),
        "{}",
        &j[..j.len().min(120)]
    );
}

/// Every release 3 to 8 and 2013 to 2016 save goes through the public read entry; an error is
/// an acceptable answer, a panic is not. All panics are collected first so
/// one run names every file that fails. Each release directory holds
/// exactly the checkpoint set (`corpus/README.md`), release 3 with one
/// extra native save.
#[test]
fn every_older_file_reads_without_panicking() {
    const CHECKPOINT_SET: [&str; 10] = [
        "annotation-order.skp",
        "box.skp",
        "face-with-hole.skp",
        "geo-located.skp",
        "instance-scaled.skp",
        "layers.skp",
        "long-name.skp",
        "match-photo.skp",
        "render-aa-off.skp",
        "single-line.skp",
    ];
    let corpus = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut files = Vec::new();
    for year in ["3", "4", "5", "6", "7", "8", "2013", "2014", "2015", "2016"] {
        let mut names: Vec<String> = std::fs::read_dir(corpus.join(year))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "skp"))
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        // Release 3 also holds one native save of a model whose curves
        // run both ways; every other release holds the set alone.
        let mut want = CHECKPOINT_SET.to_vec();
        if year == "3" {
            want.push("attr-nested.skp");
            want.sort_unstable();
        }
        assert_eq!(names, want, "corpus/{year} is the checkpoint set");
        files.extend(names.iter().map(|n| corpus.join(year).join(n)));
    }
    let mut panics = Vec::new();
    for path in &files {
        if let Err(payload) = std::panic::catch_unwind(|| {
            let _ = skpwright::unstable::raw::RawModel::read(path);
        }) {
            let msg = payload
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "non-string panic payload".into());
            panics.push(format!("{}: {msg}", path.display()));
        }
    }
    assert!(
        panics.is_empty(),
        "panicked on stream-container files:\n{}",
        panics.join("\n")
    );
}

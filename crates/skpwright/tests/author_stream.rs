//! Authoring the stream container (`docs/WRITING.md`): every corpus model,
//! read from either container, writes as a 2017 file that the continuous
//! walk reads with zero desync and the same content.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::StreamDocument;
use skpwright::{Container, Diagnostic, NoteKind};

fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

/// Every 2017 and 2026 corpus file plus both theater benchmarks.
fn files() -> Vec<PathBuf> {
    let root = corpus();
    let mut out = Vec::new();
    for dir in ["2017", "2026"] {
        let mut v: Vec<PathBuf> = std::fs::read_dir(root.join(dir))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("skp"))
            .filter(|p| !p.to_string_lossy().contains('~'))
            .collect();
        v.sort();
        out.extend(v);
    }
    out.push(root.join("third-party/theater-2017.skp"));
    out.push(root.join("third-party/theater-2026.skp"));
    out
}

fn multiset<T: Ord>(it: impl IntoIterator<Item = T>) -> BTreeMap<T, usize> {
    let mut m = BTreeMap::new();
    for x in it {
        *m.entry(x).or_insert(0) += 1;
    }
    m
}

/// Per-run counts and the document-level table sizes.
fn shape(m: &Model) -> (BTreeMap<String, usize>, Vec<usize>) {
    let runs = multiset(m.geometry.iter().map(|r| {
        format!(
            "v{} e{} f{} c{} gp{} sp{} p{} i{}",
            r.mesh.vertices.len(),
            r.mesh.edges.len(),
            r.mesh.faces.len(),
            r.curves.len(),
            r.guide_points.len(),
            r.sections.len(),
            r.placed.len(),
            r.images.len()
        )
    }));
    (
        runs,
        vec![
            m.definitions.len(),
            m.materials.len(),
            m.layers.len(),
            m.scenes.len(),
            m.guides.len(),
            m.texts.len(),
            m.dimensions.len(),
            m.styles.len(),
        ],
    )
}

/// The written file reads on the continuous walk, with nothing lost and
/// nothing resynchronized.
fn clean(m: &Model, name: &str) {
    assert_eq!(m.container, Container::Stream, "{name}");
    assert!(
        m.diagnostics.iter().all(|d| !d.is_desync()),
        "{name}: desync in the written file: {:?}",
        m.diagnostics
    );
    assert!(
        m.diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::ContinuousWalk { .. })),
        "{name}: the written file left the continuous walk: {:?}",
        m.diagnostics
    );
    assert!(
        !m.diagnostics.iter().any(|d| matches!(
            d,
            Diagnostic::ContinuousFallback { .. }
                | Diagnostic::MaterialLinkFallback { .. }
                | Diagnostic::UnresolvedSharedTexture { .. }
                | Diagnostic::HeuristicLinkage { .. }
        )),
        "{name}: the written file needed a fallback: {:?}",
        m.diagnostics
    );
}

#[test]
fn every_corpus_model_writes_and_reads_back_with_the_same_shape() {
    for p in files() {
        let name = p.strip_prefix(corpus()).unwrap().display().to_string();
        let a = Model::read(&p).unwrap_or_else(|e| panic!("{name}: {e}"));
        let doc = StreamDocument::from_model(&a, skpwright::Release::R2017)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        // A stream file has no place for the average of the image of a
        // colorized texture, which these archive files state apart from the
        // tint.
        let averaged = [
            "2026/annotation-order.skp",
            "2026/attributes.skp",
            "2026/feature-pack.skp",
        ]
        .contains(&name.as_str());
        // The values an archive file carries that a stream file has no
        // place for are noted (`carried_notes.rs`); a stream file loses
        // none.
        let archive = a.container == Container::Archive;
        let notes: Vec<_> = (doc.notes().iter())
            .filter(|n| !(archive && matches!(n.kind(), NoteKind::CarriedValueReplaced(_))))
            .map(|n| (n.kind(), n.count()))
            .collect();
        let want = vec![(NoteKind::TextureAverageColor, Some(1)); usize::from(averaged)];
        assert_eq!(notes, want, "{name}: notes {:?}", doc.notes());
        let bytes = doc.write();
        let b = Model::parse(&bytes).unwrap_or_else(|e| panic!("{name}: written file: {e}"));
        clean(&b, &name);
        let (ra, ta) = shape(&a);
        let (rb, tb) = shape(&b);
        assert_eq!(ra, rb, "{name}: run shapes");
        assert_eq!(ta, tb, "{name}: table sizes");
    }
}

#[test]
fn every_corpus_model_reads_back_equivalent_after_writing() {
    for p in files() {
        let name = p.strip_prefix(corpus()).unwrap().display().to_string();
        let a = Model::read(&p).unwrap_or_else(|e| panic!("{name}: {e}"));
        let bytes = StreamDocument::from_model(&a, skpwright::Release::R2017)
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .write();
        let b = Model::parse(&bytes).unwrap_or_else(|e| panic!("{name}: written file: {e}"));
        // The harness holds a 2017 model to its 2026 twin; the written
        // file is the 2017 side.
        if a.container == Container::Stream {
            common::assert_equivalent_geometry(&a, &b, &name, true);
            common::assert_equivalent_settings(&a, &b, &name, true);
            common::assert_equivalent_curves(&a, &b, &name, true);
        } else {
            // The written file keeps the model's identifier, which the
            // harness expects a conversion to renew.
            assert_eq!(a.model_guid, b.model_guid, "{name}: model identifier");
            let mut b = b;
            b.model_guid = None;
            common::assert_equivalent_geometry(&b, &a, &name, true);
            common::assert_equivalent_settings(&b, &a, &name, true);
            common::assert_equivalent_curves(&b, &a, &name, true);
        }
    }
}

/// Local models outside the corpus (`SKPWRIGHT_WRITE_MODELS`, a list of
/// directories searched one level deep; opt-in, the files are never
/// committed): each reads, writes as a 2017 file that passes the whole
/// grammar, and reads back with the same shape. `SKPWRIGHT_WRITE_MAX_BYTES`
/// bounds the file size.
#[test]
fn external_models_write_as_2017() {
    let Some(dirs) = std::env::var_os("SKPWRIGHT_WRITE_MODELS") else {
        return;
    };
    let max = std::env::var("SKPWRIGHT_WRITE_MAX_BYTES")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(u64::MAX);
    let mut files = Vec::new();
    for d in std::env::split_paths(&dirs) {
        let mut stack = vec![d];
        let mut depth = 0;
        while depth < 2 {
            let mut next = Vec::new();
            for dir in stack.drain(..) {
                let Ok(rd) = std::fs::read_dir(&dir) else {
                    continue;
                };
                for p in rd.flatten().map(|e| e.path()) {
                    if p.is_dir() {
                        next.push(p);
                    } else if p.extension().and_then(|e| e.to_str()) == Some("skp") {
                        files.push(p);
                    }
                }
            }
            stack = next;
            depth += 1;
        }
    }
    files.sort();
    let (mut written, mut failed) = (0, Vec::new());
    for p in files {
        if std::fs::metadata(&p).map(|m| m.len() > max).unwrap_or(true) {
            continue;
        }
        let name = p.display().to_string();
        let Ok(a) = Model::read(&p) else { continue };
        // The byte-scan fallback reads older releases and damaged files
        // without the structure a writer needs.
        let continuous = a.container == Container::Archive
            || a.diagnostics
                .iter()
                .any(|d| matches!(d, Diagnostic::ContinuousWalk { .. }));
        if !continuous {
            continue;
        }
        let outcome = (|| -> Result<(), String> {
            let doc = StreamDocument::from_model(&a, skpwright::Release::R2017)
                .map_err(|e| e.to_string())?;
            doc.verify().map_err(|e| e.to_string())?;
            let b = Model::parse(&doc.write()).map_err(|e| e.to_string())?;
            if b.diagnostics.iter().any(|d| d.is_desync())
                || !b
                    .diagnostics
                    .iter()
                    .any(|d| matches!(d, Diagnostic::ContinuousWalk { .. }))
            {
                return Err(format!("diagnostics {:?}", b.diagnostics));
            }
            let (ra, ta) = shape(&a);
            let (rb, tb) = shape(&b);
            // Annotations the model cannot anchor are left out, with a note.
            let dropped = doc.notes().len();
            if ra != rb {
                return Err("run shapes differ".into());
            }
            let close = ta
                .iter()
                .zip(&tb)
                .all(|(x, y)| x == y || (dropped > 0 && x.abs_diff(*y) <= dropped));
            if !close {
                return Err(format!("table sizes {ta:?} vs {tb:?} ({dropped} notes)"));
            }
            Ok(())
        })();
        written += 1;
        if let Err(e) = outcome {
            failed.push(format!("{name}: {e}"));
        }
    }
    eprintln!("{written} external models written as 2017");
    assert!(
        failed.is_empty(),
        "{} failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

/// The engineering length format is a 2017 setting: a 2017 file written
/// from the model keeps it.
#[test]
fn the_engineering_format_survives() {
    let p = corpus().join("2017/units-engineering.skp");
    let a = Model::read(&p).unwrap();
    assert_eq!(a.units.length_format, 2);
    let b = Model::parse(
        &StreamDocument::from_model(&a, skpwright::Release::R2017)
            .unwrap()
            .write(),
    )
    .unwrap();
    assert_eq!(a.units, b.units);
}

/// A face whose normal is not a unit vector is refused: the loops are
/// wound about it.
#[test]
fn a_face_without_a_normal_is_refused() {
    let mut m = Model::read(corpus().join("2017/box.skp")).unwrap();
    let root = m
        .geometry
        .iter()
        .position(|r| r.def_index.is_none())
        .unwrap();
    m.geometry[root].mesh.faces[0].normal = [0.0; 3];
    let err = StreamDocument::from_model(&m, skpwright::Release::R2017)
        .err()
        .unwrap()
        .to_string();
    assert!(err.contains("not a unit vector"), "{err}");
}

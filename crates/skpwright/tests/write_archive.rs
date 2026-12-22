//! Authoring (`docs/WRITING.md`): every corpus model, read from either
//! container, writes as a 2026 file that reads back with no diagnostics
//! and the same content.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::ArchiveDocument as Document;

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
            "v{} e{} f{} c{} gp{} sp{} p{}",
            r.mesh.vertices.len(),
            r.mesh.edges.len(),
            r.mesh.faces.len(),
            r.curves.len(),
            r.guide_points.len(),
            r.sections.len(),
            r.placed.len()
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
            m.fonts.len(),
            m.styles.len(),
        ],
    )
}

#[test]
fn every_corpus_model_writes_and_reads_back_with_the_same_shape() {
    for p in files() {
        let name = p.strip_prefix(corpus()).unwrap().display().to_string();
        let a = Model::read(&p).unwrap_or_else(|e| panic!("{name}: {e}"));
        let doc = Document::from_model(&a).unwrap_or_else(|e| panic!("{name}: {e}"));
        let bytes = doc.write().unwrap();
        let b = Model::parse(&bytes).unwrap_or_else(|e| panic!("{name}: written file: {e}"));
        assert_eq!(
            b.diagnostics,
            Vec::new(),
            "{name}: written file has diagnostics"
        );
        assert_eq!(b.container, skpwright::Container::Archive, "{name}");
        let (ra, ta) = shape(&a);
        let (rb, tb) = shape(&b);
        assert_eq!(ra, rb, "{name}: run shapes");
        assert_eq!(ta, tb, "{name}: table sizes");
        // The written file is itself a lossless document.
        let again = Document::open(&bytes).unwrap_or_else(|e| panic!("{name}: reopen: {e}"));
        assert!(
            again.write().unwrap() == bytes,
            "{name}: written file does not round trip"
        );
    }
}

#[test]
fn every_corpus_model_reads_back_equivalent_after_writing() {
    for p in files() {
        let name = p.strip_prefix(corpus()).unwrap().display().to_string();
        let a = Model::read(&p).unwrap_or_else(|e| panic!("{name}: {e}"));
        let bytes = Document::from_model(&a)
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .write()
            .unwrap();
        let b = Model::parse(&bytes).unwrap_or_else(|e| panic!("{name}: written file: {e}"));
        let a_is_2017 = a.container == skpwright::Container::Stream;
        common::assert_equivalent_geometry(&a, &b, &name, a_is_2017);
        common::assert_equivalent_settings(&a, &b, &name, a_is_2017);
        common::assert_equivalent_curves(&a, &b, &name, a_is_2017);
    }
}

/// A model whose indices do not fit together is refused with a message
/// naming the defect, not written with dangling references.
#[test]
fn an_inconsistent_model_is_refused() {
    let bytes = std::fs::read(corpus().join("2026/box.skp")).unwrap();
    let base = Model::parse(&bytes).unwrap();
    let root = base
        .geometry
        .iter()
        .position(|r| r.def_index.is_none())
        .unwrap();

    let mut m = base.clone();
    m.geometry[root].mesh.edges[0].v0 = 999;
    let err = Document::from_model(&m).err().unwrap().to_string();
    assert!(err.contains("refers to vertex 999"), "{err}");

    let mut m = base.clone();
    m.geometry[root].mesh.faces[0].outer[0] = 999;
    let err = Document::from_model(&m).err().unwrap().to_string();
    assert!(err.contains("refers to vertex 999"), "{err}");

    let mut m = base.clone();
    let ring = m.geometry[root].mesh.faces[0].outer.clone();
    m.geometry[root].mesh.edges.retain(|e| {
        !((e.v0 == ring[0] && e.v1 == ring[1]) || (e.v1 == ring[0] && e.v0 == ring[1]))
    });
    let err = Document::from_model(&m).err().unwrap().to_string();
    assert!(err.contains("has no edge between"), "{err}");

    let mut m = base.clone();
    m.geometry[root].mesh.edges[0].curve = Some(7);
    let err = Document::from_model(&m).err().unwrap().to_string();
    assert!(err.contains("refers to curve 7"), "{err}");

    let mut m = base.clone();
    let mut text = Model::read(corpus().join("2026/text.skp")).unwrap().texts[0].clone();
    text.def_index = Some(12345);
    m.texts.push(text);
    let err = Document::from_model(&m).err().unwrap().to_string();
    assert!(err.contains("map index 12345"), "{err}");
}

/// A definition that has no geometry run (and so no map index) gets no
/// annotations: the model's own texts stay the model's.
#[test]
fn a_definition_without_a_run_takes_no_annotations() {
    let m = Model::read(corpus().join("2026/text.skp")).unwrap();
    assert!(!m.texts.is_empty() && m.texts.iter().all(|t| t.def_index.is_none()));
    let mut with_def = m.clone();
    let mut def = Model::read(corpus().join("2026/box-component.skp"))
        .unwrap()
        .definitions[0]
        .clone();
    def.name = "Empty".into();
    def.map_index = None;
    with_def.definitions.push(def);
    let bytes = Document::from_model(&with_def).unwrap().write().unwrap();
    let again = Model::parse(&bytes).unwrap();
    assert_eq!(again.texts.len(), m.texts.len());
    assert!(again.texts.iter().all(|t| t.def_index.is_none()));
}

/// Every container's flag byte and cached bounds (§16.4 `0x139f`,
/// `0x13a0`) come out as SketchUp's own, on every 2026 corpus file and
/// the theater benchmark: bit 0 marks the root and the definitions placed
/// from it, and the bounds count vertices, polylines, guides, leader ends,
/// dimension lines and placed children. Bounds are compared to 1e-6
/// inch: composed placement transforms differ in the last few bits.
/// Containers are matched by definition name, the root by place.
#[test]
fn every_container_flag_and_bound_matches_sketchup() {
    use skpwright::unstable::Record;
    type Containers = BTreeMap<String, Vec<(Vec<u8>, Option<Vec<i64>>)>>;
    fn containers(bytes: &[u8]) -> Containers {
        let t = Document::open(bytes).unwrap().tree().unwrap();
        let top = t.get(0x01F4).unwrap_or(&t);
        let sig = |c: &Record| {
            let flag = c
                .get(0x139F)
                .and_then(|r| r.bytes())
                .unwrap_or(&[])
                .to_vec();
            let bounds = c.get(0x13A0).and_then(|r| r.bytes()).map(|b| {
                b.as_chunks::<8>()
                    .0
                    .iter()
                    .map(|x| (f64::from_le_bytes(*x) * 1e6).round() as i64)
                    .collect()
            });
            (flag, bounds)
        };
        let mut out: BTreeMap<String, Vec<_>> = BTreeMap::new();
        if let Some(root) = top.path(&[0x01F6, 0x1388]) {
            out.entry(String::new()).or_default().push(sig(root));
        }
        if let Some(list) = top.path(&[0x01F9, 0x1770, 0x1771]) {
            for d in list.all(0x157C) {
                let name = d
                    .get(0x157E)
                    .and_then(|r| r.bytes())
                    .map(|b| String::from_utf8_lossy(b).into_owned())
                    .unwrap_or_default();
                if let Some(c) = d.get(0x1388) {
                    out.entry(format!("def {name}")).or_default().push(sig(c));
                }
            }
        }
        for v in out.values_mut() {
            v.sort();
        }
        out
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(corpus().join("2026"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "skp"))
        .collect();
    files.push(corpus().join("third-party/theater-2026.skp"));
    files.sort();
    let mut checked = 0;
    for f in files {
        let original = std::fs::read(&f).unwrap();
        let written = Document::from_model(&Model::parse(&original).unwrap())
            .unwrap()
            .write()
            .unwrap();
        let (a, b) = (containers(&original), containers(&written));
        assert_eq!(a, b, "{}", f.display());
        checked += a.values().map(Vec::len).sum::<usize>();
    }
    assert!(checked > 1400, "{checked} containers");
}

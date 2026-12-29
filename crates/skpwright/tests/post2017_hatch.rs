//! Hatch patterns of the 2027 corpus (`corpus/2027`): the pattern list,
//! the references to it from materials, section planes, instances and
//! the rendering options, the lossless document round trip and the
//! model-to-file-to-model round trip.

use std::path::PathBuf;

use skpwright::unstable::raw::{Features, RawModel as Model};
use skpwright::unstable::ArchiveDocument as Document;
use skpwright::{HatchLine, HatchPattern, WriteEnv};

const FILES: [&str; 10] = [
    "f-hatch-pattern",
    "f-material-hatch",
    "f-section-hatch",
    "g-group-hatch",
    "g-render-hatch",
    "i-hatch-two",
    "i-hatch-attrs",
    "i-hatch-texture",
    "i-render-hatch",
    "i-group-hatch2",
];

fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/2027")
            .join(format!("{name}.skp")),
    )
    .unwrap()
}

fn model(name: &str) -> Model {
    Model::parse(&bytes(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn env() -> WriteEnv {
    WriteEnv::new(1_700_000_000, 7)
}

/// The hatch sections of the base model hold no unknown record, and no
/// top-level section is left unread.
fn assert_no_hatch_diagnostics(name: &str, m: &Model) {
    assert!(m.diagnostics.is_empty(), "{name}: {:?}", m.diagnostics);
}

fn section_hatches(m: &Model) -> Vec<Option<usize>> {
    m.geometry
        .iter()
        .flat_map(|r| r.sections.iter().map(|s| s.hatch))
        .collect()
}

#[test]
fn every_file_reads_without_hatch_diagnostics() {
    for f in FILES {
        let m = model(f);
        assert_no_hatch_diagnostics(f, &m);
        assert!(!m.features.is_empty(), "{f}");
        assert!(m.features.hatch_patterns.len() <= 2, "{f}");
    }
}

#[test]
fn pattern_attributes() {
    let m = model("f-hatch-pattern");
    let [h] = &m.features.hatch_patterns[..] else {
        panic!("one pattern")
    };
    assert_eq!(h.name, "Hatch One");
    assert_eq!(h.color, [200, 30, 30]);
    assert_eq!((h.x_scale, h.y_scale, h.rotation), (2.0, 3.0, 0.5));
    assert!(h.pat_name.as_deref().unwrap().ends_with("test1.pat"));
    assert_eq!(
        h.lines,
        [HatchLine {
            angle: 45.0,
            origin: [0.0, 0.0],
            shift: 0.0,
            offset: 0.25,
            dashes: vec![(1.0, 0.0)],
        }]
    );
    assert!(h.texture.is_none());
    assert!(h.thumbnail.as_ref().unwrap().starts_with(&[0xFF, 0xD8]));
    assert!(m.features.material_hatch.is_empty());
    assert!(m.features.instance_hatch.is_empty());
    assert!(m.features.render_hatch.is_none());
    assert!(section_hatches(&m).iter().all(Option::is_none));

    let m = model("i-hatch-attrs");
    let h = &m.features.hatch_patterns[0];
    assert_eq!(h.name, "Attrs");
    assert_eq!(h.color, [200, 10, 30]);
    assert_eq!((h.x_scale, h.y_scale, h.rotation), (2.0, 3.0, 30.0));
}

#[test]
fn several_patterns_and_dash_lists() {
    let m = model("i-hatch-two");
    let names: Vec<_> = m
        .features
        .hatch_patterns
        .iter()
        .map(|h| h.name.as_str())
        .collect();
    assert_eq!(names, ["Alpha", "Beta"]);
    let beta = &m.features.hatch_patterns[1];
    assert_eq!(beta.lines.len(), 3);
    assert_eq!(beta.lines[0].dashes, [(0.25, 0.25)]);
    assert_eq!(beta.lines[1].angle, 90.0);
    assert_eq!(beta.lines[1].dashes, [(1.0, 0.0)]);
    assert_eq!(beta.lines[2].angle, 45.0);
    assert_eq!(beta.lines[2].dashes, [(0.2, 0.1), (0.05, 0.05)]);
    assert!(beta.pat_name.as_deref().unwrap().ends_with("multi.pat"));
}

#[test]
fn texture_pattern() {
    let m = model("i-hatch-texture");
    let t = m.features.hatch_patterns[0].texture.as_ref().unwrap();
    assert_eq!((t.id, t.path.as_str()), (1, "./tex.png"));
    assert!(t.file_name.ends_with("tex.png"));
    assert_eq!(t.png.len(), 167);
    assert!(t.png.starts_with(b"\x89PNG"));
    // The lines stay beside the texture.
    assert_eq!(m.features.hatch_patterns[0].lines.len(), 1);
}

#[test]
fn material_section_and_instance_links() {
    let m = model("f-material-hatch");
    assert_eq!(m.features.hatch_patterns[0].name, "Hatch Two");
    let [(mat, h)] = m.features.material_hatch[..] else {
        panic!("one material hatch")
    };
    assert_eq!(h, 0);
    match &m.materials[mat] {
        skpwright::unstable::raw::Material::Solid { name, .. } => assert_eq!(name, "HatchMat"),
        other => panic!("{other:?}"),
    }

    let m = model("f-section-hatch");
    assert_eq!(m.features.hatch_patterns[0].name, "Hatch Sec");
    assert_eq!(section_hatches(&m), [Some(0)]);

    for (f, name) in [("g-group-hatch", "GH"), ("i-group-hatch2", "GH2")] {
        let m = model(f);
        assert_eq!(m.features.hatch_patterns[0].name, name);
        let [(i, h)] = m.features.instance_hatch[..] else {
            panic!("{f}: one instance hatch")
        };
        assert_eq!(h, 0);
        assert_eq!(m.instances[i].is_group, Some(true), "{f}");
    }
}

#[test]
fn rendering_hatch() {
    let m = model("i-render-hatch");
    let r = m.features.render_hatch.as_ref().unwrap();
    assert_eq!(r.color, [1, 2, 3, 255]);
    assert_eq!((r.x_scale, r.y_scale, r.rotation), (1.5, 2.5, 15.0));
    assert!(r.pat_name.ends_with("multi.pat"));
    assert_eq!(r.lines, m.features.hatch_patterns[0].lines);
    assert_eq!(r.lines.len(), 3);
    assert_eq!(m.features.hatch_patterns[0].name, "RH2");
    assert_eq!(m.features.hatch_patterns[0].color, [1, 2, 3]);

    let m = model("g-render-hatch");
    let r = m.features.render_hatch.as_ref().unwrap();
    assert_eq!(r.color, [255, 255, 255, 255]);
    assert_eq!((r.x_scale, r.y_scale, r.rotation), (1.0, 1.0, 0.0));
    assert_eq!(r.lines.len(), 1);
    assert!(r.texture_slots.iter().all(Vec::is_empty));
    assert_eq!(m.features.hatch_patterns[0].name, "RH");

    // A model that uses no section hatch holds the defaults.
    assert!(model("f-hatch-pattern").features.render_hatch.is_none());
}

#[test]
fn json_shows_the_features() {
    let j = model("i-render-hatch").to_json();
    for key in [
        "\"features\"",
        "\"hatch_patterns\"",
        "\"render_hatch\"",
        "\"RH2\"",
    ] {
        assert!(j.contains(key), "{key}");
    }
    let j = model("f-section-hatch").to_json();
    assert!(j.contains("\"section_hatch\":[{\"run\":1,\"section\":0,\"hatch\":0}]"));
}

#[test]
fn the_document_round_trips_byte_for_byte() {
    for f in FILES {
        let d = bytes(f);
        let mut doc = Document::open(&d).unwrap();
        assert_eq!(doc.write().unwrap(), d, "{f}: untouched copy");
        // The definition is zlib level 9, which the encoder reproduces:
        // nothing is carried and nothing is foreign.
        assert!(doc.foreign_streams().is_empty(), "{f}");
        assert!(doc.carried_streams().is_empty(), "{f}");
        doc.repack();
        assert_eq!(doc.write().unwrap(), d, "{f}: re-encoded copy");
        let tree = doc.tree().unwrap();
        doc.set_tree(&tree);
        assert_eq!(doc.write().unwrap(), d, "{f}: re-serialized tree");
        assert!(doc.notes().is_empty(), "{f}: {:?}", doc.notes());
        doc.verify(&d).unwrap();
    }
}

#[test]
fn a_changed_definition_is_written_at_the_xml_level() {
    let d = bytes("f-hatch-pattern");
    let mut doc = Document::open(&d).unwrap();
    let path = "hatchpatterns/Hatch One/hatchpattern.xml";
    let xml = String::from_utf8(doc.entry(path).unwrap().to_vec()).unwrap();
    doc.set_entry(
        path,
        xml.replace("colorRed=\"200\"", "colorRed=\"7\"")
            .into_bytes(),
    );
    assert!(doc.carried_streams().is_empty());
    let written = doc.write().unwrap();
    let back = Document::open(&written).unwrap();
    assert!(back.foreign_streams().is_empty());
    // Written again it is stable (the entry kept level 9).
    assert_eq!(back.write().unwrap(), written);
    assert_eq!(
        back.model().unwrap().features.hatch_patterns[0].color,
        [7, 30, 30]
    );
}

#[test]
fn model_to_file_to_model() {
    for f in FILES {
        let original = Document::open(&bytes(f)).unwrap();
        let m = model(f);
        let doc = Document::from_model_with(&m, env()).unwrap();
        let written = doc.write().unwrap();
        let back = Model::parse(&written).unwrap();
        assert_eq!(back.features, m.features, "{f}");
        assert_eq!(section_hatches(&back), section_hatches(&m), "{f}");
        assert!(back.diagnostics.is_empty(), "{f}: {:?}", back.diagnostics);
        // The definitions are the ones SketchUp wrote, character for
        // character; only their compression differs.
        for h in &m.features.hatch_patterns {
            let path = format!("hatchpatterns/{}/hatchpattern.xml", h.name);
            assert_eq!(doc.entry(&path), original.entry(&path), "{f}: {path}");
            let thumb = format!("hatchpatterns/{}_1/thumbnail.jpg", h.name);
            assert_eq!(doc.entry(&thumb), original.entry(&thumb), "{f}: {thumb}");
        }
        // The file is itself a faithful document and writes again unchanged.
        let again = Document::open(&written).unwrap();
        assert_eq!(again.write().unwrap(), written, "{f}");
        assert!(again.foreign_streams().is_empty(), "{f}");
        // Entries come in SketchUp's order: previews and definitions
        // before the materials, `model.dat` last.
        let names = again.entry_names();
        let first_hatch = names.iter().position(|n| n.starts_with("hatchpatterns/"));
        let first_material = names.iter().position(|n| n.starts_with("materials/"));
        assert!(first_hatch < first_material, "{f}: {names:?}");
        assert_eq!(names.last(), Some(&"model.dat"));
    }
}

#[test]
fn a_model_without_features_writes_no_hatch_entries() {
    let mut m = model("g-render-hatch");
    m.features = Features::default();
    let written = Document::from_model_with(&m, env())
        .unwrap()
        .write()
        .unwrap();
    let doc = Document::open(&written).unwrap();
    assert!(doc
        .entry_names()
        .iter()
        .all(|n| !n.starts_with("hatchpatterns/")));
    let back = doc.model().unwrap();
    assert!(back.features.is_empty());
    assert!(back.diagnostics.is_empty());
    assert!(!back.to_json().contains("\"features\""));
    // A file of 2027 holds the hatch list, empty without patterns, and no
    // pattern item.
    let records = doc.records().unwrap();
    assert!(records.contains("0x0211"));
    assert!(!records.contains("0x7d0b"));
}

#[test]
fn an_authored_model_with_patterns() {
    let mut m = model("f-material-hatch");
    let solid = HatchPattern {
        name: "Solid / odd: name".into(),
        color: [1, 2, 3],
        x_scale: 0.125,
        y_scale: 4.0,
        rotation: -20.5,
        pat_name: None,
        ..HatchPattern::default()
    };
    let dashed = HatchPattern {
        name: "Dashed".into(),
        pat_name: Some("C:\\hatch & <more>.pat".into()),
        lines: vec![HatchLine {
            angle: 12.5,
            origin: [0.5, -1.0],
            shift: 0.25,
            offset: 2.0,
            dashes: vec![(1.0, 0.5), (0.0, 0.25)],
        }],
        ..HatchPattern::default()
    };
    m.features.hatch_patterns.push(solid);
    m.features.hatch_patterns.push(dashed);
    // Read back in material order.
    m.features.material_hatch.insert(0, (0, 2));
    let written = Document::from_model_with(&m, env())
        .unwrap()
        .write()
        .unwrap();
    let back = Model::parse(&written).unwrap();
    assert_eq!(back.features, m.features);
    assert!(back.diagnostics.is_empty(), "{:?}", back.diagnostics);
    // Written twice from one environment: identical bytes.
    let again = Document::from_model_with(&m, env())
        .unwrap()
        .write()
        .unwrap();
    assert_eq!(written, again);
}

#[test]
fn a_reference_past_the_list_is_refused() {
    let mut m = model("f-section-hatch");
    for run in &mut m.geometry {
        for s in &mut run.sections {
            s.hatch = Some(5);
        }
    }
    assert!(Document::from_model_with(&m, env()).is_err());
    let mut m = model("g-group-hatch");
    m.features.instance_hatch.push((0, 9));
    assert!(Document::from_model_with(&m, env()).is_err());
    let mut m = model("f-material-hatch");
    m.features.material_hatch.push((99, 0));
    assert!(Document::from_model_with(&m, env()).is_err());
    let mut m = model("i-hatch-texture");
    m.features.hatch_patterns[0].texture.as_mut().unwrap().path = "../x.png".into();
    assert!(Document::from_model_with(&m, env()).is_err());
}

#[test]
fn a_texture_named_like_the_definition_is_refused() {
    let mut m = model("i-hatch-texture");
    for name in ["hatchpattern.xml", "./hatchpattern.xml"] {
        m.features.hatch_patterns[0].texture.as_mut().unwrap().path = name.into();
        assert!(Document::from_model_with(&m, env()).is_err(), "{name}");
    }
}

/// Member names that differ by case alone are one file to an extractor.
#[test]
fn a_texture_named_like_the_definition_in_another_case_is_refused() {
    let mut m = model("i-hatch-texture");
    for name in ["HatchPattern.XML", "./HatchPattern.XML", "HATCHPATTERN.xml"] {
        m.features.hatch_patterns[0].texture.as_mut().unwrap().path = name.into();
        assert!(Document::from_model_with(&m, env()).is_err(), "{name}");
    }
}

/// The list of the instances with a pattern is written the same in any
/// order, over containers with placements and without, and of two patterns
/// for one instance the later in the list counts.
#[test]
fn a_list_of_instances_in_any_order() {
    use skpwright::{DefinitionKind, Entities, Transform};
    let mut m = skpwright::Model::new();
    let define = |m: &mut skpwright::Model| m.add_definition("D", DefinitionKind::Component);
    let d = [(); 5].map(|()| define(&mut m).unwrap());
    // By container: none, two, none, one, none, then the model with three.
    let held = [(1, 0), (1, 2), (3, 1), (5, 1), (5, 3), (5, 4)];
    for (within, placed) in held {
        let within = d
            .get(within)
            .map_or(Entities::Root, |&d| Entities::Definition(d));
        m.add_instance(within, d[placed], Transform::IDENTITY)
            .unwrap();
    }
    for name in ["a", "b", "c"] {
        let pattern = HatchPattern {
            name: name.into(),
            ..HatchPattern::default()
        };
        m.add_hatch_pattern(pattern).unwrap();
    }
    let mut raw = m.into_raw();
    let sorted = [(0, 2), (1, 1), (2, 0), (3, 1), (5, 2)];
    let mut write = |list: &[(usize, usize)]| {
        raw.features.instance_hatch = list.to_vec();
        Document::from_model_with(&raw, env())
            .unwrap()
            .write()
            .unwrap()
    };
    let bytes = write(&sorted);
    assert_eq!(
        Model::parse(&bytes).unwrap().features.instance_hatch,
        sorted
    );
    assert!(write(&[(5, 2), (2, 0), (0, 2), (3, 1), (1, 1)]) == bytes);
    assert!(write(&[(5, 0), (3, 1), (2, 0), (1, 1), (0, 2), (5, 2)]) == bytes);
}

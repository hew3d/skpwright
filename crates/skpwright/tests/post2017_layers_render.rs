//! Layer folders, layer line styles and page behavior, the newer rendering
//! options and the coordinate reference system of the 2027 corpus
//! (`corpus/2027`): the authored values, the lossless document round trip
//! and the model-to-file-to-model round trip.

use std::path::PathBuf;

use skpwright::unstable::raw::{Features, LayerFolder, RawModel as Model};
use skpwright::unstable::ArchiveDocument as Document;
use skpwright::{Crs, RenderingOptions, WriteEnv};

const FILES: [&str; 13] = [
    "f-layer-folder",
    "k-folder-hidden",
    "k-folder-newpages",
    "f-layer-linestyle",
    "k-layer-ls-all",
    "f-layer-pagebehavior",
    "g-render-ao",
    "j-ao-vals",
    "j-sec-fillcolor",
    "j-sec-defaultfill",
    "j-horizon",
    "g-render-hidden",
    "g-crs",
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

fn options(m: &Model) -> &RenderingOptions {
    m.rendering.as_ref().unwrap()
}

fn assert_no_diagnostics(name: &str, m: &Model) {
    assert!(m.diagnostics.is_empty(), "{name}: {:?}", m.diagnostics);
}

#[test]
fn every_file_reads_without_diagnostics() {
    for f in FILES {
        assert_no_diagnostics(f, &model(f));
    }
}

#[test]
fn nested_layer_folders() {
    let m = model("f-layer-folder");
    let names: Vec<&str> = m.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Layer0", "InA", "InB", "Loose"]);
    assert_eq!(
        m.features.layer_folders,
        [LayerFolder {
            name: "Folder A".into(),
            hidden: false,
            hidden_on_new_pages: false,
            layers: vec![1],
            folders: vec![LayerFolder {
                name: "Sub B".into(),
                hidden: true,
                hidden_on_new_pages: false,
                layers: vec![2],
                folders: vec![],
            }],
        }]
    );
    // A hidden folder does not hide its layers.
    assert!(m.layers.iter().all(|l| l.visible));
    assert!(m.features.layer_line_styles.is_empty());
    assert!(m.features.layer_page_behavior.is_empty());
}

#[test]
fn folder_flags_are_independent() {
    let m = model("k-folder-hidden");
    let [f] = &m.features.layer_folders[..] else {
        panic!("one folder")
    };
    assert_eq!(f.name, "F");
    assert!(f.hidden && !f.hidden_on_new_pages);
    assert!(f.layers.is_empty() && f.folders.is_empty());
    let m = model("k-folder-newpages");
    let [f] = &m.features.layer_folders[..] else {
        panic!("one folder")
    };
    assert!(!f.hidden && f.hidden_on_new_pages);
}

#[test]
fn layer_line_styles() {
    let m = model("f-layer-linestyle");
    assert_eq!(m.features.layer_line_styles, [(1, 2), (2, 3)]);
    assert!(m.features.layer_folders.is_empty());
    // Every stock style, once; the first is a layer's own choice, not the
    // absence of one.
    let m = model("k-layer-ls-all");
    let all: Vec<(usize, usize)> = (0..12).map(|i| (i + 1, i)).collect();
    assert_eq!(m.features.layer_line_styles, all);
    assert_eq!(m.layers.len(), 13);
}

#[test]
fn layer_page_behavior() {
    let m = model("f-layer-pagebehavior");
    assert_eq!(m.layers[1].name, "PB");
    assert_eq!(m.features.layer_page_behavior, [(1, 1)]);
}

#[test]
fn ambient_occlusion() {
    let ro = options(&model("g-render-ao")).clone();
    assert_eq!(ro.ambient_occlusion, Some(true));
    assert_eq!(ro.ambient_occlusion_distance, Some(2.5));
    assert_eq!(ro.ambient_occlusion_intensity, Some(0.8));
    assert_eq!(ro.ambient_occlusion_multiplier, Some(1.5));
    assert_eq!(ro.ambient_occlusion_color_enabled, Some(true));
    assert_eq!(ro.ambient_occlusion_color, Some([10, 20, 30, 255]));
    // Each value set on its own, without turning the option on.
    let ro = options(&model("j-ao-vals")).clone();
    assert_eq!(ro.ambient_occlusion, Some(false));
    assert_eq!(ro.ambient_occlusion_distance, Some(7.5));
    assert_eq!(ro.ambient_occlusion_intensity, Some(0.25));
    assert_eq!(ro.ambient_occlusion_multiplier, Some(2.0));
    assert_eq!(ro.ambient_occlusion_color_enabled, Some(false));
    assert_eq!(ro.ambient_occlusion_color, Some([0, 0, 0, 255]));
}

#[test]
fn section_fill_and_horizon() {
    let m = model("j-sec-fillcolor");
    let ro = options(&m);
    assert_eq!(ro.section_fill_color, Some([11, 22, 33, 255]));
    assert_eq!(ro.section_cut_color, [44, 55, 66, 255]);
    assert_eq!(ro.section_fill, Some(false));
    // The hatch settings repeat the fill colour and hold nothing else.
    assert_eq!(m.features.render_hatch, None);
    let m = model("j-sec-defaultfill");
    assert_eq!(options(&m).default_section_fill_style, Some(true));
    assert_eq!(options(&m).section_fill, Some(false));
    let m = model("j-horizon");
    assert_eq!(options(&m).horizon_color, Some([90, 80, 70, 255]));
    assert_eq!(options(&m).default_section_fill_style, Some(false));
    let m = model("g-render-hidden");
    assert!(options(&m).hidden_geometry && options(&m).hidden_objects);
}

#[test]
fn the_style_document_holds_the_same_settings() {
    let d = Document::open(&bytes("g-render-ao")).unwrap();
    let xml = String::from_utf8(
        d.entry("styles/[Architectural Design Style]_1/style.xml")
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    for (id, ty, v) in [
        (8100, 1, "1"),
        (8102, 6, "2.5"),
        (8103, 6, "0.80000001"),
        (8105, 1, "1"),
        (8106, 4, "-14806006"),
        (8107, 6, "1.5"),
    ] {
        let item =
            format!("<sty:item id=\"{id}\">\n      <t:variant type=\"{ty}\">{v}</t:variant>");
        assert!(xml.contains(&item), "item {id}");
    }
    // A file written from the model names the same values.
    let m = model("g-render-ao");
    let written = Document::from_model_with(&m, env())
        .unwrap()
        .write()
        .unwrap();
    let back = Document::open(&written).unwrap();
    let names = back.entry_names();
    let current = names
        .iter()
        .find(|n| n.starts_with("styles/") && n.ends_with("_1/style.xml"))
        .unwrap();
    let xml = String::from_utf8(back.entry(current).unwrap().to_vec()).unwrap();
    for (id, ty, v) in [
        (8100, 1, "1"),
        (8103, 6, "0.80000001"),
        (8106, 4, "-14806006"),
    ] {
        let item =
            format!("<sty:item id=\"{id}\">\n      <t:variant type=\"{ty}\">{v}</t:variant>");
        assert!(xml.contains(&item), "written item {id}");
    }
}

#[test]
fn coordinate_reference_system() {
    let m = model("g-crs");
    assert_eq!(
        m.features.crs,
        Some(Crs {
            eastings: 500000.0,
            northings: 4000000.0,
            height: 12.5,
            x_axis: [0.6, 0.8],
            scale: 0.9996,
            name: "TestCRS".into(),
            description: "a crs".into(),
            map_zone: "Zone 10".into(),
            geodetic_datum: String::new(),
            vertical_datum: String::new(),
            map_projection: String::new(),
            map_unit: String::new(),
            map_unit_meters: None,
            tgl_id: String::new(),
            calibration_file_name: String::new(),
            unknown: vec![],
        })
    );
    // An empty record is no system.
    for f in FILES.iter().filter(|f| **f != "g-crs") {
        assert_eq!(model(f).features.crs, None, "{f}");
    }
}

#[test]
fn the_document_round_trips_byte_for_byte() {
    for f in FILES {
        let d = bytes(f);
        let mut doc = Document::open(&d).unwrap();
        assert_eq!(doc.write().unwrap(), d, "{f}: untouched copy");
        assert!(doc.foreign_streams().is_empty(), "{f}");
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
fn model_to_file_to_model() {
    for f in FILES {
        let m = model(f);
        let written = Document::from_model_with(&m, env())
            .unwrap()
            .write()
            .unwrap();
        let back = Model::parse(&written).unwrap();
        assert_eq!(back.features, m.features, "{f}");
        assert_eq!(back.rendering, m.rendering, "{f}");
        assert_eq!(back.layers, m.layers, "{f}");
        // The active style's document takes the current settings when a
        // model is written, so only its identity is compared.
        let style_names = |m: &Model| m.styles.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
        assert_eq!(style_names(&back), style_names(&m), "{f}");
        assert!(back.diagnostics.is_empty(), "{f}: {:?}", back.diagnostics);
        let again = Document::open(&written).unwrap();
        assert_eq!(again.clone().write().unwrap(), written, "{f}");
        assert!(again.foreign_streams().is_empty(), "{f}");
    }
}

#[test]
fn a_model_without_the_features_writes_none_of_their_records() {
    let mut m = model("g-crs");
    m.features = Features::default();
    let written = Document::from_model_with(&m, env())
        .unwrap()
        .write()
        .unwrap();
    let doc = Document::open(&written).unwrap();
    let records = doc.records().unwrap();
    assert!(!records.contains("0x3c91"));
    // A file of 2027 holds the reference system record, empty without one.
    assert!(records.contains("0x0218"));
    let back = doc.model().unwrap();
    assert!(back.features.is_empty());
    assert!(back.diagnostics.is_empty());
    assert!(!back.to_json().contains("\"features\""));
    // A model read from an older file names neither the newer rendering
    // options nor the default section fill record.
    let old =
        std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2026/box.skp"))
            .unwrap();
    let m = Model::parse(&old).unwrap();
    assert_eq!(options(&m).default_section_fill_style, None);
    let written = Document::from_model_with(&m, env())
        .unwrap()
        .write()
        .unwrap();
    assert!(!Document::open(&written)
        .unwrap()
        .records()
        .unwrap()
        .contains("0x738c"));
}

#[test]
fn an_authored_model() {
    let mut m = model("f-layer-folder");
    for name in ["Walls", "Doors"] {
        m.layers.push(skpwright::unstable::raw::Layer {
            name: name.into(),
            visible: true,
            rgba: [10, 20, 30, 255],
        });
    }
    m.features.layer_folders = vec![
        LayerFolder {
            name: "Outer & <one>".into(),
            hidden: false,
            hidden_on_new_pages: true,
            layers: vec![4, 5],
            folders: vec![
                LayerFolder {
                    name: "Inner".into(),
                    layers: vec![1],
                    ..LayerFolder::default()
                },
                LayerFolder {
                    name: "Empty".into(),
                    hidden: true,
                    ..LayerFolder::default()
                },
            ],
        },
        LayerFolder {
            name: "Second".into(),
            layers: vec![3],
            ..LayerFolder::default()
        },
    ];
    m.features.layer_line_styles = vec![(0, 0), (4, 11), (5, 2)];
    m.features.layer_page_behavior = vec![(2, 1), (5, 7)];
    m.features.crs = Some(Crs {
        eastings: 1.5,
        northings: -2.25,
        height: 0.0,
        x_axis: [1.0, 0.0],
        scale: 1.0,
        name: "N".into(),
        description: String::new(),
        map_zone: "Z".into(),
        geodetic_datum: "NAD83".into(),
        vertical_datum: String::new(),
        map_projection: "UTM".into(),
        map_unit: "foot".into(),
        map_unit_meters: Some(0.3048),
        tgl_id: String::new(),
        calibration_file_name: "cal.txt".into(),
        unknown: vec![(0x7EA1, vec![1, 2, 3])],
    });
    let ro = m
        .rendering
        .get_or_insert_with(RenderingOptions::sketchup_default);
    ro.ambient_occlusion = Some(true);
    ro.ambient_occlusion_distance = Some(3.25);
    ro.ambient_occlusion_intensity = Some(0.1);
    ro.ambient_occlusion_multiplier = Some(4.0);
    ro.ambient_occlusion_color_enabled = Some(true);
    ro.ambient_occlusion_color = Some([1, 2, 3, 255]);
    ro.default_section_fill_style = Some(true);
    ro.horizon_color = Some([4, 5, 6, 255]);
    let written = Document::from_model_with(&m, env())
        .unwrap()
        .write()
        .unwrap();
    let back = Model::parse(&written).unwrap();
    // The edited style settings leave the current settings apart from
    // the active style, which the modified flag says (§16.14).
    let mut features = back.features.clone();
    assert!(features.current_style.take().is_some_and(|c| c.modified));
    assert_eq!(features, m.features);
    assert_eq!(back.rendering, m.rendering);
    assert_eq!(back.layers, m.layers);
    assert!(back.diagnostics.is_empty(), "{:?}", back.diagnostics);
    let again = Document::from_model_with(&m, env())
        .unwrap()
        .write()
        .unwrap();
    assert_eq!(written, again);
    let doc = Document::open(&written).unwrap();
    assert_eq!(doc.clone().write().unwrap(), written);
    assert!(doc.foreign_streams().is_empty());
}

#[test]
fn a_reference_that_names_nothing_is_refused() {
    let write = |m: &Model| Document::from_model_with(m, env());
    let mut m = model("f-layer-folder");
    m.features.layer_folders[0].layers.push(9);
    assert!(write(&m).is_err());
    // A style index past the stock ones is dropped, not refused: the
    // write succeeds and a note names the layer.
    let mut m = model("f-layer-linestyle");
    m.features.layer_line_styles.push((1, 12));
    let name = format!("{:?}", m.layers[1].name);
    let doc = write(&m).unwrap();
    assert!(
        doc.notes().iter().any(|n| n.contains(&name)),
        "{:?}",
        doc.notes()
    );
    let mut m = model("f-layer-linestyle");
    m.features.layer_line_styles.push((7, 0));
    assert!(write(&m).is_err());
    let mut m = model("f-layer-pagebehavior");
    m.features.layer_page_behavior.push((8, 1));
    assert!(write(&m).is_err());
    let mut m = model("g-crs");
    m.features
        .crs
        .as_mut()
        .unwrap()
        .unknown
        .push((0x7E91, vec![]));
    assert!(write(&m).is_err());
}

#[test]
fn the_json_names_the_new_features() {
    let j = model("f-layer-folder").to_json();
    assert!(j.contains("\"layer_folders\""));
    assert!(j.contains("\"Sub B\""));
    let j = model("k-layer-ls-all").to_json();
    assert!(j.contains("\"layer_line_styles\""));
    let j = model("f-layer-pagebehavior").to_json();
    assert!(j.contains("\"layer_page_behavior\":[{\"layer\":1,\"value\":1}]"));
    let j = model("g-crs").to_json();
    assert!(j.contains("\"crs\"") && j.contains("\"TestCRS\""));
    assert!(j.contains("\"ambient_occlusion_distance\""));
}

/// An empty description and map zone have no record (`0x7e98`, `0x7e9c`):
/// a rewrite holds the two where the file it read does.
#[test]
fn a_rewrite_adds_no_empty_coordinate_record() {
    /// The tags of the records that tile `data`, and of those inside them.
    fn tags(mut data: &[u8], out: &mut Vec<u16>) -> bool {
        while data.len() >= 6 {
            let tag = u16::from_le_bytes([data[0], data[1]]);
            let len = u32::from_le_bytes([data[2], data[3], data[4], data[5]]) as usize;
            let Some(body) = data.get(6..6 + len) else {
                return false;
            };
            out.push(tag);
            if tag == 0x7E90 {
                assert!(tags(body, out), "the section tiles");
            }
            data = &data[6 + len..];
        }
        data.is_empty()
    }
    let held = |bytes: &[u8]| {
        let tree = Document::open(bytes).unwrap().tree().unwrap();
        let section = tree.get(0x0218).expect("the section").to_bytes();
        let mut all = Vec::new();
        assert!(tags(&section[6..], &mut all), "the section tiles");
        assert!(all.contains(&0x7E91), "its fields: {all:04x?}");
        [0x7E98, 0x7E9C].map(|t| all.iter().filter(|&&x| x == t).count())
    };
    let mut without = 0;
    for name in [
        "g-crs",
        "j-crs-cal",
        "j-crs-datum",
        "j-crs-proj",
        "j-crs-tgl",
        "j-crs-unit-feet",
        "j-crs-unit-us_survey_feet",
        "j-crs-vert",
    ] {
        let data = bytes(name);
        let m = model(name);
        let crs = m.features.crs.as_ref().expect("a coordinate system");
        let want = held(&data);
        assert_eq!(
            want,
            [
                !crs.description.is_empty() as usize,
                !crs.map_zone.is_empty() as usize
            ],
            "{name}: the file read"
        );
        without += (want == [0, 0]) as usize;
        let out = Document::from_model_with(&m, env())
            .unwrap()
            .write()
            .unwrap();
        assert_eq!(held(&out), want, "{name}");
    }
    assert!(without > 0, "a file without either");
}

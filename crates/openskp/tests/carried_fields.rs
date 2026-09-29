//! Every field the model carries beyond geometry survives a write and a
//! read in both containers, set to a value the corpus never holds: the
//! properties of annotations, dictionaries on every kind of owner,
//! previews, classification schemas, the flags of placements, and the
//! rest. A corpus file exercises what SketchUp wrote; this exercises what
//! the writers and readers do with what a program sets.

use openskp::{
    Attributes, Classification, Container, Dictionary, Document, Document17, Guide, GuidePoint,
    Material, Model, Owner, SectionPlane, Value,
};

fn corpus(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus").join(name)
}

/// A small PNG, distinct for each `seed`.
fn png(seed: u8) -> Vec<u8> {
    // The bytes of a 1×1 PNG, with the seed in a text chunk-free tail: a
    // reader checks the signature and the writers keep the bytes.
    let mut v = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];
    v.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
    v.extend_from_slice(&[seed, seed, seed, seed]);
    v
}

fn dict(name: &str, tag: i32) -> Dictionary {
    Dictionary {
        name: name.into(),
        entries: vec![
            ("tag".into(), Value::Int(tag)),
            ("text".into(), Value::Text(format!("{name} {tag}"))),
            ("on".into(), Value::Bool(tag % 2 == 0)),
            ("x".into(), Value::Double(tag as f64 / 8.0)),
            ("list".into(), Value::Array(vec![Value::Int(1), Value::Text("a".into())])),
            ("nothing".into(), Value::Nil),
        ],
        flag: (tag % 2) as u32,
    }
}

/// The model of a corpus file with every carried field set.
fn model() -> Model {
    let mut m = Model::read(corpus("2017/feature-pack.skp")).unwrap();
    // A second layer to be active, and a material every element wears.
    let layer = m.layers.len();
    m.layers.push(openskp::Layer {
        name: "Notes".into(),
        visible: true,
        rgba: [10, 200, 30, 255],
    });
    let layer_slot = m.layer_links.iter().map(|l| l.0).max().unwrap_or(0) + 1;
    m.layer_links.push((layer_slot, layer));
    m.active_layer = Some(layer);
    let material_slot = m.material_links[0].0;
    let material = m.material_links[0].1;
    match &mut m.materials[material] {
        Material::Solid { colorize_type, .. } | Material::Textured { colorize_type, .. } => {
            *colorize_type = 1;
        }
    }
    // Annotations of the model's own run, each on the new layer, painted
    // and hidden.
    for t in &mut m.texts {
        t.layer = layer_slot;
        t.material = Some(material_slot);
        t.hidden = true;
        t.view_direction = [0.6, 0.0, -0.8];
    }
    assert!(!m.texts.is_empty(), "feature-pack holds texts");
    for d in &mut m.dimensions {
        d.layer = layer_slot;
        d.material = Some(material_slot);
        d.hidden = true;
        d.arrow = 2;
        d.variant = 2;
    }
    assert!(!m.dimensions.is_empty(), "feature-pack holds dimensions");
    let root = m.geometry.iter().position(|r| r.def_index.is_none()).unwrap();
    m.guides.push(Guide {
        def_index: None,
        point_m: [0.1, 0.2, 0.3],
        direction: [0.0, 0.0, 1.0],
        pid: 0,
        bounds: [-1e30, 1e30],
        layer: layer_slot,
        material: Some(material_slot),
        hidden: true,
    });
    m.geometry[root].guide_points.push(GuidePoint {
        pid: 0,
        point_m: [0.4, 0.5, 0.6],
        anchor_m: [0.0; 3],
        layer: layer_slot,
        material: Some(material_slot),
        hidden: true,
    });
    m.geometry[root].sections.push(SectionPlane {
        pid: 0,
        plane: [0.0, 0.0, 1.0, -3.0],
        hidden: true,
        name: String::new(),
        symbol: String::new(),
        layer: layer_slot,
        material: Some(material_slot),
    });
    // An edge painted.
    m.geometry[root].mesh.edges[0].material = Some(material_slot);
    // Dictionaries on every kind of owner, told apart by their content.
    let owners = vec![
        Owner::Model,
        Owner::Definition(0),
        Owner::Material(material),
        Owner::Layer(layer),
        Owner::Face(root, 0),
        Owner::Edge(root, 1),
        Owner::Instance(root, 0),
        Owner::SectionPlane(root, 0),
        Owner::GuidePoint(root, 0),
        Owner::Guide(m.guides.len() - 1),
        Owner::Text(0),
        Owner::Dimension(0),
    ];
    let curve_run = m.geometry.iter().position(|r| !r.curves.is_empty());
    let image_run = m.geometry.iter().position(|r| !r.images.is_empty());
    let mut owners = owners;
    if let Some(r) = curve_run {
        owners.push(Owner::Curve(r, 0));
    }
    if let Some(r) = image_run {
        owners.push(Owner::Image(r, 0));
    }
    assert!(!m.geometry[root].placed.is_empty(), "feature-pack places instances at the root");
    m.dictionaries = owners
        .iter()
        .enumerate()
        .map(|(i, &owner)| Attributes {
            owner,
            dictionaries: vec![dict("OpenSKP", i as i32 + 1), dict("Second", 100 + i as i32)],
        })
        .collect();
    // Previews, a classification, the flag, the placement's own fields.
    m.thumbnail = Some(png(1));
    m.preview = Some(png(2));
    m.definitions[0].thumbnail = Some(png(3));
    m.definitions[0].thumbnail_camera = m.camera.clone();
    m.definitions[0].flag = false;
    m.scenes[0].thumbnail = Some(png(4));
    // Not the last scene, which is what a writer selects on its own.
    assert!(m.scenes.len() >= 2, "feature-pack holds two scenes");
    m.selected_scene = Some(0);
    m.classifications = vec![Classification {
        name: "Test".into(),
        source_path: "/schemas/test.skc".into(),
        data: b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0".to_vec(),
    }];
    let p = &mut m.geometry[root].placed[0];
    p.guid = "0123456789abcdef0123456789abcdef".into();
    p.casts_shadows = false;
    p.receives_shadows = false;
    p.locked = true;
    // A watermark on the active style, loaded at a time of its own.
    let watermark = openskp::Watermark {
        name: "Mark".into(),
        source_file: "/images/mark.png".into(),
        background: true,
        tiled: false,
        stretched: true,
        keep_aspect_ratio: true,
        position: 4,
        mask: false,
        blend: 0.5,
        scale: 0.25,
        image_bytes: Some(png(10)),
        time: 1_600_000_000,
    };
    let active = m.active_style.unwrap_or(0);
    m.styles[active].watermarks.push(watermark.clone());
    m.watermarks.push(watermark);
    m
}

fn check(m: &Model, b: &Model, what: &str) {
    let layer_name = |x: &Model, slot: u16| x.layer_of(slot).map(|l| l.name.clone());
    let mat_name = |x: &Model, slot: Option<u16>| {
        slot.and_then(|s| x.material_of(s)).map(|mm| match mm {
            Material::Solid { name, .. } | Material::Textured { name, .. } => name.clone(),
        })
    };
    assert_eq!(
        b.layers.get(b.active_layer.unwrap()).map(|l| &l.name),
        Some(&"Notes".to_string()),
        "{what}: active layer"
    );
    let colorized: Vec<u32> = b
        .materials
        .iter()
        .map(|x| match x {
            Material::Solid { colorize_type, .. } | Material::Textured { colorize_type, .. } => {
                *colorize_type
            }
        })
        .filter(|c| *c == 1)
        .collect();
    assert_eq!(colorized.len(), 1, "{what}: colorize type");
    let drawn = |x: &Model, layer: u16, material: Option<u16>, hidden: bool| {
        (layer_name(x, layer), mat_name(x, material), hidden)
    };
    let want = drawn(m, m.texts[0].layer, m.texts[0].material, true);
    assert_eq!(want.0.as_deref(), Some("Notes"));
    assert!(want.1.is_some());
    for t in &b.texts {
        assert_eq!(drawn(b, t.layer, t.material, t.hidden), want, "{what}: text");
        assert!((t.view_direction[0] - 0.6).abs() < 1e-9, "{what}: view direction");
    }
    for d in &b.dimensions {
        assert_eq!(drawn(b, d.layer, d.material, d.hidden), want, "{what}: dimension");
        assert_eq!((d.arrow, d.variant), (2, 2), "{what}: dimension arrow and variant");
    }
    let g = b.guides.iter().find(|g| (g.point_m[0] - 0.1).abs() < 1e-9).expect("the guide");
    assert_eq!(drawn(b, g.layer, g.material, g.hidden), want, "{what}: guide");
    let root = b.geometry.iter().position(|r| r.def_index.is_none()).unwrap();
    let gp = b.geometry[root]
        .guide_points
        .iter()
        .find(|p| (p.point_m[0] - 0.4).abs() < 1e-9)
        .expect("the guide point");
    assert_eq!(drawn(b, gp.layer, gp.material, gp.hidden), want, "{what}: guide point");
    let sp = b.geometry[root]
        .sections
        .iter()
        .find(|s| (s.plane[3] + 3.0).abs() < 1e-9)
        .expect("the section plane");
    assert_eq!(drawn(b, sp.layer, sp.material, sp.hidden), want, "{what}: section plane");
    let painted: Vec<_> = b.geometry[root]
        .mesh
        .edges
        .iter()
        .filter(|e| e.material.is_some())
        .collect();
    assert_eq!(painted.len(), 1, "{what}: one painted edge");
    assert_eq!(mat_name(b, painted[0].material), want.1, "{what}: edge material");

    // Dictionaries: the same owners, by kind and index within the root
    // run, with the same content, nil entries apart in a 2026 file.
    // Dictionaries by owner, the owner named by kind and index within the
    // root run; a container may split one owner's over two sets, and a
    // document takes a `ModelProperties` dictionary of its own.
    let keyed = |x: &Model| -> std::collections::BTreeMap<String, Vec<String>> {
        let root = x.geometry.iter().position(|r| r.def_index.is_none()).unwrap();
        let mut out: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for a in &x.dictionaries {
            let owner = match a.owner {
                Owner::Face(r, i)
                | Owner::Edge(r, i)
                | Owner::Instance(r, i)
                | Owner::SectionPlane(r, i)
                | Owner::GuidePoint(r, i)
                | Owner::Image(r, i) => {
                    format!("{:?} root={} i={i}", std::mem::discriminant(&a.owner), r == root)
                }
                // A 2026 file lists plain curves before arcs, so a curve
                // is named by what it is, not where it stands.
                Owner::Curve(r, i) => {
                    let c = &x.geometry[r].curves[i];
                    format!("curve root={} arc={} members={}", r == root, c.arc.is_some(), c.members)
                }
                Owner::Guide(i) => format!("guide {}", x.guides[i].point_m[0]),
                other => format!("{other:?}"),
            };
            for d in &a.dictionaries {
                if d.name == "ModelProperties" {
                    continue;
                }
                let e: Vec<String> = d
                    .entries
                    .iter()
                    .filter(|(_, v)| *v != Value::Nil || b.container == Container::Carchive2017)
                    .map(|(k, v)| format!("{k}={v:?}"))
                    .collect();
                out.entry(owner.clone())
                    .or_default()
                    .push(format!("{} {} [{}]", d.name, d.flag, e.join(";")));
            }
        }
        for v in out.values_mut() {
            v.sort();
        }
        out
    };
    assert_eq!(keyed(m), keyed(b), "{what}: dictionaries");

    assert_eq!(b.thumbnail, m.thumbnail, "{what}: model thumbnail");
    assert_eq!(b.preview, m.preview, "{what}: model preview");
    assert_eq!(b.definitions[0].thumbnail, m.definitions[0].thumbnail, "{what}: definition thumbnail");
    let (ca, cb) = (
        m.definitions[0].thumbnail_camera.as_ref().unwrap(),
        b.definitions[0].thumbnail_camera.as_ref().unwrap(),
    );
    assert!((ca.eye_m[0] - cb.eye_m[0]).abs() < 1e-9, "{what}: thumbnail camera");
    assert!(!b.definitions[0].flag, "{what}: definition flag");
    assert_eq!(b.scenes[0].thumbnail, m.scenes[0].thumbnail, "{what}: scene thumbnail");
    assert_eq!(b.selected_scene, m.selected_scene, "{what}: selected scene");
    assert_eq!(b.classifications, m.classifications, "{what}: classifications");
    let p = &b.geometry[root].placed[0];
    assert_eq!(p.guid, "0123456789abcdef0123456789abcdef", "{what}: placement GUID");
    assert_eq!(
        (p.casts_shadows, p.receives_shadows, p.locked),
        (false, false, true),
        "{what}: placement flags"
    );
    let times: Vec<u32> = b
        .styles
        .iter()
        .flat_map(|s| s.watermarks.iter().map(|w| w.time))
        .collect();
    assert!(!times.is_empty() && times.iter().all(|t| *t == 1_600_000_000), "{what}: watermark time");
}

#[test]
fn every_carried_field_survives_a_2017_write() {
    let m = model();
    let doc = Document17::from_model(&m).unwrap();
    assert!(doc.notes().is_empty(), "{:?}", doc.notes());
    let b = Model::parse(&doc.write()).unwrap();
    assert_eq!(b.container, Container::Carchive2017);
    check(&m, &b, "2017");
}

#[test]
fn every_carried_field_survives_a_2026_write() {
    let m = model();
    let doc = Document::from_model(&m).unwrap();
    assert!(doc.notes().is_empty(), "{:?}", doc.notes());
    let b = Model::parse(&doc.write().unwrap()).unwrap();
    assert_eq!(b.container, Container::Zip);
    check(&m, &b, "2026");
}

/// What a 2017 file holds that a 2026 file is not known to: strokes and
/// a matched photo survive a 2017 write, and a 2026 write says it left
/// them out.
#[test]
fn strokes_and_a_matched_photo_are_2017_only() {
    let mut m = Model::read(corpus("2017/two-scenes.skp")).unwrap();
    m.styles[0].strokes = Some(openskp::Strokes {
        numbers: [0.01, 2.0],
        settings: (16, 1, 3),
        variants: 2,
        lengths: vec![32, 64],
        images: vec![png(5), png(6), png(7), png(8)],
    });
    m.scenes[0].match_photo = Some(openskp::MatchPhoto {
        path: "/photos/site.jpg".into(),
        image: png(9),
        width: 640,
        height: 480,
        time: 1_500_000_000,
        scale: 1.0,
        points: vec![[0.1, 0.2, 0.0], [0.3, 0.4, 0.0]],
    });
    let doc = Document17::from_model(&m).unwrap();
    let b = Model::parse(&doc.write()).unwrap();
    assert_eq!(b.styles[0].strokes, m.styles[0].strokes, "strokes");
    assert_eq!(b.scenes[0].match_photo, m.scenes[0].match_photo, "matched photo");
    let doc = Document::from_model(&m).unwrap();
    let notes = doc.notes().join("\n");
    assert!(notes.contains("strokes") && notes.contains("matched photo"), "{notes}");
    let b = Model::parse(&doc.write().unwrap()).unwrap();
    assert!(b.styles[0].strokes.is_none() && b.scenes[0].match_photo.is_none());
}

/// Definition previews are entries named after their definitions; names
/// that collide as entry names (case apart, or the same) still reach
/// the right definition.
#[test]
fn definition_previews_survive_colliding_names() {
    let mut m = Model::read(corpus("2017/feature-pack.skp")).unwrap();
    // The second and fourth "Twin" have no preview of their own: the
    // second sits after one that has, the fourth before one. The last
    // definition's preview is a JPEG.
    let names = ["Box", "box", "Twin", "Twin", "a/b", "Twin", "Twin", "Photo"];
    assert!(m.definitions.len() >= names.len());
    for (i, name) in names.iter().enumerate() {
        m.definitions[i].name = name.to_string();
        m.definitions[i].thumbnail = (i != 3 && i != 5).then(|| png(i as u8 + 20));
    }
    m.definitions[7].thumbnail = Some(vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1]);
    let doc = Document::from_model(&m).unwrap();
    let b = Model::parse(&doc.write().unwrap()).unwrap();
    for (i, name) in names.iter().enumerate() {
        let want = &m.definitions[i];
        assert!(
            b.definitions.iter().any(|d| d.name == *name && d.thumbnail == want.thumbnail),
            "definition {i} {name:?} lost its preview"
        );
    }
}

/// A model naming no selected scene gets the last one from either writer.
#[test]
fn the_last_scene_is_selected_by_default() {
    let mut m = Model::read(corpus("2017/two-scenes.skp")).unwrap();
    assert_eq!(m.scenes.len(), 2);
    m.selected_scene = None;
    let b = Model::parse(&Document17::from_model(&m).unwrap().write()).unwrap();
    assert_eq!(b.selected_scene, Some(1), "2017");
    let b = Model::parse(&Document::from_model(&m).unwrap().write().unwrap()).unwrap();
    assert_eq!(b.selected_scene, Some(1), "2026");
}

/// Area and volume units, which a 2017 file holds when a later SketchUp
/// saved it, survive a 2017 write as they do a 2026 one.
#[test]
fn area_and_volume_units_survive_both_writers() {
    let mut m = Model::read(corpus("2017/box.skp")).unwrap();
    m.units.area_unit = Some(4);
    m.units.volume_unit = Some(7);
    m.units.area_precision = Some(3);
    m.units.volume_precision = Some(1);
    let b = Model::parse(&Document17::from_model(&m).unwrap().write()).unwrap();
    assert_eq!(
        (b.units.area_unit, b.units.volume_unit, b.units.area_precision, b.units.volume_precision),
        (Some(4), Some(7), Some(3), Some(1)),
        "2017"
    );
    let b = Model::parse(&Document::from_model(&m).unwrap().write().unwrap()).unwrap();
    assert_eq!(
        (b.units.area_unit, b.units.volume_unit, b.units.area_precision, b.units.volume_precision),
        (Some(4), Some(7), Some(3), Some(1)),
        "2026"
    );
}

//! Every field the model carries beyond geometry survives a write and a
//! read in both containers, set to a value the corpus never holds: the
//! properties of annotations, dictionaries on every kind of owner,
//! previews, classification schemas, the flags of placements, and the
//! rest. A corpus file exercises what SketchUp wrote; this exercises what
//! the writers and readers do with what a program sets.

use skpwright::unstable::{ArchiveDocument as Document, StreamDocument};
use skpwright::{
    Attributes, Classification, Container, Dictionary, Guide, GuidePoint, Material, Model, Owner,
    SectionPlane, StyleItem, StyleValue, Value,
};

fn corpus(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(name)
}

/// A small PNG, distinct for each `seed`.
fn png(seed: u8) -> Vec<u8> {
    // The bytes of a 1×1 PNG, with the seed in a text chunk-free tail: a
    // reader checks the signature and the writers keep the bytes.
    let mut v = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];
    v.extend_from_slice(&[
        0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0,
    ]);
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
            (
                "list".into(),
                Value::Array(vec![Value::Int(1), Value::Text("a".into())]),
            ),
            ("nothing".into(), Value::Nil),
        ],
        flag: (tag % 2) as u32,
        children: Vec::new(),
    }
}

/// The model of a corpus file with every carried field set.
fn model() -> Model {
    let mut m = Model::read(corpus("2017/feature-pack.skp")).unwrap();
    // A second layer to be active, and a material every element wears.
    let layer = m.layers.len();
    m.layers.push(skpwright::Layer {
        name: "Notes".into(),
        visible: true,
        rgba: [10, 200, 30, 255],
    });
    let layer_slot = m.layer_links.iter().map(|l| l.0).max().unwrap_or(0) + 1;
    m.layer_links.push((layer_slot, layer));
    m.active_layer = Some(layer);
    m.current_material = Some(m.materials.len() - 1);
    // Style items the rendering options do not name, at values no
    // default document holds.
    for s in &mut m.styles {
        s.items = vec![
            StyleItem {
                id: 1016,
                value: StyleValue::Bool(false),
            },
            StyleItem {
                id: 4008,
                value: StyleValue::Int(3),
            },
            StyleItem {
                id: 8104,
                value: StyleValue::Int(-1),
            },
        ];
    }
    // Section fill, which a 2017 style holds when a later SketchUp saved
    // it; the active style is written with the document's settings.
    for ro in m
        .styles
        .iter_mut()
        .map(|s| &mut s.settings)
        .chain(m.rendering.as_mut())
    {
        ro.section_fill = Some(true);
        ro.section_fill_color = Some([10, 20, 30, 255]);
    }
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
        t.casts_shadows = false;
        t.view_direction = [0.6, 0.0, -0.8];
    }
    assert!(!m.texts.is_empty(), "feature-pack holds texts");
    for d in &mut m.dimensions {
        d.layer = layer_slot;
        d.material = Some(material_slot);
        d.hidden = true;
        d.casts_shadows = false;
        d.arrow = 2;
        d.variant = 2;
    }
    assert!(!m.dimensions.is_empty(), "feature-pack holds dimensions");
    let root = m
        .geometry
        .iter()
        .position(|r| r.def_index.is_none())
        .unwrap();
    m.guides.push(Guide {
        def_index: None,
        point_m: [0.1, 0.2, 0.3],
        direction: [0.0, 0.0, 1.0],
        pid: 0,
        bounds: [-1e30, 1e30],
        layer: layer_slot,
        material: Some(material_slot),
        hidden: true,
        casts_shadows: false,
        receives_shadows: true,
        stipple: 0xFFFF,
    });
    m.geometry[root].guide_points.push(GuidePoint {
        pid: 0,
        point_m: [0.4, 0.5, 0.6],
        anchor_m: [0.0; 3],
        layer: layer_slot,
        material: Some(material_slot),
        hidden: true,
        casts_shadows: false,
        receives_shadows: true,
        flag: 0,
    });
    m.geometry[root].sections.push(SectionPlane {
        pid: 0,
        plane: [0.0, 0.0, 1.0, -3.0],
        hidden: true,
        name: String::new(),
        symbol: String::new(),
        layer: layer_slot,
        material: Some(material_slot),
        casts_shadows: false,
        receives_shadows: true,
        hatch: None,
    });
    // An edge painted.
    m.geometry[root].mesh.edges[0].material = Some(material_slot);
    // Shadow flags off on a face, an edge and the placed image, each
    // the opposite of what SketchUp draws.
    m.geometry[root].mesh.faces[0].casts_shadows = false;
    m.geometry[root].mesh.faces[0].receives_shadows = false;
    m.geometry[root].mesh.edges[1].casts_shadows = false;
    m.geometry[root].mesh.edges[2].receives_shadows = false;
    assert!(
        !m.geometry[root].images.is_empty(),
        "feature-pack places an image at the root"
    );
    m.geometry[root].images[0].casts_shadows = true;
    m.geometry[root].images[0].receives_shadows = false;
    // Dictionaries on every kind of owner, told apart by their content.
    let owners = vec![
        Owner::Model,
        Owner::Definition(0),
        Owner::Material(material),
        Owner::Layer(layer),
        Owner::Face(root, 0),
        Owner::Edge(root, 1),
        Owner::Vertex(root, 2),
        Owner::Instance(root, 0),
        Owner::SectionPlane(root, 0),
        Owner::GuidePoint(root, 0),
        Owner::Guide(m.guides.len() - 1),
        Owner::Text(0),
        Owner::Dimension(0),
        Owner::RenderingOptions,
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
    assert!(
        !m.geometry[root].placed.is_empty(),
        "feature-pack places instances at the root"
    );
    m.dictionaries = owners
        .iter()
        .enumerate()
        .map(|(i, &owner)| Attributes {
            owner,
            dictionaries: vec![
                dict("Skpwright", i as i32 + 1),
                dict("Second", 100 + i as i32),
            ],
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
    let watermark = skpwright::Watermark {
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
    let name_of = |x: &Model, i: Option<usize>| {
        i.and_then(|i| x.materials.get(i)).map(|mm| match mm {
            Material::Solid { name, .. } | Material::Textured { name, .. } => name.clone(),
        })
    };
    assert!(m.current_material.is_some());
    for s in &m.styles {
        let got = b
            .styles
            .iter()
            .find(|x| x.name == s.name)
            .expect("the style");
        for x in &s.items {
            assert!(
                got.items.contains(x),
                "{what}: style {:?} item {}: {:?}",
                s.name,
                x.id,
                got.items
            );
        }
    }
    let first = b
        .styles
        .iter()
        .find(|x| x.name == m.styles[0].name)
        .unwrap();
    assert_eq!(
        (
            first.settings.section_fill,
            first.settings.section_fill_color
        ),
        (Some(true), Some([10, 20, 30, 255])),
        "{what}: section fill"
    );
    assert_eq!(
        name_of(b, b.current_material),
        name_of(m, m.current_material),
        "{what}: current material"
    );
    let colorized: Vec<u32> =
        b.materials
            .iter()
            .map(|x| match x {
                Material::Solid { colorize_type, .. }
                | Material::Textured { colorize_type, .. } => *colorize_type,
            })
            .filter(|c| *c == 1)
            .collect();
    assert_eq!(colorized.len(), 1, "{what}: colorize type");
    let drawn =
        |x: &Model, layer: u16, material: Option<u16>, hidden: bool, shadows: (bool, bool)| {
            (layer_name(x, layer), mat_name(x, material), hidden, shadows)
        };
    let want = drawn(
        m,
        m.texts[0].layer,
        m.texts[0].material,
        true,
        (false, true),
    );
    assert_eq!(want.0.as_deref(), Some("Notes"));
    assert!(want.1.is_some());
    for t in &b.texts {
        assert_eq!(
            drawn(
                b,
                t.layer,
                t.material,
                t.hidden,
                (t.casts_shadows, t.receives_shadows)
            ),
            want,
            "{what}: text"
        );
        assert!(
            (t.view_direction[0] - 0.6).abs() < 1e-9,
            "{what}: view direction"
        );
    }
    for d in &b.dimensions {
        assert_eq!(
            drawn(
                b,
                d.layer,
                d.material,
                d.hidden,
                (d.casts_shadows, d.receives_shadows)
            ),
            want,
            "{what}: dimension"
        );
        assert_eq!(
            (d.arrow, d.variant),
            (2, 2),
            "{what}: dimension arrow and variant"
        );
    }
    let g = b
        .guides
        .iter()
        .find(|g| (g.point_m[0] - 0.1).abs() < 1e-9)
        .expect("the guide");
    assert_eq!(
        drawn(
            b,
            g.layer,
            g.material,
            g.hidden,
            (g.casts_shadows, g.receives_shadows)
        ),
        want,
        "{what}: guide"
    );
    let root = b
        .geometry
        .iter()
        .position(|r| r.def_index.is_none())
        .unwrap();
    let gp = b.geometry[root]
        .guide_points
        .iter()
        .find(|p| (p.point_m[0] - 0.4).abs() < 1e-9)
        .expect("the guide point");
    assert_eq!(
        drawn(
            b,
            gp.layer,
            gp.material,
            gp.hidden,
            (gp.casts_shadows, gp.receives_shadows)
        ),
        want,
        "{what}: guide point"
    );
    assert_eq!(gp.flag, 0, "{what}: guide point flag");
    let sp = b.geometry[root]
        .sections
        .iter()
        .find(|s| (s.plane[3] + 3.0).abs() < 1e-9)
        .expect("the section plane");
    assert_eq!(
        drawn(
            b,
            sp.layer,
            sp.material,
            sp.hidden,
            (sp.casts_shadows, sp.receives_shadows)
        ),
        want,
        "{what}: section plane"
    );
    let flags = |x: &Model| {
        let r = &x.geometry[x
            .geometry
            .iter()
            .position(|r| r.def_index.is_none())
            .unwrap()];
        let count = |f: &dyn Fn(bool, bool) -> bool| {
            (
                r.mesh
                    .faces
                    .iter()
                    .filter(|e| f(e.casts_shadows, e.receives_shadows))
                    .count(),
                r.mesh
                    .edges
                    .iter()
                    .filter(|e| f(e.casts_shadows, e.receives_shadows))
                    .count(),
            )
        };
        (
            count(&|c, r| !c && !r),
            count(&|c, r| !c && r),
            count(&|c, r| c && !r),
            r.images
                .iter()
                .map(|i| (i.casts_shadows, i.receives_shadows))
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(
        flags(b),
        flags(m),
        "{what}: face, edge and image shadow flags"
    );
    let painted: Vec<_> = b.geometry[root]
        .mesh
        .edges
        .iter()
        .filter(|e| e.material.is_some())
        .collect();
    assert_eq!(painted.len(), 1, "{what}: one painted edge");
    assert_eq!(
        mat_name(b, painted[0].material),
        want.1,
        "{what}: edge material"
    );

    // Dictionaries: the same owners, by kind and index within the root
    // run, with the same content, nil entries apart in a 2026 file.
    // Dictionaries by owner, the owner named by kind and index within the
    // root run; a container may split one owner's over two sets, and a
    // document takes a `ModelProperties` dictionary of its own.
    let keyed = |x: &Model| -> std::collections::BTreeMap<String, Vec<String>> {
        let root = x
            .geometry
            .iter()
            .position(|r| r.def_index.is_none())
            .unwrap();
        let mut out: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for a in &x.dictionaries {
            let owner = match a.owner {
                Owner::Face(r, i)
                | Owner::Edge(r, i)
                | Owner::Instance(r, i)
                | Owner::SectionPlane(r, i)
                | Owner::GuidePoint(r, i)
                | Owner::Image(r, i) => {
                    format!(
                        "{:?} root={} i={i}",
                        std::mem::discriminant(&a.owner),
                        r == root
                    )
                }
                // A 2026 file lists plain curves before arcs, so a curve
                // is named by what it is, not where it stands.
                Owner::Curve(r, i) => {
                    let c = &x.geometry[r].curves[i];
                    format!(
                        "curve root={} arc={} members={}",
                        r == root,
                        c.arc.is_some(),
                        c.members
                    )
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
                    .filter(|(_, v)| *v != Value::Nil || b.container == Container::Stream)
                    .map(|(k, v)| format!("{k}={v:?}"))
                    .collect();
                // A material's dictionaries sit in its `material.xml`,
                // which has no form for the flag.
                let flag = match a.owner {
                    Owner::Material(_) if b.container == Container::Archive => 0,
                    _ => d.flag,
                };
                out.entry(owner.clone()).or_default().push(format!(
                    "{} {} [{}]",
                    d.name,
                    flag,
                    e.join(";")
                ));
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
    assert_eq!(
        b.definitions[0].thumbnail, m.definitions[0].thumbnail,
        "{what}: definition thumbnail"
    );
    let (ca, cb) = (
        m.definitions[0].thumbnail_camera.as_ref().unwrap(),
        b.definitions[0].thumbnail_camera.as_ref().unwrap(),
    );
    assert!(
        (ca.eye_m[0] - cb.eye_m[0]).abs() < 1e-9,
        "{what}: thumbnail camera"
    );
    assert!(!b.definitions[0].flag, "{what}: definition flag");
    assert_eq!(
        b.scenes[0].thumbnail, m.scenes[0].thumbnail,
        "{what}: scene thumbnail"
    );
    assert_eq!(b.selected_scene, m.selected_scene, "{what}: selected scene");
    assert_eq!(
        b.classifications, m.classifications,
        "{what}: classifications"
    );
    let p = &b.geometry[root].placed[0];
    assert_eq!(
        p.guid, "0123456789abcdef0123456789abcdef",
        "{what}: placement GUID"
    );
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
    assert!(
        !times.is_empty() && times.iter().all(|t| *t == 1_600_000_000),
        "{what}: watermark time"
    );
}

#[test]
fn every_carried_field_survives_a_2017_write() {
    let m = model();
    let doc = StreamDocument::from_model(&m, skpwright::Release::R2017).unwrap();
    assert!(doc.notes().is_empty(), "{:?}", doc.notes());
    let b = Model::parse(&doc.write()).unwrap();
    assert_eq!(b.container, Container::Stream);
    check(&m, &b, "2017");
}

#[test]
fn every_carried_field_survives_a_2026_write() {
    let m = model();
    let doc = Document::from_model(&m).unwrap();
    // The `Nil` of each of the material's two dictionaries has no form in
    // `material.xml`, and neither does the flag one of them has.
    assert_eq!(
        doc.notes(),
        [
            "2 values of material dictionaries are of types material.xml is not known to hold and are left out",
            "1 dictionaries of materials have a flag, which material.xml does not hold, and it is left out",
        ]
    );
    let b = Model::parse(&doc.write().unwrap()).unwrap();
    assert_eq!(b.container, Container::Archive);
    check(&m, &b, "2026");
}

/// Strokes and a matched photo survive a write of either container.
#[test]
fn strokes_and_a_matched_photo_survive_both_writes() {
    let mut m = Model::read(corpus("2017/two-scenes.skp")).unwrap();
    m.styles[0].strokes = Some(skpwright::Strokes {
        dropout_length: 0.01,
        fade_factor: 2.0,
        width: 16,
        halo: true,
        halo_length: 3,
        variants: 2,
        lengths: vec![32, 64],
        images: vec![png(5), png(6), png(7), png(8)],
    });
    m.scenes[0].match_photo = Some(skpwright::MatchPhoto {
        path: "/photos/site.jpg".into(),
        image: png(9),
        width: 640,
        height: 480,
        time: 1_500_000_000,
        scale: 1.0,
        points: vec![[0.1, 0.2, 0.0], [0.3, 0.4, 0.0]],
    });
    let doc = StreamDocument::from_model(&m, skpwright::Release::R2017).unwrap();
    let b = Model::parse(&doc.write()).unwrap();
    assert_eq!(b.styles[0].strokes, m.styles[0].strokes, "strokes");
    assert_eq!(
        b.scenes[0].match_photo, m.scenes[0].match_photo,
        "matched photo"
    );
    let doc = Document::from_model(&m).unwrap();
    let notes = doc.notes().join("\n");
    assert!(
        !notes.contains("strokes") && !notes.contains("matched photo"),
        "{notes}"
    );
    let b = Model::parse(&doc.write().unwrap()).unwrap();
    assert_eq!(b.styles[0].strokes, m.styles[0].strokes, "strokes, 2026");
    assert_eq!(
        b.scenes[0].match_photo, m.scenes[0].match_photo,
        "matched photo, 2026"
    );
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
    m.definitions[7].thumbnail = Some(vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1,
    ]);
    let doc = Document::from_model(&m).unwrap();
    let b = Model::parse(&doc.write().unwrap()).unwrap();
    for (i, name) in names.iter().enumerate() {
        let want = &m.definitions[i];
        assert!(
            b.definitions
                .iter()
                .any(|d| d.name == *name && d.thumbnail == want.thumbnail),
            "definition {i} {name:?} lost its preview"
        );
    }
}

/// A model naming no selected scene gets none from either writer.
#[test]
fn no_scene_is_selected_where_none_is_named() {
    let mut m = Model::read(corpus("2017/two-scenes.skp")).unwrap();
    assert_eq!(m.scenes.len(), 2);
    m.selected_scene = None;
    let b = Model::parse(
        &StreamDocument::from_model(&m, skpwright::Release::R2017)
            .unwrap()
            .write(),
    )
    .unwrap();
    assert_eq!(b.selected_scene, None, "2017");
    let b = Model::parse(&Document::from_model(&m).unwrap().write().unwrap()).unwrap();
    assert_eq!(b.selected_scene, None, "2026");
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
    let b = Model::parse(
        &StreamDocument::from_model(&m, skpwright::Release::R2017)
            .unwrap()
            .write(),
    )
    .unwrap();
    assert_eq!(
        (
            b.units.area_unit,
            b.units.volume_unit,
            b.units.area_precision,
            b.units.volume_precision
        ),
        (Some(4), Some(7), Some(3), Some(1)),
        "2017"
    );
    let b = Model::parse(&Document::from_model(&m).unwrap().write().unwrap()).unwrap();
    assert_eq!(
        (
            b.units.area_unit,
            b.units.volume_unit,
            b.units.area_precision,
            b.units.volume_precision
        ),
        (Some(4), Some(7), Some(3), Some(1)),
        "2026"
    );
}

/// A style setting whose value type has no 2017 form is written to a 2026
/// file and left out of a 2017 one with a note, unless it holds the value
/// every 2026 file gives it.
#[test]
fn a_2026_only_style_value_is_noted_in_2017() {
    let mut m = Model::read(corpus("2017/box.skp")).unwrap();
    let set = |m: &mut Model, d: f32| {
        for ro in m
            .styles
            .iter_mut()
            .map(|s| &mut s.settings)
            .chain(m.rendering.as_mut())
        {
            ro.ambient_occlusion_distance = Some(d);
        }
    };
    set(&mut m, 12.0);
    let b = Model::parse(&Document::from_model(&m).unwrap().write().unwrap()).unwrap();
    assert_eq!(
        b.rendering.as_ref().unwrap().ambient_occlusion_distance,
        Some(12.0)
    );
    let doc = StreamDocument::from_model(&m, skpwright::Release::R2017).unwrap();
    assert!(
        doc.notes().iter().any(|n| n.contains("item 8102")),
        "{:?}",
        doc.notes()
    );
    set(&mut m, 10.0);
    assert!(StreamDocument::from_model(&m, skpwright::Release::R2017)
        .unwrap()
        .notes()
        .is_empty());
}

/// The saved style and the current-settings style leave out the same item;
/// its note is listed once, and no note is listed twice.
#[test]
fn a_note_for_one_omission_is_listed_once() {
    let m = Model::read(corpus("2025/SU_File.skp")).unwrap();
    let doc = StreamDocument::from_model(&m, skpwright::Release::R2017).unwrap();
    let notes = doc.notes();
    let item = "style \"[Construction Documentation Style]\" item 8104 is left out: its value type has no 2017 form";
    assert_eq!(notes.iter().filter(|n| *n == item).count(), 1, "{notes:?}");
    let mut seen = std::collections::HashSet::new();
    assert!(notes.iter().all(|n| seen.insert(n)), "{notes:?}");
}

/// Two texts with one content, each left out for the same reason, are
/// two omissions: both are listed.
#[test]
fn two_omissions_with_one_text_are_both_listed() {
    let mut m = Model::read(corpus("2025/SU_File.skp")).unwrap();
    let text = || skpwright::Text {
        content: "same words".into(),
        anchor: skpwright::Anchor {
            kind: 2,
            entity: Some(u32::MAX - 7),
            ..Default::default()
        },
        ..Default::default()
    };
    m.texts.push(text());
    m.texts.push(text());
    let doc = StreamDocument::from_model(&m, skpwright::Release::R2017).unwrap();
    let note =
        "text \"same words\" is anchored to an entity the file does not hold and is left out";
    assert_eq!(
        doc.notes().iter().filter(|n| *n == note).count(),
        2,
        "{:?}",
        doc.notes()
    );
}

/// Every vertex keeps the inches the file stores through a write to
/// either container, and a vertex a program moves is written where it
/// now is.
#[test]
fn vertices_keep_their_stored_inches() {
    for source in ["2017/feature-pack.skp", "2026/feature-pack.skp"] {
        let mut m = Model::read(corpus(source)).unwrap();
        let root = m
            .geometry
            .iter()
            .position(|r| r.def_index.is_none())
            .unwrap();
        let moved = [0.123456789, 0.2, 0.3];
        m.geometry[root].mesh.vertices[0] = moved;
        let bits = |x: &Model| {
            let mut v: Vec<[u64; 3]> = x
                .geometry
                .iter()
                .flat_map(|r| r.mesh.vertices_in.iter().map(|p| p.map(f64::to_bits)))
                .collect();
            v.sort();
            v
        };
        for (which, bytes) in [
            (
                "2017",
                StreamDocument::from_model(&m, skpwright::Release::R2017)
                    .unwrap()
                    .write(),
            ),
            ("2026", Document::from_model(&m).unwrap().write().unwrap()),
        ] {
            let b = Model::parse(&bytes).unwrap();
            let mut want = bits(&m);
            let mut got = bits(&b);
            // The moved vertex: its old inches are gone, its new metres
            // are there exactly.
            let old = m.geometry[root].mesh.vertices_in[0].map(f64::to_bits);
            want.remove(want.iter().position(|p| *p == old).unwrap());
            let new_in = b
                .geometry
                .iter()
                .flat_map(|r| r.mesh.vertices.iter().zip(&r.mesh.vertices_in))
                .find(|(v, _)| v.map(f64::to_bits) == moved.map(f64::to_bits))
                .map(|(_, i)| i.map(f64::to_bits))
                .unwrap_or_else(|| panic!("{source} -> {which}: the moved vertex"));
            got.remove(got.iter().position(|p| *p == new_in).unwrap());
            assert_eq!(got, want, "{source} -> {which}: stored inches");
        }
    }
}

/// A definition's behavior u32 survives both writers; a 2026
/// container's flag byte survives a 2026 write, and a 2017 write, which
/// has no place for it, reads back without one.
#[test]
fn behavior_extra_and_container_flags() {
    let mut m = Model::read(corpus("2026/feature-pack.skp")).unwrap();
    let k = m
        .definitions
        .iter()
        .position(|d| d.map_index.is_some())
        .unwrap();
    m.definitions[k].behavior.extra = 0x7a;
    let map = m.definitions[k].map_index;
    let r = m.geometry.iter().position(|r| r.def_index == map).unwrap();
    m.geometry[r].container_flags = Some(5);
    let name = m.definitions[k].name.clone();
    let def = |b: &Model| {
        b.definitions
            .iter()
            .find(|d| d.name == name)
            .unwrap()
            .clone()
    };
    let run = |b: &Model| {
        let d = def(b).map_index;
        b.geometry
            .iter()
            .find(|r| r.def_index == d)
            .unwrap()
            .container_flags
    };
    let b = Model::parse(&Document::from_model(&m).unwrap().write().unwrap()).unwrap();
    assert_eq!(def(&b).behavior.extra, 0x7a, "2026");
    assert_eq!(run(&b), Some(5), "2026");
    let b = Model::parse(
        &StreamDocument::from_model(&m, skpwright::Release::R2017)
            .unwrap()
            .write(),
    )
    .unwrap();
    assert_eq!(def(&b).behavior.extra, 0x7a, "2017");
    assert_eq!(run(&b), None, "2017");
}

/// The fields decoded from the Make 2017 pairs survive a write of either
/// container, set to values no corpus file holds: the camera's 2D pan,
/// zoom and aspect ratio and its undecoded pair, the shadow settings'
/// daylight saving and north, a model-height font, a hidden leader, a
/// radial dimension, a 3D polyline; the definition point in 2017 and
/// `0x020d` in 2026, which the other container has no place for.
#[test]
fn decoded_extras_survive_both_writes() {
    let mut m = Model::read(corpus("2017/circle.skp")).unwrap();
    let cam = m.camera.as_mut().unwrap();
    cam.aspect_ratio = 1.5;
    cam.scale_2d = 0.75;
    cam.offset_2d = [0.125, -0.25];
    cam.two_point_perspective = true;
    cam.undecoded = [2.0, 500.0];
    let sh = m.shadows.as_mut().unwrap();
    sh.daylight_saving = true;
    sh.north = [0.6, 0.8, 0.0];
    sh.north_displayed = true;
    m.fonts.push(skpwright::Font {
        family: "Arial".into(),
        bold: true,
        italic: false,
        size_pt: 14,
        model_height: true,
        height_m: 0.1,
    });
    let font = m.fonts.len() - 1;
    m.texts.push(skpwright::Text {
        content: "hidden leader".into(),
        leader: skpwright::Leader::ViewBased,
        leader_hidden: true,
        font: Some(font),
        ..Default::default()
    });
    let root = m
        .geometry
        .iter()
        .position(|r| r.def_index.is_none())
        .unwrap();
    let edge = m.geometry[root].mesh.edges[3].pid;
    m.radial_dimensions.push(skpwright::RadialDimension {
        edge: Some(edge),
        diameter: true,
        leader: [1.25, -50.0],
        text_override: "D".into(),
        font: Some(font),
        aligned: true,
        arrow: 2,
        hidden: true,
        ..Default::default()
    });
    m.geometry[root].polylines.push(skpwright::Polyline {
        points_m: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.5], [1.0, 1.0, 1.0]],
        casts_shadows: false,
        ..Default::default()
    });
    m.definitions[0].point_m = [1.0, 2.0, 3.0];
    m.app_session_count = Some(3);

    let check = |b: &Model, what: &str| {
        let (x, y) = (m.camera.as_ref().unwrap(), b.camera.as_ref().unwrap());
        assert_eq!(
            (
                y.aspect_ratio,
                y.scale_2d,
                y.offset_2d,
                y.two_point_perspective,
                y.undecoded
            ),
            (
                x.aspect_ratio,
                x.scale_2d,
                x.offset_2d,
                x.two_point_perspective,
                x.undecoded
            ),
            "{what}: camera"
        );
        let (x, y) = (m.shadows.as_ref().unwrap(), b.shadows.as_ref().unwrap());
        assert_eq!(
            (y.daylight_saving, y.north, y.north_displayed),
            (x.daylight_saving, x.north, x.north_displayed),
            "{what}: shadows"
        );
        let f = b
            .fonts
            .iter()
            .find(|f| f.family == "Arial")
            .expect("the font");
        assert_eq!(f, &m.fonts[font], "{what}: font");
        let t = b
            .texts
            .iter()
            .find(|t| t.content == "hidden leader")
            .expect("the text");
        assert!(
            t.leader_hidden && t.leader == skpwright::Leader::ViewBased,
            "{what}: leader"
        );
        assert_eq!(
            b.fonts[t.font.unwrap()].family,
            "Arial",
            "{what}: text font"
        );
        assert_eq!(b.radial_dimensions.len(), 1, "{what}: radial dimensions");
        let (x, y) = (&m.radial_dimensions[0], &b.radial_dimensions[0]);
        assert_eq!(
            (
                y.edge,
                y.diameter,
                y.leader,
                &y.text_override,
                y.aligned,
                y.arrow,
                y.hidden
            ),
            (
                x.edge,
                x.diameter,
                x.leader,
                &x.text_override,
                x.aligned,
                x.arrow,
                x.hidden
            ),
            "{what}: radial dimension"
        );
        assert_eq!(
            b.fonts[y.font.unwrap()].family,
            "Arial",
            "{what}: radial font"
        );
        let root = b
            .geometry
            .iter()
            .position(|r| r.def_index.is_none())
            .unwrap();
        assert_eq!(b.geometry[root].polylines.len(), 1, "{what}: polylines");
        let p = &b.geometry[root].polylines[0];
        assert_eq!(
            p.points_m, m.geometry[root].polylines[0].points_m,
            "{what}: polyline points"
        );
        assert!(
            !p.casts_shadows && p.receives_shadows,
            "{what}: polyline shadows"
        );
    };
    let b = Model::parse(
        &StreamDocument::from_model(&m, skpwright::Release::R2017)
            .unwrap()
            .write(),
    )
    .unwrap();
    check(&b, "2017");
    assert_eq!(
        b.definitions[0].point_m,
        [1.0, 2.0, 3.0],
        "2017: definition point"
    );
    assert_eq!(b.app_session_count, None, "2017: no session count");
    let b = Model::parse(&Document::from_model(&m).unwrap().write().unwrap()).unwrap();
    check(&b, "2026");
    assert_eq!(
        b.definitions[0].point_m, [0.0; 3],
        "2026: no definition point"
    );
    assert_eq!(b.app_session_count, Some(3), "2026: session count");
}

/// A shadow study's values, a time and a direction, survive a 2017
/// write: a third-party bedroom holds them in a `ShadowInfo` dictionary
/// on each of three definitions, where a reader that did not know the
/// two types gave up on the whole file.
#[test]
fn a_shadow_studys_time_and_direction_survive_a_2017_write() {
    let mut m = Model::read(corpus("2017/feature-pack.skp")).unwrap();
    let study = Dictionary {
        name: "ShadowInfo".into(),
        entries: vec![
            ("ShadowTime".into(), Value::Time(1_024_666_200)),
            (
                "SunDirection".into(),
                Value::Direction([-0.34, -0.24, 0.908]),
            ),
            ("SunRise".into(), Value::Time(1_024_634_242)),
        ],
        flag: 0,
        children: Vec::new(),
    };
    m.dictionaries = vec![
        Attributes {
            owner: Owner::Model,
            dictionaries: vec![study.clone()],
        },
        Attributes {
            owner: Owner::Definition(0),
            dictionaries: vec![study.clone()],
        },
    ];
    let doc = StreamDocument::from_model(&m, skpwright::Release::R2017).unwrap();
    assert!(doc.notes().is_empty(), "{:?}", doc.notes());
    let b = Model::parse(&doc.write()).unwrap();
    for owner in [Owner::Model, Owner::Definition(0)] {
        let back = b
            .dictionaries
            .iter()
            .find(|a| a.owner == owner)
            .unwrap_or_else(|| panic!("{owner:?} keeps its dictionaries"));
        let found = back
            .dictionaries
            .iter()
            .find(|d| d.name == "ShadowInfo")
            .unwrap_or_else(|| panic!("{owner:?} keeps the study"));
        assert_eq!(found.entries, study.entries, "{owner:?}");
    }
}

/// A radial dimension that names no edge holds an arc in the edge's
/// place, as a `CArcCurve`'s 14 f64 after the diameter byte (§10.12,
/// read from stream files outside the corpus): the arc survives a 2017
/// write, and the file reads whole, reproduces byte for byte and walks
/// without a desync.
#[test]
fn radial_dimension_without_an_edge_carries_its_arc() {
    let mut m = Model::read(corpus("2017/dimension-radius-arc.skp")).unwrap();
    assert_eq!(m.radial_dimensions.len(), 1);
    let edge = m.radial_dimensions[0].edge.expect("the measured edge");
    let arc = m
        .geometry
        .iter()
        .find_map(|r| {
            let e = r.mesh.edges.iter().find(|e| e.pid == edge)?;
            r.curves.get(e.curve? as usize)?.arc.clone()
        })
        .expect("the measured arc");
    let d = &mut m.radial_dimensions[0];
    d.edge = None;
    d.arc = Some(arc.clone());

    let (bytes, notes) = {
        let w = m
            .to_bytes(&skpwright::WriteOptions::new().release(skpwright::Release::R2017))
            .unwrap();
        (
            w.bytes,
            w.notes.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
        )
    };
    assert!(
        !notes.iter().any(|n| n.contains("radial")),
        "notes: {notes:?}"
    );
    skpwright::verify(&bytes).unwrap();
    let b = Model::parse(&bytes).unwrap();
    assert!(
        b.diagnostics
            .iter()
            .any(|d| matches!(d, skpwright::Diagnostic::WholeFile)),
        "{:?}",
        b.diagnostics
    );
    assert!(!b.diagnostics.iter().any(|d| d.is_desync()));
    assert_eq!(b.radial_dimensions.len(), 1);
    let y = &b.radial_dimensions[0];
    assert_eq!(y.edge, None);
    let a = y.arc.as_ref().expect("the arc read back");
    let close = |p: &[f64], q: &[f64]| p.iter().zip(q).all(|(x, y)| (x - y).abs() < 1e-12);
    assert!(
        close(&a.center_m, &arc.center_m)
            && close(&a.normal, &arc.normal)
            && close(&a.x_axis_m, &arc.x_axis_m)
            && close(&a.y_axis_m, &arc.y_axis_m)
            && close(
                &[a.radius_m, a.start_rad, a.end_rad],
                &[arc.radius_m, arc.start_rad, arc.end_rad]
            ),
        "{a:?} != {arc:?}"
    );
    assert_eq!(
        (y.leader, y.diameter),
        (
            m.radial_dimensions[0].leader,
            m.radial_dimensions[0].diameter
        )
    );

    // The 2026 form of such a dimension is unobserved: the writer leaves
    // it out and says so.
    let doc = Document::from_model(&m).unwrap();
    assert!(
        doc.notes()
            .iter()
            .any(|n| n.contains("radial dimensions name no edge")),
        "{:?}",
        doc.notes()
    );
}

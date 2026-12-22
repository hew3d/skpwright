//! The edits of `tests/carried_fields.rs`: `2017/feature-pack.skp` with
//! every carried field set.

use skpwright::unstable::raw::{
    Attributes, Guide, GuidePoint, Material, RawModel as Model, SectionPlane,
};
use skpwright::{Classification, Dictionary, Owner, StyleItem, StyleValue, Value};

/// A small PNG, distinct for each `seed`.
pub fn png(seed: u8) -> Vec<u8> {
    // The bytes of a 1×1 PNG, with the seed in a text chunk-free tail: a
    // reader checks the signature and the writers keep the bytes.
    let mut v = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];
    v.extend_from_slice(&[
        0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0,
    ]);
    v.extend_from_slice(&[seed, seed, seed, seed]);
    v
}

pub fn dict(name: &str, tag: i32) -> Dictionary {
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
pub fn model() -> Model {
    let mut m = Model::read(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/2017/feature-pack.skp"),
    )
    .unwrap();
    // A second layer to be active, and a material every element wears.
    let layer = m.layers.len();
    m.layers.push(skpwright::unstable::raw::Layer {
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
        ..Default::default()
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
        ..Default::default()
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

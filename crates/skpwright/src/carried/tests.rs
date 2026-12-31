//! Carried values follow their owners through the calls of a model.

use super::*;
use crate::{
    Anchor, Attributes, Color, DefinitionKind, DimensionData, EdgeId, Entities, EntityId,
    GeoLocation, GuideData, TextData, Transform,
};

const FILES: [&str; 4] = [
    "2017/feature-pack.skp",
    "2016/annotation-order.skp",
    "2025/genuine_scenes_2025.skp",
    "2027/attr-nested.skp",
];

fn file_bytes(name: &str) -> Vec<u8> {
    let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    std::fs::read(corpus.join(name)).unwrap()
}

fn file(name: &str) -> RawModel {
    RawModel::parse(&file_bytes(name)).unwrap()
}

/// Every owner a dictionary can have but the settings and lists, a few of
/// each list of a run.
fn owners(m: &RawModel) -> Vec<Owner> {
    let mut out = vec![Owner::Model, Owner::CurrentStyle];
    let mut run = |kind: fn(usize, usize) -> Owner, r: usize, n: usize| {
        out.extend((0..n.min(4)).map(|i| kind(r, i)));
    };
    for (r, g) in m.geometry.iter().enumerate() {
        run(Owner::Face, r, g.mesh.faces.len());
        run(Owner::Edge, r, g.mesh.edges.len());
        run(Owner::Vertex, r, g.mesh.vertices.len());
        run(Owner::Curve, r, g.curves.len());
        run(Owner::Instance, r, g.placed.len());
        run(Owner::Image, r, g.images.len());
        run(Owner::SectionPlane, r, g.sections.len());
        run(Owner::GuidePoint, r, g.guide_points.len());
        run(Owner::Polyline, r, g.polylines.len());
    }
    let mut list = |kind: fn(usize) -> Owner, n: usize| out.extend((0..n).map(kind));
    list(Owner::Material, m.materials.len());
    list(Owner::Layer, m.layers.len());
    list(Owner::Definition, m.definitions.len());
    list(Owner::Scene, m.scenes.len());
    list(Owner::SceneAxes, m.scenes.len());
    list(Owner::Style, m.styles.len());
    list(Owner::HatchPattern, m.features.hatch_patterns.len());
    list(Owner::Guide, m.guides.len());
    list(Owner::Text, m.texts.len());
    list(Owner::Dimension, m.dimensions.len());
    list(Owner::RadialDimension, m.radial_dimensions.len());
    let folders = folder_identities(&m.features.layer_folders);
    list(Owner::LayerFolder, folders.len());
    out
}

/// The model of a file with a value of every map for every owner it has,
/// told apart by content. With `bare`, no entity has a persistent id and no
/// definition a guid, so that a fingerprint takes in every field.
fn filled(name: &str, bare: bool) -> Model {
    let mut m = file(name);
    let mut wrapped = Model::from_raw(m);
    for n in 0..3 {
        let folder = wrapped
            .add_layer_folder(&format!("folder {n}"), None)
            .unwrap();
        let inner = wrapped.add_layer_folder("inner", Some(folder)).unwrap();
        let layer = wrapped.add_layer(&format!("in {n}")).unwrap();
        wrapped
            .layer_mut(layer)
            .unwrap()
            .set_folder(Some(inner))
            .unwrap();
        wrapped.add_scene("more").unwrap();
        wrapped
            .add_style("more", RenderingOptions::sketchup_default())
            .unwrap();
        wrapped
            .add_material("more", Color::new(n, 2, 3, 255))
            .unwrap();
        wrapped
            .add_watermark(Watermark {
                name: "same".into(),
                ..Default::default()
            })
            .unwrap();
    }
    m = wrapped.into_raw();
    let ro = RenderingOptions::sketchup_default();
    m.camera.get_or_insert_with(Default::default);
    m.rendering.get_or_insert(ro.clone());
    for s in &mut m.scenes {
        s.camera.get_or_insert_with(Default::default);
        s.rendering.get_or_insert(ro.clone());
    }
    m.active_style = Some(1);
    for (i, s) in m.styles.iter_mut().enumerate() {
        s.guid = format!("style {i}");
    }
    if bare {
        for d in &mut m.definitions {
            d.guid.clear();
            d.thumbnail_camera.get_or_insert_with(Default::default);
        }
        for g in &mut m.geometry {
            g.mesh.faces.iter_mut().for_each(|x| x.pid = 0);
            g.mesh.edges.iter_mut().for_each(|x| x.pid = 0);
            g.mesh.vertex_pids.iter_mut().for_each(|x| *x = 0);
            g.curves.iter_mut().for_each(|x| x.pid = 0);
            g.images.iter_mut().for_each(|x| x.pid = 0);
            g.placed.iter_mut().for_each(|x| x.pid = 0);
            g.sections.iter_mut().for_each(|x| x.pid = 0);
            g.guide_points.iter_mut().for_each(|x| x.pid = 0);
            g.polylines.iter_mut().for_each(|x| x.pid = 0);
        }
        m.instances.iter_mut().for_each(|x| x.pid = 0);
        // Nothing is named by an id any more.
        for g in &mut m.geometry {
            g.active_section = None;
            g.relationships.clear();
        }
        for s in &mut m.scenes {
            s.hidden_entities.clear();
            s.active_section_planes.clear();
        }
        let anchors = m.texts.iter_mut().map(|t| &mut t.anchor);
        for a in anchors.chain(
            m.dimensions
                .iter_mut()
                .flat_map(|d| [&mut d.start, &mut d.end]),
        ) {
            *a = Default::default();
        }
        m.radial_dimensions.iter_mut().for_each(|x| x.edge = None);
        m.guides.iter_mut().for_each(|x| x.pid = 0);
        m.texts.iter_mut().for_each(|x| x.pid = 0);
        m.dimensions.iter_mut().for_each(|x| x.pid = 0);
        m.radial_dimensions.iter_mut().for_each(|x| x.pid = 0);
    }
    m.dictionaries.clear();
    let mut blocks = Vec::new();
    for (n, owner) in owners(&m).into_iter().enumerate() {
        let names = [format!("a{n}"), format!("b{n}")];
        blocks.extend((0..2).map(|k| (owner, k, names[k].clone().into_bytes(), false)));
        m.dictionaries.push(Attributes {
            owner,
            dictionaries: names.map(|x| Dictionary::new(&x)).into(),
        });
    }

    let mut c = Carried::default();
    let mut planes = Planes::default();
    let mut keys = FaceKeys::default();
    for run in &m.geometry {
        for key in keys.run(&run.mesh) {
            planes.read(key, [1.0; 4]);
        }
    }
    c.read_planes(planes);
    c.read_camera(Site::View, "", m.camera.as_ref().unwrap(), 200);
    c.read_paint_flag(Site::View, "", m.rendering.as_ref().unwrap(), 200);
    let view = m.rendering.as_ref().unwrap();
    let read = RenderingOptions {
        background: [1, 2, 3, 4],
        ..view.clone()
    };
    c.read_display_records(
        view,
        &read,
        vec![(0x7357, vec![1, 2, 3, 4]), (0x7358, vec![0])],
    );
    for (i, s) in m.scenes.iter().enumerate() {
        let (site, n) = (Site::Scene(i), i as u8 + 1);
        c.read_camera(site, &s.name, s.camera.as_ref().unwrap(), n);
        c.read_paint_flag(site, &s.name, s.rendering.as_ref().unwrap(), n);
    }
    for (i, d) in m.definitions.iter().enumerate() {
        if let Some(camera) = &d.thumbnail_camera {
            c.read_camera(Site::Definition(i), &d.name, camera, i as u8 + 1);
        }
    }
    for (i, mat) in m.materials.iter().enumerate() {
        let d = material_dictionaries(&m, i).0;
        let block = MaterialBlock {
            text: Some(format!("block {i}")),
            unread: i,
            held: 2,
        };
        c.read_material_block(i, mat, &d, block);
        c.read_material_preview(i, mat, &d, &m.features, vec![i as u8]);
        let source = MaterialSource {
            stored: Some(Transparency {
                value: i as f64,
                flag: 1,
            }),
            image: None,
            stream_places: None,
        };
        c.read_material_source(i, mat, source);
    }
    for (i, l) in m.layers.iter().enumerate() {
        c.read_layer_preview(i, l, vec![i as u8]);
        let stored = LayerColour {
            opacity: i as f64,
            flag: 1,
            promo: Some(2),
        };
        c.read_layer_colour(i, l, stored);
    }
    for (i, s) in m.styles.iter().enumerate() {
        c.read_active_style(i, &s.guid, s.settings.clone());
        c.read_style_text(i, s, format!("text {i}"));
        c.read_old_colours(Some(i), &s.guid, [i as u32].into());
    }
    c.read_old_colours(None, &m.styles[1].guid, [99].into());
    c.read_current_text(&m.styles, m.active_style, &m.features, "current".into());
    for (i, w) in m.watermarks.iter().enumerate() {
        let image = WatermarkImage {
            file_name: None,
            id: Some(i as u32),
        };
        c.read_watermark_image(None, None, i, w, image);
    }
    c.option_sets = Some(Kept {
        print: options_print(&m.attributes, &m.units, &m.animation),
        value: Vec::new(),
    });
    c.documented = m.styles.iter().map(|s| s.name.clone()).collect();
    c.read_dictionaries(&m, blocks);
    m.carried = c;
    Model::from_raw(m)
}

/// The values that match, by map and the name of their owner. A nested
/// block goes by the name of its dictionary, which no two share.
fn matched(m: &RawModel) -> BTreeMap<(&'static str, String), String> {
    let c = m.carried.matching(m);
    let mut out = BTreeMap::new();
    let mut put = |map: &'static str, owner: String, value: String| {
        assert_eq!(
            out.insert((map, owner.clone()), value),
            None,
            "{map} {owner}"
        );
    };
    let site = |s: &Site| match s {
        Site::View => "view".to_string(),
        Site::Scene(i) => format!("scene {}", m.scenes[*i].name),
        Site::Definition(i) => format!("definition {i} {}", m.definitions[*i].name),
    };
    let material = |i: &usize| crate::edit::material_name(&m.materials[*i]).to_string();
    let style = |i: &usize| m.styles[*i].name.clone();
    let document = |d: &Document| d.as_ref().map_or("current".into(), style);
    for (s, k) in &c.cameras {
        // By name alone: a position changes.
        let owner = match s {
            Site::Definition(i) => format!("definition {}", m.definitions[*i].name),
            s => site(s),
        };
        put("cameras", owner, k.value.to_string());
    }
    (c.paint_flags.iter()).for_each(|(s, k)| put("paint_flags", site(s), k.value.to_string()));
    for (i, k) in &c.material_blocks {
        if let Some(text) = &k.value.text {
            put("material_blocks", material(i), text.clone());
        }
    }
    for (i, k) in &c.material_previews {
        put("material_previews", material(i), format!("{:?}", k.value));
    }
    for (i, k) in &c.material_sources {
        put("material_sources", material(i), format!("{:?}", k.value));
    }
    for (i, k) in &c.layer_previews {
        let name = m.layers[*i].name.clone();
        put("layer_previews", name, format!("{:?}", k.value));
    }
    for (i, k) in &c.layer_colours {
        let name = m.layers[*i].name.clone();
        put("layer_colours", name, format!("{:?}", k.value));
    }
    for (i, k) in &c.active_style {
        put("active_style", style(i), format!("{:?}", k.value));
    }
    (c.style_texts.iter()).for_each(|(i, k)| put("style_texts", style(i), k.value.clone()));
    for (d, k) in &c.old_colours {
        put("old_colours", document(d), format!("{:?}", k.value));
    }
    for ((d, i), k) in &c.watermark_images {
        assert!(*i < m.watermarks.len());
        put(
            "watermarks",
            format!("{} {:?}", document(d), k.value.id),
            String::new(),
        );
    }
    if let Some(k) = &c.current_text {
        put("current_text", String::new(), k.value.clone());
    }
    if c.option_sets.is_some() {
        put("option_sets", String::new(), String::new());
    }
    if c.stream_option_sets.is_some() {
        put("stream_option_sets", String::new(), String::new());
    }
    if let Some(k) = &c.display_records {
        put("display_records", String::new(), format!("{:?}", k.value));
    }
    if let Some(k) = &c.own_row_display {
        put("own_row_display", String::new(), format!("{:?}", k.value));
    }
    let held = by_owner(m);
    for ((owner, i), k) in &c.nested {
        assert!(!k.value.loose);
        let name = held[owner][*i].name.clone();
        let value = String::from_utf8_lossy(&k.value.payload).into_owned();
        put("nested", name, value);
    }
    out
}

/// Make a change; the entries that no longer match are given back, and all
/// the others match with the value they had.
#[track_caller]
fn lost(m: &mut Model, change: impl FnOnce(&mut Model)) -> Vec<(&'static str, String)> {
    let before = matched(&m.raw);
    change(m);
    assert_eq!(m.raw.check_coherent(), Ok(()));
    let after = matched(&m.raw);
    for (key, value) in &after {
        assert_eq!(before.get(key), Some(value), "{key:?}");
    }
    let gone = before.into_keys().filter(|k| !after.contains_key(k));
    gone.collect()
}

#[track_caller]
fn keeps(m: &mut Model, change: impl FnOnce(&mut Model)) {
    assert_eq!(lost(m, change), []);
}

/// Every fixture: coherent, with every value matching to begin with.
fn each(f: impl Fn(&str, Model)) {
    for name in FILES {
        for bare in [false, true] {
            let m = filled(name, bare);
            assert_eq!(m.raw.check_coherent(), Ok(()), "{name}");
            let nested = m.raw.carried.nested.len();
            let held = matched(&m.raw);
            assert_eq!(held.keys().filter(|k| k.0 == "nested").count(), nested);
            f(name, m);
        }
    }
}

fn containers(m: &Model) -> Vec<Entities> {
    let all = m
        .definitions()
        .filter(|&d| m.definition(d).unwrap().kind() != DefinitionKind::Image);
    let all = all.map(Entities::Definition);
    let all = std::iter::once(Entities::Root).chain(all);
    // The few that hold most kinds of entity.
    let mut all: Vec<_> = all.collect();
    all.sort_by_key(|&w| {
        let held = [
            m.faces(w).next().is_some(),
            m.curves(w).next().is_some(),
            m.instances(w).next().is_some(),
            m.texts(w).next().is_some() || m.guides(w).next().is_some(),
        ];
        std::cmp::Reverse((w == Entities::Root, held.iter().filter(|&&h| h).count()))
    });
    all.truncate(3);
    all
}

#[test]
fn an_addition_leaves_every_value() {
    each(|_, mut m| {
        for within in containers(&m) {
            keeps(&mut m, |m| {
                m.add_material("new", Color::new(1, 2, 3, 255)).unwrap();
                m.add_layer("new").unwrap();
                m.add_scene("new").unwrap();
                m.add_style("new", RenderingOptions::default()).unwrap();
                m.add_watermark(Watermark::default()).unwrap();
                let first = m.layer_folders().next();
                m.add_layer_folder("new", first).unwrap();
                m.add_layer_folder("new", None).unwrap();
            });
            keeps(&mut m, |m| {
                let d = m.add_definition("new", DefinitionKind::Component).unwrap();
                m.add_instance(within, d, Transform::IDENTITY).unwrap();
                m.add_group(within, "group", Transform::IDENTITY).unwrap();
                m.add_image(within, b"BM new".to_vec(), [1.0, 1.0], Transform::IDENTITY)
                    .unwrap();
                m.add_guide(within, [0.0; 3], [1.0, 0.0, 0.0], GuideData::default())
                    .unwrap();
                m.add_guide_point(within, [0.0; 3]).unwrap();
                m.add_section_plane(within, [0.0, 0.0, 1.0, 5.0]).unwrap();
                m.add_polyline(within, &[[0.0; 3], [1.0; 3]]).unwrap();
            });
            keeps(&mut m, |m| {
                let at = |x: f64, y: f64| [x + 0.123, y + 0.456, 789.0];
                m.add_face(within, &[at(0.0, 0.0), at(9.0, 0.0), at(9.0, 9.0)], &[])
                    .unwrap();
                m.add_edge(within, at(50.0, 0.0), at(60.0, 0.0)).unwrap();
            });
        }
    });
}

#[test]
fn a_curve_moves_the_blocks_of_its_edges_with_them() {
    each(|_, mut m| {
        let at = |x: f64| [x, 0.5, 777.0];
        // The second edge comes first in the chain, and the first runs
        // against it.
        let edges: Vec<EdgeId> = [(2.0, 1.0), (0.0, 1.0), (2.0, 3.0), (3.0, 4.0)]
            .map(|(a, b)| m.add_edge(Entities::Root, at(a), at(b)).unwrap())
            .into();
        let mut raw = m.into_raw();
        let root = raw.geometry.iter().position(|r| r.def_index.is_none());
        let (r, n) = (root.unwrap(), raw.geometry[root.unwrap()].mesh.edges.len());
        for e in &mut raw.geometry[r].mesh.edges[n - 4..] {
            e.pid = 0;
        }
        let new: Vec<Owner> = (n - 4..n).map(|i| Owner::Edge(r, i)).collect();
        for (k, &owner) in new.iter().enumerate() {
            raw.dictionaries.push(Attributes {
                owner,
                dictionaries: vec![Dictionary::new(format!("edge {k}"))],
            });
        }
        let mut carried = std::mem::take(&mut raw.carried);
        carried.read_dictionaries(
            &raw,
            (new.iter().enumerate())
                .map(|(k, &o)| (o, 0, vec![k as u8], false))
                .collect(),
        );
        raw.carried = carried;
        let mut m = Model::from_raw(raw);
        keeps(&mut m, |m| {
            m.add_curve(Entities::Root, &edges, None).unwrap();
        });
        let first = m.raw.dictionaries.iter().find(|a| a.owner == new[0]);
        assert_eq!(first.unwrap().dictionaries[0].name, "edge 1");
    });
}

#[test]
fn an_id_given_to_an_owner_leaves_its_values() {
    each(|name, m| {
        let mut all = m.clone();
        keeps(&mut all, |m| {
            m.make_persistent_ids_unique();
        });
        // Every plane is still found.
        let found = |m: &Model| -> usize {
            let planes = &m.raw.carried.planes;
            let keys = FaceKeys::of(&m.raw);
            let faces = keys.iter().flatten();
            faces.filter(|&&key| planes.get(key).is_some()).count()
        };
        let faces: usize = m.raw.geometry.iter().map(|r| r.mesh.faces.len()).sum();
        assert_eq!((found(&m), found(&all)), (faces, faces), "{name}");
        let mut m = m;
        for within in containers(&m) {
            let vertices: Vec<_> = m.vertices(within).take(2).collect();
            let [a, b] = vertices[..] else { continue };
            let anchor = |v: crate::VertexId| Anchor::Vertex {
                entity: v.into(),
                path: Vec::new(),
            };
            let faces: Vec<EntityId> = m.faces(within).take(2).map(Into::into).collect();
            keeps(&mut m, |m| {
                m.add_text(within, "t", anchor(a), TextData::default())
                    .unwrap();
                m.add_dimension(within, anchor(a), anchor(b), DimensionData::default())
                    .unwrap();
                let scene = m.scenes().next().unwrap();
                m.scene_mut(scene)
                    .unwrap()
                    .set_hidden_entities(Some(&faces))
                    .unwrap();
            });
        }
    });
}

/// The names of the dictionaries an owner has, which its blocks go by.
fn blocks(m: &Model, owner: Owner) -> Vec<(&'static str, String)> {
    let held = by_owner(&m.raw);
    let held = held.get(&owner).cloned().unwrap_or_default();
    held.iter().map(|d| ("nested", d.name.clone())).collect()
}

#[test]
fn a_removal_drops_the_values_of_what_goes_alone() {
    each(|_, m| {
        for (i, id) in m.materials().enumerate() {
            let name = m.material(id).unwrap().name().to_string();
            let mut want = vec![
                ("material_blocks", name.clone()),
                ("material_previews", name.clone()),
                ("material_sources", name),
            ];
            want.extend(blocks(&m, Owner::Material(i)));
            let mut m = m.clone();
            assert_eq!(lost(&mut m, |m| m.remove_material(id).unwrap()), want);
        }
        for (i, id) in m.layers().enumerate().skip(1) {
            let name = m.layer(id).unwrap().name().to_string();
            let mut want = vec![("layer_colours", name.clone()), ("layer_previews", name)];
            want.extend(blocks(&m, Owner::Layer(i)));
            let mut m = m.clone();
            assert_eq!(lost(&mut m, |m| m.remove_layer(id).unwrap()), want);
        }
        for (i, id) in m.scenes().enumerate() {
            let name = format!("scene {}", m.scene(id).unwrap().name());
            let mut want = vec![("cameras", name.clone()), ("paint_flags", name)];
            want.extend(blocks(&m, Owner::Scene(i)));
            want.extend(blocks(&m, Owner::SceneAxes(i)));
            want.sort();
            let mut m = m.clone();
            assert_eq!(lost(&mut m, |m| m.remove_scene(id).unwrap()), want);
        }
        for (i, id) in m.styles().enumerate() {
            let name = m.style(id).unwrap().name().to_string();
            let mut want = vec![
                ("active_style", name.clone()),
                ("old_colours", name.clone()),
                ("style_texts", name.clone()),
            ];
            if i == 1 {
                // The active one, to which the current settings belong.
                want.extend([
                    ("current_text", String::new()),
                    ("old_colours", "current".into()),
                ]);
            }
            want.extend(blocks(&m, Owner::Style(i)));
            want.sort();
            let mut m = m.clone();
            assert_eq!(lost(&mut m, |m| m.remove_style(id).unwrap()), want);
            assert!(!m.raw.carried.has_document(&name));
        }
        for (i, id) in m.layer_folders().enumerate() {
            let want = blocks(&m, Owner::LayerFolder(i));
            let mut m = m.clone();
            assert_eq!(lost(&mut m, |m| m.remove_layer_folder(id).unwrap()), want);
        }
        for (i, id) in m.watermarks().enumerate() {
            let want = [("watermarks", format!("current {:?}", Some(i)))];
            let mut m = m.clone();
            assert_eq!(lost(&mut m, |m| m.remove_watermark(id).unwrap()), want);
        }
    });
}

/// Of what no longer matches, that whose dictionary is still there.
fn left(m: &Model, lost: Vec<(&'static str, String)>) -> Vec<(&'static str, String)> {
    let all = m.raw.dictionaries.iter().flat_map(|a| &a.dictionaries);
    let names: BTreeSet<&str> = all.map(|d| d.name.as_str()).collect();
    let mut lost = lost;
    lost.retain(|(map, name)| *map != "nested" || names.contains(name.as_str()));
    lost
}

#[test]
fn a_removal_of_entities_leaves_the_others_their_blocks() {
    each(|_, m| {
        for within in containers(&m) {
            macro_rules! remove {
                ($($list:ident $remove:ident),+) => {$(
                    for id in m.$list(within).take(3) {
                        let mut m = m.clone();
                        let gone = lost(&mut m, |m| m.$remove(id).unwrap());
                        assert_eq!(left(&m, gone), [], stringify!($remove));
                    }
                )+};
            }
            remove!(
                faces remove_face, edges remove_edge, curves remove_curve,
                instances remove_instance, images remove_image,
                section_planes remove_section_plane, guide_points remove_guide_point,
                polylines remove_polyline, guides remove_guide, texts remove_text,
                dimensions remove_dimension, radial_dimensions remove_radial_dimension
            );
            let mut m = m.clone();
            let gone = lost(&mut m, |m| m.clear(within).unwrap());
            assert_eq!(left(&m, gone), []);
        }
        for id in m.definitions().take(5) {
            let name = format!("definition {}", m.definition(id).unwrap().name());
            let mut m = m.clone();
            let mut gone = lost(&mut m, |m| m.remove_definition(id).unwrap());
            gone.retain(|g| *g != ("cameras", name.clone()));
            assert_eq!(left(&m, gone), []);
        }
    });
}

#[test]
fn a_moved_placement_gives_up_its_blocks_alone() {
    let (mut moved, mut images) = (0, 0);
    for name in FILES {
        for bare in [false, true] {
            let m = filled(name, bare);
            let ids: Vec<_> = m.instances(Entities::Root).take(2).collect();
            for (i, id) in ids.into_iter().enumerate() {
                let mut m = m.clone();
                let d = m.add_definition("to", DefinitionKind::Component).unwrap();
                let root = m.raw.geometry.iter().position(|r| r.def_index.is_none());
                let own = blocks(&m, Owner::Instance(root.unwrap(), i));
                let to = Entities::Definition(d);
                let gone = lost(&mut m, |m| m.move_instance(id, to).unwrap());
                assert_eq!(gone, own);
                moved += 1;
            }
            let ids: Vec<_> = m.images(Entities::Root).take(2).collect();
            for (i, id) in ids.into_iter().enumerate() {
                let mut m = m.clone();
                let d = m.add_definition("to", DefinitionKind::Component).unwrap();
                let root = m.raw.geometry.iter().position(|r| r.def_index.is_none());
                let own = blocks(&m, Owner::Image(root.unwrap(), i));
                let to = Entities::Definition(d);
                let gone = lost(&mut m, |m| m.move_image(id, to).unwrap());
                assert_eq!(gone, own);
                images += 1;
            }
        }
    }
    assert!(moved > 0 && images > 0);
}

#[test]
fn a_change_to_a_folder_leaves_those_around_it() {
    each(|_, mut m| {
        let folders: Vec<_> = m.layer_folders().collect();
        let position = m.tables.folders.position(folders[1].0).unwrap();
        assert_eq!(m.layer_folder(folders[1]).unwrap().name(), "inner");
        let own = blocks(&m, Owner::LayerFolder(position));
        let gone = lost(&mut m, |m| {
            m.layer_folder_mut(folders[1])
                .unwrap()
                .set_hidden(true)
                .unwrap();
        });
        assert_eq!(gone, own);
        keeps(&mut m, |m| {
            let layer = m.layers().nth(1).unwrap();
            m.layer_mut(layer)
                .unwrap()
                .set_folder(Some(folders[0]))
                .unwrap();
            m.layer_mut(layer).unwrap().set_folder(None).unwrap();
        });
    });
}

#[test]
fn a_changed_owner_gives_its_values_up_and_a_no_op_does_not() {
    each(|_, mut m| {
        let material = m.materials().next().unwrap();
        let name = m.material(material).unwrap().name().to_string();
        keeps(&mut m, |m| {
            m.material_mut(material).unwrap().set_name(&name).unwrap();
            m.set_units(m.units().clone()).unwrap();
        });
        let gone = lost(&mut m, |m| {
            let mut material = m.material_mut(material).unwrap();
            material.set_opacity(0.123).unwrap();
        });
        assert_eq!(gone, [("material_previews", name)]);
        let gone = lost(&mut m, |m| {
            let mut units = m.units().clone();
            units.length_snap_length += 1.0;
            m.set_units(units).unwrap();
        });
        assert_eq!(gone, [("option_sets", String::new())]);
        // One that did not match before stays as it was: undone, it does.
        let first = m.layers().nth(1).unwrap();
        let second = m.layers().nth(2).unwrap();
        let old = m.layer(second).unwrap().name().to_string();
        let gone = lost(&mut m, |m| {
            m.layer_mut(second).unwrap().set_name("other").unwrap();
        });
        assert!(gone.contains(&("layer_previews", old.clone())));
        assert!(gone.contains(&("layer_colours", old.clone())));
        lost(&mut m, |m| m.remove_layer(first).unwrap());
        m.layer_mut(second).unwrap().set_name(&old).unwrap();
        assert!(matched(&m.raw).contains_key(&("layer_previews", old.clone())));
        assert!(matched(&m.raw).contains_key(&("layer_colours", old)));
    });
}

/// The view's records the current-settings document overrode are kept
/// while the view's settings are as read, with its paint-tool flag.
#[test]
fn the_display_records_follow_the_views_settings() {
    each(|_, mut m| {
        let view = m.rendering().unwrap().clone();
        keeps(&mut m, |m| m.set_rendering(Some(view.clone())).unwrap());
        let gone = lost(&mut m, |m| {
            let mut ro = view.clone();
            ro.component_axes = !ro.component_axes;
            m.set_rendering(Some(ro)).unwrap();
        });
        let want = [
            ("display_records", String::new()),
            ("paint_flags", "view".into()),
        ];
        assert_eq!(gone, want);
    });
}

#[test]
fn names_that_values_are_held_by_follow_a_rename() {
    let mut m = filled(FILES[0], false);
    let id = m.materials().next().unwrap();
    let old = m.material(id).unwrap().name().to_string();
    let path = |s: &str| format!("materials/{s}/a.png");
    let owners = [(path(&old), old.clone()), (path("other"), "other".into())];
    m.raw.carried.read_slot_owners(owners.into());
    m.material_mut(id).unwrap().set_name("fresh").unwrap();
    assert_eq!(m.raw.carried.slot_owner(&path(&old)), Some("fresh"));
    assert_eq!(m.raw.carried.slot_owner(&path("other")), Some("other"));

    let id = m.styles().next().unwrap();
    let old = m.style(id).unwrap().name().to_string();
    m.style_mut(id).unwrap().set_name("fresh").unwrap();
    assert!(m.raw.carried.has_document("fresh"));
    assert!(!m.raw.carried.has_document(&old));
}

#[test]
fn dictionaries_set_or_taken_leave_the_blocks_of_the_others() {
    let mut m = filled(FILES[0], false);
    let own = blocks(&m, Owner::Model);
    // Fewer dictionaries: the block past them is gone.
    let first = Dictionary::new(own[0].1.clone());
    let gone = lost(&mut m, |m| {
        m.set_attributes(crate::OwnerId::Model, vec![first])
            .unwrap();
    });
    assert_eq!(gone, own[1..]);

    // A geo location before the others: taking it away moves them.
    let mut raw = filled(FILES[0], false).into_raw();
    let held = raw
        .dictionaries
        .iter_mut()
        .find(|a| a.owner == Owner::Model);
    held.unwrap()
        .dictionaries
        .insert(0, Dictionary::new("GeoReference"));
    raw.carried
        .move_nested(|o| (o != Owner::Model).then_some(o));
    let mut carried = std::mem::take(&mut raw.carried);
    let blocks = (0..3).map(|i| (Owner::Model, i, vec![i as u8], false));
    carried.read_dictionaries(&raw, blocks.collect());
    raw.carried = carried;
    let mut m = Model::from_raw(raw);
    m.set_geo_location(Some(GeoLocation::default())).unwrap();
    let gone = lost(&mut m, |m| m.set_geo_location(None).unwrap());
    assert_eq!(gone, [("nested", "GeoReference".into())]);
    assert_eq!(m.raw.carried.nested[&(Owner::Model, 0)].value.payload, [1]);
}

#[test]
fn the_first_dictionary_of_a_model_leaves_the_option_sets() {
    let mut m = filled(FILES[0], false);
    m.raw.dictionaries.clear();
    m.raw.carried.nested.clear();
    let location = GeoLocation {
        latitude: 1.0,
        uses_georeferencing: true,
        ..Default::default()
    };
    m.set_geo_location(Some(location)).unwrap();
    m.edit_carried(|c, m| c.keep_option_sets(m));
    let attributes = m.raw.attributes.len();
    let face = m.faces(Entities::Root).next().unwrap();
    m.set_attributes(face.into(), vec![Dictionary::new("d")])
        .unwrap();
    assert_ne!(m.raw.attributes.len(), attributes);
    assert!(m.raw.carried.has_option_sets(&m.raw));
}

/// `ALL` names every undecoded field once, in order.
#[test]
fn every_undecoded_field_is_listed_once() {
    let mut sorted = OpaqueField::ALL.to_vec();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted, OpaqueField::ALL);
    for &field in OpaqueField::ALL {
        // A new variant is listed above and given an owner here.
        let _ = match field {
            OpaqueField::DefinitionLayer
            | OpaqueField::DefinitionMiddle
            | OpaqueField::EdgeWithoutVertices
            | OpaqueField::GuideTail
            | OpaqueField::LoopConvex
            | OpaqueField::LoopUses
            | OpaqueField::SpaceDefinitions
            | OpaqueField::SpaceMaterial
            | OpaqueField::StyleItems
            | OpaqueField::UnlistedEdges => field.owner(),
        };
    }
}

/// A definition's undecoded fields are set aside once it is renamed, and
/// follow it when one before it is removed.
#[test]
fn undecoded_fields_follow_their_definition() {
    let m = file("2017/house.skp");
    let at = m
        .definitions
        .iter()
        .position(|d| d.name == "Group#4")
        .unwrap();
    let field = OpaqueField::DefinitionLayer;
    assert!(m.carried.matching(&m).opaque(field, at).is_some());

    let mut renamed = m.clone();
    renamed.definitions[at].name = "renamed".into();
    let held = renamed.carried.matching(&renamed);
    assert!(held.opaque(field, at).is_none());
    assert!(held.opaque_dropped(field, at).is_some());
    // The writer's own bytes are every counted field of this file.
    assert_eq!(m.carried.opaque_count(), 0);
}

/// The loop bytes of a face follow its new fingerprint.
#[test]
fn loop_values_follow_their_face() {
    let field = OpaqueField::LoopConvex;
    let value = OpaqueValue::Bytes(Box::new([0u8]));
    let mut c = Carried::default();
    c.read_opaque_entity(field, 1, 1, value.clone());
    c.follow_plane(1, 2, 2, || false);
    assert_eq!(c.opaque_entity(field, 2, 1), Some(&value));
    assert!(c.opaque_entity(field, 1, 1).is_none());
}

/// An edge without vertices holds its slots and its id: a new layer does not
/// take the slot of a removed one it was on, nor a new entity its id.
#[test]
fn an_edge_without_vertices_holds_its_slots_and_its_id() {
    let mut m = Model::parse(&file_bytes("2017/blank-template-box.skp")).unwrap();
    let layer = m.add_layer("Gone").unwrap();
    let slot = m.layer_slot(layer).unwrap();
    let edge = EndlessEdge {
        pid: m.raw.max_pid() + 40,
        flags: 0x06,
        layer: slot,
        material: 0,
    };
    let print = crate::archive_build::container_prints(&m.raw)[0];
    let field = OpaqueField::EdgeWithoutVertices;
    (m.raw.carried).read_opaque_entity(field, print, 0, OpaqueValue::Edge(edge));
    m.forget_pids();
    assert_eq!(m.raw.max_pid(), edge.pid);
    assert_eq!(m.next_pid().unwrap(), edge.pid + 1);
    m.remove_layer(layer).unwrap();
    let held = *m.raw.carried.endless_edges().next().unwrap();
    assert_eq!(held, EndlessEdge { layer: 0, ..edge });
}

/// Arcs without an id are told apart by their circles: center, radius and
/// normal (rulings R16.3).
#[test]
fn concentric_circles_without_ids_are_told_apart() {
    let mut m = file("2013/annotation-order.skp");
    let full = (m.geometry.iter())
        .flat_map(|run| &run.curves)
        .filter_map(|c| c.arc.clone())
        .find(|a| a.end_rad == a.start_rad + std::f64::consts::TAU)
        .expect("a full circle");
    let mut wider = full.clone();
    wider.radius_m *= 2.0;
    let mut turned = full.clone();
    turned.normal = [full.normal[1], full.normal[2], full.normal[0]];
    let mut arcs = Arcs::default();
    arcs.read_equal_angles(0, &full);
    assert_eq!(arcs.end(0, &full), full.start_rad);
    assert_eq!(arcs.end(0, &wider), wider.end_rad, "another radius");
    assert_eq!(arcs.end(0, &turned), turned.end_rad, "another normal");

    // With the circle that was stored so gone, the loss is counted though
    // a concentric one stays.
    for run in &mut m.geometry {
        run.curves.clear();
    }
    m.geometry[0].curves.push(crate::Curve {
        pid: 0,
        members: 0,
        arc: Some(wider),
    });
    assert_eq!(arcs.circles_lost(&m), 1);
}

/// Of faces of one print, the one that gets an id of its own and those after
/// it keep their values.
#[test]
fn a_face_of_a_shared_print_leaves_with_its_values() {
    let mut keys = FaceKeys::default();
    let held: Vec<u64> = (0..3).map(|_| keys.next(1)).collect();
    let field = OpaqueField::LoopConvex;
    let value = |n: usize| OpaqueValue::Bytes([n as u8].into());
    let mut c = Carried::default();
    let (mut planes, mut as_read) = (Planes::default(), AsRead::default());
    for (n, &key) in held.iter().enumerate() {
        planes.read(key, [n as f64; 4]);
        if n != 1 {
            as_read.read_face_bits(key, 0x40 + n as u8);
        }
        c.read_opaque_entity(field, key, 1, value(n));
    }
    c.read_planes(planes);
    c.read_as_read(as_read);
    c.follow_shared(1, (1, 3), 9, 2);
    for (key, n) in [(held[0], 0), (9, 1), (held[1], 2)] {
        assert_eq!(c.planes.get(key), Some([n as f64; 4]));
        let bits = if n == 1 { 0 } else { 0x40 + n as u8 };
        assert_eq!(c.as_read.face_bits(key), bits);
        assert_eq!(c.opaque_entity(field, key, 1), Some(&value(n)));
    }
    assert!(c.planes.get(held[2]).is_none());
    assert!(c.opaque_entity(field, held[2], 1).is_none());
}

/// `2017/nested-3-deep.skp`, whose definition at `lister` of the file's list
/// lists the one at `listed` in its own space.
fn with_own_list(lister: usize, listed: usize) -> Vec<u8> {
    use crate::stream_file::{Body, File17, Ptr};
    let mut f = File17::read(&file_bytes("2017/nested-3-deep.skp")).unwrap();
    let list = &mut f.space.definitions;
    let id = list[listed].id().unwrap();
    let mut table = crate::stream_file::flatten(&mut f);
    let at = f.space.definitions[lister].id().unwrap();
    let Some(Body::Def(d)) = table.get_mut(&at) else {
        panic!("a definition");
    };
    d.space.definitions.push(Ptr::Ref(id));
    crate::stream_file::write_flat_slots(&f, table).unwrap().0
}

/// For each definition by name, the names its own space lists.
fn own_lists(bytes: &[u8]) -> Vec<(String, Vec<String>)> {
    use crate::stream_file::{Body, File17};
    let (_, c) = File17::collect(bytes).unwrap();
    let def = |id: &u32| match c.records.get(id) {
        Some(Body::Def(d)) => Some(d),
        _ => None,
    };
    let mut out: Vec<_> = (c.records.keys())
        .filter_map(def)
        .map(|d| {
            let ids = d.space.definitions.iter().filter_map(|p| p.id());
            let names = ids.filter_map(|id| Some(def(&id)?.name.text())).collect();
            (d.name.text(), names)
        })
        .collect();
    out.sort();
    out
}

fn undecoded_replaced(notes: &[Note]) -> usize {
    let kind = crate::NoteKind::CarriedValueReplaced(CarriedFamily::UndecodedField);
    let mut of_kind = notes.iter().filter(|n| n.kind() == kind);
    of_kind.next().map_or(0, |n| n.count().unwrap_or(0))
}

#[test]
fn a_definitions_own_definition_list_follows_its_definitions() {
    let options = crate::WriteOptions::new()
        .release(crate::Release::R2017)
        .unchecked();
    let last = (file("2017/nested-3-deep.skp").definitions.len()) - 1;
    let bytes = with_own_list(last, 0);
    let read = own_lists(&bytes);
    assert_eq!(read.iter().filter(|x| !x.1.is_empty()).count(), 1);
    let mut m = Model::parse(&bytes).unwrap();
    let written = m.to_bytes(&options).unwrap();
    assert_eq!(own_lists(&written.bytes), read);
    assert_eq!(undecoded_replaced(&written.notes), 0);

    // The one listed renamed is still listed; the lister renamed is not as
    // read.
    let ids: Vec<_> = m.definitions().collect();
    let named = |m: &Model, name: &str| {
        let mut ids = ids.iter().copied();
        ids.find(|&id| m.definition(id).unwrap().name() == name)
            .unwrap()
    };
    let (lister, listed) = read.iter().find(|x| !x.1.is_empty()).unwrap().clone();
    let (lister, listed) = (named(&m, &lister), named(&m, &listed[0]));
    m.definition_mut(listed).unwrap().set_name("fresh").unwrap();
    let written = m.to_bytes(&options).unwrap();
    let lists = own_lists(&written.bytes);
    assert!(lists.iter().any(|x| x.1 == ["fresh"]), "{lists:?}");

    let mut without = m.clone();
    without.remove_definition(listed).unwrap();
    let written = without.to_bytes(&options).unwrap();
    assert!(own_lists(&written.bytes).iter().all(|x| x.1.is_empty()));
    assert_eq!(undecoded_replaced(&written.notes), 1);

    m.definition_mut(lister).unwrap().set_name("other").unwrap();
    let written = m.to_bytes(&options).unwrap();
    assert!(own_lists(&written.bytes).iter().all(|x| x.1.is_empty()));
    assert_eq!(undecoded_replaced(&written.notes), 1);
}

/// A list no order can put after its definitions: the lister is placed in
/// the one it lists.
#[test]
fn a_definition_list_that_names_its_holder_is_left_out_and_counted() {
    let last = (file("2017/nested-3-deep.skp").definitions.len()) - 1;
    let m = Model::parse(&with_own_list(0, last)).unwrap();
    let options = crate::WriteOptions::new()
        .release(crate::Release::R2017)
        .unchecked();
    let written = m.to_bytes(&options).unwrap();
    assert!(own_lists(&written.bytes).iter().all(|x| x.1.is_empty()));
    assert_eq!(undecoded_replaced(&written.notes), 1);
}

/// `2017/nested-3-deep.skp` with its definitions listed the other way
/// round, so that each holds the one it places inside its own entity list,
/// and with another opacity on each definition's own layer.
fn holding_each_other() -> Vec<u8> {
    use crate::stream_file::{Body, File17};
    let mut f = File17::read(&file_bytes("2017/nested-3-deep.skp")).unwrap();
    let mut table = crate::stream_file::flatten(&mut f);
    f.space.definitions.reverse();
    for (n, p) in f.space.definitions.iter().enumerate() {
        let Some(Body::Def(d)) = table.get(&p.id().unwrap()) else {
            panic!("a definition");
        };
        let layer = d.space.layers[0].id().unwrap();
        let Some(Body::Layer(l)) = table.get_mut(&layer) else {
            panic!("a layer");
        };
        l.opacity = (n + 1) as f64 / 8.0;
    }
    crate::stream_file::write_flat_slots(&f, table).unwrap().0
}

/// The opacity of each definition's own layer, by the definition's name, in
/// the order the file lists the definitions.
fn own_opacities(bytes: &[u8]) -> Vec<(String, f64)> {
    use crate::stream_file::{Body, File17};
    let (f, c) = File17::collect(bytes).unwrap();
    let ids = f.space.definitions.iter().map(|p| p.id().unwrap());
    ids.map(|id| {
        let Some(Body::Def(d)) = c.records.get(&id) else {
            panic!("a definition");
        };
        let Some(Body::Layer(l)) = c.records.get(&d.space.layers[0].id().unwrap()) else {
            panic!("a layer");
        };
        (d.name.text(), l.opacity)
    })
    .collect()
}

/// The write puts a nested definition before the one that holds it. The
/// layer carried for each is found by its place in the model, which that
/// order does not change.
#[test]
fn definitions_inside_others_keep_their_own_layers() {
    let bytes = holding_each_other();
    let mut read = own_opacities(&bytes);
    assert!(read.len() > 2);
    let m = Model::parse(&bytes).unwrap();
    let names: Vec<&str> = m.raw.definitions.iter().map(|d| d.name.as_str()).collect();
    let listed: Vec<&str> = read.iter().map(|x| x.0.as_str()).collect();
    assert_eq!(names, listed, "the holder is read first");

    let options = crate::WriteOptions::new()
        .release(crate::Release::R2017)
        .unchecked();
    let written = m.to_bytes(&options).unwrap();
    let mut now = own_opacities(&written.bytes);
    assert_ne!(now, read, "written in another order");
    let by_name = |v: &mut Vec<(String, f64)>| v.sort_by(|a, b| a.0.cmp(&b.0));
    by_name(&mut now);
    by_name(&mut read);
    assert_eq!(now, read);
    assert_eq!(undecoded_replaced(&written.notes), 0);
}

/// A carried layer that is not written is counted: of a renamed definition,
/// and of definitions that changed places in the list of the model.
#[test]
fn an_own_layer_that_is_dropped_is_counted() {
    let bytes = holding_each_other();
    let options = crate::WriteOptions::new()
        .release(crate::Release::R2017)
        .unchecked();
    let mut m = Model::parse(&bytes).unwrap();
    let first = m.definitions().next().unwrap();
    m.definition_mut(first).unwrap().set_name("fresh").unwrap();
    let written = m.to_bytes(&options).unwrap();
    assert_eq!(undecoded_replaced(&written.notes), 1);

    let mut swapped = RawModel::parse(&bytes).unwrap();
    swapped.definitions.swap(0, 1);
    for link in &mut swapped.definition_links {
        link.1 = [1, 0].get(link.1).copied().unwrap_or(link.1);
    }
    let env = crate::WriteEnv::new(1_700_000_000, 7);
    let release = crate::Release::R2017;
    let (_, notes, _) = swapped.to_stream_with_ids(release, env).unwrap();
    assert_eq!(undecoded_replaced(&notes), 2);
}

/// Watermarks two by two of one name, each with a record of its own, in
/// another order than read.
#[test]
fn many_watermark_records_are_followed_in_linear_time() {
    let make = |n: usize| {
        let watermarks = (0..n)
            .map(|k| Watermark {
                name: format!("w{}", k / 2),
                blend: k as f64,
                ..Default::default()
            })
            .collect();
        let mut m = RawModel {
            watermarks,
            ..Default::default()
        };
        let record = |k: usize| WatermarkRecord {
            slot: k as u32,
            pid: 0,
            copy: 0,
            viewed: None,
        };
        let records: Vec<_> = (0..n).map(|k| ((None, k), record(k))).collect();
        let mut carried = Carried::default();
        carried.read_watermark_records(&m, &records);
        m.watermarks.reverse();
        (m, carried)
    };
    crate::growth::assert_near_linear(6_000, make, |(m, carried)| {
        carried.follow_watermark_records(m);
        let n = m.watermarks.len();
        let slot = |k: usize| carried.watermark_records[&(None, k)].value.0.slot as usize;
        assert!((0..n).all(|k| slot(k) == n - 1 - k));
    });
}

/// Each scene looks for the environment property its page does not save.
#[test]
fn the_words_of_many_scenes_are_read_in_linear_time() {
    let make = |n: usize| {
        let mut m = file("2020/box.skp");
        let page = crate::features::PageEnvironment::default();
        let scene = file("2017/two-scenes.skp").scenes[0].clone();
        m.scenes = vec![scene; n];
        m.features.scene_environment = (0..n).map(|k| (k, page.clone())).collect();
        m
    };
    crate::growth::assert_near_linear(5_000, make, |m| {
        let mut carried = Carried::default();
        carried.read_scene_words(m);
        assert_eq!(carried.scene_words.len(), m.scenes.len());
        assert_eq!(carried.matching(m).scene_words.len(), m.scenes.len());
        m.stream_flags_note(true);
    });
}

fn constant_of(owner: constants::ConstOwner, ordinal: u32) -> constants::ConstKey {
    use crate::constants::{EntityKind, OwnerKind, StreamField, STREAM};
    let of = OwnerKind::Entities(EntityKind::Drawn);
    let row = (STREAM.iter()).position(|x| x.field == StreamField::DrawbaseSoft && x.owner == of);
    constants::ConstKey {
        table: constants::TableId::Stream(row.unwrap()),
        owner,
        ordinal,
    }
}

/// Many values of the guides of one container, one of which goes.
#[test]
fn the_places_of_many_constants_after_a_removal_are_found_in_linear_time() {
    let make = |n: usize| {
        let mut m = Model::new();
        m.add_guide(
            Entities::Root,
            [0.0; 3],
            [1.0, 0.0, 0.0],
            GuideData::default(),
        )
        .unwrap();
        let mut raw = m.into_raw();
        raw.guides = vec![raw.guides[0].clone(); n];
        let owner = constants::ConstOwner::Entities {
            container: None,
            kind: crate::constants::EntityKind::Guide,
        };
        for k in 0..n as u32 {
            let kept = Kept {
                print: Print::of(&k),
                value: vec![5],
            };
            raw.carried.constants.insert(constant_of(owner, k), kept);
        }
        let mut taken = Removal::default();
        taken.guides.add(1);
        (raw, taken)
    };
    crate::growth::assert_near_linear(4_000, make, |(raw, taken)| {
        let places = raw.carried.places_after(raw, taken);
        assert_eq!(places.len(), raw.guides.len());
        for (key, place) in places {
            let k = key.ordinal;
            assert_eq!(place, (k != 1).then_some(k - u32::from(k > 1)));
        }
    });
}

/// A model that holds a constant, and many procedures no placement is of.
#[test]
fn placements_beside_many_procedures_and_a_constant_are_added_in_linear_time() {
    let make = |n: usize| {
        let mut m = Model::new();
        let define = |m: &mut Model, k: usize| {
            m.add_definition(&format!("D{k}"), DefinitionKind::Component)
                .unwrap()
        };
        for k in 0..n {
            let d = define(&mut m, k);
            m.add_procedure(d, crate::ProcedureData::default()).unwrap();
        }
        let (outer, inner) = (define(&mut m, n), define(&mut m, n + 1));
        m.add_instance(Entities::Root, outer, Transform::IDENTITY)
            .unwrap();
        let kept = Kept {
            print: Print::of(&0),
            value: vec![5],
        };
        let key = constant_of(constants::ConstOwner::File, 0);
        m.raw.carried.constants.insert(key, kept);
        (m, outer, inner, n)
    };
    crate::growth::assert_near_linear(1_500, make, |(m, outer, inner, n)| {
        for _ in 0..*n {
            m.add_instance(Entities::Definition(*outer), *inner, Transform::IDENTITY)
                .unwrap();
        }
    });
}

/// `2017/nested-3-deep.skp` with `n` definitions more, whose last lists the
/// last but one eight times for each.
#[test]
fn many_definitions_a_definition_lists_are_found_in_linear_time() {
    use crate::stream_file::{Body, File17, Ptr};
    let make = |n: usize| {
        let mut m = Model::parse(&file_bytes("2017/nested-3-deep.skp")).unwrap();
        for k in 0..n {
            m.add_definition(&format!("D{k}"), DefinitionKind::Component)
                .unwrap();
        }
        let options = crate::WriteOptions::new()
            .release(crate::Release::R2017)
            .unchecked();
        let bytes = m.to_bytes(&options).unwrap().bytes;
        let mut f = File17::read(&bytes).unwrap();
        let ids: Vec<u32> = f.space.definitions.iter().filter_map(Ptr::id).collect();
        let [.., one, last] = ids[..] else {
            panic!("definitions");
        };
        let mut table = crate::stream_file::flatten(&mut f);
        let Some(Body::Def(d)) = table.get_mut(&last) else {
            panic!("a definition");
        };
        d.space.definitions = (0..64 * n).map(|_| Ptr::Ref(one)).collect();
        crate::stream_file::write_flat_slots(&f, table).unwrap().0
    };
    crate::growth::assert_near_linear(500, make, |bytes| {
        let m = RawModel::parse(bytes).unwrap();
        let listed = m
            .carried
            .opaque(OpaqueField::SpaceDefinitions, m.definitions.len() - 1);
        let Some(OpaqueValue::Definitions(listed)) = listed else {
            panic!("a list");
        };
        assert!(listed.iter().all(|x| *x == Some(m.definitions.len() - 2)));
    });
}

/// Many texts of ids of their own, edited since they were read with records
/// the writer gives them still.
#[test]
fn the_records_of_many_edited_texts_are_looked_for_in_linear_time() {
    let make = |n: usize| {
        let mut m = Model::new();
        m.add_text(
            Entities::Root,
            "t",
            Anchor::Point([0.0; 3]),
            TextData::default(),
        )
        .unwrap();
        let mut raw = m.into_raw();
        raw.texts = vec![raw.texts[0].clone(); n];
        let mut read = AsRead::default();
        for (k, x) in raw.texts.iter_mut().enumerate() {
            x.pid = k as u32 + 1;
            let records = TextRecords {
                pid: x.pid,
                word: Some(x.leader_hidden as u32),
                tail: true,
            };
            read.read_text(x, records);
            x.content = "u".into();
        }
        (raw, read)
    };
    crate::growth::assert_near_linear(4_000, make, |(raw, read)| {
        assert_eq!(read.lost(raw), 0);
    });
}

/// Many materials, each with physically based properties and a stored
/// transparency.
#[test]
fn the_transparencies_of_many_materials_are_written_in_linear_time() {
    let make = |n: usize| {
        let mut m = Model::new();
        m.add_material("m", Color::new(1, 2, 3, 255)).unwrap();
        let mut raw = m.into_raw();
        raw.materials = vec![raw.materials[0].clone(); n];
        for (k, m) in raw.materials.iter_mut().enumerate() {
            let print = transparency_print(m);
            let value = Transparency {
                value: 0.5,
                flag: 0,
            };
            let kept = Kept { print, value };
            raw.carried.material_transparency.insert(k, kept);
            raw.features.material_pbr.push((k, Default::default()));
        }
        raw
    };
    crate::growth::assert_near_linear(8_000, make, |raw| {
        let options = crate::WriteOptions::new()
            .release(crate::Release::R2027)
            .unchecked();
        Model::from_raw(raw.clone()).to_bytes(&options).unwrap();
    });
}

/// Many watermarks, each read with the hidden keep-aspect-ratio byte set.
#[test]
fn the_hidden_bytes_of_many_watermarks_are_found_in_linear_time() {
    let make = |n: usize| {
        let watermarks: Vec<_> = (0..n)
            .map(|k| crate::Watermark {
                name: k.to_string(),
                ..Default::default()
            })
            .collect();
        let mut c = Carried::default();
        let prints = watermarks.iter().map(|w| watermark_print(None, w));
        c.read_hidden_aspect(prints.collect());
        (watermarks, c)
    };
    crate::growth::assert_near_linear(10_000, make, |(watermarks, c)| {
        assert!(watermarks.iter().all(|w| c.hidden_aspect(w)));
    });
}

/// Many materials whose images are kept in the folders of others.
#[test]
fn materials_unused_beside_many_shared_images_are_found_in_linear_time() {
    let make = |n: usize| {
        let mut m = Model::new();
        m.add_material("m", Color::new(1, 2, 3, 255)).unwrap();
        let mut raw = m.into_raw();
        let one = raw.materials[0].clone();
        raw.materials.clear();
        let mut owners = BTreeMap::new();
        for k in 0..n {
            let mut material = one.clone();
            let Material::Solid { name, .. } = &mut material else {
                panic!("a solid material");
            };
            *name = format!("m{k}");
            raw.materials.push(material);
            // One path of the next material's folder, one of no folder.
            let next = format!("m{}", (k + 1) % n);
            let path = |folder: &str| format!("materials/{folder}/{k}.png");
            let slot = |path: String| crate::PbrTexture {
                path,
                ..Default::default()
            };
            owners.insert(path(&next), next.clone());
            owners.insert(path("gone"), next.clone());
            let pbr = crate::PbrMaterial {
                metallic: Some(slot(path(&next))),
                roughness: Some(slot(path("gone"))),
                ..Default::default()
            };
            raw.features.material_pbr.push((k, pbr));
        }
        raw.carried.read_slot_owners(owners);
        Model::from_raw(raw)
    };
    crate::growth::assert_near_linear(1_500, make, |m| {
        assert_eq!(m.remove_unused_materials(), []);
    });
}

/// Sets of one name are each written as the first: many of them repeat what
/// one holds.
#[test]
fn option_sets_of_one_name_past_the_repeat_limit_are_refused() {
    use crate::archive_tree::Record;
    let with = |n: usize| {
        let mut raw = file("2026/box.skp");
        let sets = &mut raw.carried.option_sets.as_mut().unwrap().value;
        let big = Record::leaf(0x61AC, vec![0; 1 << 20]);
        sets.push(("X".into(), Record::kids(0x61AB, vec![big])));
        sets.extend((1..n).map(|_| ("X".into(), Record::kids(0x61AB, vec![]))));
        let release = raw.release().unwrap();
        let options = crate::WriteOptions::new().release(release).unchecked();
        Model::from_raw(raw).to_bytes(&options).map(drop)
    };
    assert!(with(2).is_ok());
    assert_eq!(with(300).unwrap_err().kind(), crate::ErrorKind::Limit);
}

/// The check of the positions asks for each owner's dictionaries once, not
/// once a block: a document can hold any number of both.
#[test]
fn many_nested_blocks_of_one_owner_are_checked_in_one_pass() {
    const N: usize = 150_000;
    let one = |_| Attributes {
        owner: Owner::Model,
        dictionaries: vec![Dictionary::default()],
    };
    let mut m = RawModel {
        dictionaries: (0..N).map(one).collect(),
        ..Default::default()
    };
    let value = NestedBlock {
        payload: Vec::new(),
        unknown: false,
        loose: false,
    };
    let print = Print::of(&());
    let mut block = |i| {
        let value = value.clone();
        m.carried
            .nested
            .insert((Owner::Model, i), Kept { print, value });
    };
    (0..N).for_each(&mut block);
    let start = std::time::Instant::now();
    m.carried.check_positions(&m).unwrap();
    // A scan of the list for each block takes minutes unoptimized, and
    // tens of seconds optimized.
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    let kept = Kept { print, value };
    m.carried.nested.insert((Owner::Model, N), kept);
    let past = m.carried.check_positions(&m).unwrap_err();
    assert!(past.contains(&format!("holds {N} dictionaries")), "{past}");
}

/// An entity without an id in a document gets one past those of the edges
/// that only the carried section holds, as `add_*` gives it.
#[test]
fn an_id_minted_in_a_document_is_past_those_of_carried_edges() {
    let mut m = Model::from_raw(file(FILES[0]));
    let guide = m
        .add_guide(
            Entities::Root,
            [1.0, 2.0, 3.0],
            [0.0, 0.0, 1.0],
            GuideData::default(),
        )
        .unwrap();
    let given = m.guide(guide).unwrap().persistent_id();
    let edge = EndlessEdge {
        pid: m.raw.max_pid() + 40,
        flags: 0x06,
        layer: 0,
        material: 0,
    };
    let print = crate::archive_build::container_prints(&m.raw)[0];
    let field = OpaqueField::EdgeWithoutVertices;
    (m.raw.carried).read_opaque_entity(field, print, 0, OpaqueValue::Edge(edge));
    let json = m.to_json();
    let text = json.replace(&format!("\"persistent_id\":{given},"), "");
    assert_eq!(
        json.len(),
        text.len() + format!("\"persistent_id\":{given},").len()
    );
    let loaded = Model::from_json(&text).unwrap();
    assert_eq!(loaded.notes, []);
    let m = loaded.model;
    let last = m.guides(Entities::Root).last().unwrap();
    assert_eq!(m.guide(last).unwrap().persistent_id(), edge.pid + 1);
}

//! D3, D5 (materials, layers, folders, definitions, instances, images)
//! and D6: each accessor agrees with the `RawModel` field it reads, and
//! `walk` with `RawModel::scene`. Final place: `tests/wp4_handles.rs`.
//!
//! Names assumed beyond the design: a kind `k` has `ks()` / `ks(within)`
//! and `k(id)`, with `ks` the plural of the design's table
//! (`layer_folders`, in pre-order); accessors are named as the raw field
//! and return what D5 and R4 give; `TextureRef` has `image()`,
//! `file_name()`, `size()`; `Color` has `r`, `g`, `b`, `a`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use skpwright::unstable::raw::{
    Definition, GeometryRun, LayerFolder, Material, MeshEdge, MeshFace, PlacedInstance, RawModel,
};
use skpwright::{
    Color, DefinitionId, DefinitionKind, Diagnostic, Entities, ErrorKind, FaceId, InstanceId,
    LayerFolderId, LayerId, MaterialId, Model, Transform,
};

const INCH: f64 = 39.37007874015748;

fn skp_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            skp_files(&path, out);
        } else if path.extension().is_some_and(|x| x == "skp") {
            out.push(path);
        }
    }
}

/// Every committed file read with no fallback.
fn corpus() -> Vec<(String, Model)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut files = Vec::new();
    skp_files(&root, &mut files);
    files.sort();
    assert!(files.len() > 500, "only {} files found", files.len());
    files
        .iter()
        .filter_map(|p| {
            let m = Model::read(p).ok()?;
            let fell_back = m.diagnostics().iter().any(|d| {
                matches!(
                    d,
                    Diagnostic::ContinuousFallback { .. } | Diagnostic::WholeFileRefused { .. }
                )
            });
            (!fell_back).then(|| (p.strip_prefix(&root).unwrap().display().to_string(), m))
        })
        .collect()
}

/// The handles of a model beside the raw positions.
struct Ids {
    materials: Vec<MaterialId>,
    layers: Vec<LayerId>,
    definitions: Vec<DefinitionId>,
}

impl Ids {
    fn of(m: &Model) -> Ids {
        Ids {
            materials: m.materials().collect(),
            layers: m.layers().collect(),
            definitions: m.definitions().collect(),
        }
    }

    fn material(&self, raw: &RawModel, slot: u16) -> Option<MaterialId> {
        let (_, i) = raw.material_links.iter().find(|l| l.0 == slot)?;
        Some(self.materials[*i])
    }

    fn layer(&self, raw: &RawModel, slot: u16, default: LayerId) -> LayerId {
        match raw.layer_links.iter().find(|l| l.0 == slot) {
            Some(&(slot, i)) if slot != 0 => self.layers[i],
            _ => default,
        }
    }

    fn definition(&self, raw: &RawModel, defref: u32) -> Option<DefinitionId> {
        let at = raw
            .definition_links
            .binary_search_by_key(&defref, |l| l.0)
            .ok()?;
        Some(self.definitions[raw.definition_links[at].1])
    }
}

/// The containers of a model in run order: the handle form and the run.
fn containers<'a>(raw: &'a RawModel, ids: &Ids) -> Vec<(Entities, &'a GeometryRun)> {
    raw.geometry
        .iter()
        .filter_map(|run| match run.def_index {
            None => Some((Entities::Root, run)),
            Some(map) => {
                let i = raw
                    .definitions
                    .iter()
                    .position(|d| d.map_index == Some(map))?;
                Some((Entities::Definition(ids.definitions[i]), run))
            }
        })
        .collect()
}

/// The row joined to each placement, in run order: by map slot where both
/// have one, else by position, and only when the ids agree.
fn rows(raw: &RawModel) -> Vec<Option<usize>> {
    let placed: Vec<&PlacedInstance> = raw.geometry.iter().flat_map(|r| &r.placed).collect();
    let mut out = vec![None; placed.len()];
    for (i, row) in raw.instances.iter().enumerate() {
        let by_slot = row
            .slot
            .and_then(|s| placed.iter().position(|p| p.slot == Some(s)));
        let j = by_slot.or_else(|| {
            let p = placed.get(i)?;
            (row.slot.is_none() || p.slot.is_none()).then_some(i)
        });
        if let Some(j) = j.filter(|&j| placed[j].pid == row.pid) {
            out[j] = Some(i);
        }
    }
    out
}

fn color(c: [u8; 4]) -> Color {
    Color {
        r: c[0],
        g: c[1],
        b: c[2],
        a: c[3],
    }
}

#[test]
fn materials_agree_with_the_raw_model() {
    for (name, m) in corpus() {
        let raw = m.as_raw();
        let ids = Ids::of(&m);
        assert_eq!(ids.materials.len(), raw.materials.len(), "{name}");
        for (i, (&id, x)) in ids.materials.iter().zip(&raw.materials).enumerate() {
            let r = m.material(id).unwrap();
            let hatch = raw.features.material_hatch.iter().find(|h| h.0 == i);
            let patterns: Vec<_> = m.hatch_patterns().collect();
            assert_eq!(r.hatch(), hatch.map(|h| patterns[h.1]), "{name}");
            let pbr = raw.features.material_pbr.iter().find(|h| h.0 == i);
            assert_eq!(r.pbr(), pbr.map(|h| &h.1), "{name}");
            match x {
                Material::Solid {
                    name: n,
                    rgba,
                    opacity,
                    colorize_type,
                } => {
                    assert_eq!(r.name(), n, "{name}");
                    assert_eq!(r.color(), color(*rgba), "{name} {n}");
                    assert_eq!(r.opacity(), *opacity, "{name} {n}");
                    assert_eq!(r.colorize_type(), *colorize_type, "{name} {n}");
                    assert!(r.texture().is_none(), "{name} {n}");
                    assert_eq!(r.jpeg_quality(), None);
                    assert!(!r.colorized());
                    assert_eq!(r.texture_average(), None);
                }
                Material::Textured {
                    name: n,
                    texture,
                    applied_size_in,
                    jpeg_quality,
                    image_bytes,
                    avg_rgba,
                    colorized,
                    texture_avg_rgba,
                    colorize_type,
                    opacity,
                } => {
                    assert_eq!(r.name(), n, "{name}");
                    assert_eq!(r.opacity(), *opacity, "{name} {n}");
                    assert_eq!(r.colorize_type(), *colorize_type, "{name} {n}");
                    assert_eq!(r.jpeg_quality(), *jpeg_quality, "{name} {n}");
                    assert_eq!(r.colorized(), *colorized, "{name} {n}");
                    // The raw fields are positional: a colorized
                    // texture's color is the first, any other's too, or the
                    // second where there is no first.
                    let (held, average) = if *colorized {
                        (avg_rgba, texture_avg_rgba)
                    } else {
                        (&avg_rgba.or(*texture_avg_rgba), avg_rgba)
                    };
                    assert_eq!(r.texture_average(), average.map(color), "{name} {n}");
                    if let Some(c) = held {
                        assert_eq!(r.color(), color(*c), "{name} {n}");
                    }
                    let t = r.texture().unwrap_or_else(|| panic!("{name} {n}: texture"));
                    assert_eq!(
                        t.file_name(),
                        texture.as_deref().unwrap_or(""),
                        "{name} {n}"
                    );
                    if let Some(bytes) = image_bytes {
                        assert_eq!(t.image(), &bytes[..], "{name} {n}");
                    }
                    if let Some((w, h)) = applied_size_in {
                        assert_eq!(t.size(), [*w, *h], "{name} {n}");
                    }
                }
            }
        }
    }
}

fn folders<'a>(
    list: &'a [LayerFolder],
    parent: Option<usize>,
    out: &mut Vec<(Option<usize>, &'a LayerFolder)>,
) {
    for f in list {
        let at = out.len();
        out.push((parent, f));
        folders(&f.folders, Some(at), out);
    }
}

#[test]
fn layers_and_folders_agree_with_the_raw_model() {
    for (name, m) in corpus() {
        let raw = m.as_raw();
        let ids = Ids::of(&m);
        if raw.layers.is_empty() {
            continue;
        }
        assert_eq!(ids.layers.len(), raw.layers.len(), "{name}");
        assert_eq!(m.default_layer(), ids.layers[0], "{name}");
        let active = raw.active_layer.map_or(ids.layers[0], |i| ids.layers[i]);
        assert_eq!(m.active_layer(), active, "{name}");

        let folder_ids: Vec<LayerFolderId> = m.layer_folders().collect();
        let mut list = Vec::new();
        folders(&raw.features.layer_folders, None, &mut list);
        assert_eq!(folder_ids.len(), list.len(), "{name}");
        for (i, (&id, (parent, f))) in folder_ids.iter().zip(&list).enumerate() {
            let r = m.layer_folder(id).unwrap();
            assert_eq!(r.name(), f.name, "{name}");
            assert_eq!(r.hidden(), f.hidden, "{name}");
            assert_eq!(r.hidden_on_new_pages(), f.hidden_on_new_pages, "{name}");
            assert_eq!(r.parent(), parent.map(|p| folder_ids[p]), "{name}");
            let children: Vec<_> = list
                .iter()
                .enumerate()
                .filter(|(_, c)| c.0 == Some(i))
                .map(|(j, _)| folder_ids[j])
                .collect();
            assert_eq!(r.folders(), children, "{name}");
            let held: Vec<_> = f.layers.iter().map(|&l| ids.layers[l]).collect();
            assert_eq!(r.layers(), held, "{name}");
        }

        for (i, (&id, x)) in ids.layers.iter().zip(&raw.layers).enumerate() {
            let r = m.layer(id).unwrap();
            assert_eq!(r.name(), x.name, "{name}");
            assert_eq!(r.visible(), x.visible, "{name}");
            assert_eq!(r.color(), color(x.rgba), "{name}");
            let style = raw.features.layer_line_styles.iter().find(|s| s.0 == i);
            assert_eq!(r.line_style(), style.map(|s| s.1 as u32), "{name}");
            let behavior = raw.features.layer_page_behavior.iter().find(|s| s.0 == i);
            assert_eq!(r.page_behavior(), behavior.map_or(0, |s| s.1), "{name}");
            let folder = list.iter().position(|(_, f)| f.layers.contains(&i));
            assert_eq!(r.folder(), folder.map(|f| folder_ids[f]), "{name}");
        }
    }
}

#[test]
fn definitions_agree_with_the_raw_model() {
    for (name, m) in corpus() {
        let raw = m.as_raw();
        let ids = Ids::of(&m);
        assert_eq!(ids.definitions.len(), raw.definitions.len(), "{name}");
        assert_eq!(m.definition_count(), raw.definitions.len(), "{name}");
        let held = containers(raw, &ids);
        for (&id, x) in ids.definitions.iter().zip(&raw.definitions) {
            let r = m.definition(id).unwrap();
            assert_eq!(r.name(), x.name, "{name}");
            assert_eq!(r.guid(), x.guid, "{name}");
            assert_eq!(r.kind(), x.kind, "{name}");
            assert_eq!(r.description(), x.description, "{name}");
            assert_eq!(r.source_path(), x.source_path, "{name}");
            assert_eq!(r.behavior(), &x.behavior, "{name}");
            assert_eq!(r.timestamp(), x.timestamp, "{name}");
            assert_eq!(r.thumbnail(), x.thumbnail.as_deref(), "{name}");
            assert_eq!(
                r.thumbnail_camera().is_some(),
                x.thumbnail_camera.is_some(),
                "{name}"
            );
            let point = r.point();
            for (a, b) in point.iter().zip(x.point_m) {
                assert!((a * 0.0254 - b).abs() < 1e-9 * (1.0 + b.abs()), "{name}");
            }
            assert_eq!(r.entities(), Entities::Definition(id), "{name}");
            let mut placing = Vec::new();
            for (within, run) in &held {
                let listed: Vec<InstanceId> = m.instances(*within).collect();
                for (p, &instance) in run.placed.iter().zip(&listed) {
                    if ids.definition(raw, p.defref) == Some(id) {
                        placing.push(instance);
                    }
                }
            }
            let mut got = r.instances();
            // An image definition is placed by images, not instances.
            if x.kind != DefinitionKind::Image {
                placing.sort();
                got.sort();
                assert_eq!(got, placing, "{name} {}", x.name);
            }
        }
    }
}

#[test]
fn instances_and_images_agree_with_the_raw_model() {
    for (name, m) in corpus() {
        let raw = m.as_raw();
        let ids = Ids::of(&m);
        let default = m.default_layer();
        let joined = rows(raw);
        let mut at = 0;
        let patterns: HashMap<usize, usize> = raw.features.instance_hatch.iter().copied().collect();
        // `rows` numbers the placements over the runs in order, as here.
        for (within, run) in containers(raw, &ids) {
            let listed: Vec<InstanceId> = m.instances(within).collect();
            assert_eq!(listed.len(), run.placed.len(), "{name}");
            for (&id, p) in listed.iter().zip(&run.placed) {
                let r = m.instance(id).unwrap();
                let row = joined[at];
                at += 1;
                let named = row.and_then(|i| raw.instances[i].name.as_deref());
                assert_eq!(r.name(), named.unwrap_or(""), "{name}");
                let held = m.hatch_patterns().collect::<Vec<_>>();
                assert_eq!(
                    r.hatch(),
                    row.and_then(|i| patterns.get(&i)).map(|&p| held[p]),
                    "{name}"
                );
                assert_eq!(r.definition(), ids.definition(raw, p.defref), "{name}");
                assert_eq!(r.is_group(), p.is_group, "{name}");
                assert_eq!(r.transform(), Transform(p.transform), "{name}");
                assert_eq!(r.material(), ids.material(raw, p.material), "{name}");
                assert_eq!(r.layer(), ids.layer(raw, p.layer, default), "{name}");
                assert_eq!(r.hidden(), p.hidden, "{name}");
                assert_eq!(r.casts_shadows(), p.casts_shadows, "{name}");
                assert_eq!(r.receives_shadows(), p.receives_shadows, "{name}");
                assert_eq!(r.locked(), p.locked, "{name}");
                assert_eq!(r.guid(), p.guid, "{name}");
                assert_eq!(r.persistent_id(), p.pid, "{name}");
                assert_eq!(m.entities_of(id.into()), Some(within), "{name}");
            }
            let images: Vec<_> = m.images(within).collect();
            assert_eq!(images.len(), run.images.len(), "{name}");
            for (&id, p) in images.iter().zip(&run.images) {
                let r = m.image(id).unwrap();
                assert_eq!(r.definition(), ids.definition(raw, p.defref), "{name}");
                assert_eq!(r.transform(), Transform(p.transform), "{name}");
                assert_eq!(r.hidden(), p.hidden, "{name}");
                assert_eq!(r.layer(), ids.layer(raw, p.layer, default), "{name}");
                assert_eq!(r.casts_shadows(), p.casts_shadows, "{name}");
                assert_eq!(r.receives_shadows(), p.receives_shadows, "{name}");
                assert_eq!(r.persistent_id(), p.pid, "{name}");
                assert!(!r.image().is_empty(), "{name}");
                assert!(r.size().iter().all(|&s| s > 0.0), "{name}");
            }
        }
    }
}

#[test]
fn handles_are_the_same_for_the_same_bytes() {
    for (name, m) in corpus() {
        let again = Model::from_raw(m.as_raw().clone());
        assert!(m.materials().eq(again.materials()), "{name}");
        assert!(m.layers().eq(again.layers()), "{name}");
        assert!(m.definitions().eq(again.definitions()), "{name}");
        assert!(m
            .instances(Entities::Root)
            .eq(again.instances(Entities::Root)));
    }
}

/// The nodes of `RawModel::scene`, depth first, with their depth.
fn flatten<'a>(
    nodes: &'a [skpwright::unstable::raw::Node],
    depth: usize,
    out: &mut Vec<(usize, &'a skpwright::unstable::raw::Node)>,
) {
    for n in nodes {
        out.push((depth, n));
        flatten(&n.children, depth + 1, out);
    }
}

#[test]
fn walk_agrees_with_the_scene_of_every_file() {
    for (name, m) in corpus() {
        let raw = m.as_raw();
        let ids = Ids::of(&m);
        let visits: Vec<_> = m.walk(u64::MAX).collect();
        if visits.iter().any(|v| v.recursive()) {
            continue;
        }
        let scene = raw.scene().unwrap();
        let mut nodes = Vec::new();
        flatten(&scene, 1, &mut nodes);
        assert_eq!(visits.len(), nodes.len(), "{name}");
        for (visit, (depth, node)) in visits.iter().zip(&nodes) {
            assert_eq!(visit.path().len(), *depth, "{name}");
            assert_eq!(visit.instance(), *visit.path().last().unwrap(), "{name}");
            let instance = m.instance(visit.instance()).unwrap();
            let definition = instance.definition().and_then(|d| m.definition(d));
            assert_eq!(
                definition.map(|d| d.name().to_string()),
                node.definition,
                "{name}"
            );
            let world = visit.transform().to_matrix();
            for row in 0..3 {
                for col in 0..4 {
                    let scale = if col == 3 { 0.0254 } else { 1.0 };
                    let (a, b) = (world[row][col] * scale, node.world[4 * row + col]);
                    assert!((a - b).abs() < 1e-9 * (1.0 + b.abs()), "{name}: {a} {b}");
                }
            }
            // The node's composed material is that of the nearest
            // placement on the path that has one.
            let nearest = visit
                .path()
                .iter()
                .rev()
                .find_map(|&i| m.instance(i).unwrap().material());
            assert_eq!(nearest, ids.material(raw, node.material), "{name}");
            if let Some(run) = node.run {
                let within = instance.definition().map(Entities::Definition).unwrap();
                assert_eq!(
                    m.faces(within).count(),
                    raw.geometry[run].mesh.faces.len(),
                    "{name}"
                );
                if let Some(face) = m.faces(within).next() {
                    assert_eq!(
                        m.effective_material(face, visit.path()).unwrap(),
                        nearest,
                        "{name}"
                    );
                }
            }
        }
        assert_eq!(
            m.placement_count(u64::MAX),
            Some(visits.len() as u64),
            "{name}"
        );
    }
}

fn place(defref: u32, pid: u32) -> PlacedInstance {
    PlacedInstance {
        pid,
        defref,
        transform: Transform::translation([1.0, 0.0, 0.0]).0,
        ..Default::default()
    }
}

/// Definitions with map indices 1 upward, one placing the listed others,
/// and a root placing definition 1.
fn graph(children: &[&[u32]]) -> RawModel {
    let mut raw = RawModel::default();
    let mut pid = 100;
    for (i, list) in children.iter().enumerate() {
        let map = i as u32 + 1;
        raw.definitions.push(Definition {
            name: format!("D{map}"),
            map_index: Some(map as usize),
            ..Default::default()
        });
        raw.definition_links.push((map, i));
        raw.geometry.push(GeometryRun {
            def_index: Some(map as usize),
            placed: list
                .iter()
                .map(|&d| {
                    pid += 1;
                    place(d, pid)
                })
                .collect(),
            ..Default::default()
        });
    }
    raw.geometry.push(GeometryRun {
        placed: vec![place(1, 1)],
        ..Default::default()
    });
    raw
}

#[test]
fn a_self_placing_definition_terminates() {
    let m = Model::from_raw(graph(&[&[1]]));
    let visits: Vec<_> = m.walk(1000).collect();
    assert_eq!(visits.len(), 2);
    assert_eq!(
        visits.iter().map(|v| v.recursive()).collect::<Vec<_>>(),
        [false, true]
    );
    assert_eq!(m.placement_count(1000), Some(2));
}

#[test]
fn a_two_definition_cycle_is_counted_as_walked() {
    let m = Model::from_raw(graph(&[&[2], &[1]]));
    let n = m.walk(1000).count() as u64;
    assert_eq!(n, 3);
    assert_eq!(m.placement_count(1000), Some(n));
    assert_eq!(m.placement_count(n - 1), None);
}

#[test]
fn a_chain_of_200_definitions_is_walked_and_composed() {
    let next: Vec<[u32; 1]> = (2..=200).map(|d| [d]).collect();
    let mut chain: Vec<&[u32]> = next.iter().map(|d| &d[..]).collect();
    chain.push(&[]);
    let m = Model::from_raw(graph(&chain));
    let visits: Vec<_> = m.walk(10_000).collect();
    assert_eq!(visits.len(), 200);
    assert_eq!(visits[199].path().len(), 200);
    assert_eq!(visits[199].transform().0[9], 200.0);
    assert_eq!(m.placement_count(10_000), Some(200));
}

#[test]
fn counting_is_per_definition_and_the_limit_truncates() {
    // Each definition places the next twice: 2^31 - 1 placements.
    let next: Vec<[u32; 2]> = (2..=31).map(|d| [d, d]).collect();
    let mut chain: Vec<&[u32]> = next.iter().map(|d| &d[..]).collect();
    chain.push(&[]);
    let m = Model::from_raw(graph(&chain));
    assert_eq!(m.placement_count(u64::MAX), Some((1u64 << 31) - 1));
    assert_eq!(m.placement_count(1000), None);
    let mut walk = m.walk(1000);
    assert_eq!(walk.by_ref().count(), 1000);
    assert!(walk.truncated());
    let mut whole = m.walk(u64::MAX);
    whole.next();
    assert!(!whole.truncated());
}

#[test]
fn a_path_that_is_not_a_placement_path_is_refused() {
    let mut raw = graph(&[&[2], &[]]);
    raw.geometry[1].mesh.vertices = vec![[0.0; 3], [1.0, 0.0, 0.0]];
    raw.geometry[1].mesh.edges = vec![MeshEdge {
        v1: 1,
        ..Default::default()
    }];
    raw.geometry[1].mesh.faces = vec![MeshFace::default()];
    let m = Model::from_raw(raw);
    let deep = m.walk(10).map(|v| v.path().to_vec()).last().unwrap();
    let within = m.instance(deep[1]).unwrap().definition().unwrap();
    let face: FaceId = m.faces(Entities::Definition(within)).next().unwrap();
    assert_eq!(m.effective_material(face, &deep).unwrap(), None);
    for wrong in [&deep[..1], &deep[1..], &[]] {
        assert_eq!(
            m.effective_material(face, wrong).unwrap_err().kind(),
            ErrorKind::NoSuchEntity
        );
    }
}

/// D3's rules for what resolves to nothing.
#[test]
fn a_dangling_reference_reads_as_none_and_the_default_layer() {
    let mut raw = graph(&[&[]]);
    let root = raw.geometry.last_mut().unwrap();
    root.placed[0].material = 9;
    root.placed[0].layer = 9;
    root.placed.push(place(77, 2));
    let m = Model::from_raw(raw);
    let ids: Vec<_> = m.instances(Entities::Root).collect();
    assert_eq!(m.instance(ids[0]).unwrap().material(), None);
    assert_eq!(m.instance(ids[0]).unwrap().layer(), m.default_layer());
    assert_eq!(m.instance(ids[1]).unwrap().definition(), None);
    assert_eq!(m.instance(ids[1]).unwrap().name(), "");
    // A model with no layers still has its default layer.
    let default = m.layer(m.default_layer()).unwrap();
    assert_eq!(default.name(), "Layer0");
    assert!(default.visible());
}

#[test]
fn inches_of_a_placement_are_the_stored_ones() {
    let raw = graph(&[&[]]);
    let m = Model::from_raw(raw);
    let id = m.instances(Entities::Root).next().unwrap();
    assert_eq!(m.instance(id).unwrap().transform().0[9], 1.0);
    assert_eq!(skpwright::INCHES_PER_METER, INCH);
}

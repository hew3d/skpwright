//! Models and edit sequences whose cost grows faster than their size. Each
//! takes over ten seconds in a release build with a quadratic pass in it and
//! a second or two at most without one. Only the work named by the test is
//! timed; its setup is not.
//!
//! Run a group alone, in release: an ignored test can take a minute.

#![cfg(feature = "unstable")]
// The public values are non-exhaustive without `unstable`, so they are made
// as a caller makes them, one field at a time.
#![allow(clippy::field_reassign_with_default)]

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use skpwright::*;

/// Far above the linear cost of any of these on a loaded machine, and far
/// below the quadratic one.
const LIMIT: Duration = Duration::from_secs(5);

/// Every test takes this first, so that one test at a time builds its input
/// and runs its timed part. A test that panics poisons it; the next takes
/// the lock anyway, so one failure does not cascade.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn timed<T>(f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = f();
    let took = start.elapsed();
    println!("took {took:?}");
    assert!(took < LIMIT, "took {took:?}");
    out
}

/// As [`timed`], for a loop that gives up as soon as the limit passes.
fn within(n: usize, mut f: impl FnMut(usize)) {
    let start = Instant::now();
    for k in 0..n {
        f(k);
        if k % 64 == 0 {
            assert!(start.elapsed() < LIMIT, "the limit passed at {k} of {n}");
        }
    }
    println!("took {:?}", start.elapsed());
    assert!(start.elapsed() < LIMIT, "took {:?}", start.elapsed());
}

/// A name long enough that comparing two that differ at the end costs.
fn long(k: usize) -> String {
    format!("{}{k:06}", "n".repeat(1000))
}

fn square(m: &mut Model, within: Entities, x: f64) -> FaceId {
    let corners = [
        [x, 0.0, 0.0],
        [x + 40.0, 0.0, 0.0],
        [x + 40.0, 40.0, 0.0],
        [x, 40.0, 0.0],
    ];
    m.add_face(within, &corners, &[]).expect("a face")
}

fn step(k: usize) -> Transform {
    Transform::translation([80.0 * k as f64, 0.0, 0.0])
}

fn write(m: &Model, release: Release) -> Vec<u8> {
    let options = WriteOptions::new().release(release).unchecked();
    m.to_bytes(&options).expect("writing").bytes
}

mod views {
    use super::*;

    /// `count` guide points painted with the last of `materials` materials,
    /// on the last of `layers` layers.
    fn painted(count: usize, materials: usize, layers: usize) -> Model {
        let mut m = Model::new();
        m.add_material("m", Color::new(1, 2, 3, 255))
            .expect("a material");
        m.add_layer("l").expect("a layer");
        m.add_guide_point(Entities::Root, [0.0; 3])
            .expect("a point");
        let mut raw = m.into_raw();
        let slot = raw.material_links[0].0;
        for k in 1..materials {
            raw.materials.push(raw.materials[0].clone());
            raw.material_links.push((slot + k as u16, k));
        }
        let layer = raw.layer_links.last().copied().expect("the layer's link");
        for k in 1..layers {
            raw.layers.push(raw.layers[layer.1].clone());
            raw.layer_links.push((layer.0 + k as u16, layer.1 + k));
        }
        let mut point = raw.geometry[0].guide_points[0].clone();
        point.material = Some(slot + (materials - 1) as u16);
        point.layer = layer.0 + (layers - 1) as u16;
        raw.geometry[0].guide_points = vec![point; count];
        Model::from_raw(raw)
    }

    #[test]
    fn the_material_of_each_of_many_entities() {
        let _serial = serial();
        let m = painted(1_000_000, 60_000, 1);
        let last = m.materials().last();
        within_each(&m, |point| assert_eq!(point.material(), last));
    }

    #[test]
    fn the_layer_of_each_of_many_entities() {
        let _serial = serial();
        let m = painted(1_000_000, 1, 60_000);
        let last = m.layers().last().expect("a layer");
        within_each(&m, |point| assert_eq!(point.layer(), last));
    }

    fn within_each(m: &Model, mut f: impl FnMut(GuidePointRef<'_>)) {
        let ids: Vec<GuidePointId> = m.guide_points(Entities::Root).collect();
        within(ids.len(), |k| f(m.guide_point(ids[k]).expect("the point")));
    }

    fn folders(count: usize) -> Model {
        let mut m = Model::new();
        m.add_layer_folder("F", None).expect("a folder");
        let mut raw = m.into_raw();
        let folder = raw.features.layer_folders[0].clone();
        raw.features.layer_folders = vec![folder; count];
        Model::from_raw(raw)
    }

    #[test]
    fn the_folders_in_each_of_many_folders() {
        let _serial = serial();
        let m = folders(45_000);
        let ids: Vec<LayerFolderId> = m.layer_folders().collect();
        within(ids.len(), |k| {
            let folder = m.layer_folder(ids[k]).expect("the folder");
            assert!(folder.folders().is_empty());
        });
    }

    #[test]
    fn the_folder_of_each_of_many_layers() {
        let _serial = serial();
        let mut m = folders(60_000);
        m.add_layer("l").expect("a layer");
        let mut raw = m.into_raw();
        let at = raw.layers.len() - 1;
        let (slot, _) = raw.layer_links.last().copied().expect("the layer's link");
        for k in 1..60_000 {
            raw.layers.push(raw.layers[at].clone());
            raw.layer_links.push((slot + k as u16, at + k));
        }
        let m = Model::from_raw(raw);
        let ids: Vec<LayerId> = m.layers().collect();
        within(ids.len(), |k| {
            assert_eq!(m.layer(ids[k]).expect("the layer").folder(), None);
        });
    }

    #[test]
    fn the_physical_properties_of_each_of_many_materials() {
        let _serial = serial();
        const N: usize = 120_000;
        let mut m = Model::new();
        let first = m
            .add_material("m", Color::new(1, 2, 3, 255))
            .expect("a material");
        m.material_mut(first)
            .expect("the material")
            .set_pbr(Some(Default::default()))
            .expect("properties");
        let mut raw = m.into_raw();
        let pbr = raw.features.material_pbr[0].1.clone();
        for k in 1..N {
            raw.materials.push(raw.materials[0].clone());
            raw.features.material_pbr.push((k, pbr.clone()));
        }
        let m = Model::from_raw(raw);
        let ids: Vec<MaterialId> = m.materials().collect();
        within(ids.len(), |k| {
            assert!(m.material(ids[k]).expect("the material").pbr().is_some());
        });
    }

    #[test]
    fn the_style_of_each_of_many_scenes() {
        let _serial = serial();
        const N: usize = 38_000;
        let mut m = Model::new();
        m.add_style("s", Default::default()).expect("a style");
        m.add_scene("s").expect("a scene");
        let mut raw = m.into_raw();
        let style = raw.styles.last().cloned().expect("the style");
        let scene = raw.scenes[0].clone();
        raw.styles.pop();
        raw.scenes.clear();
        for k in 0..N {
            let mut s = style.clone();
            s.name = long(k)[900..].to_string();
            let mut page = scene.clone();
            page.style = Some(s.name.clone());
            raw.styles.push(s);
            raw.scenes.push(page);
        }
        let m = Model::from_raw(raw);
        let ids: Vec<SceneId> = m.scenes().collect();
        within(ids.len(), |k| {
            assert!(m.scene(ids[k]).expect("the scene").style().is_some());
        });
    }
}

mod edits {
    use super::*;

    #[test]
    fn materials_with_long_names() {
        let _serial = serial();
        let mut m = Model::new();
        within(40_000, |k| {
            m.add_material(&long(k), Color::new(1, 2, 3, 255))
                .expect("a material");
        });
        assert_eq!(m.materials().count(), 40_000);
    }

    #[test]
    fn layers_with_long_names() {
        let _serial = serial();
        let mut m = Model::new();
        within(40_000, |k| {
            m.add_layer(&long(k)).expect("a layer");
        });
        assert_eq!(m.layers().count(), 40_001);
    }

    #[test]
    fn scenes_with_long_names() {
        let _serial = serial();
        let mut m = Model::new();
        within(24_000, |k| {
            m.add_scene(&long(k)).expect("a scene");
        });
        assert_eq!(m.scenes().count(), 24_000);
    }

    #[test]
    fn hatch_patterns_with_long_names() {
        let _serial = serial();
        let mut m = Model::new();
        within(40_000, |k| {
            let mut pattern = HatchPattern::default();
            pattern.name = long(k);
            m.add_hatch_pattern(pattern).expect("a pattern");
        });
        assert_eq!(m.hatch_patterns().count(), 40_000);
    }

    #[test]
    fn environments_added_one_at_a_time() {
        let _serial = serial();
        let mut m = Model::new();
        within(22_000, |k| {
            let mut environment = Environment::default();
            environment.name = format!("E{k}");
            m.add_environment(environment).expect("an environment");
        });
        assert_eq!(m.environments().count(), 22_000);
    }

    #[test]
    fn definitions_renamed_one_at_a_time() {
        let _serial = serial();
        const N: usize = 30_000;
        let mut m = Model::new();
        let ids: Vec<DefinitionId> = (0..N)
            .map(|k| {
                let d = m
                    .add_definition(&format!("D{k}"), DefinitionKind::Component)
                    .expect("a definition");
                m.add_instance(Entities::Root, d, step(k))
                    .expect("a placement");
                d
            })
            .collect();
        within(N, |k| {
            m.definition_mut(ids[k])
                .expect("the definition")
                .set_name(&format!("R{k}"))
                .expect("renamed");
        });
        assert_eq!(m.definition(ids[N - 1]).expect("it").name(), "R29999");
    }

    #[test]
    fn section_planes_added_one_at_a_time() {
        let _serial = serial();
        let mut m = Model::new();
        within(40_000, |k| {
            m.add_section_plane(Entities::Root, [0.0, 0.0, 1.0, -(k as f64)])
                .expect("a section");
        });
        assert_eq!(m.section_planes(Entities::Root).count(), 40_000);
    }

    /// Entities that already have a material and a layer are given others.
    #[test]
    fn many_entities_painted_again_one_at_a_time() {
        let _serial = serial();
        const MATERIALS: usize = 10_000;
        const N: usize = 40_000;
        let mut m = Model::new();
        let color = Color::new(1, 2, 3, 255);
        let held: Vec<(MaterialId, LayerId)> = (0..MATERIALS)
            .map(|k| {
                let material = m.add_material(&format!("m{k}"), color);
                let layer = m.add_layer(&format!("l{k}"));
                (material.expect("a material"), layer.expect("a layer"))
            })
            .collect();
        let faces: Vec<FaceId> = (0..N)
            .map(|k| square(&mut m, Entities::Root, 80.0 * k as f64))
            .collect();
        within(2 * N, |k| {
            let (material, layer) = held[(k + k / N) % MATERIALS];
            let mut face = m.face_mut(faces[k % N]).expect("the face");
            face.set_front_material(Some(material)).expect("painted");
            face.set_layer(layer).expect("moved");
        });
        let last = m.face(faces[N - 1]).expect("the face");
        assert_eq!(last.front_material(), Some(held[0].0));
        assert_eq!(last.layer(), held[0].1);
    }

    /// Placements in a definition that is itself placed, in a model of many
    /// procedures.
    #[test]
    fn placements_beside_many_procedures() {
        let _serial = serial();
        const N: usize = 60_000;
        let mut m = Model::new();
        let define = |m: &mut Model, k: usize| {
            m.add_definition(&format!("D{k}"), DefinitionKind::Component)
                .expect("a definition")
        };
        for k in 0..N {
            let d = define(&mut m, k);
            m.add_procedure(d, ProcedureData::default())
                .expect("a procedure");
        }
        let (outer, inner) = (define(&mut m, N), define(&mut m, N + 1));
        m.add_instance(Entities::Root, outer, step(0))
            .expect("a placement");
        within(N, |k| {
            m.add_instance(Entities::Definition(outer), inner, step(k))
                .expect("a placement");
        });
        assert_eq!(m.instances(Entities::Definition(outer)).count(), N);
    }

    #[test]
    fn layer_folders_added_one_at_a_time() {
        let _serial = serial();
        let mut m = Model::new();
        within(100_000, |k| {
            m.add_layer_folder(&format!("F{k}"), None)
                .expect("a folder");
        });
        assert_eq!(m.layer_folders().count(), 100_000);
    }

    /// Each face is added to a container whose faces already hold
    /// attributes.
    #[test]
    fn faces_added_and_given_attributes_one_at_a_time() {
        let _serial = serial();
        const N: usize = 20_000;
        let mut m = Model::new();
        let mut d = Dictionary::new("d");
        d.entries = vec![("k".to_string(), Value::Int(1))];
        within(N, |k| {
            let face = square(&mut m, Entities::Root, 80.0 * k as f64);
            m.set_attributes(OwnerId::Face(face), vec![d.clone()])
                .expect("dictionaries");
        });
        assert_eq!(m.faces(Entities::Root).count(), N);
    }

    /// Each definition places the one before, so the search for a cycle
    /// walks every definition below.
    #[test]
    fn a_chain_of_definitions_built_from_its_end() {
        let _serial = serial();
        const N: usize = 20_000;
        let mut m = Model::new();
        let mut held = m
            .add_definition("D", DefinitionKind::Component)
            .expect("a definition");
        within(N, |k| {
            let d = m
                .add_definition(&format!("D{k}"), DefinitionKind::Component)
                .expect("a definition");
            m.add_instance(Entities::Definition(d), held, step(1))
                .expect("a placement");
            held = d;
        });
        assert_eq!(m.definitions().count(), N + 1);
    }

    /// A chain of definitions, each placing the one before; the last is
    /// first in the list.
    fn chain(m: &mut Model, name: &str, count: usize) -> Vec<DefinitionId> {
        let mut held: Vec<DefinitionId> = Vec::with_capacity(count);
        for k in 0..count {
            let d = m
                .add_definition(&format!("{name}{k}"), DefinitionKind::Component)
                .expect("a definition");
            if let Some(&below) = held.last() {
                m.add_instance(Entities::Definition(d), below, step(1))
                    .expect("a placement");
            }
            held.push(d);
        }
        held.reverse();
        held
    }

    /// Placements of the top of a long chain in a definition that is placed
    /// itself: each is checked for a cycle.
    #[test]
    fn placements_of_a_long_chain_in_a_placed_definition() {
        let _serial = serial();
        const N: usize = 20_000;
        let mut m = Model::new();
        let top = chain(&mut m, "D", N)[0];
        let outer = m
            .add_definition("outer", DefinitionKind::Component)
            .expect("a definition");
        m.add_instance(Entities::Root, outer, step(0))
            .expect("a placement");
        within(N, |k| {
            m.add_instance(Entities::Definition(outer), top, step(k))
                .expect("a placement");
        });
        assert_eq!(m.instances(Entities::Definition(outer)).count(), N);
        let refused = m.add_instance(Entities::Definition(top), outer, step(0));
        assert_eq!(refused.unwrap_err().kind(), ErrorKind::InvalidModel);
    }

    /// One placement given the top of a long chain and an empty definition
    /// in turn.
    #[test]
    fn a_placement_given_a_long_chain_again_and_again() {
        let _serial = serial();
        const N: usize = 30_000;
        let mut m = Model::new();
        let top = chain(&mut m, "D", N)[0];
        let mut define = |name| {
            m.add_definition(name, DefinitionKind::Component)
                .expect("a definition")
        };
        let (empty, outer) = (define("empty"), define("outer"));
        m.add_instance(Entities::Root, outer, step(0))
            .expect("a placement");
        let placed = m
            .add_instance(Entities::Definition(outer), empty, step(0))
            .expect("a placement");
        within(N, |k| {
            m.instance_mut(placed)
                .expect("the placement")
                .set_definition(if k % 2 == 0 { top } else { empty })
                .expect("placed");
        });
        let held = m.instance(placed).expect("the placement").definition();
        assert_eq!(held, Some(empty));
    }

    /// Two chains, the first from its top down placing the second from its
    /// end up.
    #[test]
    fn placements_from_one_long_chain_to_another() {
        let _serial = serial();
        const N: usize = 14_000;
        let mut m = Model::new();
        let below = chain(&mut m, "B", N);
        let above = chain(&mut m, "A", N);
        within(N, |k| {
            m.add_instance(Entities::Definition(above[k]), below[N - 1 - k], step(k))
                .expect("a placement");
        });
        let refused = m.add_instance(Entities::Definition(below[N - 1]), above[0], step(0));
        assert_eq!(refused.unwrap_err().kind(), ErrorKind::InvalidModel);
    }

    /// A model of `count` definitions, the last of which holds a circle of
    /// as many edges.
    fn beside_many_definitions(count: usize) -> (Model, Entities, Vec<EdgeId>) {
        let mut m = Model::new();
        let mut last = None;
        for k in 0..count {
            let d = m.add_definition(&format!("D{k}"), DefinitionKind::Component);
            last = d.ok();
        }
        let within = Entities::Definition(last.expect("a definition"));
        let points: Vec<[f64; 3]> = (0..count)
            .map(|k| {
                let a = std::f64::consts::TAU * k as f64 / count as f64;
                [1.0e4 * a.cos(), 1.0e4 * a.sin(), 0.0]
            })
            .collect();
        m.add_face(within, &points, &[]).expect("a face");
        let edges: Vec<EdgeId> = m.edges(within).collect();
        let mut arc = CurveArc::default();
        arc.x_axis = [1.0, 0.0, 0.0];
        arc.y_axis = [0.0, 1.0, 0.0];
        arc.normal = [0.0, 0.0, 1.0];
        arc.radius = 1.0e4;
        arc.end_rad = std::f64::consts::TAU;
        m.add_curve(within, &edges, Some(arc)).expect("a curve");
        (m, within, edges)
    }

    fn middle(edge: EdgeId) -> Anchor {
        Anchor::EdgeMidpoint {
            entity: EntityId::Edge(edge),
            path: vec![],
        }
    }

    #[test]
    fn many_texts_attached_elsewhere_one_at_a_time() {
        let _serial = serial();
        const N: usize = 20_000;
        let (mut m, holder, edges) = beside_many_definitions(N);
        m.add_text(holder, "t", middle(edges[0]), Default::default())
            .expect("a text");
        let mut raw = m.into_raw();
        raw.texts = vec![raw.texts[0].clone(); N];
        let mut m = Model::from_raw(raw);
        let ids: Vec<TextId> = m.texts(holder).collect();
        let edges: Vec<EdgeId> = m.edges(holder).collect();
        within(N, |k| {
            let mut text = m.text_mut(ids[k]).expect("the text");
            text.set_anchor(middle(edges[N - 1 - k])).expect("attached");
            text.set_content("u").expect("written");
        });
        let held = m.text(ids[1]).expect("the text").anchor();
        assert_eq!(held, middle(edges[N - 2]));
    }

    #[test]
    fn many_dimensions_measured_elsewhere_one_at_a_time() {
        let _serial = serial();
        const N: usize = 20_000;
        let (mut m, holder, edges) = beside_many_definitions(N);
        let [from, to] = [0, 1].map(|k| middle(edges[k]));
        m.add_dimension(holder, from, to, Default::default())
            .expect("a dimension");
        m.add_radial_dimension(holder, edges[0], Default::default())
            .expect("a dimension");
        let mut raw = m.into_raw();
        raw.dimensions = vec![raw.dimensions[0].clone(); N];
        raw.radial_dimensions = vec![raw.radial_dimensions[0].clone(); N];
        let mut m = Model::from_raw(raw);
        let ids: Vec<DimensionId> = m.dimensions(holder).collect();
        let radial: Vec<RadialDimensionId> = m.radial_dimensions(holder).collect();
        let edges: Vec<EdgeId> = m.edges(holder).collect();
        within(N, |k| {
            let edge = edges[N - 1 - k];
            let mut held = m.dimension_mut(ids[k]).expect("the dimension");
            held.set_start(middle(edge)).expect("attached");
            held.set_end(middle(edges[k])).expect("attached");
            let mut held = m.radial_dimension_mut(radial[k]).expect("the dimension");
            held.set_edge(edge).expect("attached");
        });
        let held = m.radial_dimension(radial[1]).expect("the dimension").edge();
        assert_eq!(held, Some(edges[N - 2]));
    }

    /// A model with `count` materials and as many layers beside the default
    /// one.
    fn with_materials(count: usize) -> (Model, Vec<(MaterialId, LayerId)>) {
        let mut m = Model::new();
        let color = Color::new(1, 2, 3, 255);
        let held = (0..count)
            .map(|k| {
                let material = m.add_material(&format!("m{k}"), color);
                let layer = m.add_layer(&format!("l{k}"));
                (material.expect("a material"), layer.expect("a layer"))
            })
            .collect();
        (m, held)
    }

    fn painted_square(m: &mut Model, x: f64, material: MaterialId, layer: LayerId) {
        let face = square(m, Entities::Root, x);
        let mut face = m.face_mut(face).expect("the face");
        face.set_front_material(Some(material)).expect("painted");
        face.set_layer(layer).expect("moved");
    }

    #[test]
    fn faces_added_and_painted_one_at_a_time() {
        let _serial = serial();
        const N: usize = 20_000;
        let (mut m, held) = with_materials(N);
        within(N, |k| {
            let (material, layer) = held[k];
            painted_square(&mut m, 80.0 * k as f64, material, layer);
        });
        assert_eq!(m.faces(Entities::Root).count(), N);
    }

    /// Painting faces as they are added costs the same however many
    /// materials and layers the model has. Both runs are timed here, so the
    /// ratio does not depend on the machine.
    #[test]
    fn faces_painted_among_many_materials_cost_as_among_one() {
        let _serial = serial();
        const N: usize = 5_000;
        // The least of a few runs: what else the machine does only adds.
        let least = |count: usize| {
            let run = || {
                let (mut m, held) = with_materials(count);
                let start = Instant::now();
                for k in 0..N {
                    let (material, layer) = held[k % count];
                    painted_square(&mut m, 80.0 * k as f64, material, layer);
                }
                start.elapsed()
            };
            (0..5).map(|_| run()).min().expect("a run")
        };
        let (one, many) = (least(1), least(N));
        println!("took {one:?} among one, {many:?} among {N}");
        assert!(many < one * 20, "{many:?} against {one:?}");
    }

    /// Every other kind that has a material or a layer, painted as it is
    /// added.
    #[test]
    fn entities_added_and_painted_one_at_a_time() {
        let _serial = serial();
        const N: usize = 12_000;
        let (mut m, held) = with_materials(N);
        let free = || Anchor::Point([0.0; 3]);
        within(N, |k| {
            let (material, layer) = held[k];
            let (x, root) = (80.0 * k as f64, Entities::Root);
            let d = m.add_definition(&format!("D{k}"), DefinitionKind::Component);
            let placed = m.add_instance(root, d.expect("a definition"), step(k));
            let mut placed = m
                .instance_mut(placed.expect("a placement"))
                .expect("the placement");
            placed.set_material(Some(material)).expect("painted");
            placed.set_layer(layer).expect("moved");
            let mut data = GuideData::default();
            (data.material, data.layer) = (Some(material), Some(layer));
            m.add_guide(root, [x, 0.0, 0.0], [1.0, 0.0, 0.0], data)
                .expect("a guide");
            let mut data = TextData::default();
            (data.material, data.layer) = (Some(material), Some(layer));
            m.add_text(root, "t", free(), data).expect("a text");
            let mut data = DimensionData::default();
            (data.material, data.layer) = (Some(material), Some(layer));
            m.add_dimension(root, free(), free(), data)
                .expect("a dimension");
        });
        assert_eq!(m.texts(Entities::Root).count(), N);
    }

    /// Entities that share an id are each looked for among all of them.
    #[test]
    fn many_hidden_entities_of_one_persistent_id() {
        let _serial = serial();
        const N: usize = 80_000;
        let mut m = Model::new();
        m.add_guide_point(Entities::Root, [0.0; 3])
            .expect("a point");
        let scene = m.add_scene("s").expect("a scene");
        let mut raw = m.into_raw();
        let point = raw.geometry[0].guide_points[0].clone();
        raw.geometry[0].guide_points = vec![point; N];
        let mut m = Model::from_raw(raw);
        let ids: Vec<EntityId> = m
            .guide_points(Entities::Root)
            .map(EntityId::GuidePoint)
            .collect();
        timed(|| {
            m.scene_mut(scene)
                .expect("the scene")
                .set_hidden_entities(Some(&ids))
                .expect("hidden");
        });
        let held = m.scene(scene).expect("the scene").hidden_entities();
        assert_eq!(held.len(), N);
    }

    #[test]
    fn procedures_added_one_at_a_time() {
        let _serial = serial();
        const N: usize = 180_000;
        let mut m = Model::new();
        let ids: Vec<DefinitionId> = (0..N)
            .map(|k| {
                m.add_definition(&format!("D{k}"), DefinitionKind::Component)
                    .expect("a definition")
            })
            .collect();
        within(N, |k| {
            m.add_procedure(ids[k], ProcedureData::default())
                .expect("a procedure");
        });
    }
}

mod writers {
    use super::*;

    #[test]
    fn many_definitions_as_a_stream_file() {
        let _serial = serial();
        const N: usize = 100_000;
        let mut m = Model::new();
        for k in 0..N {
            m.add_definition(&format!("D{k}"), DefinitionKind::Component)
                .expect("a definition");
        }
        let bytes = timed(|| write(&m, Release::R2017));
        let read = Model::parse(&bytes).expect("reads");
        assert_eq!(read.definitions().count(), N);
    }

    #[test]
    fn many_layers_as_an_archive_file() {
        let _serial = serial();
        const N: usize = 60_000;
        let mut m = Model::new();
        m.add_layer("l").expect("a layer");
        let mut raw = m.into_raw();
        let at = raw.layers.len() - 1;
        let (slot, _) = raw.layer_links.last().copied().expect("the layer's link");
        for k in 1..N {
            let mut layer = raw.layers[at].clone();
            layer.name = format!("{}{k:06}", "l".repeat(300));
            raw.layers.push(layer);
            raw.layer_links.push((slot + k as u16, at + k));
        }
        let m = Model::from_raw(raw);
        let bytes = timed(|| write(&m, Release::LATEST));
        assert!(bytes.len() > N);
    }

    /// `count` dimensions, each anchored through the last of as many
    /// placements.
    fn anchored_by_path(count: usize) -> Model {
        let mut m = Model::new();
        let d = m
            .add_definition("D", DefinitionKind::Component)
            .expect("a definition");
        square(&mut m, Entities::Definition(d), 0.0);
        let edge = m.edges(Entities::Definition(d)).next().expect("an edge");
        let last = (0..count)
            .map(|k| {
                m.add_instance(Entities::Root, d, step(k))
                    .expect("a placement")
            })
            .last()
            .expect("placements");
        let anchor = Anchor::EdgeMidpoint {
            entity: EntityId::Edge(edge),
            path: vec![last],
        };
        let free = Anchor::Point([0.0, 90.0, 0.0]);
        m.add_dimension(Entities::Root, anchor, free, Default::default())
            .expect("a dimension");
        let mut raw = m.into_raw();
        raw.dimensions = vec![raw.dimensions[0].clone(); count];
        Model::from_raw(raw)
    }

    #[test]
    fn many_anchor_paths_as_a_stream_file() {
        let _serial = serial();
        let m = anchored_by_path(75_000);
        let bytes = timed(|| write(&m, Release::R2017));
        let read = Model::parse(&bytes).expect("reads");
        assert_eq!(read.dimensions(Entities::Root).count(), 75_000);
    }

    #[test]
    fn many_anchor_paths_as_an_archive_file() {
        let _serial = serial();
        let m = anchored_by_path(75_000);
        let bytes = timed(|| write(&m, Release::LATEST));
        assert!(!bytes.is_empty());
    }

    /// `count` definitions that each place one hub of as many more, and
    /// hold a text on an edge below the hub, without a path.
    fn anchored_below_a_hub(count: usize) -> Model {
        let mut m = Model::new();
        let define = |m: &mut Model, name: String| {
            m.add_definition(&name, DefinitionKind::Component)
                .expect("a definition")
        };
        let hub = define(&mut m, "hub".into());
        let edges: Vec<u32> = (0..count)
            .map(|k| {
                let d = define(&mut m, format!("held {k}"));
                let within = Entities::Definition(d);
                let edge = m.add_edge(within, [0.0; 3], [1.0, 0.0, 0.0]);
                m.add_instance(Entities::Definition(hub), d, step(k))
                    .expect("a placement");
                let edge = m.edge(edge.expect("an edge")).expect("the edge");
                edge.persistent_id()
            })
            .collect();
        for k in 0..count {
            let d = define(&mut m, format!("owner {k}"));
            let within = Entities::Definition(d);
            for (within, d) in [(within, hub), (Entities::Root, d)] {
                m.add_instance(within, d, step(k)).expect("a placement");
            }
            let free = Anchor::Point([0.0; 3]);
            m.add_text(within, "t", free, Default::default())
                .expect("a text");
        }
        let mut raw = m.into_raw();
        for (text, edge) in raw.texts.iter_mut().zip(edges) {
            text.anchor.kind = 4;
            text.anchor.entity = Some(edge);
        }
        Model::from_raw(raw)
    }

    #[test]
    fn many_owners_of_anchors_below_a_hub() {
        let _serial = serial();
        let m = anchored_below_a_hub(8_000);
        for release in [Release::R2017, Release::LATEST] {
            let bytes = timed(|| write(&m, release));
            assert!(!bytes.is_empty());
        }
    }

    #[test]
    fn many_scenes_and_styles_as_a_stream_file() {
        let _serial = serial();
        const N: usize = 40_000;
        let mut m = Model::new();
        m.add_style("s", Default::default()).expect("a style");
        let scene = m.add_scene("p").expect("a scene");
        m.scene_mut(scene)
            .expect("the scene")
            .set_transition_s(Some(1.0))
            .expect("a time");
        let mut raw = m.into_raw();
        let style = raw.styles.pop().expect("the style");
        let page = raw.scenes.pop().expect("the scene");
        let extras = raw.features.scene_pages[0].1.clone();
        raw.features.scene_pages.clear();
        for k in 0..N {
            let mut s = style.clone();
            s.name = format!("s{k}");
            let mut p = page.clone();
            p.name = format!("p{k}");
            p.style = Some(s.name.clone());
            p.saved = SceneProperties(SceneProperties::STYLE_AND_FOG);
            raw.styles.push(s);
            raw.scenes.push(p);
            raw.features.scene_pages.push((k, extras.clone()));
        }
        let m = Model::from_raw(raw);
        let bytes = timed(|| write(&m, Release::R2017));
        assert!(bytes.len() > N);
    }

    /// Dimensions anchored on the last vertex of a container of many: the
    /// archive writer looks for it to bound the container.
    #[test]
    fn many_dimensions_on_vertices_as_an_archive_file() {
        let _serial = serial();
        const FACES: usize = 100_000;
        let mut m = Model::new();
        for k in 0..FACES {
            square(&mut m, Entities::Root, 80.0 * k as f64);
        }
        let vertex = m.vertices(Entities::Root).last().expect("a vertex");
        let anchor = Anchor::Vertex {
            entity: EntityId::Vertex(vertex),
            path: vec![],
        };
        let free = Anchor::Point([0.0, 90.0, 0.0]);
        m.add_dimension(Entities::Root, anchor, free, Default::default())
            .expect("a dimension");
        let mut raw = m.into_raw();
        raw.dimensions = vec![raw.dimensions[0].clone(); 100_000];
        let m = Model::from_raw(raw);
        let bytes = timed(|| write(&m, Release::LATEST));
        assert!(!bytes.is_empty());
    }

    /// Radial dimensions of the last edge of a curve of many.
    #[test]
    fn many_radial_dimensions_as_an_archive_file() {
        let _serial = serial();
        const EDGES: usize = 200_000;
        let points: Vec<[f64; 3]> = (0..EDGES)
            .map(|k| {
                let a = std::f64::consts::TAU * k as f64 / EDGES as f64;
                [1.0e5 * a.cos(), 1.0e5 * a.sin(), 0.0]
            })
            .collect();
        let mut m = Model::new();
        m.add_face(Entities::Root, &points, &[]).expect("a face");
        let edges: Vec<EdgeId> = m.edges(Entities::Root).collect();
        let mut arc = CurveArc::default();
        arc.x_axis = [1.0, 0.0, 0.0];
        arc.y_axis = [0.0, 1.0, 0.0];
        arc.normal = [0.0, 0.0, 1.0];
        arc.radius = 1.0e5;
        arc.end_rad = std::f64::consts::TAU;
        m.add_curve(Entities::Root, &edges, Some(arc))
            .expect("a curve");
        m.add_radial_dimension(Entities::Root, edges[EDGES - 1], Default::default())
            .expect("a dimension");
        let mut raw = m.into_raw();
        raw.radial_dimensions = vec![raw.radial_dimensions[0].clone(); 150_000];
        let m = Model::from_raw(raw);
        let bytes = timed(|| write(&m, Release::LATEST));
        assert!(!bytes.is_empty());
    }

    /// Definitions that hold a square each, and guide lines, all in the
    /// model's own entities.
    fn definitions_and_guides(definitions: usize, guides: usize) -> Model {
        let mut m = Model::new();
        for k in 0..definitions {
            let d = m
                .add_definition(&format!("D{k}"), DefinitionKind::Component)
                .expect("a definition");
            square(&mut m, Entities::Definition(d), 0.0);
            m.add_instance(Entities::Root, d, step(k))
                .expect("a placement");
        }
        m.add_guide(
            Entities::Root,
            [0.0; 3],
            [1.0, 0.0, 0.0],
            Default::default(),
        )
        .expect("a guide");
        let mut raw = m.into_raw();
        raw.guides = vec![raw.guides[0].clone(); guides];
        Model::from_raw(raw)
    }

    /// Each definition's entities are picked out of the whole list of
    /// guides, so a pass over that list for each of them costs their
    /// product. The write is linear: definitions and guides together cost
    /// what they cost apart. All three are timed here, so the ratio does not
    /// depend on the machine.
    fn definitions_and_guides_cost_as_apart(release: Release) {
        let _serial = serial();
        const DEFINITIONS: usize = 5_000;
        const GUIDES: usize = 200_000;
        // The least of a few runs: what else the machine does only adds.
        let least = |definitions: usize, guides: usize| {
            let m = definitions_and_guides(definitions, guides);
            let run = || {
                let start = Instant::now();
                let bytes = write(&m, release);
                let took = start.elapsed();
                assert!(!bytes.is_empty());
                took
            };
            (0..3).map(|_| run()).min().expect("a run")
        };
        let apart = least(DEFINITIONS, 1) + least(1, GUIDES);
        let together = least(DEFINITIONS, GUIDES);
        println!("took {together:?} together, {apart:?} apart");
        assert!(together < apart * 3, "{together:?} against {apart:?}");
    }

    #[test]
    fn many_definitions_and_guides_as_a_stream_file() {
        definitions_and_guides_cost_as_apart(Release::R2017);
    }

    #[test]
    fn many_definitions_and_guides_as_an_archive_file() {
        definitions_and_guides_cost_as_apart(Release::LATEST);
    }

    /// As many placements as definitions, each listed several times with a
    /// hatch pattern, in no order.
    #[test]
    fn many_placements_with_hatch_patterns_as_an_archive_file() {
        let _serial = serial();
        const N: usize = 70_000;
        let mut m = Model::new();
        for k in 0..N {
            let d = m
                .add_definition(&format!("D{k}"), DefinitionKind::Component)
                .expect("a definition");
            m.add_instance(Entities::Root, d, step(k))
                .expect("a placement");
        }
        let mut pattern = HatchPattern::default();
        pattern.name = "h".into();
        m.add_hatch_pattern(pattern).expect("a pattern");
        let mut raw = m.into_raw();
        let rows = (0..8 * N).rev().map(|k| (k % N, 0));
        raw.features.instance_hatch = rows.collect();
        let m = Model::from_raw(raw);
        let bytes = timed(|| write(&m, Release::LATEST));
        assert!(!bytes.is_empty());
    }

    fn with_procedures(count: usize) -> Model {
        let mut m = Model::new();
        for k in 0..count {
            let d = m
                .add_definition(&format!("D{k}"), DefinitionKind::Component)
                .expect("a definition");
            m.add_procedure(d, ProcedureData::default())
                .expect("a procedure");
        }
        m
    }

    #[test]
    fn many_procedures_as_a_stream_file() {
        let _serial = serial();
        let m = with_procedures(100_000);
        let bytes = timed(|| write(&m, Release::R2017));
        assert!(!bytes.is_empty());
    }

    #[test]
    fn many_procedures_as_an_archive_file() {
        let _serial = serial();
        let m = with_procedures(70_000);
        let bytes = timed(|| write(&m, Release::LATEST));
        assert!(!bytes.is_empty());
    }

    /// Layer folders that each hold a dictionary in a dictionary, as read
    /// from a file.
    fn nested_folders(count: usize) -> Model {
        let mut child = Dictionary::new("c");
        child.entries = vec![("k".to_string(), Value::Int(1))];
        let mut d = Dictionary::new("d");
        d.children = vec![child];
        let mut m = Model::new();
        let one = m.add_layer_folder("F", None).expect("a folder");
        m.set_attributes(OwnerId::LayerFolder(one), vec![d])
            .expect("dictionaries");
        let mut raw = m.into_raw();
        let folder = raw.features.layer_folders[0].clone();
        raw.features.layer_folders = (0..count)
            .map(|k| {
                let mut f = folder.clone();
                f.name = format!("F{k}");
                f
            })
            .collect();
        let held = raw.dictionaries[0].clone();
        raw.dictionaries = (0..count)
            .map(|k| {
                let mut a = held.clone();
                if let skpwright::Owner::LayerFolder(at) = &mut a.owner {
                    *at = k;
                }
                a
            })
            .collect();
        let bytes = write(&Model::from_raw(raw), Release::LATEST);
        Model::parse(&bytes).expect("reads")
    }

    /// What the read of a file of nested folder dictionaries is charged
    /// grows as the file does: eight times the folders cost about eight
    /// times the work, where a charge of folders times the tree costs 64.
    #[test]
    fn nested_folder_dictionaries_are_charged_linearly() {
        let _serial = serial();
        let [small, big] = [1000, 8000].map(|n| {
            let bytes = write(&nested_folders(n), Release::LATEST);
            skpwright::unstable::costs(&bytes).expect("reads").read.0
        });
        assert!(big < 24 * small, "{small} at 1000, {big} at 8000");
    }

    #[test]
    fn an_edit_of_a_model_with_many_nested_folder_dictionaries() {
        let _serial = serial();
        let mut m = nested_folders(52_000);
        timed(|| {
            m.add_guide_point(Entities::Root, [0.0; 3])
                .expect("a point")
        });
        assert_eq!(m.layer_folders().count(), 52_000);
    }

    #[test]
    fn many_nested_folder_dictionaries_as_an_archive_file() {
        let _serial = serial();
        let m = nested_folders(48_000);
        let bytes = timed(|| write(&m, Release::LATEST));
        assert!(!bytes.is_empty());
    }
}

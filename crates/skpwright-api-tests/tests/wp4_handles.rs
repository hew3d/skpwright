//! Handles and accessors of materials, layers, layer folders,
//! definitions, instances and images, and the placement tree (`walk`,
//! `placement_count`), on committed files.

use std::collections::HashSet;
use std::path::PathBuf;

use skpwright::{
    Behavior, Color, DefinitionId, DefinitionKind, Entities, HatchPatternId, ImageId, InstanceId,
    LayerFolderId, LayerId, MaterialId, Model, PbrMaterial, TextureRef, Transform, Visit,
};

fn corpus_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

fn read(rel: &str) -> Model {
    Model::read(corpus_root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// Every committed `.skp` that reads, by path under `corpus/`.
fn corpus_models() -> Vec<(String, Model)> {
    fn gather(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                gather(&path, out);
            } else if path.extension().is_some_and(|e| e == "skp") {
                out.push(path);
            }
        }
    }
    let mut paths = Vec::new();
    gather(&corpus_root(), &mut paths);
    paths.sort();
    let models: Vec<_> = paths
        .iter()
        .filter_map(|p| {
            let name = p.strip_prefix(corpus_root()).unwrap().display().to_string();
            Model::read(p).ok().map(|m| (name, m))
        })
        .collect();
    assert!(models.len() > 100, "{}", models.len());
    models
}

/// The model itself and each of its definitions.
fn containers(m: &Model) -> Vec<Entities> {
    std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .collect()
}

fn all_instances(m: &Model) -> Vec<InstanceId> {
    containers(m)
        .into_iter()
        .flat_map(|c| m.instances(c))
        .collect()
}

fn distinct<T: std::hash::Hash + Eq + Copy + std::fmt::Debug>(ids: &[T], what: &str) {
    let set: HashSet<T> = ids.iter().copied().collect();
    assert_eq!(set.len(), ids.len(), "{what}: handles repeat: {ids:?}");
}

#[test]
fn a_new_model_holds_the_default_layer_and_nothing_else() {
    let m = Model::new();
    let layers: Vec<LayerId> = m.layers().collect();
    assert_eq!(layers, [m.default_layer()]);
    assert_eq!(m.active_layer(), m.default_layer());
    let layer = m.layer(m.default_layer()).unwrap();
    assert_eq!(layer.name(), "Layer0");
    assert!(layer.visible());
    assert_eq!(layer.color(), Color::new(255, 84, 84, 255));
    assert_eq!(layer.line_style(), None);
    assert_eq!(layer.page_behavior(), 0);
    assert_eq!(layer.folder(), None);
    assert_eq!(m.materials().count(), 0);
    assert_eq!(m.layer_folders().count(), 0);
    assert_eq!(m.definitions().count(), 0);
    assert_eq!(m.instances(Entities::Root).count(), 0);
    assert_eq!(m.images(Entities::Root).count(), 0);
    assert_eq!(m.walk(10).count(), 0);
    assert_eq!(m.placement_count(10), Some(0));
    assert_eq!(Model::default().layers().count(), 1);
}

#[test]
fn every_committed_file_resolves_every_handle() {
    for (name, m) in corpus_models() {
        let materials: Vec<MaterialId> = m.materials().collect();
        let layers: Vec<LayerId> = m.layers().collect();
        let folders: Vec<LayerFolderId> = m.layer_folders().collect();
        let definitions: Vec<DefinitionId> = m.definitions().collect();
        distinct(&materials, &name);
        distinct(&layers, &name);
        distinct(&folders, &name);
        distinct(&definitions, &name);
        assert_eq!(definitions.len(), m.definition_count(), "{name}");
        assert!(layers.contains(&m.default_layer()), "{name}");
        assert!(layers.contains(&m.active_layer()), "{name}");

        for &id in &materials {
            let r = m.material(id).unwrap_or_else(|| panic!("{name}: {id:?}"));
            let _: &str = r.name();
            let _: Color = r.color();
            assert!(
                (0.0..=1.0).contains(&r.opacity()),
                "{name}: {}",
                r.opacity()
            );
            let _: u32 = r.colorize_type();
            let _: Option<u32> = r.jpeg_quality();
            let _: Option<Color> = r.texture_average();
            let _: Option<&PbrMaterial> = r.pbr();
            let _: Option<HatchPatternId> = r.hatch();
            match r.texture() {
                Some(t) => {
                    let _: TextureRef = t;
                    let _: (&[u8], &str, [f64; 2]) = (t.image(), t.file_name(), t.size());
                }
                None => {
                    assert_eq!(r.jpeg_quality(), None, "{name}");
                    assert!(!r.colorized(), "{name}");
                    assert_eq!(r.texture_average(), None, "{name}");
                }
            }
        }
        for &id in &layers {
            let r = m.layer(id).unwrap_or_else(|| panic!("{name}: {id:?}"));
            let _: (&str, bool, Color) = (r.name(), r.visible(), r.color());
            let _: (Option<u32>, u32) = (r.line_style(), r.page_behavior());
            if let Some(f) = r.folder() {
                assert!(m.layer_folder(f).unwrap().layers().contains(&id), "{name}");
            }
        }
        for &id in &folders {
            let r = m.layer_folder(id).unwrap();
            let _: (&str, bool, bool) = (r.name(), r.hidden(), r.hidden_on_new_pages());
            if let Some(p) = r.parent() {
                assert!(m.layer_folder(p).unwrap().folders().contains(&id), "{name}");
            }
            for child in r.folders() {
                assert_eq!(m.layer_folder(child).unwrap().parent(), Some(id), "{name}");
            }
            for layer in r.layers() {
                assert_eq!(m.layer(layer).unwrap().folder(), Some(id), "{name}");
            }
        }
        let mut placed_by: std::collections::HashMap<DefinitionId, Vec<InstanceId>> =
            Default::default();
        let instances = all_instances(&m);
        distinct(&instances, &name);
        for &id in &instances {
            let r = m.instance(id).unwrap_or_else(|| panic!("{name}: {id:?}"));
            let _: (u32, &str, Transform) = (r.persistent_id(), r.name(), r.transform());
            let _: (bool, bool, bool, bool) = (
                r.hidden(),
                r.casts_shadows(),
                r.receives_shadows(),
                r.locked(),
            );
            let _: (&str, Option<HatchPatternId>) = (r.guid(), r.hatch());
            assert!(layers.contains(&r.layer()), "{name}");
            if let Some(mat) = r.material() {
                assert!(materials.contains(&mat), "{name}");
            }
            if let Some(d) = r.definition() {
                assert!(definitions.contains(&d), "{name}");
                placed_by.entry(d).or_default().push(id);
                let kind = m.definition(d).unwrap().kind();
                assert_eq!(r.is_group(), kind == DefinitionKind::Group, "{name}");
            }
        }
        for &d in &definitions {
            let r = m.definition(d).unwrap();
            assert_eq!(r.entities(), Entities::Definition(d), "{name}");
            let _: (&str, &str, DefinitionKind) = (r.name(), r.guid(), r.kind());
            let _: (&str, &str) = (r.description(), r.source_path());
            let _: (&Behavior, u32) = (r.behavior(), r.timestamp());
            let _: (Option<&[u8]>, [f64; 3]) = (r.thumbnail(), r.point());
            let _ = r.thumbnail_camera();
            let mut got = r.instances();
            let mut want = placed_by.remove(&d).unwrap_or_default();
            got.sort();
            want.sort();
            assert_eq!(got, want, "{name}: {}", r.name());
        }
        for c in containers(&m) {
            let images: Vec<ImageId> = m.images(c).collect();
            distinct(&images, &name);
            for id in images {
                let r = m.image(id).unwrap();
                let _: (u32, Transform, [f64; 2]) = (r.persistent_id(), r.transform(), r.size());
                let _: (&[u8], bool, bool, bool) = (
                    r.image(),
                    r.hidden(),
                    r.casts_shadows(),
                    r.receives_shadows(),
                );
                assert!(layers.contains(&r.layer()), "{name}");
                if let Some(d) = r.definition() {
                    assert_eq!(m.definition(d).unwrap().kind(), DefinitionKind::Image);
                }
            }
        }
    }
}

#[test]
fn handles_are_given_in_file_order_and_are_the_same_for_the_same_bytes() {
    let bytes = std::fs::read(corpus_root().join("2017/house.skp")).unwrap();
    let a = Model::parse(&bytes).unwrap();
    let b = Model::parse(&bytes).unwrap();
    assert_eq!(
        a.materials().collect::<Vec<_>>(),
        b.materials().collect::<Vec<_>>()
    );
    assert_eq!(
        a.definitions().collect::<Vec<_>>(),
        b.definitions().collect::<Vec<_>>()
    );
    assert_eq!(all_instances(&a), all_instances(&b));
    let sorted: Vec<_> = {
        let mut v: Vec<_> = a.definitions().collect();
        v.sort();
        v
    };
    assert_eq!(sorted, a.definitions().collect::<Vec<_>>());
}

#[test]
fn a_clone_answers_the_handles_of_its_original() {
    let m = read("2017/house.skp");
    let c = m.clone();
    for id in m.materials() {
        assert_eq!(
            m.material(id).unwrap().name(),
            c.material(id).unwrap().name()
        );
    }
    for id in all_instances(&m) {
        assert_eq!(
            m.instance(id).unwrap().definition(),
            c.instance(id).unwrap().definition()
        );
    }
}

#[test]
fn a_handle_of_another_model_never_panics() {
    let big = read("2017/house.skp");
    let empty = Model::new();
    for id in big.materials() {
        assert!(empty.material(id).is_none());
    }
    for id in big.definitions() {
        assert!(empty.definition(id).is_none());
    }
    for id in all_instances(&big) {
        assert!(empty.instance(id).is_none());
    }
}

/// `KRef` is `Copy`, and what it returns borrows the model and not the
/// view.
#[test]
fn accessors_borrow_the_model_and_not_the_view() {
    let m = read("2017/box-two-materials.skp");
    let names: Vec<&str> = m
        .materials()
        .map(|id| {
            let view = m.material(id).unwrap();
            let copy = view;
            let _ = view;
            copy.name()
        })
        .collect();
    assert!(names.len() >= 2);
}

#[test]
fn the_names_and_hierarchy_of_the_component_files() {
    let m = read("2017/box-component-two-instances.skp");
    let two: Vec<_> = m
        .definitions()
        .filter(|&d| m.definition(d).unwrap().instances().len() == 2)
        .collect();
    assert_eq!(two.len(), 1);
    assert_eq!(
        m.definition(two[0]).unwrap().kind(),
        DefinitionKind::Component
    );

    let locked = read("2017/box-component-locked.skp");
    assert_eq!(
        all_instances(&locked)
            .iter()
            .filter(|&&i| locked.instance(i).unwrap().locked())
            .count(),
        1
    );
    let no_cast = read("2017/box-component-no-cast.skp");
    assert!(all_instances(&no_cast)
        .iter()
        .any(|&i| !no_cast.instance(i).unwrap().casts_shadows()));
    let no_receive = read("2017/box-component-no-receive-shadows.skp");
    assert!(all_instances(&no_receive)
        .iter()
        .any(|&i| !no_receive.instance(i).unwrap().receives_shadows()));
}

#[test]
fn a_placed_image_names_its_image_definition() {
    let m = read("2017/image.skp");
    let images: Vec<_> = m.images(Entities::Root).collect();
    assert_eq!(images.len(), 1);
    let image = m.image(images[0]).unwrap();
    let d = image.definition().unwrap();
    assert_eq!(m.definition(d).unwrap().kind(), DefinitionKind::Image);
    assert!(!image.image().is_empty());
    let [w, h] = image.size();
    assert!(w > 0.0 && h > 0.0, "{w} {h}");
}

#[test]
fn an_instance_translated_two_meters_is_translated_in_inches() {
    let m = read("2017/component-move.skp");
    let two_m = 2.0 * 39.37007874015748;
    assert!(all_instances(&m).iter().any(|&i| {
        let t = m.instance(i).unwrap().transform().0;
        (t[9..12].iter().map(|v| v * v).sum::<f64>().sqrt() - two_m).abs() < 1e-6
    }));
}

// walk

/// A visit's path, where it puts a probe point, and `recursive`.
type Expected = (Vec<InstanceId>, [f64; 3], bool);

/// The walk, restated from the accessors: depth-first in file order, no
/// descent below a definition already on the path.
fn expected_visits(m: &Model) -> Vec<Expected> {
    fn go(
        m: &Model,
        within: Entities,
        path: &mut Vec<InstanceId>,
        on_path: &mut Vec<DefinitionId>,
        outer: Transform,
        out: &mut Vec<Expected>,
    ) {
        for id in m.instances(within) {
            let r = m.instance(id).unwrap();
            let t = r.transform().then(&outer);
            let d = r.definition();
            let recursive = d.is_some_and(|d| on_path.contains(&d));
            path.push(id);
            out.push((path.clone(), t.apply([1.0, 2.0, 3.0]), recursive));
            if let (Some(d), false) = (d, recursive) {
                on_path.push(d);
                go(m, Entities::Definition(d), path, on_path, t, out);
                on_path.pop();
            }
            path.pop();
        }
    }
    let mut out = Vec::new();
    go(
        m,
        Entities::Root,
        &mut Vec::new(),
        &mut Vec::new(),
        Transform::IDENTITY,
        &mut out,
    );
    out
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter()
        .zip(b)
        .all(|(x, y)| (x - y).abs() <= 1e-9 * x.abs().max(1.0))
}

#[test]
fn walk_visits_each_placement_path_of_every_committed_file() {
    let mut deepest = 0;
    for (name, m) in corpus_models() {
        let want = expected_visits(&m);
        let mut walk = m.walk(u64::MAX);
        let got: Vec<Visit> = walk.by_ref().collect();
        assert!(!walk.truncated(), "{name}");
        assert_eq!(got.len(), want.len(), "{name}");
        for (v, (path, point, recursive)) in got.iter().zip(&want) {
            assert_eq!(v.path(), &path[..], "{name}");
            assert_eq!(v.instance(), *path.last().unwrap(), "{name}");
            assert_eq!(v.recursive(), *recursive, "{name}");
            let here = v.transform().apply([1.0, 2.0, 3.0]);
            assert!(close(here, *point), "{name}: {here:?} {point:?}");
            deepest = deepest.max(path.len());
        }
        assert_eq!(
            m.placement_count(u64::MAX),
            Some(want.len() as u64),
            "{name}"
        );
    }
    assert!(deepest >= 3, "{deepest}");
}

#[test]
fn walk_stops_at_its_limit_and_says_so() {
    let m = read("2017/nested-3-deep.skp");
    let n = m.walk(u64::MAX).count() as u64;
    assert!(n >= 3, "{n}");
    for limit in [0, 1, n - 1] {
        let mut walk = m.walk(limit);
        assert_eq!(walk.by_ref().count() as u64, limit);
        assert!(walk.truncated(), "limit {limit}");
    }
    let mut walk = m.walk(n);
    assert_eq!(walk.by_ref().count() as u64, n);
    assert!(!walk.truncated());
    assert_eq!(m.placement_count(n), Some(n));
    assert_eq!(m.placement_count(n - 1), None);
    assert_eq!(m.placement_count(0), None);
}

/// The model-wide block, on a file and on a new model.
#[test]
fn what_the_model_says_of_itself() {
    let m = read("2026/box.skp");
    assert_eq!(m.container(), skpwright::Container::Archive);
    assert_eq!(m.version(), "{26.2.0}");
    assert_eq!(m.release(), Some(skpwright::Release::R2026));
    assert_eq!(m.revision(), Some(17));
    let _: u16 = m.min_revision();
    let _: Option<&str> = m.guid();
    let _: &[skpwright::Diagnostic] = m.diagnostics();
    assert!(!m.read_in_part());
    let _: &[skpwright::SaveEntry] = m.save_history();
    let _: Vec<skpwright::Feature> = m.features_used();
    let _: (Option<&[u8]>, Option<&[u8]>) = (m.thumbnail(), m.preview());
    assert!(m.geometry_run_count() >= 1);
    let new = Model::new();
    assert_eq!(new.container(), skpwright::Container::Unknown);
    assert_eq!(new.version(), "");
    assert_eq!((new.release(), new.revision()), (None, None));
    assert_eq!(new.guid(), None);
    assert!(!new.read_in_part());

    let options = skpwright::WriteOptions::new()
        .release(skpwright::Release::R2017)
        .env(skpwright::WriteEnv::new(1_700_000_000, 7));
    let path = std::env::temp_dir().join(format!("skpwright-model-{}.skp", std::process::id()));
    let _: Vec<skpwright::Note> = m.write(&path, &options).unwrap();
    assert_eq!(
        std::fs::read(&path).unwrap(),
        m.to_bytes(&options).unwrap().bytes
    );
    std::fs::remove_file(path).unwrap();
}

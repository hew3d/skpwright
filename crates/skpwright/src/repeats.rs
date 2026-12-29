//! What both writers repeat of the entities of a model, charged before
//! either of them builds anything.
//!
//! A definition is written with the first run of its map index and with the
//! annotations, the snaps and the procedure results of that index, so
//! definitions with one map index each get all of them. A placement is
//! written with the name listed for its persistent id, so placements with
//! one id each get that name.

#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]

use std::collections::HashMap;
use std::mem::{size_of, size_of_val};

use crate::budget::Repeats;
use crate::{Carried, Dictionary, Error, GeometryRun, Owner, RawModel, Value};

/// Charge the copies the writers make of entity lists and placement names.
/// `unnumbered` says that placements without a persistent id share a name
/// too, as in a 2021+ write.
///
/// `carried` is what the write takes of the model's carried values. The
/// dictionaries of `model` are cut at the nesting limit and its arrays are
/// checked.
pub(crate) fn charge_entities(
    model: &RawModel,
    carried: &Carried,
    unnumbered: bool,
    repeats: &Repeats,
) -> Result<(), Error> {
    let mut owners: HashMap<usize, usize> = HashMap::new();
    for map in model.definitions.iter().filter_map(|d| d.map_index) {
        let n = owners.entry(map).or_default();
        *n = n.saturating_add(1);
    }
    charge_shared_lists(model, carried, &owners, repeats)?;
    charge_names(model, &owners, unnumbered, repeats)
}

/// A map index of `n` definitions is written `n` times.
fn charge_shared_lists(
    model: &RawModel,
    carried: &Carried,
    owners: &HashMap<usize, usize>,
    repeats: &Repeats,
) -> Result<(), Error> {
    // The bytes of what each shared index holds.
    let mut held: HashMap<usize, usize> = owners
        .iter()
        .filter(|&(_, &n)| n > 1)
        .map(|(&map, _)| (map, 0))
        .collect();
    if held.is_empty() {
        return Ok(());
    }
    let mut add = |map: Option<usize>, bytes: usize| {
        if let Some(sum) = map.and_then(|m| held.get_mut(&m)) {
            *sum = sum.saturating_add(bytes);
        }
    };
    // Only the first run and the first definition of an index count.
    let (first_run, first_definition) = crate::archive_build::map_indexes(model);
    let map_of_run = |r: usize| {
        let map = model.geometry.get(r)?.def_index?;
        (first_run.get(&map) == Some(&r)).then_some(map)
    };
    let map_of_definition = |d: usize| {
        let map = model.definitions.get(d)?.map_index?;
        (first_definition.get(&map) == Some(&d)).then_some(map)
    };
    for (&map, &r) in &first_run {
        // Sized only where it is shared.
        if owners.get(&map).is_some_and(|&n| n > 1) {
            add(Some(map), model.geometry.get(r).map_or(0, run_bytes));
            let images = model.geometry.get(r).map_or(0, |run| run.images.len());
            for i in 0..images {
                add(Some(map), model.image_own_or_none(r, i).name.len());
            }
        }
    }
    for g in &model.guides {
        add(g.def_index, size_of_val(g));
    }
    for t in &model.texts {
        let anchor = anchor_bytes(&t.anchor);
        let bytes = size_of_val(t).saturating_add(t.content.len());
        add(t.def_index, bytes.saturating_add(anchor));
    }
    for d in &model.dimensions {
        let anchors = anchor_bytes(&d.start).saturating_add(anchor_bytes(&d.end));
        let bytes = size_of_val(d).saturating_add(d.text_override.len());
        add(d.def_index, bytes.saturating_add(anchors));
    }
    for d in &model.radial_dimensions {
        let bytes = size_of_val(d).saturating_add(d.text_override.len());
        add(d.def_index, bytes);
    }
    for s in &model.features.snaps {
        add(s.definition.and_then(map_of_definition), size_of_val(s));
    }
    for p in &model.features.procedures {
        let map = model.definitions.get(p.definition);
        add(map.and_then(|d| d.map_index), size_of_val(&p.results[..]));
    }
    for a in &model.dictionaries {
        let map = match a.owner {
            Owner::Face(r, _)
            | Owner::Vertex(r, _)
            | Owner::Edge(r, _)
            | Owner::Curve(r, _)
            | Owner::Instance(r, _)
            | Owner::Image(r, _)
            | Owner::SectionPlane(r, _)
            | Owner::GuidePoint(r, _)
            | Owner::Polyline(r, _) => map_of_run(r),
            Owner::Guide(i) => model.guides.get(i).and_then(|x| x.def_index),
            Owner::Text(i) => model.texts.get(i).and_then(|x| x.def_index),
            Owner::Dimension(i) => model.dimensions.get(i).and_then(|x| x.def_index),
            Owner::RadialDimension(i) => model.radial_dimensions.get(i).and_then(|x| x.def_index),
            _ => None,
        };
        if map.is_some_and(|m| owners.get(&m).is_some_and(|&n| n > 1)) {
            add(map, sum(&a.dictionaries, dictionary_bytes));
            for i in 0..a.dictionaries.len() {
                let block = carried.nested_block(a.owner, i);
                add(map, block.map_or(0, |b| b.payload.len()));
            }
        }
    }
    for (map, bytes) in held {
        let copies = owners.get(&map).map_or(0, |n| n.saturating_sub(1));
        repeats.charge(copies, bytes)?;
    }
    Ok(())
}

/// A name is written once for every placement written with its id.
fn charge_names(
    model: &RawModel,
    owners: &HashMap<usize, usize>,
    unnumbered: bool,
    repeats: &Repeats,
) -> Result<(), Error> {
    // The last row of an id gives the name, as in the writers.
    let mut names: HashMap<u32, (usize, usize)> = model
        .instances
        .iter()
        .filter(|i| unnumbered || i.pid != 0)
        .filter_map(|i| Some((i.pid, (i.name.as_ref()?.len(), 0))))
        .collect();
    let mut placed = |pid: u32, times: usize| {
        if let Some((_, n)) = names.get_mut(&pid) {
            *n = n.saturating_add(times);
        }
    };
    for run in &model.geometry {
        let times = (run.def_index).map_or(1, |map| owners.get(&map).copied().unwrap_or(0));
        for p in &run.placed {
            placed(p.pid, times);
        }
    }
    for p in &model.features.procedures {
        let map = model.definitions.get(p.definition);
        let map = map.and_then(|d| d.map_index);
        let times = map.and_then(|m| owners.get(&m).copied()).unwrap_or(1);
        for r in &p.results {
            placed(r.pid, times);
        }
    }
    for (length, times) in names.into_values() {
        repeats.charge(times.saturating_sub(1), length)?;
    }
    Ok(())
}

fn sum<T>(list: &[T], of: impl Fn(&T) -> usize) -> usize {
    list.iter().fold(0, |n, x| n.saturating_add(of(x)))
}

/// The memory a run's entities take.
fn run_bytes(run: &GeometryRun) -> usize {
    let m = &run.mesh;
    let faces = sum(&m.faces, |f| {
        let textures = sum(&f.textures, |t| {
            size_of_val(t)
                .saturating_add(size_of_val(&t.front_pins[..]))
                .saturating_add(size_of_val(&t.back_pins[..]))
        });
        let rings = sum(&f.holes, |h| {
            size_of::<Vec<u32>>().saturating_add(size_of_val(&h[..]))
        });
        size_of_val(f)
            .saturating_add(size_of_val(&f.outer[..]))
            .saturating_add(rings)
            .saturating_add(textures)
    });
    let sections = sum(&run.sections, |s| {
        size_of_val(s)
            .saturating_add(s.name.len())
            .saturating_add(s.symbol.len())
    });
    let polylines = sum(&run.polylines, |p| {
        size_of_val(p).saturating_add(size_of_val(&p.points_m[..]))
    });
    [
        size_of_val(&m.vertices[..]),
        size_of_val(&m.edges[..]),
        faces,
        size_of_val(&run.placed[..]),
        size_of_val(&run.images[..]),
        sections,
        size_of_val(&run.curves[..]),
        size_of_val(&run.guide_points[..]),
        polylines,
        size_of_val(&run.relationships[..]),
    ]
    .into_iter()
    .fold(0, usize::saturating_add)
}

fn anchor_bytes(a: &crate::settings::Anchor) -> usize {
    size_of_val(&a.path[..]).saturating_add(size_of_val(&a.second_path[..]))
}

fn dictionary_bytes(d: &Dictionary) -> usize {
    size_of_val(d)
        .saturating_add(d.name.len())
        .saturating_add(sum(&d.entries, |(k, v)| {
            size_of_val(k)
                .saturating_add(k.len())
                .saturating_add(value_bytes(v))
        }))
        .saturating_add(sum(&d.children, dictionary_bytes))
}

fn value_bytes(v: &Value) -> usize {
    size_of_val(v).saturating_add(match v {
        Value::Text(t) => t.len(),
        Value::Array(items) => sum(items, value_bytes),
        _ => 0,
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::budget::DEFAULT_REPEATED;
    use crate::{DefinitionKind, Entities, Model, Release, SceneProperties, Transform};

    /// The bytes that writes of `model` in each container repeat.
    fn repeated(model: &RawModel) -> [Result<u64, Error>; 2] {
        let (stream, archive) = (Repeats::new(), Repeats::new());
        let release = crate::ArchiveTarget::Release(Release::LATEST);
        [
            crate::stream_build::from_model_within(model, Release::R2017, &stream)
                .map(|_| stream.used()),
            crate::archive_build::from_model_within(model, release, &archive)
                .map(|_| archive.used()),
        ]
    }

    #[test]
    fn the_limit_is_reached_and_not_passed() {
        let r = Repeats::new();
        r.charge(2, 100 << 20).unwrap();
        r.charge(1, 56 << 20).unwrap();
        assert_eq!(r.used(), DEFAULT_REPEATED);
        r.check().unwrap();
        assert_eq!(r.charge(1, 1).unwrap_err().kind(), crate::ErrorKind::Limit);
        // Nothing passes after it.
        assert!(r.charge(0, 0).is_err());
        assert!(r.check().is_err());
        assert!(Repeats::new().charge(usize::MAX, usize::MAX).is_err());
    }

    /// A model of the shape and the names of a real one, larger than most:
    /// the limit is for files that share a long value on purpose.
    #[test]
    fn a_large_model_repeats_far_less_than_the_limit() {
        const DEFINITIONS: usize = 50_000;
        const SCENES: usize = 500;
        let mut m = Model::new();
        for k in 0..DEFINITIONS {
            let name = format!("Double-Hung Window, 36 in x 60 in, White#{k}");
            let d = m.add_definition(&name, DefinitionKind::Component).unwrap();
            let within = Entities::Definition(d);
            let corners = [[0.0; 3], [36.0, 0.0, 0.0], [36.0, 60.0, 0.0]];
            m.add_face(within, &corners, &[]).unwrap();
            for i in 0..2 {
                let at = Transform::translation([40.0 * k as f64, 70.0 * i as f64, 0.0]);
                let placed = m.add_instance(Entities::Root, d, at).unwrap();
                let name = format!("Window {k}, floor {i}");
                m.instance_mut(placed).unwrap().set_name(&name).unwrap();
            }
        }
        for k in 0..SCENES {
            m.add_scene(&format!("Elevation, sheet {k}")).unwrap();
        }
        let mut raw = m.into_raw();
        let shadows = raw.shadows.get_or_insert_with(Default::default);
        shadows.city = "Boulder (CO)".into();
        shadows.country = "USA".into();
        for s in &mut raw.scenes {
            s.saved = SceneProperties(0x7F);
            (s.camera, s.shadows) = (None, None);
        }
        for used in repeated(&raw).map(Result::unwrap) {
            println!("{used} bytes");
            assert!(used < DEFAULT_REPEATED / 32, "{used} bytes");
        }
    }

    #[test]
    fn no_committed_file_comes_near_the_limit() {
        fn gather(dir: &Path, out: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    gather(&path, out);
                } else if path.extension().is_some_and(|x| x == "skp") {
                    out.push(path);
                }
            }
        }
        let mut paths = Vec::new();
        let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
        gather(&corpus, &mut paths);
        let mut most = (0, PathBuf::new());
        let mut written = 0;
        for path in paths {
            let Ok(model) = RawModel::parse(&std::fs::read(&path).unwrap()) else {
                continue;
            };
            for used in repeated(&model) {
                match used {
                    Ok(used) => {
                        written += 1;
                        if used > most.0 {
                            most = (used, path.clone());
                        }
                    }
                    Err(e) => assert_ne!(e.kind(), crate::ErrorKind::Limit, "{path:?}: {e}"),
                }
            }
        }
        println!("{written} writes, at most {} bytes: {:?}", most.0, most.1);
        assert!(written > 1_000, "{written} writes");
        assert!(
            most.0 < DEFAULT_REPEATED / 256,
            "{} bytes: {:?}",
            most.0,
            most.1
        );
    }
}

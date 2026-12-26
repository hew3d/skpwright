//! D10: values the model has no field for follow their owner. Final
//! place: `tests/wp9_carried.rs`.

#[allow(dead_code)]
#[path = "common/carried_edits.rs"]
mod carried_edits;
mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use skpwright::unstable::raw::{Material, RawModel};
use skpwright::unstable::ArchiveDocument;
use skpwright::{Model, Owner, Release, WriteEnv, WriteOptions};

fn files() -> Vec<String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut out = vec!["2017/feature-pack.skp".to_string()];
    for year in 2021..=2025 {
        let mut names: Vec<_> = std::fs::read_dir(root.join(year.to_string()))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.ends_with(".skp"))
            .collect();
        names.sort();
        out.extend(names.iter().map(|n| format!("{year}/{n}")));
    }
    out
}

/// feature-pack is written for the latest release, a save at its own.
fn row(m: &Model) -> Release {
    match m.release() {
        Some(r) if r >= Release::R2021 => r,
        _ => Release::LATEST,
    }
}

fn write(m: &Model, release: Release) -> Vec<u8> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    m.to_bytes(&options).unwrap().bytes
}

/// `text` with the parts of every `{ .. }` in order of their text, so that
/// two maps of one content print alike.
fn canon(text: &str) -> String {
    let Some(open) = text.find(['{', '[', '(', '"']) else {
        return text.to_string();
    };
    if text[open..].starts_with('"') {
        return text.to_string();
    }
    let close = match &text[open..open + 1] {
        "{" => '}',
        "[" => ']',
        _ => ')',
    };
    let Some(end) = text.rfind(close) else {
        return text.to_string();
    };
    // `common::fields` splits what braces or parentheses hold.
    let inner = format!("({})", &text[open + 1..end]);
    let mut parts: Vec<String> = common::fields(&inner).iter().map(|p| canon(p)).collect();
    if close == '}' {
        parts.sort();
    }
    format!("{}{}{}", &text[..=open], parts.join(", "), &text[end..])
}

/// What a fingerprinted value holds, less the fingerprint.
fn value(kept: &str) -> String {
    common::fields(kept)
        .into_iter()
        .find_map(|f| f.strip_prefix("value: ").map(canon))
        .unwrap_or_else(|| canon(kept))
}

fn name_of(m: &Material) -> &str {
    let (Material::Solid { name, .. } | Material::Textured { name, .. }) = m;
    name
}

/// The name of the owner a key of a carried map names.
fn owner(m: &RawModel, map: &str, key: &str) -> String {
    let index = |text: &str| -> usize {
        text.chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .unwrap()
    };
    let of = |i: usize| match map {
        "material_blocks"
        | "material_previews"
        | "material_sources"
        | "material_folders"
        | "material_transparency" => name_of(&m.materials[i]).to_string(),
        "layer_previews" | "layer_folders" | "layer_colours" => m.layers[i].name.clone(),
        "thumbnail_names" => m.definitions[i].name.clone(),
        "active_style" | "style_texts" => m.styles[i].name.clone(),
        _ => format!("{i}"),
    };
    if key.starts_with("Scene(") {
        format!("scene {}", m.scenes[index(key)].name)
    } else if key.starts_with("Definition(") {
        format!("definition {}", m.definitions[index(key)].name)
    } else if key == "View" || key == "None" {
        key.to_string()
    } else if let Some(rest) = key.strip_prefix("(Some(") {
        let (style, place) = rest.split_once("), ").unwrap();
        format!("style {} {place}", m.styles[index(style)].name)
    } else if let Some(rest) = key.strip_prefix("Some(") {
        format!("style {}", m.styles[index(rest)].name)
    } else if key.starts_with("(None") {
        key.to_string()
    } else {
        of(index(key))
    }
}

/// The nested blocks are keyed by owner and place.
fn nested_owner(m: &RawModel, key: &str) -> String {
    let dictionary = m.dictionaries.iter().find_map(|a| {
        let head = format!("({:?}, ", a.owner);
        let place: usize = key.strip_prefix(&head)?.strip_suffix(')')?.parse().ok()?;
        let name = match a.owner {
            Owner::Material(i) => name_of(&m.materials[i]).to_string(),
            Owner::Layer(i) => m.layers[i].name.clone(),
            Owner::Definition(i) => m.definitions[i].name.clone(),
            Owner::Style(i) => m.styles[i].name.clone(),
            Owner::Scene(i) | Owner::SceneRendering(i) => m.scenes[i].name.clone(),
            other => format!("{other:?}"),
        };
        Some(format!("{name}: {}", a.dictionaries.get(place)?.name))
    });
    dictionary.unwrap_or_else(|| key.to_string())
}

/// Every carried value of a read model by owner name.
fn carried(m: &RawModel) -> BTreeMap<(String, String), String> {
    let mut out = BTreeMap::new();
    for field in common::fields(&format!("{:?}", m.carried)) {
        let Some((map, held)) = field.split_once(": ") else {
            continue;
        };
        match map {
            // Keyed by content, or by no position.
            "planes" | "documented" | "slot_owners" | "meta_strings" | "line_colours" => {}
            "working" | "option_sets" | "current_text" => {
                out.insert((map.into(), String::new()), value(held));
            }
            _ => {
                for entry in common::fields(held) {
                    // A key may hold `:` only inside its parentheses.
                    let Some(at) = entry.find(": Kept") else {
                        continue;
                    };
                    let (key, kept) = (&entry[..at], &entry[at + 2..]);
                    let who = match map {
                        "nested" => nested_owner(m, key),
                        "unnumbered" => continue,
                        _ => owner(m, map, key),
                    };
                    out.insert((map.into(), who), value(kept));
                }
            }
        }
    }
    out
}

/// The first material, layer, definition and scene that nothing kept here
/// belongs to are removed; returns their names.
fn remove_unrelated(m: &mut Model) -> Vec<String> {
    let mut gone = Vec::new();
    m.add_material(
        "added",
        skpwright::Color {
            r: 1,
            g: 2,
            b: 3,
            a: 255,
        },
    )
    .unwrap();
    let first = m.materials().next();
    if let Some(id) = first {
        gone.push(m.material(id).unwrap().name().to_string());
        m.remove_material(id).unwrap();
    }
    let first = m.layers().find(|&l| l != m.default_layer());
    if let Some(id) = first {
        gone.push(m.layer(id).unwrap().name().to_string());
        m.remove_layer(id).unwrap();
    }
    let first = m.definitions().next();
    if let Some(id) = first {
        gone.push(m.definition(id).unwrap().name().to_string());
        m.remove_definition(id).unwrap();
    }
    let first = m.scenes().next();
    if let Some(id) = first {
        gone.push(format!("scene {}", m.scene(id).unwrap().name()));
        m.remove_scene(id).unwrap();
    }
    assert_eq!(m.as_raw().check_coherent(), Ok(()));
    gone
}

#[test]
fn values_of_surviving_owners_are_written_after_removals() {
    let mut compared = 0;
    let edited = (
        "2017/feature-pack.skp, edited".to_string(),
        Model::from_raw(carried_edits::model()),
    );
    let read = files().into_iter().map(|name| {
        let model = Model::parse(&common::corpus_bytes(&name)).unwrap();
        (name, model)
    });
    for (name, original) in read.chain([edited]) {
        let release = row(&original);
        // The untouched file, written and read, as the base of both.
        let base = write(&original, release);
        let untouched = RawModel::parse(&base).unwrap();
        let mut m = Model::parse(&base).unwrap();
        let gone = remove_unrelated(&mut m);
        let edited = RawModel::parse(&write(&m, release)).unwrap();
        let (before, after) = (carried(&untouched), carried(&edited));
        for ((map, who), held) in &before {
            if gone
                .iter()
                .any(|g| who == g || who.starts_with(&format!("{g}:")))
            {
                continue;
            }
            // The option sets and the current settings hold what a
            // removal may change.
            if map == "working" || map == "option_sets" || map == "current_text" {
                continue;
            }
            assert_eq!(
                after.get(&(map.clone(), who.clone())),
                Some(held),
                "{name}: {map} of {who}"
            );
            compared += 1;
        }
    }
    assert!(compared > 20, "only {compared} values compared");
}

/// The names of the carried fields this spec reads still exist.
#[test]
fn the_carried_fields_are_the_ones_read() {
    let m = RawModel::default();
    let fields: Vec<String> = common::fields(&format!("{:?}", m.carried))
        .iter()
        .filter_map(|f| f.split_once(": ").map(|x| x.0.to_string()))
        .collect();
    for wanted in [
        "material_blocks",
        "material_previews",
        "material_sources",
        "layer_previews",
        "cameras",
        "paint_flags",
        "nested",
        "option_sets",
    ] {
        assert!(fields.iter().any(|f| f == wanted), "{wanted}");
    }
}

/// G6 and D10: a setter given the current value keeps every value; a
/// change to the owner gives its value up.
#[test]
fn a_change_to_the_owner_gives_its_value_up_and_a_no_op_does_not() {
    for name in files() {
        let original = Model::parse(&common::corpus_bytes(&name)).unwrap();
        let release = row(&original);
        let base = write(&original, release);
        let mut m = Model::parse(&base).unwrap();
        let ids: Vec<_> = m.materials().collect();
        for &id in &ids {
            let n = m.material(id).unwrap().name().to_string();
            m.material_mut(id).unwrap().set_name(&n).unwrap();
        }
        let units = m.units().clone();
        m.set_units(units).unwrap();
        let again = RawModel::parse(&write(&m, release)).unwrap();
        let untouched = RawModel::parse(&write(&Model::parse(&base).unwrap(), release)).unwrap();
        assert_eq!(carried(&again), carried(&untouched), "{name}: a no-op");
    }
}

/// A renamed material keeps what follows its name (R9.1).
#[test]
fn a_rename_keeps_the_file_coherent_and_writable() {
    for name in files() {
        let original = Model::parse(&common::corpus_bytes(&name)).unwrap();
        let release = row(&original);
        let mut m = original.clone();
        let ids: Vec<_> = m.materials().collect();
        for (i, id) in ids.into_iter().enumerate() {
            m.material_mut(id)
                .unwrap()
                .set_name(&format!("renamed {i}"))
                .unwrap();
        }
        let styles: Vec<_> = m.styles().collect();
        for (i, id) in styles.into_iter().enumerate() {
            m.style_mut(id)
                .unwrap()
                .set_name(&format!("style {i}"))
                .unwrap();
        }
        assert_eq!(m.as_raw().check_coherent(), Ok(()), "{name}");
        let written = write(&m, release);
        if release >= Release::R2021 {
            ArchiveDocument::open(&written)
                .unwrap()
                .verify(&written)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        let read = RawModel::parse(&written).unwrap();
        assert!(
            read.diagnostics.iter().all(|d| !d.is_desync()),
            "{name}: {:?}",
            read.diagnostics
        );
    }
}

/// Every material and scene gets another name, every rendering part and
/// the units another value: the owners of what a committed save carries.
fn change(m: &mut Model) {
    for (i, id) in m.materials().collect::<Vec<_>>().into_iter().enumerate() {
        m.material_mut(id)
            .unwrap()
            .set_name(&format!("renamed {i}"))
            .unwrap();
    }
    for (i, id) in m.scenes().collect::<Vec<_>>().into_iter().enumerate() {
        let rendering = m.scene(id).unwrap().rendering().cloned();
        let mut scene = m.scene_mut(id).unwrap();
        scene.set_name(&format!("renamed {i}")).unwrap();
        if let Some(mut ro) = rendering {
            ro.xray = !ro.xray;
            scene.set_rendering(Some(ro)).unwrap();
        }
    }
    if let Some(mut ro) = m.rendering().cloned() {
        ro.xray = !ro.xray;
        m.set_rendering(Some(ro)).unwrap();
    }
    let mut units = m.units().clone();
    units.length_snap_length += 1.0;
    m.set_units(units).unwrap();
    assert_eq!(m.as_raw().check_coherent(), Ok(()));
}

/// D10's other half: a value of the changed owner stops matching, so the
/// write is what it is for a model that carries nothing.
#[test]
fn a_changed_owner_is_written_as_if_it_carried_nothing() {
    const MAPS: [&str; 4] = [
        "material_blocks",
        "material_sources",
        "paint_flags",
        "option_sets",
    ];
    let mut given_up: BTreeMap<&str, usize> = BTreeMap::new();
    for name in files() {
        let original = Model::parse(&common::corpus_bytes(&name)).unwrap();
        let release = row(&original);
        let base = write(&original, release);
        let read = |m: &Model| carried(&RawModel::parse(&write(m, release)).unwrap());
        let untouched = read(&Model::parse(&base).unwrap());
        let mut m = Model::parse(&base).unwrap();
        change(&mut m);
        let mut bare = Model::parse(&base).unwrap().into_raw();
        bare.carried = Default::default();
        let mut bare = Model::from_raw(bare);
        change(&mut bare);
        let (changed, generated) = (read(&m), read(&bare));
        for map in MAPS {
            let of = |all: &BTreeMap<(String, String), String>| {
                let held = all.iter().filter(|x| x.0 .0 == map);
                held.map(|x| (x.0 .1.clone(), x.1.clone()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(of(&changed), of(&generated), "{name}: {map}");
            let values = |of: Vec<(String, String)>| {
                let mut values: Vec<_> = of.into_iter().map(|x| x.1).collect();
                values.sort();
                values
            };
            if values(of(&untouched)) != values(of(&generated)) {
                *given_up.entry(map).or_default() += 1;
            }
        }
    }
    // Each kind but the material blocks, which no committed save holds
    // apart from what is generated, was given up in a file where it
    // differed from a default.
    for map in &MAPS[1..] {
        assert!(given_up.contains_key(map), "{map}: {given_up:?}");
    }
}

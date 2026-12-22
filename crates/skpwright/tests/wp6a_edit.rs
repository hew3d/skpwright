//! Adding and changing materials, layers, folders, definitions, instances
//! and attribute dictionaries: what the raw model holds afterwards.

use std::path::Path;

use skpwright::unstable::raw::RawModel;
use skpwright::{
    Color, DefinitionKind, Dictionary, Entities, EntityId, Model, Owner, OwnerId, Release,
    Transform, Value, WriteEnv, WriteOptions,
};

fn corpus(dir: &str) -> Vec<(String, Model)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut names: Vec<_> = std::fs::read_dir(root.join(dir))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "skp"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|p| (p.display().to_string(), Model::read(&p).unwrap()))
        .collect()
}

#[track_caller]
fn write(m: &Model, release: Release, what: &str) -> Model {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    let written = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{what} {release}: {e}"));
    Model::parse(&written.bytes).unwrap_or_else(|e| panic!("{what} {release}: {e}"))
}

fn dictionary(name: &str) -> Dictionary {
    Dictionary {
        name: name.into(),
        entries: vec![("k".into(), Value::Int(3))],
        ..Default::default()
    }
}

/// On every file of two releases, coherent before, the new entities are
/// there after a write to each container.
#[test]
fn additions_to_read_files_are_written() {
    let mut tried = 0;
    for dir in ["2017", "2027"] {
        for (name, mut m) in corpus(dir) {
            if m.as_raw().check_coherent().is_err() {
                continue;
            }
            tried += 1;
            let red = m.add_material("Added", Color::new(9, 8, 7, 255)).unwrap();
            let tag = m.add_layer("Added").unwrap();
            let folder = m.add_layer_folder("Added", None).unwrap();
            m.layer_mut(tag).unwrap().set_folder(Some(folder)).unwrap();
            let (group, placed) = m
                .add_group(Entities::Root, "Added", Transform::IDENTITY)
                .unwrap();
            let part = m
                .add_definition("Added", DefinitionKind::Component)
                .unwrap();
            m.add_instance(Entities::Definition(group), part, Transform::IDENTITY)
                .unwrap();
            let mut x = m.instance_mut(placed).unwrap();
            x.set_material(Some(red)).unwrap();
            x.set_layer(tag).unwrap();
            m.set_attributes(OwnerId::Instance(placed), vec![dictionary("added")])
                .unwrap();
            assert_eq!(m.as_raw().check_coherent(), Ok(()), "{name}");
            for release in [Release::R2017, Release::LATEST] {
                let back = write(&m, release, &name);
                let found = back
                    .instances(Entities::Root)
                    .find(|&i| back.instance(i).unwrap().name() == "Added")
                    .unwrap_or_else(|| panic!("{name} {release}: no instance"));
                let r = back.instance(found).unwrap();
                let paint = r.material().and_then(|x| back.material(x));
                assert_eq!(paint.unwrap().name(), "Added", "{name} {release}");
                assert_eq!(back.layer(r.layer()).unwrap().name(), "Added", "{name}");
                assert!(r.is_group());
                let held = back.attributes(OwnerId::Instance(found));
                assert!(held.iter().any(|d| d.name == "added"), "{name} {release}");
            }
        }
    }
    assert!(tried > 100, "{tried}");
}

#[test]
fn a_shared_id_is_replaced_before_a_name_refers_to_it() {
    let mut m = Model::new();
    let part = m.add_definition("P", DefinitionKind::Component).unwrap();
    for _ in 0..2 {
        m.add_instance(Entities::Root, part, Transform::IDENTITY)
            .unwrap();
    }
    let mut raw: RawModel = m.into_raw();
    for run in &mut raw.geometry {
        for p in &mut run.placed {
            p.pid = 0;
        }
    }
    for row in &mut raw.instances {
        row.pid = 0;
    }
    let mut m = Model::from_raw(raw);
    let ids: Vec<_> = m.instances(Entities::Root).collect();
    for (i, id) in ids.iter().enumerate() {
        let mut x = m.instance_mut(*id).unwrap();
        x.set_name(&format!("n{i}")).unwrap();
    }
    let pids: Vec<_> = ids
        .iter()
        .map(|&i| m.instance(i).unwrap().persistent_id())
        .collect();
    assert!(
        pids[0] != 0 && pids[1] != 0 && pids[0] != pids[1],
        "{pids:?}"
    );
    assert_eq!(
        m.entities_of(EntityId::Instance(ids[0])),
        Some(Entities::Root)
    );
    assert_eq!(m.as_raw().check_coherent(), Ok(()));
}

#[test]
fn a_folder_added_before_another_moves_what_names_it() {
    let mut m = Model::new();
    let a = m.add_layer_folder("a", None).unwrap();
    let b = m.add_layer_folder("b", None).unwrap();
    m.set_attributes(OwnerId::LayerFolder(b), vec![dictionary("on b")])
        .unwrap();
    m.add_layer_folder("in a", Some(a)).unwrap();
    assert_eq!(m.as_raw().dictionaries[0].owner, Owner::LayerFolder(2));
    assert_eq!(m.attributes(OwnerId::LayerFolder(b))[0].name, "on b");
    assert!(m.attributes(OwnerId::LayerFolder(a)).is_empty());
    assert_eq!(m.as_raw().check_coherent(), Ok(()));
}

/// The geo location of a model without dictionaries is kept as one when
/// the first dictionary is set.
#[test]
fn the_first_dictionary_keeps_the_geo_location() {
    let mut raw = Model::new().into_raw();
    raw.geo_located = true;
    let mut m = Model::from_raw(raw);
    let was = m.geo_location();
    assert!(was.is_some());
    let layer = m.default_layer();
    m.set_attributes(OwnerId::Layer(layer), vec![dictionary("d")])
        .unwrap();
    assert_eq!(m.geo_location(), was);
    m.set_attributes(OwnerId::Model, Vec::new()).unwrap();
    assert_eq!(m.geo_location(), was);
    for release in [Release::R2017, Release::LATEST] {
        assert_eq!(write(&m, release, "geo").geo_location(), was);
    }
}

#[test]
fn setting_what_is_held_changes_nothing() {
    for dir in ["2017", "2027"] {
        for (name, mut m) in corpus(dir) {
            let before = format!("{:?}", m.as_raw());
            for id in m.materials().collect::<Vec<_>>() {
                let r = m.material(id).unwrap();
                let (n, c, o) = (r.name().to_string(), r.color(), r.opacity());
                let (kind, pbr, hatch) = (r.colorize_type(), r.pbr().cloned(), r.hatch());
                let texture = r
                    .texture()
                    .map(|t| (t.image().to_vec(), t.size(), t.file_name().to_string()));
                let mut x = m.material_mut(id).unwrap();
                x.set_name(&n).unwrap();
                x.set_color(c).unwrap();
                x.set_opacity(o).unwrap();
                x.set_colorize_type(kind).unwrap();
                x.set_pbr(pbr).unwrap();
                x.set_hatch(hatch).unwrap();
                match texture {
                    Some((image, size, file)) => {
                        // An image the file does not give cannot be set back.
                        if !image.is_empty() {
                            x.set_texture(Some((image, size))).unwrap();
                        }
                        x.set_size(size).unwrap();
                        x.set_file_name(&file).unwrap();
                    }
                    None => x.set_texture(None).unwrap(),
                }
            }
            for id in m.layers().collect::<Vec<_>>() {
                let r = m.layer(id).unwrap();
                let (n, v, c) = (r.name().to_string(), r.visible(), r.color());
                let (s, p, f) = (r.line_style(), r.page_behavior(), r.folder());
                let mut x = m.layer_mut(id).unwrap();
                x.set_name(&n).unwrap();
                x.set_visible(v).unwrap();
                x.set_color(c).unwrap();
                x.set_line_style(s).unwrap();
                x.set_page_behavior(p).unwrap();
                x.set_folder(f).unwrap();
            }
            for id in m.definitions().collect::<Vec<_>>() {
                let r = m.definition(id).unwrap();
                let (n, camera) = (r.name().to_string(), r.thumbnail_camera());
                let thumbnail = r.thumbnail().map(<[u8]>::to_vec);
                let mut x = m.definition_mut(id).unwrap();
                x.set_name(&n).unwrap();
                x.set_thumbnail(thumbnail).unwrap();
                x.set_thumbnail_camera(camera).unwrap();
            }
            let all = std::iter::once(Entities::Root)
                .chain(m.definitions().map(Entities::Definition))
                .flat_map(|w| m.instances(w))
                .collect::<Vec<_>>();
            for id in all {
                let r = m.instance(id).unwrap();
                let (n, d, t) = (r.name().to_string(), r.definition(), r.transform());
                let (material, layer, hatch) = (r.material(), r.layer(), r.hatch());
                let (hidden, locked) = (r.hidden(), r.locked());
                let mut x = m.instance_mut(id).unwrap();
                x.set_name(&n).unwrap();
                if let Some(d) = d {
                    x.set_definition(d).unwrap();
                }
                x.set_transform(t).unwrap();
                x.set_material(material).unwrap();
                x.set_layer(layer).unwrap();
                x.set_hatch(hatch).unwrap();
                x.set_hidden(hidden).unwrap();
                x.set_locked(locked).unwrap();
            }
            assert_eq!(format!("{:?}", m.as_raw()), before, "{name}");
        }
    }
}

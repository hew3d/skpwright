//! `Model::move_image`: an image goes to another container and stays the
//! same image.
#![cfg(feature = "unstable")]

mod common;

use std::sync::atomic::Ordering;

use skpwright::unstable::raw::RawModel;
use skpwright::unstable::ArchiveDocument;
use skpwright::{
    Container, DefinitionId, DefinitionKind, Dictionary, Entities, EntityId, ErrorKind, ImageId,
    Model, Owner, Release, SceneId, Transform, Value, WriteEnv, WriteOptions,
};

fn house() -> Model {
    Model::read(format!(
        "{}/../../corpus/2017/house-plus.skp",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn only_image(m: &Model, within: Entities) -> ImageId {
    let images: Vec<_> = m.images(within).collect();
    assert_eq!(images.len(), 1, "{within:?}");
    images[0]
}

/// A group of the file placed once, directly in the model.
fn a_group(m: &Model) -> DefinitionId {
    let placed: Vec<_> = std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .flat_map(|w| m.instances(w))
        .map(|i| m.instance(i).unwrap().definition())
        .collect();
    m.instances(Entities::Root)
        .map(|i| m.instance(i).unwrap())
        .filter(|i| i.is_group())
        .filter_map(|i| i.definition())
        .find(|&d| placed.iter().filter(|&&p| p == Some(d)).count() == 1)
        .expect("a group placed once")
}

/// A persistent id nothing in the file has. A vertex of the file has the
/// image's own, so a write would give the image another.
const IMAGE_PID: u32 = 1_000_000;

/// The house with a dictionary on its image, and the image among the
/// entities its first scene hides.
struct Setup {
    m: Model,
    image: ImageId,
    group: DefinitionId,
    scene: SceneId,
}

fn setup() -> Setup {
    let mut raw = house().as_raw().clone();
    for run in &mut raw.geometry {
        for i in &mut run.images {
            i.pid = IMAGE_PID;
        }
    }
    let mut m = Model::from_raw(raw);
    coherent(&m);
    let image = only_image(&m, Entities::Root);
    let dictionary = Dictionary {
        name: "moved".into(),
        entries: vec![("k".into(), Value::Int(7))],
        ..Default::default()
    };
    m.set_attributes(image.into(), vec![dictionary]).unwrap();
    let scene = m.scenes().next().unwrap();
    let mut hidden = m.scene(scene).unwrap().hidden_entities();
    hidden.push(image.into());
    m.scene_mut(scene)
        .unwrap()
        .set_hidden_entities(Some(&hidden))
        .unwrap();
    let group = a_group(&m);
    Setup {
        m,
        image,
        group,
        scene,
    }
}

/// What the image is, apart from where it is.
#[derive(Debug, PartialEq)]
struct Image {
    pid: u32,
    definition: Option<String>,
    size: [f64; 2],
    bytes: Vec<u8>,
    transform: Transform,
    layer: String,
    hidden: bool,
    shadows: [bool; 2],
    dictionaries: Vec<Dictionary>,
}

fn image(m: &Model, id: ImageId) -> Image {
    let i = m.image(id).expect("the image");
    let definition = i.definition().map(|d| m.definition(d).unwrap());
    Image {
        pid: i.persistent_id(),
        definition: definition.map(|d| d.name().to_string()),
        size: i.size(),
        bytes: i.image().to_vec(),
        transform: i.transform(),
        layer: m.layer(i.layer()).unwrap().name().to_string(),
        hidden: i.hidden(),
        shadows: [i.casts_shadows(), i.receives_shadows()],
        dictionaries: m.attributes(id.into()).into_iter().cloned().collect(),
    }
}

#[track_caller]
fn coherent(m: &Model) {
    assert_eq!(m.as_raw().check_coherent(), Ok(()));
}

#[test]
fn the_moved_image_keeps_its_handle_and_everything_but_its_container() {
    let Setup {
        mut m,
        image: id,
        group,
        scene,
    } = setup();
    let before = image(&m, id);
    let hidden = m.scene(scene).unwrap().hidden_entities();
    let counts = (m.definition_count(), m.materials().count());
    assert!(m.validate().is_empty());
    let to = Entities::Definition(group);

    m.move_image(id, to).unwrap();

    coherent(&m);
    assert_eq!(image(&m, id), before);
    assert_eq!(m.entities_of(EntityId::Image(id)), Some(to));
    assert_eq!(m.images(Entities::Root).count(), 0);
    assert_eq!(m.images(to).collect::<Vec<_>>(), [id]);
    assert_eq!(m.scene(scene).unwrap().hidden_entities(), hidden);
    assert_eq!((m.definition_count(), m.materials().count()), counts);
    assert!(m.validate().is_empty(), "{:?}", m.validate());

    // And back.
    m.move_image(id, Entities::Root).unwrap();
    coherent(&m);
    assert_eq!(image(&m, id), before);
    assert_eq!(m.images(Entities::Root).collect::<Vec<_>>(), [id]);
    assert_eq!(m.images(to).count(), 0);
}

#[test]
fn moving_to_the_container_it_is_in_changes_nothing() {
    let Setup {
        mut m, image: id, ..
    } = setup();
    let before = format!("{:?}", m.as_raw());
    m.move_image(id, Entities::Root).unwrap();
    assert_eq!(format!("{:?}", m.as_raw()), before);
}

fn write(m: &Model, release: Release) -> Vec<u8> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    m.to_bytes(&options).unwrap().bytes
}

/// The file read without its images and their dictionaries, for the content
/// that a move must not change.
fn without_images(d: &[u8]) -> RawModel {
    let mut m = RawModel::parse(d).unwrap();
    for run in &mut m.geometry {
        run.images.clear();
        run.topology.images_placed = 0;
    }
    m.dictionaries
        .retain(|a| !matches!(a.owner, Owner::Image(..)));
    m
}

/// The names and sizes of the images of an archive file.
fn archive_images(d: &[u8], m: &RawModel) -> Vec<(String, usize)> {
    if m.container != Container::Archive {
        return Vec::new();
    }
    common::images(&ArchiveDocument::open(d).unwrap())
}

#[test]
fn a_written_file_holds_the_image_in_the_group() {
    for release in [Release::R2017, Release::R2027] {
        let Setup {
            mut m,
            image: id,
            group,
            ..
        } = setup();
        let stayed = write(&m, release);
        let before = image(&m, id);
        let guid = m.definition(group).unwrap().guid().to_string();
        m.move_image(id, Entities::Definition(group)).unwrap();
        let moved = write(&m, release);

        let back = Model::parse(&moved).unwrap();
        coherent(&back);
        let group = back
            .definitions()
            .find(|&d| back.definition(d).unwrap().guid() == guid)
            .expect("the group");
        let found = only_image(&back, Entities::Definition(group));
        let after = image(&back, found);
        assert_eq!(after.pid, IMAGE_PID, "{release:?}");
        assert_eq!(after.definition, before.definition, "{release:?}");
        assert_eq!(after.dictionaries, before.dictionaries, "{release:?}");
        assert_eq!(back.images(Entities::Root).count(), 0, "{release:?}");
        let hidden = back
            .scene(back.scenes().next().unwrap())
            .unwrap()
            .hidden_entities();
        assert!(hidden.contains(&found.into()), "{release:?}: {hidden:?}");
        assert!(back.validate().is_empty(), "{:?}", back.validate());

        // The image read from the two files is the same, and so is
        // everything that is not an image.
        let unmoved = Model::parse(&stayed).unwrap();
        let root = only_image(&unmoved, Entities::Root);
        assert_eq!(after, image(&unmoved, root), "{release:?}");
        let (x, y) = (without_images(&stayed), without_images(&moved));
        let archives = [archive_images(&stayed, &x), archive_images(&moved, &y)];
        // Two writes of one model hold one model GUID.
        common::SAME_GUID_ALLOWED.store(true, Ordering::Relaxed);
        common::compare_models(&x, &y, &format!("{release:?}"), false, archives);
    }
}

/// The name, paint, lock and identifier string of an image are held beside
/// its place, so the image after the moved one must keep its own as well.
#[test]
fn each_image_keeps_its_name_paint_and_lock() {
    let mut m = house();
    let first = only_image(&m, Entities::Root);
    let bytes = m.image(first).unwrap().image().to_vec();
    let (_, second) = m
        .add_image(Entities::Root, bytes, [10.0, 20.0], Transform::IDENTITY)
        .unwrap();
    let paint = m.materials().next().unwrap();
    for (id, name, locked) in [(first, "first", true), (second, "second", false)] {
        let mut image = m.image_mut(id).unwrap();
        image.set_name(name).unwrap();
        image.set_locked(locked).unwrap();
    }
    m.image_mut(first)
        .unwrap()
        .set_material(Some(paint))
        .unwrap();
    let paint = m.material(paint).unwrap().name().to_string();
    let guids = [("first", "11".repeat(16)), ("second", "22".repeat(16))];
    let mut raw = m.as_raw().clone();
    for (name, guid) in &guids {
        let held = raw.image_own.values_mut().find(|o| o.name == *name);
        held.expect(name).guid = guid.clone();
    }
    let mut m = Model::from_raw(raw);
    let ids: Vec<_> = m.images(Entities::Root).collect();
    let [first, second] = ids[..] else {
        panic!("two images: {ids:?}");
    };
    let group = Entities::Definition(a_group(&m));
    let guid = |m: &Model, name: &str| {
        let held = m.as_raw().image_own.values().find(|o| o.name == name);
        held.expect(name).guid.clone()
    };
    let own = |m: &Model, id: ImageId| {
        let i = m.image(id).unwrap();
        let paint = i.material().map(|x| m.material(x).unwrap().name());
        let name = i.name().to_string();
        let guid = guid(m, &name);
        (name, paint.map(str::to_string), i.locked(), guid)
    };
    let held = (own(&m, first), own(&m, second));

    m.move_image(first, group).unwrap();
    coherent(&m);
    assert_eq!((own(&m, first), own(&m, second)), held);

    let back = Model::parse(&write(&m, Release::R2027)).unwrap();
    let group = back
        .instances(Entities::Root)
        .filter_map(|i| back.instance(i).unwrap().definition())
        .find(|&d| back.images(Entities::Definition(d)).count() == 1)
        .expect("the group with the image");
    let found = only_image(&back, Entities::Definition(group));
    let first_guid = guids[0].1.clone();
    assert_eq!(
        own(&back, found),
        ("first".into(), Some(paint), true, first_guid)
    );
    let stayed = only_image(&back, Entities::Root);
    let second_guid = guids[1].1.clone();
    assert_eq!(
        own(&back, stayed),
        ("second".into(), None, false, second_guid)
    );

    m.move_image(first, Entities::Root).unwrap();
    coherent(&m);
    assert_eq!((own(&m, first), own(&m, second)), held);
}

/// The call is refused with `kind`, and the model stays as it was.
#[track_caller]
fn refused(m: &mut Model, id: ImageId, to: Entities, kind: ErrorKind) {
    let before = format!("{:?}", m.as_raw());
    let error = m.move_image(id, to).unwrap_err();
    assert_eq!(error.kind(), kind, "{error}");
    assert!(format!("{:?}", m.as_raw()) == before, "the model changed");
}

#[test]
fn a_removed_image_is_no_such_entity() {
    let Setup {
        mut m,
        image: id,
        group,
        ..
    } = setup();
    m.remove_image(id).unwrap();
    refused(
        &mut m,
        id,
        Entities::Definition(group),
        ErrorKind::NoSuchEntity,
    );
    refused(&mut m, id, Entities::Root, ErrorKind::NoSuchEntity);
}

#[test]
fn a_handle_of_another_model_is_no_such_entity() {
    let id = only_image(&house(), Entities::Root);
    refused(
        &mut Model::new(),
        id,
        Entities::Root,
        ErrorKind::NoSuchEntity,
    );
}

#[test]
fn a_removed_destination_is_no_such_entity() {
    let Setup {
        mut m, image: id, ..
    } = setup();
    let gone = m.add_definition("gone", DefinitionKind::Component).unwrap();
    m.remove_definition(gone).unwrap();
    refused(
        &mut m,
        id,
        Entities::Definition(gone),
        ErrorKind::NoSuchEntity,
    );
}

#[test]
fn an_image_does_not_move_into_its_own_definition() {
    let Setup {
        mut m, image: id, ..
    } = setup();
    let own = m.image(id).unwrap().definition().unwrap();
    refused(
        &mut m,
        id,
        Entities::Definition(own),
        ErrorKind::InvalidModel,
    );
}

#[test]
fn an_image_does_not_move_into_a_definition_its_own_places() {
    // Nothing is added to an image's definition through the model, so the
    // placement of a group is carried there in the structure.
    let mut m = house();
    let (group, _) = m
        .add_group(Entities::Root, "inner", Transform::IDENTITY)
        .unwrap();
    let guid = m.definition(group).unwrap().guid().to_string();
    let own = m
        .image(only_image(&m, Entities::Root))
        .unwrap()
        .definition()
        .unwrap();
    let own = m.definition(own).unwrap().guid().to_string();
    let mut raw = m.as_raw().clone();
    let map = |raw: &RawModel, guid: &str| {
        let d = raw.definitions.iter().find(|d| d.guid == guid).unwrap();
        d.map_index
    };
    let (own_map, group_map) = (map(&raw, &own), map(&raw, &guid));
    let root = raw
        .geometry
        .iter_mut()
        .find(|r| r.def_index.is_none())
        .unwrap();
    let placed = root.placed.pop().unwrap();
    assert!(group_map.is_some());
    let inside = raw
        .geometry
        .iter_mut()
        .find(|r| r.def_index == own_map)
        .unwrap();
    inside.placed.push(placed);
    let mut m = Model::from_raw(raw);
    let id = only_image(&m, Entities::Root);
    let find = |m: &Model, guid: &str| {
        m.definitions()
            .find(|&d| m.definition(d).unwrap().guid() == guid)
            .unwrap()
    };
    let (group, own) = (find(&m, &guid), find(&m, &own));
    let inner = m.instances(Entities::Definition(own)).next().unwrap();
    assert_eq!(m.instance(inner).unwrap().definition(), Some(group));
    refused(
        &mut m,
        id,
        Entities::Definition(group),
        ErrorKind::InvalidModel,
    );
}

/// The position in the raw model of the run of a definition, or of the
/// model's own entities.
fn run_of(m: &Model, within: Entities) -> Option<usize> {
    let raw = m.as_raw();
    let map = match within {
        Entities::Root => None,
        Entities::Definition(d) => {
            let guid = m.definition(d).unwrap().guid().to_string();
            let held = raw.definitions.iter().find(|x| x.guid == guid).unwrap();
            Some(held.map_index.unwrap())
        }
        _ => unreachable!("{within:?}"),
    };
    raw.geometry.iter().position(|r| r.def_index == map)
}

/// Move the image and hold the first scene to hiding what it hid, in the
/// model and in the files written from it.
#[track_caller]
fn keeps_what_is_hidden(mut m: Model, id: ImageId, to: Entities, what: &str) {
    coherent(&m);
    let scene = m.scenes().next().unwrap();
    let before = m.scene(scene).unwrap().hidden_entities();
    let faces = |list: &[EntityId]| {
        list.iter()
            .filter(|e| matches!(e, EntityId::Face(_)))
            .count()
    };

    m.move_image(id, to).unwrap();

    coherent(&m);
    let after = m.scene(scene).unwrap().hidden_entities();
    assert_eq!(after, before, "{what}");
    for release in [Release::R2017, Release::R2027] {
        let back = Model::parse(&write(&m, release)).unwrap();
        let scene = back.scenes().next().unwrap();
        let hidden = back.scene(scene).unwrap().hidden_entities();
        let images = hidden.iter().filter(|e| matches!(e, EntityId::Image(_)));
        let images = images.count();
        let wanted = usize::from(before.contains(&id.into()));
        assert_eq!(images, wanted, "{what} {release:?}: {hidden:?}");
        assert_eq!(faces(&hidden), faces(&before), "{what} {release:?}");
        assert_eq!(hidden.len(), before.len(), "{what} {release:?}");
    }
}

/// The containers that have a face.
fn with_faces(m: &Model) -> Vec<Entities> {
    std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .filter(|&w| m.faces(w).next().is_some())
        .collect()
}

/// The image in `from`, with the id of a face of each container that has
/// one, moved to `to`.
fn shared_with_a_face(from: Entities, to: Entities) {
    let Setup {
        mut m, image: id, ..
    } = setup();
    m.move_image(id, from).unwrap();
    for holder in with_faces(&m) {
        let mut raw = m.as_raw().clone();
        let run = run_of(&m, holder).unwrap();
        raw.geometry[run].mesh.faces[0].pid = IMAGE_PID;
        let m = Model::from_raw(raw);
        let id = only_image(&m, from);
        keeps_what_is_hidden(m, id, to, &format!("face in {holder:?}"));
    }
}

#[test]
fn a_shared_id_leaves_the_scene_hiding_what_it_hid() {
    let groups: Vec<_> = {
        let m = house();
        let placed = m.instances(Entities::Root).map(|i| m.instance(i).unwrap());
        let groups = placed.filter(|i| i.is_group());
        groups
            .filter_map(|i| i.definition())
            .map(Entities::Definition)
            .collect()
    };
    assert!(groups.len() > 1);
    for &group in &groups {
        shared_with_a_face(Entities::Root, group);
        shared_with_a_face(group, Entities::Root);
    }
    shared_with_a_face(groups[0], groups[1]);
    shared_with_a_face(groups[1], groups[0]);
}

#[test]
fn a_vertex_with_the_images_id_does_not_change_it() {
    let mut m = house();
    let id = only_image(&m, Entities::Root);
    let pid = m.image(id).unwrap().persistent_id();
    let shared = |r: &skpwright::unstable::raw::GeometryRun| r.mesh.vertex_pids.contains(&pid);
    assert!(m.as_raw().geometry.iter().any(shared));
    let to = Entities::Definition(a_group(&m));
    m.move_image(id, to).unwrap();
    assert_eq!(m.image(id).unwrap().persistent_id(), pid);
}

/// A move with the greatest persistent id held takes a free id below it. The
/// destination definition holds a guide with the image's id, so the move
/// gives the image a new id, which removes that one repeat and adds none.
#[test]
fn a_move_with_the_greatest_id_held_keeps_the_image() {
    let Setup { mut m, .. } = setup();
    let empty = m.add_definition("E", DefinitionKind::Component).unwrap();
    let run = run_of(&m, Entities::Definition(empty)).unwrap();
    m.add_guide(
        Entities::Definition(empty),
        [0.0; 3],
        [1.0, 0.0, 0.0],
        Default::default(),
    )
    .unwrap();
    let mut raw = m.as_raw().clone();
    raw.guides.last_mut().unwrap().pid = IMAGE_PID;
    raw.geometry.remove(run);
    let faces = raw.geometry.iter_mut().flat_map(|r| &mut r.mesh.faces);
    faces.take(1).for_each(|f| f.pid = u32::MAX);
    let mut m = Model::from_raw(raw);
    coherent(&m);
    let id = only_image(&m, Entities::Root);
    let empty = m
        .definitions()
        .find(|&d| m.definition(d).unwrap().name() == "E")
        .unwrap();
    let repeats = m.clone().make_persistent_ids_unique();
    m.move_image(id, Entities::Definition(empty)).unwrap();
    coherent(&m);
    assert_ne!(m.image(id).unwrap().persistent_id(), u32::MAX);
    assert_ne!(m.image(id).unwrap().persistent_id(), IMAGE_PID);
    assert_eq!(m.images(Entities::Definition(empty)).count(), 1);
    assert_eq!(m.images(Entities::Root).count(), 0);
    let held = m.as_raw().geometry.iter().flat_map(|r| &r.mesh.faces);
    assert!(held.clone().any(|f| f.pid == u32::MAX));
    assert_eq!(m.clone().make_persistent_ids_unique() + 1, repeats);
}

/// Dictionaries owned by an image past the end of a list are about no image,
/// not about the first image of the next list.
#[test]
fn a_finding_past_the_end_of_an_image_list_names_no_image() {
    let m = house();
    let root = run_of(&m, Entities::Root).unwrap();
    let group = run_of(&m, Entities::Definition(a_group(&m))).unwrap();
    let mut raw = m.as_raw().clone();
    let copy = raw.geometry[root].images[0].clone();
    raw.geometry[group].images.push(copy);
    raw.geometry[group].topology.images_placed += 1;
    let first = root.min(group);
    raw.dictionaries.push(skpwright::unstable::raw::Attributes {
        owner: Owner::Image(first, raw.geometry[first].images.len()),
        dictionaries: vec![Dictionary {
            name: "d".into(),
            entries: vec![("k".into(), Value::Double(f64::NAN))],
            ..Default::default()
        }],
    });
    let findings = Model::from_raw(raw).validate();
    let subjects: Vec<_> = findings.iter().map(|f| f.subject).collect();
    assert_eq!(subjects, [skpwright::Subject::Model], "{findings:?}");
}

/// A snap's id is one a written file resolves too.
#[test]
fn a_snap_with_the_images_id_does_not_take_what_is_hidden() {
    let groups: Vec<_> = {
        let m = house();
        let placed = m.instances(Entities::Root).map(|i| m.instance(i).unwrap());
        let groups = placed.filter(|i| i.is_group());
        groups.filter_map(|i| i.definition()).collect()
    };
    let definitions = setup().m.as_raw().definitions.len();
    for held in 0..definitions {
        for &group in &groups {
            let Setup { m, image: id, .. } = setup();
            let mut raw = m.as_raw().clone();
            if Some(&raw.definitions[held].guid)
                == m.definition(m.image(id).unwrap().definition().unwrap())
                    .map(|d| d.guid().to_string())
                    .as_ref()
            {
                continue;
            }
            raw.features.snaps.push(skpwright::unstable::raw::Snap {
                definition: Some(held),
                pid: IMAGE_PID,
                ..Default::default()
            });
            let m = Model::from_raw(raw);
            let id = only_image(&m, Entities::Root);
            let to = Entities::Definition(group);
            keeps_what_is_hidden(m, id, to, &format!("snap in {held}, to {group:?}"));
        }
    }
}

/// A relationship of an image that gets a new id goes from the list it
/// leaves, as one of an image that keeps its id does.
#[test]
fn a_shared_id_leaves_no_relationship_behind() {
    let Setup {
        mut m,
        image: id,
        group,
        ..
    } = setup();
    let other = with_faces(&m)
        .into_iter()
        .find(|&w| w != Entities::Root && w != Entities::Definition(group))
        .expect("a third container with a face");
    let root = run_of(&m, Entities::Root).unwrap();
    let held = run_of(&m, other).unwrap();
    let instance = m.instances(Entities::Root).next().unwrap();
    let partner = m.instance(instance).unwrap().persistent_id();
    let mut raw = m.as_raw().clone();
    raw.geometry[held].mesh.faces[0].pid = IMAGE_PID;
    raw.geometry[root].relationships = vec![[IMAGE_PID, partner]];
    m = Model::from_raw(raw);
    let id_now = only_image(&m, Entities::Root);
    assert_eq!(id_now, id);
    m.move_image(id_now, Entities::Definition(group)).unwrap();
    coherent(&m);
    assert_eq!(
        m.as_raw().geometry[root].relationships,
        Vec::<[u32; 2]>::new()
    );
}

/// A relationship ties two entities of one container, so a moved placement
/// or image takes none with it.
#[test]
fn a_moved_entity_leaves_its_relationships_behind() {
    let Setup {
        mut m,
        image,
        group,
        ..
    } = setup();
    let edge: EntityId = m.edges(Entities::Root).next().unwrap().into();
    let placed = (m.instances(Entities::Root))
        .find(|&i| m.instance(i).unwrap().definition() != Some(group))
        .expect("another placement");
    for held in [EntityId::from(image), placed.into()] {
        m.add_relationship(Entities::Root, held, edge).unwrap();
    }
    assert_eq!(m.relationships(Entities::Root).len(), 2);
    let to = Entities::Definition(group);
    m.move_image(image, to).unwrap();
    assert_eq!(m.relationships(Entities::Root).len(), 1);
    m.move_instance(placed, to).unwrap();
    assert_eq!(m.relationships(Entities::Root), []);
    assert_eq!(m.relationships(to), []);
}

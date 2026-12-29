//! The values of entities through removals and moves: each goes with its
//! entity, is written in the container it was read in alone, and is counted
//! where it is not written.

use std::collections::{BTreeMap, BTreeSet};

use super::constants::{ConstKey, ConstOwner, Prints, TableId};
use super::{Carried, Kept};
use crate::constants::{EntityKind, OwnerKind, StreamField, ARCHIVE, STREAM};
use crate::{
    Anchor, CarriedFamily, DefinitionId, DefinitionKind, Diagnostic, DimensionData, Entities,
    ImageId, InstanceId, Model, NoteKind, ProcedureData, RawModel, Release, Transform, WriteEnv,
    WriteOptions,
};

fn corpus(file: &str) -> Model {
    let path = format!("{}/../../corpus/{file}", env!("CARGO_MANIFEST_DIR"));
    Model::parse(&std::fs::read(path).unwrap()).unwrap()
}

/// The model written at its own release and read again, and the count of the
/// note.
fn written(m: &Model) -> (Model, usize) {
    assert_eq!(m.as_raw().check_coherent(), Ok(()));
    let options = WriteOptions::new()
        .release(m.release().unwrap())
        .env(WriteEnv::new(1_700_000_000, 7));
    let out = m.to_bytes(&options.unchecked()).unwrap();
    let kind = NoteKind::CarriedValueReplaced(CarriedFamily::Constant);
    let note = out.notes.iter().find(|n| n.kind() == kind);
    let count = note.map_or(0, |n| n.count().unwrap());
    (Model::parse(&out.bytes).unwrap(), count)
}

/// The key of a value of the entity at `ordinal` of `kind` in `container`.
fn key(m: &Model, container: Option<usize>, kind: EntityKind, ordinal: usize) -> ConstKey {
    let archive = m.release().unwrap() >= Release::R2021;
    let table = if archive {
        let class = format!("flag bits on {}", format!("{kind:?}").to_lowercase());
        TableId::Archive(ARCHIVE.iter().position(|r| r.class == class).unwrap())
    } else {
        stream_row(StreamField::DrawbaseSoft, EntityKind::Drawn)
    };
    ConstKey {
        table,
        owner: ConstOwner::Entities { container, kind },
        ordinal: ordinal as u32,
    }
}

fn stream_row(field: StreamField, kind: EntityKind) -> TableId {
    let of = OwnerKind::Entities(kind);
    let row = (STREAM.iter()).position(|r| r.field == field && r.owner == of);
    TableId::Stream(row.unwrap())
}

const VALUE: [u8; 1] = [0x80];

/// `m` with a value at each of `keys`, as read from a file that holds them.
fn read_with(m: &Model, keys: &[ConstKey], value: &[u8]) -> Model {
    let mut m = written(m).0;
    for &key in keys {
        let print = Prints::new(&m.raw).of(&key).unwrap();
        let value = value.to_vec();
        m.raw.carried.constants.insert(key, Kept { print, value });
    }
    let (read, lost) = written(&m);
    assert_eq!((held(&read), lost), (keys.iter().copied().collect(), 0));
    read
}

/// The constants of entities; the file may hold others.
fn held(m: &Model) -> BTreeSet<ConstKey> {
    let all = m.raw.carried.constants.keys().copied();
    all.filter(|k| matches!(k.owner, ConstOwner::Entities { .. }))
        .collect()
}

fn ordinals(m: &Model) -> Vec<u32> {
    held(m).iter().map(|k| k.ordinal).collect()
}

fn shifted(x: f64) -> Transform {
    let mut t = Transform::IDENTITY;
    t.0[9] = x;
    t
}

/// The name of a container in the file, and the place of an entity along x,
/// which no other of its kind has.
type Spot = (Option<String>, EntityKind, i64);

fn spots(raw: &RawModel, container: Option<usize>, kind: EntityKind) -> Vec<Spot> {
    let definition = container.map(|d| &raw.definitions[d]);
    let map = definition.map(|d| d.map_index.unwrap());
    let run = raw.geometry.iter().find(|r| r.def_index == map);
    let x = |t: &[f64; 13]| t[9].round() as i64;
    let at: Vec<i64> = match (run, kind) {
        (Some(r), EntityKind::Instance) => r.placed.iter().map(|p| x(&p.transform)).collect(),
        (Some(r), EntityKind::Image) => r.images.iter().map(|p| x(&p.transform)).collect(),
        _ => Vec::new(),
    };
    let name = definition.map(|d| d.name.clone());
    at.into_iter().map(|x| (name.clone(), kind, x)).collect()
}

/// The entities the constants of `m` are of.
fn valued(m: &Model) -> BTreeSet<Spot> {
    let spot = |k: ConstKey| match k.owner {
        ConstOwner::Entities { container, kind } => {
            spots(&m.raw, container, kind)[k.ordinal as usize].clone()
        }
        owner => panic!("{owner:?}"),
    };
    held(m).into_iter().map(spot).collect()
}

#[derive(Clone, Copy)]
enum Id {
    Instance(InstanceId),
    Image(ImageId),
}

/// An entity that is still held, and whether it has a value.
struct Held {
    id: Id,
    x: i64,
    within: usize,
    valued: bool,
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Four instances and three images in the model, one more of each in a
/// definition of its own; and the containers.
fn crowded(m: &mut Model) -> [Entities; 3] {
    let placed = m.instances(Entities::Root).next().unwrap();
    let definition = m.instance(placed).unwrap().definition().unwrap();
    for id in m.instances(Entities::Root).collect::<Vec<_>>() {
        m.remove_instance(id).unwrap();
    }
    let mut add = |name| {
        let id = m.add_definition(name, DefinitionKind::Component).unwrap();
        Entities::Definition(id)
    };
    let within = [Entities::Root, add("first"), add("second")];
    let image = corpus("2026/image.skp");
    let id = image.images(Entities::Root).next().unwrap();
    let bytes = image.image(id).unwrap().image().to_vec();
    for (to, x) in [(0, 1), (0, 2), (0, 3), (0, 4), (1, 5)] {
        let at = shifted(f64::from(x));
        m.add_instance(within[to], definition, at).unwrap();
        if x > 1 {
            m.add_image(within[to], bytes.clone(), [10.0, 20.0], at)
                .unwrap();
        }
    }
    within
}

/// After every step of random removals and moves, the value of an entity
/// that is there is written for it, in the container it was read in, or
/// counted; that of one removed is counted while its list holds another.
fn no_value_is_lost_unsaid(file: &str) {
    let mut start = corpus(file);
    crowded(&mut start);
    let definition = |m: &Model, name: &str| -> usize {
        let mut all = m.raw.definitions.iter();
        all.position(|d| d.name == name).unwrap()
    };
    // As the file orders them.
    let start = written(&start).0;
    let first = Some(definition(&start, "first"));
    let keys = [
        key(&start, None, EntityKind::Instance, 0),
        key(&start, None, EntityKind::Instance, 2),
        key(&start, first, EntityKind::Instance, 0),
        key(&start, None, EntityKind::Image, 0),
        key(&start, None, EntityKind::Image, 1),
        key(&start, first, EntityKind::Image, 0),
    ];
    let start = read_with(&start, &keys, &VALUE);
    let named = |m: &Model, name| {
        let id = m.definitions().nth(definition(m, name)).unwrap();
        Entities::Definition(id)
    };
    let within = [
        Entities::Root,
        named(&start, "first"),
        named(&start, "second"),
    ];
    let names = [None, Some("first".to_string()), Some("second".to_string())];
    let of_file = valued(&start);
    assert_eq!(of_file.len(), keys.len());
    let mut all = Vec::new();
    for (n, &w) in within.iter().enumerate() {
        let instances = start.instances(w).map(Id::Instance);
        for id in instances.chain(start.images(w).map(Id::Image)) {
            let (kind, t) = match id {
                Id::Instance(i) => (EntityKind::Instance, start.instance(i).unwrap().transform()),
                Id::Image(i) => (EntityKind::Image, start.image(i).unwrap().transform()),
            };
            let x = t.0[9].round() as i64;
            let valued = of_file.contains(&(names[n].clone(), kind, x));
            all.push((id, x, n, valued));
        }
    }
    assert_eq!(all.len(), 9);
    let (mut kept, mut counted) = (0, 0);
    for seed in 1..=60u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut m = start.clone();
        let mut here: Vec<Held> = (all.iter())
            .map(|&(id, x, within, valued)| Held {
                id,
                x,
                within,
                valued,
            })
            .collect();
        // How many values each list held of entities since removed.
        let mut removed: BTreeMap<(usize, EntityKind), usize> = BTreeMap::new();
        let kind = |id| match id {
            Id::Instance(_) => EntityKind::Instance,
            Id::Image(_) => EntityKind::Image,
        };
        for step in 0..7 {
            let at = rng.below(here.len());
            let to = rng.below(4);
            if to == 3 {
                let gone = here.remove(at);
                match gone.id {
                    Id::Instance(i) => m.remove_instance(i).unwrap(),
                    Id::Image(i) => m.remove_image(i).unwrap(),
                }
                let list = removed.entry((gone.within, kind(gone.id))).or_default();
                *list += usize::from(gone.valued);
            } else {
                match here[at].id {
                    Id::Instance(i) => m.move_instance(i, within[to]).unwrap(),
                    Id::Image(i) => m.move_image(i, within[to]).unwrap(),
                }
                here[at].within = to;
            }
            let (again, lost) = written(&m);
            let written = valued(&again);
            let left: BTreeSet<Spot> = (here.iter().filter(|h| h.valued))
                .map(|h| (names[h.within].clone(), kind(h.id), h.x))
                .collect();
            let what = format!("{file} seed {seed} step {step}");
            assert!(written.is_subset(&left), "{what}: {written:?} of {left:?}");
            let listed =
                |l: &(usize, EntityKind)| here.iter().any(|h| (h.within, kind(h.id)) == *l);
            let gone: usize = (removed.iter().filter(|r| listed(r.0))).map(|r| r.1).sum();
            assert_eq!(written.len() + lost, left.len() + gone, "{what}");
            kept += written.len();
            counted += lost;
        }
    }
    assert!(kept > 0 && counted > 0, "{kept} {counted}");
}

#[test]
fn no_value_of_an_archive_file_is_lost_unsaid() {
    no_value_is_lost_unsaid("2026/box-component-two-instances.skp");
}

#[test]
fn no_value_of_a_stream_file_is_lost_unsaid() {
    no_value_is_lost_unsaid("2017/box-component-two-instances.skp");
}

/// Of three dimensions alike, the first is removed: the list is as read
/// again, and the value is of the second's end, now the first's.
#[test]
fn the_value_of_a_dimensions_anchor_closes_up_after_a_removal() {
    let mut m = corpus("2017/box-component.skp");
    let add = |m: &mut Model| {
        let (from, to) = ([0.0; 3], [9.0, 0.0, 0.0]);
        let (from, to) = (Anchor::Point(from), Anchor::Point(to));
        // The font a file gives those read.
        let held = m.dimensions(Entities::Root).next();
        let font = held.and_then(|d| m.dimension(d)?.font());
        let data = DimensionData {
            font,
            ..Default::default()
        };
        m.add_dimension(Entities::Root, from, to, data).unwrap()
    };
    add(&mut m);
    add(&mut m);
    let end_of_second = ConstKey {
        table: stream_row(StreamField::AnchorFour, EntityKind::Anchored),
        owner: ConstOwner::Entities {
            container: None,
            kind: EntityKind::Dimension,
        },
        ordinal: 3,
    };
    let mut m = read_with(&m, &[end_of_second], &[7, 0, 0, 0]);
    add(&mut m);
    assert_eq!(written(&m).1, 1);
    let first = m.dimensions(Entities::Root).next().unwrap();
    m.remove_dimension(first).unwrap();
    let (again, lost) = written(&m);
    assert_eq!(
        (ordinals(&m), ordinals(&again), lost),
        (vec![1], vec![1], 0)
    );
}

/// The results of a procedure count on after the placements beside them,
/// one added, moved in or taken out.
#[test]
fn the_value_of_a_procedures_result_follows_the_placements_before_it() {
    let mut m = corpus("2026/box-component-two-instances.skp");
    m = Model::parse(
        &m.to_bytes(&WriteOptions::new().release(Release::R2027))
            .unwrap()
            .bytes,
    )
    .unwrap();
    let placed: Vec<_> = m.instances(Entities::Root).collect();
    let part = m.instance(placed[0]).unwrap().definition().unwrap();
    let made = m.add_definition("made", DefinitionKind::Component).unwrap();
    for x in [1.0, 2.0] {
        m.add_instance(Entities::Definition(made), part, shifted(x))
            .unwrap();
    }
    let result = |x| crate::ProcedureResult {
        definition: Some(part),
        transform: shifted(x),
        ..Default::default()
    };
    let data = ProcedureData {
        name: "copy".into(),
        results: vec![result(5.0), result(6.0)],
        ..Default::default()
    };
    m.add_procedure(made, data).unwrap();
    let m = written(&m).0;
    let place = (m.raw.definitions.iter()).position(|d| d.name == "made");
    let second_result = key(&m, place, EntityKind::Instance, 3);
    let read = read_with(&m, &[second_result], &VALUE);
    let within = Entities::Definition(made_in(&read));
    let part = read
        .instance(read.instances(within).next().unwrap())
        .unwrap();
    let part = part.definition().unwrap();

    // One before it removed: a stale place would be past the list.
    let mut m = read.clone();
    let first = m.instances(within).next().unwrap();
    m.remove_instance(first).unwrap();
    let (again, lost) = written(&m);
    assert_eq!((ordinals(&m), ordinals(&again), lost), (vec![2], vec![], 1));

    // One added and removed: as read.
    let mut m = read.clone();
    let id = m.add_instance(within, part, shifted(9.0)).unwrap();
    assert_eq!((ordinals(&m), written(&m).1), (vec![4], 1));
    m.remove_instance(id).unwrap();
    let (again, lost) = written(&m);
    assert_eq!((held(&again), lost), (held(&read), 0));

    // One moved in and out again.
    let mut m = read.clone();
    let id = m.instances(Entities::Root).next().unwrap();
    m.move_instance(id, within).unwrap();
    assert_eq!((ordinals(&m), written(&m).1), (vec![4], 1));
    m.move_instance(id, Entities::Root).unwrap();
    let (again, lost) = written(&m);
    assert_eq!((held(&again), lost), (held(&read), 0));

    // The procedure taken out, its results with it.
    let mut m = read.clone();
    let id = m.procedures().next().unwrap();
    m.remove_procedure(id).unwrap();
    assert_eq!(written(&m).1, 1);
}

fn made_in(m: &Model) -> DefinitionId {
    let mut all = m.definitions();
    all.find(|&d| m.definition(d).unwrap().name() == "made")
        .unwrap()
}

/// Of a definition's only instance and the last image of the model, each
/// with a value: moved elsewhere it is counted, and moved back it is written.
#[test]
fn a_value_is_written_again_where_it_was_read() {
    for file in [
        "2017/box-component-two-instances.skp",
        "2026/box-component-two-instances.skp",
    ] {
        let mut m = corpus(file);
        crowded(&mut m);
        let m = written(&m).0;
        let named = |name: &str| {
            let mut all = m.raw.definitions.iter();
            all.position(|d| d.name == name).unwrap()
        };
        let keys = [
            key(&m, Some(named("first")), EntityKind::Instance, 0),
            key(&m, None, EntityKind::Image, 2),
        ];
        let read = read_with(&m, &keys, &VALUE);
        let within = |name: &str| {
            let mut all = read.definitions();
            let d = all.find(|&d| read.definition(d).unwrap().name() == name);
            Entities::Definition(d.unwrap())
        };
        let (first, second) = (within("first"), within("second"));
        let instance = read.instances(first).next().unwrap();
        assert_eq!(read.instances(first).count(), 1);
        let image = read.images(Entities::Root).last().unwrap();
        let outcome = |m: &Model| {
            let (again, lost) = written(m);
            (held(&again), lost)
        };

        let mut m = read.clone();
        m.move_instance(instance, second).unwrap();
        m.move_image(image, second).unwrap();
        assert_eq!(outcome(&m), (BTreeSet::new(), 2), "{file}");
        m.move_instance(instance, first).unwrap();
        assert_eq!(outcome(&m), (BTreeSet::from([keys[0]]), 1), "{file}");
        m.move_image(image, Entities::Root).unwrap();
        assert_eq!(outcome(&m), (held(&read), 0), "{file}");
    }
}

/// A definition without a map index has a run that is no container's: the
/// value of an instance moved there stays with its old list, which counts it,
/// and takes the place of no other.
#[test]
fn a_move_into_a_definition_without_a_map_index_overwrites_no_value() {
    let mut m = corpus("2026/box-component-two-instances.skp");
    let id = m.instances(Entities::Root).next().unwrap();
    let part = m.instance(id).unwrap().definition().unwrap();
    m.add_instance(Entities::Root, part, shifted(90.0)).unwrap();
    let keys = [0, 1, 2].map(|at| key(&m, None, EntityKind::Instance, at));
    let mut m = read_with(&m, &keys, &VALUE);
    m.add_definition("to", DefinitionKind::Component).unwrap();
    let mut raw = m.into_raw();
    let to = raw.definitions.last_mut().unwrap();
    to.map_index = None;
    let mut m = Model::from_raw(raw);
    let to = m.definitions().last().unwrap();
    let middle = m.instances(Entities::Root).nth(1).unwrap();
    m.move_instance(middle, Entities::Definition(to)).unwrap();
    assert_eq!(m.instances(Entities::Root).count(), 2);
    assert_eq!(held(&m).len(), 3);
    let (again, lost) = written(&m);
    assert_eq!(held(&again).len() + lost, 3);
}

/// An instance with a value moved into a group: the note counts the value,
/// and but for it and the move the file written is that of the model read.
#[test]
fn a_moved_instance_and_its_value_are_all_that_changes() {
    for file in ["2017/box-component.skp", "2026/box-component.skp"] {
        let mut m = corpus(file);
        let id = m.instances(Entities::Root).next().unwrap();
        let part = m.instance(id).unwrap().definition().unwrap();
        m.remove_instance(id).unwrap();
        let at = Transform::IDENTITY;
        m.add_group(Entities::Root, "", at).unwrap();
        // At the end of its list, where a move puts it.
        m.add_instance(Entities::Root, part, at).unwrap();
        let of_part = key(&m, None, EntityKind::Instance, 1);
        let m = read_with(&m, &[of_part], &VALUE);
        let group = |m: &Model| {
            let mut all = m.definitions();
            let d = all.find(|&d| m.definition(d).unwrap().kind() == DefinitionKind::Group);
            Entities::Definition(d.unwrap())
        };
        // The component's instance, not the group's.
        let of_component = |m: &Model, within| {
            let mut all = m.instances(within);
            all.find(|&i| !m.instance(i).unwrap().is_group()).unwrap()
        };
        let mut moved = m.clone();
        let id = of_component(&m, Entities::Root);
        moved.move_instance(id, group(&m)).unwrap();
        let (mut back, lost) = written(&moved);
        assert_eq!((held(&back), lost), (BTreeSet::new(), 1), "{file}");
        assert_eq!(back.instances(group(&back)).count(), 1, "{file}");

        // Put back in the file read, it leaves nothing but the value.
        let id = of_component(&back, group(&back));
        back.move_instance(id, Entities::Root).unwrap();
        let text = |m: &Model| {
            let mut raw = written(m).0.into_raw();
            raw.carried = Carried::default();
            // Of the value read.
            let unusual = |d: &Diagnostic| matches!(d, Diagnostic::UnusualValue { .. });
            raw.diagnostics.retain(|d| !unusual(d));
            format!("{raw:#?}")
        };
        let (a, b) = (text(&m), text(&back));
        let differ: Vec<_> = a.lines().zip(b.lines()).filter(|(a, b)| a != b).collect();
        assert_eq!((differ, a.len()), (vec![], b.len()), "{file}");
    }
}

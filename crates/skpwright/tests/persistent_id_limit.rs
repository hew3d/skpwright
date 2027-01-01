//! A model whose persistent ids reach the top of the 32-bit range writes
//! whole at every release, and by content. A writer takes its new ids
//! from the gaps below the greatest id, never hands out `u32::MAX`, and
//! writes an entity that holds `u32::MAX` under another id.
//!
//! The model is `corpus/2017/box.skp` with ids set near the top.
#![cfg(feature = "unstable")]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Mutex;

use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveDocument, Body, Record};
use skpwright::{
    Anchor, DefinitionKind, Diagnostic, DimensionData, Entities, FaceId, GuideData, Model, Note,
    NoteKind, OwnerId, ProcedureData, ProcedureResult, Release, SnapData, Subject, TextData,
    Transform, WriteEnv, WriteOptions,
};

const TOP: u32 = u32::MAX;
/// The faces of `box.skp`, over all its entity lists.
const FACES: usize = 38;

fn env() -> WriteEnv {
    WriteEnv::new(1_800_000_000, 5)
}

/// What a write is asked for.
#[derive(Debug, Clone, Copy)]
enum Target {
    Release(Release),
    ByContent,
}

impl Target {
    fn all() -> impl Iterator<Item = Target> {
        let releases = Release::ALL.iter().map(|&r| Target::Release(r));
        releases.chain([Target::ByContent])
    }

    /// Whether the written file stores persistent ids.
    fn stores_ids(self) -> bool {
        match self {
            Target::Release(r) => r >= Release::R2017,
            Target::ByContent => true,
        }
    }

    fn write(self, m: &Model) -> Result<(Vec<u8>, Vec<Note>), String> {
        match self {
            Target::Release(r) => {
                let options = WriteOptions::new().release(r).env(env());
                let w = m.to_bytes(&options).map_err(|e| e.to_string())?;
                Ok((w.bytes, w.notes))
            }
            Target::ByContent => {
                let doc = ArchiveDocument::from_model_with(m.as_raw(), env())
                    .map_err(|e| e.to_string())?;
                let bytes = doc.write().map_err(|e| e.to_string())?;
                Ok((bytes, doc.notes().to_vec()))
            }
        }
    }
}

fn corpus_box() -> Model {
    Model::parse(&common::corpus_bytes("2017/box.skp")).unwrap()
}

/// The box after `edit` of its first entity list that has faces.
fn edited(edit: impl FnOnce(&mut skpwright::unstable::raw::GeometryRun)) -> Model {
    let mut raw = corpus_box().into_raw();
    let run = raw.geometry.iter_mut().find(|r| !r.mesh.faces.is_empty());
    edit(run.unwrap());
    Model::from_raw(raw)
}

/// The box with one face holding `pid`.
fn holding(pid: u32) -> Model {
    edited(|r| r.mesh.faces[0].pid = pid)
}

/// The control: room above the greatest id for every id a write gives.
fn control() -> Model {
    holding(TOP - 30)
}

/// The ids of everything but vertices, and of the vertices, without 0.
fn ids(m: &RawModel) -> (Vec<u32>, Vec<u32>) {
    let (mut others, mut vertices) = (Vec::new(), Vec::new());
    for r in &m.geometry {
        others.extend(r.mesh.faces.iter().map(|f| f.pid));
        others.extend(r.mesh.edges.iter().map(|e| e.pid));
        others.extend(r.placed.iter().map(|p| p.pid));
        others.extend(r.curves.iter().map(|c| c.pid));
        vertices.extend(r.mesh.vertex_pids.iter().copied());
    }
    others.retain(|&p| p != 0);
    vertices.retain(|&p| p != 0);
    others.sort_unstable();
    vertices.sort_unstable();
    (others, vertices)
}

fn repeats(sorted: &[u32]) -> usize {
    sorted.windows(2).filter(|w| w[0] == w[1]).count()
}

fn face_count(m: &RawModel) -> usize {
    m.geometry.iter().map(|r| r.mesh.faces.len()).sum()
}

fn diagnostics(m: &RawModel) -> Vec<String> {
    (m.diagnostics.iter())
        .map(|d| match d {
            Diagnostic::Skipped { class, .. } => format!("skipped {class}"),
            other => format!("{other:?}"),
        })
        .collect()
}

type Written = (Vec<u8>, Vec<Note>);

/// The write of `which` model at `target`, made once.
fn written_once(which: &'static str, model: fn() -> Model, target: Target) -> Written {
    static HELD: Mutex<BTreeMap<String, Written>> = Mutex::new(BTreeMap::new());
    let key = format!("{which} {target:?}");
    let held = HELD
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
        .cloned();
    held.unwrap_or_else(|| {
        let made = target.write(&model()).expect("a reference write");
        let mut all = HELD.lock().unwrap_or_else(|e| e.into_inner());
        all.entry(key).or_insert(made).clone()
    })
}

/// The box as it is, with no large id: the original.
fn original_file(target: Target) -> Written {
    written_once("original", corpus_box, target)
}

fn control_file(target: Target) -> Written {
    written_once("control", control, target)
}

/// The diagnostics of `bytes` that `reference` lacks, each as often as it
/// comes.
fn beyond(bytes: &[u8], reference: &[u8]) -> Vec<String> {
    let mut expected = diagnostics(&RawModel::parse(reference).unwrap());
    let mut new = diagnostics(&RawModel::parse(bytes).unwrap());
    new.retain(|d| match expected.iter().position(|e| e == d) {
        Some(at) => {
            expected.swap_remove(at);
            false
        }
        None => true,
    });
    new
}

/// The diagnostics of `bytes` that the original's file at `target` lacks.
fn new_diagnostics(bytes: &[u8], target: Target) -> Vec<String> {
    beyond(bytes, &original_file(target).0)
}

/// Whether `d` is a continuous walk that `reference` reports too, from
/// another base.
fn walk_base_alone(d: &str, reference: &[u8]) -> bool {
    const WALK: &str = "ContinuousWalk {";
    let expected = diagnostics(&RawModel::parse(reference).unwrap());
    d.starts_with(WALK) && expected.iter().any(|e| e.starts_with(WALK))
}

fn images(bytes: &[u8]) -> Vec<(String, usize)> {
    match ArchiveDocument::open(bytes) {
        Ok(doc) => common::images(&doc),
        Err(_) => Vec::new(),
    }
}

/// Every difference in content between two read-backs.
fn differences(a: &[u8], b: &[u8]) -> Vec<String> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _held = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (x, y) = (RawModel::parse(a).unwrap(), RawModel::parse(b).unwrap());
    common::LISTING.store(true, Relaxed);
    common::SAME_GUID_ALLOWED.store(true, Relaxed);
    common::UNUSUAL_VALUES_ALLOWED.store(true, Relaxed);
    common::DIFFERENCES.lock().unwrap().clear();
    common::compare_models(&x, &y, "control vs top", false, [images(a), images(b)]);
    // Between stream files that leaves out fonts, links, attributes and
    // features.
    if x.container == skpwright::Container::Stream {
        common::group("everything else", || {
            common::everything_else(&x, &y, [Vec::new(), Vec::new()], "control vs top", false)
        });
    }
    std::mem::take(&mut *common::DIFFERENCES.lock().unwrap())
}

/// Every value of a file with the ids blanked: which values are ids and
/// whether each is 0 stays.
fn values_without_ids(bytes: &[u8]) -> Vec<(String, String)> {
    (leaves(bytes).unwrap().into_iter())
        .map(|l| {
            let value = match &l.value {
                LeafValue::Ids(v) => format!("{:?}", v.iter().map(|&p| p != 0).collect::<Vec<_>>()),
                _ if l.path == "File17.root[3]" || l.path == "model.dat/01f4/01f5/03e8/03e9" => {
                    "next".into()
                }
                other => format!("{other:?}"),
            };
            (l.path, value)
        })
        .collect()
}

/// The first values that differ between two files, ids apart.
fn value_differences(a: &[u8], b: &[u8]) -> Option<String> {
    let (a, b) = (values_without_ids(a), values_without_ids(b));
    if a == b {
        return None;
    }
    let at = a.iter().zip(&b).position(|(x, y)| x != y);
    let at = at.unwrap_or(a.len().min(b.len()));
    let short =
        |v: Option<&(String, String)>| format!("{v:?}").chars().take(200).collect::<String>();
    Some(format!(
        "{} vs {} values, first at {at}: {} vs {}",
        a.len(),
        b.len(),
        short(a.get(at)),
        short(b.get(at))
    ))
}

/// The payload split into whole `tag | u32 length | payload` records.
fn split(b: &[u8]) -> Option<Vec<(u16, &[u8])>> {
    let mut out = Vec::new();
    let mut o = 0usize;
    while o < b.len() {
        let head = b.get(o..o + 6)?;
        let len = u32::from_le_bytes(head[2..6].try_into().unwrap()) as usize;
        let payload = b.get(o + 6..(o + 6).checked_add(len)?)?;
        out.push((u16::from_le_bytes([head[0], head[1]]), payload));
        o += 6 + len;
    }
    (!out.is_empty()).then_some(out)
}

/// Every id record and next-id record of a record's payload, with its path.
fn id_records(tag: u16, b: &[u8], path: &mut Vec<u16>, out: &mut Vec<(Vec<u16>, Vec<u8>)>) {
    path.push(tag);
    if tag == 0x05DE || tag == 0x03E9 {
        out.push((path.clone(), b.to_vec()));
    } else if let Some(parts) = split(b) {
        for (t, p) in parts {
            id_records(t, p, path, out);
        }
    }
    path.pop();
}

fn tree_of(bytes: &[u8]) -> Record {
    ArchiveDocument::open(bytes).unwrap().tree().unwrap()
}

/// The widest id record of an archive file, read from the records: the
/// leaves cut an id to 32 bits.
fn widest_id(bytes: &[u8]) -> usize {
    fn walk(r: &Record, out: &mut Vec<(Vec<u16>, Vec<u8>)>) {
        match &r.body {
            Body::Kids(kids) => kids.iter().for_each(|k| walk(k, out)),
            Body::Leaf(b) => id_records(r.tag, b, &mut Vec::new(), out),
        }
    }
    let mut found = Vec::new();
    walk(&tree_of(bytes), &mut found);
    assert!(!found.is_empty(), "no id record");
    found.iter().map(|(_, b)| b.len()).max().unwrap_or(0)
}

fn is_archive(target: Target) -> bool {
    match target {
        Target::Release(r) => r >= Release::R2021,
        Target::ByContent => true,
    }
}

/// The objects that hold each id in a written file, by the path of the id.
fn holders(bytes: &[u8], target: Target) -> BTreeMap<u32, Vec<String>> {
    let mut out: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for leaf in leaves(bytes).unwrap() {
        let path = leaf.path.as_str();
        let own = if is_archive(target) {
            path.ends_with("/05de")
        } else {
            // A line style stores its one id twice.
            path.ends_with("pre.pid") || (path.ends_with(".pid2") && path != "LineStyle17.pid2")
        };
        if let (true, LeafValue::Ids(v)) = (own, &leaf.value) {
            for &id in v.iter().filter(|&&id| id != 0) {
                out.entry(id).or_default().push(leaf.path.clone());
            }
        }
    }
    out
}

/// The holders beyond the first of each id.
fn surplus(bytes: &[u8], target: Target) -> usize {
    holders(bytes, target).values().map(|h| h.len() - 1).sum()
}

/// The id of every entity of `m`, beside what the entity is.
fn ids_by_content(m: &RawModel) -> BTreeMap<String, Vec<u32>> {
    let mut out: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let definition = |map: Option<usize>| {
        map.and_then(|i| m.definitions.iter().find(|d| d.map_index == Some(i)))
            .map_or(String::new(), |d| d.name.clone())
    };
    for r in &m.geometry {
        let within = definition(r.def_index);
        let mut add =
            |key: String, id: u32| out.entry(format!("{within}|{key}")).or_default().push(id);
        let point = |i: u32| r.mesh.vertices[i as usize].map(|x| (x * 1e6).round() as i64);
        let ends = |e: &skpwright::unstable::raw::MeshEdge| {
            let mut p = [point(e.v0), point(e.v1)];
            p.sort_unstable();
            p
        };
        for (i, &id) in r.mesh.vertex_pids.iter().enumerate() {
            add(format!("vertex {:?}", point(i as u32)), id);
        }
        for e in &r.mesh.edges {
            add(format!("edge {:?}", ends(e)), e.pid);
        }
        for f in &r.mesh.faces {
            let mut ring: Vec<_> = f.outer.iter().map(|&i| point(i)).collect();
            ring.sort_unstable();
            add(
                format!(
                    "face {ring:?} {:?}",
                    f.normal.map(|x| (x * 1e6).round() as i64)
                ),
                f.pid,
            );
        }
        for (i, c) in r.curves.iter().enumerate() {
            let mut members: Vec<_> = (r.mesh.edges.iter())
                .filter(|e| e.curve == Some(i as u32))
                .map(ends)
                .collect();
            members.sort_unstable();
            add(format!("curve {members:?}"), c.pid);
        }
        for p in &r.placed {
            let place = p.transform.map(|x| (x * 1e6).round() as i64);
            add(format!("instance {place:?}"), p.pid);
        }
    }
    out.values_mut().for_each(|v| v.sort_unstable());
    out
}

/// Every entity of `m` reads back with its own id: only one that holds
/// `u32::MAX` or none has another.
fn ids_kept(m: &RawModel, back: &RawModel) -> Vec<String> {
    let (own, got) = (ids_by_content(m), ids_by_content(back));
    if own.keys().ne(got.keys()) {
        return vec!["the entities differ".into()];
    }
    (own.iter().zip(got.values()))
        .filter(|((_, a), b)| {
            let free = a.iter().filter(|&&p| p == TOP || p == 0).count();
            let mut left = (*b).clone();
            let mut moved = 0;
            for p in a.iter().filter(|&&p| p != TOP && p != 0) {
                match left.iter().position(|x| x == p) {
                    Some(at) => {
                        left.swap_remove(at);
                    }
                    None => moved += 1,
                }
            }
            moved != 0 || a.len() != b.len() || left.len() != free || left.contains(&TOP)
        })
        .map(|((key, a), b)| format!("{key}: {a:?} read back as {b:?}"))
        .take(5)
        .collect()
}

/// The notes of a write against the reference's: the same, with exactly
/// one more of `RenumberedPersistentId` where `renumbered` is its subject.
fn check_notes(
    notes: &[Note],
    reference: &[Note],
    renumbered: Option<Subject>,
    target: Target,
) -> Result<(), String> {
    let mut expected = reference.to_vec();
    let mut extra = Vec::new();
    for note in notes {
        match expected.iter().position(|n| n == note) {
            Some(at) => {
                expected.remove(at);
            }
            None => extra.push(note),
        }
    }
    let wanted = match renumbered {
        Some(subject) => {
            extra.len() == 1
                && extra[0].kind() == NoteKind::RenumberedPersistentId
                && extra[0].subject() == Some(subject)
        }
        None => extra.is_empty(),
    };
    if !wanted || !expected.is_empty() {
        return Err(format!(
            "{target:?}: notes added {extra:?}, gone {expected:?}, wanted {renumbered:?}"
        ));
    }
    Ok(())
}

/// The ids a written file holds and the next id it declares.
fn stored_ids(bytes: &[u8], target: Target) -> Result<(BTreeSet<u32>, u32), String> {
    let archive = match target {
        Target::Release(r) => r >= Release::R2021,
        Target::ByContent => true,
    };
    let (mut held, mut next) = (BTreeSet::new(), None);
    for leaf in leaves(bytes).unwrap() {
        let path = leaf.path.as_str();
        let (is_id, is_next) = if archive {
            (
                path.ends_with("/05de"),
                path == "model.dat/01f4/01f5/03e8/03e9",
            )
        } else {
            (
                path.ends_with("pre.pid") || path.ends_with(".pid2"),
                path == "File17.root[3]",
            )
        };
        if is_id {
            match &leaf.value {
                LeafValue::Ids(v) => held.extend(v.iter().copied().filter(|&p| p != 0)),
                other => return Err(format!("{target:?}: {path} holds {other:?}")),
            }
        }
        if is_next {
            next = match &leaf.value {
                LeafValue::Int(v) => u32::try_from(*v).ok(),
                LeafValue::Ids(v) => v.first().copied(),
                other => return Err(format!("{target:?}: next id is {other:?}")),
            };
        }
    }
    let next = next.ok_or_else(|| format!("{target:?}: no next id of 32 bits"))?;
    Ok((held, next))
}

/// The next-id word is one past the greatest id written, and free.
fn check_next_id(bytes: &[u8], target: Target) -> Result<(), String> {
    let (held, next) = stored_ids(bytes, target)?;
    let greatest = held.last().copied().unwrap_or(0);
    if greatest == TOP {
        return Err(format!("{target:?}: u32::MAX is written"));
    }
    if held.contains(&next) || next != greatest + 1 {
        return Err(format!(
            "{target:?}: next id {next} with greatest id written {greatest}"
        ));
    }
    Ok(())
}

/// Writes `m` at `target`: the file reads back with no diagnostic the
/// original's lacks and the content of the control's file, holds every
/// entity's id where the release stores ids, holds no id twice, and
/// declares a free next id. An entity of `m` that holds `u32::MAX` is the
/// one whose id differs, and the one note beyond the control's names it.
fn check_write(m: &Model, target: Target) -> Result<(), String> {
    check_write_against(m, target, control_file(target))
}

/// [`check_write`] with another write as the control's.
fn check_write_against(m: &Model, target: Target, control: Written) -> Result<(), String> {
    let (control_bytes, control_notes) = control;
    let (bytes, notes) = target
        .write(m)
        .map_err(|e| format!("{target:?}: refused: {e}"))?;
    let back = RawModel::parse(&bytes).map_err(|e| format!("{target:?}: read back: {e}"))?;
    let new = new_diagnostics(&bytes, target);
    if !new.is_empty() {
        return Err(format!("{target:?}: read back with {new:?}"));
    }
    if face_count(&back) != FACES {
        return Err(format!("{target:?}: {} faces", face_count(&back)));
    }
    let diffs = differences(&control_bytes, &bytes);
    if !diffs.is_empty() {
        return Err(format!("{target:?}: content differs: {diffs:?}"));
    }
    if let Some(d) = value_differences(&control_bytes, &bytes) {
        return Err(format!("{target:?}: values differ: {d}"));
    }
    let (got, got_vertices) = ids(&back);
    if repeats(&got) + repeats(&got_vertices) != 0 {
        return Err(format!("{target:?}: repeated ids read back"));
    }
    let renumbered = (target.stores_ids() && ids(m.as_raw()).0.contains(&TOP))
        .then(|| Subject::Owner(OwnerId::Face(face_holding(m, TOP))));
    check_notes(&notes, &control_notes, renumbered, target)?;
    if !target.stores_ids() {
        return Ok(());
    }
    let moved = ids_kept(m.as_raw(), &back);
    if !moved.is_empty() {
        return Err(format!("{target:?}: ids of the model changed: {moved:?}"));
    }
    if is_archive(target) && widest_id(&bytes) > 4 {
        return Err(format!("{target:?}: an id wider than four bytes"));
    }
    let allowed = surplus(&original_file(target).0, target);
    if surplus(&bytes, target) != allowed {
        let shared: Vec<_> = (holders(&bytes, target).into_iter())
            .filter(|(_, h)| h.len() > 1)
            .take(3)
            .collect();
        return Err(format!("{target:?}: ids held twice: {shared:?}"));
    }
    check_next_id(&bytes, target)
}

#[track_caller]
fn writes_whole_everywhere(m: &Model) {
    let failures: Vec<String> = Target::all()
        .filter_map(|t| check_write(m, t).err())
        .collect();
    assert!(failures.is_empty(), "{failures:#?}");
}

/// A carried value follows the id the file held, so a model whose ids were
/// edited is compared with one whose same entities were edited too, each to
/// an id of its own out of the way.
#[track_caller]
fn writes_whole_beside(m: &Model, faces: usize, edges: usize, vertices: usize) {
    let reference = edited(|r| {
        let mut next = TOP - 100;
        let mut one = || {
            next -= 1;
            next
        };
        r.mesh
            .faces
            .iter_mut()
            .take(faces)
            .for_each(|f| f.pid = one());
        r.mesh
            .edges
            .iter_mut()
            .take(edges)
            .for_each(|e| e.pid = one());
        r.mesh
            .vertex_pids
            .iter_mut()
            .take(vertices)
            .for_each(|p| *p = one());
    });
    let failures: Vec<String> = Target::all()
        .filter_map(|t| {
            let control = t.write(&reference).expect("the reference writes");
            check_write_against(m, t, control).err()
        })
        .collect();
    assert!(failures.is_empty(), "{failures:#?}");
}

fn findings(m: &Model) -> Vec<String> {
    m.validate().iter().map(|f| format!("{f:?}")).collect()
}

#[test]
fn a_greatest_id_one_below_the_last_writes_whole() {
    let m = holding(TOP - 1);
    assert_eq!(face_count(m.as_raw()), FACES);
    assert_eq!(findings(&m), findings(&corpus_box()));
    writes_whole_everywhere(&m);
}

/// One new id is needed, and only one: at 2017 and 2018 an edge without
/// an id is the only object that takes one.
#[test]
fn one_new_id_one_below_the_last_leaves_the_next_id_free() {
    let m = edited(|r| {
        r.mesh.faces[0].pid = TOP - 1;
        r.mesh.edges[0].pid = 0;
    });
    let mut failures = Vec::new();
    for target in Target::all().filter(|t| t.stores_ids()) {
        match target.write(&m) {
            Err(e) => failures.push(format!("{target:?}: refused: {e}")),
            Ok((bytes, _)) => {
                if let Err(e) = check_next_id(&bytes, target) {
                    failures.push(e);
                }
                let new = new_diagnostics(&bytes, target);
                if !new.is_empty() {
                    failures.push(format!("{target:?}: {new:?}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The face of `m` that holds `pid`.
fn face_holding(m: &Model, pid: u32) -> FaceId {
    let mut lists = vec![Entities::Root];
    lists.extend(m.definitions().map(Entities::Definition));
    (lists.into_iter().flat_map(|l| m.faces(l)))
        .find(|&f| m.face(f).unwrap().persistent_id() == pid)
        .expect("the face")
}

#[test]
fn a_model_holding_the_last_id_writes_whole_and_says_so() {
    let m = holding(TOP);
    let before = format!("{:?}", m.as_raw());
    assert_eq!(findings(&m), findings(&corpus_box()));
    writes_whole_everywhere(&m);
    assert_eq!(
        before,
        format!("{:?}", m.as_raw()),
        "a write changed the model"
    );
}

/// The reference files themselves: a large id alone raises nothing.
#[test]
fn a_large_id_raises_no_diagnostic() {
    for target in Target::all() {
        for (what, bytes) in [
            ("original", original_file(target).0),
            ("control", control_file(target).0),
            ("MAX-1", target.write(&holding(TOP - 1)).unwrap().0),
        ] {
            let found = diagnostics(&RawModel::parse(&bytes).unwrap());
            let usual = |d: &String| {
                !is_archive(target) && (d == "WholeFile" || d.starts_with("ContinuousWalk {"))
            };
            assert!(found.iter().all(usual), "{what}, {target:?}: {found:?}");
        }
        assert_eq!(
            beyond(&control_file(target).0, &original_file(target).0),
            Vec::<String>::new(),
            "{target:?}"
        );
    }
}

/// Ids of materials, layers, styles and definitions that a gap would fall
/// on, were they not held.
fn low_ids(face: u32) -> Model {
    let mut json = holding(face).to_json();
    for (key, value) in [
        ("layers", "[[0,[1,2]]]"),
        ("definitions", "[[0,3]]"),
        ("materials", "[[0,4]]"),
        ("styles", "[[0,5]]"),
        ("fonts", "[[0,6]]"),
    ] {
        json = with_side_list(&json, key, value);
    }
    Model::from_json(&json).unwrap().model
}

/// What holds the ids up to 10 in a written file.
fn low_holders(bytes: &[u8], target: Target) -> BTreeMap<u32, Vec<String>> {
    let mut held = holders(bytes, target);
    held.retain(|&id, _| id <= 10);
    held
}

/// A write that takes gap ids takes none that an object other than an
/// entity holds, and those objects keep theirs.
#[test]
fn a_gap_id_is_none_that_another_object_holds() {
    let mut failures = Vec::new();
    for target in Target::all().filter(|t| t.stores_ids()) {
        let reference = target.write(&low_ids(TOP - 30)).unwrap().0;
        let low = low_holders(&reference, target);
        assert!(
            low.contains_key(&1) && low.contains_key(&3),
            "{target:?}: {low:?}"
        );
        for top in [TOP - 1, TOP] {
            let bytes = target.write(&low_ids(top)).unwrap().0;
            let got = low_holders(&bytes, target);
            // A gap may be one of the free low ids; a held one keeps its
            // holder alone.
            for (id, held) in &low {
                if got.get(id) != Some(held) {
                    failures.push(format!(
                        "{target:?}, {top}: id {id}: {held:?} to {:?}",
                        got.get(id)
                    ));
                }
            }
            if surplus(&bytes, target) != surplus(&reference, target) {
                failures.push(format!("{target:?}, {top}: ids held twice"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The same checks between the ids where a write takes some new ids above
/// the greatest and some from gaps.
#[test]
fn every_id_near_the_last_writes_whole() {
    let mut failures = Vec::new();
    for top in TOP - 20..TOP - 1 {
        let m = holding(top);
        for target in Target::all() {
            if let Err(e) = check_write(&m, target) {
                failures.push(format!("MAX-{}: {e}", TOP - top));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{:#?}",
        &failures[..failures.len().min(20)]
    );
}

/// Makes the ids of `m` unique and checks what is left.
#[track_caller]
fn made_unique(mut m: Model, changed: usize) -> Model {
    assert_eq!(m.make_persistent_ids_unique(), changed, "ids changed");
    let (others, vertices) = ids(m.as_raw());
    assert_eq!(repeats(&others), 0, "repeats left");
    assert_eq!(repeats(&vertices), 0, "vertex repeats left");
    m
}

#[test]
fn ids_made_unique_one_below_the_last_stay_below_it() {
    let m = made_unique(
        edited(|r| {
            r.mesh.faces[0].pid = TOP - 1;
            r.mesh.edges[0].pid = TOP - 1;
        }),
        1,
    );
    let (others, vertices) = ids(m.as_raw());
    assert!(!others.contains(&TOP) && !vertices.contains(&TOP));
    writes_whole_beside(&m, 1, 1, 0);
}

/// Four faces and four edges share one id, and two vertices another:
/// every repeat is renewed, not only the first. The vertices' id is their
/// own: a model may hold a vertex and an entity with one id, which a file
/// does not.
#[test]
fn several_repeats_near_the_last_are_all_made_unique() {
    let m = made_unique(
        edited(|r| {
            r.mesh
                .faces
                .iter_mut()
                .take(4)
                .for_each(|f| f.pid = TOP - 1);
            r.mesh
                .edges
                .iter_mut()
                .take(4)
                .for_each(|e| e.pid = TOP - 1);
            r.mesh
                .vertex_pids
                .iter_mut()
                .take(2)
                .for_each(|p| *p = TOP - 2);
        }),
        8,
    );
    let (others, vertices) = ids(m.as_raw());
    assert!(!others.contains(&TOP) && !vertices.contains(&TOP));
    writes_whole_beside(&m, 4, 4, 2);
}

/// One of the sharers keeps `u32::MAX`; no other entity is given it.
#[test]
fn repeats_of_the_last_id_are_made_unique() {
    let m = made_unique(
        edited(|r| {
            r.mesh.faces.iter_mut().take(3).for_each(|f| f.pid = TOP);
        }),
        2,
    );
    let (others, _) = ids(m.as_raw());
    assert!(others.iter().filter(|&&p| p == TOP).count() <= 1);
    writes_whole_beside(&m, 3, 0, 0);
}

/// A PNG of one pixel.
fn png() -> Vec<u8> {
    let file = common::model("2017/png-texture.skp");
    file.materials
        .iter()
        .find_map(|m| match m {
            skpwright::unstable::raw::Material::Textured { image_bytes, .. } => image_bytes.clone(),
            _ => None,
        })
        .expect("a PNG texture")
}

type Add = fn(&mut Model) -> Result<(), skpwright::Error>;

fn adds() -> Vec<(&'static str, Add)> {
    const ROOT: Entities = Entities::Root;
    const RING: [[f64; 3]; 3] = [[500.0, 0.0, 0.0], [510.0, 0.0, 0.0], [510.0, 9.0, 0.0]];
    fn component(m: &mut Model) -> Result<skpwright::DefinitionId, skpwright::Error> {
        let d = m.add_definition("Added", DefinitionKind::Component)?;
        m.add_edge(Entities::Definition(d), [0.0; 3], [1.0, 0.0, 0.0])?;
        Ok(d)
    }
    vec![
        ("edge", |m| m.add_edge(ROOT, RING[0], RING[1]).map(drop)),
        ("face", |m| m.add_face(ROOT, &RING, &[]).map(drop)),
        ("curve", |m| {
            let e = m.add_edge(ROOT, RING[0], RING[1])?;
            m.add_curve(ROOT, &[e], None).map(drop)
        }),
        ("guide", |m| {
            m.add_guide(ROOT, [0.0; 3], [1.0, 0.0, 0.0], GuideData::default())
                .map(drop)
        }),
        ("guide point", |m| {
            m.add_guide_point(ROOT, [0.0; 3]).map(drop)
        }),
        ("section plane", |m| {
            m.add_section_plane(ROOT, [0.0, 0.0, 1.0, 0.0]).map(drop)
        }),
        ("polyline", |m| m.add_polyline(ROOT, &RING).map(drop)),
        ("instance", |m| {
            let d = component(m)?;
            m.add_instance(ROOT, d, Transform::IDENTITY).map(drop)
        }),
        ("group", |m| {
            m.add_group(ROOT, "g", Transform::IDENTITY).map(drop)
        }),
        ("image", |m| {
            m.add_image(ROOT, png(), [1.0, 1.0], Transform::IDENTITY)
                .map(drop)
        }),
        ("text", |m| {
            let p = Anchor::Point([0.0; 3]);
            m.add_text(ROOT, "t", p, TextData::default()).map(drop)
        }),
        ("dimension", |m| {
            let a = Anchor::Point([0.0; 3]);
            let b = Anchor::Point([9.0, 0.0, 0.0]);
            m.add_dimension(ROOT, a, b, DimensionData::default())
                .map(drop)
        }),
        ("snap", |m| m.add_snap(None, SnapData::default()).map(drop)),
        ("procedure", |m| {
            let d = component(m)?;
            let e = m.add_definition("Result", DefinitionKind::Component)?;
            let mut data = ProcedureData::default();
            data.results = vec![ProcedureResult::default()];
            data.results[0].definition = Some(e);
            m.add_procedure(d, data).map(drop)
        }),
    ]
}

/// Adds that name entities there already, or take more than one id.
fn more_adds() -> Vec<(&'static str, Add)> {
    const ROOT: Entities = Entities::Root;
    fn edge(m: &mut Model) -> Result<skpwright::EdgeId, skpwright::Error> {
        m.add_edge(ROOT, [501.0, 0.0, 0.0], [500.0, 1.0, 0.0])
    }
    vec![
        ("radial dimension", |m| {
            let e = edge(m)?;
            let mut arc = skpwright::CurveArc::default();
            arc.center = [500.0, 0.0, 0.0];
            arc.normal = [0.0, 0.0, 1.0];
            arc.x_axis = [1.0, 0.0, 0.0];
            arc.y_axis = [0.0, 1.0, 0.0];
            arc.radius = 1.0;
            arc.end_rad = std::f64::consts::FRAC_PI_2;
            m.add_curve(ROOT, &[e], Some(arc))?;
            m.add_radial_dimension(ROOT, e, Default::default())
                .map(drop)
        }),
        ("relationship", |m| {
            let a = edge(m)?;
            let b = m.add_edge(ROOT, [600.0, 0.0, 0.0], [601.0, 0.0, 0.0])?;
            m.add_relationship(ROOT, a.into(), b.into())
        }),
        // The edge named has no id, and is given one.
        ("relationship of an edge without an id", |m| {
            edge(m)?;
            m.add_edge(ROOT, [600.0, 0.0, 0.0], [601.0, 0.0, 0.0])?;
            let mut raw = m.clone().into_raw();
            for run in raw.geometry.iter_mut().filter(|r| r.def_index.is_none()) {
                if let Some(e) = run.mesh.edges.last_mut() {
                    e.pid = 0;
                }
            }
            *m = Model::from_raw(raw);
            let edges: Vec<_> = m.edges(ROOT).collect();
            let [.., a, b] = edges[..] else {
                panic!("two edges");
            };
            m.add_relationship(ROOT, a.into(), b.into())
        }),
    ]
}

/// Every call that makes an entity takes its id from the gaps when none is
/// left above, and none takes `u32::MAX`. What it writes is what the same
/// call gives on the control.
#[test]
fn an_add_near_the_last_takes_an_id_from_the_gaps() {
    let last = TOP.to_string();
    let mut failures = Vec::new();
    for (what, add) in adds().into_iter().chain(more_adds()) {
        let mut reference = low_ids(TOP - 30);
        add(&mut reference).unwrap();
        let references: Vec<_> = Target::all()
            .map(|t| (t, t.write(&reference).unwrap()))
            .collect();
        for top in [TOP - 3, TOP - 1, TOP] {
            let mut m = low_ids(top);
            let what = format!("{what}, greatest {top}");
            let held = format!("{:?}", m.as_raw()).matches(&last).count();
            if let Err(e) = add(&mut m) {
                failures.push(format!("{what}: {e}"));
                continue;
            }
            assert_eq!(m.as_raw().check_coherent(), Ok(()), "{what}");
            if format!("{:?}", m.as_raw()).matches(&last).count() != held {
                failures.push(format!("{what}: u32::MAX handed out"));
            }
            let renewed = m.clone().make_persistent_ids_unique();
            if renewed != 0 {
                failures.push(format!("{what}: {renewed} ids repeated or 0"));
            }
            for (target, (control_bytes, control_notes)) in &references {
                let target = *target;
                let (bytes, notes) = match target.write(&m) {
                    Ok(w) => w,
                    Err(e) => {
                        failures.push(format!("{what}, {target:?}: {e}"));
                        continue;
                    }
                };
                let what = format!("{what}, {target:?}");
                let mut d = beyond(&bytes, control_bytes);
                d.retain(|d| !walk_base_alone(d, control_bytes));
                if !d.is_empty() {
                    failures.push(format!("{what}: {d:?}"));
                }
                if let Some(d) = value_differences(control_bytes, &bytes) {
                    failures.push(format!("{what}: {d}"));
                }
                let renumbered = (target.stores_ids() && top == TOP)
                    .then(|| Subject::Owner(OwnerId::Face(face_holding(&m, TOP))));
                if let Err(e) = check_notes(&notes, control_notes, renumbered, target) {
                    failures.push(format!("{what}: {e}"));
                }
                if !target.stores_ids() {
                    continue;
                }
                if is_archive(target) && widest_id(&bytes) > 4 {
                    failures.push(format!("{what}: an id wider than four bytes"));
                }
                if surplus(&bytes, target) != surplus(control_bytes, target) {
                    failures.push(format!("{what}: ids held twice"));
                }
                if let Err(e) = check_next_id(&bytes, target) {
                    failures.push(format!("{what}: {e}"));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures: {:#?}",
        failures.len(),
        &failures[..failures.len().min(30)]
    );
}

/// The hashes of the control's files as written before ids were taken from
/// gaps, in the order of [`Target::all`], under [`env`].
const CONTROL_HASHES: [&str; 22] = [
    "4b4b0cbf34c3c15f1227a9901ca84f69b15881df5651435de10ab3fff0ccd53f",
    "acf6d70e33235da2b89524538f707cb0a3f2547f885258c69192bc20022b7e26",
    "f9fdd17c665b6d32c054a99b4c2b798f90ad60bc65b178b2ee327822aa275816",
    "c1b64c8b9e7b8ba3a226d155bdf8621e003d4a95bcf527a6f47ea6bf23b0e937",
    "4cf6a520984174412de9a77afc42da6019c6460995aff80cb68e99d277fdaa84",
    "6764f33e72f921bcccce4e521e718a8736688b7ca2cbe4be15e091dacad79f0b",
    "2655a9600f7806c58934c10e4befb0f5093329799fd061e23b573185cfa68aeb",
    "bdd2012c9e2f3e80a2d2abc01010db8a93d230359ce86d236b06b1396d09586d",
    "565cf1acc0f6ed57ea13899d7e34192c6f3d14d67f515b9aadfa6e2cb8c2a763",
    "4add51ae59dac48f2615dc6fe2846460546ce40b202ce95fe7cfbf03a31751ea",
    "f329199fec806ba555faf04d6eab17b8c048dfaff9cf58964473c3c5977c87cf",
    "05aa3ad9bbbf376eac90e9d5b04373c4cf7747ad115ca346d4fd442be21f453a",
    "e04b651d1692614e9b76d9d76934b5d8d7f88884430be207861fda0b517e09a9",
    "cfd4f66c6524b48791b8af51ef4ba28264a11cff78eed94d9456a0a127ea46ab",
    "bbf1fcba84e1a7cdc4e8f942308d6a9e23044cb78b2641a444f218f46a180fd4",
    "d15c972deb40a5615df54f734115cf794d66e911ae67dc9019ab62f16b930f60",
    "426fd087995545fe8a189ebdc6c5c74b5efd8771f6a2e705b40b7a5e4eedeb00",
    "224df609e552c296a6b986b01dad9137bc472c46f6f5b452fe2b7bab950b7518",
    "4297f76a4d741912da6602fb3720a447b4bf8618a0bf0bf4e96f7ea5a442a386",
    "8400c10ee8284ba53457f9dfd2f78e6faec82dff92a1802516c68b32f2ac7ad7",
    "cd6cb3a71c2694c185daea69f316e38d7cd9f6fab32a61ed435715e3960b29aa",
    "8400c10ee8284ba53457f9dfd2f78e6faec82dff92a1802516c68b32f2ac7ad7",
];

#[test]
fn the_control_writes_as_before() {
    // Another id out of the way of every id a write gives: the comparison
    // of contents does not turn on the id.
    writes_whole_everywhere(&holding(TOP - 100));
    let m = control();
    let got: Vec<String> = Target::all()
        .map(|t| common::sha256(&t.write(&m).unwrap().0))
        .collect();
    assert_eq!(got, CONTROL_HASHES);
}

/// The paths of the id records of an archive document's tree.
fn id_paths(r: &Record, path: &mut Vec<u16>, out: &mut BTreeSet<Vec<u16>>) {
    path.push(r.tag);
    if r.tag == 0x05DE {
        out.insert(path.clone());
    }
    for k in r.children() {
        id_paths(k, path, out);
    }
    path.pop();
}

/// Makes every id record at `want` five bytes wide.
fn widen(r: &mut Record, path: &mut Vec<u16>, want: &[u16], n: &mut u64) {
    path.push(r.tag);
    if *path == want {
        r.set_bytes((0x1_0000_0000 + *n).to_le_bytes()[..5].to_vec());
        *n += 1;
    }
    if let Body::Kids(kids) = &mut r.body {
        for k in kids {
            widen(k, path, want, n);
        }
    }
    path.pop();
}

/// An id wider than four bytes cannot be read: whatever the reader leaves
/// out for it is reported, for each kind of owner of an id.
#[test]
fn an_id_wider_than_four_bytes_is_reported() {
    let (bytes, _) = Target::Release(Release::R2027)
        .write(&corpus_box())
        .unwrap();
    assert!(RawModel::parse(&bytes).unwrap().diagnostics.is_empty());
    let mut doc = ArchiveDocument::open(&bytes).unwrap();
    let mut paths = BTreeSet::new();
    id_paths(&doc.tree().unwrap(), &mut Vec::new(), &mut paths);
    let line_style = |p: &[u16]| p.contains(&0x4076);
    assert!(paths.iter().any(|p| line_style(p)), "{paths:x?}");
    let mut silent = Vec::new();
    for want in &paths {
        let mut doc = ArchiveDocument::open(&bytes).unwrap();
        let mut tree = doc.tree().unwrap();
        widen(&mut tree, &mut Vec::new(), want, &mut 0);
        doc.set_tree(&tree);
        let back = RawModel::parse(&doc.write().unwrap()).unwrap();
        let reported = (back.diagnostics.iter()).any(|d| matches!(d, Diagnostic::Skipped { .. }));
        if !reported {
            let path: Vec<String> = want.iter().map(|t| format!("{t:04x}")).collect();
            silent.push(path.join("/"));
        }
    }
    assert!(silent.is_empty(), "read with no Skipped: {silent:#?}");
}

// ------------------------------------------------------------- audit findings

/// The next-id word is one past the greatest id written wherever the last of
/// a write's new ids falls.
#[test]
fn the_next_id_is_one_past_the_greatest_at_every_id_near_the_last() {
    let mut failures = Vec::new();
    for target in Target::all().filter(|t| t.stores_ids()) {
        for (what, edge) in [("face", false), ("face, one edge without an id", true)] {
            for top in TOP - 60..TOP {
                let m = edited(|r| {
                    r.mesh.faces[0].pid = top;
                    if edge {
                        r.mesh.edges[0].pid = 0;
                    }
                });
                let checked = match target.write(&m) {
                    Ok((bytes, _)) => check_next_id(&bytes, target),
                    Err(e) => Err(format!("{target:?}: refused: {e}")),
                };
                if let Err(e) = checked {
                    failures.push(format!("{what}, MAX-{}: {e}", TOP - top));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// A document built around `rest`.
fn document(rest: &str) -> String {
    format!(r#"{{"skpwright":{{"schema":1}},{rest}}}"#)
}

/// The id `rest` gives a guide point that has none.
fn minted(rest: &str) -> u32 {
    let text = document(rest);
    let loaded = Model::from_json(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
    let m = &loaded.model;
    let point = m
        .guide_points(Entities::Root)
        .find(|p| loaded.handle("new") == Some(p.to_string().as_str()))
        .expect("the point");
    m.guide_point(point).unwrap().persistent_id()
}

/// A guide point with the greatest id below the last, and one without an id.
fn points() -> String {
    format!(
        r#"{{"id":"top","point":[0,0,0],"persistent_id":{}}},{{"id":"new","point":[1,1,1]}}"#,
        TOP - 1
    )
}

/// A layer's pair in the side lists holds two ids, and a gap is neither.
#[test]
fn a_gap_id_of_a_document_is_not_the_smaller_id_of_a_layer_pair() {
    let low = r#"{"id":"a","point":[0,0,0],"persistent_id":1},{"id":"b","point":[0,0,0],"persistent_id":2}"#;
    for pair in [[3, 70], [70, 3]] {
        let id = minted(&format!(
            r#""layers":[{{"id":"l","name":"L"}}],
               "model":{{"side_lists":{{"layers":[[0,[{},{}]]]}}}},
               "geometry":[{{"within":"root","guide_points":[{low},{}]}}]"#,
            pair[0],
            pair[1],
            points()
        ));
        assert!(![1, 2, 3, 70, TOP - 1, TOP].contains(&id), "{pair:?}: {id}");
    }
}

/// An id that only a reference names is not given to an entity, which the
/// reference would then name.
#[test]
fn a_gap_id_of_a_document_is_not_one_only_a_reference_names() {
    let root = |more: &str| {
        format!(
            r#""geometry":[{{"within":"root","guide_points":[{}]{more}}}]"#,
            points()
        )
    };
    let cases = [
        (
            "a scene's hidden entities",
            format!(
                r#""scenes":[{{"id":"s","name":"S","hidden_entities":[{{"raw":1}}]}}],{}"#,
                root("")
            ),
        ),
        (
            "a relationship",
            root(r#","relationships":[[{"raw":1},"top"]]"#),
        ),
    ];
    let mut failures = Vec::new();
    for (what, rest) in cases {
        let id = minted(&rest);
        if id == 1 {
            failures.push(format!("{what}: the named id is given"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// A UTF-16 counted string of a stream file, under 255 characters.
fn wide(s: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE, 0xFF, u8::try_from(s.len()).unwrap()];
    out.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
    out
}

/// A persistent id as a stream file stores it: a mask of the bytes that
/// are not zero, and those bytes.
fn stored(pid: u32) -> Vec<u8> {
    let mut out = vec![0];
    for (i, b) in pid.to_le_bytes().into_iter().enumerate() {
        if b != 0 {
            out[0] |= 1 << i;
            out.push(b);
        }
    }
    out
}

/// The values of the leaves `path` of a stream file that name an id.
fn leaf_ids(bytes: &[u8], path: &str) -> Vec<u32> {
    (leaves(bytes).unwrap().into_iter())
        .filter(|l| l.path == path)
        .flat_map(|l| match l.value {
            LeafValue::Ids(v) => v,
            other => panic!("{path} holds {other:?}"),
        })
        .collect()
}

/// `box.skp` with its definition's copy of `Layer0` holding `pid`, and
/// `pid2` as the id of its colour material.
fn with_definition_layer(pid: Option<u32>, pid2: Option<u32>) -> Vec<u8> {
    let source = common::corpus_bytes("2017/box.skp");
    let name = wide("Layer0");
    // The second `Layer0` is the definition's copy.
    let find = |from: usize| {
        let at = source[from..].windows(name.len()).position(|w| w == name);
        from + at.expect("Layer0")
    };
    let copy = find(find(0) + 1);
    let mut bytes = source.clone();
    // After the name: a byte, a word, and the second id's mask.
    let second = copy + name.len() + 3;
    if let Some(p) = pid2 {
        assert_eq!(bytes[second], 0, "premise: no second id");
        bytes.splice(second..=second, stored(p));
    }
    // Before the name: the id's mask.
    if let Some(p) = pid {
        assert_eq!(bytes[copy - 1], 0, "premise: no id");
        bytes.splice(copy - 1..copy, stored(p));
    }
    if let Some(p) = pid {
        assert!(leaf_ids(&bytes, "Layer17.pre.pid").contains(&p), "premise");
    }
    if let Some(p) = pid2 {
        assert!(leaf_ids(&bytes, "Layer17.pid2").contains(&p), "premise");
    }
    assert_eq!(face_count(&RawModel::parse(&bytes).unwrap()), FACES);
    bytes
}

/// The stream releases that store ids.
fn stream_with_ids() -> impl Iterator<Item = Target> {
    (Release::ALL.iter())
        .filter(|&&r| r >= Release::R2017 && r < Release::R2021)
        .map(|&r| Target::Release(r))
}

/// The greatest id `box.skp` holds.
fn greatest_of_box() -> u32 {
    let (bytes, _) = Target::Release(Release::R2017)
        .write(&corpus_box())
        .unwrap();
    let (_, next) = stored_ids(&bytes, Target::Release(Release::R2017)).unwrap();
    next - 1
}

/// Both ids of a definition's layer record are ids of the model: neither is
/// written as `u32::MAX`, given to another holder, or named as the next.
#[test]
fn both_ids_of_a_definition_layer_are_held() {
    let above = greatest_of_box() + 1;
    let cases = [
        ("pid MAX-1, pid2 MAX", Some(TOP - 1), Some(TOP)),
        ("pid2 MAX", None, Some(TOP)),
        ("pid2 MAX-1", None, Some(TOP - 1)),
        ("pid2 one past the greatest", None, Some(above)),
    ];
    let mut failures = Vec::new();
    for (what, pid, pid2) in cases {
        let m = Model::parse(&with_definition_layer(pid, pid2)).unwrap();
        for target in stream_with_ids() {
            let bytes = match target.write(&m) {
                Ok((bytes, _)) => bytes,
                Err(e) => {
                    failures.push(format!("{what}, {target:?}: refused: {e}"));
                    continue;
                }
            };
            if let Err(e) = check_next_id(&bytes, target) {
                failures.push(format!("{what}: {e}"));
            }
            // No holder but the record has the record's second id.
            if let Some(p) = pid2.filter(|&p| p != TOP) {
                let others = (leaves(&bytes).unwrap().into_iter())
                    .filter(|l| l.path.ends_with("pre.pid"))
                    .any(|l| l.value == LeafValue::Ids(vec![p]));
                if others {
                    failures.push(format!("{what}, {target:?}: {p} is held twice"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// An added entity is not given the id of a carried definition layer.
#[test]
fn an_add_does_not_take_the_id_of_a_definition_layer() {
    let above = greatest_of_box() + 1;
    for (what, pid, pid2) in [("pid", Some(above), None), ("pid2", None, Some(above))] {
        let mut m = Model::parse(&with_definition_layer(pid, pid2)).unwrap();
        let point = m.add_guide_point(Entities::Root, [0.0; 3]).unwrap();
        let given = m.guide_point(point).unwrap().persistent_id();
        assert_ne!(given, above, "{what}");
    }
}

/// `json` with the side list `key` set to `value`.
fn with_side_list(json: &str, key: &str, value: &str) -> String {
    let list = format!(r#""{key}":{value}"#);
    let (at, add) = if let Some(at) = json.find(r#""side_lists":{"#) {
        (at + r#""side_lists":{"#.len(), format!("{list},"))
    } else if let Some(at) = json.find(r#""model":{"#) {
        (
            at + r#""model":{"#.len(),
            format!(r#""side_lists":{{{list}}},"#),
        )
    } else {
        let at = json.find(r#""geometry":["#).expect("geometry");
        (at, format!(r#""model":{{"side_lists":{{{list}}}}},"#))
    };
    format!("{}{add}{}", &json[..at], &json[at..])
}

/// A definition that shares `u32::MAX` with a face, or with another
/// definition, is read from a file and written: nothing is written with
/// `u32::MAX`.
#[test]
fn a_definition_sharing_the_last_id_is_not_written_with_it() {
    const FACE: u32 = 0xC1C2_C3C4;
    const FIRST: u32 = 0xD1D2_D3D4;
    const SECOND: u32 = 0xE1E2_E3E4;
    let mut m = Model::new();
    for name in ["D", "E"] {
        let d = m.add_definition(name, DefinitionKind::Component).unwrap();
        m.add_edge(Entities::Definition(d), [0.0; 3], [1.0, 0.0, 0.0])
            .unwrap();
        m.add_instance(Entities::Root, d, Transform::IDENTITY)
            .unwrap();
    }
    let ring = [[0.0; 3], [9.0, 0.0, 0.0], [9.0, 9.0, 0.0]];
    m.add_face(Entities::Root, &ring, &[]).unwrap();
    let mut raw = m.into_raw();
    let faces = raw.geometry.iter_mut().flat_map(|r| &mut r.mesh.faces);
    faces.for_each(|f| f.pid = FACE);
    let json = with_side_list(
        &Model::from_raw(raw).to_json(),
        "definitions",
        &format!("[[0,{FIRST}],[1,{SECOND}]]"),
    );
    let m = Model::from_json(&json).unwrap().model;
    let (source, _) = Target::Release(Release::R2017).write(&m).unwrap();
    let definition_ids = |b: &[u8]| leaf_ids(b, "Def17.space.pre.pid");
    assert_eq!(definition_ids(&source), [FIRST, SECOND], "premise");

    let mut failures = Vec::new();
    for (what, shared) in [
        ("a face and a definition", [FACE, FIRST]),
        ("two definitions", [FIRST, SECOND]),
    ] {
        let mut bytes = source.clone();
        for pid in shared {
            let (old, new) = (stored(pid), stored(TOP));
            let mut found = 0;
            for at in 0..=bytes.len() - old.len() {
                if bytes[at..at + old.len()] == old[..] {
                    bytes[at..at + old.len()].copy_from_slice(&new);
                    found += 1;
                }
            }
            assert!(found > 0, "{what}: premise");
        }
        let m = Model::parse(&bytes).unwrap();
        for target in stream_with_ids() {
            match target.write(&m) {
                Err(e) => failures.push(format!("{what}, {target:?}: refused: {e}")),
                Ok((written, notes)) => {
                    let noted = (notes.iter())
                        .filter(|n| n.kind() == NoteKind::RenumberedPersistentId)
                        .count();
                    if noted != 1 {
                        failures.push(format!("{what}, {target:?}: {noted} notes"));
                    }
                    if surplus(&written, target) != 0 {
                        failures.push(format!("{what}, {target:?}: ids held twice"));
                    }
                    if let Err(e) = check_next_id(&written, target) {
                        failures.push(format!("{what}: {e}"));
                    }
                    if definition_ids(&written).contains(&TOP) {
                        failures.push(format!("{what}, {target:?}: a definition holds MAX"));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The holder that keeps a shared `u32::MAX` is a radial dimension the write
/// leaves out: the material that shares it is still written with another id
/// or none, and the write says so.
#[test]
fn a_renumbering_is_noted_when_the_keeper_is_not_written() {
    let mut m = Model::new();
    m.add_material(
        "M",
        skpwright::Color {
            r: 1,
            g: 2,
            b: 3,
            a: 255,
        },
    )
    .unwrap();
    let edge = m
        .add_edge(Entities::Root, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
        .unwrap();
    let mut arc = skpwright::CurveArc::default();
    arc.normal = [0.0, 0.0, 1.0];
    arc.x_axis = [1.0, 0.0, 0.0];
    arc.y_axis = [0.0, 1.0, 0.0];
    arc.radius = 1.0;
    arc.end_rad = std::f64::consts::FRAC_PI_2;
    m.add_curve(Entities::Root, &[edge], Some(arc)).unwrap();
    m.add_radial_dimension(Entities::Root, edge, Default::default())
        .unwrap();
    let json = with_side_list(&m.to_json(), "materials", &format!("[[0,{TOP}]]"));
    let mut raw = Model::from_json(&json).unwrap().model.into_raw();
    assert_eq!(raw.radial_dimensions.len(), 1);
    raw.radial_dimensions[0].pid = TOP;
    raw.radial_dimensions[0].edge = None;
    raw.radial_dimensions[0].arc = None;
    let m = Model::from_raw(raw);
    let mut failures = Vec::new();
    for target in Target::all().filter(|t| t.stores_ids()) {
        match target.write(&m) {
            Err(e) => failures.push(format!("{target:?}: refused: {e}")),
            Ok((bytes, notes)) => {
                let back = RawModel::parse(&bytes).unwrap();
                assert!(back.radial_dimensions.is_empty(), "premise: left out");
                let (held, _) = stored_ids(&bytes, target).unwrap();
                assert!(!held.contains(&TOP), "{target:?}");
                let noted = notes
                    .iter()
                    .any(|n| n.kind() == NoteKind::RenumberedPersistentId);
                if !noted {
                    failures.push(format!("{target:?}: no note"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Rewrites the `at`th id record at `want` five bytes wide, and lists the
/// path of every id record.
fn widened(
    tag: u16,
    b: &[u8],
    path: &mut Vec<u16>,
    seen: &mut Vec<Vec<u16>>,
    want: &[u16],
    at: &mut usize,
) -> Vec<u8> {
    path.push(tag);
    let out = if tag == 0x05DE {
        seen.push(path.clone());
        let hit = path == want && *at == 0;
        if path == want {
            *at = at.wrapping_sub(1);
        }
        if hit {
            0x1_0000_0001u64.to_le_bytes()[..5].to_vec()
        } else {
            b.to_vec()
        }
    } else if let Some(parts) = split(b) {
        let mut out = Vec::new();
        for (t, p) in parts {
            let p = widened(t, p, path, seen, want, at);
            out.extend(t.to_le_bytes());
            out.extend((p.len() as u32).to_le_bytes());
            out.extend(p);
        }
        out
    } else {
        b.to_vec()
    };
    path.pop();
    out
}

/// `bytes` with the `at`th id record at `want` widened, and the paths of
/// its id records.
fn widen_one(bytes: &[u8], want: &[u16], at: usize) -> (Vec<u8>, Vec<Vec<u16>>) {
    fn walk(
        r: &mut Record,
        seen: &mut Vec<Vec<u16>>,
        want: &[u16],
        at: &mut usize,
        path: &mut Vec<u16>,
    ) {
        match &mut r.body {
            Body::Kids(kids) => {
                path.push(r.tag);
                for k in kids {
                    walk(k, seen, want, at, path);
                }
                path.pop();
            }
            Body::Leaf(b) => {
                let new = widened(r.tag, b, path, seen, want, at);
                if new != *b {
                    r.set_bytes(new);
                }
            }
        }
    }
    let mut doc = ArchiveDocument::open(bytes).unwrap();
    let mut tree = doc.tree().unwrap();
    let (mut seen, mut at) = (Vec::new(), at);
    walk(&mut tree, &mut seen, want, &mut at, &mut Vec::new());
    doc.set_tree(&tree);
    (doc.write().unwrap(), seen)
}

/// The content of a model without its ids, and without the reference to the
/// selected scene, which an unreadable id drops.
fn content(m: &RawModel) -> serde_json::Value {
    fn strip(v: &mut serde_json::Value) {
        if let Some(o) = v.as_object_mut() {
            for key in ["persistent_id", "side_lists", "selected_scene"] {
                o.remove(key);
            }
            o.values_mut().for_each(strip);
        } else if let Some(a) = v.as_array_mut() {
            a.iter_mut().for_each(strip);
        }
    }
    let mut v = serde_json::from_str(&Model::from_raw(m.clone()).to_json()).unwrap();
    strip(&mut v);
    v
}

/// The class a skipped owner of the id at `path` is reported as.
fn class_of(path: &[u16]) -> Option<&'static str> {
    match path {
        [_, 0x01F6 | 0x01F9, ..] => Some("entity container"),
        [_, 0x01F7, ..] => Some("material"),
        [_, 0x01F8, 0x3A98, ..] => Some("layer"),
        [_, 0x01FD, ..] => Some("fonts section"),
        [_, 0x0201, ..] => Some("scenes section"),
        [_, 0x0206, ..] => Some("styles section"),
        [_, 0x0208, ..] => Some("line style"),
        [_, 0x0210, ..] => Some("environment"),
        [_, 0x0211, ..] => Some("hatch pattern"),
        _ => None,
    }
}

/// One id at a time, over the files that hold each kind of owner: what the
/// reader leaves out for an unreadable id is reported as its own kind, and
/// where it reports nothing it leaves no object out.
#[test]
fn each_kind_of_owner_of_a_wide_id_is_reported_or_kept() {
    let mut done = BTreeSet::new();
    let mut failures = Vec::new();
    for dir in ["2026", "2027"] {
        let root = format!("{}/../../corpus/{dir}", env!("CARGO_MANIFEST_DIR"));
        let mut files: Vec<_> = std::fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "skp"))
            .collect();
        files.sort();
        for file in files {
            let source = std::fs::read(&file).unwrap();
            if ArchiveDocument::open(&source).is_err() {
                continue;
            }
            let (same, paths) = widen_one(&source, &[], 0);
            let new: BTreeSet<_> = paths
                .iter()
                .filter(|p| !done.contains(*p))
                .cloned()
                .collect();
            if new.is_empty() {
                continue;
            }
            let base = RawModel::parse(&same).unwrap();
            for want in new {
                done.insert(want.clone());
                let count = paths.iter().filter(|p| **p == want).count();
                for at in BTreeSet::from([0, count - 1]) {
                    let bytes = widen_one(&source, &want, at).0;
                    let back = RawModel::parse(&bytes).unwrap();
                    let reported: Vec<_> = beyond(&bytes, &same)
                        .into_iter()
                        .filter(|d| d.starts_with("skipped "))
                        .collect();
                    let path: Vec<String> = want.iter().map(|t| format!("{t:04x}")).collect();
                    let what = format!("{}: {} #{at}", file.display(), path.join("/"));
                    if reported.is_empty() {
                        if content(&back) != content(&base) {
                            failures.push(format!("{what}: left out with no Skipped"));
                        }
                    } else if !class_of(&want)
                        .is_some_and(|c| reported.iter().any(|r| r.contains(c)))
                    {
                        failures.push(format!("{what}: reported as {reported:?}"));
                    }
                }
            }
        }
    }
    for tag in [0x0203, 0x0206, 0x0207, 0x0208, 0x0210, 0x0211] {
        assert!(
            done.iter().any(|p| p.get(1) == Some(&tag)),
            "no file with {tag:04x}"
        );
    }
    assert!(done.iter().any(|p| p.contains(&0x3A9B)), "no layer folder");
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The targets that hold layer folders and snaps.
fn newest() -> [Target; 3] {
    [
        Target::Release(Release::R2022),
        Target::Release(Release::R2027),
        Target::ByContent,
    ]
}

/// The subject of the one renumbering note of a write.
fn renumbered_subject(m: &Model, target: Target) -> Option<Subject> {
    let (_, notes) = target.write(m).expect("the write");
    let found: Vec<_> = (notes.iter())
        .filter(|n| n.kind() == NoteKind::RenumberedPersistentId)
        .collect();
    assert_eq!(found.len(), 1, "{target:?}: {notes:?}");
    found[0].subject()
}

/// `m` with a layer folder that holds `u32::MAX`.
fn with_last_id_folder(mut m: Model) -> Model {
    m.add_layer_folder("F", None).unwrap();
    let json = with_side_list(&m.to_json(), "layer_folders", &format!("[[0,{TOP}]]"));
    Model::from_json(&json).unwrap().model
}

/// A layer folder that alone holds `u32::MAX` is the note's subject; with
/// a face holding it too, neither is.
#[test]
fn a_layer_folder_holding_the_last_id_is_the_notes_subject() {
    let alone = with_last_id_folder(corpus_box());
    let folder = alone.layer_folders().next().unwrap();
    let both = with_last_id_folder(holding(TOP));
    let mut failures = Vec::new();
    for target in newest() {
        for (what, m, wanted) in [
            (
                "a folder",
                &alone,
                Some(Subject::Owner(OwnerId::LayerFolder(folder))),
            ),
            ("a face and a folder", &both, None),
        ] {
            let got = renumbered_subject(m, target);
            if got != wanted {
                failures.push(format!("{what}, {target:?}: {got:?}, wanted {wanted:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// A snap and a procedure's result have no handle: a face that shares
/// `u32::MAX` with one is still the one thing with a handle that holds it.
#[test]
fn a_holder_without_a_handle_leaves_the_face_the_notes_subject() {
    let mut snapped = holding(TOP);
    snapped.add_snap(None, SnapData::default()).unwrap();
    let mut raw = snapped.into_raw();
    raw.features.snaps[0].pid = TOP;
    let snapped = Model::from_raw(raw);

    let mut made = holding(TOP);
    let d = made
        .add_definition("Made", DefinitionKind::Component)
        .unwrap();
    let e = made
        .add_definition("Result", DefinitionKind::Component)
        .unwrap();
    let mut data = ProcedureData::default();
    data.results = vec![ProcedureResult::default()];
    data.results[0].definition = Some(e);
    made.add_procedure(d, data).unwrap();
    let mut raw = made.into_raw();
    raw.features.procedures[0].results[0].pid = TOP;
    let made = Model::from_raw(raw);

    let mut failures = Vec::new();
    for (what, m) in [("a snap", &snapped), ("a procedure result", &made)] {
        let face = Some(Subject::Owner(OwnerId::Face(face_holding(m, TOP))));
        for target in newest() {
            let got = renumbered_subject(m, target);
            if got != face {
                failures.push(format!("{what}, {target:?}: {got:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

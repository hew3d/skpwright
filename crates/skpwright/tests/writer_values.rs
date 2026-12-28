//! Values a stream file holds that the writer replaced with its own
//! (`real-files` W5, decision D10): a leaning camera up vector, the saved
//! word of a scene of 2018 to 2020, the current style's name, GUID and
//! strokes, an active section plane with id 0, and faces of equal plane
//! fingerprint. With each, the edits that drop the value. The definition id
//! is in `census_ids.rs`, the witnesses of the same rows in
//! `real_files.rs`.
//!
//! No library call can put these values in a file, so each case patches a
//! written or committed file: the bytes of one value are replaced at every
//! place they occur, one at a time, until reading the file back as typed
//! leaves shows that the named leaf and no other has changed.

#![cfg(feature = "unstable")]

mod common;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, Leaf, LeafValue};
use skpwright::{
    CarriedFamily, DefinitionKind, Entities, Model, Note, NoteKind, Release, SceneProperties,
    StyleId, WriteEnv, WriteOptions,
};

const BASE: &str = "2017/blank-template-box.skp";
const SKETCHY: &str = "2017/style-sketchy.skp";
const SCENES_2018: &str = "2018/annotation-order.skp";
const ROOT: Entities = Entities::Root;

type P = [f64; 3];

// ---------------------------------------------------------------- helpers

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(0, 0))
        .unchecked();
    let w = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    (w.bytes, w.notes)
}

fn model(bytes: &[u8]) -> Model {
    Model::parse(bytes).expect("parse")
}

/// The count of the note of `family`, 0 where there is none.
fn replaced(notes: &[Note], family: CarriedFamily) -> usize {
    let kind = NoteKind::CarriedValueReplaced(family);
    let found: Vec<_> = notes.iter().filter(|n| n.kind() == kind).collect();
    assert!(found.len() <= 1, "one note per family: {found:?}");
    found.first().map_or(0, |n| n.count().unwrap_or(1))
}

fn typed(bytes: &[u8]) -> Vec<Leaf> {
    leaves(bytes).expect("leaves")
}

/// The values at `path`, in file order.
fn values(all: &[Leaf], path: &str) -> Vec<LeafValue> {
    all.iter()
        .filter(|l| l.path == path)
        .map(|l| l.value.clone())
        .collect()
}

fn value<'a>(all: &'a [Leaf], path: &str, owner: u32) -> &'a LeafValue {
    &all.iter()
        .find(|l| l.path == path && l.owner == Some(owner))
        .unwrap_or_else(|| panic!("no {path} of {owner}"))
        .value
}

fn ids(v: &LeafValue) -> Vec<u32> {
    match v {
        LeafValue::Ids(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

/// `source` with `old` replaced by `new`, of the same length, at the one
/// place where that changes exactly the leaf `path` of the owner `owner`.
fn patched(source: &[u8], old: &[u8], new: &[u8], path: &str, owner: Option<u32>) -> Vec<u8> {
    assert_eq!(old.len(), new.len());
    let held = typed(source);
    for at in 0..=source.len() - old.len() {
        if source[at..at + old.len()] != *old {
            continue;
        }
        let mut bytes = source.to_vec();
        bytes[at..at + old.len()].copy_from_slice(new);
        let Ok(got) = leaves(&bytes) else { continue };
        if got.len() != held.len() {
            continue;
        }
        let changed: Vec<&Leaf> = got
            .iter()
            .zip(&held)
            .filter(|(a, b)| a != b)
            .map(|(a, _)| a)
            .collect();
        if matches!(changed[..], [l] if l.path == path && (owner.is_none() || l.owner == owner)) {
            return bytes;
        }
    }
    panic!("no place to change {path}");
}

/// `source` with `old` replaced by `new`, at the first place where `holds`
/// accepts the leaves of the result. For the values whose change also moves
/// the identity under which the leaves are listed.
fn patched_where(
    source: &[u8],
    old: &[u8],
    new: &[u8],
    holds: impl Fn(&[Leaf]) -> bool,
) -> Vec<u8> {
    let count = typed(source).len();
    for at in 0..=source.len() - old.len() {
        if source[at..at + old.len()] != *old {
            continue;
        }
        let mut bytes = source.to_vec();
        bytes.splice(at..at + old.len(), new.iter().copied());
        if leaves(&bytes).is_ok_and(|got| got.len() == count && holds(&got)) {
            return bytes;
        }
    }
    panic!("no place for the change");
}

/// A persistent id as stored: a mask of its bytes that are not zero, then
/// those bytes.
fn stored_pid(pid: u32) -> Vec<u8> {
    let bytes = pid.to_le_bytes();
    let mut out = vec![0];
    for (k, b) in bytes.into_iter().enumerate() {
        if b != 0 {
            out[0] |= 1 << k;
            out.push(b);
        }
    }
    out
}

/// The first id of each leaf at `path`, in file order.
fn first_ids(all: &[Leaf], path: &str) -> Vec<u32> {
    values(all, path).iter().map(|v| ids(v)[0]).collect()
}

fn f64s(v: &[f64]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

// --------------------------------------------------------------- camera up

/// An up vector 0.01 rad off a right angle to the line of sight.
fn leaning(eye: P, target: P, up: P) -> P {
    let d = [0, 1, 2].map(|i| target[i] - eye[i]);
    let len = d.iter().map(|x| x * x).sum::<f64>().sqrt();
    let (s, c) = 0.01_f64.sin_cos();
    [0, 1, 2].map(|i| c * up[i] + s * d[i] / len)
}

/// The up vector of every stored camera, in file order.
fn ups(bytes: &[u8]) -> Vec<[LeafValue; 3]> {
    let all = typed(bytes);
    let [x, y, z] = [0, 1, 2].map(|i| values(&all, &format!("Camera17.body.up[{i}]")));
    x.into_iter()
        .zip(y)
        .zip(z)
        .map(|((x, y), z)| [x, y, z])
        .collect()
}

fn float(v: &LeafValue) -> f64 {
    match v {
        LeafValue::Float(x) => *x,
        other => panic!("{other:?}"),
    }
}

/// How far the camera's up vector leans into its line of sight.
fn lean(c: &skpwright::Camera) -> f64 {
    let d = [0, 1, 2].map(|i| c.target[i] - c.eye[i]);
    let len = d.iter().map(|x| x * x).sum::<f64>().sqrt();
    (0..3).map(|i| c.up[i] * d[i] / len).sum::<f64>().abs()
}

/// `bytes` with the up vector of the camera `held` leaning.
fn lean_in(bytes: &[u8], held: &skpwright::Camera) -> (Vec<u8>, P) {
    let up = leaning(held.eye, held.target, held.up);
    let all = typed(bytes);
    let owner = all
        .iter()
        .find(|l| {
            l.path == "Camera17.body.up[0]"
                && l.value == LeafValue::Float(held.up[0])
                && [1, 2].iter().all(|&i| {
                    value(&all, &format!("Camera17.body.up[{i}]"), l.owner.unwrap())
                        == &LeafValue::Float(held.up[i])
                })
        })
        .expect("the camera")
        .owner;
    let mut out = bytes.to_vec();
    for i in 0..3 {
        if held.up[i] == up[i] {
            continue;
        }
        // The three values are stored together: the whole vector is found
        // and one component of it changed at a time.
        let mut new = held.up;
        new[..=i].copy_from_slice(&up[..=i]);
        let mut old = held.up;
        old[..i].copy_from_slice(&up[..i]);
        out = patched(
            &out,
            &f64s(&old),
            &f64s(&new),
            &format!("Camera17.body.up[{i}]"),
            owner,
        );
    }
    (out, up)
}

#[derive(Clone, Copy)]
enum Site {
    View,
    Scene,
    Thumbnail,
}

fn camera_at(m: &Model, site: Site) -> skpwright::Camera {
    match site {
        Site::View => m.camera(),
        Site::Scene => m
            .scene(m.scenes().next().expect("a scene"))
            .unwrap()
            .camera(),
        Site::Thumbnail => m
            .definition(m.definitions().next().expect("a definition"))
            .unwrap()
            .thumbnail_camera(),
    }
    .expect("a camera")
}

fn set_camera_at(m: &mut Model, site: Site, c: skpwright::Camera) {
    match site {
        Site::View => m.set_camera(Some(c)).unwrap(),
        Site::Scene => {
            let id = m.scenes().next().unwrap();
            m.scene_mut(id).unwrap().set_camera(Some(c)).unwrap();
        }
        Site::Thumbnail => {
            let id = m.definitions().next().unwrap();
            m.definition_mut(id)
                .unwrap()
                .set_thumbnail_camera(Some(c))
                .unwrap();
        }
    }
}

/// A file whose camera at `site` leans, and the stored up vectors.
fn with_leaning_camera(site: Site) -> (Vec<u8>, P) {
    let mut m = model(&corpus_bytes(BASE));
    m.remove_unplaced_groups();
    let camera = m.camera().expect("a view camera");
    // A camera of its own for each site, so that its bytes are one place.
    let mut other = camera.clone();
    other.eye[0] += 12.5;
    other.up = {
        let d = [0, 1, 2].map(|i| other.target[i] - other.eye[i]);
        let across = [d[1], -d[0], 0.0];
        let len = across.iter().map(|x| x * x).sum::<f64>().sqrt();
        across.map(|x| x / len)
    };
    match site {
        Site::View => {}
        Site::Scene => {
            let id = m.add_scene("one").unwrap();
            m.scene_mut(id).unwrap().set_camera(Some(other)).unwrap();
        }
        Site::Thumbnail => {
            let id = m.add_definition("D", DefinitionKind::Component).unwrap();
            m.add_edge(Entities::Definition(id), [0.0; 3], [1.0, 0.0, 0.0])
                .unwrap();
            let mut d = m.definition_mut(id).unwrap();
            d.set_thumbnail_camera(Some(other)).unwrap();
        }
    }
    let (bytes, _) = write(&m, Release::R2017);
    let held = camera_at(&model(&bytes), site);
    lean_in(&bytes, &held)
}

fn a_leaning_up_is_written_as_held(site: Site) {
    let (source, up) = with_leaning_camera(site);
    let m = model(&source);
    assert_eq!(camera_at(&m, site).up, up, "read as held");
    let (out, _) = write(&m, Release::R2017);
    assert_eq!(ups(&out), ups(&source), "written as held");
}

#[test]
fn a_leaning_view_camera_is_written_as_held() {
    a_leaning_up_is_written_as_held(Site::View);
}

#[test]
fn a_leaning_scene_camera_is_written_as_held() {
    a_leaning_up_is_written_as_held(Site::Scene);
}

#[test]
fn a_leaning_thumbnail_camera_is_written_as_held() {
    a_leaning_up_is_written_as_held(Site::Thumbnail);
}

/// Setting the camera as read changes nothing; another camera with the same
/// leaning up is turned upright.
fn a_set_camera_decides_the_up(site: Site) {
    let (source, up) = with_leaning_camera(site);
    let mut m = model(&source);
    let read = camera_at(&m, site);
    set_camera_at(&mut m, site, read.clone());
    let (out, _) = write(&m, Release::R2017);
    assert_eq!(camera_at(&model(&out), site).up, up, "the camera as read");

    let mut other = read;
    other.eye[0] += 1.0;
    set_camera_at(&mut m, site, other);
    let (out, notes) = write(&m, Release::R2017);
    let got = camera_at(&model(&out), site);
    assert!(lean(&got) < 1e-9, "another camera: {:?}", got.up);
    assert!(
        notes.iter().all(|n| n.kind() != NoteKind::CameraUpVector),
        "{notes:?}"
    );
}

#[test]
fn set_camera_on_the_model_decides_the_up() {
    a_set_camera_decides_the_up(Site::View);
}

#[test]
fn set_camera_on_a_scene_decides_the_up() {
    a_set_camera_decides_the_up(Site::Scene);
}

#[test]
fn set_thumbnail_camera_decides_the_up() {
    a_set_camera_decides_the_up(Site::Thumbnail);
}

// ------------------------------------------------- the scene word, 2018-2020

/// The words the two scenes are given: one with no bit past the shared ones,
/// one without bit 512 alone. The writer of 2018 forces 128, 256 and 512
/// onto the first and 512 onto the second.
const WORDS: [u32; 2] = [0x07F, 0x1FF];

fn words(bytes: &[u8]) -> Vec<u32> {
    values(&typed(bytes), "Scene17.flags")
        .iter()
        .map(|v| match v {
            LeafValue::Int(v) => *v as u32,
            other => panic!("{other:?}"),
        })
        .collect()
}

fn two_words() -> Vec<u8> {
    let mut bytes = corpus_bytes(SCENES_2018);
    let held = typed(&bytes);
    let scenes: Vec<(Option<u32>, u32)> = held
        .iter()
        .filter(|l| l.path == "Scene17.flags")
        .map(|l| match l.value {
            LeafValue::Int(v) => (l.owner, v as u32),
            ref other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(scenes.len(), 2);
    for ((owner, was), word) in scenes.into_iter().zip(WORDS) {
        bytes = patched(
            &bytes,
            &was.to_le_bytes(),
            &word.to_le_bytes(),
            "Scene17.flags",
            owner,
        );
    }
    assert_eq!(words(&bytes), WORDS);
    bytes
}

#[test]
fn a_scene_word_of_2018_to_2020_is_written_as_held() {
    let m = model(&two_words());
    for release in [Release::R2018, Release::R2019, Release::R2020] {
        let (out, notes) = write(&m, release);
        assert_eq!(words(&out), WORDS, "{release:?}");
        assert!(
            notes.iter().all(|n| n.kind() != NoteKind::StreamSceneFlags),
            "{release:?}: {notes:?}"
        );
    }
}

/// Writes the two-word file unedited, then after `edit`, and gives the words.
fn words_after(edit: impl FnOnce(&mut Model)) -> Vec<u32> {
    let mut m = model(&two_words());
    assert_eq!(
        words(&write(&m, Release::R2018).0),
        WORDS,
        "before the edit"
    );
    edit(&mut m);
    words(&write(&m, Release::R2018).0)
}

#[test]
fn set_saved_drops_that_scenes_word() {
    let got = words_after(|m| {
        let id = m.scenes().next().unwrap();
        let saved = m.scene(id).unwrap().saved();
        m.scene_mut(id)
            .unwrap()
            .set_saved(SceneProperties(saved.0 & !SceneProperties::VISIBLE_LAYERS))
            .unwrap();
    });
    assert_ne!(got[0] & SceneProperties::ENVIRONMENT, 0, "{:#x}", got[0]);
    assert_eq!(got[0] & SceneProperties::VISIBLE_LAYERS, 0);
    assert_eq!(got[1], WORDS[1]);
}

#[test]
fn set_stream_flags_drops_that_scenes_word() {
    let got = words_after(|m| {
        let id = m.scenes().next().unwrap();
        let flags = m.scene(id).unwrap().stream_flags();
        m.scene_mut(id)
            .unwrap()
            .set_stream_flags(flags ^ 1024)
            .unwrap();
    });
    assert_ne!(got[0] & SceneProperties::ENVIRONMENT, 0, "{:#x}", got[0]);
    assert_eq!(got[1], WORDS[1]);
}

#[test]
fn a_scene_word_moves_with_its_scene() {
    let got = words_after(|m| {
        let id = m.scenes().next().unwrap();
        m.remove_scene(id).unwrap();
    });
    assert_eq!(got, [WORDS[1]]);
}

// ------------------------------------------------------------ current style

/// The name, GUID and strokes of the style `owner`; image pointers are left
/// out, being numbers of the file.
fn style_of(all: &[Leaf], owner: u32) -> Vec<(String, LeafValue)> {
    all.iter()
        .filter(|l| l.owner == Some(owner))
        .filter(|l| {
            l.path == "Style17.name"
                || l.path == "Style17.guid"
                || (l.path.contains("strokes.") && !matches!(l.value, LeafValue::Ids(_)))
        })
        .map(|l| (l.path.clone(), l.value.clone()))
        .collect()
}

fn current_id(all: &[Leaf]) -> u32 {
    ids(&values(all, "File17.current_style")[0])[0]
}

fn current(bytes: &[u8]) -> Vec<(String, LeafValue)> {
    let all = typed(bytes);
    style_of(&all, current_id(&all))
}

/// The same of every saved style, in the list's order.
fn saved_styles(bytes: &[u8]) -> Vec<Vec<(String, LeafValue)>> {
    let all = typed(bytes);
    ids(&values(&all, "File17.styles")[0])
        .into_iter()
        .map(|s| style_of(&all, s))
        .collect()
}

fn text(v: &LeafValue) -> String {
    match v {
        LeafValue::Str(s) => s.clone(),
        other => panic!("{other:?}"),
    }
}

/// `bytes` with the current style's record renamed: the last character of
/// its name is another. A style is listed under its name, so the renamed
/// record is told by being the current one.
fn renamed(bytes: &[u8]) -> Vec<u8> {
    let all = typed(bytes);
    let name = text(value(&all, "Style17.name", current_id(&all)));
    let mut new: String = name.chars().take(name.chars().count() - 1).collect();
    new.push('~');
    let saved = saved_styles(bytes);
    patched_where(bytes, &utf16(&name), &utf16(&new), |got| {
        let id = current_id(got);
        value(got, "Style17.name", id) == &LeafValue::Str(new.clone())
            && ids(&values(got, "File17.styles")[0])
                .into_iter()
                .map(|s| style_of(got, s))
                .eq(saved.iter().cloned())
    })
}

/// `bytes` with another GUID in the current style's record.
fn other_guid(bytes: &[u8]) -> Vec<u8> {
    let all = typed(bytes);
    let id = current_id(&all);
    let held = text(value(&all, "Style17.guid", id));
    let old: Vec<u8> = (0..16)
        .map(|i| u8::from_str_radix(&held[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    let mut new = old.clone();
    new[15] ^= 0xFF;
    patched(bytes, &old, &new, "Style17.guid", Some(id))
}

/// Three styles, the second active, with the current style's record under
/// another name and GUID.
fn three_styles() -> Vec<u8> {
    let mut m = model(&corpus_bytes(BASE));
    let rendering = m.rendering().expect("rendering").clone();
    let second = m.add_style("second", rendering.clone()).unwrap();
    m.add_style("third", rendering).unwrap();
    m.set_active_style(Some(second)).unwrap();
    let (bytes, _) = write(&m, Release::R2017);
    other_guid(&renamed(&bytes))
}

fn styles(m: &Model) -> Vec<StyleId> {
    m.styles().collect()
}

#[test]
fn the_current_styles_name_is_written_as_held() {
    let source = renamed(&corpus_bytes(BASE));
    let (out, _) = write(&model(&source), Release::R2017);
    assert_eq!(current(&out), current(&source));
    assert_eq!(saved_styles(&out), saved_styles(&source));
}

#[test]
fn the_current_styles_guid_is_written_as_held() {
    let source = other_guid(&corpus_bytes(BASE));
    let (out, _) = write(&model(&source), Release::R2017);
    assert_eq!(current(&out), current(&source));
    assert_eq!(saved_styles(&out), saved_styles(&source));
}

#[test]
fn the_current_styles_strokes_are_written_as_held() {
    let source = corpus_bytes(SKETCHY);
    let all = typed(&source);
    let id = current_id(&all);
    let path = "Style17.items[1013].strokes.numbers[0]";
    let held = float(value(&all, path, id));
    let source = patched(
        &source,
        &held.to_le_bytes(),
        &(held * 2.0).to_le_bytes(),
        path,
        Some(id),
    );
    let (out, _) = write(&model(&source), Release::R2017);
    assert_eq!(current(&out), current(&source));
    assert_eq!(saved_styles(&out), saved_styles(&source));
}

/// After `edit`, the current style's record has the active style's name and
/// GUID, and the values held for it are counted once.
fn current_style_dropped_by(edit: impl FnOnce(&mut Model)) {
    let source = three_styles();
    let mut m = model(&source);
    let (kept, notes) = write(&m, Release::R2017);
    assert_eq!(current(&kept), current(&source), "before the edit");
    assert_eq!(replaced(&notes, CarriedFamily::WorkingStyle), 0);
    edit(&mut m);
    let (out, notes) = write(&m, Release::R2017);
    assert_eq!(
        replaced(&notes, CarriedFamily::WorkingStyle),
        1,
        "{notes:?}"
    );
    let active = m.active_style().expect("an active style");
    let at = styles(&m).iter().position(|&s| s == active).unwrap();
    assert_eq!(current(&out), saved_styles(&out)[at]);
}

#[test]
fn set_active_style_drops_the_current_styles_values() {
    current_style_dropped_by(|m| {
        let third = styles(m)[2];
        m.set_active_style(Some(third)).unwrap();
    });
}

#[test]
fn removing_the_active_style_drops_the_current_styles_values() {
    current_style_dropped_by(|m| {
        let active = m.active_style().unwrap();
        m.remove_style(active).unwrap();
    });
}

#[test]
fn removing_an_earlier_style_drops_the_current_styles_values() {
    current_style_dropped_by(|m| {
        let first = styles(m)[0];
        m.remove_style(first).unwrap();
    });
}

#[test]
fn adding_a_style_keeps_the_current_styles_values() {
    let source = three_styles();
    let mut m = model(&source);
    let rendering = m.rendering().expect("rendering").clone();
    m.add_style("fourth", rendering).unwrap();
    let (out, notes) = write(&m, Release::R2017);
    assert_eq!(current(&out), current(&source));
    assert_eq!(
        replaced(&notes, CarriedFamily::WorkingStyle),
        0,
        "{notes:?}"
    );
}

// ------------------------------------------- an active section plane, id 0

/// The plane values of the root's active section plane as stored, `None` for
/// a null pointer.
fn active_plane(bytes: &[u8]) -> Option<[f64; 4]> {
    let all = typed(bytes);
    let id = ids(&values(&all, "File17.space.active_section")[0])[0];
    (id != 0).then(|| {
        [0, 1, 2, 3].map(|i| float(value(&all, &format!("SectionPlane17.plane[{i}]"), id)))
    })
}

/// Two section planes, the second active, its persistent id taken away so
/// that the active plane has the id 0.
fn second_plane_active() -> (Vec<u8>, [f64; 4]) {
    let mut m = model(&corpus_bytes(BASE));
    m.add_section_plane(ROOT, [0.0, 0.0, 1.0, -1.0]).unwrap();
    let second = m.add_section_plane(ROOT, [0.0, 0.0, 1.0, -2.0]).unwrap();
    m.set_active_section_plane(ROOT, Some(second)).unwrap();
    let (bytes, _) = write(&m, Release::R2017);
    let plane = active_plane(&bytes).expect("the premise: an active plane");
    let pids = first_ids(&typed(&bytes), "SectionPlane17.pre.pid");
    assert_eq!(pids.len(), 2);
    let bytes = patched_where(&bytes, &stored_pid(pids[1]), &[0], |got| {
        first_ids(got, "SectionPlane17.pre.pid") == [pids[0], 0]
    });
    // The pointer is not null: it names the plane of id 0, which the leaves
    // list under another identity.
    assert_eq!(active_plane(&bytes), Some(plane));
    (bytes, plane)
}

#[test]
fn an_active_plane_with_id_0_stays_active() {
    let (source, plane) = second_plane_active();
    let m = model(&source);
    let (out, _) = write(&m, Release::R2017);
    assert_eq!(active_plane(&out), Some(plane));
}

/// The active plane written after `edit`, the unedited write having kept the
/// one read.
fn active_after(edit: impl FnOnce(&mut Model)) -> Option<[f64; 4]> {
    let (source, plane) = second_plane_active();
    let mut m = model(&source);
    let (kept, _) = write(&m, Release::R2017);
    assert_eq!(active_plane(&kept), Some(plane), "before the edit");
    edit(&mut m);
    active_plane(&write(&m, Release::R2017).0)
}

#[test]
fn set_active_section_plane_does_not_use_the_stored_position() {
    let got = active_after(|m| {
        let first = m.section_planes(ROOT).next().unwrap();
        m.set_active_section_plane(ROOT, Some(first)).unwrap();
    });
    assert_eq!(got, Some([0.0, 0.0, 1.0, -1.0]), "the plane set");
}

#[test]
fn removing_a_section_plane_drops_the_stored_position() {
    let got = active_after(|m| {
        let first = m.section_planes(ROOT).next().unwrap();
        m.remove_section_plane(first).unwrap();
    });
    assert_eq!(got, None, "the id rule writes null for id 0");
}

#[test]
fn adding_a_section_plane_drops_the_stored_position() {
    let got = active_after(|m| {
        m.add_section_plane(ROOT, [0.0, 0.0, 1.0, -3.0]).unwrap();
    });
    assert_eq!(got, None, "the id rule writes null for id 0");
}

// ----------------------------------------- faces of equal plane fingerprint

/// `n` coincident faces.
fn coincident(n: usize) -> Vec<u8> {
    let square: [P; 4] = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    let mut m = model(&corpus_bytes(BASE));
    m.clear(ROOT).unwrap();
    m.remove_unplaced_groups();
    for _ in 0..n {
        m.add_face(ROOT, &square, &[]).unwrap();
    }
    let (bytes, _) = write(&m, Release::R2017);
    assert_eq!(model(&bytes).faces(ROOT).count(), n);
    bytes
}

/// `bytes` with every face given the first face's persistent id, which makes
/// the plane fingerprints of coincident faces equal.
fn one_id(bytes: &[u8]) -> Vec<u8> {
    let pids = first_ids(&typed(bytes), "Face17.pre.pid");
    let mut out = bytes.to_vec();
    for i in 1..pids.len() {
        let mut want = pids.clone();
        want[1..=i].fill(pids[0]);
        out = patched_where(&out, &stored_pid(pids[i]), &stored_pid(pids[0]), |got| {
            first_ids(got, "Face17.pre.pid") == want
        });
    }
    out
}

fn face_owners(all: &[Leaf]) -> Vec<u32> {
    all.iter()
        .filter(|l| l.path == "Face17.loops")
        .map(|l| l.owner.unwrap())
        .collect()
}

/// The stored plane distance of each face, in file order.
fn distances(bytes: &[u8]) -> Vec<u64> {
    values(&typed(bytes), "Face17.plane[3]")
        .iter()
        .map(|v| float(v).to_bits())
        .collect()
}

/// `n` coincident faces whose stored planes differ in their last bits.
fn distinct_planes(n: usize) -> Vec<u8> {
    let mut bytes = coincident(n);
    for i in 1..n {
        let all = typed(&bytes);
        let face = face_owners(&all)[i];
        let normal_z = float(value(&all, "Face17.plane[2]", face));
        let held = float(value(&all, "Face17.plane[3]", face));
        let new = i as f64 * 1e-12;
        bytes = patched(
            &bytes,
            &f64s(&[normal_z, held]),
            &f64s(&[normal_z, new]),
            "Face17.plane[3]",
            Some(face),
        );
    }
    bytes
}

#[test]
fn faces_of_equal_print_keep_their_own_planes() {
    let source = one_id(&distinct_planes(3));
    let (out, _) = write(&model(&source), Release::R2017);
    assert_eq!(distances(&out), distances(&source));
}

/// The later faces take an earlier ordinal, and may take each other's
/// value; what stays is that no two share one.
#[test]
fn removing_one_of_several_equal_faces_keeps_the_rest_apart() {
    let source = one_id(&distinct_planes(3));
    let held = distances(&source);
    let mut m = model(&source);
    let first = m.faces(ROOT).next().unwrap();
    m.remove_face(first).unwrap();
    let got = distances(&write(&m, Release::R2017).0);
    assert_eq!(got.len(), 2);
    assert_ne!(got[0], got[1], "{got:?}");
    assert!(got.iter().all(|d| held.contains(d)), "{got:?} of {held:?}");
}

/// The convex byte of each face's one loop, in file order.
fn convex(bytes: &[u8]) -> Vec<LeafValue> {
    values(&typed(bytes), "Loop17.c[1]")
}

#[test]
fn faces_of_equal_print_keep_their_own_convex_bytes() {
    let source = coincident(2);
    let all = typed(&source);
    let face = face_owners(&all)[0];
    let l = ids(value(&all, "Face17.loops", face))[0];
    assert_eq!(value(&all, "Loop17.c[1]", l), &LeafValue::Int(1));
    let source = patched(&source, &[1, 1], &[1, 0], "Loop17.c[1]", Some(l));
    assert_eq!(convex(&source), [LeafValue::Int(0), LeafValue::Int(1)]);
    let source = one_id(&source);
    let (out, _) = write(&model(&source), Release::R2017);
    assert_eq!(convex(&out), convex(&source));
}

/// The direction bytes of each face's one loop, in file order.
fn directions(bytes: &[u8]) -> Vec<Vec<LeafValue>> {
    let all = typed(bytes);
    face_owners(&all)
        .into_iter()
        .map(|f| {
            let l = ids(value(&all, "Face17.loops", f))[0];
            ids(value(&all, "Loop17.uses", l))
                .into_iter()
                .map(|u| value(&all, "EdgeUse17.dir", u).clone())
                .collect()
        })
        .collect()
}

#[test]
fn faces_of_equal_print_keep_their_own_loop_uses() {
    let source = coincident(2);
    let all = typed(&source);
    let face = face_owners(&all)[0];
    let l = ids(value(&all, "Face17.loops", face))[0];
    let third = ids(value(&all, "Loop17.uses", l))[2];
    let LeafValue::Int(held) = value(&all, "EdgeUse17.dir", third) else {
        panic!("a direction byte");
    };
    let held = u8::try_from(*held).unwrap();
    // The byte and what precedes it vary with the writer: every place of the
    // one byte is tried.
    let source = patched(&source, &[held], &[1 - held], "EdgeUse17.dir", Some(third));
    let source = one_id(&source);
    let stored = directions(&source);
    assert_ne!(stored[0], stored[1]);
    let (out, _) = write(&model(&source), Release::R2017);
    assert_eq!(directions(&out), stored);
}

// ------------------------------- an active section plane in a definition, id 0

/// The plane distances of the active section planes of the definition and of
/// the root, as stored; `None` for a null pointer.
fn active_distances(bytes: &[u8]) -> [Option<f64>; 2] {
    let all = typed(bytes);
    ["Def17.space.active_section", "File17.space.active_section"].map(|path| {
        let held = values(&all, path);
        assert_eq!(held.len(), 1, "{path}");
        let id = ids(&held[0])[0];
        (id != 0).then(|| float(value(&all, "SectionPlane17.plane[3]", id)))
    })
}

/// A definition and the root, each with two section planes, the second
/// active and without its persistent id: distances -4 and -2.
fn active_in_a_definition_and_the_root() -> Vec<u8> {
    let mut m = model(&corpus_bytes(BASE));
    m.clear(ROOT).unwrap();
    m.remove_unplaced_groups();
    let d = m.add_definition("D", DefinitionKind::Component).unwrap();
    let inside = Entities::Definition(d);
    m.add_edge(inside, [0.0; 3], [10.0, 0.0, 0.0]).unwrap();
    m.add_instance(ROOT, d, skpwright::Transform::IDENTITY)
        .unwrap();
    for (within, distances) in [(inside, [-3.0, -4.0]), (ROOT, [-1.0, -2.0])] {
        m.add_section_plane(within, [0.0, 0.0, 1.0, distances[0]])
            .unwrap();
        let second = m
            .add_section_plane(within, [0.0, 0.0, 1.0, distances[1]])
            .unwrap();
        m.set_active_section_plane(within, Some(second)).unwrap();
    }
    let (mut bytes, _) = write(&m, Release::R2017);
    assert_eq!(active_distances(&bytes), [Some(-4.0), Some(-2.0)]);
    for distance in [-4.0, -2.0] {
        let all = typed(&bytes);
        let plane = all
            .iter()
            .find(|l| l.path == "SectionPlane17.plane[3]" && l.value == LeafValue::Float(distance))
            .expect("the plane")
            .owner
            .unwrap();
        let pid = ids(value(&all, "SectionPlane17.pre.pid", plane))[0];
        assert_ne!(pid, 0);
        let mut want = first_ids(&all, "SectionPlane17.pre.pid");
        let at = want.iter().position(|&p| p == pid).unwrap();
        want[at] = 0;
        bytes = patched_where(&bytes, &stored_pid(pid), &[0], |got| {
            first_ids(got, "SectionPlane17.pre.pid") == want
        });
    }
    assert_eq!(active_distances(&bytes), [Some(-4.0), Some(-2.0)]);
    bytes
}

#[test]
fn an_active_plane_with_id_0_stays_active_in_each_container() {
    let source = active_in_a_definition_and_the_root();
    let (out, _) = write(&model(&source), Release::R2017);
    assert_eq!(active_distances(&out), [Some(-4.0), Some(-2.0)]);
}

/// The definition's and the root's active planes written after `edit` of the
/// definition, the unedited write having kept both.
fn definition_edited(edit: impl FnOnce(&mut Model, Entities)) -> [Option<f64>; 2] {
    let source = active_in_a_definition_and_the_root();
    let mut m = model(&source);
    let (kept, _) = write(&m, Release::R2017);
    assert_eq!(
        active_distances(&kept),
        [Some(-4.0), Some(-2.0)],
        "before the edit"
    );
    let within = Entities::Definition(m.definitions().next().unwrap());
    edit(&mut m, within);
    active_distances(&write(&m, Release::R2017).0)
}

#[test]
fn removing_a_section_plane_of_a_definition_drops_its_position_alone() {
    let got = definition_edited(|m, within| {
        let first = m.section_planes(within).next().unwrap();
        m.remove_section_plane(first).unwrap();
    });
    assert_eq!(got, [None, Some(-2.0)]);
}

#[test]
fn adding_a_section_plane_to_a_definition_drops_its_position_alone() {
    let got = definition_edited(|m, within| {
        m.add_section_plane(within, [0.0, 0.0, 1.0, -5.0]).unwrap();
    });
    assert_eq!(got, [None, Some(-2.0)]);
}

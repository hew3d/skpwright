//! §10.10, §16.15: the word of a scene's saved properties holds seven
//! properties every release shares (`0x7F`). The bits above are
//! [`SceneProperties`] in an archive file and in a stream file of 2018 to
//! 2020, which hold the same word. In a stream file of 2017 or earlier
//! they are the older application's, so a model keeps them apart
//! (`SceneRef::stream_flags`).
//!
//! A write for the archive container or a stream release of 2018 to 2020
//! makes one word: the archive's, with bits 1024 and 2048 of the flags.
//! The flags' 128, 256 and 512 are replaced, as SketchUp's conversion does,
//! and a note says so where one of them was set and the written word does
//! not have it. A stream write up to 2017 holds the flags as they are.
//!
//! Witnesses: `2017/scene-properties.skp` (`0xfef`, `0x0e6f` in its 2026
//! twin), `2018/match-photo.skp` (`0x209`, as `2026/match-photo.skp`),
//! `2018/annotation-order.skp` (`0x3ff`).

mod common;
mod written;

#[path = "../../skpwright-api-tests/tests/support/rebuild.rs"]
mod rebuild;

use common::corpus_bytes;
use skpwright::unstable::census::{leaves, LeafValue};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::StreamDocument;
use skpwright::{
    Container, ErrorKind, Model, Note, NoteKind, Release, SceneProperties, WriteOptions,
};
use written::env;

const SHARED: u32 = 0x7F;

fn read(file: &str) -> Model {
    Model::parse(&corpus_bytes(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// The saved word of each scene of a stream file, in file order.
fn words(bytes: &[u8]) -> Vec<u32> {
    leaves(bytes)
        .expect("leaves")
        .iter()
        .filter(|l| l.path.contains("Scene") && l.path.ends_with(".flags"))
        .map(|l| match l.value {
            LeafValue::Int(v) => v as u32,
            ref other => panic!("{other:?}"),
        })
        .collect()
}

fn write(m: &Model, release: Release) -> (Vec<u8>, Vec<Note>) {
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    let written = m
        .to_bytes(&options)
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    (written.bytes, written.notes)
}

fn flags_of(m: &Model) -> Vec<u32> {
    m.scenes()
        .map(|s| m.scene(s).unwrap().stream_flags())
        .collect()
}

fn scene_notes(notes: &[Note]) -> Vec<Option<usize>> {
    notes
        .iter()
        .filter(|n| n.kind() == NoteKind::StreamSceneFlags)
        .map(Note::count)
        .collect()
}

/// Each committed stream file that holds a bit past the shared ones, with
/// its words.
fn flagged_files() -> Vec<(std::path::PathBuf, Vec<u8>, Vec<u32>)> {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "skp") {
                out.push(path);
            }
        }
    }
    let mut all = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus"),
        &mut all,
    );
    all.sort();
    all.into_iter()
        .filter_map(|path| {
            let bytes = std::fs::read(&path).unwrap();
            let m = RawModel::parse(&bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"));
            if m.container != Container::Stream || m.read_in_part() {
                return None;
            }
            let words = words(&bytes);
            words
                .iter()
                .any(|w| w & !SHARED != 0)
                .then_some((path, bytes, words))
        })
        .collect()
}

/// Passes before the change: a stream file written at its own release holds
/// each scene's word as read.
#[test]
fn the_stream_files_keep_their_scene_word() {
    let files = flagged_files();
    assert_eq!(
        files.len(),
        15,
        "{:#?}",
        files.iter().map(|f| &f.0).collect::<Vec<_>>()
    );
    for (path, bytes, want) in files {
        let m = RawModel::parse(&bytes).unwrap();
        let written = StreamDocument::from_model(&m, m.release().expect("a release"))
            .unwrap_or_else(|e| panic!("{path:?}: {e}"))
            .write();
        assert_eq!(words(&written), want, "{path:?}");
    }
}

/// Up to 2017. The files of 2018 to 2020 are read whole, below.
#[test]
fn a_stream_scenes_high_bits_are_held_apart() {
    let mut seen = 0;
    for (path, bytes, want) in flagged_files() {
        let raw = RawModel::parse(&bytes).unwrap();
        if raw.release().expect("a release") > Release::R2017 {
            continue;
        }
        seen += 1;
        let m = Model::parse(&bytes).unwrap();
        let flags = flags_of(&m);
        assert_eq!(flags.len(), want.len(), "{path:?}");
        for (i, s) in m.scenes().enumerate() {
            let saved = raw.scenes[i].saved.0;
            assert_eq!(saved, want[i] & SHARED, "{path:?}: scene {i}, saved");
            assert_eq!(flags[i], want[i] & !SHARED, "{path:?}: scene {i}, flags");
            // The environment bit of `saved()` is the page's entry, not the
            // word's.
            let public = m.scene(s).unwrap().saved().0;
            assert_eq!(
                public & !SceneProperties::ENVIRONMENT,
                want[i] & SHARED,
                "{path:?}: scene {i}"
            );
        }
    }
    assert!(seen > 0);
    let flags = flags_of(&read("2017/scene-properties.skp"));
    assert!(flags.contains(&0xF80), "{flags:x?}");
}

/// The committed stream files of 2018 to 2020 that have scenes.
fn files_2018_to_2020() -> Vec<(String, Vec<u8>, Release, Vec<u32>)> {
    let mut out = Vec::new();
    for (dir, release) in [
        ("2018", Release::R2018),
        ("2019", Release::R2019),
        ("2020", Release::R2020),
    ] {
        let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
        let mut names: Vec<String> = std::fs::read_dir(at.join(dir))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.ends_with(".skp"))
            .collect();
        names.sort();
        for name in names {
            let file = format!("{dir}/{name}");
            let bytes = corpus_bytes(&file);
            let words = words(&bytes);
            if !words.is_empty() {
                out.push((file, bytes, release, words));
            }
        }
    }
    assert!(
        out.iter().any(|f| f.3.iter().any(|w| w & !SHARED != 0)),
        "some have high bits"
    );
    out
}

/// From 2018 the stream word is the archive word: it is read whole, with no
/// stream flags, and written back at the file's own release.
#[test]
fn a_scene_of_2018_to_2020_is_read_whole() {
    for (file, bytes, release, want) in files_2018_to_2020() {
        let raw = RawModel::parse(&bytes).unwrap();
        let saved: Vec<u32> = raw.scenes.iter().map(|s| s.saved.0).collect();
        assert_eq!(saved, want, "{file}: saved");
        let m = Model::parse(&bytes).unwrap();
        assert!(flags_of(&m).iter().all(|&f| f == 0), "{file}: flags");
        let public: Vec<u32> = m.scenes().map(|s| m.scene(s).unwrap().saved().0).collect();
        assert_eq!(public, want, "{file}: saved()");
        let (written, notes) = write(&m, release);
        assert_eq!(words(&written), want, "{file}: written");
        assert_eq!(scene_notes(&notes), [], "{file}");
    }
}

/// A scene of an archive file has no stream flags, whatever its word holds,
/// and a stream write leaves its high bits out with no note, as before.
#[test]
fn an_archive_scenes_high_bits_are_not_stream_flags() {
    let m = read("2025/genuine_scenes_2025.skp");
    let saved: Vec<u32> = m.scenes().map(|s| m.scene(s).unwrap().saved().0).collect();
    assert!(
        saved.iter().any(|w| w & !SHARED != 0),
        "the witness has some"
    );
    assert!(flags_of(&m).iter().all(|&f| f == 0));
    let (bytes, notes) = write(&m, Release::R2017);
    let want: Vec<u32> = saved.iter().map(|w| w & SHARED).collect();
    assert_eq!(words(&bytes), want);
    assert_eq!(scene_notes(&notes), []);
    // A stream file of 2020 holds the word an archive file does.
    let (archive, _) = write(&m, Release::LATEST);
    let (bytes, notes) = write(&m, Release::R2020);
    assert_eq!(words(&bytes), archive_words(&archive));
    assert_eq!(scene_notes(&notes), []);
}

/// The `0x7149` of each scene of a written archive file, in file order.
fn archive_words(bytes: &[u8]) -> Vec<u32> {
    written::all_below(&written::root(bytes), 0x7149)
        .iter()
        .map(|r| u32::from_le_bytes(written::leaf(r).try_into().expect("a u32")))
        .collect()
}

/// `2017/scene-properties.skp` with one scene per word, held as a read of a
/// stream file of 2017 holds it: the shared bits saved, the rest apart.
fn with_words(words: &[u32]) -> Model {
    let mut m = RawModel::parse(&corpus_bytes("2017/scene-properties.skp")).unwrap();
    let one = m.scenes[0].clone();
    m.selected_scene = None;
    m.scenes = words
        .iter()
        .enumerate()
        .map(|(i, &w)| {
            let mut s = one.clone();
            s.name = format!("s{i}");
            s.saved = SceneProperties(w & SHARED);
            s.stream_flags = w & !SHARED;
            s
        })
        .collect();
    Model::from_raw(m)
}

/// §16.15: the words of SketchUp's conversion. The note is for a set older
/// bit that the written word does not have, which of these only `0xfef` has
/// (128 and 256).
#[test]
fn the_written_word_is_the_one_sketchups_conversion_makes() {
    for (word, want, noted) in [
        (0x007F, 0x03FF, false),
        (0x0FFF, 0x0FFF, false),
        (0x0FEF, 0x0E6F, true),
        (0x0FDF, 0x0FDF, false),
    ] {
        let m = with_words(&[word]);
        let (bytes, notes) = write(&m, Release::LATEST);
        assert_eq!(archive_words(&bytes), [want], "{word:#x}: archive");
        let expect: &[Option<usize>] = if noted { &[Some(1)] } else { &[] };
        assert_eq!(scene_notes(&notes), expect, "{word:#x}: archive");
        for release in [Release::R2018, Release::R2019, Release::R2020] {
            let (bytes, notes) = write(&m, release);
            assert_eq!(words(&bytes), [want], "{word:#x}: {release:?}");
            assert_eq!(scene_notes(&notes), expect, "{word:#x}: {release:?}");
        }
        // Up to 2017 the word is as held, with no note.
        let (bytes, notes) = write(&m, Release::R2017);
        assert_eq!(words(&bytes), [word], "{word:#x}: 2017");
        assert_eq!(scene_notes(&notes), [], "{word:#x}: 2017");
    }
    // One note counts the scenes it is true of.
    let m = with_words(&[0x007F, 0x0FEF, 0x0FFF, 0x0FEF]);
    for release in [Release::LATEST, Release::R2020] {
        assert_eq!(scene_notes(&write(&m, release).1), [Some(2)]);
    }
}

/// A file of 2018 written for the newer container holds its word, which is
/// the word of SketchUp's own 2026 save.
#[test]
fn a_2018_scene_is_written_as_sketchups_2026_twin_holds_it() {
    for name in ["match-photo", "annotation-order"] {
        let m = read(&format!("2018/{name}.skp"));
        let (bytes, notes) = write(&m, Release::LATEST);
        let twin = archive_words(&corpus_bytes(&format!("2026/{name}.skp")));
        assert_eq!(archive_words(&bytes), twin, "{name}");
        assert_eq!(scene_notes(&notes), [], "{name}");
        // And for 2017 it keeps the shared bits, with no note.
        let (stream, notes) = write(&m, Release::R2017);
        let want: Vec<u32> = twin.iter().map(|w| w & SHARED).collect();
        assert_eq!(words(&stream), want, "{name}");
        assert_eq!(scene_notes(&notes), [], "{name}");
    }
    assert_eq!(
        archive_words(&corpus_bytes("2026/match-photo.skp")),
        [0x209]
    );
}

/// The older file of the pair SketchUp converted: written for 2027 it holds
/// the twin's words, and the note counts the scenes that lose 128 or 256.
#[test]
fn a_2017_scene_is_written_as_sketchups_twin_holds_it() {
    let bytes = corpus_bytes("2017/scene-properties.skp");
    let count = words(&bytes).iter().filter(|w| *w & 0x180 != 0).count();
    assert!(count > 0);
    let (written, notes) = write(&Model::parse(&bytes).unwrap(), Release::R2027);
    let twin = archive_words(&corpus_bytes("2026/scene-properties.skp"));
    assert_eq!(archive_words(&written), twin);
    assert!(twin.contains(&0xE6F), "{twin:x?}");
    assert_eq!(scene_notes(&notes), [Some(count)]);
}

#[test]
fn a_model_without_stream_flags_gets_no_note() {
    let mut m = read("2017/scene-properties.skp");
    for s in m.scenes().collect::<Vec<_>>() {
        m.scene_mut(s).unwrap().set_stream_flags(0).unwrap();
    }
    assert_eq!(scene_notes(&write(&m, Release::LATEST).1), []);
}

/// The note counts the scenes that lose a flag: not the scenes, and not the
/// scenes whose flags are all carried over.
#[test]
fn the_note_counts_the_flagged_scenes() {
    let mut m = Model::new();
    for (name, flags) in [("a", 0x80), ("b", 0), ("c", 0xF80), ("d", 0xC00)] {
        let s = m.add_scene(name).unwrap();
        m.scene_mut(s).unwrap().set_stream_flags(flags).unwrap();
    }
    let (bytes, notes) = write(&m, Release::R2017);
    assert_eq!(scene_notes(&notes), []);
    let got: Vec<u32> = words(&bytes).iter().map(|w| w & !SHARED).collect();
    assert_eq!(got, [0x80, 0, 0xF80, 0xC00]);
    // A built scene does not save the environment, so 512 is not written.
    for release in [Release::LATEST, Release::R2020] {
        assert_eq!(scene_notes(&write(&m, release).1), [Some(2)]);
    }
}

/// A stream flag past `0xFFF` is neither carried into the newer word nor
/// replaced, so a write for the newer container or 2018 to 2020 counts it
/// in the note. The 1024 and 2048 bits it holds next to it are carried.
#[test]
fn a_stream_flag_past_0xfff_is_counted_in_the_note() {
    let mut m = Model::new();
    for (name, flags) in [("a", 0x1000), ("b", 0x1C00), ("c", 0xC00)] {
        let s = m.add_scene(name).unwrap();
        m.scene_mut(s).unwrap().set_stream_flags(flags).unwrap();
    }
    let (bytes, notes) = write(&m, Release::R2017);
    assert_eq!(scene_notes(&notes), []);
    let got: Vec<u32> = words(&bytes).iter().map(|w| w & !SHARED).collect();
    assert_eq!(got, [0x1000, 0x1C00, 0xC00]);
    for release in [Release::LATEST, Release::R2020] {
        assert_eq!(scene_notes(&write(&m, release).1), [Some(2)], "{release:?}");
    }
}

#[test]
fn a_shared_bit_is_refused_as_a_stream_flag() {
    let mut m = Model::new();
    let s = m.add_scene("a").unwrap();
    m.scene_mut(s).unwrap().set_stream_flags(0xF80).unwrap();
    for bad in [1, 0x40, 0x7F, 0x81, 0xFFFF_FFFF] {
        let e = m
            .scene_mut(s)
            .unwrap()
            .set_stream_flags(bad)
            .expect_err("a shared bit");
        assert_eq!(e.kind(), ErrorKind::InvalidInput, "{bad:#x}");
        assert_eq!(m.scene(s).unwrap().stream_flags(), 0xF80, "{bad:#x}");
    }
    for good in [0, 0x80, 0xFFFF_FF80] {
        m.scene_mut(s).unwrap().set_stream_flags(good).unwrap();
        assert_eq!(m.scene(s).unwrap().stream_flags(), good);
    }
}

/// `set_saved` is about the shared word and the archive bits; the stream
/// flags stay.
#[test]
fn set_saved_leaves_the_stream_flags() {
    let bytes = corpus_bytes("2017/scene-properties.skp");
    let (mut m, want) = (Model::parse(&bytes).unwrap(), words(&bytes));
    let flags = flags_of(&m);
    for s in m.scenes().collect::<Vec<_>>() {
        let saved = m.scene(s).unwrap().saved();
        m.scene_mut(s).unwrap().set_saved(saved).unwrap();
    }
    assert_eq!(flags_of(&m), flags);
    assert_eq!(words(&write(&m, Release::R2017).0), want);
}

/// A model rebuilt through the public API holds the stream flags.
#[test]
fn a_rebuilt_model_keeps_the_stream_flags() {
    let m = read("2017/scene-properties.skp");
    let (rebuilt, refused) = rebuild::rebuild_reporting(&m);
    assert!(refused.is_empty());
    assert_eq!(flags_of(&rebuilt), flags_of(&m));
}

/// In an archive file and a stream file of 2018 to 2020, bits 1024 and
/// 2048 of the stream flags appear in the word; 128, 256 and 512 change no
/// byte.
#[test]
fn only_1024_and_2048_of_the_stream_flags_reach_a_newer_word() {
    let written = |flags: u32, release| {
        let mut m = read("2017/scene-properties.skp");
        for s in m.scenes().collect::<Vec<_>>() {
            m.scene_mut(s).unwrap().set_stream_flags(flags).unwrap();
        }
        write(&m, release).0
    };
    type Words = fn(&[u8]) -> Vec<u32>;
    for (release, word) in [
        (Release::LATEST, archive_words as Words),
        (Release::R2020, words as Words),
    ] {
        let none = written(0, release);
        for flags in [0x80, 0x100, 0x200, 0x380] {
            assert!(written(flags, release) == none, "{release:?}: {flags:#x}");
        }
        for flags in [0x400, 0x800, 0xC00] {
            let want: Vec<u32> = word(&none).iter().map(|w| w | flags).collect();
            assert_ne!(want, word(&none), "{release:?}: {flags:#x}");
            assert_eq!(
                word(&written(flags, release)),
                want,
                "{release:?}: {flags:#x}"
            );
        }
    }
}

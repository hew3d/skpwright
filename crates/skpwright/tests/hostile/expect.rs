//! What the library does with each generated input ([`crate::generate`]),
//! each case on a thread of [`STACK`] bytes.
//!
//! Where a recursion has a cap, one test reads at the cap and one past it.
//! Recursions no generator reaches are left to fuzzing: the edit of a
//! record found by id (its depth is that of a record tree, capped when the
//! tree is read), the descent of a stream file's placements past the writers'
//! own cap.

use skpwright::unstable::raw::{LayerFolder, RawModel};
use skpwright::unstable::ArchiveDocument;
use skpwright::{
    Color, Diagnostic, Dictionary, Entities, ErrorKind, FindingKind, Model, NoteKind, ReadOptions,
    Release, Value, WriteOptions,
};

use crate::generate as gen;
use crate::hostile::{fuzz_limits, STACK};

/// Run `f` on a thread of [`STACK`] bytes.
fn small(f: impl FnOnce() + Send) {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, f)
            .expect("spawning the test's thread");
        if let Err(panic) = thread.join() {
            std::panic::resume_unwind(panic);
        }
    });
}

/// No limit at all.
fn unlimited() -> ReadOptions {
    ReadOptions::new().work(u64::MAX).memory(u64::MAX)
}

/// The memory limit of [`fuzz_limits`] with the work left open, for a case
/// that the work limit would stop first.
fn memory_only() -> ReadOptions {
    ReadOptions::new().work(u64::MAX).memory(256 << 20)
}

fn parse(bytes: &[u8]) -> Model {
    Model::parse(bytes).unwrap_or_else(|e| panic!("{e}"))
}

fn said(m: &Model, wanted: impl Fn(&Diagnostic) -> bool) -> bool {
    m.diagnostics().iter().any(wanted)
}

fn dictionary_depth(d: &Dictionary) -> usize {
    1 + d.children.iter().map(dictionary_depth).max().unwrap_or(0)
}

fn array_depth(v: &Value) -> usize {
    match v {
        Value::Array(items) => 1 + items.iter().map(array_depth).max().unwrap_or(0),
        _ => 0,
    }
}

fn dictionaries(raw: &RawModel) -> impl Iterator<Item = &Dictionary> {
    raw.dictionaries.iter().flat_map(|a| &a.dictionaries)
}

/// The levels of the dictionaries named `d`.
fn levels(m: &Model) -> usize {
    dictionaries(m.as_raw())
        .filter(|d| d.name == "d")
        .map(dictionary_depth)
        .max()
        .unwrap_or(0)
}

/// The levels of the arrays in the dictionary `a`.
fn arrays(m: &Model) -> usize {
    dictionaries(m.as_raw())
        .filter(|d| d.name == "a")
        .flat_map(|d| &d.entries)
        .map(|(_, v)| array_depth(v))
        .max()
        .unwrap_or(0)
}

fn folder_depth(folders: &[LayerFolder]) -> usize {
    folders
        .iter()
        .map(|f| 1 + folder_depth(&f.folders))
        .max()
        .unwrap_or(0)
}

/// `true` when the tree of the archive file is read with a record kept as
/// bytes for its depth.
fn record_too_deep(file: &[u8]) -> bool {
    let mut doc = ArchiveDocument::open(file).expect("opens");
    doc.tree().expect("a tree");
    doc.notes()
        .iter()
        .any(|n| n.kind() == NoteKind::RecordTooDeep)
}

#[test]
fn committed_files_are_current() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/hostile");
    let bless = std::env::var_os("SKPWRIGHT_BLESS").is_some();
    if bless {
        std::fs::create_dir_all(&dir).expect("the directory");
    }
    for (name, bytes) in gen::committed() {
        assert!(bytes.len() <= gen::COMMITTED_MAX, "{name}: {}", bytes.len());
        let path = dir.join(format!("gen-{name}.bin"));
        if bless {
            std::fs::write(&path, &bytes).expect("writing");
        }
        let held = std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(held == bytes, "{name} differs from what is generated");
    }
}

/// Guards against a stack overflow and a walk that does not end, not against
/// any cap's value.
#[test]
fn self_placing_reads_validates_and_walks() {
    small(|| {
        for release in [Release::R2017, Release::R2027] {
            let m = parse(&gen::self_placing(release));
            assert!(m
                .validate()
                .iter()
                .any(|f| f.kind == FindingKind::SelfPlacement));
            let _ = m.mesh_json();
            assert!(m.walk(1000).count() <= 1000);
        }
    });
}

#[test]
fn fan_out_reads() {
    small(|| {
        for release in [Release::R2017, Release::R2027] {
            let m = parse(&gen::fan_out(release));
            assert_eq!(m.definition_count(), gen::FAN_DEFINITIONS);
            assert_eq!(m.placement_count(100_000), None);
        }
    });
}

#[test]
fn big_face_reads() {
    let bytes = gen::big_face();
    small(|| {
        let m = parse(&bytes);
        assert_eq!(m.faces(Entities::Root).count(), 1);
        assert_eq!(m.edges(Entities::Root).count(), gen::BIG_FACE_EDGES);
    });
}

#[test]
fn many_inflations_reads() {
    small(|| {
        parse(&gen::many_inflations());
    });
}

#[test]
fn deep_groups_at_and_past_the_cap() {
    small(|| {
        for release in [Release::R2017, Release::R2027] {
            for n in [64, 65, 2000] {
                let m = parse(&gen::deep_groups(n, release));
                assert_eq!(m.definition_count(), n, "{release} {n}");
                assert_eq!(m.placement_count(10_000), Some(n as u64));
                assert_eq!(m.walk(10_000).count(), n);
                let _ = m.mesh_json();
                let _ = m.validate();
            }
        }
    });
}

#[test]
fn deep_array_stream_at_and_past_the_cap() {
    small(|| {
        let at = parse(&gen::deep_array_stream(9));
        assert_eq!(arrays(&at), 9);
        assert!(!said(&at, |d| matches!(
            d,
            Diagnostic::WholeFileRefused { .. }
        )));
        for n in [10, 1000] {
            let past = parse(&gen::deep_array_stream(n));
            assert!(
                said(&past, |d| matches!(
                    d,
                    Diagnostic::WholeFileRefused { detail } if detail.contains("deeper than 8")
                )),
                "{n}: {:?}",
                past.diagnostics()
            );
        }
    });
}

#[test]
fn deep_array_archive_at_and_past_the_cap() {
    small(|| {
        let at = parse(&gen::deep_array_archive(32));
        assert_eq!(arrays(&at), 32);
        assert!(!said(&at, |d| matches!(d, Diagnostic::UnreadValue { .. })));
        for n in [33, 65] {
            let past = parse(&gen::deep_array_archive(n));
            assert_eq!(arrays(&past), 33, "{n}");
            assert!(said(&past, |d| matches!(d, Diagnostic::UnreadValue { .. })));
        }
    });
}

#[test]
fn deep_dictionaries_at_and_past_the_cap() {
    type Make = fn(usize) -> Vec<u8>;
    small(|| {
        for make in [
            gen::deep_dictionary_stream as Make,
            gen::deep_dictionary_archive,
        ] {
            let cut = |m: &Model| said(m, |d| matches!(d, Diagnostic::DictionaryNesting { .. }));
            let at = parse(&make(17));
            assert_eq!(levels(&at), 17);
            assert!(!cut(&at), "{:?}", at.diagnostics());
            for n in [18, 100] {
                let past = parse(&make(n));
                assert_eq!(levels(&past), 17, "{n}");
                assert!(cut(&past), "{n}: {:?}", past.diagnostics());
            }
        }
    });
}

fn walk_ran_out(m: &Model) -> bool {
    said(
        m,
        |d| matches!(d, Diagnostic::ContinuousFallback { detail, .. } if detail == "<recursion limit>"),
    )
}

#[test]
fn deep_objects_of_the_grammar_at_and_past_the_cap() {
    small(|| {
        let at = parse(&gen::deep_dictionary_stream(127));
        assert!(
            !said(&at, |d| matches!(d, Diagnostic::WholeFileRefused { .. })),
            "{:?}",
            at.diagnostics()
        );
        let past = parse(&gen::deep_dictionary_stream(128));
        assert!(
            said(&past, |d| matches!(d, Diagnostic::WholeFileRefused { .. })),
            "{:?}",
            past.diagnostics()
        );
    });
}

#[test]
fn deep_objects_of_the_walk_at_and_past_the_cap() {
    small(|| {
        let at = parse(&gen::deep_face_dictionary_refused(199));
        assert!(!walk_ran_out(&at), "{:?}", at.diagnostics());
        for n in [200, 2000] {
            let past = parse(&gen::deep_face_dictionary_refused(n));
            assert!(walk_ran_out(&past), "{n}: {:?}", past.diagnostics());
        }
    });
}

/// The object that takes the most stack a level, at the walk's cap.
#[test]
fn deep_texts_of_the_walk_past_the_cap() {
    small(|| {
        for n in [401, 5_000] {
            let past = parse(&gen::deep_texts_refused(n));
            assert!(walk_ran_out(&past), "{n}: {:?}", past.diagnostics());
        }
    });
}

#[test]
fn deep_records_at_and_past_the_cap() {
    small(|| {
        for (n, deep) in [(65, false), (66, true), (2000, true)] {
            let file = gen::deep_record(n);
            parse(&file);
            assert_eq!(record_too_deep(&file), deep, "{n}");
        }
    });
}

/// The search for option sets goes no deeper than its cap; in this chain 25
/// levels are the most it searches whole.
#[test]
fn deep_option_search_at_and_past_the_cap() {
    small(|| {
        for n in [25, 26, 2000] {
            parse(&gen::deep_record(n));
        }
    });
}

#[test]
fn deep_folders_at_and_past_the_cap() {
    let too_deep = |m: &Model| {
        said(
            m,
            |d| matches!(d, Diagnostic::Skipped { class, .. } if class == "layer folders nested too deep"),
        )
    };
    small(|| {
        let at = parse(&gen::deep_folders(64));
        assert_eq!(folder_depth(&at.as_raw().features.layer_folders), 64);
        assert!(!too_deep(&at), "{:?}", at.diagnostics());
        for n in [65, 500] {
            let past = parse(&gen::deep_folders(n));
            assert!(too_deep(&past), "{n}: {:?}", past.diagnostics());
        }
    });
}

/// The folders of a stream file nest by references, so their depth is not
/// that of the records.
#[test]
fn deep_folders_of_a_stream_file_at_and_past_the_cap() {
    let too_deep = |m: &Model| {
        let cut = m.diagnostics().iter().filter(|d| {
            matches!(d, Diagnostic::Skipped { class, .. } if class == "layer folders nested too deep")
        });
        cut.count()
    };
    small(|| {
        let at = parse(&gen::deep_folders_stream(64));
        let folders = &at.as_raw().features.layer_folders;
        assert_eq!((folders.len(), folder_depth(folders)), (2, 64));
        assert_eq!(too_deep(&at), 0, "{:?}", at.diagnostics());
        for n in [65, 500, gen::DEEP_FOLDERS] {
            let bytes = gen::deep_folders_stream(n);
            let past = parse(&bytes);
            assert_eq!(folder_depth(&past.as_raw().features.layer_folders), 64);
            assert_eq!(too_deep(&past), 1, "{n}: {:?}", past.diagnostics());
            assert!(said(&past, |d| *d == Diagnostic::WholeFile), "{n}");
            // What follows a read recurses over the folders too.
            let copy = past.clone();
            assert!(!copy.to_json().is_empty());
            copy.validate();
            for release in [Release::R2020, Release::R2027] {
                let options = WriteOptions::new().release(release).unchecked();
                let written = copy.to_bytes(&options).expect("writes").bytes;
                let again = parse(&written);
                let folders = &again.as_raw().features.layer_folders;
                assert_eq!(folder_depth(folders), 64, "{n}");
                assert_eq!(too_deep(&again), 0, "{n}");
            }
        }
    });
}

/// Folders that each name the one before twice have `2^levels` places. The
/// readers of the folders and of their dictionaries stop at the same one.
#[test]
fn a_fan_out_of_folders_is_read_in_part() {
    fn count(folders: &[LayerFolder]) -> usize {
        folders.iter().map(|f| 1 + count(&f.folders)).sum()
    }
    small(|| {
        for n in [24, 64] {
            let bytes = gen::folder_fan_out(n);
            let (work, _) = skpwright::unstable::costs(&bytes).expect("reads").read;
            assert!(work < 1 << 23, "{n}: {work} units");
            let m = parse(&bytes);
            assert_eq!(count(&m.as_raw().features.layer_folders), 10_000);
            let cut = (m.diagnostics().iter())
                .filter(|d| {
                    matches!(d, Diagnostic::Skipped { class, bytes, .. }
                        if class == "layer folders and their dictionaries past 10000 places"
                            && *bytes > 0)
                })
                .count();
            assert_eq!(cut, 1, "{n}: {:?}", m.diagnostics());
            for k in 0..32 {
                let o = ReadOptions::new().work(work / 32 * k);
                let e = Model::parse_with(&bytes, &o).map(drop).expect_err("work");
                assert_eq!(e.kind(), ErrorKind::Limit, "{e}");
            }
        }
    });
}

/// Guards against a stack overflow and a read that does not end only: what
/// is asserted holds whatever the cap's value.
#[test]
fn deep_material_elements_at_and_past_the_cap() {
    small(|| {
        for n in [78, 79, 100_000] {
            let m = parse(&gen::deep_material_xml(n));
            assert!(m.materials().next().is_some(), "{n}");
            assert_eq!(levels(&m), 2, "{n}");
        }
    });
}

#[test]
fn edit_many_ends_in_ten_seconds() {
    const N: usize = 50_000;
    small(|| {
        // Six seconds with the checks of a checked build on a loaded
        // machine, so those builds get a wider bound.
        let seconds = if cfg!(debug_assertions) { 60 } else { 10 };
        let start = std::time::Instant::now();
        let mut m = Model::new();
        let in_time = |what: &str, k: usize| {
            assert!(
                start.elapsed().as_secs() < seconds,
                "{seconds} seconds passed at {what} {k}"
            );
        };
        for k in 0..N {
            m.add_section_plane(Entities::Root, [0.0, 0.0, 1.0, -(k as f64)])
                .expect("a section");
            in_time("section", k);
        }
        for k in 0..N {
            m.add_layer(&format!("L{k}")).expect("a layer");
            in_time("layer", k);
        }
        for k in 0..N {
            m.add_material(&format!("M{k}"), Color::new(1, 2, 3, 255))
                .expect("a material");
            in_time("material", k);
        }
        for k in 0..N {
            m.add_scene(&format!("S{k}")).expect("a scene");
            in_time("scene", k);
        }
    });
}

#[test]
fn a_stream_shared_by_many_entries_passes_the_memory_limit() {
    small(|| {
        let d = gen::shared_stream();
        let e = skpwright::Document::parse_with(&d, &memory_only())
            .map(drop)
            .expect_err("over the memory limit");
        assert_eq!(e.kind(), ErrorKind::Limit);
        assert!(e.to_string().contains("memory limit"), "{e}");
    });
}

#[test]
fn a_stream_shared_by_many_entries_passes_the_work_limit_first() {
    small(|| {
        let d = gen::shared_stream();
        let e = skpwright::Document::parse_with(&d, &fuzz_limits())
            .map(drop)
            .expect_err("over the work limit");
        assert_eq!(e.kind(), ErrorKind::Limit);
        assert!(e.to_string().contains("work limit"), "{e}");
    });
}

#[test]
fn a_fan_out_passes_the_limit_within_two_seconds() {
    small(|| {
        for release in [Release::R2017, Release::R2027] {
            let m = Model::parse_with(&gen::fan_out(release), &fuzz_limits()).expect("reads");
            let start = std::time::Instant::now();
            let e = m.mesh_json().expect_err("ten to the eleventh placements");
            assert_eq!(e.kind(), ErrorKind::Limit);
            assert!(start.elapsed().as_secs() < 2, "{:?}", start.elapsed());
        }
    });
}

#[test]
fn a_big_face_is_left_unchecked_and_not_written() {
    let d = gen::big_face();
    small(|| {
        match Model::parse_with(&d, &fuzz_limits()) {
            Ok(_) => {}
            Err(e) => assert_eq!(e.kind(), ErrorKind::Limit, "{e}"),
        }
        let mut m = Model::parse_with(&d, &unlimited()).expect("reads");
        m.set_limits(&fuzz_limits());
        let stopped = |m: &Model| {
            m.validate()
                .iter()
                .any(|f| f.kind == FindingKind::Unchecked)
        };
        let start = std::time::Instant::now();
        assert!(stopped(&m));
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
        let e = m.to_bytes(&WriteOptions::new()).expect_err("unchecked");
        assert_eq!(e.kind(), ErrorKind::Limit);
        m.to_bytes(&WriteOptions::new().unchecked())
            .expect("written without the check");
        m.set_limits(&unlimited());
        assert!(!stopped(&m));
    });
}

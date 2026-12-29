//! The budgets of a read and of the work after it, written ahead of the API
//! they need. Each module is compiled out until the package that adds its
//! API removes its `#[cfg(any())]`. Every case runs on a thread of 512 KiB.
//!
//! The stack work needs no new API: its cases are in `robustness.rs` and
//! `deep_nesting.rs`, marked ignored while they fail.

#![cfg(feature = "unstable")]

// Removed by W5a: `ReadOptions`, `Model::parse_with` and the budget of the
// stream readers, `unstable::costs`.
#[cfg(any())]
mod stream_limits {
    use skpwright::{detect_container, Container, ErrorKind, Model, ReadOptions};

    use super::support::*;

    #[test]
    fn work_and_memory_of_one_stop_every_stream_file() {
        small(|| every_file_stops_at_a_limit_of_one(Container::Stream));
    }

    #[test]
    fn every_stream_file_reads_with_no_limit() {
        small(|| every_file_reads_with_no_limit(Container::Stream));
    }

    #[test]
    fn the_costs_of_a_stream_file_are_the_same_twice() {
        small(|| costs_are_the_same_twice(Container::Stream));
    }

    #[test]
    fn the_message_names_the_limit() {
        small(|| {
            let d = corpus("2017/house.skp");
            let limit = |o: ReadOptions| {
                let e = Model::parse_with(&d, &o).expect_err("over the limit");
                assert_eq!(e.kind(), ErrorKind::Limit);
                e.to_string()
            };
            assert!(limit(ReadOptions::new().work(1)).contains("work limit of 1"));
            assert!(limit(ReadOptions::new().memory(1)).contains("memory limit of 1"));
            Model::parse_with(&d, &ReadOptions::new()).expect("the defaults");
            assert_eq!(detect_container(b"not a model"), Container::Unknown);
            let e = Model::parse_with(b"not a model", &ReadOptions::new().work(0))
                .expect_err("not a model");
            assert_eq!(e.kind(), ErrorKind::NotSketchUp);
        });
    }

    /// Two corpus files the grammar refuses and the fallback reads: one
    /// whole with bytes after its last record, which the walk reads, and
    /// one with a damaged root tail, which the byte scan reads.
    fn refused() -> Vec<(&'static str, Vec<u8>)> {
        let mut slack = corpus("2017/house.skp");
        slack.extend([0; 2048]);
        let mut tail = corpus("2017/box.skp");
        let marker = [0x58, 0x79, 0xf0, 0x6a, 0x00, 0xff, 0xfe, 0xff];
        let at = tail
            .windows(marker.len())
            .position(|w| w == marker)
            .expect("the root tail");
        tail[at + 5] = 0;
        vec![("walk", slack), ("byte scan", tail)]
    }

    #[test]
    fn a_refused_file_under_its_cost_is_a_limit_and_no_fallback_model() {
        small(|| {
            for (name, d) in refused() {
                let whole = Model::parse_with(&d, &unlimited()).expect("the fallback reads it");
                assert!(whole
                    .diagnostics()
                    .iter()
                    .any(|x| format!("{x:?}").starts_with("WholeFileRefused")));
                // The least work limit that gives a model, by halving.
                let ok = |work| Model::parse_with(&d, &unlimited().work(work)).is_ok();
                let (mut fails, mut reads) = (0_u64, 1_u64);
                while !ok(reads) {
                    fails = reads;
                    reads *= 2;
                }
                while reads - fails > 1 {
                    let mid = fails + (reads - fails) / 2;
                    if ok(mid) {
                        reads = mid;
                    } else {
                        fails = mid;
                    }
                }
                // The grammar takes every byte before it refuses, so these
                // limits end inside its attempt or inside the fallback.
                let len = d.len() as u64;
                let mut limits = vec![len, len + 1, len + len / 2, reads - 1, reads / 2];
                limits.extend((1..64).map(|k| reads / 64 * k));
                for work in limits.into_iter().filter(|&w| w < reads) {
                    match Model::parse_with(&d, &unlimited().work(work)) {
                        Ok(_) => panic!("{name}: a model at {work} of {reads}"),
                        Err(e) => assert_eq!(e.kind(), ErrorKind::Limit, "{name} {work}: {e}"),
                    }
                }
                let at = Model::parse_with(&d, &unlimited().work(reads)).expect("at its cost");
                assert_eq!(at.to_json(), whole.to_json(), "{name}");
                assert_eq!(at.diagnostics(), whole.diagnostics(), "{name}");
            }
        });
    }
}

// Removed by W5b: the budget of the ZIP layer, the archive readers and
// `ArchiveDocument`.
#[cfg(any())]
mod archive_limits {
    use skpwright::{Container, Document, ErrorKind, Model};

    use super::gen;
    use super::support::*;

    #[test]
    fn work_and_memory_of_one_stop_every_archive_file() {
        small(|| every_file_stops_at_a_limit_of_one(Container::Archive));
    }

    #[test]
    fn every_archive_file_reads_with_no_limit() {
        small(|| every_file_reads_with_no_limit(Container::Archive));
    }

    #[test]
    fn the_costs_of_an_archive_file_are_the_same_twice() {
        small(|| {
            costs_are_the_same_twice(Container::Archive);
            let d = gen::many_inflations();
            let of = |d| skpwright::unstable::costs(d).expect("reads");
            let (a, b) = (of(&d), of(&d));
            assert_eq!((a.read, a.validate, a.mesh), (b.read, b.validate, b.mesh));
        });
    }

    #[test]
    fn a_stream_shared_by_many_entries_passes_the_memory_limit() {
        small(|| {
            let d = gen::shared_stream();
            for e in [
                Document::parse_with(&d, &fuzz()).map(drop),
                Model::parse_with(&d, &fuzz()).map(drop),
            ] {
                let e = e.expect_err("over the memory limit");
                assert_eq!(e.kind(), ErrorKind::Limit);
                assert!(e.to_string().contains("memory limit"), "{e}");
            }
        });
    }
}

// Removed by W5c: the `_with` functions of the other entry points, `limits`
// and `set_limits`.
#[cfg(any())]
mod surface {
    use skpwright::{inspect_with, repack_with, verify_with, Document, ErrorKind, Model};
    use skpwright::{ReadOptions, WriteOptions};

    use super::support::*;

    #[test]
    fn every_entry_point_takes_the_limit() {
        small(|| {
            for file in ["2017/box.skp", "2026/box.skp"] {
                let d = corpus(file);
                let none = ReadOptions::new().work(0);
                let kind = |r: Result<(), skpwright::Error>| r.map_err(|e| e.kind());
                let limit = Err(ErrorKind::Limit);
                assert_eq!(kind(Model::parse_with(&d, &none).map(drop)), limit);
                assert_eq!(kind(Document::parse_with(&d, &none).map(drop)), limit);
                assert_eq!(kind(verify_with(&d, &none)), limit);
                assert_eq!(kind(repack_with(&d, &none).map(drop)), limit);
                let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../corpus")
                    .join(file);
                assert_eq!(kind(Model::read_with(&path, &none).map(drop)), limit);
                assert_eq!(kind(Document::read_with(&path, &none).map(drop)), limit);
                let short = ReadOptions::new().memory(d.len() as u64 - 1);
                assert_eq!(kind(Model::read_with(&path, &short).map(drop)), limit);
            }
            // A stream file's header is read without a charge.
            inspect_with(&corpus("2017/box.skp"), &ReadOptions::new().work(0)).expect("a header");
            let e = inspect_with(&corpus("2026/box.skp"), &ReadOptions::new().work(0))
                .expect_err("an archive is opened");
            assert_eq!(e.kind(), ErrorKind::Limit);
        });
    }

    #[test]
    fn a_model_and_a_document_keep_their_limits() {
        small(|| {
            let d = corpus("2026/box.skp");
            let mine = ReadOptions::new().work(1 << 30).memory(1 << 31);
            let mut m = Model::parse_with(&d, &mine).expect("reads");
            assert_eq!(m.limits(), &mine);
            assert_eq!(m.clone().limits(), &mine);
            assert_eq!(Model::new().limits(), &ReadOptions::new());
            let doc = Document::parse_with(&d, &mine).expect("reads");
            assert_eq!(doc.limits(), &mine);
            assert_eq!(doc.model().expect("a model").limits(), &mine);
            let built = Document::from_model(&m, &WriteOptions::new()).expect("writes");
            assert_eq!(built.limits(), &mine);

            let none = ReadOptions::new().work(0);
            m.set_limits(&none);
            let e = m.to_bytes(&WriteOptions::new()).expect_err("no work");
            assert_eq!(e.kind(), ErrorKind::Limit);
            m.to_bytes(&WriteOptions::new().unchecked())
                .expect("the writer charges nothing");
            let mut doc = doc;
            doc.set_limits(&none);
            assert_eq!(
                doc.model().map(drop).map_err(|e| e.kind()),
                Err(ErrorKind::Limit)
            );
            doc.to_bytes().expect("no charge");
        });
    }
}

// Removed by W6a: `mesh_json` returns a `Result`.
#[cfg(any())]
mod expansion {
    use skpwright::{ErrorKind, FindingKind, Model, Release};

    use super::gen;
    use super::support::*;

    #[test]
    fn a_definition_that_places_itself_has_a_mesh() {
        small(|| {
            for release in [Release::R2017, Release::R2027] {
                let m = Model::parse_with(&gen::self_placing(release), &fuzz()).expect("reads");
                m.mesh_json().expect("a mesh");
                assert!(m
                    .validate()
                    .iter()
                    .any(|f| f.kind == FindingKind::SelfPlacement));
                assert!(m.walk(1000).count() <= 1000);
            }
        });
    }

    #[test]
    fn a_fan_out_passes_the_limit_within_two_seconds() {
        small(|| {
            for release in [Release::R2017, Release::R2027] {
                let m = Model::parse_with(&gen::fan_out(release), &fuzz()).expect("reads");
                let start = std::time::Instant::now();
                let e = m.mesh_json().expect_err("ten to the eleventh placements");
                assert_eq!(e.kind(), ErrorKind::Limit);
                assert!(start.elapsed().as_secs() < 2, "{:?}", start.elapsed());
            }
        });
    }

    #[test]
    fn deep_groups_have_a_mesh() {
        small(|| {
            for release in [Release::R2017, Release::R2027] {
                for n in [64, 65] {
                    let m =
                        Model::parse_with(&gen::deep_groups(n, release), &fuzz()).expect("reads");
                    m.mesh_json().expect("a mesh");
                }
            }
        });
    }
}

// Removed by W6b: `FindingKind::Unchecked` and the gate that refuses it.
#[cfg(any())]
mod unchecked {
    use skpwright::{ErrorKind, FindingKind, Model, WriteOptions};

    use super::gen;
    use super::support::*;

    #[test]
    fn a_big_face_is_left_unchecked_and_not_written() {
        let d = gen::big_face();
        small(|| {
            match Model::parse_with(&d, &fuzz()) {
                Ok(_) => {}
                Err(e) => assert_eq!(e.kind(), ErrorKind::Limit, "{e}"),
            }
            let mut m = Model::parse_with(&d, &unlimited()).expect("reads");
            m.set_limits(&fuzz());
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
}

// The generated inputs: removed with the first module above that uses them.
#[cfg(any())]
#[path = "hostile/generate.rs"]
mod gen;

// Removed with the first of the gates above.
#[cfg(any())]
mod support {
    use std::path::{Path, PathBuf};

    use skpwright::{detect_container, Container, ErrorKind, Model, ReadOptions};

    pub fn small(f: impl FnOnce() + Send) {
        std::thread::scope(|scope| {
            let thread = std::thread::Builder::new()
                .stack_size(512 << 10)
                .spawn_scoped(scope, f)
                .expect("spawning the test's thread");
            if let Err(panic) = thread.join() {
                std::panic::resume_unwind(panic);
            }
        });
    }

    /// The limits of the fuzz targets.
    pub fn fuzz() -> ReadOptions {
        ReadOptions::new().work(1 << 24).memory(256 << 20)
    }

    pub fn unlimited() -> ReadOptions {
        ReadOptions::new().work(u64::MAX).memory(u64::MAX)
    }

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    pub fn corpus(file: &str) -> Vec<u8> {
        std::fs::read(root().join("corpus").join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
    }

    fn gather(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("a directory") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                gather(&path, out);
            } else if path.extension().is_some_and(|x| x == "skp") {
                out.push(path);
            }
        }
    }

    /// Every corpus file of `container` that reads under the defaults.
    fn each(container: Container, mut f: impl FnMut(&str, &[u8])) {
        let mut paths = Vec::new();
        gather(&root().join("corpus"), &mut paths);
        paths.sort();
        let mut seen = 0;
        for path in paths {
            let d = std::fs::read(&path).expect("reading");
            if detect_container(&d) == container && Model::parse(&d).is_ok() {
                seen += 1;
                f(&path.display().to_string(), &d);
            }
        }
        assert!(seen > 50, "{seen} files");
    }

    pub fn every_file_stops_at_a_limit_of_one(container: Container) {
        each(container, |name, d| {
            for o in [unlimited().work(1), unlimited().memory(1)] {
                let e = Model::parse_with(d, &o)
                    .map(drop)
                    .expect_err(&format!("{name}: read at {o:?}"));
                assert_eq!(e.kind(), ErrorKind::Limit, "{name}: {e}");
            }
        });
    }

    pub fn every_file_reads_with_no_limit(container: Container) {
        each(container, |name, d| {
            Model::parse_with(d, &unlimited()).unwrap_or_else(|e| panic!("{name}: {e}"));
        });
    }

    pub fn costs_are_the_same_twice(container: Container) {
        each(container, |name, d| {
            let of = || skpwright::unstable::costs(d).unwrap_or_else(|e| panic!("{name}: {e}"));
            let (a, b) = (of(), of());
            assert_eq!(a.read, b.read, "{name}");
        });
    }
}

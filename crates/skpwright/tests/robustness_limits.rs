//! The budgets of a read and of the work after it, written ahead of the API
//! they need. Each module is compiled out until the package that adds its
//! API removes its `#[cfg(any())]`. Every case runs on a thread of 512 KiB.
//!
//! The stack work needs no new API: its cases are in `robustness.rs` and
//! `deep_nesting.rs`, marked ignored while they fail.

#![cfg(feature = "unstable")]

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

mod archive_limits {
    use skpwright::Container;

    use super::support::*;

    #[test]
    fn work_and_memory_of_one_stop_every_archive_file() {
        small(|| every_file_stops_at_a_limit_of_one(Container::Archive));
    }

    #[test]
    fn every_archive_file_reads_with_no_limit() {
        small(|| every_file_reads_with_no_limit(Container::Archive));
    }
}

mod archive_costs {
    use skpwright::Container;

    use super::gen;
    use super::support::*;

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
}

mod archive_shared {
    use skpwright::{ErrorKind, Model, ReadOptions};

    use super::gen;
    use super::support::*;

    /// The work limit of [`fuzz`] runs out first, so it is left open here.
    fn memory_only() -> ReadOptions {
        ReadOptions::new().work(u64::MAX).memory(256 << 20)
    }

    /// The model reader needs one entry, whose content is no model.
    #[test]
    fn a_model_of_a_stream_shared_by_many_entries_is_refused() {
        small(|| {
            let d = gen::shared_stream();
            let e = Model::parse_with(&d, &memory_only())
                .map(drop)
                .expect_err("no model");
            match e.kind() {
                ErrorKind::Damaged => {}
                kind => {
                    assert_eq!(kind, ErrorKind::Limit);
                    assert!(e.to_string().contains("memory limit"), "{e}");
                }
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
            let e = skpwright::Document::parse_with(&d, &fuzz())
                .map(drop)
                .expect_err("over the work limit");
            assert_eq!(e.kind(), ErrorKind::Limit);
            assert!(e.to_string().contains("work limit"), "{e}");
        });
    }

    /// Any number of instances can name one definition, and each holds its
    /// name.
    #[test]
    fn a_name_copied_to_every_instance_is_charged_for_each() {
        small(|| {
            let d = gen::named_often(2000, 10_000);
            let e = Model::parse_with(&d, &unlimited().memory(15 << 20))
                .map(drop)
                .expect_err("20 MB of names");
            assert_eq!(e.kind(), ErrorKind::Limit);
            let once = gen::named_often(2000, 10);
            Model::parse_with(&once, &unlimited().memory(15 << 20)).expect("reads");
        });
    }
}

mod surface {
    use skpwright::ReadOptions;
    use skpwright::WriteOptions;
    use skpwright::{inspect_with, repack_with, verify_with, Document, ErrorKind, Model};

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

/// The limits on the entry points and on the calls that follow a read, one
/// case for each row of what a call does when its budget is spent.
mod matrix {
    use skpwright::{
        inspect, inspect_with, repack, repack_with, verify, verify_with, Container, Document,
        Error, ErrorKind, Model, ReadOptions, WriteOptions,
    };

    use super::gen;
    use super::support::*;

    fn path(file: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus")
            .join(file)
    }

    /// The least limit, as `with` sets it, under which `read` succeeds,
    /// every limit below it that is tried being refused as a limit.
    fn least<T>(
        with: impl Fn(u64) -> ReadOptions,
        read: impl Fn(&ReadOptions) -> Result<T, Error>,
    ) -> u64 {
        let ok = |n| match read(&with(n)) {
            Ok(_) => true,
            Err(e) => {
                assert_eq!(e.kind(), ErrorKind::Limit, "at {n}: {e}");
                false
            }
        };
        let (mut fails, mut reads) = (0_u64, 1_u64);
        assert!(!ok(fails));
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
        for k in 0..32 {
            let n = reads / 32 * k;
            assert!(n == reads || !ok(n), "read at {n} of {reads}");
        }
        assert!(!ok(reads - 1));
        reads
    }

    fn work(n: u64) -> ReadOptions {
        unlimited().work(n)
    }

    fn memory(n: u64) -> ReadOptions {
        unlimited().memory(n)
    }

    #[test]
    fn a_read_under_its_cost_is_a_limit_and_at_it_is_as_without_one() {
        small(|| {
            for file in ["2017/box.skp", "8/box.skp", "2026/box.skp"] {
                let d = corpus(file);
                for with in [work, memory] {
                    let n = least(with, |o| Document::parse_with(&d, o));
                    let doc = Document::parse_with(&d, &with(n)).expect(file);
                    assert_eq!(doc.to_bytes().expect(file), d, "{file}");

                    let n = least(with, |o| verify_with(&d, o));
                    verify_with(&d, &with(n)).expect(file);
                    verify(&d).expect(file);

                    let n = least(with, |o| repack_with(&d, o));
                    assert_eq!(
                        repack_with(&d, &with(n)).expect(file),
                        repack(&d).expect(file)
                    );
                }
            }
            let d = corpus("2026/box.skp");
            for with in [work, memory] {
                let n = least(with, |o| inspect_with(&d, o));
                assert_eq!(
                    inspect_with(&d, &with(n)).expect("at its cost"),
                    inspect(&d).expect("the defaults")
                );
            }
        });
    }

    #[test]
    fn a_stream_header_and_the_container_cost_nothing() {
        small(|| {
            let d = corpus("2017/box.skp");
            let none = unlimited().work(0).memory(0);
            assert_eq!(
                inspect_with(&d, &none).expect("a header"),
                inspect(&d).expect("a header")
            );
        });
    }

    #[test]
    fn what_is_no_model_is_that_under_any_limit() {
        small(|| {
            let none = unlimited().work(0).memory(0);
            let d = b"not a model";
            let file = path("README.md");
            for r in [
                Model::parse_with(d, &none).map(drop),
                Document::parse_with(d, &none).map(drop),
                verify_with(d, &none),
                repack_with(d, &none).map(drop),
                inspect_with(d, &none).map(drop),
                Model::read_with(&file, &none).map(drop),
                Document::read_with(&file, &none).map(drop),
            ] {
                assert_eq!(r.expect_err("no model").kind(), ErrorKind::NotSketchUp);
            }
            let e = Model::read_with(path("absent.skp"), &none)
                .map(drop)
                .expect_err("no file");
            assert_eq!(e.kind(), ErrorKind::Io);
        });
    }

    #[test]
    fn a_file_read_takes_its_length_from_the_memory_limit() {
        small(|| {
            for file in ["2017/box.skp", "2026/box.skp"] {
                let d = corpus(file);
                let parsed = least(memory, |o| Model::parse_with(&d, o));
                let read = least(memory, |o| Model::read_with(path(file), o));
                assert_eq!(read, parsed + d.len() as u64, "{file}");
                let parsed = least(memory, |o| Document::parse_with(&d, o));
                let read = least(memory, |o| Document::read_with(path(file), o));
                assert_eq!(read, parsed + d.len() as u64, "{file}");
            }
        });
    }

    #[test]
    fn a_model_read_in_part_is_a_limit_under_its_cost() {
        small(|| {
            let d = gen::deep_folders(65);
            let whole = Model::parse_with(&d, &unlimited()).expect("reads");
            assert!(whole.read_in_part());
            let n = least(work, |o| Model::parse_with(&d, o));
            let at = Model::parse_with(&d, &work(n)).expect("at its cost");
            assert!(at.read_in_part());
        });
    }

    #[test]
    fn limits_are_kept_and_the_next_call_uses_them() {
        small(|| {
            let d = corpus("2026/box.skp");
            let mine = ReadOptions::new().work(1 << 30).memory(1 << 31);
            let mut m = Model::parse_with(&d, &mine).expect("reads");
            assert_eq!(m.limits(), &mine);
            assert_eq!(m.clone().limits(), &mine);
            assert_eq!(Model::new().limits(), &ReadOptions::new());
            assert_eq!(
                Model::parse(&d).expect("reads").limits(),
                &ReadOptions::new()
            );
            let file = path("2026/box.skp");
            assert_eq!(
                Model::read_with(&file, &mine).expect("reads").limits(),
                &mine
            );
            assert_eq!(
                Document::read_with(&file, &mine).expect("reads").limits(),
                &mine
            );
            let mut doc = Document::parse_with(&d, &mine).expect("reads");
            assert_eq!(doc.limits(), &mine);
            assert_eq!(doc.clone().limits(), &mine);
            assert_eq!(doc.model().expect("a model").limits(), &mine);
            let built = Document::from_model(&m, &WriteOptions::new()).expect("writes");
            assert_eq!(built.limits(), &mine);

            let none = ReadOptions::new().work(0);
            m.set_limits(&none);
            assert_eq!(m.limits(), &none);
            doc.set_limits(&none);
            let e = doc.model().map(drop).expect_err("no work");
            assert_eq!(e.kind(), ErrorKind::Limit);
            doc.set_limits(&mine);
            doc.model().expect("a model");
        });
    }

    #[test]
    fn a_mesh_under_its_cost_is_a_limit_and_at_it_is_as_without_one() {
        small(|| {
            for file in ["2017/house.skp", "2026/house.skp"] {
                let d = corpus(file);
                let mut m = Model::parse(&d).expect("reads");
                let whole = m.mesh_json().expect("a mesh");
                let mut under = |o: &ReadOptions| {
                    m.set_limits(o);
                    m.mesh_json()
                };
                let mut least_of = |with: fn(u64) -> ReadOptions| {
                    let under = std::cell::RefCell::new(&mut under);
                    let n = least(with, |o| (under.borrow_mut())(o));
                    let at = (under.borrow_mut())(&with(n)).expect("at its cost");
                    assert!(at == whole, "{file}");
                    n
                };
                let costs = (least_of(work), least_of(memory));
                let said = skpwright::unstable::costs(&d).expect("reads").mesh;
                assert_eq!(costs, said, "{file}");
                assert!(costs.0 > whole.len() as u64);
            }
        });
    }

    #[test]
    fn a_changed_model_reads_its_copy_back_within_its_limits() {
        small(|| {
            let mut m = Model::parse(&corpus("2017/box.skp")).expect("reads");
            m.add_layer("another").expect("an edit");
            m.mesh_json().expect("a mesh");
            for none in [work(0), memory(0)] {
                m.set_limits(&none);
                let e = m.mesh_json().expect_err("no budget");
                assert_eq!(e.kind(), ErrorKind::Limit);
                assert_eq!(m.to_json(), m.as_raw().to_json());
            }
            m.set_limits(&unlimited());
            assert_ne!(m.to_json(), m.as_raw().to_json());
        });
    }

    #[test]
    fn a_document_reads_its_model_under_its_cost_as_a_limit() {
        small(|| {
            for file in ["2017/box.skp", "2026/box.skp"] {
                let doc = Document::parse(&corpus(file)).expect("reads");
                let under = |o: &ReadOptions| {
                    let mut doc = doc.clone();
                    doc.set_limits(o);
                    doc.model()
                };
                for with in [work, memory] {
                    let n = least(with, under);
                    let at = under(&with(n)).expect("at its cost");
                    assert_eq!(
                        at.to_json(),
                        doc.model().expect("the defaults").to_json(),
                        "{file}"
                    );
                }
            }
        });
    }

    /// The persistent id of a vertex of the file.
    fn doc_vertex(d: &[u8]) -> u32 {
        let m = Model::parse(d).expect("reads");
        let runs = &m.as_raw().geometry;
        let vertex = runs
            .iter()
            .find_map(|r| r.mesh.vertex_pids.iter().copied().find(|&p| p != 0));
        vertex.expect("a vertex")
    }

    #[test]
    fn the_calls_that_charge_nothing_are_held_to_no_limit() {
        small(|| {
            let none = unlimited().work(0).memory(0);
            for (file, container) in [
                ("2017/box.skp", Container::Stream),
                ("2026/box.skp", Container::Archive),
            ] {
                let d = corpus(file);
                let mut doc = Document::parse(&d).expect("reads");
                doc.set_limits(&none);
                assert_eq!(doc.container(), container);
                doc.verify(&d).expect("verifies");
                doc.repack().expect("repacks");
                assert_eq!(doc.to_bytes().expect("writes"), d);
                let out = std::env::temp_dir().join(format!(
                    "skpwright-limits-{}-{container:?}.skp",
                    std::process::id()
                ));
                doc.write(&out).expect("writes");
                std::fs::remove_file(&out).expect("removes");
                let pid = doc_vertex(&d);
                doc.set_vertex(pid, [0.0; 3]).expect("an edit");

                let mut m = Model::parse(&d).expect("reads");
                m.set_limits(&none);
                assert!(m.walk(100).count() <= 100);
                let _ = m.placement_count(100);
                assert!(m.clone().definitions().count() == m.definitions().count());
                m.add_layer("another").expect("an edit");
            }
        });
    }
}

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
    fn a_definition_open_on_the_path_is_a_node_without_children() {
        use skpwright::unstable::raw::Node;
        use skpwright::{DefinitionKind, Entities, Transform, WriteOptions};

        fn names(nodes: &[Node]) -> Vec<(String, Vec<String>)> {
            let mut out = Vec::new();
            for n in nodes {
                let name = |n: &Node| n.definition.clone().unwrap_or_default();
                out.push((name(n), n.children.iter().map(name).collect()));
                out.extend(names(&n.children));
            }
            out
        }

        small(|| {
            let mut m = Model::new();
            let [a, b, c] = ["A", "B", "C"].map(|name| {
                m.add_definition(name, DefinitionKind::Component)
                    .expect("a definition")
            });
            // The model places A twice, A places B and B places C.
            for (within, placed) in [
                (Entities::Root, a),
                (Entities::Root, a),
                (Entities::Definition(a), b),
                (Entities::Definition(b), c),
            ] {
                m.add_instance(within, placed, Transform::IDENTITY)
                    .expect("a placement");
            }
            for release in [Release::R2017, Release::R2027] {
                let options = WriteOptions::new().release(release).unchecked();
                let written = m.to_bytes(&options).expect("writes");
                let read = Model::parse_with(&written.bytes, &fuzz()).expect("reads");
                // The API refuses a longer cycle: B is made to place A here.
                let mut raw = read.into_raw();
                let first = raw.scene().expect("a tree")[0].clone();
                let a = raw.geometry[first.run.expect("a run")].def_index;
                let b = first.children[0].run.expect("a run");
                raw.geometry[b].placed[0].defref = a.expect("a definition") as u32;
                let once = [("A", vec!["B"]), ("B", vec!["A"]), ("A", vec![])];
                let twice: Vec<_> = once
                    .iter()
                    .chain(&once)
                    .map(|(n, c)| (n.to_string(), c.iter().map(|c| c.to_string()).collect()))
                    .collect();
                assert_eq!(names(&raw.scene().expect("a tree")), twice);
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

mod read_back {
    use skpwright::{Model, ReadOptions};

    use super::support::*;

    #[test]
    fn a_read_back_past_the_limit_gives_the_json_of_the_model_as_it_stands() {
        small(|| {
            let mut m = Model::new();
            m.set_limits(&ReadOptions::new().work(0));
            assert_eq!(m.to_json(), m.as_raw().to_json());
        });
    }
}

mod unchecked {
    use skpwright::{ErrorKind, FindingKind, Model, WriteOptions};

    use super::gen;
    use super::support::*;

    #[test]
    fn a_spent_check_refuses_every_checked_write() {
        small(|| {
            let mut m = Model::parse(&corpus("2017/box.skp")).expect("reads");
            m.set_limits(&unlimited().work(0));
            let found = m.validate();
            assert_eq!(found.last().map(|f| f.kind), Some(FindingKind::Unchecked));
            let out = std::env::temp_dir().join("skpwright-unchecked.skp");
            for e in [
                m.write(&out, &WriteOptions::new()).map(drop),
                skpwright::Document::from_model(&m, &WriteOptions::new()).map(drop),
            ] {
                assert_eq!(e.expect_err("unchecked").kind(), ErrorKind::Limit);
            }
            skpwright::Document::from_model(&m, &WriteOptions::new().unchecked())
                .expect("written without the check");
        });
    }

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

    /// The crossing check sweeps a circle with about two edges open at a
    /// time, so it stays under the fuzz limits; a sweep that became
    /// quadratic on it would not. Measured when written: about 35 ms and
    /// 4.8 million work units.
    #[test]
    fn a_big_circle_is_checked_whole() {
        let d = gen::big_circle();
        small(|| {
            let mut m = Model::parse_with(&d, &unlimited()).expect("reads");
            m.set_limits(&fuzz());
            let found = m.validate();
            assert!(
                !found.iter().any(|f| f.kind == FindingKind::Unchecked),
                "{found:?}"
            );
        });
    }
}

// The generated inputs.
#[path = "hostile/generate.rs"]
mod gen;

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

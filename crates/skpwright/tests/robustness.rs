//! Deterministic mutation-fuzz smoke test: damaged files may be refused but
//! must never panic any public entry point that takes bytes.

// The bodies the fuzz targets share, declared here so that the ordinary
// checks compile and lint them.
#[cfg(feature = "unstable")]
// The interpreter fills one field at a time, and the pinned lints would
// ask for newer std calls than the library's own toolchain floor has.
#[allow(clippy::field_reassign_with_default, clippy::manual_is_multiple_of)]
mod hostile;

// The generated inputs and what is expected of each.
#[cfg(feature = "unstable")]
#[path = "hostile/expect.rs"]
mod expect;
#[cfg(feature = "unstable")]
#[path = "hostile/generate.rs"]
mod generate;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Each find kept under `tests/data/hostile/`, named `<target>-<hex>.bin`,
/// runs through the body of its target. The `gen-*` files there are generated
/// inputs, not finds.
#[cfg(feature = "unstable")]
#[test]
fn finds_replay() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/hostile");
    for entry in std::fs::read_dir(dir).expect("the directory") {
        let path = entry.expect("an entry").path();
        let name = path.file_name().expect("a name").to_string_lossy();
        if name.starts_with("gen-") || !name.ends_with(".bin") {
            continue;
        }
        let body: fn(&[u8]) = match name.split_once('-').map(|(target, _)| target) {
            Some("parse") => hostile::parse,
            Some("roundtrip") => hostile::roundtrip,
            Some("use") => hostile::use_model,
            Some("edit") => hostile::edit,
            _ => panic!("{name}: not named <target>-<hex>.bin"),
        };
        println!("replaying {name}");
        hostile::on_small_stack(&std::fs::read(&path).expect("the find"), body);
    }
}

/// Framing byte 2 reaches the readers of the hatch pattern and environment
/// XML: an entry replaced by other XML changes what is read.
#[cfg(feature = "unstable")]
#[test]
fn framing_reaches_hatch_and_environment_xml() {
    let read = |which: u8, content: &[u8]| {
        let mut input = vec![2, which];
        input.extend(content);
        let file = hostile::framed(&input).into_owned();
        let model = skpwright::Model::parse(&file).expect("the template reads");
        (model.to_json(), format!("{:?}", model.diagnostics()))
    };
    // The XML entries: the hatch pattern's and the environment's.
    for which in [hostile::EXTRA + 1, hostile::EXTRA + 4] {
        let empty = read(which, b"");
        let other = read(which, b"<unrelated/>");
        let doc = skpwright::unstable::ArchiveDocument::open(&hostile::framed(&[2, which]))
            .expect("opens");
        let name = doc
            .entry_names()
            .into_iter()
            .find(|n| n.ends_with(".xml") && doc.entry(n).is_some_and(|c| c.is_empty()))
            .expect("the entry chosen is an XML entry")
            .to_string();
        assert!(
            name.starts_with("hatchpatterns/") || name.starts_with("environments/"),
            "{name}"
        );
        let file: &[u8] = if name.starts_with("hatchpatterns/") {
            include_bytes!("../../../corpus/2027/i-hatch-texture.skp")
        } else {
            include_bytes!("../../../corpus/2027/g-env.skp")
        };
        let doc = skpwright::unstable::ArchiveDocument::open(file).expect("opens");
        let own = read(which, doc.entry(&name).expect("the entry"));
        assert!(own != empty && own != other, "{name} is not read");
    }
}

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

fn samples() -> Vec<(String, Vec<u8>)> {
    let root = corpus_dir();
    let mut names: Vec<String> = ["3", "4", "5", "6", "7", "8"]
        .iter()
        .chain(
            [
                "2013", "2014", "2015", "2016", "2017", "2018", "2019", "2020", "2026",
            ]
            .iter(),
        )
        .map(|d| format!("{d}/box.skp"))
        .collect();
    let mut small: Vec<(u64, String)> = std::fs::read_dir(root.join("2027"))
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|x| x == "skp"))
                .map(|e| {
                    let len = e.metadata().map(|m| m.len()).unwrap_or(u64::MAX);
                    (len, format!("2027/{}", e.file_name().to_string_lossy()))
                })
                .collect()
        })
        .unwrap_or_default();
    small.sort();
    names.extend(small.into_iter().take(3).map(|(_, n)| n));
    // The smallest save of each year from 2021 to 2025: third-party
    // files under their own names.
    for year in ["2021", "2022", "2023", "2024", "2025"] {
        let smallest = std::fs::read_dir(root.join(year))
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|x| x == "skp"))
            .min_by_key(|e| {
                let len = e.metadata().map(|m| m.len()).unwrap_or(u64::MAX);
                (len, e.file_name())
            });
        names.extend(smallest.map(|e| format!("{year}/{}", e.file_name().to_string_lossy())));
    }
    names
        .into_iter()
        .filter_map(|n| std::fs::read(root.join(&n)).ok().map(|d| (n, d)))
        .collect()
}

/// Every public bytes entry point; a panic is reported with its name.
fn exercise(d: &[u8], with_records: bool) -> Result<(), String> {
    fn run<T>(name: &str, f: impl FnOnce() -> T) -> Result<(), String> {
        catch_unwind(AssertUnwindSafe(|| {
            let _ = f();
        }))
        .map_err(|_| format!("panic in {name}"))
    }
    run("Model::parse", || {
        if let Ok(m) = skpwright::unstable::raw::RawModel::parse(d) {
            let _ = m.to_json();
            let _ = m.mesh_json();
        }
    })?;
    run("verify", || skpwright::verify(d))?;
    // Rendering the record dump takes ~0.1 s per stream file, so it runs
    // on a subset of the mutations.
    if with_records {
        run("records", || skpwright::unstable::records(d))?;
    }
    run("header_info", || skpwright::unstable::header_info(d))?;
    run("StreamDocument::open", || {
        if let Ok(doc) = skpwright::unstable::StreamDocument::open(d) {
            let _ = doc.verify();
            let _ = doc.model();
        }
    })?;
    run("Document::open", || {
        if let Ok(mut doc) = skpwright::unstable::ArchiveDocument::open(d) {
            let _ = doc.verify(d);
            let _ = doc.model();
            let _ = doc.tree();
        }
    })
}

fn mutate(rng: &mut Rng, src: &[u8]) -> (String, Vec<u8>) {
    let mut d = src.to_vec();
    match rng.below(3) {
        0 => {
            let i = rng.below(d.len());
            let bit = 1u8 << rng.below(8);
            d[i] ^= bit;
            (format!("flip byte {i} bit {bit:#x}"), d)
        }
        1 => {
            let n = rng.below(d.len());
            d.truncate(n);
            (format!("truncate at {n}"), d)
        }
        _ => {
            let i = rng.below(d.len().saturating_sub(4).max(1));
            let v = rng.next().to_le_bytes();
            let n = 4.min(d.len() - i);
            d[i..i + n].copy_from_slice(&v[..n]);
            (format!("overwrite 4 bytes at {i} with {:02x?}", &v[..4]), d)
        }
    }
}

#[test]
fn mutated_corpus_files_never_panic() {
    let mut failures = Vec::new();
    let samples = samples();
    assert_eq!(samples.len(), 23, "corpus samples missing");
    for (name, src) in &samples {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ src.len() as u64);
        exercise(src, true).unwrap_or_else(|e| failures.push(format!("{name} unmutated: {e}")));
        for k in 0..300 {
            let (what, d) = mutate(&mut rng, src);
            if let Err(e) = exercise(&d, k % 25 == 0) {
                failures.push(format!("{name}: {what}: {e}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} panics:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The input of the `json` body for a document as written: its text without
/// the carried section, a 0 byte, and the packed values of the section. As
/// `section_seed` of `tools/fuzz_seeds.py` makes it.
#[cfg(feature = "unstable")]
fn json_input(json: &str) -> Vec<u8> {
    let (text, rest) = json.rsplit_once(",\"carried\":\"").expect("a section");
    let (section, after) = rest.split_once('"').expect("its end");
    let mut bytes = Vec::new();
    for four in section.as_bytes().chunks(4) {
        let of = |&c: &u8| match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        let held = four.iter().filter(|&&c| c != b'=');
        let bits = held
            .clone()
            .map(of)
            .fold(0u32, |n, v| n << 6 | u32::from(v));
        let count = held.count();
        let bits = bits << (6 * (4 - count));
        bytes.extend(&bits.to_be_bytes()[1..count]);
    }
    // Before the values: the format, the checksum, the build and the roster.
    [text.as_bytes(), after.as_bytes(), &[0], &bytes[36..]].concat()
}

/// The `json` body reaches what reads the carried values: the values as
/// written are restored, and changed ones pass the seal and are read.
#[cfg(feature = "unstable")]
#[test]
fn mutated_carried_values_are_read_and_never_panic() {
    use skpwright::Model;
    let read = |input: &[u8]| {
        let text = hostile::document(input).expect("a text").into_owned();
        let loaded = Model::from_json_with(&text, &hostile::fuzz_limits());
        loaded.map(|l| (l.model.to_json(), l.notes))
    };
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let (mut restored, mut damaged) = (0, 0);
    for name in [
        "3/box.skp",
        "2016/annotation-order.skp",
        "2017/feature-pack.skp",
        "2017/box-two-materials.skp",
        "2027/n-attr-materials.skp",
        "2027/attr-nested.skp",
    ] {
        let model = Model::parse(&std::fs::read(corpus_dir().join(name)).unwrap()).unwrap();
        let json = model.to_json();
        let input = json_input(&json);
        let (back, notes) = read(&input).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(notes, [], "{name}");
        assert!(back == json, "{name}: the section is not the one written");

        let split = input.iter().position(|&b| b == 0).unwrap() + 1;
        for k in 0..400 {
            let (what, packed) = mutate(&mut rng, &input[split..]);
            let input = [&input[..split], &packed].concat();
            // The whole body writes the model for every release.
            if k % 40 == 0 {
                let ran = catch_unwind(|| hostile::on_small_stack(&input, hostile::json));
                assert!(ran.is_ok(), "{name}: {what}");
            }
            let ran = catch_unwind(|| read(&input));
            match ran.unwrap_or_else(|_| panic!("{name}: {what}")) {
                Ok((_, notes)) if notes.is_empty() => restored += 1,
                Ok((_, notes)) => {
                    assert!(
                        notes[0].message().contains("is damaged"),
                        "{name}: {notes:?}"
                    );
                    damaged += 1;
                }
                Err(e) => assert_eq!(e.kind(), skpwright::ErrorKind::Limit, "{name}: {what}: {e}"),
            }
        }
    }
    assert!(restored > 100, "{restored} changed sections restored");
    assert!(damaged > 100, "{damaged} changed sections refused");
}

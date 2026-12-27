//! Writing (design D5): `WriteEnv`, `WriteOptions`, `Note`, `Written`,
//! `Model::to_bytes` and `Model::write`, against the golden record of
//! `crates/skpwright/tests/golden/write.json`, which holds, for 12 files
//! and each of the 21 releases, the SHA-256 and the notes of what the
//! writer produces for `WriteEnv::new(1700000000, 7)`. The record is taken
//! again when a change to the writer's output is intended, with every
//! changed cell explained.

use std::path::PathBuf;

use skpwright::{Container, Document, Model, Release, WriteEnv, WriteOptions};

const ENV: WriteEnv = WriteEnv::new(1_700_000_000, 7);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn golden() -> serde_json::Value {
    let path = root().join("crates/skpwright/tests/golden/write.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn options(release: Release) -> WriteOptions {
    WriteOptions::new().release(release).env(ENV)
}

fn release_of_name(name: &str) -> Release {
    Release::ALL
        .into_iter()
        .find(|r| r.name() == name)
        .unwrap_or_else(|| panic!("golden names no release {name:?}"))
}

#[test]
fn the_golden_record_was_made_with_this_env() {
    let g = golden();
    assert_eq!(g["unix_time"], 1_700_000_000u32);
    assert_eq!(g["seed"], 7u64);
    assert_eq!(g["inputs"].as_object().unwrap().len(), 12);
}

#[test]
fn the_golden_record_names_every_release_of_every_file() {
    let g = golden();
    for (path, per_release) in g["inputs"].as_object().unwrap() {
        let mut names: Vec<&str> = per_release
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let mut want: Vec<&str> = Release::ALL.iter().map(|r| r.name()).collect();
        names.sort_unstable();
        want.sort_unstable();
        assert_eq!(names, want, "{path}");
    }
}

/// Every file and release of the golden record: the same bytes (by
/// SHA-256), the same notes in the same order, or the same refusal.
#[test]
fn to_bytes_reproduces_the_golden_record() {
    let g = golden();
    let mut checked = 0;
    let mut failures = Vec::new();
    for (path, per_release) in g["inputs"].as_object().unwrap() {
        let model = Model::read(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        for (name, want) in per_release.as_object().unwrap() {
            let release = release_of_name(name);
            let got = model.to_bytes(&options(release));
            checked += 1;
            if let Some(text) = want.get("error").and_then(|e| e.as_str()) {
                match got {
                    Err(e) if e.to_string() == text => {}
                    other => failures.push(format!(
                        "{path} @ {name}: want error {text:?}, got {:?}",
                        other.map(|w| w.bytes.len())
                    )),
                }
                continue;
            }
            let written = match got {
                Ok(w) => w,
                Err(e) => {
                    failures.push(format!("{path} @ {name}: unexpected error {e}"));
                    continue;
                }
            };
            let sha = sha256_hex(&written.bytes);
            if sha != want["sha256"].as_str().unwrap() {
                failures.push(format!(
                    "{path} @ {name}: sha256 {sha}, want {}",
                    want["sha256"]
                ));
            }
            let notes: Vec<&str> = written.notes.iter().map(|n| n.message()).collect();
            let want_notes: Vec<&str> = want["notes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_str().unwrap())
                .collect();
            if notes != want_notes {
                failures.push(format!(
                    "{path} @ {name}: notes {notes:?}, want {want_notes:?}"
                ));
            }
        }
    }
    assert_eq!(checked, 12 * 21);
    assert!(
        failures.is_empty(),
        "{} of {checked} differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn model_write_stores_the_same_bytes_and_returns_the_notes() {
    let model = Model::read(root().join("corpus/2017/house.skp")).unwrap();
    let dir = scratch_dir("write-to-path");
    for release in [
        Release::R2013,
        Release::R2017,
        Release::R2021,
        Release::R2027,
    ] {
        let opts = options(release);
        let written = model.to_bytes(&opts).unwrap();
        let out = dir.join(format!("{}.skp", release.name()));
        let notes = model.write(&out, &opts).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), written.bytes, "{release}");
        assert_eq!(notes, written.notes, "{release}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn model_write_reports_an_unwritable_path_as_io() {
    let model = Model::read(root().join("corpus/2017/box.skp")).unwrap();
    let missing = scratch_dir("missing-parent").join("no-such-dir/out.skp");
    let err = model.write(&missing, &WriteOptions::new()).unwrap_err();
    assert_eq!(err.kind(), skpwright::ErrorKind::Io);
    assert!(err.io_kind().is_some());
}

#[test]
fn default_options_write_2027() {
    let model = Model::read(root().join("corpus/2017/house.skp")).unwrap();
    for opts in [WriteOptions::new(), WriteOptions::default()] {
        let written = model.to_bytes(&opts).unwrap();
        let info = skpwright::inspect(&written.bytes).unwrap();
        assert_eq!(info.container, Container::Archive);
        assert_eq!(info.release, Some(Release::R2027));
        assert_eq!(info.release, Some(Release::LATEST));
    }
}

#[test]
fn default_options_write_what_release_2027_writes() {
    let model = Model::read(root().join("corpus/2017/box.skp")).unwrap();
    let a = model.to_bytes(&WriteOptions::new().env(ENV)).unwrap();
    let b = model.to_bytes(&options(Release::R2027)).unwrap();
    assert_eq!(a.bytes, b.bytes);
}

#[test]
fn an_archive_file_converts_by_default_to_2027_too() {
    let model = Model::read(root().join("corpus/third-party/theater-2026.skp")).unwrap();
    let written = model.to_bytes(&WriteOptions::default()).unwrap();
    let info = skpwright::inspect(&written.bytes).unwrap();
    assert_eq!(info.release, Some(Release::R2027));
}

#[test]
fn a_set_env_makes_the_bytes_repeatable() {
    let model = Model::read(root().join("corpus/2017/house.skp")).unwrap();
    for release in [Release::R2017, Release::R2027] {
        let a = model.to_bytes(&options(release)).unwrap();
        let b = model.to_bytes(&options(release)).unwrap();
        assert_eq!(a.bytes, b.bytes, "{release}");
    }
}

#[test]
fn a_different_env_changes_the_bytes() {
    let model = Model::read(root().join("corpus/2017/box.skp")).unwrap();
    let a = model
        .to_bytes(
            &WriteOptions::new()
                .release(Release::R2017)
                .env(WriteEnv::new(1_700_000_000, 7)),
        )
        .unwrap();
    let b = model
        .to_bytes(
            &WriteOptions::new()
                .release(Release::R2017)
                .env(WriteEnv::new(1_700_000_001, 8)),
        )
        .unwrap();
    assert_ne!(a.bytes, b.bytes);
}

#[test]
fn options_without_an_env_take_the_clock_when_the_write_runs() {
    // An options value kept and reused must not stamp every file with one
    // time, so two writes with no env may differ only by time and seed,
    // and each must read back whole.
    let model = Model::read(root().join("corpus/2017/box.skp")).unwrap();
    let opts = WriteOptions::new().release(Release::R2017);
    for _ in 0..2 {
        let written = model.to_bytes(&opts).unwrap();
        Model::parse(&written.bytes).unwrap();
    }
}

#[test]
fn every_release_written_from_a_stream_model_reads_back() {
    let model = Model::read(root().join("corpus/2017/house.skp")).unwrap();
    for release in Release::ALL {
        let written = model.to_bytes(&options(release)).unwrap();
        let info = skpwright::inspect(&written.bytes).unwrap();
        assert_eq!(info.container, release.container(), "{release}");
        assert_eq!(info.release, Some(release), "{release}");
        let again = Model::parse(&written.bytes).unwrap();
        assert_eq!(again.release(), Some(release), "{release}");
    }
}

#[test]
fn model_to_bytes_is_document_from_model_to_bytes() {
    let model = Model::read(root().join("corpus/2017/house.skp")).unwrap();
    for release in [Release::R2016, Release::R2017, Release::R2027] {
        let opts = options(release);
        let written = model.to_bytes(&opts).unwrap();
        let doc = Document::from_model(&model, &opts).unwrap();
        assert_eq!(doc.to_bytes().unwrap(), written.bytes, "{release}");
        assert_eq!(doc.notes(), written.notes, "{release}");
    }
}

#[test]
fn a_note_is_a_message() {
    let model = Model::read(root().join("corpus/2017/house.skp")).unwrap();
    let written = model.to_bytes(&options(Release::R2016)).unwrap();
    let note = written
        .notes
        .first()
        .expect("a release without persistent ids notes it");
    assert_eq!(
        note.message(),
        "persistent ids are not stored by release 16; SketchUp assigns new ones"
    );
    assert_eq!(note.to_string(), note.message());
    assert_eq!(note.clone(), *note);
}

#[test]
fn write_env_is_a_value_made_in_a_const() {
    const A: WriteEnv = WriteEnv::new(5, 6);
    assert_eq!(A, WriteEnv::new(5, 6));
    assert_ne!(A, WriteEnv::new(5, 7));
    let copy = A;
    assert_eq!(copy, A);
    let _ = WriteEnv::system();
}

fn scratch_dir(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("skpwright-api-tests-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// SHA-256 (FIPS 180-4), small enough to keep the crate free of a dependency.

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, c) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[test]
fn the_sha256_helper_matches_known_digests() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let long = vec![b'a'; 1000];
    assert_eq!(
        sha256_hex(&long),
        "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
    );
}

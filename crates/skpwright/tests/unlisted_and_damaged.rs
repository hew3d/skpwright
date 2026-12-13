//! Files the grammar refuses or cannot finish (SKP_FORMAT §14): a file
//! of a release it does not hold is named by its release, a file of a
//! release it holds that is truncated, relabelled or damaged is
//! refused or read with a diagnostic, and a release it does not hold is
//! never written. None panics.

mod common;

use skpwright::{Diagnostic, Model, Release, StreamDocument};

/// The header strings of a release the grammar does not hold, and a
/// corpus file to put them on.
const UNLISTED: [&str; 4] = ["{9.0.1}", "{12.0.1}", "{21.3.116}", "{2021.0.0}"];
const HOLDERS: [&str; 3] = ["8/box.skp", "2017/box.skp", "2016/box.skp"];

const GRAMMAR_IS: &str =
    "the grammar is that of releases 3, 4, 5, 6, 7, 8, 13, 14, 15, 16, 17, 18, 19 and 20";

#[test]
fn a_file_of_an_unlisted_release_is_named_as_such() {
    for version in UNLISTED {
        for file in HOLDERS {
            let what = format!("{file} as {version}");
            let d = common::relabel(&common::corpus_bytes(file), version);
            // {21.3.116} has the major number of 2021, an archive
            // release: the refusal names the release, as for any other.
            let named = if version == "{21.3.116}" {
                format!("({version}) is read as a model")
            } else {
                format!("a file of version {version} is read as a model")
            };
            let said = |e: skpwright::Error| e.to_string();
            for (api, result) in [
                ("verify", skpwright::verify(&d).map_err(said)),
                ("records", skpwright::records(&d).map(drop).map_err(said)),
                ("repack", skpwright::repack(&d).map(drop).map_err(said)),
            ] {
                let e = result.expect_err(&format!("{what}: {api} accepted it"));
                assert!(e.contains(&named) && e.contains(GRAMMAR_IS), "{what}: {e}");
            }
            // Read as a model all the same: by the walk, with no release.
            let m = Model::parse(&d).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert_eq!(m.release(), None, "{what}");
            assert_eq!(m.version, version, "{what}");
        }
    }
}

#[test]
fn a_release_the_grammar_does_not_hold_is_not_written() {
    let m = Model::read(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2017/box.skp"),
    )
    .unwrap();
    let env = skpwright::WriteEnv {
        unix_time: 1,
        seed: 1,
    };
    let path = std::env::temp_dir().join(format!("skpwright-unlisted-{}.skp", std::process::id()));
    for n in [2, 9, 12, 28] {
        let r = Release::unlisted(n);
        assert!(!r.grammar());
        let said = [
            m.to_release(r).map(drop),
            m.to_release_with(r, env).map(drop),
            m.write_as(&path, r).map(drop),
            m.write_as_with(&path, r, env).map(drop),
            StreamDocument::from_model(&m, r).map(drop),
        ];
        for result in said {
            let e = result.expect_err("an unlisted release was written").0;
            assert!(
                e.contains(&format!("a file of release {n} is not written"))
                    && e.contains(GRAMMAR_IS),
                "{n}: {e}"
            );
        }
        assert!(!path.exists(), "{n}: a file was written");
    }
}

#[test]
fn a_release_write_with_an_environment_is_reproducible() {
    let m = Model::read(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2017/house.skp"),
    )
    .unwrap();
    let env = |seed| skpwright::WriteEnv {
        unix_time: 1_700_000_000,
        seed,
    };
    for r in Release::ALL {
        let (a, notes_a) = m.to_release_with(r, env(42)).unwrap();
        let (b, notes_b) = m.to_release_with(r, env(42)).unwrap();
        assert!(a == b && notes_a == notes_b, "release {}", r.number());
    }
    let (a, _) = m.to_release_with(Release::R2016, env(42)).unwrap();
    let (c, _) = m.to_release_with(Release::R2016, env(43)).unwrap();
    assert!(a != c);
}

/// A model that parsed is whole, or says why not.
fn assert_refused_or_diagnosed(d: &[u8], what: &str) {
    match Model::parse(d) {
        Err(_) => {}
        Ok(m) => assert!(
            !matches!(m.diagnostics.first(), Some(Diagnostic::WholeFile)),
            "{what}: read whole"
        ),
    }
}

#[test]
fn a_truncated_older_file_is_refused_or_diagnosed() {
    for file in [
        "6/box.skp",
        "2014/box.skp",
        "3/box.skp",
        "8/match-photo.skp",
    ] {
        let d = common::corpus_bytes(file);
        let mut cuts = vec![0, 1, 10, 0x30, 0x50, 0x60, 0x100, d.len() - 1, d.len() - 2];
        cuts.extend((1..24).map(|k| d.len() * k / 24));
        for cut in cuts {
            let what = format!("{file} cut at {cut}");
            let t = &d[..cut];
            assert!(skpwright::verify(t).is_err(), "{what}: verified");
            assert!(skpwright::records(t).is_err(), "{what}: listed");
            assert!(skpwright::repack(t).is_err(), "{what}: repacked");
            assert_refused_or_diagnosed(t, &what);
        }
    }
}

#[test]
fn a_relabelled_older_file_is_refused_or_diagnosed() {
    // A body under the label of a release that lays it out otherwise.
    for (file, version) in [
        ("2017/box.skp", "{16.3.116}"),
        ("2013/box.skp", "{14.0.1}"),
        ("2017/box.skp", "{3.0.1}"),
        ("3/box.skp", "{17.3.116}"),
        ("8/box.skp", "{2013.0.1}"),
        ("6/box.skp", "{5.0.1}"),
    ] {
        let what = format!("{file} as {version}");
        let d = common::relabel(&common::corpus_bytes(file), version);
        assert!(skpwright::verify(&d).is_err(), "{what}: verified");
        assert_refused_or_diagnosed(&d, &what);
    }
}

#[test]
fn a_damaged_older_file_never_panics() {
    for file in ["6/box.skp", "2014/box.skp", "4/layers.skp"] {
        let d = common::corpus_bytes(file);
        let step = d.len() / 150;
        for at in (0x40..d.len()).step_by(step) {
            for fill in [0x00u8, 0xff] {
                let mut t = d.clone();
                let end = (at + 4).min(t.len());
                t[at..end].fill(fill);
                // Whatever it makes of it, it answers.
                let _ = skpwright::verify(&t);
                if let Ok(m) = Model::parse(&t) {
                    for r in [Release::R3, Release::R2013, Release::R2016] {
                        let _ = m.to_release(r);
                    }
                }
            }
        }
    }
}

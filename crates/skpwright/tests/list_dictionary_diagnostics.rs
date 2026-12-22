//! §16.8: a dictionary on the hatch pattern list or the environment list
//! is held in an entity base (`0x05dc`) that leads the list
//! (`corpus/2027/n-attr-hatchpatterns.skp`, `n-attr-environments.skp`).
//! The record is read, so no diagnostic reports it.

mod common;
mod written;

use common::model;
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveTarget, Build};
use skpwright::{Owner, Release};
use written::*;

const FILES: [(&str, Owner); 2] = [
    ("2027/n-attr-hatchpatterns.skp", Owner::HatchPatterns),
    ("2027/n-attr-environments.skp", Owner::Environments),
];

#[test]
fn a_list_with_a_dictionary_reads_clean() {
    for (file, owner) in FILES {
        let m = model(file);
        assert!(m.dictionaries.iter().any(|a| a.owner == owner), "{file}");
        assert_eq!(m.diagnostics, vec![], "{file}");
    }
}

#[test]
fn its_rebuilds_read_clean() {
    for (file, owner) in FILES {
        let m = model(file);
        for (what, target) in [
            (
                "own row",
                ArchiveTarget::Build(Build::of_model(&m).expect("a row")),
            ),
            ("2027", ArchiveTarget::Release(Release::R2027)),
            ("by content", ArchiveTarget::ByContent),
        ] {
            let (bytes, _) = m.to_archive_with(target, env()).unwrap();
            let back = Model::parse(&bytes).unwrap();
            assert!(
                back.dictionaries.iter().any(|a| a.owner == owner),
                "{file} {what}"
            );
            assert_eq!(back.diagnostics, vec![], "{file} {what}");
        }
    }
}

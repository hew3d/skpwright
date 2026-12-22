//! The one `Document` (design D6) over both containers: parse and read,
//! verify, repack, the four setters, `from_model` and the notes.

use std::path::PathBuf;

use skpwright::{repack, Container, Document, ErrorKind, Model, Release, WriteEnv, WriteOptions};

/// The two containers, each with a file that holds one box.
const STREAM: &str = "2017/box.skp";
const ARCHIVE: &str = "2026/box.skp";
const BOTH: [&str; 2] = [STREAM, ARCHIVE];

fn corpus_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel)
}

fn corpus(rel: &str) -> Vec<u8> {
    std::fs::read(corpus_path(rel)).unwrap()
}

// parse and read

#[test]
fn parse_reports_the_container_of_each_file() {
    assert_eq!(
        Document::parse(&corpus(STREAM)).unwrap().container(),
        Container::Stream
    );
    assert_eq!(
        Document::parse(&corpus(ARCHIVE)).unwrap().container(),
        Container::Archive
    );
}

#[test]
fn parse_reports_version_release_and_revision() {
    let s = Document::parse(&corpus(STREAM)).unwrap();
    assert_eq!(s.version(), "{17.3.116}");
    assert_eq!(s.release(), Some(Release::R2017));
    assert_eq!(s.revision(), None);

    let a = Document::parse(&corpus(ARCHIVE)).unwrap();
    assert_eq!(a.version(), "{26.2.0}");
    assert_eq!(a.release(), Some(Release::R2026));
    assert_eq!(a.revision(), Some(17));

    let a27 = Document::parse(&corpus("2027/attr-nested.skp")).unwrap();
    assert_eq!(a27.release(), Some(Release::R2027));
    assert_eq!(a27.revision(), Some(18));
}

#[test]
fn a_stream_file_of_release_3_and_of_2020_name_their_release() {
    assert_eq!(
        Document::parse(&corpus("3/annotation-order.skp"))
            .unwrap()
            .release(),
        Some(Release::R3)
    );
    assert_eq!(
        Document::parse(&corpus("2020/annotation-order.skp"))
            .unwrap()
            .release(),
        Some(Release::R2020)
    );
}

#[test]
fn read_equals_parse() {
    for rel in BOTH {
        let by_path = Document::read(corpus_path(rel)).unwrap();
        let by_bytes = Document::parse(&corpus(rel)).unwrap();
        assert_eq!(by_path.container(), by_bytes.container(), "{rel}");
        assert_eq!(by_path.version(), by_bytes.version(), "{rel}");
        assert_eq!(
            by_path.to_bytes().unwrap(),
            by_bytes.to_bytes().unwrap(),
            "{rel}"
        );
    }
}

#[test]
fn parse_refuses_a_file_of_neither_container() {
    let err = Document::parse(&corpus("README.md")).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotSketchUp);
}

#[test]
fn read_reports_a_missing_path_as_io() {
    let err = Document::read(corpus_path("2017/no-such-file.skp")).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Io);
    assert_eq!(err.io_kind(), Some(std::io::ErrorKind::NotFound));
}

#[test]
fn parse_of_a_cut_archive_is_damaged() {
    let d = corpus("third-party/theater-2026.skp");
    assert_eq!(
        Document::parse(&d[..4096]).unwrap_err().kind(),
        ErrorKind::Damaged
    );
}

#[test]
fn model_of_the_document_is_the_model_of_the_bytes() {
    for rel in BOTH {
        let d = corpus(rel);
        let from_doc = Document::parse(&d).unwrap().model().unwrap();
        let direct = Model::parse(&d).unwrap();
        assert_eq!(from_doc.to_json(), direct.to_json(), "{rel}");
    }
}

// to_bytes and write

#[test]
fn an_unedited_document_writes_the_bytes_it_was_parsed_from() {
    for rel in BOTH {
        let d = corpus(rel);
        assert_eq!(Document::parse(&d).unwrap().to_bytes().unwrap(), d, "{rel}");
    }
}

#[test]
fn write_stores_what_to_bytes_returns() {
    let dir = std::env::temp_dir().join(format!("skpwright-api-doc-write-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for rel in BOTH {
        let doc = Document::parse(&corpus(rel)).unwrap();
        let out = dir.join(rel.replace('/', "-"));
        doc.write(&out).unwrap();
        assert_eq!(
            std::fs::read(&out).unwrap(),
            doc.to_bytes().unwrap(),
            "{rel}"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn write_to_an_unwritable_path_is_io() {
    for rel in BOTH {
        let doc = Document::parse(&corpus(rel)).unwrap();
        let path = std::env::temp_dir().join("skpwright-api-no-such-dir/nested/out.skp");
        let err = doc.write(path).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Io, "{rel}");
        assert!(err.io_kind().is_some(), "{rel}");
    }
}

// verify and repack

#[test]
fn a_parsed_document_verifies_against_its_bytes() {
    for rel in BOTH {
        let d = corpus(rel);
        Document::parse(&d).unwrap().verify(&d).unwrap();
    }
}

#[test]
fn a_stream_document_verified_against_other_bytes_is_damaged_with_the_offset() {
    let d = corpus(STREAM);
    let doc = Document::parse(&d).unwrap();
    let mut other = d.clone();
    let last = other.len() - 1;
    other[last] ^= 1;
    let err = doc.verify(&other).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Damaged);
    assert!(
        err.to_string()
            .starts_with("the document does not equal the given bytes: first difference at 0x"),
        "{err}"
    );
}

#[test]
fn an_archive_document_verified_against_other_bytes_is_damaged() {
    let d = corpus(ARCHIVE);
    let doc = Document::parse(&d).unwrap();
    let mut other = d.clone();
    let at = other.len() / 2;
    other[at] ^= 1;
    assert_eq!(doc.verify(&other).unwrap_err().kind(), ErrorKind::Damaged);
}

#[test]
fn repack_of_a_file_sketchup_saved_changes_no_byte() {
    for rel in BOTH {
        let d = corpus(rel);
        let mut doc = Document::parse(&d).unwrap();
        doc.repack().unwrap();
        doc.verify(&d).unwrap();
        assert_eq!(doc.to_bytes().unwrap(), d, "{rel}");
    }
}

#[test]
fn repack_gives_what_the_free_function_gives() {
    for rel in BOTH {
        let d = corpus(rel);
        let mut doc = Document::parse(&d).unwrap();
        doc.repack().unwrap();
        assert_eq!(doc.to_bytes().unwrap(), repack(&d).unwrap(), "{rel}");
    }
}

// the four setters, in each container

/// A document of `rel`, the bytes it came from and its model.
fn open(rel: &str) -> (Document, Vec<u8>, Model) {
    let d = corpus(rel);
    (
        Document::parse(&d).unwrap(),
        d.clone(),
        Model::parse(&d).unwrap(),
    )
}

#[test]
fn a_failed_setter_leaves_the_document_unchanged() {
    for rel in BOTH {
        let (mut doc, d, _) = open(rel);
        assert!(doc.set_vertex(4_000_000_000, [0.0; 3]).is_err());
        doc.verify(&d).unwrap();
        assert_eq!(doc.to_bytes().unwrap(), d, "{rel}");
    }
}

// error kinds of the setters

#[test]
fn an_unknown_id_is_no_such_entity_in_each_container() {
    for rel in BOTH {
        let (mut doc, _, _) = open(rel);
        let ghost = 4_000_000_000;
        assert_eq!(
            doc.set_vertex(ghost, [0.0; 3]).unwrap_err().kind(),
            ErrorKind::NoSuchEntity,
            "{rel}"
        );
        assert_eq!(
            doc.set_transform(ghost, [0.0; 13]).unwrap_err().kind(),
            ErrorKind::NoSuchEntity,
            "{rel}"
        );
        assert_eq!(
            doc.set_hidden(ghost, true).unwrap_err().kind(),
            ErrorKind::NoSuchEntity,
            "{rel}"
        );
    }
}

#[test]
fn an_unknown_material_is_no_such_entity_in_each_container() {
    for rel in ["2017/box-two-materials.skp", "2026/box-two-materials.skp"] {
        let (mut doc, _, _) = open(rel);
        let err = doc
            .set_material_color("no such material", [0; 3], 1.0)
            .unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NoSuchEntity, "{rel}");
    }
}

// from_model and notes

#[test]
fn from_model_makes_a_document_at_the_release_asked() {
    let model = Model::read(corpus_path("2017/house.skp")).unwrap();
    for release in Release::ALL {
        let opts = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(1_700_000_000, 7));
        let doc = Document::from_model(&model, &opts).unwrap();
        assert_eq!(doc.container(), release.container(), "{release}");
        assert_eq!(doc.release(), Some(release), "{release}");
        let expect_revision = release.container() == Container::Archive;
        assert_eq!(doc.revision().is_some(), expect_revision, "{release}");
        let bytes = doc.to_bytes().unwrap();
        Document::parse(&bytes).unwrap().verify(&bytes).unwrap();
    }
}

#[test]
fn from_model_with_default_options_is_a_2027_archive_document() {
    let model = Model::read(corpus_path("2017/box.skp")).unwrap();
    let doc = Document::from_model(&model, &WriteOptions::default()).unwrap();
    assert_eq!(doc.container(), Container::Archive);
    assert_eq!(doc.release(), Some(Release::R2027));
    assert_eq!(doc.revision(), Some(18));
}

#[test]
fn a_stream_release_without_persistent_ids_notes_it_first() {
    let model = Model::read(corpus_path("2017/house.skp")).unwrap();
    for release in [
        Release::R2013,
        Release::R2014,
        Release::R2015,
        Release::R2016,
    ] {
        let doc = Document::from_model(&model, &WriteOptions::new().release(release)).unwrap();
        let notes = doc.notes();
        let first = notes
            .first()
            .unwrap_or_else(|| panic!("{release}: no notes"));
        assert_eq!(
            first.message(),
            format!(
                "persistent ids are not stored by release {}; SketchUp assigns new ones",
                // the note prints the release number: 13 for 2013
                &release.name()[2..]
            ),
            "{release}"
        );
    }
}

#[test]
fn a_release_with_persistent_ids_makes_no_such_note() {
    let model = Model::read(corpus_path("2017/house.skp")).unwrap();
    for release in [
        Release::R2017,
        Release::R2020,
        Release::R2021,
        Release::R2027,
    ] {
        let doc = Document::from_model(&model, &WriteOptions::new().release(release)).unwrap();
        assert!(
            doc.notes()
                .iter()
                .all(|n| !n.message().contains("persistent ids are not stored")),
            "{release}"
        );
    }
}

#[test]
fn a_parsed_document_has_no_persistent_id_note() {
    for rel in BOTH {
        let doc = Document::parse(&corpus(rel)).unwrap();
        assert!(
            doc.notes()
                .iter()
                .all(|n| !n.message().contains("persistent ids are not stored")),
            "{rel}"
        );
    }
}

#[test]
fn the_notes_of_a_document_are_those_of_to_bytes() {
    let model = Model::read(corpus_path("2017/attr-nested.skp")).unwrap();
    for release in [Release::R2013, Release::R2017, Release::R2027] {
        let opts = WriteOptions::new()
            .release(release)
            .env(WriteEnv::new(1_700_000_000, 7));
        let written = model.to_bytes(&opts).unwrap();
        let doc = Document::from_model(&model, &opts).unwrap();
        assert_eq!(doc.notes(), written.notes, "{release}");
        assert_eq!(doc.to_bytes().unwrap(), written.bytes, "{release}");
    }
}

#[test]
fn notes_are_returned_owned_and_repeatable() {
    let model = Model::read(corpus_path("2017/house.skp")).unwrap();
    let doc = Document::from_model(&model, &WriteOptions::new().release(Release::R2015)).unwrap();
    assert_eq!(doc.notes(), doc.notes());
}

// notes and failed setters survive edits

#[test]
fn a_failed_setter_leaves_the_notes_and_bytes_of_a_stream_document() {
    let model = Model::read(corpus_path("2017/house.skp")).unwrap();
    let mut doc =
        Document::from_model(&model, &WriteOptions::new().release(Release::R2013)).unwrap();
    let (notes, bytes) = (doc.notes(), doc.to_bytes().unwrap());
    assert!(!notes.is_empty());
    assert_eq!(
        doc.set_vertex(4_000_000_000, [0.0; 3]).unwrap_err().kind(),
        ErrorKind::NoSuchEntity
    );
    assert_eq!(doc.notes(), notes);
    assert_eq!(doc.to_bytes().unwrap(), bytes);
    assert_eq!(doc.notes(), notes);
}

/// A file in the 8-bit string form that the grammar does not read is
/// refused as `UnsupportedRelease` by every entry point, `parse` included.
/// No corpus file is in that form, so the file is the signature and
/// filler: the grammar refuses it and the walk cannot take it either.
#[test]
fn parse_of_an_unreadable_8bit_file_is_unsupported_release() {
    let mut d = b"\x0eSketchUp Model".to_vec();
    d.extend(b"\x07{3.0.0}\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0");
    d.extend(b"\x03doc\0\0\0\0\xff\xff");
    d.extend((0..4096u32).map(|i| (i * 7 % 251) as u8));
    let model = Model::parse(&d).unwrap_err();
    assert_eq!(model.kind(), ErrorKind::UnsupportedRelease, "{model}");
    let doc = Document::parse(&d).unwrap_err();
    assert_eq!(doc.kind(), ErrorKind::UnsupportedRelease, "{doc}");
}

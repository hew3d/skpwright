//! Version/container context (Phase 0.1; see `docs/DEVELOPMENT.md`).
//!
//! `detect_container` is the seam where outer-container changes land: the
//! releases from 2021 abandoned the stream container's layout for a ZIP
//! archive (evidence: `corpus/2026/` — a ZIP local header follows the two
//! string records), so an arbitrary file is classified before either
//! reader runs.
//!
//! `Ctx` carries the file's own version string and its `CVersionMap`
//! class→schema table; it rides on every `CArchive` (see `carchive.rs`) so
//! body readers can consult the schema the FILE declares rather than
//! assuming 2017's (Phase 0.2 builds the registry lookup on top of this).

#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]

use std::collections::HashMap;

use crate::budget::Budget;
use crate::zip::Archive;
use crate::{header, inventory};

/// The outer container of a `.skp` file.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    /// The stream container, SketchUp releases 3 to 8 and 2013 to 2020
    /// (`{3.x}` to `{20.x}`): fixed UTF-16 string-record header, then an
    /// uncompressed MFC `CArchive` object stream opening with the
    /// `CVersionMap` new-class record (SKP_FORMAT §2–§14).
    Stream,
    /// The archive container (SketchUp 2021 to 2027, `{21.x}` to `{27.x}`):
    /// the same two leading string records, then a ZIP archive holding
    /// `model.dat` (a tagged record tree), material XML, and images
    /// (SKP_FORMAT §16).
    Archive,
    /// Anything else.
    Unknown,
}

/// Classify the outer container. Evidence-based, no version-number
/// assumptions: the stream container's discriminator is that the fixed
/// header's string-record chain parses AND the object stream opens with
/// an MFC new-class tag (`FF FF` — `CVersionMap` in every observed file
/// of releases 3 to 2020).
pub fn detect_container(d: &[u8]) -> Container {
    match header::object_stream_start(d) {
        Some(start) if d.get(start..).is_some_and(|r| r.starts_with(&[0xFF, 0xFF])) => {
            return Container::Stream
        }
        _ => {}
    }
    match zip_start(d) {
        Some(_) => Container::Archive,
        None => Container::Unknown,
    }
}

/// Where the archive container's ZIP archive starts: the first ZIP local
/// file header within a few bytes after the string records (13 in every
/// corpus/archive-container file).
pub(crate) fn zip_start(d: &[u8]) -> Option<usize> {
    let end = header::strings_end(d)?;
    d.get(end..d.len().min(end.saturating_add(64)))?
        .windows(4)
        .position(|w| w == b"PK\x03\x04")
        .map(|i| end.saturating_add(i))
}

/// Where the file to read starts in `d`: 0, except in a 2026-container
/// file that is two complete `.skp` files back to back, which is read from
/// the last one.
///
/// Candidate: in the one such file whose halves differ, the web app showed
/// the last. These files are not confirmed saves.
pub(crate) fn last_copy(d: &[u8]) -> usize {
    /// The first string record of a header, `SketchUp Model`.
    const HEADER: &[u8] = b"\xff\xfe\xff\x0eS\0k\0e\0t\0c\0h\0U\0p\0 \0M\0o\0d\0e\0l\0";
    /// An end-of-central-directory record without a comment.
    const EOCD_LEN: usize = 22;
    // Not charged: a header is read without a budget too, and the scans
    // below cost less than the length of the file, which a read has paid.
    let whole = |d: &[u8]| {
        let budget = Budget::unlimited();
        zip_start(d).is_some_and(|s| Archive::open(d, s, &budget).is_ok())
    };
    if whole(d) || detect_container(d) != Container::Archive {
        return 0;
    }
    (EOCD_LEN..d.len())
        .rev()
        .filter(|&h| {
            let end = h.checked_sub(EOCD_LEN).and_then(|at| d.get(at..));
            d.get(h..).is_some_and(|r| r.starts_with(HEADER))
                && end.is_some_and(|r| r.starts_with(b"PK\x05\x06"))
        })
        // Bounds the work on a file crafted to hold many such places.
        .take(4)
        .find(|&h| {
            d.split_at_checked(h)
                .is_some_and(|(first, last)| whole(first) && whole(last))
        })
        .unwrap_or(0)
}

/// Parse context threaded through the walk (Phase 0.1).
#[derive(Debug, Clone)]
pub struct Ctx {
    /// The file's version string with the braces stripped, e.g. `17.3.116`.
    pub file_version: String,
    pub container: Container,
    /// `CVersionMap` class → schema, as the FILE declares them.
    pub class_schemas: HashMap<String, u32>,
}

impl Ctx {
    /// Build the context for a file: container check, header version, and one
    /// `CVersionMap` read. `None` when the container is not [`Container::Stream`]
    /// or the version map is unreadable.
    pub fn of(d: &[u8]) -> Option<Ctx> {
        Self::of_within(d, &Budget::unlimited())
    }

    /// [`of`](Self::of), charged to `budget`; `None` too when that is spent.
    pub(crate) fn of_within(d: &[u8], budget: &Budget) -> Option<Ctx> {
        let container = detect_container(d);
        if container != Container::Stream {
            return None;
        }
        let hdr = header::parse_header(d)?;
        let classes = inventory(d, budget).ok()?;
        budget.reserve_of::<(String, u32)>(classes.len()).ok()?;
        let class_schemas: HashMap<String, u32> = classes.into_iter().collect();
        Some(Ctx {
            file_version: hdr.version.trim_matches(['{', '}']).to_string(),
            container,
            class_schemas,
        })
    }

    /// The schema number the file declares for `class`, if any.
    pub fn schema(&self, class: &str) -> Option<u32> {
        self.class_schemas.get(class).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corpus(name: &str) -> Vec<u8> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/2017")
            .join(name);
        std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }

    #[test]
    fn corpus_2017_files_are_the_stream_container() {
        for f in [
            "box.skp",
            "blank-template-box.skp",
            "../3/box.skp",
            "../8/box.skp",
            "../2013/box.skp",
            "../2016/box.skp",
        ] {
            assert_eq!(detect_container(&corpus(f)), Container::Stream, "{f}");
        }
    }

    #[test]
    fn post_2017_container_is_zip() {
        assert_eq!(
            detect_container(&corpus("../2026/box.skp")),
            Container::Archive
        );
    }

    #[test]
    fn garbage_is_unknown() {
        assert_eq!(detect_container(&[]), Container::Unknown);
        assert_eq!(detect_container(&[0u8; 64]), Container::Unknown);
    }

    #[test]
    fn ctx_of_box_reads_version_and_schemas() {
        let ctx = Ctx::of(&corpus("box.skp")).expect("ctx");
        assert_eq!(ctx.file_version, "17.3.116");
        assert_eq!(ctx.container, Container::Stream);
        assert!(ctx.schema("CFace").is_some(), "CFace in the version map");
        assert!(ctx.class_schemas.len() > 30);
    }

    #[test]
    fn ctx_of_post_2017_is_none() {
        assert!(Ctx::of(&corpus("../2026/box.skp")).is_none());
    }
}

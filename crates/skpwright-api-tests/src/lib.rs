//! The stable tier of `skpwright`, built with default features only.
//!
//! The doctests below prove the other half of the tier: items of the
//! `unstable` tier cannot be named without the feature. Each
//! `compile_fail` example names one moved item; the control example
//! names stable items only and compiles, so a failure of the others is
//! not a broken harness.
//!
//! Known limit: the gate examples fail because the feature is off. Under
//! `cargo test --workspace` Cargo unifies features and `unstable` is on
//! for this crate, so the `unstable::` examples then compile and fail
//! as doctests. CI runs this crate alone with `-p skpwright-api-tests`.
//!
//! Control: the stable names resolve.
//!
//! ```
//! use skpwright::{detect_container, Container, Model, Release};
//! let _ = (Release::R2017.container(), Container::Stream);
//! let _ = detect_container(b"");
//! let _ = Model::parse;
//! ```
//!
//! `Build` is not nameable without the feature.
//!
//! ```compile_fail,E0432
//! use skpwright::unstable::Build;
//! ```
//!
//! `ArchiveTarget` is not nameable without the feature.
//!
//! ```compile_fail,E0432
//! use skpwright::unstable::ArchiveTarget;
//! ```
//!
//! `Revision` is not nameable without the feature.
//!
//! ```compile_fail,E0432
//! use skpwright::unstable::Revision;
//! ```
//!
//! `Record` is not nameable without the feature.
//!
//! ```compile_fail,E0432
//! use skpwright::unstable::Record;
//! ```
//!
//! `Body` is not nameable without the feature.
//!
//! ```compile_fail,E0432
//! use skpwright::unstable::Body;
//! ```
//!
//! `ArchiveDocument` is not nameable without the feature.
//!
//! ```compile_fail,E0432
//! use skpwright::unstable::ArchiveDocument;
//! ```
//!
//! `StreamDocument` is not nameable without the feature.
//!
//! ```compile_fail,E0432
//! use skpwright::unstable::StreamDocument;
//! ```
//!
//! `header_info` is not nameable without the feature.
//!
//! ```compile_fail,E0433
//! let _ = skpwright::unstable::header_info(b"");
//! ```
//!
//! `inventory` is not nameable without the feature.
//!
//! ```compile_fail,E0433
//! let _ = skpwright::unstable::inventory(b"");
//! ```
//!
//! `records` is not nameable without the feature.
//!
//! ```compile_fail,E0433
//! let _ = skpwright::unstable::records(b"");
//! ```
//!
//! The mutation hooks are not nameable without the feature.
//!
//! ```compile_fail,E0433
//! let _ = skpwright::unstable::mutation::set_mutation;
//! ```
//!
//! The release number is crate-private.
//!
//! ```compile_fail,E0624
//! let _ = skpwright::Release::R2017.number();
//! ```
//!
//! `Model` has no `to_archive`; it belongs to the unstable `RawModel`.
//!
//! ```compile_fail,E0599
//! let _ = skpwright::Model::to_archive;
//! ```
//!
//! The inner documents are reached through the unstable tier only. The
//! four `as_*` accessors are compiled out of the stable tier, so the
//! paths do not resolve (E0599).
//!
//! ```compile_fail,E0599
//! let _ = skpwright::Document::as_stream;
//! ```
//!
//! ```compile_fail,E0599
//! let _ = skpwright::Document::as_stream_mut;
//! ```
//!
//! ```compile_fail,E0599
//! let _ = skpwright::Document::as_archive;
//! ```
//!
//! ```compile_fail,E0599
//! let _ = skpwright::Document::as_archive_mut;
//! ```
//!
//! The enums and structs marked `#[non_exhaustive]` cannot be matched
//! exhaustively or built by literal outside the crate. Control: with a
//! wildcard arm and `..`, the same code compiles.
//!
//! ```
//! use skpwright::{Container, Diagnostic, ErrorKind, FileInfo, Written};
//! fn kinds(k: ErrorKind, c: Container) -> u8 {
//!     let a = match k { ErrorKind::Damaged => 1, _ => 0 };
//!     let b = match c { Container::Stream => 1, _ => 0 };
//!     a + b
//! }
//! fn diag(d: &Diagnostic) -> bool { match d { _ => true } }
//! fn info(i: FileInfo) { let FileInfo { .. } = i; }
//! fn written(w: Written) { let Written { .. } = w; }
//! let _ = (kinds, diag, info, written);
//! ```
//!
//! ```compile_fail,E0004
//! fn f(k: skpwright::ErrorKind) -> u8 {
//!     match k { skpwright::ErrorKind::Damaged => 1 }
//! }
//! ```
//!
//! ```compile_fail,E0004
//! fn f(c: skpwright::Container) -> u8 {
//!     match c {
//!         skpwright::Container::Stream => 1,
//!         skpwright::Container::Archive => 2,
//!         skpwright::Container::Unknown => 3,
//!     }
//! }
//! ```
//!
//! ```compile_fail,E0004
//! fn f(d: &skpwright::Diagnostic) -> bool {
//!     match d { skpwright::Diagnostic::WholeFileRefused { .. } => true }
//! }
//! ```
//!
//! ```compile_fail,E0638
//! fn f(i: skpwright::FileInfo) {
//!     let skpwright::FileInfo { container } = i;
//!     let _ = container;
//! }
//! ```
//!
//! ```compile_fail,E0639
//! fn f() -> skpwright::Written {
//!     skpwright::Written { bytes: Vec::new(), notes: Vec::new() }
//! }
//! ```

/// The SDK guide. Its Rust blocks are compiled as doctests and not run.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/SDK.md")]
pub struct SdkGuide;

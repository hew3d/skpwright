//! The one stable [`Document`] over both containers (design D6) and
//! [`inspect`] with [`FileInfo`] (D4).

use std::path::Path;

use crate::archive_doc::ArchiveDocument;
use crate::stream_doc::StreamDocument;
use crate::write::{Built, Inner};
use crate::{detect_container, Container, Error, Model, Note, Release, WriteOptions};

/// A `.skp` file of either container held as it is, for byte-preserving
/// work: verify it, repack it, change a few values in place and write it
/// again. An unedited document writes the bytes it was parsed from.
///
/// A document of the stream container takes the same edits as one of the
/// archive container, but the four setters differ in what they accept
/// (see each). A document made by [`from_model`](Self::from_model) takes
/// the setters too.
#[derive(Debug, Clone)]
pub struct Document {
    built: Built,
    version: String,
}

impl Document {
    /// Open the bytes of a file of either container. Bytes of neither give
    /// the error [`inspect`] gives for them. A file of
    /// the stream container must read exactly, since the setters need
    /// every entity site, so this refuses some files that [`verify`](crate::verify)
    /// accepts.
    pub fn parse(bytes: &[u8]) -> Result<Document, Error> {
        match detect_container(bytes) {
            Container::Stream => {
                let inner = StreamDocument::open(bytes)?;
                let (version, _) = crate::header_info(bytes)
                    .ok_or_else(|| Error::damaged("malformed .skp header".into()))?;
                Ok(Document {
                    built: Built::opened(Inner::Stream(inner)),
                    version,
                })
            }
            Container::Archive => {
                let inner = ArchiveDocument::open(bytes)?;
                let version = inner.version().to_string();
                Ok(Document {
                    built: Built::opened(Inner::Archive(inner)),
                    version,
                })
            }
            _ => Err(no_container(bytes, "not a SketchUp .skp file")),
        }
    }

    /// [`parse`](Self::parse) the file at `path`.
    pub fn read(path: impl AsRef<Path>) -> Result<Document, Error> {
        let bytes = std::fs::read(path).map_err(|e| Error::io(&e))?;
        Document::parse(&bytes)
    }

    /// A document of the file [`Model::to_bytes`] writes for `options`,
    /// before its bytes are taken. [`notes`](Self::notes) lists what the
    /// release could not hold. The model is checked as `to_bytes` checks
    /// it.
    pub fn from_model(model: &Model, options: &WriteOptions) -> Result<Document, Error> {
        let found = crate::validate::gate(model, options)?;
        let mut built = crate::write::document_from_model(model.as_raw(), options)?;
        built.late_notes = found;
        let version = match &built.inner {
            Inner::Stream(d) => crate::header_info(&d.write())
                .map(|(v, _)| v)
                .ok_or_else(|| Error::internal("the written file has no readable header".into()))?,
            Inner::Archive(d) => d.version().to_string(),
        };
        Ok(Document { built, version })
    }

    /// The container of the file.
    pub fn container(&self) -> Container {
        match self.built.inner {
            Inner::Stream(_) => Container::Stream,
            Inner::Archive(_) => Container::Archive,
        }
    }

    /// The version string of the file's header, such as `{17.3.116}`.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The release the version string names, when it is a release of the
    /// file's container.
    pub fn release(&self) -> Option<Release> {
        Release::of_version(&self.version).filter(|r| r.container() == self.container())
    }

    /// The model revision of an archive-container file; `None` for the
    /// stream container, and for an archive file that holds none.
    pub fn revision(&self) -> Option<u16> {
        match &self.built.inner {
            Inner::Stream(_) => None,
            Inner::Archive(d) => d.revision().map(|r| r.number()),
        }
    }

    /// What the document could not hold or had to work around: for a
    /// document made by [`from_model`](Self::from_model) what the release
    /// leaves out, for one that was parsed what the parse worked around
    /// (empty on every file SketchUp saved). The list is made on each call.
    pub fn notes(&self) -> Vec<Note> {
        self.built.notes()
    }

    /// The document as a [`Model`], the same decode as [`Model::parse`].
    pub fn model(&self) -> Result<Model, Error> {
        match &self.built.inner {
            Inner::Stream(d) => d.model(),
            Inner::Archive(d) => d.model(),
        }
        .map(Model::from_raw)
    }

    /// Check the document against `original`, the bytes it was parsed
    /// from: the whole format is read and written back, and the result
    /// must be `original`. A document changed by a setter fails against
    /// the bytes it was opened from; a repacked one passes only if
    /// repacking changed no byte. An error names the first thing that does
    /// not fit.
    pub fn verify(&self, original: &[u8]) -> Result<(), Error> {
        match &self.built.inner {
            Inner::Stream(d) => {
                d.verify()?;
                let bytes = d.write();
                if bytes != original {
                    let at = bytes
                        .iter()
                        .zip(original)
                        .position(|(a, b)| a != b)
                        .unwrap_or(bytes.len().min(original.len()));
                    return Err(Error::damaged(format!(
                        "the document does not equal the given bytes: first difference at {at:#x}"
                    )));
                }
                Ok(())
            }
            Inner::Archive(d) => d.verify(original),
        }
    }

    /// Write the file anew from its records: what [`verify`](Self::verify)
    /// compares with the file becomes the document. For a file SketchUp
    /// saved no byte changes.
    pub fn repack(&mut self) -> Result<(), Error> {
        match &mut self.built.inner {
            Inner::Stream(d) => d.repack(),
            Inner::Archive(d) => {
                d.repack();
                Ok(())
            }
        }
    }

    /// The file's bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>, Error> {
        match &self.built.inner {
            Inner::Stream(d) => Ok(d.write()),
            Inner::Archive(d) => d.write(),
        }
    }

    /// Write the file's bytes to `path`.
    pub fn write(&self, path: impl AsRef<Path>) -> Result<(), Error> {
        match &self.built.inner {
            Inner::Stream(d) => d.write_to(path).map_err(|e| Error::io(&e)),
            Inner::Archive(d) => d.write_to(path),
        }
    }

    /// Move a vertex to `point_m` (meters). A stream document refuses an
    /// id that names more than one entity; an archive document edits the
    /// first match.
    pub fn set_vertex(&mut self, pid: u32, point_m: [f64; 3]) -> Result<(), Error> {
        match &mut self.built.inner {
            Inner::Stream(d) => d.set_vertex(pid, point_m),
            Inner::Archive(d) => d.set_vertex(pid, point_m),
        }
    }

    /// Replace an instance's 13-value transform (translation in inches, as
    /// `unstable::raw::Instance::transform` carries it).
    pub fn set_transform(&mut self, pid: u32, transform: [f64; 13]) -> Result<(), Error> {
        match &mut self.built.inner {
            Inner::Stream(d) => d.set_transform(pid, transform),
            Inner::Archive(d) => d.set_transform(pid, transform),
        }
    }

    /// Hide or show an element. A stream document accepts an edge, a face
    /// or an instance, refuses a vertex and writes the whole flags byte;
    /// an archive document accepts any drawing element and changes one bit.
    pub fn set_hidden(&mut self, pid: u32, hidden: bool) -> Result<(), Error> {
        match &mut self.built.inner {
            Inner::Stream(d) => d.set_hidden(pid, hidden),
            Inner::Archive(d) => d.set_hidden(pid, hidden),
        }
    }

    /// Set a solid material's color and opacity (0 to 1) by name.
    pub fn set_material_color(
        &mut self,
        name: &str,
        rgb: [u8; 3],
        opacity: f64,
    ) -> Result<(), Error> {
        match &mut self.built.inner {
            Inner::Stream(d) => d.set_material_color(name, rgb, opacity),
            Inner::Archive(d) => d.set_material_color(name, rgb, opacity),
        }
    }

    /// The inner stream document, for a document of the stream container.
    #[cfg(feature = "unstable")]
    pub fn as_stream(&self) -> Option<&StreamDocument> {
        match &self.built.inner {
            Inner::Stream(d) => Some(d),
            Inner::Archive(_) => None,
        }
    }

    /// [`as_stream`](Self::as_stream), mutable.
    #[cfg(feature = "unstable")]
    pub fn as_stream_mut(&mut self) -> Option<&mut StreamDocument> {
        match &mut self.built.inner {
            Inner::Stream(d) => Some(d),
            Inner::Archive(_) => None,
        }
    }

    /// The inner archive document, for a document of the archive container.
    #[cfg(feature = "unstable")]
    pub fn as_archive(&self) -> Option<&ArchiveDocument> {
        match &self.built.inner {
            Inner::Archive(d) => Some(d),
            Inner::Stream(_) => None,
        }
    }

    /// [`as_archive`](Self::as_archive), mutable.
    #[cfg(feature = "unstable")]
    pub fn as_archive_mut(&mut self) -> Option<&mut ArchiveDocument> {
        match &mut self.built.inner {
            Inner::Archive(d) => Some(d),
            Inner::Stream(_) => None,
        }
    }
}

/// What a file says about itself, without its model.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    /// The file's container; never [`Container::Unknown`].
    pub container: Container,
    /// The header's version string.
    pub version: String,
    /// The release the version string names; `None` when it names no
    /// listed release of this container.
    pub release: Option<Release>,
    /// The model revision; archive files only.
    pub revision: Option<u16>,
    /// The model GUID the header holds; stream files only.
    pub guid: Option<String>,
}

/// Identify a file of either container without building its model. A
/// stream file is read by its header alone. An archive file is opened as
/// a [`Document`] is, and the error of that open is returned when it
/// fails. Bytes of neither container that begin with a SketchUp header (see
/// [`header_version`]) are
/// [`ErrorKind::Damaged`](crate::ErrorKind::Damaged) when the header's
/// version names a release, and
/// [`ErrorKind::UnsupportedRelease`](crate::ErrorKind::UnsupportedRelease)
/// otherwise. Bytes with no header are
/// [`ErrorKind::NotSketchUp`](crate::ErrorKind::NotSketchUp).
pub fn inspect(bytes: &[u8]) -> Result<FileInfo, Error> {
    let of = |container: Container, version: String| {
        let release = Release::of_version(&version).filter(|r| r.container() == container);
        (version, release)
    };
    match detect_container(bytes) {
        Container::Stream => {
            let (version, guid) = crate::header_info(bytes)
                .ok_or_else(|| Error::damaged("malformed .skp header".into()))?;
            let (version, release) = of(Container::Stream, version);
            Ok(FileInfo {
                container: Container::Stream,
                version,
                release,
                revision: None,
                guid,
            })
        }
        Container::Archive => {
            let doc = ArchiveDocument::open(bytes)?;
            let revision = doc.revision().map(|r| r.number());
            let (version, release) = of(Container::Archive, doc.version().to_string());
            Ok(FileInfo {
                container: Container::Archive,
                version,
                release,
                revision,
                guid: None,
            })
        }
        _ => Err(no_container(bytes, "not a SketchUp .skp file")),
    }
}

/// The version text of a SketchUp header at the start of `bytes`,
/// whatever follows it. `None` when the bytes do not begin with one.
pub fn header_version(bytes: &[u8]) -> Option<String> {
    // A header opens with the string `SketchUp Model` and the version (§2),
    // in the copy that `header_info` reads.
    let d = &bytes[crate::ctx::last_copy(bytes)..];
    let (first, version) = crate::header::strings(d)?;
    (first == "SketchUp Model").then_some(version)
}

/// The error for bytes that are of neither container; `not_sketchup` is
/// the message when they have no SketchUp header either.
pub(crate) fn no_container(bytes: &[u8], not_sketchup: &str) -> Error {
    match header_version(bytes) {
        None => Error::not_sketchup(not_sketchup.into()),
        Some(v) if Release::of_version(&v).is_some() => Error::damaged(format!(
            "damaged SketchUp file of version {v}: the body is of neither container"
        )),
        Some(v) => Error::unsupported_release(format!(
            "unsupported SketchUp version {v}: the body is of neither container"
        )),
    }
}

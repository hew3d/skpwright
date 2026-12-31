//! The native module `skpwright._native` of the Python package. A thin
//! binding layer: no decoding or encoding logic lives here. The package's
//! type stubs are `python/skpwright/__init__.pyi`.
//!
//! File I/O, parsing, serializing and converting run with the interpreter
//! detached (the GIL released). Calls that read a `Model` may overlap, on
//! one thread or several; a call that changes one while another call on it
//! runs raises `RuntimeError`.
//!
//! What is here is what came before the table of the API: the module, `open`,
//! `inspect`, `convert`, `FileInfo` and the members of `Model` that have their
//! own forms. The other calls are generated into `generated/`, over what
//! `support` holds.

mod generated {
    #[allow(clippy::too_many_arguments, clippy::redundant_closure_call)]
    // The emitter writes each call the same way, whatever its value needs.
    #[allow(
        clippy::manual_map,
        clippy::needless_borrow,
        clippy::needless_question_mark,
        clippy::redundant_closure,
        clippy::useless_asref,
        clippy::useless_conversion
    )]
    pub(crate) mod calls;
    #[allow(dead_code)]
    pub(crate) mod values;
}
mod support;

use std::io::{self, Write as _};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use pyo3::exceptions::{PyException, PyFileExistsError, PyOSError, PyValueError};
use pyo3::prelude::*;
use pyo3::pybacked::PyBackedBytes;
use pyo3::types::{PyBytes, PyTuple};
use pyo3::IntoPyObjectExt;
use skpwright::{Container, ErrorKind, ReadOptions, Release};

use generated::values::{At, Failure as Refusal, FromJson};
use support::{from_py, library_error, raise, Fail, PLAIN};

pyo3::create_exception!(
    skpwright,
    Error,
    PyException,
    "A library failure, or bytes that are not a SketchUp file."
);

const NOT_SKETCHUP: &str = "not a SketchUp file";

/// A failure inside a detached section, turned into a Python exception
/// once the interpreter is attached again.
enum Failure {
    Library(Refusal),
    Io(io::Error, PathBuf),
}

impl From<skpwright::Error> for Failure {
    fn from(e: skpwright::Error) -> Failure {
        Failure::Library(e.into())
    }
}

fn not_sketchup() -> Failure {
    Failure::Library(Refusal::new(ErrorKind::NotSketchUp, NOT_SKETCHUP))
}

/// The `OSError` subclass for `e`, naming the path. On Unix it carries
/// `errno`, `strerror` and `filename` as Python's own file errors do.
fn os_error(e: io::Error, path: PathBuf) -> PyErr {
    match e.raw_os_error() {
        Some(code) if cfg!(unix) => {
            let text = e.to_string();
            let suffix = format!(" (os error {code})");
            let text = text.strip_suffix(&suffix).unwrap_or(&text).to_string();
            PyOSError::new_err((code, text, path.into_os_string()))
        }
        _ => io::Error::new(e.kind(), format!("{}: {e}", path.display())).into(),
    }
}

fn exists_error(path: &Path) -> PyErr {
    // 17 is EEXIST on every supported platform.
    PyFileExistsError::new_err((17, "File exists", path.as_os_str().to_os_string()))
}

/// Run `f` with the interpreter detached. A panic in the library becomes
/// `skpwright.Error`, which `except Exception` catches.
fn detached<T, F>(py: Python<'_>, f: F) -> PyResult<T>
where
    F: Send + FnOnce() -> Result<T, Failure>,
    T: Send,
{
    match py.detach(|| catch_unwind(AssertUnwindSafe(f))) {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(Failure::Library(failure))) => Err(raise(py, failure)),
        Ok(Err(Failure::Io(e, path))) => Err(os_error(e, path)),
        Err(_) => Err(library_error(
            py,
            ErrorKind::Internal,
            "internal error: the library panicked",
        )),
    }
}

/// The limits of a read: the dict `{"work": ..., "memory": ...}`, or the
/// defaults.
fn read_options(py: Python<'_>, options: Option<&Bound<'_, PyAny>>) -> PyResult<ReadOptions> {
    support::call(py, || match options {
        None => Ok(ReadOptions::new()),
        Some(x) => {
            let at = &At::Argument("options");
            let value = from_py(x, &PLAIN, at)?;
            Ok::<_, Fail>(ReadOptions::take(&value, at)?)
        }
    })
}

/// A `str | os.PathLike | bytes` argument: `bytes` is file content,
/// anything else a path.
enum Source {
    Bytes(PyBackedBytes),
    Path(PathBuf),
}

impl<'py> FromPyObject<'_, 'py> for Source {
    type Error = PyErr;

    fn extract(obj: Borrowed<'_, 'py, PyAny>) -> PyResult<Source> {
        if obj.cast::<PyBytes>().is_ok() {
            Ok(Source::Bytes(obj.extract()?))
        } else {
            Ok(Source::Path(obj.extract()?))
        }
    }
}

impl Source {
    /// Call `f` with the file's bytes.
    fn with_bytes<T>(&self, f: impl FnOnce(&[u8]) -> Result<T, Failure>) -> Result<T, Failure> {
        match self {
            Source::Bytes(bytes) => f(bytes),
            Source::Path(path) => {
                let bytes = std::fs::read(path).map_err(|e| Failure::Io(e, path.clone()))?;
                f(&bytes)
            }
        }
    }
}

/// What a file says it is.
#[pyclass(module = "skpwright", frozen, get_all)]
#[derive(Clone)]
struct FileInfo {
    /// `"stream"` or `"archive"`; `None` for a model not read from a file.
    container: Option<&'static str>,
    /// The release the file names itself as, if it is a known one.
    target: Option<&'static str>,
    /// The file's version string.
    version: Option<String>,
    /// The model revision; the archive container only.
    revision: Option<u16>,
}
#[pymethods]
impl FileInfo {
    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        // Each value is written as Python's own `repr` writes it.
        Ok(format!(
            "FileInfo(container={}, target={}, version={}, revision={})",
            repr(py, self.container)?,
            repr(py, self.target)?,
            repr(py, &self.version)?,
            repr(py, self.revision)?,
        ))
    }
}

/// Python's `repr` of a value; `None` for an absent one.
fn repr<'py>(py: Python<'py>, value: impl IntoPyObject<'py>) -> PyResult<String> {
    let object = value.into_bound_py_any(py)?;
    Ok(object.repr()?.to_string())
}

impl FileInfo {
    fn new(
        container: Container,
        release: Option<Release>,
        version: String,
        revision: Option<u16>,
    ) -> Self {
        let container = match container {
            Container::Stream => Some("stream"),
            Container::Archive => Some("archive"),
            _ => None,
        };
        FileInfo {
            container,
            target: release.map(Release::name),
            version: (!version.is_empty()).then_some(version),
            revision,
        }
    }

    /// The identification of a file's bytes, without building a model.
    fn of_bytes(bytes: &[u8], options: &ReadOptions) -> Result<Self, Failure> {
        match skpwright::inspect_with(bytes, options) {
            Ok(found) if found.container != Container::Unknown => Ok(FileInfo::new(
                found.container,
                found.release,
                found.version,
                found.revision,
            )),
            Ok(_) => Err(not_sketchup()),
            Err(e) if e.kind() == ErrorKind::NotSketchUp => Err(not_sketchup()),
            Err(e) => Err(e.into()),
        }
    }

    /// The same identification, taken from a model.
    fn of_model(model: &skpwright::Model) -> Self {
        // A model of a revision newer than the library knows is read as
        // the newest known; the diagnostic keeps the file's own number.
        let newer = model.diagnostics().iter().find_map(|d| match d {
            skpwright::Diagnostic::NewerRevision { revision, .. } => Some(*revision),
            _ => None,
        });
        FileInfo::new(
            model.container(),
            model.release(),
            model.version().to_string(),
            newer.or(model.revision()),
        )
    }
}

/// A SketchUp model: parsed from a file, loaded from JSON or built in code.
#[pyclass(module = "skpwright")]
pub(crate) struct Model {
    pub(crate) model: skpwright::Model,
}

impl Model {
    fn parse(bytes: &[u8], options: &ReadOptions) -> Result<Model, Failure> {
        if skpwright::detect_container(bytes) == Container::Unknown {
            return Err(not_sketchup());
        }
        let model = skpwright::Model::parse_with(bytes, options)?;
        Ok(Model { model })
    }
}

/// The release a name picks out: one of the names of `Release::ALL`, and
/// nothing else.
fn target(name: &str) -> PyResult<Release> {
    name.parse::<Release>()
        .map_err(|_| PyValueError::new_err(format!("unknown target \"{name}\"")))
}

/// Refuse an existing `dest` before any work is done. [`write`] checks
/// again as it creates the file.
fn check_dest(dest: &Path, force: bool) -> PyResult<()> {
    if !force && dest.symlink_metadata().is_ok() {
        return Err(exists_error(dest));
    }
    Ok(())
}

/// A plain write. Without `force` the file must be new, and is removed
/// again if it cannot be written whole.
fn write(dest: &Path, bytes: &[u8], force: bool) -> Result<(), Failure> {
    let failure = |e| Failure::Io(e, dest.to_path_buf());
    if force {
        return std::fs::write(dest, bytes).map_err(failure);
    }
    let mut file = std::fs::File::create_new(dest).map_err(failure)?;
    file.write_all(bytes).map_err(|e| {
        drop(file);
        // The write error is the one to report.
        let _ = std::fs::remove_file(dest);
        failure(e)
    })
}

#[pymethods]
impl Model {
    #[getter]
    fn info(&self) -> FileInfo {
        FileInfo::of_model(&self.model)
    }

    /// The name of the release the model is written for by default.
    fn default_target(&self) -> &'static str {
        Release::LATEST.name()
    }

    /// The stored thumbnail, else the stored preview image.
    fn thumbnail<'py>(&self, py: Python<'py>) -> Option<Bound<'py, PyBytes>> {
        let model = &self.model;
        let image = model.thumbnail().or_else(|| model.preview());
        image.map(|bytes| PyBytes::new(py, bytes))
    }

    fn to_json(&self, py: Python<'_>) -> PyResult<String> {
        detached(py, || Ok(self.model.to_json()))
    }

    /// `to_json` as UTF-8 bytes.
    fn to_json_bytes<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyBytes>> {
        let text = detached(py, || Ok(self.model.to_json()))?;
        Ok(PyBytes::new(py, text.as_bytes()))
    }

    fn mesh_json(&self, py: Python<'_>) -> PyResult<String> {
        detached(py, || Ok(self.model.mesh_json()?))
    }

    /// The file written for the release `to`, and the notes.
    fn convert<'py>(
        &self,
        py: Python<'py>,
        to: &str,
    ) -> PyResult<(Bound<'py, PyBytes>, Vec<String>)> {
        let target = target(to)?;
        let written = detached(py, || Ok(self.model.to_bytes(&write_options(target))?))?;
        Ok((PyBytes::new(py, &written.bytes), note_texts(&written.notes)))
    }

    /// Write the model to `path` for the release `to`; the notes.
    #[pyo3(signature = (path, to, *, force = false))]
    fn save(&self, py: Python<'_>, path: PathBuf, to: &str, force: bool) -> PyResult<Vec<String>> {
        let target = target(to)?;
        check_dest(&path, force)?;
        detached(py, || {
            let written = self.model.to_bytes(&write_options(target))?;
            write(&path, &written.bytes, force)?;
            Ok(note_texts(&written.notes))
        })
    }
}

fn write_options(target: skpwright::Release) -> skpwright::WriteOptions {
    skpwright::WriteOptions::new().release(target)
}

fn note_texts(notes: &[skpwright::Note]) -> Vec<String> {
    notes.iter().map(|n| n.to_string()).collect()
}

/// Parse a file, given as a path or as its bytes.
#[pyfunction]
#[pyo3(signature = (source, options = None))]
fn open(py: Python<'_>, source: Source, options: Option<Bound<'_, PyAny>>) -> PyResult<Model> {
    let options = read_options(py, options.as_ref())?;
    detached(py, || {
        source.with_bytes(|bytes| Model::parse(bytes, &options))
    })
}

/// Identify a file without building a model.
#[pyfunction]
#[pyo3(signature = (source, options = None))]
fn inspect(
    py: Python<'_>,
    source: Source,
    options: Option<Bound<'_, PyAny>>,
) -> PyResult<FileInfo> {
    let options = read_options(py, options.as_ref())?;
    detached(py, || {
        source.with_bytes(|bytes| FileInfo::of_bytes(bytes, &options))
    })
}

/// Write `source` to `dest` for the release `to`; the notes.
#[pyfunction]
#[pyo3(signature = (source, dest, to, *, force = false))]
fn convert(
    py: Python<'_>,
    source: Source,
    dest: PathBuf,
    to: &str,
    force: bool,
) -> PyResult<Vec<String>> {
    let target = target(to)?;
    check_dest(&dest, force)?;
    detached(py, || {
        let model = source.with_bytes(|bytes| Model::parse(bytes, &ReadOptions::new()))?;
        let written = model.model.to_bytes(&write_options(target))?;
        write(&dest, &written.bytes, force)?;
        Ok(note_texts(&written.notes))
    })
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add(
        "TARGETS",
        PyTuple::new(py, Release::ALL.iter().map(|r| r.name()))?,
    )?;
    m.add("Error", py.get_type::<Error>())?;
    m.add_class::<FileInfo>()?;
    m.add_class::<Model>()?;
    m.add_function(wrap_pyfunction!(open, m)?)?;
    m.add_function(wrap_pyfunction!(inspect, m)?)?;
    m.add_function(wrap_pyfunction!(convert, m)?)?;
    generated::calls::register(m)?;
    Ok(())
}

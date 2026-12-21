//! The native module `skpwright._native` of the Python package. A thin
//! binding layer: no decoding or encoding logic lives here. The package's
//! type stubs are `python/skpwright/__init__.pyi`.
//!
//! File I/O, parsing, serializing and converting run with the interpreter
//! detached (the GIL released). `Model` is immutable, so one may be used
//! from several threads.

use std::io::{self, Write as _};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use pyo3::exceptions::{PyException, PyFileExistsError, PyOSError, PyValueError};
use pyo3::prelude::*;
use pyo3::pybacked::PyBackedBytes;
use pyo3::types::{PyBytes, PyTuple};
use pyo3::IntoPyObjectExt;
use skpwright::{Container, Release};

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
    Library(String),
    Io(io::Error, PathBuf),
}

impl From<skpwright::Error> for Failure {
    fn from(e: skpwright::Error) -> Failure {
        Failure::Library(e.0)
    }
}

impl From<Failure> for PyErr {
    fn from(failure: Failure) -> PyErr {
        match failure {
            Failure::Library(message) => Error::new_err(message),
            Failure::Io(e, path) => os_error(e, path),
        }
    }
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
    py.detach(|| {
        catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
            Err(Failure::Library(
                "internal error: the library panicked".into(),
            ))
        })
    })
    .map_err(PyErr::from)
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
    /// `"stream"` or `"archive"`.
    container: &'static str,
    /// The release the file names itself as, if it is a known one.
    target: Option<&'static str>,
    /// The file's version string.
    version: String,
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
    fn new(container: Container, version: String, revision: Option<u16>) -> Result<Self, Failure> {
        let name = match container {
            Container::Stream => "stream",
            Container::Zip => "archive",
            Container::Unknown => return Err(Failure::Library(NOT_SKETCHUP.into())),
        };
        Ok(FileInfo {
            container: name,
            target: Release::of_version(&version)
                .filter(|r| r.container() == container)
                .map(release_name),
            version,
            revision,
        })
    }

    /// The identification of a file's bytes, without building a model.
    fn of_bytes(bytes: &[u8]) -> Result<Self, Failure> {
        match skpwright::detect_container(bytes) {
            Container::Stream => {
                let (version, _) = skpwright::header_info(bytes)
                    .ok_or_else(|| Failure::Library(NOT_SKETCHUP.into()))?;
                FileInfo::new(Container::Stream, version, None)
            }
            Container::Zip => {
                let document = skpwright::Document::open(bytes)?;
                FileInfo::new(
                    Container::Zip,
                    document.version().to_string(),
                    document.revision().map(|r| r.number()),
                )
            }
            Container::Unknown => Err(Failure::Library(NOT_SKETCHUP.into())),
        }
    }

    /// The same identification, taken from a parsed model.
    fn of_model(model: &skpwright::Model) -> Result<Self, Failure> {
        // A model of a revision newer than the library knows is read as
        // the newest known; the diagnostic keeps the file's own number.
        let newer = model.diagnostics.iter().find_map(|d| match d {
            skpwright::Diagnostic::NewerRevision { revision, .. } => Some(*revision),
            _ => None,
        });
        FileInfo::new(
            model.container,
            model.version.clone(),
            newer.or_else(|| model.revision.map(|r| r.number())),
        )
    }
}

/// A parsed file.
#[pyclass(module = "skpwright", frozen)]
struct Model {
    model: skpwright::Model,
    info: FileInfo,
}

impl Model {
    fn parse(bytes: &[u8]) -> Result<Model, Failure> {
        if skpwright::detect_container(bytes) == Container::Unknown {
            return Err(Failure::Library(NOT_SKETCHUP.into()));
        }
        let model = skpwright::Model::parse(bytes)?;
        let info = FileInfo::of_model(&model)?;
        Ok(Model { model, info })
    }
}

/// The release written when none is named.
const DEFAULT_TARGET: &str = "2027";

/// The names of the releases a file can be written for, oldest first: 3 to
/// 8, then 2013 to 2027.
const TARGETS: [&str; 21] = [
    "3", "4", "5", "6", "7", "8", "2013", "2014", "2015", "2016", "2017", "2018", "2019", "2020",
    "2021", "2022", "2023", "2024", "2025", "2026", "2027",
];

/// The name of a release: `"3"` to `"8"`, or `"2013"` to `"2027"`.
fn release_name(release: Release) -> &'static str {
    Release::ALL
        .into_iter()
        .chain(Release::ARCHIVE)
        .position(|r| r == release)
        .map_or("", |i| TARGETS[i])
}

/// The release a name picks out: one of [`TARGETS`], and nothing else.
fn target(name: &str) -> PyResult<Release> {
    if !TARGETS.contains(&name) {
        return Err(PyValueError::new_err(format!("unknown target \"{name}\"")));
    }
    name.parse::<u32>()
        .ok()
        .and_then(Release::of_name)
        .ok_or_else(|| PyValueError::new_err(format!("unknown target \"{name}\"")))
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
        self.info.clone()
    }

    /// The name of the release the model is written for by default.
    fn default_target(&self) -> &'static str {
        DEFAULT_TARGET
    }

    /// The stored thumbnail, else the stored preview image.
    fn thumbnail<'py>(&self, py: Python<'py>) -> Option<Bound<'py, PyBytes>> {
        let model = &self.model;
        let image = model.thumbnail.as_ref().or(model.preview.as_ref());
        image.map(|bytes| PyBytes::new(py, bytes))
    }

    fn to_json(&self, py: Python<'_>) -> PyResult<String> {
        detached(py, || Ok(self.model.to_json()))
    }

    fn mesh_json(&self, py: Python<'_>) -> PyResult<String> {
        detached(py, || Ok(self.model.mesh_json()))
    }

    /// The file written for the release `to`, and the notes.
    fn convert<'py>(
        &self,
        py: Python<'py>,
        to: &str,
    ) -> PyResult<(Bound<'py, PyBytes>, Vec<String>)> {
        let target = target(to)?;
        let (bytes, notes) = detached(py, || Ok(self.model.to_release(target)?))?;
        Ok((PyBytes::new(py, &bytes), notes))
    }

    /// Write the model to `path` for the release `to`; the notes.
    #[pyo3(signature = (path, to, *, force = false))]
    fn save(&self, py: Python<'_>, path: PathBuf, to: &str, force: bool) -> PyResult<Vec<String>> {
        let target = target(to)?;
        check_dest(&path, force)?;
        detached(py, || {
            let (bytes, notes) = self.model.to_release(target)?;
            write(&path, &bytes, force)?;
            Ok(notes)
        })
    }
}

/// Parse a file, given as a path or as its bytes.
#[pyfunction]
fn open(py: Python<'_>, source: Source) -> PyResult<Model> {
    detached(py, || source.with_bytes(Model::parse))
}

/// Identify a file without building a model.
#[pyfunction]
fn inspect(py: Python<'_>, source: Source) -> PyResult<FileInfo> {
    detached(py, || source.with_bytes(FileInfo::of_bytes))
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
        let model = source.with_bytes(Model::parse)?;
        let (bytes, notes) = model.model.to_release(target)?;
        write(&dest, &bytes, force)?;
        Ok(notes)
    })
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add("TARGETS", PyTuple::new(py, TARGETS)?)?;
    m.add("Error", py.get_type::<Error>())?;
    m.add_class::<FileInfo>()?;
    m.add_class::<Model>()?;
    m.add_function(wrap_pyfunction!(open, m)?)?;
    m.add_function(wrap_pyfunction!(inspect, m)?)?;
    m.add_function(wrap_pyfunction!(convert, m)?)?;
    Ok(())
}

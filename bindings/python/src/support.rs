//! What the generated calls are made of: the form of a failure, reading
//! structured arguments and writing results. Written by hand.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::str::FromStr;

use pyo3::exceptions::PyOverflowError;
use pyo3::prelude::*;
use pyo3::pybacked::PyBackedBytes;
use pyo3::types::{PyByteArray, PyBytes, PyDict, PyFloat, PyInt, PyList, PyString, PyTuple};
use pyo3::{IntoPyObjectExt, PyErrArguments};
use serde_json::{Map, Number, Value};
use skpwright::{glue, ErrorKind};

use crate::generated::values::{labels, note_view, parse, At, Failure, ToJson, LEVELS};
use crate::{Error, Model};

// ---- failures

/// Why a call stopped: a failure of the library or of an argument, or an
/// exception of Python's.
pub(crate) enum Fail {
    Library(Failure),
    Python(PyErr),
}

impl From<Failure> for Fail {
    fn from(e: Failure) -> Fail {
        Fail::Library(e)
    }
}

impl From<PyErr> for Fail {
    fn from(e: PyErr) -> Fail {
        Fail::Python(e)
    }
}

impl From<skpwright::Error> for Fail {
    fn from(e: skpwright::Error) -> Fail {
        Fail::Library(e.into())
    }
}

/// A model that another call is changing, or that this one would change
/// while another reads it: `RuntimeError`.
impl From<pyo3::pycell::PyBorrowError> for Fail {
    fn from(e: pyo3::pycell::PyBorrowError) -> Fail {
        Fail::Python(e.into())
    }
}

impl From<pyo3::pycell::PyBorrowMutError> for Fail {
    fn from(e: pyo3::pycell::PyBorrowMutError) -> Fail {
        Fail::Python(e.into())
    }
}

/// The exception of a failure: `OSError`'s subclass for one of the system,
/// else `skpwright.Error` with its `kind`.
pub(crate) fn raise(py: Python<'_>, failure: Failure) -> PyErr {
    if let Some(kind) = failure.io_kind {
        return std::io::Error::new(kind, failure.message).into();
    }
    library_error(py, failure.kind, failure.message)
}

pub(crate) fn library_error(
    py: Python<'_>,
    kind: ErrorKind,
    message: impl PyErrArguments + 'static,
) -> PyErr {
    let error = Error::new_err(message);
    let name = kind.give();
    let name = name.as_str().unwrap_or("unknown");
    match error.value(py).setattr("kind", name) {
        Ok(()) => error,
        Err(e) => e,
    }
}

/// Run a call. A panic in the library becomes `skpwright.Error`, which
/// `except Exception` catches.
pub(crate) fn call<T>(py: Python<'_>, f: impl FnOnce() -> Result<T, Fail>) -> PyResult<T> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(Fail::Library(failure))) => Err(raise(py, failure)),
        Ok(Err(Fail::Python(error))) => Err(error),
        Err(_) => Err(library_error(
            py,
            ErrorKind::Internal,
            "internal error: the library panicked",
        )),
    }
}

// ---- arguments

/// What `from_json` takes: the text, or its UTF-8 bytes.
#[derive(FromPyObject)]
pub(crate) enum Text {
    Str(String),
    Bytes(PyBackedBytes),
}

pub(crate) fn json_text(text: Text, name: &str) -> Result<String, Failure> {
    match text {
        Text::Str(text) => Ok(text),
        Text::Bytes(bytes) => String::from_utf8(bytes.to_vec())
            .map_err(|_| Failure::invalid(format!("{name} is not UTF-8"))),
    }
}

/// Handles, or the other values that are their text.
pub(crate) fn parse_all<T: FromStr<Err = skpwright::Error>>(
    texts: &[String],
    at: &At<'_>,
) -> Result<Vec<T>, Failure> {
    let items = texts.iter().enumerate();
    items
        .map(|(i, text)| parse(text, &At::Item(at, i)))
        .collect()
}

/// Where the document has base64 and Python has `bytes`.
pub(crate) enum Form {
    /// No bytes here or below.
    Plain,
    Bytes,
    /// Each element of an array.
    List(&'static Form),
    /// The members named; the others are plain.
    Object(&'static [(&'static str, &'static Form)]),
    /// An object by its `type`, or an array of such values.
    Tagged(&'static [(&'static str, &'static Form)]),
}

pub(crate) static PLAIN: Form = Form::Plain;
pub(crate) static BYTES: Form = Form::Bytes;

impl Form {
    fn member(&self, key: &str) -> &'static Form {
        match self {
            Form::Object(members) => find(members, key),
            _ => &PLAIN,
        }
    }

    fn element(&'static self) -> &'static Form {
        match self {
            Form::List(inner) => inner,
            Form::Tagged(_) => self,
            _ => &PLAIN,
        }
    }

    /// The form of an object, `tag` being its `type`.
    fn of_object(&'static self, tag: Option<&str>) -> &'static Form {
        match (self, tag) {
            (Form::Tagged(tags), Some(tag)) => find(tags, tag),
            (Form::Tagged(_), None) => &PLAIN,
            _ => self,
        }
    }
}

fn find(members: &[(&str, &'static Form)], key: &str) -> &'static Form {
    let found = members.iter().find(|(name, _)| *name == key);
    found.map_or(&PLAIN, |(_, form)| form)
}

/// A Python object as a value in the shape of the document: `dict`, `list`
/// or `tuple`, `str`, `int`, `float`, `bool`, `None`, and `bytes` where the
/// document has base64.
pub(crate) fn from_py(
    x: &Bound<'_, PyAny>,
    form: &'static Form,
    at: &At<'_>,
) -> Result<Value, Fail> {
    read(x, form, at, 0)
}

fn read(
    x: &Bound<'_, PyAny>,
    form: &'static Form,
    at: &At<'_>,
    level: usize,
) -> Result<Value, Fail> {
    // A list or a dict that holds itself ends here too.
    if level >= LEVELS {
        return Err(at.refuse("the value is nested too deeply").into());
    }
    if x.is_none() {
        return Ok(Value::Null);
    }
    // A bool is an int.
    if let Ok(v) = x.extract::<bool>() {
        return Ok(Value::Bool(v));
    }
    if x.cast::<PyInt>().is_ok() {
        return match x.extract::<i64>() {
            Ok(v) => Ok(Value::from(v)),
            Err(e) if e.is_instance_of::<PyOverflowError>(x.py()) => x
                .extract::<u64>()
                .map(Value::from)
                .map_err(|_| at.refuse("the number is out of range").into()),
            Err(e) => Err(e.into()),
        };
    }
    if let Ok(v) = x.cast::<PyFloat>() {
        return Ok(v.value().give());
    }
    if let Ok(v) = x.cast::<PyString>() {
        return Ok(Value::String(v.to_str()?.to_owned()));
    }
    if x.cast::<PyBytes>().is_ok() || x.cast::<PyByteArray>().is_ok() {
        if !matches!(form, Form::Bytes) {
            return Err(at.refuse("bytes are not expected here").into());
        }
        let bytes: PyBackedBytes = x.extract().map_err(PyErr::from)?;
        return Ok(Value::String(glue::base64(&bytes)));
    }
    if let Ok(dict) = x.cast::<PyDict>() {
        let tag = dict.get_item("type")?;
        let tag = tag.as_ref().and_then(|t| t.extract::<String>().ok());
        let form = form.of_object(tag.as_deref());
        let mut out = Map::new();
        for (key, value) in dict.iter() {
            let key: String = key
                .extract()
                .map_err(|_| at.refuse("a key that is not a string"))?;
            let value = read(
                &value,
                form.member(&key),
                &At::Key(at, &key),
                level.saturating_add(1),
            )?;
            out.insert(key, value);
        }
        return Ok(Value::Object(out));
    }
    let items: Vec<Bound<'_, PyAny>> = if let Ok(list) = x.cast::<PyList>() {
        list.iter().collect()
    } else if let Ok(tuple) = x.cast::<PyTuple>() {
        tuple.iter().collect()
    } else {
        let name = x.get_type().name()?;
        return Err(at.refuse(format!("a {name} has no form here")).into());
    };
    let items = items
        .iter()
        .enumerate()
        .map(|(i, x)| read(x, form.element(), &At::Item(at, i), level.saturating_add(1)));
    Ok(Value::Array(items.collect::<Result<_, _>>()?))
}

// ---- results

/// A value in the shape of the document as a Python object.
pub(crate) fn py_shaped(
    py: Python<'_>,
    value: &Value,
    form: &'static Form,
) -> Result<Py<PyAny>, Fail> {
    Ok(match value {
        Value::Null => py.None(),
        Value::Bool(v) => py_object(py, *v)?,
        Value::Number(n) => py_number(py, n)?,
        Value::String(s) => match form {
            Form::Bytes => match glue::unbase64(s) {
                Some(bytes) => py_bytes(py, &bytes),
                None => py_text(py, s),
            },
            _ => py_text(py, s),
        },
        Value::Array(items) => {
            let form = form.element();
            py_list(py, items.iter().map(|x| py_shaped(py, x, form)))?
        }
        Value::Object(members) => {
            let tag = members.get("type").and_then(Value::as_str);
            let form = form.of_object(tag);
            let out = PyDict::new(py);
            for (key, value) in members {
                out.set_item(key, py_shaped(py, value, form.member(key))?)?;
            }
            out.into_any().unbind()
        }
    })
}

fn py_number(py: Python<'_>, n: &Number) -> Result<Py<PyAny>, Fail> {
    if let Some(v) = n.as_i64() {
        py_object(py, v)
    } else if let Some(v) = n.as_u64() {
        py_object(py, v)
    } else {
        py_object(py, n.as_f64())
    }
}

/// The text of a variant's name.
pub(crate) fn py_plain(py: Python<'_>, value: &Value) -> Result<Py<PyAny>, Fail> {
    py_shaped(py, value, &PLAIN)
}

pub(crate) fn py_object<'py>(
    py: Python<'py>,
    value: impl IntoPyObject<'py>,
) -> Result<Py<PyAny>, Fail> {
    Ok(value.into_py_any(py)?)
}

pub(crate) fn py_text(py: Python<'_>, text: &str) -> Py<PyAny> {
    PyString::new(py, text).into_any().unbind()
}

pub(crate) fn py_bytes(py: Python<'_>, bytes: &[u8]) -> Py<PyAny> {
    PyBytes::new(py, bytes).into_any().unbind()
}

pub(crate) fn py_list(
    py: Python<'_>,
    items: impl Iterator<Item = Result<Py<PyAny>, Fail>>,
) -> Result<Py<PyAny>, Fail> {
    let items = items.collect::<Result<Vec<_>, _>>()?;
    Ok(PyList::new(py, items)?.into_any().unbind())
}

pub(crate) fn py_tuple<'py, T: IntoPyObject<'py>>(
    py: Python<'py>,
    items: impl IntoIterator<Item = T>,
) -> Result<Py<PyAny>, Fail> {
    let items = items
        .into_iter()
        .map(|v| py_object(py, v))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PyTuple::new(py, items)?.into_any().unbind())
}

/// A tuple of tuples of numbers.
pub(crate) fn py_nested<const N: usize, const M: usize>(
    py: Python<'_>,
    rows: &[[f64; N]; M],
) -> Result<Py<PyAny>, Fail> {
    let rows = rows
        .iter()
        .map(|row| py_tuple(py, *row))
        .collect::<Result<Vec<_>, _>>()?;
    py_tuple(py, rows)
}

/// A list of tuples of numbers.
pub(crate) fn py_points<'a, const N: usize>(
    py: Python<'_>,
    points: impl Iterator<Item = &'a [f64; N]>,
) -> Result<Py<PyAny>, Fail> {
    py_list(py, points.map(|p| py_tuple(py, *p)))
}

fn py_notes(py: Python<'_>, notes: &[skpwright::Note]) -> Result<Py<PyAny>, Fail> {
    let notes = notes.iter().map(note_view).collect();
    py_plain(py, &Value::Array(notes))
}

/// `Written` as a dict.
pub(crate) fn py_written(py: Python<'_>, written: skpwright::Written) -> Result<Py<PyAny>, Fail> {
    let out = PyDict::new(py);
    out.set_item("bytes", py_bytes(py, &written.bytes))?;
    out.set_item("notes", py_notes(py, &written.notes)?)?;
    Ok(out.into_any().unbind())
}

/// `Loaded` as a dict.
pub(crate) fn py_loaded(py: Python<'_>, loaded: skpwright::Loaded) -> Result<Py<PyAny>, Fail> {
    let out = PyDict::new(py);
    out.set_item("labels", py_plain(py, &labels(&loaded))?)?;
    out.set_item("notes", py_notes(py, &loaded.notes)?)?;
    let model = Model {
        model: loaded.model,
    };
    out.set_item("model", Py::new(py, model)?)?;
    Ok(out.into_any().unbind())
}

pub(crate) fn py_hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

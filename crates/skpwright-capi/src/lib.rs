//! C ABI over the `skpwright` core crate. This is a thin binding layer — no
//! decoding or encoding logic lives here. See `include/skpwright.h` for the C header.
//!
//! Lifecycle: `skpwright_open`/`skpwright_parse` return an opaque handle; query
//! it with the accessors; release it with `skpwright_free`. The JSON strings
//! are owned by the handle and valid until the next call that changes the
//! model, or `skpwright_free`; the header has the rule for every string. A
//! handle is used by one thread at a time.

mod generated {
    //! What `skpwright-apigen generate` writes.
    // The same text is written for every type, so that some of it says more
    // than one type needs.
    #![allow(clippy::needless_borrow, clippy::needless_borrows_for_generic_args)]
    #![allow(clippy::needless_option_as_deref, clippy::redundant_closure)]
    #![allow(clippy::useless_asref)]
    #![allow(clippy::too_many_arguments, clippy::missing_safety_doc)]
    // An enum that can grow has an arm for that, which nothing reaches where
    // the core crate is built with `unstable`.
    #![allow(unreachable_patterns)]

    pub(crate) mod calls;
    // Every package has the same module, and each uses a part of it.
    #[allow(dead_code)]
    pub(crate) mod values;
}
#[cfg(test)]
mod lifetime_tests;
mod support;
#[cfg(test)]
mod values_tests;

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::null;

use skpwright::{ErrorKind, Release};

/// Run `f`, mapping a panic to `on_panic` so no unwind crosses the FFI
/// boundary. The panic itself is the Rust panic hook's output on stderr,
/// followed by one line written here. The caller sees `on_panic`, the
/// value the function returns for a failure, and `skpwright_last_error`
/// gives a fixed message that says a panic was caught.
fn guard<T>(on_panic: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        const MESSAGE: &str = "skpwright: internal error (panic caught at the C ABI boundary)";
        set_error_of(ErrorKind::Internal, MESSAGE);
        // A failed write to stderr must not panic again here.
        let _ =
            std::io::Write::write_all(&mut std::io::stderr(), format!("{MESSAGE}\n").as_bytes());
        on_panic
    })
}

thread_local! {
    /// The message of the most recent failed call on this thread.
    static LAST_ERROR: RefCell<CString> = RefCell::new(CString::default());
    /// The number of its kind.
    static LAST_KIND: Cell<i32> = const { Cell::new(0) };
}

/// A string as a C string: an interior NUL byte is dropped, so the
/// conversion cannot fail.
fn c_string(s: &str) -> CString {
    let clean: String = s.chars().filter(|&c| c != '\0').collect();
    CString::new(clean).unwrap_or_default()
}

/// Record `message`, about an argument, as this thread's last error. It
/// replaces the previous message, and the pointer `skpwright_last_error` gave
/// for that one.
fn set_error(message: &str) {
    set_error_of(ErrorKind::InvalidInput, message);
}

/// Record an error of the library.
fn set_library_error(e: &skpwright::Error) {
    set_error_of(e.kind(), &e.to_string());
}

/// Record an error of a kind, and return the kind's number.
fn set_error_of(kind: ErrorKind, message: &str) -> i32 {
    let message = c_string(message);
    let number = support::kind_number(kind);
    let _ = LAST_KIND.try_with(|k| k.set(number));
    // `try_with` fails only while the thread's storage is being torn down;
    // there is no caller left to report to then.
    let _ = LAST_ERROR.try_with(|e| *e.borrow_mut() = message);
    number
}

/// The C string of the empty message.
const EMPTY: &CStr = c"";

/// The C strings `skpwright_source` returns: the names of `Release::ALL`,
/// in its order. A test holds the table to those names.
const RELEASE_NAMES: [&CStr; 21] = [
    c"3", c"4", c"5", c"6", c"7", c"8", c"2013", c"2014", c"2015", c"2016", c"2017", c"2018",
    c"2019", c"2020", c"2021", c"2022", c"2023", c"2024", c"2025", c"2026", c"2027",
];

/// The C string of a release, if it is one of `Release::ALL`.
fn release_cname(release: Release) -> Option<&'static CStr> {
    Release::ALL
        .iter()
        .position(|&r| r == release)
        .map(|i| RELEASE_NAMES[i])
}

/// Opaque handle: the parsed model, a cache for the JSON strings so the
/// pointers returned by `skpwright_model_json` and `skpwright_mesh_json`
/// stay valid until the next call that changes the model (`support::change`
/// frees them) or `skpwright_free`, and the notes of the last successful
/// write, which a write through a `const` handle replaces (hence the
/// `RefCell`).
pub struct SkpwrightModel {
    model: skpwright::Model,
    json: Option<CString>,
    mesh_json: Option<CString>,
    notes: RefCell<Option<CString>>,
}

fn new_handle(model: skpwright::Model) -> *mut SkpwrightModel {
    Box::into_raw(Box::new(SkpwrightModel {
        model,
        json: None,
        mesh_json: None,
        notes: RefCell::new(None),
    }))
}

/// A NUL-terminated UTF-8 argument, or `None` with the error set: `what` is
/// NULL or not UTF-8.
///
/// # Safety
/// `p` must be NULL or a valid NUL-terminated C string.
unsafe fn c_str_arg<'a>(p: *const c_char, what: &str) -> Option<&'a str> {
    if p.is_null() {
        set_error(&format!("{what} is NULL"));
        return None;
    }
    match CStr::from_ptr(p).to_str() {
        Ok(s) => Some(s),
        Err(_) => {
            set_error(&format!("{what} is not UTF-8"));
            None
        }
    }
}

/// The model of a handle, or `None` with the error set for NULL.
///
/// # Safety
/// `m` must be NULL or a handle that has not been freed.
unsafe fn model_arg<'a>(m: *const SkpwrightModel) -> Option<&'a SkpwrightModel> {
    let handle = m.as_ref();
    if handle.is_none() {
        set_error("the model handle is NULL");
    }
    handle
}

/// The release a C string names: one of the names of `Release::ALL` ("3" to
/// "8", "2013" to "2027") and nothing else.
/// Code 1 for NULL, 3 for a string that is not UTF-8 or names no release.
///
/// # Safety
/// `p` must be NULL or a valid NUL-terminated C string.
unsafe fn target_arg(p: *const c_char) -> Result<Release, i32> {
    if p.is_null() {
        set_error("the target name is NULL");
        return Err(1);
    }
    let Ok(name) = CStr::from_ptr(p).to_str() else {
        set_error("the target name is not UTF-8");
        return Err(3);
    };
    name.parse::<Release>().map_err(|_| {
        set_error(&format!("unknown target \"{name}\""));
        3
    })
}

/// Keep the notes of a successful write, one per line, as the handle's
/// last notes.
fn record_notes(h: &SkpwrightModel, notes: &[String]) {
    *h.notes.borrow_mut() = Some(c_string(&notes.join("\n")));
}

/// The text of each note.
fn note_texts(notes: &[skpwright::Note]) -> Vec<String> {
    notes.iter().map(|n| n.to_string()).collect()
}

/// Write the model for `release` to `path`: 0 written, 2 a model or I/O error.
fn write_release_to(h: &SkpwrightModel, path: &str, release: Release) -> i32 {
    let written = match h
        .model
        .to_bytes(&skpwright::WriteOptions::new().release(release))
    {
        Ok(written) => written,
        Err(e) => {
            set_library_error(&e);
            return 2;
        }
    };
    match std::fs::write(path, &written.bytes) {
        Ok(()) => {
            record_notes(h, &note_texts(&written.notes));
            0
        }
        Err(e) => {
            set_error_of(ErrorKind::Io, &e.to_string());
            2
        }
    }
}

/// Parse a `.skp` from a filesystem path (NUL-terminated UTF-8).
/// Returns NULL on error (a path that is NULL or not UTF-8, an unreadable
/// file, a malformed `.skp`).
///
/// # Safety
/// `path` must be NULL or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn skpwright_open(path: *const c_char) -> *mut SkpwrightModel {
    guard(std::ptr::null_mut(), || {
        let Some(path) = c_str_arg(path, "path") else {
            return std::ptr::null_mut();
        };
        match skpwright::Model::read(path) {
            Ok(model) => new_handle(model),
            Err(e) => {
                set_library_error(&e);
                std::ptr::null_mut()
            }
        }
    })
}

/// Parse a `.skp` from an in-memory buffer. Returns NULL on error, a NULL
/// `data` included.
///
/// # Safety
/// `data` must be NULL or point to at least `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn skpwright_parse(data: *const u8, len: usize) -> *mut SkpwrightModel {
    guard(std::ptr::null_mut(), || {
        if data.is_null() {
            set_error("the data is NULL");
            return std::ptr::null_mut();
        }
        let bytes = std::slice::from_raw_parts(data, len);
        match skpwright::Model::parse(bytes) {
            Ok(model) => new_handle(model),
            Err(e) => {
                set_library_error(&e);
                std::ptr::null_mut()
            }
        }
    })
}

/// Write the model as a SketchUp 2027 `.skp` file at `path`
/// (NUL-terminated UTF-8), the latest release and the default target, for
/// a model read from a file of any release. It is the same as
/// `skpwright_write_target` with "2027": it writes that release's row, and
/// drops what only a newer revision holds, with notes. The notes of a successful write are kept
/// on the handle for `skpwright_last_notes`.
/// Returns 0 on success, 1 for a NULL argument or a path that is not
/// UTF-8, 2 for any other error (unwritable file, a model that cannot be
/// written).
///
/// # Safety
/// `m` must be a handle returned by `skpwright_open`/`skpwright_parse` and not
/// yet freed; `path` must be a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn skpwright_write(m: *const SkpwrightModel, path: *const c_char) -> i32 {
    guard(2, || {
        let Some(h) = model_arg(m) else { return 1 };
        let Some(path) = c_str_arg(path, "path") else {
            return 1;
        };
        write_release_to(h, path, Release::LATEST)
    })
}

/// Write the model as a `.skp` file of a SketchUp release at `path`
/// (NUL-terminated UTF-8). `release` is a year: 2013 to 2020 for a file of
/// the stream container, or 2021 to 2027 for a file of the archive container,
/// which writes that year's row (the label and revision SketchUp of that
/// year saves, with what the row does not hold left out). A stream release
/// may also be given as 3 to 8. 2017 gives the file SketchUp 2017 and
/// every later release open. Any other value, 2012, 2028 and the numbers
/// 9 to 27 included, is refused. Returns 0 on success, 1 for a NULL argument or a path that is
/// not UTF-8, 3 for a release that is not written, 2 for any other error
/// (unwritable file, a model that cannot be written). The notes of a
/// successful write are kept on the handle for `skpwright_last_notes`.
///
/// # Safety
/// `m` must be a handle returned by `skpwright_open`/`skpwright_parse` and not
/// yet freed; `path` must be a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn skpwright_write_release(
    m: *const SkpwrightModel,
    path: *const c_char,
    release: u32,
) -> i32 {
    guard(2, || {
        let Some(h) = model_arg(m) else { return 1 };
        let Some(path) = c_str_arg(path, "path") else {
            return 1;
        };
        match skpwright::Release::of_name(release) {
            Some(release) => write_release_to(h, path, release),
            None => {
                set_error(&format!("release {release} is not one this library writes"));
                3
            }
        }
    })
}

/// Write the model as a `.skp` file of the release `target` names at `path`
/// (NUL-terminated UTF-8). `target` is a name: "3" to "8" or "2013" to
/// "2027", and nothing else. Targets 3 to 2020 write the
/// stream container; 2021 to 2027 write the archive container as that
/// year's row (its label and revision, with what the row does not hold
/// left out and noted). `skpwright_write` is the same with "2027".
///
/// Returns 0 on success, 1 for a NULL argument or a path that is not
/// UTF-8, 3 for a target name that is not one (a name that is not UTF-8
/// included), 2 for any other error (unwritable file, a model that cannot
/// be written). The notes of a successful write are kept on the handle for
/// `skpwright_last_notes`.
///
/// # Safety
/// `m` must be a handle returned by `skpwright_open`/`skpwright_parse` and not
/// yet freed; `path` and `target` must be valid NUL-terminated C strings.
#[no_mangle]
pub unsafe extern "C" fn skpwright_write_target(
    m: *const SkpwrightModel,
    path: *const c_char,
    target: *const c_char,
) -> i32 {
    guard(2, || {
        let Some(h) = model_arg(m) else { return 1 };
        let Some(path) = c_str_arg(path, "path") else {
            return 1;
        };
        match target_arg(target) {
            Ok(release) => write_release_to(h, path, release),
            Err(code) => code,
        }
    })
}

/// Write the model as the bytes of a `.skp` file of the release `target`
/// names (the names of `skpwright_write_target`), without a file. On
/// success `*out` is the buffer and `*len` its length; the caller frees it
/// with `skpwright_buffer_free(*out, *len)`. The buffer belongs to the
/// caller and outlives the handle.
///
/// Returns 0 on success, 1 for a NULL argument (the handle, the target, or
/// `out` or `len`), 3 for a target name that is not one (a name that is not
/// UTF-8 included), 2 for a model that cannot be written. On any failure
/// `*out` is set to NULL and `*len` to 0; if only one of `out` and `len` is
/// NULL, the other is still set. The notes of a successful write are kept
/// on the handle for `skpwright_last_notes`.
///
/// # Safety
/// `m` must be a handle returned by `skpwright_open`/`skpwright_parse` and not
/// yet freed; `target` must be a valid NUL-terminated C string; `out` and
/// `len` must each be NULL or point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn skpwright_write_buffer(
    m: *const SkpwrightModel,
    target: *const c_char,
    out: *mut *mut u8,
    len: *mut usize,
) -> i32 {
    guard(2, || {
        if !out.is_null() {
            *out = std::ptr::null_mut();
        }
        if !len.is_null() {
            *len = 0;
        }
        let Some(h) = model_arg(m) else { return 1 };
        let target = match target_arg(target) {
            Ok(target) => target,
            Err(code) => return code,
        };
        if out.is_null() || len.is_null() {
            set_error("the out or len argument is NULL");
            return 1;
        }
        match h
            .model
            .to_bytes(&skpwright::WriteOptions::new().release(target))
        {
            Ok(written) => {
                let bytes = written.bytes.into_boxed_slice();
                *len = bytes.len();
                *out = Box::into_raw(bytes) as *mut u8;
                record_notes(h, &note_texts(&written.notes));
                0
            }
            Err(e) => {
                set_library_error(&e);
                2
            }
        }
    })
}

/// Free a buffer from `skpwright_write_buffer`, with the length it gave.
/// NULL does nothing.
///
/// # Safety
/// `buf` must be NULL or a buffer from `skpwright_write_buffer` with exactly
/// `len` bytes, not freed already.
#[no_mangle]
pub unsafe extern "C" fn skpwright_buffer_free(buf: *mut u8, len: usize) {
    guard((), || {
        if !buf.is_null() {
            drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(buf, len)));
        }
    })
}

/// The notes of the last successful write through `m` by any of the four
/// write functions: one note per line, an empty string when there were
/// none. `NULL` before any write, and for a NULL `m`, which also sets the
/// error. The pointer is valid until the next successful write through `m`
/// or `skpwright_free`.
///
/// # Safety
/// `m` must be NULL or a handle that has not been freed.
#[no_mangle]
pub unsafe extern "C" fn skpwright_last_notes(m: *const SkpwrightModel) -> *const c_char {
    guard(null(), || {
        let Some(h) = model_arg(m) else { return null() };
        let notes = h.notes.borrow();
        notes.as_ref().map_or(null(), |n| n.as_ptr())
    })
}

/// The release a model names itself as, as a NUL-terminated string: "3" to
/// "8", or "2013" to "2027" (the release of `Model::release`). A static
/// string, valid for the life of the program. `NULL` if the model names no
/// release, and for a NULL `m`, which also sets the error.
///
/// # Safety
/// `m` must be NULL or a handle that has not been freed.
#[no_mangle]
pub unsafe extern "C" fn skpwright_source(m: *const SkpwrightModel) -> *const c_char {
    guard(null(), || {
        let Some(h) = model_arg(m) else { return null() };
        h.model
            .release()
            .and_then(release_cname)
            .map_or(null(), CStr::as_ptr)
    })
}

/// The version of this library as a NUL-terminated string, static for the
/// life of the program.
#[no_mangle]
pub extern "C" fn skpwright_version() -> *const c_char {
    static VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "\0");
    VERSION.as_ptr().cast()
}

/// The message of the most recent failed call on the calling thread, by any
/// function of the library, `skpwright_open` and `skpwright_parse`
/// included, as a NUL-terminated string. The empty string before any
/// failure. Successful calls do not clear it. The pointer is valid until
/// the calling thread's next call into the library.
#[no_mangle]
pub extern "C" fn skpwright_last_error() -> *const c_char {
    guard(EMPTY.as_ptr(), || {
        LAST_ERROR
            .try_with(|e| e.borrow().as_ptr())
            .unwrap_or(EMPTY.as_ptr())
    })
}

/// The whole model as a NUL-terminated UTF-8 JSON string, owned by `m` (valid
/// until the next call that changes `m`, or `skpwright_free`). Returns NULL if `m` is NULL, and sets the error.
///
/// # Safety
/// `m` must be NULL or a handle returned by
/// `skpwright_open`/`skpwright_parse` and not yet freed.
#[no_mangle]
pub unsafe extern "C" fn skpwright_model_json(m: *mut SkpwrightModel) -> *const c_char {
    guard(null(), || {
        let Some(handle) = m.as_mut() else {
            set_error("the model handle is NULL");
            return null();
        };
        if handle.json.is_none() {
            // to_json() never contains interior NUL (JSON escapes control chars).
            handle.json = CString::new(handle.model.to_json()).ok();
        }
        match &handle.json {
            Some(c) => c.as_ptr(),
            None => null(),
        }
    })
}

/// The concrete mesh as NUL-terminated UTF-8 JSON, owned by `m` (valid until
/// the next call that changes `m`, or `skpwright_free`): per-run vertices (meters) / edges / faces, plus the
/// composed `scene` leaves (run + row-major 4×4 world matrix + inherited
/// material slot) — everything needed to assemble the world-space model.
/// Returns NULL if `m` is NULL, and sets the error. It also returns NULL,
/// with the error set, when the mesh cannot be produced, as when a limit is
/// reached; nothing is kept then, so a later call tries again.
///
/// # Safety
/// `m` must be NULL or a handle returned by
/// `skpwright_open`/`skpwright_parse` and not yet freed.
#[no_mangle]
pub unsafe extern "C" fn skpwright_mesh_json(m: *mut SkpwrightModel) -> *const c_char {
    guard(null(), || {
        let Some(handle) = m.as_mut() else {
            set_error("the model handle is NULL");
            return null();
        };
        if handle.mesh_json.is_none() {
            match handle.model.mesh_json() {
                Ok(json) => handle.mesh_json = CString::new(json).ok(),
                Err(e) => {
                    set_library_error(&e);
                    return null();
                }
            }
        }
        match &handle.mesh_json {
            Some(c) => c.as_ptr(),
            None => null(),
        }
    })
}

/// Number of component/group definitions. 0 if `m` is NULL, which also
/// sets the error.
///
/// # Safety
/// `m` must be a valid handle or NULL.
#[no_mangle]
pub unsafe extern "C" fn skpwright_definition_count(m: *const SkpwrightModel) -> usize {
    guard(0, || match model_arg(m) {
        Some(h) => h.model.definition_count(),
        None => 0,
    })
}

/// Number of decoded geometry runs. 0 if `m` is NULL, which also sets the
/// error.
///
/// # Safety
/// `m` must be a valid handle or NULL.
#[no_mangle]
pub unsafe extern "C" fn skpwright_geometry_run_count(m: *const SkpwrightModel) -> usize {
    guard(0, || match model_arg(m) {
        Some(h) => h.model.geometry_run_count(),
        None => 0,
    })
}

/// Release a handle from `skpwright_open`/`skpwright_parse`. NULL is ignored.
///
/// # Safety
/// `m` must have come from `skpwright_open`/`skpwright_parse` and not been
/// freed already.
#[no_mangle]
pub unsafe extern "C" fn skpwright_free(m: *mut SkpwrightModel) {
    guard((), || {
        if !m.is_null() {
            drop(Box::from_raw(m));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corpus(name: &str) -> Vec<u8> {
        std::fs::read(corpus_path(&format!("2017/{name}"))).unwrap()
    }

    fn corpus_path(rel: &str) -> std::path::PathBuf {
        let mut p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.push("../../corpus");
        p.push(rel);
        p
    }

    /// A directory of its own for one test, removed when dropped. Nothing a
    /// test writes goes anywhere else.
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new(test: &str) -> TempDir {
            let dir =
                std::env::temp_dir().join(format!("skpwright-capi-{}-{test}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }

        fn join(&self, name: &str) -> std::path::PathBuf {
            self.0.join(name)
        }

        /// The names of everything in the directory.
        fn entries(&self) -> Vec<std::ffi::OsString> {
            std::fs::read_dir(&self.0)
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect()
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn cstring(s: &str) -> CString {
        CString::new(s).unwrap()
    }

    fn cpath(p: &std::path::Path) -> CString {
        cstring(p.to_str().unwrap())
    }

    /// A handle on a corpus file, parsed through the C ABI.
    fn handle(rel: &str) -> *mut SkpwrightModel {
        let data = std::fs::read(corpus_path(rel)).unwrap();
        let m = unsafe { skpwright_parse(data.as_ptr(), data.len()) };
        assert!(!m.is_null(), "{rel}");
        m
    }

    /// A handle on the box whose model every writer refuses: an edge refers
    /// to a vertex that does not exist.
    fn unwritable_model() -> *mut SkpwrightModel {
        let m = handle("2017/box.skp");
        unsafe {
            let mut raw = (*m).model.as_raw().clone();
            let run = raw
                .geometry
                .iter_mut()
                .find(|r| !r.mesh.edges.is_empty())
                .unwrap();
            run.mesh.edges[0].v0 = u32::MAX;
            (*m).model = skpwright::Model::from_raw(raw);
        }
        m
    }

    /// A copy of a string the library returned, which must not be NULL.
    fn text(p: *const c_char) -> String {
        assert!(!p.is_null());
        unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_owned()
    }

    // The two functions without arguments need no `unsafe`; the tests
    // compile whether or not they are declared with it.
    #[allow(unused_unsafe)]
    fn last_error() -> String {
        text(unsafe { skpwright_last_error() })
    }

    #[allow(unused_unsafe)]
    fn version() -> *const c_char {
        unsafe { skpwright_version() }
    }

    /// The notes of a handle, `None` for NULL.
    fn last_notes(m: *const SkpwrightModel) -> Option<String> {
        let p = unsafe { skpwright_last_notes(m) };
        (!p.is_null()).then(|| text(p))
    }

    /// The lines of the notes of a handle that has written.
    fn note_lines(m: *const SkpwrightModel) -> Vec<String> {
        last_notes(m)
            .expect("notes after a write")
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// The notes the core crate gives for a corpus file and a target.
    fn core_notes(rel: &str, target: &str) -> Vec<String> {
        let model = skpwright::Model::read(corpus_path(rel)).unwrap();
        let release: Release = target.parse().unwrap();
        note_texts(
            &model
                .to_bytes(&skpwright::WriteOptions::new().release(release))
                .unwrap()
                .notes,
        )
    }

    /// `skpwright_write_buffer` with both results preset to rubbish, so that
    /// what the call leaves in them is its own doing.
    unsafe fn write_buffer(
        m: *const SkpwrightModel,
        target: *const c_char,
    ) -> (i32, *mut u8, usize) {
        let mut out = std::ptr::NonNull::<u8>::dangling().as_ptr();
        let mut len = usize::MAX;
        let code = skpwright_write_buffer(m, target, &mut out, &mut len);
        (code, out, len)
    }

    /// The bytes of a successful `skpwright_write_buffer`, freed through the
    /// library.
    fn buffer(m: *const SkpwrightModel, target: &str) -> Vec<u8> {
        let t = cstring(target);
        unsafe {
            let (code, out, len) = write_buffer(m, t.as_ptr());
            assert_eq!(code, 0, "{target}: {}", last_error());
            assert!(!out.is_null() && len > 0 && len != usize::MAX, "{target}");
            let bytes = std::slice::from_raw_parts(out, len).to_vec();
            skpwright_buffer_free(out, len);
            bytes
        }
    }

    /// Check that `bytes` are a file of the release `name` stands for.
    fn assert_is_release(bytes: &[u8], name: &str) {
        use skpwright::{Container, Release};
        let back = skpwright::Model::parse(bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        let n: u32 = name.parse().unwrap();
        let release = Release::of_name(n).unwrap();
        let container = if release.container() == Container::Archive {
            Container::Archive
        } else {
            Container::Stream
        };
        assert_eq!(back.container(), container, "{name}");
        assert_eq!(back.release(), Some(release), "{name}");
    }

    /// Every name of a target: the 21 canonical ones.
    fn all_target_names() -> Vec<String> {
        RELEASE_NAMES
            .iter()
            .map(|n| n.to_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn release_names_are_the_names_of_all_in_order() {
        let names: Vec<&str> = RELEASE_NAMES.iter().map(|n| n.to_str().unwrap()).collect();
        let all: Vec<&str> = Release::ALL.iter().map(|r| r.name()).collect();
        assert_eq!(names, all);
    }

    /// Names that are no target, the short forms 13 to 20 included.
    const NOT_TARGETS: [&str; 22] = [
        "", "0", "2", "9", "12", "13", "14", "15", "16", "17", "18", "19", "20", "21", "27", "28",
        "99", "2008", "2012", "2028", "abc", " 2017",
    ];

    #[test]
    fn guard_maps_panic_to_error_value() {
        let r: i32 = guard(2, || panic!("provoked"));
        assert_eq!(r, 2);
        let p: *mut SkpwrightModel = guard(std::ptr::null_mut(), || panic!("provoked"));
        assert!(p.is_null());
        assert_eq!(guard(2, || 0), 0);
    }

    #[test]
    fn hostile_input_never_unwinds() {
        // Truncated and garbled buffers return NULL or a handle, never unwind.
        let data = corpus("box.skp");
        for n in [0usize, 1, 7, 80, 200, data.len() / 2] {
            unsafe {
                let m = skpwright_parse(data.as_ptr(), n);
                skpwright_free(m);
            }
        }
    }

    #[test]
    fn ffi_roundtrip() {
        let data = corpus("box.skp");
        unsafe {
            let m = skpwright_parse(data.as_ptr(), data.len());
            assert!(!m.is_null());
            let json = skpwright_model_json(m);
            assert!(!json.is_null());
            let s = CStr::from_ptr(json).to_str().unwrap();
            assert!(s.contains("\"version\""));
            assert!(s.contains("{17.3.116}"));
            // §4s continuous walk: box.skp's model is the default template's
            // figure definition (1, with its own run) + the drawn cube's
            // ROOT run — the old 0/1 came from the byte-scan fallback.
            assert_eq!(skpwright_definition_count(m), 1);
            assert_eq!(skpwright_geometry_run_count(m), 2);
            // Phase 6.3: the mesh surface — the drawn cube's 8 vertices
            // arrive through the C ABI.
            let mesh = skpwright_mesh_json(m);
            assert!(!mesh.is_null());
            let s = CStr::from_ptr(mesh).to_str().unwrap();
            assert!(s.contains("\"vertices_m\"") && s.contains("\"scene\""));
            // Writing as a release: each name writes a file of that release
            // (2021 to 2027 an archive of that year's row), and a number
            // that names none, the short forms 13 to 20 included, is refused.
            let dir = TempDir::new("roundtrip");
            for release in (3..=8).chain(2013..=2027) {
                let out = dir.join(&format!("box-{release}.skp"));
                let c = cpath(&out);
                assert_eq!(
                    skpwright_write_release(m, c.as_ptr(), release),
                    0,
                    "{release}"
                );
                assert_is_release(&std::fs::read(&out).unwrap(), &release.to_string());
            }
            let x = dir.join("x.skp");
            let c = cpath(&x);
            for release in [
                0,
                2,
                9,
                12,
                13,
                17,
                20,
                21,
                27,
                28,
                99,
                2003,
                2008,
                2012,
                2028,
                u32::MAX,
            ] {
                assert_eq!(
                    skpwright_write_release(m, c.as_ptr(), release),
                    3,
                    "{release}"
                );
            }
            assert!(!x.exists());
            assert_eq!(skpwright_write_release(m, std::ptr::null(), 2016), 1);
            assert_eq!(
                skpwright_write_release(std::ptr::null(), c.as_ptr(), 2016),
                1
            );
            // The other additions, on the same handle.
            assert_eq!(text(skpwright_source(m)), "2017");
            let target = cstring("2027");
            let out = dir.join("target.skp");
            let path = cpath(&out);
            assert_eq!(skpwright_write_target(m, path.as_ptr(), target.as_ptr()), 0);
            assert_is_release(&std::fs::read(&out).unwrap(), "2027");
            assert_is_release(&buffer(m, "2021"), "2021");
            assert!(last_notes(m).is_some());
            skpwright_free(m);

            // NULL-safety
            assert!(skpwright_model_json(std::ptr::null_mut()).is_null());
            assert_eq!(skpwright_definition_count(std::ptr::null()), 0);
            skpwright_free(std::ptr::null_mut());
        }
    }

    #[test]
    fn version_is_the_crate_version() {
        let p = version();
        assert_eq!(text(p), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn write_target_writes_every_name() {
        let dir = TempDir::new("target-names");
        let m = handle("2017/box.skp");
        for name in all_target_names() {
            let out = dir.join(&format!("box-{name}.skp"));
            let (path, target) = (cpath(&out), cstring(&name));
            let code = unsafe { skpwright_write_target(m, path.as_ptr(), target.as_ptr()) };
            assert_eq!(code, 0, "{name}: {}", last_error());
            assert_is_release(&std::fs::read(&out).unwrap(), &name);
        }
        unsafe { skpwright_free(m) };
    }

    #[test]
    fn write_target_return_codes() {
        let dir = TempDir::new("target-codes");
        let m = handle("2017/box.skp");
        let out = dir.join("x.skp");
        let path = cpath(&out);
        let target = cstring("2017");
        unsafe {
            // 1: each NULL argument, and a path that is not UTF-8.
            let null = std::ptr::null();
            assert_eq!(
                skpwright_write_target(std::ptr::null(), path.as_ptr(), target.as_ptr()),
                1
            );
            assert_eq!(skpwright_write_target(m, null, target.as_ptr()), 1);
            assert_eq!(skpwright_write_target(m, path.as_ptr(), null), 1);
            let mut bytes = dir.0.to_str().unwrap().as_bytes().to_vec();
            bytes.extend_from_slice(b"/\xff\xfe.skp");
            let not_utf8 = CString::new(bytes).unwrap();
            assert_eq!(
                skpwright_write_target(m, not_utf8.as_ptr(), target.as_ptr()),
                1
            );
            // 3: a target name that is not one, bytes that are not UTF-8
            // included.
            for name in NOT_TARGETS {
                let t = cstring(name);
                assert_eq!(
                    skpwright_write_target(m, path.as_ptr(), t.as_ptr()),
                    3,
                    "{name:?}"
                );
            }
            let t = CString::new(&b"\xff\xfe"[..]).unwrap();
            assert_eq!(skpwright_write_target(m, path.as_ptr(), t.as_ptr()), 3);
            assert!(dir.entries().is_empty(), "{:?}", dir.entries());
            // 2: a path that cannot be written, for either container.
            let unwritable = cpath(&dir.join("absent/x.skp"));
            for name in ["2017", "2027"] {
                let t = cstring(name);
                assert_eq!(
                    skpwright_write_target(m, unwritable.as_ptr(), t.as_ptr()),
                    2,
                    "{name}"
                );
            }
            skpwright_free(m);
        }
    }

    #[test]
    fn a_model_that_cannot_be_written_returns_2() {
        let dir = TempDir::new("model-error");
        let m = unwritable_model();
        let path = cpath(&dir.join("x.skp"));
        unsafe {
            assert_eq!(skpwright_write(m, path.as_ptr()), 2);
            for release in [2017, 2027] {
                assert_eq!(skpwright_write_release(m, path.as_ptr(), release), 2);
                let t = cstring(&release.to_string());
                assert_eq!(skpwright_write_target(m, path.as_ptr(), t.as_ptr()), 2);
                let (code, out, len) = write_buffer(m, t.as_ptr());
                assert_eq!(code, 2, "{release}");
                assert!(out.is_null());
                assert_eq!(len, 0);
            }
            // None of them was a successful write.
            assert_eq!(last_notes(m), None);
            skpwright_free(m);
        }
    }

    #[test]
    fn write_buffer_writes_every_name() {
        let m = handle("2017/box.skp");
        for name in all_target_names() {
            assert_is_release(&buffer(m, &name), &name);
        }
        unsafe { skpwright_free(m) };
    }

    #[test]
    fn write_buffer_outlives_the_handle() {
        let m = handle("2017/box.skp");
        let target = cstring("2017");
        unsafe {
            let (code, out, len) = write_buffer(m, target.as_ptr());
            assert_eq!(code, 0);
            // A second buffer does not disturb the first, and neither
            // belongs to the handle.
            let _ = buffer(m, "8");
            skpwright_free(m);
            assert_is_release(std::slice::from_raw_parts(out, len), "2017");
            skpwright_buffer_free(out, len);
        }
    }

    #[test]
    fn write_buffer_failures_clear_the_results() {
        let m = handle("2017/box.skp");
        let target = cstring("2017");
        unsafe {
            for (model, t) in [
                (std::ptr::null(), target.as_ptr()),
                (m as *const SkpwrightModel, std::ptr::null()),
            ] {
                let (code, out, len) = write_buffer(model, t);
                assert_eq!(code, 1);
                assert!(out.is_null());
                assert_eq!(len, 0);
            }
            // NULL for one of the two results: the other is still cleared.
            let mut len = usize::MAX;
            assert_eq!(
                skpwright_write_buffer(m, target.as_ptr(), std::ptr::null_mut(), &mut len),
                1
            );
            assert_eq!(len, 0);
            let mut out = std::ptr::NonNull::<u8>::dangling().as_ptr();
            assert_eq!(
                skpwright_write_buffer(m, target.as_ptr(), &mut out, std::ptr::null_mut()),
                1
            );
            assert!(out.is_null());
            assert_eq!(
                skpwright_write_buffer(
                    m,
                    target.as_ptr(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut()
                ),
                1
            );
            let not_utf8 = CString::new(&b"\xff\xfe"[..]).unwrap();
            let bad = NOT_TARGETS.map(cstring);
            for t in bad.iter().chain([&not_utf8]) {
                let (code, out, len) = write_buffer(m, t.as_ptr());
                assert_eq!(code, 3, "{t:?}");
                assert!(out.is_null());
                assert_eq!(len, 0);
            }
            // A model error (2) is in a_model_that_cannot_be_written_returns_2.
            skpwright_free(m);
        }
    }

    #[test]
    fn buffer_free_of_nothing_does_nothing() {
        unsafe {
            skpwright_buffer_free(std::ptr::null_mut(), 0);
            skpwright_buffer_free(std::ptr::null_mut(), 0);
        }
    }

    #[test]
    fn source_names_the_release_the_file_came_from() {
        for (rel, name) in [
            ("3/box.skp", "3"),
            ("8/box.skp", "8"),
            ("2013/box.skp", "2013"),
            ("2017/box.skp", "2017"),
            ("2020/box.skp", "2020"),
            ("2026/box.skp", "2026"),
            ("2027/f-hatch-pattern.skp", "2027"),
        ] {
            let m = handle(rel);
            unsafe {
                let p = skpwright_source(m);
                assert_eq!(text(p), name, "{rel}");
                // A static string: it does not go with the handle.
                skpwright_free(m);
                assert_eq!(text(p), name, "{rel}");
            }
        }
    }

    #[test]
    fn source_is_null_without_a_release() {
        let m = handle("2017/box.skp");
        unsafe {
            let mut raw = (*m).model.as_raw().clone();
            raw.version = "{99.0.0}".into();
            (*m).model = skpwright::Model::from_raw(raw);
            assert!((*m).model.release().is_none());
            assert!(skpwright_source(m).is_null());
            assert!(skpwright_source(std::ptr::null()).is_null());
            skpwright_free(m);
        }
    }

    #[test]
    fn last_notes_follow_all_four_write_functions() {
        const BOX: &str = "2017/box.skp";
        let dir = TempDir::new("notes");
        let path = cpath(&dir.join("x.skp"));
        // Release 8 drops something from the box; 2017 drops nothing. Each
        // write below therefore changes what the one before it left.
        let some = core_notes(BOX, "8");
        assert!(!some.is_empty());
        assert!(core_notes(BOX, "2017").is_empty());
        let by_content = skpwright::Model::read(corpus_path(BOX))
            .unwrap()
            .as_raw()
            .to_archive(skpwright::unstable::ArchiveTarget::ByContent)
            .unwrap()
            .1;
        assert!(by_content.is_empty());
        let m = handle(BOX);
        let (eight, seventeen) = (cstring("8"), cstring("2017"));
        unsafe {
            assert!(skpwright_last_notes(std::ptr::null()).is_null());
            assert_eq!(last_notes(m), None);

            assert_eq!(skpwright_write_release(m, path.as_ptr(), 8), 0);
            assert_eq!(note_lines(m), some);
            assert_eq!(skpwright_write(m, path.as_ptr()), 0);
            assert_eq!(last_notes(m).as_deref(), Some(""));

            assert_eq!(skpwright_write_target(m, path.as_ptr(), eight.as_ptr()), 0);
            assert_eq!(note_lines(m), some);
            assert_eq!(skpwright_write_release(m, path.as_ptr(), 2017), 0);
            assert_eq!(last_notes(m).as_deref(), Some(""));

            let _ = buffer(m, "8");
            assert_eq!(note_lines(m), some);
            assert_eq!(
                skpwright_write_target(m, path.as_ptr(), seventeen.as_ptr()),
                0
            );
            assert_eq!(last_notes(m).as_deref(), Some(""));

            let _ = buffer(m, "8");
            let _ = buffer(m, "2017");
            assert_eq!(last_notes(m).as_deref(), Some(""));
            skpwright_free(m);
        }
    }

    #[test]
    fn last_notes_are_one_per_line() {
        const HATCH: &str = "2027/f-hatch-pattern.skp";
        let dir = TempDir::new("note-lines");
        let path = cpath(&dir.join("x.skp"));
        let mut most = 0;
        for name in ["3", "8", "2016", "2017", "2026", "2027"] {
            let expected = core_notes(HATCH, name);
            most = most.max(expected.len());
            let m = handle(HATCH);
            let target = cstring(name);
            unsafe {
                assert_eq!(
                    skpwright_write_target(m, path.as_ptr(), target.as_ptr()),
                    0,
                    "{name}"
                );
                assert_eq!(note_lines(m), expected, "{name}");
                assert_eq!(
                    last_notes(m).unwrap().is_empty(),
                    expected.is_empty(),
                    "{name}"
                );
                let _ = buffer(m, name);
                assert_eq!(note_lines(m), expected, "{name}");
                skpwright_free(m);
            }
        }
        // The case of several lines is among those above.
        assert!(most >= 2);
    }

    #[test]
    fn last_notes_change_only_on_a_successful_write_through_the_handle() {
        let dir = TempDir::new("notes-failures");
        let path = cpath(&dir.join("x.skp"));
        let unwritable = cpath(&dir.join("absent/x.skp"));
        let m = handle("2017/box.skp");
        let other = handle("2017/box.skp");
        let (eight, bad) = (cstring("8"), cstring("2012"));
        let fail_every_way = |m: *const SkpwrightModel| unsafe {
            let null = std::ptr::null();
            assert_eq!(skpwright_write(m, null), 1);
            assert_eq!(skpwright_write(m, unwritable.as_ptr()), 2);
            assert_eq!(skpwright_write_release(m, null, 2017), 1);
            assert_eq!(skpwright_write_release(m, unwritable.as_ptr(), 2017), 2);
            assert_eq!(skpwright_write_release(m, path.as_ptr(), 2012), 3);
            assert_eq!(skpwright_write_target(m, null, eight.as_ptr()), 1);
            assert_eq!(
                skpwright_write_target(m, unwritable.as_ptr(), eight.as_ptr()),
                2
            );
            assert_eq!(skpwright_write_target(m, path.as_ptr(), bad.as_ptr()), 3);
            assert_eq!(write_buffer(m, null).0, 1);
            assert_eq!(write_buffer(m, bad.as_ptr()).0, 3);
        };
        unsafe {
            fail_every_way(m);
            assert_eq!(last_notes(m), None);
            assert_eq!(skpwright_write_release(m, path.as_ptr(), 8), 0);
            let notes = last_notes(m).unwrap();
            assert!(!notes.is_empty());
            fail_every_way(m);
            assert_eq!(last_notes(m), Some(notes.clone()));
            // Each handle has its own.
            assert_eq!(last_notes(other), None);
            assert_eq!(skpwright_write_release(other, path.as_ptr(), 2017), 0);
            assert_eq!(last_notes(other).as_deref(), Some(""));
            assert_eq!(last_notes(m), Some(notes));
            skpwright_free(other);
            skpwright_free(m);
        }
    }

    /// Run `fail` on a thread that has made no failing call: the error
    /// message is empty before it and not empty after it.
    fn assert_sets_last_error(what: &str, fail: impl FnOnce() + Send) {
        std::thread::scope(|s| {
            s.spawn(|| {
                assert_eq!(last_error(), "", "{what}: before");
                fail();
                assert!(!last_error().is_empty(), "{what}: no message");
            })
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e));
        });
    }

    #[test]
    fn last_error_is_set_by_open_and_parse() {
        let dir = TempDir::new("error-open");
        let missing = cpath(&dir.join("missing.skp"));
        let garbage = dir.join("garbage.skp");
        std::fs::write(&garbage, b"not a SketchUp file").unwrap();
        let garbage = cpath(&garbage);
        let not_utf8 = CString::new(&b"/\xff\xfe.skp"[..]).unwrap();
        for (what, path) in [
            ("open(NULL)", None),
            ("open(not UTF-8)", Some(&not_utf8)),
            ("open(missing)", Some(&missing)),
            ("open(garbage)", Some(&garbage)),
        ] {
            assert_sets_last_error(what, || unsafe {
                let path = path.map_or(std::ptr::null(), |p| p.as_ptr());
                assert!(skpwright_open(path).is_null());
            });
        }
        assert_sets_last_error("parse(NULL)", || unsafe {
            assert!(skpwright_parse(std::ptr::null(), 0).is_null());
        });
        assert_sets_last_error("parse(garbage)", || unsafe {
            let data = b"not a SketchUp file";
            assert!(skpwright_parse(data.as_ptr(), data.len()).is_null());
        });
    }

    #[test]
    fn last_error_is_set_by_the_accessors_given_null() {
        assert_sets_last_error("model_json(NULL)", || unsafe {
            assert!(skpwright_model_json(std::ptr::null_mut()).is_null());
        });
        assert_sets_last_error("mesh_json(NULL)", || unsafe {
            assert!(skpwright_mesh_json(std::ptr::null_mut()).is_null());
        });
    }

    #[test]
    fn last_error_is_set_by_every_failing_write() {
        let dir = TempDir::new("error-write");
        let path = cpath(&dir.join("x.skp"));
        let unwritable = cpath(&dir.join("absent/x.skp"));
        let not_utf8 = CString::new(&b"/\xff\xfe.skp"[..]).unwrap();
        let (good, bad) = (cstring("2017"), cstring("2012"));
        let (path, unwritable) = (path.as_c_str(), unwritable.as_c_str());
        let (not_utf8, good, bad) = (not_utf8.as_c_str(), good.as_c_str(), bad.as_c_str());

        /// One failing call on a good handle, and its return code.
        type Call<'a> = (
            &'a str,
            i32,
            Box<dyn Fn(*const SkpwrightModel) -> i32 + Send + 'a>,
        );
        let null = || std::ptr::null::<c_char>();
        let calls: Vec<Call> = unsafe {
            vec![
                (
                    "write: NULL handle",
                    1,
                    Box::new(move |_| skpwright_write(std::ptr::null(), path.as_ptr())),
                ),
                (
                    "write: NULL path",
                    1,
                    Box::new(move |m| skpwright_write(m, null())),
                ),
                (
                    "write: path not UTF-8",
                    1,
                    Box::new(move |m| skpwright_write(m, not_utf8.as_ptr())),
                ),
                (
                    "write: unwritable",
                    2,
                    Box::new(move |m| skpwright_write(m, unwritable.as_ptr())),
                ),
                (
                    "write_release: NULL handle",
                    1,
                    Box::new(move |_| {
                        skpwright_write_release(std::ptr::null(), path.as_ptr(), 2017)
                    }),
                ),
                (
                    "write_release: NULL path",
                    1,
                    Box::new(move |m| skpwright_write_release(m, null(), 2017)),
                ),
                (
                    "write_release: path not UTF-8",
                    1,
                    Box::new(move |m| skpwright_write_release(m, not_utf8.as_ptr(), 2017)),
                ),
                (
                    "write_release: unwritable",
                    2,
                    Box::new(move |m| skpwright_write_release(m, unwritable.as_ptr(), 2017)),
                ),
                (
                    "write_release: no such release",
                    3,
                    Box::new(move |m| skpwright_write_release(m, path.as_ptr(), 2012)),
                ),
                (
                    "write_target: NULL handle",
                    1,
                    Box::new(move |_| {
                        skpwright_write_target(std::ptr::null(), path.as_ptr(), good.as_ptr())
                    }),
                ),
                (
                    "write_target: NULL path",
                    1,
                    Box::new(move |m| skpwright_write_target(m, null(), good.as_ptr())),
                ),
                (
                    "write_target: NULL target",
                    1,
                    Box::new(move |m| skpwright_write_target(m, path.as_ptr(), null())),
                ),
                (
                    "write_target: path not UTF-8",
                    1,
                    Box::new(move |m| skpwright_write_target(m, not_utf8.as_ptr(), good.as_ptr())),
                ),
                (
                    "write_target: unwritable",
                    2,
                    Box::new(move |m| {
                        skpwright_write_target(m, unwritable.as_ptr(), good.as_ptr())
                    }),
                ),
                (
                    "write_target: no such target",
                    3,
                    Box::new(move |m| skpwright_write_target(m, path.as_ptr(), bad.as_ptr())),
                ),
                (
                    "write_buffer: NULL handle",
                    1,
                    Box::new(move |_| write_buffer(std::ptr::null(), good.as_ptr()).0),
                ),
                (
                    "write_buffer: NULL target",
                    1,
                    Box::new(move |m| write_buffer(m, null()).0),
                ),
                (
                    "write_buffer: NULL out",
                    1,
                    Box::new(move |m| {
                        let mut len = 0;
                        skpwright_write_buffer(m, good.as_ptr(), std::ptr::null_mut(), &mut len)
                    }),
                ),
                (
                    "write_buffer: NULL len",
                    1,
                    Box::new(move |m| {
                        let mut out = std::ptr::null_mut();
                        skpwright_write_buffer(m, good.as_ptr(), &mut out, std::ptr::null_mut())
                    }),
                ),
                (
                    "write_buffer: no such target",
                    3,
                    Box::new(move |m| write_buffer(m, bad.as_ptr()).0),
                ),
            ]
        };
        for (what, code, call) in calls {
            assert_sets_last_error(what, move || {
                let m = handle("2017/box.skp");
                assert_eq!(call(m), code, "{what}");
                unsafe { skpwright_free(m) };
            });
        }
        for (what, which) in [
            ("write: model error", 0),
            ("write_release: model error", 1),
            ("write_target: model error", 2),
            ("write_buffer: model error", 3),
        ] {
            assert_sets_last_error(what, move || unsafe {
                let m = unwritable_model();
                let code = match which {
                    0 => skpwright_write(m, path.as_ptr()),
                    1 => skpwright_write_release(m, path.as_ptr(), 2017),
                    2 => skpwright_write_target(m, path.as_ptr(), good.as_ptr()),
                    _ => write_buffer(m, good.as_ptr()).0,
                };
                assert_eq!(code, 2, "{what}");
                skpwright_free(m);
            });
        }
    }

    #[test]
    fn last_error_is_the_most_recent_failure_and_carries_the_library_message() {
        let data = b"not a SketchUp file";
        let parse_error = skpwright::Model::parse(data).unwrap_err().to_string();
        let dir = TempDir::new("error-recent");
        let missing = cpath(&dir.join("missing.skp"));
        let path = cpath(&dir.join("x.skp"));
        std::thread::scope(|s| {
            s.spawn(|| unsafe {
                assert!(skpwright_parse(data.as_ptr(), data.len()).is_null());
                let first = last_error();
                assert!(first.contains(&parse_error), "{first:?}");

                // Successful calls leave the message of the last failure.
                let m = handle("2017/box.skp");
                assert!(!skpwright_model_json(m).is_null());
                assert!(!skpwright_source(m).is_null());
                assert!(!version().is_null());
                assert_eq!(skpwright_write_release(m, path.as_ptr(), 2017), 0);
                let _ = buffer(m, "2027");
                assert!(!skpwright_last_notes(m).is_null());
                skpwright_buffer_free(std::ptr::null_mut(), 0);
                skpwright_free(m);
                skpwright_free(std::ptr::null_mut());
                assert_eq!(last_error(), first);
                // Reading the message does not clear it.
                assert_eq!(last_error(), first);

                // A later failure replaces it.
                assert!(skpwright_open(missing.as_ptr()).is_null());
                let second = last_error();
                assert!(!second.is_empty());
                assert_ne!(second, first);

                let m = unwritable_model();
                let library = (*m)
                    .model
                    .to_bytes(&skpwright::WriteOptions::new().release(skpwright::Release::R2017))
                    .unwrap_err()
                    .to_string();
                let target = cstring("2017");
                assert_eq!(write_buffer(m, target.as_ptr()).0, 2);
                let third = last_error();
                assert!(third.contains(&library), "{third:?}");
                skpwright_free(m);
            })
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e));
        });
    }

    #[test]
    fn last_error_is_per_thread() {
        use std::sync::mpsc::channel;
        let (to_other, from_main) = channel::<()>();
        let (to_main, from_other) = channel::<()>();
        std::thread::scope(|s| {
            s.spawn(move || unsafe {
                let data = b"not a SketchUp file";
                assert!(skpwright_parse(data.as_ptr(), data.len()).is_null());
                let mine = last_error();
                to_main.send(()).unwrap();
                from_main.recv().unwrap();
                // The other thread has failed since.
                assert_eq!(last_error(), mine);
            });
            s.spawn(move || unsafe {
                from_other.recv().unwrap();
                assert_eq!(last_error(), "");
                assert!(skpwright_open(std::ptr::null()).is_null());
                assert!(!last_error().is_empty());
                to_other.send(()).unwrap();
            });
        });
    }

    #[test]
    fn write_is_target_2027_and_target_2026_is_revision_17() {
        use skpwright::unstable::Revision;
        use skpwright::Model;
        let dir = TempDir::new("write-unchanged");
        let (default, as_2027, as_2026) = (
            dir.join("write.skp"),
            dir.join("2027.skp"),
            dir.join("2026.skp"),
        );
        let (a, b, c) = (cpath(&default), cpath(&as_2027), cpath(&as_2026));
        let (t2027, t2026) = (cstring("2027"), cstring("2026"));
        for rel in ["2017/box.skp", "2027/f-hatch-pattern.skp"] {
            let m = handle(rel);
            unsafe {
                assert_eq!(skpwright_write(m, a.as_ptr()), 0, "{rel}");
                assert_eq!(skpwright_write_target(m, b.as_ptr(), t2027.as_ptr()), 0);
                assert_eq!(skpwright_write_target(m, c.as_ptr(), t2026.as_ptr()), 0);
                skpwright_free(m);
            }
            let written = Model::read(&default).unwrap();
            assert_eq!(written.release(), Some(skpwright::Release::R2027), "{rel}");
            assert_eq!(written.revision(), Some(Revision::R18.number()), "{rel}");
            let target = Model::read(&as_2027).unwrap();
            assert_eq!(written.version(), target.version(), "{rel}: write is 2027");
            assert_eq!(written.revision(), target.revision(), "{rel}");
            let written = Model::read(&as_2026).unwrap();
            assert_eq!(written.revision(), Some(Revision::R17.number()), "{rel}");
        }
    }
}

#[cfg(test)]
mod hostile_tests {
    //! Every file of the hostile set and five corpus files, each with 200
    //! mutations from a fixed generator, through the C functions. A call that
    //! ends in a caught panic fails the test (design D15).
    use super::*;
    use std::ffi::{CStr, CString};

    /// A xorshift generator; a fixed seed per input keeps every run the same.
    struct Xorshift(u64);

    impl Xorshift {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
    }

    /// The base inputs: the hostile set, then five corpus files.
    fn inputs() -> Vec<Vec<u8>> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut paths: Vec<std::path::PathBuf> =
            std::fs::read_dir(root.join("../skpwright/tests/data/hostile"))
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
        paths.sort();
        for f in [
            "2017/box.skp",
            "2017/curve.skp",
            "2017/instance-scaled.skp",
            "2026/box.skp",
            "2026/curve.skp",
        ] {
            paths.push(root.join("../../corpus").join(f));
        }
        paths.iter().map(|p| std::fs::read(p).unwrap()).collect()
    }

    /// A copy of `base` with one to four bytes replaced.
    fn mutate(base: &[u8], rng: &mut Xorshift) -> Vec<u8> {
        let mut data = base.to_vec();
        if !data.is_empty() {
            for _ in 0..1 + rng.next() % 4 {
                let at = (rng.next() % data.len() as u64) as usize;
                data[at] = rng.next() as u8;
            }
        }
        data
    }

    /// Fails if the last error is the one a caught panic sets.
    fn no_panic(what: &str) {
        let e = unsafe { CStr::from_ptr(skpwright_last_error()) }.to_string_lossy();
        assert!(
            !e.contains("panic caught at the C ABI boundary"),
            "{what}: {e}"
        );
    }

    #[test]
    fn mutated_inputs_do_not_panic_at_the_c_boundary() {
        let target = CString::new("2027").unwrap();
        for (index, base) in inputs().iter().enumerate() {
            let mut rng = Xorshift(0x9E37_79B9_7F4A_7C15 ^ (index as u64 + 1));
            let mut cases = vec![base.clone()];
            cases.extend((0..200).map(|_| mutate(base, &mut rng)));
            for data in &cases {
                unsafe {
                    let m = skpwright_parse(data.as_ptr(), data.len());
                    if m.is_null() {
                        no_panic("parse");
                        continue;
                    }
                    let _ = skpwright_model_json(m);
                    no_panic("model_json");
                    let _ = skpwright_mesh_json(m);
                    no_panic("mesh_json");
                    let _ = skpwright_definition_count(m);
                    no_panic("definition_count");
                    let _ = skpwright_geometry_run_count(m);
                    no_panic("geometry_run_count");
                    let (mut out, mut len) = (std::ptr::null_mut(), 0usize);
                    let _ = skpwright_write_buffer(m, target.as_ptr(), &mut out, &mut len);
                    no_panic("write_buffer");
                    if !out.is_null() {
                        skpwright_buffer_free(out, len);
                    }
                    skpwright_free(m);
                    no_panic("free");
                }
            }
        }
    }
}

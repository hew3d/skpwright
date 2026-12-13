//! C ABI over the `skpwright` core crate. This is a thin binding layer — no
//! decoding or encoding logic lives here. See `include/skpwright.h` for the C header.
//!
//! Lifecycle: `skpwright_open`/`skpwright_parse` return an opaque handle; query
//! it with the accessors; release it with `skpwright_free`. Returned strings
//! are owned by the handle and valid until `skpwright_free`.

use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Run `f`, mapping a panic to `on_panic` so no unwind crosses the FFI
/// boundary. The panic message is the Rust panic hook's output on stderr;
/// the caller sees the same value the function returns for any failure.
fn guard<T>(on_panic: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        // A failed write to stderr must not panic again here.
        let _ = std::io::Write::write_all(
            &mut std::io::stderr(),
            b"skpwright: internal error (panic caught at the C ABI boundary)\n",
        );
        on_panic
    })
}

/// Opaque handle: the parsed model plus a cache for the JSON string so the
/// pointer returned by `skpwright_model_json` stays valid until
/// `skpwright_free`.
pub struct SkpwrightModel {
    model: skpwright::Model,
    json: Option<CString>,
    mesh_json: Option<CString>,
}

/// Parse a `.skp` from a filesystem path (NUL-terminated UTF-8).
/// Returns NULL on error (bad path, unreadable file, malformed `.skp`).
///
/// # Safety
/// `path` must be a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn skpwright_open(path: *const c_char) -> *mut SkpwrightModel {
    guard(std::ptr::null_mut(), || {
        if path.is_null() {
            return std::ptr::null_mut();
        }
        let path = match CStr::from_ptr(path).to_str() {
            Ok(s) => s,
            Err(_) => return std::ptr::null_mut(),
        };
        match skpwright::Model::read(path) {
            Ok(model) => Box::into_raw(Box::new(SkpwrightModel {
                model,
                json: None,
                mesh_json: None,
            })),
            Err(_) => std::ptr::null_mut(),
        }
    })
}

/// Parse a `.skp` from an in-memory buffer. Returns NULL on error.
///
/// # Safety
/// `data` must point to at least `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn skpwright_parse(data: *const u8, len: usize) -> *mut SkpwrightModel {
    guard(std::ptr::null_mut(), || {
        if data.is_null() {
            return std::ptr::null_mut();
        }
        let bytes = std::slice::from_raw_parts(data, len);
        match skpwright::Model::parse(bytes) {
            Ok(model) => Box::into_raw(Box::new(SkpwrightModel {
                model,
                json: None,
                mesh_json: None,
            })),
            Err(_) => std::ptr::null_mut(),
        }
    })
}

/// Write the model as a SketchUp 2026 `.skp` file at `path`
/// (NUL-terminated UTF-8), the format current SketchUp saves, by content:
/// the lowest revision that holds the model, and never lower than the
/// revision the model was read with. A model read from a file of any
/// other release is converted.
/// Returns 0 on success, nonzero on error (bad path, unwritable file).
///
/// # Safety
/// `m` must be a handle returned by `skpwright_open`/`skpwright_parse` and not
/// yet freed; `path` must be a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn skpwright_write(m: *const SkpwrightModel, path: *const c_char) -> i32 {
    guard(2, || {
        let (Some(handle), false) = (m.as_ref(), path.is_null()) else {
            return 1;
        };
        let Ok(path) = CStr::from_ptr(path).to_str() else {
            return 1;
        };
        match handle.model.write(path) {
            Ok(()) => 0,
            Err(_) => 2,
        }
    })
}

/// Write the model as a `.skp` file of a SketchUp release at `path`
/// (NUL-terminated UTF-8). `release` is a year: 2013 to 2020 for a file of
/// the stream container, or 2021 to 2027 for a file of the 2026 container,
/// which writes that year's row (the label and revision SketchUp of that
/// year saves, with what the row does not hold left out). A stream release
/// may also be given by the number its version string goes by (3 to 8, 13
/// to 20). 2017 gives the file SketchUp 2017 and every later release open.
/// Any other value, 2012, 2028 and the numbers 21 to 27 included, is
/// refused. Returns 0 on success, 1 for a NULL argument or a path that is
/// not UTF-8, 3 for a release that is not written, 2 for any other error
/// (unwritable file, a model that cannot be written).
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
        let (Some(handle), false) = (m.as_ref(), path.is_null()) else {
            return 1;
        };
        let Ok(path) = CStr::from_ptr(path).to_str() else {
            return 1;
        };
        let Some(release) = skpwright::Release::of_name(release)
            .filter(|r| r.grammar() || r.container() == skpwright::Container::Zip)
        else {
            return 3;
        };
        match handle.model.write_as(path, release) {
            Ok(_) => 0,
            Err(_) => 2,
        }
    })
}

/// The whole model as a NUL-terminated UTF-8 JSON string, owned by `m` (valid
/// until `skpwright_free`). Returns NULL if `m` is NULL.
///
/// # Safety
/// `m` must be a handle returned by `skpwright_open`/`skpwright_parse` and not
/// yet freed.
#[no_mangle]
pub unsafe extern "C" fn skpwright_model_json(m: *mut SkpwrightModel) -> *const c_char {
    guard(std::ptr::null(), || {
        let handle = match m.as_mut() {
            Some(h) => h,
            None => return std::ptr::null(),
        };
        if handle.json.is_none() {
            // to_json() never contains interior NUL (JSON escapes control chars).
            handle.json = CString::new(handle.model.to_json()).ok();
        }
        match &handle.json {
            Some(c) => c.as_ptr(),
            None => std::ptr::null(),
        }
    })
}

/// The concrete mesh as NUL-terminated UTF-8 JSON, owned by `m` (valid until
/// `skpwright_free`): per-run vertices (metres) / edges / faces, plus the
/// composed `scene` leaves (run + row-major 4×4 world matrix + inherited
/// material slot) — everything needed to assemble the world-space model.
/// Returns NULL if `m` is NULL.
///
/// # Safety
/// `m` must be a handle returned by `skpwright_open`/`skpwright_parse` and not
/// yet freed.
#[no_mangle]
pub unsafe extern "C" fn skpwright_mesh_json(m: *mut SkpwrightModel) -> *const c_char {
    guard(std::ptr::null(), || {
        let handle = match m.as_mut() {
            Some(h) => h,
            None => return std::ptr::null(),
        };
        if handle.mesh_json.is_none() {
            handle.mesh_json = CString::new(handle.model.mesh_json()).ok();
        }
        match &handle.mesh_json {
            Some(c) => c.as_ptr(),
            None => std::ptr::null(),
        }
    })
}

/// Number of component/group definitions. 0 if `m` is NULL.
///
/// # Safety
/// `m` must be a valid handle or NULL.
#[no_mangle]
pub unsafe extern "C" fn skpwright_definition_count(m: *const SkpwrightModel) -> usize {
    guard(0, || match m.as_ref() {
        Some(h) => h.model.definitions.len(),
        None => 0,
    })
}

/// Number of decoded geometry runs. 0 if `m` is NULL.
///
/// # Safety
/// `m` must be a valid handle or NULL.
#[no_mangle]
pub unsafe extern "C" fn skpwright_geometry_run_count(m: *const SkpwrightModel) -> usize {
    guard(0, || match m.as_ref() {
        Some(h) => h.model.geometry.len(),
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
        let mut p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.push("../../corpus/2017");
        p.push(name);
        std::fs::read(p).unwrap()
    }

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
            // Writing as a release: 2016 and 2015 read back as 2016 and
            // 2015, and a release that is not written is refused.
            let dir = std::env::temp_dir().join(format!("skpwright-capi-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            for (year, version) in [(2016, "{16."), (2015, "{15."), (2017, "{17.")] {
                let out = dir.join(format!("box-{year}.skp"));
                let c = std::ffi::CString::new(out.to_str().unwrap()).unwrap();
                assert_eq!(skpwright_write_release(m, c.as_ptr(), year), 0, "{year}");
                let back = skpwright::Model::read(&out).unwrap();
                assert!(back.version.starts_with(version), "{}", back.version);
            }
            let c = std::ffi::CString::new(dir.join("x.skp").to_str().unwrap()).unwrap();
            assert_eq!(skpwright_write_release(m, c.as_ptr(), 2012), 3);
            assert_eq!(skpwright_write_release(m, c.as_ptr(), 2008), 3);
            assert_eq!(skpwright_write_release(m, c.as_ptr(), 2003), 3);
            assert_eq!(skpwright_write_release(m, c.as_ptr(), 2028), 3);
            assert_eq!(skpwright_write_release(m, c.as_ptr(), 21), 3);
            assert_eq!(skpwright_write_release(m, c.as_ptr(), 27), 3);
            assert_eq!(skpwright_write_release(m, c.as_ptr(), 99), 3);
            // The years of the archive container write that release's row.
            for (year, version) in [
                (2021, "{21.1.332}"),
                (2023, "{23.1.315}"),
                (2027, "{27.0.267}"),
            ] {
                let out = dir.join(format!("box-{year}.skp"));
                let c = std::ffi::CString::new(out.to_str().unwrap()).unwrap();
                assert_eq!(skpwright_write_release(m, c.as_ptr(), year), 0, "{year}");
                let back = skpwright::Model::read(&out).unwrap();
                assert_eq!(back.version, version, "{year}");
            }
            assert_eq!(skpwright_write_release(m, std::ptr::null(), 2016), 1);
            assert_eq!(
                skpwright_write_release(std::ptr::null(), c.as_ptr(), 2016),
                1
            );
            std::fs::remove_dir_all(&dir).unwrap();
            skpwright_free(m);

            // NULL-safety
            assert!(skpwright_model_json(std::ptr::null_mut()).is_null());
            assert_eq!(skpwright_definition_count(std::ptr::null()), 0);
            skpwright_free(std::ptr::null_mut());
        }
    }
}

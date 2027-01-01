//! How long the texts of `skpwright_model_json` and `skpwright_mesh_json`
//! last: until the next call that changes the model, or `skpwright_free`.
//! `tests/c/lifetime.c` reads them through the pointers, which a memory
//! checker can follow; here the handle is looked at.

use std::ffi::{c_char, CStr, CString};
use std::ptr::{null, null_mut};

use skpwright::{ErrorKind, Model};

use crate::generated::calls::*;
use crate::generated::values::Failure;
use crate::support::{call, change, kind_number};
use crate::{new_handle, skpwright_free, skpwright_mesh_json, skpwright_model_json};
use crate::{skpwright_last_error, SkpwrightModel};

fn corpus_box() -> Model {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/2017/box.skp");
    Model::read(path).unwrap()
}

/// Both texts of a handle, made if they are not held.
unsafe fn texts(m: *mut SkpwrightModel) -> [*const c_char; 2] {
    let texts = [skpwright_model_json(m), skpwright_mesh_json(m)];
    assert!(texts.iter().all(|t| !t.is_null()));
    texts
}

/// Which texts the handle holds, without making one.
unsafe fn held(m: *const SkpwrightModel) -> [*const c_char; 2] {
    [&(*m).json, &(*m).mesh_json].map(|t| t.as_ref().map_or(null(), |t| t.as_ptr()))
}

fn refused(code: i32, kind: ErrorKind) {
    let message = unsafe { CStr::from_ptr(skpwright_last_error()) };
    assert_eq!(code, 100 + kind_number(kind), "{message:?}");
}

#[test]
fn a_refused_call_keeps_the_texts() {
    unsafe {
        let m = new_handle(corpus_box());
        let given = texts(m);
        let gone = skpwright_layer_id_t { n: 9999 };
        let code = skpwright_model_set_active_layer(m, gone);
        refused(code, ErrorKind::NoSuchEntity);
        assert_eq!(held(m), given);
        let code = skpwright_layer_set_name(m, gone, c"Walls".as_ptr());
        refused(code, ErrorKind::NoSuchEntity);
        assert_eq!(held(m), given);
        let code = skpwright_model_add_layer(m, null(), null_mut());
        refused(code, ErrorKind::InvalidInput);
        assert_eq!(held(m), given);
        skpwright_free(m);
    }
}

#[test]
fn a_change_ends_the_texts() {
    unsafe {
        let m = new_handle(corpus_box());
        texts(m);
        assert_eq!(
            skpwright_model_add_layer(m, c"Walls".as_ptr(), null_mut()),
            0
        );
        assert_eq!(held(m), [null(); 2]);
        let json = CStr::from_ptr(skpwright_model_json(m)).to_str().unwrap();
        assert!(json.contains("Walls"));
        skpwright_free(m);
    }
}

/// A call refused for `Limit` ends the texts made before it, whatever it may
/// have changed. No id runs out now, so the refusal is a material slot: a
/// model with all 65,535 in use refuses a new material.
#[test]
fn a_call_that_runs_out_of_slots_leaves_no_old_text() {
    let mut raw = corpus_box().as_raw().clone();
    raw.material_links = (1..=u16::MAX).map(|slot| (slot, 0)).collect();
    let model = Model::from_raw(raw);
    let red = c"{\"r\":200,\"g\":30,\"b\":20,\"a\":255}";
    unsafe {
        let m = new_handle(model);
        let before = CStr::from_ptr(texts(m)[0]).to_owned();
        let mut out = skpwright_material_id_t { n: 0 };
        let code = skpwright_model_add_material(m, c"Glass".as_ptr(), red.as_ptr(), &mut out);
        refused(code, ErrorKind::Limit);
        assert_eq!(held(m), [null(); 2]);
        let now = CString::new((*m).model.to_json()).unwrap();
        assert!(
            now.as_bytes() == before.as_bytes(),
            "the call changed the model"
        );
        assert!(CStr::from_ptr(skpwright_model_json(m)) == now.as_c_str());
        skpwright_free(m);
    }
}

/// An argument can point into a text the change ends.
#[test]
fn an_argument_can_be_a_text_of_the_model() {
    unsafe {
        let m = new_handle(corpus_box());
        for text in [skpwright_model_json, skpwright_mesh_json] {
            let given = text(m);
            let want = CStr::from_ptr(given).to_owned();
            let mut layer = skpwright_layer_id_t { n: 0 };
            assert_eq!(skpwright_model_add_layer(m, given, &mut layer), 0);
            let name = |m: *mut SkpwrightModel| (*m).model.layer(layer.into()).unwrap().name();
            assert!(name(m).as_bytes() == want.as_bytes(), "add_layer");

            let given = text(m);
            let want = CStr::from_ptr(given).to_owned();
            assert_eq!(skpwright_layer_set_name(m, layer, given), 0);
            assert!(name(m).as_bytes() == want.as_bytes(), "set_name");
        }
        skpwright_free(m);
    }
}

/// A panic can come from the middle of a change.
#[test]
fn a_panic_ends_the_texts() {
    unsafe {
        let m = new_handle(corpus_box());
        texts(m);
        let code = call(|| change(m, |_| -> Result<(), Failure> { panic!("half made") }));
        refused(code, ErrorKind::Internal);
        assert_eq!(held(m), [null(); 2]);
        skpwright_free(m);
    }
}

/// So can an internal error that is returned.
#[test]
fn an_internal_error_ends_the_texts() {
    unsafe {
        let m = new_handle(corpus_box());
        texts(m);
        let failed = || Failure::new(ErrorKind::Internal, "half made");
        let code = call(|| change(m, |_| -> Result<(), Failure> { Err(failed()) }));
        refused(code, ErrorKind::Internal);
        assert_eq!(held(m), [null(); 2]);
        skpwright_free(m);
    }
}

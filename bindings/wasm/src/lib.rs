//! The npm package `skpwright`: JavaScript bindings over the core crate.
//! `build.mjs` builds it with wasm-pack. The logic is in [`api`]; this file
//! holds the members written by hand, and `generated`, which
//! `skpwright-apigen generate` writes, the rest. The package's TypeScript
//! interface is `types/skpwright.d.ts`, generated too.

pub mod api;
mod support;

mod generated {
    //! What `skpwright-apigen generate` writes.
    // The same text is written for every type, so that some of it says more
    // than one type needs.
    #![allow(clippy::needless_borrow, clippy::needless_borrows_for_generic_args)]
    #![allow(clippy::needless_option_as_deref, clippy::redundant_closure)]
    #![allow(
        clippy::useless_asref,
        clippy::useless_conversion,
        clippy::let_and_return
    )]
    #![allow(
        clippy::clone_on_copy,
        clippy::new_without_default,
        clippy::map_identity
    )]
    #![allow(dead_code, unused_variables, unused_mut)]

    pub mod calls;
    pub(crate) mod values;
}

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, Object, Reflect, Uint8Array};
use skpwright::{Release, WriteEnv};
use wasm_bindgen::prelude::*;

use crate::generated::values::Failure;
use crate::support::{arg_bytes, call, current_env, freed, read_options, text_of, throw, Shared};

/// The package version.
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// The names of every target, oldest first.
#[wasm_bindgen]
pub fn targets() -> Vec<String> {
    api::targets()
}

/// What a file is, without building its model.
#[wasm_bindgen]
pub fn inspect(bytes_given: JsValue, options: JsValue) -> Result<JsValue, JsValue> {
    call(|| {
        let data = arg_bytes(&bytes_given, "bytes")?;
        let options = read_options(&options)?;
        Ok(file_info(&api::inspect_with(&data, &options)?))
    })
}

/// Read a file.
#[wasm_bindgen]
pub fn open(bytes_given: JsValue, options: JsValue) -> Result<Model, JsValue> {
    let read = || -> Result<Model, Failure> {
        let data = arg_bytes(&bytes_given, "bytes")?;
        let options = read_options(&options)?;
        let (_, model) = api::open_with(&data, &options)?;
        Ok(Model::wrap(model))
    };
    read().map_err(throw)
}

/// A model. `free()` releases it.
#[wasm_bindgen]
pub struct Model {
    model: Shared,
}

impl Model {
    pub(crate) fn wrap(model: skpwright::Model) -> Model {
        Model {
            model: Rc::new(RefCell::new(Some(model))),
        }
    }

    fn read<T>(
        &self,
        f: impl FnOnce(&skpwright::Model) -> Result<T, Failure>,
    ) -> Result<T, JsValue> {
        let guard = self.model.borrow();
        guard.as_ref().ok_or_else(freed).and_then(f).map_err(throw)
    }
}

#[wasm_bindgen]
impl Model {
    /// Empty the model. `free` is this, so that the entity objects, which
    /// share the model, cannot use it after.
    #[wasm_bindgen(js_name = __release)]
    pub fn release(&self) {
        *self.model.borrow_mut() = None;
    }

    /// What the file the model was read from is.
    #[wasm_bindgen(getter)]
    pub fn info(&self) -> Result<JsValue, JsValue> {
        self.read(|m| Ok(file_info(&api::info_of(m))))
    }

    /// The target the model is written for by default.
    #[wasm_bindgen(js_name = defaultTarget)]
    pub fn default_target(&self) -> Result<String, JsValue> {
        self.read(|_| Ok(Release::LATEST.name().to_string()))
    }

    /// The file's thumbnail, or its preview image when it has none, as the
    /// file holds it.
    pub fn thumbnail(&self) -> Result<Option<Vec<u8>>, JsValue> {
        self.read(|m| Ok(api::thumbnail(m).map(<[u8]>::to_vec)))
    }

    /// The model as JSON text.
    #[wasm_bindgen(js_name = toJson)]
    pub fn to_json(&self) -> Result<String, JsValue> {
        self.read(|m| Ok(m.to_json()))
    }

    /// The model as the bytes of its JSON text.
    #[wasm_bindgen(js_name = toJsonBytes)]
    pub fn to_json_bytes(&self) -> Result<Vec<u8>, JsValue> {
        self.read(|m| Ok(m.to_json().into_bytes()))
    }

    /// The model's meshes as JSON text. Throws when they cannot be produced,
    /// as when a limit is reached.
    #[wasm_bindgen(js_name = meshJson)]
    pub fn mesh_json(&self) -> Result<String, JsValue> {
        self.read(|m| Ok(m.mesh_json()?))
    }

    /// Write the model for the target named. Without `env` the save time is
    /// the current time and the seed is random.
    pub fn convert(&self, target: JsValue, env: JsValue) -> Result<JsValue, JsValue> {
        let given = || -> Result<(Release, WriteEnv), Failure> {
            let target = api::target(&given_target(&target)?)?;
            let env = match env.is_undefined() {
                true => current_env()?,
                false => given_env(&env)?,
            };
            Ok((target, env))
        };
        let (target, env) = given().map_err(throw)?;
        self.read(|model| {
            let (data, notes) = api::convert(model, target, env)?;
            let notes: Array = notes.iter().map(|n| JsValue::from_str(n)).collect();
            Ok(object([
                ("bytes", Uint8Array::from(data.as_slice()).into()),
                ("notes", notes.into()),
                ("target", target.name().into()),
            ])
            .into())
        })
    }
}

impl From<api::Error> for Failure {
    fn from(e: api::Error) -> Failure {
        Failure::new(e.kind, e.message)
    }
}

/// A plain object with the given fields, so results pass through
/// `postMessage` and `structuredClone`.
fn object<const N: usize>(fields: [(&str, JsValue); N]) -> Object {
    let object = Object::new();
    for (key, value) in fields {
        // Setting a property of a new plain object cannot fail.
        let _ = Reflect::set(&object, &JsValue::from_str(key), &value);
    }
    object
}

fn file_info(info: &api::Info) -> JsValue {
    let known = |text: &str| match text.is_empty() {
        true => JsValue::NULL,
        false => JsValue::from_str(text),
    };
    object([
        ("container", known(info.container)),
        ("target", info.target.map_or(JsValue::NULL, JsValue::from)),
        ("version", known(&info.version)),
        (
            "revision",
            info.revision.map_or(JsValue::NULL, JsValue::from),
        ),
    ])
    .into()
}

/// The target name given. A number or boolean is shown as an unknown target
/// by its text; a value with no sensible text is refused for its type.
fn given_target(value: &JsValue) -> Result<String, Failure> {
    if let Some(name) = value.as_string() {
        return Ok(name);
    }
    if value.as_f64().is_some() || value.as_bool().is_some() || value.is_bigint() {
        return Err(Failure::invalid(api::unknown_target(&text_of(value))));
    }
    Err(Failure::invalid("target must be a string"))
}

fn field(env: &JsValue, name: &str) -> Result<JsValue, Failure> {
    Reflect::get(env, &JsValue::from_str(name))
        .map_err(|_| Failure::invalid("env must be an object with unixTime and seed"))
}

fn given_env(env: &JsValue) -> Result<WriteEnv, Failure> {
    let unix_time = field(env, "unixTime")?
        .as_f64()
        .ok_or_else(|| Failure::invalid("unixTime must be a number"))?;
    let seed = u64::try_from(field(env, "seed")?)
        .map_err(|_| Failure::invalid("seed must be a bigint from 0 to 2^64 - 1"))?;
    Ok(WriteEnv::new(api::unix_time(unix_time)?, seed))
}

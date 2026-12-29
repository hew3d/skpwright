//! The npm package `skpwright`: JavaScript bindings over the core crate.
//! `build.mjs` builds it with wasm-pack. The logic is in [`api`]; this file
//! converts between it and JavaScript values. The package's TypeScript
//! interface is `types/skpwright.d.ts`.

pub mod api;

use js_sys::{Array, ArrayBuffer, Object, Reflect, Symbol, Uint8Array};
use skpwright::{Release, WriteEnv};
use wasm_bindgen::prelude::*;

/// The types the generated `.d.ts` files refer to. They match
/// `types/skpwright.d.ts`.
#[wasm_bindgen(typescript_custom_section)]
const TYPES: &'static str = r#"
export interface FileInfo {
  container: "stream" | "archive";
  target: string | null;     // the release the version string names
  version: string;           // the file's version string
  revision: number | null;   // archive container only
}
export interface Converted {
  bytes: Uint8Array;
  notes: string[];
  target: string;            // the target's canonical name
}
export interface WriteEnv { unixTime: number; seed: bigint }
"#;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "FileInfo")]
    pub type JsFileInfo;

    #[wasm_bindgen(typescript_type = "Converted")]
    pub type JsConverted;

    #[wasm_bindgen(typescript_type = "WriteEnv")]
    pub type JsWriteEnv;

    // A property of `target`'s prototype chain, read for `receiver`. On
    // `Uint8Array.prototype` this reaches the language's own accessors,
    // whatever properties the receiver defines for itself.
    #[wasm_bindgen(catch, js_namespace = Reflect, js_name = get)]
    fn get_for(target: &JsValue, key: &JsValue, receiver: &JsValue) -> Result<JsValue, JsValue>;

    // Throws for a view of a detached or shrunk buffer, and copies nothing.
    #[wasm_bindgen(catch, js_namespace = ["Uint8Array", "prototype", "values"], js_name = call)]
    fn check_view(view: &JsValue) -> Result<JsValue, JsValue>;

    // `dest.set(source)`, which reads a typed array source internally.
    #[wasm_bindgen(catch, js_namespace = ["Uint8Array", "prototype", "set"], js_name = call)]
    fn copy_view(dest: &mut [u8], source: &JsValue) -> Result<(), JsValue>;

    // Returns any value, so that a replaced `Date.now` cannot fail in the
    // conversion of what it returns.
    #[wasm_bindgen(catch, js_namespace = Date, js_name = now)]
    fn date_now() -> Result<JsValue, JsValue>;

    // JavaScript's `String(value)`; for primitives other than symbols.
    #[wasm_bindgen(js_name = String)]
    fn string_of(value: &JsValue) -> String;

    // Web Crypto, a global in browsers, workers and Node.
    #[wasm_bindgen(catch, js_namespace = ["globalThis", "crypto"], js_name = getRandomValues)]
    fn get_random_values(array: &Uint8Array) -> Result<JsValue, JsValue>;
}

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
pub fn inspect(
    #[wasm_bindgen(unchecked_param_type = "Uint8Array")] bytes: JsValue,
) -> Result<JsFileInfo, JsError> {
    let bytes = given_bytes(bytes)?;
    let info = api::inspect(&bytes).map_err(error)?;
    Ok(file_info(&info))
}

/// Read a file.
#[wasm_bindgen]
pub fn open(
    #[wasm_bindgen(unchecked_param_type = "Uint8Array")] bytes: JsValue,
) -> Result<Model, JsError> {
    let bytes = given_bytes(bytes)?;
    let (info, model) = api::open(&bytes).map_err(error)?;
    Ok(Model { info, model })
}

/// A model read from a file. `free()` releases it.
#[wasm_bindgen]
pub struct Model {
    info: api::Info,
    model: skpwright::Model,
}

#[wasm_bindgen]
impl Model {
    /// What the file the model was read from is.
    #[wasm_bindgen(getter)]
    pub fn info(&self) -> JsFileInfo {
        file_info(&self.info)
    }

    /// The target the model is written for by default.
    #[wasm_bindgen(js_name = defaultTarget)]
    pub fn default_target(&self) -> String {
        Release::LATEST.name().to_string()
    }

    /// The file's thumbnail, or its preview image when it has none, as the
    /// file holds it.
    pub fn thumbnail(&self) -> Option<Vec<u8>> {
        api::thumbnail(&self.model).map(<[u8]>::to_vec)
    }

    /// The model as JSON text.
    #[wasm_bindgen(js_name = toJson)]
    pub fn to_json(&self) -> String {
        self.model.to_json()
    }

    /// The model's meshes as JSON text. Throws when they cannot be produced,
    /// as when a limit is reached.
    #[wasm_bindgen(js_name = meshJson)]
    pub fn mesh_json(&self) -> Result<String, JsError> {
        self.model.mesh_json().map_err(|e| error(e.to_string()))
    }

    /// Write the model for the target named. Without `env` the save time is
    /// the current time and the seed is random.
    pub fn convert(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] target: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "WriteEnv")] env: Option<JsWriteEnv>,
    ) -> Result<JsConverted, JsError> {
        let target = api::target(&given_target(&target)?).map_err(error)?;
        let env = match env {
            Some(env) => given_env(&env)?,
            None => current_env()?,
        };
        let (bytes, notes) = api::convert(&self.model, target, env).map_err(error)?;
        let notes: Array = notes.iter().map(|n| JsValue::from_str(n)).collect();
        Ok(object([
            ("bytes", Uint8Array::from(bytes.as_slice()).into()),
            ("notes", notes.into()),
            ("target", target.name().into()),
        ])
        .unchecked_into())
    }
}

fn error(message: String) -> JsError {
    JsError::new(&message)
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

fn file_info(info: &api::Info) -> JsFileInfo {
    object([
        ("container", info.container.into()),
        ("target", info.target.map_or(JsValue::NULL, JsValue::from)),
        ("version", info.version.as_str().into()),
        (
            "revision",
            info.revision.map_or(JsValue::NULL, JsValue::from),
        ),
    ])
    .unchecked_into()
}

// Arguments are taken as any value and checked here: the generated glue
// does not check them, and a value of another type traps inside the module.
//
// No JavaScript exception may unwind through the module: the frames it
// passes never restore the stack pointer, and enough of them corrupt the
// instance. So every call here that can throw is a `catch` import, and
// nothing runs a getter of the caller's outside one.

fn given_bytes(value: JsValue) -> Result<Vec<u8>, JsError> {
    let not_bytes = || JsError::new("bytes must be a Uint8Array");
    let unreadable = || JsError::new("bytes is a view of a detached or shrunk buffer");
    // A view, so an object cannot pass by naming itself a `Uint8Array`.
    if !ArrayBuffer::is_view(&value) {
        return Err(not_bytes());
    }
    let prototype: JsValue = Object::get_prototype_of(&Uint8Array::new_with_length(0)).into();
    // The view's own type and length, in any realm; no property of the
    // value itself is read.
    let kind = get_for(&prototype, &Symbol::to_string_tag().into(), &value);
    if kind.ok().and_then(|k| k.as_string()).as_deref() != Some("Uint8Array") {
        return Err(not_bytes());
    }
    check_view(&value).map_err(|_| unreadable())?;
    let length = get_for(&prototype, &JsValue::from_str("length"), &value)
        .ok()
        .and_then(|l| l.as_f64())
        .ok_or_else(not_bytes)?;
    // An engine's array lengths fit `usize` here or exceed the memory of
    // the module; the latter ends the instance like any failed allocation.
    let mut bytes = vec![0; length as usize];
    copy_view(&mut bytes, &value).map_err(|_| unreadable())?;
    Ok(bytes)
}

/// The target name given. A number or boolean is shown as an unknown target
/// by its text; a value with no sensible text is refused for its type.
fn given_target(value: &JsValue) -> Result<String, JsError> {
    if let Some(name) = value.as_string() {
        return Ok(name);
    }
    if value.as_f64().is_some() || value.as_bool().is_some() || value.is_bigint() {
        return Err(error(api::unknown_target(&string_of(value))));
    }
    Err(JsError::new("target must be a string"))
}

fn field(env: &JsValue, name: &str) -> Result<JsValue, JsError> {
    Reflect::get(env, &JsValue::from_str(name))
        .map_err(|_| JsError::new("env must be an object with unixTime and seed"))
}

fn given_env(env: &JsValue) -> Result<WriteEnv, JsError> {
    let unix_time = field(env, "unixTime")?
        .as_f64()
        .ok_or_else(|| JsError::new("unixTime must be a number"))?;
    let seed = u64::try_from(field(env, "seed")?)
        .map_err(|_| JsError::new("seed must be a bigint from 0 to 2^64 - 1"))?;
    Ok(WriteEnv::new(
        api::unix_time(unix_time).map_err(error)?,
        seed,
    ))
}

/// The environment taken from the host: the core crate has no clock or
/// entropy source on `wasm32-unknown-unknown`.
fn current_env() -> Result<WriteEnv, JsError> {
    let now = date_now()
        .ok()
        .and_then(|n| n.as_f64())
        .ok_or_else(|| JsError::new("Date.now failed"))?;
    let unix_time = api::unix_time((now / 1000.0).floor()).map_err(error)?;
    let random = Uint8Array::new_with_length(8);
    get_random_values(&random)
        .map_err(|_| JsError::new("crypto.getRandomValues is not available"))?;
    let mut seed = [0u8; 8];
    random.copy_to(&mut seed);
    Ok(WriteEnv::new(unix_time, u64::from_le_bytes(seed)))
}

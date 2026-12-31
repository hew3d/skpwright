//! What the generated calls of `generated::calls` use: JavaScript values to
//! and from the document's shape, the error every call throws, and the
//! host's clock and entropy.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, ArrayBuffer, Object, Reflect, Symbol, Uint8Array};
use serde_json::{Map, Number, Value};
use skpwright::{glue, ErrorKind, ReadOptions, WriteEnv, WriteOptions};
use wasm_bindgen::prelude::*;

use crate::generated::values::{integer, labels, note_view, At, Failure, FromJson, ToJson, LEVELS};
use crate::Model;

/// The model, which the entity objects share with it. `free` empties it.
pub(crate) type Shared = Rc<RefCell<Option<skpwright::Model>>>;

pub(crate) fn freed() -> Failure {
    Failure::invalid("the model was freed")
}

// No JavaScript exception may unwind through the module: the frames it
// passes never restore the stack pointer, and enough of them corrupt the
// instance. So every call here that can throw is a `catch` import, and
// nothing runs a getter or a trap of the caller's outside one.
#[wasm_bindgen]
extern "C" {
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

    // Both throw for a revoked proxy.
    #[wasm_bindgen(catch, js_namespace = Array, js_name = isArray)]
    fn is_array(value: &JsValue) -> Result<bool, JsValue>;

    #[wasm_bindgen(catch, js_namespace = Object, js_name = keys)]
    fn object_keys(value: &JsValue) -> Result<Array, JsValue>;
}

/// The text of a JavaScript primitive.
pub(crate) fn text_of(value: &JsValue) -> String {
    string_of(value)
}

/// Run a call, throwing what it fails with.
pub(crate) fn call(f: impl FnOnce() -> Result<JsValue, Failure>) -> Result<JsValue, JsValue> {
    f().map_err(throw)
}

/// A `SkpwrightError`: an `Error` of that name with the kind of the library's.
pub(crate) fn throw(failure: Failure) -> JsValue {
    let error = js_sys::Error::new(&failure.message);
    error.set_name("SkpwrightError");
    // Setting a property of a new error cannot fail.
    let _ = Reflect::set(
        &error,
        &JsValue::from_str("kind"),
        &js(&failure.kind.give(), None),
    );
    error.into()
}

// ---- arguments

/// A value that is there: not `undefined` and not `null`.
pub(crate) fn given(value: &JsValue) -> Option<&JsValue> {
    (!value.is_undefined() && !value.is_null()).then_some(value)
}

/// The document's form of a JavaScript value.
pub(crate) fn value_of(value: &JsValue, name: &str) -> Result<Value, Failure> {
    from_js(value, 0).map_err(|why| At::Argument(name).refuse(why))
}

pub(crate) fn take<T: FromJson>(value: &JsValue, name: &str) -> Result<T, Failure> {
    T::take(&value_of(value, name)?, &At::Argument(name))
}

pub(crate) fn byte(value: &JsValue, name: &str) -> Result<u8, Failure> {
    integer(&value_of(value, name)?, &At::Argument(name))
}

pub(crate) type PointPairs = Vec<([f64; 3], [f64; 2])>;

pub(crate) fn point_pairs(value: &JsValue, name: &str) -> Result<PointPairs, Failure> {
    let at = At::Argument(name);
    let pairs = match value_of(value, name)? {
        Value::Array(pairs) => pairs,
        _ => return Err(at.refuse("an array is expected")),
    };
    let pair = |(i, x): (usize, &Value)| {
        let at = At::Item(&at, i);
        match x.as_array().map(Vec::as_slice) {
            Some([a, b]) => Ok((
                <[f64; 3]>::take(a, &At::Item(&at, 0))?,
                <[f64; 2]>::take(b, &At::Item(&at, 1))?,
            )),
            _ => Err(at.refuse("a pair is expected")),
        }
    };
    pairs.iter().enumerate().map(pair).collect()
}

/// The text of a JSON document, which can also come as its bytes.
pub(crate) fn json_text(value: &JsValue, name: &str) -> Result<String, Failure> {
    if let Some(text) = value.as_string() {
        return Ok(text);
    }
    if !ArrayBuffer::is_view(value) {
        return Err(At::Argument(name).refuse("a string or a Uint8Array is expected"));
    }
    String::from_utf8(arg_bytes(value, name)?).map_err(|_| At::Argument(name).refuse("not UTF-8"))
}

/// The bytes of a `Uint8Array`, copied.
pub(crate) fn arg_bytes(value: &JsValue, name: &str) -> Result<Vec<u8>, Failure> {
    let refuse = |why: &str| Failure::invalid(format!("{name} {why}"));
    let not_bytes = || refuse("must be a Uint8Array");
    let unreadable = || refuse("is a view of a detached or shrunk buffer");
    // A view, so an object cannot pass by naming itself a `Uint8Array`.
    if !ArrayBuffer::is_view(value) {
        return Err(not_bytes());
    }
    let prototype: JsValue = Object::get_prototype_of(&Uint8Array::new_with_length(0)).into();
    // The view's own type and length, in any realm; no property of the
    // value itself is read.
    let kind = get_for(&prototype, &Symbol::to_string_tag().into(), value);
    if kind.ok().and_then(|k| k.as_string()).as_deref() != Some("Uint8Array") {
        return Err(not_bytes());
    }
    check_view(value).map_err(|_| unreadable())?;
    let length = get_for(&prototype, &JsValue::from_str("length"), value)
        .ok()
        .and_then(|l| l.as_f64())
        .ok_or_else(not_bytes)?;
    // An engine's array lengths fit `usize` here or exceed the memory of
    // the module; the latter ends the instance like any failed allocation.
    let mut out = vec![0; length as usize];
    copy_view(&mut out, value).map_err(|_| unreadable())?;
    Ok(out)
}

pub(crate) fn arg_maybe_bytes(value: &JsValue, name: &str) -> Result<Option<Vec<u8>>, Failure> {
    given(value).map(|v| arg_bytes(v, name)).transpose()
}

pub(crate) fn read_options(value: &JsValue) -> Result<ReadOptions, Failure> {
    match given(value) {
        None => Ok(ReadOptions::new()),
        Some(v) => take(v, "options"),
    }
}

/// The options of a write. Without an environment the save time is the
/// current time and the seed is random, which the crate cannot find here.
pub(crate) fn write_options(value: &JsValue) -> Result<WriteOptions, Failure> {
    let mut options = match given(value) {
        None => Value::Object(Map::new()),
        Some(v) => value_of(v, "options")?,
    };
    if let Some(map) = options.as_object_mut() {
        if map.get("env").is_none_or(Value::is_null) {
            map.insert("env".to_owned(), current_env()?.give());
        }
    }
    WriteOptions::take(&options, &At::Argument("options"))
}

/// The environment taken from the host: the core crate has no clock or
/// entropy source on `wasm32-unknown-unknown`.
pub(crate) fn current_env() -> Result<WriteEnv, Failure> {
    let now = date_now()
        .ok()
        .and_then(|n| n.as_f64())
        .ok_or_else(|| Failure::new(ErrorKind::Io, "Date.now failed"))?;
    let unix_time = crate::api::unix_time((now / 1000.0).floor()).map_err(Failure::from)?;
    let random = Uint8Array::new_with_length(8);
    get_random_values(&random)
        .map_err(|_| Failure::new(ErrorKind::Io, "crypto.getRandomValues is not available"))?;
    let mut seed = [0u8; 8];
    random.copy_to(&mut seed);
    Ok(WriteEnv::new(unix_time, u64::from_le_bytes(seed)))
}

/// The most items an array of a JavaScript argument may hold: 2^26, which
/// is 67 million. A document of that many items is far past any model the
/// crate writes, and the loader's own default work and memory limits are
/// the bound a read is charged against.
const ITEMS: u32 = 1 << 26;

/// The largest integer a number holds with its neighbors.
const SAFE: f64 = 9_007_199_254_740_992.0;

fn from_js(value: &JsValue, level: usize) -> Result<Value, String> {
    if value.is_undefined() || value.is_null() {
        return Ok(Value::Null);
    }
    if let Some(b) = value.as_bool() {
        return Ok(Value::Bool(b));
    }
    if let Some(x) = value.as_f64() {
        // A whole number is an integer, but not -0.
        let whole = x.fract() == 0.0 && x.abs() <= SAFE && !(x == 0.0 && x.is_sign_negative());
        return Ok(match Number::from_f64(x) {
            Some(_) if whole => Value::from(x as i64),
            Some(n) => Value::Number(n),
            None if x.is_nan() => Value::from("NaN"),
            None if x > 0.0 => Value::from("Infinity"),
            None => Value::from("-Infinity"),
        });
    }
    if let Some(s) = value.as_string() {
        return Ok(Value::String(s));
    }
    if value.is_bigint() {
        let text = string_of(value);
        return match (text.parse::<i64>(), text.parse::<u64>()) {
            (Ok(n), _) => Ok(Value::from(n)),
            (_, Ok(n)) => Ok(Value::from(n)),
            _ => Err("a bigint past 64 bits".to_owned()),
        };
    }
    if !value.is_object() {
        return Err("a value of this type has no form".to_owned());
    }
    if level >= LEVELS {
        return Err(format!(
            "nests deeper than {LEVELS} levels, or refers to itself"
        ));
    }
    let unreadable = || "a value that cannot be read".to_owned();
    let get = |key: &JsValue| Reflect::get(value, key).map_err(|_| unreadable());
    if ArrayBuffer::is_view(value) {
        let held = arg_bytes(value, "a view").map_err(|e| e.message)?;
        return Ok(Value::String(glue::base64(&held)));
    }
    if is_array(value).map_err(|_| unreadable())? {
        let length = get(&JsValue::from_str("length"))?.as_f64().unwrap_or(0.0);
        // Checked before any item is read: a claimed length is not a count
        // of items that exist.
        if length > ITEMS as f64 {
            return Err(format!(
                "an array of {length} items is too long; the limit is {ITEMS}"
            ));
        }
        let mut out = Vec::new();
        for i in 0..length as u32 {
            let at = JsValue::from(i);
            // A hole reads as undefined, so it is refused rather than
            // written as null. The loop stops at the first one.
            if !Reflect::has(value, &at).map_err(|_| unreadable())? {
                return Err(format!("a sparse array: no item at index {i}"));
            }
            out.push(from_js(&get(&at)?, level + 1)?);
        }
        return Ok(Value::Array(out));
    }
    let mut out = Map::new();
    for key in object_keys(value).map_err(|_| unreadable())?.iter() {
        let member = get(&key)?;
        // As `JSON.stringify` does.
        if !member.is_undefined() {
            let key = key.as_string().unwrap_or_default();
            out.insert(key, from_js(&member, level + 1)?);
        }
    }
    Ok(Value::Object(out))
}

// ---- results

/// Where a value of the document holds bytes, which crosses as a
/// `Uint8Array`. A list passes through to its items.
pub(crate) enum Node {
    Bytes,
    Fields(&'static [(&'static str, &'static Node)]),
    /// By the value's `type`.
    Tagged(&'static [(&'static str, &'static [(&'static str, &'static Node)])]),
}

/// A plain object with the members in their order.
fn object(members: impl Iterator<Item = (String, JsValue)>) -> JsValue {
    let entries: Array = members
        .map(|(key, v)| Array::of2(&JsValue::from_str(&key), &v))
        .collect();
    // Makes its own properties, whatever the keys; it cannot fail for an
    // array of pairs.
    Object::from_entries(&entries).map_or(JsValue::UNDEFINED, JsValue::from)
}

fn to_js(value: &Value, node: Option<&Node>, numbers: bool) -> JsValue {
    match value {
        Value::Null => JsValue::NULL,
        Value::Bool(b) => JsValue::from_bool(*b),
        // A 64-bit integer is a string, so a number fits.
        Value::Number(n) => JsValue::from_f64(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => match node {
            Some(Node::Bytes) => glue::unbase64(s).map_or(JsValue::from_str(s), |b| bytes_out(&b)),
            _ => match s.as_str() {
                "NaN" if numbers => JsValue::from_f64(f64::NAN),
                "Infinity" if numbers => JsValue::from_f64(f64::INFINITY),
                "-Infinity" if numbers => JsValue::from_f64(f64::NEG_INFINITY),
                s if numbers && s.starts_with("NaN:") => JsValue::from_f64(f64::NAN),
                s => JsValue::from_str(s),
            },
        },
        Value::Array(items) => array_of(items.iter().map(|v| to_js(v, node, numbers))),
        Value::Object(map) => {
            let fields = match node {
                Some(Node::Fields(fields)) => Some(*fields),
                Some(Node::Tagged(variants)) => map
                    .get("type")
                    .and_then(Value::as_str)
                    .and_then(|tag| variants.iter().find(|v| v.0 == tag))
                    .map(|v| v.1),
                _ => None,
            };
            object(map.iter().map(|(key, v)| {
                let node = fields
                    .and_then(|f| f.iter().find(|f| f.0 == key))
                    .map(|f| f.1);
                (key.clone(), to_js(v, node, numbers))
            }))
        }
    }
}

/// A result of the document's shape. `null` alone is `undefined`.
pub(crate) fn js(value: &Value, node: Option<&Node>) -> JsValue {
    match value {
        Value::Null => JsValue::UNDEFINED,
        v => to_js(v, node, false),
    }
}

/// A result that is numbers, in which one that is not finite is a number.
pub(crate) fn direct(value: &Value) -> JsValue {
    match value {
        Value::Null => JsValue::UNDEFINED,
        v => to_js(v, None, true),
    }
}

pub(crate) fn array_of(items: impl Iterator<Item = JsValue>) -> JsValue {
    items.collect::<Array>().into()
}

pub(crate) fn bytes_out(bytes: &[u8]) -> JsValue {
    Uint8Array::from(bytes).into()
}

fn notes_of(notes: &[skpwright::Note]) -> JsValue {
    array_of(notes.iter().map(|n| js(&note_view(n), None)))
}

pub(crate) fn written(written: skpwright::Written) -> JsValue {
    object(
        [
            ("bytes".to_owned(), bytes_out(&written.bytes)),
            ("notes".to_owned(), notes_of(&written.notes)),
        ]
        .into_iter(),
    )
}

pub(crate) fn loaded(loaded: skpwright::Loaded) -> JsValue {
    let held = match labels(&loaded) {
        Value::Object(map) => object(map.iter().map(|(k, v)| (k.clone(), js(v, None)))),
        v => js(&v, None),
    };
    let notes = notes_of(&loaded.notes);
    object(
        [
            ("model".to_owned(), JsValue::from(Model::wrap(loaded.model))),
            ("notes".to_owned(), notes),
            ("labels".to_owned(), held),
        ]
        .into_iter(),
    )
}

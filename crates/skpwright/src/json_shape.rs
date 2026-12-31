//! How each value of a model looks in JSON. A type has one codec, which
//! writes it, reads it, compares it and gives its schema, so that the three
//! cannot differ; [`fields!`] and [`tagged!`] make the codecs of structs and
//! enums from one table each.

#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]

use serde_json::{json, Map, Value};

use crate::json_read::{Path, Reader};
use crate::json_write::Writer;
use crate::twin::{PointTwins, Twin};
use crate::Error;

/// The schemas shared by name.
pub(crate) type Defs = Map<String, Value>;

/// How a `T` looks in JSON.
pub(crate) trait Codec<T> {
    fn write(v: &T, w: &mut Writer<'_>);
    fn read(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<T, Error>;
    /// Whether the two are the same bit for bit.
    fn same(a: &T, b: &T) -> bool;
    fn schema(defs: &mut Defs) -> Value;
    /// Whether the value can stand as a default in the schema: a reference
    /// cannot.
    const CONSTANT: bool = true;
}

// ---- plain values

/// A type with one form everywhere.
pub(crate) trait Scalar: Sized {
    fn put(&self, w: &mut Writer<'_>);
    fn take(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<Self, Error>;
    fn same_bits(&self, other: &Self) -> bool;
    fn shape(defs: &mut Defs) -> Value;
}

/// The codec of a [`Scalar`].
pub(crate) struct Plain;

impl<T: Scalar> Codec<T> for Plain {
    fn write(v: &T, w: &mut Writer<'_>) {
        v.put(w);
    }
    fn read(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<T, Error> {
        T::take(x, r, at)
    }
    fn same(a: &T, b: &T) -> bool {
        a.same_bits(b)
    }
    fn schema(defs: &mut Defs) -> Value {
        T::shape(defs)
    }
}

/// What a value the reader computes when its key is absent is, for the
/// schema's description.
pub(crate) trait Computed {
    const TEXT: &'static str;
}

/// The codec of a value the reader computes when its key is absent: the
/// schema gives no default, and its description says how the value is made.
pub(crate) struct Derived<C, D>(std::marker::PhantomData<(C, D)>);

impl<T, C: Codec<T>, D: Computed> Codec<T> for Derived<C, D> {
    fn write(v: &T, w: &mut Writer<'_>) {
        C::write(v, w);
    }
    fn read(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<T, Error> {
        C::read(x, r, at)
    }
    fn same(a: &T, b: &T) -> bool {
        C::same(a, b)
    }
    fn schema(defs: &mut Defs) -> Value {
        let mut schema = C::schema(defs);
        if let Some(schema) = schema.as_object_mut() {
            schema.insert("description".into(), json!(D::TEXT));
        }
        schema
    }
    const CONSTANT: bool = false;
}

macro_rules! integers {
    ($($t:ty),+) => {$(
        impl Scalar for $t {
            fn put(&self, w: &mut Writer<'_>) {
                w.text(&self.to_string());
            }
            fn take(x: &Value, _: &Reader<'_>, at: &Path<'_>) -> Result<$t, Error> {
                x.as_i64()
                    .and_then(|n| <$t>::try_from(n).ok())
                    .ok_or_else(|| at.refuse(concat!(
                        "a whole number from ", stringify!($t), " is expected"
                    )))
            }
            fn same_bits(&self, other: &$t) -> bool {
                self == other
            }
            #[allow(clippy::cast_lossless)]
            fn shape(_: &mut Defs) -> Value {
                json!({ "type": "integer", "minimum": <$t>::MIN, "maximum": <$t>::MAX })
            }
        }
    )+};
}
integers!(u8, u16, u32, i32);

/// A position in a list.
impl Scalar for usize {
    fn put(&self, w: &mut Writer<'_>) {
        w.text(&self.to_string());
    }
    fn take(x: &Value, _: &Reader<'_>, at: &Path<'_>) -> Result<usize, Error> {
        x.as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| at.refuse("a whole number from 0 is expected"))
    }
    fn same_bits(&self, other: &usize) -> bool {
        self == other
    }
    fn shape(_: &mut Defs) -> Value {
        json!({ "type": "integer", "minimum": 0 })
    }
}

/// A 64-bit integer is its decimal text: a JavaScript number does not hold
/// each one.
impl Scalar for u64 {
    fn put(&self, w: &mut Writer<'_>) {
        w.string(&self.to_string());
    }
    fn take(x: &Value, _: &Reader<'_>, at: &Path<'_>) -> Result<u64, Error> {
        x.as_str()
            .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| at.refuse("a 64-bit integer as a decimal string is expected"))
    }
    fn same_bits(&self, other: &u64) -> bool {
        self == other
    }
    fn shape(_: &mut Defs) -> Value {
        json!({ "type": "string", "pattern": "^[0-9]{1,20}$" })
    }
}

impl Scalar for bool {
    fn put(&self, w: &mut Writer<'_>) {
        w.text(if *self { "true" } else { "false" });
    }
    fn take(x: &Value, _: &Reader<'_>, at: &Path<'_>) -> Result<bool, Error> {
        (x.as_bool()).ok_or_else(|| at.refuse("true or false is expected"))
    }
    fn same_bits(&self, other: &bool) -> bool {
        self == other
    }
    fn shape(_: &mut Defs) -> Value {
        json!({ "type": "boolean" })
    }
}

impl Scalar for String {
    fn put(&self, w: &mut Writer<'_>) {
        w.string(self);
    }
    fn take(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<String, Error> {
        let text = x
            .as_str()
            .ok_or_else(|| at.refuse("a string is expected"))?;
        r.budget.copy(text.len())?;
        Ok(text.to_owned())
    }
    fn same_bits(&self, other: &String) -> bool {
        self == other
    }
    fn shape(_: &mut Defs) -> Value {
        json!({ "type": "string" })
    }
}

macro_rules! floats {
    ($($t:ty: $bits:ty, $name:literal);+) => {$(
        impl Scalar for $t {
            fn put(&self, w: &mut Writer<'_>) {
                if self.is_nan() {
                    match self.to_bits() == <$t>::NAN.to_bits() {
                        true => w.string("NaN"),
                        false => w.string(&format!("NaN:{:x}", self.to_bits())),
                    }
                } else if self.is_infinite() {
                    w.string(if *self > 0.0 { "Infinity" } else { "-Infinity" });
                } else {
                    let short = format!("{self:?}");
                    // Read as a double first, a short text can round to
                    // another single.
                    let held = short.parse().is_ok_and(|x: f64| {
                        <$t as Narrow>::narrow(x).to_bits() == self.to_bits()
                    });
                    let text = if held { short } else { format!("{:?}", f64::from(*self)) };
                    let whole = text.strip_suffix(".0").filter(|t| *t != "-0");
                    w.text(whole.unwrap_or(&text));
                }
            }
            fn take(x: &Value, _: &Reader<'_>, at: &Path<'_>) -> Result<$t, Error> {
                let special = |s: &str| match s {
                    "NaN" => Some(<$t>::NAN),
                    "Infinity" => Some(<$t>::INFINITY),
                    "-Infinity" => Some(<$t>::NEG_INFINITY),
                    _ => {
                        let bits = <$bits>::from_str_radix(s.strip_prefix("NaN:")?, 16).ok()?;
                        Some(<$t>::from_bits(bits)).filter(|v| v.is_nan())
                    }
                };
                x.as_f64()
                    .map(<$t as Narrow>::narrow)
                    .or_else(|| special(x.as_str()?))
                    .ok_or_else(|| at.refuse("a number is expected"))
            }
            fn same_bits(&self, other: &$t) -> bool {
                self.to_bits() == other.to_bits()
            }
            fn shape(defs: &mut Defs) -> Value {
                defs.entry($name).or_insert_with(|| json!({
                    "description": "A number, or a string for one that is not finite: NaN:<hex> \
                                    is a NaN of those bits.",
                    "anyOf": [
                        { "type": "number" },
                        { "enum": ["NaN", "Infinity", "-Infinity"] },
                        { "type": "string", "pattern": "^NaN:[0-9a-f]{8,16}$" }
                    ]
                }));
                json!({ "$ref": concat!("#/$defs/", $name) })
            }
        }
    )+};
}

/// A double as another float type.
trait Narrow {
    fn narrow(x: f64) -> Self;
}
impl Narrow for f64 {
    fn narrow(x: f64) -> f64 {
        x
    }
}
impl Narrow for f32 {
    #[allow(clippy::cast_possible_truncation)]
    fn narrow(x: f64) -> f32 {
        x as f32
    }
}
floats!(f64: u64, "number"; f32: u32, "number");

pub(crate) fn array<'v>(x: &'v Value, at: &Path<'_>) -> Result<&'v [Value], Error> {
    (x.as_array().map(Vec::as_slice)).ok_or_else(|| at.refuse("an array is expected"))
}

impl<T: Scalar, const N: usize> Scalar for [T; N] {
    fn put(&self, w: &mut Writer<'_>) {
        w.list(self.iter(), |v, w| v.put(w));
    }
    fn take(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<[T; N], Error> {
        let wrong = || at.refuse(format!("an array of {N} is expected"));
        let items = array(x, at)?;
        if items.len() != N {
            return Err(wrong());
        }
        let items = items.iter().enumerate();
        let items = items.map(|(i, x)| T::take(x, r, &Path::Item(at, i)));
        let items: Vec<T> = items.collect::<Result<_, _>>()?;
        items.try_into().map_err(|_| wrong())
    }
    fn same_bits(&self, other: &[T; N]) -> bool {
        self.iter().zip(other).all(|(a, b)| a.same_bits(b))
    }
    fn shape(defs: &mut Defs) -> Value {
        json!({ "type": "array", "items": T::shape(defs), "minItems": N, "maxItems": N })
    }
}

/// A pair of one type is an array of the two.
impl<T: Scalar> Scalar for (T, T) {
    fn put(&self, w: &mut Writer<'_>) {
        w.list([&self.0, &self.1].into_iter(), |v, w| v.put(w));
    }
    fn take(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<(T, T), Error> {
        <[T; 2]>::take(x, r, at).map(|[a, b]| (a, b))
    }
    fn same_bits(&self, other: &(T, T)) -> bool {
        self.0.same_bits(&other.0) && self.1.same_bits(&other.1)
    }
    fn shape(defs: &mut Defs) -> Value {
        <[T; 2]>::shape(defs)
    }
}

impl<T: Scalar> Scalar for Vec<T> {
    fn put(&self, w: &mut Writer<'_>) {
        w.list(self.iter(), |v, w| v.put(w));
    }
    fn take(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<Vec<T>, Error> {
        read_list(x, r, at, T::take)
    }
    fn same_bits(&self, other: &Vec<T>) -> bool {
        self.len() == other.len() && self.iter().zip(other).all(|(a, b)| a.same_bits(b))
    }
    fn shape(defs: &mut Defs) -> Value {
        json!({ "type": "array", "items": T::shape(defs) })
    }
}

/// `None` is null; most keys are left out for it.
impl<T: Scalar> Scalar for Option<T> {
    fn put(&self, w: &mut Writer<'_>) {
        match self {
            Some(v) => v.put(w),
            None => w.text("null"),
        }
    }
    fn take(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<Option<T>, Error> {
        match x {
            Value::Null => Ok(None),
            x => T::take(x, r, at).map(Some),
        }
    }
    fn same_bits(&self, other: &Option<T>) -> bool {
        match (self, other) {
            (Some(a), Some(b)) => a.same_bits(b),
            (a, b) => a.is_none() && b.is_none(),
        }
    }
    fn shape(defs: &mut Defs) -> Value {
        json!({ "anyOf": [T::shape(defs), { "type": "null" }] })
    }
}

/// The elements of an array through `read`, charged.
pub(crate) fn read_list<T>(
    x: &Value,
    r: &Reader<'_>,
    at: &Path<'_>,
    read: impl Fn(&Value, &Reader<'_>, &Path<'_>) -> Result<T, Error>,
) -> Result<Vec<T>, Error> {
    let items = array(x, at)?;
    r.budget.reserve_of::<T>(items.len())?;
    let mut out = Vec::with_capacity(items.len());
    for (i, x) in items.iter().enumerate() {
        out.push(read(x, r, &Path::Item(at, i))?);
    }
    Ok(out)
}

// ---- combinations

/// `None` as null.
pub(crate) struct Opt<C>(C);

impl<T, C: Codec<T>> Codec<Option<T>> for Opt<C> {
    const CONSTANT: bool = C::CONSTANT;
    fn write(v: &Option<T>, w: &mut Writer<'_>) {
        match v {
            Some(v) => C::write(v, w),
            None => w.text("null"),
        }
    }
    fn read(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<Option<T>, Error> {
        match x {
            Value::Null => Ok(None),
            x => C::read(x, r, at).map(Some),
        }
    }
    fn same(a: &Option<T>, b: &Option<T>) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => C::same(a, b),
            (a, b) => a.is_none() && b.is_none(),
        }
    }
    fn schema(defs: &mut Defs) -> Value {
        json!({ "anyOf": [C::schema(defs), { "type": "null" }] })
    }
}

/// An array.
pub(crate) struct List<C>(C);

impl<T, C: Codec<T>> Codec<Vec<T>> for List<C> {
    const CONSTANT: bool = C::CONSTANT;
    fn write(v: &Vec<T>, w: &mut Writer<'_>) {
        w.list(v.iter(), C::write);
    }
    fn read(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<Vec<T>, Error> {
        read_list(x, r, at, C::read)
    }
    fn same(a: &Vec<T>, b: &Vec<T>) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| C::same(a, b))
    }
    fn schema(defs: &mut Defs) -> Value {
        json!({ "type": "array", "items": C::schema(defs) })
    }
}

impl<T, C: Codec<T>, const N: usize> Codec<[T; N]> for List<C> {
    const CONSTANT: bool = C::CONSTANT;
    fn write(v: &[T; N], w: &mut Writer<'_>) {
        w.list(v.iter(), C::write);
    }
    fn read(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<[T; N], Error> {
        let items = read_list(x, r, at, C::read)?;
        (items.try_into()).map_err(|_| at.refuse(format!("an array of {N} is expected")))
    }
    fn same(a: &[T; N], b: &[T; N]) -> bool {
        a.iter().zip(b).all(|(a, b)| C::same(a, b))
    }
    fn schema(defs: &mut Defs) -> Value {
        json!({ "type": "array", "items": C::schema(defs), "minItems": N, "maxItems": N })
    }
}

/// Byte values as base64, or their length when bytes are left out.
pub(crate) struct Bytes;

pub(crate) fn bytes_schema(defs: &mut Defs) -> Value {
    defs.entry("bytes").or_insert_with(|| {
        json!({
            "description": "Bytes as base64. A document written without its byte values \
                            has the length in their place, and does not load.",
            "anyOf": [
                { "type": "string", "pattern": "^[A-Za-z0-9+/]*={0,2}$" },
                {
                    "type": "object",
                    "properties": { "omitted": { "type": "integer", "minimum": 0 } },
                    "required": ["omitted"],
                    "additionalProperties": false
                }
            ]
        })
    });
    json!({ "$ref": "#/$defs/bytes" })
}

impl Codec<Vec<u8>> for Bytes {
    fn write(v: &Vec<u8>, w: &mut Writer<'_>) {
        w.bytes(v);
    }
    fn read(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<Vec<u8>, Error> {
        r.bytes(x, at)
    }
    fn same(a: &Vec<u8>, b: &Vec<u8>) -> bool {
        a == b
    }
    fn schema(defs: &mut Defs) -> Value {
        bytes_schema(defs)
    }
}

impl<const N: usize> Codec<[u8; N]> for Bytes {
    fn write(v: &[u8; N], w: &mut Writer<'_>) {
        w.bytes(v);
    }
    fn read(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<[u8; N], Error> {
        let bytes = r.bytes(x, at)?;
        (bytes.try_into()).map_err(|_| at.refuse(format!("{N} bytes are expected")))
    }
    fn same(a: &[u8; N], b: &[u8; N]) -> bool {
        a == b
    }
    fn schema(defs: &mut Defs) -> Value {
        bytes_schema(defs)
    }
}

/// Pairs as `{"key", "value"}`, in order.
pub(crate) struct Pairs<K, V>(K, V);

impl<A, B, K: Codec<A>, V: Codec<B>> Codec<(A, B)> for Pairs<K, V> {
    const CONSTANT: bool = K::CONSTANT && V::CONSTANT;
    fn write(v: &(A, B), w: &mut Writer<'_>) {
        w.open('{');
        w.key("key");
        K::write(&v.0, w);
        w.key("value");
        V::write(&v.1, w);
        w.close('}');
    }
    fn read(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<(A, B), Error> {
        let [k, v] = members(x, at, ["key", "value"])?;
        Ok((
            K::read(k, r, &Path::Key(at, "key"))?,
            V::read(v, r, &Path::Key(at, "value"))?,
        ))
    }
    fn same(a: &(A, B), b: &(A, B)) -> bool {
        K::same(&a.0, &b.0) && V::same(&a.1, &b.1)
    }
    fn schema(defs: &mut Defs) -> Value {
        let (k, v) = (K::schema(defs), V::schema(defs));
        exact(json!({ "key": k, "value": v }))
    }
}

/// The schema of an object with exactly these members.
pub(crate) fn exact(properties: Value) -> Value {
    let keys: Vec<String> = (properties.as_object().into_iter().flatten())
        .map(|p| p.0.clone())
        .collect();
    json!({
        "type": "object",
        "properties": properties,
        "required": keys,
        "additionalProperties": false
    })
}

/// The members of an object that has exactly those.
pub(crate) fn members<'v, const N: usize>(
    x: &'v Value,
    at: &Path<'_>,
    keys: [&str; N],
) -> Result<[&'v Value; N], Error> {
    let map = object(x, at)?;
    if let Some(key) = map.keys().find(|k| !keys.contains(&k.as_str())) {
        return Err(Path::Key(at, key).unknown());
    }
    let mut out = [&Value::Null; N];
    for (held, key) in out.iter_mut().zip(keys) {
        *held = map.get(key).ok_or_else(|| at.missing(key))?;
    }
    Ok(out)
}

pub(crate) fn object<'v>(x: &'v Value, at: &Path<'_>) -> Result<&'v Map<String, Value>, Error> {
    (x.as_object()).ok_or_else(|| at.refuse("an object is expected"))
}

// ---- lengths

/// The inches held beside a length in meters.
pub(crate) trait Pair<M>: Sized {
    fn same(&self, other: &Self) -> bool;
    fn is_held(&self) -> bool;
    /// The pairs of (inches, meters).
    fn put(&self, w: &mut Writer<'_>);
    fn take(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<Self, Error>;
    fn shape(defs: &mut Defs) -> Value;
    /// Beside a value that its key holds as stored: `{"twin"}`.
    fn put_beside(&self, w: &mut Writer<'_>) {
        w.open('{');
        w.key("twin");
        self.put(w);
        w.close('}');
    }
    fn take_beside(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<Self, Error> {
        let [x] = members(x, at, ["twin"])?;
        Self::take(x, r, &Path::Key(at, "twin"))
    }
    fn shape_beside(defs: &mut Defs) -> Value {
        exact(json!({ "twin": Self::shape(defs) }))
    }
}

impl<M: Scalar + crate::twin::Length> Pair<M> for Twin<M> {
    fn same(&self, other: &Twin<M>) -> bool {
        self.held().same_bits(&other.held())
    }
    fn is_held(&self) -> bool {
        self.held().is_some()
    }
    fn put(&self, w: &mut Writer<'_>) {
        self.held().put(w);
    }
    fn take(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<Twin<M>, Error> {
        let held = <Option<(M, M)> as Scalar>::take(x, r, at)?;
        Ok(held.map_or_else(Twin::default, |(inches, meters)| Twin::new(inches, meters)))
    }
    fn shape(defs: &mut Defs) -> Value {
        <(M, M)>::shape(defs)
    }
}

type Point = [f64; 3];

impl Pair<Vec<Point>> for PointTwins {
    fn same(&self, other: &PointTwins) -> bool {
        self.held().same_bits(&other.held())
    }
    fn is_held(&self) -> bool {
        !self.held().is_empty()
    }
    fn put(&self, w: &mut Writer<'_>) {
        self.held().put(w);
    }
    fn take(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<PointTwins, Error> {
        Vec::take(x, r, at).map(PointTwins::from_held)
    }
    fn shape(defs: &mut Defs) -> Value {
        Vec::<Option<(Point, Point)>>::shape(defs)
    }
}

/// `{"meters", "twin"}`: a length and the pair held beside it, exactly.
pub(crate) fn write_exact<M: Scalar, P: Pair<M>>(meters: &M, twin: &P, w: &mut Writer<'_>) {
    w.open('{');
    w.key("meters");
    meters.put(w);
    if twin.is_held() {
        w.key("twin");
        twin.put(w);
    }
    w.close('}');
}

/// What [`write_exact`] wrote; no twin is an empty one.
pub(crate) fn read_exact<M: Scalar, P: Pair<M>>(
    x: &Value,
    r: &Reader<'_>,
    at: &Path<'_>,
) -> Result<(M, Option<P>), Error> {
    let (mut meters, mut twin) = (None, None);
    for (key, x) in object(x, at)? {
        let at = &Path::Key(at, key);
        match key.as_str() {
            "meters" => meters = Some(M::take(x, r, at)?),
            "twin" => twin = Some(P::take(x, r, at)?),
            _ => return Err(at.unknown()),
        }
    }
    Ok((meters.ok_or_else(|| at.missing("meters"))?, twin))
}

pub(crate) fn exact_schema<M: Scalar, P: Pair<M>>(defs: &mut Defs, _: &M, _: &P) -> Value {
    json!({
        "type": "object",
        "properties": { "meters": M::shape(defs), "twin": P::shape(defs) },
        "required": ["meters"],
        "additionalProperties": false
    })
}

pub(crate) fn write_twin<M, P: Pair<M>>(twin: &P, w: &mut Writer<'_>) {
    twin.put_beside(w);
}

pub(crate) fn read_twin<M, P: Pair<M>>(
    x: &Value,
    r: &Reader<'_>,
    at: &Path<'_>,
) -> Result<P, Error> {
    P::take_beside(x, r, at)
}

// ---- structs

/// The members of a struct's object.
pub(crate) trait Fields {
    type T;
    /// The name of its schema.
    const NAME: &'static str;
    /// Keys read after the others, which their values depend on.
    const LATE: &'static [&'static str];
    /// The keys but `id`, and whether a document must have each.
    const KEYS: &'static [(&'static str, bool)];
    /// The value of an object without members.
    fn blank() -> Self::T;
    /// A blank value with the fields of `v` its lengths depend on.
    fn like(_v: &Self::T) -> Self::T {
        Self::blank()
    }
    fn write_members(v: &Self::T, w: &mut Writer<'_>);
    /// Read the member `key`; `false` for one the struct does not have.
    fn read_member(
        v: &mut Self::T,
        key: &str,
        x: &Value,
        r: &Reader<'_>,
        at: &Path<'_>,
    ) -> Result<bool, Error>;
    fn read_stored(
        v: &mut Self::T,
        key: &str,
        x: &Value,
        r: &Reader<'_>,
        at: &Path<'_>,
    ) -> Result<bool, Error>;
    fn read_undecoded(
        v: &mut Self::T,
        key: &str,
        x: &Value,
        r: &Reader<'_>,
        at: &Path<'_>,
    ) -> Result<bool, Error>;
    /// The members but `id`.
    fn properties(defs: &mut Defs) -> Map<String, Value>;
    /// The value read, once it is whole.
    fn finish(_v: &mut Self::T, _r: &Reader<'_>, _at: &Path<'_>) -> Result<(), Error> {
        Ok(())
    }
}

/// Read the members of `x` into `v`. `beside` takes a member the struct does
/// not have.
pub(crate) fn read_members<F: Fields>(
    v: &mut F::T,
    x: &Value,
    r: &Reader<'_>,
    at: &Path<'_>,
    beside: &mut dyn FnMut(&str, &Value, &Path<'_>) -> Result<bool, Error>,
) -> Result<(), Error> {
    let map = object(x, at)?;
    let mut required = F::KEYS.iter().filter(|k| k.1);
    if let Some((key, _)) = required.find(|k| !map.contains_key(k.0)) {
        return Err(at.missing(key));
    }
    for late in [false, true] {
        for (key, x) in map {
            let nested = matches!(key.as_str(), "stored" | "undecoded");
            if nested || F::LATE.contains(&key.as_str()) != late {
                continue;
            }
            let at = &Path::Key(at, key);
            if !F::read_member(v, key, x, r, at)? && !beside(key, x, at)? {
                return Err(at.unknown());
            }
        }
    }
    type Read<T> = fn(&mut T, &str, &Value, &Reader<'_>, &Path<'_>) -> Result<bool, Error>;
    let nested: [(&str, Read<F::T>); 2] =
        [("undecoded", F::read_undecoded), ("stored", F::read_stored)];
    for (key, read) in nested {
        let Some(x) = map.get(key) else { continue };
        let at = &Path::Key(at, key);
        for (key, x) in object(x, at)? {
            let at = &Path::Key(at, key);
            if !read(v, key, x, r, at)? {
                return Err(at.unknown());
            }
        }
    }
    F::finish(v, r, at)
}

pub(crate) fn object_schema<F: Fields>(defs: &mut Defs, id: bool) -> Value {
    let mut properties = F::properties(defs);
    let required = F::KEYS.iter().filter(|k| k.1).map(|k| k.0);
    let mut required: Vec<&str> = required.collect();
    if id {
        let text = "The label of the element, unique in the document.";
        properties.insert(
            "id".into(),
            json!({ "type": "string", "description": text }),
        );
        required.insert(0, "id");
    }
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false
    })
}

/// The codec of a struct with [`Fields`].
pub(crate) struct Obj<F>(F);

impl<T, F: Fields<T = T>> Codec<T> for Obj<F> {
    fn write(v: &T, w: &mut Writer<'_>) {
        w.open('{');
        F::write_members(v, w);
        w.close('}');
    }
    fn read(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<T, Error> {
        let mut v = F::blank();
        read_members::<F>(&mut v, x, r, at, &mut |_, _, _| Ok(false))?;
        Ok(v)
    }
    /// By the text, which holds every bit.
    fn same(a: &T, b: &T) -> bool {
        let text = |v: &T| {
            let mut w = Writer::bare();
            F::write_members(v, &mut w);
            w.out
        };
        text(a) == text(b)
    }
    fn schema(defs: &mut Defs) -> Value {
        if !defs.contains_key(F::NAME) {
            defs.insert(F::NAME.into(), Value::Null);
            let schema = object_schema::<F>(defs, false);
            defs.insert(F::NAME.into(), schema);
        }
        json!({ "$ref": format!("#/$defs/{}", F::NAME) })
    }
}

/// The schema of a member, with its default.
pub(crate) fn property<T, C: Codec<T>>(defs: &mut Defs, blank: &T) -> Value {
    let mut schema = C::schema(defs);
    if C::CONSTANT {
        let mut w = Writer::bare();
        C::write(blank, &mut w);
        let default = serde_json::from_str(&w.out).unwrap_or(Value::Null);
        if let (Some(schema), false) = (schema.as_object_mut(), default.is_null()) {
            schema.insert("default".into(), default);
        }
    }
    schema
}

/// What the word before a key in [`fields!`] says of it.
macro_rules! how {
    (needs req) => {
        true
    };
    (needs $other:ident) => {
        false
    };
    (always opt) => {
        false
    };
    (always $other:ident) => {
        true
    };
}
pub(crate) use how;

pub(crate) fn twin_schema<M, P: Pair<M>>(defs: &mut Defs, _: &P) -> Value {
    P::shape_beside(defs)
}

/// The schema of a key in inches, with its default.
pub(crate) fn length<M: Scalar>(defs: &mut Defs, blank: &M, doc: &str) -> Value {
    let mut schema = property::<M, Plain>(defs, blank);
    if let Some(schema) = schema.as_object_mut() {
        schema.insert("description".into(), json!(doc));
    }
    schema
}

/// Add the `stored` and `undecoded` objects that have members.
pub(crate) fn nested(
    out: &mut Map<String, Value>,
    stored: Map<String, Value>,
    undecoded: Map<String, Value>,
) {
    for (key, held, text) in [
        (
            "stored",
            stored,
            "The exact values behind keys that do not give them. One whose key was changed \
             does not count.",
        ),
        (
            "undecoded",
            undecoded,
            "Stored fields of unknown meaning, kept for a write.",
        ),
    ] {
        if !held.is_empty() {
            let schema = json!({
                "type": "object",
                "description": text,
                "properties": held,
                "additionalProperties": false
            });
            out.insert(key.into(), schema);
        }
    }
}

/// The members of a struct, in the order they are written:
///
/// - `opt "key" field: Codec`, left out for the value of `blank`;
/// - `all "key" ...`, always written;
/// - `req "key" ...`, always written, and refused when missing.
///
/// `lengths` are keys in inches for a field in meters with a twin, each with
/// the getter and the setter of the inches; the pair is under `stored` where
/// the setter does not give it. `twins` are pairs beside a key that holds the
/// stored value. `undecoded` are written under that key.
macro_rules! fields {
    (
        $name:ident($schema:literal): $t:ty = $blank:expr;
        $( $how:ident $key:literal $($p:ident).+ : $c:ty; )*
        $( @lengths { $(
            $lhow:ident $lkey:literal $($lm:ident).+, $($lt:ident).+ : $get:expr, $set:expr, $doc:expr;
        )* } )?
        $( @twins { $( $tkey:literal $($tt:ident).+ ; )* } )?
        $( @undecoded { $( $ukey:literal $($u:ident).+ : $uc:ty; )* } )?
        $( @like $like:expr; )?
        $( @finish $finish:expr; )?
    ) => {
        pub(crate) struct $name;

        impl $crate::json_shape::Fields for $name {
            type T = $t;
            const NAME: &'static str = $schema;
            const LATE: &'static [&'static str] = &[$( $($lkey),* )?];
            const KEYS: &'static [(&'static str, bool)] = &[
                $( ($key, $crate::json_shape::how!(needs $how)), )*
                $( $( ($lkey, $crate::json_shape::how!(needs $lhow)), )* )?
            ];

            fn blank() -> $t {
                $blank
            }

            $( fn like(v: &$t) -> $t {
                ($like)(v)
            } )?

            #[allow(unused_mut, unused_variables)]
            fn write_members(v: &$t, w: &mut $crate::json_write::Writer<'_>) {
                #[allow(unused_imports)]
                use $crate::json_shape::{write_exact, write_twin, Codec, Pair, Scalar};
                let blank = Self::blank();
                $(
                    if $crate::json_shape::how!(always $how) || !<$c as Codec<_>>::same(&v.$($p).+, &blank.$($p).+) {
                        w.key($key);
                        <$c as Codec<_>>::write(&v.$($p).+, w);
                    }
                )*
                $( $(
                    if $crate::json_shape::how!(always $lhow)
                        || !v.$($lm).+.same_bits(&blank.$($lm).+)
                        || !Pair::same(&v.$($lt).+, &blank.$($lt).+)
                    {
                        w.key($lkey);
                        $get(v).put(w);
                    }
                )* )?
                w.nested("stored", |w| {
                    $( $(
                        let mut again = Self::like(v);
                        $set(&mut again, $get(v));
                        if !v.$($lm).+.same_bits(&again.$($lm).+)
                            || !Pair::same(&v.$($lt).+, &again.$($lt).+)
                        {
                            w.key($lkey);
                            write_exact(&v.$($lm).+, &v.$($lt).+, w);
                        }
                    )* )?
                    $( $(
                        if Pair::is_held(&v.$($tt).+) {
                            w.key($tkey);
                            write_twin(&v.$($tt).+, w);
                        }
                    )* )?
                });
                w.nested("undecoded", |w| {
                    $( $(
                        if !<$uc as Codec<_>>::same(&v.$($u).+, &blank.$($u).+) {
                            w.key($ukey);
                            <$uc as Codec<_>>::write(&v.$($u).+, w);
                        }
                    )* )?
                });
            }

            #[allow(unused_variables)]
            fn read_member(
                v: &mut $t,
                key: &str,
                x: &serde_json::Value,
                r: &$crate::json_read::Reader<'_>,
                at: &$crate::json_read::Path<'_>,
            ) -> Result<bool, $crate::Error> {
                #[allow(unused_imports)]
                use $crate::json_shape::{Codec, Scalar};
                match key {
                    $( $key => v.$($p).+ = <$c as Codec<_>>::read(x, r, at)?, )*
                    $( $( $lkey => $set(v, Scalar::take(x, r, at)?), )* )?
                    _ => return Ok(false),
                }
                #[allow(unreachable_code)]
                Ok(true)
            }

            #[allow(unused_variables)]
            fn read_stored(
                v: &mut $t,
                key: &str,
                x: &serde_json::Value,
                r: &$crate::json_read::Reader<'_>,
                at: &$crate::json_read::Path<'_>,
            ) -> Result<bool, $crate::Error> {
                #[allow(unused_imports)]
                use $crate::json_shape::{read_exact, read_twin, Scalar};
                match key {
                    $( $( $lkey => {
                        let (meters, twin) = read_exact(x, r, at)?;
                        let given = $get(v);
                        let had = (
                            std::mem::replace(&mut v.$($lm).+, meters),
                            std::mem::replace(&mut v.$($lt).+, twin.unwrap_or_default()),
                        );
                        // The key was changed by hand: it counts.
                        if !$get(v).same_bits(&given) {
                            (v.$($lm).+, v.$($lt).+) = had;
                        }
                    } )* )?
                    $( $( $tkey => v.$($tt).+ = read_twin(x, r, at)?, )* )?
                    _ => return Ok(false),
                }
                #[allow(unreachable_code)]
                Ok(true)
            }

            #[allow(unused_variables)]
            fn read_undecoded(
                v: &mut $t,
                key: &str,
                x: &serde_json::Value,
                r: &$crate::json_read::Reader<'_>,
                at: &$crate::json_read::Path<'_>,
            ) -> Result<bool, $crate::Error> {
                match key {
                    $( $( $ukey => {
                        v.$($u).+ = <$uc as $crate::json_shape::Codec<_>>::read(x, r, at)?;
                    } )* )?
                    _ => return Ok(false),
                }
                #[allow(unreachable_code)]
                Ok(true)
            }

            #[allow(unused_mut, unused_variables)]
            fn properties(
                defs: &mut $crate::json_shape::Defs,
            ) -> serde_json::Map<String, serde_json::Value> {
                #[allow(unused_imports)]
                use $crate::json_shape::{exact_schema, length, property, twin_schema};
                let blank = Self::blank();
                let mut out = serde_json::Map::new();
                $( out.insert($key.into(), property::<_, $c>(defs, &blank.$($p).+)); )*
                let mut stored = serde_json::Map::new();
                $( $(
                    out.insert($lkey.into(), length(defs, &$get(&blank), $doc));
                    let exact = exact_schema(defs, &blank.$($lm).+, &blank.$($lt).+);
                    stored.insert($lkey.into(), exact);
                )* )?
                $( $( stored.insert($tkey.into(), twin_schema(defs, &blank.$($tt).+)); )* )?
                let mut undecoded = serde_json::Map::new();
                $( $( undecoded.insert($ukey.into(), property::<_, $uc>(defs, &blank.$($u).+)); )* )?
                $crate::json_shape::nested(&mut out, stored, undecoded);
                out
            }

            $(
                fn finish(
                    v: &mut $t,
                    r: &$crate::json_read::Reader<'_>,
                    at: &$crate::json_read::Path<'_>,
                ) -> Result<(), $crate::Error> {
                    $finish(v, r, at)
                }
            )?
        }
    };
}
pub(crate) use fields;

/// The codec of an enum: `{"type": <name>}` with the fields of the variant,
/// an unnamed one as `value`.
macro_rules! tagged {
    ($name:ident($schema:literal): $t:path; $(
        $tag:literal $v:ident { $( $f:tt $bind:ident $key:literal : $c:ty ),* $(,)? }
    )+) => {
        pub(crate) struct $name;

        impl $crate::json_shape::Codec<$t> for $name {
            const CONSTANT: bool = false;

            fn write(v: &$t, w: &mut $crate::json_write::Writer<'_>) {
                type This = $t;
                w.open('{');
                w.key("type");
                match v {
                    $( This::$v { $( $f: $bind ),* } => {
                        w.string($tag);
                        $(
                            w.key($key);
                            <$c as $crate::json_shape::Codec<_>>::write($bind, w);
                        )*
                    } )+
                }
                w.close('}');
            }

            fn read(
                x: &serde_json::Value,
                r: &$crate::json_read::Reader<'_>,
                at: &$crate::json_read::Path<'_>,
            ) -> Result<$t, $crate::Error> {
                use $crate::json_read::Path;
                type This = $t;
                let map = $crate::json_shape::object(x, at)?;
                let tag = $crate::json_shape::tag(map, at)?;
                let _ = r;
                $( if tag == $tag {
                    let [_, $($bind),*] = $crate::json_shape::members(x, at, ["type", $($key),*])?;
                    return Ok(This::$v { $(
                        $f: <$c as $crate::json_shape::Codec<_>>::read(
                            $bind, r, &Path::Key(at, $key),
                        )?
                    ),* });
                } )+
                Err(Path::Key(at, "type").refuse(format!("{tag:?} is not a type of this value")))
            }

            fn same(a: &$t, b: &$t) -> bool {
                let text = |v: &$t| {
                    let mut w = $crate::json_write::Writer::bare();
                    Self::write(v, &mut w);
                    w.out
                };
                text(a) == text(b)
            }

            fn schema(defs: &mut $crate::json_shape::Defs) -> serde_json::Value {
                #[allow(dead_code)]
                type This = $t;
                if !defs.contains_key($schema) {
                    defs.insert($schema.into(), serde_json::Value::Null);
                    let of = vec![$( {
                        let mut properties = serde_json::Map::new();
                        properties.insert("type".into(), serde_json::json!({ "const": $tag }));
                        $( properties.insert(
                            $key.into(),
                            $crate::json_shape::schema_of::<$t, _, $c>(
                                #[allow(unreachable_patterns, unused_variables)]
                                |v| match v {
                                    This::$v { $f: $bind, .. } => Some($bind),
                                    _ => None,
                                },
                                defs,
                            ),
                        ); )*
                        $crate::json_shape::exact(serde_json::Value::Object(properties))
                    } ),+];
                    defs.insert($schema.into(), serde_json::json!({ "oneOf": of }));
                }
                serde_json::json!({ "$ref": concat!("#/$defs/", $schema) })
            }
        }
    };
}
pub(crate) use tagged;

/// The schema of the form `C` of the field `_of` gives, which is here for its
/// type.
pub(crate) fn schema_of<E, T, C: Codec<T>>(_of: fn(&E) -> Option<&T>, defs: &mut Defs) -> Value {
    C::schema(defs)
}

/// The `type` of a tagged value.
pub(crate) fn tag<'v>(map: &'v Map<String, Value>, at: &Path<'_>) -> Result<&'v str, Error> {
    let tag = map.get("type").ok_or_else(|| at.missing("type"))?;
    (tag.as_str()).ok_or_else(|| Path::Key(at, "type").refuse("a string is expected"))
}

/// An enum without fields as the name of its variant.
macro_rules! names {
    ($t:path { $( $name:literal = $v:ident ),+ $(,)? }) => {
        impl $crate::json_shape::Scalar for $t {
            fn put(&self, w: &mut $crate::json_write::Writer<'_>) {
                type This = $t;
                w.string(match self {
                    $( This::$v => $name, )+
                });
            }
            fn take(
                x: &serde_json::Value,
                _: &$crate::json_read::Reader<'_>,
                at: &$crate::json_read::Path<'_>,
            ) -> Result<$t, $crate::Error> {
                type This = $t;
                match x.as_str() {
                    $( Some($name) => Ok(This::$v), )+
                    _ => Err(at.refuse(concat!("one of" $(, " ", $name)+, " is expected"))),
                }
            }
            fn same_bits(&self, other: &$t) -> bool {
                self == other
            }
            fn shape(_: &mut $crate::json_shape::Defs) -> serde_json::Value {
                serde_json::json!({ "enum": [$($name),+] })
            }
        }
    };
}
pub(crate) use names;

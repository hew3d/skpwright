// ---- failures

/// Why a call failed: the kind and the message of the library's error, or of
/// an argument that does not read.
#[derive(Debug)]
pub(crate) struct Failure {
    pub(crate) kind: ErrorKind,
    /// Of the kind `Io`: the system's.
    pub(crate) io_kind: Option<std::io::ErrorKind>,
    pub(crate) message: String,
}

impl Failure {
    pub(crate) fn new(kind: ErrorKind, message: impl Into<String>) -> Failure {
        Failure {
            kind,
            io_kind: None,
            message: message.into(),
        }
    }

    pub(crate) fn invalid(message: impl Into<String>) -> Failure {
        Failure::new(ErrorKind::InvalidInput, message)
    }

    /// An argument that a call needs and did not get.
    pub(crate) fn missing(argument: &str) -> Failure {
        Failure::invalid(format!("{argument} is missing"))
    }

    /// The entity of a handle is not in the model.
    pub(crate) fn gone(id: impl fmt::Display) -> Failure {
        Failure::new(
            ErrorKind::NoSuchEntity,
            format!("the model has no entity {id}"),
        )
    }
}

impl From<skpwright::Error> for Failure {
    fn from(e: skpwright::Error) -> Failure {
        Failure {
            kind: e.kind(),
            io_kind: e.io_kind(),
            message: e.to_string(),
        }
    }
}

/// Where a value stands in an argument, for the message that refuses it.
#[derive(Clone, Copy)]
pub(crate) enum At<'a> {
    Argument(&'a str),
    Key(&'a At<'a>, &'a str),
    Item(&'a At<'a>, usize),
}

impl fmt::Display for At<'_> {
    /// The argument's name, and the path in it as a JSON pointer.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            At::Argument(name) => f.write_str(name),
            At::Key(at, key) => {
                let key = key.replace('~', "~0").replace('/', "~1");
                write!(f, "{at}/{key}")
            }
            At::Item(at, i) => write!(f, "{at}/{i}"),
        }
    }
}

impl At<'_> {
    pub(crate) fn refuse(&self, why: impl fmt::Display) -> Failure {
        Failure::invalid(format!("{self}: {why}"))
    }
}

// ---- values

/// The most levels an argument may nest, which a package that builds a
/// [`Value`] itself must hold to: the readers below follow it on the stack.
pub(crate) const LEVELS: usize = 128;

/// A value in the shape of the document.
///
/// `u8` has no form of its own, so that a list of it can be bytes: the
/// generated code gives a single one as a `u32`.
pub(crate) trait ToJson {
    fn give(&self) -> Value;
}

/// A value read from the shape of the document. A 64-bit integer can also be
/// a number, and a key that is left out keeps the type's default.
pub(crate) trait FromJson: Sized {
    fn take(x: &Value, at: &At<'_>) -> Result<Self, Failure>;
}

impl<T: ToJson + ?Sized> ToJson for &T {
    fn give(&self) -> Value {
        (**self).give()
    }
}

impl ToJson for bool {
    fn give(&self) -> Value {
        Value::Bool(*self)
    }
}

impl FromJson for bool {
    fn take(x: &Value, at: &At<'_>) -> Result<bool, Failure> {
        x.as_bool()
            .ok_or_else(|| at.refuse("true or false is expected"))
    }
}

macro_rules! integers {
    ($($t:ty),+) => {$(
        impl ToJson for $t {
            fn give(&self) -> Value {
                Value::from(*self)
            }
        }

        impl FromJson for $t {
            fn take(x: &Value, at: &At<'_>) -> Result<$t, Failure> {
                integer(x, at)
            }
        }
    )+};
}
integers!(u16, u32, i32, usize);

/// A whole number of a type that holds it.
pub(crate) fn integer<T: TryFrom<i64>>(x: &Value, at: &At<'_>) -> Result<T, Failure> {
    x.as_i64()
        .and_then(|n| T::try_from(n).ok())
        .ok_or_else(|| at.refuse("a whole number in the range of the field is expected"))
}

/// A 64-bit integer is its decimal text.
impl ToJson for u64 {
    fn give(&self) -> Value {
        Value::String(self.to_string())
    }
}

impl FromJson for u64 {
    fn take(x: &Value, at: &At<'_>) -> Result<u64, Failure> {
        let text = |s: &str| s.bytes().all(|b| b.is_ascii_digit()).then(|| s.parse().ok());
        x.as_u64()
            .or_else(|| text(x.as_str()?).flatten())
            .ok_or_else(|| at.refuse("a 64-bit integer, as a decimal string, is expected"))
    }
}

macro_rules! floats {
    ($($t:ty: $bits:ty, $narrow:expr);+) => {$(
        /// A number, or the name of one that is not finite.
        impl ToJson for $t {
            fn give(&self) -> Value {
                // The shortest text of a single is another double: it stands
                // when it reads back.
                let short: Option<f64> = format!("{self:?}").parse().ok();
                #[allow(clippy::redundant_closure_call)]
                let short = short.filter(|x| $narrow(*x).to_bits() == self.to_bits());
                match Number::from_f64(short.unwrap_or(f64::from(*self))) {
                    Some(n) => Value::Number(n),
                    None if self.is_infinite() => {
                        Value::from(if *self > 0.0 { "Infinity" } else { "-Infinity" })
                    }
                    None if self.to_bits() == <$t>::NAN.to_bits() => Value::from("NaN"),
                    None => Value::String(format!("NaN:{:x}", self.to_bits())),
                }
            }
        }

        impl FromJson for $t {
            fn take(x: &Value, at: &At<'_>) -> Result<$t, Failure> {
                let named = |s: &str| match s {
                    "NaN" => Some(<$t>::NAN),
                    "Infinity" => Some(<$t>::INFINITY),
                    "-Infinity" => Some(<$t>::NEG_INFINITY),
                    _ => {
                        let bits = <$bits>::from_str_radix(s.strip_prefix("NaN:")?, 16).ok()?;
                        Some(<$t>::from_bits(bits)).filter(|v| v.is_nan())
                    }
                };
                #[allow(clippy::redundant_closure_call)]
                x.as_f64()
                    .map($narrow)
                    .or_else(|| named(x.as_str()?))
                    .ok_or_else(|| at.refuse("a number is expected"))
            }
        }
    )+};
}
floats!(f64: u64, |x: f64| x; f32: u32, |x: f64| x as f32);

impl ToJson for str {
    fn give(&self) -> Value {
        Value::from(self)
    }
}

impl ToJson for String {
    fn give(&self) -> Value {
        self.as_str().give()
    }
}

impl FromJson for String {
    fn take(x: &Value, at: &At<'_>) -> Result<String, Failure> {
        x.as_str()
            .map(str::to_owned)
            .ok_or_else(|| at.refuse("a string is expected"))
    }
}

/// `None` is null.
impl<T: ToJson> ToJson for Option<T> {
    fn give(&self) -> Value {
        self.as_ref().map_or(Value::Null, T::give)
    }
}

impl<T: FromJson> FromJson for Option<T> {
    fn take(x: &Value, at: &At<'_>) -> Result<Option<T>, Failure> {
        match x {
            Value::Null => Ok(None),
            x => T::take(x, at).map(Some),
        }
    }
}

impl<T: ToJson> ToJson for [T] {
    fn give(&self) -> Value {
        Value::Array(self.iter().map(T::give).collect())
    }
}

impl<T: ToJson> ToJson for Vec<T> {
    fn give(&self) -> Value {
        self.as_slice().give()
    }
}

impl<T: FromJson> FromJson for Vec<T> {
    fn take(x: &Value, at: &At<'_>) -> Result<Vec<T>, Failure> {
        let items = array(x, at)?.iter().enumerate();
        items.map(|(i, x)| T::take(x, &At::Item(at, i))).collect()
    }
}

impl<T: ToJson, const N: usize> ToJson for [T; N] {
    fn give(&self) -> Value {
        self.as_slice().give()
    }
}

impl<T: FromJson, const N: usize> FromJson for [T; N] {
    fn take(x: &Value, at: &At<'_>) -> Result<[T; N], Failure> {
        Vec::take(x, at)?
            .try_into()
            .map_err(|_| at.refuse(format!("an array of {N} is expected")))
    }
}

pub(crate) fn array<'v>(x: &'v Value, at: &At<'_>) -> Result<&'v [Value], Failure> {
    x.as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| at.refuse("an array is expected"))
}

/// Bytes as base64.
impl ToJson for [u8] {
    fn give(&self) -> Value {
        Value::String(glue::base64(self))
    }
}

impl ToJson for Vec<u8> {
    fn give(&self) -> Value {
        self.as_slice().give()
    }
}

impl FromJson for Vec<u8> {
    fn take(x: &Value, at: &At<'_>) -> Result<Vec<u8>, Failure> {
        x.as_str()
            .and_then(glue::unbase64)
            .ok_or_else(|| at.refuse("bytes as base64 are expected"))
    }
}

/// The value of a dictionary entry that is eight bytes.
impl ToJson for [u8; 8] {
    fn give(&self) -> Value {
        self.as_slice().give()
    }
}

impl FromJson for [u8; 8] {
    fn take(x: &Value, at: &At<'_>) -> Result<[u8; 8], Failure> {
        Vec::<u8>::take(x, at)?
            .try_into()
            .map_err(|_| at.refuse("8 bytes are expected"))
    }
}

macro_rules! colors {
    ($($n:literal),+) => {$(
        /// A color is its components.
        impl ToJson for [u8; $n] {
            fn give(&self) -> Value {
                self.map(u32::from).give()
            }
        }

        impl FromJson for [u8; $n] {
            fn take(x: &Value, at: &At<'_>) -> Result<[u8; $n], Failure> {
                let mut out = [0; $n];
                for (i, v) in <[u32; $n]>::take(x, at)?.into_iter().enumerate() {
                    out[i] = u8::try_from(v)
                        .map_err(|_| At::Item(at, i).refuse("a number up to 255 is expected"))?;
                }
                Ok(out)
            }
        }
    )+};
}
colors!(3, 4);

macro_rules! pairs {
    ($($t:ty),+) => {$(
        /// A pair of one type is an array of the two.
        impl ToJson for ($t, $t) {
            fn give(&self) -> Value {
                [&self.0, &self.1].give()
            }
        }

        impl FromJson for ($t, $t) {
            fn take(x: &Value, at: &At<'_>) -> Result<($t, $t), Failure> {
                <[$t; 2]>::take(x, at).map(|[a, b]| (a, b))
            }
        }
    )+};
}
pairs!(f32, skpwright::EntityId);

macro_rules! entries {
    ($([$($p:tt)*] $k:ty, $v:ty);+) => {$(
        /// An entry is its key and its value.
        impl<$($p)*> ToJson for ($k, $v) {
            fn give(&self) -> Value {
                object([("key", self.0.give()), ("value", self.1.give())])
            }
        }
    )+};
}
entries!([T: ToJson] String, T; [] u16, Vec<u8>);

macro_rules! read_entries {
    ($([$($p:tt)*] $k:ty, $v:ty);+) => {$(
        impl<$($p)*> FromJson for ($k, $v) {
            fn take(x: &Value, at: &At<'_>) -> Result<($k, $v), Failure> {
                let map = members(x, at, &["key", "value"])?;
                Ok((need(map, "key", at)?, need(map, "value", at)?))
            }
        }
    )+};
}
read_entries!([T: FromJson] String, T; [] u16, Vec<u8>);

/// A handle, an owner or a release as its text.
macro_rules! texts {
    ($($t:ident),+ $(,)?) => {$(
        impl ToJson for skpwright::$t {
            fn give(&self) -> Value {
                Value::String(self.to_string())
            }
        }

        impl FromJson for skpwright::$t {
            fn take(x: &Value, at: &At<'_>) -> Result<skpwright::$t, Failure> {
                let text = x.as_str().ok_or_else(|| at.refuse("a string is expected"))?;
                parse(text, at)
            }
        }
    )+};
}

/// What a text names.
pub(crate) fn parse<T: FromStr<Err = skpwright::Error>>(
    text: &str,
    at: &At<'_>,
) -> Result<T, Failure> {
    text.parse()
        .map_err(|e: skpwright::Error| at.refuse(e.to_string()))
}

// ---- objects

pub(crate) fn object<const N: usize>(members: [(&str, Value); N]) -> Value {
    let members = members.into_iter().map(|(key, v)| (key.to_owned(), v));
    Value::Object(members.collect())
}

/// An enum's value: the name of its variant and the variant's fields.
pub(crate) fn tagged<const N: usize>(name: &str, fields: [(&str, Value); N]) -> Value {
    let mut out: Map<String, Value> = fields
        .into_iter()
        .map(|(key, v)| (key.to_owned(), v))
        .collect();
    out.insert("type".to_owned(), Value::from(name));
    Value::Object(out)
}

/// The members of an object that has no other than `keys`.
pub(crate) fn members<'v>(
    x: &'v Value,
    at: &At<'_>,
    keys: &[&str],
) -> Result<&'v Map<String, Value>, Failure> {
    let map = x
        .as_object()
        .ok_or_else(|| at.refuse("an object is expected"))?;
    match map.keys().find(|k| !keys.contains(&k.as_str())) {
        Some(key) => Err(At::Key(at, key).refuse("the key is not known here")),
        None => Ok(map),
    }
}

/// A member that has to be there.
pub(crate) fn need<T: FromJson>(
    map: &Map<String, Value>,
    key: &str,
    at: &At<'_>,
) -> Result<T, Failure> {
    let x = map
        .get(key)
        .ok_or_else(|| at.refuse(format!("the key {key:?} is missing")))?;
    T::take(x, &At::Key(at, key))
}

/// A member that has to be there, a number up to 255.
fn small(map: &Map<String, Value>, key: &str, at: &At<'_>) -> Result<u8, Failure> {
    let v: u32 = need(map, key, at)?;
    u8::try_from(v).map_err(|_| At::Key(at, key).refuse("a number up to 255 is expected"))
}

/// A member that keeps the value of `held` when it is left out.
pub(crate) fn member<T: FromJson>(
    map: &Map<String, Value>,
    key: &str,
    at: &At<'_>,
    held: &mut T,
) -> Result<(), Failure> {
    if let Some(x) = map.get(key) {
        *held = T::take(x, &At::Key(at, key))?;
    }
    Ok(())
}

/// The name of an enum's variant.
pub(crate) fn tag<'v>(x: &'v Value, at: &At<'_>) -> Result<&'v str, Failure> {
    let map = x
        .as_object()
        .ok_or_else(|| at.refuse("an object is expected"))?;
    let tag = map
        .get("type")
        .ok_or_else(|| at.refuse("the key \"type\" is missing"))?;
    tag.as_str()
        .ok_or_else(|| At::Key(at, "type").refuse("a string is expected"))
}

/// The unnamed field of an enum's variant.
fn payload<'v>(x: &'v Value, at: &At<'_>) -> Result<&'v Value, Failure> {
    let map = members(x, at, &["type", "value"])?;
    map.get("value")
        .ok_or_else(|| at.refuse("the key \"value\" is missing"))
}

/// The value of the JSON text the core crate made of private state.
fn made(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or(Value::Null)
}

// ---- values the table cannot describe

/// A list of dictionary values: a list in it is a bare array.
fn list_give(values: &[skpwright::Value]) -> Value {
    let one = |v: &skpwright::Value| match v {
        skpwright::Value::Array(items) => list_give(items),
        v => v.give(),
    };
    Value::Array(values.iter().map(one).collect())
}

fn list_take(x: &Value, at: &At<'_>) -> Result<Vec<skpwright::Value>, Failure> {
    let one = |(i, x): (usize, &Value)| {
        let at = &At::Item(at, i);
        match x {
            Value::Array(_) => list_take(x, at).map(skpwright::Value::Array),
            x => FromJson::take(x, at),
        }
    };
    array(x, at)?.iter().enumerate().map(one).collect()
}

/// An anchor kept as the file has it is an object of its own members.
impl ToJson for skpwright::OtherAnchor {
    fn give(&self) -> Value {
        made(&glue::other_anchor_json(self))
    }
}

impl FromJson for skpwright::OtherAnchor {
    fn take(x: &Value, at: &At<'_>) -> Result<skpwright::OtherAnchor, Failure> {
        glue::other_anchor_from_json(&x.to_string()).map_err(|e| at.refuse(e.to_string()))
    }
}

/// The hidden field of the display settings, as the key `stored`.
fn rendering_options_hidden(v: &skpwright::RenderingOptions, out: &mut Value) {
    let stored = glue::rendering_options_stored(v);
    if let (Some(text), Some(out)) = (stored, out.as_object_mut()) {
        out.insert("stored".to_owned(), made(&text));
    }
}

fn take_rendering_options_hidden(
    v: &mut skpwright::RenderingOptions,
    x: &Value,
    at: &At<'_>,
) -> Result<(), Failure> {
    glue::set_rendering_options_stored(v, &x.to_string()).map_err(|e| at.refuse(e.to_string()))
}

impl ToJson for skpwright::ReadOptions {
    fn give(&self) -> Value {
        object([
            ("work", self.work_limit().give()),
            ("memory", self.memory_limit().give()),
        ])
    }
}

impl ToJson for skpwright::WriteEnv {
    fn give(&self) -> Value {
        let (unix_time, seed) = glue::write_env_parts(self);
        object([("unix_time", unix_time.give()), ("seed", seed.give())])
    }
}

/// Every placement path, at most `limit` of them, and whether that left some
/// out.
pub(crate) fn walk(mut walk: skpwright::Walk) -> Value {
    let visits: Vec<Value> = walk.by_ref().map(|v| visit_view(&v)).collect();
    object([
        ("visits", Value::Array(visits)),
        ("truncated", walk.truncated().give()),
    ])
}

/// The handle text of the entity made for each label of a document.
pub(crate) fn labels(loaded: &skpwright::Loaded) -> Value {
    let labels = glue::labels(loaded).into_iter();
    Value::Object(
        labels
            .map(|(label, handle)| (label.to_owned(), Value::from(handle)))
            .collect(),
    )
}

/// Where `material`, or a texture of `size`, puts a point of a face. A size
/// counts before a material.
pub(crate) fn uv_at(
    model: &skpwright::Model,
    face: skpwright::FaceId,
    side: skpwright::Side,
    material: Option<skpwright::MaterialId>,
    point: [f64; 3],
    size: Option<[f64; 2]>,
) -> Result<Option<[f64; 2]>, Failure> {
    let map = match (size, material) {
        (Some(size), _) => model.uv_map_sized(face, side, size),
        (None, Some(material)) => model.uv_map(face, side, material),
        (None, None) => return Err(Failure::invalid("neither material nor size is given")),
    };
    Ok(map.map(|m| m.apply(point)))
}

/// What SketchUp does with a finding at a release: the member of the finding
/// for the release's container.
pub(crate) fn effect_by_container(
    finding: &Value,
    release: skpwright::Release,
) -> Result<skpwright::Effect, Failure> {
    let key = match release.container() {
        skpwright::Container::Stream => "in_stream",
        _ => "in_archive",
    };
    let at = &At::Argument("finding");
    let map = finding
        .as_object()
        .ok_or_else(|| at.refuse("an object is expected"))?;
    need(map, key, at)
}

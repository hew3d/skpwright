//! The binary form of the carried values in the private section of a JSON
//! document: fields in order, integers as LEB128, the entries of a map
//! sorted by their packed keys, and what several values share written once.
//! The bytes are the same on 32-bit and 64-bit builds.
//!
//! A change to what a value packs, or to what a fingerprint covers, needs a
//! new [`FORMAT`](crate::json_section::FORMAT).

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

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{BuildHasher, Hash};
use std::sync::Arc;

use crate::budget::{table_bytes, tree_bytes, Budget};
use crate::stream_file::{AttrVal, Layer17, Ptr};

/// Deepest nesting of records and values that unpacks.
const DEPTH: u32 = 128;

/// Packed bytes, with the shared values already written.
#[derive(Default)]
pub(crate) struct Packer {
    pub(crate) out: Vec<u8>,
    bytes: HashMap<usize, usize>,
    layers: HashMap<usize, usize>,
}

/// A reader of packed bytes. Every collection is charged to the budget
/// before it grows.
pub(crate) struct Unpacker<'a> {
    left: &'a [u8],
    budget: &'a Budget,
    depth: u32,
    bytes: Vec<Arc<[u8]>>,
    layers: Vec<Arc<Layer17>>,
}

impl<'a> Unpacker<'a> {
    pub(crate) fn new(bytes: &'a [u8], budget: &'a Budget) -> Unpacker<'a> {
        Unpacker {
            left: bytes,
            budget,
            depth: 0,
            bytes: Vec::new(),
            layers: Vec::new(),
        }
    }

    /// Whether every byte was read.
    pub(crate) fn done(&self) -> bool {
        self.left.is_empty()
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.left.split_at_checked(n)?;
        self.left = rest;
        Some(head)
    }

    fn number(&mut self) -> Option<u64> {
        let mut value = 0u64;
        for shift in (0..70u32).step_by(7) {
            let [b] = *self.take(1)? else { return None };
            let part = u64::from(b & 0x7f);
            let moved = part.checked_shl(shift).unwrap_or(0);
            if moved.checked_shr(shift) != Some(part) {
                return None;
            }
            value |= moved;
            if b & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    /// The length of a collection, charged with the `bytes` one of that
    /// length takes. Every element is one byte at least, `()` alone excepted,
    /// which is never listed.
    fn sized(&mut self, bytes: impl Fn(usize) -> usize) -> Option<usize> {
        let n = usize::try_from(self.number()?).ok()?;
        if n > self.left.len() {
            return None;
        }
        self.budget.charge(n).ok()?;
        self.budget.reserve(bytes(n)).ok()?;
        Some(n)
    }

    /// The length of a list of `T`, charged.
    fn list<T>(&mut self) -> Option<usize> {
        self.sized(|n| n.saturating_mul(std::mem::size_of::<T>()))
    }

    fn deeper<T>(&mut self, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        self.depth = self.depth.saturating_add(1);
        let out = (self.depth <= DEPTH).then(|| read(self)).flatten();
        self.depth = self.depth.saturating_sub(1);
        out
    }
}

/// A value with a packed form.
pub(crate) trait Pack: Sized {
    fn pack(&self, p: &mut Packer);
    /// `None` for bytes that are no such value, and past the budget.
    fn unpack(u: &mut Unpacker<'_>) -> Option<Self>;
}

impl Pack for () {
    fn pack(&self, _: &mut Packer) {}
    fn unpack(_: &mut Unpacker<'_>) -> Option<()> {
        Some(())
    }
}

impl Pack for u64 {
    fn pack(&self, p: &mut Packer) {
        let mut v = *self;
        while v > 0x7f {
            p.out.push(v.to_le_bytes()[0] | 0x80);
            v >>= 7;
        }
        p.out.push(v.to_le_bytes()[0]);
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<u64> {
        u.number()
    }
}

macro_rules! unsigned {
    ($($t:ty),+) => {$(
        impl Pack for $t {
            fn pack(&self, p: &mut Packer) {
                (*self as u64).pack(p);
            }
            fn unpack(u: &mut Unpacker<'_>) -> Option<$t> {
                <$t>::try_from(u.number()?).ok()
            }
        }
    )+};
}
unsigned!(u16, u32, usize);

impl Pack for u8 {
    fn pack(&self, p: &mut Packer) {
        p.out.push(*self);
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<u8> {
        u.take(1)?.first().copied()
    }
}

impl Pack for i32 {
    fn pack(&self, p: &mut Packer) {
        p.out.extend(self.to_le_bytes());
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<i32> {
        Some(i32::from_le_bytes(u.take(4)?.try_into().ok()?))
    }
}

impl Pack for bool {
    fn pack(&self, p: &mut Packer) {
        p.out.push(u8::from(*self));
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<bool> {
        match u8::unpack(u)? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}

impl Pack for f64 {
    fn pack(&self, p: &mut Packer) {
        p.out.extend(self.to_bits().to_le_bytes());
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<f64> {
        let bits = u64::from_le_bytes(u.take(8)?.try_into().ok()?);
        Some(f64::from_bits(bits))
    }
}

impl Pack for f32 {
    fn pack(&self, p: &mut Packer) {
        p.out.extend(self.to_bits().to_le_bytes());
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<f32> {
        let bits = u32::from_le_bytes(u.take(4)?.try_into().ok()?);
        Some(f32::from_bits(bits))
    }
}

impl Pack for String {
    fn pack(&self, p: &mut Packer) {
        self.len().pack(p);
        p.out.extend(self.as_bytes());
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<String> {
        let n = u.list::<u8>()?;
        String::from_utf8(u.take(n)?.to_vec()).ok()
    }
}

impl<T: Pack> Pack for Option<T> {
    fn pack(&self, p: &mut Packer) {
        self.is_some().pack(p);
        if let Some(v) = self {
            v.pack(p);
        }
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Option<T>> {
        Some(match bool::unpack(u)? {
            true => Some(T::unpack(u)?),
            false => None,
        })
    }
}

impl<T: Pack> Pack for Box<T> {
    fn pack(&self, p: &mut Packer) {
        (**self).pack(p);
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Box<T>> {
        u.budget.reserve_of::<T>(1).ok()?;
        T::unpack(u).map(Box::new)
    }
}

impl<T: Pack> Pack for Vec<T> {
    fn pack(&self, p: &mut Packer) {
        self.len().pack(p);
        self.iter().for_each(|v| v.pack(p));
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Vec<T>> {
        let n = u.list::<T>()?;
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(T::unpack(u)?);
        }
        Some(out)
    }
}

impl Pack for Box<[u8]> {
    fn pack(&self, p: &mut Packer) {
        self.len().pack(p);
        p.out.extend(&**self);
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Box<[u8]>> {
        let n = u.list::<u8>()?;
        Some(u.take(n)?.into())
    }
}

impl<T: Pack, const N: usize> Pack for [T; N] {
    fn pack(&self, p: &mut Packer) {
        self.iter().for_each(|v| v.pack(p));
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<[T; N]> {
        let mut out = Vec::with_capacity(N);
        for _ in 0..N {
            out.push(T::unpack(u)?);
        }
        out.try_into().ok()
    }
}

macro_rules! tuple {
    ($($t:ident $n:tt),+) => {
        impl<$($t: Pack),+> Pack for ($($t,)+) {
            fn pack(&self, p: &mut Packer) {
                $(self.$n.pack(p);)+
            }
            fn unpack(u: &mut Unpacker<'_>) -> Option<Self> {
                Some(($($t::unpack(u)?,)+))
            }
        }
    };
}
tuple!(A 0, B 1);
tuple!(A 0, B 1, C 2);

impl<K: Pack + Ord, V: Pack> Pack for BTreeMap<K, V> {
    fn pack(&self, p: &mut Packer) {
        self.len().pack(p);
        for (k, v) in self {
            k.pack(p);
            v.pack(p);
        }
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Self> {
        let n = u.sized(tree_bytes::<K, V>)?;
        let mut out = BTreeMap::new();
        for _ in 0..n {
            out.insert(K::unpack(u)?, V::unpack(u)?);
        }
        Some(out)
    }
}

impl<K: Pack + Ord> Pack for BTreeSet<K> {
    fn pack(&self, p: &mut Packer) {
        self.len().pack(p);
        self.iter().for_each(|k| k.pack(p));
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Self> {
        let n = u.sized(tree_bytes::<K, ()>)?;
        let mut out = BTreeSet::new();
        for _ in 0..n {
            out.insert(K::unpack(u)?);
        }
        Some(out)
    }
}

/// The packed form of a key, which orders the entries of a hash map.
fn key_bytes(key: &impl Pack) -> Vec<u8> {
    let mut p = Packer::default();
    key.pack(&mut p);
    p.out
}

impl<K: Pack + Eq + Hash, V: Pack, S: BuildHasher + Default> Pack for HashMap<K, V, S> {
    fn pack(&self, p: &mut Packer) {
        let mut entries: Vec<(Vec<u8>, &V)> = self.iter().map(|(k, v)| (key_bytes(k), v)).collect();
        entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        entries.len().pack(p);
        for (key, value) in entries {
            p.out.extend(key);
            value.pack(p);
        }
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Self> {
        let n = u.sized(table_bytes::<K, V>)?;
        let mut out = HashMap::with_capacity_and_hasher(n, S::default());
        for _ in 0..n {
            out.insert(K::unpack(u)?, V::unpack(u)?);
        }
        Some(out)
    }
}

impl<K: Pack + Eq + Hash, S: BuildHasher + Default> Pack for HashSet<K, S> {
    fn pack(&self, p: &mut Packer) {
        let mut keys: Vec<Vec<u8>> = self.iter().map(key_bytes).collect();
        keys.sort_unstable();
        keys.len().pack(p);
        keys.into_iter().for_each(|key| p.out.extend(key));
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Self> {
        let n = u.sized(table_bytes::<K, ()>)?;
        let mut out = HashSet::with_capacity_and_hasher(n, S::default());
        for _ in 0..n {
            out.insert(K::unpack(u)?);
        }
        Some(out)
    }
}

/// The place of a shared value among those written, and whether it is new.
fn place(held: &mut HashMap<usize, usize>, address: usize) -> (usize, bool) {
    let next = held.len();
    let place = *held.entry(address).or_insert(next);
    (place, place == next)
}

macro_rules! shared {
    ($t:ty, $held:ident, $write:expr, $read:expr) => {
        /// The value where it is first met, and its place after.
        impl Pack for Arc<$t> {
            fn pack(&self, p: &mut Packer) {
                let address = Arc::as_ptr(self).cast::<u8>().addr();
                let (place, new) = place(&mut p.$held, address);
                place.pack(p);
                if new {
                    #[allow(clippy::redundant_closure_call)]
                    $write(self, p);
                }
            }
            fn unpack(u: &mut Unpacker<'_>) -> Option<Self> {
                let place = usize::unpack(u)?;
                if let Some(held) = u.$held.get(place) {
                    return Some(held.clone());
                }
                if place != u.$held.len() {
                    return None;
                }
                #[allow(clippy::redundant_closure_call)]
                let new: Self = $read(u)?;
                u.$held.push(new.clone());
                Some(new)
            }
        }
    };
}
shared!(
    [u8],
    bytes,
    |b: &Arc<[u8]>, p: &mut Packer| {
        b.len().pack(p);
        p.out.extend(&**b);
    },
    |u: &mut Unpacker<'_>| {
        let n = u.list::<u8>()?;
        Some(Arc::<[u8]>::from(u.take(n)?))
    }
);
shared!(
    Layer17,
    layers,
    |l: &Arc<Layer17>, p: &mut Packer| (**l).pack(p),
    |u: &mut Unpacker<'_>| {
        u.budget.reserve_of::<Layer17>(1).ok()?;
        Layer17::unpack(u).map(Arc::new)
    }
);

/// The packed form of a struct: its fields in order, every one of them named
/// or it does not compile.
macro_rules! pack_struct {
    ($t:path { $($f:ident),+ $(,)? }) => {
        impl $crate::pack::Pack for $t {
            fn pack(&self, p: &mut $crate::pack::Packer) {
                type This = $t;
                let This { $($f),+ } = self;
                $($crate::pack::Pack::pack($f, p);)+
            }
            fn unpack(u: &mut $crate::pack::Unpacker<'_>) -> Option<Self> {
                type This = $t;
                $(let $f = $crate::pack::Pack::unpack(u)?;)+
                Some(This { $($f),+ })
            }
        }
    };
}
pub(crate) use pack_struct;

/// The packed form of a struct of one unnamed field.
macro_rules! pack_newtype {
    ($($t:ident),+ $(,)?) => {$(
        impl $crate::pack::Pack for $t {
            fn pack(&self, p: &mut $crate::pack::Packer) {
                $crate::pack::Pack::pack(&self.0, p);
            }
            fn unpack(u: &mut $crate::pack::Unpacker<'_>) -> Option<Self> {
                $crate::pack::Pack::unpack(u).map($t)
            }
        }
    )+};
}
pub(crate) use pack_newtype;

/// The packed form of an enum: a number per variant, then its fields.
macro_rules! pack_enum {
    ($t:path { $($n:literal = $v:ident $(($($f:ident),+))? $({$($g:ident),+})?),+ $(,)? }) => {
        impl $crate::pack::Pack for $t {
            fn pack(&self, p: &mut $crate::pack::Packer) {
                type This = $t;
                match self {
                    $(This::$v $(($($f),+))? $({$($g),+})? => {
                        p.out.push($n);
                        $($($crate::pack::Pack::pack($f, p);)+)?
                        $($($crate::pack::Pack::pack($g, p);)+)?
                    })+
                }
            }
            fn unpack(u: &mut $crate::pack::Unpacker<'_>) -> Option<Self> {
                type This = $t;
                let n = <u8 as $crate::pack::Pack>::unpack(u)?;
                match n {
                    $($n => {
                        $($(let $f = $crate::pack::Pack::unpack(u)?;)+)?
                        $($(let $g = $crate::pack::Pack::unpack(u)?;)+)?
                        Some(This::$v $(($($f),+))? $({$($g),+})?)
                    })+
                    _ => None,
                }
            }
        }
    };
}
pub(crate) use pack_enum;

/// The packed form of an `Arc` that nothing else shares.
macro_rules! pack_arc {
    ($($t:ty),+ $(,)?) => {$(
        impl $crate::pack::Pack for std::sync::Arc<$t> {
            fn pack(&self, p: &mut $crate::pack::Packer) {
                $crate::pack::Pack::pack(&**self, p);
            }
            fn unpack(u: &mut $crate::pack::Unpacker<'_>) -> Option<Self> {
                $crate::pack::Pack::unpack(u).map(std::sync::Arc::new)
            }
        }
    )+};
}
pub(crate) use pack_arc;

// ---- the structs of the readers that carried values hold

/// An object pointer. A carried value holds no object, only a null pointer
/// or a number.
impl Pack for Ptr {
    fn pack(&self, p: &mut Packer) {
        let id = match self {
            Ptr::Ref(id) => Some(*id),
            Ptr::Null | Ptr::New(_) => None,
        };
        id.pack(p);
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Ptr> {
        Some(Option::unpack(u)?.map_or(Ptr::Null, Ptr::Ref))
    }
}

impl Pack for crate::stream_ar::S16 {
    fn pack(&self, p: &mut Packer) {
        self.0.pack(p);
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Self> {
        Vec::unpack(u).map(crate::stream_ar::S16)
    }
}

pack_struct!(crate::stream_file::Pre { attrs, pid });
pack_struct!(Layer17 {
    pre,
    name,
    hidden,
    zero,
    pid2,
    internal,
    two,
    rgba,
    empty,
    kind,
    colorize,
    opacity,
    use_opacity,
    tail,
    style,
});
pack_struct!(crate::stream_file::OptionSet { name, entries });
pack_struct!(crate::stream_file::Entry { key, value });

impl Pack for AttrVal {
    fn pack(&self, p: &mut Packer) {
        macro_rules! of {
            ($n:literal $(, $v:expr)?) => {{
                p.out.push($n);
                $($v.pack(p);)?
            }};
        }
        match self {
            AttrVal::Nil => of!(0),
            AttrVal::I32(v) => of!(1, v),
            AttrVal::F32(v) => of!(2, v),
            AttrVal::F64(v) => of!(3, v),
            AttrVal::Bool(v) => of!(4, v),
            AttrVal::Time(v) => of!(5, v),
            AttrVal::Str(v) => of!(6, v),
            AttrVal::Array(v) => of!(7, v),
            AttrVal::Raw8(v) => of!(8, v),
            AttrVal::Vec3(v) => of!(9, v),
            AttrVal::Dir3(v) => of!(10, v),
            AttrVal::Xform(v) => of!(11, v),
        }
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<AttrVal> {
        Some(match u8::unpack(u)? {
            0 => AttrVal::Nil,
            1 => AttrVal::I32(Pack::unpack(u)?),
            2 => AttrVal::F32(Pack::unpack(u)?),
            3 => AttrVal::F64(Pack::unpack(u)?),
            4 => AttrVal::Bool(Pack::unpack(u)?),
            5 => AttrVal::Time(Pack::unpack(u)?),
            6 => AttrVal::Str(Pack::unpack(u)?),
            7 => AttrVal::Array(u.deeper(Pack::unpack)?),
            8 => AttrVal::Raw8(Pack::unpack(u)?),
            9 => AttrVal::Vec3(Pack::unpack(u)?),
            10 => AttrVal::Dir3(Pack::unpack(u)?),
            11 => AttrVal::Xform(Pack::unpack(u)?),
            _ => return None,
        })
    }
}

pack_struct!(crate::archive_tree::Record { tag, body });

impl Pack for crate::archive_tree::Body {
    fn pack(&self, p: &mut Packer) {
        use crate::archive_tree::Body;
        match self {
            Body::Leaf(b) => {
                p.out.push(0);
                b.pack(p);
            }
            Body::Kids(k) => {
                p.out.push(1);
                k.pack(p);
            }
        }
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Self> {
        use crate::archive_tree::Body;
        match u8::unpack(u)? {
            0 => Vec::unpack(u).map(Body::Leaf),
            1 => u.deeper(Vec::unpack).map(Body::Kids),
            _ => None,
        }
    }
}

pack_struct!(crate::archive_catalogue::FileRecord {
    meta,
    section,
    tag,
    bytes
});

impl Pack for crate::Release {
    fn pack(&self, p: &mut Packer) {
        self.to_string().pack(p);
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Self> {
        String::unpack(u)?.parse().ok()
    }
}

// `derived` is compared with what a write derives: without it every item of
// a style counts as one that changed.
pack_struct!(crate::stream_build::StyleItems {
    release,
    items,
    strokes_at,
    derived
});

pack_enum!(crate::stream_file::StyleVal {
    0 = U8(v), 1 = U32(v), 2 = Rgba(v), 3 = F32(v), 4 = F64(v), 5 = Ptr(v),
});
pack_struct!(crate::stream_file::StyleItem {
    id,
    values,
    strokes
});
pack_struct!(crate::stream_file::Strokes17 {
    numbers,
    a,
    b,
    c,
    variants,
    lengths,
    images
});
pack_struct!(crate::settings::StyleItem { id, value });
pack_enum!(crate::settings::StyleValue {
    0 = Bool(v),
    1 = Int(v),
    2 = Double(v),
    3 = Color(v),
    4 = Other { kind, text },
});
pack_struct!(crate::settings::Strokes {
    dropout_length,
    fade_factor,
    width,
    halo,
    halo_length,
    variants,
    lengths,
    images,
});
pack_struct!(crate::settings::WorkingStyle {
    settings,
    items,
    strokes,
    as_read,
    hatch_as_read,
    modified_as_read,
    stream,
    active_as_read,
    active_changed,
});
pack_struct!(crate::features::RenderHatch {
    color,
    x_scale,
    y_scale,
    rotation,
    pat_name,
    lines,
    texture_slots,
});
pack_struct!(crate::features::HatchLine {
    angle,
    origin,
    shift,
    offset,
    dashes
});
pack_struct!(crate::twin::FogTwins { start, end });

impl<T: Pack + crate::twin::Length> Pack for crate::twin::Twin<T> {
    fn pack(&self, p: &mut Packer) {
        self.held().pack(p);
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Self> {
        Some(match Option::<(T, T)>::unpack(u)? {
            Some((inches, meters)) => crate::twin::Twin::new(inches, meters),
            None => Default::default(),
        })
    }
}

impl Pack for crate::settings::RenderingOptions {
    fn pack(&self, p: &mut Packer) {
        use crate::settings::RoValue;
        for (_, value) in self.values() {
            match value {
                None => p.out.push(0),
                Some(RoValue::Bool(v)) => (1u8, v).pack(p),
                Some(RoValue::U32(v)) => (2u8, v).pack(p),
                Some(RoValue::Rgba(v)) => (3u8, v).pack(p),
                Some(RoValue::F64(v)) => (4u8, v).pack(p),
                Some(RoValue::F32(v)) => (5u8, v).pack(p),
            }
        }
        self.fog_twins.pack(p);
    }
    fn unpack(u: &mut Unpacker<'_>) -> Option<Self> {
        use crate::settings::{RenderingOptions, RoValue, RO_FIELDS};
        let mut out = RenderingOptions::default();
        for field in RO_FIELDS {
            let value = match u8::unpack(u)? {
                0 => continue,
                1 => RoValue::Bool(Pack::unpack(u)?),
                2 => RoValue::U32(Pack::unpack(u)?),
                3 => RoValue::Rgba(Pack::unpack(u)?),
                4 => RoValue::F64(Pack::unpack(u)?),
                5 => RoValue::F32(Pack::unpack(u)?),
                _ => return None,
            };
            out.set(field.name, value);
        }
        out.fog_twins = Pack::unpack(u)?;
        Some(out)
    }
}

pack_enum!(crate::Owner {
    0 = Model,
    1 = Definition(a),
    2 = Material(a),
    3 = Layer(a),
    4 = Face(a, b),
    5 = Vertex(a, b),
    6 = Edge(a, b),
    7 = Curve(a, b),
    8 = Instance(a, b),
    9 = Image(a, b),
    10 = SectionPlane(a, b),
    11 = GuidePoint(a, b),
    12 = Polyline(a, b),
    13 = Guide(a),
    14 = Text(a),
    15 = Dimension(a),
    16 = RadialDimension(a),
    17 = RenderingOptions,
    18 = CurrentStyle,
    19 = Axes,
    20 = ShadowInfo,
    21 = LineStyle(a),
    22 = Scene(a),
    23 = SceneRendering(a),
    24 = LayerFolder(a),
    25 = HatchPattern(a),
    26 = Style(a),
    27 = SceneShadowInfo(a),
    28 = SceneAxes(a),
    29 = Materials,
    30 = Layers,
    31 = Definitions,
    32 = Scenes,
    33 = Styles,
    34 = LineStyles,
    35 = HatchPatterns,
    36 = Environments,
});
pack_enum!(crate::constants::EntityKind {
    0 = Edge, 1 = Face, 2 = Curve, 3 = Instance, 4 = Image, 5 = SectionPlane, 6 = Guide,
    7 = GuidePoint, 8 = Polyline, 9 = Text, 10 = Dimension, 11 = RadialDimension, 12 = Snap,
    13 = Drawn, 14 = Anchored,
});

#[cfg(test)]
mod tests {
    use super::*;

    fn there_and_back<T: Pack + PartialEq + std::fmt::Debug>(v: T) {
        let mut p = Packer::default();
        v.pack(&mut p);
        let budget = Budget::unlimited();
        let mut u = Unpacker::new(&p.out, &budget);
        assert_eq!(T::unpack(&mut u), Some(v));
        assert!(u.done());
        // A cut block is no value, and never a panic.
        for n in 0..p.out.len() {
            let mut u = Unpacker::new(&p.out[..n], &budget);
            assert!(T::unpack(&mut u).is_none() || u.done());
        }
    }

    #[test]
    fn values_come_back() {
        for n in [0, 1, 0x7f, 0x80, u64::from(u32::MAX), u64::MAX] {
            there_and_back(n);
        }
        there_and_back((i32::MIN, -0.0f64, 1.5f32));
        there_and_back((Some(String::from("né")), None::<u16>, vec![[1u8, 2]; 3]));
        there_and_back(HashMap::<u64, Vec<u8>>::from([(300, vec![1]), (2, vec![])]));
        there_and_back(BTreeMap::from([(None, 1usize), (Some(4usize), 2)]));
        there_and_back(AttrVal::Array(vec![AttrVal::Nil, AttrVal::Raw8([7; 8])]));
    }

    #[test]
    fn a_number_past_64_bits_is_refused() {
        let budget = Budget::unlimited();
        let long = [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02];
        assert_eq!(u64::unpack(&mut Unpacker::new(&long, &budget)), None);
    }

    #[test]
    fn shared_bytes_are_written_once_and_shared_again() {
        let one: Arc<[u8]> = vec![9u8; 1000].into();
        let list = vec![
            (String::from("a"), one.clone()),
            (String::from("b"), one),
            (String::from("c"), Arc::from(vec![9u8; 1000])),
        ];
        let mut p = Packer::default();
        list.pack(&mut p);
        assert!(p.out.len() < 2100, "{}", p.out.len());
        let budget = Budget::unlimited();
        let back = Vec::<(String, Arc<[u8]>)>::unpack(&mut Unpacker::new(&p.out, &budget)).unwrap();
        assert_eq!(back, list);
        assert!(Arc::ptr_eq(&back[0].1, &back[1].1));
    }

    #[test]
    fn nesting_past_the_limit_is_refused() {
        let nested = |n: usize| (0..n).fold(AttrVal::Nil, |v, _| AttrVal::Array(vec![v]));
        there_and_back(nested(128));
        let mut p = Packer::default();
        nested(129).pack(&mut p);
        let budget = Budget::unlimited();
        assert_eq!(AttrVal::unpack(&mut Unpacker::new(&p.out, &budget)), None);
    }
}

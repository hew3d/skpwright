//! The rows of the property table and the comparison classes.

use serde_json::Value;

use crate::check::{Check, Diff};
use crate::load::num;

/// What a getter gives, in the dump's terms.
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Num(f64),
    /// Numbers of a point, a matrix or a list of them, read flat.
    Nums(Vec<f64>),
    Int(i64),
    Bool(bool),
    Str(String),
    Color([u8; 4]),
    /// Whether there is an object where the dump holds one or null.
    Present(bool),
    /// The name or the content key of what is referred to.
    Ref(Option<String>),
    /// References in no order.
    Set(Vec<String>),
    Null,
}

/// How a dump value and a getter's are held equal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Class {
    /// Equal bits for numbers, equal text, equal flags.
    Exact,
    /// Numbers within so many units in the last place.
    Ulp(u64),
    /// Within so many units in the last place, or an absolute difference at
    /// most this.
    UlpOr(u64, f64),
    /// An absolute difference at most this.
    Tol(f64),
    /// A relative difference at most this.
    Rel(f64),
    /// 8-bit color channels equal.
    Byte,
    /// A reference, by the content key of what it points to.
    Ref,
    /// An unordered collection, as a multiset.
    Set,
    /// A persistent id, in the files where ids are compared.
    Pid,
    /// A file name, the getter's cut to its base name.
    BaseName,
}

/// One dump key.
pub struct Row<S> {
    pub key: &'static str,
    pub class: Class,
    /// The major release that first stores the field; 0 for every one.
    pub since: u32,
    /// SketchUp assigns the value on open, so the file has nothing to give.
    pub unstored: bool,
    /// The class in a converted file, where it differs.
    pub converted: Option<Class>,
    pub get: fn(&Check, S) -> Option<Val>,
}

pub const fn row<S>(key: &'static str, class: Class, get: fn(&Check, S) -> Option<Val>) -> Row<S> {
    Row {
        key,
        class,
        since: 0,
        unstored: false,
        converted: None,
        get,
    }
}

impl<S> Row<S> {
    /// The getter may answer `None` for a file older than `release`, which
    /// does not store the field.
    pub const fn stored_from(mut self, release: u32) -> Self {
        self.since = release;
        self
    }

    /// A converted file is held to `class` instead.
    pub const fn in_converted(mut self, class: Class) -> Self {
        self.converted = Some(class);
        self
    }

    /// The class the row has in the file being compared.
    pub fn class_in(&self, check: &Check) -> Class {
        match self.converted {
            Some(class) if check.converted => class,
            _ => self.class,
        }
    }

    /// The getter may answer `None`: the value is not a stored one.
    pub const fn not_stored(mut self) -> Self {
        self.unstored = true;
        self
    }
}

/// The rows of one kind, or of kinds that share them.
pub struct Table<S: 'static> {
    pub kinds: &'static [&'static str],
    pub rows: &'static [Row<S>],
}

impl<S> Table<S> {
    pub fn keys(&self) -> impl Iterator<Item = String> + '_ {
        self.kinds
            .iter()
            .flat_map(|kind| self.rows.iter().map(move |r| format!("{kind}.{}", r.key)))
    }
}

/// The properties of a pair that differ. A key the dump does not hold, as
/// one the console does not offer, is passed over. A getter answering `None`
/// against a value is a mismatch, unless the row says why it may: the file's
/// release does not store the field, or no file stores it.
pub fn compare<S: Copy>(
    check: &Check,
    table: &Table<S>,
    kind: &str,
    dump: &Value,
    subject: S,
) -> Vec<Diff> {
    let mut out = Vec::new();
    for row in table.rows {
        let Some(value) = dump.get(row.key) else {
            continue;
        };
        if row.class == Class::Pid && !check.ids_compared() {
            continue;
        }
        let property = format!("{kind}.{}", row.key);
        if crate::PENDING_RERUN.contains(&property.as_str()) {
            continue;
        }
        let got = (row.get)(check, subject);
        let excused = row.unstored || row.since > check.major;
        if got.is_none() && (excused || value.is_null()) {
            continue;
        }
        check.note(&property, value);
        if !got
            .as_ref()
            .is_some_and(|got| agrees(check, row.class_in(check), value, got))
        {
            out.push(Diff {
                property,
                dump: value.to_string(),
                got: got.map_or_else(|| "None".into(), |got| format!("{got:?}")),
            });
        }
    }
    out
}

/// The numbers of a value, lists read flat.
pub fn flat(value: &Value, into: &mut Vec<f64>) -> Option<()> {
    match value.as_array() {
        Some(list) => list.iter().try_for_each(|v| flat(v, into)),
        None => {
            into.push(num(value)?);
            Some(())
        }
    }
}

/// The units in the last place between two numbers of one sign.
fn ulps(a: f64, b: f64) -> u64 {
    let order = |x: f64| {
        let bits = x.to_bits() as i64;
        if bits < 0 {
            i64::MIN - bits
        } else {
            bits
        }
    };
    order(a).abs_diff(order(b))
}

fn number(class: Class, a: f64, b: f64) -> bool {
    if a.is_nan() || b.is_nan() {
        return a.is_nan() && b.is_nan();
    }
    match class {
        Class::Ulp(n) => ulps(a, b) <= n,
        Class::UlpOr(n, x) => ulps(a, b) <= n || (a - b).abs() <= x,
        Class::Tol(x) => a == b || (a - b).abs() <= x,
        Class::Rel(x) => a == b || (a - b).abs() <= x * a.abs().max(b.abs()),
        _ => a.to_bits() == b.to_bits(),
    }
}

fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

pub fn agrees(check: &Check, class: Class, dump: &Value, got: &Val) -> bool {
    match got {
        Val::Num(x) => num(dump).is_some_and(|d| number(class, d, *x)),
        Val::Nums(xs) => {
            let mut d = Vec::new();
            flat(dump, &mut d).is_some()
                && d.len() == xs.len()
                && d.iter().zip(xs).all(|(&a, &b)| number(class, a, b))
        }
        Val::Int(x) => dump.as_i64() == Some(*x),
        Val::Bool(x) => dump.as_bool() == Some(*x),
        Val::Str(x) => {
            let x = if class == Class::BaseName {
                base_name(x)
            } else {
                x
            };
            dump.as_str() == Some(x)
        }
        Val::Color(c) => {
            let channels = c.map(|c| Value::from(u64::from(c)));
            dump.as_array().is_some_and(|d| d[..] == channels[..])
        }
        Val::Present(x) => dump.is_null() != *x,
        Val::Ref(x) => check.dump_ref(dump) == *x,
        Val::Set(xs) => {
            let mut got = xs.clone();
            let mut want: Vec<String> = dump
                .as_array()
                .into_iter()
                .flatten()
                .map(|v| check.dump_ref(v).unwrap_or_default())
                .collect();
            got.sort();
            want.sort();
            dump.is_array() && got == want
        }
        Val::Null => dump.is_null(),
    }
}

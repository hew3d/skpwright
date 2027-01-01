//! The C package: `skpwright_api.h` and the glue behind it.
//!
//! A call returns 0, or 100 and the number of the error's kind. What it
//! gives goes through its last parameters. `src/support.rs` of the crate,
//! written by hand, holds what the glue calls.

use std::fmt::Write;

use crate::generate::api::{name_in, Api, Call, Language, On};
use crate::generate::{rust, values, Emitter, Output, MARK};
use crate::names::snake;
use crate::shape::{Class, Rule, Shape};
use crate::surface::{Argument, Value};
use crate::Finding;

mod d9;

pub struct C;

const TESTS: &str = "crates/skpwright-capi/tests/c";
const SOURCE: &str = "crates/skpwright-capi/src/generated";
const INCLUDE: &str = "crates/skpwright-capi/include";

/// The width of a comment's text in the header.
const WIDTH: usize = 76;

impl Emitter for C {
    fn directories(&self) -> &[&str] {
        &[SOURCE, INCLUDE, TESTS]
    }

    fn build_test(&self) -> &str {
        "crates/skpwright-capi/tests/c/build.c"
    }

    fn language(&self) -> Language {
        Language::C
    }

    fn files(&self, api: &Api) -> Result<Vec<Output>, Vec<Finding>> {
        let mut findings = Vec::new();
        let mut functions = Vec::new();
        for call in &api.calls {
            let Some(name) = call.name(Language::C) else {
                continue;
            };
            match function(name, call, api) {
                Ok(f) => functions.push(f),
                Err(text) => findings.push(Finding::new(&call.item, format!("in C: {text}"))),
            }
        }
        if !findings.is_empty() {
            return Err(findings);
        }
        let tests = d9::program(api)?;
        let file = |path: String, text| Output { path, text };
        Ok(vec![
            file(
                format!("{INCLUDE}/skpwright_api.h"),
                header(api, &functions),
            ),
            file(format!("{SOURCE}/calls.rs"), glue(api, &functions)),
            file(format!("{SOURCE}/values.rs"), values::module(api)),
            file(format!("{TESTS}/d9.c"), tests),
        ])
    }
}

/// A function as the header and the glue have it.
struct Function {
    name: String,
    doc: String,
    /// The parameters: the C declaration, and the Rust name and type.
    params: Vec<(String, String, String)>,
    /// The Rust statements of the body.
    body: String,
}

/// The C name of a type.
fn c_name<'a>(api: &'a Api, name: &str) -> Result<&'a str, String> {
    api.type_of(name)
        .and_then(|t| name_in(&t.names, Language::C))
        .ok_or_else(|| format!("`{name}` has no name"))
}

/// The C type of a number and of a 64-bit integer.
fn number(s: &Shape) -> Result<&'static str, String> {
    Ok(match s.name.as_deref().unwrap_or_default() {
        "u8" => "uint8_t",
        "u16" => "uint16_t",
        "u32" => "uint32_t",
        "i32" => "int32_t",
        "u64" => "uint64_t",
        "usize" => "size_t",
        "f32" => "float",
        "f64" => "double",
        other => return Err(format!("`{other}` has no C type")),
    })
}

/// The type of a value that crosses as itself: in C and in the glue.
fn plain(api: &Api, rule: Rule, s: &Shape) -> Result<(String, String), String> {
    let name = s.name.as_deref().unwrap_or_default();
    Ok(match rule {
        Rule::Number | Rule::Int64 => (number(s)?.to_string(), name.to_string()),
        Rule::Bool => ("bool".to_string(), "bool".to_string()),
        Rule::Handle => {
            let c = c_name(api, name)?.to_string();
            (c.clone(), c)
        }
        // An integer in the glue: a caller can pass any.
        Rule::Enum => (c_name(api, name)?.to_string(), "c_int".to_string()),
        _ => return Err(format!("{rule:?} is not a plain value")),
    })
}

/// The value inside an `Option`, or the value.
fn inner(v: &Value) -> &Shape {
    match v.crossing.optional {
        true => v.shape.item.as_deref().unwrap_or(&v.shape),
        false => &v.shape,
    }
}

fn item(s: &Shape) -> Result<&Shape, String> {
    s.item
        .as_deref()
        .ok_or_else(|| "a list of nothing".to_string())
}

/// How many numbers a value of nested arrays holds.
fn count(s: &Shape) -> usize {
    let inside = s.item.as_deref().map_or(1, count);
    s.len.unwrap_or(1) * inside
}

impl Function {
    fn param(&mut self, c: String, name: &str, ty: impl Into<String>) {
        self.params.push((c, name.to_string(), ty.into()));
    }

    fn say(&mut self, text: impl AsRef<str>) {
        self.body.push_str(text.as_ref());
        self.body.push('\n');
    }

    /// An argument: its parameters, and the variable of its name that holds
    /// it.
    fn argument(&mut self, api: &Api, a: &Argument) -> Result<(), String> {
        let name = name_in(&a.names, Language::C).unwrap_or(&a.name);
        let held = &a.name;
        let (v, s) = (&a.value, inner(&a.value));
        let optional = v.crossing.optional;
        let maybe = if optional { "maybe_" } else { "" };
        match v.crossing.rule {
            rule @ (Rule::Number | Rule::Int64 | Rule::Bool | Rule::Handle | Rule::Enum) => {
                let (c, ty) = plain(api, rule, s)?;
                let (value, read) = match rule {
                    Rule::Handle => ("v.into()", true),
                    Rule::Enum => ("numbered(v, NAME)?", true),
                    _ => ("v", false),
                };
                let value = value.replace("NAME", &format!("{name:?}"));
                if optional {
                    self.param(format!("const {c} *{name}"), name, format!("*const {ty}"));
                    let given = format!("{name}.as_ref().copied()");
                    let value = match rule {
                        Rule::Handle => format!("{given}.map(Into::into)"),
                        Rule::Enum => {
                            format!("match {given} {{ None => None, Some(v) => Some({value}) }}")
                        }
                        _ => given,
                    };
                    self.say(format!("let {held}: {} = {value};", rust::owned(&v.shape)));
                } else {
                    self.param(format!("{c} {name}"), name, ty);
                    if read || held != name {
                        let value = value.replace("v.into()", &format!("{name}.into()"));
                        let value = value.replace("(v,", &format!("({name},"));
                        let value = if value == "v" {
                            name.to_string()
                        } else {
                            value
                        };
                        self.say(format!("let {held}: {} = {value};", rust::owned(s)));
                    }
                }
            }
            Rule::String | Rule::Path => {
                self.param(format!("const char *{name}"), name, "*const c_char");
                self.say(format!("let {held} = {maybe}read_text({name}, {name:?})?;"));
            }
            Rule::IdText | Rule::Release => {
                self.param(format!("const char *{name}"), name, "*const c_char");
                self.say(match optional {
                    true => format!(
                        "let {held}: {} = match maybe_read_text({name}, {name:?})? {{ None => None, Some(v) => Some(parse(v, &At::Argument({name:?}))?) }};",
                        rust::owned(&v.shape)
                    ),
                    false => format!(
                        "let {held}: {} = parse(read_text({name}, {name:?})?, &At::Argument({name:?}))?;",
                        rust::owned(s)
                    ),
                });
            }
            Rule::Json | Rule::Options => {
                self.param(format!("const char *{name}"), name, "*const c_char");
                let owned = rust::owned(&v.shape);
                let default = match (v.crossing.rule, optional) {
                    (Rule::Options, _) => Some(options_default(api, s)?),
                    (_, true) => Some("None".to_string()),
                    _ => None,
                };
                self.say(match default {
                    Some(default) => format!(
                        "let {held}: {owned} = match maybe_read_json({name}, {name:?})? {{ None => {default}, Some(v) => {} }};",
                        rust::take_json(a, name, "&v")
                    ),
                    None => format!(
                        "let {held}: {owned} = {};",
                        rust::take_json(a, name, &format!("&read_json({name}, {name:?})?"))
                    ),
                });
            }
            Rule::Bytes => {
                self.param(format!("const uint8_t *{name}"), name, "*const u8");
                let len = format!("{name}_len");
                self.param(format!("size_t {len}"), &len, "usize");
                self.say(format!(
                    "let {held} = {maybe}slice({name}, {len}, {name:?})?;"
                ));
                // The crate takes the bytes, or a view of the caller's.
                if !s.borrowed {
                    self.say(match optional {
                        true => format!("let {held} = {held}.map(<[u8]>::to_vec);"),
                        false => format!("let {held} = {held}.to_vec();"),
                    });
                }
            }
            Rule::Array => {
                let n = count(s);
                self.param(format!("const double {name}[{n}]"), name, "*const f64");
                self.say(format!(
                    "let {held}: {} = {maybe}flat({name}, {name:?})?;",
                    rust::owned(&v.shape)
                ));
            }
            Rule::List | Rule::Keep => {
                let of = item(s)?;
                let len = format!("{name}_count");
                match of.class.as_str() {
                    "handle" => {
                        let (c, ty) = plain(api, Rule::Handle, of)?;
                        self.param(format!("const {c} *{name}"), name, format!("*const {ty}"));
                    }
                    "id_text" => self.param(
                        format!("const char *const *{name}"),
                        name,
                        "*const *const c_char",
                    ),
                    other => return Err(format!("a list of {other} has no form as an argument")),
                }
                self.param(format!("size_t {len}"), &len, "usize");
                let read = match of.class.as_str() {
                    "handle" => "handles",
                    _ => "parsed",
                };
                self.say(format!(
                    "let {held}: {} = {maybe}{read}({name}, {len}, {name:?})?;",
                    rust::owned(&v.shape)
                ));
            }
            Rule::Points | Rule::PointPairs => {
                let len = format!("{name}_count");
                self.param(format!("const double *{name}"), name, "*const f64");
                self.param(format!("size_t {len}"), &len, "usize");
                self.say(format!(
                    "let {held}: {} = flats({name}, {len}, {name:?})?;",
                    rust::owned(s)
                ));
            }
            Rule::Rings => {
                let (lengths, len) = (format!("{name}_lengths"), format!("{name}_count"));
                self.param(format!("const double *{name}"), name, "*const f64");
                self.param(format!("const size_t *{lengths}"), &lengths, "*const usize");
                self.param(format!("size_t {len}"), &len, "usize");
                self.say(format!(
                    "let {held}: {} = rings({name}, {lengths}, {len}, {name:?})?;",
                    rust::owned(s)
                ));
            }
            rule => return Err(format!("{rule:?} has no form as an argument")),
        }
        Ok(())
    }

    /// The parameters a result goes through, cleared before anything can
    /// fail, and the statements that fill them from `value`.
    fn result(&mut self, api: &Api, v: &Value) -> Result<String, String> {
        self.out(api, v, "value", "out")
    }

    fn out(&mut self, api: &Api, v: &Value, value: &str, out: &str) -> Result<String, String> {
        let s = inner(v);
        let optional = v.crossing.optional;
        // A value with no pointer to be NULL has a flag beside it.
        let flagged = |f: &mut Function, put: String| -> String {
            if !optional {
                return put.replace('$', value);
            }
            let present = format!("{out}_present");
            f.param(format!("bool *{present}"), &present, "*mut bool");
            f.say(format!("clear({present});"));
            format!(
                "if let Some(v) = {value} {{ {} put({present}, true); }}",
                put.replace('$', "v")
            )
        };
        let some = |put: String| match optional {
            true => format!("if let Some(v) = {value} {{ {} }}", put.replace('$', "v")),
            false => put.replace('$', value),
        };
        Ok(match v.crossing.rule {
            rule @ (Rule::Number | Rule::Int64 | Rule::Bool | Rule::Handle | Rule::Enum) => {
                let (c, ty) = plain(api, rule, s)?;
                self.param(format!("{c} *{out}"), out, format!("*mut {ty}"));
                self.say(format!("clear({out});"));
                let value = match rule {
                    Rule::Handle => "$.into()",
                    Rule::Enum => "number_of($)?",
                    _ => "$",
                };
                flagged(self, format!("put({out}, {value});"))
            }
            Rule::Array => {
                let n = count(s);
                let of = item(s)?;
                if of.class == "handle" {
                    let (c, ty) = plain(api, Rule::Handle, of)?;
                    self.param(format!("{c} {out}[{n}]"), out, format!("*mut {ty}"));
                    self.say(format!("clear_all({out}, {n});"));
                    flagged(self, format!("put_all({out}, $.map(Into::into));"))
                } else {
                    self.param(format!("double {out}[{n}]"), out, "*mut f64");
                    self.say(format!("clear_all({out}, {n});"));
                    flagged(self, format!("put_flat({out}, &$);"))
                }
            }
            Rule::String | Rule::IdText | Rule::Release => {
                self.param(format!("char **{out}"), out, "*mut *mut c_char");
                self.say(format!("clear({out});"));
                some(match v.crossing.rule {
                    Rule::String => format!("put_text({out}, $.as_ref());"),
                    _ => format!("put_text({out}, &$.to_string());"),
                })
            }
            Rule::Json | Rule::Options | Rule::View | Rule::Views | Rule::Walk => {
                self.param(format!("char **{out}"), out, "*mut *mut c_char");
                self.say(format!("clear({out});"));
                format!("put_json({out}, &{});", rust::give(&v.shape, value))
            }
            Rule::Bytes => {
                let len = format!("{out}_len");
                self.param(format!("uint8_t **{out}"), out, "*mut *mut u8");
                self.param(format!("size_t *{len}"), &len, "*mut usize");
                self.say(format!("clear({out}); clear({len});"));
                some(format!("put_bytes({out}, {len}, $.to_vec());"))
            }
            Rule::Points => {
                let len = format!("{out}_count");
                self.param(format!("double **{out}"), out, "*mut *mut f64");
                self.param(format!("size_t *{len}"), &len, "*mut usize");
                self.say(format!("clear({out}); clear({len});"));
                some(format!("put_flats({out}, {len}, &$);"))
            }
            Rule::List => {
                let of = item(s)?;
                let len = format!("{out}_count");
                let (put, one) = match of.class.as_str() {
                    "handle" | "enum" => {
                        let rule = if of.class == "enum" {
                            Rule::Enum
                        } else {
                            Rule::Handle
                        };
                        let (c, ty) = plain(api, rule, of)?;
                        self.param(format!("{c} **{out}"), out, format!("*mut *mut {ty}"));
                        match rule {
                            Rule::Enum => ("put_list", "number_of(v)"),
                            _ => ("put_list", "Ok(v.into())"),
                        }
                    }
                    "id_text" | "release" | "string" => {
                        self.param(format!("char ***{out}"), out, "*mut *mut *mut c_char");
                        ("put_texts", "v.to_string()")
                    }
                    "number" => {
                        let (c, ty) = plain(api, Rule::Number, of)?;
                        self.param(format!("{c} **{out}"), out, format!("*mut *mut {ty}"));
                        ("put_list", "Ok(v)")
                    }
                    other => return Err(format!("a list of {other} has no form as a result")),
                };
                self.param(format!("size_t *{len}"), &len, "*mut usize");
                self.say(format!("clear({out}); clear({len});"));
                let items = if s.borrowed {
                    "$.iter().copied()"
                } else {
                    "$.into_iter()"
                };
                let failing = if put == "put_list" { "?" } else { "" };
                some(format!(
                    "{put}({out}, {len}, {items}.map(|v| {one})){failing};"
                ))
            }
            Rule::Tuple => {
                let mut binds = Vec::new();
                let mut puts = String::new();
                for (s, crossing) in s.items.iter().zip(&v.crossing.members) {
                    // Each member is named after its kind.
                    let kind = s
                        .name
                        .as_deref()
                        .and_then(|n| api.type_of(n)?.kind.as_deref());
                    let kind = kind.ok_or("a tuple's member has no name")?;
                    let member = Value {
                        shape: s.clone(),
                        crossing: crossing.clone(),
                    };
                    puts.push_str(&self.out(api, &member, kind, &format!("out_{kind}"))?);
                    binds.push(kind);
                }
                format!("let ({}) = {value}; {puts}", binds.join(", "))
            }
            Rule::Model => {
                self.param(
                    format!("skpwright_model **{out}"),
                    out,
                    "*mut *mut SkpwrightModel",
                );
                self.say(format!("clear({out});"));
                some(format!("put_model({out}, $);"))
            }
            Rule::Written => {
                let (len, notes) = (format!("{out}_len"), format!("{out}_notes"));
                self.param(format!("uint8_t **{out}"), out, "*mut *mut u8");
                self.param(format!("size_t *{len}"), &len, "*mut usize");
                self.param(format!("char **{notes}"), &notes, "*mut *mut c_char");
                self.say(format!("clear({out}); clear({len}); clear({notes});"));
                format!(
                    "put_json({notes}, &Value::Array({value}.notes.iter().map(note_view).collect())); put_bytes({out}, {len}, {value}.bytes);"
                )
            }
            Rule::Loaded => {
                let (notes, labels) = (format!("{out}_notes"), format!("{out}_labels"));
                self.param(
                    format!("skpwright_model **{out}"),
                    out,
                    "*mut *mut SkpwrightModel",
                );
                self.param(format!("char **{notes}"), &notes, "*mut *mut c_char");
                self.param(format!("char **{labels}"), &labels, "*mut *mut c_char");
                self.say(format!("clear({out}); clear({notes}); clear({labels});"));
                format!(
                    "put_json({labels}, &labels(&{value})); put_json({notes}, &Value::Array({value}.notes.iter().map(note_view).collect())); put_model({out}, {value}.model);"
                )
            }
            rule => return Err(format!("{rule:?} has no form as a result")),
        })
    }
}

/// The options a call runs with when it is given none.
fn options_default(api: &Api, s: &Shape) -> Result<String, String> {
    let name = s.name.as_deref().unwrap_or_default();
    let constructor = api.type_of(name).and_then(|t| t.constructor.as_deref());
    let constructor = constructor.ok_or_else(|| format!("`{name}` has no constructor"))?;
    Ok(format!("skpwright::{name}::{constructor}()"))
}

fn function(name: &str, call: &Call, api: &Api) -> Result<Function, String> {
    let mut f = Function {
        name: name.to_string(),
        doc: call.doc.to_string(),
        params: Vec::new(),
        body: String::new(),
    };
    let changes = call.on.changes();
    if !matches!(call.on, On::Nothing) {
        let (c, rust) = match changes {
            true => ("skpwright_model *m", "*mut SkpwrightModel"),
            false => ("const skpwright_model *m", "*const SkpwrightModel"),
        };
        f.param(c.to_string(), "m", rust);
    }
    if let On::Entity { kind, .. } = call.on {
        let kind = api.kind(kind).ok_or("its kind has no handle")?;
        let c = c_name(api, kind.id)?;
        f.param(format!("{c} id"), "id", c);
    }
    // The results are cleared first, and come last in the list.
    let mut results = Function {
        name: String::new(),
        doc: String::new(),
        params: Vec::new(),
        body: String::new(),
    };
    let put = match &call.returns {
        Some(v) => Some(results.result(api, v)?),
        None => None,
    };
    f.body.push_str(&results.body);
    if let On::Entity { kind, .. } = call.on {
        let id = api.kind(kind).map(|k| k.id).unwrap_or_default();
        f.say(format!("let id: skpwright::{id} = id.into();"));
    }
    for a in &call.args {
        f.argument(api, a)?;
    }
    let value = rust::invoke(call, "model", "id", |a| a.name.clone());
    // An argument can point into a text the model owns, which a change ends:
    // `change` frees it once the call is made.
    let value = match (changes, &put) {
        (true, Some(_)) => format!("change(m, |model| Ok({value}))?"),
        (true, None) => format!("change(m, |model| {{ {value}; Ok(()) }})?"),
        (false, _) => {
            if !matches!(call.on, On::Nothing) {
                f.say("let model = model_ref(m)?;");
            }
            value
        }
    };
    match put {
        Some(put) => {
            f.say(format!("let value = {value};"));
            f.say(put);
        }
        None => f.say(format!("{value};")),
    }
    f.params.append(&mut results.params);
    let mut names: Vec<_> = f.params.iter().map(|p| p.1.as_str()).collect();
    names.sort_unstable();
    if let Some(twice) = names.windows(2).find(|w| w[0] == w[1]) {
        return Err(format!("two parameters are named `{}`", twice[0]));
    }
    Ok(f)
}

fn put(out: &mut String, text: std::fmt::Arguments) {
    // A string takes every write.
    let _ = writeln!(out, "{text}");
}

// ---- the glue

fn glue(api: &Api, functions: &[Function]) -> String {
    let mut out = format!(
        "// {MARK}\n\n\
         //! The calls of `skpwright_api.h`.\n\n\
         use std::ffi::{{c_char, c_int}};\n\n\
         use serde_json::Value;\n\n\
         use super::values::*;\n\
         use crate::support::*;\n\
         use crate::SkpwrightModel;\n\n"
    );
    for k in &api.kinds {
        let Ok(c) = c_name(api, k.id) else { continue };
        let id = k.id;
        let (field, within) = match k.in_container {
            true => ("pub within: u32,", "id.within"),
            false => ("", "0"),
        };
        let (bind, set) = match k.in_container {
            true => ("(within, n)", "within,"),
            false => ("(_, n)", ""),
        };
        put(&mut out, format_args!(
            "#[repr(C)]\n#[derive(Clone, Copy)]\n#[allow(non_camel_case_types)]\npub struct {c} {{ {field} pub n: u32 }}\n\n\
             impl From<{c}> for skpwright::{id} {{ fn from(id: {c}) -> Self {{ Parts::from_parts({within}, id.n) }} }}\n\n\
             impl From<skpwright::{id}> for {c} {{ fn from(id: skpwright::{id}) -> Self {{ let {bind} = id.parts(); {c} {{ {set} n }} }} }}\n"
        ));
    }
    for (name, t) in &api.surface.types {
        if t.class != Some(Class::Enum) || t.exclude.is_some() {
            continue;
        }
        let of = |arrow: fn(&str, u32) -> String| -> String {
            t.variants
                .iter()
                .map(|v| {
                    arrow(
                        &format!("skpwright::{name}::{}", v.name),
                        v.number.unwrap_or(0),
                    )
                })
                .collect()
        };
        let numbers = of(|v, n| format!("{v} => {n},"));
        let named = of(|v, n| format!("{n} => {v},"));
        let rest = if t.non_exhaustive {
            "_ => return None,"
        } else {
            ""
        };
        put(&mut out, format_args!(
            "impl Numbered for skpwright::{name} {{\n\
             fn number(self) -> Option<c_int> {{ Some(match self {{ {numbers} {rest} }}) }}\n\
             fn of_number(n: c_int) -> Option<Self> {{ Some(match n {{ {named} _ => return None }}) }}\n}}\n"
        ));
    }
    let arms = |f: &dyn Fn(&str) -> String| -> String {
        api.kinds
            .iter()
            .map(|k| format!("{:?} => {},", k.word, f(k.id)))
            .collect()
    };
    put(&mut out, format_args!(
        "/// The text of the handle of a kind, from its numbers.\n\
         pub(crate) fn handle_text(kind: &str, within: u32, n: u32) -> Option<String> {{ Some(match kind {{ {} _ => return None }}) }}\n",
        arms(&|id| format!("skpwright::{id}::from_parts(within, n).to_string()"))
    ));
    put(&mut out, format_args!(
        "/// The numbers of the handle of a kind, from its text.\n\
         pub(crate) fn handle_parts(kind: &str, text: &str) -> Option<Result<(u32, u32), skpwright::Error>> {{ Some(match kind {{ {} _ => return None }}) }}\n",
        arms(&|id| format!("text.parse::<skpwright::{id}>().map(Parts::parts)"))
    ));
    for f in functions {
        let params: Vec<_> = f
            .params
            .iter()
            .map(|p| format!("{}: {}", p.1, p.2))
            .collect();
        put(&mut out, format_args!(
            "#[no_mangle]\npub unsafe extern \"C\" fn {}({}) -> c_int {{\ncall(|| {{\n{}Ok(())\n}})\n}}\n",
            f.name,
            params.join(", "),
            f.body
        ));
    }
    out
}

// ---- the header

/// A comment of the header, wrapped.
fn comment(out: &mut String, text: &str) {
    let text = text.replace("*/", "* /");
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > WIDTH {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    lines.push(line);
    put(out, format_args!("/* {} */", lines.join("\n * ")));
}

fn header(api: &Api, functions: &[Function]) -> String {
    let mut out = format!("/* {MARK} */\n");
    out.push_str(include_str!("../../templates/api_head.h"));
    for (name, c) in &api.surface.constants {
        if let (Some(c_name), Some(literal)) = (name_in(&c.names, Language::C), &c.literal) {
            comment(&mut out, &c.doc);
            put(&mut out, format_args!("#define {c_name} {literal}\n"));
        } else {
            debug_assert!(c.exclude.is_some(), "{name} has no number");
        }
    }
    put(&mut out, format_args!("/* ---- handles ---- */\n"));
    for k in &api.kinds {
        let Ok(c) = c_name(api, k.id) else { continue };
        comment(&mut out, &k.handle.doc);
        let within = if k.in_container {
            "uint32_t within; "
        } else {
            ""
        };
        put(
            &mut out,
            format_args!("typedef struct {c} {{ {within}uint32_t n; }} {c};\n"),
        );
    }
    put(&mut out, format_args!("/* ---- enums ---- */\n"));
    for (name, t) in &api.surface.types {
        if t.class != Some(Class::Enum) || t.exclude.is_some() {
            continue;
        }
        let Ok(c) = c_name(api, name) else { continue };
        comment(&mut out, &t.doc);
        put(&mut out, format_args!("typedef enum {c} {{"));
        let prefix = snake(name).to_uppercase();
        for (i, v) in t.variants.iter().enumerate() {
            let mut doc = String::new();
            comment(&mut doc, &v.doc);
            for line in doc.lines() {
                put(&mut out, format_args!("    {line}"));
            }
            let comma = if i + 1 < t.variants.len() { "," } else { "" };
            put(
                &mut out,
                format_args!(
                    "    SKPWRIGHT_{prefix}_{} = {}{comma}",
                    v.json.to_uppercase(),
                    v.number.unwrap_or(0)
                ),
            );
        }
        put(&mut out, format_args!("}} {c};\n"));
    }
    put(&mut out, format_args!("/* ---- calls ---- */\n"));
    for f in functions {
        comment(&mut out, &f.doc);
        let start = format!("int {}(", f.name);
        let indent = " ".repeat(4);
        let mut line = start;
        for (i, p) in f.params.iter().enumerate() {
            let end = if i + 1 < f.params.len() { "," } else { ");" };
            let space = if i == 0 { "" } else { " " };
            if line.len() + space.len() + p.0.len() + end.len() > WIDTH + 2 {
                put(&mut out, format_args!("{}", line));
                line = format!("{indent}{}{end}", p.0);
            } else {
                line.push_str(&format!("{space}{}{end}", p.0));
            }
        }
        if f.params.is_empty() {
            line.push_str("void);");
        }
        put(&mut out, format_args!("{line}\n"));
    }
    out.push_str(include_str!("../../templates/api_tail.h"));
    out
}

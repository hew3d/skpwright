//! The Python package: the glue of the native module, the `TypedDict`s and
//! type stubs, the submodules of the value types and the generated tests.
//!
//! `src/support.rs` of the crate, written by hand, holds what the glue calls;
//! `src/lib.rs` holds the module and the members that came before the table.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::generate::api::{name_in, Api, Call, Kind, Language, On, Target};
use crate::generate::{rust, values, Emitter, Output, MARK};
use crate::names::snake;
use crate::shape::{Class, Form, Rule, Shape};
use crate::surface::{Argument, Json, Role, TypeItem, Value, VariantForm};
use crate::Finding;

mod stubs;
mod tests;

pub struct Python;

const SOURCE: &str = "bindings/python/src/generated";
const PACKAGE: &str = "bindings/python/python/skpwright";
const TESTS: &str = "bindings/python/tests";

/// The calls that run with the interpreter released.
const DETACHED: &[&str] = &[
    "Model::parse",
    "Model::parse_with",
    "Model::read",
    "Model::read_with",
    "Model::from_json",
    "Model::from_json_with",
    "Model::to_json_with",
    "Model::to_bytes",
    "Model::write",
    "Model::validate",
    "verify",
    "verify_with",
    "inspect_with",
];

impl Emitter for Python {
    fn directories(&self) -> &[&str] {
        &[SOURCE, PACKAGE, TESTS]
    }

    fn build_test(&self) -> &str {
        "bindings/python/tests/test_build.py"
    }

    fn language(&self) -> Language {
        Language::Python
    }

    fn files(&self, api: &Api) -> Result<Vec<Output>, Vec<Finding>> {
        let mut findings = Vec::new();
        let forms = Forms::new(api);
        let mut glue = Glue::default();
        for call in &api.calls {
            let Some(name) = call.name(Language::Python) else {
                continue;
            };
            // A read takes its limits as an optional last argument: where
            // there is a form that takes them, the plain name runs it too.
            let limited = format!("{}_with", call.item);
            let limited = api.calls.iter().find(|c| c.item == limited);
            if let Err(text) = glue.add(api, &forms, name, limited.unwrap_or(call)) {
                findings.push(Finding::new(&call.item, format!("in Python: {text}")));
            }
        }
        findings.extend(glue.clashes(api));
        if !findings.is_empty() {
            return Err(findings);
        }
        let file = |path: String, text| Output { path, text };
        let mut files = vec![
            file(format!("{SOURCE}/calls.rs"), glue.module(api, &forms)),
            file(format!("{SOURCE}/values.rs"), values::module(api)),
        ];
        files.extend(
            stubs::files(api, &glue)
                .into_iter()
                .map(|(name, text)| file(format!("{PACKAGE}/{name}"), text)),
        );
        files.push(file(
            format!("{TESTS}/test_generated.py"),
            tests::module(api),
        ));
        Ok(files)
    }
}

pub(super) fn put(out: &mut String, text: std::fmt::Arguments) {
    // A string takes every write.
    let _ = writeln!(out, "{text}");
}

/// The Python name of a type.
pub(super) fn type_name<'a>(api: &'a Api, name: &'a str) -> &'a str {
    api.type_of(name)
        .and_then(|t| name_in(&t.names, Language::Python))
        .unwrap_or(name)
}

/// The submodule that holds the functions of a type.
pub(super) fn submodule(api: &Api, owner: &str) -> String {
    api.type_of(owner)
        .and_then(|t| t.python_module.clone())
        .unwrap_or_else(|| snake(type_name(api, owner)))
}

/// The name of the class of a kind.
pub(super) fn class_of<'a>(api: &'a Api, kind: &Kind<'a>) -> String {
    type_name(api, &format!("{}Ref", kind.name)).to_string()
}

// ---- where bytes are

/// Which values hold bytes, where the document has base64.
struct Forms {
    types: BTreeSet<String>,
}

fn is_bytes8(s: &Shape) -> bool {
    s.class == "array"
        && s.len == Some(8)
        && s.item
            .as_deref()
            .is_some_and(|i| i.name.as_deref() == Some("u8"))
}

fn member_shapes(t: &TypeItem) -> Vec<&Shape> {
    let fields = t
        .fields
        .iter()
        .chain(t.variants.iter().flat_map(|v| &v.fields));
    let mut out: Vec<&Shape> = fields.filter_map(|f| f.shape.as_ref()).collect();
    if t.class == Some(Class::View) {
        out.extend(
            t.methods
                .values()
                .filter(|m| m.role == Some(Role::Member))
                .filter_map(|m| m.returns.as_ref().map(|r| &r.shape)),
        );
    }
    out
}

impl Forms {
    fn new(api: &Api) -> Forms {
        let mut types = BTreeSet::new();
        loop {
            let before = types.len();
            for (name, t) in &api.surface.types {
                let holds = |s: &Shape| {
                    let mut found = false;
                    s.visit(&mut |s| {
                        found |= s.class == "bytes"
                            || is_bytes8(s)
                            || s.name.as_ref().is_some_and(|n| types.contains(n));
                    });
                    found
                };
                if t.exclude.is_none()
                    && t.class != Some(Class::Written)
                    && member_shapes(t).into_iter().any(holds)
                {
                    types.insert(name.clone());
                }
            }
            if types.len() == before {
                return Forms { types };
            }
        }
    }

    fn static_name(name: &str) -> String {
        format!("FORM_{}", snake(name).to_uppercase())
    }

    /// An expression of type `&'static Form`.
    fn of(&self, s: &Shape) -> String {
        const PLAIN: &str = "&PLAIN";
        if s.class == "bytes" || is_bytes8(s) {
            return "&BYTES".to_string();
        }
        let item = || s.item.as_deref().map_or(PLAIN.to_string(), |i| self.of(i));
        match s.class.as_str() {
            "option" => item(),
            "list" | "array" if s.name.is_none() => match item() {
                inner if inner == PLAIN => inner,
                inner => format!("&Form::List({inner})"),
            },
            // An entry: its key and its value.
            "tuple" => match s.items.get(1).map(|i| self.of(i)) {
                Some(inner) if inner != PLAIN => {
                    format!("&Form::Object(&[(\"value\", {inner})])")
                }
                _ => PLAIN.to_string(),
            },
            _ => match &s.name {
                Some(name) if self.types.contains(name) => format!("&{}", Forms::static_name(name)),
                _ => PLAIN.to_string(),
            },
        }
    }

    fn statics(&self, api: &Api) -> String {
        let mut out = String::new();
        for name in &self.types {
            let Some(t) = api.type_of(name) else { continue };
            let object = |fields: Vec<(&str, String)>| {
                let members: Vec<_> = fields
                    .iter()
                    .filter(|(_, form)| form != "&PLAIN")
                    .map(|(key, form)| format!("({key:?}, {form})"))
                    .collect();
                format!("Form::Object(&[{}])", members.join(", "))
            };
            let value = if t.class == Some(Class::View) {
                object(
                    t.methods
                        .iter()
                        .filter(|(_, m)| m.role == Some(Role::Member))
                        .filter_map(|(k, m)| {
                            Some((k.as_str(), self.of(&m.returns.as_ref()?.shape)))
                        })
                        .collect(),
                )
            } else if t.variants.is_empty() {
                match t.fields.as_slice() {
                    [f] if f.name == "0" => {
                        let inner = f.shape.as_ref().map_or("&PLAIN".into(), |s| self.of(s));
                        format!("Form::List({inner})")
                    }
                    fields => object(
                        fields
                            .iter()
                            .filter_map(|f| Some((f.name.as_str(), self.of(f.shape.as_ref()?))))
                            .collect(),
                    ),
                }
            } else {
                let tags: Vec<_> = t
                    .variants
                    .iter()
                    .filter_map(|v| {
                        let members: Vec<(&str, String)> = v
                            .fields
                            .iter()
                            .filter_map(|f| {
                                let key = match v.form {
                                    VariantForm::Tuple => "value",
                                    _ => f.name.as_str(),
                                };
                                Some((key, self.of(f.shape.as_ref()?)))
                            })
                            .collect();
                        members
                            .iter()
                            .any(|(_, f)| f != "&PLAIN")
                            .then(|| format!("({:?}, &{})", v.json, object(members)))
                    })
                    .collect();
                format!("Form::Tagged(&[{}])", tags.join(", "))
            };
            put(
                &mut out,
                format_args!("static {}: Form = {value};", Forms::static_name(name)),
            );
        }
        out
    }
}

/// A form as a function has it: the reference is made when the crate is
/// built, so that it lives as long as the statics it names.
fn in_body(form: String) -> String {
    match form.starts_with("&Form::") {
        true => format!("const {{ {form} }}"),
        false => form,
    }
}

// ---- the glue

/// A method or a function as the glue and the stubs have it.
pub(super) struct Method {
    pub name: String,
    pub doc: String,
    /// Each parameter's Python name, the annotation and whether it can be
    /// left out.
    pub params: Vec<(String, String, bool)>,
    pub returns: String,
    pub is_static: bool,
    rust: String,
}

#[derive(Default)]
pub(super) struct Glue {
    /// The methods of `Model`.
    pub model: Vec<Method>,
    /// The methods of the class of each kind, by the kind's word.
    pub entities: BTreeMap<String, Vec<Method>>,
    /// The functions of the package.
    pub functions: Vec<Method>,
    /// The functions of each submodule.
    pub modules: BTreeMap<String, Vec<Method>>,
}

/// The name of a parameter.
fn param_name(a: &Argument) -> &str {
    name_in(&a.names, Language::Python).unwrap_or(&a.name)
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

/// The call an options object is made with when none is given.
fn options_default(api: &Api, s: &Shape) -> Result<String, String> {
    let name = s.name.as_deref().unwrap_or_default();
    let constructor = api.type_of(name).and_then(|t| t.constructor.as_deref());
    let constructor = constructor.ok_or_else(|| format!("`{name}` has no constructor"))?;
    Ok(format!("skpwright::{name}::{constructor}()"))
}

/// The statements that make an argument's variable of its parameter, and the
/// parameter's Rust type.
fn argument(
    api: &Api,
    forms: &Forms,
    call: &Call,
    a: &Argument,
    body: &mut String,
) -> Result<String, String> {
    let name = param_name(a);
    let held = &a.name;
    let (v, s) = (&a.value, inner(&a.value));
    let optional = v.crossing.optional;
    let maybe = |ty: String| match optional {
        true => format!("Option<{ty}>"),
        false => ty,
    };
    // Turns the parameter into the variable, through `one` on the value.
    let mapped = |body: &mut String, ty: String, one: String| {
        let value = match optional {
            true => format!("match {name} {{ None => None, Some(v) => Some({one}) }}"),
            false => one.replacen('$', name, 1),
        };
        let value = value.replace('$', "v");
        put(body, format_args!("let {held}: {ty} = {value};"));
    };
    let owned = rust::owned(&v.shape);
    let at = format!("&At::Argument({name:?})");
    Ok(match v.crossing.rule {
        Rule::Number | Rule::Int64 | Rule::Bool | Rule::String | Rule::Path => {
            if call.item.starts_with("Model::from_json") && v.crossing.rule == Rule::String {
                mapped(body, owned, format!("json_text($, {name:?})?"));
                maybe("Text".to_string())
            } else {
                if held != name {
                    put(body, format_args!("let {held} = {name};"));
                }
                owned
            }
        }
        Rule::Bytes => {
            mapped(body, owned, "$.to_vec()".to_string());
            maybe("PyBackedBytes".to_string())
        }
        Rule::Handle | Rule::IdText | Rule::Release => {
            mapped(body, owned, format!("parse(&$, {at})?"));
            maybe("String".to_string())
        }
        Rule::Enum => {
            mapped(
                body,
                owned,
                format!("FromJson::take(&Value::String($), {at})?"),
            );
            maybe("String".to_string())
        }
        Rule::Array => {
            let ty = if s.name.is_some() {
                let len = s.len.unwrap_or_default();
                mapped(
                    body,
                    owned,
                    format!("skpwright::{}($)", s.name.as_deref().unwrap_or_default()),
                );
                format!("[f64; {len}]")
            } else {
                if held != name {
                    put(body, format_args!("let {held} = {name};"));
                }
                rust::owned(s)
            };
            maybe(ty)
        }
        Rule::List | Rule::Keep => {
            let of = item(s)?;
            match of.class.as_str() {
                "handle" | "id_text" | "release" => {
                    mapped(body, owned, format!("parse_all(&$, {at})?"));
                }
                other => return Err(format!("a list of {other} has no form as an argument")),
            }
            maybe("Vec<String>".to_string())
        }
        Rule::Points | Rule::PointPairs | Rule::Rings => {
            if held != name {
                put(body, format_args!("let {held} = {name};"));
            }
            rust::owned(s)
        }
        Rule::Json | Rule::Options => {
            let form = in_body(forms.of(s));
            let value = format!("from_py(&$, {form}, {at})?");
            let take = if s.name.is_none() && s.class == "json" {
                value.clone()
            } else {
                format!("FromJson::take(&{value}, {at})?")
            };
            let default = match (v.crossing.rule, optional) {
                (Rule::Options, _) => Some(options_default(api, s)?),
                (_, true) => Some("None".to_string()),
                _ => None,
            };
            let take = take.replace('$', "v");
            let value = match default {
                Some(default) if !optional => {
                    format!("match {name} {{ None => {default}, Some(v) => {take} }}")
                }
                Some(_) => format!("match {name} {{ None => None, Some(v) => Some({take}) }}"),
                None => take.replace("&v,", &format!("&{name},")),
            };
            put(body, format_args!("let {held}: {owned} = {value};"));
            match optional || v.crossing.rule == Rule::Options {
                true => "Option<Bound<'_, PyAny>>".to_string(),
                false => "Bound<'_, PyAny>".to_string(),
            }
        }
        rule => return Err(format!("{rule:?} has no form as an argument")),
    })
}

/// An expression of type `Py<PyAny>` for `value`, the result of a call.
fn result(forms: &Forms, v: &Value, value: &str) -> Result<String, String> {
    let s = inner(v);
    if v.crossing.optional {
        let some = Value {
            shape: s.clone(),
            crossing: crate::shape::Crossing {
                optional: false,
                ..v.crossing.clone()
            },
        };
        let one = result(forms, &some, "v")?;
        return Ok(format!(
            "match {value} {{ None => __py.None(), Some(v) => {one} }}"
        ));
    }
    Ok(match v.crossing.rule {
        Rule::Number | Rule::Int64 | Rule::Bool => format!("py_object(__py, {value})?"),
        Rule::String => format!("py_text(__py, {value}.as_ref())"),
        Rule::Handle | Rule::IdText | Rule::Release => {
            format!("py_text(__py, &{value}.to_string())")
        }
        Rule::Enum => format!("py_plain(__py, &{value}.give())?"),
        Rule::Bytes => format!("py_bytes(__py, {value}.as_ref())"),
        Rule::Array => {
            let of = item(s)?;
            if s.name.is_some() {
                format!("py_tuple(__py, {value}.0)?")
            } else if of.class == "handle" {
                format!("py_tuple(__py, {value}.map(|v| v.to_string()))?")
            } else if of.class == "array" {
                format!("py_nested(__py, &{value})?")
            } else {
                format!("py_tuple(__py, {value})?")
            }
        }
        Rule::Points => format!("py_points(__py, {value}.iter())?"),
        Rule::List => {
            let of = item(s)?;
            let one = match of.class.as_str() {
                "handle" | "id_text" | "release" => "py_text(__py, &v.to_string())",
                "string" => "py_text(__py, v.as_ref())",
                "enum" => "py_plain(__py, &v.give())?",
                "number" | "bool" | "int64" => "py_object(__py, v)?",
                other => return Err(format!("a list of {other} has no form as a result")),
            };
            let items = if s.borrowed {
                ".iter().copied()"
            } else {
                ".into_iter()"
            };
            format!("py_list(__py, {value}{items}.map(|v| -> Result<_, Fail> {{ Ok({one}) }}))?")
        }
        Rule::Json | Rule::Options | Rule::View | Rule::Views | Rule::Walk => {
            let form = match (v.crossing.rule, s.name.as_deref()) {
                (Rule::Views, _) => format!("&Form::List({})", forms.of(item(s)?)),
                (Rule::Walk, _) => "&PLAIN".to_string(),
                _ => forms.of(s),
            };
            let form = in_body(form);
            format!("py_shaped(__py, &{}, {form})?", rust::give(&v.shape, value))
        }
        Rule::Tuple => {
            let mut binds = Vec::new();
            let mut puts = Vec::new();
            for (i, (s, crossing)) in s.items.iter().zip(&v.crossing.members).enumerate() {
                let member = Value {
                    shape: s.clone(),
                    crossing: crossing.clone(),
                };
                puts.push(result(forms, &member, &format!("v{i}"))?);
                binds.push(format!("v{i}"));
            }
            format!(
                "{{ let ({}) = {value}; py_tuple(__py, [{}])? }}",
                binds.join(", "),
                puts.join(", ")
            )
        }
        Rule::Model => {
            format!("Py::new(__py, Model {{ model: {value} }})?.into_any()")
        }
        Rule::Written => format!("py_written(__py, {value})?"),
        Rule::Loaded => format!("py_loaded(__py, {value})?"),
        rule => return Err(format!("{rule:?} has no form as a result")),
    })
}

/// The kind named by a handle.
fn kind_of<'a, 'b>(api: &'b Api<'a>, id: &str) -> Result<&'b Kind<'a>, String> {
    api.kinds
        .iter()
        .find(|k| k.id == id)
        .ok_or_else(|| format!("`{id}` is no handle"))
}

impl Glue {
    fn add(&mut self, api: &Api, forms: &Forms, python: &str, call: &Call) -> Result<(), String> {
        let is_new = call.item == "Model::new";
        let owner = call.of.map(snake).unwrap_or_default();
        let word = python.trim_matches('_');
        let rust_name = if owner.is_empty() {
            format!("call_{word}")
        } else {
            format!("call_{owner}_{word}")
        };
        let detached = DETACHED.contains(&call.item.as_str());

        let mut body = String::new();
        let mut params = Vec::new();
        let mut notes = Vec::new();
        for a in &call.args {
            let ty = argument(api, forms, call, a, &mut body)?;
            params.push((param_name(a).to_string(), ty));
            notes.push(a);
        }
        // The arguments at the end that can be left out.
        let mut defaults = 0;
        for a in call.args.iter().rev() {
            let last_of_uv = call.item == "Model::uv_map" && a.name == "size";
            if a.value.crossing.rule == Rule::Options || last_of_uv {
                defaults += 1;
            } else {
                break;
            }
        }

        let on_model = call.item.starts_with("Model::");
        match call.on {
            On::Model { changes } => {
                put(
                    &mut body,
                    format_args!(
                        "let __cell = __slf.try_borrow{}()?;",
                        if changes { "_mut" } else { "" }
                    ),
                );
                if changes {
                    body = body.replace(
                        "let __cell = __slf.try_borrow_mut()?;",
                        "let mut __cell = __slf.try_borrow_mut()?;",
                    );
                }
                let reference = if changes { "&mut " } else { "&" };
                put(
                    &mut body,
                    format_args!("let __model = {reference}__cell.model;"),
                );
            }
            On::Entity { changes, .. } => {
                let (mutable, borrow, reference) = match changes {
                    true => ("mut ", "_mut", "&mut "),
                    false => ("", "", "&"),
                };
                put(
                    &mut body,
                    format_args!(
                        "let {mutable}__cell = __own.model.bind(__py).try_borrow{borrow}()?;"
                    ),
                );
                put(
                    &mut body,
                    format_args!("let __model = {reference}__cell.model;"),
                );
                put(&mut body, format_args!("let __id = __own.id;"));
            }
            On::Nothing => {}
        }
        let mut invoke = rust::invoke(call, "__model", "__id", |a| a.name.clone());
        if detached {
            invoke = format!("__py.detach(|| -> Result<_, Failure> {{ Ok({invoke}) }})?");
        }
        let constant = matches!(call.target, Target::Constant(_));
        let returns = match (&call.returns, call.callable.and_then(|c| c.role)) {
            (Some(v), Some(Role::Entity)) => {
                let id = inner(v).name.clone().unwrap_or_default();
                // The view's handle is the argument of the call.
                let kind = kind_of(api, &view_id(api, &id)?)?;
                let held = &call.args.first().ok_or("a lookup with no handle")?.name;
                put(&mut body, format_args!("let __found = {invoke}.is_some();"));
                let field = if held == "id" {
                    held.clone()
                } else {
                    format!("id: {held}")
                };
                put(&mut body, format_args!(
                    "Ok(if __found {{ Py::new(__py, Entity{} {{ model: __slf.clone().unbind(), {field} }})?.into_any() }} else {{ __py.None() }})",
                    kind.name
                ));
                format!("{} | None", class_of(api, kind))
            }
            (Some(v), Some(Role::Enumeration)) => {
                let id = item(inner(v))?.name.clone().unwrap_or_default();
                let kind = kind_of(api, &id)?;
                put(
                    &mut body,
                    format_args!("let __ids: Vec<_> = {invoke}.into_iter().collect();"),
                );
                put(&mut body, format_args!(
                    "let __model = __slf.clone().unbind();\nOk(py_list(__py, __ids.into_iter().map(|id| -> Result<_, Fail> {{ Ok(Py::new(__py, Entity{} {{ model: __model.clone_ref(__py), id }})?.into_any()) }}))?)",
                    kind.name
                ));
                format!("list[{}]", class_of(api, kind))
            }
            (Some(v), _) => {
                if is_new {
                    String::new()
                } else {
                    put(&mut body, format_args!("let __value = {invoke};"));
                    let out = result(forms, v, "__value")?;
                    put(&mut body, format_args!("Ok({out})"));
                    stubs::annotation(api, &v.shape, stubs::Place::Returned, v.crossing.rule)
                }
            }
            (None, _) => {
                if constant {
                    return Err("a constant with no value".to_string());
                }
                put(&mut body, format_args!("{invoke};\nOk(__py.None())"));
                "None".to_string()
            }
        };

        let py_params: Vec<_> = params
            .iter()
            .map(|(name, ty)| format!("{name}: {ty}"))
            .collect();
        let signature: Vec<_> = params
            .iter()
            .enumerate()
            .map(|(i, (name, _))| match i + defaults >= params.len() {
                true => format!("{name}=None"),
                false => name.clone(),
            })
            .collect();
        let signature = format!(
            "#[pyo3(name = {python:?}, signature = ({}))]",
            signature.join(", ")
        );
        let doc = format!("#[doc = {:?}]", call.doc);
        let stub_params: Vec<_> = call
            .args
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let mut ann = stubs::annotation(
                    api,
                    &a.value.shape,
                    stubs::Place::Argument,
                    a.value.crossing.rule,
                );
                let left_out = i + defaults >= call.args.len();
                let takes_none =
                    a.value.crossing.optional || a.value.crossing.rule == Rule::Options;
                if takes_none && !ann.ends_with("| None") {
                    ann.push_str(" | None");
                }
                if call.item.starts_with("Model::from_json")
                    && a.value.crossing.rule == Rule::String
                {
                    ann = "str | bytes".to_string();
                }
                (param_name(a).to_string(), ann, left_out)
            })
            .collect();

        let entity = match call.on {
            On::Entity { kind, .. } => Some(kind.to_string()),
            _ => None,
        };
        let is_static = !is_new && entity.is_none() && matches!(call.on, On::Nothing);
        let rust = if is_new {
            format!("{doc}\n#[new]\nfn {rust_name}() -> Model {{ Model {{ model: skpwright::Model::new() }} }}\n")
        } else {
            let (attribute, receiver, py) = match (call.on, on_model) {
                (On::Entity { .. }, _) => {
                    (String::new(), "&self".to_string(), Some("__py: Python<'_>"))
                }
                (On::Model { .. }, _) => {
                    (String::new(), "__slf: &Bound<'_, Self>".to_string(), None)
                }
                (On::Nothing, true) if call.of.is_none() => (
                    "#[staticmethod]\n".to_string(),
                    String::new(),
                    Some("__py: Python<'_>"),
                ),
                (On::Nothing, _) => (
                    "#[pyfunction]\n".to_string(),
                    String::new(),
                    Some("__py: Python<'_>"),
                ),
            };
            let mut all = Vec::new();
            if !receiver.is_empty() {
                all.push(receiver);
            }
            all.extend(py.map(str::to_string));
            all.extend(py_params.iter().cloned());
            let first = match call.on {
                On::Model { .. } => "let __py = __slf.py();\n",
                On::Entity { .. } => "let __own = self;\n",
                On::Nothing => "",
            };
            let name = match (call.on, call.of) {
                (On::Nothing, Some(owner)) => format!("{}_{python}", submodule(api, owner)),
                _ => python.to_string(),
            };
            let signature =
                signature.replace(&format!("name = {python:?}"), &format!("name = {name:?}"));
            format!(
                "{doc}\n{attribute}{signature}\nfn {rust_name}({}) -> PyResult<Py<PyAny>> {{\n{first}call(__py, || {{\n{body}}})\n}}\n",
                all.join(", ")
            )
        };
        let method = Method {
            name: python.to_string(),
            doc: call.doc.to_string(),
            params: stub_params,
            returns: if is_new { "None".to_string() } else { returns },
            is_static,
            rust,
        };
        match (call.on, call.of, entity) {
            (_, _, Some(kind)) => self.entities.entry(kind).or_default().push(method),
            (On::Nothing, Some(owner), _) => self
                .modules
                .entry(submodule(api, owner))
                .or_default()
                .push(method),
            (On::Nothing, None, _) if !on_model => self.functions.push(method),
            _ => self.model.push(method),
        }
        Ok(())
    }

    /// Two methods of a class with one name.
    fn clashes(&self, api: &Api) -> Vec<Finding> {
        let mut findings = Vec::new();
        let lists = std::iter::once((String::from("Model"), &self.model)).chain(
            self.entities
                .iter()
                .filter_map(|(k, m)| Some((class_of(api, api.kind(k)?), m))),
        );
        for (class, methods) in lists {
            let mut seen = BTreeSet::from(["id"]);
            if class == "Model" {
                seen.clear();
            }
            for m in methods {
                if !seen.insert(m.name.as_str()) {
                    let text = format!("in Python: {class} has two members `{}`", m.name);
                    findings.push(Finding::new(class.clone(), text));
                }
            }
        }
        findings
    }

    fn module(&self, api: &Api, forms: &Forms) -> String {
        let mut out = format!(
            "// {MARK}\n\n\
             //! The calls of the table: the methods of `Model` and of the class of each\n\
             //! kind, and the functions.\n\n\
             use pyo3::prelude::*;\n\
             use pyo3::pybacked::PyBackedBytes;\n\
             use pyo3::wrap_pyfunction;\n\
             use serde_json::Value;\n\n\
             use super::values::*;\n\
             use crate::support::*;\n\
             use crate::Model;\n\n"
        );
        out.push_str(&forms.statics(api));
        let methods = |list: &[Method]| list.iter().map(|m| m.rust.as_str()).collect::<String>();
        put(
            &mut out,
            format_args!("#[pymethods]\nimpl Model {{\n{}}}\n", methods(&self.model)),
        );
        for kind in &api.kinds {
            let class = class_of(api, kind);
            let (name, id) = (kind.name, kind.id);
            put(&mut out, format_args!(
                "#[pyclass(name = {class:?}, module = \"skpwright\", frozen)]\n\
                 pub(crate) struct Entity{name} {{ model: Py<Model>, id: skpwright::{id} }}\n\n\
                 #[pymethods]\nimpl Entity{name} {{\n\
                 /// The entity's handle.\n\
                 fn id(&self) -> String {{ self.id.to_string() }}\n\
                 fn __repr__(&self) -> String {{ format!(\"{class}({{:?}})\", self.id.to_string()) }}\n\
                 fn __eq__(&self, other: &Self) -> bool {{ self.id == other.id && self.model.is(&other.model) }}\n\
                 fn __hash__(&self) -> u64 {{ py_hash(&self.id.to_string()) }}\n\
                 {}}}\n",
                methods(self.entities.get(kind.word).map(Vec::as_slice).unwrap_or_default())
            ));
        }
        let mut register = String::new();
        for kind in &api.kinds {
            put(
                &mut register,
                format_args!("m.add_class::<Entity{}>()?;", kind.name),
            );
        }
        let functions = self.functions.iter().chain(self.modules.values().flatten());
        for f in functions {
            let name = f
                .rust
                .split("\nfn ")
                .nth(1)
                .and_then(|r| r.split('(').next())
                .unwrap_or_default();
            out.push_str(&f.rust);
            put(
                &mut register,
                format_args!("m.add_function(wrap_pyfunction!({name}, m)?)?;"),
            );
        }
        for (name, c) in &api.surface.constants {
            let python = name_in(&c.names, Language::Python);
            if let (Some(python), Some(_)) = (python, &c.literal) {
                put(
                    &mut register,
                    format_args!("m.add({python:?}, skpwright::{name})?;"),
                );
            }
        }
        put(
            &mut out,
            format_args!(
                "/// Adds the classes, functions and constants of this file.\n\
                 pub(crate) fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {{\n{register}Ok(())\n}}"
            ),
        );
        out
    }
}

/// The handle type of a view type, `MaterialRef`.
fn view_id(api: &Api, view: &str) -> Result<String, String> {
    let name = view
        .strip_suffix("Ref")
        .or_else(|| view.strip_suffix("Mut"));
    let name = name.ok_or_else(|| format!("`{view}` is no view"))?;
    let id = format!("{name}Id");
    match api.type_of(&id) {
        Some(_) => Ok(id),
        None => Err(format!("`{view}` has no handle")),
    }
}

/// What the Rust form of a shape says, for the stubs.
pub(super) fn is_json(s: &Shape) -> bool {
    matches!(s.class.as_str(), "json" | "opaque") && s.form != Some(Form::Into)
}

/// The getters a generated test compares with the document: the key and how.
pub(super) fn json_of(json: Option<&Json>) -> Option<(&str, String)> {
    match json? {
        Json::Key { key, compare } => {
            let compare = serde_json::to_value(compare).ok()?;
            Some((key, compare.as_str()?.to_string()))
        }
        Json::None { .. } => None,
    }
}

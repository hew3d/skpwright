//! The JavaScript package: the calls in wasm-bindgen glue, the entity and
//! namespace classes, the TypeScript declarations and the data of the
//! generated tests.
//!
//! An argument crosses as any JavaScript value and is checked in the glue,
//! and a result is built from the document's shape, so that the glue holds
//! no conversion of its own. `src/support.rs` of the crate, written by hand,
//! holds what the glue calls.

mod bytes;
mod dts;
mod tests_data;

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::generate::api::{name_in, Api, Call, Kind, Language, On};
use crate::generate::{rust, values, Emitter, Output, MARK};
use crate::names::snake;
use crate::shape::{Rule, Shape};
use crate::surface::{Argument, Role, Value};
use crate::Finding;

pub struct JavaScript;

const SOURCE: &str = "bindings/wasm/src/generated";
const TYPES: &str = "bindings/wasm/types";
const TEST: &str = "bindings/wasm/test";

impl Emitter for JavaScript {
    fn directories(&self) -> &[&str] {
        &[SOURCE, TYPES, TEST]
    }

    fn build_test(&self) -> &str {
        "bindings/wasm/test/build.test.mjs"
    }

    fn language(&self) -> Language {
        Language::JavaScript
    }

    fn files(&self, api: &Api) -> Result<Vec<Output>, Vec<Finding>> {
        let mut findings = Vec::new();
        let calls = Calls::of(api);
        let glue = glue(api, &calls, &mut findings);
        let dts = dts::module(api, &calls, &mut findings);
        let test = tests_data::module(api, &mut findings);
        if !findings.is_empty() {
            return Err(findings);
        }
        let file = |path: String, text| Output { path, text };
        Ok(vec![
            file(format!("{SOURCE}/calls.rs"), glue),
            file(format!("{SOURCE}/values.rs"), values::module(api)),
            file(format!("{SOURCE}/entry.js"), entry(api)),
            file(format!("{TYPES}/skpwright.d.ts"), dts),
            file(format!("{TEST}/generated.test.mjs"), test),
        ])
    }
}

/// A call under the name it has in JavaScript. A call that takes options
/// only in its `_with` form also takes them under its plain name, so the
/// plain name runs that form.
struct Bound<'c, 'a> {
    name: &'c str,
    call: &'c Call<'a>,
}

/// Where the calls go.
#[derive(Default)]
struct Calls<'c, 'a> {
    model: Vec<Bound<'c, 'a>>,
    /// By kind.
    entities: BTreeMap<&'c str, Vec<Bound<'c, 'a>>>,
    /// By the type a value's functions belong to.
    namespaces: BTreeMap<&'c str, Vec<Bound<'c, 'a>>>,
    free: Vec<Bound<'c, 'a>>,
}

impl<'c, 'a> Calls<'c, 'a> {
    fn of(api: &'c Api<'a>) -> Calls<'c, 'a> {
        let mut out = Calls::default();
        for call in &api.calls {
            let Some(name) = call.name(Language::JavaScript) else {
                continue;
            };
            let bound = Bound {
                name,
                call: with_options(api, call).unwrap_or(call),
            };
            match call.on {
                On::Model { .. } => out.model.push(bound),
                On::Entity { kind, .. } => out.entities.entry(kind).or_default().push(bound),
                On::Nothing => match call.of {
                    Some(of) => out.namespaces.entry(of).or_default().push(bound),
                    None if call.item.starts_with("Model::") => out.model.push(bound),
                    None => out.free.push(bound),
                },
            }
        }
        out
    }
}

/// The `_with` form of a call, if it is the call with options after its own
/// arguments.
fn with_options<'c, 'a>(api: &'c Api<'a>, call: &Call) -> Option<&'c Call<'a>> {
    let item = format!("{}_with", call.item);
    let with = api.calls.iter().find(|c| c.item == item)?;
    let (last, first) = with.args.split_last()?;
    let same = first.len() == call.args.len()
        && first.iter().zip(&call.args).all(|(a, b)| a.name == b.name);
    (same && last.value.crossing.rule == Rule::Options).then_some(with)
}

/// The JavaScript name of a type.
fn js_name<'a>(api: &'a Api, name: &str) -> Result<&'a str, String> {
    api.type_of(name)
        .and_then(|t| name_in(&t.names, Language::JavaScript))
        .ok_or_else(|| format!("`{name}` has no name"))
}

/// The class of a kind's entity objects.
fn class_of<'a>(api: &'a Api, kind: &Kind) -> Result<&'a str, String> {
    js_name(api, &format!("{}Ref", kind.name))
}

/// The kind whose handle is `id`.
fn kind_of_handle<'k, 'a>(api: &'k Api<'a>, id: &str) -> Result<&'k Kind<'a>, String> {
    api.kinds
        .iter()
        .find(|k| k.id == id)
        .ok_or_else(|| format!("`{id}` has no kind"))
}

/// The kind a view of an entity belongs to.
fn kind_of_view<'k, 'a>(api: &'k Api<'a>, view: &str) -> Result<&'k Kind<'a>, String> {
    let name = view.strip_suffix("Ref").unwrap_or(view);
    api.kinds
        .iter()
        .find(|k| k.name == name)
        .ok_or_else(|| format!("`{view}` has no kind"))
}

fn inner(v: &Value) -> &Shape {
    match v.crossing.optional {
        true => v.shape.item.as_deref().unwrap_or(&v.shape),
        false => &v.shape,
    }
}

/// The Rust name of a struct of entity objects.
fn struct_of(kind: &Kind) -> String {
    format!("Js{}", kind.name)
}

// ---- arguments

/// The statements that hold an argument in a variable of its name.
fn argument(api: &Api, a: &Argument, from_json: bool) -> Result<String, String> {
    let name = &a.name;
    let (v, s) = (&a.value, inner(&a.value));
    let optional = v.crossing.optional;
    let owned = rust::owned(&v.shape);
    let text = format!("{name:?}");
    Ok(match v.crossing.rule {
        Rule::String if from_json => format!("let {name}: String = json_text(&{name}, {text})?;"),
        Rule::Number if s.name.as_deref() == Some("u8") => {
            format!("let {name}: u8 = byte(&{name}, {text})?;")
        }
        Rule::Number
        | Rule::Int64
        | Rule::Bool
        | Rule::String
        | Rule::Handle
        | Rule::Enum
        | Rule::IdText
        | Rule::Release
        | Rule::Array
        | Rule::List
        | Rule::Keep
        | Rule::Points
        | Rule::Rings => format!("let {name}: {owned} = take(&{name}, {text})?;"),
        Rule::PointPairs => format!("let {name}: {owned} = point_pairs(&{name}, {text})?;"),
        Rule::Json if s.name.is_none() && s.class == "json" => {
            format!("let {name}: {owned} = value_of(&{name}, {text})?;")
        }
        Rule::Json => format!("let {name}: {owned} = take(&{name}, {text})?;"),
        Rule::Options => {
            let type_name = s.name.as_deref().unwrap_or_default();
            match type_name {
                // The crate has no clock or entropy on wasm, so a write
                // without an environment gets the host's.
                "WriteOptions" => format!("let {name}: {owned} = write_options(&{name})?;"),
                _ => {
                    let constructor = api
                        .type_of(type_name)
                        .and_then(|t| t.constructor.as_deref())
                        .ok_or_else(|| format!("`{type_name}` has no constructor"))?;
                    format!(
                        "let {name}: {owned} = match given(&{name}) {{ None => skpwright::{type_name}::{constructor}(), Some(v) => take(v, {text})? }};"
                    )
                }
            }
        }
        Rule::Bytes if optional => {
            format!("let {name}: {owned} = arg_maybe_bytes(&{name}, {text})?;")
        }
        Rule::Bytes => format!("let {name}: {owned} = arg_bytes(&{name}, {text})?;"),
        rule => return Err(format!("{rule:?} has no form as an argument")),
    })
}

// ---- results

/// The expression that makes the JavaScript value of `value`, of the crate's
/// return type. `lists` is the table of where the values hold bytes.
fn result(
    api: &Api,
    call: &Call,
    v: &Value,
    value: &str,
    nodes: &mut bytes::Nodes,
) -> Result<String, String> {
    let s = inner(v);
    let optional = v.crossing.optional;
    let some = |body: String| match optional {
        true => format!("match {value} {{ None => JsValue::UNDEFINED, Some(v) => {body} }}"),
        false => format!("{{ let v = {value}; {body} }}"),
    };
    Ok(match v.crossing.rule {
        Rule::Model => format!("JsValue::from(Model::wrap({value}))"),
        Rule::Loaded => format!("loaded({value})"),
        Rule::Written => format!("written({value})"),
        Rule::Bytes => some("bytes_out(v.as_ref())".to_string()),
        Rule::Int64 => some("JsValue::from(v)".to_string()),
        Rule::Entity => {
            let kind = kind_of_view(api, s.name.as_deref().unwrap_or_default())?;
            let id = call
                .args
                .first()
                .map(|a| a.name.as_str())
                .ok_or("an entity call takes no handle")?;
            format!(
                "match {value} {{ None => JsValue::UNDEFINED, Some(_) => JsValue::from({}::new(self.model.clone(), {id})) }}",
                struct_of(kind)
            )
        }
        Rule::List
            if call
                .callable
                .is_some_and(|c| c.role == Some(Role::Enumeration)) =>
        {
            let id = s
                .item
                .as_ref()
                .and_then(|i| i.name.as_deref())
                .ok_or("an enumeration of nothing")?;
            let kind = kind_of_handle(api, id)?;
            let items = if s.borrowed {
                format!("{value}.iter().copied()")
            } else {
                format!("{value}.into_iter()")
            };
            format!(
                "array_of({items}.map(|id| JsValue::from({}::new(self.model.clone(), id))))",
                struct_of(kind)
            )
        }
        Rule::Tuple => {
            let names: Vec<_> = (0..s.items.len()).map(|i| format!("v{i}")).collect();
            let given: Vec<_> = s
                .items
                .iter()
                .zip(&names)
                .map(|(s, n)| format!("js(&{}, None)", rust::give(s, n)))
                .collect();
            some(format!(
                "{{ let ({}) = v; array_of([{}].into_iter()) }}",
                names.join(", "),
                given.join(", ")
            ))
        }
        Rule::Number | Rule::Array | Rule::Points | Rule::PointPairs => {
            format!("direct(&{})", rust::give(&v.shape, value))
        }
        Rule::Bool
        | Rule::String
        | Rule::Handle
        | Rule::Enum
        | Rule::IdText
        | Rule::Release
        | Rule::Json
        | Rule::Options
        | Rule::View
        | Rule::Views
        | Rule::List
        | Rule::Walk => {
            let node = match nodes.of(&v.shape) {
                Some(node) => format!("Some({node})"),
                None => "None".to_string(),
            };
            format!("js(&{}, {node})", rust::give(&v.shape, value))
        }
        rule => return Err(format!("{rule:?} has no form as a result")),
    })
}

// ---- the glue

/// The function of a call: its attribute, signature and body.
fn function(
    api: &Api,
    bound: &Bound,
    index: usize,
    nodes: &mut bytes::Nodes,
) -> Result<String, String> {
    let call = bound.call;
    let constructor = call.item == "Model::new";
    let entity = matches!(call.on, On::Entity { .. });
    let needs_model = !matches!(call.on, On::Nothing);
    let from_json = call.item.starts_with("Model::from_json");
    let mut body = String::new();
    for a in &call.args {
        body.push_str(&argument(api, a, from_json && a.name == "text")?);
        body.push('\n');
    }
    let changes = call.on.changes();
    match call.on {
        On::Nothing => {}
        _ if changes => body.push_str(
            "let mut guard = self.model.borrow_mut(); let model = guard.as_mut().ok_or_else(freed)?;\n",
        ),
        _ => body.push_str(
            "let guard = self.model.borrow(); let model = guard.as_ref().ok_or_else(freed)?;\n",
        ),
    }
    // The crate's system environment has time 0 and a counter on wasm.
    if call.item == "WriteEnv::system" {
        return Ok(format!(
            "#[wasm_bindgen(js_name = {:?})]\npub fn call_{index}_write_env_system() -> Result<JsValue, JsValue> {{\ncall(|| Ok(js(&current_env()?.give(), None)))\n}}\n",
            bound.name
        ));
    }
    let id = if entity { "self.id" } else { "id" };
    let value = rust::invoke(call, "model", id, |a| a.name.clone());
    match &call.returns {
        Some(v) => {
            let out = result(api, call, v, "value", nodes)?;
            let _ = writeln!(body, "let value = {value};\nOk({out})");
        }
        None => {
            let _ = writeln!(body, "{value};\nOk(JsValue::UNDEFINED)");
        }
    }
    let mut params = Vec::new();
    if needs_model {
        params.push("&self".to_string());
    }
    params.extend(call.args.iter().map(|a| format!("{}: JsValue", a.name)));
    let rust_name = format!("call_{index}_{}", snake_item(&call.item));
    if constructor {
        return Ok(format!(
            "#[wasm_bindgen(constructor)]\npub fn {rust_name}() -> Model {{ Model::wrap(skpwright::Model::new()) }}\n"
        ));
    }
    Ok(format!(
        "#[wasm_bindgen(js_name = {:?})]\npub fn {rust_name}({}) -> Result<JsValue, JsValue> {{\ncall(|| {{\n{body}}})\n}}\n",
        bound.name,
        params.join(", ")
    ))
}

fn snake_item(item: &str) -> String {
    item.split("::")
        .map(snake)
        .collect::<Vec<_>>()
        .join("_")
        .to_lowercase()
}

/// Every function of one class, or a finding for each that has no code.
fn functions(
    api: &Api,
    calls: &[Bound],
    nodes: &mut bytes::Nodes,
    findings: &mut Vec<Finding>,
) -> String {
    let mut out = String::new();
    for (index, bound) in calls.iter().enumerate() {
        match function(api, bound, index, nodes) {
            Ok(f) => out.push_str(&f),
            Err(text) => findings.push(Finding::new(
                &bound.call.item,
                format!("in JavaScript: {text}"),
            )),
        }
    }
    out
}

fn glue(api: &Api, calls: &Calls, findings: &mut Vec<Finding>) -> String {
    let mut nodes = bytes::Nodes::new(api);
    let mut out = String::new();
    let model = functions(api, &calls.model, &mut nodes, findings);
    let _ = writeln!(out, "#[wasm_bindgen]\nimpl Model {{\n{model}}}\n");

    for kind in &api.kinds {
        let (Ok(class), structure) = (class_of(api, kind), struct_of(kind)) else {
            findings.push(Finding::new(kind.name, "it has no name"));
            continue;
        };
        let id = kind.id;
        let none = Vec::new();
        let list = calls.entities.get(kind.word).unwrap_or(&none);
        let body = functions(api, list, &mut nodes, findings);
        let _ = writeln!(
            out,
            "#[wasm_bindgen(js_name = {class})]\npub struct {structure} {{ model: Shared, id: skpwright::{id} }}\n\n\
             impl {structure} {{ pub(crate) fn new(model: Shared, id: skpwright::{id}) -> Self {{ {structure} {{ model, id }} }} }}\n\n\
             #[wasm_bindgen(js_class = {class})]\nimpl {structure} {{\n\
             /// The handle of the entity.\n\
             #[wasm_bindgen(js_name = id)]\npub fn entity_id(&self) -> String {{ self.id.to_string() }}\n{body}}}\n"
        );
    }
    for (of, list) in &calls.namespaces {
        let Ok(name) = js_name(api, of) else {
            findings.push(Finding::new(*of, "it has no name"));
            continue;
        };
        let body = functions(api, list, &mut nodes, findings);
        let _ = writeln!(
            out,
            "#[wasm_bindgen(js_name = {name})]\npub struct Ns{of};\n\n\
             #[wasm_bindgen(js_class = {name})]\nimpl Ns{of} {{\n{body}}}\n"
        );
    }
    let free = functions(api, &calls.free, &mut nodes, findings);
    out.push_str(&free);
    let statics = nodes.statics();
    format!(
        "// {MARK}\n\n\
         //! The calls of the package, its entity classes and its namespaces.\n\n\
         // A name of the table can be one Rust warns of.\n\
         #![allow(non_snake_case, clippy::too_many_arguments, clippy::unit_arg)]\n\n\
         use serde_json::Value;\n\
         use wasm_bindgen::prelude::*;\n\n\
         use super::values::*;\n\
         use crate::support::*;\n\
         use crate::Model;\n\n{statics}\n{out}"
    )
}

// ---- what the build appends to the wasm-bindgen glue

/// The JavaScript that `build.mjs` adds to each target's glue: the error
/// class, the constants, and a `free` that releases the model.
fn entry(api: &Api) -> String {
    let mut out = format!("// {MARK}\n\n");
    for (name, c) in &api.surface.constants {
        if let (Some(js), Some(literal)) = (name_in(&c.names, Language::JavaScript), &c.literal) {
            let _ = writeln!(out, "// {}\nexport const {js} = {literal};", c.doc);
        } else {
            debug_assert!(c.exclude.is_some(), "{name} has no number");
        }
    }
    out.push_str(include_str!("../../../templates/js_entry.js"));
    out
}

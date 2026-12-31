//! `types/skpwright.d.ts`: the hand-written declarations of the templates,
//! and one for each type and call of the table.

use std::fmt::Write;

use super::{class_of, inner, js_name, kind_of_handle, kind_of_view, Bound, Calls};
use crate::generate::api::{Api, Call, Kind, Language};
use crate::generate::MARK;
use crate::shape::{Class, Rule, Shape};
use crate::surface::{Role, TypeItem, Value, VariantForm};
use crate::Finding;

const HEAD: &str = include_str!("../../../templates/js_head.d.ts");
const MODEL: &str = include_str!("../../../templates/js_model.d.ts");

/// Where a type stands, which decides how a number and an absent value are
/// written.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// An argument of its own.
    Argument,
    /// A result of its own.
    Result,
    /// Inside an object of the document's shape.
    Member,
}

fn doc(out: &mut String, indent: &str, text: &str) {
    if text.is_empty() {
        return;
    }
    let text = text.replace("*/", "* /");
    let _ = writeln!(out, "{indent}/** {} */", text.replace('\n', " "));
}

/// A list of `item`, in brackets where `item` is a union.
fn list(item: String) -> String {
    match item.contains(' ') {
        true => format!("({item})[]"),
        false => format!("{item}[]"),
    }
}

fn ts(api: &Api, s: &Shape, place: Place) -> Result<String, String> {
    let name = s.name.as_deref().unwrap_or_default();
    let item = || -> Result<String, String> {
        let item = s.item.as_deref().ok_or("a list of nothing")?;
        ts(api, item, place)
    };
    Ok(match s.class.as_str() {
        "number" if place == Place::Member && name.starts_with('f') => "Float".into(),
        "number" => "number".into(),
        "int64" => match place {
            Place::Argument => "bigint | number".into(),
            Place::Result => "bigint".into(),
            Place::Member => "Int64".into(),
        },
        "bool" => "boolean".into(),
        "string" | "path" => "string".into(),
        "bytes" => "Uint8Array".into(),
        "option" => {
            let absent = match place {
                Place::Result => "undefined",
                _ => "null",
            };
            format!("{} | {absent}", item()?)
        }
        "list" => list(item()?),
        "predicate" => list(item()?),
        "array" if !name.is_empty() => js_name(api, name)?.to_string(),
        // A dictionary's eight bytes.
        "array"
            if s.len == Some(8)
                && s.item
                    .as_ref()
                    .is_some_and(|i| i.name.as_deref() == Some("u8")) =>
        {
            "Uint8Array".into()
        }
        "array" => {
            let len = s.len.unwrap_or_default();
            match len {
                0..=4 => format!("[{}]", vec![item()?; len].join(", ")),
                _ => list(item()?),
            }
        }
        "tuple" => {
            let items: Vec<_> = s
                .items
                .iter()
                .map(|i| ts(api, i, place))
                .collect::<Result<_, _>>()?;
            match (place, items.as_slice()) {
                (Place::Member, [key, value]) if key != value => {
                    format!("{{ key: {key}; value: {value} }}")
                }
                _ => format!("[{}]", items.join(", ")),
            }
        }
        "walk" => "Walk".into(),
        "written" => "Written".into(),
        "loaded" => "Loaded".into(),
        "model" => "Model".into(),
        "entity" => class_of(api, kind_of_view(api, name)?)?.to_string(),
        "json" if name.is_empty() => "Finding".into(),
        "views" => list(item()?),
        _ => js_name(api, name)?.to_string(),
    })
}

/// Whether a type has a value to start from, so that an argument of it can
/// leave keys out.
fn has_base(t: &TypeItem) -> bool {
    t.class == Some(Class::Json)
        && t.variants.is_empty()
        && !matches!(t.fields.as_slice(), [f] if f.name == "0")
        && (t.constructor.is_some() || t.traits.iter().any(|t| t == "Default"))
}

fn argument_type(api: &Api, v: &Value) -> Result<String, String> {
    let s = inner(v);
    let name = s.name.as_deref().unwrap_or_default();
    if v.crossing.rule == Rule::Json && api.type_of(name).is_some_and(has_base) {
        return Ok(format!("Partial<{}>", js_name(api, name)?));
    }
    if v.crossing.rule == Rule::Keep {
        return ts(api, s, Place::Argument);
    }
    if v.crossing.rule == Rule::Options {
        return Ok(js_name(api, name)?.to_string());
    }
    // Lists in an argument are read as arrays of the same form.
    ts(api, s, Place::Argument)
}

fn result_type(api: &Api, call: &Call) -> Result<String, String> {
    let Some(v) = &call.returns else {
        return Ok("void".into());
    };
    let s = inner(v);
    let text = match v.crossing.rule {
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
            list(class_of(api, kind_of_handle(api, id)?)?.to_string())
        }
        _ => ts(api, s, Place::Result)?,
    };
    Ok(match v.crossing.optional {
        true => format!("{text} | undefined"),
        false => text,
    })
}

/// The parameters of a call, and its result, as `(..): R`.
fn signature(api: &Api, call: &Call, from_json: bool) -> Result<String, String> {
    let mut params = Vec::new();
    let omissible: Vec<bool> = call
        .args
        .iter()
        .map(|a| a.value.crossing.optional || a.value.crossing.rule == Rule::Options)
        .collect();
    for (i, a) in call.args.iter().enumerate() {
        let mut t = match from_json && a.name == "text" {
            true => "string | Uint8Array".into(),
            false => argument_type(api, &a.value)?,
        };
        let name = &a.name;
        if omissible[i] {
            t = format!("{t} | null | undefined");
        }
        let last = omissible[i..].iter().all(|o| *o);
        params.push(match last {
            true => format!("{name}?: {t}"),
            false => format!("{name}: {t}"),
        });
    }
    Ok(format!(
        "({}): {}",
        params.join(", "),
        result_type(api, call)?
    ))
}

fn members(
    api: &Api,
    out: &mut String,
    calls: &[Bound],
    prefix: &str,
    quoted: bool,
    findings: &mut Vec<Finding>,
) {
    for bound in calls {
        let call = bound.call;
        let from_json = call.item.starts_with("Model::from_json");
        match signature(api, call, from_json) {
            Ok(signature) => {
                doc(out, "  ", call.doc);
                let name = match quoted {
                    true => format!("{:?}", bound.name),
                    false => bound.name.to_string(),
                };
                let _ = writeln!(out, "  {prefix}{name}{signature};");
            }
            Err(text) => findings.push(Finding::new(
                &call.item,
                format!("in the declarations: {text}"),
            )),
        }
    }
}

/// The declaration of one type.
fn declaration(api: &Api, out: &mut String, name: &str, t: &TypeItem) -> Result<(), String> {
    let Some(class) = t.class else { return Ok(()) };
    if t.exclude.is_some() {
        return Ok(());
    }
    let js = || js_name(api, name);
    match class {
        Class::Handle => {
            doc(out, "", &t.doc);
            let kind = t.kind.as_deref().unwrap_or_default();
            let _ = writeln!(out, "export type {} = string; // \"{kind}:..\"", js()?);
        }
        Class::IdText => {
            doc(out, "", &t.doc);
            let _ = writeln!(out, "export type {} = string;", js()?);
        }
        Class::Enum => {
            doc(out, "", &t.doc);
            let mut tags: Vec<String> =
                t.variants.iter().map(|v| format!("{:?}", v.json)).collect();
            // A variant the table already names `unknown` is that tag.
            if t.non_exhaustive && !t.variants.iter().any(|v| v.json == "unknown") {
                tags.push("\"unknown\"".into());
            }
            let _ = writeln!(out, "export type {} = {};", js()?, tags.join(" | "));
        }
        Class::Release => {
            doc(out, "", &t.doc);
            let mut releases: Vec<u32> = t
                .constants
                .keys()
                .filter_map(|k| k.strip_prefix('R')?.parse().ok())
                .collect();
            releases.sort_unstable();
            let tags: Vec<_> = releases.iter().map(|r| format!("\"{r}\"")).collect();
            let _ = writeln!(out, "export type {} = {};", js()?, tags.join(" | "));
        }
        Class::Array => {
            doc(out, "", &t.doc);
            let _ = writeln!(out, "export type {} = number[];", js()?);
        }
        Class::Opaque => {
            doc(out, "", &t.doc);
            let _ = writeln!(out, "export type {} = Record<string, unknown>;", js()?);
        }
        Class::View => {
            doc(out, "", &t.doc);
            let _ = writeln!(out, "export interface {} {{", js()?);
            for (key, m) in &t.methods {
                if m.role == Some(Role::Member) && m.args.is_empty() {
                    let Some(v) = &m.returns else { continue };
                    doc(out, "  ", &m.doc);
                    let _ = writeln!(out, "  {key}: {};", ts(api, &v.shape, Place::Member)?);
                }
            }
            let _ = writeln!(out, "}}");
        }
        Class::Options => options(api, out, name, t)?,
        Class::Json => match t.fields.as_slice() {
            _ if !t.variants.is_empty() => variants(api, out, name, t)?,
            [f] if f.name == "0" => {
                doc(out, "", &t.doc);
                let shape = f.shape.clone().unwrap_or_default();
                let _ = writeln!(
                    out,
                    "export type {} = {};",
                    js()?,
                    ts(api, &shape, Place::Member)?
                );
            }
            fields => {
                doc(out, "", &t.doc);
                let _ = writeln!(out, "export interface {} {{", js()?);
                for f in fields {
                    doc(out, "  ", &f.doc);
                    let shape = f.shape.clone().unwrap_or_default();
                    let _ = writeln!(out, "  {}: {};", f.name, ts(api, &shape, Place::Member)?);
                }
                if !t.hidden.is_empty() {
                    let _ = writeln!(out, "  stored?: object;");
                }
                let _ = writeln!(out, "}}");
            }
        },
        // The templates declare these, or no package has them.
        Class::Walk
        | Class::Loaded
        | Class::Written
        | Class::Model
        | Class::Entity
        | Class::UvMap
        | Class::Error => {}
    }
    Ok(())
}

fn variants(api: &Api, out: &mut String, name: &str, t: &TypeItem) -> Result<(), String> {
    let js = js_name(api, name)?;
    let mut arms = Vec::new();
    for v in &t.variants {
        let tag = format!("type: {:?}", v.json);
        let shape = |i: usize| v.fields[i].shape.clone().unwrap_or_default();
        arms.push(match (v.form, v.fields.len()) {
            (VariantForm::Plain, _) => format!("{{ {tag} }}"),
            (VariantForm::Tuple, 1) => {
                let s = shape(0);
                let own = s
                    .item
                    .as_ref()
                    .is_some_and(|i| i.name.as_deref() == Some(name));
                match () {
                    _ if s.class == "opaque" => {
                        format!("({{ {tag} }} & {})", ts(api, &s, Place::Member)?)
                    }
                    // A list of the type's own values, in which a list is a
                    // bare array.
                    _ if own => format!("{{ {tag}; value: {js}List }}"),
                    _ => format!("{{ {tag}; value: {} }}", ts(api, &s, Place::Member)?),
                }
            }
            (VariantForm::Tuple, n) => {
                let items: Vec<_> = (0..n)
                    .map(|i| ts(api, &shape(i), Place::Member))
                    .collect::<Result<_, _>>()?;
                format!("{{ {tag}; value: [{}] }}", items.join(", "))
            }
            (VariantForm::Struct, _) => {
                let mut fields = vec![tag];
                for (i, f) in v.fields.iter().enumerate() {
                    fields.push(format!(
                        "{}: {}",
                        f.name,
                        ts(api, &shape(i), Place::Member)?
                    ));
                }
                format!("{{ {} }}", fields.join("; "))
            }
        });
    }
    if t.non_exhaustive && !t.variants.iter().any(|v| v.json == "unknown") {
        arms.push("{ type: \"unknown\" }".into());
    }
    let own_list = t.variants.iter().any(|v| {
        v.fields.first().is_some_and(|f| {
            f.shape.as_ref().is_some_and(|s| {
                s.item
                    .as_ref()
                    .is_some_and(|i| i.name.as_deref() == Some(name))
            })
        })
    });
    doc(out, "", &t.doc);
    let _ = writeln!(out, "export type {js} =\n  | {};", arms.join("\n  | "));
    if own_list {
        let _ = writeln!(out, "export type {js}List = ({js} | {js}List)[];");
    }
    Ok(())
}

/// An options object: the constructor's arguments, and a key per builder.
fn options(api: &Api, out: &mut String, name: &str, t: &TypeItem) -> Result<(), String> {
    let Some(constructor) = &t.constructor else {
        return Ok(());
    };
    doc(out, "", &t.doc);
    let _ = writeln!(out, "export interface {} {{", js_name(api, name)?);
    let of = |s: &Shape| -> Result<String, String> {
        Ok(match s.class.as_str() {
            "int64" => "Int64 | bigint | number".into(),
            _ => ts(api, s, Place::Member)?,
        })
    };
    if let Some(c) = t.methods.get(constructor) {
        for a in &c.args {
            let _ = writeln!(out, "  {}: {};", a.name, of(&a.value.shape)?);
        }
    }
    for (key, b) in &t.methods {
        if b.role != Some(Role::Builder) {
            continue;
        }
        doc(out, "  ", &b.doc);
        let t = match b.args.first() {
            None => "boolean".into(),
            Some(a) => of(&a.value.shape)?,
        };
        let _ = writeln!(out, "  {key}?: {t};");
    }
    let _ = writeln!(out, "}}");
    Ok(())
}

pub fn module(api: &Api, calls: &Calls, findings: &mut Vec<Finding>) -> String {
    let mut out = format!("// {MARK}\n\n{HEAD}\n");
    let _ = writeln!(out, "// ---- values\n");
    for (name, t) in &api.surface.types {
        if let Err(text) = declaration(api, &mut out, name, t) {
            findings.push(Finding::new(name, format!("in the declarations: {text}")));
        }
    }
    for (name, c) in &api.surface.constants {
        if let (Some(js), Some(_)) = (
            crate::generate::api::name_in(&c.names, Language::JavaScript),
            &c.literal,
        ) {
            doc(&mut out, "", &c.doc);
            let _ = writeln!(out, "export const {js}: number;");
        } else {
            debug_assert!(c.exclude.is_some(), "{name} has no number");
        }
    }

    let _ = writeln!(out, "\n// ---- the model\n\nexport class Model {{\n{MODEL}");
    let (statics, methods): (Vec<&Bound>, Vec<&Bound>) = calls
        .model
        .iter()
        .partition(|b| matches!(b.call.on, crate::generate::api::On::Nothing));
    for bound in statics {
        if bound.call.item == "Model::new" {
            doc(&mut out, "  ", bound.call.doc);
            let _ = writeln!(out, "  constructor();");
            continue;
        }
        members(
            api,
            &mut out,
            std::slice::from_ref(bound),
            "static ",
            false,
            findings,
        );
    }
    for bound in methods {
        members(
            api,
            &mut out,
            std::slice::from_ref(bound),
            "",
            false,
            findings,
        );
    }
    let _ = writeln!(out, "}}\n\n// ---- entities\n");
    let none = Vec::new();
    for kind in &api.kinds {
        let Ok(class) = class_of(api, kind) else {
            continue;
        };
        entity(api, &mut out, kind, class);
        let list = calls.entities.get(kind.word).unwrap_or(&none);
        members(api, &mut out, list, "", false, findings);
        let _ = writeln!(out, "}}\n");
    }
    let _ = writeln!(out, "// ---- the functions of the value types\n");
    for (of, list) in &calls.namespaces {
        let Ok(name) = js_name(api, of) else { continue };
        let _ = writeln!(out, "export const {name}: {{");
        members(api, &mut out, list, "", true, findings);
        let _ = writeln!(out, "}};\n");
    }
    let _ = writeln!(out, "// ---- free functions\n");
    for bound in &calls.free {
        let call = bound.call;
        match signature(api, call, false) {
            Ok(signature) => {
                doc(&mut out, "", call.doc);
                let _ = writeln!(out, "export function {}{signature};", bound.name);
            }
            Err(text) => findings.push(Finding::new(
                &call.item,
                format!("in the declarations: {text}"),
            )),
        }
    }
    out
}

fn entity(api: &Api, out: &mut String, kind: &Kind, class: &str) {
    let t = api.type_of(&format!("{}Ref", kind.name));
    doc(out, "", t.map(|t| t.doc.as_str()).unwrap_or_default());
    let id = js_name(api, kind.id).unwrap_or("string");
    let _ = writeln!(
        out,
        "export class {class} {{\n  private constructor();\n  /** The handle of the entity. */\n  id(): {id};\n  free(): void;"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::{Surface, Variant, VariantForm};

    /// A non-exhaustive enum that already names an `unknown` variant of its
    /// own gets the word once in its declaration.
    #[test]
    fn an_enum_with_its_own_unknown_variant_names_it_once() {
        let path = format!("{}/../../api/surface.json", env!("CARGO_MANIFEST_DIR"));
        let mut surface: Surface =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let (name, t) = surface
            .types
            .iter_mut()
            .find(|(_, t)| t.class == Some(Class::Enum) && t.exclude.is_none())
            .expect("the table has an enum");
        let name = name.clone();
        t.non_exhaustive = true;
        t.variants.push(Variant {
            name: "Unknown".into(),
            json: "unknown".into(),
            doc: String::new(),
            form: VariantForm::Plain,
            number: None,
            fields: Vec::new(),
        });
        let mut findings = Vec::new();
        let api = Api::new(&surface, &mut findings);
        let t = api.type_of(&name).unwrap();
        let mut out = String::new();
        declaration(&api, &mut out, &name, t).unwrap();
        let line = out.lines().find(|l| l.starts_with("export type")).unwrap();
        assert_eq!(line.matches("\"unknown\"").count(), 1, "{line}");
    }
}

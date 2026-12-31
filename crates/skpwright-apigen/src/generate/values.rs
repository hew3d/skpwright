//! The module that converts structured values, the same in every package:
//! `templates/values.rs`, and an implementation for each type of the table.

use std::fmt::Write;

use crate::generate::api::Api;
use crate::generate::{rust, MARK};
use crate::shape::{Class, Shape};
use crate::surface::{Field, Role, TypeItem, VariantForm};

const SUPPORT: &str = include_str!("../../templates/values.rs");

/// The text of the module. It needs `serde_json` with `float_roundtrip`.
pub fn module(api: &Api) -> String {
    let mut out = format!(
        "// {MARK}\n\n\
         //! Structured values in the shape of the JSON document, as `serde_json`\n\
         //! values, and what else every package's calls share.\n\n\
         use std::fmt;\n\
         use std::str::FromStr;\n\n\
         use serde_json::{{Map, Number, Value}};\n\
         use skpwright::{{glue, ErrorKind}};\n\n\
         {SUPPORT}\n\
         // ---- the types of the crate\n\n"
    );
    let mut texts = Vec::new();
    for (name, t) in &api.surface.types {
        if t.exclude.is_some() {
            continue;
        }
        match t.class {
            Some(Class::Handle | Class::IdText | Class::Release) => texts.push(name.as_str()),
            Some(Class::Enum) => plain(&mut out, name, t),
            Some(Class::Array) => array(&mut out, name, api),
            Some(Class::Json) if t.variants.is_empty() => structure(&mut out, name, t, api),
            Some(Class::Json) => variants(&mut out, name, t, api),
            Some(Class::Options) => options(&mut out, name, t, api),
            Some(Class::View) => view(&mut out, name, t),
            // The support holds these.
            Some(Class::Opaque | Class::Walk | Class::Loaded | Class::Written) => {}
            Some(Class::Model | Class::Entity | Class::UvMap | Class::Error) | None => {}
        }
    }
    put(&mut out, format_args!("texts!({});", texts.join(", ")));
    out
}

fn put(out: &mut String, text: std::fmt::Arguments) {
    // A string takes every write.
    let _ = writeln!(out, "{text}");
}

fn to_json(out: &mut String, name: &str, body: &str) {
    put(
        out,
        format_args!(
            "impl ToJson for skpwright::{name} {{ fn give(&self) -> Value {{ {body} }} }}\n"
        ),
    );
}

fn from_json(out: &mut String, name: &str, body: &str) {
    put(
        out,
        format_args!(
            "impl FromJson for skpwright::{name} {{ fn take(x: &Value, at: &At<'_>) -> Result<skpwright::{name}, Failure> {{ {body} }} }}\n"
        ),
    );
}

fn shape_of(f: &Field) -> Shape {
    f.shape.clone().unwrap_or_default()
}

fn is_u8(s: &Shape) -> bool {
    s.class == "number" && s.name.as_deref() == Some("u8")
}

/// A field of a literal, read from the member that has to be there.
fn needed(f: &Field) -> String {
    let key = &f.name;
    match is_u8(&shape_of(f)) {
        true => format!("{key}: small(map, {key:?}, at)?"),
        false => format!("{key}: need(map, {key:?}, at)?"),
    }
}

fn plain(out: &mut String, name: &str, t: &TypeItem) {
    let mut arms = String::new();
    for v in &t.variants {
        arms.push_str(&format!("skpwright::{name}::{} => {:?},", v.name, v.json));
    }
    if t.non_exhaustive {
        // Of a crate newer than this table.
        arms.push_str("_ => \"unknown\",");
    }
    to_json(out, name, &format!("Value::from(match self {{ {arms} }})"));
    let mut arms = String::new();
    for v in &t.variants {
        arms.push_str(&format!("{:?} => skpwright::{name}::{},", v.json, v.name));
    }
    from_json(
        out,
        name,
        &format!(
            "let text = x.as_str().ok_or_else(|| at.refuse(\"a string is expected\"))?;\
             Ok(match text {{ {arms} _ => return Err(at.refuse(format!(\"{{text:?}} is no {}\"))) }})",
            crate::names::snake(name).replace('_', " ")
        ),
    );
}

fn array(out: &mut String, name: &str, api: &Api) {
    to_json(out, name, "self.0.give()");
    if api.taken.contains(name) {
        from_json(
            out,
            name,
            &format!("FromJson::take(x, at).map(skpwright::{name})"),
        );
    }
}

fn structure(out: &mut String, name: &str, t: &TypeItem, api: &Api) {
    let snake = crate::names::snake(name);
    // One unnamed field is the value itself.
    if let [f] = t.fields.as_slice() {
        if f.name == "0" {
            to_json(out, name, &rust::give(&shape_of(f), "self.0"));
            if api.taken.contains(name) {
                from_json(
                    out,
                    name,
                    &format!("FromJson::take(x, at).map(skpwright::{name})"),
                );
            }
            return;
        }
    }
    let members: Vec<_> = t
        .fields
        .iter()
        .map(|f| {
            let value = rust::give(&shape_of(f), &format!("self.{}", f.name));
            format!("({:?}, {value})", f.name)
        })
        .collect();
    let object = format!("object([{}])", members.join(", "));
    match t.hidden.is_empty() {
        true => to_json(out, name, &object),
        // The core crate converts them, through a function of the support.
        false => to_json(
            out,
            name,
            &format!("let mut out = {object}; {snake}_hidden(self, &mut out); out"),
        ),
    }
    if !api.taken.contains(name) {
        return;
    }
    let mut keys: Vec<_> = t.fields.iter().map(|f| format!("{:?}", f.name)).collect();
    if !t.hidden.is_empty() {
        keys.push("\"stored\"".to_string());
    }
    let mut body = format!("let map = members(x, at, &[{}])?;", keys.join(", "));
    let base = match &t.constructor {
        Some(c) => Some(format!("skpwright::{name}::{c}()")),
        None => t
            .traits
            .iter()
            .any(|t| t == "Default")
            .then(|| format!("skpwright::{name}::default()")),
    };
    match base {
        Some(base) => {
            body.push_str(&format!("let mut v = {base};"));
            for f in &t.fields {
                let key = &f.name;
                body.push_str(&match is_u8(&shape_of(f)) {
                    true => format!(
                        "if let Some(x) = map.get({key:?}) {{ v.{key} = integer(x, &At::Key(at, {key:?}))?; }}"
                    ),
                    false => format!("member(map, {key:?}, at, &mut v.{key})?;"),
                });
            }
            if !t.hidden.is_empty() {
                body.push_str(&format!(
                    "if let Some(x) = map.get(\"stored\") {{ take_{snake}_hidden(&mut v, x, &At::Key(at, \"stored\"))?; }}"
                ));
            }
            body.push_str("Ok(v)");
        }
        // Every member has to be there.
        None => {
            let fields: Vec<_> = t.fields.iter().map(needed).collect();
            body.push_str(&format!(
                "Ok(skpwright::{name} {{ {} }})",
                fields.join(", ")
            ));
        }
    }
    from_json(out, name, &body);
}

fn variants(out: &mut String, name: &str, t: &TypeItem, api: &Api) {
    let mut gives = String::new();
    let mut takes = String::new();
    for v in &t.variants {
        let path = format!("skpwright::{name}::{}", v.name);
        let tag = &v.json;
        match (v.form, v.fields.as_slice()) {
            (VariantForm::Plain, _) => {
                gives.push_str(&format!("{path} => tagged({tag:?}, []),"));
                takes.push_str(&format!(
                    "{tag:?} => {{ members(x, at, &[\"type\"])?; {path} }}"
                ));
            }
            (VariantForm::Tuple, [f]) => {
                let s = shape_of(f);
                let own = s
                    .item
                    .as_ref()
                    .is_some_and(|i| i.name.as_deref() == Some(name));
                if s.class == "opaque" {
                    // Its members stand beside the type.
                    gives.push_str(&format!("{path}(v) => v.give(),"));
                    takes.push_str(&format!("{tag:?} => {path}(FromJson::take(x, at)?),"));
                    continue;
                }
                let (give, take) = match own {
                    // A list of the type's own values.
                    true => ("list_give(v)".to_string(), "list_take(x, at)?"),
                    false => {
                        let give = match is_u8(&s) {
                            true => "u32::from(*v).give()".to_string(),
                            false => rust::give(&s, "v"),
                        };
                        (give, "FromJson::take(x, at)?")
                    }
                };
                gives.push_str(&format!(
                    "{path}(v) => tagged({tag:?}, [(\"value\", {give})]),"
                ));
                takes.push_str(&format!(
                    "{tag:?} => {{ let x = payload(x, at)?; let at = &At::Key(at, \"value\"); {path}({take}) }}"
                ));
            }
            (VariantForm::Tuple, fields) => {
                let binds: Vec<_> = (0..fields.len()).map(|i| format!("v{i}")).collect();
                let given: Vec<_> = binds.iter().map(|b| format!("{b}.give()")).collect();
                let binds = binds.join(", ");
                gives.push_str(&format!(
                    "{path}({binds}) => tagged({tag:?}, [(\"value\", Value::Array(vec![{}]))]),",
                    given.join(", ")
                ));
                takes.push_str(&format!(
                    "{tag:?} => {{ let x = payload(x, at)?; let [{binds}] = FromJson::take(x, &At::Key(at, \"value\"))?; {path}({binds}) }}"
                ));
            }
            (VariantForm::Struct, fields) => {
                let binds: Vec<_> = fields.iter().map(|f| f.name.clone()).collect();
                let given: Vec<_> = fields
                    .iter()
                    .map(|f| {
                        let s = shape_of(f);
                        let value = match is_u8(&s) {
                            true => format!("u32::from(*{}).give()", f.name),
                            false => rust::give(&s, &f.name),
                        };
                        format!("({:?}, {value})", f.name)
                    })
                    .collect();
                let read: Vec<_> = fields.iter().map(needed).collect();
                let keys: Vec<_> = binds.iter().map(|b| format!("{b:?}")).collect();
                gives.push_str(&format!(
                    "{path} {{ {} }} => tagged({tag:?}, [{}]),",
                    binds.join(", "),
                    given.join(", ")
                ));
                takes.push_str(&format!(
                    "{tag:?} => {{ let map = members(x, at, &[\"type\", {}])?; {path} {{ {} }} }}",
                    keys.join(", "),
                    read.join(", ")
                ));
            }
        }
    }
    if t.non_exhaustive {
        gives.push_str("_ => tagged(\"unknown\", []),");
    }
    to_json(out, name, &format!("match self {{ {gives} }}"));
    if api.taken.contains(name) {
        from_json(
            out,
            name,
            &format!(
                "Ok(match tag(x, at)? {{ {takes} other => return Err(At::Key(at, \"type\").refuse(format!(\"{{other:?}} is no type of this value\"))) }})"
            ),
        );
    }
}

/// An options object: the constructor's arguments are keys it must have, and
/// each builder is one it can have.
fn options(out: &mut String, name: &str, t: &TypeItem, api: &Api) {
    if !api.taken.contains(name) {
        return;
    }
    let Some(constructor) = &t.constructor else {
        return;
    };
    let needed: Vec<&str> = t
        .methods
        .get(constructor)
        .map(|c| c.args.iter().map(|a| a.name.as_str()).collect())
        .unwrap_or_default();
    let builders: Vec<_> = t
        .methods
        .iter()
        .filter(|(_, m)| m.role == Some(Role::Builder))
        .collect();
    let keys: Vec<_> = needed
        .iter()
        .copied()
        .chain(builders.iter().map(|b| b.0.as_str()))
        .map(|k| format!("{k:?}"))
        .collect();
    let read: Vec<_> = needed
        .iter()
        .map(|k| format!("need(map, {k:?}, at)?"))
        .collect();
    let mutable = if builders.is_empty() { "" } else { "mut " };
    let mut body = format!(
        "let map = members(x, at, &[{}])?; let {mutable}v = skpwright::{name}::{constructor}({});",
        keys.join(", "),
        read.join(", ")
    );
    for (key, b) in builders {
        body.push_str(&match b.args.is_empty() {
            // A builder without an argument turns something on.
            true => format!(
                "if map.contains_key({key:?}) && need(map, {key:?}, at)? {{ v = v.{key}(); }}"
            ),
            false => {
                format!("if map.contains_key({key:?}) {{ v = v.{key}(need(map, {key:?}, at)?); }}")
            }
        });
    }
    body.push_str("Ok(v)");
    from_json(out, name, &body);
}

/// A view as the object of its getters.
fn view(out: &mut String, name: &str, t: &TypeItem) {
    let members: Vec<_> = t
        .methods
        .iter()
        .filter(|(_, m)| m.role == Some(Role::Member) && m.args.is_empty())
        .filter_map(|(key, m)| {
            let value = rust::give(&m.returns.as_ref()?.shape, &format!("v.{key}()"));
            Some(format!("({key:?}, {value})"))
        })
        .collect();
    put(
        out,
        format_args!(
            "pub(crate) fn {}_view(v: &skpwright::{name}) -> Value {{ object([{}]) }}\n",
            crate::names::snake(name),
            members.join(", ")
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::Surface;

    fn read<T: serde::de::DeserializeOwned>(name: &str) -> T {
        let path = format!("{}/../../api/{name}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(path).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    /// The document is made by other code: the packages' values have to be of
    /// the same shape.
    #[test]
    fn the_members_of_a_structure_are_those_of_the_document() {
        let surface: Surface = read("surface.json");
        let schema: serde_json::Value = read("skpwright.schema.json");
        let mut seen = 0;
        for (name, t) in &surface.types {
            let shape = &schema["$defs"][crate::names::snake(name)];
            if t.class != Some(Class::Json) || !shape["properties"].is_object() {
                continue;
            }
            for f in &t.fields {
                assert!(
                    !shape["properties"][&f.name].is_null(),
                    "{name}::{} is not in the document",
                    f.name
                );
                seen += 1;
            }
        }
        assert!(seen > 100, "{seen}");
    }
}

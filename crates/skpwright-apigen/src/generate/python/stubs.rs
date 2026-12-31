//! The files of the Python package: the `TypedDict`s, the stubs of the native
//! module and the submodules of the value types.

use std::collections::BTreeMap;

use super::{class_of, is_json, put, type_name, Glue, Method};
use crate::generate::api::{name_in, Api, Language};
use crate::generate::MARK;
use crate::shape::{Class, Rule, Shape};
use crate::surface::{Role, TypeItem, VariantForm};

const HEAD: &str = include_str!("../../../templates/python_head.pyi");

/// Where a value of a shape stands.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// A parameter.
    Argument,
    /// A result of its own.
    Returned,
    /// Inside a structured value, in the shape of the document.
    Key,
}

/// The annotation of a value.
pub(super) fn annotation(api: &Api, s: &Shape, place: Place, rule: Rule) -> String {
    if rule == Rule::Keep {
        return "Sequence[str]".to_string();
    }
    let item = |place| {
        s.item
            .as_deref()
            .map_or("Any".to_string(), |i| annotation(api, i, place, Rule::Json))
    };
    let name = s.name.as_deref().unwrap_or_default();
    match s.class.as_str() {
        "number" if matches!(name, "f32" | "f64") => "float".to_string(),
        "number" => "int".to_string(),
        "int64" if place == Place::Key => "str | int".to_string(),
        "int64" => "int".to_string(),
        "bool" => "bool".to_string(),
        "string" => "str".to_string(),
        "path" => "str | os.PathLike[str]".to_string(),
        "bytes" => "bytes".to_string(),
        "option" => format!("{} | None", item(place)),
        "handle" | "id_text" | "release" => "str".to_string(),
        "enum" => type_name(api, name).to_string(),
        "list" if place == Place::Argument => format!("Sequence[{}]", item(place)),
        "list" => format!("list[{}]", item(place)),
        "array" if !name.is_empty() && place != Place::Key => type_name(api, name).to_string(),
        "array" if is_bytes(s) => "bytes".to_string(),
        "array" if place == Place::Key => format!("list[{}]", item(place)),
        "array" => {
            let one = item(place);
            match s.len {
                Some(n) if n <= 4 => format!("tuple[{}]", vec![one; n].join(", ")),
                _ => format!("tuple[{one}, ...]"),
            }
        }
        "tuple" if place == Place::Key => "Entry".to_string(),
        "tuple" => {
            let items: Vec<_> = s
                .items
                .iter()
                .map(|i| annotation(api, i, place, Rule::Json))
                .collect();
            format!("tuple[{}]", items.join(", "))
        }
        "model" => "Model".to_string(),
        "written" => "Written".to_string(),
        "loaded" => "Loaded".to_string(),
        "walk" => "WalkResult".to_string(),
        "entity" => name.strip_suffix("Ref").unwrap_or(name).to_string(),
        _ if is_json(s) && name.is_empty() => "Any".to_string(),
        _ => type_name(api, name).to_string(),
    }
}

fn is_bytes(s: &Shape) -> bool {
    super::is_bytes8(s)
}

/// A `TypedDict` in the form that takes any key.
fn typed_dict(out: &mut String, name: &str, keys: &[(String, String)], total: bool) {
    let keys: Vec<_> = keys
        .iter()
        .map(|(k, v)| format!("    {k:?}: {v:?},"))
        .collect();
    let total = if total { "" } else { ", total=False" };
    put(
        out,
        format_args!(
            "{name} = TypedDict(\n    {name:?},\n    {{\n{}\n    }}{total},\n)\n",
            keys.join("\n")
        ),
    );
}

fn key_annotation(api: &Api, s: &Shape) -> String {
    annotation(api, s, Place::Key, Rule::Json)
}

/// The types of the module `_types`, each under its Python name.
fn types(api: &Api) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (id, t) in &api.surface.types {
        if t.exclude.is_some() {
            continue;
        }
        let name = type_name(api, id).to_string();
        let mut text = String::new();
        match t.class {
            Some(Class::Enum) => {
                let values: Vec<_> = t.variants.iter().map(|v| format!("{:?}", v.json)).collect();
                put(
                    &mut text,
                    format_args!("{name}: TypeAlias = Literal[{}]\n", values.join(", ")),
                );
            }
            Some(Class::Array) => {
                let shape = t.fields.first().and_then(|f| f.shape.as_ref());
                let n = shape.and_then(|s| s.len).unwrap_or_default();
                put(
                    &mut text,
                    format_args!(
                        "{name}: TypeAlias = tuple[float, ...]\n\"\"\"{n} numbers.\"\"\"\n"
                    ),
                );
            }
            Some(Class::Json) if t.variants.is_empty() => structure(api, &mut text, &name, t),
            Some(Class::Json) => variants(api, &mut text, &name, t),
            Some(Class::Opaque) => put(
                &mut text,
                format_args!("{name}: TypeAlias = dict[str, Any]\n"),
            ),
            Some(Class::Options) => options(api, &mut text, &name, t),
            Some(Class::View) => {
                let keys: Vec<_> = t
                    .methods
                    .iter()
                    .filter(|(_, m)| m.role == Some(Role::Member) && m.args.is_empty())
                    .filter_map(|(k, m)| {
                        Some((k.clone(), key_annotation(api, &m.returns.as_ref()?.shape)))
                    })
                    .collect();
                typed_dict(&mut text, &name, &keys, true);
            }
            _ => continue,
        }
        out.insert(name, text);
    }
    let entry = [("key", "str | int"), ("value", "Any")];
    let written = [("bytes", "bytes"), ("notes", "list[Note]")];
    let loaded = [
        ("model", "Model"),
        ("notes", "list[Note]"),
        ("labels", "dict[str, str]"),
    ];
    let walk = [("visits", "list[Visit]"), ("truncated", "bool")];
    for (name, keys) in [
        ("Entry", &entry[..]),
        ("Written", &written[..]),
        ("Loaded", &loaded[..]),
        ("WalkResult", &walk[..]),
    ] {
        let keys: Vec<_> = keys
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let mut text = String::new();
        typed_dict(&mut text, name, &keys, true);
        out.insert(name.to_string(), text);
    }
    out
}

fn structure(api: &Api, out: &mut String, name: &str, t: &TypeItem) {
    if let [f] = t.fields.as_slice() {
        if f.name == "0" {
            let one = f
                .shape
                .as_ref()
                .map_or("Any".to_string(), |s| key_annotation(api, s));
            put(out, format_args!("{name}: TypeAlias = {one:?}\n"));
            return;
        }
    }
    let mut keys: Vec<_> = t
        .fields
        .iter()
        .filter_map(|f| Some((f.name.clone(), key_annotation(api, f.shape.as_ref()?))))
        .collect();
    if !t.hidden.is_empty() {
        keys.push(("stored".to_string(), "Any".to_string()));
    }
    // A key can be left out of an argument where the type has a default.
    let defaulted = t.constructor.is_some() || t.traits.iter().any(|t| t == "Default");
    typed_dict(out, name, &keys, !defaulted);
}

fn variants(api: &Api, out: &mut String, name: &str, t: &TypeItem) {
    let mut members = Vec::new();
    for v in &t.variants {
        if v.fields
            .iter()
            .any(|f| f.shape.as_ref().is_some_and(|s| s.class == "opaque"))
        {
            members.push("dict[str, Any]".to_string());
            continue;
        }
        let member = format!("_{name}{}", v.name);
        let mut keys = vec![("type".to_string(), format!("Literal[{:?}]", v.json))];
        for f in &v.fields {
            let Some(shape) = &f.shape else { continue };
            let key = match v.form {
                VariantForm::Tuple if v.fields.len() == 1 => "value".to_string(),
                _ => f.name.clone(),
            };
            keys.push((key, key_annotation(api, shape)));
        }
        if v.form == VariantForm::Tuple && v.fields.len() > 1 {
            keys.truncate(1);
            keys.push(("value".to_string(), "list[Any]".to_string()));
        }
        typed_dict(out, &member, &keys, true);
        members.push(member);
    }
    put(
        out,
        format_args!("{name}: TypeAlias = Union[{}]\n", members.join(", ")),
    );
}

fn options(api: &Api, out: &mut String, name: &str, t: &TypeItem) {
    let mut keys = Vec::new();
    for (key, m) in &t.methods {
        let constructor = t.constructor.as_deref() == Some(key.as_str());
        if constructor {
            for a in &m.args {
                keys.push((a.name.clone(), key_annotation(api, &a.value.shape)));
            }
        } else if m.role == Some(Role::Builder) {
            let value = m
                .args
                .first()
                .map_or("bool".to_string(), |a| key_annotation(api, &a.value.shape));
            keys.push((key.clone(), value));
        }
    }
    typed_dict(out, name, &keys, false);
}

fn types_module(types: &BTreeMap<String, String>) -> String {
    let mut out = format!(
        "# {MARK}\n\
         \"\"\"The shapes of the structured values, which are dicts.\"\"\"\n\n\
         from typing import Any, Literal, TypeAlias, TypedDict, Union\n\n"
    );
    // Aliases and unions name their members when they are made: the ones
    // that others are made of come first.
    let (plain, rest): (Vec<_>, Vec<_>) = types
        .iter()
        .partition(|(_, text)| !text.contains(": TypeAlias = Union["));
    for (_, text) in plain.into_iter().chain(rest) {
        out.push_str(text);
        out.push('\n');
    }
    out
}

/// A docstring of one line.
fn docstring(out: &mut String, indent: &str, doc: &str) {
    if !doc.is_empty() {
        let doc = doc.replace('\\', "\\\\").replace("\"\"\"", "'''");
        let space = if doc.ends_with('"') { " " } else { "" };
        put(out, format_args!("{indent}\"\"\"{doc}{space}\"\"\""));
    }
}

fn parameters(params: &[(String, String, bool)]) -> Vec<String> {
    params
        .iter()
        .map(|(name, ann, left_out)| {
            let default = if *left_out { " = ..." } else { "" };
            format!("{name}: {ann}{default}")
        })
        .collect()
}

fn stub(out: &mut String, indent: &str, receiver: Option<&str>, m: &Method) {
    let mut params = parameters(&m.params);
    if let Some(receiver) = receiver {
        params.insert(0, receiver.to_string());
    }
    let decorator = if receiver.is_none() && !indent.is_empty() {
        format!("{indent}@staticmethod\n")
    } else {
        String::new()
    };
    let name = if m.returns == "None" && m.name == "__init__" {
        "__init__"
    } else {
        &m.name
    };
    put(
        out,
        format_args!(
            "{decorator}{indent}def {name}({}) -> {}:",
            params.join(", "),
            m.returns
        ),
    );
    if m.doc.is_empty() {
        put(out, format_args!("{indent}    ..."));
    } else {
        docstring(out, &format!("{indent}    "), &m.doc);
    }
}

fn init_stubs(api: &Api, glue: &Glue, types: &[String]) -> String {
    let mut out = format!("# {MARK}\n");
    let imported: Vec<_> = types.iter().map(|t| format!("    {t},")).collect();
    let modules: Vec<_> = glue
        .modules
        .keys()
        .map(|m| format!("    {m} as {m},"))
        .collect();
    let head = HEAD
        .replace("    # MODULES\n", &(modules.join("\n") + "\n"))
        .replace("    # TYPES\n", &(imported.join("\n") + "\n"));
    // The head ends inside `Model`.
    out.push_str(&head);
    for m in &glue.model {
        let receiver = (!m.is_static).then_some("self");
        stub(&mut out, "    ", receiver, m);
    }
    for kind in &api.kinds {
        let class = class_of(api, kind);
        put(&mut out, format_args!("\n@final\nclass {class}:"));
        docstring(&mut out, "    ", &kind.handle.doc);
        put(&mut out, format_args!("    def id(self) -> str:"));
        docstring(&mut out, "        ", "The entity's handle.");
        put(
            &mut out,
            format_args!("    def __eq__(self, other: object) -> bool: ..."),
        );
        put(&mut out, format_args!("    def __hash__(self) -> int: ..."));
        for m in glue.entities.get(kind.word).into_iter().flatten() {
            stub(&mut out, "    ", Some("self"), m);
        }
    }
    for f in &glue.functions {
        out.push('\n');
        stub(&mut out, "", None, f);
    }
    for (name, c) in &api.surface.constants {
        if let (Some(python), Some(_)) = (name_in(&c.names, Language::Python), &c.literal) {
            put(&mut out, format_args!("\n{python}: Final[float]"));
            docstring(&mut out, "", &c.doc);
            debug_assert!(!name.is_empty());
        }
    }
    out
}

/// The names the package gives beyond those of the head.
fn exported(api: &Api, glue: &Glue, types: &[String]) -> (Vec<String>, Vec<String>) {
    let mut native: Vec<String> = api.kinds.iter().map(|k| class_of(api, k)).collect();
    native.extend(glue.functions.iter().map(|f| f.name.clone()));
    for c in api.surface.constants.values() {
        if let (Some(python), Some(_)) = (name_in(&c.names, Language::Python), &c.literal) {
            native.push(python.to_string());
        }
    }
    native.sort();
    let mut all = native.clone();
    all.extend(glue.modules.keys().cloned());
    all.extend(types.iter().cloned());
    (native, all)
}

fn init_module(api: &Api, glue: &Glue, types: &[String]) -> String {
    let (native, all) = exported(api, glue, types);
    let lines = |names: &[String]| {
        names
            .iter()
            .map(|n| format!("    {n},\n"))
            .collect::<String>()
    };
    let modules: Vec<_> = glue.modules.keys().cloned().collect();
    let legacy = [
        "TARGETS",
        "Error",
        "FileInfo",
        "Model",
        "__version__",
        "convert",
        "inspect",
        "open",
    ];
    let quoted: String = legacy
        .iter()
        .map(|n| n.to_string())
        .chain(all)
        .map(|n| format!("    {n:?},\n"))
        .collect();
    format!(
        "# {MARK}\n\
         \"\"\"Clean-room reader and writer for SketchUp ``.skp`` files.\"\"\"\n\n\
         from skpwright._native import (\n{}{})\n\
         from skpwright._types import (\n{})\n\
         from skpwright import (\n{})\n\n\
         __all__ = [\n{quoted}]\n",
        lines(&legacy.map(str::to_string)),
        lines(&native),
        lines(types),
        lines(&modules),
    )
}

/// A submodule: the functions of one value type.
fn submodule(name: &str, functions: &[Method], types: &[String]) -> String {
    let mut body = String::new();
    for m in functions {
        let params = parameters(&m.params)
            .join(", ")
            .replace(" = ...", " = None");
        let args: Vec<_> = m.params.iter().map(|p| p.0.clone()).collect();
        put(
            &mut body,
            format_args!("\ndef {}({params}) -> {}:", m.name, m.returns),
        );
        docstring(&mut body, "    ", &m.doc);
        put(
            &mut body,
            format_args!("    return _native.{name}_{}({})", m.name, args.join(", ")),
        );
    }
    let words: Vec<&str> = body
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .collect();
    let used: Vec<_> = types
        .iter()
        .filter(|t| words.contains(&t.as_str()))
        .map(|t| format!("    {t},\n"))
        .collect();
    let used = match used.is_empty() {
        true => String::new(),
        false => format!("from skpwright._types import (\n{})\n", used.concat()),
    };
    let sequence = match words.contains(&"Sequence") {
        true => "from collections.abc import Sequence\n",
        false => "",
    };
    format!(
        "# {MARK}\n\
         from __future__ import annotations\n\n\
         {sequence}from skpwright import _native\n\
         {used}{body}"
    )
}

pub(super) fn files(api: &Api, glue: &Glue) -> Vec<(String, String)> {
    let types = types(api);
    let names: Vec<String> = types
        .keys()
        .filter(|n| !n.starts_with('_'))
        .cloned()
        .collect();
    let mut files = vec![
        ("__init__.py".to_string(), init_module(api, glue, &names)),
        ("__init__.pyi".to_string(), init_stubs(api, glue, &names)),
        ("_types.py".to_string(), types_module(&types)),
    ];
    for (name, functions) in &glue.modules {
        files.push((format!("{name}.py"), submodule(name, functions, &names)));
    }
    files
}

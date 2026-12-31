//! `test/generated.test.mjs`: the getters and setters of the table as data,
//! and the template that drives them over corpus files.

use serde_json::{json, Value as Json};

use super::class_of;
use crate::generate::api::{Api, Call, Language, On};
use crate::generate::MARK;
use crate::overlay::{Compare, D9};
use crate::surface::{Json as Key, Role};
use crate::Finding;

const RUN: &str = include_str!("../../../templates/js_d9.mjs");

fn compare_name(c: Compare) -> &'static str {
    match c {
        Compare::Equal => "equal",
        Compare::Ref => "ref",
        Compare::Present => "present",
        Compare::First => "first",
        Compare::Fields => "fields",
        Compare::Ids => "ids",
        Compare::Vertices => "vertices",
    }
}

/// The word of the kind a call is made on; `None` for the model.
fn owner<'a>(call: &Call<'a>) -> Option<Option<&'a str>> {
    match call.on {
        On::Model { .. } => Some(None),
        On::Entity { kind, .. } => Some(Some(kind)),
        On::Nothing => None,
    }
}

pub fn module(api: &Api, findings: &mut Vec<Finding>) -> String {
    let mut kinds = Vec::new();
    for kind in &api.kinds {
        let (Ok(class), Some(list)) = (class_of(api, kind), api.enumeration(kind)) else {
            findings.push(Finding::new(kind.name, "no enumeration to test"));
            continue;
        };
        kinds.push(json!({
            "word": kind.word,
            "class": class,
            "list": list.name(Language::JavaScript),
            "within": list.args.iter().any(|a| a.name == "within"),
        }));
    }
    let mut getters = Vec::new();
    let mut setters = Vec::new();
    for call in &api.calls {
        let (Some(name), Some(on), Some(callable)) =
            (call.name(Language::JavaScript), owner(call), call.callable)
        else {
            continue;
        };
        if let Some(Key::Key { key, compare }) = &callable.json {
            getters.push(json!({
                "on": on,
                "get": name,
                "key": key,
                "compare": compare_name(*compare),
                "args": call.args.iter().map(|a| &a.name).collect::<Vec<_>>(),
                "enumeration": callable.role == Some(Role::Enumeration),
            }));
        }
        if callable.role != Some(Role::Setter) || callable.d9 == Some(D9::Skip) {
            continue;
        }
        let Some((getter, path)) = api.getter(call) else {
            findings.push(Finding::new(&call.item, "no getter to test it with"));
            continue;
        };
        let Some(get) = getter.name(Language::JavaScript) else {
            findings.push(Finding::new(&call.item, "its getter has no name"));
            continue;
        };
        // The arguments the getter takes say which value is meant.
        let keys: Vec<_> = getter.args.iter().map(|a| a.name.clone()).collect();
        let values: Vec<Json> = call
            .args
            .iter()
            .filter(|a| !keys.contains(&a.name))
            .map(|a| json!({"name": a.name, "optional": a.value.crossing.optional}))
            .collect();
        setters.push(json!({
            "on": on,
            "set": name,
            "get": get,
            "path": path,
            "keys": keys,
            "args": call.args.iter().map(|a| &a.name).collect::<Vec<_>>(),
            "values": values,
            "coupled": callable.coupled.is_some(),
        }));
    }
    let table = |v: &[Json]| {
        let lines: Vec<_> = v.iter().map(|v| format!("  {v},")).collect();
        format!("[\n{}\n]", lines.join("\n"))
    };
    format!(
        "// {MARK}\n\n\
         const KINDS = {};\n\n\
         const GETTERS = {};\n\n\
         const SETTERS = {};\n\n{RUN}",
        table(&kinds),
        table(&getters),
        table(&setters),
    )
}

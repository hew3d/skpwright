//! The generated tests: the table of getters and setters over the engine of
//! `templates/python_tests.py`.

use super::{json_of, put};
use crate::generate::api::{Api, Language, On};
use crate::generate::MARK;
use crate::overlay::D9;
use crate::surface::Role;

const ENGINE: &str = include_str!("../../../templates/python_tests.py");

fn text(value: Option<&str>) -> String {
    value.map_or("None".to_string(), |v| format!("{v:?}"))
}

fn rows(out: &mut String, name: &str, rows: &[String]) {
    let rows: Vec<_> = rows.iter().map(|r| format!("    {r},\n")).collect();
    put(out, format_args!("{name} = [\n{}]\n", rows.concat()));
}

pub(super) fn module(api: &Api) -> String {
    let mut enumerations = Vec::new();
    let mut getters = Vec::new();
    let mut setters = Vec::new();
    for call in &api.calls {
        let (Some(name), Some(callable)) = (call.name(Language::Python), call.callable) else {
            continue;
        };
        let kind = match call.on {
            On::Entity { kind, .. } => Some(kind),
            On::Model { .. } => None,
            On::Nothing => continue,
        };
        match callable.role {
            Some(Role::Enumeration) => {
                let id = call
                    .returns
                    .as_ref()
                    .and_then(|v| v.shape.item.as_ref())
                    .and_then(|i| i.name.as_deref());
                let Some(word) = id.and_then(|id| api.kinds.iter().find(|k| k.id == id)) else {
                    continue;
                };
                let (key, compare) = json_of(callable.json.as_ref()).unzip();
                enumerations.push(format!(
                    "({:?}, {name:?}, {}, {}, {})",
                    word.word,
                    text(key),
                    text(compare.as_deref()),
                    if call.args.is_empty() {
                        "False"
                    } else {
                        "True"
                    }
                ));
            }
            Some(Role::Getter) if call.args.is_empty() => {
                if let Some((key, compare)) = json_of(callable.json.as_ref()) {
                    getters.push(format!("({}, {name:?}, {key:?}, {compare:?})", text(kind)));
                }
            }
            Some(Role::Setter) if callable.d9 != Some(D9::Skip) => {
                let Some((getter, path)) = api.getter(call) else {
                    continue;
                };
                let Some(getter_name) = getter.name(Language::Python) else {
                    continue;
                };
                let params: Vec<_> = call
                    .args
                    .iter()
                    .map(|a| {
                        let optional = if a.value.crossing.optional {
                            "True"
                        } else {
                            "False"
                        };
                        format!("({:?}, {optional})", super::param_name(a))
                    })
                    .collect();
                let path: Vec<_> = path.iter().map(|p| format!("{p:?}")).collect();
                setters.push(format!(
                    "({}, {name:?}, {getter_name:?}, [{}], {}, [{}], {})",
                    text(kind),
                    path.join(", "),
                    if callable.coupled.is_some() {
                        "True"
                    } else {
                        "False"
                    },
                    params.join(", "),
                    getter.args.len(),
                ));
            }
            _ => {}
        }
    }
    let mut out = format!("# {MARK}\n");
    out.push_str(ENGINE);
    out.push_str("\n# ---- the table\n\n");
    rows(&mut out, "ENUMERATIONS", &enumerations);
    rows(&mut out, "GETTERS", &getters);
    rows(&mut out, "SETTERS", &setters);
    out
}

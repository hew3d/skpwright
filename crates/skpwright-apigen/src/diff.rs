//! The table's text, and what differs between two of them.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::{Finding, TABLE};

/// A value on one line when it fits in this many bytes.
const LINE: usize = 100;

/// The table as text: objects and arrays that are short stay on one line.
pub fn print(value: &Value) -> String {
    let mut out = String::new();
    write(value, 0, &mut out);
    out.push('\n');
    out
}

fn write(value: &Value, depth: usize, out: &mut String) {
    let flat = value.to_string();
    let entries: Vec<(Option<&String>, &Value)> = match value {
        Value::Object(o) if flat.len() > LINE => o.iter().map(|(k, v)| (Some(k), v)).collect(),
        Value::Array(a) if flat.len() > LINE => a.iter().map(|v| (None, v)).collect(),
        _ => return out.push_str(&flat),
    };
    let (open, close) = if value.is_object() {
        ('{', '}')
    } else {
        ('[', ']')
    };
    out.push(open);
    for (i, (key, v)) in entries.into_iter().enumerate() {
        out.push_str(if i == 0 { "\n" } else { ",\n" });
        out.push_str(&" ".repeat(depth + 1));
        if let Some(key) = key {
            out.push_str(&Value::from(key.as_str()).to_string());
            out.push_str(": ");
        }
        write(v, depth + 1, out);
    }
    out.push('\n');
    out.push_str(&" ".repeat(depth));
    out.push(close);
}

/// The items of a table: a type without its members, and each member.
fn items(table: &Value) -> BTreeMap<String, Value> {
    let mut items = BTreeMap::new();
    let Some(sections) = table.as_object() else {
        return items;
    };
    for (section, held) in sections {
        let Some(held) = held.as_object() else {
            items.insert(section.clone(), held.clone());
            continue;
        };
        for (name, item) in held {
            let mut item = item.clone();
            for members in ["methods", "constants"] {
                let taken = item.as_object_mut().and_then(|o| o.remove(members));
                for (member, value) in taken.iter().filter_map(Value::as_object).flatten() {
                    items.insert(format!("{name}::{member}"), value.clone());
                }
            }
            items.insert(name.clone(), item);
        }
    }
    items
}

/// The findings for a checked-in table that is not `wanted`.
pub fn compare(held: Option<&str>, wanted: &str) -> Vec<Finding> {
    const HINT: &str = "run `skpwright-apigen extract`";
    let Some(held) = held else {
        return vec![Finding::new(TABLE, format!("the file is missing; {HINT}"))];
    };
    if held == wanted {
        return Vec::new();
    }
    let mut findings = vec![Finding::new(TABLE, format!("the file is stale; {HINT}"))];
    let parse = |text| serde_json::from_str::<Value>(text).ok();
    let (Some(held), Some(wanted)) = (parse(held), parse(wanted)) else {
        findings.push(Finding::new(TABLE, "the file is not JSON"));
        return findings;
    };
    let (held, wanted) = (items(&held), items(&wanted));
    for name in held.keys().chain(wanted.keys()).collect::<BTreeSet<_>>() {
        let text = match (held.get(name), wanted.get(name)) {
            (Some(a), Some(b)) if a == b => continue,
            (Some(_), Some(_)) => "differs from its entry in api/surface.json",
            (None, _) => "is not in api/surface.json",
            (_, None) => "is in api/surface.json and not in the crate",
        };
        findings.push(Finding::new(name, text));
    }
    findings
}

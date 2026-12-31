//! JSON documents against a schema of draft 2020-12.
//!
//! It knows the keywords and the patterns `api/skpwright.schema.json` uses
//! and refuses any other, so that a schema cannot say more than is checked.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::Finding;

/// Keywords that say nothing about a document.
const NOTES: [&str; 6] = [
    "$schema",
    "$defs",
    "title",
    "description",
    "default",
    "$comment",
];

/// What a value has wrong, at its path.
#[derive(Debug)]
struct Fault {
    path: String,
    text: String,
}

pub struct Schema {
    root: Value,
}

impl Schema {
    /// The schema of `text`, whose every keyword is one that is checked.
    pub fn parse(text: &str) -> Result<Schema, String> {
        let root: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let schema = Schema { root };
        schema.known(&schema.root, "")?;
        Ok(schema)
    }

    fn known(&self, schema: &Value, at: &str) -> Result<(), String> {
        let Some(map) = schema.as_object() else {
            return Err(format!("{at}: not an object"));
        };
        for (key, value) in map {
            let at = format!("{at}/{key}");
            let wrong = || Err(format!("{at}: a value this keyword does not take here"));
            match key.as_str() {
                "properties" | "$defs" => {
                    let Some(members) = value.as_object() else {
                        return wrong();
                    };
                    for (name, value) in members {
                        self.known(value, &format!("{at}/{name}"))?;
                    }
                }
                "anyOf" | "oneOf" | "prefixItems" => {
                    let Some(list) = value.as_array() else {
                        return wrong();
                    };
                    for (n, value) in list.iter().enumerate() {
                        self.known(value, &format!("{at}/{n}"))?;
                    }
                }
                "items" => self.known(value, &at)?,
                "additionalProperties" if value == &Value::Bool(false) => {}
                "$ref" => {
                    let Some(_) = value.as_str().and_then(|to| self.target(to)) else {
                        return wrong();
                    };
                }
                "pattern" => match value.as_str().map(|p| matches(p, "")) {
                    Some(Some(_)) => {}
                    _ => return wrong(),
                },
                "type" | "const" | "enum" | "required" | "minItems" | "maxItems" | "minimum"
                | "maximum" => {}
                key if NOTES.contains(&key) => {}
                _ => return Err(format!("{at}: the keyword is not known here")),
            }
        }
        Ok(())
    }

    fn target(&self, to: &str) -> Option<&Value> {
        self.root.pointer(to.strip_prefix('#')?)
    }

    /// The first fault of `value`.
    pub fn check(&self, value: &Value) -> Result<(), Finding> {
        (self.value(&self.root, value, &mut String::new()))
            .map_err(|fault| Finding::new(fault.path, fault.text))
    }

    fn value(&self, schema: &Value, value: &Value, path: &mut String) -> Result<(), Fault> {
        let fault = |path: &str, text: String| {
            Err(Fault {
                path: path.to_string(),
                text,
            })
        };
        for (key, held) in schema.as_object().into_iter().flatten() {
            let good = match key.as_str() {
                "$ref" => {
                    if let Some(to) = held.as_str().and_then(|to| self.target(to)) {
                        self.value(to, value, path)?;
                    }
                    true
                }
                "type" => held.as_str().is_some_and(|t| is(value, t)),
                "const" => value == held,
                "enum" => held.as_array().is_some_and(|of| of.contains(value)),
                "minimum" => value
                    .as_f64()
                    .zip(held.as_f64())
                    .is_none_or(|(v, m)| v >= m),
                "maximum" => value
                    .as_f64()
                    .zip(held.as_f64())
                    .is_none_or(|(v, m)| v <= m),
                "minItems" => len(value).zip(held.as_u64()).is_none_or(|(n, m)| n >= m),
                "maxItems" => len(value).zip(held.as_u64()).is_none_or(|(n, m)| n <= m),
                "pattern" => (value.as_str().zip(held.as_str()))
                    .is_none_or(|(text, pattern)| matches(pattern, text) == Some(true)),
                "anyOf" | "oneOf" => {
                    self.branches(key == "oneOf", held, value, path)?;
                    true
                }
                "required" => {
                    let has = |key: &str| value.get(key).is_some();
                    let mut keys = held
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str);
                    match keys.find(|key| value.is_object() && !has(key)) {
                        Some(key) => return fault(path, format!("the key {key:?} is missing")),
                        None => true,
                    }
                }
                _ => true,
            };
            if !good {
                let short: String = value.to_string().chars().take(60).collect();
                return fault(path, format!("{key} {held} does not hold for {short}"));
            }
        }
        match value {
            Value::Object(members) => self.members(schema, members, path),
            Value::Array(list) => {
                let first = schema.get("prefixItems").and_then(Value::as_array);
                let first = first.map_or(&[][..], Vec::as_slice);
                for (n, value) in list.iter().enumerate() {
                    if let Some(of) = first.get(n).or(schema.get("items")) {
                        within(path, &n.to_string(), |path| self.value(of, value, path))?;
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn members(
        &self,
        schema: &Value,
        members: &Map<String, Value>,
        path: &mut String,
    ) -> Result<(), Fault> {
        let known = schema.get("properties").and_then(Value::as_object);
        let closed = schema.get("additionalProperties").is_some();
        for (key, value) in members {
            within(path, key, |path| {
                match known.and_then(|known| known.get(key)) {
                    Some(of) => self.value(of, value, path),
                    None if closed => Err(Fault {
                        path: path.clone(),
                        text: "the key is not known here".into(),
                    }),
                    None => Ok(()),
                }
            })?;
        }
        Ok(())
    }

    /// The fault of the form that fits furthest stands for all of them.
    fn branches(
        &self,
        one: bool,
        forms: &Value,
        value: &Value,
        path: &mut String,
    ) -> Result<(), Fault> {
        let mut fits = 0;
        let mut furthest: Option<Fault> = None;
        for form in forms.as_array().into_iter().flatten() {
            match self.value(form, value, path) {
                Ok(()) => fits += 1,
                Err(fault) => {
                    let further = |held: &Fault| fault.path.len() > held.path.len();
                    if furthest.as_ref().is_none_or(further) {
                        furthest = Some(fault);
                    }
                }
            }
        }
        match (fits, furthest) {
            (1.., _) if !one || fits == 1 => Ok(()),
            (0, Some(fault)) => Err(fault),
            _ => Err(Fault {
                path: path.clone(),
                text: format!("{fits} of the forms fit"),
            }),
        }
    }
}

fn within<T>(path: &mut String, step: &str, f: impl FnOnce(&mut String) -> T) -> T {
    let len = path.len();
    path.push('/');
    path.push_str(step);
    let out = f(path);
    // A fault holds a copy.
    path.truncate(len);
    out
}

fn len(value: &Value) -> Option<u64> {
    value.as_array().map(|list| list.len() as u64)
}

fn is(value: &Value, kind: &str) -> bool {
    match kind {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "string" => value.is_string(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        _ => false,
    }
}

/// Whether `text` matches one of the patterns the schema uses; `None` for
/// any other pattern.
fn matches(pattern: &str, text: &str) -> Option<bool> {
    let hex = |s: &str| s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    Some(match pattern {
        "^[0-9]{1,20}$" => {
            (1..=20).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
        }
        "^NaN:[0-9a-f]{8,16}$" => (text.strip_prefix("NaN:"))
            .is_some_and(|rest| (8..=16).contains(&rest.len()) && hex(rest)),
        "^[A-Za-z0-9+/]*={0,2}$" => {
            let body = text.trim_end_matches('=');
            text.len() - body.len() <= 2
                && body
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
        }
        _ => return None,
    })
}

/// The JSON files at `paths`, those of a directory in its place.
fn documents(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for path in paths {
        if !path.is_dir() {
            out.push(path.clone());
            continue;
        }
        let failed = |e: std::io::Error| format!("{}: {e}", path.display());
        let mut inside = Vec::new();
        for entry in fs::read_dir(path).map_err(failed)? {
            let path = entry.map_err(failed)?.path();
            if path.is_dir() || path.extension().is_some_and(|x| x == "json") {
                inside.push(path);
            }
        }
        inside.sort();
        out.extend(documents(&inside)?);
    }
    Ok(out)
}

/// The documents at `paths` against the schema at `schema`: how many there
/// were, and the first fault of each that does not hold to it.
pub fn run(schema: &Path, paths: &[PathBuf]) -> Result<(usize, Vec<Finding>), String> {
    let read =
        |path: &Path| fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
    let schema = Schema::parse(&read(schema)?).map_err(|e| format!("{}: {e}", schema.display()))?;
    let files = documents(paths)?;
    if files.is_empty() {
        return Err("no JSON file to validate".into());
    }
    let mut findings = Vec::new();
    for file in &files {
        let found = match serde_json::from_str(&read(file)?) {
            Ok(value) => schema.check(&value),
            Err(e) => Err(Finding::new("", e.to_string())),
        };
        if let Err(f) = found {
            findings.push(Finding::new(
                format!("{}#{}", file.display(), f.item),
                f.text,
            ));
        }
    }
    Ok((files.len(), findings))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fault(schema: &Value, value: Value) -> Option<String> {
        let schema = Schema::parse(&schema.to_string()).unwrap();
        schema
            .check(&value)
            .err()
            .map(|f| format!("{}: {}", f.item, f.text))
    }

    #[test]
    fn a_fault_names_its_path() {
        let schema = json!({
            "$ref": "#/$defs/a",
            "$defs": { "a": {
                "type": "object",
                "properties": {
                    "n": { "type": "integer", "minimum": 0, "maximum": 3 },
                    "pair": {
                        "type": "array", "minItems": 2, "maxItems": 2,
                        "prefixItems": [{ "type": "string" }, { "type": "number" }]
                    },
                    "of": { "oneOf": [
                        { "type": "object", "properties": { "k": { "const": 1 } }, "required": ["k"] },
                        { "type": "string", "pattern": "^[0-9]{1,20}$" }
                    ] }
                },
                "required": ["n"],
                "additionalProperties": false
            } }
        });
        let at = |value| fault(&schema, value).unwrap_or_default();
        assert_eq!(at(json!({ "n": 3, "pair": ["a", 1.5], "of": "12" })), "");
        assert!(at(json!({})).starts_with(": the key \"n\""));
        assert!(at(json!({ "n": 4 })).starts_with("/n: maximum"));
        assert!(at(json!({ "n": 1.0 })).starts_with("/n: type"));
        assert!(at(json!({ "n": 1, "x": 1 })).starts_with("/x: the key is not known"));
        assert!(at(json!({ "n": 1, "pair": ["a"] })).starts_with("/pair: minItems"));
        assert!(at(json!({ "n": 1, "pair": ["a", "b"] })).starts_with("/pair/1: type"));
        assert!(at(json!({ "n": 1, "of": { "k": 2 } })).starts_with("/of/k: const"));
        assert!(at(json!({ "n": 1, "of": "1a" })).starts_with("/of: "));
    }

    #[test]
    fn a_keyword_that_is_not_checked_is_refused() {
        for schema in [
            json!({ "maxLength": 3 }),
            json!({ "properties": { "a": { "pattern": "x+" } } }),
            json!({ "$ref": "#/$defs/none" }),
        ] {
            assert!(Schema::parse(&schema.to_string()).is_err(), "{schema}");
        }
    }
}

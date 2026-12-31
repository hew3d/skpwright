//! Where a value of the document holds bytes, which a package gives as a
//! `Uint8Array` and the document as base64.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::generate::api::Api;
use crate::shape::{Class, Shape};
use crate::surface::{Role, TypeItem, VariantForm};

/// The tables `support::js` follows, one static per type that holds bytes.
pub struct Nodes<'k, 'a> {
    api: &'k Api<'a>,
    holding: BTreeSet<&'a str>,
    made: BTreeMap<String, String>,
}

/// The bytes of a dictionary's eight, which the shape has as an array.
fn is_bytes(s: &Shape) -> bool {
    s.class == "bytes"
        || (s.class == "array"
            && s.name.is_none()
            && s.len == Some(8)
            && s.item
                .as_ref()
                .is_some_and(|i| i.name.as_deref() == Some("u8")))
}

/// The shapes a type's object holds, under their keys, and the tag of the
/// variant that has them.
fn members(t: &TypeItem) -> Vec<(Option<&str>, &str, &Shape)> {
    let mut out = Vec::new();
    if t.class == Some(Class::View) {
        for (key, m) in &t.methods {
            if m.role == Some(Role::Member) && m.args.is_empty() {
                if let Some(v) = &m.returns {
                    out.push((None, key.as_str(), &v.shape));
                }
            }
        }
        return out;
    }
    for f in &t.fields {
        if let Some(s) = &f.shape {
            out.push((None, f.name.as_str(), s));
        }
    }
    for v in &t.variants {
        for f in &v.fields {
            let Some(s) = &f.shape else { continue };
            let key = match v.form {
                VariantForm::Struct => f.name.as_str(),
                _ => "value",
            };
            out.push((Some(v.json.as_str()), key, s));
        }
    }
    out
}

impl<'k, 'a> Nodes<'k, 'a> {
    pub fn new(api: &'k Api<'a>) -> Nodes<'k, 'a> {
        let mut holding: BTreeSet<&str> = BTreeSet::new();
        loop {
            let before = holding.len();
            for (name, t) in &api.surface.types {
                let found = members(t).iter().any(|(_, _, s)| {
                    let mut found = false;
                    s.visit(&mut |s| {
                        found |=
                            is_bytes(s) || s.name.as_deref().is_some_and(|n| holding.contains(n));
                    });
                    found
                });
                if found {
                    holding.insert(name);
                }
            }
            if holding.len() == before {
                break;
            }
        }
        Nodes {
            api,
            holding,
            made: BTreeMap::new(),
        }
    }

    /// The expression for where a value of `s` holds bytes, if it does.
    pub fn of(&mut self, s: &Shape) -> Option<String> {
        if is_bytes(s) {
            return Some("&Node::Bytes".to_string());
        }
        if let Some(name) = s.name.as_deref().filter(|n| self.holding.contains(n)) {
            return Some(self.named(name));
        }
        if s.class == "tuple" {
            // A pair crosses as `{key, value}`.
            let value = s.items.get(1)?;
            let value = self.of(value)?;
            return Some(format!("&Node::Fields(&[(\"value\", {value})])"));
        }
        // A list and an option pass through.
        let item = s.item.as_deref()?;
        self.of(item)
    }

    fn named(&mut self, name: &str) -> String {
        let constant = format!("B_{}", crate::names::snake(name).to_uppercase());
        if !self.made.contains_key(name) {
            // Before its members, which may hold the type again.
            self.made.insert(name.to_string(), String::new());
            let t = self.api.type_of(name);
            let mut plain: Vec<String> = Vec::new();
            let mut tagged: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for (tag, key, s) in t.map(members).unwrap_or_default() {
                if let Some(node) = self.of(s) {
                    let entry = format!("({key:?}, {node})");
                    match tag {
                        Some(tag) => tagged.entry(tag.to_string()).or_default().push(entry),
                        None => plain.push(entry),
                    }
                }
            }
            let node = match tagged.is_empty() {
                true => format!("Node::Fields(&[{}])", plain.join(", ")),
                false => {
                    let variants: Vec<_> = tagged
                        .iter()
                        .map(|(tag, fields)| format!("({tag:?}, &[{}] as &[_])", fields.join(", ")))
                        .collect();
                    format!("Node::Tagged(&[{}])", variants.join(", "))
                }
            };
            self.made.insert(name.to_string(), node);
        }
        format!("&{constant}")
    }

    /// The statics the expressions name.
    pub fn statics(&self) -> String {
        let mut out = String::new();
        for (name, node) in &self.made {
            let constant = format!("B_{}", crate::names::snake(name).to_uppercase());
            let _ = writeln!(out, "static {constant}: Node = {node};");
        }
        out
    }
}

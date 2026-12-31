//! Shared by the JSON tests: corpus reading, and a JSON tree that keeps the
//! order of keys and the text of numbers, so that an edited document differs
//! from the written one only where it was edited.
#![allow(dead_code)]

use std::path::PathBuf;

pub fn corpus_bytes(rel: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// Strings and scalars keep their source text.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Scalar(String),
    Text(String),
    Array(Vec<Node>),
    Object(Vec<(String, Node)>),
}

impl Node {
    pub fn parse(text: &str) -> Node {
        let mut at = 0;
        let node = value(text.as_bytes(), &mut at);
        space(text.as_bytes(), &mut at);
        assert_eq!(at, text.len(), "text after the JSON value");
        node
    }

    /// A string with no character that needs an escape.
    pub fn string(s: &str) -> Node {
        Node::Text(format!("\"{s}\""))
    }

    pub fn print(&self) -> String {
        match self {
            Node::Scalar(s) | Node::Text(s) => s.clone(),
            Node::Array(a) => {
                let parts: Vec<String> = a.iter().map(Node::print).collect();
                format!("[{}]", parts.join(","))
            }
            Node::Object(o) => {
                let parts: Vec<String> = o
                    .iter()
                    .map(|(k, v)| format!("{k}:{}", v.print()))
                    .collect();
                format!("{{{}}}", parts.join(","))
            }
        }
    }

    pub fn get(&self, key: &str) -> Option<&Node> {
        let Node::Object(o) = self else { return None };
        let quoted = format!("\"{key}\"");
        o.iter().find(|(k, _)| *k == quoted).map(|(_, v)| v)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Node> {
        let Node::Object(o) = self else { return None };
        let quoted = format!("\"{key}\"");
        o.iter_mut().find(|(k, _)| *k == quoted).map(|(_, v)| v)
    }

    pub fn remove(&mut self, key: &str) {
        let Node::Object(o) = self else {
            panic!("not an object")
        };
        let quoted = format!("\"{key}\"");
        o.retain(|(k, _)| *k != quoted);
    }

    pub fn array_mut(&mut self) -> &mut Vec<Node> {
        match self {
            Node::Array(a) => a,
            other => panic!("not an array: {}", other.print()),
        }
    }

    /// The element of the top-level array `list` whose `id` is `id`.
    pub fn element_mut(&mut self, list: &str, id: &str) -> &mut Node {
        let want = Node::string(id);
        self.get_mut(list)
            .unwrap_or_else(|| panic!("no {list}"))
            .array_mut()
            .iter_mut()
            .find(|e| e.get("id") == Some(&want))
            .unwrap_or_else(|| panic!("no {id} in {list}"))
    }

    /// Whether any object of the tree has the key.
    pub fn holds_key(&self, key: &str) -> bool {
        let quoted = format!("\"{key}\"");
        let mut left = vec![self];
        while let Some(n) = left.pop() {
            match n {
                Node::Array(a) => left.extend(a),
                Node::Object(o) => {
                    if o.iter().any(|(k, _)| *k == quoted) {
                        return true;
                    }
                    left.extend(o.iter().map(|(_, v)| v));
                }
                _ => {}
            }
        }
        false
    }
}

fn space(t: &[u8], at: &mut usize) {
    while t.get(*at).is_some_and(u8::is_ascii_whitespace) {
        *at += 1;
    }
}

fn token<'a>(t: &'a [u8], at: &mut usize) -> &'a str {
    space(t, at);
    let start = *at;
    if t[*at] == b'"' {
        *at += 1;
        while t[*at] != b'"' {
            *at += if t[*at] == b'\\' { 2 } else { 1 };
        }
        *at += 1;
    } else {
        while *at < t.len() && !b",]}: \n\r\t".contains(&t[*at]) {
            *at += 1;
        }
    }
    std::str::from_utf8(&t[start..*at]).expect("UTF-8")
}

/// Whether the next byte is `b`, taking it if so.
fn next_is(t: &[u8], at: &mut usize, b: u8) -> bool {
    space(t, at);
    let found = t.get(*at) == Some(&b);
    *at += usize::from(found);
    found
}

fn value(t: &[u8], at: &mut usize) -> Node {
    if next_is(t, at, b'[') {
        let mut a = Vec::new();
        while !next_is(t, at, b']') {
            a.push(value(t, at));
            next_is(t, at, b',');
        }
        Node::Array(a)
    } else if next_is(t, at, b'{') {
        let mut o = Vec::new();
        while !next_is(t, at, b'}') {
            let key = token(t, at).to_string();
            assert!(next_is(t, at, b':'), "no colon after {key}");
            o.push((key, value(t, at)));
            next_is(t, at, b',');
        }
        Node::Object(o)
    } else {
        let s = token(t, at);
        if s.starts_with('"') {
            Node::Text(s.to_string())
        } else {
            Node::Scalar(s.to_string())
        }
    }
}

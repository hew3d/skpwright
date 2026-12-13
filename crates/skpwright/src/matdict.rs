//! The attribute dictionaries of a `materials/<folder>/material.xml`
//! (§16.6, §16.8): the `<P:AttributeDictionaries>` block (`n0` when
//! generated), last in `mat:material`, whose namespace that element declares
//! under the block's prefix. Text sits in
//! CDATA sections, which the other readers of the document must not see.
//!
//! An attribute's `type` is the tag of the matching `model.dat` value
//! record less `0x38a3`: 4 an integer, 6 a double, 7 a bool, 10 text,
//! 11 an array of `value` elements (`corpus/2022/minecraft_torch.skp`,
//! `corpus/2023/test_axes.skp`; 6 and 11 are seen only outside the
//! corpus).

use std::borrow::Cow;
use std::collections::HashSet;

use crate::read26::{tag_end, unescape, xml_attrs};
use crate::xml26::{esc_attr_uncounted, g17, xml_char};
use crate::{Dictionary, Value};

/// The prefix a generated block uses. A block read from a document keeps
/// the prefix the document gives it.
const PREFIX: &str = "n0";
const TYPES: &str = "http://sketchup.google.com/schemas/1.0/types";

/// The prefix of a block whose name starts `name` (the text after `<`):
/// `P:AttributeDictionaries`, followed by a delimiter.
fn block_prefix(name: &str) -> Option<&str> {
    let len = name
        .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')))
        .unwrap_or(name.len());
    let prefix = name[..len].strip_suffix(":AttributeDictionaries")?;
    (!prefix.is_empty() && !prefix.contains(':')).then_some(prefix)
}

/// The `xmlns:` declaration of `prefix` for the types namespace.
fn declaration(prefix: &str) -> String {
    format!(" xmlns:{prefix}=\"{TYPES}\"")
}

/// Every prefix the document declares for the types namespace: each
/// `="<types>"` preceded by `xmlns:P`.
fn declared_prefixes(xml: &str) -> HashSet<&str> {
    let mut declared = HashSet::new();
    for (at, _) in xml.match_indices(&format!("=\"{TYPES}\"")) {
        let before = &xml[..at];
        let start = before
            .trim_end_matches(|c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
            .len();
        let prefix = &before[start..];
        if !prefix.is_empty() && before[..start].ends_with("xmlns:") {
            declared.insert(prefix);
        }
    }
    declared
}

/// The first block whose prefix the document declares for the types
/// namespace, else the first block of any prefix: where the block starts and
/// its prefix.
fn open(xml: &str) -> Option<(usize, &str)> {
    let declared = declared_prefixes(xml);
    let mut first = None;
    for (at, _) in xml.match_indices('<') {
        let Some(prefix) = block_prefix(&xml[at + 1..]) else {
            continue;
        };
        if declared.contains(prefix) {
            return Some((at, prefix));
        }
        first.get_or_insert((at, prefix));
    }
    first
}

/// Elements and arrays nest no deeper in any file; a hostile document must
/// not exhaust the stack.
const DEPTH: usize = 40;

/// The dictionary block of one document.
pub(crate) struct Block<'a> {
    /// The block's text, from its open tag to its close tag.
    pub text: &'a str,
    pub dictionaries: Vec<Dictionary>,
    /// What the model does not take, one description each.
    pub unread: Vec<String>,
}

#[derive(Default)]
struct Element<'a> {
    name: &'a str,
    /// The start tag, from its `<`.
    tag: &'a str,
    children: Vec<Element<'a>>,
    text: String,
    cdata: Option<String>,
}

impl Element<'_> {
    fn attr(&self, name: &str) -> Option<String> {
        xml_attrs(self.tag, &format!("<{}", self.name))?.remove(name)
    }
}

/// The element that starts `s`, and its length. `None` for a document that
/// ends inside it or nests too deep.
fn element(s: &str) -> Option<(Element<'_>, usize)> {
    let mut open: Vec<Element<'_>> = Vec::new();
    let mut at = 0;
    loop {
        let rest = &s[at..];
        if let Some(c) = rest.strip_prefix("<![CDATA[") {
            let end = c.find("]]>")?;
            open.last_mut()?
                .cdata
                .get_or_insert_default()
                .push_str(&c[..end]);
            at += "<![CDATA[".len() + end + 3;
        } else if rest.starts_with("<!--") {
            at += rest.find("-->")? + 3;
        } else if rest.starts_with("</") {
            at += rest.find('>')? + 1;
            let done = open.pop()?;
            match open.last_mut() {
                Some(parent) => parent.children.push(done),
                None => return Some((done, at)),
            }
        } else if rest.starts_with('<') {
            let end = tag_end(rest)?;
            let name = rest[1..end]
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()?;
            let e = Element {
                name,
                tag: &rest[..=end],
                ..Element::default()
            };
            at += end + 1;
            if rest[..end].ends_with('/') {
                match open.last_mut() {
                    Some(parent) => parent.children.push(e),
                    None => return Some((e, at)),
                }
            } else if open.len() < DEPTH {
                open.push(e);
            } else {
                return None;
            }
        } else {
            let end = rest.find('<')?;
            open.last_mut()?.text.push_str(&rest[..end]);
            at += end;
        }
    }
}

/// The value of an `Attribute` or `value` element; `None`, and noted, where
/// its type or text is not one this reads.
fn value(e: &Element<'_>, unread: &mut Vec<String>) -> Option<Value> {
    let code = e.attr("type").unwrap_or_default();
    let text = e.text.trim();
    let v = match code.as_str() {
        "4" => text.parse().ok().map(Value::Int),
        "6" => text.parse().ok().map(Value::Double),
        "7" => match text {
            "0" => Some(Value::Bool(false)),
            "1" => Some(Value::Bool(true)),
            _ => None,
        },
        "10" => Some(Value::Text(match &e.cdata {
            Some(c) => c.clone(),
            None => unescape(text),
        })),
        "11" => Some(Value::Array(
            e.children
                .iter()
                .filter(|c| c.name == "value")
                .filter_map(|c| value(c, unread))
                .collect(),
        )),
        _ => None,
    };
    if v.is_none() {
        unread.push(format!("value of type {code}"));
    }
    v
}

/// `xml` without its dictionary block, and the block. The error is for a
/// block that does not close; the document is then returned whole.
pub(crate) fn split(xml: &str) -> (Cow<'_, str>, Result<Option<Block<'_>>, ()>) {
    let Some((start, prefix)) = open(xml) else {
        return (Cow::Borrowed(xml), Ok(None));
    };
    let Some((root, len)) = element(&xml[start..]) else {
        return (Cow::Borrowed(xml), Err(()));
    };
    let dictionary = format!("{prefix}:AttributeDictionary");
    let attribute = format!("{prefix}:Attribute");
    let mut unread = Vec::new();
    let dictionaries = root
        .children
        .iter()
        .filter(|d| d.name == dictionary)
        .map(|d| Dictionary {
            name: d.attr("name").unwrap_or_default(),
            entries: d
                .children
                .iter()
                .filter(|a| a.name == attribute)
                .filter_map(|a| {
                    let v = value(a, &mut unread)?;
                    Some((a.attr("key").unwrap_or_default(), v))
                })
                .collect(),
            flag: 0,
        })
        .collect();
    let rest = [&xml[..start], &xml[start + len..]].concat();
    (
        Cow::Owned(rest),
        Ok(Some(Block {
            text: &xml[start..start + len],
            dictionaries,
            unread,
        })),
    )
}

/// `s` as CDATA sections: `]]>` cannot stand in one, so it is split
/// between two. Characters XML cannot carry are dropped and counted in
/// `dropped`, as [`esc`] drops them.
fn cdata(s: &str, dropped: &mut usize) -> String {
    let s: String = s
        .chars()
        .filter(|&c| {
            let keep = xml_char(c);
            *dropped += usize::from(!keep);
            keep
        })
        .collect();
    format!("<![CDATA[{}]]>", s.replace("]]>", "]]]]><![CDATA[>"))
}

/// The `type`, the further attributes and the content of a value, `indent`
/// spaces deep. `None` for a value no observed type code stands for; those
/// inside an array are counted in `lost`.
fn encode(
    v: &Value,
    indent: usize,
    lost: &mut usize,
    dropped: &mut usize,
) -> Option<(u32, String, String)> {
    let plain = |code, text| Some((code, String::new(), text));
    match v {
        Value::Int(i) => plain(4, i.to_string()),
        Value::Double(f) => plain(6, g17(*f)),
        Value::Bool(b) => plain(7, (*b as u8).to_string()),
        Value::Text(s) => {
            let (deeper, text) = (indent + 2, cdata(s, dropped));
            plain(10, format!("\n{:deeper$}{text}\n{:indent$}", "", ""))
        }
        Value::Array(items) => {
            let mut body = String::new();
            let mut count = 0;
            for i in items {
                match encode(i, indent + 2, lost, dropped) {
                    Some((code, more, content)) => {
                        count += 1;
                        body.push_str(&format!(
                            "\n{:1$}<value type=\"{code}\"{more}>{content}</value>",
                            "",
                            indent + 2
                        ));
                    }
                    None => *lost += 1,
                }
            }
            body.push_str(&format!("\n{:1$}", "", indent));
            Some((11, format!(" count=\"{count}\""), body))
        }
        Value::Nil
        | Value::Float(_)
        | Value::Time(_)
        | Value::Bytes8(_)
        | Value::Vector(_)
        | Value::Direction(_) => None,
    }
}

/// The block of `dictionaries`, laid out as
/// `corpus/2022/minecraft_torch.skp` has it. `lost` counts the values left
/// out for their type, `dropped` the characters XML cannot carry.
pub(crate) fn block(dictionaries: &[Dictionary], lost: &mut usize, dropped: &mut usize) -> String {
    let mut out = format!(
        "<{PREFIX}:AttributeDictionaries count=\"{}\">",
        dictionaries.len()
    );
    for d in dictionaries {
        let mut body = String::new();
        let mut count = 0;
        for (key, v) in &d.entries {
            *dropped += key.chars().filter(|&c| !xml_char(c)).count();
            match encode(v, 8, lost, dropped) {
                Some((code, more, content)) => {
                    count += 1;
                    body.push_str(&format!(
                        "\n        <{PREFIX}:Attribute key=\"{}\" type=\"{code}\"{more}>{content}</{PREFIX}:Attribute>",
                        esc_attr_uncounted(key)
                    ));
                }
                None => *lost += 1,
            }
        }
        *dropped += d.name.chars().filter(|&c| !xml_char(c)).count();
        out.push_str(&format!(
            "\n      <{PREFIX}:AttributeDictionary name=\"{}\" count=\"{count}\">{body}\n      </{PREFIX}:AttributeDictionary>",
            esc_attr_uncounted(&d.name)
        ));
    }
    out.push_str(&format!("\n    </{PREFIX}:AttributeDictionaries>"));
    out
}

/// A material document with `block` last in its `mat:material`, which
/// declares the block's namespace.
pub(crate) fn insert(mut xml: String, block: &str) -> String {
    const CLOSE: &str = "  </mat:material>";
    // The block's own prefix, which its tags use.
    let prefix = block
        .strip_prefix('<')
        .and_then(block_prefix)
        .unwrap_or(PREFIX);
    let tag = xml
        .find("<mat:material ")
        .and_then(|at| Some(at + tag_end(&xml[at..])?));
    if let (Some(tag), Some(close)) = (tag, xml.rfind(CLOSE)) {
        xml.insert_str(close, &format!("    {block}\n"));
        xml.insert_str(tag, &declaration(prefix));
    }
    xml
}

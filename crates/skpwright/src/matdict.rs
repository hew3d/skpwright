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

#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]

use std::borrow::Cow;
use std::collections::HashSet;

use crate::archive_catalogue::SKIPPED;
use crate::archive_read::charge_attributes;
use crate::archive_read::{tag_end, unescape, xml_attrs};
use crate::archive_xml::{esc_attr_uncounted, g17, xml_char};
use crate::budget::Budget;
use crate::{Dictionary, Value, MAX_NESTING};

/// The prefix a generated block uses. A block read from a document keeps
/// the prefix the document gives it.
const PREFIX: &str = "n0";
const TYPES: &str = "http://sketchup.google.com/schemas/1.0/types";

/// The prefix of a block whose name starts `name` (the text after `<`):
/// `P:AttributeDictionaries`, followed by a delimiter.
fn block_prefix(name: &str) -> Option<&str> {
    let name = name
        .split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')))
        .next()?;
    let prefix = name.strip_suffix(":AttributeDictionaries")?;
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
        let Some(before) = xml.get(..at) else {
            continue;
        };
        let head =
            before.trim_end_matches(|c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'));
        let Some(prefix) = before.get(head.len()..) else {
            continue;
        };
        if !prefix.is_empty() && head.ends_with("xmlns:") {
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
        let Some(prefix) = xml.get(at.saturating_add(1)..).and_then(block_prefix) else {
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
/// A dictionary `k` levels down is `2 + 2k` elements deep, so this holds
/// every level read with arrays nested far past any seen. What is deeper
/// is passed over.
const DEPTH: usize = 80;

/// The dictionary block of one document.
pub(crate) struct Block<'a> {
    /// The block's text, from its open tag to its close tag.
    pub text: &'a str,
    pub dictionaries: Vec<Dictionary>,
    /// The values the model does not take, one description each.
    pub unread: Vec<String>,
    /// The names of the elements inside a dictionary that are not read.
    pub ignored: Vec<String>,
    /// The level of a dictionary below the owner's own that was not read.
    pub cut: Option<usize>,
}

#[derive(Default)]
struct Element<'a> {
    name: &'a str,
    /// The start tag, from its `<`.
    tag: &'a str,
    children: Vec<Element<'a>>,
    text: String,
    cdata: Option<String>,
    /// Elements in it are deeper than [`DEPTH`] and were passed over.
    truncated: bool,
}

impl Element<'_> {
    fn attr(&self, name: &str) -> Option<String> {
        xml_attrs(self.tag, &format!("<{}", self.name))?.remove(name)
    }
}

/// The element that starts `s`, and its length. `None` for a document that
/// ends inside it, or once `budget` is spent.
fn element<'a>(s: &'a str, budget: &Budget) -> Option<(Element<'a>, usize)> {
    let mut open: Vec<Element<'_>> = Vec::new();
    let mut at = 0;
    // The open elements past `DEPTH`, which are not kept.
    let mut deeper = 0usize;
    loop {
        budget.charge(1).ok()?;
        let rest = s.get(at..)?;
        if let Some(c) = rest.strip_prefix("<![CDATA[") {
            let (data, _) = c.split_once("]]>")?;
            let e = open.last_mut()?;
            if deeper == 0 {
                e.cdata.get_or_insert_default().push_str(data);
            }
            at = at
                .saturating_add("<![CDATA[".len())
                .saturating_add(data.len())
                .saturating_add("]]>".len());
        } else if rest.starts_with("<!--") {
            at = at.saturating_add(rest.find("-->")?).saturating_add(3);
        } else if rest.starts_with("</") {
            at = at.saturating_add(rest.find('>')?).saturating_add(1);
            if deeper > 0 {
                deeper = deeper.saturating_sub(1);
                continue;
            }
            let done = open.pop()?;
            match open.last_mut() {
                Some(parent) => parent.children.push(done),
                None => return Some((done, at)),
            }
        } else if rest.starts_with('<') {
            let end = tag_end(rest)?;
            // The element, what is made of it, and a report of it.
            budget.reserve_of::<[Element<'_>; 2]>(1).ok()?;
            budget.reserve(SKIPPED).ok()?;
            let name = rest
                .get(1..end)?
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()?;
            let e = Element {
                name,
                tag: rest.get(..=end)?,
                ..Element::default()
            };
            at = at.saturating_add(end).saturating_add(1);
            let closed = rest.get(..end)?.ends_with('/');
            if deeper > 0 || open.len() >= DEPTH {
                open.last_mut()?.truncated = true;
                deeper = deeper.saturating_add(usize::from(!closed));
            } else if closed {
                match open.last_mut() {
                    Some(parent) => parent.children.push(e),
                    None => return Some((e, at)),
                }
            } else {
                open.push(e);
            }
        } else {
            let (text, _) = rest.split_once('<')?;
            let e = open.last_mut()?;
            if deeper == 0 {
                e.text.push_str(text);
            }
            at = at.saturating_add(text.len());
        }
    }
}

/// The value of an `Attribute` or `value` element; `None`, and noted, where
/// its type or text is not one this reads.
fn value(e: &Element<'_>, found: &mut Found) -> Option<Value> {
    let code = e.attr("type").unwrap_or_default();
    let text = e.text.trim();
    if e.truncated {
        found
            .unread
            .push(format!("value of type {code} nested too deep"));
        return None;
    }
    // Only an array holds elements; any in a scalar value are not read.
    if code != "11" {
        found
            .ignored
            .extend(e.children.iter().map(|c| c.name.to_string()));
    }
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
        "11" => {
            let mut items = Vec::new();
            for c in &e.children {
                if c.name != "value" {
                    found.ignored.push(c.name.to_string());
                } else if let Some(v) = value(c, found) {
                    items.push(v);
                }
            }
            Some(Value::Array(items))
        }
        _ => None,
    };
    if v.is_none() {
        found.unread.push(format!("value of type {code}"));
    }
    v
}

/// `xml` without its dictionary block, and the block. The error is for a
/// block that does not close; the document is then returned whole. That is
/// also what a spent `budget` gives, which the reader asks about at its end.
pub(crate) fn split<'a>(
    xml: &'a str,
    budget: &Budget,
) -> (Cow<'a, str>, Result<Option<Block<'a>>, ()>) {
    // The search for the block.
    if budget.charge(xml.len()).is_err() {
        return (Cow::Borrowed(xml), Err(()));
    }
    let Some((start, prefix)) = open(xml) else {
        return (Cow::Borrowed(xml), Ok(None));
    };
    // The text of the elements, that of the values made of them, the names
    // of what is not read, and the document without the block.
    let copies = budget.copy(xml.len().saturating_mul(4));
    let (Some(head), Some(from)) = (xml.get(..start), xml.get(start..)) else {
        return (Cow::Borrowed(xml), Err(()));
    };
    if copies.is_err() || charge_attributes(from, budget).is_err() {
        return (Cow::Borrowed(xml), Err(()));
    }
    let Some((root, len)) = element(from, budget) else {
        return (Cow::Borrowed(xml), Err(()));
    };
    let (Some(text), Some(tail)) = (from.get(..len), from.get(len..)) else {
        return (Cow::Borrowed(xml), Err(()));
    };
    let names = Names {
        list: format!("{prefix}:AttributeDictionaries"),
        dictionary: format!("{prefix}:AttributeDictionary"),
        attribute: format!("{prefix}:Attribute"),
    };
    let mut found = Found::default();
    let mut dictionaries = Vec::new();
    for d in &root.children {
        if d.name == names.dictionary {
            dictionaries.push(dictionary(d, 0, &names, &mut found));
        } else {
            found.ignored.push(d.name.to_string());
        }
    }
    let rest = [head, tail].concat();
    (
        Cow::Owned(rest),
        Ok(Some(Block {
            text,
            dictionaries,
            unread: found.unread,
            ignored: found.ignored,
            cut: found.cut,
        })),
    )
}

/// The element names of one block, under its prefix.
struct Names {
    list: String,
    dictionary: String,
    attribute: String,
}

/// What reading a block's dictionaries leaves out.
#[derive(Default)]
struct Found {
    unread: Vec<String>,
    ignored: Vec<String>,
    cut: Option<usize>,
}

/// The dictionary of the element `d`, `level` levels below those of the
/// owner: its own `Attribute` elements, and the dictionaries of the
/// `AttributeDictionaries` elements in it. The XML holds no flag.
fn dictionary(d: &Element<'_>, level: usize, names: &Names, found: &mut Found) -> Dictionary {
    let mut out = Dictionary::new(d.attr("name").unwrap_or_default());
    for e in &d.children {
        if e.name == names.attribute {
            if let Some(v) = value(e, found) {
                out.entries.push((e.attr("key").unwrap_or_default(), v));
            }
        } else if e.name == names.list {
            for c in &e.children {
                if c.name != names.dictionary {
                    found.ignored.push(c.name.to_string());
                } else if level >= MAX_NESTING {
                    found.cut = Some(level.saturating_add(1));
                } else {
                    out.children
                        .push(dictionary(c, level.saturating_add(1), names, found));
                }
            }
        } else {
            found.ignored.push(e.name.to_string());
        }
    }
    out
}

/// `s` as CDATA sections: `]]>` cannot stand in one, so it is split
/// between two. Characters XML cannot carry are dropped and counted in
/// `dropped`, as [`esc`] drops them.
fn cdata(s: &str, dropped: &mut usize) -> String {
    let s: String = s
        .chars()
        .filter(|&c| {
            let keep = xml_char(c);
            *dropped = dropped.saturating_add(usize::from(!keep));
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
            let (deeper, text) = (indent.saturating_add(2), cdata(s, dropped));
            plain(10, format!("\n{:deeper$}{text}\n{:indent$}", "", ""))
        }
        Value::Array(items) => {
            let mut body = String::new();
            let mut count = 0usize;
            for i in items {
                let inner = indent.saturating_add(2);
                match encode(i, inner, lost, dropped) {
                    Some((code, more, content)) => {
                        count = count.saturating_add(1);
                        body.push_str(&format!(
                            "\n{:inner$}<value type=\"{code}\"{more}>{content}</value>",
                            ""
                        ));
                    }
                    None => *lost = lost.saturating_add(1),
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
        | Value::Direction(_)
        | Value::Transform(_) => None,
    }
}

/// The block of `dictionaries`, laid out as
/// `corpus/2022/minecraft_torch.skp` has it, and the children of a
/// dictionary as `corpus/2027/attr-nested.skp` has them. `lost` counts the
/// values left out for their type, `dropped` the characters XML cannot
/// carry. `dictionaries` are cut at [`MAX_NESTING`]
/// ([`bounded_dictionaries`](crate::bounded_dictionaries)).
pub(crate) fn block(dictionaries: &[Dictionary], lost: &mut usize, dropped: &mut usize) -> String {
    let mut left_out = LeftOut { lost, dropped };
    list(dictionaries, 4, &mut left_out)
}

/// The counts of [`block`].
struct LeftOut<'a> {
    lost: &'a mut usize,
    dropped: &'a mut usize,
}

/// The `AttributeDictionaries` element of `dictionaries`, `indent` spaces
/// deep, from its `<`.
fn list(dictionaries: &[Dictionary], indent: usize, out: &mut LeftOut) -> String {
    let mut xml = format!(
        "<{PREFIX}:AttributeDictionaries count=\"{}\">",
        dictionaries.len()
    );
    for d in dictionaries {
        let inner = indent.saturating_add(2);
        let element = element_of(d, inner, out);
        xml.push_str(&format!("\n{:inner$}{element}", ""));
    }
    xml.push_str(&format!(
        "\n{:indent$}</{PREFIX}:AttributeDictionaries>",
        ""
    ));
    xml
}

/// The `AttributeDictionary` element of `d`: its children before its own
/// entries, which alone its `count` counts.
fn element_of(d: &Dictionary, indent: usize, out: &mut LeftOut) -> String {
    let inner = indent.saturating_add(2);
    let mut body = String::new();
    if !d.children.is_empty() {
        let children = list(&d.children, inner, out);
        body.push_str(&format!("\n{:inner$}{children}", ""));
    }
    let mut count = 0usize;
    for (key, v) in &d.entries {
        let dropped = key.chars().filter(|&c| !xml_char(c)).count();
        *out.dropped = out.dropped.saturating_add(dropped);
        match encode(v, inner, out.lost, out.dropped) {
            Some((code, more, content)) => {
                count = count.saturating_add(1);
                body.push_str(&format!(
                    "\n{:inner$}<{PREFIX}:Attribute key=\"{}\" type=\"{code}\"{more}>{content}</{PREFIX}:Attribute>",
                    "",
                    esc_attr_uncounted(key)
                ));
            }
            None => *out.lost = out.lost.saturating_add(1),
        }
    }
    let dropped = d.name.chars().filter(|&c| !xml_char(c)).count();
    *out.dropped = out.dropped.saturating_add(dropped);
    format!(
        "<{PREFIX}:AttributeDictionary name=\"{}\" count=\"{count}\">{body}\n{:indent$}</{PREFIX}:AttributeDictionary>",
        esc_attr_uncounted(&d.name),
        ""
    )
}

/// The dictionaries of `dictionaries`, children included, whose flag is not
/// 0: the block holds no flag, so a write leaves each one's flag out.
pub(crate) fn flagged<'a>(dictionaries: impl Iterator<Item = &'a Dictionary>) -> usize {
    let mut open: Vec<&Dictionary> = dictionaries.collect();
    let mut count = 0usize;
    while let Some(d) = open.pop() {
        count = count.saturating_add(usize::from(d.flag != 0));
        open.extend(&d.children);
    }
    count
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
        .and_then(|at| Some(at.saturating_add(tag_end(xml.get(at..)?)?)));
    if let (Some(tag), Some(close)) = (tag, xml.rfind(CLOSE)) {
        xml.insert_str(close, &format!("    {block}\n"));
        xml.insert_str(tag, &declaration(prefix));
    }
    xml
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_of_many_elements_stops_at_a_limit() {
        let xml = format!(
            "<n0:AttributeDictionaries>{}</n0:AttributeDictionaries>",
            "<n0:x/>".repeat(10_000)
        );
        let free = Budget::unlimited();
        let (_, block) = split(&xml, &free);
        assert_eq!(block.unwrap().unwrap().ignored.len(), 10_000);
        // What is charged before the elements are, and half of those.
        let work = free.used().0 - 5000;
        let small = crate::ReadOptions::new().work(work).budget();
        assert!(split(&xml, &small).1.is_err());
        assert!(small.check().is_err());
    }

    /// The types namespace repeated with nothing before it: every match
    /// has a long head and an empty prefix. Each match must cost its own
    /// length, not the length of everything before it.
    #[test]
    fn declared_prefixes_of_many_matches_is_linear() {
        let unit = format!("=\"{TYPES}\"");
        let xml = unit.repeat(4 * 1024 * 1024 / unit.len());
        let start = std::time::Instant::now();
        let declared = declared_prefixes(&xml);
        let took = start.elapsed();
        println!("took {took:?} over {} bytes", xml.len());
        assert!(declared.is_empty());
        assert!(took < std::time::Duration::from_secs(1), "took {took:?}");
    }
}

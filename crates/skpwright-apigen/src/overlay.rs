//! `api/overlay.toml`: what a signature cannot say.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::shape::Class;
use crate::Finding;

/// A text per package.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerLanguage {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub c: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub js: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub python: Option<String>,
}

impl PerLanguage {
    pub fn is_empty(&self) -> bool {
        self.all().iter().all(|t| t.is_none())
    }

    pub fn all(&self) -> [Option<&str>; 3] {
        [
            self.c.as_deref(),
            self.js.as_deref(),
            self.python.as_deref(),
        ]
    }

    /// These texts, and `other`'s where there is none.
    pub fn or(self, other: PerLanguage) -> PerLanguage {
        PerLanguage {
            c: self.c.or(other.c),
            js: self.js.or(other.js),
            python: self.python.or(other.python),
        }
    }
}

/// The entry of one item. The head of `api/overlay.toml` says what each key
/// means.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub exclude: Option<String>,
    #[serde(default)]
    pub exclude_in: PerLanguage,
    pub legacy: Option<String>,
    #[serde(default)]
    pub names: PerLanguage,
    #[serde(default)]
    pub arg_names: BTreeMap<String, PerLanguage>,
    /// The names of the members of a tuple argument, which becomes as many
    /// arguments.
    #[serde(default)]
    pub spread: BTreeMap<String, Vec<String>>,
    pub class: Option<Class>,
    pub constructor: Option<String>,
    #[serde(default)]
    pub hidden: Vec<String>,
    #[serde(default)]
    pub numbers: BTreeMap<String, u32>,
    pub shape: Option<String>,
    pub getter: Option<String>,
    pub json: Option<String>,
    pub json_compare: Option<Compare>,
    pub json_none: Option<String>,
    pub coupled: Option<String>,
    pub d9: Option<D9>,
}

/// How a getter's value is compared with what the JSON holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Compare {
    Equal,
    Ref,
    Present,
    First,
    Fields,
    Ids,
    Vertices,
}

/// What the generated tests do with a coupled setter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum D9 {
    Skip,
}

/// The names the hand-written part of a package holds. A member of a class
/// is `Class.member`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Legacy {
    #[serde(default)]
    pub c: Vec<String>,
    #[serde(default)]
    pub js: Vec<String>,
    #[serde(default)]
    pub python: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Overlay {
    pub legacy: Legacy,
    pub items: BTreeMap<String, Entry>,
    /// Entries that do not read.
    pub findings: Vec<Finding>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    legacy: Legacy,
    #[serde(default)]
    items: BTreeMap<String, toml::Value>,
}

/// Reads the overlay. An entry that does not read is a finding, so that it is
/// reported under its item's name.
pub fn parse(text: &str) -> Result<Overlay, String> {
    let file: File = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut overlay = Overlay {
        legacy: file.legacy,
        ..Overlay::default()
    };
    for (item, value) in file.items {
        let entry = value.try_into::<Entry>().unwrap_or_else(|e| {
            let text = format!("the overlay entry does not read: {}", e.message());
            overlay.findings.push(Finding::new(&item, text));
            Entry::default()
        });
        overlay.reasons(&item, &entry);
        overlay.items.insert(item, entry);
    }
    Ok(overlay)
}

impl Overlay {
    /// A key whose value is a reason needs one.
    fn reasons(&mut self, item: &str, entry: &Entry) {
        let [c, js, python] = entry.exclude_in.all();
        let texts = [
            ("exclude", entry.exclude.as_deref()),
            ("exclude_in.c", c),
            ("exclude_in.js", js),
            ("exclude_in.python", python),
            ("legacy", entry.legacy.as_deref()),
            ("json_none", entry.json_none.as_deref()),
            ("coupled", entry.coupled.as_deref()),
        ];
        for (key, text) in texts {
            if text.is_some_and(|t| t.trim().is_empty()) {
                let text = format!("`{key}` in the overlay gives no reason");
                self.findings.push(Finding::new(item, text));
            }
        }
    }
}

//! The files in scope, their dumps and the keys a dump holds.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

const SCOPE_DIRS: &[&str] = &[
    "2017",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "2013",
    "2014",
    "2015",
    "2016",
    "pairs/make2017",
    "pairs/make2017-older",
    "pairs/anchors",
];
const SCOPE_FILES: &[&str] = &["third-party/theater-2017"];

pub fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

/// Whether `<dir>/<name>` is a file with no dump of its own: one compared
/// with the dump of the file it was made from.
pub fn converted(name: &str) -> bool {
    let dir = name.rsplit_once('/').map_or("", |n| n.0);
    !SCOPE_DIRS.contains(&dir) && !SCOPE_FILES.contains(&name)
}

/// A file a dump is made for.
pub struct Entry {
    /// `<dir>/<name>`, without an extension.
    pub name: String,
    pub skp: PathBuf,
    /// The committed dump, or the hash of a pinned one.
    dump: Dump,
}

enum Dump {
    Committed(PathBuf),
    Pinned(String),
}

pub struct Scope {
    pub entries: Vec<Entry>,
    pub problems: Vec<String>,
}

/// The lines of `corpus/truth/<name>`, none when there is no such file.
fn truth_list(name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(corpus().join("truth").join(name)).unwrap_or_default();
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect()
}

/// Every raw `.json` under `dir`.
fn raw_dumps(dir: &Path, into: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            raw_dumps(&path, into);
        } else if path.extension().is_some_and(|x| x == "json") {
            into.push(format!(
                "{}: a dump is committed gzipped only",
                path.display()
            ));
        }
    }
}

/// The `<dir>/<name>` of every committed dump.
fn committed_dumps(truth: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut dirs = vec![truth.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if let Some(name) = path.to_string_lossy().strip_suffix(".json.gz") {
                let name = Path::new(name).strip_prefix(truth).unwrap();
                out.push(name.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

fn file_names() -> Vec<String> {
    let mut out = Vec::new();
    for dir in SCOPE_DIRS {
        let path = corpus().join(dir);
        let listed = std::fs::read_dir(&path).unwrap_or_else(|e| panic!("{dir}: {e}"));
        let mut names: Vec<String> = listed
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| !n.ends_with("~.skp"))
            .filter_map(|n| n.strip_suffix(".skp").map(|s| format!("{dir}/{s}")))
            .collect();
        names.sort();
        out.extend(names);
    }
    out.extend(SCOPE_FILES.iter().map(|f| f.to_string()));
    out
}

/// The files of the scope that are to be compared, restricted by
/// `SKPWRIGHT_TRUTH_ONLY`.
pub fn scope() -> Scope {
    let only = std::env::var("SKPWRIGHT_TRUTH_ONLY").ok().map(|v| {
        v.split(',')
            .map(|n| n.trim().trim_end_matches(".skp").to_string())
            .collect()
    });
    scope_of(only)
}

/// The files of the scope, or those of them that `only` names.
pub fn scope_of(only: Option<BTreeSet<String>>) -> Scope {
    let truth = corpus().join("truth");
    let excluded: BTreeSet<String> = truth_list("excluded.txt")
        .iter()
        .filter_map(|l| l.split_whitespace().next())
        .map(|p| p.strip_suffix(".skp").unwrap_or(p).to_string())
        .collect();
    let pinned: Vec<(String, String)> = truth_list("pinned.sha256")
        .iter()
        .filter_map(|l| l.split_once("  "))
        .map(|(hash, path)| (path.to_string(), hash.to_string()))
        .collect();
    let mut problems = Vec::new();
    raw_dumps(&truth, &mut problems);
    let names = file_names();
    for name in committed_dumps(&truth) {
        if !names.contains(&name) {
            problems.push(format!("{name}: a dump of a file that is not in scope"));
        } else if excluded.contains(&name) {
            problems.push(format!("{name}: excluded, and has a dump"));
        }
    }
    for name in only.iter().flatten() {
        if !names.contains(name) {
            problems.push(format!("SKPWRIGHT_TRUTH_ONLY: {name} is not in scope"));
        }
    }
    let mut entries = Vec::new();
    for name in names {
        if only.as_ref().is_some_and(|o| !o.contains(&name)) || excluded.contains(&name) {
            continue;
        }
        let file = format!("{name}.json.gz");
        let path = truth.join(&file);
        let dump = if path.exists() {
            Dump::Committed(path)
        } else if let Some((_, hash)) = pinned.iter().find(|p| p.0 == file) {
            Dump::Pinned(hash.clone())
        } else {
            problems.push(format!("{name}: no dump and no line in excluded.txt"));
            continue;
        };
        entries.push(Entry {
            skp: corpus().join(format!("{name}.skp")),
            name,
            dump,
        });
    }
    Scope { entries, problems }
}

/// The dump of a file; `None` for a pinned one with no
/// `SKPWRIGHT_TRUTH_DIR` to read it from.
pub fn dump(entry: &Entry) -> Result<Option<Value>, String> {
    let bytes = match &entry.dump {
        Dump::Committed(path) => std::fs::read(path).map_err(|e| e.to_string())?,
        Dump::Pinned(hash) => {
            let Some(dir) = std::env::var_os("SKPWRIGHT_TRUTH_DIR") else {
                return Ok(None);
            };
            let path = PathBuf::from(dir).join(format!("{}.json.gz", entry.name));
            let data = std::fs::read(path).map_err(|e| e.to_string())?;
            if crate::pinned::sha256(&data) != *hash {
                return Err("the pinned dump's hash differs".into());
            }
            data
        }
    };
    parse(&gunzip(&bytes)?).map(Some)
}

pub fn parse(text: &[u8]) -> Result<Value, String> {
    serde_json::from_slice(text).map_err(|e| e.to_string())
}

/// A number of a dump, the three non-finite ones written as strings.
pub fn num(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => match s.as_str() {
            "NaN" => Some(f64::NAN),
            "Infinity" => Some(f64::INFINITY),
            "-Infinity" => Some(f64::NEG_INFINITY),
            _ => None,
        },
        _ => None,
    }
}

/// The content of a gzip file of one member.
pub fn gunzip(data: &[u8]) -> Result<Vec<u8>, String> {
    let short = || "a cut gzip file".to_string();
    if data.len() < 18 || data[..3] != [0x1f, 0x8b, 8] {
        return Err("not a gzip file".into());
    }
    let flags = data[3];
    let mut at = 10;
    if flags & 4 != 0 {
        let len = data.get(at..at + 2).ok_or_else(short)?;
        at += 2 + usize::from(u16::from_le_bytes([len[0], len[1]]));
    }
    // The name and the comment, each ended by a zero.
    for flag in [8, 16] {
        if flags & flag != 0 {
            let rest = data.get(at..).ok_or_else(short)?;
            at += 1 + rest.iter().position(|&b| b == 0).ok_or_else(short)?;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    let body = data.get(at..data.len() - 8).ok_or_else(short)?;
    let out = miniz_oxide::inflate::decompress_to_vec(body).map_err(|e| e.to_string())?;
    let length = u32::from_le_bytes(data[data.len() - 4..].try_into().unwrap());
    if out.len() as u32 != length {
        return Err("the gzip length differs".into());
    }
    Ok(out)
}

/// The keys that refer to another object: compared as references, so the
/// reference's own keys are not listed.
const REFERENCES: &[(&str, &str)] = &[
    ("anchor", "attached"),
    ("text_anchor", "attached"),
    ("group", "glued_to"),
    ("instance", "glued_to"),
    ("face", "glued_instances"),
    ("radial_dimension", "arc_edges"),
    ("scene", "hidden_entities"),
    ("model", "active_section_plane"),
    // The values of a dictionary's entries, keyed by their own names.
    ("dictionary", "entries"),
];

/// Every `<kind>.<key>` of the objects of a dump. The key that only holds a
/// nested object is left out: the object's own keys stand for it. A nested
/// object's kind says whose it is, where two owners hold one.
pub fn dump_keys(dump: &Value) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let into = &mut out;
    object(&dump["model"], "model", into);
    for (list, kind) in [
        ("layers", "layer"),
        ("materials", "material"),
        ("styles", "style"),
        ("scenes", "scene"),
        ("definitions", "definition"),
    ] {
        for item in items(&dump[list]) {
            object(item, kind, into);
        }
    }
    for item in items(&dump["entities"]) {
        entity(item, into);
    }
    out
}

fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn entity(value: &Value, into: &mut BTreeSet<String>) {
    if let Some(kind) = value["kind"].as_str() {
        object(value, kind, into);
    }
}

/// The name of an object that both the model and a scene hold.
fn owned(owner: &str, key: &str) -> String {
    if owner == "scene" {
        format!("scene_{key}")
    } else {
        key.into()
    }
}

fn dictionaries(value: &Value, into: &mut BTreeSet<String>) {
    for dictionary in items(value) {
        object(dictionary, "dictionary", into);
    }
}

fn object(value: &Value, kind: &str, into: &mut BTreeSet<String>) {
    let Some(map) = value.as_object() else {
        return;
    };
    let is_entity = map.contains_key("layer") && map.contains_key("hidden");
    for (key, child) in map {
        // An entity's `kind` says which object it is; a definition's and a
        // curve's is a value.
        if key == "kind" && is_entity && kind != "definition" {
            continue;
        }
        let nested = match (kind, key.as_str()) {
            ("model" | "scene", "camera" | "axes") => {
                object(child, &owned(kind, key), into);
                false
            }
            ("model", "behavior") => {
                object(child, "model_behavior", into);
                false
            }
            ("model", "animation" | "text_defaults" | "dimension_defaults")
            | ("scene", "saved")
            | ("definition", "behavior")
            | ("material", "texture") => {
                object(child, key, into);
                false
            }
            ("text", "anchor") => {
                object(child, "text_anchor", into);
                false
            }
            ("model" | "scene", "owner_attributes") => {
                object(child, &owned(kind, key), into);
                false
            }
            ("model", "units" | "rendering" | "shadows" | "geo_location" | "named_options")
            | ("scene", "rendering" | "shadows") => {
                let owner = owned(kind, key);
                for name in child.as_object().into_iter().flat_map(|m| m.keys()) {
                    into.insert(format!("{owner}.{name}"));
                }
                false
            }
            ("dimension", "start" | "end") => {
                object(child, "anchor", into);
                false
            }
            ("edge", "curve") => {
                object(child, "curve", into);
                true
            }
            ("radial_dimension", "arc") => {
                object(child, "radial_arc", into);
                true
            }
            ("face", "outer") => {
                object(child, "loop", into);
                true
            }
            ("face", "holes") => {
                for hole in items(child) {
                    object(hole, "loop", into);
                }
                true
            }
            ("definition", "entities") => {
                for item in items(child) {
                    entity(item, into);
                }
                true
            }
            (_, "font" | "screen_font") => {
                object(child, &format!("{kind}_{key}"), into);
                false
            }
            (_, "attributes" | "model_attributes" | "children") => {
                dictionaries(child, into);
                true
            }
            (_, "vertex_attributes") => {
                for list in items(child) {
                    dictionaries(list, into);
                }
                true
            }
            // Each of these dictionaries' lists is keyed by the object.
            ("owner_attributes" | "scene_owner_attributes", _) => {
                dictionaries(child, into);
                true
            }
            _ if REFERENCES.contains(&(kind, key.as_str())) => true,
            // A nested object with no arm above: list its keys too.
            _ => {
                let nested = format!("{kind}_{key}");
                object(child, &nested, into);
                for item in items(child) {
                    object(item, &nested, into);
                }
                true
            }
        };
        if nested {
            into.insert(format!("{kind}.{key}"));
        }
    }
}

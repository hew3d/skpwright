//! Attribute dictionaries, on every owner the dumps hold.
//!
//! The dictionaries of an owner pair by name, by position among the
//! same-named, and so do the children at each level. Entries compare as a map
//! with every value's type. The owners are paired again here, by the keys the
//! other modules refer to them by; among those that share a key the one whose
//! dictionaries differ least is taken. An owner with no partner is reported by
//! its own module, and here only when it holds a dictionary.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;
use skpwright::{Dictionary, Entities, EntityId, OwnerId, Transform, Value as Attribute, VertexId};

use crate::check::{
    edge_key, face_key, items, key, matrix, pair, placement_key, point, points, text, Check, Diff,
    List, Module,
};
use crate::load::num;

pub const MODULE: Module = Module {
    keys,
    index: |_| {},
    ref_key: |_, _, _| None,
    compare: run,
};

/// The levels of children below an owner's dictionaries that are read.
const LEVELS: usize = 16;

const CREATED_ON_OPEN: &str = "GSU_ContributorsInfo";

/// The kinds of an entity list that have a getter for their dictionaries.
const LISTED: &[&str] = &[
    "edge",
    "face",
    "curve",
    "group",
    "instance",
    "image",
    "text",
    "dimension",
    "radial_dimension",
    "section_plane",
    "guide",
    "guide_point",
    "polyline",
];

const MODEL_OWNERS: &[(&str, OwnerId)] = &[
    ("rendering_options", OwnerId::RenderingOptions),
    ("shadow_info", OwnerId::ShadowInfo),
    ("axes", OwnerId::Axes),
    ("materials", OwnerId::Materials),
    ("layers", OwnerId::Layers),
    ("definitions", OwnerId::Definitions),
    ("scenes", OwnerId::Scenes),
    ("styles", OwnerId::Styles),
];

const SCENE_OWNERS: &[&str] = &["rendering_options", "shadow_info", "axes"];

fn keys() -> Vec<String> {
    let mut out: Vec<String> = [
        "dictionary.name",
        "dictionary.entries",
        "dictionary.children",
        "model.attributes",
        "model.model_attributes",
        "layer.attributes",
        "material.attributes",
        "definition.attributes",
        "style.attributes",
        "scene.attributes",
        "edge.vertex_attributes",
    ]
    .map(String::from)
    .to_vec();
    out.extend(LISTED.iter().map(|k| format!("{k}.attributes")));
    out.extend(
        MODEL_OWNERS
            .iter()
            .map(|o| format!("owner_attributes.{}", o.0)),
    );
    out.extend(
        SCENE_OWNERS
            .iter()
            .map(|o| format!("scene_owner_attributes.{o}")),
    );
    out
}

fn diff(property: &str, at: &str, dump: impl ToString, got: impl ToString) -> (String, Diff) {
    (
        at.to_string(),
        Diff {
            property: property.into(),
            dump: dump.to_string(),
            got: got.to_string(),
        },
    )
}

/// Whether a value is the dump's, type and all.
fn same(dump: &Value, got: &Attribute) -> bool {
    let value = &dump["value"];
    let bits = |v: &Value, x: f64| num(v).is_some_and(|d| d.to_bits() == x.to_bits());
    let all = |xs: &[f64]| {
        items(value).len() == xs.len() && items(value).iter().zip(xs).all(|(v, &x)| bits(v, x))
    };
    match (text(&dump["type"]), got) {
        ("nil", Attribute::Nil) => value.is_null(),
        ("bool", Attribute::Bool(x)) => value.as_bool() == Some(*x),
        ("int", Attribute::Int(x)) => value.as_i64() == Some((*x).into()),
        ("float" | "length", Attribute::Double(x)) => bits(value, *x),
        ("float" | "length", Attribute::Float(x)) => bits(value, f64::from(*x)),
        ("text", Attribute::Text(x)) => value.as_str() == Some(x),
        ("time", Attribute::Time(x)) => value.as_i64() == Some((*x).into()),
        ("point", Attribute::Vector(x)) => all(x),
        ("vector", Attribute::Vector(x) | Attribute::Direction(x)) => all(x),
        ("transform", Attribute::Transform(x)) => all(&matrix(Transform(*x))),
        ("array", Attribute::Array(x)) => {
            items(value).len() == x.len() && items(value).iter().zip(x).all(|(d, g)| same(d, g))
        }
        _ => false,
    }
}

/// Compare one level of dictionaries; `level` counts those above it.
fn dictionaries(
    c: &Check,
    at: &str,
    level: usize,
    dump: &[Value],
    got: &[&Dictionary],
    out: &mut Vec<(String, Diff)>,
) {
    let mut places: HashMap<&str, Vec<&Dictionary>> = HashMap::new();
    for &d in got.iter().rev() {
        places.entry(d.name.as_str()).or_default().push(d);
    }
    for d in dump {
        let name = text(&d["name"]);
        let at = format!("{at}/{name:?}");
        if level > LEVELS {
            out.push(diff(
                "dictionary.children",
                &at,
                "nested past 16 levels",
                "not read",
            ));
            continue;
        }
        let Some(found) = places.get_mut(name).and_then(Vec::pop) else {
            // SketchUp adds this dictionary to the model when it opens a
            // release 3 file.
            if c.major == 3 && level == 0 && name == CREATED_ON_OPEN && at.starts_with("model.") {
                continue;
            }
            out.push(diff("dictionary.name", &at, "present", "absent"));
            continue;
        };
        c.note("dictionary.name", &d["name"]);
        if let Some(entries) = d.get("entries").and_then(Value::as_object) {
            if !entries.is_empty() {
                c.note("dictionary.entries", &d["entries"]);
            }
            let mut held: BTreeMap<&str, Vec<&Attribute>> = BTreeMap::new();
            for (k, v) in &found.entries {
                held.entry(k).or_default().push(v);
            }
            for (k, v) in entries {
                let at = format!("{at}[{k:?}]");
                match held.remove(k.as_str()).as_deref() {
                    Some([g]) if same(v, g) => {}
                    Some([g]) => {
                        out.push(diff("dictionary.entries", &at, v, format!("{g:?}")));
                    }
                    Some(many) => {
                        out.push(diff("dictionary.entries", &at, v, format!("{many:?}")));
                    }
                    None => out.push(diff("dictionary.entries", &at, v, "absent")),
                }
            }
            for (k, v) in held {
                let at = format!("{at}[{k:?}]");
                out.push(diff("dictionary.entries", &at, "absent", format!("{v:?}")));
            }
        }
        if let Some(children) = d.get("children") {
            c.note("dictionary.children", children);
            let below: Vec<&Dictionary> = found.children.iter().collect();
            dictionaries(c, &at, level + 1, items(children), &below, out);
        }
    }
    // Those left, in the order held.
    for &d in got {
        let left = places.get(d.name.as_str());
        if left.is_some_and(|l| l.iter().any(|&x| std::ptr::eq(x, d))) {
            let at = format!("{at}/{:?}", d.name);
            out.push(diff("dictionary.name", &at, "absent", "present"));
        }
    }
}

/// The differences between a dump's list and an owner's dictionaries, under
/// `property`, the dump's key for the list. A list the dump does not hold, as
/// one the console does not offer, is passed over.
fn owned(
    c: &Check,
    property: &str,
    at: &str,
    dump: Option<&Value>,
    owner: OwnerId,
) -> Vec<(String, Diff)> {
    let mut out = Vec::new();
    if let Some(dump) = dump {
        c.note(property, dump);
        let got = c.model.attributes(owner);
        let at = format!("{property} {at}");
        dictionaries(c, &at, 0, items(dump), &got, &mut out);
    }
    out
}

/// Report dictionaries on something that no getter gives them for.
fn unreadable(c: &mut Check, within: Option<&str>, property: &str, at: &str, dump: &Value) {
    if !items(dump).is_empty() {
        let (at, d) = diff(property, at, dump, "no getter");
        c.report(within, &at, vec![d]);
    }
}

fn say(c: &mut Check, within: Option<&str>, found: Vec<(String, Diff)>) {
    for (at, d) in found {
        c.report(within, &at, vec![d]);
    }
}

/// The key of an entity of a dump's list, as `skp_keys` gives its partner's.
fn dump_key(c: &Check, kind: &str, e: &Value) -> String {
    match kind {
        "edge" => edge_key(point(&e["start"]), point(&e["end"])),
        "face" => {
            let holes: Vec<_> = items(&e["holes"])
                .iter()
                .map(|h| points(&h["points"]))
                .collect();
            face_key(&points(&e["outer"]["points"]), &holes)
        }
        "curve" => c
            .dump_curves
            .get(&e.to_string())
            .cloned()
            .unwrap_or_default(),
        "group" | "instance" => placement_key(
            text(&e["definition"]),
            &items(&e["transform"])
                .iter()
                .map(|v| num(v).unwrap_or(f64::NAN))
                .collect::<Vec<_>>(),
        ),
        "image" => format!("{:?}", key(point(&e["origin"]))),
        "text" => text(&e["content"]).into(),
        "guide" => edge_key(point(&e["point"]), point(&e["direction"])),
        "guide_point" => format!("{:?}", key(point(&e["point"]))),
        _ => String::new(),
    }
}

fn skp_keys(c: &Check, kind: &str, within: Entities) -> Vec<(String, EntityId)> {
    let m = c.model;
    let at = |v: VertexId| m.point(v).unwrap();
    let unkeyed = |id: EntityId| (String::new(), id);
    match kind {
        "edge" => m
            .edges(within)
            .map(|id| {
                let [a, b] = m.edge(id).unwrap().ends();
                (edge_key(at(a), at(b)), id.into())
            })
            .collect(),
        "face" => m
            .faces(within)
            .map(|id| {
                let f = m.face(id).unwrap();
                let holes: Vec<Vec<_>> = f.holes().map(|h| h.points().collect()).collect();
                let outer: Vec<_> = f.outer().points().collect();
                (face_key(&outer, &holes), id.into())
            })
            .collect(),
        "curve" => m
            .curves(within)
            .map(|id| {
                let key = c.curve_keys.get(&id).cloned().unwrap_or_default();
                (key, id.into())
            })
            .collect(),
        "group" | "instance" => m
            .instances(within)
            .filter(|&id| m.instance(id).unwrap().is_group() == (kind == "group"))
            .map(|id| {
                let i = m.instance(id).unwrap();
                let definition = i.definition().map(|d| c.definitions.of(d));
                let key = placement_key(&definition.unwrap_or_default(), &matrix(i.transform()));
                (key, id.into())
            })
            .collect(),
        "image" => m
            .images(within)
            .map(|id| {
                let t = m.image(id).unwrap().transform();
                (format!("{:?}", key([t.0[9], t.0[10], t.0[11]])), id.into())
            })
            .collect(),
        "text" => m
            .texts(within)
            .map(|id| (m.text(id).unwrap().content().to_string(), id.into()))
            .collect(),
        "guide" => m
            .guides(within)
            .map(|id| {
                let g = m.guide(id).unwrap();
                (edge_key(g.point(), g.direction()), id.into())
            })
            .collect(),
        "guide_point" => m
            .guide_points(within)
            .map(|id| {
                let p = m.guide_point(id).unwrap().point();
                (format!("{:?}", key(p)), id.into())
            })
            .collect(),
        "section_plane" => m
            .section_planes(within)
            .map(|id| unkeyed(id.into()))
            .collect(),
        "dimension" => m.dimensions(within).map(|id| unkeyed(id.into())).collect(),
        "radial_dimension" => m
            .radial_dimensions(within)
            .map(|id| unkeyed(id.into()))
            .collect(),
        "polyline" => m.polylines(within).map(|id| unkeyed(id.into())).collect(),
        _ => Vec::new(),
    }
}

/// The vertex dictionaries of a paired edge, start and end as the dump has
/// them.
fn vertices(c: &Check, at: &str, dump: &Value, id: EntityId) -> Vec<(String, Diff)> {
    let mut out = Vec::new();
    let (Some(lists), EntityId::Edge(id)) = (dump.get("vertex_attributes"), id) else {
        return out;
    };
    if items(lists).iter().any(|l| !items(l).is_empty()) {
        c.note("edge.vertex_attributes", lists);
    }
    let mut ends = c.model.edge(id).unwrap().ends();
    if key(c.model.point(ends[0]).unwrap()) != key(point(&dump["start"])) {
        ends.reverse();
    }
    for (i, end) in ends.into_iter().enumerate() {
        let got = c.model.attributes(end.into());
        let at = format!("edge.vertex_attributes {at} end {i}");
        dictionaries(c, &at, 0, items(&lists[i]), &got, &mut out);
    }
    out
}

/// The dictionaries of one kind of one entity list.
fn listed(c: &mut Check, list: &List, kind: &str) {
    let property = format!("{kind}.attributes");
    let values: Vec<&Value> = if kind == "curve" {
        // A curve is written out on each of its edges.
        list.of("edge")
            .filter(|e| e["curve"].is_object())
            .map(|e| (e["curve"].to_string(), &e["curve"]))
            .collect::<BTreeMap<_, _>>()
            .into_values()
            .collect()
    } else {
        list.of(kind).collect()
    };
    let dump: Vec<_> = values
        .into_iter()
        .map(|e| (dump_key(c, kind, e), e))
        .collect();
    let skp = skp_keys(c, kind, list.entities);
    let check = |e: &Value, id: EntityId| {
        let at = dump_key(c, kind, e);
        let mut out = owned(c, &property, &at, e.get("attributes"), id.into());
        if kind == "edge" {
            out.extend(vertices(c, &at, e, id));
        }
        out
    };
    let paired = pair(dump, skp, |e, id| {
        check(e, id).into_iter().map(|(_, d)| d).collect()
    });
    let mut found = Vec::new();
    for (_, e, id, _) in paired.matched {
        found.extend(check(e, id));
    }
    for (at, e) in paired.dump_only {
        let held = !items(&e["attributes"]).is_empty()
            || items(&e["vertex_attributes"])
                .iter()
                .any(|l| !items(l).is_empty());
        if held {
            let at = format!("{property} {at}");
            found.push(diff(&property, &at, &e["attributes"], "owner unpaired"));
        }
    }
    for (at, id) in paired.skp_only {
        let held = c.model.attributes(id.into());
        if !held.is_empty() {
            let at = format!("{property} {at}");
            found.push(diff(&property, &at, "owner unpaired", format!("{held:?}")));
        }
    }
    say(c, list.within, found);
}

/// Styles and scenes pair by name, by position among the same-named.
fn named<I: Copy>(
    c: &mut Check,
    kind: &str,
    skp: Vec<(String, I)>,
    check: impl Fn(&Check, &str, &Value, I) -> Vec<(String, Diff)>,
) {
    let dump: &Value = c.dump;
    let dump: Vec<_> = items(&dump[format!("{kind}s")])
        .iter()
        .map(|d| (text(&d["name"]).to_string(), d))
        .collect();
    let paired = pair(dump, skp, |_, _| Vec::new());
    for (name, d, id, _) in paired.matched {
        let found = check(c, &name, d, id);
        say(c, None, found);
    }
}

/// The model's `attributes` and `model_attributes`. `Model::attributes` gives
/// one set for both: each dictionary of the second is looked for by name, and
/// is not an extra one of the first.
fn model_lists(c: &mut Check) {
    let dump: &Value = c.dump;
    let m = &dump["model"];
    let all = c.model.attributes(OwnerId::Model);
    let names =
        |list: &str, d: &Dictionary| items(&m[list]).iter().any(|x| x["name"] == d.name.as_str());
    let mut found = Vec::new();
    if let Some(value) = m.get("attributes") {
        c.note("model.attributes", value);
        let got: Vec<&Dictionary> = all
            .iter()
            .copied()
            .filter(|d| names("attributes", d) || !names("model_attributes", d))
            .collect();
        dictionaries(c, "model.attributes", 0, items(value), &got, &mut found);
    }
    if let Some(value) = m.get("model_attributes") {
        c.note("model.model_attributes", value);
        let got: Vec<&Dictionary> = all
            .iter()
            .copied()
            .filter(|d| names("model_attributes", d))
            .collect();
        dictionaries(
            c,
            "model.model_attributes",
            0,
            items(value),
            &got,
            &mut found,
        );
    }
    say(c, None, found);
}

fn run(c: &mut Check) {
    let dump: &Value = c.dump;
    let model = c.model;

    model_lists(c);
    let m = &dump["model"];
    for &(key, owner) in MODEL_OWNERS {
        let property = format!("owner_attributes.{key}");
        let found = owned(c, &property, "", m["owner_attributes"].get(key), owner);
        say(c, None, found);
    }
    let behavior = &m["behavior"]["attributes"];
    unreadable(c, None, "model_behavior.attributes", "model", behavior);

    for (at, id) in c.materials.pairs.clone() {
        let value = &dump["materials"][at];
        let name = c.materials.of(id);
        let held = value.get("attributes");
        let found = owned(c, "material.attributes", &name, held, id.into());
        say(c, None, found);
        let texture = &value["texture"]["attributes"];
        unreadable(c, None, "texture.attributes", &name, texture);
    }
    for (at, id) in c.layers.pairs.clone() {
        let name = c.layers.of(id);
        let held = dump["layers"][at].get("attributes");
        let found = owned(c, "layer.attributes", &name, held, id.into());
        say(c, None, found);
    }
    for (at, id) in c.definitions.pairs.clone() {
        let value = &dump["definitions"][at];
        let name = c.definitions.of(id);
        let held = value.get("attributes");
        let found = owned(c, "definition.attributes", &name, held, id.into());
        say(c, None, found);
        let behavior = &value["behavior"]["attributes"];
        unreadable(c, None, "behavior.attributes", &name, behavior);
    }

    let styles = model
        .styles()
        .map(|id| (model.style(id).unwrap().name().to_string(), id))
        .collect();
    named(c, "style", styles, |c, name, d, id| {
        let held = d.get("attributes");
        owned(c, "style.attributes", name, held, OwnerId::Style(id))
    });
    let scenes = model
        .scenes()
        .map(|id| (model.scene(id).unwrap().name().to_string(), id))
        .collect();
    named(c, "scene", scenes, |c, name, d, id| {
        let held = d.get("attributes");
        let mut out = owned(c, "scene.attributes", name, held, OwnerId::Scene(id));
        let owners = [
            OwnerId::SceneRendering(id),
            OwnerId::SceneShadowInfo(id),
            OwnerId::SceneAxes(id),
        ];
        for (key, owner) in SCENE_OWNERS.iter().zip(owners) {
            let property = format!("scene_owner_attributes.{key}");
            let held = d["owner_attributes"].get(*key);
            out.extend(owned(c, &property, name, held, owner));
        }
        out
    });

    for list in c.lists() {
        for kind in LISTED {
            listed(c, &list, kind);
        }
        for entity in list.dump {
            let loops = entity
                .get("outer")
                .into_iter()
                .chain(items(&entity["holes"]));
            for one in loops {
                let value = &one["attributes"];
                unreadable(c, list.within, "loop.attributes", "loop", value);
            }
            let arc = &entity["arc"]["attributes"];
            unreadable(c, list.within, "radial_arc.attributes", "arc", arc);
        }
    }
}

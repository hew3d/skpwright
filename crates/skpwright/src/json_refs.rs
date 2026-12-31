//! References in JSON: the label of what is named, or `{"raw": <number>}`
//! for a stored number that a label would not give back.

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

use std::marker::PhantomData;

use serde_json::{json, Value};

use crate::json_read::{Path, Reader};
use crate::json_shape::{exact, fields, members, object, tag, Codec, Defs, List, Plain, Scalar};
use crate::json_write::Writer;
use crate::settings::Anchor as RawAnchor;
use crate::{Anchor, EntityId, Error, InstanceId};

/// A kind of element that has a label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Id {
    Material,
    Layer,
    LayerFolder,
    Definition,
    Scene,
    Style,
    Font,
    Watermark,
    Classification,
    HatchPattern,
    Environment,
    Snap,
    Procedure,
    Guide,
    Text,
    Dimension,
    RadialDimension,
    Vertex,
    Edge,
    Face,
    Curve,
    Polyline,
    GuidePoint,
    SectionPlane,
    Instance,
    Image,
}

const ALL: [Id; 26] = [
    Id::Material,
    Id::Layer,
    Id::LayerFolder,
    Id::Definition,
    Id::Scene,
    Id::Style,
    Id::Font,
    Id::Watermark,
    Id::Classification,
    Id::HatchPattern,
    Id::Environment,
    Id::Snap,
    Id::Procedure,
    Id::Guide,
    Id::Text,
    Id::Dimension,
    Id::RadialDimension,
    Id::Vertex,
    Id::Edge,
    Id::Face,
    Id::Curve,
    Id::Polyline,
    Id::GuidePoint,
    Id::SectionPlane,
    Id::Instance,
    Id::Image,
];

impl Id {
    /// The word its handles start with.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Id::Material => "material",
            Id::Layer => "layer",
            Id::LayerFolder => "layer_folder",
            Id::Definition => "definition",
            Id::Scene => "scene",
            Id::Style => "style",
            Id::Font => "font",
            Id::Watermark => "watermark",
            Id::Classification => "classification",
            Id::HatchPattern => "hatch_pattern",
            Id::Environment => "environment",
            Id::Snap => "snap",
            Id::Procedure => "procedure",
            Id::Guide => "guide",
            Id::Text => "text",
            Id::Dimension => "dimension",
            Id::RadialDimension => "radial_dimension",
            Id::Vertex => "vertex",
            Id::Edge => "edge",
            Id::Face => "face",
            Id::Curve => "curve",
            Id::Polyline => "polyline",
            Id::GuidePoint => "guide_point",
            Id::SectionPlane => "section_plane",
            Id::Instance => "instance",
            Id::Image => "image",
        }
    }

    /// The kind whose handles start with `word`.
    pub(crate) fn of_word(word: &str) -> Option<Id> {
        ALL.iter().copied().find(|id| id.word() == word)
    }

    /// Whether it is an entity, which has a persistent id.
    pub(crate) fn is_entity(self) -> bool {
        use Id::{Classification, Definition, Environment, Font, HatchPattern, Layer, LayerFolder};
        use Id::{Material, Procedure, Scene, Style, Watermark};
        !matches!(
            self,
            Material
                | Layer
                | LayerFolder
                | Definition
                | Scene
                | Style
                | Font
                | Watermark
                | Classification
                | HatchPattern
                | Environment
                | Procedure
        )
    }
}

/// Where a labelled element is: its list and its position in it. `run` is 0
/// for a kind the model keeps in one list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Place {
    pub(crate) id: Id,
    pub(crate) run: usize,
    pub(crate) at: usize,
}

/// Write a stored number that no label gives.
pub(crate) fn write_raw(n: u64, w: &mut Writer<'_>) {
    w.open('{');
    w.key("raw");
    w.text(&n.to_string());
    w.close('}');
}

pub(crate) fn reference_schema(defs: &mut Defs) -> Value {
    defs.entry("reference").or_insert_with(|| {
        let raw = exact(json!({ "raw": { "type": "integer", "minimum": 0 } }));
        json!({
            "description": "The label of the element named, or the stored number of a \
                            reference that names none.",
            "anyOf": [{ "type": "string" }, raw]
        })
    });
    json!({ "$ref": "#/$defs/reference" })
}

/// Read a reference: `label` gives the stored value of the element named.
fn read_reference<T: Scalar>(
    x: &Value,
    r: &Reader<'_>,
    at: &Path<'_>,
    label: impl FnOnce(Place, u32) -> Result<T, Error>,
) -> Result<T, Error> {
    if x.is_string() {
        let (place, pid) = r.place(x, at)?;
        return label(place, pid);
    }
    let [raw] = members(x, at, ["raw"])?;
    T::take(raw, r, &Path::Key(at, "raw"))
}

fn wrong_kind(at: &Path<'_>, place: Place) -> Error {
    at.refuse(format!("a {} cannot be named here", place.id.word()))
}

/// The refusal of an element that has no persistent id, in a reference that
/// is one. A vertex is of a kind that has one, but the ids stored for its
/// geometry element can leave it out, and its own can be 0.
fn no_pid(at: &Path<'_>, place: Place) -> Error {
    match place.id {
        Id::Vertex => at.refuse(
            "the vertex has no persistent id; stored.vertex_pids, if present, replaces \
                 the persistent_id of every vertex",
        ),
        _ => wrong_kind(at, place),
    }
}

macro_rules! reference {
    ($(#[$doc:meta])* $name:ident: $t:ty; $write:expr; $label:expr;) => {
        $(#[$doc])*
        pub(crate) struct $name;

        impl Codec<$t> for $name {
            const CONSTANT: bool = false;
            fn write(v: &$t, w: &mut Writer<'_>) {
                let place: Option<Place> = $write(*v, w);
                if !place.is_some_and(|p| w.label(p)) {
                    write_raw(*v as u64, w);
                }
            }
            fn read(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<$t, Error> {
                read_reference(x, r, at, |place, pid| $label(place, pid, r, at))
            }
            fn same(a: &$t, b: &$t) -> bool {
                a == b
            }
            fn schema(defs: &mut Defs) -> Value {
                reference_schema(defs)
            }
        }
    };
}

fn wide(id: Id, at: usize) -> Place {
    Place { id, run: 0, at }
}

reference! {
    /// A material by its slot: the label where the slot is the first of the
    /// material.
    MaterialSlot: u16;
    |slot, w: &Writer<'_>| {
        let m = w.model()?;
        let at = m.raw.material_slot(slot)?;
        (m.raw.slot_of_material(at) == Some(slot)).then_some(wide(Id::Material, at))
    };
    |place: Place, _, r: &Reader<'_>, at: &Path<'_>| match place.id {
        Id::Material => (r.material_slots.get(place.at).copied().flatten())
            .ok_or_else(|| at.refuse("no slot names the material")),
        _ => Err(wrong_kind(at, place)),
    };
}

reference! {
    /// A layer by its slot: the label where the slot is the first but 0 of
    /// the layer.
    LayerSlot: u16;
    |slot, w: &Writer<'_>| {
        let m = w.model()?;
        let at = m.raw.layer_slot(slot)?;
        (m.raw.slot_of_layer(at) == Some(slot)).then_some(wide(Id::Layer, at))
    };
    |place: Place, _, r: &Reader<'_>, at: &Path<'_>| match place.id {
        // Slot 0 is the default layer's; a label of a layer that has no
        // other slot names it.
        Id::Layer => (r.layer_slots.get(place.at).copied().flatten())
            .ok_or_else(|| at.refuse("no slot names the layer")),
        _ => Err(wrong_kind(at, place)),
    };
}

reference! {
    /// A definition by the key of its first link.
    DefinitionRef: u32;
    |key, w: &Writer<'_>| {
        let at = *w.definition_of_key.get(&key)?;
        (w.key_of_definition.get(&at) == Some(&key)).then_some(wide(Id::Definition, at))
    };
    |place: Place, _, r: &Reader<'_>, at: &Path<'_>| match place.id {
        Id::Definition => (r.definition_keys.get(place.at).copied().flatten())
            .ok_or_else(|| at.refuse("no link names the definition")),
        _ => Err(wrong_kind(at, place)),
    };
}

reference! {
    /// An entity by its persistent id, whichever container holds it.
    AnyPid: u32;
    |pid, w: &Writer<'_>| w.named(pid);
    |place: Place, pid, _: &Reader<'_>, at: &Path<'_>| match pid {
        0 => Err(no_pid(at, place)),
        pid => Ok(pid),
    };
}

reference! {
    /// An entity of the current run by its persistent id.
    RunPid: u32;
    |pid, w: &Writer<'_>| w.in_run(pid);
    |place: Place, pid, r: &Reader<'_>, at: &Path<'_>| match pid {
        _ if matches!(place.id, Id::Vertex) && place.run != r.run.get() => {
            Err(at.refuse("the vertex is of another geometry element"))
        }
        0 => Err(no_pid(at, place)),
        pid => Ok(pid),
    };
}

reference! {
    /// A section plane of the current run by its persistent id.
    SectionPid: u32;
    |pid, w: &Writer<'_>| w.section_in_run(pid);
    |place: Place, pid, r: &Reader<'_>, at: &Path<'_>| match (place.id, pid) {
        (Id::SectionPlane, _) if place.run != r.run.get() => {
            Err(at.refuse("the section plane is of another geometry element"))
        }
        (Id::SectionPlane, 0) => Err(at.refuse("the section plane has no persistent id")),
        (Id::SectionPlane, pid) => Ok(pid),
        _ => Err(wrong_kind(at, place)),
    };
}

reference! {
    /// An edge of the container the annotation is in, by its persistent id.
    EdgePid: u32;
    |pid, w: &Writer<'_>| w.edge_within(pid);
    |place: Place, pid, _: &Reader<'_>, at: &Path<'_>| match (place.id, pid) {
        (Id::Edge, 1..) => Ok(pid),
        _ => Err(wrong_kind(at, place)),
    };
}

/// A kind as a type.
pub(crate) trait Kind {
    const ID: Id;
}
macro_rules! kinds {
    ($($name:ident),+) => {$(
        pub(crate) struct $name;
        impl Kind for $name {
            const ID: Id = Id::$name;
        }
    )+};
}
kinds!(
    Material,
    Layer,
    LayerFolder,
    Definition,
    Scene,
    Style,
    Font,
    HatchPattern,
    Environment
);
kinds!(Vertex, Curve);

/// An element of a list of the model by its position.
pub(crate) struct At<K>(PhantomData<K>);

impl<K: Kind> Codec<usize> for At<K> {
    const CONSTANT: bool = false;
    fn write(v: &usize, w: &mut Writer<'_>) {
        if !w.label(wide(K::ID, *v)) {
            write_raw(*v as u64, w);
        }
    }
    fn read(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<usize, Error> {
        read_reference(x, r, at, |place, _| match place.id == K::ID {
            true => Ok(place.at),
            false => Err(wrong_kind(at, place)),
        })
    }
    fn same(a: &usize, b: &usize) -> bool {
        a == b
    }
    fn schema(defs: &mut Defs) -> Value {
        reference_schema(defs)
    }
}

/// An element of the current run by its position.
pub(crate) struct InRun<K>(PhantomData<K>);

impl<K: Kind> Codec<u32> for InRun<K> {
    const CONSTANT: bool = false;
    fn write(v: &u32, w: &mut Writer<'_>) {
        let (id, run, at) = (K::ID, w.run, *v as usize);
        if !w.label(Place { id, run, at }) {
            write_raw(u64::from(*v), w);
        }
    }
    fn read(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<u32, Error> {
        read_reference(x, r, at, |place, _| {
            if place.id != K::ID {
                return Err(wrong_kind(at, place));
            }
            if place.run != r.run.get() {
                return Err(at.refuse("the element is of another geometry element"));
            }
            u32::try_from(place.at).map_err(|_| at.refuse("the list is too long"))
        })
    }
    fn same(a: &u32, b: &u32) -> bool {
        a == b
    }
    fn schema(defs: &mut Defs) -> Value {
        reference_schema(defs)
    }
}

/// The container an element is in, by its map index: `"root"`, or the
/// definition.
pub(crate) struct Within;

impl Codec<Option<usize>> for Within {
    const CONSTANT: bool = false;
    fn write(v: &Option<usize>, w: &mut Writer<'_>) {
        let Some(map) = *v else {
            return w.string("root");
        };
        let at = w.definition_of_map.get(&map).copied();
        if !at.is_some_and(|at| w.label(wide(Id::Definition, at))) {
            write_raw(map as u64, w);
        }
    }
    fn read(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<Option<usize>, Error> {
        if x.as_str() == Some("root") {
            return Ok(None);
        }
        let map = read_reference(x, r, at, |place, _| match place.id {
            Id::Definition => (r.map_indices.get(place.at).copied().flatten())
                .ok_or_else(|| at.refuse("no map index names the definition")),
            _ => Err(wrong_kind(at, place)),
        })?;
        Ok(Some(map))
    }
    fn same(a: &Option<usize>, b: &Option<usize>) -> bool {
        a == b
    }
    fn schema(defs: &mut Defs) -> Value {
        json!({
            "description": "`root`, or the definition the element is in.",
            "anyOf": [reference_schema(defs)]
        })
    }
}

// ---- anchors

fields! {
    OtherAnchorJson("other_anchor"): RawAnchor = RawAnchor::default();
    all "kind" kind: Plain;
    opt "entity" entity: crate::json_shape::Opt<Plain>;
    opt "path" path: Plain;
    opt "second" second: crate::json_shape::Opt<Plain>;
    opt "second_path" second_path: Plain;
    @lengths {
        all "point" point_m, twin: RawAnchor::point_in, RawAnchor::set_point_in,
            "Inches, stored as meters: each divided by 39.37007874015748. Of kind 5 the first \
             is a parameter, not a length.";
    }
    @like |v: &RawAnchor| RawAnchor { kind: v.kind, ..Default::default() };
}

/// An anchor in the shape of the public enum where that gives the stored one
/// back, else as stored, `"type": "other"`.
pub(crate) struct AnchorJson;

/// The entity of an anchor and the placements it is reached through.
type End<'a> = (&'static str, EntityId, &'static str, &'a [InstanceId]);

impl AnchorJson {
    /// Whether the variant names what the stored anchor does.
    fn holds(public: &Anchor, stored: &RawAnchor, w: &Writer<'_>) -> bool {
        let same = |entity: EntityId, path: &[InstanceId], pid: Option<u32>, pids: &[u32]| {
            let of = |id: EntityId| w.pid_of(id).filter(|&p| p != 0);
            of(entity) == pid
                && path.len() == pids.len()
                && (path.iter().zip(pids)).all(|(&i, &p)| of(EntityId::Instance(i)) == Some(p))
        };
        // The point again from its inches.
        let mut again = RawAnchor {
            kind: stored.kind,
            ..Default::default()
        };
        let named = match public {
            Anchor::None => true,
            Anchor::Other(_) => false,
            Anchor::Point(p) => {
                again.set_point_in(*p);
                true
            }
            Anchor::Vertex { entity, path }
            | Anchor::EdgeMidpoint { entity, path }
            | Anchor::ArcCenter { entity, path } => {
                same(*entity, path, stored.entity, &stored.path)
            }
            Anchor::OnEdge {
                entity,
                path,
                parameter,
            } => {
                again.set_point_in([*parameter, 0.0, 0.0]);
                same(*entity, path, stored.entity, &stored.path)
            }
            Anchor::OnFace {
                entity,
                path,
                point,
            } => {
                again.set_point_in(*point);
                same(*entity, path, stored.entity, &stored.path)
            }
            Anchor::EdgesMeet {
                first,
                first_path,
                second,
                second_path,
                point,
            } => {
                again.set_point_in(*point);
                same(*first, first_path, stored.entity, &stored.path)
                    && same(*second, second_path, stored.second, &stored.second_path)
            }
        };
        let bare = |stored: &RawAnchor| stored.second.is_none() && stored.second_path.is_empty();
        let whole = match public {
            Anchor::None => bare(stored) && stored.entity.is_none() && stored.path.is_empty(),
            Anchor::EdgesMeet { .. } => true,
            _ => bare(stored),
        };
        // Only the setters leave a point no variant names without its
        // inches, which `stored` then says: the files' readers hold them,
        // and so does an anchor read from a document without it.
        let twin = match (again.twin.held(), stored.twin.held()) {
            (None, None) => true,
            (None, Some(held)) => held.same_bits(&([0.0; 3], [0.0; 3])),
            (again, stored) => again.same_bits(&stored),
        };
        named && whole && twin && again.point_m.same_bits(&stored.point_m)
    }

    /// `stored` of an anchor without a point whose inches are not held.
    fn write_pointless(v: &RawAnchor, w: &mut Writer<'_>) {
        if v.twin.held().is_none() {
            w.key("stored");
            w.open('{');
            w.key("point");
            w.open('{');
            w.key("meters");
            v.point_m.put(w);
            w.close('}');
            w.close('}');
        }
    }

    /// The members `keys` of an anchor without a point, and in `out` the
    /// point: with its inches, as a file's reader holds it, but without them
    /// where `stored` says so.
    fn read_pointless<'v, const N: usize>(
        map: &'v serde_json::Map<String, Value>,
        keys: [&'static str; N],
        out: &mut RawAnchor,
        r: &Reader<'_>,
        at: &Path<'_>,
    ) -> Result<[&'v Value; N], Error> {
        let known = |key: &str| matches!(key, "type" | "stored") || keys.contains(&key);
        if let Some(key) = map.keys().find(|key| !known(key)) {
            return Err(Path::Key(at, key).unknown());
        }
        match map.get("stored") {
            Some(x) => {
                let at = &Path::Key(at, "stored");
                let [x] = members(x, at, ["point"])?;
                let at = &Path::Key(at, "point");
                let [x] = members(x, at, ["meters"])?;
                out.point_m = Scalar::take(x, r, &Path::Key(at, "meters"))?;
            }
            None => out.twin = crate::twin::Twin::new(out.point_m, out.point_m),
        }
        let mut held = [&Value::Null; N];
        for (held, key) in held.iter_mut().zip(keys) {
            *held = map.get(key).ok_or_else(|| at.missing(key))?;
        }
        Ok(held)
    }

    fn ends(ends: &[End<'_>], w: &mut Writer<'_>) {
        for (key, entity, path_key, path) in ends {
            w.key(key);
            w.string(&entity.to_string());
            w.key(path_key);
            w.list(path.iter(), |i, w| w.string(&i.to_string()));
        }
    }
}

impl Codec<RawAnchor> for AnchorJson {
    const CONSTANT: bool = false;

    fn write(v: &RawAnchor, w: &mut Writer<'_>) {
        use crate::json_shape::Fields;
        let public = w.anchor(v).filter(|a| AnchorJson::holds(a, v, w));
        w.open('{');
        w.key("type");
        match &public {
            None | Some(Anchor::Other(_)) => {
                w.string("other");
                OtherAnchorJson::write_members(v, w);
            }
            Some(Anchor::None) => {
                w.string("none");
                AnchorJson::write_pointless(v, w);
            }
            Some(Anchor::Point(p)) => {
                w.string("point");
                w.key("value");
                p.put(w);
            }
            Some(Anchor::Vertex { entity, path }) => {
                w.string("vertex");
                AnchorJson::ends(&[("entity", *entity, "path", path)], w);
                AnchorJson::write_pointless(v, w);
            }
            Some(Anchor::EdgeMidpoint { entity, path }) => {
                w.string("edge_midpoint");
                AnchorJson::ends(&[("entity", *entity, "path", path)], w);
                AnchorJson::write_pointless(v, w);
            }
            Some(Anchor::ArcCenter { entity, path }) => {
                w.string("arc_center");
                AnchorJson::ends(&[("entity", *entity, "path", path)], w);
                AnchorJson::write_pointless(v, w);
            }
            Some(Anchor::OnEdge {
                entity,
                path,
                parameter,
            }) => {
                w.string("on_edge");
                AnchorJson::ends(&[("entity", *entity, "path", path)], w);
                w.key("parameter");
                parameter.put(w);
            }
            Some(Anchor::OnFace {
                entity,
                path,
                point,
            }) => {
                w.string("on_face");
                AnchorJson::ends(&[("entity", *entity, "path", path)], w);
                w.key("point");
                point.put(w);
            }
            Some(Anchor::EdgesMeet {
                first,
                first_path,
                second,
                second_path,
                point,
            }) => {
                w.string("edges_meet");
                AnchorJson::ends(
                    &[
                        ("first", *first, "first_path", first_path),
                        ("second", *second, "second_path", second_path),
                    ],
                    w,
                );
                w.key("point");
                point.put(w);
            }
        }
        w.close('}');
    }

    fn read(x: &Value, r: &Reader<'_>, at: &Path<'_>) -> Result<RawAnchor, Error> {
        let map = object(x, at)?;
        let mut out = RawAnchor::default();
        let pid = |x: &Value, key: &str| AnyPid::read(x, r, &Path::Key(at, key)).map(Some);
        let path = |x: &Value, key: &str| <List<AnyPid>>::read(x, r, &Path::Key(at, key));
        let point = |x: &Value, key: &str| <[f64; 3]>::take(x, r, &Path::Key(at, key));
        let one = |kind, out: &mut RawAnchor| -> Result<(), Error> {
            let [e, p] = AnchorJson::read_pointless(map, ["entity", "path"], out, r, at)?;
            (out.kind, out.entity, out.path) = (kind, pid(e, "entity")?, path(p, "path")?);
            Ok(())
        };
        match tag(map, at)? {
            "none" => {
                AnchorJson::read_pointless(map, [], &mut out, r, at)?;
            }
            "point" => {
                let [_, p] = members(x, at, ["type", "value"])?;
                out.kind = 1;
                out.set_point_in(point(p, "value")?);
            }
            "vertex" => one(2, &mut out)?,
            "edge_midpoint" => one(4, &mut out)?,
            "arc_center" => one(10, &mut out)?,
            "on_edge" => {
                let [_, e, p, t] = members(x, at, ["type", "entity", "path", "parameter"])?;
                (out.kind, out.entity, out.path) = (5, pid(e, "entity")?, path(p, "path")?);
                let t = f64::take(t, r, &Path::Key(at, "parameter"))?;
                out.set_point_in([t, 0.0, 0.0]);
            }
            "on_face" => {
                let [_, e, p, q] = members(x, at, ["type", "entity", "path", "point"])?;
                (out.kind, out.entity, out.path) = (7, pid(e, "entity")?, path(p, "path")?);
                out.set_point_in(point(q, "point")?);
            }
            "edges_meet" => {
                let keys = [
                    "type",
                    "first",
                    "first_path",
                    "second",
                    "second_path",
                    "point",
                ];
                let [_, a, b, c, d, q] = members(x, at, keys)?;
                (out.kind, out.entity, out.path) = (9, pid(a, "first")?, path(b, "first_path")?);
                (out.second, out.second_path) = (pid(c, "second")?, path(d, "second_path")?);
                out.set_point_in(point(q, "point")?);
            }
            "other" => {
                let mut kind = |key: &str, _: &Value, _: &Path<'_>| Ok(key == "type");
                crate::json_shape::read_members::<OtherAnchorJson>(&mut out, x, r, at, &mut kind)?;
            }
            kind => {
                let at = Path::Key(at, "type");
                return Err(at.refuse(format!("{kind:?} is not a type of anchor")));
            }
        }
        Ok(out)
    }

    fn same(a: &RawAnchor, b: &RawAnchor) -> bool {
        <crate::json_shape::Obj<OtherAnchorJson>>::same(a, b)
    }

    fn schema(defs: &mut Defs) -> Value {
        if !defs.contains_key("anchor") {
            defs.insert("anchor".into(), Value::Null);
            let entity = reference_schema(defs);
            let path = json!({ "type": "array", "items": entity });
            let point = <[f64; 3]>::shape(defs);
            let number = f64::shape(defs);
            // Beside an anchor without a point, one held without its inches.
            let zero = exact(json!({ "point": exact(json!({ "meters": point })) }));
            let pointless = |mut form: Value| {
                if let Some(members) = form.get_mut("properties").and_then(Value::as_object_mut) {
                    members.insert("stored".into(), zero.clone());
                }
                form
            };
            let one = |kind: &str| {
                pointless(exact(
                    json!({ "type": { "const": kind }, "entity": entity, "path": path }),
                ))
            };
            let mut other = crate::json_shape::object_schema::<OtherAnchorJson>(defs, false);
            if let Some(members) = other.get_mut("properties").and_then(Value::as_object_mut) {
                members.insert("type".into(), json!({ "const": "other" }));
            }
            if let Some(required) = other.get_mut("required").and_then(Value::as_array_mut) {
                required.push(json!("type"));
            }
            let of = json!([
                pointless(exact(json!({ "type": { "const": "none" } }))),
                exact(json!({ "type": { "const": "point" }, "value": point })),
                one("vertex"),
                one("edge_midpoint"),
                one("arc_center"),
                exact(json!({
                    "type": { "const": "on_edge" },
                    "entity": entity, "path": path, "parameter": number
                })),
                exact(json!({
                    "type": { "const": "on_face" },
                    "entity": entity, "path": path, "point": point
                })),
                exact(json!({
                    "type": { "const": "edges_meet" },
                    "first": entity, "first_path": path,
                    "second": entity, "second_path": path, "point": point
                })),
                other
            ]);
            defs.insert("anchor".into(), json!({ "oneOf": of }));
        }
        json!({ "$ref": "#/$defs/anchor" })
    }
}

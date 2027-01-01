//! A model from JSON text. The document's values go into the model as they
//! are, as a file's do; what is checked is that the text is a document of
//! schema 1, that its keys and the types of its values are known, and that
//! each label names one element. An error starts with the path of the value.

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

use crate::ids::Gaps;
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fmt;

use serde_json::{Map, Value as Json};

use crate::budget::{tree_bytes, Budget};
use crate::carried::Print;
use crate::edit::{image_extension, texture_file_name};
use crate::json_refs::{Id, Place, SectionPid, Within};
use crate::json_section::{Held, Roster};
use crate::json_shape::{array, members, object, read_list, read_members, Codec, Fields, Scalar};
use crate::json_tables::{
    ClassificationJson, CurveJson, DefinitionJson, DimensionJson, EdgeJson, EnvironmentJson,
    FaceJson, FolderElement, FolderJson, FontJson, GuideJson, GuidePointJson, HatchPatternJson,
    ImageJson, InstanceJson, LayerJson, LinksJson, MaterialJson, ModelJson, OwnerJson,
    PolylineJson, ProcedureJson, RadialDimensionJson, Relationships, RowJson, SceneJson,
    SectionPlaneJson, SideLists, SideListsJson, SnapJson, SourceJson, StyleJson, TextJson,
    WatermarkFields, WatermarkJson,
};
use crate::json_write::{edges_of_curves, lowest_keys, map_index_of, plain_members, Writer};
use crate::stream_build::inch_v;
use crate::views::default_layer;
use crate::{
    Attributes, Curve, DefinitionKind, Dictionary, Error, GeometryRun, LayerFolder, Loaded, Mesh,
    Model, Note, NoteKind, Owner, OwnerId, RawModel, ReadOptions, Value, METERS_PER_INCH,
};

/// The deepest nesting of arrays and objects the JSON parser reads.
const LEVELS: usize = 127;

/// Where a value is in the document.
#[derive(Clone, Copy)]
pub(crate) enum Path<'p> {
    Root,
    Key(&'p Path<'p>, &'p str),
    Item(&'p Path<'p>, usize),
}

impl fmt::Display for Path<'_> {
    /// As a JSON pointer.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut steps = Vec::new();
        let mut at = *self;
        loop {
            match at {
                Path::Root => break,
                Path::Key(up, key) => {
                    steps.push(key.replace('~', "~0").replace('/', "~1"));
                    at = *up;
                }
                Path::Item(up, n) => {
                    steps.push(n.to_string());
                    at = *up;
                }
            }
        }
        if steps.is_empty() {
            return f.write_str("/");
        }
        steps.iter().rev().try_for_each(|s| write!(f, "/{s}"))
    }
}

impl Path<'_> {
    pub(crate) fn refuse(&self, why: impl fmt::Display) -> Error {
        Error::invalid_input(format!("{self}: {why}"))
    }

    pub(crate) fn missing(&self, key: &str) -> Error {
        self.refuse(format!("the key {key:?} is missing"))
    }

    /// Of the path of a key no value here has.
    pub(crate) fn unknown(&self) -> Error {
        self.refuse("the key is not known here")
    }
}

/// What the values of a document are read with.
pub(crate) struct Reader<'a> {
    pub(crate) budget: &'a Budget,
    /// The element of each label and its persistent id, 0 for one without.
    labels: HashMap<&'a str, (Place, u32)>,
    /// The path of the first byte value left out of the document.
    omitted: Option<String>,
    /// The run whose elements are read.
    pub(crate) run: Cell<usize>,
    /// What a label reads as in a field that stores a slot, a link key or a
    /// map index, by the position of the element.
    pub(crate) material_slots: Vec<Option<u16>>,
    pub(crate) layer_slots: Vec<Option<u16>>,
    pub(crate) definition_keys: Vec<Option<u32>>,
    pub(crate) map_indices: Vec<Option<usize>>,
    /// The persistent ids of the watermarks read so far.
    pub(crate) watermarks: RefCell<Vec<(Print, u32)>>,
    /// The definition links sorted by key, made for the placements that leave
    /// out `is_group`.
    group_links: RefCell<Option<Vec<(u32, usize)>>>,
}

impl Reader<'_> {
    /// For a value that names no element.
    pub(crate) fn bare(budget: &Budget) -> Reader<'_> {
        Reader {
            budget,
            labels: HashMap::new(),
            omitted: None,
            run: Cell::new(0),
            material_slots: Vec::new(),
            layer_slots: Vec::new(),
            definition_keys: Vec::new(),
            map_indices: Vec::new(),
            watermarks: RefCell::new(Vec::new()),
            group_links: RefCell::new(None),
        }
    }

    /// The element a label names.
    pub(crate) fn place(&self, x: &Json, at: &Path<'_>) -> Result<(Place, u32), Error> {
        let label = x.as_str().ok_or_else(|| at.refuse("a label is expected"))?;
        (self.labels.get(label).copied())
            .ok_or_else(|| at.refuse(format!("no element has the label {label:?}")))
    }

    pub(crate) fn bytes(&self, x: &Json, at: &Path<'_>) -> Result<Vec<u8>, Error> {
        bytes_of(x, at, self.omitted.as_deref(), self.budget)
    }
}

/// The bytes of a base64 text; `omitted` is the path of the first byte value
/// left out of the document.
fn bytes_of(
    x: &Json,
    at: &Path<'_>,
    omitted: Option<&str>,
    budget: &Budget,
) -> Result<Vec<u8>, Error> {
    if let Some(map) = x.as_object() {
        return Err(match map.contains_key("omitted") {
            true => {
                let first = omitted.map_or_else(|| at.to_string(), str::to_owned);
                Error::invalid_input(format!(
                    "{first}: the bytes are left out of this document, which does not load"
                ))
            }
            false => at.refuse("bytes as base64 are expected"),
        });
    }
    let text = x
        .as_str()
        .ok_or_else(|| at.refuse("bytes as base64 are expected"))?;
    budget.copy(text.len())?;
    crate::features::unbase64(text).ok_or_else(|| at.refuse("the text is not base64"))
}

// ---- before the parser

/// An array or object that is open in the text.
struct Open<'t> {
    /// The keys of an object begin here in the list of keys; `None` for an
    /// array.
    keys: Option<usize>,
    key: Cow<'t, str>,
    items: usize,
}

fn open_path(open: &[Open<'_>], last: Option<&str>) -> String {
    let mut out = String::new();
    let inside = open.len().saturating_sub(1);
    for (i, o) in open.iter().enumerate() {
        let step = match (o.keys, last.filter(|_| i == inside)) {
            (Some(_), Some(key)) => key.to_string(),
            (Some(_), None) => o.key.to_string(),
            (None, _) => o.items.to_string(),
        };
        out.push('/');
        out.push_str(&step.replace('~', "~0").replace('/', "~1"));
    }
    out
}

/// The text a key stands for, from what is between its quotes. A key with an
/// escape that is none is left to the parser.
fn unescaped<'t>(key: &'t str, budget: &Budget) -> Result<Cow<'t, str>, Error> {
    if !key.contains('\\') {
        return Ok(Cow::Borrowed(key));
    }
    // The key in quotes, what the parser makes of it, and the copy of that
    // the object holds.
    budget.charge(key.len())?;
    budget.reserve(key.len().saturating_mul(4))?;
    Ok(serde_json::from_str(&format!("\"{key}\"")).map_or(Cow::Borrowed(key), Cow::Owned))
}

/// Charge the text and the values the parser makes of it, and refuse what the
/// parser does not report as it should: a key given twice, of which it takes
/// the last, and nesting past its limit. Text that is no JSON is left to the
/// parser.
///
/// It gives the path of the first byte value that is left out: the parser
/// sorts the keys of an object, so a later pass meets another one first.
fn scan(text: &str, budget: &Budget) -> Result<Option<String>, Error> {
    budget.charge(text.len())?;
    // The strings of the values, held beside the text.
    budget.reserve(text.len())?;
    // The most text of a string with escapes so far, which the parser puts
    // together before it copies it.
    let mut longest = 0usize;
    let refuse = |path: String, why: &str| Err(Error::invalid_input(format!("{path}: {why}")));
    let mut open: Vec<Open<'_>> = Vec::new();
    let mut keys: Vec<Cow<'_, str>> = Vec::new();
    let mut rest = text;
    let mut string = "";
    let mut omitted = None;
    while let Some(at) = rest.find(['"', ':', ',', '{', '[', '}', ']']) {
        let Some((_, tail)) = rest.split_at_checked(at) else {
            break;
        };
        let mut chars = tail.chars();
        let c = chars.next();
        rest = chars.as_str();
        match c {
            Some('"') => {
                let start = rest;
                let (mut escaped, mut escapes) = (false, false);
                let end = rest.bytes().position(|b| {
                    let end = b == b'"' && !escaped;
                    escaped = b == b'\\' && !escaped;
                    escapes |= escaped;
                    end
                });
                let len = end.unwrap_or(rest.len());
                if escapes && len > longest {
                    // The buffer doubles, and is copied as it grows.
                    budget.reserve(len.saturating_sub(longest).saturating_mul(3))?;
                    longest = len;
                }
                let Some(end) = end else { break };
                string = start.get(..end).unwrap_or_default();
                rest = start.get(end.saturating_add(1)..).unwrap_or_default();
            }
            Some(':') => {
                if let Some((o, from)) = open.last_mut().and_then(|o| {
                    let from = o.keys?;
                    Some((o, from))
                }) {
                    let key = unescaped(string, budget)?;
                    let is_omitted = key == "omitted";
                    o.key = key.clone();
                    // The list doubles, and is copied as it grows.
                    budget.reserve_of::<[Cow<'_, str>; 3]>(1)?;
                    keys.push(key);
                    // The object is a map of its keys and values.
                    let held = keys.len().saturating_sub(from);
                    let before = tree_bytes::<String, Json>(held.saturating_sub(1));
                    let now = tree_bytes::<String, Json>(held);
                    budget.reserve(now.saturating_sub(before))?;
                    if is_omitted && omitted.is_none() {
                        let holder = open.split_last().map_or(&[][..], |(_, up)| up);
                        omitted = Some(open_path(holder, None));
                    }
                }
            }
            Some(',') => {
                if let Some(o) = open.last_mut() {
                    o.items = o.items.saturating_add(1);
                    // An array has room for four values, and doubles.
                    if o.keys.is_none() && o.items >= 4 && o.items.is_power_of_two() {
                        budget.reserve_of::<[Json; 2]>(o.items)?;
                    }
                }
            }
            Some('{' | '[') => {
                if c == Some('[') {
                    budget.reserve_of::<[Json; 4]>(1)?;
                }
                if open.len() >= LEVELS {
                    let why = "the values are nested deeper than the 128 levels that load";
                    return refuse(open_path(&open, None), why);
                }
                open.push(Open {
                    keys: (c == Some('{')).then_some(keys.len()),
                    key: Cow::Borrowed(""),
                    items: 0,
                });
            }
            _ => {
                if let Some(from) = open.last().and_then(|o| o.keys) {
                    let own = keys.get_mut(from..).unwrap_or_default();
                    // Sorting: more than a comparison a key.
                    let depth = own.len().checked_ilog2().unwrap_or(0) as usize;
                    budget.charge(own.len().saturating_mul(depth))?;
                    own.sort_unstable();
                    let twice = own.windows(2).find_map(|w| match w {
                        [a, b] if a == b => Some(a.clone()),
                        _ => None,
                    });
                    if let Some(key) = twice {
                        return refuse(open_path(&open, Some(&key)), "the key is given twice");
                    }
                    keys.truncate(from);
                }
                open.pop();
            }
        }
    }
    Ok(omitted)
}

// ---- labels

/// The lists of the document, in the order their labels count.
const LISTS: [(&str, Id); 16] = [
    ("materials", Id::Material),
    ("layers", Id::Layer),
    ("definitions", Id::Definition),
    ("scenes", Id::Scene),
    ("styles", Id::Style),
    ("fonts", Id::Font),
    ("watermarks", Id::Watermark),
    ("classifications", Id::Classification),
    ("hatch_patterns", Id::HatchPattern),
    ("environments", Id::Environment),
    ("snaps", Id::Snap),
    ("procedures", Id::Procedure),
    ("guides", Id::Guide),
    ("texts", Id::Text),
    ("dimensions", Id::Dimension),
    ("radial_dimensions", Id::RadialDimension),
];

/// The lists of a geometry element.
const RUN_LISTS: [(&str, Id); 9] = [
    ("vertices", Id::Vertex),
    ("edges", Id::Edge),
    ("faces", Id::Face),
    ("curves", Id::Curve),
    ("polylines", Id::Polyline),
    ("guide_points", Id::GuidePoint),
    ("section_planes", Id::SectionPlane),
    ("instances", Id::Instance),
    ("images", Id::Image),
];

/// The array at `key`, empty when it is absent.
fn list<'v>(map: &'v Map<String, Json>, key: &str, at: &Path<'_>) -> Result<&'v [Json], Error> {
    map.get(key)
        .map_or(Ok(&[]), |x| array(x, &Path::Key(at, key)))
}

/// The owner a text names that no element can have as its label.
fn reserved(text: &str) -> Option<Owner> {
    let scene = |id: crate::SceneId| id.0 as usize;
    Some(match text.parse::<OwnerId>().ok()? {
        OwnerId::Model => Owner::Model,
        OwnerId::RenderingOptions => Owner::RenderingOptions,
        OwnerId::CurrentStyle => Owner::CurrentStyle,
        OwnerId::Axes => Owner::Axes,
        OwnerId::ShadowInfo => Owner::ShadowInfo,
        OwnerId::LineStyle(at) => Owner::LineStyle(at),
        OwnerId::SceneRendering(id) => Owner::SceneRendering(scene(id)),
        OwnerId::SceneShadowInfo(id) => Owner::SceneShadowInfo(scene(id)),
        OwnerId::SceneAxes(id) => Owner::SceneAxes(scene(id)),
        OwnerId::Materials => Owner::Materials,
        OwnerId::Layers => Owner::Layers,
        OwnerId::Definitions => Owner::Definitions,
        OwnerId::Scenes => Owner::Scenes,
        OwnerId::Styles => Owner::Styles,
        OwnerId::LineStyles => Owner::LineStyles,
        OwnerId::HatchPatterns => Owner::HatchPatterns,
        OwnerId::Environments => Owner::Environments,
        _ => return None,
    })
}

/// The lists of `side_lists` that hold persistent ids.
const ID_LISTS: [&str; 12] = [
    "materials",
    "layers",
    "styles",
    "scenes",
    "definitions",
    "fonts",
    "layer_folders",
    "line_styles",
    "photos",
    "watermarks",
    "environments",
    "hatch_patterns",
];

/// A persistent id, 0 for none and for what the later passes refuse.
fn pid_of(x: Option<&Json>) -> u32 {
    let n = x.and_then(Json::as_u64);
    n.and_then(|n| u32::try_from(n).ok()).unwrap_or(0)
}

/// The persistent ids the document gives anywhere but as the
/// `persistent_id` of a labelled element: with those, the ids an `add_*`
/// call counts.
fn ids_beside(root: &Map<String, Json>) -> impl Iterator<Item = u32> + '_ {
    fn items(x: Option<&Json>) -> impl Iterator<Item = &Json> {
        x.and_then(Json::as_array).into_iter().flatten()
    }
    let of = move |key: &str| items(root.get(key));
    let id = |x: &Json| pid_of(x.get("persistent_id"));
    let layers = of("layers").map(|x| pid_of(x.get("color_material_persistent_id")));
    let photos = of("scenes").filter_map(|x| x.get("match_photo")).map(id);
    let marks = of("styles").flat_map(|x| items(x.get("watermarks")));
    let results = of("procedures").flat_map(|x| items(x.get("results")));
    let vertices = of("geometry").filter_map(|x| x.get("stored")?.get("vertex_pids"));
    let vertices = vertices.flat_map(|x| items(Some(x)));
    let side = root.get("model").and_then(|m| m.get("side_lists"));
    let side = side.into_iter().flat_map(|side| {
        let lists = ID_LISTS.into_iter().flat_map(|key| items(side.get(key)));
        // A layer has two: its own and its color material's.
        lists.filter_map(|pair| pair.get(1)).flat_map(|x| {
            let two = x.as_array().map(Vec::as_slice);
            two.unwrap_or(std::slice::from_ref(x))
                .iter()
                .map(|x| pid_of(Some(x)))
        })
    });
    layers
        .chain(photos)
        .chain(marks.chain(results).map(id))
        .chain(vertices.map(|x| pid_of(Some(x))))
        .chain(side)
}

/// The ids that references give as numbers, `{"raw": n}`, anywhere in the
/// document. An entity that takes its id from the gaps is not given one,
/// which the reference would then name. An id counted on from the greatest
/// is not checked against them.
fn raw_references(root: &Map<String, Json>) -> impl Iterator<Item = u32> + '_ {
    let mut open: Vec<&Json> = root.values().collect();
    std::iter::from_fn(move || {
        while let Some(x) = open.pop() {
            match x {
                Json::Array(items) => open.extend(items),
                Json::Object(map) => {
                    open.extend(map.values());
                    let id = pid_of(map.get("raw"));
                    if id != 0 {
                        return Some(id);
                    }
                }
                _ => {}
            }
        }
        None
    })
}

/// The first pass: every label, where its element will be, and its
/// persistent id.
struct Labels<'a> {
    budget: &'a Budget,
    held: HashMap<&'a str, (Place, u32)>,
    roster: Roster,
    /// The greatest persistent id of the elements.
    greatest: u32,
    /// The entities without one, which [`mint`](Self::mint) numbers.
    unnumbered: Vec<&'a str>,
}

impl<'a> Labels<'a> {
    fn element(&mut self, x: &'a Json, place: Place, at: &Path<'_>) -> Result<(), Error> {
        let map = object(x, at)?;
        let id = map.get("id").ok_or_else(|| at.missing("id"))?;
        let path = &Path::Key(at, "id");
        let label = id
            .as_str()
            .ok_or_else(|| path.refuse("a string is expected"))?;
        if label == "root" || reserved(label).is_some() {
            return Err(path.refuse(format!("{label:?} is no label: it names an owner")));
        }
        // An entry of the map, and one of the map of labels to handles.
        self.budget.reserve(256)?;
        self.budget.copy(label.len().saturating_mul(2))?;
        self.roster.label(label);
        let pid = pid_of(map.get("persistent_id"));
        self.greatest = self.greatest.max(pid);
        if self.held.insert(label, (place, pid)).is_some() {
            return Err(path.refuse(format!("the label {label:?} is given twice")));
        }
        if place.id.is_entity() && !map.contains_key("persistent_id") {
            self.unnumbered.push(label);
        }
        Ok(())
    }

    fn list(
        &mut self,
        items: &'a [Json],
        (id, run, first): (Id, usize, usize),
        at: &Path<'_>,
    ) -> Result<(), Error> {
        self.roster.list(id, items.len());
        for (i, x) in items.iter().enumerate() {
            let place = Place {
                id,
                run,
                at: first.saturating_add(i),
            };
            self.element(x, place, &Path::Item(at, i))?;
        }
        Ok(())
    }

    /// The folders, one before those it holds.
    fn folders(&mut self, items: &'a [Json], next: &mut usize, at: &Path<'_>) -> Result<(), Error> {
        self.roster.list(Id::LayerFolder, items.len());
        for (i, x) in items.iter().enumerate() {
            let at = &Path::Item(at, i);
            let place = Place {
                id: Id::LayerFolder,
                run: 0,
                at: *next,
            };
            *next = next.saturating_add(1);
            self.element(x, place, at)?;
            let held = list(object(x, at)?, "folders", at)?;
            self.folders(held, next, &Path::Key(at, "folders"))?;
        }
        Ok(())
    }

    /// The vertices of a geometry element whose ids are under `stored` have
    /// those, not one each of their own.
    fn stored_ids(&mut self, map: &Map<String, Json>, vertices: &'a [Json], unnumbered: usize) {
        let stored = map.get("stored").and_then(|s| s.get("vertex_pids"));
        let Some(ids) = stored.and_then(Json::as_array) else {
            return;
        };
        self.unnumbered.truncate(unnumbered);
        for (i, x) in vertices.iter().enumerate() {
            let label = x.get("id").and_then(Json::as_str).unwrap_or_default();
            if let Some(held) = self.held.get_mut(label) {
                held.1 = pid_of(ids.get(i));
            }
        }
    }

    fn document(root: &'a Map<String, Json>, budget: &'a Budget) -> Result<Labels<'a>, Error> {
        // Without `links.layers` the default layer comes before those listed.
        let links = root.get("links").and_then(|l| l.get("layers"));
        let first_layer = usize::from(links.is_none_or(Json::is_null));
        let mut labels = Labels {
            budget,
            held: HashMap::new(),
            roster: Roster::default(),
            greatest: 0,
            unnumbered: Vec::new(),
        };
        let at = &Path::Root;
        for (key, id) in LISTS {
            let first = if id == Id::Layer { first_layer } else { 0 };
            let items = list(root, key, at)?;
            labels.list(items, (id, 0, first), &Path::Key(at, key))?;
            if id == Id::Definition {
                let folders = list(root, "layer_folders", at)?;
                labels.folders(folders, &mut 0, &Path::Key(at, "layer_folders"))?;
            }
        }
        let geometry = list(root, "geometry", at)?;
        let path = &Path::Key(at, "geometry");
        for (run, x) in geometry.iter().enumerate() {
            let at = &Path::Item(path, run);
            let map = object(x, at)?;
            for (key, id) in RUN_LISTS {
                let (items, before) = (list(map, key, at)?, labels.unnumbered.len());
                labels.list(items, (id, run, 0), &Path::Key(at, key))?;
                if id == Id::Vertex {
                    labels.stored_ids(map, items, before);
                }
            }
        }
        for key in ["geometry", "instance_rows", "attributes"] {
            labels.roster.length(list(root, key, at)?.len());
        }
        Ok(labels)
    }

    /// Give each entity without an id the next one after the greatest of the
    /// elements and `beside`, the greatest held by anything else; once none
    /// is left below `u32::MAX`, one that none of the elements and of
    /// `others`, every id held by anything else, holds.
    fn mint<I>(&mut self, beside: u32, others: impl FnOnce() -> I) -> Result<(), Error>
    where
        I: Iterator<Item = u32>,
    {
        let mut next = self.greatest.max(beside);
        let mut gaps = Gaps::default();
        let mut others = Some(others);
        let mut taken = HashSet::new();
        for label in std::mem::take(&mut self.unnumbered) {
            let id = match next.checked_add(1).filter(|&id| id < u32::MAX) {
                Some(id) => {
                    next = id;
                    id
                }
                None => {
                    if let Some(others) = others.take() {
                        taken.extend(self.held.values().map(|x| x.1).chain(others()));
                    }
                    let gap = gaps.take(HashSet::new, |id| taken.contains(&id));
                    gap.ok_or_else(|| Error::limit("no persistent id is left".into()))?
                }
            };
            if let Some(held) = self.held.get_mut(label) {
                held.1 = id;
            }
        }
        Ok(())
    }
}

// ---- the document

/// Add `key`, which the caller reads itself, to what an element may hold.
fn allowing<'k>(
    keys: &'k [&'k str],
) -> impl FnMut(&str, &Json, &Path<'_>) -> Result<bool, Error> + 'k {
    move |key, _, _| Ok(keys.contains(&key))
}

/// Make room for `n` more in a list, and no more than that.
fn room<T>(list: &mut Vec<T>, n: usize, budget: &Budget) -> Result<(), Error> {
    budget.reserve_of::<T>(n)?;
    list.reserve_exact(n);
    Ok(())
}

/// The elements of a list. `number` sets the persistent id of an entity
/// whose object gives none.
fn elements<F: Fields>(
    items: &[Json],
    r: &Reader<'_>,
    at: &Path<'_>,
    number: Option<fn(&mut F::T, u32)>,
) -> Result<Vec<F::T>, Error> {
    r.budget.reserve_of::<F::T>(items.len())?;
    let mut out = Vec::with_capacity(items.len());
    for (i, x) in items.iter().enumerate() {
        let at = &Path::Item(at, i);
        let mut v = F::blank();
        read_members::<F>(&mut v, x, r, at, &mut allowing(&["id"]))?;
        if let (Some(number), None) = (number, x.get("persistent_id")) {
            let label = x.get("id").and_then(Json::as_str).unwrap_or_default();
            number(&mut v, r.labels.get(label).map_or(0, |l| l.1));
        }
        out.push(v);
    }
    Ok(out)
}

struct Document<'a> {
    root: &'a Map<String, Json>,
    r: Reader<'a>,
    raw: RawModel,
    /// The name and the hatch pattern of the row of each placement, by run.
    rows: Vec<Vec<(Option<String>, Option<usize>)>>,
}

impl Document<'_> {
    fn list<F: Fields>(
        &self,
        key: &str,
        number: Option<fn(&mut F::T, u32)>,
    ) -> Result<Vec<F::T>, Error> {
        let at = &Path::Root;
        elements::<F>(
            list(self.root, key, at)?,
            &self.r,
            &Path::Key(at, key),
            number,
        )
    }

    /// Make room in a list of the model for the elements of the document's
    /// list `key`.
    fn room<T>(&mut self, key: &str, of: fn(&mut RawModel) -> &mut Vec<T>) -> Result<(), Error> {
        let n = list(self.root, key, &Path::Root)?.len();
        room(of(&mut self.raw), n, self.r.budget)
    }

    /// The links, and what a label reads as through them.
    fn links(&mut self, given: crate::json_tables::Links) -> Result<(), Error> {
        let raw = &mut self.raw;
        let slot = |n: usize| {
            u16::try_from(n.saturating_add(1)).map_err(|_| Error::limit("no slot is free".into()))
        };
        raw.material_links = match given.materials {
            Some(links) => links,
            None => {
                let slots = (0..raw.materials.len()).map(|at| Ok((slot(at)?, at)));
                slots.collect::<Result<_, Error>>()?
            }
        };
        raw.layer_links = match given.layers {
            Some(links) => links,
            None => {
                let rest = (1..raw.layers.len()).map(|at| Ok((slot(at.saturating_sub(1))?, at)));
                std::iter::once(Ok((0, 0)))
                    .chain(rest)
                    .collect::<Result<_, Error>>()?
            }
        };
        match given.definitions {
            Some(links) => raw.definition_links = links,
            None => {
                let held = raw.definitions.iter().filter_map(|d| d.map_index);
                let mut greatest = held.max().unwrap_or(0);
                for (at, d) in raw.definitions.iter_mut().enumerate() {
                    let index = d.map_index.unwrap_or_else(|| {
                        greatest = greatest.saturating_add(1);
                        greatest
                    });
                    d.map_index = Some(index);
                    let key = u32::try_from(index)
                        .map_err(|_| Error::limit("no map index is left".into()))?;
                    raw.definition_links.push((key, at));
                }
                raw.definition_links.sort_by_key(|l| l.0);
            }
        }
        self.r.material_slots = first_slots(&raw.material_links, raw.materials.len());
        self.r.layer_slots = first_slots(&raw.layer_links, raw.layers.len());
        let keys = lowest_keys(&raw.definition_links);
        self.r.definition_keys = (0..raw.definitions.len())
            .map(|at| keys.get(&at).copied())
            .collect();
        let named = raw.definitions.iter().zip(&self.r.definition_keys);
        self.r.map_indices = named
            .map(|(d, key)| map_index_of(d.map_index, *key))
            .collect();
        Ok(())
    }

    fn resources(&mut self) -> Result<(), Error> {
        let root = self.root;
        let at = &Path::Root;
        // The links name elements, and other references count on them.
        let links = match root.get("links") {
            Some(x) => {
                let mut links = LinksJson::blank();
                let at = &Path::Key(at, "links");
                read_members::<LinksJson>(&mut links, x, &self.r, at, &mut allowing(&[]))?;
                links
            }
            None => LinksJson::blank(),
        };
        let raw = &mut self.raw;
        if links.layers.is_none() {
            raw.layers.push(default_layer());
        }
        let first = raw.layers.len();
        self.room("layers", |m| &mut m.layers)?;
        for (i, el) in self
            .list::<LayerJson>("layers", None)?
            .into_iter()
            .enumerate()
        {
            let at = first.saturating_add(i);
            let raw = &mut self.raw;
            if el.persistent_id.is_some() || el.color_material_persistent_id.is_some() {
                let color = el.color_material_persistent_id.unwrap_or(0);
                let ids = [el.persistent_id.unwrap_or(0), color];
                raw.object_ids.layers.push((at, ids));
            }
            let f = &mut raw.features;
            f.layer_line_styles.extend(el.line_style.map(|v| (at, v)));
            f.layer_page_behavior
                .extend(el.page_behavior.map(|v| (at, v)));
            raw.layers.push(el.of);
        }
        let items = list(root, "materials", at)?;
        self.room("materials", |m| &mut m.materials)?;
        for (at, mut el) in self
            .list::<MaterialJson>("materials", None)?
            .into_iter()
            .enumerate()
        {
            // A texture without the key has the name the `add_*` call gives.
            let given = items.get(at).and_then(|m| m.get("texture"));
            if let Some(texture) = el.texture.as_mut() {
                if given.is_some_and(|t| t.get("file_name").is_none()) {
                    let extension = texture.image.as_deref().map(image_extension);
                    if let Some(Ok(extension)) = extension {
                        let name = texture_file_name(&el.name, extension);
                        self.r.budget.copy(name.len())?;
                        texture.file_name = Some(name);
                    }
                }
            }
            let raw = &mut self.raw;
            raw.object_ids
                .materials
                .extend(el.persistent_id.map(|v| (at, v)));
            raw.features
                .material_hatch
                .extend(el.hatch.map(|v| (at, v)));
            raw.features
                .material_pbr
                .extend(el.pbr.take().map(|v| (at, v)));
            raw.materials.push(el.material());
        }
        self.room("definitions", |m| &mut m.definitions)?;
        for (at, el) in self
            .list::<DefinitionJson>("definitions", None)?
            .into_iter()
            .enumerate()
        {
            let raw = &mut self.raw;
            raw.object_ids
                .definitions
                .extend(el.persistent_id.map(|v| (at, v)));
            raw.definitions.push(el.of);
        }
        self.links(links)?;

        let folders = list(root, "layer_folders", at)?;
        let path = &Path::Key(at, "layer_folders");
        self.raw.features.layer_folders = folder_tree(
            folders,
            &self.r,
            path,
            &mut self.raw.object_ids.layer_folders,
        )?;
        self.room("scenes", |m| &mut m.scenes)?;
        for (at, el) in self
            .list::<SceneJson>("scenes", None)?
            .into_iter()
            .enumerate()
        {
            let raw = &mut self.raw;
            let (ids, f) = (&mut raw.object_ids, &mut raw.features);
            ids.scenes.extend(el.persistent_id.map(|v| (at, v)));
            f.scene_environment
                .extend(el.page_environment.map(|v| (at, v)));
            f.scene_pages.extend(el.page_extras.map(|v| (at, v)));
            let mut scene = el.of;
            if let Some(photo) = el.photo {
                ids.photos.extend(photo.persistent_id.map(|v| (at, v)));
                scene.match_photo = Some(photo.of);
            }
            raw.scenes.push(scene);
        }
        self.room("styles", |m| &mut m.styles)?;
        for (at, el) in self
            .list::<StyleJson>("styles", None)?
            .into_iter()
            .enumerate()
        {
            let raw = &mut self.raw;
            raw.object_ids
                .styles
                .extend(el.persistent_id.map(|v| (at, v)));
            raw.styles.push(el.of);
        }
        self.room("fonts", |m| &mut m.fonts)?;
        for (at, el) in self
            .list::<FontJson>("fonts", None)?
            .into_iter()
            .enumerate()
        {
            let raw = &mut self.raw;
            raw.object_ids
                .fonts
                .extend(el.persistent_id.map(|v| (at, v)));
            raw.fonts.push(el.of);
        }
        self.room("watermarks", |m| &mut m.watermarks)?;
        for el in self.list::<WatermarkFields>("watermarks", None)? {
            let watermark = WatermarkJson::taken(el, &self.r);
            self.raw.watermarks.push(watermark);
        }
        let mut met = std::collections::HashSet::new();
        for (print, id) in self.r.watermarks.take() {
            if met.insert(print) {
                self.raw.object_ids.watermarks.push((print, id));
            }
        }
        self.raw.classifications = self.list::<ClassificationJson>("classifications", None)?;
        self.room("hatch_patterns", |m| &mut m.features.hatch_patterns)?;
        for (at, el) in self
            .list::<HatchPatternJson>("hatch_patterns", None)?
            .into_iter()
            .enumerate()
        {
            let raw = &mut self.raw;
            raw.object_ids
                .hatch_patterns
                .extend(el.persistent_id.map(|v| (at, v)));
            raw.features.hatch_patterns.push(el.of);
        }
        self.room("environments", |m| &mut m.features.environments)?;
        for (at, el) in self
            .list::<EnvironmentJson>("environments", None)?
            .into_iter()
            .enumerate()
        {
            let raw = &mut self.raw;
            raw.object_ids
                .environments
                .extend(el.persistent_id.map(|v| (at, v)));
            raw.features.environments.push(el.of);
        }
        self.raw.features.snaps = self.list::<SnapJson>("snaps", Some(|v, id| v.pid = id))?;
        self.raw.features.procedures = self.list::<ProcedureJson>("procedures", None)?;
        self.raw.guides = self.list::<GuideJson>("guides", Some(|v, id| v.pid = id))?;
        self.raw.texts = self.list::<TextJson>("texts", Some(|v, id| v.pid = id))?;
        self.raw.dimensions = self.list::<DimensionJson>("dimensions", Some(|v, id| v.pid = id))?;
        self.raw.radial_dimensions =
            self.list::<RadialDimensionJson>("radial_dimensions", Some(|v, id| v.pid = id))?;
        Ok(())
    }

    fn run(&mut self, x: &Json, at: &Path<'_>, index: usize) -> Result<(), Error> {
        let map = object(x, at)?;
        let r = &self.r;
        r.run.set(index);
        let known = |key: &str| {
            RUN_LISTS.iter().any(|l| l.0 == key)
                || matches!(
                    key,
                    "within"
                        | "relationships"
                        | "active_section_plane"
                        | "curve_members"
                        | "stored"
                        | "undecoded"
                )
        };
        if let Some(key) = map.keys().find(|k| !known(k)) {
            return Err(Path::Key(at, key).unknown());
        }
        let within = map.get("within").ok_or_else(|| at.missing("within"))?;
        let mut run = GeometryRun {
            def_index: Within::read(within, r, &Path::Key(at, "within"))?,
            ..Default::default()
        };

        let vertices = list(map, "vertices", at)?;
        let mut points = Vec::with_capacity(vertices.len());
        let mut pids = Vec::with_capacity(vertices.len());
        r.budget
            .reserve_of::<([f64; 3], [f64; 3], u32)>(vertices.len())?;
        let path = &Path::Key(at, "vertices");
        for (i, x) in vertices.iter().enumerate() {
            let at = &Path::Item(path, i);
            let (mut point, mut pid) = (None, None);
            for (key, x) in object(x, at)? {
                let at = &Path::Key(at, key);
                match key.as_str() {
                    "id" => {}
                    "point" => point = Some(<[f64; 3]>::take(x, r, at)?),
                    "persistent_id" => pid = Some(u32::take(x, r, at)?),
                    _ => return Err(at.unknown()),
                }
            }
            points.push(point.ok_or_else(|| at.missing("point"))?);
            let label = x.get("id").and_then(Json::as_str).unwrap_or_default();
            pids.push(pid.or_else(|| Some(r.labels.get(label)?.1)).unwrap_or(0));
        }
        let meters = points.iter().map(|p| p.map(|x| x * METERS_PER_INCH));
        run.mesh.vertices = meters.collect();
        run.mesh.vertex_pids = pids;

        let edges = list(map, "edges", at)?;
        let path = &Path::Key(at, "edges");
        let edges = elements::<EdgeJson>(edges, r, path, Some(|v, id| v.of.pid = id))?;
        room(&mut run.mesh.edges, edges.len(), r.budget)?;
        for (i, el) in edges.into_iter().enumerate() {
            let mut edge = el.of;
            [edge.v0, edge.v1] = el.ends;
            run.mesh.edges.push(edge);
            if !el.textures.is_empty() {
                let owner = Owner::Edge(index, i);
                self.raw.edge_textures.insert(owner, el.textures);
            }
        }
        let items = list(map, "faces", at)?;
        let path = &Path::Key(at, "faces");
        run.mesh.faces = elements::<FaceJson>(items, r, path, Some(|v, id| v.pid = id))?;
        for (x, face) in items.iter().zip(&mut run.mesh.faces) {
            if x.get("normal").is_none() {
                let ring = face
                    .outer
                    .iter()
                    .filter_map(|&i| points.get(i as usize).copied());
                let ring: Vec<[f64; 3]> = ring.collect();
                // A ring without an area has no normal of its own.
                if let Ok(normal) = crate::edit_mesh::unit_normal(&ring) {
                    face.normal = normal;
                }
            }
        }
        run.mesh.vertices_in = points;

        let curves = list(map, "curves", at)?;
        let path = &Path::Key(at, "curves");
        let curves = elements::<CurveJson>(curves, r, path, Some(|v, id| v.pid = id))?;
        r.budget
            .reserve_of::<(Curve, Option<u32>, u32)>(curves.len())?;
        let given: Vec<Option<u32>> = curves.iter().map(|c| c.members).collect();
        run.curves = (curves.into_iter())
            .map(|c| Curve {
                pid: c.pid,
                members: 0,
                arc: c.arc,
            })
            .collect();
        let named = edges_of_curves(&run);
        for ((curve, given), named) in run.curves.iter_mut().zip(given).zip(named) {
            curve.members = given.unwrap_or(named);
        }
        run.curve_members = match map.get("curve_members") {
            Some(x) => Vec::take(x, r, &Path::Key(at, "curve_members"))?,
            None => plain_members(&run),
        };

        let of = |key: &'static str| Ok::<_, Error>((list(map, key, at)?, Path::Key(at, key)));
        let (items, path) = of("polylines")?;
        run.polylines = elements::<PolylineJson>(items, r, &path, Some(|v, id| v.pid = id))?;
        let (items, path) = of("guide_points")?;
        run.guide_points = elements::<GuidePointJson>(items, r, &path, Some(|v, id| v.pid = id))?;
        for (x, point) in items.iter().zip(&mut run.guide_points) {
            if x.get("anchor").is_none() {
                point.set_anchor_in(point.point_in());
            }
        }
        let (items, path) = of("section_planes")?;
        run.sections = elements::<SectionPlaneJson>(items, r, &path, Some(|v, id| v.pid = id))?;
        for ((i, x), plane) in items.iter().enumerate().zip(&mut run.sections) {
            let n = i.saturating_add(1);
            if x.get("name").is_none() {
                plane.name = format!("Section {n}");
            }
            if x.get("symbol").is_none() {
                plane.symbol = n.to_string();
            }
        }
        let (items, path) = of("instances")?;
        let placed = elements::<InstanceJson>(items, r, &path, Some(|v, id| v.of.pid = id))?;
        let mut rows = Vec::new();
        room(&mut rows, placed.len(), r.budget)?;
        room(&mut run.placed, placed.len(), r.budget)?;
        for (x, mut el) in items.iter().zip(placed) {
            if x.get("is_group").is_none() {
                el.of.is_group = self.is_group(el.of.defref)?;
            }
            run.placed.push(el.of);
            rows.push((el.name, el.hatch));
        }
        self.rows.push(rows);
        let (items, path) = of("images")?;
        let images = elements::<ImageJson>(items, r, &path, Some(|v, id| v.of.pid = id))?;
        room(&mut run.images, images.len(), r.budget)?;
        for (i, mut el) in images.into_iter().enumerate() {
            if let Some(own) = el.own() {
                self.raw.image_own.insert((index, i), own);
            }
            run.images.push(el.of);
        }

        if let Some(x) = map.get("relationships") {
            run.relationships = Relationships::read(x, r, &Path::Key(at, "relationships"))?;
        }
        if let Some(x) = map.get("active_section_plane") {
            let at = &Path::Key(at, "active_section_plane");
            run.active_section = Some(SectionPid::read(x, r, at)?);
        }
        if let Some(x) = map.get("stored") {
            stored_vertices(&mut run.mesh, x, r, &Path::Key(at, "stored"))?;
        }
        if let Some(x) = map.get("undecoded") {
            let at = &Path::Key(at, "undecoded");
            let [flags] = members(x, at, ["container_flags"])?;
            let at = &Path::Key(at, "container_flags");
            run.container_flags = Some(u8::take(flags, r, at)?);
        }
        self.raw.geometry.push(run);
        Ok(())
    }

    /// Whether a placement of this definition is a group. The links are
    /// sorted once, stably, so the first link of the key is the one a scan
    /// from the start of the document finds.
    fn is_group(&self, defref: u32) -> Result<bool, Error> {
        let mut cache = self.r.group_links.borrow_mut();
        if cache.is_none() {
            let links = &self.raw.definition_links;
            self.r.budget.reserve_of::<(u32, usize)>(links.len())?;
            self.r.budget.charge(links.len())?;
            let mut sorted = links.clone();
            sorted.sort_by_key(|l| l.0);
            *cache = Some(sorted);
        }
        let sorted = cache.as_deref().unwrap_or(&[]);
        let at = sorted.partition_point(|l| l.0 < defref);
        let definition = sorted
            .get(at)
            .filter(|l| l.0 == defref)
            .and_then(|l| self.raw.definitions.get(l.1));
        Ok(definition.is_some_and(|d| d.kind == DefinitionKind::Group))
    }

    /// The runs the `add_*` calls make, for a document without `geometry`:
    /// one for the model's own entities where one of them is given, then one
    /// for each definition. `add_snap` makes none.
    fn default_runs(&mut self) -> Result<(), Error> {
        let raw = &mut self.raw;
        let in_root = raw.guides.iter().any(|v| v.def_index.is_none())
            || raw.texts.iter().any(|v| v.def_index.is_none())
            || raw.dimensions.iter().any(|v| v.def_index.is_none())
            || raw.radial_dimensions.iter().any(|v| v.def_index.is_none());
        let definitions = self.r.map_indices.iter().flatten().map(|&at| Some(at));
        let runs = in_root.then_some(None).into_iter().chain(definitions);
        self.r
            .budget
            .reserve_of::<GeometryRun>(self.r.map_indices.len().saturating_add(1))?;
        raw.geometry.extend(runs.map(|def_index| GeometryRun {
            def_index,
            ..Default::default()
        }));
        Ok(())
    }

    /// The row of a placement, with its name and hatch pattern.
    fn row_of(&mut self, place: Place) -> Result<(), Error> {
        let run = self.raw.geometry.get(place.run);
        let Some(p) = run.and_then(|r| r.placed.get(place.at)) else {
            return Ok(());
        };
        let held = self.rows.get(place.run).and_then(|r| r.get(place.at));
        // A document can name a placement any number of times.
        let name = held.and_then(|h| h.0.as_deref());
        let definition = crate::rows::definition_of(&self.raw, p.defref);
        for text in [name, definition, Some(p.guid.as_str())] {
            self.r.budget.copy(text.map_or(0, str::len))?;
        }
        let (name, hatch) = held.cloned().unwrap_or_default();
        let row = crate::rows::row_as_read(&self.raw, p, name);
        self.push_row(row, hatch);
        Ok(())
    }

    fn push_row(&mut self, row: crate::Instance, hatch: Option<usize>) {
        let at = self.raw.instances.len();
        self.raw
            .features
            .instance_hatch
            .extend(hatch.map(|h| (at, h)));
        self.raw.instances.push(row);
    }

    fn instance_rows(&mut self) -> Result<(), Error> {
        let at = &Path::Root;
        let root = self.root;
        if !root.contains_key("instance_rows") {
            let placed = self.raw.geometry.iter().map(|r| r.placed.len()).sum();
            room(&mut self.raw.instances, placed, self.r.budget)?;
            for run in 0..self.raw.geometry.len() {
                let placed = self.raw.geometry.get(run).map_or(0, |r| r.placed.len());
                for at in 0..placed {
                    let id = Id::Instance;
                    self.row_of(Place { id, run, at })?;
                }
            }
            return Ok(());
        }
        self.room("instance_rows", |m| &mut m.instances)?;
        let path = &Path::Key(at, "instance_rows");
        for (i, x) in list(root, "instance_rows", at)?.iter().enumerate() {
            let at = &Path::Item(path, i);
            if x.is_string() {
                let (place, _) = self.r.place(x, at)?;
                if place.id != Id::Instance {
                    return Err(at.refuse("the label of a placement is expected"));
                }
                self.row_of(place)?;
                continue;
            }
            let mut el = RowJson::blank();
            read_members::<RowJson>(&mut el, x, &self.r, at, &mut allowing(&[]))?;
            let mut row = el.of;
            row.definition = match el.definition {
                Some(given) => given,
                None => {
                    let name = crate::rows::definition_of(&self.raw, row.defref);
                    self.r.budget.copy(name.map_or(0, str::len))?;
                    name.map(str::to_owned)
                }
            };
            row.translation_m = (el.translation)
                .unwrap_or_else(|| crate::rows::translation_as_read(&row.transform));
            self.push_row(row, el.hatch);
        }
        Ok(())
    }

    fn attributes(&mut self) -> Result<(), Error> {
        let at = &Path::Root;
        let items = list(self.root, "attributes", at)?;
        room(&mut self.raw.dictionaries, items.len(), self.r.budget)?;
        let path = &Path::Key(at, "attributes");
        for (i, x) in items.iter().enumerate() {
            let at = &Path::Item(path, i);
            let [owner, held] = members(x, at, ["owner", "dictionaries"])?;
            let owner = self.owner(owner, &Path::Key(at, "owner"))?;
            let at = &Path::Key(at, "dictionaries");
            let dictionaries = read_list(held, &self.r, at, dictionary)?;
            self.raw.dictionaries.push(Attributes {
                owner,
                dictionaries,
            });
        }
        Ok(())
    }

    fn owner(&self, x: &Json, at: &Path<'_>) -> Result<Owner, Error> {
        let Some(text) = x.as_str() else {
            let [raw] = members(x, at, ["raw"])?;
            return OwnerJson::read(raw, &self.r, &Path::Key(at, "raw"));
        };
        if let Some(owner) = reserved(text) {
            return Ok(owner);
        }
        // The default layer of a model that lists no layer has a handle.
        if text == "layer:0" && self.raw.layers.is_empty() {
            return Ok(Owner::Layer(0));
        }
        let (Place { id, run, at: n }, _) = self.r.place(x, at)?;
        Ok(match id {
            Id::Material => Owner::Material(n),
            Id::Layer => Owner::Layer(n),
            Id::LayerFolder => Owner::LayerFolder(n),
            Id::Definition => Owner::Definition(n),
            Id::Scene => Owner::Scene(n),
            Id::Style => Owner::Style(n),
            Id::HatchPattern => Owner::HatchPattern(n),
            Id::Guide => Owner::Guide(n),
            Id::Text => Owner::Text(n),
            Id::Dimension => Owner::Dimension(n),
            Id::RadialDimension => Owner::RadialDimension(n),
            Id::Vertex => Owner::Vertex(run, n),
            Id::Edge => Owner::Edge(run, n),
            Id::Face => Owner::Face(run, n),
            Id::Curve => Owner::Curve(run, n),
            Id::Polyline => Owner::Polyline(run, n),
            Id::GuidePoint => Owner::GuidePoint(run, n),
            Id::SectionPlane => Owner::SectionPlane(run, n),
            Id::Instance => Owner::Instance(run, n),
            Id::Image => Owner::Image(run, n),
            Id::Font
            | Id::Watermark
            | Id::Classification
            | Id::Environment
            | Id::Snap
            | Id::Procedure => {
                return Err(at.refuse(format!("a {} holds no dictionaries", id.word())))
            }
        })
    }

    fn side_lists(&mut self, x: &Json, at: &Path<'_>) -> Result<(), Error> {
        let mut side = SideListsJson::blank();
        read_members::<SideListsJson>(&mut side, x, &self.r, at, &mut allowing(&[]))?;
        fn set<T>(field: &mut T, given: Option<T>) {
            if let Some(v) = given {
                *field = v;
            }
        }
        let SideLists {
            materials,
            layers,
            styles,
            scenes,
            definitions,
            fonts,
            layer_folders,
            line_styles,
            photos,
            watermarks,
            environments,
            hatch_patterns,
            material_hatch,
            material_pbr,
            instance_hatch,
            layer_line_styles,
            layer_page_behavior,
            scene_environment,
            scene_pages,
            image_own,
            edge_textures,
        } = side;
        let ids = &mut self.raw.object_ids;
        set(&mut ids.materials, materials);
        set(&mut ids.layers, layers);
        set(&mut ids.styles, styles);
        set(&mut ids.scenes, scenes);
        set(&mut ids.definitions, definitions);
        set(&mut ids.fonts, fonts);
        set(&mut ids.layer_folders, layer_folders);
        set(&mut ids.line_styles, line_styles);
        set(&mut ids.photos, photos);
        let prints = watermarks.map(|list| {
            let list = list.into_iter();
            list.map(|(print, id)| (Print::of_value(print), id))
                .collect()
        });
        set(&mut ids.watermarks, prints);
        set(&mut ids.environments, environments);
        set(&mut ids.hatch_patterns, hatch_patterns);
        let f = &mut self.raw.features;
        set(&mut f.material_hatch, material_hatch);
        set(&mut f.material_pbr, material_pbr);
        set(&mut f.instance_hatch, instance_hatch);
        set(&mut f.layer_line_styles, layer_line_styles);
        set(&mut f.layer_page_behavior, layer_page_behavior);
        set(&mut f.scene_environment, scene_environment);
        set(&mut f.scene_pages, scene_pages);
        let own = image_own.into_iter().flatten();
        self.raw
            .image_own
            .extend(own.map(|([run, at], own)| ((run, at), own)));
        self.raw
            .edge_textures
            .extend(edge_textures.into_iter().flatten());
        Ok(())
    }
}

/// The slot a label of each element reads as: its first but 0, or 0 for one
/// that has no other.
fn first_slots(links: &[(u16, usize)], len: usize) -> Vec<Option<u16>> {
    let mut out = vec![None; len];
    for &(slot, at) in links {
        if let Some(held) = out.get_mut(at) {
            if held.is_none_or(|h| h == 0) {
                *held = Some(slot);
            }
        }
    }
    out
}

/// `stored` of a geometry element: the vertices exactly, which count while
/// the points of the elements are theirs, and persistent ids that are not one
/// a vertex.
fn stored_vertices(mesh: &mut Mesh, x: &Json, r: &Reader<'_>, at: &Path<'_>) -> Result<(), Error> {
    for (key, x) in object(x, at)? {
        let at = &Path::Key(at, key);
        match key.as_str() {
            "vertex_pids" => mesh.vertex_pids = Vec::take(x, r, at)?,
            "vertices" => {
                let (mut meters, mut twin) = (None, Vec::new());
                for (key, x) in object(x, at)? {
                    let at = &Path::Key(at, key);
                    match key.as_str() {
                        "meters" => meters = Some(Vec::<[f64; 3]>::take(x, r, at)?),
                        "twin" => twin = Vec::<[f64; 3]>::take(x, r, at)?,
                        _ => return Err(at.unknown()),
                    }
                }
                let exact = Mesh {
                    vertices: meters.ok_or_else(|| at.missing("meters"))?,
                    vertices_in: twin,
                    ..Default::default()
                };
                let same = exact.vertices.len() == mesh.vertices_in.len()
                    && (mesh.vertices_in.iter().enumerate())
                        .all(|(i, p)| exact.inches_of(i, inch_v).same_bits(p));
                if same {
                    mesh.vertices = exact.vertices;
                    mesh.vertices_in = exact.vertices_in;
                }
            }
            _ => return Err(at.unknown()),
        }
    }
    Ok(())
}

/// The folders of a list with those they hold. The parser holds how deep the
/// document nests.
fn folder_tree(
    items: &[Json],
    r: &Reader<'_>,
    at: &Path<'_>,
    ids: &mut Vec<(usize, u32)>,
) -> Result<Vec<LayerFolder>, Error> {
    fn level(
        items: &[Json],
        r: &Reader<'_>,
        at: &Path<'_>,
        ids: &mut Vec<(usize, u32)>,
        next: &mut usize,
    ) -> Result<Vec<LayerFolder>, Error> {
        r.budget.reserve_of::<LayerFolder>(items.len())?;
        let mut out = Vec::with_capacity(items.len());
        for (i, x) in items.iter().enumerate() {
            let at = &Path::Item(at, i);
            let mut el = FolderElement::default();
            read_members::<FolderJson>(&mut el, x, r, at, &mut allowing(&["id", "folders"]))?;
            ids.extend(el.persistent_id.map(|id| (*next, id)));
            *next = next.saturating_add(1);
            let held = list(object(x, at)?, "folders", at)?;
            out.push(LayerFolder {
                name: el.name,
                hidden: el.hidden,
                hidden_on_new_pages: el.hidden_on_new_pages,
                layers: el.layers,
                folders: level(held, r, &Path::Key(at, "folders"), ids, next)?,
            });
        }
        Ok(out)
    }
    level(items, r, at, ids, &mut 0)
}

fn dictionary(x: &Json, r: &Reader<'_>, at: &Path<'_>) -> Result<Dictionary, Error> {
    let mut out = Dictionary::default();
    let map = object(x, at)?;
    if !map.contains_key("name") {
        return Err(at.missing("name"));
    }
    for (key, x) in map {
        let at = &Path::Key(at, key);
        match key.as_str() {
            "name" => out.name = String::take(x, r, at)?,
            "flag" => out.flag = Scalar::take(x, r, at)?,
            "entries" => {
                out.entries = read_list(x, r, at, |x, r, at| {
                    let [key, value] = members(x, at, ["key", "value"])?;
                    Ok((
                        String::take(key, r, &Path::Key(at, "key"))?,
                        value_of(value, r, &Path::Key(at, "value"))?,
                    ))
                })?;
            }
            "children" => out.children = read_list(x, r, at, dictionary)?,
            _ => return Err(at.unknown()),
        }
    }
    Ok(out)
}

/// The elements of a list: a bare array in it is a list too.
fn values(x: &Json, r: &Reader<'_>, at: &Path<'_>) -> Result<Vec<Value>, Error> {
    read_list(x, r, at, |x, r, at| match x {
        Json::Array(_) => values(x, r, at).map(Value::Array),
        _ => match value_of(x, r, at)? {
            Value::Array(_) => Err(at.refuse("a list inside a list is an array of its own")),
            value => Ok(value),
        },
    })
}

pub(crate) fn value_of(x: &Json, r: &Reader<'_>, at: &Path<'_>) -> Result<Value, Error> {
    let kind = crate::json_shape::tag(object(x, at)?, at)?;
    if kind == "nil" {
        members(x, at, ["type"])?;
        return Ok(Value::Nil);
    }
    let known = [
        "int",
        "float",
        "double",
        "bool",
        "time",
        "text",
        "array",
        "bytes8",
        "vector",
        "direction",
        "transform",
    ];
    if !known.contains(&kind) {
        let at = Path::Key(at, "type");
        return Err(at.refuse(format!("{kind:?} is not a type of value")));
    }
    let [_, x] = members(x, at, ["type", "value"])?;
    let at = &Path::Key(at, "value");
    Ok(match kind {
        "int" => Value::Int(Scalar::take(x, r, at)?),
        "float" => Value::Float(Scalar::take(x, r, at)?),
        "double" => Value::Double(Scalar::take(x, r, at)?),
        "bool" => Value::Bool(Scalar::take(x, r, at)?),
        "time" => Value::Time(Scalar::take(x, r, at)?),
        "text" => Value::Text(Scalar::take(x, r, at)?),
        "array" => Value::Array(values(x, r, at)?),
        "bytes8" => Value::Bytes8(<crate::json_shape::Bytes as Codec<_>>::read(x, r, at)?),
        "vector" => Value::Vector(Scalar::take(x, r, at)?),
        "direction" => Value::Direction(Scalar::take(x, r, at)?),
        _ => Value::Transform(Scalar::take(x, r, at)?),
    })
}

const KEYS: [&str; 9] = [
    "skpwright",
    "source",
    "model",
    "layer_folders",
    "geometry",
    "instance_rows",
    "links",
    "attributes",
    "carried",
];

/// The model of a JSON text, within the limits of `options`.
pub(crate) fn load(text: &str, options: &ReadOptions) -> Result<Loaded, Error> {
    let budget = &options.budget();
    let omitted = scan(text, budget)?;
    let at = &Path::Root;
    let root: Json =
        serde_json::from_str(text).map_err(|e| at.refuse(format!("the text is not JSON: {e}")))?;
    let root = object(&root, at)?;
    let known = |key: &str| KEYS.contains(&key) || LISTS.iter().any(|l| l.0 == key);
    let format = root
        .get("skpwright")
        .ok_or_else(|| at.missing("skpwright"))?;
    {
        let at = &Path::Key(at, "skpwright");
        let [schema] = members(format, at, ["schema"])?;
        if schema.as_u64() != Some(1) {
            return Err(Path::Key(at, "schema").refuse("only schema 1 is read"));
        }
    }
    if let Some(key) = root.keys().find(|k| !known(k)) {
        return Err(Path::Key(at, key).unknown());
    }

    let mut labels = Labels::document(root, budget)?;
    let section = match root.get("carried") {
        Some(x) => {
            let section = bytes_of(x, &Path::Key(at, "carried"), omitted.as_deref(), budget)?;
            Some(crate::json_section::open(&section, &labels.roster, budget)?)
        }
        None => None,
    };
    let carried = section.as_ref().and_then(|s| s.as_ref().ok());
    let beside = ids_beside(root).max().unwrap_or(0);
    let beside = beside.max(carried.map_or(0, Held::greatest_pid));
    labels.mint(beside, || {
        (ids_beside(root).chain(raw_references(root)))
            .chain(carried.into_iter().flat_map(Held::pids))
    })?;
    let mut doc = Document {
        root,
        r: Reader {
            budget,
            labels: labels.held,
            omitted,
            run: Cell::new(0),
            material_slots: Vec::new(),
            layer_slots: Vec::new(),
            definition_keys: Vec::new(),
            map_indices: Vec::new(),
            watermarks: RefCell::new(Vec::new()),
            group_links: RefCell::new(None),
        },
        raw: RawModel::default(),
        rows: Vec::new(),
    };
    doc.resources()?;
    if let Some(x) = root.get("source") {
        let at = &Path::Key(at, "source");
        read_members::<SourceJson>(&mut doc.raw, x, &doc.r, at, &mut allowing(&[]))?;
    }
    if let Some(x) = root.get("model") {
        let at = &Path::Key(at, "model");
        let side = &mut allowing(&["side_lists"]);
        read_members::<ModelJson>(&mut doc.raw, x, &doc.r, at, side)?;
    }
    let geometry = list(root, "geometry", at)?;
    room(&mut doc.raw.geometry, geometry.len(), budget)?;
    let path = &Path::Key(at, "geometry");
    for (i, x) in geometry.iter().enumerate() {
        doc.run(x, &Path::Item(path, i), i)?;
    }
    if !root.contains_key("geometry") {
        doc.default_runs()?;
    }
    doc.instance_rows()?;
    doc.attributes()?;
    if let Some(x) = root.get("model").and_then(|m| m.get("side_lists")) {
        let at = &Path::Key(at, "model");
        doc.side_lists(x, &Path::Key(at, "side_lists"))?;
    }

    let Document { r, mut raw, .. } = doc;
    let ignored = section.and_then(|section| match section {
        Ok(held) => held.restore(&mut raw),
        Err(why) => Some(why),
    });
    let notes = ignored.map(|why| {
        let text = format!("{why}; it is ignored, and the rest of the document is loaded");
        Note::new(NoteKind::CarriedSectionIgnored, text)
    });
    let notes = notes.into_iter().collect();
    let mut model = Model::from_raw_within(raw, options, budget)?;
    // A write works out what a file's reader would have kept.
    model.changed = true;
    let handles = Writer::new(&model, &crate::JsonOptions::default());
    let mut held = HashMap::with_capacity(r.labels.len());
    for (label, (place, _)) in &r.labels {
        if let Some(handle) = handles.handle_text(*place) {
            held.insert((*label).to_string(), handle);
        }
    }
    if model.raw.layers.is_empty() {
        held.entry("layer:0".into())
            .or_insert_with(|| "layer:0".into());
    }
    budget.check()?;
    Ok(Loaded::new(model, notes, held))
}

/// For tests: `json`, which holds no carried section, with one of `packed`,
/// sealed as this build seals the values of this document; `None` for a text
/// whose labels are not read within `options`. The bytes need not be packed
/// values: what a load does with them is what is tested.
#[cfg(feature = "unstable")]
pub fn document_with_section(json: &str, packed: &[u8], options: &ReadOptions) -> Option<String> {
    let budget = &options.budget();
    scan(json, budget).ok()?;
    let root: Json = serde_json::from_str(json).ok()?;
    let labels = Labels::document(root.as_object()?, budget).ok()?;
    let section = crate::json_section::sealed_for(&labels.roster, packed);
    let section = crate::features::base64(&section);
    let (before, members) = json.split_once('{')?;
    Some(format!("{before}{{\"carried\":\"{section}\",{members}"))
}

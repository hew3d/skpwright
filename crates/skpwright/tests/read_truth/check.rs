//! One file being compared: the matching by content and what it has found.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};

use serde_json::Value;
use skpwright::{
    CurveId, DefinitionId, DefinitionKind, Entities, EntityId, LayerId, MaterialId, Model,
    Transform,
};

use crate::load::num;

/// What a group of kinds does; see "How to add a kind".
pub struct Module {
    pub keys: fn() -> Vec<String>,
    pub index: fn(&mut Check),
    pub ref_key: fn(&Check, &str, &Value) -> Option<String>,
    pub compare: fn(&mut Check),
}

/// A property of a pair that differs.
pub struct Diff {
    pub property: String,
    pub dump: String,
    pub got: String,
}

pub struct Mismatch {
    pub file: String,
    pub container: String,
    pub key: String,
    pub property: String,
    pub dump: String,
    pub got: String,
}

impl Mismatch {
    pub fn line(&self) -> String {
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        let fields = [
            &self.file,
            &self.container,
            &self.key,
            &self.property,
            &self.dump,
            &self.got,
        ];
        let mut out = fields.map(|f| clean(f)).join("\t");
        out.push('\n');
        out
    }
}

/// The partners of the things that are referred to by name.
pub struct Names<I> {
    /// Each pair: the place in the dump's list, and the handle.
    pub pairs: Vec<(usize, I)>,
    /// The dump's name of a handle that has a partner.
    pub dump_name: HashMap<I, String>,
}

impl<I> Default for Names<I> {
    fn default() -> Self {
        Names {
            pairs: Vec::new(),
            dump_name: HashMap::new(),
        }
    }
}

impl<I: Copy + Eq + Hash + std::fmt::Debug> Names<I> {
    fn push(&mut self, at: usize, id: I, name: &str) {
        self.pairs.push((at, id));
        self.dump_name.insert(id, name.to_string());
    }

    /// The name a reference to `id` has in the dump.
    pub fn of(&self, id: I) -> String {
        match self.dump_name.get(&id) {
            Some(name) => name.clone(),
            None => format!("unpaired {id:?}"),
        }
    }
}

/// An entity list that both sides hold.
pub struct List<'a> {
    /// The definition's name in the dump; `None` for the model's own.
    pub within: Option<&'a str>,
    pub dump: &'a [Value],
    pub entities: Entities,
}

impl List<'_> {
    /// The dump's entities of a kind.
    pub fn of<'s>(&'s self, kind: &'s str) -> impl Iterator<Item = &'s Value> {
        self.dump.iter().filter(move |e| e["kind"] == kind)
    }
}

pub struct Check<'a> {
    /// `<dir>/<name>`.
    pub file: String,
    pub model: &'a Model,
    pub dump: &'a Value,
    /// The major number of the file's version label.
    pub major: u32,
    /// Whether the file is compared with the dump of another it was made
    /// from.
    pub converted: bool,
    pub materials: Names<MaterialId>,
    pub layers: Names<LayerId>,
    pub definitions: Names<DefinitionId>,
    /// The content reference of each entity, as `reference` writes it.
    pub refs: HashMap<EntityId, String>,
    /// The key of each of Skpwright's curves: those of its member edges.
    pub curve_keys: HashMap<CurveId, String>,
    /// The same key of each curve of the list being compared, by the curve
    /// as the dump writes it out on an edge.
    pub dump_curves: HashMap<String, String>,
    pub out: Vec<Mismatch>,
    /// The `<kind>.<key>` of everything that was compared against a value.
    pub seen: RefCell<BTreeSet<String>>,
    /// The loops aligned, and those that agree only backward.
    pub loops: Cell<(usize, usize)>,
    /// What went through pairing, by entity list and kind: how many of the
    /// dump's and of Skpwright's.
    settled: BTreeMap<(Option<String>, String), (usize, usize)>,
    modules: &'static [&'static Module],
}

pub fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// A content reference: what an entity of an entity list is referred to by.
pub fn reference(kind: &str, within: Option<&str>, key: &str) -> String {
    format!("{kind}@{}:{key}", within.unwrap_or_default())
}

pub type P = [i64; 3];

pub fn k6(x: f64) -> i64 {
    // A missing or null coordinate must not be the origin's.
    if x.is_nan() {
        return i64::MIN + 1;
    }
    (x * 1e6).round() as i64
}

pub fn key(p: [f64; 3]) -> P {
    p.map(k6)
}

/// A point of a dump.
pub fn point(value: &Value) -> [f64; 3] {
    std::array::from_fn(|i| num(&value[i]).unwrap_or(f64::NAN))
}

pub fn points(value: &Value) -> Vec<[f64; 3]> {
    items(value).iter().map(point).collect()
}

/// Rotation-invariant ring key (winding kept).
fn ring(pts: &[P]) -> Vec<P> {
    let n = pts.len();
    let start = |i: usize| (0..n).map(move |k| pts[(i + k) % n]);
    let low = pts.iter().min();
    (0..n)
        .filter(|&i| Some(&pts[i]) == low)
        .map(|i| start(i).collect::<Vec<_>>())
        .min()
        .unwrap_or_default()
}

/// A ring key that either direction gives.
pub fn loop_key(pts: &[[f64; 3]]) -> Vec<P> {
    let mut keys: Vec<P> = pts.iter().map(|&p| key(p)).collect();
    let one = ring(&keys);
    keys.reverse();
    one.min(ring(&keys))
}

pub fn edge_key(a: [f64; 3], b: [f64; 3]) -> String {
    let (a, b) = (key(a), key(b));
    format!("{:?}{:?}", a.min(b), a.max(b))
}

/// What a curve is matched by: the keys of its member edges.
pub fn curve_key(mut members: Vec<String>) -> String {
    members.sort();
    members.join(" ")
}

pub fn face_key(outer: &[[f64; 3]], holes: &[Vec<[f64; 3]>]) -> String {
    let mut inner: Vec<Vec<P>> = holes.iter().map(|h| loop_key(h)).collect();
    inner.sort();
    format!("{:?}{:?}", loop_key(outer), inner)
}

/// The name SketchUp shows for a stored material name: it reports
/// `Material<n>` where the file stores `*<n>`.
pub fn shown_name(name: &str) -> String {
    match name.strip_prefix('*') {
        Some(n) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => {
            format!("Material{n}")
        }
        _ => name.into(),
    }
}

/// The sixteen bytes of a GUID in the order SketchUp prints them: the getter
/// gives the stored ones, and the first three groups are little-endian. `None`
/// for a text that is not 32 hex digits.
fn printed_bytes(stored: &str) -> Option<u128> {
    if stored.len() != 32
        || !stored
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return None;
    }
    let mut bytes = u128::from_str_radix(stored, 16).ok()?.to_be_bytes();
    bytes[..4].reverse();
    bytes[4..6].reverse();
    bytes[6..8].reverse();
    Some(u128::from_be_bytes(bytes))
}

/// A model's or a definition's GUID as a dump writes it. A text that is no
/// GUID is left as it is, and so differs from any dump's.
pub fn dashed_guid(stored: &str) -> String {
    let Some(n) = printed_bytes(stored) else {
        return stored.into();
    };
    let h = format!("{n:032x}");
    let (a, b, c, d, e) = (&h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]);
    format!("{a}-{b}-{c}-{d}-{e}")
}

/// A group's or an instance's GUID as a dump writes it: the same number in
/// base 64, 22 digits.
pub fn short_guid(stored: &str) -> String {
    const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";
    let Some(n) = printed_bytes(stored) else {
        return stored.into();
    };
    (0..22)
        .rev()
        .map(|i| char::from(DIGITS[(n >> (6 * i)) as usize & 63]))
        .collect()
}

/// A transform's sixteen numbers in the dump's order: by columns.
pub fn matrix(t: Transform) -> Vec<f64> {
    let rows = t.to_matrix();
    let mut out: Vec<f64> = (0..16).map(|i| rows[i % 4][i / 4]).collect();
    // The matrix's corner is 1 whatever the stored weight is.
    out[15] = t.0[12];
    out
}

pub fn placement_key(definition: &str, numbers: &[f64]) -> String {
    let quantized: Vec<i64> = numbers.iter().map(|&x| k6(x)).collect();
    format!("{definition} {quantized:?}")
}

pub fn dump_numbers(value: &Value) -> Vec<f64> {
    items(value)
        .iter()
        .map(|v| num(v).unwrap_or(f64::NAN))
        .collect()
}

/// The pairs of two lists and what is left of each.
pub struct Paired<D, S> {
    pub matched: Vec<(String, D, S, Vec<Diff>)>,
    pub dump_only: Vec<(String, D)>,
    pub skp_only: Vec<(String, S)>,
}

/// Pair two keyed lists. Those that share a key are paired greedily by the
/// fewest differing properties.
pub fn pair<D: Copy, S: Copy>(
    dump: Vec<(String, D)>,
    skp: Vec<(String, S)>,
    mut diff: impl FnMut(D, S) -> Vec<Diff>,
) -> Paired<D, S> {
    let mut buckets: BTreeMap<String, (Vec<D>, Vec<S>)> = BTreeMap::new();
    for (k, d) in dump {
        buckets.entry(k).or_default().0.push(d);
    }
    for (k, s) in skp {
        buckets.entry(k).or_default().1.push(s);
    }
    let mut out = Paired {
        matched: Vec::new(),
        dump_only: Vec::new(),
        skp_only: Vec::new(),
    };
    for (k, (ds, ss)) in buckets {
        let mut used = (vec![false; ds.len()], vec![false; ss.len()]);
        // Partners that agree in everything first, so that a large bucket
        // of like entities is not scored in full.
        let mut rest = Vec::new();
        for (i, &d) in ds.iter().enumerate() {
            for (j, &s) in ss.iter().enumerate() {
                if used.1[j] {
                    continue;
                }
                let diffs = diff(d, s);
                if diffs.is_empty() {
                    used.0[i] = true;
                    used.1[j] = true;
                    out.matched.push((k.clone(), d, s, diffs));
                    break;
                }
                rest.push((diffs.len(), i, j, diffs));
            }
        }
        rest.sort_by_key(|r| (r.0, r.1, r.2));
        for (_, i, j, diffs) in rest {
            if !used.0[i] && !used.1[j] {
                used.0[i] = true;
                used.1[j] = true;
                out.matched.push((k.clone(), ds[i], ss[j], diffs));
            }
        }
        for (i, &d) in ds.iter().enumerate() {
            if !used.0[i] {
                out.dump_only.push((k.clone(), d));
            }
        }
        for (j, &s) in ss.iter().enumerate() {
            if !used.1[j] {
                out.skp_only.push((k.clone(), s));
            }
        }
    }
    out
}

/// Pair by name, by position among the same-named; what is left pairs by
/// position, and its name is then reported as a property.
fn by_name<I: Copy>(dump: &[&str], skp: &[(I, &str)]) -> Vec<(usize, I)> {
    let mut used = vec![false; skp.len()];
    let mut partner: Vec<Option<I>> = vec![None; dump.len()];
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    for (j, (_, name)) in skp.iter().enumerate().rev() {
        places.entry(name).or_default().push(j);
    }
    for (i, name) in dump.iter().enumerate() {
        if let Some(j) = places.get_mut(name).and_then(Vec::pop) {
            used[j] = true;
            partner[i] = Some(skp[j].0);
        }
    }
    let mut left = (0..skp.len()).filter(|&j| !used[j]);
    for slot in partner.iter_mut().filter(|p| p.is_none()) {
        *slot = left.next().map(|j| skp[j].0);
    }
    partner
        .into_iter()
        .enumerate()
        .filter_map(|(i, id)| Some((i, id?)))
        .collect()
}

fn hash(value: &impl Hash) -> u64 {
    let mut state = DefaultHasher::new();
    value.hash(&mut state);
    state.finish()
}

/// The size of the symmetric difference of two sorted lists.
fn apart(a: &[String], b: &[String]) -> usize {
    let (mut i, mut j, mut n) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => (i, n) = (i + 1, n + 1),
            std::cmp::Ordering::Greater => (j, n) = (j + 1, n + 1),
            std::cmp::Ordering::Equal => (i, j) = (i + 1, j + 1),
        }
    }
    n + a.len() - i + b.len() - j
}

/// What a definition is matched by.
struct Shape {
    /// The keys of its edges and faces.
    content: u64,
    /// Everything else that tells definitions of one content apart.
    detail: Vec<String>,
}

impl<'a> Check<'a> {
    pub fn new(
        file: &str,
        model: &'a Model,
        dump: &'a Value,
        modules: &'static [&'static Module],
    ) -> Self {
        let major = model.version().trim_start_matches('{');
        let major = major.split('.').next().and_then(|m| m.parse().ok());
        Check {
            file: file.into(),
            converted: crate::load::converted(file),
            model,
            dump,
            major: major.unwrap_or_else(|| panic!("{file}: version {}", model.version())),
            materials: Names::default(),
            layers: Names::default(),
            definitions: Names::default(),
            refs: HashMap::new(),
            curve_keys: HashMap::new(),
            dump_curves: HashMap::new(),
            out: Vec::new(),
            seen: RefCell::default(),
            loops: Cell::default(),
            settled: BTreeMap::new(),
            modules,
        }
    }

    /// Record that `key` was compared, unless the dump holds no value: a
    /// null or an empty list proves nothing about a getter.
    pub fn note(&self, key: &str, dump: &Value) {
        if !dump.is_null() && dump.as_array().is_none_or(|a| !a.is_empty()) {
            self.seen.borrow_mut().insert(key.into());
        }
    }

    fn record(&mut self, list: Option<&str>, kind: &str, dump: usize, skp: usize) {
        let at = (list.map(String::from), kind.to_string());
        let entry = self.settled.entry(at).or_default();
        entry.0 += dump;
        entry.1 += skp;
    }

    /// Report every kind, on either side, that did not go through pairing
    /// in full. No dump holds a vertex: `edge.start` and `edge.end` are the
    /// check of those.
    pub fn guard(&mut self) {
        let model = self.model;
        let mut expected: BTreeMap<(Option<String>, String), (usize, usize)> = BTreeMap::new();
        let mut expect = |list: Option<&str>, kind: &str, dump: usize, skp: usize| {
            let at = (list.map(String::from), kind.to_string());
            let entry = expected.entry(at).or_default();
            entry.0 += dump;
            entry.1 += skp;
        };
        for (kind, skp) in [
            (
                "material",
                model.materials().count() - self.image_materials().len(),
            ),
            ("layer", model.layers().count()),
            ("definition", model.definitions().count()),
            ("style", model.styles().count()),
            ("scene", model.scenes().count()),
        ] {
            let dump = items(&self.dump[format!("{kind}s")]).len();
            expect(None, kind, dump, skp);
        }
        for list in self.lists() {
            let (within, e) = (list.within, list.entities);
            let mut curves = BTreeSet::new();
            for entity in list.dump {
                let kind = match text(&entity["kind"]) {
                    "group" => "instance",
                    kind => kind,
                };
                expect(within, kind, 1, 0);
                if entity["curve"].is_object() {
                    curves.insert(entity["curve"].to_string());
                }
            }
            expect(within, "curve", curves.len(), 0);
            for (kind, skp) in [
                ("edge", model.edges(e).count()),
                ("face", model.faces(e).count()),
                ("curve", model.curves(e).count()),
                ("instance", model.instances(e).count()),
                ("image", model.images(e).count()),
                ("text", model.texts(e).count()),
                ("dimension", model.dimensions(e).count()),
                ("radial_dimension", model.radial_dimensions(e).count()),
                ("section_plane", model.section_planes(e).count()),
                ("guide", model.guides(e).count()),
                ("guide_point", model.guide_points(e).count()),
                ("polyline", model.polylines(e).count()),
            ] {
                expect(within, kind, 0, skp);
            }
        }
        for (at, want) in expected {
            let got = self.settled.get(&at).copied().unwrap_or_default();
            if want != got {
                let diff = Diff {
                    property: format!("{}.(unhandled)", at.1),
                    dump: format!("{} in the dump, {} read", want.0, want.1),
                    got: format!("{} and {} paired or reported", got.0, got.1),
                };
                self.report(at.0.as_deref(), &at.1, vec![diff]);
            }
        }
    }

    pub fn ids_compared(&self) -> bool {
        (self.file.starts_with("2017/") || self.file.starts_with("pairs/make2017/"))
            && !crate::DUPLICATE_IDS.contains(&self.file.as_str())
    }

    /// The key of what a dump value refers to: a name, a reference object
    /// or a curve written out on an edge of the list being compared.
    pub fn dump_ref(&self, value: &Value) -> Option<String> {
        if let Some(name) = value.as_str() {
            return Some(name.into());
        }
        if value.is_null() {
            return None;
        }
        if value.get("first_edge").is_some() {
            return self.dump_curves.get(&value.to_string()).cloned();
        }
        let kind = text(&value["kind"]);
        let key = self
            .modules
            .iter()
            .find_map(|m| (m.ref_key)(self, kind, value));
        Some(match key {
            Some(key) => reference(kind, value["within"].as_str(), &key),
            None => format!("unknown reference {value}"),
        })
    }

    /// A kind paired outside `settle`: how many each side holds.
    pub fn paired_by_name(&mut self, kind: &str, dump: usize, skp: usize) {
        self.record(None, kind, dump, skp);
    }

    pub fn report(&mut self, list: Option<&str>, key: &str, diffs: Vec<Diff>) {
        for d in diffs {
            self.out.push(Mismatch {
                file: self.file.clone(),
                container: list.unwrap_or("root").into(),
                key: key.into(),
                property: d.property,
                dump: d.dump,
                got: d.got,
            });
        }
    }

    /// Report a pairing: the differences, and what has no partner.
    pub fn settle<D, S>(&mut self, list: Option<&str>, kind: &str, paired: Paired<D, S>) {
        let matched = paired.matched.len();
        let (dump, skp) = (paired.dump_only.len(), paired.skp_only.len());
        self.record(list, kind, matched + dump, matched + skp);
        if matched > 0 {
            self.seen.borrow_mut().insert(format!("{kind}.kind"));
        }
        for (key, _, _, diffs) in paired.matched {
            self.report(list, &key, diffs);
        }
        for (key, _) in paired.dump_only {
            self.unpaired(list, kind, &key, true);
        }
        for (key, _) in paired.skp_only {
            self.unpaired(list, kind, &key, false);
        }
    }

    pub fn unpaired(&mut self, list: Option<&str>, kind: &str, key: &str, in_dump: bool) {
        let (dump, got) = if in_dump {
            ("present", "absent")
        } else {
            ("absent", "present")
        };
        let diff = Diff {
            property: format!("{kind}.(unpaired)"),
            dump: dump.into(),
            got: got.into(),
        };
        self.report(list, key, vec![diff]);
    }

    /// The model's own entity list and that of every paired definition.
    pub fn lists(&self) -> Vec<List<'a>> {
        let dump: &'a Value = self.dump;
        let mut out = vec![List {
            within: None,
            dump: items(&dump["entities"]),
            entities: Entities::Root,
        }];
        for &(at, id) in &self.definitions.pairs {
            let definition = &dump["definitions"][at];
            out.push(List {
                within: definition["name"].as_str(),
                dump: items(&definition["entities"]),
                entities: Entities::Definition(id),
            });
        }
        out
    }

    /// Pair what is referred to by name: materials, layers, definitions.
    pub fn pair_names(&mut self) {
        self.pair_materials_and_layers();
        self.pair_definitions();
    }

    fn pair_materials_and_layers(&mut self) {
        let (model, dump) = (self.model, self.dump);
        let names = |list: &str| -> Vec<&'a str> {
            items(&self.dump[list])
                .iter()
                .map(|x| text(&x["name"]))
                .collect()
        };
        let images = self.image_materials();
        for &id in &images {
            let name = shown_name(model.material(id).unwrap().name());
            self.materials.dump_name.insert(id, name);
        }
        let shown: Vec<(MaterialId, String)> = model
            .materials()
            .filter(|id| !images.contains(id))
            .map(|id| (id, shown_name(model.material(id).unwrap().name())))
            .collect();
        let skp: Vec<(MaterialId, &str)> = shown.iter().map(|(id, n)| (*id, n.as_str())).collect();
        self.record(None, "material", names("materials").len(), skp.len());
        let materials = by_name(&names("materials"), &skp);
        for &(at, id) in &materials {
            self.materials
                .push(at, id, text(&dump["materials"][at]["name"]));
        }
        self.leftovers(
            "material",
            &names("materials"),
            &skp,
            &self.materials.pairs.clone(),
        );
        let skp: Vec<(LayerId, &str)> = model
            .layers()
            .map(|id| (id, model.layer(id).unwrap().name()))
            .collect();
        self.record(None, "layer", names("layers").len(), skp.len());
        let layers = by_name(&names("layers"), &skp);
        for &(at, id) in &layers {
            self.layers.push(at, id, text(&dump["layers"][at]["name"]));
        }
        self.leftovers("layer", &names("layers"), &skp, &self.layers.pairs.clone());
    }

    /// The materials of the faces inside image definitions. SketchUp leaves
    /// them out of the model's list, so they pair with nothing and a face
    /// refers to one by its name.
    fn image_materials(&self) -> Vec<MaterialId> {
        let model = self.model;
        let mut out = Vec::new();
        for id in model.definitions() {
            if model.definition(id).unwrap().kind() != DefinitionKind::Image {
                continue;
            }
            for face in model.faces(Entities::Definition(id)) {
                let face = model.face(face).unwrap();
                for m in [face.front_material(), face.back_material()] {
                    out.extend(m.filter(|m| !out.contains(m)));
                }
            }
        }
        out
    }

    fn leftovers<I: Copy + PartialEq>(
        &mut self,
        kind: &str,
        dump: &[&str],
        skp: &[(I, &str)],
        pairs: &[(usize, I)],
    ) {
        for (i, name) in dump.iter().enumerate() {
            if !pairs.iter().any(|p| p.0 == i) {
                self.unpaired(None, kind, name, true);
            }
        }
        for (id, name) in skp {
            if !pairs.iter().any(|p| p.1 == *id) {
                self.unpaired(None, kind, name, false);
            }
        }
    }

    /// A component matches by its name where that is unique on both sides;
    /// every other definition by its content.
    fn pair_definitions(&mut self) {
        let dump: &'a Value = self.dump;
        let model = self.model;
        let defs = items(&dump["definitions"]);
        let ids: Vec<DefinitionId> = model.definitions().collect();
        self.record(None, "definition", defs.len(), ids.len());
        let mut dump_count: HashMap<&str, usize> = HashMap::new();
        for d in defs {
            *dump_count.entry(text(&d["name"])).or_default() += 1;
        }
        let mut skp_names: HashMap<&str, Vec<DefinitionId>> = HashMap::new();
        for &id in &ids {
            let name = model.definition(id).unwrap().name();
            skp_names.entry(name).or_default().push(id);
        }
        let mut pairs: Vec<(usize, DefinitionId)> = Vec::new();
        for (at, d) in defs.iter().enumerate() {
            let name = text(&d["name"]);
            if d["kind"] != "component" || name.is_empty() || dump_count[name] != 1 {
                continue;
            }
            if let Some([id]) = skp_names.get(name).map(Vec::as_slice) {
                if model.definition(*id).unwrap().kind() == DefinitionKind::Component {
                    pairs.push((at, *id));
                }
            }
        }
        let dump_shapes = self.dump_shapes();
        let skp_shapes = self.skp_shapes(&ids);
        let dump_left: Vec<(String, usize)> = (0..defs.len())
            .filter(|at| !pairs.iter().any(|p| p.0 == *at))
            .map(|at| (dump_shapes[at].content.to_string(), at))
            .collect();
        let skp_left: Vec<(String, DefinitionId)> = ids
            .iter()
            .filter(|id| !pairs.iter().any(|p| p.1 == **id))
            .map(|&id| (skp_shapes[&id].content.to_string(), id))
            .collect();
        // One entry per difference, so that the fewest wins.
        let found = pair(dump_left, skp_left, |at, id| {
            let n = apart(&dump_shapes[at].detail, &skp_shapes[&id].detail);
            (0..n)
                .map(|_| Diff {
                    property: String::new(),
                    dump: String::new(),
                    got: String::new(),
                })
                .collect()
        });
        pairs.extend(found.matched.iter().map(|m| (m.1, m.2)));
        for (_, at) in found.dump_only {
            self.unpaired(None, "definition", text(&defs[at]["name"]), true);
        }
        for (_, id) in found.skp_only {
            let name = model.definition(id).unwrap().name();
            self.unpaired(None, "definition", name, false);
        }
        pairs.sort_by_key(|p| p.0);
        for (at, id) in pairs {
            self.definitions.push(at, id, text(&defs[at]["name"]));
        }
    }

    fn dump_shapes(&self) -> Vec<Shape> {
        let defs = items(&self.dump["definitions"]);
        let by_name: HashMap<&str, usize> = defs
            .iter()
            .enumerate()
            .map(|(i, d)| (text(&d["name"]), i))
            .collect();
        let content = |list: &[Value]| {
            let mut keys = Vec::new();
            for e in list {
                if e["kind"] == "edge" {
                    keys.push(edge_key(point(&e["start"]), point(&e["end"])));
                } else if e["kind"] == "face" {
                    let holes: Vec<_> = items(&e["holes"])
                        .iter()
                        .map(|h| points(&h["points"]))
                        .collect();
                    keys.push(face_key(&points(&e["outer"]["points"]), &holes));
                }
            }
            keys.sort();
            hash(&keys)
        };
        let mut shapes: Vec<Shape> = defs
            .iter()
            .map(|d| Shape {
                content: content(items(&d["entities"])),
                detail: vec![
                    format!("k {}", text(&d["kind"])),
                    format!("g {}", text(&d["guid"])),
                    format!("d {}", text(&d["description"])),
                ],
            })
            .collect();
        let lists = std::iter::once((content(items(&self.dump["entities"])), None))
            .chain((0..defs.len()).map(|i| (shapes[i].content, Some(i))))
            .collect::<Vec<_>>();
        for (container, owner) in lists {
            let list = match owner {
                Some(i) => items(&defs[i]["entities"]),
                None => items(&self.dump["entities"]),
            };
            for e in list {
                let attributes = format!(
                    "{}|{}|{}|{}",
                    text(&e["layer"]),
                    e["hidden"],
                    text(&e["material"]),
                    text(&e["name"]),
                );
                let line = match text(&e["kind"]) {
                    "edge" => format!(
                        "e {}{}|{attributes}|{}{}",
                        k6(num(&e["start"][0]).unwrap_or(0.0)),
                        edge_key(point(&e["start"]), point(&e["end"])),
                        e["soft"],
                        e["smooth"]
                    ),
                    "face" => format!(
                        "f {}|{}|{}|{}|{}",
                        face_key(&points(&e["outer"]["points"]), &[]),
                        text(&e["front_material"]),
                        text(&e["back_material"]),
                        text(&e["layer"]),
                        e["hidden"],
                    ),
                    "group" | "instance" | "image" => {
                        let Some(&child) = by_name.get(text(&e["definition"])) else {
                            continue;
                        };
                        let place = placement_key("", &dump_numbers(&e["transform"]));
                        let below = shapes[child].content;
                        shapes[child]
                            .detail
                            .push(format!("p {container} {place} {attributes}"));
                        format!("c {below} {place} {attributes}")
                    }
                    _ => continue,
                };
                if let Some(i) = owner {
                    shapes[i].detail.push(line);
                }
            }
        }
        for s in &mut shapes {
            s.detail.sort();
        }
        shapes
    }

    fn skp_shapes(&self, ids: &[DefinitionId]) -> HashMap<DefinitionId, Shape> {
        let model = self.model;
        let content = |within: Entities| {
            let mut keys = Vec::new();
            for id in model.edges(within) {
                let [a, b] = model.edge(id).unwrap().ends();
                keys.push(edge_key(model.point(a).unwrap(), model.point(b).unwrap()));
            }
            for id in model.faces(within) {
                let f = model.face(id).unwrap();
                let holes: Vec<Vec<_>> = f.holes().map(|h| h.points().collect()).collect();
                let outer: Vec<_> = f.outer().points().collect();
                keys.push(face_key(&outer, &holes));
            }
            keys.sort();
            hash(&keys)
        };
        let mut shapes: HashMap<DefinitionId, Shape> = ids
            .iter()
            .map(|&id| {
                let d = model.definition(id).unwrap();
                let kind = match d.kind() {
                    DefinitionKind::Component => "component",
                    DefinitionKind::Group => "group",
                    DefinitionKind::Image => "image",
                };
                let shape = Shape {
                    content: content(Entities::Definition(id)),
                    detail: vec![
                        format!("k {kind}"),
                        format!("g {}", dashed_guid(d.guid())),
                        format!("d {}", d.description()),
                    ],
                };
                (id, shape)
            })
            .collect();
        let material = |m: Option<MaterialId>| m.map(|m| self.materials.of(m)).unwrap_or_default();
        let lists = std::iter::once(None).chain(ids.iter().copied().map(Some));
        for owner in lists {
            let within = owner.map_or(Entities::Root, Entities::Definition);
            let container = owner.map_or_else(|| content(within), |id| shapes[&id].content);
            let mut lines = Vec::new();
            for id in model.edges(within) {
                let e = model.edge(id).unwrap();
                let [a, b] = e.ends().map(|v| model.point(v).unwrap());
                lines.push(format!(
                    "e {}{}|{}|{}|{}||{}{}",
                    k6(a[0]),
                    edge_key(a, b),
                    self.layers.of(e.layer()),
                    e.hidden(),
                    material(e.material()),
                    e.soft(),
                    e.smooth()
                ));
            }
            for id in model.faces(within) {
                let f = model.face(id).unwrap();
                let outer: Vec<_> = f.outer().points().collect();
                lines.push(format!(
                    "f {}|{}|{}|{}|{}",
                    face_key(&outer, &[]),
                    material(f.front_material()),
                    material(f.back_material()),
                    self.layers.of(f.layer()),
                    f.hidden(),
                ));
            }
            let mut children = Vec::new();
            for id in model.instances(within) {
                let i = model.instance(id).unwrap();
                let attributes = format!(
                    "{}|{}|{}|{}",
                    self.layers.of(i.layer()),
                    i.hidden(),
                    material(i.material()),
                    i.name(),
                );
                children.push((i.definition(), i.transform(), attributes));
            }
            for id in model.images(within) {
                let i = model.image(id).unwrap();
                let attributes = format!(
                    "{}|{}|{}|",
                    self.layers.of(i.layer()),
                    i.hidden(),
                    material(i.material()),
                );
                children.push((i.definition(), i.transform(), attributes));
            }
            for (child, transform, attributes) in children {
                let Some(shape) = child.and_then(|c| shapes.get_mut(&c)) else {
                    continue;
                };
                let place = placement_key("", &matrix(transform));
                shape
                    .detail
                    .push(format!("p {container} {place} {attributes}"));
                lines.push(format!("c {} {place} {attributes}", shape.content));
            }
            if let Some(id) = owner {
                shapes.get_mut(&id).unwrap().detail.extend(lines);
            }
        }
        for s in shapes.values_mut() {
            s.detail.sort();
        }
        shapes
    }
}

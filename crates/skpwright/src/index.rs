//! The raw model a [`Model`](crate::Model) holds, with the lookups the
//! accessors need over it.
//!
//! Each lookup is built when first asked for, from the raw lists alone:
//! positions in them, no handles. Mutable access to the raw model drops them
//! all, so none can go stale; a plain read builds none. The calls of [`Held`]
//! that give mutable access and keep some say what may be changed through
//! them, and drop every lookup that such a change bears on.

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

use std::collections::{HashMap, HashSet};
use std::ops::{Deref, DerefMut};
use std::sync::OnceLock;

use crate::tables::folders;
use crate::{Attributes, LayerFolder, Owner, RawModel};

/// What a position in a raw list is a position of. The order is the one the
/// entity with an id is looked for in, vertices apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Kind {
    Curve,
    Edge,
    Face,
    Instance,
    Image,
    Guide,
    GuidePoint,
    Polyline,
    SectionPlane,
    Text,
    Dimension,
    RadialDimension,
    Vertex,
}

/// Every kind but the vertex, in order.
pub(crate) const NOT_VERTICES: [Kind; 12] = [
    Kind::Curve,
    Kind::Edge,
    Kind::Face,
    Kind::Instance,
    Kind::Image,
    Kind::Guide,
    Kind::GuidePoint,
    Kind::Polyline,
    Kind::SectionPlane,
    Kind::Text,
    Kind::Dimension,
    Kind::RadialDimension,
];

impl Kind {
    /// Whether the entry is in a model-level annotation list, not in a run.
    pub(crate) fn is_annotation(self) -> bool {
        matches!(
            self,
            Kind::Guide | Kind::Text | Kind::Dimension | Kind::RadialDimension
        )
    }
}

/// An entry of a raw list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Place {
    pub(crate) kind: Kind,
    /// The position of the run that holds it; for an annotation its
    /// `def_index`.
    pub(crate) list: Option<usize>,
    pub(crate) position: usize,
}

/// Which definition and which run a map index names: the first of each.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Maps {
    pub(crate) definition: HashMap<usize, usize>,
    pub(crate) run: HashMap<usize, usize>,
}

/// The annotations of each `def_index`, and the first with each id.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Annotations {
    held: HashMap<(Kind, Option<usize>), Vec<usize>>,
    first: HashMap<(Kind, Option<usize>, u32), usize>,
}

impl Annotations {
    /// The positions of a list's entries with a `def_index`, in order.
    pub(crate) fn of(&self, kind: Kind, def_index: Option<usize>) -> &[usize] {
        self.held.get(&(kind, def_index)).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn first(&self, kind: Kind, def_index: Option<usize>, pid: u32) -> Option<usize> {
        self.first.get(&(kind, def_index, pid)).copied()
    }
}

/// The lists of `(position, value)` pairs that are looked up by position.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Keyed {
    MaterialPbr,
    MaterialHatch,
    InstanceHatch,
    LayerLineStyle,
    LayerPageBehavior,
    ScenePage,
    SceneEnvironment,
}

/// The number of [`Keyed`] lists.
const KEYED: usize = 7;

#[derive(Debug, Clone, PartialEq)]
struct Folder {
    /// The position of the folder that holds this one.
    parent: Option<usize>,
    /// Its place in the list that holds it.
    nth: usize,
    /// The positions of the folders directly in it.
    children: Vec<usize>,
}

/// The layer folder tree, by position in its pre-order.
#[derive(Debug, Clone, Default, PartialEq)]
struct Folders {
    held: Vec<Folder>,
    /// The first folder that lists a layer, by the layer's position.
    of_layer: HashMap<usize, usize>,
}

#[derive(Debug, Clone, Default)]
struct Run {
    /// By curve position, the positions of its edges.
    curve_edges: OnceLock<Vec<Vec<usize>>>,
    /// The position of the first entry of a kind with an id.
    first: OnceLock<HashMap<(Kind, u32), usize>>,
    /// The front material slot of the first face that has one.
    painted: OnceLock<Option<u16>>,
}

#[derive(Debug, Clone, Default)]
struct Index {
    maps: OnceLock<Maps>,
    dictionaries: OnceLock<HashMap<Owner, Vec<usize>>>,
    annotations: OnceLock<Annotations>,
    runs: OnceLock<Vec<Run>>,
    by_pid: OnceLock<HashMap<u32, Vec<Place>>>,
    /// The entry a shared persistent id names.
    named: OnceLock<HashMap<u32, Place>>,
    material_slots: OnceLock<HashMap<u16, usize>>,
    layer_slots: OnceLock<HashMap<u16, usize>>,
    /// The first slot of each material and each layer, by position; for a
    /// layer the first but 0.
    slots_of: OnceLock<[HashMap<usize, u16>; 2]>,
    keyed: [OnceLock<HashMap<usize, usize>>; KEYED],
    styles: OnceLock<HashMap<String, usize>>,
    folders: OnceLock<Folders>,
    placements: OnceLock<HashMap<usize, Vec<(usize, usize)>>>,
    /// The materials on faces of image definitions, by position.
    image_paint: OnceLock<HashSet<usize>>,
}

/// The first value of each key.
fn firsts<K: std::hash::Hash + Eq, V>(pairs: impl Iterator<Item = (K, V)>) -> HashMap<K, V> {
    let mut out = HashMap::new();
    for (key, value) in pairs {
        out.entry(key).or_insert(value);
    }
    out
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Held {
    raw: RawModel,
    index: Index,
}

impl Deref for Held {
    type Target = RawModel;

    fn deref(&self) -> &RawModel {
        &self.raw
    }
}

impl DerefMut for Held {
    fn deref_mut(&mut self) -> &mut RawModel {
        self.index = Index::default();
        &mut self.raw
    }
}

impl Held {
    pub(crate) fn new(raw: RawModel) -> Held {
        Held {
            raw,
            index: Index::default(),
        }
    }

    pub(crate) fn into_inner(self) -> RawModel {
        self.raw
    }

    /// The raw model, to change what it carries and nothing else. No lookup
    /// is made from a carried value, so all are kept.
    pub(crate) fn changing_carried(&mut self) -> &mut RawModel {
        &mut self.raw
    }

    /// Give an owner that has no dictionaries its own, keeping every
    /// lookup, the one by owner brought up to date: building dictionaries
    /// on many owners stays linear.
    pub(crate) fn append_dictionaries(&mut self, entry: Attributes) {
        let at = self.raw.dictionaries.len();
        if let Some(held) = self.index.dictionaries.get_mut() {
            held.entry(entry.owner).or_default().push(at);
        }
        self.raw.dictionaries.push(entry);
    }

    /// The raw model, to add an entity to the run at `run`, or an annotation
    /// with none, or to give one of either another id. What is there keeps
    /// its place, but for the rows of the placements.
    ///
    /// The lookups by id go, with those of the run and of its placements.
    /// Those of what an entity names stay, so that adding entities and
    /// painting them, or giving them dictionaries, in turn stays linear.
    pub(crate) fn adding(&mut self, run: Option<usize>) -> &mut RawModel {
        self.index.annotations = OnceLock::new();
        self.index.by_pid = OnceLock::new();
        self.index.named = OnceLock::new();
        self.index.placements = OnceLock::new();
        self.index.image_paint = OnceLock::new();
        if let Some(cell) = self.index.keyed.get_mut(Keyed::InstanceHatch as usize) {
            *cell = OnceLock::new();
        }
        let runs = self.index.runs.get_mut();
        if let Some(held) = runs.zip(run).and_then(|(runs, at)| runs.get_mut(at)) {
            *held = Run::default();
        }
        &mut self.raw
    }

    /// The raw model, to add a definition, its link or a run at the end of
    /// their lists, a link where its key belongs.
    pub(crate) fn adding_definitions(&mut self) -> &mut RawModel {
        self.index.maps = OnceLock::new();
        self.index.runs = OnceLock::new();
        self.adding(None)
    }

    /// The raw model, to change names only: the lookups of the placements
    /// are kept.
    pub(crate) fn keeping_placements(&mut self) -> &mut RawModel {
        let maps = std::mem::take(&mut self.index.maps);
        let placements = std::mem::take(&mut self.index.placements);
        self.index = Index {
            maps,
            placements,
            ..Default::default()
        };
        &mut self.raw
    }

    /// The raw model, to change fields of an entry of its lists that no
    /// lookup holds: anything but an id, a `def_index` or map index, a link,
    /// an owner, a style's name, the curve of an edge and the lists of
    /// `features`. `run` is the position of the entry's run, none for an
    /// entry of a list of the model's.
    ///
    /// Four lookups hold more of an entry and are dropped: the placements
    /// of each definition, the entry a shared id names, which goes by the
    /// order the definitions are written in, the paint of the run and the
    /// materials of the images.
    pub(crate) fn changing_fields(&mut self, run: Option<usize>) -> &mut RawModel {
        self.index.placements = OnceLock::new();
        self.index.named = OnceLock::new();
        self.index.image_paint = OnceLock::new();
        let runs = self.index.runs.get_mut();
        if let Some(held) = runs.zip(run).and_then(|(runs, at)| runs.get_mut(at)) {
            held.painted = OnceLock::new();
        }
        &mut self.raw
    }

    pub(crate) fn maps(&self) -> &Maps {
        self.index.maps.get_or_init(|| {
            let mut maps = Maps::default();
            for (at, d) in self.raw.definitions.iter().enumerate() {
                if let Some(map) = d.map_index {
                    maps.definition.entry(map).or_insert(at);
                }
            }
            for (at, run) in self.raw.geometry.iter().enumerate() {
                if let Some(map) = run.def_index {
                    maps.run.entry(map).or_insert(at);
                }
            }
            maps
        })
    }

    /// The positions in `dictionaries` of an owner's entries, in order.
    pub(crate) fn dictionaries_of(&self, owner: Owner) -> &[usize] {
        let by_owner = self.index.dictionaries.get_or_init(|| {
            let mut out: HashMap<Owner, Vec<usize>> = HashMap::new();
            for (at, a) in self.raw.dictionaries.iter().enumerate() {
                out.entry(a.owner).or_default().push(at);
            }
            out
        });
        by_owner.get(&owner).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn annotations(&self) -> &Annotations {
        self.index.annotations.get_or_init(|| {
            let mut out = Annotations::default();
            for (place, pid) in annotation_entries(&self.raw) {
                let (kind, list, at) = (place.kind, place.list, place.position);
                out.held.entry((kind, list)).or_default().push(at);
                out.first.entry((kind, list, pid)).or_insert(at);
            }
            out
        })
    }

    fn run_index(&self, run: usize) -> Option<&Run> {
        let runs = self.index.runs.get_or_init(|| {
            let mut out = Vec::new();
            out.resize_with(self.raw.geometry.len(), Run::default);
            out
        });
        runs.get(run)
    }

    /// The positions of the edges of a curve of a run, in order.
    pub(crate) fn curve_edges(&self, run: usize, curve: usize) -> &[usize] {
        let (Some(index), Some(held)) = (self.run_index(run), self.raw.geometry.get(run)) else {
            return &[];
        };
        let edges = index.curve_edges.get_or_init(|| {
            let mut out = vec![Vec::new(); held.curves.len()];
            for (at, e) in held.mesh.edges.iter().enumerate() {
                if let Some(list) = e.curve.and_then(|c| out.get_mut(c as usize)) {
                    list.push(at);
                }
            }
            out
        });
        edges.get(curve).map_or(&[], Vec::as_slice)
    }

    /// The front material slot of the first face of a run that has one.
    pub(crate) fn painted(&self, run: usize) -> Option<u16> {
        let index = self.run_index(run)?;
        let held = self.raw.geometry.get(run)?;
        *index
            .painted
            .get_or_init(|| held.mesh.faces.iter().find_map(|f| f.front_material))
    }

    /// The positions of the materials on faces of image definitions, as
    /// `build` finds them; the model's tables tell which run is whose.
    pub(crate) fn image_paint(&self, build: impl FnOnce() -> HashSet<usize>) -> &HashSet<usize> {
        self.index.image_paint.get_or_init(build)
    }

    /// The position in `materials` that the first link of a slot gives.
    pub(crate) fn material_slot(&self, slot: u16) -> Option<usize> {
        let held = &self.index.material_slots;
        let map = held.get_or_init(|| firsts(self.raw.material_links.iter().copied()));
        map.get(&slot).copied()
    }

    /// The position in `layers` that the first link of a slot gives.
    pub(crate) fn layer_slot(&self, slot: u16) -> Option<usize> {
        let held = &self.index.layer_slots;
        let map = held.get_or_init(|| firsts(self.raw.layer_links.iter().copied()));
        map.get(&slot).copied()
    }

    fn slots_of(&self) -> &[HashMap<usize, u16>; 2] {
        self.index.slots_of.get_or_init(|| {
            let materials = self.raw.material_links.iter();
            let layers = self.raw.layer_links.iter().filter(|l| l.0 != 0);
            [
                firsts(materials.map(|l| (l.1, l.0))),
                firsts(layers.map(|l| (l.1, l.0))),
            ]
        })
    }

    /// The first slot that names the material at a position.
    pub(crate) fn slot_of_material(&self, at: usize) -> Option<u16> {
        self.slots_of()[0].get(&at).copied()
    }

    /// The first slot but 0 that names the layer at a position.
    pub(crate) fn slot_of_layer(&self, at: usize) -> Option<u16> {
        self.slots_of()[1].get(&at).copied()
    }

    /// The position in a list of its first pair for `key`.
    pub(crate) fn keyed(&self, list: Keyed, key: usize) -> Option<usize> {
        fn of<V>(pairs: &[(usize, V)]) -> HashMap<usize, usize> {
            firsts(pairs.iter().enumerate().map(|(at, p)| (p.0, at)))
        }
        // bound: `keyed` holds one cell for each variant of `Keyed`.
        #[allow(clippy::indexing_slicing)]
        let cell = &self.index.keyed[list as usize];
        let map = cell.get_or_init(|| {
            let f = &self.raw.features;
            match list {
                Keyed::MaterialPbr => of(&f.material_pbr),
                Keyed::MaterialHatch => of(&f.material_hatch),
                Keyed::InstanceHatch => of(&f.instance_hatch),
                Keyed::LayerLineStyle => of(&f.layer_line_styles),
                Keyed::LayerPageBehavior => of(&f.layer_page_behavior),
                Keyed::ScenePage => of(&f.scene_pages),
                Keyed::SceneEnvironment => of(&f.scene_environment),
            }
        });
        map.get(&key).copied()
    }

    /// The position of the first style with a name.
    pub(crate) fn style_named(&self, name: &str) -> Option<usize> {
        let map = self.index.styles.get_or_init(|| {
            let styles = self.raw.styles.iter().enumerate();
            firsts(styles.map(|(at, s)| (s.name.clone(), at)))
        });
        map.get(name).copied()
    }

    fn folders(&self) -> &Folders {
        self.index.folders.get_or_init(|| {
            let mut out = Folders::default();
            let mut top = 0usize;
            for (at, (parent, folder)) in folders(&self.raw.features.layer_folders)
                .into_iter()
                .enumerate()
            {
                // bound: the list is in pre-order, so a parent is the
                // position of a folder already pushed, which has at least
                // the child just pushed.
                #[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
                let nth = match parent {
                    None => {
                        let nth = top;
                        top = nth.saturating_add(1);
                        nth
                    }
                    Some(p) => {
                        out.held[p].children.push(at);
                        out.held[p].children.len() - 1
                    }
                };
                out.held.push(Folder {
                    parent,
                    nth,
                    children: Vec::new(),
                });
                for &layer in &folder.layers {
                    out.of_layer.entry(layer).or_insert(at);
                }
            }
            out
        })
    }

    /// The number of layer folders.
    pub(crate) fn folder_count(&self) -> usize {
        self.folders().held.len()
    }

    /// The layer folder at a position of the pre-order, with the position of
    /// the folder that holds it. Takes time in the folder's depth.
    pub(crate) fn folder(&self, position: usize) -> Option<(Option<usize>, &LayerFolder)> {
        let held = &self.folders().held;
        let parent = held.get(position)?.parent;
        let mut path = Vec::new();
        let mut at = Some(position);
        while let Some(folder) = at.and_then(|at| held.get(at)) {
            path.push(folder.nth);
            at = folder.parent;
        }
        let mut list = &self.raw.features.layer_folders;
        let mut found = None;
        for &nth in path.iter().rev() {
            let folder = list.get(nth)?;
            list = &folder.folders;
            found = Some(folder);
        }
        Some((parent, found?))
    }

    /// The positions of the folders directly in the one at a position.
    pub(crate) fn folder_children(&self, position: usize) -> &[usize] {
        let held = self.folders().held.get(position);
        held.map_or(&[], |f| f.children.as_slice())
    }

    /// The position of the first folder that lists a layer.
    pub(crate) fn folder_of_layer(&self, layer: usize) -> Option<usize> {
        self.folders().of_layer.get(&layer).copied()
    }

    /// The runs and positions of the placements of each definition, by the
    /// definition's position, in run order.
    pub(crate) fn placements_of(&self, definition: usize) -> &[(usize, usize)] {
        let map = self.index.placements.get_or_init(|| {
            let links = &self.raw.definition_links;
            let mut out: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
            for (run, held) in self.raw.geometry.iter().enumerate() {
                for (position, p) in held.placed.iter().enumerate() {
                    let at = links.binary_search_by_key(&p.defref, |l| l.0).ok();
                    if let Some(link) = at.and_then(|at| links.get(at)) {
                        out.entry(link.1).or_default().push((run, position));
                    }
                }
            }
            out
        });
        map.get(&definition).map_or(&[], Vec::as_slice)
    }

    /// The entry a persistent id that several entries share names. `choose`
    /// picks one of each such set of entries.
    pub(crate) fn named_among(
        &self,
        pid: u32,
        choose: impl FnOnce(&HashMap<u32, Vec<Place>>) -> HashMap<u32, Place>,
    ) -> Option<Place> {
        let map = self.index.named.get_or_init(|| choose(self.by_pid()));
        map.get(&pid).copied()
    }

    /// The position of the first entry of a kind with an id in a run.
    pub(crate) fn first_in_run(&self, run: usize, kind: Kind, pid: u32) -> Option<usize> {
        let index = self.run_index(run)?;
        let held = self.raw.geometry.get(run)?;
        let first = index.first.get_or_init(|| {
            let mut out = HashMap::new();
            let vertices = held.mesh.vertex_pids.iter().enumerate();
            let vertices = vertices.map(|(at, &pid)| (Kind::Vertex, at, pid));
            for (kind, at, pid) in run_entries(held).chain(vertices) {
                out.entry((kind, pid)).or_insert(at);
            }
            out
        });
        first.get(&(kind, pid)).copied()
    }

    /// Every entry but the vertices that has an id, by the id.
    pub(crate) fn with_pid(&self, pid: u32) -> &[Place] {
        self.by_pid().get(&pid).map_or(&[], Vec::as_slice)
    }

    fn by_pid(&self) -> &HashMap<u32, Vec<Place>> {
        self.index.by_pid.get_or_init(|| {
            let mut out: HashMap<u32, Vec<Place>> = HashMap::new();
            let runs = self.raw.geometry.iter().enumerate();
            let entries = runs.flat_map(|(r, run)| {
                run_entries(run).map(move |(kind, position, pid)| {
                    let list = Some(r);
                    let place = Place {
                        kind,
                        list,
                        position,
                    };
                    (place, pid)
                })
            });
            for (place, pid) in entries.chain(annotation_entries(&self.raw)) {
                if pid != 0 {
                    out.entry(pid).or_default().push(place);
                }
            }
            out
        })
    }
}

/// The entries of a run's lists but its vertices: kind, position and id.
pub(crate) fn run_entries(
    run: &crate::GeometryRun,
) -> impl Iterator<Item = (Kind, usize, u32)> + '_ {
    macro_rules! of {
        ($list:expr, $kind:ident) => {
            $list
                .iter()
                .enumerate()
                .map(|(at, x)| (Kind::$kind, at, x.pid))
        };
    }
    of!(run.curves, Curve)
        .chain(of!(run.mesh.edges, Edge))
        .chain(of!(run.mesh.faces, Face))
        .chain(of!(run.placed, Instance))
        .chain(of!(run.images, Image))
        .chain(of!(run.guide_points, GuidePoint))
        .chain(of!(run.polylines, Polyline))
        .chain(of!(run.sections, SectionPlane))
}

/// The entries of the model-level annotation lists, with their ids.
pub(crate) fn annotation_entries(m: &RawModel) -> impl Iterator<Item = (Place, u32)> + '_ {
    macro_rules! of {
        ($list:ident, $kind:ident) => {
            m.$list.iter().enumerate().map(|(position, x)| {
                let place = Place {
                    kind: Kind::$kind,
                    list: x.def_index,
                    position,
                };
                (place, x.pid)
            })
        };
    }
    of!(guides, Guide)
        .chain(of!(texts, Text))
        .chain(of!(dimensions, Dimension))
        .chain(of!(radial_dimensions, RadialDimension))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;

    impl Held {
        /// Build every lookup.
        fn build_all(&self) {
            self.maps();
            self.dictionaries_of(Owner::Model);
            self.annotations();
            for run in 0..self.raw.geometry.len() {
                self.curve_edges(run, 0);
                self.first_in_run(run, Kind::Edge, 0);
                self.painted(run);
            }
            self.with_pid(0);
            self.named_among(0, |_| HashMap::new());
            self.material_slot(0);
            self.layer_slot(0);
            self.slots_of();
            for list in [
                Keyed::MaterialPbr,
                Keyed::MaterialHatch,
                Keyed::InstanceHatch,
                Keyed::LayerLineStyle,
                Keyed::LayerPageBehavior,
                Keyed::ScenePage,
                Keyed::SceneEnvironment,
            ] {
                self.keyed(list, 0);
            }
            self.style_named("");
            self.folders();
            self.placements_of(0);
        }

        /// Every lookup that was kept is the one built from the raw model as
        /// it is.
        fn check_kept(&self, what: &str) {
            let anew = Held::new(self.raw.clone());
            anew.build_all();
            let (held, anew) = (&self.index, &anew.index);
            macro_rules! same {
                ($($name:ident),+) => {$(
                    if held.$name.get().is_some() {
                        assert!(held.$name == anew.$name, "{what}: {}", stringify!($name));
                    }
                )+};
            }
            same!(
                maps,
                dictionaries,
                annotations,
                by_pid,
                material_slots,
                layer_slots
            );
            same!(slots_of, styles, folders, placements);
            for (at, (held, anew)) in held.keyed.iter().zip(&anew.keyed).enumerate() {
                assert!(held.get().is_none() || held == anew, "{what}: keyed {at}");
            }
            let (Some(held), Some(anew)) = (held.runs.get(), anew.runs.get()) else {
                return;
            };
            assert_eq!(held.len(), anew.len(), "{what}: runs");
            for (at, (held, anew)) in held.iter().zip(anew).enumerate() {
                let kept = |same: bool, built: bool, name: &str| {
                    assert!(same || !built, "{what}: {name} of run {at}");
                };
                let edges = held.curve_edges.get();
                kept(
                    held.curve_edges == anew.curve_edges,
                    edges.is_some(),
                    "edges",
                );
                kept(
                    held.first == anew.first,
                    held.first.get().is_some(),
                    "first",
                );
                kept(
                    held.painted == anew.painted,
                    held.painted.get().is_some(),
                    "paint",
                );
            }
        }
    }

    type Step = (&'static str, fn(&mut Model));

    /// A model with one of everything, in a definition and beside it.
    fn model() -> Model {
        let mut m = Model::new();
        let t = Transform::IDENTITY;
        for k in 0..3 {
            let color = Color::new(1, 2, 3, 255);
            m.add_material(&format!("m{k}"), color).unwrap();
            m.add_layer(&format!("l{k}")).unwrap();
            m.add_layer_folder("F", None).unwrap();
            m.add_style(&format!("s{k}"), Default::default()).unwrap();
            m.add_font(Default::default()).unwrap();
            m.add_definition("D", DefinitionKind::Component).unwrap();
        }
        let pattern = HatchPattern {
            name: "h".into(),
            ..Default::default()
        };
        let pattern = m.add_hatch_pattern(pattern).unwrap();
        let [d, e, _] = definitions(&m);
        for within in [Entities::Definition(d), Entities::Root] {
            for k in 0..2 {
                let x = 10.0 * f64::from(k);
                let ring = [[x, 0.0, 0.0], [x + 5.0, 0.0, 0.0], [x + 5.0, 5.0, 0.0]];
                let f = m.add_face(within, &ring, &[]).unwrap();
                m.set_attributes(f.into(), vec![Dictionary::new("d")])
                    .unwrap();
                m.add_guide_point(within, ring[0]).unwrap();
                m.add_section_plane(within, [0.0, 0.0, 1.0, x]).unwrap();
                m.add_image(within, b"\x89PNG\r\n\x1a\n".to_vec(), [1.0; 2], t)
                    .unwrap();
                m.add_guide(within, ring[0], ring[1], Default::default())
                    .unwrap();
                let i = m.add_instance(within, e, t).unwrap();
                m.instance_mut(i).unwrap().set_hatch(Some(pattern)).unwrap();
                let at = || Anchor::Point(ring[0]);
                m.add_text(within, "t", at(), Default::default()).unwrap();
                m.add_dimension(within, at(), at(), Default::default())
                    .unwrap();
            }
            let edges: Vec<EdgeId> = m.edges(within).take(3).collect();
            let arc = CurveArc {
                x_axis: [1.0, 0.0, 0.0],
                y_axis: [0.0, 1.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                radius: 1.0,
                ..Default::default()
            };
            m.add_curve(within, &edges, Some(arc)).unwrap();
            m.add_radial_dimension(within, edges[0], Default::default())
                .unwrap();
        }
        m
    }

    fn definitions(m: &Model) -> [DefinitionId; 3] {
        let mut all = m.definitions();
        [(); 3].map(|()| all.next().unwrap())
    }

    /// The container the steps work in, and its second or only entity of a
    /// kind.
    fn inner(m: &Model) -> Entities {
        Entities::Definition(definitions(m)[0])
    }

    macro_rules! last {
        ($m:ident, $list:ident) => {
            $m.$list(inner($m)).last().unwrap()
        };
    }

    fn paint(m: &Model) -> (Option<MaterialId>, LayerId) {
        (m.materials().nth(1), m.layers().nth(2).unwrap())
    }

    macro_rules! dressed {
        ($list:ident, $get:ident) => {
            (stringify!($get), |m| {
                let (id, (material, layer)) = (last!(m, $list), paint(m));
                let mut held = m.$get(id).unwrap();
                held.set_material(material).unwrap();
                held.set_layer(layer).unwrap();
                held.set_hidden(true).unwrap();
            })
        };
    }

    /// Changes of the fields of an entry.
    const FIELDS: &[Step] = &[
        dressed!(edges, edge_mut),
        dressed!(guides, guide_mut),
        dressed!(guide_points, guide_point_mut),
        dressed!(section_planes, section_plane_mut),
        dressed!(images, image_mut),
        dressed!(texts, text_mut),
        dressed!(dimensions, dimension_mut),
        dressed!(radial_dimensions, radial_dimension_mut),
        dressed!(instances, instance_mut),
        ("the paint of a face", |m| {
            let (id, (material, layer)) = (m.faces(inner(m)).next().unwrap(), paint(m));
            let mut held = m.face_mut(id).unwrap();
            held.set_front_material(material).unwrap();
            held.set_layer(layer).unwrap();
        }),
        ("the paint of an image's face", |m| {
            let d = m
                .definitions()
                .find(|&d| m.definition(d).unwrap().kind() == DefinitionKind::Image)
                .unwrap();
            let id = m.faces(Entities::Definition(d)).next().unwrap();
            let (material, _) = paint(m);
            m.face_mut(id)
                .unwrap()
                .set_front_material(material)
                .unwrap();
        }),
        ("a face turned over", |m| {
            let id = m.faces(inner(m)).next().unwrap();
            m.face_mut(id).unwrap().reverse().unwrap();
        }),
        ("the definition of a placement", |m| {
            let (id, d) = (last!(m, instances), definitions(m)[2]);
            m.instance_mut(id).unwrap().set_definition(d).unwrap();
        }),
        ("the name of a placement", |m| {
            let id = last!(m, instances);
            m.instance_mut(id).unwrap().set_name("n").unwrap();
        }),
        ("the name of an image", |m| {
            let id = last!(m, images);
            m.image_mut(id).unwrap().set_name("n").unwrap();
        }),
        ("the anchor of a text", |m| {
            let (id, edge) = (last!(m, texts), last!(m, edges));
            let anchor = Anchor::EdgeMidpoint {
                entity: edge.into(),
                path: vec![],
            };
            m.text_mut(id).unwrap().set_anchor(anchor).unwrap();
        }),
        ("the end of a dimension", |m| {
            let (id, vertex) = (last!(m, dimensions), last!(m, vertices));
            let anchor = Anchor::Vertex {
                entity: vertex.into(),
                path: vec![],
            };
            m.dimension_mut(id).unwrap().set_end(anchor).unwrap();
        }),
        ("the edge of a radial dimension", |m| {
            let (id, edge) = (last!(m, radial_dimensions), m.edges(inner(m)).nth(1));
            let mut held = m.radial_dimension_mut(id).unwrap();
            held.set_edge(edge.unwrap()).unwrap();
        }),
        ("a font", |m| {
            let id = m.fonts().next().unwrap();
            m.font_mut(id).unwrap().set_family("f").unwrap();
        }),
    ];

    /// What adds an entity, a definition or a run, or gives a new id.
    const ADDED: &[Step] = &[
        ("an edge", |m| {
            m.add_edge(inner(m), [0.0; 3], [0.0, 0.0, 9.0]).unwrap();
        }),
        ("a face", |m| {
            let ring = [[0.0; 3], [0.0, 0.0, 9.0], [0.0, 9.0, 9.0]];
            m.add_face(inner(m), &ring, &[]).unwrap();
        }),
        ("a face in a container without a run", |m| {
            let ring = [[0.0; 3], [0.0, 0.0, 9.0], [0.0, 9.0, 9.0]];
            let d = definitions(m)[2];
            let run = m.tables.run(Entities::Definition(d)).unwrap();
            assert!(m.raw.geometry[run].mesh.faces.is_empty());
            m.add_face(Entities::Definition(d), &ring, &[]).unwrap();
        }),
        ("a curve", |m| {
            let edges: Vec<EdgeId> = (m.edges(inner(m)))
                .filter(|&e| m.edge(e).unwrap().curve().is_none())
                .take(2)
                .collect();
            m.add_curve(inner(m), &edges, None).unwrap();
        }),
        ("a guide", |m| {
            let data = Default::default();
            m.add_guide(inner(m), [0.0; 3], [1.0, 0.0, 0.0], data)
                .unwrap();
        }),
        ("a guide point", |m| {
            m.add_guide_point(inner(m), [0.0; 3]).unwrap();
        }),
        ("a section plane", |m| {
            m.add_section_plane(inner(m), [0.0, 0.0, 1.0, 7.0]).unwrap();
        }),
        ("an image", |m| {
            let image = b"\x89PNG\r\n\x1a\n".to_vec();
            m.add_image(inner(m), image, [1.0; 2], Transform::IDENTITY)
                .unwrap();
        }),
        ("a placement before others", |m| {
            let d = definitions(m)[1];
            m.add_instance(inner(m), d, Transform::IDENTITY).unwrap();
        }),
        ("a group", |m| {
            m.add_group(inner(m), "g", Transform::IDENTITY).unwrap();
        }),
        ("a text", |m| {
            let anchor = Anchor::Point([0.0; 3]);
            m.add_text(inner(m), "t", anchor, Default::default())
                .unwrap();
        }),
        ("a dimension", |m| {
            let anchor = || Anchor::Point([0.0; 3]);
            let data = Default::default();
            m.add_dimension(inner(m), anchor(), anchor(), data).unwrap();
        }),
        ("a radial dimension", |m| {
            let edge = m.edges(inner(m)).next().unwrap();
            m.add_radial_dimension(inner(m), edge, Default::default())
                .unwrap();
        }),
        ("a definition", |m| {
            m.add_definition("D", DefinitionKind::Component).unwrap();
        }),
        ("a material", |m| {
            m.add_material("m", Color::new(1, 2, 3, 255)).unwrap();
        }),
        ("a layer", |m| {
            m.add_layer("l").unwrap();
        }),
        ("a layer folder", |m| {
            m.add_layer_folder("F", None).unwrap();
        }),
        ("a style", |m| {
            m.add_style("s", Default::default()).unwrap();
        }),
        ("a hatch pattern on a placement", |m| {
            let id = m.instances(inner(m)).next().unwrap();
            let pattern = m.add_hatch_pattern(Default::default()).unwrap();
            m.instance_mut(id)
                .unwrap()
                .set_hatch(Some(pattern))
                .unwrap();
        }),
        ("ids for entities without one", |m| {
            m.make_persistent_ids_unique();
        }),
        ("an id for an anchored edge", |m| {
            let (text, edge) = (last!(m, texts), m.edges(inner(m)).next().unwrap());
            let anchor = Anchor::EdgeMidpoint {
                entity: edge.into(),
                path: vec![],
            };
            m.text_mut(text).unwrap().set_anchor(anchor).unwrap();
        }),
        ("an id for an attached placement", |m| {
            let (text, d) = (last!(m, texts), definitions(m)[1]);
            let step = m.instances(inner(m)).next().unwrap();
            let edge = m.add_edge(Entities::Definition(d), [0.0; 3], [1.0; 3]);
            build(m);
            let anchor = Anchor::EdgeMidpoint {
                entity: edge.unwrap().into(),
                path: vec![step],
            };
            m.text_mut(text).unwrap().set_anchor(anchor).unwrap();
        }),
    ];

    /// Every other change that a lookup could outlive.
    const OTHERS: &[Step] = &[
        ("a definition renamed", |m| {
            let d = definitions(m)[1];
            m.definition_mut(d).unwrap().set_name("n").unwrap();
        }),
        ("a style renamed", |m| {
            let s = m.styles().next().unwrap();
            m.style_mut(s).unwrap().set_name("n").unwrap();
        }),
        ("dictionaries of an owner with none", |m| {
            let edge = last!(m, edges);
            m.set_attributes(edge.into(), vec![Dictionary::new("d")])
                .unwrap();
        }),
        ("dictionaries taken away", |m| {
            let face = last!(m, faces);
            m.set_attributes(face.into(), vec![]).unwrap();
        }),
        ("a hatch pattern taken off", |m| {
            let id = last!(m, instances);
            m.instance_mut(id).unwrap().set_hatch(None).unwrap();
        }),
        ("a placement moved", |m| {
            let id = last!(m, instances);
            m.move_instance(id, Entities::Root).unwrap();
        }),
        ("a layer put in a folder", |m| {
            let (_, layer) = paint(m);
            let folder = m.layer_folders().last();
            m.layer_mut(layer).unwrap().set_folder(folder).unwrap();
        }),
        ("a material removed", |m| {
            let id = m.materials().next().unwrap();
            m.remove_material(id).unwrap();
        }),
        ("an image's material removed", |m| {
            let id = m
                .materials()
                .find(|&id| m.material(id).unwrap().is_image_material())
                .unwrap();
            m.remove_material(id).unwrap();
        }),
        ("an image removed", |m| {
            let id = m.images(inner(m)).next().unwrap();
            m.remove_image(id).unwrap();
        }),
        ("an image's definition removed", |m| {
            let d = m
                .definitions()
                .find(|&d| m.definition(d).unwrap().kind() == DefinitionKind::Image)
                .unwrap();
            m.remove_definition(d).unwrap();
        }),
        ("a layer removed", |m| {
            let id = m.layers().nth(1).unwrap();
            m.remove_layer(id).unwrap();
        }),
        ("a face removed", |m| {
            let id = m.faces(inner(m)).next().unwrap();
            m.remove_face(id).unwrap();
        }),
        ("a placement removed", |m| {
            let id = m.instances(inner(m)).next().unwrap();
            m.remove_instance(id).unwrap();
        }),
        ("a text removed", |m| {
            let id = m.texts(inner(m)).next().unwrap();
            m.remove_text(id).unwrap();
        }),
        ("a definition removed", |m| {
            let d = definitions(m)[1];
            m.remove_definition(d).unwrap();
        }),
    ];

    /// Build every lookup of a model, the materials of the images among
    /// them: only the model can tell which run is whose.
    fn build(m: &Model) {
        m.raw.build_all();
        m.raw.image_paint(|| m.image_paint());
    }

    /// Every lookup that was kept is the one built anew.
    fn kept(m: &Model, what: &str) {
        m.raw.check_kept(what);
        if let Some(held) = m.raw.index.image_paint.get() {
            let anew = Model::from_raw(m.raw.raw.clone()).image_paint();
            assert!(*held == anew, "{what}: image_paint");
        }
    }

    /// After each step on a model with every lookup built, those that were
    /// kept are what the changed model gives; and again with the steps one
    /// after another on one model.
    fn check(steps: &[Step]) {
        let whole = model();
        let mut all = whole.clone();
        for (what, step) in steps {
            let mut one = whole.clone();
            for m in [&mut one, &mut all] {
                build(m);
                step(m);
                kept(m, what);
            }
        }
    }

    #[test]
    fn no_lookup_outlives_a_change_of_fields() {
        check(FIELDS);
        // What names a shared id is not built from the raw model alone.
        let mut m = model();
        m.raw.build_all();
        m.raw.changing_fields(None);
        assert!(m.raw.index.named.get().is_none());
    }

    #[test]
    fn no_lookup_outlives_what_is_added() {
        check(ADDED);
        // Entities without ids are given some when they are named.
        let mut raw = model().into_raw();
        for run in &mut raw.geometry {
            run.mesh.edges.iter_mut().for_each(|x| x.pid = 0);
            run.placed.iter_mut().for_each(|x| x.pid = 0);
        }
        raw.instances.iter_mut().for_each(|x| x.pid = 0);
        for (what, step) in &ADDED[ADDED.len() - 3..] {
            let mut m = Model::from_raw(raw.clone());
            build(&m);
            step(&mut m);
            kept(&m, what);
        }
        let mut m = model();
        m.raw.build_all();
        m.raw.adding(None);
        assert!(m.raw.index.named.get().is_none());
    }

    #[test]
    fn no_lookup_outlives_any_other_change() {
        check(OTHERS);
    }
}

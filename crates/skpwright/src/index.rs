//! The raw model a [`Model`](crate::Model) holds, with the lookups the
//! accessors need over it.
//!
//! Each lookup is built when first asked for, from the raw lists alone:
//! positions in them, no handles. Any mutable access to the raw model drops
//! them all, so none can go stale; a plain read builds none.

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

use std::collections::HashMap;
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
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place {
    pub(crate) kind: Kind,
    /// The position of the run that holds it; for an annotation its
    /// `def_index`.
    pub(crate) list: Option<usize>,
    pub(crate) position: usize,
}

/// Which definition and which run a map index names: the first of each.
#[derive(Debug, Clone, Default)]
pub(crate) struct Maps {
    pub(crate) definition: HashMap<usize, usize>,
    pub(crate) run: HashMap<usize, usize>,
}

/// The annotations of each `def_index`, and the first with each id.
#[derive(Debug, Clone, Default)]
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

#[derive(Debug, Clone)]
struct Folder {
    /// The position of the folder that holds this one.
    parent: Option<usize>,
    /// Its place in the list that holds it.
    nth: usize,
    /// The positions of the folders directly in it.
    children: Vec<usize>,
}

/// The layer folder tree, by position in its pre-order.
#[derive(Debug, Clone, Default)]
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

    /// The raw model, to change anything but its dictionaries: their
    /// lookup is kept, so that building entities and their dictionaries in
    /// turn stays linear.
    pub(crate) fn keeping_dictionaries(&mut self) -> &mut RawModel {
        let dictionaries = std::mem::take(&mut self.index.dictionaries);
        self.index = Index {
            dictionaries,
            ..Default::default()
        };
        &mut self.raw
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

    /// The raw model, to change anything but the lists of materials and
    /// layers and their links: the lookups of the slots are kept.
    pub(crate) fn keeping_slots(&mut self) -> &mut RawModel {
        let material_slots = std::mem::take(&mut self.index.material_slots);
        let layer_slots = std::mem::take(&mut self.index.layer_slots);
        let slots_of = std::mem::take(&mut self.index.slots_of);
        self.index = Index {
            material_slots,
            layer_slots,
            slots_of,
            ..Default::default()
        };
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

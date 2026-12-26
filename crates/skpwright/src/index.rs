//! The raw model a [`Model`](crate::Model) holds, with the lookups the
//! accessors need over it.
//!
//! Each lookup is built when first asked for, from the raw lists alone:
//! positions in them, no handles. Any mutable access to the raw model drops
//! them all, so none can go stale; a plain read builds none.

use std::collections::HashMap;
use std::ops::{Deref, DerefMut};
use std::sync::OnceLock;

use crate::{Attributes, Owner, RawModel};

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

#[derive(Debug, Clone, Default)]
struct Run {
    /// By curve position, the positions of its edges.
    curve_edges: OnceLock<Vec<Vec<usize>>>,
    /// The position of the first entry of a kind with an id.
    first: OnceLock<HashMap<(Kind, u32), usize>>,
}

#[derive(Debug, Clone, Default)]
struct Index {
    maps: OnceLock<Maps>,
    dictionaries: OnceLock<HashMap<Owner, Vec<usize>>>,
    annotations: OnceLock<Annotations>,
    runs: OnceLock<Vec<Run>>,
    by_pid: OnceLock<HashMap<u32, Vec<Place>>>,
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
        let by_pid = self.index.by_pid.get_or_init(|| {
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
        });
        by_pid.get(&pid).map_or(&[], Vec::as_slice)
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

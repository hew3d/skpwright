//! The constants of [`crate::constants`] that belong to the entities of a
//! container. A value is keyed by the entity's place among those of its kind
//! there, in the order of the model's lists, and held while that whole list
//! is as read, in the container it was read in.
//!
//! The readers gather what differs in an [`Odds`] while they build a
//! container and hand it over once the container is taken
//! ([`Reader::entities`]). The builder asks an [`EntityConstants`] at each
//! site, since it leaves out some entities of the lists.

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

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use super::constants::{ConstKey, ConstOwner, Placed, Reader, TableId};
use super::{Carried, Print};
use crate::archive_read::{Node, Rec};
use crate::budget::Repeats;
use crate::constants::{EntityKind, Handling, OwnerKind, Written, ARCHIVE};
use crate::model::RawModel;
use crate::remove::{Cut, Removal};
use crate::settings::Anchor;
use crate::{Curve, FaceTexture, GeometryRun, MeshEdge, MeshFace, Owner, PlacedInstance};

/// The header of a drawing element and its flags.
const DRAWING: u16 = 0x07D0;
pub(crate) const FLAGS: u16 = 0x07D3;

/// The row of the record `tag` of the entities of `kind`. The rows of one
/// class differ by the list that holds the record alone; the first stands
/// for all.
// bound: only the records the callers take are named by the table, so a row exists.
#[allow(clippy::panic)]
fn row_of(kind: EntityKind, tag: u16) -> usize {
    static ROWS: LazyLock<Vec<(EntityKind, u16, usize)>> = LazyLock::new(|| {
        let mut rows: Vec<(EntityKind, u16, usize)> = Vec::new();
        for (i, r) in ARCHIVE.iter().enumerate() {
            if let (OwnerKind::Entities(kind), Some(&tag)) = (r.owner, r.path.last()) {
                if !rows.iter().any(|x| (x.0, x.1) == (kind, tag)) {
                    rows.push((kind, tag, i));
                }
            }
        }
        rows
    });
    let held = ROWS.iter().find(|x| (x.0, x.1) == (kind, tag));
    held.unwrap_or_else(|| panic!("no row for {tag:#06x} of {kind:?}"))
        .2
}

/// What the writer emits in the record `tag` of an entity of `kind`.
// bound: the callers name only tags whose written value is bytes.
#[allow(clippy::panic)]
pub(crate) fn usual(kind: EntityKind, tag: u16) -> &'static [u8] {
    match ARCHIVE.get(row_of(kind, tag)).map(|r| r.written) {
        Some(Written::Bytes(b)) => b,
        _ => panic!("{tag:#06x} of {kind:?} has no one value"),
    }
}

// ---- reading

/// A value of an entity that is not the one the writer emits.
pub(crate) struct Odd {
    kind: EntityKind,
    tag: u16,
    ordinal: usize,
    /// The offset of its record.
    at: usize,
    value: Vec<u8>,
    /// The writer has no place for it.
    lost: bool,
}

/// Those of one container.
pub(crate) type Odds = Vec<Odd>;

/// Take the record `r` of the entity at `ordinal`.
#[cold]
pub(crate) fn odd_record(found: &mut Odds, kind: EntityKind, ordinal: usize, r: Rec<'_>) {
    if r.budget.reserve_of::<Odd>(1).is_err() {
        return;
    }
    found.push(Odd {
        kind,
        tag: r.tag,
        ordinal,
        at: r.record_at(),
        value: r.to_vec(),
        lost: false,
    });
}

/// Take the record `r` that begins a texture placement (§16.7): the one at
/// `nth` of the entity at `ordinal`, a face or an edge. That of a face's
/// first placement is kept. No file is known to hold another value in the
/// others, or on an edge: one is reported.
#[cold]
pub(crate) fn odd_placement(
    found: &mut Odds,
    holder: EntityKind,
    ordinal: usize,
    nth: usize,
    r: Rec<'_>,
) {
    odd_record(found, EntityKind::Face, ordinal, r);
    if let Some(odd) = found.last_mut() {
        odd.lost = holder != EntityKind::Face || nth > 0;
    }
}

/// Take the flag bits `bits` the model does not name of the entity at
/// `ordinal`, whose drawing header `node` holds.
#[cold]
pub(crate) fn odd_bits(
    found: &mut Odds,
    kind: EntityKind,
    ordinal: usize,
    node: &Node<'_>,
    bits: u8,
) {
    let flags = (node.get(DRAWING))
        .and_then(|r| Node::of(r).ok())
        .and_then(|h| h.get(FLAGS));
    if node.budget.reserve_of::<(Odd, u8)>(1).is_err() {
        return;
    }
    found.push(Odd {
        kind,
        tag: FLAGS,
        ordinal,
        at: flags.map_or(node.at, Rec::record_at),
        value: vec![bits],
        lost: false,
    });
}

impl Reader {
    /// Keep or report what was found of the entities of `container`, the
    /// index of a definition or `None` for the model's own.
    pub(crate) fn entities(&mut self, container: Option<usize>, found: Odds) {
        for odd in found {
            let row = row_of(odd.kind, odd.tag);
            let Some(rule) = ARCHIVE.get(row) else {
                continue;
            };
            if odd.lost {
                self.lost_placement(odd.at, odd.value.len().saturating_add(6));
                continue;
            }
            match (rule.handling, u32::try_from(odd.ordinal)) {
                (Handling::Carry, Ok(ordinal)) => {
                    let key = ConstKey {
                        table: TableId::Archive(row),
                        owner: ConstOwner::Entities {
                            container,
                            kind: odd.kind,
                        },
                        ordinal,
                    };
                    self.keep(key, odd.at, &odd.value);
                }
                _ => self.report(rule.class, odd.at, odd.value.len().saturating_add(6)),
            }
        }
    }
}

// ---- prints

/// Where the lists of each container are.
pub(super) struct Lists {
    run_of_map: HashMap<usize, usize>,
    /// The model's own.
    root_run: Option<usize>,
    definition_of_map: HashMap<usize, usize>,
    /// The place of each run's first placement among all of them.
    first_row: Vec<usize>,
    /// The row of `RawModel::instances` of a placement read from a stream
    /// file, by its slot; the other rows are in the order of the runs.
    row_of_slot: HashMap<usize, usize>,
    /// The hatch pattern of a row.
    hatch_of_row: HashMap<usize, usize>,
    /// The places of the entities the model holds in one list, by the map
    /// index of their definition.
    guides: Grouped,
    texts: Grouped,
    dimensions: Grouped,
    radial_dimensions: Grouped,
    /// By the index of their definition.
    snaps: Grouped,
    /// The first procedure of each definition.
    procedures: HashMap<usize, usize>,
}

/// The places in a list of what each container holds, in order.
type Grouped = HashMap<Option<usize>, Vec<usize>>;

fn grouped(containers: impl Iterator<Item = Option<usize>>) -> Grouped {
    let mut out = Grouped::new();
    for (i, container) in containers.enumerate() {
        out.entry(container).or_default().push(i);
    }
    out
}

/// The places in a list of the entries `gone` says are taken, in order.
fn taken_of(gone: impl Iterator<Item = bool>) -> Vec<usize> {
    let gone = gone.enumerate().filter(|x| x.1);
    gone.map(|x| x.0).collect()
}

/// Where the entry at `at` of a list is once those at `gone` are taken;
/// `None` for one of them.
fn left(gone: &[usize], at: usize) -> Option<usize> {
    let before = gone.binary_search(&at).err()?;
    Some(at.saturating_sub(before))
}

/// The places taken from the lists asked for, by container and kind: many
/// values can be of one list.
pub(super) type TakenPlaces = BTreeMap<(Option<usize>, EntityKind), Vec<usize>>;

/// The entities of `list` in `container`, `places` being its groups.
fn within<'a, T>(
    list: &'a [T],
    places: &'a Grouped,
    container: Option<usize>,
) -> impl Iterator<Item = &'a T> {
    let places = places.get(&container).into_iter().flatten();
    places.filter_map(|&i| list.get(i))
}

impl Lists {
    pub(super) fn of(model: &RawModel) -> Lists {
        let (run_of_map, definition_of_map) = crate::archive_build::map_indexes(model);
        let mut first = 0usize;
        let first_row = (model.geometry.iter())
            .map(|run| {
                let at = first;
                first = first.saturating_add(run.placed.len());
                at
            })
            .collect();
        Lists {
            run_of_map,
            root_run: model.geometry.iter().position(|r| r.def_index.is_none()),
            definition_of_map,
            first_row,
            row_of_slot: (model.instances.iter().enumerate())
                .filter_map(|(i, row)| Some((row.slot?, i)))
                .collect(),
            hatch_of_row: model.features.instance_hatch.iter().copied().collect(),
            guides: grouped(model.guides.iter().map(|x| x.def_index)),
            texts: grouped(model.texts.iter().map(|x| x.def_index)),
            dimensions: grouped(model.dimensions.iter().map(|x| x.def_index)),
            radial_dimensions: grouped(model.radial_dimensions.iter().map(|x| x.def_index)),
            snaps: grouped(model.features.snaps.iter().map(|x| x.definition)),
            procedures: (model.features.procedures.iter().enumerate().rev())
                .map(|(i, p)| (p.definition, i))
                .collect(),
        }
    }

    /// The map index of `container`, the index of a definition or `None` for
    /// the model's own, which has none.
    pub(super) fn map_of(
        &self,
        model: &RawModel,
        container: Option<usize>,
    ) -> Option<Option<usize>> {
        let Some(d) = container else {
            return Some(None);
        };
        // Of two definitions with one map index the first has the entities,
        // as it does for the writer.
        let map = model.definitions.get(d)?.map_index?;
        (self.definition_of_map.get(&map) == Some(&d)).then_some(Some(map))
    }

    fn run_of_map_index(&self, map: Option<usize>) -> Option<usize> {
        match map {
            None => self.root_run,
            Some(map) => self.run_of_map.get(&map).copied(),
        }
    }

    /// The run of `container`: the one the writer takes its entities from.
    pub(super) fn run_of(&self, model: &RawModel, container: Option<usize>) -> Option<usize> {
        self.run_of_map_index(self.map_of(model, container)?)
    }

    /// The container whose run is the one at `run`.
    pub(super) fn container_of(&self, model: &RawModel, run: usize) -> Option<Option<usize>> {
        let container = match model.geometry.get(run)?.def_index {
            None => None,
            Some(map) => Some(*self.definition_of_map.get(&map)?),
        };
        (self.run_of(model, container) == Some(run)).then_some(container)
    }

    /// Where the entity at `at` of those of `kind` in `container` is among
    /// them after `taken` is taken out of `model`, `None` for one taken.
    /// `places` keeps what is found of a list for the next one asked for.
    pub(super) fn place_after(
        &self,
        model: &RawModel,
        taken: &Removal,
        places: &mut TakenPlaces,
        (container, kind): (Option<usize>, EntityKind),
        at: usize,
    ) -> Option<usize> {
        let Some(map) = self.map_of(model, container) else {
            return Some(at);
        };
        let mut grouped = |list: &Grouped, of: Option<usize>, cut: &Cut| {
            let gone = places.entry((container, kind)).or_insert_with(|| {
                let list = list.get(&of).map_or(&[][..], Vec::as_slice);
                taken_of(list.iter().map(|&i| cut.has(i)))
            });
            left(gone, at)
        };
        match kind {
            EntityKind::Guide => grouped(&self.guides, map, &taken.guides),
            EntityKind::Text => grouped(&self.texts, map, &taken.texts),
            EntityKind::Dimension => grouped(&self.dimensions, map, &taken.dimensions),
            EntityKind::RadialDimension => {
                grouped(&self.radial_dimensions, map, &taken.radial_dimensions)
            }
            EntityKind::Snap => grouped(&self.snaps, container, &taken.snaps),
            _ => {
                let run = self.run_of_map_index(map);
                let cut = run.and_then(|r| taken.runs.get(&r)?.of(kind));
                let moved = |at| cut.map_or(Some(at), |c| c.moved(at));
                // The results of a procedure count on after the placements.
                let placed = run.and_then(|r| model.geometry.get(r));
                let placed = placed.map_or(0, |r| r.placed.len());
                if kind != EntityKind::Instance || at < placed {
                    return moved(at);
                }
                let gone = places.entry((container, kind)).or_insert_with(|| {
                    let of = container.and_then(|d| self.procedures.get(&d).copied());
                    let results = of
                        .and_then(|i| model.features.procedures.get(i))
                        .map_or(&[][..], |p| &p.results);
                    let all = of.is_some_and(|i| taken.procedures.has(i));
                    let gone = |d: usize| all || taken.definitions.has(d);
                    taken_of(results.iter().map(|r| gone(r.definition)))
                });
                let place = left(gone, at.checked_sub(placed)?)?;
                let placed = cut.map_or(placed, |c| placed.saturating_sub(c.len()));
                Some(placed.saturating_add(place))
            }
        }
    }

    /// The fingerprint of the section planes of `container`: their number,
    /// their order and each one's own values, without the ids.
    pub(super) fn sections_print(
        &self,
        model: &RawModel,
        container: Option<usize>,
    ) -> Option<Print> {
        let (print, _) = self.print(model, container, EntityKind::SectionPlane)?;
        Some(print)
    }

    /// The print of every entity of `kind` in `container` and their number;
    /// `None` where there is none. Persistent ids are left out: what an
    /// anchor or a radial dimension names shows by its being named, and a
    /// vertex by its coordinates. A font, a hatch pattern and a definition,
    /// which a removal elsewhere moves in its list, go by what they are.
    pub(super) fn print(
        &self,
        model: &RawModel,
        container: Option<usize>,
        kind: EntityKind,
    ) -> Option<(Print, usize)> {
        let map = self.map_of(model, container)?;
        let at = self.run_of_map_index(map);
        let run = at.and_then(|r| model.geometry.get(r));
        let entities: Vec<Print> = match kind {
            EntityKind::Edge => edges(&run?.mesh, at, &model.edge_textures),
            EntityKind::Face => faces(run?),
            EntityKind::Curve => curves(run?),
            EntityKind::Instance => {
                let mut all = self.placements(model, at?, run?);
                let made = container
                    .and_then(|d| self.procedures.get(&d))
                    .and_then(|&i| model.features.procedures.get(i))
                    .map_or(&[][..], |p| &p.results);
                all.extend(made.iter().map(|r| {
                    let of = model.definitions.get(r.definition);
                    let plain = crate::features::ProcedureResult {
                        pid: 0,
                        definition: 0,
                        ..r.clone()
                    };
                    Print::of(&(of.map(|d| d.map_index), plain))
                }));
                all
            }
            EntityKind::Image => (run?.images.iter().enumerate())
                .map(|(i, x)| {
                    let own = at.map(|r| model.image_own_or_none(r, i));
                    Print::of(&(
                        crate::ImagePlacement {
                            pid: 0,
                            ..x.clone()
                        },
                        own,
                    ))
                })
                .collect(),
            EntityKind::SectionPlane => (run?.sections.iter())
                .map(|x| {
                    let plain = crate::SectionPlane {
                        pid: 0,
                        hatch: None,
                        ..x.clone()
                    };
                    Print::of(&(plain, self.pattern(model, x.hatch)))
                })
                .collect(),
            EntityKind::GuidePoint => (run?.guide_points.iter())
                .map(|x| {
                    Print::of(&crate::GuidePoint {
                        pid: 0,
                        twins: Default::default(),
                        ..x.clone()
                    })
                })
                .collect(),
            EntityKind::Polyline => (run?.polylines.iter())
                .map(|x| {
                    Print::of(&crate::Polyline {
                        pid: 0,
                        twin: Default::default(),
                        ..x.clone()
                    })
                })
                .collect(),
            EntityKind::Guide => within(&model.guides, &self.guides, map)
                .map(|x| {
                    Print::of(&crate::Guide {
                        pid: 0,
                        def_index: None,
                        twin: Default::default(),
                        ..x.clone()
                    })
                })
                .collect(),
            EntityKind::Text => within(&model.texts, &self.texts, map)
                .map(|x| {
                    let plain = crate::Text {
                        pid: 0,
                        def_index: None,
                        twin: Default::default(),
                        anchor: anchor(&x.anchor),
                        font: None,
                        ..x.clone()
                    };
                    Print::of(&(plain, font(model, x.font)))
                })
                .collect(),
            EntityKind::Dimension => within(&model.dimensions, &self.dimensions, map)
                .map(|x| {
                    let plain = crate::Dimension {
                        pid: 0,
                        def_index: None,
                        twin: Default::default(),
                        start: anchor(&x.start),
                        end: anchor(&x.end),
                        font: None,
                        ..x.clone()
                    };
                    Print::of(&(plain, font(model, x.font)))
                })
                .collect(),
            EntityKind::RadialDimension => {
                within(&model.radial_dimensions, &self.radial_dimensions, map)
                    .map(|x| {
                        let plain = crate::RadialDimension {
                            pid: 0,
                            def_index: None,
                            edge: x.edge.map(|_| 0),
                            arc: x.arc.as_ref().map(arc),
                            font: None,
                            ..x.clone()
                        };
                        Print::of(&(plain, font(model, x.font)))
                    })
                    .collect()
            }
            EntityKind::Snap => within(&model.features.snaps, &self.snaps, container)
                .map(|x| {
                    Print::of(&crate::Snap {
                        definition: None,
                        pid: 0,
                        twin: Default::default(),
                        ..x.clone()
                    })
                })
                .collect(),
            // Of a stream field; its reader names the kind it was read from.
            EntityKind::Drawn | EntityKind::Anchored => return None,
        };
        (!entities.is_empty()).then(|| (Print::of(&entities), entities.len()))
    }

    fn pattern<'a>(&self, model: &'a RawModel, at: Option<usize>) -> Option<&'a str> {
        let pattern = model.features.hatch_patterns.get(at?)?;
        Some(&pattern.name)
    }

    /// Of the placements of the run at `at`, each with the name and the
    /// hatch pattern its row holds.
    fn placements(&self, model: &RawModel, at: usize, run: &GeometryRun) -> Vec<Print> {
        let first = self.first_row.get(at).copied().unwrap_or(0);
        (run.placed.iter().enumerate())
            .map(|(k, x)| {
                let row = match x.slot {
                    Some(slot) => self.row_of_slot.get(&slot).copied(),
                    None => Some(first.saturating_add(k)),
                };
                let name = row
                    .and_then(|i| model.instances.get(i)?.name.as_deref())
                    .unwrap_or("");
                let hatch = row.and_then(|i| self.hatch_of_row.get(&i).copied());
                let plain = PlacedInstance {
                    pid: 0,
                    slot: None,
                    ..x.clone()
                };
                Print::of(&(plain, name, self.pattern(model, hatch)))
            })
            .collect()
    }
}

/// The texture placements of edges, by [`Owner::Edge`].
type EdgeTextures = BTreeMap<Owner, Vec<FaceTexture>>;

/// Of the edge list of `mesh`, that of the run at `run`: each edge as
/// [`edges`] tells it, in order.
pub(crate) fn edges_print(
    mesh: &crate::Mesh,
    run: Option<usize>,
    textures: &EdgeTextures,
) -> Print {
    Print::of(&edges(mesh, run, textures))
}

fn edges(mesh: &crate::Mesh, run: Option<usize>, textures: &EdgeTextures) -> Vec<Print> {
    let point = |i: u32| mesh.vertices.get(i as usize);
    // Of the placements every bit counts, as their setter tells them.
    let placed = |i: usize| -> Vec<Vec<u64>> {
        let held = match run {
            Some(r) if !textures.is_empty() => textures.get(&Owner::Edge(r, i)),
            _ => None,
        };
        held.into_iter().flatten().map(FaceTexture::bits).collect()
    };
    (mesh.edges.iter().enumerate())
        .map(|(i, e)| {
            let plain = MeshEdge {
                pid: 0,
                v0: 0,
                v1: 0,
                curve: e.curve.map(|_| 0),
                ..*e
            };
            Print::of(&(plain, point(e.v0), point(e.v1), placed(i)))
        })
        .collect()
}

fn faces(run: &GeometryRun) -> Vec<Print> {
    let ring = |ring: &[u32]| -> Vec<Option<&[f64; 3]>> {
        let points = ring.iter().map(|&i| run.mesh.vertices.get(i as usize));
        points.collect()
    };
    (run.mesh.faces.iter())
        .map(|f| {
            let holes: Vec<_> = f.holes.iter().map(|h| ring(h)).collect();
            let plain = MeshFace {
                pid: 0,
                outer: Vec::new(),
                holes: Vec::new(),
                ..f.clone()
            };
            Print::of(&(plain, ring(&f.outer), holes))
        })
        .collect()
}

/// Of the curves, each with the ends of its edges.
fn curves(run: &GeometryRun) -> Vec<Print> {
    let mut members = vec![Vec::new(); run.curves.len()];
    for e in &run.mesh.edges {
        if let Some(list) = e.curve.and_then(|c| members.get_mut(c as usize)) {
            let point = |i: u32| run.mesh.vertices.get(i as usize);
            list.push((point(e.v0), point(e.v1)));
        }
    }
    (run.curves.iter().zip(members))
        .map(|(c, members)| {
            let plain = Curve {
                pid: 0,
                arc: c.arc.as_ref().map(arc),
                ..c.clone()
            };
            Print::of(&(plain, members))
        })
        .collect()
}

fn arc(a: &crate::Arc) -> crate::Arc {
    crate::Arc {
        twins: Default::default(),
        ..a.clone()
    }
}

fn anchor(a: &Anchor) -> Anchor {
    Anchor {
        twin: Default::default(),
        entity: a.entity.map(|_| 0),
        path: vec![0; a.path.len()],
        second: a.second.map(|_| 0),
        second_path: vec![0; a.second_path.len()],
        ..a.clone()
    }
}

fn font(model: &RawModel, at: Option<usize>) -> Option<crate::Font> {
    let font = model.fonts.get(at?)?;
    Some(crate::Font {
        twin: Default::default(),
        ..font.clone()
    })
}

// ---- writing

/// The values of entities a build takes, and those of them it has written.
pub(crate) struct EntityConstants<'a> {
    held: BTreeMap<ConstKey, Vec<u8>>,
    /// What the copies past the first of each value are charged to.
    repeats: &'a Repeats,
    pub(crate) placed: Placed,
}

/// The container an entity is written in: the index of its definition, or
/// `Some(None)` for the model's own; `None` for one that carries nothing.
pub(crate) type Holder = Option<Option<usize>>;

impl EntityConstants<'_> {
    /// The value to write in the record `tag` of the entity at `ordinal`,
    /// where one is kept. Every definition that shares the container takes
    /// it again; past the limit there are no more, and the caller finds it
    /// passed.
    pub(crate) fn take(
        &mut self,
        holder: Holder,
        kind: EntityKind,
        tag: u16,
        ordinal: usize,
    ) -> Option<Vec<u8>> {
        if self.held.is_empty() {
            return None;
        }
        let key = ConstKey {
            table: TableId::Archive(row_of(kind, tag)),
            owner: ConstOwner::Entities {
                container: holder?,
                kind,
            },
            ordinal: u32::try_from(ordinal).ok()?,
        };
        let value = self.held.get(&key)?;
        if !self.placed.insert(key) {
            self.repeats.charge(1, value.len()).ok()?;
        }
        Some(value.clone())
    }

    /// The value to write there, the usual one where none is kept.
    pub(crate) fn bytes(
        &mut self,
        holder: Holder,
        kind: EntityKind,
        tag: u16,
        ordinal: usize,
    ) -> Vec<u8> {
        self.take(holder, kind, tag, ordinal)
            .unwrap_or_else(|| usual(kind, tag).to_vec())
    }

    /// The flag bits the model does not name of the entity at `ordinal`.
    pub(crate) fn bits(&mut self, holder: Holder, kind: EntityKind, ordinal: usize) -> u8 {
        let held = self.take(holder, kind, FLAGS, ordinal);
        held.and_then(|b| b.first().copied()).unwrap_or(0)
    }
}

impl Carried {
    /// The values of entities, for a build to take.
    pub(crate) fn entity_constants<'a>(&self, repeats: &'a Repeats) -> EntityConstants<'a> {
        let of_entity = |k: &ConstKey| {
            matches!(
                (k.owner, k.table),
                (ConstOwner::Entities { .. }, TableId::Archive(_))
            )
        };
        EntityConstants {
            held: (self.constants.iter())
                .filter(|(key, _)| of_entity(key))
                .map(|(key, kept)| (*key, kept.value.clone()))
                .collect(),
            repeats,
            placed: Placed::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::constants::Prints;
    use super::*;
    use crate::patch::{patch_constant, read_constant};
    use crate::{CarriedFamily, Entities, Model, NoteKind, WriteOptions};

    fn corpus(file: &str) -> Vec<u8> {
        let path = format!("{}/../../corpus/{file}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read(path).unwrap()
    }

    /// How many of the site the file holds.
    fn occurrences(bytes: &[u8], class: &str) -> usize {
        let holds = |k: usize| read_constant(bytes, class, k).is_ok();
        let (mut low, mut high) = (0, 1);
        while holds(high - 1) {
            (low, high) = (high, high * 2);
        }
        // `low` are held, the one at `high - 1` is not.
        while low + 1 < high {
            let middle = (low + high) / 2;
            if holds(middle - 1) {
                low = middle;
            } else {
                high = middle;
            }
        }
        low
    }

    fn patched(file: &str, class: &str, k: usize, value: &[u8]) -> Model {
        Model::parse(&patch_constant(&corpus(file), class, k, value).unwrap()).unwrap()
    }

    fn held(m: &Model) -> Vec<(ConstKey, Vec<u8>)> {
        let all = m.raw.carried.constants.iter();
        all.map(|(k, v)| (*k, v.value.clone())).collect()
    }

    /// The model as written and read again, and the count of the note.
    fn written(m: &Model) -> (Model, usize) {
        let options = WriteOptions::new().release(m.release().unwrap());
        let out = m.to_bytes(&options.unchecked()).unwrap();
        let kind = NoteKind::CarriedValueReplaced(CarriedFamily::Constant);
        let note = out.notes.iter().find(|n| n.kind() == kind);
        let count = note.map_or(0, |n| n.count().unwrap());
        (Model::parse(&out.bytes).unwrap(), count)
    }

    /// Whichever entity holds the value, it is that one's in the written
    /// file: in components and groups, plain curves and arcs, definitions
    /// and the model's own entities, and a procedure's result.
    #[test]
    fn a_value_is_written_for_the_entity_it_was_read_from() {
        let files = [
            "2025/genuine_annotations_2025.skp",
            "2026/feature-pack.skp",
            "2026/house-plus.skp",
            "2026/mixed-definition.skp",
            "2026/nested-3-deep.skp",
            "2026/image.skp",
            "2026/polyline3d.skp",
            "2026/construction-point.skp",
            "2026/dimension-radial-2.skp",
            "2027/g-sections-two.skp",
            "2027/j-snap-two.skp",
            "2027/proc-copyalong-corners.skp",
            "2027/proc-solid-union.skp",
        ];
        let mut classes: Vec<&str> = (ARCHIVE.iter())
            .filter(|r| matches!(r.owner, OwnerKind::Entities(_)))
            .filter(|r| r.handling == Handling::Carry)
            .map(|r| r.class)
            .collect();
        classes.dedup();
        let mut seen = std::collections::BTreeSet::new();
        for file in files {
            let bytes = corpus(file);
            for class in &classes {
                let bits = class.starts_with("flag bits");
                let value = if bits { 0xC0 } else { 0x47 };
                let len = occurrences(&bytes, class);
                for k in (0..len).filter(|&k| k < 4 || k + 2 >= len) {
                    let m = patched(file, class, k, &[value]);
                    let read = held(&m);
                    assert_eq!(read.len(), 1, "{file} {class} {k}");
                    let (again, lost) = written(&m);
                    assert_eq!(held(&again), read, "{file} {class} {k}");
                    assert_eq!(lost, 0, "{file} {class} {k}");
                    seen.insert(*class);
                }
            }
        }
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), {
            classes.sort_unstable();
            classes.dedup();
            classes
        });
    }

    /// The result of a procedure is numbered after the container's own
    /// placements.
    #[test]
    fn a_procedures_result_keeps_its_bits() {
        let file = "2027/proc-copyalong-corners.skp";
        let count = occurrences(&corpus(file), "flag bits on instance");
        let of_result = (0..count).find_map(|k| {
            let m = patched(file, "flag bits on instance", k, &[0x80]);
            let (key, _) = held(&m)[0];
            let ConstOwner::Entities {
                container: Some(d), ..
            } = key.owner
            else {
                return None;
            };
            let map = m.raw.definitions[d].map_index;
            let run = m.raw.geometry.iter().find(|r| r.def_index == map)?;
            (key.ordinal as usize >= run.placed.len()).then_some((m, d))
        });
        let (mut m, d) = of_result.expect("a result");
        assert_eq!(written(&m).1, 0);
        let procedures = &mut m.raw.features.procedures;
        let p = procedures.iter_mut().find(|p| p.definition == d).unwrap();
        p.results[0].hidden ^= true;
        let (again, lost) = written(&m);
        assert_eq!((held(&again), lost), (vec![], 1));
    }

    /// A result is numbered among those the model takes: one before it that
    /// names no definition does not count, for the reader or the writer.
    #[test]
    fn a_result_after_one_of_no_definition_keeps_its_bits() {
        let mut m = Model::parse(&corpus("2027/proc-copyalong-corners.skp")).unwrap();
        let at = (m.raw.features.procedures.iter())
            .position(|p| !p.results.is_empty())
            .expect("a result");
        let p = &mut m.raw.features.procedures[at];
        p.results.truncate(1);
        let mut second = p.results[0].clone();
        second.pid = 900_001;
        p.results.push(second);
        let definition = p.definition;
        let options = WriteOptions::new().release(m.release().unwrap());
        let file = m.to_bytes(&options.unchecked()).unwrap().bytes;

        // The definition of the first result, and the flags of the second.
        fn edit(r: &mut crate::archive_tree::Record, within: bool, k: &mut usize) {
            let within = within || r.tag == 0x13A4;
            if within && r.tag == 0x1964 {
                *k += 1;
                if *k == 1 {
                    r.get_mut(0x1967).unwrap().set_bytes(vec![0xEE; 4]);
                } else {
                    let header = r.get_mut(DRAWING).unwrap();
                    header.remove(FLAGS);
                    header.set(crate::archive_tree::Record::u8(FLAGS, 0x86));
                }
            }
            for kid in r.children_mut().into_iter().flatten() {
                edit(kid, within, k);
            }
        }
        let mut doc = crate::ArchiveDocument::open(&file).unwrap();
        let mut tree = doc.tree().unwrap();
        let mut results = 0;
        edit(&mut tree, false, &mut results);
        assert_eq!(results, 2);
        doc.set_tree(&tree);
        let m = Model::parse(&doc.write().unwrap()).unwrap();
        let p = &m.raw.features.procedures[at];
        assert_eq!(p.results.len(), 1, "the first is left out");
        let read = held(&m);
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].1, [0x80]);
        assert!(
            matches!(read[0].0.owner, ConstOwner::Entities { container: Some(d), .. }
            if d == definition)
        );
        let (again, lost) = written(&m);
        assert_eq!((held(&again), lost), (read, 0));
    }

    const EDGES: &str = "flag bits on edge";

    /// The file's definitions, each with edges of its own.
    fn two_definitions(k: usize) -> Model {
        patched("2026/two-components.skp", EDGES, k, &[0x80])
    }

    fn container(m: &Model) -> Option<usize> {
        match held(m)[0].0.owner {
            ConstOwner::Entities { container, .. } => container,
            owner => panic!("{owner:?}"),
        }
    }

    #[test]
    fn a_value_follows_its_definition() {
        let mut m = (0..)
            .map(two_definitions)
            .find(|m| container(m) == Some(1))
            .unwrap();
        let first = m.definitions().next().unwrap();
        m.remove_definition(first).unwrap();
        assert_eq!(container(&m), Some(0));
        let (again, lost) = written(&m);
        assert_eq!((held(&again), lost), (held(&m), 0));
        // With its definition gone there is nothing to count.
        let next = m.definitions().next().unwrap();
        m.remove_definition(next).unwrap();
        assert_eq!((held(&m), written(&m).1), (vec![], 0));
    }

    #[test]
    fn an_edit_of_one_entity_drops_the_values_of_its_list_alone() {
        let class = "constant 0x55f0/0x55f6";
        let file = "2025/genuine_annotations_2025.skp";
        let texts = |m: &Model| m.texts(Entities::Root).collect::<Vec<_>>();
        let mut m = patched(file, class, 1, &[0]);
        assert!(texts(&m).len() > 1);
        // What is not of the list: other kinds, ids, a layer and a font
        // elsewhere.
        m.add_edge(Entities::Root, [0.0; 3], [0.0, 0.0, 9.0])
            .unwrap();
        for x in &mut m.raw.texts {
            x.pid += 100_000;
        }
        let spare = m.add_layer("spare").unwrap();
        m.remove_layer(spare).unwrap();
        assert_eq!(written(&m).1, 0);
        let mut one_less = m.clone();
        one_less.remove_text(texts(&m)[0]).unwrap();
        assert_eq!(written(&one_less).1, 1);
        let mut none = m.clone();
        for id in texts(&m) {
            none.remove_text(id).unwrap();
        }
        assert_eq!(written(&none).1, 0, "the list is gone");
        let mut hidden = m.clone();
        let id = texts(&m)[0];
        hidden.text_mut(id).unwrap().set_hidden(true).unwrap();
        assert_eq!(written(&hidden).1, 1);
    }

    #[test]
    fn a_moved_placement_changes_both_lists() {
        let (file, class) = (
            "2026/box-component-two-instances.skp",
            "flag bits on instance",
        );
        let mut m = patched(file, class, 0, &[0x80]);
        let ids: Vec<_> = m.instances(Entities::Root).collect();
        let to = m
            .add_definition("holder", crate::DefinitionKind::Component)
            .unwrap();
        m.move_instance(ids[1], Entities::Definition(to)).unwrap();
        assert_eq!(written(&m).1, 1);
        let mut m = patched(file, class, 0, &[0x80]);
        let mut placed = m.instance_mut(ids[1]).unwrap();
        placed.set_name("renamed").unwrap();
        assert_eq!(written(&m).1, 1);
    }

    /// The places and values of the constants held.
    fn places(m: &Model) -> Vec<(u32, Vec<u8>)> {
        let all = held(m).into_iter();
        all.map(|(k, v)| (k.ordinal, v)).collect()
    }

    /// What a write holds of the constants, and the count of the note.
    fn outcome(m: &Model) -> (Vec<(u32, Vec<u8>)>, usize) {
        assert_eq!(m.as_raw().check_coherent(), Ok(()));
        let (again, lost) = written(m);
        (places(&again), lost)
    }

    fn holder(m: &mut Model) -> Entities {
        let to = m.add_definition("to", crate::DefinitionKind::Component);
        Entities::Definition(to.unwrap())
    }

    /// The image of `corpus/2026/image.skp` and `more` beside it, the one at
    /// `k` holding a value.
    fn images(more: usize, k: usize) -> Model {
        let mut m = Model::parse(&corpus("2026/image.skp")).unwrap();
        let first = m.images(Entities::Root).next().unwrap();
        let bytes = m.image(first).unwrap().image().to_vec();
        for i in 1..=more {
            let size = [10.0 * i as f64, 20.0];
            let at = crate::Transform::IDENTITY;
            m.add_image(Entities::Root, bytes.clone(), size, at)
                .unwrap();
        }
        let bytes = patch_constant(&written_bytes(&m), "flag bits on image", k, &[0x80]);
        let m = Model::parse(&bytes.unwrap()).unwrap();
        assert_eq!(m.images(Entities::Root).count(), more + 1);
        assert_eq!(outcome(&m), (vec![(k as u32, vec![0x80])], 0));
        m
    }

    /// The only placement of a list is moved, not removed: its value crosses
    /// no container, so the note counts it.
    #[test]
    fn a_moved_sole_instance_counts_its_value() {
        let file = "2026/box-component.skp";
        let mut m = patched(file, "flag bits on instance", 0, &[0x80]);
        let ids: Vec<_> = m.instances(Entities::Root).collect();
        assert_eq!((ids.len(), outcome(&m)), (1, (vec![(0, vec![0x80])], 0)));
        let to = holder(&mut m);
        m.move_instance(ids[0], to).unwrap();
        assert_eq!(outcome(&m), (vec![], 1));
    }

    #[test]
    fn a_moved_sole_image_counts_its_value() {
        let mut m = images(0, 0);
        let id = m.images(Entities::Root).next().unwrap();
        let to = holder(&mut m);
        m.move_image(id, to).unwrap();
        assert_eq!(outcome(&m), (vec![], 1));
    }

    /// B is in the model throughout: its value is written or counted.
    #[test]
    fn a_removal_then_a_move_loses_no_value_unsaid() {
        let mut m = images(2, 1);
        let ids: Vec<_> = m.images(Entities::Root).collect();
        m.remove_image(ids[0]).unwrap();
        let to = holder(&mut m);
        m.move_image(ids[2], to).unwrap();
        m.remove_image(ids[2]).unwrap();
        let got = outcome(&m);
        assert!(
            got == (vec![(0, vec![0x80])], 0) || got == (vec![], 1),
            "{got:?}"
        );
    }

    /// The writer leaves out a text whose anchor it cannot write whole: the
    /// next one keeps its value.
    #[test]
    fn a_text_left_out_shifts_no_value() {
        let file = "2025/genuine_annotations_2025.skp";
        let bytes = patch_constant(&corpus(file), "constant 0x55f0/0x55f6", 0, &[3]).unwrap();
        let bytes = patch_constant(&bytes, "constant 0x55f0/0x55f6", 1, &[7]).unwrap();
        let mut m = Model::parse(&bytes).unwrap();
        assert_eq!(held(&m).len(), 2);
        let anchor = &mut m.raw.texts[0].anchor;
        (anchor.kind, anchor.second) = (9, None);
        let key = held(&m)[0].0;
        let print = Prints::new(&m.raw).of(&key).unwrap();
        for kept in m.raw.carried.constants.values_mut() {
            kept.print = print;
        }
        let (again, lost) = written(&m);
        let values: Vec<_> = held(&again)
            .into_iter()
            .map(|(k, v)| (k.ordinal, v))
            .collect();
        assert_eq!((values, lost), (vec![(0, vec![7])], 1));
        assert_eq!(again.raw.texts[0].content, m.raw.texts[1].content);
    }

    /// The empty record of a face's first texture placement is kept where it
    /// holds something; that of a later one, or of an edge's, has no place
    /// and is reported.
    #[test]
    fn the_head_of_a_later_placement_is_reported() {
        let mut m = Model::parse(&corpus("2026/box.skp")).unwrap();
        for f in m.raw.geometry.iter_mut().flat_map(|r| &mut r.mesh.faces) {
            f.textures = Box::default();
        }
        let face = m.faces(Entities::Root).nth(2).unwrap();
        let two = vec![crate::FaceTexture::identity(); 2];
        m.face_mut(face).unwrap().set_textures(two).unwrap();
        let bytes = written_bytes(&m);
        let class = "constant 0x2710/0x36b0";
        assert_eq!(occurrences(&bytes, class), 2);
        for (nth, kept) in [(0, 1), (1, 0)] {
            let m = Model::parse(&patch_constant(&bytes, class, nth, &[1]).unwrap()).unwrap();
            assert_eq!(held(&m).len(), kept, "{nth}");
            let reported = m.raw.diagnostics.iter().filter(|d| {
                matches!(d, crate::Diagnostic::Skipped { class: c, .. } if c == "undecoded placement")
            });
            assert_eq!(reported.count(), 1 - kept, "{nth}");
        }
    }

    fn written_bytes(m: &Model) -> Vec<u8> {
        m.to_bytes(&WriteOptions::new()).unwrap().bytes
    }
}

//! The edge uses read for the loops of faces (§6.3, §16.4), where they are
//! not those the writer finds from a loop's vertices.
//!
//! A face the readers made with such a loop is numbered ([`HeldLoops`]), and
//! its uses are kept under that number, so that they stay with the face
//! whatever else of it, or of its container, changes. The uses of a loop are
//! written while the loop runs over the vertices it ran over and each edge
//! they name is in the container with the id and the ends it had.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use super::{Carried, OpaqueField, OpaqueValue, Print};
use crate::entity_order::Listed;
use crate::{Error, Mesh, MeshFace, Model, RawModel};

/// Which of the faces read with loop uses kept for it a face is, if any.
/// Not API.
#[derive(Clone, Copy, Default)]
pub struct HeldLoops(Option<Read>);

#[derive(Clone, Copy)]
struct Read {
    /// The number of the face.
    face: u32,
    /// The persistent id of the face. A copy that has another id is not the
    /// face read.
    pid: u32,
}

/// Always the same text: the number is no value of the face, and the
/// fingerprints are taken of this text.
impl std::fmt::Debug for HeldLoops {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HeldLoops")
    }
}

impl HeldLoops {
    /// The number of `face`, if it is a face read with uses.
    fn of(face: &MeshFace) -> Option<u32> {
        face.held.0.filter(|r| r.pid == face.pid).map(|r| r.face)
    }
}

/// The edge uses of a loop as stored, in the order of a stream file, whose
/// first use leaves the first vertex of the ring. A 2021+ file starts one use
/// earlier, with the one that arrives there; the direction byte has one sense
/// in both.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LoopUses {
    /// Of the points of the loop's ring, in order.
    ring: Print,
    /// The ring ran against the face's normal.
    against: bool,
    /// The uses do not close.
    open: bool,
    /// How many loops the face had.
    loops: usize,
    uses: Vec<HeldUse>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct HeldUse {
    edge: EdgeName,
    /// Its place among the edges of that name, and how many there were.
    nth: (u32, u32),
    dir: u8,
}

/// What tells an edge from the others of its container: its persistent id
/// and the bits of its two ends, meters, in stored order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct EdgeName {
    pid: u32,
    ends: [[u64; 3]; 2],
}

/// The places of the edges of a mesh by name, in order.
struct EdgePlaces(HashMap<EdgeName, Vec<u32>>);

fn name_of(mesh: &Mesh, edge: usize) -> Option<EdgeName> {
    let e = mesh.edges.get(edge)?;
    let point = |v: u32| Some(mesh.vertices.get(v as usize)?.map(f64::to_bits));
    Some(EdgeName {
        pid: e.pid,
        ends: [point(e.v0)?, point(e.v1)?],
    })
}

impl EdgePlaces {
    fn of(mesh: &Mesh) -> EdgePlaces {
        let mut places: HashMap<_, Vec<u32>> = HashMap::with_capacity(mesh.edges.len());
        for i in 0..mesh.edges.len() {
            if let (Some(name), Ok(i)) = (name_of(mesh, i), u32::try_from(i)) {
                places.entry(name).or_default().push(i);
            }
        }
        EdgePlaces(places)
    }

    /// The place of the edge a use names. `None` where the edges of its name
    /// are not as many as were read: which of them is left is not known.
    fn find(&self, u: &HeldUse) -> Option<u32> {
        let held = self.0.get(&u.edge)?;
        let place = held.get(u.nth.0 as usize).copied();
        place.filter(|_| held.len() == u.nth.1 as usize)
    }
}

fn ring_print(ring: &[u32], mesh: &Mesh) -> Print {
    let points = ring.iter().map(|&v| mesh.vertices.get(v as usize));
    let points: Vec<_> = points.map(|p| p.map(|p| p.map(f64::to_bits))).collect();
    Print::of(&points)
}

fn rings(face: &MeshFace) -> impl Iterator<Item = &Vec<u32>> {
    std::iter::once(&face.outer).chain(&face.holes)
}

/// Whether the loop at `at` of `face` runs against the face's normal. Every
/// vertex of the ring must be one of `mesh`.
fn runs_against(face: &MeshFace, at: usize, ring: &[u32], mesh: &Mesh) -> bool {
    crate::archive_build::wound_against(ring, at != 0, face.normal, &mesh.vertices)
}

impl LoopUses {
    /// `uses`, each the place of an edge and a direction byte, of the loop at
    /// `at` of `face`.
    fn read(
        mesh: &Mesh,
        edges: &EdgePlaces,
        face: &MeshFace,
        at: usize,
        uses: &[(u32, u8)],
    ) -> Option<LoopUses> {
        let ring = rings(face).nth(at)?;
        let held: Option<Vec<HeldUse>> = (uses.iter())
            .map(|&(place, dir)| {
                let edge = name_of(mesh, place as usize)?;
                let alike = edges.0.get(&edge)?;
                let nth = alike.iter().position(|&p| p == place)?;
                Some(HeldUse {
                    edge,
                    nth: (u32::try_from(nth).ok()?, u32::try_from(alike.len()).ok()?),
                    dir,
                })
            })
            .collect();
        let ends = uses.iter().filter_map(|&(place, dir)| {
            let e = mesh.edges.get(place as usize)?;
            Some(([e.v0, e.v1], dir))
        });
        let ends: Vec<_> = ends.collect();
        Some(LoopUses {
            ring: ring_print(ring, mesh),
            against: runs_against(face, at, ring, mesh),
            open: crate::mesh::ring_of_uses(&ends).is_none(),
            loops: rings(face).count(),
            uses: held?,
        })
    }

    /// The uses for the loop `ring` at `at` of `face`, by the places the
    /// edges have now, while the loop is as read.
    fn current(
        &self,
        mesh: &Mesh,
        edges: &EdgePlaces,
        face: &MeshFace,
        at: usize,
        ring: &[u32],
    ) -> Option<Vec<(u32, u8)>> {
        if ring_print(ring, mesh) != self.ring {
            return None;
        }
        let uses: Option<Vec<_>> = (self.uses.iter())
            .map(|u| Some((edges.find(u)?, u.dir)))
            .collect();
        // A normal turned since is one the writer turns a loop to.
        let turned = !self.open && !self.against && runs_against(face, at, ring, mesh);
        uses.filter(|_| !turned)
    }

    /// Whether `ring` is still the loop read, though not as read: its points
    /// are, or it is what these uses arrive at, whose edges may have moved;
    /// or it is either of these turned round.
    fn same_loop(&self, mesh: &Mesh, by_pid: &HashMap<u32, Option<u32>>, ring: &[u32]) -> bool {
        let turned: Vec<u32> = ring.iter().rev().copied().collect();
        if [ring, &turned]
            .map(|r| ring_print(r, mesh))
            .contains(&self.ring)
        {
            return true;
        }
        let ends: Option<Vec<_>> = (self.uses.iter())
            .map(|u| {
                let place = by_pid.get(&u.edge.pid).copied().flatten()?;
                let e = mesh.edges.get(place as usize)?;
                Some(([e.v0, e.v1], u.dir))
            })
            .collect();
        let now = ends.and_then(|ends| crate::mesh::ring_as_stored(&ends));
        now.is_some_and(|now| now == ring || now == turned)
    }
}

/// The place of each edge of a mesh by its persistent id, `None` for an id
/// two have; none for the id 0.
fn places_by_pid(mesh: &Mesh) -> HashMap<u32, Option<u32>> {
    let mut out = HashMap::new();
    for (i, e) in mesh.edges.iter().enumerate().filter(|x| x.1.pid != 0) {
        out.entry(e.pid)
            .and_modify(|p| *p = None)
            .or_insert(u32::try_from(i).ok());
    }
    out
}

/// The uses read for the loops of the faces of a mesh, each by the face's
/// place, the loop's place in it and the uses in the order of a stream file.
pub(crate) type OddLoops = Vec<(usize, u32, Vec<(u32, u8)>)>;

/// The uses kept, by the number of the face and the loop's place in it.
pub(crate) type KeptLoops = Vec<(u32, u32, LoopUses)>;

/// Keep the uses `odd` of the loops of `mesh`, and number their faces from
/// `next` on.
pub(crate) fn keep(mesh: &mut Mesh, odd: &OddLoops, next: &mut u32, kept: &mut KeptLoops) {
    if odd.is_empty() {
        return;
    }
    let edges = EdgePlaces::of(mesh);
    for (at, k, uses) in odd {
        let Some(face) = mesh.faces.get(*at) else {
            continue;
        };
        let Some(value) = LoopUses::read(mesh, &edges, face, *k as usize, uses) else {
            continue;
        };
        let number = HeldLoops::of(face).unwrap_or_else(|| {
            *next = next.saturating_add(1);
            *next
        });
        let Some(face) = mesh.faces.get_mut(*at) else {
            continue;
        };
        face.held = HeldLoops(Some(Read {
            face: number,
            pid: face.pid,
        }));
        kept.push((number, *k, value));
    }
}

/// The uses read for a loop that is as read.
#[derive(Debug)]
struct Held {
    /// In the order of a stream file.
    uses: Vec<(u32, u8)>,
    /// They do not close.
    open: bool,
    /// The place the loop was read at.
    from: u32,
}

/// What the loops of a model's faces are written with, each face by its run
/// and place.
#[derive(Debug, Default)]
pub(crate) struct LoopsNow {
    /// The uses read for a loop, by the loop's place in the face.
    held: HashMap<(usize, usize, usize), Held>,
    /// The faces that have every use read for them.
    whole: HashSet<(usize, usize)>,
    /// The faces left out, with the places of the loops that were read open
    /// and are not as read.
    out: BTreeMap<(usize, usize), Vec<usize>>,
}

impl LoopsNow {
    /// The uses read for the loop at `at` of a face, in the order of a stream
    /// file, while it is as read.
    pub(crate) fn uses(&self, (run, face): (usize, usize), at: usize) -> Option<&[(u32, u8)]> {
        self.held.get(&(run, face, at)).map(|x| x.uses.as_slice())
    }

    /// Whether no loop is written with the uses read.
    pub(crate) fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// Whether a write leaves the face out.
    pub(crate) fn leaves_out(&self, face: (usize, usize)) -> bool {
        self.out.contains_key(&face)
    }

    /// Whether the loop at `at` of a face does not close.
    pub(crate) fn is_open(&self, face: (usize, usize), at: usize) -> bool {
        (self.held.get(&(face.0, face.1, at))).is_some_and(|x| x.open)
            || self.out.get(&face).is_some_and(|loops| loops.contains(&at))
    }

    /// Whether a face has every use read for it.
    pub(crate) fn is_whole(&self, face: (usize, usize)) -> bool {
        self.whole.contains(&face)
    }
}

impl Carried {
    pub(crate) fn read_loop_uses(&mut self, kept: KeptLoops) {
        for (face, at, uses) in kept {
            let value = OpaqueValue::Uses(Box::new(uses));
            self.read_opaque_entity(OpaqueField::LoopUses, face.into(), at, value);
        }
    }

    /// The uses kept for the face of a number, by the loop's place.
    fn uses_kept(&self) -> HashMap<u32, Vec<(u32, &LoopUses)>> {
        let mut out: HashMap<u32, Vec<_>> = HashMap::new();
        for (&(field, face, at), value) in self.opaque.entities.iter() {
            // The key holds the number of a face, which is 32 bits.
            let Ok(face) = u32::try_from(face) else {
                continue;
            };
            if let (OpaqueField::LoopUses, OpaqueValue::Uses(uses)) = (field, value) {
                out.entry(face).or_default().push((at, &**uses));
            }
        }
        out.values_mut().for_each(|v| v.sort_by_key(|x| x.0));
        out
    }

    /// How many values are carried for loops' uses.
    pub(super) fn loop_uses(&self) -> usize {
        let fields = self.opaque.entities.keys().map(|k| k.0);
        fields.filter(|&f| f == OpaqueField::LoopUses).count()
    }

    /// What becomes of the uses read for the loops of `model`.
    pub(crate) fn loops_now(&self, model: &RawModel) -> LoopsNow {
        let mut now = LoopsNow::default();
        if self.loop_uses() == 0 {
            return now;
        }
        let kept = self.uses_kept();
        for (r, run) in model.geometry.iter().enumerate() {
            let mesh = &run.mesh;
            let mut edges = None;
            let mut by_pid = None;
            for (f, face) in mesh.faces.iter().enumerate() {
                let Some(read) = HeldLoops::of(face).and_then(|n| kept.get(&n)) else {
                    continue;
                };
                let edges = edges.get_or_insert_with(|| EdgePlaces::of(mesh));
                // The uses not given to a loop yet. A loop takes those of its
                // own place first: another may have moved into one's place.
                let mut left = read.clone();
                let mut unmet = Vec::new();
                for (at, ring) in rings(face).enumerate() {
                    let own = left.iter().position(|x| x.0 as usize == at);
                    let found = own.into_iter().chain(0..left.len()).find_map(|i| {
                        Some((i, left.get(i)?.1.current(mesh, edges, face, at, ring)?))
                    });
                    match found {
                        Some((i, uses)) => {
                            let (from, read) = left.remove(i);
                            let open = read.open;
                            now.held.insert((r, f, at), Held { uses, open, from });
                        }
                        None => unmet.push((at, ring)),
                    }
                }
                if left.is_empty() {
                    now.whole.insert((r, f));
                    continue;
                }
                // A loop read open is so still, whichever edges join the
                // vertices its ring has now.
                let by_pid = by_pid.get_or_insert_with(|| places_by_pid(mesh));
                let mut out = Vec::new();
                left.retain(|(_, read)| {
                    let same = |x: &(usize, &Vec<u32>)| read.same_loop(mesh, by_pid, x.1);
                    let at = unmet.iter().position(same).filter(|_| read.open);
                    out.extend(at.map(|i| unmet.remove(i).0));
                    at.is_none()
                });
                // One whose ring is another is the loop at its place, or any
                // where the loops changed places. It may be gone where the
                // face has fewer loops than it had, but for the outer one.
                let loops = rings(face).count();
                for (from, read) in left.iter().filter(|x| x.1.open) {
                    let own = unmet.iter().position(|x| x.0 == *from as usize);
                    let now = match loops < read.loops {
                        true => own.filter(|_| *from == 0),
                        false => own.or((!unmet.is_empty()).then_some(0)),
                    };
                    out.extend(now.map(|i| unmet.remove(i).0));
                }
                // Any other that lost its uses is written from its ring.
                if !out.is_empty() {
                    now.out.insert((r, f), out);
                }
            }
        }
        now
    }

    /// How many faces read with uses `model` does not write with all of
    /// them, `written` telling those it does: each copy of a face counts,
    /// and a face `model` holds no more counts once.
    pub(crate) fn loop_uses_lost(
        &self,
        model: &RawModel,
        written: impl Fn((usize, usize)) -> bool,
    ) -> usize {
        if self.loop_uses() == 0 {
            return 0;
        }
        let mut gone: HashSet<u32> = self.uses_kept().into_keys().collect();
        let read = gone.clone();
        let mut lost = 0usize;
        for (r, run) in model.geometry.iter().enumerate() {
            for (f, face) in run.mesh.faces.iter().enumerate() {
                if let Some(n) = HeldLoops::of(face).filter(|n| read.contains(n)) {
                    gone.remove(&n);
                    lost = lost.saturating_add(usize::from(!written((r, f))));
                }
            }
        }
        lost.saturating_add(gone.len())
    }

    /// Keep what is held by the content of a container: `now`, which this is
    /// carried for, is `was` without the faces `out`, which a write leaves
    /// out. What held for `was` holds for `now`; what an edit had dropped
    /// stays dropped.
    fn outlast(&mut self, was: &RawModel, now: &RawModel, out: &LoopsNow) {
        let of_list = |f| {
            matches!(
                f,
                OpaqueField::EdgeWithoutVertices | OpaqueField::UnlistedEdges
            )
        };
        let listed = self.opaque.entities.keys().any(|k| of_list(k.0));
        if listed || self.as_read.has_containers() {
            let prints = crate::archive_build::container_prints;
            let prints = prints(was).into_iter().zip(prints(now)).enumerate();
            for (r, (before, after)) in prints.filter(|(_, (a, b))| a != b) {
                if self.as_read.has_containers() {
                    Arc::make_mut(&mut self.as_read).outlast(before, after);
                }
                if listed {
                    self.lists_outlast(now, r, (before, after), |place| {
                        let faces = out.out.keys().filter(|x| x.0 == r);
                        let list = was.carried.entity_order().list(Some(r));
                        faces
                            .filter_map(|x| list.iter().position(|&l| l == Listed::Face(x.1)))
                            .filter(|&i| i < place)
                            .count()
                    });
                }
            }
        }
        self.constants_outlast(was, now, |run, face| {
            let before = out.out.range((run, 0)..(run, face)).count();
            (!out.leaves_out((run, face))).then_some(face.saturating_sub(before))
        });
    }

    /// [`Self::outlast`] for the edges without vertices and those no list
    /// names, of the run at `run`, whose container has the second of
    /// `prints` for the first. `gone` says how many of the first entities of
    /// its list are left out.
    fn lists_outlast(
        &mut self,
        model: &RawModel,
        run: usize,
        (before, after): (u64, u64),
        gone: impl Fn(usize) -> usize,
    ) {
        let entities = Arc::make_mut(&mut self.opaque.entities);
        let field = OpaqueField::EdgeWithoutVertices;
        let of_run = |k: &&(OpaqueField, u64, u32)| k.0 == field && k.1 == before;
        let mut places: Vec<u32> = entities.keys().filter(of_run).map(|k| k.2).collect();
        places.sort_unstable();
        for (k, place) in places.into_iter().enumerate() {
            // The first `k` of the records before it are edges like it.
            let entities_before = (place as usize).saturating_sub(k);
            if let Some(edge) = entities.remove(&(field, before, place)) {
                let gone = u32::try_from(gone(entities_before)).unwrap_or(u32::MAX);
                let place = place.saturating_sub(gone);
                entities.insert((field, after, place), edge);
            }
        }
        let field = OpaqueField::UnlistedEdges;
        if let Some(OpaqueValue::Unlisted(mut read)) = entities.remove(&(field, before, 0)) {
            // One that no face left uses has no place but the list.
            let used = edges_used(model, run);
            read.places.retain(|e| used.contains(e));
            if !read.places.is_empty() {
                entities.insert((field, after, 0), OpaqueValue::Unlisted(read));
            }
        }
    }
}

/// The edges the faces of the run at `run` are written with.
fn edges_used(model: &RawModel, run: usize) -> HashSet<usize> {
    let Some(run_held) = model.geometry.get(run) else {
        return HashSet::new();
    };
    let mesh = &run_held.mesh;
    let now = model.carried.loops_now(model);
    let by_ends = crate::stream_build::edges_by_ends(&mesh.edges);
    let mut used = HashSet::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        for (at, ring) in rings(face).enumerate() {
            let uses = match now.uses((run, f), at) {
                Some(uses) => Cow::Borrowed(uses),
                None => Cow::Owned(crate::stream_build::derived_uses(
                    ring,
                    &mesh.edges,
                    &by_ends,
                )),
            };
            used.extend(uses.iter().map(|u| u.0 as usize));
        }
    }
    used
}

/// `model` without the faces a write leaves out, and their number: those
/// with a loop that was read open and whose uses are no longer those of its
/// edges. What was theirs goes as when a face is removed; what is carried
/// for the rest of their containers stays. The note of a face left out is
/// the caller's to count; [`Carried::loop_uses_lost`] does not.
pub(crate) fn without_open_loops(model: &RawModel) -> Result<(Cow<'_, RawModel>, usize), Error> {
    let now = model.carried.loops_now(model);
    if now.out.is_empty() {
        return Ok((Cow::Borrowed(model), 0));
    }
    // The removal takes a model whose indices fit together.
    crate::archive_build::validate_followed(model)?;
    let mut left = Model::from_raw(model.clone());
    left.take_faces(now.out.keys().copied());
    let mut left = left.into_raw();

    let faces = |m: &RawModel| -> HashSet<u32> {
        let faces = m.geometry.iter().flat_map(|run| &run.mesh.faces);
        faces.filter_map(HeldLoops::of).collect()
    };
    let (before, after) = (faces(model), faces(&left));
    let mut carried = std::mem::take(&mut left.carried);
    if before != after {
        Arc::make_mut(&mut carried.opaque.entities).retain(|k, _| {
            let gone = |n: &u32| before.contains(n) && !after.contains(n);
            k.0 != OpaqueField::LoopUses || !u32::try_from(k.1).is_ok_and(|n| gone(&n))
        });
    }
    left.carried = carried.clone();
    carried.outlast(model, &left, &now);
    left.carried = carried;
    Ok((Cow::Owned(left), now.out.len()))
}

impl Model {
    /// Make a change of persistent ids after which the loops whose uses were
    /// as read still have them, and a face read with uses is still that face.
    pub(crate) fn carry_loops<R>(&mut self, change: impl FnOnce(&mut Model) -> R) -> R {
        if self.tables.holding_loops || self.raw.carried.loop_uses() == 0 {
            return change(self);
        }
        let raw = &*self.raw;
        let now = raw.carried.loops_now(raw);
        let runs = raw.geometry.iter().enumerate();
        let faces: Vec<(usize, usize, u32)> = runs
            .flat_map(|(r, run)| {
                let faces = run.mesh.faces.iter().enumerate();
                faces.filter_map(move |(f, face)| Some((r, f, HeldLoops::of(face)?)))
            })
            .collect();
        self.tables.holding_loops = true;
        let out = change(self);
        self.tables.holding_loops = false;

        let raw = &mut *self.raw;
        let mut next = faces.iter().map(|x| x.2).max().unwrap_or(0);
        let last = raw.carried.uses_kept().into_keys().max();
        next = next.max(last.unwrap_or(0));
        let mut named: HashSet<u32> = HashSet::new();
        // What the copies of a face, after the first, take over.
        let mut copied: HashMap<u32, Vec<(u32, OpaqueValue)>> = HashMap::new();
        if !faces.iter().all(|x| named.insert(x.2)) {
            for (&(field, face, at), value) in raw.carried.opaque.entities.iter() {
                let face = u32::try_from(face).ok();
                if let (OpaqueField::LoopUses, Some(face)) = (field, face) {
                    let of = copied.entry(face).or_default();
                    of.push((at, value.clone()));
                }
            }
        }
        named.clear();
        let mut places: Option<(usize, EdgePlaces)> = None;
        for (r, f, was) in faces {
            // Of two copies of a face the second gets uses of its own: their
            // edges may have got different ids.
            let number = if named.insert(was) {
                was
            } else {
                next = next.saturating_add(1);
                next
            };
            let Some(run) = raw.geometry.get_mut(r) else {
                continue;
            };
            let mesh = &mut run.mesh;
            let Some(face) = mesh.faces.get_mut(f) else {
                continue;
            };
            face.held = HeldLoops(Some(Read {
                face: number,
                pid: face.pid,
            }));
            let mesh = &*mesh;
            let Some(face) = mesh.faces.get(f) else {
                continue;
            };
            let entities = Arc::make_mut(&mut raw.carried.opaque.entities);
            if number != was {
                for (at, value) in copied.get(&was).into_iter().flatten() {
                    let key = (OpaqueField::LoopUses, number.into(), *at);
                    entities.insert(key, value.clone());
                }
            }
            for at in 0..=face.holes.len() {
                let Some(held) = now.held.get(&(r, f, at)) else {
                    continue;
                };
                if places.as_ref().is_none_or(|p| p.0 != r) {
                    places = Some((r, EdgePlaces::of(mesh)));
                }
                let edges = places.as_ref().map(|p| &p.1);
                let read = edges.and_then(|e| LoopUses::read(mesh, e, face, at, &held.uses));
                if let Some(read) = read {
                    let key = (OpaqueField::LoopUses, number.into(), held.from);
                    entities.insert(key, OpaqueValue::Uses(Box::new(read)));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::constants::{ConstKey, ConstOwner, Prints, TableId};
    use super::super::Kept;
    use super::*;
    use crate::{Entities, Owner, Release, WriteOptions};

    /// The square whose stream file is read with its loop's second and third
    /// uses traded.
    fn open_square() -> Model {
        let mut m = Model::new();
        let square = [[0.0; 3], [9.0, 0.0, 0.0], [9.0, 9.0, 0.0], [0.0, 9.0, 0.0]];
        m.add_face(Entities::Root, &square, &[]).unwrap();
        let (mut last, mut kept) = (0, Vec::new());
        let r = m.raw.geometry.len() - 1;
        let mesh = &mut m.raw.geometry[r].mesh;
        let by_ends = crate::stream_build::edges_by_ends(&mesh.edges);
        let mut uses =
            crate::stream_build::derived_uses(&mesh.faces[0].outer, &mesh.edges, &by_ends);
        uses.swap(1, 2);
        let ends = |&(e, dir): &(u32, u8)| {
            let e = &mesh.edges[e as usize];
            ([e.v0, e.v1], dir)
        };
        let ends: Vec<_> = uses.iter().map(ends).collect();
        mesh.faces[0].outer = crate::mesh::ring_as_stored(&ends).unwrap();
        keep(mesh, &vec![(0, 0, uses)], &mut last, &mut kept);
        m.raw.carried.read_loop_uses(kept);
        m
    }

    fn held(m: &Model) -> Option<Vec<(u32, u8)>> {
        let r = m.raw.geometry.len() - 1;
        let now = m.raw.carried.loops_now(&m.raw);
        now.uses((r, 0), 0).map(<[_]>::to_vec)
    }

    /// New ids for the face and its edges, one call each, leave the loop its
    /// uses, and an edited one is still a loop that was read.
    #[test]
    fn uses_follow_new_ids() {
        let mut m = open_square();
        let was = held(&m);
        assert!(was.is_some());
        let r = m.raw.geometry.len() - 1;
        let top = m.raw.max_pid();
        m.carry_id(Owner::Face(r, 0), |m| {
            m.raw.geometry[r].mesh.faces[0].pid = top + 1;
        });
        assert_eq!(held(&m), was);
        for e in 0..4 {
            m.carry_id(Owner::Edge(r, e), |m| {
                m.raw.geometry[r].mesh.edges[e].pid = top + 2 + e as u32;
            });
            assert_eq!(held(&m), was, "edge {e}");
        }
        assert_eq!(m.raw.carried.loop_uses(), 1);

        let v = m.vertices(Entities::Root).next().unwrap();
        m.set_point(v, [-1.0, -1.0, 0.0]).unwrap();
        assert!(held(&m).is_none());
        for release in [Release::R2017, Release::R2027] {
            let options = WriteOptions::new().release(release);
            let back = Model::parse(&m.to_bytes(&options).unwrap().bytes).unwrap();
            assert_eq!(back.faces(Entities::Root).count(), 0);
        }
    }

    /// Two copies of a face, one of whose edges then differ in their ids.
    #[test]
    fn copies_of_a_face_get_uses_of_their_own() {
        let mut m = open_square();
        let r = m.raw.geometry.len() - 1;
        let mut copy = m.raw.geometry[r].clone();
        copy.def_index = Some(1);
        m.raw.geometry.insert(0, copy);
        let mut m = Model::from_raw(m.into_raw());
        let of = |m: &Model, r| {
            let now = m.raw.carried.loops_now(&m.raw);
            now.uses((r, 0), 0).map(<[_]>::to_vec)
        };
        let was = of(&m, 0);
        assert!(was.is_some() && of(&m, r + 1) == was);
        let top = m.raw.max_pid();
        m.carry_id(Owner::Edge(0, 0), |m| {
            m.raw.geometry[0].mesh.edges[0].pid = top + 1;
        });
        assert_eq!(of(&m, 0), was);
        assert_eq!(of(&m, r + 1), was);
    }

    /// The model read from a 2017 file of [`open_square`], a triangle
    /// apart from it; and its run.
    fn two_faces() -> (Model, usize) {
        let mut m = open_square();
        let far = [[20.0, 0.0, 0.0], [29.0, 0.0, 0.0], [29.0, 9.0, 0.0]];
        m.add_face(Entities::Root, &far, &[]).unwrap();
        let options = WriteOptions::new().release(Release::R2017);
        let m = Model::parse(&m.to_bytes(&options).unwrap().bytes).unwrap();
        let r = root(&m.raw);
        assert_eq!(m.raw.geometry[r].mesh.faces.len(), 2);
        assert!(m.raw.carried.loops_now(&m.raw).is_open((r, 0), 0));
        (m, r)
    }

    fn root(m: &RawModel) -> usize {
        m.geometry
            .iter()
            .position(|r| r.def_index.is_none())
            .unwrap()
    }

    fn reversed(m: &Model) -> Model {
        let mut m = m.clone();
        let face = m.faces(Entities::Root).next().unwrap();
        m.face_mut(face).unwrap().reverse().unwrap();
        m
    }

    /// What is read from the file of `m` of `release`, and the number of
    /// undecoded fields and constants its notes count.
    fn written(m: &Model, release: Release) -> (Model, usize) {
        let options = WriteOptions::new().release(release);
        let w = m.to_bytes(&options).unwrap();
        let notes = w.notes.iter().filter(|n| {
            matches!(
                n.kind(),
                crate::NoteKind::CarriedValueReplaced(
                    crate::CarriedFamily::UndecodedField | crate::CarriedFamily::Constant
                )
            )
        });
        let count = notes.map(|n| n.count().unwrap_or(0)).sum();
        (Model::parse(&w.bytes).unwrap(), count)
    }

    /// The places of the edges without vertices of `m`, each with its id.
    fn endless(m: &Model) -> Vec<(u32, u32)> {
        let held = m.raw.carried.opaque.entities.iter();
        let mut out: Vec<_> = held
            .filter_map(|(k, v)| match v {
                OpaqueValue::Edge(e) => Some((k.2, e.pid)),
                _ => None,
            })
            .collect();
        out.sort_unstable();
        out
    }

    /// Edges without vertices stay in the list a face is left out of, each
    /// after the entity it came after; an edit of the list drops them.
    #[test]
    fn edges_without_vertices_outlast_a_face_left_out() {
        let (mut m, r) = two_faces();
        let print = crate::archive_build::container_prints(&m.raw)[r];
        let top = m.raw.max_pid();
        // Seven edges and two faces: before the faces, between and after.
        for (n, place) in [0, 8, 10, 11].into_iter().enumerate() {
            let edge = crate::carried::EndlessEdge {
                pid: top + 1 + n as u32,
                flags: 0x06,
                layer: 0,
                material: 0,
            };
            let field = OpaqueField::EdgeWithoutVertices;
            let carried = &mut m.raw.carried;
            carried.read_opaque_entity(field, print, place, OpaqueValue::Edge(edge));
        }
        m.forget_pids();
        let ids = [top + 1, top + 2, top + 3, top + 4];
        let at = |places: [u32; 4]| places.into_iter().zip(ids).collect::<Vec<_>>();
        let (back, lost) = written(&m, Release::R2017);
        assert_eq!((endless(&back), lost), (at([0, 8, 10, 11]), 0), "premise");

        let turned = reversed(&m);
        let (back, lost) = written(&turned, Release::R2017);
        assert_eq!(back.faces(Entities::Root).count(), 1);
        assert_eq!((endless(&back), lost), (at([0, 8, 9, 10]), 1));

        let mut edited = turned;
        edited
            .add_edge(Entities::Root, [50.0, 0.0, 0.0], [51.0, 0.0, 0.0])
            .unwrap();
        let (back, lost) = written(&edited, Release::R2017);
        assert_eq!((endless(&back), lost), (vec![], 5));
    }

    /// The edges no entity list names, too, but for one that only the face
    /// left out would have stored.
    #[test]
    fn unlisted_edges_outlast_a_face_left_out() {
        let (mut m, r) = two_faces();
        let field = OpaqueField::UnlistedEdges;
        let print = crate::archive_build::container_prints(&m.raw)[r];
        let mesh = &m.raw.geometry[r].mesh;
        let far = |e: &crate::MeshEdge| mesh.vertices[e.v0 as usize][0] > 0.4;
        let ours = mesh.edges.iter().position(|e| !far(e)).unwrap();
        let theirs = mesh.edges.iter().position(far).unwrap();
        let ends = |e: usize| {
            let e = &mesh.edges[e];
            [e.v0, e.v1].map(|v| mesh.vertices[v as usize])
        };
        let expected = ends(theirs);
        let mut places = vec![ours, theirs];
        places.sort_unstable();
        let edges = crate::carried::entities::edges_print(mesh, Some(r), &m.raw.edge_textures);
        let value = crate::carried::UnlistedEdges { edges, places };
        let value = OpaqueValue::Unlisted(Box::new(value));
        m.raw.carried.read_opaque_entity(field, print, 0, value);
        let unlisted = |m: &Model| -> Vec<[[f64; 3]; 2]> {
            let r = root(&m.raw);
            let held = m.raw.carried.unlisted_of_runs(&m.raw);
            let places = held.get(&r).map_or(&[][..], |at| &at.places);
            let mesh = &m.raw.geometry[r].mesh;
            let ends = places.iter().map(|&e| {
                let e = &mesh.edges[e];
                [e.v0, e.v1].map(|v| mesh.vertices[v as usize])
            });
            ends.collect()
        };
        let (back, lost) = written(&m, Release::R2017);
        assert_eq!((unlisted(&back).len(), lost), (2, 0), "premise");
        let (back, lost) = written(&reversed(&m), Release::R2017);
        assert_eq!((unlisted(&back), lost), (vec![expected], 1));
    }

    /// The box of a container, or the lack of one, is that read.
    #[test]
    fn the_box_of_a_container_outlasts_a_face_left_out() {
        let (mut m, r) = two_faces();
        let print = crate::archive_build::container_prints(&m.raw)[r];
        Arc::make_mut(&mut m.raw.carried.as_read).read_container(print, Some([7.0; 6]), None);
        let turned = reversed(&m);
        let (now, faces) = without_open_loops(&turned.raw).unwrap();
        assert_eq!(faces, 1);
        let print = crate::archive_build::container_prints(&now)[r];
        assert_eq!(now.carried.as_read().container(print), Some(Some([7.0; 6])));
    }

    /// A constant of a face goes with its face to the place that one gets;
    /// that of the face left out goes.
    #[test]
    fn constants_of_faces_outlast_a_face_left_out() {
        use crate::constants::{EntityKind, OwnerKind, StreamField, STREAM};
        let (m, r) = two_faces();
        // An edge of the open loop that its ring does not name.
        let ring = &m.raw.geometry[r].mesh.faces[0].outer;
        let sides: HashSet<_> = (0..ring.len())
            .map(|k| (ring[k], ring[(k + 1) % ring.len()]))
            .collect();
        let named =
            |e: &crate::MeshEdge| sides.contains(&(e.v0, e.v1)) || sides.contains(&(e.v1, e.v0));
        let edges = &m.raw.geometry[r].mesh.edges;
        let bare = edges.iter().position(|e| !named(e)).unwrap();
        let bare = m.edges(Entities::Root).nth(bare).unwrap();
        let field = StreamField::DrawbaseSoft;
        let of = OwnerKind::Entities(EntityKind::Drawn);
        let row = (STREAM.iter()).position(|x| x.field == field && x.owner == of);
        let owner = ConstOwner::Entities {
            container: None,
            kind: EntityKind::Face,
        };
        let key = |ordinal| ConstKey {
            table: TableId::Stream(row.unwrap()),
            owner,
            ordinal,
        };
        let held = |m: &Model| -> Vec<(u32, Vec<u8>)> {
            let all = m
                .raw
                .carried
                .constants
                .iter()
                .filter(|x| x.0.owner == owner);
            all.map(|(k, v)| (k.ordinal, v.value.clone())).collect()
        };
        let with = |values: &[(u32, u8)]| {
            let mut m = m.clone();
            for &(n, value) in values {
                let print = Prints::new(&m.raw).of(&key(n)).unwrap();
                let value = vec![value];
                m.raw
                    .carried
                    .constants
                    .insert(key(n), Kept { print, value });
            }
            m
        };
        let (back, lost) = written(&with(&[(0, 5), (1, 6)]), Release::R2017);
        assert_eq!((held(&back), lost), (vec![(0, vec![5]), (1, vec![6])], 0));

        let mut cut = with(&[(0, 5), (1, 6)]);
        cut.remove_edge(bare).unwrap();
        assert_eq!(cut.faces(Entities::Root).count(), 2);
        let (back, lost) = written(&cut, Release::R2017);
        assert_eq!((held(&back), lost), (vec![(0, vec![6])], 1));

        // The user's own edit of a face drops both, and says so.
        let far = cut.faces(Entities::Root).nth(1).unwrap();
        cut.face_mut(far).unwrap().reverse().unwrap();
        let (back, lost) = written(&cut, Release::R2017);
        assert_eq!((held(&back), lost), (vec![], 3));
    }
}

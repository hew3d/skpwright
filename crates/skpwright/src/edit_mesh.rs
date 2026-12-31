//! Geometry input: edges, faces and curves from points, and changing them.

use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

use crate::edit::gone;
use crate::edit_draw::{drawn_mut, in_run, painted_mut};
use crate::handles::Container;
use crate::mesh::{arc_parameter, dot};
use crate::tables::Elem;
use crate::twin::Length;
use crate::weld::{pair, Weld};
use crate::{
    Arc, Curve, CurveArc, CurveId, EdgeId, Entities, EntityId, Error, FaceId, FaceTexture,
    Material, MaterialId, MeshEdge, MeshFace, Model, Owner, OwnerId, VertexId, METERS_PER_INCH,
};

/// The Newell sum of a loop in units of its extent below which its
/// direction is only rounding.
pub(crate) const NO_AREA: f64 = 4.0 * f64::EPSILON;

fn finite(points: &[[f64; 3]]) -> Result<(), Error> {
    if points.iter().flatten().all(|x| x.is_finite()) {
        return Ok(());
    }
    Err(Error::invalid_input("a coordinate is not finite".into()))
}

/// The points of a loop without repeats, the closing one included.
fn cleaned(points: &[[f64; 3]]) -> Result<Vec<[f64; 3]>, Error> {
    finite(points)?;
    let mut ring = points.to_vec();
    ring.dedup();
    while ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
    if ring.len() < 3 {
        return Err(Error::invalid_input(
            "a loop has fewer than three points".into(),
        ));
    }
    Ok(ring)
}

/// The Newell sum of a loop, taken from its first point and in units of its
/// extent.
#[cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]
pub(crate) fn newell(ring: &[[f64; 3]]) -> [f64; 3] {
    let Some(&o) = ring.first() else {
        return [0.0; 3];
    };
    let from = |p: [f64; 3]| [p[0] - o[0], p[1] - o[1], p[2] - o[2]];
    let extent = (ring.iter().flat_map(|&p| from(p))).fold(0.0f64, |e, x| e.max(x.abs()));
    let mut n = [0.0; 3];
    if extent == 0.0 {
        return n;
    }
    for (&p, &q) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let a = from(p).map(|x| x / extent);
        let b = from(q).map(|x| x / extent);
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

/// The unit normal about which a loop runs counter-clockwise.
pub(crate) fn unit_normal(ring: &[[f64; 3]]) -> Result<[f64; 3], Error> {
    let n = newell(ring);
    let length = dot(n, n).sqrt();
    if length > NO_AREA && length.is_finite() {
        return Ok(n.map(|x| x / length));
    }
    Err(Error::invalid_input("the loop bounds no area".into()))
}

/// Which way a loop runs about a normal: positive counter-clockwise, 0 for
/// neither.
fn turn(ring: &[[f64; 3]], normal: [f64; 3]) -> f64 {
    let about = dot(newell(ring), normal);
    if about.abs() > NO_AREA {
        about
    } else {
        0.0
    }
}

/// A chain through member edges: each edge's place in the list of members
/// and whether it runs against the chain.
type Chain = Vec<(usize, bool)>;

/// The one open or closed chain edges form, given by their ends, and run
/// through from where `start` says, of the vertices it may start at. At the
/// start of a closed chain it goes to the neighbor `ahead` puts first.
fn chain(
    ends: &[[u32; 2]],
    start: impl FnOnce(&[u32]) -> Result<u32, Error>,
    ahead: impl Fn(u32) -> f64,
) -> Result<Chain, Error> {
    let broken = || Error::invalid_input("the edges do not form one chain".into());
    let mut at: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, &[a, b]) in ends.iter().enumerate() {
        if a == b {
            return Err(broken());
        }
        at.entry(a).or_default().push(i);
        at.entry(b).or_default().push(i);
    }
    if ends.is_empty() || at.values().any(|e| e.len() > 2) {
        return Err(broken());
    }
    let mut starts: Vec<u32> = at.iter().filter(|x| x.1.len() == 1).map(|x| *x.0).collect();
    if starts.is_empty() {
        starts.extend(at.keys());
    } else if starts.len() != 2 {
        return Err(broken());
    }
    starts.sort_unstable();
    let mut vertex = start(&starts)?;
    let beyond = |i: usize, v: u32| {
        if ends[i][0] == v {
            ends[i][1]
        } else {
            ends[i][0]
        }
    };
    // A vertex the chains do not meet ends the walk short, which is broken.
    let mut next = (at.get(&vertex).into_iter().flatten().copied())
        .min_by(|&i, &j| ahead(beyond(i, vertex)).total_cmp(&ahead(beyond(j, vertex))));
    let mut out = Vec::with_capacity(ends.len());
    while let Some(i) = next.filter(|_| out.len() < ends.len()) {
        out.push((i, ends[i][0] != vertex));
        vertex = beyond(i, vertex);
        next = at
            .get(&vertex)
            .into_iter()
            .flatten()
            .copied()
            .find(|&j| j != i);
    }
    // Several closed chains, or an open one beside closed ones.
    let mut met = vec![false; ends.len()];
    let once = |&(i, _): &(usize, bool)| !std::mem::replace(&mut met[i], true);
    if out.len() != ends.len() || !out.iter().all(once) {
        return Err(broken());
    }
    Ok(out)
}

/// The chain of a plain curve's edges, which are at `members` in the edge
/// list: it runs the way most of them do, a closed one from the start of
/// the first in the list.
fn plain_chain(ends: &[[u32; 2]], members: &[usize]) -> Result<Chain, Error> {
    let first = (0..ends.len()).min_by_key(|&i| members[i]).map(|i| ends[i]);
    let start = |starts: &[u32]| {
        let [a, _] = first.unwrap_or_default();
        Ok(if starts.contains(&a) { a } else { starts[0] })
    };
    let mut chain = chain(ends, start, |_| 0.0)?;
    let against = chain.iter().filter(|x| x.1).count();
    if 2 * against > chain.len() {
        chain.reverse();
        chain.iter_mut().for_each(|x| x.1 = !x.1);
    }
    Ok(chain)
}

/// By vertex, the places in a list of edges of those that meet there, in
/// order.
pub(crate) struct EdgesAt(HashMap<u32, Vec<usize>>);

impl EdgesAt {
    #[cfg_attr(
        not(test),
        deny(
            clippy::indexing_slicing,
            clippy::arithmetic_side_effects,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::string_slice
        )
    )]
    pub(crate) fn of(ends: &[[u32; 2]]) -> EdgesAt {
        let mut at: HashMap<u32, Vec<usize>> = HashMap::new();
        for (i, &[a, b]) in ends.iter().enumerate() {
            at.entry(a).or_default().push(i);
            if a != b {
                at.entry(b).or_default().push(i);
            }
        }
        EdgesAt(at)
    }
}

/// How many edges an open chain passes from its free end `end` before it
/// reaches the first edge in `ends`, whose edges `at` holds by vertex.
#[cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]
pub(crate) fn edges_to_first(ends: &[[u32; 2]], at: &EdgesAt, end: u32) -> usize {
    let (mut vertex, mut from) = (end, usize::MAX);
    for passed in 0..ends.len() {
        let meeting = at.0.get(&vertex).map_or(&[][..], Vec::as_slice);
        let next = meeting.iter().copied().find(|&i| i != from);
        match next {
            Some(0) | None => return passed,
            Some(i) => {
                let Some(&[a, b]) = ends.get(i) else {
                    return passed;
                };
                vertex = if a == vertex { b } else { a };
                from = i;
            }
        }
    }
    ends.len()
}

/// The arc as the raw structs hold it, stored as given: only a number
/// that is not finite is refused, since a point on the arc could then not
/// be placed.
fn raw_arc(arc: &CurveArc) -> Result<Arc, Error> {
    finite(&[
        arc.center,
        arc.normal,
        arc.x_axis,
        arc.y_axis,
        [arc.radius, arc.start_rad, arc.end_rad],
    ])?;
    let mut raw = Arc {
        normal: arc.normal,
        start_rad: arc.start_rad,
        end_rad: arc.end_rad,
        ..Default::default()
    };
    raw.set_center_in(arc.center);
    raw.set_x_axis_in(arc.x_axis);
    raw.set_y_axis_in(arc.y_axis);
    raw.set_radius_in(arc.radius);
    Ok(raw)
}

/// Points of a container's mesh: loops as its vertices, and the edge drawn
/// last.
struct Laid {
    run: usize,
    rings: Vec<Vec<u32>>,
    edge: u32,
}

impl Model {
    /// The lookups of a container's mesh, which is that of the run at `run`.
    fn weld(&mut self, within: Entities, run: usize) -> &mut Weld {
        let mesh = &self.raw.geometry[run].mesh;
        (self.tables.welds.entry(Container::of(within))).or_insert_with(|| Weld::of(mesh))
    }

    /// Drop what is kept of where a container's vertices and edges are.
    /// Every removal from its vertex or edge list calls this.
    pub(crate) fn forget_weld(&mut self, within: Entities) {
        self.tables.welds.remove(&Container::of(within));
    }

    /// Put chains of points into a mesh, using the vertices and edges it
    /// has at those places and adding the others; closed ones get the edge
    /// back to their first point too.
    fn lay(
        &mut self,
        within: Entities,
        chains: &[Vec<[f64; 3]>],
        closed: bool,
    ) -> Result<Laid, Error> {
        let run = self.run_of_container(within)?;
        let mut weld = std::mem::take(self.weld(within, run));
        let laid = self.carry(|m| m.lay_with(within, run, &mut weld, chains, closed));
        self.tables.welds.insert(Container::of(within), weld);
        laid
    }

    fn lay_with(
        &mut self,
        within: Entities,
        run: usize,
        weld: &mut Weld,
        chains: &[Vec<[f64; 3]>],
        closed: bool,
    ) -> Result<Laid, Error> {
        // What is to be added is found before anything is.
        let mesh = &self.raw.geometry[run].mesh;
        let (vertices, edges) = (mesh.vertices.len(), mesh.edges.len());
        let points: usize = chains.iter().map(Vec::len).sum();
        if vertices.max(edges) + points > u32::MAX as usize {
            return Err(Error::limit("the mesh has no room left".into()));
        }
        let mut added = Weld::default();
        let mut new_points = Vec::new();
        let mut rings = Vec::with_capacity(chains.len());
        for chain in chains {
            let ring = chain.iter().map(|&p| {
                let held = weld.vertex(p).or_else(|| added.vertex(p));
                held.unwrap_or_else(|| {
                    let v = (vertices + new_points.len()) as u32;
                    added.put(p, v);
                    new_points.push(p);
                    v
                })
            });
            rings.push(ring.collect::<Vec<u32>>());
        }
        let held = weld.edges(mesh);
        let mut new_edges: Vec<(u32, u32)> = Vec::new();
        let mut added = HashMap::new();
        let mut edge = 0;
        for ring in &rings {
            let last = ring.len() - usize::from(!closed);
            for k in 0..last {
                let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
                let known = held.get(&pair(a, b)).or_else(|| added.get(&pair(a, b)));
                edge = known.copied().unwrap_or_else(|| {
                    let at = (edges + new_edges.len()) as u32;
                    added.insert(pair(a, b), at);
                    new_edges.push((a, b));
                    at
                });
            }
        }
        let laid = Laid { run, rings, edge };
        if new_edges.is_empty() {
            return Ok(laid);
        }
        let pids = (0..new_points.len() + new_edges.len())
            .map(|_| self.next_pid())
            .collect::<Result<Vec<u32>, Error>>()?;
        let (point_pids, edge_pids) = pids.split_at(new_points.len());
        self.changed = true;
        let c = Container::of(within);
        let run = &mut self.raw.adding(Some(run)).geometry[run];
        weld.complete(run);
        let mesh = &mut run.mesh;
        for (&p, &pid) in new_points.iter().zip(point_pids) {
            let at = mesh.vertices.len();
            mesh.vertices.push(p.map(|x| x * METERS_PER_INCH));
            mesh.vertices_in.push(p);
            mesh.vertex_pids.push(pid);
            self.tables.elements.push(c, Elem::Vertex, at);
            weld.put(p, at as u32);
        }
        for (&(v0, v1), &pid) in new_edges.iter().zip(edge_pids) {
            let at = mesh.edges.len();
            mesh.edges.push(MeshEdge {
                pid,
                v0,
                v1,
                ..Default::default()
            });
            self.tables.elements.push(c, Elem::Edge, at);
        }
        weld.edges(mesh).extend(added);
        Ok(laid)
    }

    /// Draw an edge between two points, in inches. A vertex already at
    /// exactly one of them is used, and an edge that joins them already is
    /// returned. Two equal points are
    /// [`ErrorKind::InvalidInput`](crate::ErrorKind).
    pub fn add_edge(
        &mut self,
        within: Entities,
        a: [f64; 3],
        b: [f64; 3],
    ) -> Result<EdgeId, Error> {
        finite(&[a, b])?;
        if a == b {
            return Err(Error::invalid_input("the edge has no length".into()));
        }
        let laid = self.lay(within, &[vec![a, b]], false)?;
        Ok(self.edge_at(Container::of(within), laid.edge as usize))
    }

    /// Draw a face from its outer loop and the loops of its holes, in
    /// inches, with the edges that are not there yet. Points weld to the
    /// vertices at exactly the same place.
    ///
    /// The front of the face is the side from which the outer loop runs
    /// counter-clockwise; a hole may run either way and is kept clockwise
    /// about the normal, as a face read from a file holds it. Repeated and
    /// closing points are dropped. A loop of fewer than three points or of
    /// no area
    /// is [`ErrorKind::InvalidInput`](crate::ErrorKind). Nothing else is
    /// checked: not that the points are in one plane, that a loop does not
    /// cross itself, or that a hole lies in the outer loop.
    pub fn add_face(
        &mut self,
        within: Entities,
        outer: &[[f64; 3]],
        holes: &[&[[f64; 3]]],
    ) -> Result<FaceId, Error> {
        self.check_container(within)?;
        let outer = cleaned(outer)?;
        let normal = unit_normal(&outer)?;
        let mut loops = vec![outer];
        for hole in holes {
            let mut hole = cleaned(hole)?;
            match turn(&hole, normal) {
                t if t < 0.0 => {}
                t if t > 0.0 => hole.reverse(),
                _ => {
                    return Err(Error::invalid_input(
                        "a hole bounds no area of the face".into(),
                    ))
                }
            }
            loops.push(hole);
        }
        let pid = self.next_pid()?;
        let laid = self.lay(within, &loops, true)?;
        let mut rings = laid.rings.into_iter();
        let face = MeshFace {
            pid,
            outer: rings.next().unwrap_or_default(),
            holes: rings.collect(),
            normal,
            ..Default::default()
        };
        let (within, n) =
            self.push_element(within, Elem::Face, laid.run, |r| &mut r.mesh.faces, face);
        Ok(FaceId { within, n })
    }

    /// Make a curve of edges that form one open or closed chain, given in
    /// any order; with `arc`, an arc or a circle, stored as given.
    ///
    /// Edges that do not form one chain, an edge that is in a curve
    /// already, and an arc with a number that is not finite are
    /// [`ErrorKind::InvalidInput`](crate::ErrorKind). An arc need not be
    /// circular, its radius need not be the length of its x axis, and its
    /// start need not lie on the chain; `Model::validate` reports each.
    ///
    /// The edges are put in the order of the chain within the places they
    /// have among the container's edges, and turned to run along it. An
    /// arc's open chain runs from the end whose parameter on the arc is
    /// nearer its start angle, a closed one from the vertex nearest it
    /// toward increasing parameter; a plain curve runs the way most of its
    /// edges do.
    ///
    /// [`CurveRef::edges`](crate::CurveRef::edges) takes an arc's ends by
    /// the rule a file follows: for an arc whose start angle falls inside
    /// its chain it starts where that rule puts the first end, which can
    /// be the end opposite the one the chain was filed from.
    pub fn add_curve(
        &mut self,
        within: Entities,
        edges: &[EdgeId],
        arc: Option<CurveArc>,
    ) -> Result<CurveId, Error> {
        self.check_container(within)?;
        let raw = arc.as_ref().map(raw_arc).transpose()?;
        let mut members = Vec::with_capacity(edges.len());
        let mut ends = Vec::with_capacity(edges.len());
        let mut given = HashSet::new();
        for &id in edges {
            let edge = self.edge(id).ok_or_else(|| gone("edge"))?;
            if id.within != Container::of(within) {
                return Err(Error::invalid_input(
                    "an edge is in another container".into(),
                ));
            }
            if edge.curve().is_some() {
                return Err(Error::invalid_input("an edge is in a curve already".into()));
            }
            if !given.insert(id) {
                return Err(Error::invalid_input("an edge is given twice".into()));
            }
            let Some(Owner::Edge(_, at)) = self.raw_owner(id.into()) else {
                return Err(gone("edge"));
            };
            members.push(at);
            ends.push(edge.ends().map(|v| self.vertex_position(v)));
        }
        let run = self.tables.run(within);
        let run = run.ok_or_else(|| Error::invalid_input("the curve has no edge".into()))?;
        let order = match &arc {
            None => plain_chain(&ends, &members)?,
            Some(arc) => self.arc_chain(run, &ends, arc)?,
        };
        let pid = self.next_pid()?;
        self.carry(|m| m.make_curve(within, run, edges, &members, &order, raw, pid))
    }

    /// Put a curve of member edges in order into the run at `run`.
    #[allow(clippy::too_many_arguments)]
    fn make_curve(
        &mut self,
        within: Entities,
        run: usize,
        edges: &[EdgeId],
        members: &[usize],
        order: &Chain,
        raw: Option<Arc>,
        pid: u32,
    ) -> Result<CurveId, Error> {
        self.order_members(within, run, edges, members, order)?;
        self.weld(within, run);
        let held = &mut self.raw.geometry[run];
        let index = held.curves.len() as u32;
        // An edge may name a curve the run does not hold, and keeps doing so;
        // one that names this place would become a member of the new curve.
        if let Some(weld) = self.tables.welds.get_mut(&Container::of(within)) {
            weld.free_curve(&mut held.mesh, index);
        }
        for &at in members {
            held.mesh.edges[at].curve = Some(index);
        }
        let count = members.len() as u32;
        // The list of the plain curves' counts, unless the model has some
        // and no list. The curves are gone through for the first plain one
        // alone.
        let listed =
            || !held.curve_members.is_empty() || held.curves.iter().all(|c| c.arc.is_some());
        if raw.is_none() && listed() {
            held.curve_members.push(count);
        }
        let curve = Curve {
            pid,
            members: count,
            arc: raw,
        };
        let (within, n) = self.push_element(within, Elem::Curve, run, |r| &mut r.curves, curve);
        self.raw.carried.make_curve(run, index as usize);
        Ok(CurveId { within, n })
    }

    fn vertex_position(&self, v: VertexId) -> u32 {
        let elements = &self.tables.elements;
        let at = elements.position(v.within, Elem::Vertex, v.n, usize::MAX);
        at.map_or(u32::MAX, |p| p as u32)
    }

    /// The chain of an arc's edges. An open one runs from the free end
    /// whose parameter is nearer the arc's start angle, the shorter way
    /// round, and on a tie from the end nearer the first edge listed; a
    /// closed one from the vertex nearest the start angle toward
    /// increasing parameter.
    fn arc_chain(&self, run: usize, ends: &[[u32; 2]], arc: &CurveArc) -> Result<Chain, Error> {
        let mesh = &self.raw.geometry[run].mesh;
        let parameter = |v: u32| {
            let p = mesh.inches_of(v as usize, crate::stream_build::inch_v);
            arc_parameter(arc.center, arc.x_axis, arc.y_axis, p)
        };
        let off = |v: u32| {
            let d = (parameter(v) - arc.start_rad).rem_euclid(TAU);
            d.min(TAU - d)
        };
        let mut uses: HashMap<u32, usize> = HashMap::new();
        for &v in ends.iter().flatten() {
            *uses.entry(v).or_default() += 1;
        }
        let open = uses.values().any(|&n| n == 1);
        let edges_at = std::cell::OnceCell::new();
        let to_first = |v: u32| edges_to_first(ends, edges_at.get_or_init(|| EdgesAt::of(ends)), v);
        let start = |starts: &[u32]| {
            let near = |a: &u32, b: &u32| {
                let by_parameter = off(*a).total_cmp(&off(*b));
                by_parameter.then_with(|| {
                    if open {
                        to_first(*a).cmp(&to_first(*b))
                    } else {
                        std::cmp::Ordering::Equal
                    }
                })
            };
            starts
                .iter()
                .copied()
                .min_by(near)
                .ok_or_else(|| Error::invalid_input("the edges do not form one chain".into()))
        };
        let ahead = |v: u32| (parameter(v) - arc.start_rad).rem_euclid(TAU);
        chain(ends, start, ahead)
    }

    /// Put member edges (`ids`, at the positions `members`) into the order
    /// of their chain, within the places they have, and turn those that run
    /// against it. Whatever names an edge by its position, or a point on it
    /// by a parameter, follows.
    fn order_members(
        &mut self,
        within: Entities,
        run: usize,
        ids: &[EdgeId],
        members: &[usize],
        order: &Chain,
    ) -> Result<(), Error> {
        let mut places = members.to_vec();
        places.sort_unstable();
        // By place, the position of the edge that takes it.
        let from: Vec<usize> = order.iter().map(|&(i, _)| members[i]).collect();
        let moved = places != from;
        if moved {
            // Of two edges with one id the first is the one it names, and
            // which that is must not change.
            for &id in ids {
                if self.edge(id).is_some_and(|e| e.persistent_id() != 0) {
                    self.ensure_own_pid(id.into())?;
                }
            }
        }
        let turned: Vec<EdgeId> = (order.iter().filter(|x| x.1)).map(|x| ids[x.0]).collect();
        self.turn_parameters(&turned);

        self.weld(within, run);
        self.changed = true;
        let held = &mut self.raw.geometry[run];
        let c = Container::of(within);
        if let Some(weld) = self.tables.welds.get_mut(&c) {
            weld.complete(held);
        }
        let edges = &mut held.mesh.edges;
        for &(i, against) in order {
            if against {
                let e = &mut edges[members[i]];
                std::mem::swap(&mut e.v0, &mut e.v1);
            }
        }
        if !moved {
            return Ok(());
        }
        let len = edges.len();
        let taken: Vec<MeshEdge> = from.iter().map(|&at| edges[at]).collect();
        for (&place, edge) in places.iter().zip(taken) {
            edges[place] = edge;
        }
        let to: HashMap<usize, usize> = from.iter().copied().zip(places.iter().copied()).collect();
        if let Some(known) = self.tables.welds.get_mut(&c).and_then(Weld::known_edges) {
            for &place in &places {
                let e = &edges[place];
                if let Some(at) = known.get_mut(&pair(e.v0, e.v1)) {
                    // Of the edges between two vertices, any will do.
                    *at = place as u32;
                }
            }
        }
        let table = self.tables.elements.table(c, Elem::Edge, len);
        table.rearrange(&places, &from);
        let to = |owner| match owner {
            Owner::Edge(r, at) if r == run => Owner::Edge(r, to.get(&at).copied().unwrap_or(at)),
            _ => owner,
        };
        for held in &mut self.raw.dictionaries {
            held.owner = to(held.owner);
        }
        if !self.raw.edge_textures.is_empty() {
            let held = std::mem::take(&mut self.raw.edge_textures);
            self.raw.edge_textures = held.into_iter().map(|(o, t)| (to(o), t)).collect();
        }
        self.raw.carried.move_nested(|owner| Some(to(owner)));
        self.raw.carried.move_listed(|owner| Some(to(owner)));
        Ok(())
    }

    /// Edges are about to swap their ends: a parameter along one, which an
    /// anchor holds, counts from the other end.
    fn turn_parameters(&mut self, turned: &[EdgeId]) {
        const ON_EDGE: u32 = 5;
        if turned.is_empty() {
            return;
        }
        let names = |def_index, a: &crate::settings::Anchor| {
            if a.kind != ON_EDGE {
                return false;
            }
            let from = self.entities_of_map(def_index);
            let entity = from.and_then(|f| self.anchored(f, a.entity, &a.path, false));
            matches!(entity, Some((EntityId::Edge(e), _)) if turned.contains(&e))
        };
        let texts: Vec<bool> = (self.raw.texts.iter())
            .map(|t| names(t.def_index, &t.anchor))
            .collect();
        let dimensions: Vec<[bool; 2]> = (self.raw.dimensions.iter())
            .map(|d| [&d.start, &d.end].map(|a| names(d.def_index, a)))
            .collect();
        let turn = |a: &mut crate::settings::Anchor| a.turn_parameter();
        if texts.contains(&true) {
            let held = self.raw.texts.iter_mut().zip(&texts);
            held.filter(|x| *x.1).for_each(|x| turn(&mut x.0.anchor));
        }
        if dimensions.iter().flatten().any(|&x| x) {
            for (d, [start, end]) in self.raw.dimensions.iter_mut().zip(dimensions) {
                if start {
                    turn(&mut d.start);
                }
                if end {
                    turn(&mut d.end);
                }
            }
        }
    }

    /// Move a vertex, in inches. The normals of the faces that use it stay:
    /// [`recompute_normal`](Self::recompute_normal) takes a face's anew.
    /// [`ErrorKind::InvalidInput`](crate::ErrorKind) when another vertex of
    /// the container is there already.
    pub fn set_point(&mut self, v: VertexId, to: [f64; 3]) -> Result<(), Error> {
        let was = self.point(v).ok_or_else(|| gone("vertex"))?;
        if was.same_bits(&to) {
            return Ok(());
        }
        finite(&[to])?;
        let Some(Owner::Vertex(run, at)) = self.raw_owner(v.into()) else {
            return Err(gone("vertex"));
        };
        let weld = self.weld(v.within.entities(), run);
        if weld.taken(to, at as u32) {
            return Err(Error::invalid_input(
                "another vertex is at that point".into(),
            ));
        }
        weld.take(was, at as u32);
        weld.put(to, at as u32);
        self.changed = true;
        self.carry_but(Owner::Vertex(run, at), |m| {
            if let Some(weld) = m.tables.welds.get_mut(&v.within) {
                weld.complete(&mut m.raw.geometry[run]);
            }
        });
        let run = &mut self.raw.geometry[run];
        run.mesh.vertices[at] = to.map(|x| x * METERS_PER_INCH);
        run.mesh.vertices_in[at] = to;
        Ok(())
    }

    /// Take a face's normal anew from its outer loop, after its vertices
    /// moved. [`ErrorKind::InvalidInput`](crate::ErrorKind) when that loop
    /// bounds no area any more.
    pub fn recompute_normal(&mut self, face: FaceId) -> Result<(), Error> {
        let mut face = self.face_mut(face).ok_or_else(|| gone("face"))?;
        face.recompute_normal()
    }
}

in_run!(
    /// An edge, to change it.
    EdgeMut,
    EdgeId,
    edge,
    edge_mut,
    MeshEdge,
    Edge,
    mesh.edges
);
in_run!(
    /// A face, to change it.
    FaceMut,
    FaceId,
    face,
    face_mut,
    MeshFace,
    Face,
    mesh.faces
);
drawn_mut!(EdgeMut);
painted_mut!(EdgeMut);
drawn_mut!(FaceMut);

impl EdgeMut<'_> {
    /// Set whether the edge is soft.
    pub fn set_soft(&mut self, soft: bool) -> Result<(), Error> {
        if self.held().soft != soft {
            self.raw().soft = soft;
        }
        Ok(())
    }

    /// Set whether the edge is smooth.
    pub fn set_smooth(&mut self, smooth: bool) -> Result<(), Error> {
        if self.held().smooth != smooth {
            self.raw().smooth = smooth;
        }
        Ok(())
    }

    /// Set the texture placements of the edge, the list stored as given; an
    /// empty one removes them all. A list equal bit for bit to the held one
    /// changes nothing. See [`EdgeRef::textures`](crate::EdgeRef::textures).
    pub fn set_textures(&mut self, textures: Vec<FaceTexture>) -> Result<(), Error> {
        let owner = Owner::Edge(self.run, self.at);
        let held = self.model.raw.edge_textures.get(&owner);
        if same_textures(held.map_or(&[], Vec::as_slice), &textures) {
            return Ok(());
        }
        self.model.changed = true;
        let all = &mut self.model.raw.edge_textures;
        if textures.is_empty() {
            all.remove(&owner);
        } else {
            all.insert(owner, textures);
        }
        Ok(())
    }
}

/// Whether two lists of placements hold the same bits.
fn same_textures(a: &[FaceTexture], b: &[FaceTexture]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.bits() == b.bits())
}

impl FaceMut<'_> {
    /// The slot of the material to store in place of `was`; `None` when
    /// that names it already.
    fn repaint(
        &mut self,
        was: Option<u16>,
        material: Option<MaterialId>,
    ) -> Result<Option<Option<u16>>, Error> {
        if let Some(m) = material {
            self.model.material(m).ok_or_else(|| gone("material"))?;
        }
        if self.model.material_of_slot(was.unwrap_or(0)) == material {
            return Ok(None);
        }
        let slot = material.map(|m| self.model.material_slot(m)).transpose()?;
        Ok(Some(slot))
    }

    /// Set the material of the front side, or take it off.
    pub fn set_front_material(&mut self, material: Option<MaterialId>) -> Result<(), Error> {
        if let Some(slot) = self.repaint(self.held().front_material, material)? {
            self.raw().front_material = slot;
        }
        Ok(())
    }

    /// Set the material of the back side, or take it off.
    pub fn set_back_material(&mut self, material: Option<MaterialId>) -> Result<(), Error> {
        if let Some(slot) = self.repaint(self.held().back_material, material)? {
            self.raw().back_material = slot;
        }
        Ok(())
    }

    /// Set how the textures of both sides are placed, stored as given: the
    /// first placement is replaced, or added to a face with none, and any
    /// others stay. `None` removes every placement, for an unpositioned
    /// face. [`FaceTexture::fit`] gives the matrix of a side.
    pub fn set_texture(&mut self, texture: Option<FaceTexture>) -> Result<(), Error> {
        let Some(texture) = texture else {
            return self.set_textures(Vec::new());
        };
        let held = &self.held().textures;
        if held.first().is_some_and(|t| t.bits() == texture.bits()) {
            return Ok(());
        }
        match self.raw().textures.first_mut() {
            Some(first) => *first = texture,
            None => self.raw().textures = Box::new([texture]),
        }
        Ok(())
    }

    /// Set every texture placement of the face, the list stored as given;
    /// an empty one removes them all. A list equal bit for bit to the held
    /// one changes nothing. See
    /// [`FaceRef::textures`](crate::FaceRef::textures).
    pub fn set_textures(&mut self, textures: Vec<FaceTexture>) -> Result<(), Error> {
        if !same_textures(&self.held().textures, &textures) {
            self.raw().textures = textures.into();
        }
        Ok(())
    }

    /// Whether a side of the face is painted with a textured material.
    fn textured(&self) -> bool {
        let slots = [self.held().front_material, self.held().back_material];
        slots.iter().any(|&slot| {
            let id = self.model.material_of_slot(slot.unwrap_or(0));
            let at = id.and_then(|m| self.model.tables.materials.position(m.0));
            let held = at.and_then(|at| self.model.raw.materials.get(at));
            matches!(held, Some(Material::Textured { .. }))
        })
    }

    /// Turn the face over: its front becomes its back, with the materials
    /// and the texture placements, so that each physical side looks as it
    /// did. This is not what SketchUp's own reverse does, which keeps each
    /// material on its side of the face.
    pub fn reverse(&mut self) -> Result<(), Error> {
        let textured = self.textured();
        let face = self.raw();
        if textured && face.textures.is_empty() {
            face.textures = Box::new([FaceTexture::identity()]);
        }
        face.normal = face.normal.map(|x| -x);
        face.outer.reverse();
        face.holes.iter_mut().for_each(|h| h.reverse());
        std::mem::swap(&mut face.front_material, &mut face.back_material);
        // Both sides are placed in one frame, taken from the front normal,
        // and turning the normal turns its u axis alone.
        // A placement belongs to its physical side, painted or not.
        for t in &mut face.textures {
            for matrix in [&mut t.front, &mut t.back] {
                for k in [0, 3, 6] {
                    matrix[k] = -matrix[k];
                }
            }
            for pin in t.front_pins.iter_mut().chain(&mut t.back_pins) {
                pin[2] = -pin[2];
            }
            std::mem::swap(&mut t.front, &mut t.back);
            std::mem::swap(&mut t.front_extra, &mut t.back_extra);
            std::mem::swap(&mut t.front_pins, &mut t.back_pins);
            t.flags.swap(0, 1);
        }
        Ok(())
    }

    /// See [`Model::recompute_normal`].
    pub fn recompute_normal(&mut self) -> Result<(), Error> {
        let mesh = &self.model.raw.geometry[self.run].mesh;
        let points = |ring: &[u32]| -> Vec<[f64; 3]> {
            let at = ring.iter().map(|&v| v as usize);
            at.filter(|&v| v < mesh.vertices.len())
                .map(|v| mesh.inches_of(v, crate::stream_build::inch_v))
                .collect()
        };
        let normal = unit_normal(&points(&self.held().outer))?;
        let holes = self.held().holes.iter();
        // A hole is kept clockwise about the normal.
        let against: Vec<bool> = holes.map(|h| turn(&points(h), normal) > 0.0).collect();
        if self.held().normal.same_bits(&normal) && !against.contains(&true) {
            return Ok(());
        }
        let face = self.raw();
        face.normal = normal;
        for (hole, against) in face.holes.iter_mut().zip(against) {
            if against {
                hole.reverse();
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{edges_to_first, EdgesAt};
    use crate::{Anchor, Entities, Model};

    /// The walk that looks through every edge at each step.
    fn looked_through(ends: &[[u32; 2]], end: u32) -> usize {
        let (mut vertex, mut from) = (end, usize::MAX);
        for passed in 0..ends.len() {
            let next = (0..ends.len()).find(|&i| i != from && ends[i].contains(&vertex));
            let Some(i) = next.filter(|&i| i != 0) else {
                return passed;
            };
            let [a, b] = ends[i];
            vertex = if a == vertex { b } else { a };
            from = i;
        }
        ends.len()
    }

    /// Chains, branches, loops, edges given twice and edges from a vertex
    /// to itself.
    #[test]
    fn the_walk_to_the_first_edge_takes_the_same_way() {
        let mut state = 1u32;
        let mut random = |below: u32| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 16) % below
        };
        for round in 0..4000 {
            let vertices = 2 + round % 9;
            let ends: Vec<[u32; 2]> = (0..round % 12)
                .map(|_| [random(vertices), random(vertices)])
                .collect();
            let at = EdgesAt::of(&ends);
            for end in 0..=vertices {
                let want = looked_through(&ends, end);
                assert_eq!(edges_to_first(&ends, &at, end), want, "{ends:?} from {end}");
            }
        }
    }

    /// Turning the edge under an anchor changes the parameter and leaves
    /// the anchor's two lengths as they are.
    #[test]
    fn turning_an_edge_keeps_the_lengths_of_an_anchor_on_it() {
        // Does not come back from its meters.
        let x = 1.27199999999997_f64;
        let mut m = Model::new();
        let e = m
            .add_edge(Entities::Root, [0.0; 3], [1.0, 0.0, 0.0])
            .unwrap();
        let anchor = Anchor::OnEdge {
            entity: e.into(),
            path: Vec::new(),
            parameter: 0.25,
        };
        m.add_text(Entities::Root, "note", anchor, Default::default())
            .unwrap();
        m.raw.texts[0].anchor.set_point_in([0.25, x, x]);
        m.turn_parameters(&[e]);
        let got = m.raw.texts[0].anchor.point_in();
        assert_eq!(got.map(f64::to_bits), [0.75, x, x].map(f64::to_bits));
    }
}

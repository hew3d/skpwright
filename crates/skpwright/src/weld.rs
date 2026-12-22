//! Which vertex is at a point of a mesh and which edge joins two of its
//! vertices, kept over the calls that build it so that a face costs its own
//! size and not the mesh's.

use std::collections::HashMap;

use crate::stream_build::inch_v;
use crate::{GeometryRun, Mesh, METERS_PER_INCH};

/// A point by the bits of its inches, a negative zero as zero.
type Key = [u64; 3];

fn key(p: [f64; 3]) -> Key {
    p.map(|x| (x + 0.0).to_bits())
}

/// The two vertices of an edge, the lower first.
pub(crate) fn pair(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// One more than the greatest curve an edge names.
fn above_curves(mesh: &Mesh) -> u32 {
    let named = mesh.edges.iter().filter_map(|e| e.curve).max();
    named.map_or(0, |c| c.saturating_add(1))
}

/// The lookups of one container's mesh. Whatever moves a vertex or changes
/// a position in the vertex or edge list keeps them in step or drops them
/// (`Model::forget_weld`).
#[derive(Debug, Clone, Default)]
pub(crate) struct Weld {
    /// The first vertex at a point.
    points: HashMap<Key, u32>,
    /// The other vertices at a point a file holds several at.
    more: HashMap<Key, Vec<u32>>,
    /// An edge that joins two vertices; built when first asked for.
    edges: Option<HashMap<(u32, u32), u32>>,
    /// Above every curve an edge names, in the container or not: no edge
    /// names this one or a later one.
    curves: u32,
    /// [`complete`](Self::complete) was done.
    complete: bool,
}

impl Weld {
    pub(crate) fn of(mesh: &Mesh) -> Weld {
        let mut weld = Weld::default();
        for i in 0..mesh.vertices.len() {
            weld.put(mesh.inches_of(i, inch_v), i as u32);
        }
        weld.curves = above_curves(mesh);
        weld
    }

    /// The edges are about to be members of a new curve at `index`: those
    /// that name that place already, which held no curve, name none after.
    /// The edges are gone through only where one may name it.
    pub(crate) fn free_curve(&mut self, mesh: &mut Mesh, index: u32) {
        if index < self.curves {
            for edge in mesh.edges.iter_mut().filter(|e| e.curve == Some(index)) {
                edge.curve = None;
            }
            self.curves = above_curves(mesh);
        }
        self.curves = self.curves.max(index.saturating_add(1));
    }

    /// The vertex at a point.
    pub(crate) fn vertex(&self, p: [f64; 3]) -> Option<u32> {
        self.points.get(&key(p)).copied()
    }

    /// Whether a vertex other than `v` is at a point.
    pub(crate) fn taken(&self, p: [f64; 3], v: u32) -> bool {
        self.vertex(p).is_some_and(|first| first != v) || self.more.contains_key(&key(p))
    }

    /// A vertex was put at a point.
    pub(crate) fn put(&mut self, p: [f64; 3], v: u32) {
        let first = *self.points.entry(key(p)).or_insert(v);
        if first != v {
            self.more.entry(key(p)).or_default().push(v);
        }
    }

    /// A vertex left a point.
    pub(crate) fn take(&mut self, p: [f64; 3], v: u32) {
        let key = key(p);
        let mut others = self.more.remove(&key).unwrap_or_default();
        if self.points.get(&key) == Some(&v) {
            if others.is_empty() {
                self.points.remove(&key);
            } else {
                self.points.insert(key, others.remove(0));
            }
        } else {
            others.retain(|&x| x != v);
        }
        if !others.is_empty() {
            self.more.insert(key, others);
        }
    }

    /// The edges by the vertices they join.
    pub(crate) fn edges(&mut self, mesh: &Mesh) -> &mut HashMap<(u32, u32), u32> {
        self.edges.get_or_insert_with(|| {
            let mut edges = HashMap::with_capacity(mesh.edges.len());
            for (i, e) in mesh.edges.iter().enumerate() {
                edges.entry(pair(e.v0, e.v1)).or_insert(i as u32);
            }
            edges
        })
    }

    /// The edges, when they were asked for before.
    pub(crate) fn known_edges(&mut self) -> Option<&mut HashMap<(u32, u32), u32>> {
        self.edges.as_mut()
    }

    /// Before the first change of a mesh: fill its inches and ids where a
    /// hand-built one lacks them, the meters following the inches a writer
    /// stores for them.
    pub(crate) fn complete(&mut self, run: &mut GeometryRun) {
        if std::mem::replace(&mut self.complete, true) {
            return;
        }
        let mesh = &mut run.mesh;
        let inches: Vec<_> = (0..mesh.vertices.len())
            .map(|i| mesh.inches_of(i, inch_v))
            .collect();
        for (m, i) in mesh.vertices.iter_mut().zip(&inches) {
            *m = i.map(|x| x * METERS_PER_INCH);
        }
        mesh.vertices_in = inches;
        mesh.vertex_pids.resize(mesh.vertices.len(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_a_file_holds_twice_are_followed() {
        let p = [1.0, 0.0, 2.0];
        let mesh = Mesh {
            vertices: vec![[0.0; 3]; 3],
            vertices_in: Vec::new(),
            ..Default::default()
        };
        let mut w = Weld::of(&mesh);
        assert_eq!(w.vertex([-0.0; 3]), Some(0));
        assert!(w.taken([0.0; 3], 0));
        w.take([0.0; 3], 0);
        w.put(p, 0);
        assert_eq!((w.vertex([0.0; 3]), w.vertex(p)), (Some(1), Some(0)));
        w.take([0.0; 3], 2);
        assert!(!w.taken([0.0; 3], 1) && !w.taken(p, 0) && w.taken(p, 1));
        w.take([0.0; 3], 1);
        assert_eq!(w.vertex([0.0; 3]), None);
    }
}

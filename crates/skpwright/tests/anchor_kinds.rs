//! What a committed file's anchors read as: each as the variant of its
//! kind.

use std::path::{Path, PathBuf};

use skpwright::unstable::raw::RawModel;
use skpwright::{Anchor, DefinitionId, Diagnostic, Entities, EntityId, InstanceId, Model};

fn skp_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            skp_files(&path, out);
        } else if path.extension().is_some_and(|x| x == "skp") {
            out.push(path);
        }
    }
}

fn corpus() -> Vec<(String, Model)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut files = Vec::new();
    skp_files(&root, &mut files);
    files.sort();
    files
        .iter()
        .filter_map(|p| {
            let m = Model::read(p).ok()?;
            let fell_back = m.diagnostics().iter().any(|d| {
                matches!(
                    d,
                    Diagnostic::ContinuousFallback { .. } | Diagnostic::WholeFileRefused { .. }
                )
            });
            (!fell_back).then(|| (p.strip_prefix(&root).unwrap().display().to_string(), m))
        })
        .collect()
}

struct Ids<'a> {
    raw: &'a RawModel,
    definitions: Vec<DefinitionId>,
}

impl<'a> Ids<'a> {
    fn of(m: &'a Model) -> Ids<'a> {
        Ids {
            raw: m.as_raw(),
            definitions: m.definitions().collect(),
        }
    }

    fn within(&self, def_index: Option<usize>) -> Entities {
        match def_index {
            None => Entities::Root,
            Some(map) => {
                let i = self
                    .raw
                    .definitions
                    .iter()
                    .position(|d| d.map_index == Some(map))
                    .unwrap();
                Entities::Definition(self.definitions[i])
            }
        }
    }
}

/// Every anchor of every committed file reads as the variant of its kind,
/// naming the entity and the placements with the stored ids.
#[test]
fn every_committed_anchor_is_typed() {
    let mut seen = std::collections::BTreeSet::new();
    for (name, m) in corpus() {
        let pid = |e: EntityId| match e {
            EntityId::Vertex(v) => m.vertex(v).unwrap().persistent_id(),
            EntityId::Edge(e) => m.edge(e).unwrap().persistent_id(),
            EntityId::Face(f) => m.face(f).unwrap().persistent_id(),
            EntityId::Curve(c) => m.curve(c).unwrap().persistent_id(),
            EntityId::Instance(i) => m.instance(i).unwrap().persistent_id(),
            other => panic!("{name}: {other:?}"),
        };
        let path_pids = |p: &[InstanceId]| -> Vec<u32> {
            p.iter()
                .map(|&i| m.instance(i).unwrap().persistent_id())
                .collect()
        };
        let raw = m.as_raw();
        let mut pairs = Vec::new();
        for map in std::iter::once(None).chain(raw.definitions.iter().map(|d| d.map_index)) {
            let within = Ids::of(&m).within(map);
            let texts = raw.texts.iter().filter(|t| t.def_index == map);
            for (id, t) in m.texts(within).zip(texts) {
                pairs.push((m.text(id).unwrap().anchor(), &t.anchor));
            }
            let dims = raw.dimensions.iter().filter(|d| d.def_index == map);
            for (id, d) in m.dimensions(within).zip(dims) {
                let r = m.dimension(id).unwrap();
                pairs.push((r.start(), &d.start));
                pairs.push((r.end(), &d.end));
            }
        }
        for (got, a) in pairs {
            seen.insert(a.kind);
            let (kind, entity, path) = match &got {
                Anchor::None => (0, None, &[][..]),
                Anchor::Point(_) => (1, None, &[][..]),
                Anchor::Vertex { entity, path } => (2, Some(*entity), &path[..]),
                Anchor::EdgeMidpoint { entity, path } => (4, Some(*entity), &path[..]),
                Anchor::OnEdge { entity, path, .. } => (5, Some(*entity), &path[..]),
                Anchor::OnFace { entity, path, .. } => (7, Some(*entity), &path[..]),
                other => panic!("{name}: {other:?} from {a:?}"),
            };
            assert_eq!(kind, a.kind, "{name}");
            assert_eq!(entity.map(pid), a.entity, "{name}");
            assert_eq!(path_pids(path), a.path, "{name}");
        }
    }
    assert!(seen.len() >= 5, "{seen:?}");
}

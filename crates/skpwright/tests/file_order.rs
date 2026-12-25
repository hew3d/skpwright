//! The order promise. For a model as read, the definitions, materials,
//! layers, scenes and styles, and the instances and images of each
//! container, come in the order of the file's lists: they are compared with
//! the raw lists. Every other list is promised only to come in the same
//! order on every read of the same bytes: two reads are compared.
//!
//! `file_order.digest`, beside this file, holds for each corpus file one
//! hash of the names and ids of the seven file-ordered lists, so a change of
//! the reader that reorders one fails here even when the raw lists move with
//! it. A change that means to reorder them, or that adds or removes a corpus
//! file, regenerates it in the same commit:
//!
//! ```text
//! SKPWRIGHT_UPDATE_FILE_ORDER=1 cargo test --release -p skpwright \
//!     --features unstable --test file_order
//! ```
#![cfg(feature = "unstable")]

use std::collections::{BTreeMap, HashSet};
use std::fmt::Debug;
use std::io::Write;
use std::path::{Path, PathBuf};

use skpwright::unstable::raw::{GeometryRun, Material, RawModel};
use skpwright::{DefinitionId, Entities, Model, Transform};

fn corpus(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            corpus(&path, into);
        } else if path.extension().is_some_and(|x| x == "skp") {
            into.push(path);
        }
    }
}

/// The run of each definition, by the position of the definition, and the
/// run of the model's own entities: found from the raw lists alone.
fn owned(raw: &RawModel) -> (Option<usize>, Vec<Option<usize>>) {
    let first = |key: Option<usize>| raw.geometry.iter().position(|r| r.def_index == key);
    let root = first(None);
    let mut claimed: HashSet<usize> = root.into_iter().collect();
    let mut runs = vec![None; raw.definitions.len()];
    let mapped = raw.definitions.iter().enumerate();
    let mapped = mapped.filter_map(|(k, d)| Some((d.map_index?, k)));
    let linked = raw.definition_links.iter().filter_map(|&(key, k)| {
        let unmapped = raw.definitions.get(k)?.map_index.is_none();
        unmapped.then_some((key as usize, k))
    });
    for (key, k) in mapped.chain(linked) {
        if let Some(r) = first(Some(key)) {
            if runs[k].is_none() && claimed.insert(r) {
                runs[k] = Some(r);
            }
        }
    }
    (root, runs)
}

/// The names and ids of the seven file-ordered lists, hashed with FNV-1a,
/// which gives one value on every platform.
struct Digest(u64);

impl Digest {
    fn new() -> Digest {
        Digest(0xcbf2_9ce4_8422_2325)
    }

    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn number(&mut self, n: u64) {
        self.bytes(&n.to_le_bytes());
    }

    fn text(&mut self, text: &str) {
        self.number(text.len() as u64);
        self.bytes(text.as_bytes());
    }

    /// The head of a list: its name and length.
    fn list(&mut self, name: &str, len: usize) {
        self.text(name);
        self.number(len as u64);
    }
}

/// Both sequences are equal.
fn same<T: PartialEq + Debug>(name: &str, what: &str, got: &[T], want: &[T]) {
    assert!(
        got == want,
        "{name}: {what}: iteration gives {got:?}, the file's list {want:?}"
    );
}

/// The materials, layers, scenes, styles and definitions, against the raw
/// lists. Returns the number of entities compared.
fn tables(name: &str, model: &Model, raw: &RawModel, digest: &mut Digest) -> usize {
    let mut entities = 0;
    let got: Vec<&str> = model
        .materials()
        .map(|id| model.material(id).unwrap().name())
        .collect();
    let want: Vec<&str> = raw
        .materials
        .iter()
        .map(|m| {
            let (Material::Solid { name, .. } | Material::Textured { name, .. }) = m;
            name.as_str()
        })
        .collect();
    same(name, "materials", &got, &want);
    entities += got.len();
    digest.list("materials", got.len());
    got.iter().for_each(|n| digest.text(n));

    let got: Vec<&str> = model
        .layers()
        .map(|id| model.layer(id).unwrap().name())
        .collect();
    let mut want: Vec<&str> = raw.layers.iter().map(|l| l.name.as_str()).collect();
    if want.is_empty() {
        want.push("Layer0");
    }
    same(name, "layers", &got, &want);
    entities += got.len();
    digest.list("layers", got.len());
    got.iter().for_each(|n| digest.text(n));

    let got: Vec<&str> = model
        .scenes()
        .map(|id| model.scene(id).unwrap().name())
        .collect();
    let want: Vec<&str> = raw.scenes.iter().map(|s| s.name.as_str()).collect();
    same(name, "scenes", &got, &want);
    entities += got.len();
    digest.list("scenes", got.len());
    got.iter().for_each(|n| digest.text(n));

    let got: Vec<&str> = model
        .styles()
        .map(|id| model.style(id).unwrap().name())
        .collect();
    let want: Vec<&str> = raw.styles.iter().map(|s| s.name.as_str()).collect();
    same(name, "styles", &got, &want);
    entities += got.len();
    digest.list("styles", got.len());
    got.iter().for_each(|n| digest.text(n));

    let got: Vec<(&str, &str)> = model
        .definitions()
        .map(|id| {
            let definition = model.definition(id).unwrap();
            (definition.name(), definition.guid())
        })
        .collect();
    let want: Vec<(&str, &str)> = raw
        .definitions
        .iter()
        .map(|d| (d.name.as_str(), d.guid.as_str()))
        .collect();
    same(name, "definitions", &got, &want);
    digest.list("definitions", got.len());
    entities += got.len();
    for (definition, guid) in got {
        digest.text(definition);
        digest.text(guid);
    }
    entities
}

/// The instances and images of one container, against those of its run.
fn placements(
    name: &str,
    model: &Model,
    raw: &RawModel,
    within: Entities,
    run: &GeometryRun,
    digest: &mut Digest,
) -> usize {
    let definitions: Vec<DefinitionId> = model.definitions().collect();
    let named = |defref: u32| {
        let link = raw.definition_links.iter().find(|l| l.0 == defref)?;
        Some(definitions[link.1])
    };
    let position = |id: Option<DefinitionId>| {
        let at = definitions.iter().position(|&d| Some(d) == id);
        at.map_or(u64::MAX, |at| at as u64)
    };

    let views: Vec<_> = model
        .instances(within)
        .map(|id| model.instance(id).unwrap())
        .collect();
    let got: Vec<_> = views
        .iter()
        .map(|v| (v.persistent_id(), v.definition(), v.transform()))
        .collect();
    let want: Vec<_> = run
        .placed
        .iter()
        .map(|p| (p.pid, named(p.defref), Transform(p.transform)))
        .collect();
    same(name, "instances", &got, &want);
    digest.list("instances", views.len());
    let mut entities = views.len();
    for view in &views {
        digest.number(view.persistent_id().into());
        digest.number(position(view.definition()));
        digest.text(view.guid());
    }

    let views: Vec<_> = model
        .images(within)
        .map(|id| model.image(id).unwrap())
        .collect();
    let got: Vec<_> = views
        .iter()
        .map(|v| (v.persistent_id(), v.definition(), v.transform()))
        .collect();
    let want: Vec<_> = run
        .images
        .iter()
        .map(|i| (i.pid, named(i.defref), Transform(i.transform)))
        .collect();
    same(name, "images", &got, &want);
    digest.list("images", views.len());
    entities += views.len();
    for view in &views {
        digest.number(view.persistent_id().into());
        digest.number(position(view.definition()));
    }
    entities
}

/// What iteration gives for the lists whose order is only promised to be the
/// same on every read. `annotations` counts those the containers give.
fn others(model: &Model, seen: &mut Vec<String>, annotations: &mut usize) -> usize {
    let mut entities = 0;
    macro_rules! each {
        ($ids:expr, $view:ident, |$v:ident| $data:expr) => {
            for id in $ids {
                let $v = model.$view(id).unwrap();
                seen.push(format!("{} {id:?} {:?}", stringify!($view), $data));
                entities += 1;
            }
        };
    }
    each!(model.fonts(), font, |v| (
        v.family(),
        v.bold(),
        v.italic(),
        v.size_pt()
    ));
    each!(model.watermarks(), watermark, |v| v.data());
    each!(model.classifications(), classification, |v| v.data());
    each!(model.hatch_patterns(), hatch_pattern, |v| v.data());
    each!(model.environments(), environment, |v| v.data());
    each!(model.snaps(), snap, |v| (
        v.persistent_id(),
        v.definition(),
        v.position()
    ));
    each!(model.procedures(), procedure, |v| (
        v.definition(),
        v.name(),
        v.parameters()
    ));
    each!(model.layer_folders(), layer_folder, |v| (
        v.name(),
        v.parent(),
        v.layers()
    ));

    let definitions = model.definitions().map(Entities::Definition);
    for within in std::iter::once(Entities::Root).chain(definitions) {
        seen.push(format!("in {within:?}"));
        seen.push(format!("relationships {:?}", model.relationships(within)));
        each!(model.vertices(within), vertex, |v| (
            v.persistent_id(),
            v.point()
        ));
        each!(model.edges(within), edge, |v| (
            v.persistent_id(),
            v.ends(),
            v.curve(),
            v.textures()
        ));
        each!(model.faces(within), face, |v| (
            v.persistent_id(),
            v.outer().vertices().collect::<Vec<_>>(),
            v.outer().points().collect::<Vec<_>>(),
            v.holes()
                .map(|h| h.vertices().collect::<Vec<_>>())
                .collect::<Vec<_>>(),
            v.textures()
        ));
        each!(model.curves(within), curve, |v| (
            v.persistent_id(),
            v.edges()
        ));
        each!(model.guide_points(within), guide_point, |v| (
            v.persistent_id(),
            v.point()
        ));
        each!(model.section_planes(within), section_plane, |v| (
            v.persistent_id(),
            v.plane()
        ));
        each!(model.polylines(within), polyline, |v| (
            v.persistent_id(),
            v.points()
        ));
        let before = seen.len();
        each!(model.guides(within), guide, |v| (
            v.persistent_id(),
            v.point()
        ));
        each!(model.texts(within), text, |v| (
            v.persistent_id(),
            v.content()
        ));
        each!(model.dimensions(within), dimension, |v| (
            v.persistent_id(),
            v.text_override()
        ));
        each!(model.radial_dimensions(within), radial_dimension, |v| (
            v.persistent_id(),
            v.text_override()
        ));
        *annotations += seen.len() - before;
    }
    entities
}

/// One read of a file.
struct Reading {
    digest: u64,
    /// The entities the read compared, in every list.
    entities: usize,
    /// What iteration gave for the other lists.
    seen: Vec<String>,
    /// The runs of the raw model that no container gives.
    runs_skipped: usize,
    /// The annotations of the raw model that no container gives.
    annotations_skipped: usize,
}

fn read(name: &str, bytes: &[u8]) -> Reading {
    let model = Model::parse(bytes).unwrap_or_else(|e| panic!("{name}: not read: {e}"));
    let raw = model.as_raw();
    let mut digest = Digest::new();
    let mut entities = tables(name, &model, raw, &mut digest);

    let (root, runs) = owned(raw);
    let none = GeometryRun::default();
    let definitions = model.definitions().map(Entities::Definition);
    let containers =
        std::iter::once((Entities::Root, root)).chain(definitions.zip(runs.iter().copied()));
    for (within, run) in containers {
        let run = run.map_or(&none, |r| &raw.geometry[r]);
        entities += placements(name, &model, raw, within, run, &mut digest);
    }

    let mut seen = Vec::new();
    let mut annotations = 0;
    entities += others(&model, &mut seen, &mut annotations);
    let taken = root.iter().count() + runs.iter().flatten().count();
    let held =
        raw.guides.len() + raw.texts.len() + raw.dimensions.len() + raw.radial_dimensions.len();
    Reading {
        digest: digest.0,
        entities,
        seen,
        runs_skipped: raw.geometry.len() - taken,
        annotations_skipped: held - annotations,
    }
}

/// The lines of the committed file: the hash of each corpus file, by path.
fn committed(path: &Path) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let lines = text.lines().filter_map(|l| l.rsplit_once(' '));
    lines.map(|(f, h)| (f.into(), h.into())).collect()
}

#[test]
fn iteration_keeps_its_order() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.join("../../corpus");
    let mut files = Vec::new();
    corpus(&root, &mut files);
    assert!(files.len() > 100, "{} corpus files", files.len());

    let mut digests = BTreeMap::new();
    let mut seen_names = HashSet::new();
    let (mut entities, mut runs_skipped, mut annotations_skipped) = (0, 0, 0);
    for path in &files {
        let parts = path.strip_prefix(&root).unwrap().components();
        let parts: Vec<_> = parts.map(|c| c.as_os_str().to_str().unwrap()).collect();
        let name = parts.join("/");
        assert!(seen_names.insert(name.clone()), "{name}: listed twice");
        let bytes = std::fs::read(path).unwrap();
        let first = read(&name, &bytes);
        let second = read(&name, &bytes);
        assert_eq!(first.digest, second.digest, "{name}: two reads differ");
        let differ = first.seen.iter().zip(&second.seen).find(|(a, b)| a != b);
        if let Some((a, b)) = differ {
            panic!("{name}: two reads differ: {a} then {b}");
        }
        assert_eq!(
            first.seen.len(),
            second.seen.len(),
            "{name}: two reads differ"
        );
        assert_eq!(first.runs_skipped, 0, "{name}: runs no container gives");
        assert_eq!(
            first.annotations_skipped, 0,
            "{name}: annotations no container gives"
        );
        entities += first.entities;
        runs_skipped += first.runs_skipped;
        annotations_skipped += first.annotations_skipped;
        digests.insert(name, format!("{:016x}", first.digest));
    }

    let at = manifest.join("tests/file_order.digest");
    if std::env::var_os("SKPWRIGHT_UPDATE_FILE_ORDER").is_some() {
        let lines: String = digests.iter().map(|(f, h)| format!("{f} {h}\n")).collect();
        std::fs::write(&at, lines).unwrap();
    }
    let want = committed(&at);
    let names: std::collections::BTreeSet<_> = digests.keys().chain(want.keys()).collect();
    let wrong: Vec<String> = names
        .into_iter()
        .filter_map(|f| match (digests.get(f), want.get(f)) {
            (Some(_), None) => Some(format!("{f}: no line in file_order.digest")),
            (None, Some(_)) => Some(format!("{f}: a line, but no such file")),
            (got, want) => (got != want).then(|| format!("{f}: the order differs")),
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    // Written to the stream itself, which the test harness does not capture.
    writeln!(
        std::io::stderr(),
        "file order: {} files, {entities} entities, {runs_skipped} runs and \
         {annotations_skipped} annotations skipped",
        files.len()
    )
    .unwrap();
}

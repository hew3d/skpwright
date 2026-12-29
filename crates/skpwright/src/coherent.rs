//! [`RawModel::check_coherent`]: every field that refers to something by
//! list position, archive slot, map index, persistent id or name refers to
//! something that is there.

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

use crate::features::LayerFolder;
use crate::settings::Anchor;
use crate::{GeometryRun, Owner, PlacedInstance, RawModel};

/// The stock line styles a written file holds (§16.10).
const LINE_STYLES: usize = 12;

macro_rules! ensure {
    ($held:expr, $($message:tt)+) => {
        if !$held {
            return Err(format!($($message)+));
        }
    };
}

impl RawModel {
    unstable_pub! {
        /// Whether every reference the model holds resolves, the parallel
        /// arrays have the length of their lists and the declared counts
        /// agree with what they count; the first that does not, in words.
        ///
        /// Persistent ids that two entities share are not an error: a file
        /// may hold them. `Diagnostic::DictionaryNesting`'s owner, a
        /// position in the file as read, and the name of
        /// `Features::current_style` are not checked.
        fn check_coherent(&self) -> Result<(), String> {
            Checker::new(self)?.run()
        }
    }
}

struct Checker<'a> {
    m: &'a RawModel,
    /// Definition index by map index.
    definitions: HashMap<usize, usize>,
    /// Run index by the run's `def_index`.
    runs: HashMap<Option<usize>, usize>,
    /// Every entity's persistent id.
    pids: HashSet<u32>,
    /// The ids of the entities that are not vertices, which a scene names.
    entity_pids: HashSet<u32>,
    materials: HashSet<u16>,
    layers: HashSet<u16>,
    folders: usize,
}

fn count_folders(list: &[LayerFolder]) -> usize {
    list.iter()
        .map(|f| count_folders(&f.folders).saturating_add(1))
        .sum()
}

impl<'a> Checker<'a> {
    fn new(m: &'a RawModel) -> Result<Checker<'a>, String> {
        let mut definitions = HashMap::new();
        for (i, d) in m.definitions.iter().enumerate() {
            if let Some(map) = d.map_index {
                ensure!(
                    definitions.insert(map, i).is_none(),
                    "two definitions have the map index {map}"
                );
            }
        }
        // A definition without a map index is known by its link's key.
        for &(key, i) in &m.definition_links {
            if m.definitions.get(i).is_some_and(|d| d.map_index.is_none()) {
                definitions.entry(key as usize).or_insert(i);
            }
        }
        let mut runs = HashMap::new();
        for (i, run) in m.geometry.iter().enumerate() {
            if let Some(map) = run.def_index {
                ensure!(
                    definitions.contains_key(&map),
                    "geometry[{i}].def_index {map} names no definition"
                );
            }
            ensure!(
                runs.insert(run.def_index, i).is_none(),
                "geometry[{i}] is a second run for {:?}",
                run.def_index
            );
        }
        let mut pids = HashSet::new();
        for run in &m.geometry {
            pids.extend(run_pids(m, run.def_index, &runs));
        }
        pids.extend(m.guides.iter().map(|x| x.pid));
        pids.extend(m.texts.iter().map(|x| x.pid));
        pids.extend(m.dimensions.iter().map(|x| x.pid));
        pids.extend(m.radial_dimensions.iter().map(|x| x.pid));
        pids.remove(&0);
        let mut entity_pids: HashSet<u32> = (runs.values())
            .filter_map(|&r| m.geometry.get(r))
            .flat_map(listed_pids)
            .collect();
        entity_pids.extend(m.guides.iter().map(|x| x.pid));
        entity_pids.extend(m.texts.iter().map(|x| x.pid));
        entity_pids.extend(m.dimensions.iter().map(|x| x.pid));
        entity_pids.extend(m.radial_dimensions.iter().map(|x| x.pid));
        entity_pids.remove(&0);
        Ok(Checker {
            m,
            definitions,
            runs,
            pids,
            entity_pids,
            materials: m.material_links.iter().map(|l| l.0).collect(),
            layers: m.layer_links.iter().map(|l| l.0).collect(),
            folders: count_folders(&m.features.layer_folders),
        })
    }

    fn run(&self) -> Result<(), String> {
        self.links()?;
        self.current()?;
        self.meshes()?;
        self.run_lists()?;
        self.instance_rows()?;
        self.annotations()?;
        self.scenes()?;
        self.owners()?;
        self.features()?;
        self.m.carried.check_positions(self.m)
    }

    fn material(&self, slot: Option<u16>, what: impl Fn() -> String) -> Result<(), String> {
        if let Some(slot) = slot {
            ensure!(
                self.materials.contains(&slot),
                "{} names material slot {slot}, which has no link",
                what()
            );
        }
        Ok(())
    }

    /// As [`material`](Self::material), for a field where 0 is none.
    fn paint(&self, slot: u16, what: impl Fn() -> String) -> Result<(), String> {
        self.material((slot != 0).then_some(slot), what)
    }

    /// Slot 0 is the default layer, with or without a link.
    fn layer(&self, slot: u16, what: impl Fn() -> String) -> Result<(), String> {
        ensure!(
            slot == 0 || self.layers.contains(&slot),
            "{} names layer slot {slot}, which has no link",
            what()
        );
        Ok(())
    }

    fn defref(&self, defref: u32, what: impl Fn() -> String) -> Result<(), String> {
        ensure!(
            self.m
                .definition_links
                .binary_search_by_key(&defref, |l| l.0)
                .is_ok(),
            "{} names definition {defref}, which has no link",
            what()
        );
        Ok(())
    }

    fn index(&self, i: usize, len: usize, what: impl Fn() -> String) -> Result<(), String> {
        ensure!(i < len, "{} is {i}, past a list of {len}", what());
        Ok(())
    }

    fn links(&self) -> Result<(), String> {
        let m = self.m;
        ensure!(
            m.definition_links.is_sorted_by(|a, b| a.0 < b.0),
            "definition_links are not sorted by key"
        );
        let mut linked = HashSet::new();
        for &(key, i) in &m.definition_links {
            self.index(i, m.definitions.len(), || "a definition link".into())?;
            ensure!(
                m.definitions
                    .get(i)
                    .is_some_and(|d| d.map_index.is_none_or(|map| map == key as usize)),
                "definition link {key} names definition {i}, whose map index differs"
            );
            linked.insert(i);
        }
        for (i, d) in m.definitions.iter().enumerate() {
            ensure!(
                d.map_index.is_none() || linked.contains(&i),
                "definitions[{i}] has no link"
            );
        }
        let mut slots = HashSet::new();
        for &(slot, i) in &m.material_links {
            self.index(i, m.materials.len(), || "a material link".into())?;
            ensure!(slot != 0, "a material link is at slot 0");
            ensure!(slots.insert(slot), "two material links at slot {slot}");
        }
        slots.clear();
        for &(slot, i) in &m.layer_links {
            self.index(i, m.layers.len(), || "a layer link".into())?;
            ensure!(slot != 0 || i == 0, "layer slot 0 is not layers[0]");
            ensure!(slots.insert(slot), "two layer links at slot {slot}");
        }
        Ok(())
    }

    fn current(&self) -> Result<(), String> {
        let m = self.m;
        for (held, len, what) in [
            (m.active_layer, m.layers.len(), "active_layer"),
            (m.current_material, m.materials.len(), "current_material"),
            (m.selected_scene, m.scenes.len(), "selected_scene"),
            (m.active_style, m.styles.len(), "active_style"),
        ] {
            if let Some(i) = held {
                self.index(i, len, || what.into())?;
            }
        }
        let text = m.text_defaults.iter().flat_map(|d| [d.font, d.screen_font]);
        let dimension = m.dimension_defaults.iter().map(|d| d.font);
        for font in text.chain(dimension).flatten() {
            self.index(font, m.fonts.len(), || "a default font".into())?;
        }
        Ok(())
    }

    fn meshes(&self) -> Result<(), String> {
        for (r, run) in self.m.geometry.iter().enumerate() {
            let mesh = &run.mesh;
            let n = mesh.vertices.len();
            for (len, what) in [
                (mesh.vertex_pids.len(), "vertex_pids"),
                (mesh.vertices_in.len(), "vertices_in"),
            ] {
                ensure!(
                    len == 0 || len == n,
                    "run {r}: {what} holds {len} for {n} vertices"
                );
            }
            for (i, f) in mesh.faces.iter().enumerate() {
                for ring in std::iter::once(&f.outer).chain(&f.holes) {
                    for &v in ring {
                        self.index(v as usize, n, || format!("run {r} face {i}: a vertex"))?;
                    }
                }
                let what = || format!("run {r} face {i}");
                self.material(f.front_material, what)?;
                self.material(f.back_material, what)?;
                self.layer(f.layer, what)?;
            }
            let mut members = vec![0u32; run.curves.len()];
            for (i, e) in mesh.edges.iter().enumerate() {
                let what = || format!("run {r} edge {i}");
                self.index(e.v0 as usize, n, what)?;
                self.index(e.v1 as usize, n, what)?;
                self.material(e.material, what)?;
                self.layer(e.layer, what)?;
                if let Some(c) = e.curve {
                    self.index(c as usize, run.curves.len(), || {
                        format!("run {r} edge {i}: its curve")
                    })?;
                    if let Some(n) = members.get_mut(c as usize) {
                        *n = n.saturating_add(1);
                    }
                }
            }
            for (i, (curve, &held)) in run.curves.iter().zip(&members).enumerate() {
                ensure!(
                    curve.members == held,
                    "run {r} curve {i} declares {} members and {held} edges name it",
                    curve.members
                );
            }
            if !run.curve_members.is_empty() {
                let plain: Vec<u32> = run
                    .curves
                    .iter()
                    .filter(|c| c.arc.is_none())
                    .map(|c| c.members)
                    .collect();
                ensure!(
                    run.curve_members == plain,
                    "run {r}: curve_members {:?} beside plain curves of {plain:?}",
                    run.curve_members
                );
            }
        }
        Ok(())
    }

    fn run_lists(&self) -> Result<(), String> {
        let patterns = self.m.features.hatch_patterns.len();
        for (r, run) in self.m.geometry.iter().enumerate() {
            for (i, p) in run.placed.iter().enumerate() {
                let what = || format!("run {r} placement {i}");
                self.defref(p.defref, what)?;
                self.paint(p.material, what)?;
                self.layer(p.layer, what)?;
            }
            for (i, p) in run.images.iter().enumerate() {
                let what = || format!("run {r} image {i}");
                self.defref(p.defref, what)?;
                self.paint(self.m.image_own_or_none(r, i).material, what)?;
                self.layer(p.layer, what)?;
            }
            for (i, s) in run.sections.iter().enumerate() {
                let what = || format!("run {r} section plane {i}");
                self.material(s.material, what)?;
                self.layer(s.layer, what)?;
                if let Some(h) = s.hatch {
                    self.index(h, patterns, || format!("run {r} section plane {i}: hatch"))?;
                }
            }
            for (i, g) in run.guide_points.iter().enumerate() {
                let what = || format!("run {r} guide point {i}");
                self.material(g.material, what)?;
                self.layer(g.layer, what)?;
            }
            for (i, p) in run.polylines.iter().enumerate() {
                let what = || format!("run {r} polyline {i}");
                self.material(p.material, what)?;
                self.layer(p.layer, what)?;
            }
            if let Some(id) = run.active_section {
                ensure!(
                    run.sections.iter().any(|s| s.pid == id),
                    "run {r}: the active section {id} is no section plane of the run"
                );
            }
            for id in run.relationships.iter().flatten() {
                ensure!(
                    self.pids.contains(id),
                    "run {r}: a relationship names {id}, which no entity has"
                );
            }
        }
        Ok(())
    }

    /// Each row of `instances` is joined to a placement, by map slot where
    /// both have one, else by position in run order and only when the ids
    /// agree; a placement may have no row.
    fn instance_rows(&self) -> Result<(), String> {
        let m = self.m;
        let placed: Vec<&PlacedInstance> = m.geometry.iter().flat_map(|r| &r.placed).collect();
        let by_slot: HashMap<usize, usize> = placed
            .iter()
            .enumerate()
            .filter_map(|(i, p)| Some((p.slot?, i)))
            .collect();
        let mut taken = HashSet::new();
        for (i, row) in m.instances.iter().enumerate() {
            let joined = row
                .slot
                .and_then(|s| by_slot.get(&s).copied())
                .or_else(|| {
                    let p = placed.get(i)?;
                    (row.slot.is_none() || p.slot.is_none()).then_some(i)
                })
                .filter(|&j| placed.get(j).is_some_and(|p| p.pid == row.pid) && taken.insert(j));
            let Some(&p) = joined.and_then(|j| placed.get(j)) else {
                return Err(format!("instances[{i}] is joined to no placement"));
            };
            let what = || format!("instances[{i}]");
            self.defref(row.defref, what)?;
            let definition = m
                .definition_links
                .binary_search_by_key(&p.defref, |l| l.0)
                .ok()
                .and_then(|at| m.definition_links.get(at))
                .and_then(|link| m.definitions.get(link.1))
                .map(|d| d.name.as_str());
            ensure!(
                row.definition.as_deref().is_none() || row.definition.as_deref() == definition,
                "instances[{i}] names the definition {:?}, its placement {definition:?}",
                row.definition
            );
            let differs = |field: &str| {
                Err(format!(
                    "instances[{i}].{field} differs from its placement's"
                ))
            };
            if row.defref != p.defref {
                return differs("defref");
            }
            if row.transform.map(f64::to_bits) != p.transform.map(f64::to_bits) {
                return differs("transform");
            }
            // The readers round the row's translation to five places.
            let close = (row.translation_m.iter())
                .zip(p.transform.iter().skip(9))
                .all(|(t, x)| (t - x / crate::INCH).abs() <= 1e-5);
            if !close {
                return differs("translation_m");
            }
            if row.material.is_some_and(|x| x != p.material) {
                return differs("material");
            }
            if row.layer.is_some_and(|x| x != p.layer) {
                return differs("layer");
            }
            if row.is_group.is_some_and(|x| x != p.is_group) {
                return differs("is_group");
            }
            if row.hidden.is_some_and(|x| x != p.hidden) {
                return differs("hidden");
            }
            if row.casts_shadows.is_some_and(|x| x != p.casts_shadows) {
                return differs("casts_shadows");
            }
            if row
                .receives_shadows
                .is_some_and(|x| x != p.receives_shadows)
            {
                return differs("receives_shadows");
            }
            if row.locked.is_some_and(|x| x != p.locked) {
                return differs("locked");
            }
            if row.guid != p.guid {
                return differs("guid");
            }
        }
        Ok(())
    }

    fn annotations(&self) -> Result<(), String> {
        let m = self.m;
        let container = |def_index: Option<usize>, what: &dyn Fn() -> String| {
            if let Some(map) = def_index {
                ensure!(
                    self.definitions.contains_key(&map),
                    "{}: def_index {map} names no definition",
                    what()
                );
            }
            Ok(())
        };
        let font = |font: Option<usize>, what: &dyn Fn() -> String| match font {
            Some(f) => self.index(f, m.fonts.len(), || format!("{}: font", what())),
            None => Ok(()),
        };
        for (i, g) in m.guides.iter().enumerate() {
            let what = || format!("guides[{i}]");
            container(g.def_index, &what)?;
            self.material(g.material, what)?;
            self.layer(g.layer, what)?;
        }
        for (i, t) in m.texts.iter().enumerate() {
            let what = || format!("texts[{i}]");
            container(t.def_index, &what)?;
            font(t.font, &what)?;
            self.material(t.material, what)?;
            self.layer(t.layer, what)?;
            self.anchor(&t.anchor, t.def_index, &what)?;
        }
        for (i, d) in m.dimensions.iter().enumerate() {
            let what = || format!("dimensions[{i}]");
            container(d.def_index, &what)?;
            font(d.font, &what)?;
            self.material(d.material, what)?;
            self.layer(d.layer, what)?;
            self.anchor(&d.start, d.def_index, &what)?;
            self.anchor(&d.end, d.def_index, &what)?;
        }
        for (i, d) in m.radial_dimensions.iter().enumerate() {
            let what = || format!("radial_dimensions[{i}]");
            container(d.def_index, &what)?;
            font(d.font, &what)?;
            self.material(d.material, what)?;
            self.layer(d.layer, what)?;
            if let Some(id) = d.edge {
                let run = self.runs.get(&d.def_index).and_then(|&r| m.geometry.get(r));
                ensure!(
                    run.is_some_and(|r| r.mesh.edges.iter().any(|e| e.pid == id)),
                    "{}: edge {id} is no edge of its container",
                    what()
                );
            }
        }
        Ok(())
    }

    /// The path is followed as the writers follow it: each step the first
    /// placement with that id in the container reached. The entity is one
    /// of the container the path ends in, as the accessor reads it (R5.3).
    fn anchor(
        &self,
        anchor: &Anchor,
        from: Option<usize>,
        what: &dyn Fn() -> String,
    ) -> Result<(), String> {
        for (entity, path) in [
            (anchor.entity, &anchor.path),
            (anchor.second, &anchor.second_path),
        ] {
            let at = match self.walk(from, path) {
                Ok(at) => at.last().copied().unwrap_or(from),
                // The archive container stores the path of an anchor in a
                // definition from the model's root, through a placement of
                // that definition.
                Err(step) => match self.walk(None, path) {
                    Ok(at) if from.is_some() && at.contains(&from) => {
                        at.last().copied().unwrap_or(from)
                    }
                    _ => return Err(format!("{}: the anchor's path step {step} fails", what())),
                },
            };
            if let Some(id) = entity {
                ensure!(
                    run_pids(self.m, at, &self.runs).any(|x| x == id),
                    "{}: the anchored entity {id} is not there",
                    what()
                );
            }
        }
        Ok(())
    }

    /// The `def_index` of the container each step of a path leads to,
    /// starting at `from`; or the first step that fails.
    fn walk(&self, from: Option<usize>, path: &[u32]) -> Result<Vec<Option<usize>>, u32> {
        let mut at = from;
        let mut out = Vec::with_capacity(path.len());
        for &step in path {
            let next = self
                .runs
                .get(&at)
                .and_then(|&r| {
                    self.m
                        .geometry
                        .get(r)?
                        .placed
                        .iter()
                        .find(|p| p.pid == step)
                })
                .and_then(|p| self.child(p.defref));
            at = Some(next.ok_or(step)?);
            out.push(at);
        }
        Ok(out)
    }

    /// The `def_index` of the run of the definition `defref` names: its
    /// map index, or without one the link's key.
    fn child(&self, defref: u32) -> Option<usize> {
        let links = &self.m.definition_links;
        let at = links.binary_search_by_key(&defref, |l| l.0).ok()?;
        let &(key, i) = links.get(at)?;
        let definition = self.m.definitions.get(i)?;
        Some(definition.map_index.unwrap_or(key as usize))
    }

    fn scenes(&self) -> Result<(), String> {
        let m = self.m;
        for (i, s) in m.scenes.iter().enumerate() {
            for id in s.hidden_entities.iter().chain(&s.active_section_planes) {
                ensure!(
                    self.entity_pids.contains(id),
                    "scenes[{i}] names the entity {id}, which no entity has"
                );
            }
            for &layer in &s.hidden_layers {
                self.index(layer, m.layers.len(), || {
                    format!("scenes[{i}]: a hidden layer")
                })?;
            }
            if let Some(style) = &s.style {
                ensure!(
                    m.styles.iter().any(|x| &x.name == style),
                    "scenes[{i}] names the style {style:?}, which no style has"
                );
            }
        }
        Ok(())
    }

    fn owners(&self) -> Result<(), String> {
        for a in &self.m.dictionaries {
            ensure!(
                owner_exists(self.m, a.owner),
                "the dictionaries of {:?}, which is not there",
                a.owner
            );
        }
        for &(r, i) in self.m.image_own.keys() {
            ensure!(
                owner_exists(self.m, Owner::Image(r, i)),
                "image_own of run {r} image {i}, which is not there"
            );
        }
        for &owner in self.m.edge_textures.keys() {
            ensure!(
                matches!(owner, Owner::Edge(..)) && owner_exists(self.m, owner),
                "the edge placements of {owner:?}, which is no edge of the model"
            );
        }
        Ok(())
    }

    fn features(&self) -> Result<(), String> {
        let m = self.m;
        let f = &m.features;
        let (materials, layers) = (m.materials.len(), m.layers.len());
        let (patterns, scenes) = (f.hatch_patterns.len(), m.scenes.len());
        for &(material, pattern) in &f.material_hatch {
            self.index(material, materials, || "material_hatch: material".into())?;
            self.index(pattern, patterns, || "material_hatch: pattern".into())?;
        }
        for &(row, pattern) in &f.instance_hatch {
            self.index(row, m.instances.len(), || "instance_hatch: row".into())?;
            self.index(pattern, patterns, || "instance_hatch: pattern".into())?;
        }
        let mut open: Vec<&LayerFolder> = f.layer_folders.iter().collect();
        while let Some(folder) = open.pop() {
            for &layer in &folder.layers {
                self.index(layer, layers, || "a layer folder's layer".into())?;
            }
            open.extend(&folder.folders);
        }
        for &(layer, style) in &f.layer_line_styles {
            self.index(layer, layers, || "layer_line_styles: layer".into())?;
            self.index(style, LINE_STYLES, || "layer_line_styles: style".into())?;
        }
        for &(layer, _) in &f.layer_page_behavior {
            self.index(layer, layers, || "layer_page_behavior: layer".into())?;
        }
        for &(material, _) in &f.material_pbr {
            self.index(material, materials, || "material_pbr: material".into())?;
        }
        let environments = f.environments.len();
        if let Some(e) = f.current_environment {
            self.index(e, environments, || "current_environment".into())?;
        }
        for (scene, page) in &f.scene_environment {
            self.index(*scene, scenes, || "scene_environment: scene".into())?;
            if let Some(e) = page.environment {
                self.index(e, environments, || "scene_environment: environment".into())?;
            }
        }
        for (scene, page) in &f.scene_pages {
            self.index(*scene, scenes, || "scene_pages: scene".into())?;
            for &folder in &page.hidden_layer_folders {
                self.index(folder, self.folders, || "scene_pages: folder".into())?;
            }
        }
        let definitions = m.definitions.len();
        for s in &f.snaps {
            if let Some(d) = s.definition {
                self.index(d, definitions, || "a snap's definition".into())?;
            }
        }
        for p in &f.procedures {
            self.index(p.definition, definitions, || {
                "a procedure's definition".into()
            })?;
            for r in &p.results {
                self.index(r.definition, definitions, || {
                    "a procedure result's definition".into()
                })?;
                let what = || "a procedure result".to_string();
                self.paint(r.material, what)?;
                self.layer(r.layer, what)?;
            }
        }
        Ok(())
    }
}

/// The persistent ids of the entities of a run's lists but its vertices.
fn listed_pids(run: &GeometryRun) -> impl Iterator<Item = u32> + '_ {
    (run.mesh.faces.iter().map(|x| x.pid))
        .chain(run.mesh.edges.iter().map(|x| x.pid))
        .chain(run.curves.iter().map(|x| x.pid))
        .chain(run.placed.iter().map(|x| x.pid))
        .chain(run.images.iter().map(|x| x.pid))
        .chain(run.sections.iter().map(|x| x.pid))
        .chain(run.guide_points.iter().map(|x| x.pid))
        .chain(run.polylines.iter().map(|x| x.pid))
}

/// The persistent ids, 0 apart, of the entities of the container with the
/// map index `at`: its run's lists and the model's annotations for it.
fn run_pids<'a>(
    m: &'a RawModel,
    at: Option<usize>,
    runs: &HashMap<Option<usize>, usize>,
) -> impl Iterator<Item = u32> + 'a {
    let run = runs.get(&at).and_then(|&r| m.geometry.get(r));
    let listed = run.into_iter().flat_map(|run| {
        let vertices = run.mesh.vertex_pids.iter().copied();
        vertices.chain(listed_pids(run))
    });
    let annotations = (m.guides.iter().map(|x| (x.def_index, x.pid)))
        .chain(m.texts.iter().map(|x| (x.def_index, x.pid)))
        .chain(m.dimensions.iter().map(|x| (x.def_index, x.pid)))
        .chain(m.radial_dimensions.iter().map(|x| (x.def_index, x.pid)))
        .filter(move |&(d, _)| d == at)
        .map(|(_, pid)| pid);
    listed.chain(annotations).filter(|&id| id != 0)
}

/// Whether `owner` names something the model holds.
pub(crate) fn owner_exists(m: &RawModel, owner: Owner) -> bool {
    let run = |r: usize| m.geometry.get(r);
    match owner {
        Owner::Definition(i) => i < m.definitions.len(),
        Owner::Material(i) => i < m.materials.len(),
        Owner::Layer(i) => i < m.layers.len(),
        Owner::Face(r, i) => run(r).is_some_and(|x| i < x.mesh.faces.len()),
        Owner::Vertex(r, i) => run(r).is_some_and(|x| i < x.mesh.vertices.len()),
        Owner::Edge(r, i) => run(r).is_some_and(|x| i < x.mesh.edges.len()),
        Owner::Curve(r, i) => run(r).is_some_and(|x| i < x.curves.len()),
        Owner::Instance(r, i) => run(r).is_some_and(|x| i < x.placed.len()),
        Owner::Image(r, i) => run(r).is_some_and(|x| i < x.images.len()),
        Owner::SectionPlane(r, i) => run(r).is_some_and(|x| i < x.sections.len()),
        Owner::GuidePoint(r, i) => run(r).is_some_and(|x| i < x.guide_points.len()),
        Owner::Polyline(r, i) => run(r).is_some_and(|x| i < x.polylines.len()),
        Owner::Guide(i) => i < m.guides.len(),
        Owner::Text(i) => i < m.texts.len(),
        Owner::Dimension(i) => i < m.dimensions.len(),
        Owner::RadialDimension(i) => i < m.radial_dimensions.len(),
        Owner::LineStyle(i) => i < LINE_STYLES,
        Owner::Scene(i)
        | Owner::SceneRendering(i)
        | Owner::SceneShadowInfo(i)
        | Owner::SceneAxes(i) => i < m.scenes.len(),
        Owner::LayerFolder(i) => i < count_folders(&m.features.layer_folders),
        Owner::HatchPattern(i) => i < m.features.hatch_patterns.len(),
        Owner::Style(i) => i < m.styles.len(),
        Owner::Model
        | Owner::RenderingOptions
        | Owner::CurrentStyle
        | Owner::Axes
        | Owner::ShadowInfo
        | Owner::Materials
        | Owner::Layers
        | Owner::Definitions
        | Owner::Scenes
        | Owner::Styles
        | Owner::LineStyles
        | Owner::HatchPatterns
        | Owner::Environments => true,
    }
}

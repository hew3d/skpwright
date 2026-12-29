//! The model-wide settings, the kinds that are stored as their raw struct
//! (watermarks, classifications, hatch patterns, environments), snaps and
//! procedures.

use std::collections::HashMap;

use crate::archive_build::entry_name;
use crate::archive_build::FolderNames;
use crate::archive_build_features::{check_environment, check_hatch_texture};
use crate::edit::{gone, same, Named};
use crate::edit_annot::listed_mut;
use crate::edit_scene::axes_to_raw;
use crate::model::geo_located_in;
use crate::twin::Length;
use crate::{
    Animation, AttrValue, Attribute, Attributes, Axes, Camera, Classification, ClassificationId,
    Crs, CurrentStyle, DefinitionId, Dictionary, DimensionDefaults, Entities, Environment,
    EnvironmentId, Error, GeoLocation, HatchPattern, HatchPatternId, LayerId, MaterialId, Model,
    Owner, Procedure, ProcedureData, ProcedureId, ProcedureKind, ProcedureResult, RenderHatch,
    RenderingOptions, SceneId, ShadowInfo, Snap, SnapData, SnapId, StyleId, TextDefaults, Units,
    Value, Watermark, WatermarkId,
};

/// The names of the geo-location entries.
const GEO_KEYS: [&str; 6] = [
    "GeoReferenceNorthAngle",
    "Latitude",
    "Longitude",
    "ModelTranslationX",
    "ModelTranslationY",
    "UsesGeoReferencing",
];
const GEO: &str = "GeoReference";

impl Model {
    /// Set the current view.
    pub fn set_camera(&mut self, camera: Option<Camera>) -> Result<(), Error> {
        let prior = self.raw.camera.as_ref();
        if !same(&prior.map(Camera::of), &camera) {
            self.raw.camera = camera.map(|c| c.to_raw(prior));
            self.changed = true;
        }
        Ok(())
    }

    /// Set the model's drawing axes.
    pub fn set_axes(&mut self, axes: Option<Axes>) -> Result<(), Error> {
        let prior = self.raw.axes.as_ref();
        if !same(&prior.map(Axes::of), &axes) {
            self.raw.axes = axes.map(|a| axes_to_raw(&a, prior));
            self.changed = true;
        }
        Ok(())
    }

    /// Set the display settings.
    pub fn set_rendering(&mut self, rendering: Option<RenderingOptions>) -> Result<(), Error> {
        if !same(&self.raw.rendering, &rendering) {
            self.raw.rendering = rendering;
            self.changed = true;
        }
        Ok(())
    }

    /// Set the shadow settings.
    pub fn set_shadows(&mut self, shadows: Option<ShadowInfo>) -> Result<(), Error> {
        if !same(&self.raw.shadows, &shadows) {
            self.raw.shadows = shadows;
            self.changed = true;
        }
        Ok(())
    }

    /// Set the unit settings.
    pub fn set_units(&mut self, units: Units) -> Result<(), Error> {
        if !same(&self.raw.units, &units) {
            self.raw.units = units;
            self.changed = true;
        }
        Ok(())
    }

    /// Set the animation settings.
    pub fn set_animation(&mut self, animation: Animation) -> Result<(), Error> {
        if !same(&self.raw.animation, &animation) {
            self.raw.animation = animation;
            self.changed = true;
        }
        Ok(())
    }

    /// Select a scene, or none.
    pub fn set_selected_scene(&mut self, scene: Option<SceneId>) -> Result<(), Error> {
        let at = scene
            .map(|s| (self.tables.scenes.position(s.0)).ok_or_else(|| gone("scene")))
            .transpose()?;
        if self.selected_scene() != scene {
            self.raw.selected_scene = at;
            self.changed = true;
        }
        Ok(())
    }

    /// Make a style the active one; `None` stores none, and the first
    /// style is then the active one. The current-settings record follows.
    pub fn set_active_style(&mut self, style: Option<StyleId>) -> Result<(), Error> {
        let at = style
            .map(|s| (self.tables.styles.position(s.0)).ok_or_else(|| gone("style")))
            .transpose()?;
        if self.active_style() == style {
            return Ok(());
        }
        let name = |m: &Model| {
            let style = m.active_style().and_then(|s| m.style(s));
            style.map(|s| s.name().to_owned())
        };
        let old = name(self);
        self.raw.active_style = at;
        if let (Some(old), Some(new)) = (old, name(self)) {
            self.rename_current_style(&old, &new);
        }
        self.changed = true;
        Ok(())
    }

    /// Set the layer new entities are drawn on.
    pub fn set_active_layer(&mut self, layer: LayerId) -> Result<(), Error> {
        let at = (self.tables.layers.position(layer.0)).ok_or_else(|| gone("layer"))?;
        self.layer(layer).ok_or_else(|| gone("layer"))?;
        if self.active_layer() != layer {
            self.list_default_layer();
            self.raw.active_layer = Some(at);
            self.changed = true;
        }
        Ok(())
    }

    /// Set the material the paint tool applies.
    pub fn set_current_material(&mut self, material: Option<MaterialId>) -> Result<(), Error> {
        let at = material
            .map(|m| (self.tables.materials.position(m.0)).ok_or_else(|| gone("material")))
            .transpose()?;
        if self.current_material() != material {
            self.raw.current_material = at;
            self.changed = true;
        }
        Ok(())
    }

    /// Set the environment in use.
    pub fn set_current_environment(
        &mut self,
        environment: Option<EnvironmentId>,
    ) -> Result<(), Error> {
        let at = environment
            .map(|e| (self.tables.environments.position(e.0)).ok_or_else(|| gone("environment")))
            .transpose()?;
        if self.current_environment() != environment {
            self.raw.features.current_environment = at;
            self.changed = true;
        }
        Ok(())
    }

    /// Set the coordinate reference system.
    pub fn set_coordinate_reference(&mut self, crs: Option<Crs>) -> Result<(), Error> {
        if !same(&self.raw.features.crs, &crs) {
            self.raw.features.crs = crs;
            self.changed = true;
        }
        Ok(())
    }

    /// Set the hatch drawn on section cuts.
    pub fn set_render_hatch(&mut self, hatch: Option<RenderHatch>) -> Result<(), Error> {
        if !same(&self.raw.features.render_hatch, &hatch) {
            self.raw.features.render_hatch = hatch;
            self.changed = true;
        }
        Ok(())
    }

    /// Set or remove the current-settings style record. The name and the
    /// description are stored as given. A record's modified flag becomes
    /// the model's ([`style_modified`](Self::style_modified)); removing the
    /// record leaves it. The flag is written as held and is not worked out
    /// from the settings, except that a file read from the archive container
    /// whose current settings have been edited can change it. The record's
    /// name is its folder's name in the archive: a name the active style's
    /// folder already has, or one holding a character a folder name cannot,
    /// is changed when the file is written, with a note.
    /// [`set_active_style`](Self::set_active_style) renames a held record,
    /// so set the active style first. A stream-container file does not hold
    /// the record.
    pub fn set_current_style(&mut self, current: Option<CurrentStyle>) -> Result<(), Error> {
        if let Some(c) = &current {
            self.set_style_modified(c.modified);
        }
        if self.raw.features.current_style != current {
            self.raw.features.current_style = current;
            self.changed = true;
        }
        Ok(())
    }

    /// Set whether the current settings are marked as modified from the
    /// active style's. [`CurrentStyle::modified`](crate::CurrentStyle) of a
    /// held record is the same value.
    pub fn set_style_modified(&mut self, modified: bool) {
        let record = self.raw.features.current_style.as_mut();
        let record_apart = record.as_ref().is_some_and(|c| c.modified != modified);
        if let Some(c) = record {
            c.modified = modified;
        }
        if self.raw.style_modified != modified || record_apart {
            self.raw.style_modified = modified;
            self.changed = true;
        }
    }

    /// Set whether textures are drawn anti-aliased.
    pub fn set_anti_aliased_textures(&mut self, anti_aliased: Option<bool>) -> Result<(), Error> {
        if self.raw.anti_aliased_textures != anti_aliased {
            self.raw.anti_aliased_textures = anti_aliased;
            self.changed = true;
        }
        Ok(())
    }

    /// Set the defaults for new texts.
    pub fn set_text_defaults(&mut self, defaults: Option<TextDefaults>) -> Result<(), Error> {
        let raw = match &defaults {
            None => None,
            Some(d) => Some(crate::settings::TextDefaults {
                font: self.font_position(d.font)?,
                screen_font: self.font_position(d.screen_font)?,
                arrow: d.arrow,
                leader_text_color: rgba(d.leader_text_color),
                screen_text_color: rgba(d.screen_text_color),
                leader: d.leader,
            }),
        };
        if self.text_defaults() != defaults {
            self.raw.text_defaults = raw;
            self.changed = true;
        }
        Ok(())
    }

    /// Set the defaults for new dimensions.
    pub fn set_dimension_defaults(
        &mut self,
        defaults: Option<DimensionDefaults>,
    ) -> Result<(), Error> {
        let raw = match &defaults {
            None => None,
            Some(d) => Some(crate::settings::DimensionDefaults {
                font: self.font_position(d.font)?,
                aligned: d.aligned,
                arrow: d.arrow,
                text_position: d.text_position,
                color: rgba(d.color),
                highlight_non_associated: d.highlight_non_associated,
                radius_prefix: d.radius_prefix,
                hide_foreshortened: d.hide_foreshortened,
                hide_small: d.hide_small,
            }),
        };
        if self.dimension_defaults() != defaults {
            self.raw.dimension_defaults = raw;
            self.changed = true;
        }
        Ok(())
    }

    /// Set where the model is on the earth, or take the location away. The
    /// translation is stored as given: its unit is not converted.
    pub fn set_geo_location(&mut self, location: Option<GeoLocation>) -> Result<(), Error> {
        if same(&self.geo_location(), &location) {
            return Ok(());
        }
        let in_dictionaries = !self.raw.dictionaries.is_empty();
        let raw = &mut *self.raw;
        match location {
            None => {
                let own = (raw.dictionaries.iter()).filter(|a| a.owner == Owner::Model);
                let own = own.flat_map(|a| &a.dictionaries).enumerate();
                let (mut gone, mut left) = (Vec::new(), 0);
                for (at, d) in own {
                    if d.name == GEO {
                        gone.push(at);
                    } else {
                        left += 1;
                    }
                }
                raw.carried.cut_dictionaries(Owner::Model, &gone, left);
                for a in raw
                    .dictionaries
                    .iter_mut()
                    .filter(|a| a.owner == Owner::Model)
                {
                    a.dictionaries.retain(|d| d.name != GEO);
                }
                raw.dictionaries
                    .retain(|a| a.owner != Owner::Model || !a.dictionaries.is_empty());
                // The entries would bring the location back once no
                // dictionary is left.
                raw.attributes
                    .retain(|a| !GEO_KEYS.contains(&a.key.as_str()));
                raw.geo_located = false;
            }
            Some(g) => {
                let [x, y] = g.model_translation;
                let numbers = [g.north_angle, g.latitude, g.longitude, x, y];
                if in_dictionaries {
                    let entries = (numbers.map(Value::Double).into_iter())
                        .chain([Value::Bool(g.uses_georeferencing)]);
                    let held = geo_dictionary(&mut raw.dictionaries);
                    for (key, value) in GEO_KEYS.into_iter().zip(entries) {
                        match held.entries.iter_mut().find(|e| e.0 == key) {
                            Some(entry) => entry.1 = value,
                            None => held.entries.push((key.into(), value)),
                        }
                    }
                } else {
                    let entries = (numbers.map(AttrValue::F64).into_iter())
                        .chain([AttrValue::Bool(g.uses_georeferencing)]);
                    for (key, value) in GEO_KEYS.into_iter().zip(entries) {
                        match raw.attributes.iter_mut().find(|a| a.key == key) {
                            Some(entry) => entry.value = value,
                            None => raw.attributes.push(Attribute {
                                key: key.into(),
                                value,
                            }),
                        }
                    }
                    raw.geo_located = g.uses_georeferencing;
                }
            }
        }
        if !raw.dictionaries.is_empty() {
            raw.geo_located = geo_located_in(&raw.dictionaries);
        }
        self.changed = true;
        Ok(())
    }

    /// Add a watermark to the current view's, stored as given.
    pub fn add_watermark(&mut self, data: Watermark) -> Result<WatermarkId, Error> {
        let at = self.raw.watermarks.len();
        self.raw.watermarks.push(data);
        self.changed = true;
        Ok(WatermarkId(self.tables.watermarks.insert(at)))
    }

    /// Add a classification schema, stored as given.
    pub fn add_classification(&mut self, data: Classification) -> Result<ClassificationId, Error> {
        let at = self.raw.classifications.len();
        self.raw.classifications.push(data);
        self.changed = true;
        Ok(ClassificationId(self.tables.classifications.insert(at)))
    }

    fn unique_hatch_name(&mut self, name: &str, but: Option<usize>) -> String {
        self.unique_in(Named::Hatch, name, "Pattern", but)
    }

    fn unique_environment_name(&mut self, name: &str, but: Option<usize>) -> String {
        self.unique_in(Named::Environment, name, "Environment", but)
    }

    /// `InvalidInput` for a hatch pattern the writer would refuse.
    fn check_hatch(&self, data: &HatchPattern, _at: Option<usize>) -> Result<(), Error> {
        writable(check_hatch_texture(data))
    }

    /// `InvalidInput` for an environment the writer would refuse at `at`, or
    /// last, among those of the model, or whose image it would leave out.
    fn check_environment(&self, data: &Environment, at: Option<usize>) -> Result<(), Error> {
        check_image_path(data)?;
        // Its folder depends on the names before its own.
        let before = &self.raw.features.environments;
        let before = &before[..at.unwrap_or(before.len())];
        let mut taken = FolderNames::default();
        for e in before {
            entry_name(&e.name, &mut taken);
        }
        let folder = entry_name(&data.name, &mut taken);
        writable(check_environment(data, &folder))
    }

    /// [`check_environment`](Self::check_environment) for one added last,
    /// by the folders kept of those before it.
    fn check_new_environment(&mut self, data: &Environment) -> Result<(), Error> {
        check_image_path(data)?;
        let folder = self.environment_folders().1.peek(&data.name);
        writable(check_environment(data, &folder))
    }

    /// The number of environments and their archive folders.
    fn environment_folders(&mut self) -> &mut (usize, FolderNames) {
        let all = &self.raw.features.environments;
        let held = &mut self.tables.lookups.environment_folders;
        if held.as_ref().is_some_and(|h| h.0 != all.len()) {
            *held = None;
        }
        held.get_or_insert_with(|| {
            let mut folders = FolderNames::default();
            for e in all {
                entry_name(&e.name, &mut folders);
            }
            (all.len(), folders)
        })
    }

    /// Add a hatch pattern. A name in use gets a suffix, and an empty one
    /// is `Pattern`.
    ///
    /// A texture whose [`path`](crate::HatchTexture::path) is empty, leaves
    /// the pattern's folder or is that of the pattern's own definition is
    /// [`ErrorKind::InvalidInput`](crate::ErrorKind).
    pub fn add_hatch_pattern(&mut self, mut data: HatchPattern) -> Result<HatchPatternId, Error> {
        data.name = self.unique_hatch_name(&data.name, None);
        self.check_hatch(&data, None)?;
        let at = self.raw.features.hatch_patterns.len();
        self.note_added(Named::Hatch, &data.name);
        self.raw.features.hatch_patterns.push(data);
        self.changed = true;
        Ok(HatchPatternId(self.tables.hatch_patterns.insert(at)))
    }

    /// Add an environment. A name in use gets a suffix, and an empty one
    /// is `Environment`.
    ///
    /// What the writer would refuse or leave out is
    /// [`ErrorKind::InvalidInput`](crate::ErrorKind): an image with no
    /// [`path`](crate::EnvironmentImage::path), a path that leaves the
    /// environment's folder or is that of another entry in it, a name or a
    /// path XML cannot carry, and in `other_attrs` a name that is not an XML
    /// name, is there twice or is that of a field. A whole entry name as the
    /// path is checked against the folder of now: renaming or removing
    /// another environment can move it, and writing is then refused.
    pub fn add_environment(&mut self, mut data: Environment) -> Result<EnvironmentId, Error> {
        data.name = self.unique_environment_name(&data.name, None);
        self.check_new_environment(&data)?;
        let at = self.raw.features.environments.len();
        self.note_added(Named::Environment, &data.name);
        let folders = self.environment_folders();
        entry_name(&data.name, &mut folders.1);
        folders.0 += 1;
        self.raw.features.environments.push(data);
        self.changed = true;
        Ok(EnvironmentId(self.tables.environments.insert(at)))
    }

    /// Add a snap to a definition, or to the model itself.
    pub fn add_snap(
        &mut self,
        definition: Option<DefinitionId>,
        data: SnapData,
    ) -> Result<SnapId, Error> {
        let definition = definition
            .map(|d| (self.tables.definitions.position(d.0)).ok_or_else(|| gone("definition")))
            .transpose()?;
        let mut snap = Snap {
            definition,
            pid: self.next_pid()?,
            normal: data.normal,
            third_axis: data.third_axis,
            x_axis: data.x_axis,
            kind: data.kind,
            ..Default::default()
        };
        snap.set_position_in(data.position);
        // The model's own come before the definitions'.
        let list = &self.raw.features.snaps;
        let own = list.iter().position(|s| s.definition.is_some());
        let at = match definition {
            None => own.unwrap_or(list.len()),
            Some(_) => list.len(),
        };
        self.raw.features.snaps.insert(at, snap);
        // The lists name a snap by its place, and those after it move up.
        (self.raw.carried).move_listed_snaps(|i| Some(if i >= at { i + 1 } else { i }));
        self.changed = true;
        Ok(SnapId(self.tables.snaps.insert(at)))
    }

    /// The raw forms of a procedure's results, each with a new id.
    fn procedure_results(
        &mut self,
        own: DefinitionId,
        results: &[ProcedureResult],
    ) -> Result<Vec<crate::features::ProcedureResult>, Error> {
        // Nothing changes unless every handle is good.
        for r in results {
            let definition = r.definition.ok_or_else(|| {
                Error::invalid_input("a procedure result places a definition".into())
            })?;
            self.placeable(Entities::Definition(own), definition)?;
            if definition == own {
                return Err(Error::invalid_model(
                    "the definition would contain itself".into(),
                ));
            }
            self.check_refs(r.layer, r.material)?;
        }
        let mut out = Vec::with_capacity(results.len());
        for r in results {
            let definition = (r.definition)
                .and_then(|d| self.tables.definitions.position(d.0))
                .ok_or_else(|| gone("definition"))?;
            let (layer, material) = self.slots(r.layer, r.material)?;
            out.push(crate::features::ProcedureResult {
                pid: self.next_pid()?,
                definition,
                transform: r.transform.0,
                is_group: r.is_group,
                material: material.unwrap_or(0),
                layer,
                hidden: r.hidden,
                casts_shadows: r.casts_shadows,
                receives_shadows: r.receives_shadows,
                locked: r.locked,
                guid: r.guid.clone(),
            });
        }
        Ok(out)
    }

    /// The positions of the procedures of each definition, by its position.
    pub(crate) fn procedures_held(&mut self) -> &mut HashMap<usize, Vec<usize>> {
        let held = &self.raw.features.procedures;
        self.tables.lookups.procedures.get_or_insert_with(|| {
            let mut out: HashMap<usize, Vec<usize>> = HashMap::new();
            for (at, p) in held.iter().enumerate() {
                out.entry(p.definition).or_default().push(at);
            }
            out
        })
    }

    /// Whether the definition whose entities the run at `run` holds has a
    /// procedure.
    pub(crate) fn has_procedure(&mut self, run: usize) -> bool {
        let raw = &*self.raw;
        let Some(map) = raw.geometry.get(run).and_then(|r| r.def_index) else {
            return false;
        };
        let maps = self.tables.lookups.procedure_maps.get_or_insert_with(|| {
            let of = raw.features.procedures.iter().map(|p| p.definition);
            of.filter_map(|d| raw.definitions.get(d)?.map_index)
                .collect()
        });
        maps.contains(&map)
    }

    /// The definitions at the positions `placed` are placed by results of
    /// `own`, those at `was` no longer.
    fn note_results(&mut self, own: DefinitionId, was: &[usize], placed: &[usize]) {
        let id = |m: &Model, at: usize| m.tables.definitions.id(at).map(DefinitionId);
        for &at in was {
            if let Some(d) = id(self, at) {
                self.note_unnested(own, d);
            }
        }
        for &at in placed {
            if let Some(d) = id(self, at) {
                self.note_nested(own, d);
            }
        }
    }

    /// Name a procedure in the model's registry, if it is not there.
    fn register_procedure(&mut self, name: &str) {
        let kinds = &self.raw.features.procedure_kinds;
        let held = &mut self.tables.lookups.procedure_kinds;
        if held.as_ref().is_some_and(|h| h.0 != kinds.len()) {
            *held = None;
        }
        let (count, names) = held.get_or_insert_with(|| {
            let names = kinds.iter().map(|k| k.name.clone()).collect();
            (kinds.len(), names)
        });
        if names.insert(name.into()) {
            *count += 1;
            self.raw.features.procedure_kinds.push(ProcedureKind {
                name: name.into(),
                description: String::new(),
            });
        }
    }

    /// Set the description of the procedure kind of a name in
    /// [`procedure_kinds`](Self::procedure_kinds). A name the registry does
    /// not hold is added with it: a registry can hold a kind that no
    /// procedure uses.
    pub fn set_procedure_kind_description(
        &mut self,
        name: &str,
        description: &str,
    ) -> Result<(), Error> {
        // The registry may gain a name here.
        self.tables.lookups.procedure_kinds = None;
        let kinds = &mut self.raw.features.procedure_kinds;
        match kinds.iter_mut().find(|k| k.name == name) {
            Some(kind) if kind.description == description => return Ok(()),
            Some(kind) => kind.description = description.into(),
            None => kinds.push(ProcedureKind {
                name: name.into(),
                description: description.into(),
            }),
        }
        self.changed = true;
        Ok(())
    }

    /// Add the procedure that made a definition's content, one at most for
    /// a definition; `InvalidInput` for a second, and for a result that
    /// places an image's definition or is in one.
    pub fn add_procedure(
        &mut self,
        definition: DefinitionId,
        data: ProcedureData,
    ) -> Result<ProcedureId, Error> {
        let position =
            (self.tables.definitions.position(definition.0)).ok_or_else(|| gone("definition"))?;
        if self.procedures_held().contains_key(&position) {
            return Err(Error::invalid_input(
                "the definition has a procedure".into(),
            ));
        }
        let results = self.procedure_results(definition, &data.results)?;
        self.register_procedure(&data.name);
        let at = self.raw.features.procedures.len();
        self.procedures_held().entry(position).or_default().push(at);
        self.tables.lookups.procedure_maps = None;
        let placed: Vec<usize> = results.iter().map(|r| r.definition).collect();
        self.note_results(definition, &[], &placed);
        self.raw.features.procedures.push(Procedure {
            definition: position,
            name: data.name,
            version: data.version,
            flags: data.flags,
            parameters: data.parameters,
            results,
        });
        self.changed = true;
        Ok(ProcedureId(self.tables.procedures.insert(at)))
    }
}

/// `InvalidInput` for an environment with an image the writer would leave
/// out.
fn check_image_path(data: &Environment) -> Result<(), Error> {
    if data.image.path.is_empty() && !data.hdr.is_empty() {
        return Err(Error::invalid_input(format!(
            "environment {:?} has an image and no path for it",
            data.name
        )));
    }
    Ok(())
}

/// What a check of the writer says of an argument.
fn writable(checked: Result<(), Error>) -> Result<(), Error> {
    checked.map_err(|e| Error::invalid_input(e.message().into()))
}

fn rgba(c: crate::Color) -> [u8; 4] {
    [c.r, c.g, c.b, c.a]
}

/// The model's `GeoReference` dictionary, added last among the model's own
/// if it has none.
fn geo_dictionary(all: &mut Vec<Attributes>) -> &mut Dictionary {
    let found = all.iter().enumerate().find_map(|(i, a)| {
        let at = a.dictionaries.iter().position(|d| d.name == GEO)?;
        (a.owner == Owner::Model).then_some((i, at))
    });
    let (i, at) = found.unwrap_or_else(|| {
        let entry = all.iter().rposition(|a| a.owner == Owner::Model);
        let i = entry.unwrap_or_else(|| {
            all.push(Attributes {
                owner: Owner::Model,
                dictionaries: Vec::new(),
            });
            all.len() - 1
        });
        all[i].dictionaries.push(Dictionary::new(GEO));
        (i, all[i].dictionaries.len() - 1)
    });
    &mut all[i].dictionaries[at]
}

listed_mut!(
    /// A watermark of the current view, to change it.
    WatermarkMut,
    WatermarkId,
    watermark_mut,
    Watermark,
    watermarks
);
listed_mut!(
    /// A classification schema, to change it.
    ClassificationMut,
    ClassificationId,
    classification_mut,
    Classification,
    classifications
);

/// `set_name` and `set_data` of a kind stored as its raw struct, its name
/// as given.
macro_rules! value_mut {
    ($view:ident, $data:ty) => {
        impl $view<'_> {
            /// Set the name, stored as given.
            pub fn set_name(&mut self, name: &str) -> Result<(), Error> {
                if self.held().name != name {
                    self.raw().name = name.into();
                }
                Ok(())
            }

            /// Replace everything it holds.
            pub fn set_data(&mut self, data: $data) -> Result<(), Error> {
                if *self.held() != data {
                    *self.raw() = data;
                }
                Ok(())
            }
        }
    };
}

value_mut!(WatermarkMut, Watermark);
value_mut!(ClassificationMut, Classification);

/// A `…Mut` of a kind of the newer features whose names are unique.
macro_rules! named_mut {
    ($(#[$doc:meta])* $view:ident, $id:ident, $get_mut:ident, $data:ty, $list:ident,
     $unique:ident, $check:ident, $named:ident) => {
        $(#[$doc])*
        #[derive(Debug)]
        pub struct $view<'a> {
            model: &'a mut Model,
            at: usize,
        }

        impl Model {
            #[doc = concat!("The entry of a handle in `", stringify!($list), "`, to change it.")]
            pub fn $get_mut(&mut self, id: $id) -> Option<$view<'_>> {
                let at = self.tables.$list.position(id.0)?;
                (at < self.raw.features.$list.len()).then_some($view { model: self, at })
            }
        }

        impl $view<'_> {
            fn held(&self) -> &$data {
                &self.model.raw.features.$list[self.at]
            }

            fn raw(&mut self) -> &mut $data {
                self.model.changed = true;
                &mut self.model.raw.features.$list[self.at]
            }

            /// Rename it; a name in use gets a suffix. One with which the
            /// writer would refuse it is
            /// [`ErrorKind::InvalidInput`](crate::ErrorKind).
            pub fn set_name(&mut self, name: &str) -> Result<(), Error> {
                if self.held().name != name {
                    let name = self.model.$unique(name, Some(self.at));
                    // One that is refused already stays so by any name.
                    if self.model.$check(self.held(), Some(self.at)).is_ok() {
                        let mut data = self.held().clone();
                        data.name.clone_from(&name);
                        self.model.$check(&data, Some(self.at))?;
                    }
                    let old = self.held().name.clone();
                    self.model.note_renamed(Named::$named, &old, &name);
                    self.raw().name = name;
                }
                Ok(())
            }

            /// Replace everything it holds; a name in use gets a suffix. It is
            /// refused as in the call that adds one.
            pub fn set_data(&mut self, mut data: $data) -> Result<(), Error> {
                if *self.held() != data {
                    if data.name != self.held().name {
                        data.name = self.model.$unique(&data.name, Some(self.at));
                    }
                    self.model.$check(&data, Some(self.at))?;
                    let old = self.held().name.clone();
                    self.model.note_renamed(Named::$named, &old, &data.name);
                    *self.raw() = data;
                }
                Ok(())
            }
        }
    };
}

named_mut!(
    /// A hatch pattern, to change it.
    HatchPatternMut,
    HatchPatternId,
    hatch_pattern_mut,
    HatchPattern,
    hatch_patterns,
    unique_hatch_name,
    check_hatch,
    Hatch
);
named_mut!(
    /// An environment, to change it.
    EnvironmentMut,
    EnvironmentId,
    environment_mut,
    Environment,
    environments,
    unique_environment_name,
    check_environment,
    Environment
);

/// A snap, to change it.
#[derive(Debug)]
pub struct SnapMut<'a> {
    model: &'a mut Model,
    at: usize,
}

/// A procedure, to change it.
#[derive(Debug)]
pub struct ProcedureMut<'a> {
    model: &'a mut Model,
    id: ProcedureId,
    at: usize,
}

impl Model {
    /// The snap of a handle, to change it.
    pub fn snap_mut(&mut self, id: SnapId) -> Option<SnapMut<'_>> {
        let at = self.tables.snaps.position(id.0)?;
        (at < self.raw.features.snaps.len()).then_some(SnapMut { model: self, at })
    }

    /// The procedure of a handle, to change it.
    pub fn procedure_mut(&mut self, id: ProcedureId) -> Option<ProcedureMut<'_>> {
        let at = self.tables.procedures.position(id.0)?;
        (at < self.raw.features.procedures.len()).then_some(ProcedureMut {
            model: self,
            id,
            at,
        })
    }
}

impl SnapMut<'_> {
    fn held(&self) -> &Snap {
        &self.model.raw.features.snaps[self.at]
    }

    fn raw(&mut self) -> &mut Snap {
        self.model.changed = true;
        &mut self.model.raw.features.snaps[self.at]
    }

    /// Set the position, inches.
    pub fn set_position(&mut self, position: [f64; 3]) -> Result<(), Error> {
        if !self.held().position_in().same_bits(&position) {
            self.raw().set_position_in(position);
        }
        Ok(())
    }

    /// Set the unit normal.
    pub fn set_normal(&mut self, normal: [f64; 3]) -> Result<(), Error> {
        if !self.held().normal.same_bits(&normal) {
            self.raw().normal = normal;
        }
        Ok(())
    }

    /// Set the x axis crossed with the normal.
    pub fn set_third_axis(&mut self, third_axis: [f64; 3]) -> Result<(), Error> {
        if !self.held().third_axis.same_bits(&third_axis) {
            self.raw().third_axis = third_axis;
        }
        Ok(())
    }

    /// Set the x axis.
    pub fn set_x_axis(&mut self, x_axis: [f64; 3]) -> Result<(), Error> {
        if !self.held().x_axis.same_bits(&x_axis) {
            self.raw().x_axis = x_axis;
        }
        Ok(())
    }

    /// Set the kind (a candidate).
    pub fn set_kind(&mut self, kind: u32) -> Result<(), Error> {
        if self.held().kind != kind {
            self.raw().kind = kind;
        }
        Ok(())
    }
}

impl ProcedureMut<'_> {
    fn held(&self) -> &Procedure {
        &self.model.raw.features.procedures[self.at]
    }

    fn raw(&mut self) -> &mut Procedure {
        self.model.changed = true;
        &mut self.model.raw.features.procedures[self.at]
    }

    /// Set the procedure's name, registered if new.
    pub fn set_name(&mut self, name: &str) -> Result<(), Error> {
        if self.held().name != name {
            self.model.register_procedure(name);
            self.raw().name = name.into();
        }
        Ok(())
    }

    /// Set the version (a candidate).
    pub fn set_version(&mut self, version: u32) -> Result<(), Error> {
        if self.held().version != version {
            self.raw().version = version;
        }
        Ok(())
    }

    /// Set the flags (a candidate).
    pub fn set_flags(&mut self, flags: u32) -> Result<(), Error> {
        if self.held().flags != flags {
            self.raw().flags = flags;
        }
        Ok(())
    }

    /// Set the parameters, a JSON document.
    pub fn set_parameters(&mut self, parameters: &str) -> Result<(), Error> {
        if self.held().parameters != parameters {
            self.raw().parameters = parameters.into();
        }
        Ok(())
    }

    /// Replace the placements it made; each gets a new persistent id. A
    /// result is refused as [`Model::add_procedure`] says.
    pub fn set_results(&mut self, results: Vec<ProcedureResult>) -> Result<(), Error> {
        let procedure = self.model.procedure(self.id);
        let held = procedure.map(|p| (p.definition(), p.results()));
        if held.as_ref().is_some_and(|h| same(&h.1, &results)) {
            return Ok(());
        }
        let own = (held.and_then(|h| h.0)).ok_or_else(|| gone("definition"))?;
        let results = self.model.procedure_results(own, &results)?;
        let placed = |held: &[crate::features::ProcedureResult]| -> Vec<usize> {
            held.iter().map(|r| r.definition).collect()
        };
        let (was, new) = (placed(&self.held().results), placed(&results));
        self.model.note_results(own, &was, &new);
        self.raw().results = results;
        // The old ids are gone.
        self.model.forget_pids();
        Ok(())
    }
}

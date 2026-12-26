//! Adding and changing scenes and styles.

use crate::edit::{gone, same, unique_name};
use crate::features::PageExtras;
use crate::twin::Length;
use crate::{
    Axes, Camera, EntityId, EnvironmentId, Error, LayerFolderId, LayerId, MatchPhoto, Model,
    PageEnvironment, RenderingOptions, SceneId, SceneProperties, SectionPlaneId, ShadowInfo,
    Strokes, StyleId, StyleItem, Watermark,
};

/// The bits a scene's list of hidden entities is saved with.
const HIDDEN: u32 = SceneProperties::HIDDEN_GEOMETRY
    | SceneProperties::HIDDEN_GEOMETRY_2
    | SceneProperties::HIDDEN_OBJECTS;

/// The entry of a page whose environment is not saved.
pub(crate) const NOT_SAVED: PageEnvironment = PageEnvironment {
    saved: false,
    environment: None,
    flag_a: false,
    flag_b: false,
};

/// The raw form of axes, over those they replace.
pub(crate) fn axes_to_raw(
    axes: &Axes,
    prior: Option<&crate::settings::Axes>,
) -> crate::settings::Axes {
    let mut raw = prior.cloned().unwrap_or_default();
    if prior.is_none_or(|p| !Axes::of(p).origin.same_bits(&axes.origin)) {
        raw.set_origin_in(axes.origin);
    }
    (raw.x, raw.y, raw.z) = (axes.x, axes.y, axes.z);
    raw
}

impl Model {
    fn unique_scene_name(&self, name: &str, but: Option<usize>) -> String {
        unique_name(name, "Scene", || {
            let all = self.raw.scenes.iter().enumerate();
            all.filter(move |x| Some(x.0) != but)
                .map(|x| x.1.name.as_str())
        })
    }

    fn unique_style_name(&self, name: &str, but: Option<usize>) -> String {
        unique_name(name, "Style", || {
            let all = self.raw.styles.iter().enumerate();
            all.filter(move |x| Some(x.0) != but)
                .map(|x| x.1.name.as_str())
        })
    }

    /// Add a scene that saves nothing and takes part in the animation. A
    /// name in use gets a suffix, and an empty one is `Scene`.
    pub fn add_scene(&mut self, name: &str) -> Result<SceneId, Error> {
        let scene = crate::settings::Scene {
            name: self.unique_scene_name(name, None),
            saved: SceneProperties(0),
            ..Default::default()
        };
        let at = self.raw.scenes.len();
        self.raw.scenes.push(scene);
        // A page without an entry reads as saving the environment.
        self.raw.features.scene_environment.push((at, NOT_SAVED));
        self.changed = true;
        Ok(SceneId(self.tables.scenes.insert(at)))
    }

    /// The scene of a handle, to change it.
    pub fn scene_mut(&mut self, id: SceneId) -> Option<SceneMut<'_>> {
        let at = self.tables.scenes.position(id.0)?;
        (at < self.raw.scenes.len()).then_some(SceneMut {
            model: self,
            id,
            at,
        })
    }

    /// Add a style holding these display settings. A name in use gets a
    /// suffix, and an empty one is `Style`. The active style stays.
    ///
    /// [`default_section_fill_style`](RenderingOptions::default_section_fill_style)
    /// belongs to the model's display settings, which
    /// [`set_rendering`](Model::set_rendering) sets. A style in an
    /// archive-container file does not hold it on: it is written off there,
    /// with a note.
    pub fn add_style(&mut self, name: &str, rendering: RenderingOptions) -> Result<StyleId, Error> {
        let style = crate::settings::Style {
            name: self.unique_style_name(name, None),
            description: String::new(),
            guid: String::new(),
            settings: rendering,
            watermarks: Vec::new(),
            strokes: None,
            items: Vec::new(),
        };
        let at = self.raw.styles.len();
        self.raw.styles.push(style);
        self.changed = true;
        Ok(StyleId(self.tables.styles.insert(at)))
    }

    /// The style of a handle, to change it.
    pub fn style_mut(&mut self, id: StyleId) -> Option<StyleMut<'_>> {
        let at = self.tables.styles.position(id.0)?;
        (at < self.raw.styles.len()).then_some(StyleMut {
            model: self,
            id,
            at,
        })
    }

    /// Carry the current-settings record, named after the active style, over
    /// from the name `old` to `new`.
    pub(crate) fn rename_current_style(&mut self, old: &str, new: &str) {
        let was = format!("{old}_1");
        let held = self.raw.features.current_style.as_ref();
        if held.is_some_and(|c| c.name == was) {
            if let Some(current) = &mut self.raw.features.current_style {
                current.name = format!("{new}_1");
            }
        }
    }
}

/// A scene, to change it.
#[derive(Debug)]
pub struct SceneMut<'a> {
    model: &'a mut Model,
    id: SceneId,
    at: usize,
}

impl SceneMut<'_> {
    fn held(&self) -> &crate::settings::Scene {
        &self.model.raw.scenes[self.at]
    }

    fn raw(&mut self) -> &mut crate::settings::Scene {
        self.model.changed = true;
        &mut self.model.raw.scenes[self.at]
    }

    fn view(&self) -> Option<crate::SceneRef<'_>> {
        self.model.scene(self.id)
    }

    /// Whether the scene saves any of `bits`.
    fn saves(&self, bits: u32) -> bool {
        self.held().saved.0 & bits != 0
    }

    fn mark(&mut self, bits: u32, on: bool) {
        let saved = &mut self.raw().saved.0;
        *saved = if on { *saved | bits } else { *saved & !bits };
    }

    /// Rename the scene; a name in use gets a suffix.
    pub fn set_name(&mut self, name: &str) -> Result<(), Error> {
        if self.held().name != name {
            let name = self.model.unique_scene_name(name, Some(self.at));
            self.raw().name = name;
        }
        Ok(())
    }

    /// Set the description.
    pub fn set_description(&mut self, description: &str) -> Result<(), Error> {
        if self.held().description != description {
            self.raw().description = description.into();
        }
        Ok(())
    }

    /// Set which properties the scene saves, the word
    /// [`SceneRef::saved`](crate::SceneRef::saved) gives. Set the scene's
    /// content first: this call only keeps or drops it.
    ///
    /// - Camera, style and fog, shadows and axes: off drops the scene's
    ///   content, on for a property the scene holds no content for is not
    ///   taken. Style and fog off keeps the style's name.
    /// - The three hidden bits are each stored as given. The list of hidden
    ///   entities is emptied when all three are off.
    /// - Visible layers and active section planes: off empties the list.
    /// - Environment: on with no environment named is a page that saves the
    ///   property and names none; off takes the environment away.
    /// - Every other bit is stored as given.
    ///
    /// A word with [`HIDDEN_GEOMETRY`](SceneProperties::HIDDEN_GEOMETRY) and
    /// no bit above 64 other than
    /// [`ENVIRONMENT`](SceneProperties::ENVIRONMENT) is a 2017 word, where
    /// that is the one hidden property: a write to an archive-container file
    /// gives it all three hidden bits. For that bit alone in such a file,
    /// pass a word that also holds 2048, as the pages of SketchUp do.
    pub fn set_saved(&mut self, saved: SceneProperties) -> Result<(), Error> {
        let held = self.held();
        // The environment is read from the page's entry, not from the
        // word: the word's own bit is a detail of the file it came from.
        let env = SceneProperties::ENVIRONMENT;
        let mut word = (saved.0 & !env) | (held.saved.0 & env);
        for (bit, content) in [
            (SceneProperties::CAMERA, held.camera.is_some()),
            (SceneProperties::STYLE_AND_FOG, held.rendering.is_some()),
            (SceneProperties::SHADOWS, held.shadows.is_some()),
            (SceneProperties::AXES, held.axes.is_some()),
        ] {
            if word & bit != 0 && !content {
                word = (word & !bit) | (held.saved.0 & bit);
            }
        }
        let off = |bits: u32| saved.0 & bits == 0;
        if off(SceneProperties::CAMERA) && self.held().camera.is_some() {
            self.raw().camera = None;
        }
        if off(SceneProperties::STYLE_AND_FOG) && self.held().rendering.is_some() {
            self.raw().rendering = None;
        }
        if off(SceneProperties::SHADOWS) && self.held().shadows.is_some() {
            self.raw().shadows = None;
        }
        if off(SceneProperties::AXES) && self.held().axes.is_some() {
            self.raw().axes = None;
        }
        if off(HIDDEN) && !self.held().hidden_entities.is_empty() {
            self.raw().hidden_entities.clear();
        }
        if off(SceneProperties::VISIBLE_LAYERS) {
            if !self.held().hidden_layers.is_empty() {
                self.raw().hidden_layers.clear();
            }
            self.edit_extras(|x| x.hidden_layer_folders.clear());
        }
        if off(SceneProperties::ACTIVE_SECTION_PLANES)
            && !self.held().active_section_planes.is_empty()
        {
            self.raw().active_section_planes.clear();
        }
        self.save_environment(!off(SceneProperties::ENVIRONMENT));
        if self.held().saved.0 != word {
            self.raw().saved.0 = word;
        }
        Ok(())
    }

    /// Set the flags a stream-container file of 2017 or earlier holds past
    /// the seven shared properties. `InvalidInput` for a value with a bit of `0x7F` set.
    pub fn set_stream_flags(&mut self, flags: u32) -> Result<(), Error> {
        if flags & SceneProperties::SHARED != 0 {
            return Err(Error::invalid_input(
                "a stream flag is a bit past 0x7F".into(),
            ));
        }
        if self.held().stream_flags != flags {
            self.raw().stream_flags = flags;
        }
        Ok(())
    }

    /// Bring the page's environment entry in step with whether it saves the
    /// property.
    fn save_environment(&mut self, on: bool) {
        let at = self.at;
        let list = &mut self.model.raw.features.scene_environment;
        let Some(i) = list.iter().position(|p| p.0 == at) else {
            // No entry is a page that saves the property and names none.
            if !on {
                list.push((at, NOT_SAVED));
                list.sort_by_key(|p| p.0);
                self.model.changed = true;
            }
            return;
        };
        let entry = &mut list[i].1;
        match (on, entry.environment) {
            (true, Some(_)) if !entry.saved => entry.saved = true,
            (true, None) if !entry.saved => {
                list.remove(i);
            }
            (false, environment) if entry.saved || environment.is_some() => *entry = NOT_SAVED,
            _ => return,
        }
        self.model.changed = true;
    }

    /// Save a camera with the scene, or none.
    pub fn set_camera(&mut self, camera: Option<Camera>) -> Result<(), Error> {
        let prior = self.held().camera.as_ref();
        if same(&prior.map(Camera::of), &camera)
            && self.saves(SceneProperties::CAMERA) == camera.is_some()
        {
            return Ok(());
        }
        let raw = camera.map(|c| c.to_raw(prior));
        let on = raw.is_some();
        self.raw().camera = raw;
        self.mark(SceneProperties::CAMERA, on);
        Ok(())
    }

    /// Save shadow settings with the scene, or none.
    pub fn set_shadows(&mut self, shadows: Option<ShadowInfo>) -> Result<(), Error> {
        if !same(&self.held().shadows, &shadows)
            || self.saves(SceneProperties::SHADOWS) != shadows.is_some()
        {
            let on = shadows.is_some();
            self.raw().shadows = shadows;
            self.mark(SceneProperties::SHADOWS, on);
        }
        Ok(())
    }

    /// Save drawing axes with the scene, or none.
    pub fn set_axes(&mut self, axes: Option<Axes>) -> Result<(), Error> {
        let prior = self.held().axes.as_ref();
        if same(&prior.map(Axes::of), &axes) && self.saves(SceneProperties::AXES) == axes.is_some()
        {
            return Ok(());
        }
        let raw = axes.map(|a| axes_to_raw(&a, prior));
        let on = raw.is_some();
        self.raw().axes = raw;
        self.mark(SceneProperties::AXES, on);
        Ok(())
    }

    /// Save display settings with the scene. `None` takes away the settings
    /// and the style's name.
    pub fn set_rendering(&mut self, rendering: Option<RenderingOptions>) -> Result<(), Error> {
        if same(&self.held().rendering, &rendering)
            && self.saves(SceneProperties::STYLE_AND_FOG) == rendering.is_some()
            && (rendering.is_some() || self.held().style.is_none())
        {
            return Ok(());
        }
        let on = rendering.is_some();
        let scene = self.raw();
        scene.rendering = rendering;
        if !on {
            scene.style = None;
        }
        self.mark(SceneProperties::STYLE_AND_FOG, on);
        Ok(())
    }

    /// Name the scene's style. A scene with no display settings of its own
    /// takes the style's. `None` takes the name away and leaves the
    /// settings.
    pub fn set_style(&mut self, style: Option<StyleId>) -> Result<(), Error> {
        let named = match style {
            None => None,
            Some(id) => {
                let style = self.model.style(id).ok_or_else(|| gone("style"))?;
                Some((style.name().to_owned(), style.settings().clone()))
            }
        };
        let held = self.held();
        let unchanged = match &named {
            None => held.style.is_none(),
            Some((name, _)) => held.style.as_ref() == Some(name) && held.rendering.is_some(),
        };
        if unchanged {
            return Ok(());
        }
        match named {
            None => self.raw().style = None,
            Some((name, settings)) => {
                let bare = self.held().rendering.is_none();
                self.raw().style = Some(name);
                if bare {
                    self.raw().rendering = Some(settings);
                    self.mark(SceneProperties::STYLE_AND_FOG, true);
                }
            }
        }
        Ok(())
    }

    /// Save which entities the scene hides, or not save it. An empty slice
    /// is "saved, nothing hidden". A vertex is not hidden by a scene:
    /// `InvalidInput`.
    pub fn set_hidden_entities(&mut self, entities: Option<&[EntityId]>) -> Result<(), Error> {
        for &e in entities.unwrap_or_default() {
            if matches!(e, EntityId::Vertex(_)) {
                return Err(Error::invalid_input("a scene hides no vertex".into()));
            }
            (self.model.raw_owner(e.into())).ok_or_else(|| gone("hidden entity"))?;
        }
        let held = self.view().map(|s| s.hidden_entities()).unwrap_or_default();
        let unchanged = match entities {
            None => held.is_empty() && !self.saves(HIDDEN),
            Some(list) => held == list && self.saves(HIDDEN),
        };
        if unchanged {
            return Ok(());
        }
        let ids = self.model.listed_pids(entities.unwrap_or_default())?;
        self.raw().hidden_entities = ids;
        self.mark(HIDDEN, entities.is_some());
        Ok(())
    }

    /// Save which layers the scene hides, or not save it, which also takes
    /// away the hidden layer folders.
    pub fn set_hidden_layers(&mut self, layers: Option<&[LayerId]>) -> Result<(), Error> {
        for &l in layers.unwrap_or_default() {
            self.model.layer(l).ok_or_else(|| gone("layer"))?;
        }
        let held = self.view().map(|s| s.hidden_layers()).unwrap_or_default();
        let folders = self
            .extras()
            .is_some_and(|x| !x.hidden_layer_folders.is_empty());
        let saved = self.saves(SceneProperties::VISIBLE_LAYERS);
        let unchanged = match layers {
            None => held.is_empty() && !saved && !folders,
            Some(list) => held == list && saved,
        };
        if unchanged {
            return Ok(());
        }
        self.model.list_default_layer();
        let positions = layers.map(|list| {
            let tables = &self.model.tables;
            list.iter()
                .filter_map(|l| tables.layers.position(l.0))
                .collect::<Vec<_>>()
        });
        let on = positions.is_some();
        self.raw().hidden_layers = positions.unwrap_or_default();
        self.mark(SceneProperties::VISIBLE_LAYERS, on);
        if !on {
            self.edit_extras(|x| x.hidden_layer_folders.clear());
        }
        Ok(())
    }

    /// Set the layer folders the scene hides. `InvalidInput` for a scene
    /// that does not save its layers.
    pub fn set_hidden_folders(&mut self, folders: &[LayerFolderId]) -> Result<(), Error> {
        let mut positions = Vec::with_capacity(folders.len());
        for &f in folders {
            self.model
                .layer_folder(f)
                .ok_or_else(|| gone("layer folder"))?;
            positions.extend(self.model.tables.folders.position(f.0));
        }
        if !self.saves(SceneProperties::VISIBLE_LAYERS) {
            return Err(Error::invalid_input(
                "the scene does not save its layers".into(),
            ));
        }
        let held = (self.view().and_then(|s| s.page_extras()))
            .map(|x| x.hidden_layer_folders)
            .unwrap_or_default();
        if held != folders {
            self.edit_extras(|x| x.hidden_layer_folders = positions);
        }
        Ok(())
    }

    /// Save which section planes are active on the scene, or not save it.
    pub fn set_active_section_planes(
        &mut self,
        planes: Option<&[SectionPlaneId]>,
    ) -> Result<(), Error> {
        for &p in planes.unwrap_or_default() {
            (self.model.section_plane(p)).ok_or_else(|| gone("section plane"))?;
        }
        let held = (self.view().map(|s| s.active_section_planes())).unwrap_or_default();
        let saved = self.saves(SceneProperties::ACTIVE_SECTION_PLANES);
        let unchanged = match planes {
            None => held.is_empty() && !saved,
            Some(list) => held == list && saved,
        };
        if unchanged {
            return Ok(());
        }
        let listed: Vec<EntityId> = (planes.unwrap_or_default().iter())
            .map(|&p| EntityId::SectionPlane(p))
            .collect();
        let ids = self.model.listed_pids(&listed)?;
        self.raw().active_section_planes = ids;
        self.mark(SceneProperties::ACTIVE_SECTION_PLANES, planes.is_some());
        Ok(())
    }

    /// Save an environment with the scene, or not save the property.
    ///
    /// `None` means "does not save it". A page that reads as saving the
    /// environment and naming none
    /// ([`saves_environment`](crate::SceneRef::saves_environment) true,
    /// [`environment`](crate::SceneRef::environment) `None`) stops saving
    /// it: do not call this to keep such a page.
    pub fn set_environment(&mut self, environment: Option<EnvironmentId>) -> Result<(), Error> {
        let position = match environment {
            None => None,
            Some(e) => Some(
                (self.model.tables.environments.position(e.0))
                    .ok_or_else(|| gone("environment"))?,
            ),
        };
        let unchanged = self.view().is_some_and(|s| {
            s.environment() == environment && s.saves_environment() == environment.is_some()
        });
        if unchanged {
            return Ok(());
        }
        let on = position.is_some();
        let entry = PageEnvironment {
            saved: on,
            environment: position,
            flag_a: on,
            flag_b: on,
        };
        let at = self.at;
        let list = &mut self.model.raw.features.scene_environment;
        match list.iter_mut().find(|p| p.0 == at) {
            Some(held) => held.1 = entry,
            None => {
                let to = list.partition_point(|p| p.0 < at);
                list.insert(to, (at, entry));
            }
        }
        self.mark(SceneProperties::ENVIRONMENT, on);
        Ok(())
    }

    fn extras(&self) -> Option<&PageExtras> {
        let list = &self.model.raw.features.scene_pages;
        list.iter().find(|p| p.0 == self.at).map(|p| &p.1)
    }

    /// Change what the page holds beyond its saved properties; a page that
    /// then holds nothing has no entry.
    fn edit_extras(&mut self, change: impl FnOnce(&mut PageExtras)) {
        let mut extras = self.extras().cloned().unwrap_or_default();
        let held = self.extras().is_some();
        change(&mut extras);
        if !held && extras == PageExtras::default() {
            return;
        }
        let at = self.at;
        let list = &mut self.model.raw.features.scene_pages;
        let to = list.partition_point(|p| p.0 < at);
        let found = list.iter().position(|p| p.0 == at);
        match found {
            Some(i) if extras == PageExtras::default() => {
                list.remove(i);
            }
            Some(i) => list[i].1 = extras,
            None => list.insert(to, (at, extras)),
        }
        self.model.changed = true;
    }

    /// Set whether the scene takes part in the animation.
    pub fn set_in_animation(&mut self, in_animation: bool) -> Result<(), Error> {
        if self.held().in_animation != in_animation {
            self.raw().in_animation = in_animation;
        }
        Ok(())
    }

    /// Set or remove the preview image, a PNG.
    pub fn set_thumbnail(&mut self, thumbnail: Option<Vec<u8>>) -> Result<(), Error> {
        if self.held().thumbnail != thumbnail {
            self.raw().thumbnail = thumbnail;
        }
        Ok(())
    }

    /// Set or remove the photo of a Match Photo scene.
    pub fn set_match_photo(&mut self, photo: Option<MatchPhoto>) -> Result<(), Error> {
        if !same(&self.held().match_photo, &photo) {
            self.raw().match_photo = photo;
        }
        Ok(())
    }

    /// Set the page's display name, `None` for its name.
    pub fn set_display_name(&mut self, name: Option<&str>) -> Result<(), Error> {
        if self.extras().and_then(|x| x.display_name.as_deref()) != name {
            self.edit_extras(|x| x.display_name = name.map(str::to_owned));
        }
        Ok(())
    }

    /// Set the page's own transition time in seconds, `None` for the
    /// model's.
    pub fn set_transition_s(&mut self, seconds: Option<f64>) -> Result<(), Error> {
        if !same(&self.extras().and_then(|x| x.transition_s), &seconds) {
            self.edit_extras(|x| x.transition_s = seconds);
        }
        Ok(())
    }

    /// Set the page's own delay in seconds, `None` for the model's.
    pub fn set_delay_s(&mut self, seconds: Option<f64>) -> Result<(), Error> {
        if !same(&self.extras().and_then(|x| x.delay_s), &seconds) {
            self.edit_extras(|x| x.delay_s = seconds);
        }
        Ok(())
    }
}

/// A style, to change it.
#[derive(Debug)]
pub struct StyleMut<'a> {
    model: &'a mut Model,
    id: StyleId,
    at: usize,
}

impl StyleMut<'_> {
    fn held(&self) -> &crate::settings::Style {
        &self.model.raw.styles[self.at]
    }

    fn raw(&mut self) -> &mut crate::settings::Style {
        self.model.changed = true;
        &mut self.model.raw.styles[self.at]
    }

    /// Rename the style; a name in use gets a suffix. The scenes that name
    /// it and the current-settings record follow.
    pub fn set_name(&mut self, name: &str) -> Result<(), Error> {
        if self.held().name == name {
            return Ok(());
        }
        let new = self.model.unique_style_name(name, Some(self.at));
        let old = self.held().name.clone();
        // A scene names the first style of a name.
        let first = self.model.raw.styles.iter().position(|s| s.name == old);
        if first == Some(self.at) {
            for scene in &mut self.model.raw.scenes {
                if scene.style.as_ref() == Some(&old) {
                    scene.style = Some(new.clone());
                }
            }
        }
        if self.model.active_style() == Some(self.id) {
            self.model.rename_current_style(&old, &new);
        }
        let at = self.at;
        let mut others = self.model.raw.styles.iter().enumerate();
        let shared = others.any(|(i, s)| i != at && s.name == old);
        let carried = &mut self.model.raw.carried;
        carried.rename_style(&old, &new, shared);
        self.raw().name = new;
        Ok(())
    }

    /// Set the description.
    pub fn set_description(&mut self, description: &str) -> Result<(), Error> {
        if self.held().description != description {
            self.raw().description = description.into();
        }
        Ok(())
    }

    /// Set the display settings the style holds.
    ///
    /// A style in an archive-container file does not hold the default
    /// section fill style on: it is written off there, with a note.
    pub fn set_settings(&mut self, settings: RenderingOptions) -> Result<(), Error> {
        if !same(&self.held().settings, &settings) {
            self.raw().settings = settings;
        }
        Ok(())
    }

    /// Set the style's own watermarks.
    pub fn set_watermarks(&mut self, watermarks: Vec<Watermark>) -> Result<(), Error> {
        if self.held().watermarks != watermarks {
            self.raw().watermarks = watermarks;
        }
        Ok(())
    }

    /// Set or remove the strokes of a sketchy-edge style.
    pub fn set_strokes(&mut self, strokes: Option<Strokes>) -> Result<(), Error> {
        if self.held().strokes != strokes {
            self.raw().strokes = strokes;
        }
        Ok(())
    }

    /// Set the items the settings do not name.
    pub fn set_items(&mut self, items: Vec<StyleItem>) -> Result<(), Error> {
        if self.held().items != items {
            self.raw().items = items;
        }
        Ok(())
    }
}

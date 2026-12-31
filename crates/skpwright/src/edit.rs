//! Adding and changing materials, layers and layer folders, and the name
//! and slot rules every `add_` call and `set_name` shares.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::archive_build::FolderNames;
use crate::features::{LayerFolder, FOLDER_DEPTH};
use crate::nesting::Nesting;
use crate::stream_build::alpha_byte;
use crate::tables::folders;
use crate::views::{color_and_average, default_layer, NO_AVERAGE};
use crate::{
    Color, Error, HatchPatternId, LayerFolderId, LayerId, Material, MaterialId, Model, Owner,
    PbrMaterial, RawModel,
};

/// The error of a handle whose entity is not there.
pub(crate) fn gone(what: &str) -> Error {
    Error::no_such_entity(format!("the {what} is not in the model"))
}

/// Whether two values hold the same, floats by their bits: what `Debug`
/// shows of them tells -0.0 from 0.0 and takes a NaN for itself.
pub(crate) fn same<T: std::fmt::Debug + ?Sized>(a: &T, b: &T) -> bool {
    format!("{a:?}") == format!("{b:?}")
}

/// The lists whose names are unique.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Named {
    Material,
    Layer,
    Scene,
    Style,
    Definition,
    Hatch,
    Environment,
}

/// The names of a list, kept from one call to the next.
#[derive(Debug, Clone, Default)]
pub(crate) struct Names {
    /// How many entries of the list have each name.
    held: HashMap<String, u32>,
    /// The number of entries counted.
    len: usize,
    /// By name, a number below which every `name#n` is taken.
    next: HashMap<String, u64>,
}

impl Names {
    fn add(&mut self, name: &str) {
        self.len += 1;
        match self.held.get_mut(name) {
            Some(n) => *n += 1,
            None => {
                self.held.insert(name.into(), 1);
            }
        }
    }

    fn remove(&mut self, name: &str) {
        let Some(n) = self.held.get_mut(name) else {
            return;
        };
        self.len -= 1;
        *n -= 1;
        if *n > 0 {
            return;
        }
        self.held.remove(name);
        // A suffix that is free again is tried again.
        let Some((base, digits)) = name.rsplit_once('#') else {
            return;
        };
        let k = digits.parse::<u64>().ok();
        if let Some(k) = k.filter(|k| *k > 0 && k.to_string() == digits) {
            if let Some(next) = self.next.get_mut(base) {
                *next = (*next).min(k);
            }
        }
    }

    /// `name`, or `word` for an empty one, made unlike every name held by
    /// the first free suffix `#1`, `#2`, ….
    pub(crate) fn unique(&mut self, name: &str, word: &str) -> String {
        let base = if name.is_empty() { word } else { name };
        if !self.held.contains_key(base) {
            return base.into();
        }
        self.numbered(base)
    }

    /// `base#n` with the first free `n`.
    pub(crate) fn numbered(&mut self, base: &str) -> String {
        let n = self.next.entry(base.into()).or_insert(1);
        loop {
            let candidate = format!("{base}#{n}");
            if !self.held.contains_key(&candidate) {
                return candidate;
            }
            *n += 1;
        }
    }
}

/// A layer folder by its position in the pre-order of the tree.
#[derive(Debug, Clone)]
pub(crate) struct FolderAt {
    /// The position of the folder that holds it.
    parent: Option<usize>,
    /// Its place in the list that holds it.
    nth: usize,
    /// The number of folders in it, itself included.
    size: usize,
    /// The number of folders directly in it.
    children: usize,
}

/// What the edit calls look up, kept from one call to the next so that
/// adding many entries stays linear. Each is built when first needed. A call
/// that adds to what one holds notes it there; a removal drops them all.
#[derive(Debug, Clone, Default)]
pub(crate) struct Lookups {
    names: [Option<Names>; 7],
    /// The archive folders of the environments, with their number.
    pub(crate) environment_folders: Option<(usize, FolderNames)>,
    /// By run, the number of its section planes and how many are named
    /// `Section n`, by the `n`.
    pub(crate) sections: HashMap<usize, (usize, BTreeMap<u64, usize>)>,
    /// Which definition places which; see `edit_place.rs`.
    pub(crate) nesting: Option<Nesting>,
    /// The positions of the procedures of each definition, by its position.
    pub(crate) procedures: Option<HashMap<usize, Vec<usize>>>,
    /// The map indices of the definitions that have a procedure.
    pub(crate) procedure_maps: Option<HashSet<usize>>,
    /// The names in the procedure registry, with its length.
    pub(crate) procedure_kinds: Option<(usize, HashSet<String>)>,
    folders: Option<Vec<FolderAt>>,
}

impl Model {
    /// The name of the entry at a position of a list; the default layer of a
    /// model that lists none is the first of the layers.
    fn name_at(&self, list: Named, at: usize) -> Option<&str> {
        let m = &*self.raw;
        match list {
            Named::Material => m.materials.get(at).map(material_name),
            Named::Layer if m.layers.is_empty() => (at == 0).then_some("Layer0"),
            Named::Layer => m.layers.get(at).map(|x| x.name.as_str()),
            Named::Scene => m.scenes.get(at).map(|x| x.name.as_str()),
            Named::Style => m.styles.get(at).map(|x| x.name.as_str()),
            Named::Definition => m.definitions.get(at).map(|x| x.name.as_str()),
            Named::Hatch => (m.features.hatch_patterns.get(at)).map(|x| x.name.as_str()),
            Named::Environment => (m.features.environments.get(at)).map(|x| x.name.as_str()),
        }
    }

    fn name_count(&self, list: Named) -> usize {
        let m = &*self.raw;
        match list {
            Named::Material => m.materials.len(),
            Named::Layer => m.layers.len().max(1),
            Named::Scene => m.scenes.len(),
            Named::Style => m.styles.len(),
            Named::Definition => m.definitions.len(),
            Named::Hatch => m.features.hatch_patterns.len(),
            Named::Environment => m.features.environments.len(),
        }
    }

    /// The names of a list.
    pub(crate) fn names(&mut self, list: Named) -> &mut Names {
        let count = self.name_count(list);
        let mut held = self.tables.lookups.names[list as usize].take();
        if held.as_ref().is_some_and(|n| n.len != count) {
            held = None;
        }
        let held = held.unwrap_or_else(|| {
            let mut names = Names::default();
            for at in 0..count {
                if let Some(name) = self.name_at(list, at) {
                    names.add(name);
                }
            }
            names
        });
        self.tables.lookups.names[list as usize].insert(held)
    }

    /// `name`, or `word` for an empty one, made unlike every name of a list
    /// but that of the entry at `but`.
    pub(crate) fn unique_in(
        &mut self,
        list: Named,
        name: &str,
        word: &str,
        but: Option<usize>,
    ) -> String {
        let own = but.and_then(|at| self.name_at(list, at).map(str::to_owned));
        let names = self.names(list);
        if let Some(own) = &own {
            names.remove(own);
        }
        let out = names.unique(name, word);
        if let Some(own) = &own {
            names.add(own);
        }
        out
    }

    /// An entry of this name is being added to a list.
    pub(crate) fn note_added(&mut self, list: Named, name: &str) {
        if let Some(names) = &mut self.tables.lookups.names[list as usize] {
            names.add(name);
        }
    }

    /// An entry of a list is being renamed.
    pub(crate) fn note_renamed(&mut self, list: Named, old: &str, new: &str) {
        if let Some(names) = &mut self.tables.lookups.names[list as usize] {
            names.remove(old);
            names.add(new);
        }
        if matches!(list, Named::Environment) && old != new {
            self.tables.lookups.environment_folders = None;
        }
    }
}

/// `InvalidInput` for a size in inches that no image is applied at.
pub(crate) fn check_size(size: [f64; 2]) -> Result<(), Error> {
    if size.iter().all(|x| x.is_finite() && *x > 0.0) {
        return Ok(());
    }
    Err(Error::invalid_input(
        "an image's width and height are finite and above zero".into(),
    ))
}

/// The lowest slot from 1 to 65,535 that no link uses and nothing names.
fn free_slot(links: &[(u16, usize)], named: &HashSet<u16>) -> Result<u16, Error> {
    let mut used = vec![false; links.len() + named.len() + 2];
    for &slot in links.iter().map(|l| &l.0).chain(named) {
        if let Some(held) = used.get_mut(usize::from(slot)) {
            *held = true;
        }
    }
    (used.iter().enumerate().skip(1))
        .find(|x| !*x.1)
        .and_then(|x| u16::try_from(x.0).ok())
        .ok_or_else(|| Error::limit("no slot is free".into()))
}

/// The material slots, then the layer slots, that anything names, a row of
/// `instances` that is joined to no placement included; 0 too.
pub(crate) fn named_slots(m: &RawModel) -> [HashSet<u16>; 2] {
    let mut materials = HashSet::new();
    let mut layers = HashSet::new();
    let mut name = |material: Option<u16>, layer: u16| {
        materials.extend(material);
        layers.insert(layer);
    };
    for run in &m.geometry {
        for f in &run.mesh.faces {
            name(f.front_material, f.layer);
            name(f.back_material, 0);
        }
        (run.mesh.edges.iter()).for_each(|x| name(x.material, x.layer));
        (run.placed.iter()).for_each(|x| name(Some(x.material), x.layer));
        (run.images.iter()).for_each(|x| name(None, x.layer));
        (run.sections.iter()).for_each(|x| name(x.material, x.layer));
        (run.guide_points.iter()).for_each(|x| name(x.material, x.layer));
        (run.polylines.iter()).for_each(|x| name(x.material, x.layer));
    }
    (m.guides.iter()).for_each(|x| name(x.material, x.layer));
    (m.texts.iter()).for_each(|x| name(x.material, x.layer));
    (m.dimensions.iter()).for_each(|x| name(x.material, x.layer));
    (m.radial_dimensions.iter()).for_each(|x| name(x.material, x.layer));
    let results = m.features.procedures.iter().flat_map(|p| &p.results);
    results.for_each(|x| name(Some(x.material), x.layer));
    (m.instances.iter()).for_each(|x| name(x.material, x.layer.unwrap_or(0)));
    (m.image_own.values()).for_each(|x| name(Some(x.material), 0));
    (m.carried.endless_edges()).for_each(|x| name(Some(x.material), x.layer));
    [materials, layers]
}

/// Of the named slots, those no link holds: only a model that is not
/// coherent has any, and no call makes one.
pub(crate) fn unlinked(m: &RawModel) -> [HashSet<u16>; 2] {
    let [mut materials, mut layers] = named_slots(m);
    for &(slot, _) in &m.material_links {
        materials.remove(&slot);
    }
    for &(slot, _) in &m.layer_links {
        layers.remove(&slot);
    }
    materials.remove(&0);
    layers.remove(&0);
    [materials, layers]
}

/// The file name extension of an image, by its first bytes.
pub(crate) fn image_extension(image: &[u8]) -> Result<&'static str, Error> {
    let starts: [(&[u8], &str); 7] = [
        (b"\x89PNG\r\n\x1a\n", "png"),
        (b"\xff\xd8\xff", "jpg"),
        (b"BM", "bmp"),
        (b"II*\0", "tif"),
        (b"MM\0*", "tif"),
        (b"GIF87a", "gif"),
        (b"GIF89a", "gif"),
    ];
    let found = starts.iter().find(|s| image.starts_with(s.0));
    found
        .map(|s| s.1)
        .ok_or_else(|| Error::invalid_input("the image is no PNG, JPEG, BMP, TIFF or GIF".into()))
}

/// The file name `add_textured_material` gives the texture of a material.
pub(crate) fn texture_file_name(name: &str, extension: &str) -> String {
    format!("{name}.{extension}")
}

pub(crate) fn material_name(m: &Material) -> &str {
    match m {
        Material::Solid { name, .. } | Material::Textured { name, .. } => name,
    }
}

impl Model {
    fn unique_material_name(&mut self, name: &str, but: Option<usize>) -> String {
        self.unique_in(Named::Material, name, "Material", but)
    }

    /// The names of the layers, the default layer of a model that lists
    /// none included.
    fn unique_layer_name(&mut self, name: &str, but: Option<usize>) -> String {
        self.unique_in(Named::Layer, name, "Tag", but)
    }

    fn new_material_slot(&mut self) -> Result<u16, Error> {
        let raw = &self.raw;
        let named = self.tables.unlinked.get_or_insert_with(|| unlinked(raw));
        free_slot(&self.raw.material_links, &named[0])
    }

    fn new_layer_slot(&mut self) -> Result<u16, Error> {
        let raw = &self.raw;
        let named = self.tables.unlinked.get_or_insert_with(|| unlinked(raw));
        free_slot(&self.raw.layer_links, &named[1])
    }

    /// `Limit` when no material slot is free.
    pub(crate) fn check_material_slot(&mut self) -> Result<(), Error> {
        self.new_material_slot().map(|_| ())
    }

    fn push_material(&mut self, material: Material) -> Result<MaterialId, Error> {
        let slot = self.new_material_slot()?;
        let at = self.raw.materials.len();
        self.note_added(Named::Material, material_name(&material));
        self.raw.materials.push(material);
        self.raw.material_links.push((slot, at));
        self.changed = true;
        Ok(MaterialId(self.tables.materials.insert(at)))
    }

    /// Add a solid material. Its opacity is `color.a / 255`; a name in use
    /// gets a suffix, and an empty one is `Material`.
    pub fn add_material(&mut self, name: &str, color: Color) -> Result<MaterialId, Error> {
        let name = self.unique_material_name(name, None);
        self.push_material(Material::Solid {
            name,
            rgba: [color.r, color.g, color.b, color.a],
            opacity: f64::from(color.a) / 255.0,
            colorize_type: 0,
        })
    }

    /// Add a textured material: a PNG, JPEG, BMP, TIFF or GIF image applied at
    /// `size` inches. The file name it stores is the material's name with
    /// the format's extension, and its color is the writers' default until
    /// [`MaterialMut::set_color`]. A width or a height that is not finite and
    /// above zero is [`ErrorKind::InvalidInput`](crate::ErrorKind).
    pub fn add_textured_material(
        &mut self,
        name: &str,
        image: Vec<u8>,
        size: [f64; 2],
    ) -> Result<MaterialId, Error> {
        let extension = image_extension(&image)?;
        check_size(size)?;
        let name = self.unique_material_name(name, None);
        self.push_material(Material::Textured {
            texture: Some(texture_file_name(&name, extension)),
            name,
            applied_size_in: Some((size[0], size[1])),
            jpeg_quality: None,
            image_bytes: Some(image),
            avg_rgba: None,
            colorized: false,
            texture_avg_rgba: None,
            colorize_type: 0,
            opacity: 1.0,
        })
    }

    /// The material of a handle, to change it.
    pub fn material_mut(&mut self, id: MaterialId) -> Option<MaterialMut<'_>> {
        let position = self.tables.materials.position(id.0)?;
        (position < self.raw.materials.len()).then_some(MaterialMut {
            model: self,
            id,
            position,
        })
    }

    /// The archive slot that names a material, linking it if nothing does.
    pub(crate) fn material_slot(&mut self, id: MaterialId) -> Result<u16, Error> {
        let at = (self.tables.materials.position(id.0)).ok_or_else(|| gone("material"))?;
        if let Some(slot) = self.raw.slot_of_material(at) {
            return Ok(slot);
        }
        let slot = self.new_material_slot()?;
        self.raw.material_links.push((slot, at));
        Ok(slot)
    }

    /// List the default layer of a model that lists none.
    pub(crate) fn list_default_layer(&mut self) {
        if self.raw.layers.is_empty() {
            self.raw.layers.push(default_layer());
            if self.raw.layer_links.iter().all(|l| l.0 != 0) {
                self.raw.layer_links.push((0, 0));
            }
        }
    }

    /// The archive slot that names a layer: 0 for the default layer.
    pub(crate) fn layer_slot(&mut self, id: LayerId) -> Result<u16, Error> {
        let at = (self.tables.layers.position(id.0)).ok_or_else(|| gone("layer"))?;
        if at == 0 {
            return Ok(0);
        }
        if let Some(slot) = self.raw.slot_of_layer(at) {
            return Ok(slot);
        }
        let slot = self.new_layer_slot()?;
        self.raw.layer_links.push((slot, at));
        Ok(slot)
    }

    /// Add a visible layer (tag). A name in use gets a suffix, and an empty
    /// one is `Tag`.
    pub fn add_layer(&mut self, name: &str) -> Result<LayerId, Error> {
        let name = self.unique_layer_name(name, None);
        let slot = self.new_layer_slot()?;
        self.list_default_layer();
        let at = self.raw.layers.len();
        let mut layer = default_layer();
        self.note_added(Named::Layer, &name);
        layer.name = name;
        self.raw.layers.push(layer);
        self.raw.layer_links.push((slot, at));
        self.changed = true;
        Ok(LayerId(self.tables.layers.insert(at)))
    }

    /// The layer of a handle, to change it.
    pub fn layer_mut(&mut self, id: LayerId) -> Option<LayerMut<'_>> {
        let position = self.tables.layers.position(id.0)?;
        self.layer(id)?;
        Some(LayerMut {
            model: self,
            id,
            position,
        })
    }

    /// Add a layer folder, last in `parent` or at the top level. Its name
    /// is stored as given. Folders nest 64 deep at most.
    pub fn add_layer_folder(
        &mut self,
        name: &str,
        parent: Option<LayerFolderId>,
    ) -> Result<LayerFolderId, Error> {
        let at = self.carry(|m| m.push_folder(name, parent))?;
        self.changed = true;
        Ok(LayerFolderId(self.tables.folders.insert(at)))
    }

    /// The folder tree by position in its pre-order.
    fn folder_shape(&mut self) -> Vec<FolderAt> {
        let count = self.tables.folders.len();
        if let Some(held) = self.tables.lookups.folders.take() {
            if held.len() == count {
                return held;
            }
        }
        let mut out: Vec<FolderAt> = Vec::with_capacity(count);
        let mut top = 0;
        for (parent, _) in folders(&self.raw.features.layer_folders) {
            let held = match parent {
                None => &mut top,
                Some(p) => &mut out[p].children,
            };
            let nth = *held;
            *held += 1;
            out.push(FolderAt {
                parent,
                nth,
                size: 1,
                children: 0,
            });
        }
        for at in (0..out.len()).rev() {
            let size = out[at].size;
            if let Some(p) = out[at].parent {
                out[p].size += size;
            }
        }
        out
    }

    /// Put an empty folder last in `parent`; its position.
    fn push_folder(&mut self, name: &str, parent: Option<LayerFolderId>) -> Result<usize, Error> {
        let mut shape = self.folder_shape();
        let added = self.put_folder(&mut shape, name, parent);
        self.tables.lookups.folders = Some(shape);
        let at = added?;
        // What names a folder by its position in the pre-order moves along.
        for (_, page) in &mut self.raw.features.scene_pages {
            for i in page.hidden_layer_folders.iter_mut().filter(|i| **i >= at) {
                *i += 1;
            }
        }
        for x in &mut self.raw.object_ids.layer_folders {
            x.0 += usize::from(x.0 >= at);
        }
        for a in &mut self.raw.dictionaries {
            if let Owner::LayerFolder(i) = &mut a.owner {
                *i += usize::from(*i >= at);
            }
        }
        self.raw.carried.move_nested(|owner| {
            Some(match owner {
                Owner::LayerFolder(i) => Owner::LayerFolder(i + usize::from(i >= at)),
                _ => owner,
            })
        });
        Ok(at)
    }

    /// [`push_folder`](Self::push_folder) in the tree and in its shape.
    fn put_folder(
        &mut self,
        shape: &mut Vec<FolderAt>,
        name: &str,
        parent: Option<LayerFolderId>,
    ) -> Result<usize, Error> {
        let parent = match parent {
            None => None,
            Some(parent) => Some(
                (self.tables.folders.position(parent.0))
                    .filter(|p| *p < shape.len())
                    .ok_or_else(|| gone("layer folder"))?,
            ),
        };
        // The parent and each folder around it, the top one last.
        let mut path = Vec::new();
        let mut open = parent;
        while let Some(at) = open {
            path.push(at);
            open = shape[at].parent;
        }
        if path.len() >= FOLDER_DEPTH {
            return Err(Error::invalid_input("folders nest 64 deep at most".into()));
        }
        let mut list = &mut self.raw.features.layer_folders;
        for &at in path.iter().rev() {
            let held = list.get_mut(shape[at].nth);
            list = &mut held.ok_or_else(|| gone("layer folder"))?.folders;
        }
        let nth = list.len();
        list.push(LayerFolder {
            name: name.into(),
            ..Default::default()
        });
        // The position of the new folder in the tree's pre-order.
        let at = parent.map_or(shape.len(), |p| p + shape[p].size);
        shape.insert(
            at,
            FolderAt {
                parent,
                nth,
                size: 1,
                children: 0,
            },
        );
        // Only a folder after the new one can be held by one that moved.
        for held in &mut shape[at + 1..] {
            if let Some(p) = held.parent.as_mut().filter(|p| **p >= at) {
                *p += 1;
            }
        }
        if let Some(p) = parent {
            shape[p].children += 1;
        }
        for &p in &path {
            shape[p].size += 1;
        }
        Ok(at)
    }

    /// The layer folder of a handle, to change it.
    pub fn layer_folder_mut(&mut self, id: LayerFolderId) -> Option<LayerFolderMut<'_>> {
        let position = self.tables.folders.position(id.0)?;
        self.layer_folder(id)?;
        Some(LayerFolderMut {
            model: self,
            id,
            position,
        })
    }
}

/// The folder at a position of the pre-order, with its depth, 1 at the top.
fn folder_at<'a>(
    list: &'a mut [LayerFolder],
    position: &mut usize,
    depth: usize,
) -> Option<(&'a mut LayerFolder, usize)> {
    for folder in list {
        if *position == 0 {
            return Some((folder, depth));
        }
        *position -= 1;
        if let Some(found) = folder_at(&mut folder.folders, position, depth + 1) {
            return Some(found);
        }
    }
    None
}

/// A material, to change it.
#[derive(Debug)]
pub struct MaterialMut<'a> {
    model: &'a mut Model,
    id: MaterialId,
    position: usize,
}

impl MaterialMut<'_> {
    fn raw(&mut self) -> &mut Material {
        self.model.changed = true;
        &mut self.model.raw.materials[self.position]
    }

    fn held(&self) -> &Material {
        &self.model.raw.materials[self.position]
    }

    /// Rename the material; a name in use gets a suffix.
    pub fn set_name(&mut self, name: &str) -> Result<(), Error> {
        if material_name(self.held()) == name {
            return Ok(());
        }
        let new = self.model.unique_material_name(name, Some(self.position));
        let (at, old) = (self.position, material_name(self.held()).to_owned());
        self.model.note_renamed(Named::Material, &old, &new);
        self.model.edit_carried(|carried, m| {
            carried.rename_material(&m.materials, &m.layers, at, &old, &new);
        });
        let (Material::Solid { name, .. } | Material::Textured { name, .. }) = self.raw();
        *name = new;
        Ok(())
    }

    /// Set the material's color; the tint of a colorized texture. The alpha
    /// is not taken: see [`set_opacity`](Self::set_opacity) and
    /// [`set_color_alpha`](Self::set_color_alpha). A colorized texture's
    /// [`texture_average`](crate::MaterialRef::texture_average) is held
    /// apart and does not follow. On a texture that is not colorized the
    /// color is the average, so both change, as does the second color the
    /// file holds; where no average is stored, a write gives the image this
    /// color as its average. Setting the color the material has changes
    /// nothing.
    pub fn set_color(&mut self, color: Color) -> Result<(), Error> {
        let held = self.model.material(self.id).map(|m| m.color());
        if held.is_some_and(|c| (c.r, c.g, c.b) == (color.r, color.g, color.b)) {
            return Ok(());
        }
        let Color { r, g, b, .. } = color;
        if let Material::Solid { rgba, .. } = self.raw() {
            *rgba = [r, g, b, rgba[3]];
            return Ok(());
        }
        let alpha = held.map_or(255, |c| c.a);
        if let Material::Textured {
            colorized,
            avg_rgba,
            texture_avg_rgba,
            ..
        } = self.raw()
        {
            if *colorized {
                *avg_rgba = Some([r, g, b, alpha]);
            } else {
                // The second place keeps its own alpha.
                let second = texture_avg_rgba.map_or(alpha, |c| c[3]);
                *texture_avg_rgba = Some([r, g, b, second]);
                if avg_rgba.is_some() {
                    *avg_rgba = Some([r, g, b, alpha]);
                }
            }
        }
        Ok(())
    }

    /// Write the color of a textured material into the raw field that
    /// [`color`](crate::MaterialRef::color) reads, and no other.
    fn put_texture_color(&mut self, color: [u8; 4]) {
        if let Material::Textured {
            colorized,
            avg_rgba,
            texture_avg_rgba,
            ..
        } = self.raw()
        {
            let held = if *colorized || avg_rgba.is_some() {
                avg_rgba
            } else {
                texture_avg_rgba
            };
            *held = Some(color);
        }
    }

    /// Set the alpha of a textured material's stored color, which
    /// [`color`](crate::MaterialRef::color) returns; the opacity is held
    /// apart. On a texture that is not colorized it is the alpha of
    /// [`texture_average`](crate::MaterialRef::texture_average) too.
    /// [`ErrorKind::InvalidInput`](crate::ErrorKind) on a solid
    /// material: its alpha is the byte a stream file stores, which
    /// [`set_opacity`](Self::set_opacity) sets to the one the opacity
    /// gives. The 2026 container holds the alpha of the average, which for
    /// a texture that is not colorized is this color with or without a
    /// stored average, and none for a colorized texture's tint: a write
    /// there leaves that out with a note.
    pub fn set_color_alpha(&mut self, alpha: u8) -> Result<(), Error> {
        self.textured()?;
        let held = self.model.material(self.id).map(|m| m.color());
        let Some(color) = held.filter(|c| c.a != alpha) else {
            return Ok(());
        };
        self.put_texture_color([color.r, color.g, color.b, alpha]);
        Ok(())
    }

    /// Set the opacity, 0 to 1.
    pub fn set_opacity(&mut self, opacity: f64) -> Result<(), Error> {
        let (Material::Solid { opacity: held, .. } | Material::Textured { opacity: held, .. }) =
            self.held();
        if held.to_bits() == opacity.to_bits() {
            return Ok(());
        }
        match self.raw() {
            Material::Solid {
                opacity: o, rgba, ..
            } => {
                *o = opacity;
                rgba[3] = alpha_byte(opacity);
            }
            Material::Textured { opacity: o, .. } => *o = opacity,
        }
        Ok(())
    }

    /// Set the colorize type.
    pub fn set_colorize_type(&mut self, colorize_type: u32) -> Result<(), Error> {
        let (Material::Solid {
            colorize_type: held,
            ..
        }
        | Material::Textured {
            colorize_type: held,
            ..
        }) = self.held();
        if *held != colorize_type {
            let (Material::Solid {
                colorize_type: held,
                ..
            }
            | Material::Textured {
                colorize_type: held,
                ..
            }) = self.raw();
            *held = colorize_type;
        }
        Ok(())
    }

    /// Give the material an image applied at a size in inches, or take its
    /// image away. Name, color and opacity stay; without an image the
    /// material is a solid one of that color. A new image clears the stored
    /// average of the old one; the color stays through a swap or a removal.
    /// A width or a height that is not finite and
    /// above zero is [`ErrorKind::InvalidInput`](crate::ErrorKind), unless
    /// both the image and the size are those the material has.
    pub fn set_texture(&mut self, texture: Option<(Vec<u8>, [f64; 2])>) -> Result<(), Error> {
        let held = self.model.material(self.id).and_then(|m| m.texture());
        let same = match (&held, &texture) {
            (None, None) => true,
            (Some(t), Some((image, size))) => {
                t.image() == &image[..] && t.size().map(f64::to_bits) == size.map(f64::to_bits)
            }
            _ => false,
        };
        if same {
            return Ok(());
        }
        let new = match texture {
            None => match self.held().clone() {
                Material::Solid { .. } => return Ok(()),
                Material::Textured {
                    name,
                    opacity,
                    colorize_type,
                    ..
                } => {
                    let held = color_and_average(self.held()).and_then(|[c, _]| c);
                    let [r, g, b, _] = held.unwrap_or(NO_AVERAGE);
                    Material::Solid {
                        name,
                        rgba: [r, g, b, alpha_byte(opacity)],
                        opacity,
                        colorize_type,
                    }
                }
            },
            Some((image, size)) => {
                let extension = image_extension(&image)?;
                check_size(size)?;
                let (name, file, color, colorized, colorize_type, opacity) =
                    match self.held().clone() {
                        Material::Solid {
                            name,
                            rgba: [r, g, b, _],
                            opacity,
                            colorize_type,
                        } => {
                            let color = Some([r, g, b, 255]);
                            (name, None, color, false, colorize_type, opacity)
                        }
                        Material::Textured {
                            name,
                            texture,
                            colorized,
                            colorize_type,
                            opacity,
                            ..
                        } => {
                            let color = color_and_average(self.held()).and_then(|[c, _]| c);
                            (name, texture, color, colorized, colorize_type, opacity)
                        }
                    };
                // The color stays, in the field that means it; the old
                // image's average does not.
                let (avg_rgba, texture_avg_rgba) = if colorized {
                    (color, None)
                } else {
                    (None, color)
                };
                // The file name stays unless it names another format.
                let file = match file {
                    Some(file) => match file.rsplit_once('.') {
                        Some((_, e)) if image_extension_is(e, extension) => file,
                        Some((stem, _)) => format!("{stem}.{extension}"),
                        None => format!("{file}.{extension}"),
                    },
                    None => format!("{name}.{extension}"),
                };
                Material::Textured {
                    name,
                    texture: Some(file),
                    applied_size_in: Some((size[0], size[1])),
                    jpeg_quality: None,
                    image_bytes: Some(image),
                    avg_rgba,
                    colorized,
                    texture_avg_rgba,
                    colorize_type,
                    opacity,
                }
            }
        };
        *self.raw() = new;
        Ok(())
    }

    fn textured(&self) -> Result<(), Error> {
        match self.held() {
            Material::Textured { .. } => Ok(()),
            Material::Solid { .. } => Err(Error::invalid_input(
                "a solid material has no texture".into(),
            )),
        }
    }

    /// Set the width and height in inches the texture is applied at;
    /// [`ErrorKind::InvalidInput`](crate::ErrorKind) on a solid material, and
    /// for a width or a height that is not finite and above zero, unless it
    /// is the size the material has.
    pub fn set_size(&mut self, size: [f64; 2]) -> Result<(), Error> {
        self.textured()?;
        let held = self.model.material(self.id).and_then(|m| m.texture());
        if held.is_some_and(|t| t.size().map(f64::to_bits) == size.map(f64::to_bits)) {
            return Ok(());
        }
        check_size(size)?;
        if let Material::Textured {
            applied_size_in, ..
        } = self.raw()
        {
            *applied_size_in = Some((size[0], size[1]));
        }
        Ok(())
    }

    /// Set the file name of the texture's image, empty for none;
    /// [`ErrorKind::InvalidInput`](crate::ErrorKind) on a solid material.
    pub fn set_file_name(&mut self, file_name: &str) -> Result<(), Error> {
        self.textured()?;
        let held = self.model.material(self.id).and_then(|m| m.texture());
        if held.is_some_and(|t| t.file_name() == file_name) {
            return Ok(());
        }
        if let Material::Textured { texture, .. } = self.raw() {
            *texture = (!file_name.is_empty()).then(|| file_name.into());
        }
        Ok(())
    }

    /// Set whether the texture is colorized;
    /// [`ErrorKind::InvalidInput`](crate::ErrorKind) on a solid material.
    /// Turned on, [`color`](crate::MaterialRef::color) and
    /// [`texture_average`](crate::MaterialRef::texture_average) read as
    /// before. Turned off, the color of the texture is its average, and the
    /// tint is kept as the second color; where no average is stored, the
    /// color stays the tint. Turned on, the second color a texture held is
    /// not kept: a colorized texture's two places are the tint and the
    /// average.
    pub fn set_colorized(&mut self, colorized: bool) -> Result<(), Error> {
        self.textured()?;
        if matches!(self.held(), Material::Textured { colorized: c, .. } if *c != colorized) {
            let held = color_and_average(self.held());
            if let (
                Some([color, average]),
                Material::Textured {
                    colorized: c,
                    avg_rgba,
                    texture_avg_rgba,
                    ..
                },
            ) = (held, self.raw())
            {
                *c = colorized;
                (*avg_rgba, *texture_avg_rgba) = if colorized {
                    (color, average)
                } else {
                    (average, color)
                };
            }
        }
        Ok(())
    }

    /// Set the second color of a texture that is not colorized
    /// ([`texture_second_color`](crate::MaterialRef::texture_second_color)),
    /// all four channels; a 2021+ file holds red, green and blue.
    /// [`ErrorKind::InvalidInput`](crate::ErrorKind) on a solid material and
    /// on a colorized texture. Where no average is stored this is also the
    /// material's [`color`](crate::MaterialRef::color).
    pub fn set_texture_second_color(&mut self, color: Color) -> Result<(), Error> {
        self.textured()?;
        if matches!(
            self.held(),
            Material::Textured {
                colorized: true,
                ..
            }
        ) {
            return Err(Error::invalid_input(
                "a colorized texture has no second color".into(),
            ));
        }
        let new = Some([color.r, color.g, color.b, color.a]);
        let held = self.model.material(self.id);
        if held.and_then(|m| m.texture_second_color()) == Some(color) {
            return Ok(());
        }
        if let Material::Textured {
            texture_avg_rgba, ..
        } = self.raw()
        {
            *texture_avg_rgba = new;
        }
        Ok(())
    }

    /// Set the average color of the texture's image
    /// ([`texture_average`](crate::MaterialRef::texture_average)), all four
    /// channels; [`ErrorKind::InvalidInput`](crate::ErrorKind) on a solid
    /// material. A colorized texture's tint does not follow. On any other
    /// texture this is also its [`color`](crate::MaterialRef::color), and
    /// the second color the file holds takes the three color channels, its
    /// own alpha kept, as [`set_color`](Self::set_color) does.
    pub fn set_texture_average(&mut self, average: Color) -> Result<(), Error> {
        self.textured()?;
        let new = Some([average.r, average.g, average.b, average.a]);
        if color_and_average(self.held()).is_some_and(|[_, held]| held == new) {
            return Ok(());
        }
        let held = self.model.material(self.id).map(|m| m.color());
        let alpha = held.map_or(255, |c| c.a);
        if let Material::Textured {
            colorized,
            avg_rgba,
            texture_avg_rgba,
            ..
        } = self.raw()
        {
            if *colorized {
                *texture_avg_rgba = new;
            } else {
                // The second place keeps its own alpha.
                let second = texture_avg_rgba.map_or(alpha, |c| c[3]);
                *texture_avg_rgba = Some([average.r, average.g, average.b, second]);
                *avg_rgba = new;
            }
        }
        Ok(())
    }

    /// Set or remove the physically based properties.
    ///
    /// A texture whose [`path`](crate::PbrTexture::path) is empty or leaves
    /// the material's folder is
    /// [`ErrorKind::InvalidInput`](crate::ErrorKind), and the material stays
    /// as it was.
    ///
    /// Three more paths are refused when the model is written, because they
    /// depend on the other materials: a path into another material's folder
    /// that cannot be shared, a path that names another entry of the
    /// archive, and two images at one path.
    pub fn set_pbr(&mut self, pbr: Option<PbrMaterial>) -> Result<(), Error> {
        if self.model.material(self.id).and_then(|m| m.pbr()) == pbr.as_ref() {
            return Ok(());
        }
        let textures = pbr.iter().flat_map(|p| {
            [&p.metallic, &p.roughness, &p.normal, &p.occlusion]
                .into_iter()
                .flatten()
        });
        for t in textures {
            if !crate::archive_build_features::inside(&t.path) {
                return Err(Error::invalid_input(format!(
                    "the texture path {:?} is empty or leaves its material's folder",
                    t.path
                )));
            }
        }
        let position = self.position;
        let list = &mut self.model.raw.features.material_pbr;
        list.retain(|p| p.0 != position);
        if let Some(pbr) = pbr {
            let at = list.partition_point(|p| p.0 < position);
            list.insert(at, (position, pbr));
        }
        self.model.changed = true;
        Ok(())
    }

    /// Set or remove the hatch pattern the material uses.
    pub fn set_hatch(&mut self, hatch: Option<HatchPatternId>) -> Result<(), Error> {
        let pattern = match hatch {
            None => None,
            Some(h) => Some(
                (self.model.tables.hatch_patterns.position(h.0))
                    .ok_or_else(|| gone("hatch pattern"))?,
            ),
        };
        if self.model.material(self.id).and_then(|m| m.hatch()) == hatch {
            return Ok(());
        }
        let position = self.position;
        let list = &mut self.model.raw.features.material_hatch;
        list.retain(|p| p.0 != position);
        if let Some(pattern) = pattern {
            let at = list.partition_point(|p| p.0 < position);
            list.insert(at, (position, pattern));
        }
        self.model.changed = true;
        Ok(())
    }
}

/// Whether a file name extension names the format `extension` is of.
fn image_extension_is(named: &str, extension: &str) -> bool {
    let named = named.to_ascii_lowercase();
    named == extension
        || (extension == "jpg" && named == "jpeg")
        || (extension == "tif" && named == "tiff")
}

/// A layer, to change it.
#[derive(Debug)]
pub struct LayerMut<'a> {
    model: &'a mut Model,
    id: LayerId,
    position: usize,
}

impl LayerMut<'_> {
    fn raw(&mut self) -> &mut crate::Layer {
        self.model.list_default_layer();
        self.model.changed = true;
        &mut self.model.raw.layers[self.position]
    }

    /// Rename the layer; a name in use gets a suffix.
    pub fn set_name(&mut self, name: &str) -> Result<(), Error> {
        if self.model.layer(self.id).is_some_and(|l| l.name() == name) {
            return Ok(());
        }
        let new = self.model.unique_layer_name(name, Some(self.position));
        let old = self.model.name_at(Named::Layer, self.position);
        if let Some(old) = old.map(str::to_owned) {
            self.model.note_renamed(Named::Layer, &old, &new);
        }
        self.raw().name = new;
        Ok(())
    }

    /// Show or hide the layer.
    pub fn set_visible(&mut self, visible: bool) -> Result<(), Error> {
        if (self.model.layer(self.id)).is_some_and(|l| l.visible() != visible) {
            self.raw().visible = visible;
        }
        Ok(())
    }

    /// Set the layer's color.
    pub fn set_color(&mut self, color: Color) -> Result<(), Error> {
        if (self.model.layer(self.id)).is_some_and(|l| l.color() != color) {
            self.raw().rgba = [color.r, color.g, color.b, color.a];
        }
        Ok(())
    }

    /// Set the line style, by its place among the twelve stock styles.
    pub fn set_line_style(&mut self, line_style: Option<u32>) -> Result<(), Error> {
        if line_style.is_some_and(|s| s >= 12) {
            return Err(Error::invalid_input("there are twelve line styles".into()));
        }
        if (self.model.layer(self.id)).is_some_and(|l| l.line_style() == line_style) {
            return Ok(());
        }
        self.model.list_default_layer();
        let position = self.position;
        let list = &mut self.model.raw.features.layer_line_styles;
        list.retain(|p| p.0 != position);
        if let Some(style) = line_style {
            let at = list.partition_point(|p| p.0 < position);
            list.insert(at, (position, style as usize));
        }
        self.model.changed = true;
        Ok(())
    }

    /// Set the page behavior, 0 by default.
    pub fn set_page_behavior(&mut self, behavior: u32) -> Result<(), Error> {
        if (self.model.layer(self.id)).is_some_and(|l| l.page_behavior() == behavior) {
            return Ok(());
        }
        self.model.list_default_layer();
        let position = self.position;
        let list = &mut self.model.raw.features.layer_page_behavior;
        list.retain(|p| p.0 != position);
        if behavior != 0 {
            let at = list.partition_point(|p| p.0 < position);
            list.insert(at, (position, behavior));
        }
        self.model.changed = true;
        Ok(())
    }

    /// Put the layer in a folder, or at the top level.
    pub fn set_folder(&mut self, folder: Option<LayerFolderId>) -> Result<(), Error> {
        let to = match folder {
            None => None,
            Some(f) => Some(
                (self.model.tables.folders.position(f.0)).ok_or_else(|| gone("layer folder"))?,
            ),
        };
        if (self.model.layer(self.id)).is_some_and(|l| l.folder() == folder) {
            return Ok(());
        }
        self.model.list_default_layer();
        let position = self.position;
        self.model.carry(|m| {
            let tree = &mut m.raw.features.layer_folders;
            let mut open: Vec<&mut LayerFolder> = tree.iter_mut().collect();
            while let Some(f) = open.pop() {
                f.layers.retain(|&l| l != position);
                open.extend(f.folders.iter_mut());
            }
            if let Some(mut to) = to {
                let (held, _) = folder_at(tree, &mut to, 1).ok_or_else(|| gone("layer folder"))?;
                held.layers.push(position);
            }
            Ok(())
        })?;
        self.model.changed = true;
        Ok(())
    }
}

/// A layer folder, to change it.
#[derive(Debug)]
pub struct LayerFolderMut<'a> {
    model: &'a mut Model,
    id: LayerFolderId,
    position: usize,
}

impl LayerFolderMut<'_> {
    /// The folders around it, which hold it, go on as they were read.
    fn edit(&mut self, change: impl FnOnce(&mut LayerFolder)) -> Result<(), Error> {
        let mut at = self.position;
        self.model.changed = true;
        self.model.carry_but(Owner::LayerFolder(at), |m| {
            let found = folder_at(&mut m.raw.features.layer_folders, &mut at, 1);
            found
                .map(|x| change(x.0))
                .ok_or_else(|| gone("layer folder"))
        })
    }

    /// Rename the folder; the name is stored as given.
    pub fn set_name(&mut self, name: &str) -> Result<(), Error> {
        if (self.model.layer_folder(self.id)).is_some_and(|f| f.name() != name) {
            self.edit(|f| f.name = name.into())?;
        }
        Ok(())
    }

    /// Show or hide the folder; its layers keep their visibility.
    pub fn set_hidden(&mut self, hidden: bool) -> Result<(), Error> {
        if (self.model.layer_folder(self.id)).is_some_and(|f| f.hidden() != hidden) {
            self.edit(|f| f.hidden = hidden)?;
        }
        Ok(())
    }

    /// Set whether the folder is hidden on new scenes (a candidate).
    pub fn set_hidden_on_new_pages(&mut self, hidden: bool) -> Result<(), Error> {
        if (self.model.layer_folder(self.id)).is_some_and(|f| f.hidden_on_new_pages() != hidden) {
            self.edit(|f| f.hidden_on_new_pages = hidden)?;
        }
        Ok(())
    }
}

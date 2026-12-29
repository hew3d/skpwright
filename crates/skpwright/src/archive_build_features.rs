//! Writing the post-2017 features of a model (`crate::features`) into a
//! archive container: the hatch pattern list and its archive entries, and
//! the records that name a pattern. Called from `archive_build::from_model`;
//! a model with empty features goes through none of it.

use crate::builds::Held;
use crate::carried::file_values::FileValues;
use crate::carried::Carried;
use crate::{Note, NoteKind};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use crate::archive_build::{entry_name, FolderNames};
use crate::archive_tree::{Body, Record};
use crate::archive_xml::esc;
use crate::budget::Repeats;
use crate::features::{base64, pattern_bytes};
use crate::model::Error;
use crate::{ArchiveDocument, Crs, HatchPattern, LayerFolder, RawModel, RenderHatch};

/// The check of a hatch pattern alone: its texture's path stays in the
/// pattern's folder and is not that of the definition there.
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
pub(crate) fn check_hatch_texture(h: &HatchPattern) -> Result<(), Error> {
    if let Some(t) = &h.texture {
        let p = t.path.trim_start_matches("./");
        if p.is_empty() || p.starts_with('/') || p.contains('\\') || p.split('/').any(|s| s == "..")
        {
            return Err(Error::invalid_model(format!(
                "hatch pattern {:?} has the texture path {:?}, which leaves its folder",
                h.name, t.path
            )));
        }
        if p.eq_ignore_ascii_case("hatchpattern.xml") {
            return Err(Error::invalid_model(format!(
                "hatch pattern {:?} has the texture path {:?}, which is the entry of its definition",
                h.name, t.path
            )));
        }
    }
    Ok(())
}

/// The check of `archive_build::validate`: every reference a feature makes
/// names something the model holds.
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
pub(crate) fn validate(model: &RawModel) -> Result<(), Error> {
    let f = &model.features;
    let patterns = f.hatch_patterns.len();
    let bad = |what: &str, at: usize| {
        Err(Error::invalid_model(format!(
            "{what} names hatch pattern {at}, but the model has {patterns}"
        )))
    };
    for h in &f.hatch_patterns {
        check_hatch_texture(h)?;
    }
    for &(m, h) in &f.material_hatch {
        if m >= model.materials.len() {
            return Err(Error::invalid_model(format!(
                "material hatch names material {m}"
            )));
        }
        if h >= patterns {
            return bad("a material", h);
        }
    }
    let placed: usize = model.geometry.iter().map(|r| r.placed.len()).sum();
    for &(i, h) in &f.instance_hatch {
        if i >= placed {
            return Err(Error::invalid_model(format!(
                "instance hatch names instance {i}"
            )));
        }
        if h >= patterns {
            return bad("an instance", h);
        }
    }
    let layers = model.layers.len().max(1);
    for &(l, _) in &f.layer_line_styles {
        if l >= layers {
            return Err(Error::invalid_model(format!(
                "a layer line style names layer {l}"
            )));
        }
    }
    for &(l, _) in &f.layer_page_behavior {
        if l >= layers {
            return Err(Error::invalid_model(format!(
                "a layer page behavior names layer {l}"
            )));
        }
    }
    fn folders_ok(list: &[LayerFolder], layers: usize, depth: usize) -> Result<(), Error> {
        if crate::features::folders_too_deep(list, depth) {
            return Err(Error::invalid_model(format!(
                "layer folders are nested more than {} deep",
                crate::features::FOLDER_DEPTH
            )));
        }
        for fo in list {
            if let Some(l) = fo.layers.iter().find(|l| **l >= layers) {
                return Err(Error::invalid_model(format!(
                    "layer folder {:?} names layer {l}",
                    fo.name
                )));
            }
            folders_ok(&fo.folders, layers, depth.saturating_add(1))?;
        }
        Ok(())
    }
    folders_ok(&f.layer_folders, layers, 0)?;
    if let Some(c) = &f.crs {
        if let Some((t, _)) = c
            .unknown
            .iter()
            .find(|(t, _)| (0x7E91..=0x7E98).contains(t) || *t == 0x7E9C)
        {
            return Err(Error::invalid_model(format!(
                "the coordinate reference system holds the record {t:#06x} out of its place"
            )));
        }
    }
    for run in &model.geometry {
        for s in &run.sections {
            if let Some(h) = s.hatch.filter(|h| *h >= patterns) {
                return bad("a section plane", h);
            }
        }
    }
    validate_pbr_environments(model)?;
    validate_pages_misc(model)
}

/// The references of the pages' extras, the snaps and the procedures.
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
fn validate_pages_misc(model: &RawModel) -> Result<(), Error> {
    fn count(list: &[LayerFolder]) -> usize {
        list.iter()
            .map(|f| count(&f.folders).saturating_add(1))
            .sum()
    }
    let f = &model.features;
    let folders = count(&f.layer_folders);
    let defs = model.definitions.len();
    let mut seen = HashSet::new();
    for (i, p) in &f.scene_pages {
        let Some(scene) = model.scenes.get(*i) else {
            return Err(Error::invalid_model(format!(
                "a page's extras name page {i}"
            )));
        };
        if !seen.insert(*i) {
            return Err(Error::invalid_model(format!(
                "page {i} has more than one set of extras"
            )));
        }
        if let Some(k) = p.hidden_layer_folders.iter().find(|k| **k >= folders) {
            return Err(Error::invalid_model(format!(
                "page {i} hides layer folder {k}, but the model has {folders}"
            )));
        }
        if !p.hidden_layer_folders.is_empty()
            && !scene.saved.has(crate::SceneProperties::VISIBLE_LAYERS)
        {
            return Err(Error::invalid_model(format!(
                "page {i} does not save its visible layers, so it lists no hidden layer folders"
            )));
        }
        for v in [p.transition_s, p.delay_s].into_iter().flatten() {
            if !v.is_finite() {
                return Err(Error::invalid_model(format!(
                    "page {i} has a time that is not finite"
                )));
            }
        }
    }
    for s in &f.snaps {
        if let Some(d) = s.definition {
            if model
                .definitions
                .get(d)
                .is_none_or(|x| x.map_index.is_none())
            {
                return Err(Error::invalid_model(format!(
                    "a snap names definition {d}, which the model lacks or which has no map index"
                )));
            }
        }
    }
    let mut seen = HashSet::new();
    for p in &f.procedures {
        if p.definition >= defs {
            return Err(Error::invalid_model(format!(
                "a procedure names definition {}",
                p.definition
            )));
        }
        if !seen.insert(p.definition) {
            return Err(Error::invalid_model(format!(
                "definition {} has more than one procedure",
                p.definition
            )));
        }
        for r in &p.results {
            if r.definition >= defs || r.definition == p.definition {
                return Err(Error::invalid_model(format!(
                    "a result of the procedure of definition {} places definition {}",
                    p.definition, r.definition
                )));
            }
        }
        let held = model.definitions.get(p.definition);
        if !p.results.is_empty() && held.and_then(|d| d.map_index).is_none() {
            return Err(Error::invalid_model(format!(
                "definition {} has no map index to hold the result of its procedure",
                p.definition
            )));
        }
    }
    Ok(())
}

/// The entry a physically based slot path names, in the material folder
/// `folder`: the path itself where it is a whole entry name, else the path
/// relative to the folder, with or without a leading `./`. A whole name in
/// the folder gives the entry the relative form does. The reader and the
/// writer both go by this; the writer refuses a whole name outside the
/// folder.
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
pub(crate) fn slot_entry(path: &str, folder: &str) -> String {
    if path.starts_with("materials/") {
        path.to_string()
    } else {
        format!("materials/{folder}/{}", path.trim_start_matches("./"))
    }
}

/// Whether `entry` is an image in the folder of a material, one of
/// `folders`, that a slot of another material can share: a whole name under
/// `materials/`, in the folder's own spelling, that does not climb and is not
/// that material's XML. The reader and the writer both go by this.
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
pub(crate) fn shared_slot(entry: &str, folders: &HashSet<String>) -> bool {
    entry
        .strip_prefix("materials/")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(folder, member)| {
            folders.contains(folder)
                && inside(member)
                && !member.split('/').any(|s| s.is_empty() || s == ".")
                && !member.eq_ignore_ascii_case("material.xml")
        })
}

/// The first key that a list of attributes holds more than once.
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
fn repeated_key(attrs: &[(String, String)]) -> Option<&str> {
    let mut seen = HashSet::new();
    attrs
        .iter()
        .map(|(k, _)| k.as_str())
        .find(|k| !seen.insert(*k))
}

/// A path that stays inside the folder of the entry that names it.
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
pub(crate) fn inside(path: &str) -> bool {
    let p = path.trim_start_matches("./");
    !(p.is_empty() || p.starts_with('/') || p.contains('\\') || p.split('/').any(|s| s == ".."))
}

/// `model` with each slot path that a file named another way brought to
/// where that image is now. A whole entry name read from a file meant the
/// folder of one material, its owner; renaming, adding or removing materials
/// moves folders, and SketchUp's folder names are not all those the writer
/// gives. A path that still lies in the slot's own folder stays, and one in
/// the owner's folder stays while the entry can hold the slot's image.
/// Another goes to the owner's folder, else to that of a material holding the
/// same image under the same name, else to the slot's own. A path that was
/// not read is left as it is.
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
pub(crate) fn follow_slot_paths<'a>(
    model: &'a RawModel,
    carried: &Carried,
    repeats: &Repeats,
) -> Result<Cow<'a, RawModel>, Error> {
    if !carried.has_slot_owners() {
        return Ok(Cow::Borrowed(model));
    }
    let folders = crate::archive_build::document_folders(
        &model.materials,
        &model.layers,
        carried,
        &mut FolderNames::default(),
    )
    .0;
    let at_folder: HashMap<&str, usize> = folders
        .iter()
        .enumerate()
        .map(|(i, f)| (f.as_str(), i))
        .collect();
    // The slots to move: the set and place in it, the material, the owner
    // and the name of the member. `shared` holds those in the owner's folder,
    // each with the owner's place, its entry and its image.
    let mut moved = Vec::new();
    let mut shared = Vec::new();
    for (set, (m, p)) in model.features.material_pbr.iter().enumerate() {
        let Some(own) = folders.get(*m) else { continue };
        for (slot, t) in slots_of(p).into_iter().enumerate() {
            let Some(t) = t else { continue };
            let Some(owner) = carried.slot_owner(&t.path) else {
                continue;
            };
            let Some((folder, member)) = member_of(&t.path) else {
                continue;
            };
            if folder == own {
                continue;
            }
            let host = at_folder.get(folder).copied().filter(|&i| {
                let m = model.materials.get(i);
                m.is_some_and(|m| material_name(m) == owner)
            });
            let place = (set, slot, *m, owner, member.to_string());
            match host {
                None => moved.push(place),
                Some(host) if !t.png.is_empty() => shared.push((host, &t.path, &t.png, place)),
                Some(_) => {}
            }
        }
    }
    if moved.is_empty() && shared.is_empty() {
        return Ok(Cow::Borrowed(model));
    }

    // What each entry of the material folders holds, by its name in lower
    // case, leaving out the slots that move.
    let mut claims = Claims::default();
    for (i, (mat, folder)) in model.materials.iter().zip(&folders).enumerate() {
        if let (
            crate::Material::Textured {
                image_bytes: Some(bytes),
                ..
            },
            Some(file),
        ) = (
            mat,
            crate::archive_build::texture_file_name(&model.carried, i, mat, folder),
        ) {
            claims.add(i, format!("materials/{folder}/{file}"), bytes);
        }
        if let Some(jpeg) = carried.material_preview(i) {
            claims.add(i, format!("materials/{folder}/thumbnail.jpg"), jpeg);
        }
    }
    let moving: HashSet<(usize, usize)> = moved.iter().map(|m| (m.0, m.1)).collect();
    for (set, (m, p)) in model.features.material_pbr.iter().enumerate() {
        let Some(folder) = folders.get(*m) else {
            continue;
        };
        for (slot, t) in slots_of(p).into_iter().enumerate() {
            let Some(t) = t.filter(|t| !t.png.is_empty() && !moving.contains(&(set, slot))) else {
                continue;
            };
            let entry = slot_entry(&t.path, folder);
            if member_of(&entry).is_some_and(|(f, _)| f == folder) {
                claims.add(*m, entry, &t.png);
            }
        }
    }
    // A shared slot gives way where its entry now holds another image.
    for (host, entry, png, place) in shared {
        if claims.takes(entry, png) {
            claims.add(host, entry.clone(), png);
        } else {
            moved.push(place);
        }
    }
    if moved.is_empty() {
        return Ok(Cow::Borrowed(model));
    }
    moved.sort_by_key(|s| (s.0, s.1));
    let mut named: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, mat) in model.materials.iter().enumerate() {
        named.entry(material_name(mat)).or_default().push(i);
    }

    // The searches through the folders of the owners of a name: many materials
    // can have one name.
    let mut in_owners: HashMap<(&str, String), Search> = HashMap::new();
    let mut paths = Vec::with_capacity(moved.len());
    for (set, slot, m, owner, member) in moved {
        let pbr = model.features.material_pbr.get(set);
        let Some(t) = pbr.and_then(|p| slots_of(&p.1).get(slot).copied().flatten()) else {
            continue;
        };
        let entry = |i: usize, member: &str| {
            let folder = folders.get(i)?;
            Some(format!("materials/{folder}/{member}"))
        };
        // The slot's own material first where it is the owner.
        let owners = named.get(owner).map_or(&[][..], |v| &v[..]);
        let to = owners
            .binary_search(&m)
            .ok()
            .and_then(|_| entry(m, &member))
            .map(|e| (m, e))
            .filter(|(_, e)| claims.takes(e, &t.png))
            .or_else(|| {
                in_owners
                    .entry((owner, member.clone()))
                    .or_default()
                    .first(&claims, &t.png, |k| {
                        owners.get(k).and_then(|&i| entry(i, &member))
                    })
                    .and_then(|(k, e)| owners.get(k).map(|&i| (i, e)))
            })
            .or_else(|| claims.holder(&member, &t.png));
        let (holder, path) = match to {
            Some(found) => found,
            None => {
                let Some(mut path) = entry(m, &member) else {
                    continue;
                };
                let (stem, ext) = match member.rfind('.') {
                    Some(dot) => member.split_at(dot),
                    None => (member.as_str(), ""),
                };
                let mut n = 1u64;
                while !claims.takes(&path, &t.png) {
                    let Some(next) = entry(m, &format!("{stem}_{n}{ext}")) else {
                        break;
                    };
                    path = next;
                    n = n.saturating_add(1);
                }
                (m, path)
            }
        };
        // Many slots can follow the name of one folder.
        repeats.charge(1, path.len())?;
        if !t.png.is_empty() {
            claims.add(holder, path.clone(), &t.png);
        }
        paths.push((set, slot, path));
    }

    let mut model = model.clone();
    for (set, slot, path) in paths {
        let Some((_, p)) = model.features.material_pbr.get_mut(set) else {
            continue;
        };
        let slots = [
            &mut p.metallic,
            &mut p.roughness,
            &mut p.normal,
            &mut p.occlusion,
        ];
        if let Some(t) = slots.into_iter().nth(slot).and_then(Option::as_mut) {
            t.path = path;
        }
    }
    Ok(Cow::Owned(model))
}

/// The entries of the material folders that hold an image.
#[derive(Default)]
struct Claims<'a> {
    /// The entry as spelled and its image, by the entry in lower case.
    entries: HashMap<String, (String, &'a [u8])>,
    /// By member name and image, the first material to claim an entry that
    /// holds that image, and the entry.
    holders: HashMap<String, HashMap<&'a [u8], (usize, String)>>,
}

impl<'a> Claims<'a> {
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
    fn add(&mut self, material: usize, entry: String, bytes: &'a [u8]) {
        let Some((_, member)) = member_of(&entry) else {
            return;
        };
        let (name, held) = self
            .entries
            .entry(entry.to_ascii_lowercase())
            .or_insert_with(|| (entry.clone(), bytes));
        if *name == entry {
            let held: &'a [u8] = held;
            let member = member.to_string();
            self.holders
                .entry(member)
                .or_default()
                .entry(held)
                .or_insert((material, entry));
        }
    }

    /// Whether `bytes` can be written at `entry`.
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
    fn takes(&self, entry: &str, bytes: &[u8]) -> bool {
        self.entries
            .get(&entry.to_ascii_lowercase())
            .is_none_or(|(name, held)| name == entry && *held == bytes)
    }

    /// A material holding `bytes` under the member name `member`, and its
    /// entry.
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
    fn holder(&self, member: &str, bytes: &[u8]) -> Option<(usize, String)> {
        if bytes.is_empty() {
            return None;
        }
        self.holders.get(member)?.get(bytes).cloned()
    }
}

/// A search along one sequence of entries for the first that takes an image,
/// resumed where the last one stopped. A claim is never withdrawn or changed,
/// so the claimed entries passed over are not looked at again.
#[derive(Default)]
struct Search<'a> {
    /// Every entry before this place is claimed.
    next: usize,
    /// The first of those places to hold each image.
    held: HashMap<&'a [u8], usize>,
}

impl<'a> Search<'a> {
    /// The first place of the sequence `at` whose entry takes `bytes`.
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
    fn first(
        &mut self,
        claims: &Claims<'a>,
        bytes: &[u8],
        at: impl Fn(usize) -> Option<String>,
    ) -> Option<(usize, String)> {
        if let Some(&k) = self.held.get(bytes) {
            return at(k).map(|e| (k, e));
        }
        loop {
            let entry = at(self.next)?;
            let Some((name, held)) = claims.entries.get(&entry.to_ascii_lowercase()) else {
                return Some((self.next, entry));
            };
            let place = self.next;
            self.next = self.next.saturating_add(1);
            if *name == entry {
                self.held.entry(held).or_insert(place);
                if *held == bytes {
                    return Some((place, entry));
                }
            }
        }
    }
}

/// The folder and member of a whole entry name under `materials/`.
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
pub(crate) fn member_of(entry: &str) -> Option<(&str, &str)> {
    entry.strip_prefix("materials/")?.split_once('/')
}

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
pub(crate) fn slots_of(p: &crate::PbrMaterial) -> [Option<&crate::PbrTexture>; 4] {
    [&p.metallic, &p.roughness, &p.normal, &p.occlusion].map(Option::as_ref)
}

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
fn material_name(m: &crate::Material) -> &str {
    let (crate::Material::Solid { name, .. } | crate::Material::Textured { name, .. }) = m;
    name
}

/// No slot takes the entry of another material's preview, unless it holds
/// the preview itself. `model` is validated.
pub(crate) fn validate_slot_previews(model: &RawModel, carried: &Carried) -> Result<(), Error> {
    let folders = crate::archive_build::document_folders(
        &model.materials,
        &model.layers,
        carried,
        &mut FolderNames::default(),
    )
    .0;
    let at_folder: HashMap<&str, usize> = folders
        .iter()
        .enumerate()
        .map(|(i, f)| (f.as_str(), i))
        .collect();
    for (m, p) in &model.features.material_pbr {
        for t in slots_of(p).into_iter().flatten() {
            let entry = slot_entry(&t.path, &folders[*m]);
            let taken = member_of(&entry).is_some_and(|(folder, member)| {
                member.eq_ignore_ascii_case("thumbnail.jpg")
                    && at_folder.get(folder).is_some_and(|&host| {
                        host != *m
                            && !t.png.is_empty()
                            && carried.material_preview(host).is_some_and(|jpeg| {
                                member != "thumbnail.jpg" || jpeg != t.png.as_slice()
                            })
                    })
            });
            if taken {
                return Err(Error::invalid_model(format!(
                    "material {m} has the texture path {:?}, which is another material's preview",
                    t.path
                )));
            }
        }
    }
    Ok(())
}

/// The check of an environment alone, written to `folder`.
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
pub(crate) fn check_environment(e: &crate::Environment, folder: &str) -> Result<(), Error> {
    // The name is written to the XML and to the record; a character
    // the XML cannot carry would leave the environment unfound on read.
    if let Some(c) = e.name.chars().find(|c| !crate::archive_xml::xml_char(*c)) {
        return Err(Error::invalid_model(format!(
            "environment {:?} has a name holding {c:?}, a character XML cannot carry",
            e.name
        )));
    }
    // An empty path names no image, and none is written.
    if !e.image.path.is_empty() {
        if let Some(c) = e
            .image
            .path
            .chars()
            .find(|c| !crate::archive_xml::xml_char(*c))
        {
            return Err(Error::invalid_model(format!(
                "environment {:?} has the image path {:?}, which holds {c:?}, a character XML cannot carry",
                e.name, e.image.path
            )));
        }
        let entry = crate::archive_read_features::environment_image_entry(&e.image.path, folder);
        let own = format!("environments/{folder}/");
        let Some(member) = entry.strip_prefix(&own) else {
            return Err(Error::invalid_model(format!(
                "environment {:?} has the image path {:?}, which is outside its folder",
                e.name, e.image.path
            )));
        };
        if !inside(member) || member.split('/').any(|s| s == ".") {
            return Err(Error::invalid_model(format!(
                "environment {:?} has the image path {:?}, which leaves its folder",
                e.name, e.image.path
            )));
        }
        let member = member.trim_start_matches("./");
        if ["environment.xml", "thumbnail.jpg"]
            .iter()
            .any(|taken| member.eq_ignore_ascii_case(taken))
        {
            return Err(Error::invalid_model(format!(
                "environment {:?} has the image path {:?}, which is another entry of its folder",
                e.name, e.image.path
            )));
        }
    }
    if let Some((k, _)) = e.other_attrs.iter().find(|(k, _)| !is_xml_name(k)) {
        return Err(Error::invalid_model(format!(
            "environment {:?} has the attribute name {k:?}, which is not an XML name",
            e.name
        )));
    }
    if let Some(k) = repeated_key(&e.other_attrs) {
        return Err(Error::invalid_model(format!(
            "environment {:?} has the attribute name {k:?} more than once",
            e.name
        )));
    }
    if let Some((k, _)) = e
        .other_attrs
        .iter()
        .find(|(k, _)| crate::archive_read_features::ENVIRONMENT_ATTRS.contains(&k.as_str()))
    {
        return Err(Error::invalid_model(format!(
            "environment {:?} has the attribute name {k:?}, which names an attribute written from its other fields",
            e.name
        )));
    }
    Ok(())
}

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
fn validate_pbr_environments(model: &RawModel) -> Result<(), Error> {
    let f = &model.features;
    let mut seen = HashSet::new();
    let folders = crate::archive_build::document_folders(
        &model.materials,
        &model.layers,
        &model.carried,
        &mut FolderNames::default(),
    )
    .0;
    // The entries the textured materials write their images to. Member
    // names that differ by case alone are one file to an extractor, so
    // entries are compared in lower case.
    let textures: HashMap<String, (String, Option<&[u8]>)> = model
        .materials
        .iter()
        .zip(&folders)
        .enumerate()
        .filter_map(|(i, (mat, folder))| {
            let file = crate::archive_build::texture_file_name(&model.carried, i, mat, folder)?;
            let entry = format!("materials/{folder}/{file}");
            let image = match mat {
                crate::Material::Textured { image_bytes, .. } => image_bytes.as_deref(),
                crate::Material::Solid { .. } => None,
            };
            Some((entry.to_ascii_lowercase(), (entry, image)))
        })
        .collect();
    let material_folders: HashSet<String> = folders.iter().cloned().collect();
    // The images of every material's slots, by entry.
    let mut images: HashMap<String, (String, &[u8])> = HashMap::new();
    for (m, p) in &f.material_pbr {
        if *m >= model.materials.len() {
            return Err(Error::invalid_model(format!(
                "physically based properties name material {m}"
            )));
        }
        if !seen.insert(*m) {
            return Err(Error::invalid_model(format!(
                "material {m} has more than one set of physically based properties"
            )));
        }
        let Some(folder) = folders.get(*m) else {
            return Err(Error::invalid_model(format!(
                "physically based properties name material {m}"
            )));
        };
        let own = format!("materials/{folder}/");
        for t in [&p.metallic, &p.roughness, &p.normal, &p.occlusion]
            .into_iter()
            .flatten()
        {
            if !inside(&t.path) {
                return Err(Error::invalid_model(format!(
                    "material {m} has the texture path {:?}, which leaves its folder",
                    t.path
                )));
            }
            let entry = slot_entry(&t.path, folder);
            // Another material's image is shared by its whole name; a slot
            // without the image has nothing to put there.
            let shared = !entry.starts_with(&own)
                && !t.png.is_empty()
                && shared_slot(&entry, &material_folders);
            if !shared && !entry.starts_with(&own) {
                return Err(Error::invalid_model(format!(
                    "material {m} has the texture path {:?}, which is outside its folder",
                    t.path
                )));
            }
            let folded = entry.to_ascii_lowercase();
            // A shared member may be a texture's, holding the same image.
            let taken = !t.png.is_empty()
                && textures.get(&folded).is_some_and(|(name, image)| {
                    !(shared && *name == entry && *image == Some(t.png.as_slice()))
                });
            if folded.ends_with("/material.xml") || taken {
                return Err(Error::invalid_model(format!(
                    "material {m} has the texture path {:?}, which is another entry of the archive",
                    t.path
                )));
            }
            if !t.png.is_empty() {
                if let Some((name, other)) = images.insert(folded, (entry.clone(), &t.png)) {
                    if name != entry || other != t.png.as_slice() {
                        return Err(Error::invalid_model(format!(
                            "material {m} has two different images at the texture path {:?}",
                            t.path
                        )));
                    }
                }
            }
        }
        for (k, _) in p.other_material_attrs.iter().chain(&p.other_pbr_attrs) {
            if !is_xml_name(k) {
                return Err(Error::invalid_model(format!(
                    "material {m} has the attribute name {k:?}, which is not an XML name"
                )));
            }
        }
        for list in [&p.other_material_attrs, &p.other_pbr_attrs] {
            if let Some(k) = repeated_key(list) {
                return Err(Error::invalid_model(format!(
                    "material {m} has the attribute name {k:?} more than once"
                )));
            }
        }
        let fixed = p
            .other_material_attrs
            .iter()
            .find(|(k, _)| {
                crate::archive_read_features::MATERIAL_ATTRS.contains(&k.as_str())
                    || k == "xmlns"
                    || k.starts_with("xmlns:")
            })
            .or_else(|| {
                p.other_pbr_attrs
                    .iter()
                    .find(|(k, _)| matches!(k.as_str(), "xScale" | "yScale"))
            });
        if let Some((k, _)) = fixed {
            return Err(Error::invalid_model(format!(
                "material {m} has the attribute name {k:?}, which names an attribute written from its other fields"
            )));
        }
        for t in [&p.metallic, &p.roughness, &p.normal, &p.occlusion]
            .into_iter()
            .flatten()
        {
            if let Some((k, _)) = t
                .other_attrs
                .iter()
                .find(|(k, _)| !is_xml_name(k) || matches!(k.as_str(), "id" | "path" | "file_name"))
            {
                return Err(Error::invalid_model(format!(
                    "material {m} has the texture attribute name {k:?}, which is not an XML name"
                )));
            }
            if let Some(k) = repeated_key(&t.other_attrs) {
                return Err(Error::invalid_model(format!(
                    "material {m} has the texture attribute name {k:?} more than once"
                )));
            }
        }
    }
    let envs = f.environments.len();
    // The folders the environments are written to, as `apply_environments`
    // makes them.
    let mut taken = HashSet::new();
    let env_folders: Vec<String> = f
        .environments
        .iter()
        .map(|e| crate::archive_build::entry_name(&e.name, &mut taken))
        .collect();
    for (e, folder) in f.environments.iter().zip(&env_folders) {
        check_environment(e, folder)?;
    }
    if f.current_environment.is_some_and(|c| c >= envs) {
        return Err(Error::invalid_model(format!(
            "the current environment is out of range, the model has {envs}"
        )));
    }
    let mut seen = HashSet::new();
    for (i, p) in &f.scene_environment {
        if *i >= model.scenes.len() {
            return Err(Error::invalid_model(format!(
                "a page environment names page {i}"
            )));
        }
        if !seen.insert(*i) {
            return Err(Error::invalid_model(format!(
                "page {i} has more than one environment setting"
            )));
        }
        if p.environment.is_some_and(|e| e >= envs) {
            return Err(Error::invalid_model(format!(
                "page {i} names an environment, but the model has {envs}"
            )));
        }
        if !p.saved && (p.environment.is_some() || p.flag_a || p.flag_b) {
            return Err(Error::invalid_model(format!(
                "page {i} does not save the environment property, so it holds no environment or flags"
            )));
        }
    }
    Ok(())
}

/// Whether `k` can be written as an attribute name.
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
fn is_xml_name(k: &str) -> bool {
    let mut c = k.chars();
    c.next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && c.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
}

/// The images of a material's physically based slots, as entries beside
/// its `material.xml`.
pub(crate) fn set_pbr_images(p: &crate::PbrMaterial, folder: &str, doc: &mut ArchiveDocument) {
    for t in [&p.metallic, &p.roughness, &p.normal, &p.occlusion]
        .into_iter()
        .flatten()
    {
        if !t.png.is_empty() {
            doc.set_entry(&slot_entry(&t.path, folder), t.png.clone());
        }
    }
}

/// The environment list and the current environment in the environment
/// section, the environments' archive entries, and the pages' environment
/// ids and flags in the scene records. Nothing happens for a model
/// without environments or page settings.
pub(crate) fn apply_environments(
    model: &RawModel,
    top: &mut Record,
    doc: &mut ArchiveDocument,
    id_of: &mut dyn FnMut(usize) -> u64,
) {
    let f = &model.features;
    let mut env_ids = Vec::with_capacity(f.environments.len());
    if !f.environments.is_empty() {
        let mut taken = HashSet::new();
        let mut items = Vec::with_capacity(f.environments.len());
        let mut pathless = 0;
        for (k, e) in f.environments.iter().enumerate() {
            // The entry of an image is named by its path.
            pathless += usize::from(e.image.path.is_empty() && !e.hdr.is_empty());
            let id = id_of(k);
            env_ids.push(id);
            let folder = entry_name(&e.name, &mut taken);
            // The image, the XML, then the thumbnail
            // (`corpus/2027/g-env.skp`).
            if !e.image.path.is_empty() && !e.hdr.is_empty() {
                let entry =
                    crate::archive_read_features::environment_image_entry(&e.image.path, &folder);
                doc.set_entry(&entry, e.hdr.clone());
            }
            doc.set_entry(
                &crate::archive_read_features::environment_entry(&folder),
                crate::archive_xml::environment_xml(e).into_bytes(),
            );
            let mut item = vec![
                Record::kids(0x05DC, vec![Record::narrow(0x05DE, id)]),
                Record::string(0x7B0D, &e.name),
            ];
            if let Some(jpg) = &e.thumbnail {
                let path = format!("environments/{folder}/thumbnail.jpg");
                doc.set_entry(&path, jpg.clone());
                item.push(Record::kids(0x7B0E, vec![Record::string(0x2134, &path)]));
            }
            items.push(Record::kids(0x7B0C, item));
        }
        if pathless > 0 {
            doc.notes.push(Note::counted(
                NoteKind::ImageWithoutPath,
                pathless,
                format!("{pathless} environment images have no path and are left out"),
            ));
        }
        if let Some(coll) = top.path_mut(&[0x0210, 0x7918]) {
            coll.set(Record::kids(0x7919, items));
            if let Some(&id) = f.current_environment.and_then(|c| env_ids.get(c)) {
                coll.set(Record::narrow(0x791A, id));
            }
        }
    }
    if f.scene_environment.is_empty() {
        return;
    }
    let Some(Body::Kids(scenes)) = top.path_mut(&[0x0207, 0x6D60, 0x6D61]).map(|r| &mut r.body)
    else {
        return;
    };
    let mut scenes: Vec<&mut Record> = scenes.iter_mut().filter(|r| r.tag == 0x7148).collect();
    for (i, p) in &f.scene_environment {
        let Some(scene) = scenes.get_mut(*i) else {
            continue;
        };
        let Some(kids) = scene.children_mut() else {
            continue;
        };
        if let Some(flags) = kids.iter_mut().find(|r| r.tag == 0x715B) {
            flags.set(Record::u8(0x7B0F, p.flag_a as u8));
            flags.set(Record::u8(0x7B10, p.flag_b as u8));
        }
        if let Some(&id) = p.environment.and_then(|e| env_ids.get(e)) {
            let at = kids
                .iter()
                .position(|r| r.tag == 0x715B)
                .unwrap_or(kids.len());
            kids.insert(at, Record::narrow(0x715A, id));
        }
    }
}

/// The layer folders, display names and times a page holds beyond the
/// typed fields (`Features::scene_pages`). `folder_ids` is the id of each
/// layer folder in pre-order.
pub(crate) fn apply_page_extras(model: &RawModel, top: &mut Record, folder_ids: &[u64]) {
    let f = &model.features;
    if f.scene_pages.is_empty() {
        return;
    }
    let Some(Body::Kids(scenes)) = top.path_mut(&[0x0207, 0x6D60, 0x6D61]).map(|r| &mut r.body)
    else {
        return;
    };
    let mut scenes: Vec<&mut Record> = scenes.iter_mut().filter(|r| r.tag == 0x7148).collect();
    for (i, p) in &f.scene_pages {
        let Some(scene) = scenes.get_mut(*i) else {
            continue;
        };
        if !p.hidden_layer_folders.is_empty() {
            let hidden: Vec<u64> = p
                .hidden_layer_folders
                .iter()
                .filter_map(|&k| folder_ids.get(k).copied())
                .collect();
            scene.set(Record::id_list(0x7159, &hidden));
        }
        if let Some(name) = &p.display_name {
            scene.set(Record::string(0x7153, name));
        }
        if let Some(v) = p.transition_s {
            scene.set(Record::f64(0x7154, v));
        }
        if let Some(v) = p.delay_s {
            scene.set(Record::f64(0x7155, v));
        }
    }
}

/// The procedure registry (`0x0215`): one `0x7d82` per kind.
pub(crate) fn procedure_registry(kinds: &[crate::ProcedureKind]) -> Record {
    Record::kids(
        0x0215,
        kinds
            .iter()
            .map(|k| {
                Record::kids(
                    0x7D82,
                    vec![
                        Record::string(0x7D83, &k.name),
                        Record::string(0x7D84, &k.description),
                    ],
                )
            })
            .collect(),
    )
}

/// The `hatchpattern.xml` of `h`: the one element with its attributes in
/// the order SketchUp writes them (`name`, the color, `hasTexture`, the
/// scales, `rotationAngle`, `hasPat`, then `patName` and `patData` with
/// a pattern), and a `textureName` child with a texture.
pub(crate) fn pattern_xml(h: &HatchPattern) -> String {
    let mut a = format!(
        "name=\"{}\" colorRed=\"{}\" colorGreen=\"{}\" colorBlue=\"{}\" hasTexture=\"{}\" xScale=\"{}\" yScale=\"{}\" rotationAngle=\"{}\" hasPat=\"{}\"",
        esc(&h.name),
        h.color[0],
        h.color[1],
        h.color[2],
        h.texture.is_some() as u8,
        h.x_scale,
        h.y_scale,
        h.rotation,
        h.pat_name.is_some() as u8,
    );
    if let Some(p) = &h.pat_name {
        a.push_str(&format!(
            " patName=\"{}\" patData=\"{}\"",
            esc(p),
            base64(&pattern_bytes(&h.lines))
        ));
    }
    let element = match &h.texture {
        Some(t) => format!(
            "  <hp:hatchpattern {a}>\n    <textureName id=\"{}\" path=\"{}\" file_name=\"{}\"/>\n  </hp:hatchpattern>\n",
            t.id,
            esc(&t.path),
            esc(&t.file_name)
        ),
        None => format!("  <hp:hatchpattern {a}/>\n"),
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n<hatchpatternDocument xmlns=\"http://sketchup.com/schemas/sketchup/1.0/hatchpattern\" xmlns:hp=\"http://sketchup.com/schemas/sketchup/1.0/hatchpattern\">\n{element}</hatchpatternDocument>\n"
    )
}

/// The top-level hatch list (`0x0211`) for the model's patterns, `ids`
/// being the id of each, and their archive entries: per pattern the
/// definition (and its texture image) in `hatchpatterns/<folder>/` and the
/// preview in `hatchpatterns/<folder>_1/`. `None` without patterns,
/// unless the list itself holds dictionaries (`n-attr-hatchpatterns`).
///
/// The definition is written at the zlib level of any other `.xml` entry
/// (flags `0x6`), not at the maximum level SketchUp uses for it: the
/// encoder reproduces levels 0 and 1 only, and every level is valid
/// DEFLATE. A pattern without a preview gets no thumbnail record.
pub(crate) fn hatch_list(
    model: &RawModel,
    ids: &[u64],
    doc: &mut ArchiveDocument,
) -> Option<Record> {
    let patterns = &model.features.hatch_patterns;
    if patterns.is_empty()
        && !model
            .dictionaries
            .iter()
            .any(|a| a.owner == crate::Owner::HatchPatterns)
    {
        return None;
    }
    let mut taken = HashSet::new();
    let mut items = Vec::with_capacity(patterns.len());
    for (h, &id) in patterns.iter().zip(ids) {
        let folder = entry_name(&h.name, &mut taken);
        let preview = entry_name(&format!("{folder}_1"), &mut taken);
        if let Some(t) = &h.texture {
            if !t.png.is_empty() {
                let rel = t.path.trim_start_matches("./");
                doc.set_entry(&format!("hatchpatterns/{folder}/{rel}"), t.png.clone());
            }
        }
        doc.set_entry(
            &crate::archive_read_features::xml_entry(&folder),
            pattern_xml(h).into_bytes(),
        );
        let mut item = vec![
            Record::kids(0x05DC, vec![Record::narrow(0x05DE, id)]),
            Record::string(0x7D15, &h.name),
            Record::string(0x7D0B, &h.name),
        ];
        if let Some(jpg) = &h.thumbnail {
            let path = format!("hatchpatterns/{preview}/thumbnail.jpg");
            doc.set_entry(&path, jpg.clone());
            item.push(Record::kids(0x7D10, vec![Record::string(0x2134, &path)]));
        }
        items.push(Record::kids(0x7D0A, item));
    }
    Some(Record::kids(
        0x0211,
        vec![Record::kids(0x7D00, vec![Record::kids(0x7D01, items)])],
    ))
}

/// Insert the hatch list into the top-level record, after the line
/// styles (`0x0208`) and so before the materials, where SketchUp has it.
pub(crate) fn insert_hatch_list(top: &mut Record, list: Record) {
    if let Body::Kids(kids) = &mut top.body {
        let at = kids
            .iter()
            .position(|r| r.tag == 0x0208)
            .map_or(kids.len(), |p| p + 1);
        kids.insert(at, list);
    }
}

/// The `0x7388` record of the rendering options for `h`, placed after the
/// section fill color (`0x7373`) in `options` (`0x733c`).
pub(crate) fn insert_render_hatch(options: &mut Record, h: &RenderHatch) {
    let mut fields = vec![
        Record::leaf(0x7D0C, h.color.to_vec()),
        Record::leaf(0x7D0D, h.texture_slots[0].clone()),
        Record::leaf(0x7D12, h.texture_slots[1].clone()),
        Record::f32(0x7D0E, h.x_scale),
        Record::f32(0x7D0F, h.y_scale),
        Record::f32(0x7D14, h.rotation),
    ];
    if !h.lines.is_empty() {
        fields.push(Record::leaf(0x7D11, pattern_bytes(&h.lines)));
    }
    fields.push(Record::string(0x7D13, &h.pat_name));
    let rec = Record::kids(0x7388, vec![Record::kids(0x7D0A, fields)]);
    if let Body::Kids(kids) = &mut options.body {
        let at = kids
            .iter()
            .position(|r| r.tag == 0x7373)
            .map_or(kids.len(), |p| p + 1);
        kids.insert(at, rec);
    }
}

/// The layer features, applied to the assembled `model.dat`: the line
/// style and page behavior of the layer records, and the layer folders.
/// `layer_ids` holds the id of each written layer and `id_of` gives the
/// id of the folder at a place in the pre-order of the tree. The line style records must already be in `top`. A line style
/// past the stock ones the file holds (a custom style, read past the
/// twelve stock indices) is left out and noted in `notes`.
pub(crate) fn apply_layer_features(
    model: &RawModel,
    top: &mut Record,
    layer_ids: &[u64],
    id_of: &mut dyn FnMut(usize) -> u64,
    notes: &mut Vec<Note>,
) -> Vec<u64> {
    let f = &model.features;
    let mut folder_ids = Vec::new();
    if !f.layer_line_styles.is_empty() || !f.layer_page_behavior.is_empty() {
        let styles: Vec<u64> = top
            .path_mut(&[0x0208, 0x4074, 0x4075])
            .and_then(|l| match &l.body {
                Body::Kids(k) => Some(k),
                _ => None,
            })
            .map(|k| {
                k.iter()
                    .filter(|r| r.tag == 0x4076)
                    .filter_map(|r| match &r.body {
                        Body::Kids(k) => k.iter().find(|r| r.tag == 0x05DC),
                        _ => None,
                    })
                    .filter_map(|e| match &e.body {
                        Body::Kids(k) => k.iter().find(|r| r.tag == 0x05DE)?.uint(),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Some(Body::Kids(layers)) =
            top.path_mut(&[0x01F8, 0x3A98, 0x3A99]).map(|r| &mut r.body)
        {
            let mut layers: Vec<&mut Record> =
                layers.iter_mut().filter(|r| r.tag == 0x3C8C).collect();
            for &(l, b) in &f.layer_page_behavior {
                if let Some(r) = layers.get_mut(l) {
                    r.set(Record::u32(0x3C90, b));
                }
            }
            // A layer whose style is left out keeps the default line style.
            let mut dropped: Vec<(usize, String)> = Vec::new();
            for &(l, s) in &f.layer_line_styles {
                match (layers.get_mut(l), styles.get(s)) {
                    (Some(r), Some(&id)) => {
                        r.set(Record::narrow(0x3C91, id));
                    }
                    _ => dropped.push((
                        l,
                        format!("{:?}", model.layers.get(l).map_or("", |x| x.name.as_str())),
                    )),
                }
            }
            if !dropped.is_empty() {
                let names: Vec<&str> = dropped.iter().map(|(_, n)| n.as_str()).collect();
                let note = Note::new(
                    NoteKind::CustomLayerLineStyle,
                    format!(
                        "the line style of layer(s) {} is not one of the stock styles the file holds: left out, and the layer takes the default line style",
                        names.join(", ")
                    ),
                );
                notes.push(match dropped.as_slice() {
                    [(layer, _)] => note.about(crate::Subject::Owner(crate::OwnerId::Layer(
                        crate::LayerId(*layer as u32),
                    ))),
                    _ => note,
                });
            }
        }
    }
    if !f.layer_folders.is_empty() {
        let list = folder_records(&f.layer_folders, layer_ids, id_of, &mut folder_ids);
        if let Some(root) = top.path_mut(&[0x01F8, 0x3A98, 0x3A9B, 0x3E80]) {
            root.set(Record::kids(0x3E83, list));
        }
    }
    folder_ids
}

/// The folders' records; `ids` collects each folder's id in pre-order, and
/// `id_of` gives the id of the folder at a place in it.
fn folder_records(
    folders: &[LayerFolder],
    layer_ids: &[u64],
    id_of: &mut dyn FnMut(usize) -> u64,
    ids: &mut Vec<u64>,
) -> Vec<Record> {
    folders
        .iter()
        .map(|fo| {
            let id = id_of(ids.len());
            ids.push(id);
            let members: Vec<u64> = fo
                .layers
                .iter()
                .filter_map(|&l| layer_ids.get(l).copied())
                .collect();
            Record::kids(
                0x3E80,
                vec![
                    Record::kids(0x05DC, vec![Record::narrow(0x05DE, id)]),
                    Record::string(0x3E81, &fo.name),
                    Record::kids(0x3E83, folder_records(&fo.folders, layer_ids, id_of, ids)),
                    Record::id_list(0x3E84, &members),
                    Record::u8(0x3E82, fo.hidden as u8),
                    Record::u8(0x3E85, fo.hidden_on_new_pages as u8),
                ],
            )
        })
        .collect()
}

/// The coordinate reference system section (`0x0218`): its record in the
/// order the file has the fields, the records of unknown tags among them
/// by tag.
pub(crate) fn crs_section(c: &Crs) -> Record {
    let mut fields: Vec<(u16, Vec<u8>)> = vec![
        (0x7E91, c.eastings.to_le_bytes().to_vec()),
        (0x7E92, c.northings.to_le_bytes().to_vec()),
        (0x7E93, c.height.to_le_bytes().to_vec()),
        (0x7E94, c.x_axis[0].to_le_bytes().to_vec()),
        (0x7E95, c.x_axis[1].to_le_bytes().to_vec()),
        (0x7E96, c.scale.to_le_bytes().to_vec()),
        (0x7E97, c.name.as_bytes().to_vec()),
    ];
    // An empty string has no record.
    for (t, s) in [
        (0x7E98, &c.description),
        (0x7E9C, &c.map_zone),
        (0x7E99, &c.geodetic_datum),
        (0x7E9A, &c.vertical_datum),
        (0x7E9B, &c.map_projection),
        (0x7E9D, &c.map_unit),
        (0x7E9F, &c.tgl_id),
        (0x7EA0, &c.calibration_file_name),
    ] {
        if !s.is_empty() {
            fields.push((t, s.as_bytes().to_vec()));
        }
    }
    if let Some(m) = c.map_unit_meters {
        fields.push((0x7E9E, m.to_le_bytes().to_vec()));
    }
    for (t, b) in &c.unknown {
        fields.push((*t, b.clone()));
    }
    fields.sort_by_key(|(t, _)| *t);
    Record::kids(
        0x0218,
        vec![Record::kids(
            0x7E90,
            fields
                .into_iter()
                .map(|(t, b)| Record::leaf(t, b))
                .collect(),
        )],
    )
}

/// Whether a material holds what no save of 25 does: the occlusion texture,
/// the inverted roughness map, or a name the reader does not know.
fn newer_than_25(p: &crate::PbrMaterial) -> bool {
    p.roughness_texture_invert
        || p.occlusion.is_some()
        || !p.other_material_attrs.is_empty()
        || !p.other_pbr_attrs.is_empty()
        || !p.other_elements.is_empty()
}

/// The value a style without the setting `id` takes, where it has one.
pub(crate) fn style_constant(id: u32) -> Option<&'static str> {
    crate::archive_xml::STYLE_CONSTANTS
        .iter()
        .chain(&crate::builds::STYLE_CONSTANTS_BEFORE_26)
        .find(|c| c.0 == id)
        .map(|c| c.2)
}

fn is_ambient_occlusion(field: &crate::settings::RoField) -> bool {
    field.name.starts_with("ambient_occlusion")
}

/// Whether the model sets an ambient occlusion setting to other than its
/// default where `row` does not hold it: as a record of the current view or
/// a scene, or as an item of a style.
fn drops_ambient_occlusion(model: &RawModel, row: &crate::builds::Row, own: &FileValues) -> bool {
    let lacks_record = |tag: u16| {
        crate::builds::GATED_RECORDS
            .iter()
            .any(|&(rule, p, t)| (p, t) == (0x733C, tag) && !row.has(rule))
    };
    let set = |ro: &crate::RenderingOptions, lacks: &dyn Fn(u16, u32) -> bool| {
        crate::settings::RO_FIELDS
            .iter()
            .zip(ro.values())
            .filter(|(field, _)| is_ambient_occlusion(field))
            .any(|(field, (_, v))| match (field.item, v) {
                (Some(id), Some(v)) => {
                    lacks(field.tag, id)
                        && style_constant(id)
                            != Some(crate::archive_xml::ro_item(field.kind, v).1.as_str())
                }
                _ => false,
            })
    };
    model
        .rendering
        .iter()
        .chain(model.scenes.iter().filter_map(|s| s.rendering.as_ref()))
        .any(|ro| set(ro, &|tag, _| lacks_record(tag)))
        || model.styles.iter().enumerate().any(|(i, s)| {
            set(&s.settings, &|_, id| {
                row.style_item(id) == Held::No && !own.keeps_style_item(i, id)
            })
        })
}

/// The default section fill style item (7020): the feature note covers it
/// when it is on, and a value of `Some(false)` is what a style without the
/// setting takes.
const DEFAULT_SECTION_FILL_STYLE_ITEM: u32 = 7020;

/// The ids of the style items the model sets to something other than the
/// value a style without the setting takes, which `row` does not hold,
/// ambient occlusion and the default section fill style apart. A style whose
/// items `own` keeps loses none of them.
fn unheld_items(
    model: &RawModel,
    row: &crate::builds::Row,
    own: &FileValues,
) -> std::collections::BTreeSet<u32> {
    let mut out = std::collections::BTreeSet::new();
    let mut ask = |id: u32, text: String| {
        let ambient = crate::settings::RO_FIELDS
            .iter()
            .any(|f| f.item == Some(id) && is_ambient_occlusion(f));
        if !ambient
            && id != DEFAULT_SECTION_FILL_STYLE_ITEM
            && row.style_item(id) == Held::No
            && style_constant(id) != Some(text.as_str())
        {
            out.insert(id);
        }
    };
    // The current view's values are written with its `0x733c` record, so
    // they are lost only with a gated record the row lacks.
    let view_record_lost = |tag: u16| {
        crate::builds::GATED_RECORDS
            .iter()
            .any(|&(rule, p, t)| (p, t) == (0x733C, tag) && !row.has(rule))
    };
    for ro in model.rendering.iter() {
        for (field, (_, v)) in crate::settings::RO_FIELDS.iter().zip(ro.values()) {
            if let (Some(id), Some(v)) = (field.item, v) {
                if view_record_lost(field.tag) {
                    ask(id, crate::archive_xml::ro_item(field.kind, v).1);
                }
            }
        }
    }
    // A style keeps its settings in the style document, which holds the
    // items of the row.
    for (i, style) in model.styles.iter().enumerate() {
        for (field, (_, v)) in (crate::settings::RO_FIELDS.iter()).zip(style.settings.values()) {
            if let (Some(id), Some(v)) = (field.item, v) {
                if !own.keeps_style_item(i, id) {
                    ask(id, crate::archive_xml::ro_item(field.kind, v).1);
                }
            }
        }
        for x in &style.items {
            if !own.keeps_style_item(i, x.id) {
                ask(x.id, crate::archive_xml::value_item(&x.value).1);
            }
        }
    }
    out
}

/// The note of the promo states that are not 0 and are not written: at a
/// target without `pbrPromoState` (`held` false) those of materials and
/// layer colors, and at every target those of layer colors whose layer is
/// no longer as read, which are written 0 where the attribute is held. A
/// material `left_out` picks is left out whole and reported as that.
pub(crate) fn promo_state_note(
    model: &RawModel,
    carried: &Carried,
    held: bool,
    left_out: fn(&crate::PbrMaterial) -> bool,
    target: &str,
) -> Option<Note> {
    let materials = model
        .features
        .material_pbr
        .iter()
        .filter(|(m, p)| !held && *m < model.materials.len() && p.promo_state != 0 && !left_out(p))
        .map(|&(m, _)| crate::OwnerId::Material(crate::MaterialId(m as u32)));
    let layers = model
        .layers
        .iter()
        .enumerate()
        .filter(|&(i, l)| {
            let kept = carried.layer_colour(i, l).filter(|_| !held);
            kept.or_else(|| carried.layer_colour_dropped(i, l))
                .and_then(|c| c.promo)
                .is_some_and(|promo| promo != 0)
        })
        .map(|(i, _)| crate::OwnerId::Layer(crate::LayerId(i as u32)));
    let lost: Vec<crate::OwnerId> = materials.chain(layers).collect();
    let n = lost.len();
    let message = if held {
        format!("{target} is written without the promo state of changed layer colors; {n} left out")
    } else {
        format!(
            "{target} does not hold the promo state of materials and layer colors; {n} left out"
        )
    };
    let note = Note::counted(NoteKind::PbrAttributes, n, message);
    match lost[..] {
        [] => None,
        [owner] => Some(note.about(crate::Subject::Owner(owner))),
        _ => Some(note),
    }
}

/// Whether the build `row` has a place for something of `model`'s content
/// that the build `other` has not: what [`strip_to_row`] leaves out at
/// `other` and, not in the same measure, at `row`. Values the model carries
/// from its file are not content.
pub(crate) fn row_holds_more(
    model: &RawModel,
    row: &crate::builds::Row,
    other: &crate::builds::Row,
) -> bool {
    let own_items = |r: &crate::builds::Row| model.carried.values.style_sets_at(model, r);
    let left_out = |r: &crate::builds::Row| {
        let mut carried = Carried::default();
        carried.values = own_items(r);
        strip_to_row(model, r, false, &mut carried)
            .map(|(_, notes)| notes)
            .unwrap_or_default()
    };
    let at_row = left_out(row);
    let as_much_at_row = |n: &Note| {
        at_row
            .iter()
            .any(|m| m.kind() == n.kind() && m.count() >= n.count())
    };
    // One note names all the style settings, so those are compared by id.
    !left_out(other).iter().all(as_much_at_row)
        || !unheld_items(model, other, &own_items(other)).is_subset(&unheld_items(
            model,
            row,
            &own_items(row),
        ))
}

/// A copy of `model` without what the build `row` does not hold, and a note
/// for each kind of thing left out; `None` when it holds everything. A
/// feature is held from the release of [`Feature::first`](crate::Feature);
/// the dictionaries of hatch patterns, layer folders and environments go
/// with them. The notes name the release of the row, or the revision when
/// the caller asked for a revision, or for none, and the row is the web
/// app's `{26.2.0}` (`by_revision`).
pub(crate) fn strip_to_row(
    model: &RawModel,
    row: &crate::builds::Row,
    by_revision: bool,
    carried: &mut Carried,
) -> Option<(RawModel, Vec<Note>)> {
    use crate::{Feature, Owner};
    carried.drop_for(row);
    let holds = |f: Feature| row.holds(f);
    let mut newer: Vec<Feature> = model
        .features_used()
        .into_iter()
        .filter(|&f| !holds(f))
        // Rows of 25 and before leave it out with the attributes of
        // `newer_than_25`, under its note.
        .filter(|&f| f != Feature::OcclusionMaps || row.major_minor().0 >= 26)
        .collect();
    let renderings = || {
        model
            .rendering
            .iter()
            .chain(model.scenes.iter().filter_map(|s| s.rendering.as_ref()))
    };
    // `Some(false)` is the value every SketchUp 2027 file holds; an older
    // file has no such record, so it goes without a note.
    let fill_style = !holds(Feature::DefaultSectionFillStyle)
        && renderings().any(|r| r.default_section_fill_style.is_some());
    // A style keeps the setting as an item, which a row may hold without
    // holding the display record; `features_used` does not see it.
    let styles_with_fill = || {
        model
            .styles
            .iter()
            .filter(|s| s.settings.default_section_fill_style == Some(true))
    };
    // Nor a scene's: `features_used` counts the view's alone.
    // A named style is written with it off at every row.
    let fill_styles = styles_with_fill().count();
    let on_in_a_display =
        || renderings().any(|r| r.default_section_fill_style == Some(true)) || fill_styles > 0;
    if !holds(Feature::DefaultSectionFillStyle)
        && on_in_a_display()
        && !newer.contains(&Feature::DefaultSectionFillStyle)
    {
        newer.push(Feature::DefaultSectionFillStyle);
        newer.sort_unstable();
    }
    // Rows of 25 and 27 keep the entry of every material. The others drop
    // one that has no content, unless the row holds its promo state. No
    // content, so no note.
    let major = row.major_minor().0;
    let holds_promo = row.since(crate::archive_xml::PBR_SINCE);
    let keeps = |p: &crate::PbrMaterial| p.has_content() || (holds_promo && p.promo_state != 0);
    let plain_pbr =
        !matches!(major, 25 | 27) && model.features.material_pbr.iter().any(|(_, p)| !keeps(p));
    // Before 25 the physically based materials are left out whole, as the
    // feature; an entry that is not one still holds its unknown names.
    let unheld = |p: &crate::PbrMaterial| {
        newer_than_25(p) && (major == 25 || (major < 25 && !p.is_physically_based()))
    };
    let unheld_pbr = model.features.material_pbr.iter().any(|(_, p)| unheld(p));
    let items = unheld_items(model, row, &carried.values);
    let ambient = drops_ambient_occlusion(model, row, &carried.values);
    // A row without `IsLive` leaves it out; only a model that says it is
    // live loses anything by that.
    let live = !row.has(crate::builds::IS_LIVE)
        && model
            .dictionaries
            .iter()
            .filter(|a| a.owner == Owner::Model)
            .flat_map(|a| &a.dictionaries)
            .filter(|d| d.name == "ModelProperties")
            .flat_map(|d| &d.entries)
            .any(|(k, v)| k == "IsLive" && matches!(v, crate::Value::Bool(true)));
    // The list of hatch patterns holds dictionaries of its own, and a file
    // with them holds the list, patterns or none.
    let feature_owned = |o: Owner| match o {
        Owner::HatchPatterns | Owner::HatchPattern(_) => !holds(Feature::HatchPatterns),
        Owner::LayerFolder(_) => !holds(Feature::LayerFolders),
        Owner::Environments => !holds(Feature::Environments),
        _ => false,
    };
    let dictionaries = model
        .dictionaries
        .iter()
        .filter(|a| feature_owned(a.owner))
        .count();
    // A row that holds the setting holds it for the displays only.
    let styles_off = holds(Feature::DefaultSectionFillStyle) && fill_styles > 0;
    if newer.is_empty()
        && !styles_off
        && dictionaries == 0
        && !fill_style
        && !plain_pbr
        && !unheld_pbr
        && items.is_empty()
        && !ambient
        && !live
    {
        return None;
    }
    fn folders(list: &[LayerFolder]) -> usize {
        list.iter().map(|f| 1 + folders(&f.folders)).sum()
    }
    let f = &model.features;
    let count = |x: Feature| -> usize {
        match x {
            Feature::HatchPatterns => f.hatch_patterns.len(),
            Feature::MaterialHatch => f.material_hatch.len(),
            Feature::InstanceHatch => f.instance_hatch.len(),
            Feature::SectionHatch => model
                .geometry
                .iter()
                .flat_map(|r| &r.sections)
                .filter(|s| s.hatch.is_some())
                .count(),
            Feature::LayerFolders => folders(&f.layer_folders),
            Feature::LayerLineStyles => f.layer_line_styles.len(),
            Feature::LayerPageBehavior => f.layer_page_behavior.len(),
            Feature::PbrMaterials => f
                .material_pbr
                .iter()
                .filter(|(_, p)| p.is_physically_based())
                .count(),
            Feature::OcclusionMaps => f
                .material_pbr
                .iter()
                .filter(|(_, p)| p.occlusion.is_some())
                .count(),
            Feature::Environments => f.environments.len().max(1),
            Feature::PageEnvironments => f
                .scene_environment
                .iter()
                .filter(|(_, p)| f.uses_page_environment(p))
                .count(),
            Feature::PageExtras => f.scene_pages.len(),
            Feature::Snaps => f.snaps.len(),
            Feature::Procedures => f.procedures.len(),
            Feature::ProcedureKinds => f.procedure_kinds.len(),
            // The display settings that have it on, else the styles.
            Feature::DefaultSectionFillStyle => match renderings()
                .filter(|r| r.default_section_fill_style == Some(true))
                .count()
            {
                0 => styles_with_fill().count(),
                n => n,
            },
            Feature::RenderHatch
            | Feature::ModifiedStyle
            | Feature::Crs
            | Feature::CurrentStyle => 1,
        }
    };
    let target = if by_revision && row.revision == 17 && row.web {
        "revision 17".to_string()
    } else {
        format!("release 20{}", row.major_minor().0)
    };
    let mut notes: Vec<Note> = newer
        .iter()
        .map(|&x| {
            let lost = count(x);
            Note::counted(
                NoteKind::ReleaseLacksFeature(x),
                lost,
                format!("{target} does not hold {}; {lost} left out", x.describe()),
            )
        })
        .collect();
    if styles_off {
        notes.push(Note::counted(
            NoteKind::StyleDefaultSectionFillStyle,
            fill_styles,
            format!(
                "a named style does not hold {}; {fill_styles} left out",
                Feature::DefaultSectionFillStyle.describe()
            ),
        ));
    }
    if dictionaries > 0 {
        notes.push(Note::counted(NoteKind::FeatureDictionaries, dictionaries, format!(
            "{target} does not hold the dictionaries of hatch patterns, layer folders and environments; {dictionaries} sets left out"
        )));
    }
    if !items.is_empty() {
        let ids: Vec<String> = items.iter().map(u32::to_string).collect();
        notes.push(Note::new(
            NoteKind::StyleSettings,
            format!(
                "{target} does not hold style settings {}; left out",
                ids.join(", ")
            ),
        ));
    }
    if ambient {
        notes.push(Note::new(
            NoteKind::AmbientOcclusionSettings,
            format!("{target} does not hold some ambient occlusion settings; left out"),
        ));
    }
    if live {
        notes.push(Note::new(
            NoteKind::LiveSetting,
            format!("{target} does not hold the live setting of the model (IsLive); left out"),
        ));
    }
    let mut m = model.clone();
    if plain_pbr {
        m.features.material_pbr.retain(|(_, p)| keeps(p));
    }
    if unheld_pbr {
        // What `newer_than_25` names.
        let mut n = 0;
        for (_, p) in &mut m.features.material_pbr {
            if !unheld(p) {
                continue;
            }
            n += 1;
            p.roughness_texture_invert = false;
            // No map is left in use without its texture.
            if p.occlusion.take().is_some() {
                p.enable_occlusion = false;
            }
            p.other_material_attrs.clear();
            p.other_pbr_attrs.clear();
            p.other_elements.clear();
        }
        notes.push(Note::counted(NoteKind::PbrAttributes, n, format!(
            "{target} does not hold some physically based material attributes; {n} materials written without them"
        )));
    }
    for x in newer {
        let f = &mut m.features;
        match x {
            Feature::HatchPatterns => f.hatch_patterns.clear(),
            Feature::MaterialHatch => f.material_hatch.clear(),
            Feature::InstanceHatch => f.instance_hatch.clear(),
            Feature::SectionHatch => {
                for s in m.geometry.iter_mut().flat_map(|r| r.sections.iter_mut()) {
                    s.hatch = None;
                }
            }
            Feature::RenderHatch => {
                f.render_hatch = None;
                carried.drop_render_hatch();
            }
            Feature::LayerFolders => f.layer_folders.clear(),
            Feature::CurrentStyle => f.current_style = None,
            Feature::ModifiedStyle => {
                m.style_modified = false;
                if let Some(c) = &mut f.current_style {
                    c.modified = false;
                }
            }
            Feature::LayerLineStyles => f.layer_line_styles.clear(),
            Feature::LayerPageBehavior => f.layer_page_behavior.clear(),
            Feature::Crs => f.crs = None,
            Feature::PbrMaterials => f
                .material_pbr
                .retain(|(_, p)| !p.is_physically_based() && p.has_content()),
            // No map is left in use without its texture.
            Feature::OcclusionMaps => {
                for (_, p) in &mut f.material_pbr {
                    if p.occlusion.take().is_some() {
                        p.enable_occlusion = false;
                    }
                }
            }
            Feature::Environments => {
                f.environments.clear();
                f.current_environment = None;
            }
            // An entry that is no use keeps its page's mask as read.
            Feature::PageEnvironments => f
                .scene_environment
                .retain(|(_, p)| !model.features.uses_page_environment(p)),
            Feature::PageExtras => f.scene_pages.clear(),
            Feature::Snaps => f.snaps.clear(),
            Feature::Procedures => f.procedures.clear(),
            Feature::ProcedureKinds => f.procedure_kinds.clear(),
            // Below, `Some(false)` included.
            Feature::DefaultSectionFillStyle => {}
        }
    }
    if !holds(Feature::DefaultSectionFillStyle) {
        for r in m
            .rendering
            .iter_mut()
            .chain(m.scenes.iter_mut().filter_map(|s| s.rendering.as_mut()))
        {
            r.default_section_fill_style = None;
        }
        carried.drop_default_section_fill_style();
    }
    m.dictionaries.retain(|a| !feature_owned(a.owner));
    Some((m, notes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Feature, Release};

    /// Stripping the modified style clears the flag the writers read, which
    /// is the model's, with a current-settings record or without. No row of
    /// the table lacks the feature, so one is made up.
    #[test]
    fn stripping_the_modified_style_clears_the_models_flag() {
        let mut row = *crate::Build::of_release(Release::R2021).unwrap().row();
        row.label = "20.0.0";
        assert!(!row.holds(Feature::ModifiedStyle));
        for record in [false, true] {
            let mut model = RawModel {
                style_modified: true,
                ..Default::default()
            };
            if record {
                model.features.current_style = Some(crate::CurrentStyle {
                    name: "A_1".into(),
                    modified: true,
                    ..Default::default()
                });
            }
            let (stripped, _) = strip_to_row(&model, &row, false, &mut Carried::default())
                .expect("something to strip");
            assert!(!stripped.modified_flag(), "record {record}");
        }
    }
}

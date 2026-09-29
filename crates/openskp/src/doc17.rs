//! The 2017 document, tier 1 (`docs/WRITING.md`): a 2017 file kept byte
//! for byte, with same-length in-place edits on the fields whose layout
//! the continuous walk pins exactly — vertex coordinates, instance
//! transforms, the hidden flag of a drawing element, and a solid
//! material's colour and opacity. Every other byte of the file stays;
//! the store map, class tags and back-references are untouched because
//! no record changes size.
//!
//! Authoring a 2017 file from scratch is not supported: the regions the
//! walk does not decode object by object (§4) cannot be regenerated.

use std::collections::{HashMap, HashSet};

use crate::carchive::Slot;
use crate::entity::Entity;
use crate::model::Error;
use crate::Model;

const M_PER_INCH: f64 = 0.0254;

/// Where an entity's editable bytes sit.
#[derive(Debug, Clone, Copy)]
enum Site {
    /// The three coordinates.
    Vertex(usize),
    /// The drawbase (§4q): hidden flag at +2.
    Drawing(usize),
    /// The drawbase and the 13-f64 transform.
    Instance { drawbase: usize, transform: usize },
}

/// A SketchUp 2017 file, byte for byte, with in-place setters.
#[derive(Debug, Clone)]
pub struct Document17 {
    bytes: Vec<u8>,
    /// Entity sites by persistent id.
    sites: HashMap<u32, Site>,
    /// Ids that name more than one entity: a 2017 file can reuse an id
    /// inside definitions (§10.10). Such an id cannot be edited, since
    /// the setters could not tell which entity is meant.
    ambiguous: HashSet<u32>,
    /// Solid materials: name → file offset of the RGBA bytes.
    materials: HashMap<String, usize>,
}

impl Document17 {
    /// Open a 2017 file. Requires the continuous walk (§4s) to read it
    /// exactly; a file it cannot walk is refused, since no field offset
    /// would be trustworthy.
    pub fn open(d: &[u8]) -> Result<Document17, Error> {
        if crate::detect_container(d) != crate::Container::Carchive2017 {
            return Err(Error("not a 2017 .skp container".into()));
        }
        let cw = crate::walk2::walk(d).map_err(|f| {
            Error(format!(
                "the continuous walk cannot read this file ({} at {:#x}: {}); in-place edits need it",
                f.stage, f.at, f.detail
            ))
        })?;
        let mut sites: HashMap<u32, Site> = HashMap::new();
        let mut ambiguous: HashSet<u32> = HashSet::new();
        let mut note = |pid: u32, site: Site| {
            if pid == 0 {
                return;
            }
            if sites.insert(pid, site).is_some() {
                ambiguous.insert(pid);
            }
        };
        for s in &cw.map {
            match s {
                Slot::Object(Entity::Vertex { pid, at, .. }) => note(*pid, Site::Vertex(*at as usize)),
                Slot::Object(Entity::Edge { pid, at, .. })
                | Slot::Object(Entity::Face { pid, at, .. }) => {
                    note(*pid, Site::Drawing(*at as usize))
                }
                Slot::Object(Entity::InstancePlaced {
                    pid,
                    tf_at,
                    drawbase_at,
                    ..
                }) => note(
                    *pid,
                    Site::Instance {
                        drawbase: *drawbase_at,
                        transform: *tf_at,
                    },
                ),
                _ => {}
            }
        }
        let materials = crate::extract::solid_material_sites(d)
            .into_iter()
            .collect();
        Ok(Document17 {
            bytes: d.to_vec(),
            sites,
            ambiguous,
            materials,
        })
    }

    /// [`open`](Self::open) from a path.
    pub fn read(path: impl AsRef<std::path::Path>) -> Result<Document17, Error> {
        let d = std::fs::read(path).map_err(|e| Error(e.to_string()))?;
        Document17::open(&d)
    }

    /// The file's bytes.
    pub fn write(&self) -> Vec<u8> {
        self.bytes.clone()
    }

    pub fn write_to(&self, path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        std::fs::write(path, &self.bytes)
    }

    /// The document as a [`Model`].
    pub fn model(&self) -> Result<Model, Error> {
        Model::parse(&self.bytes)
    }

    fn site(&self, pid: u32) -> Result<Site, Error> {
        if self.ambiguous.contains(&pid) {
            return Err(Error(format!(
                "id {pid} names more than one entity in this file and cannot be edited"
            )));
        }
        self.sites
            .get(&pid)
            .copied()
            .ok_or_else(|| Error(format!("no entity with id {pid} in the document")))
    }

    fn put(&mut self, at: usize, bytes: &[u8]) -> Result<(), Error> {
        let slot = self
            .bytes
            .get_mut(at..at + bytes.len())
            .ok_or_else(|| Error(format!("field at {at:#x} lies outside the file")))?;
        slot.copy_from_slice(bytes);
        Ok(())
    }

    /// Move a vertex to `point_m` (metres).
    pub fn set_vertex(&mut self, pid: u32, point_m: [f64; 3]) -> Result<(), Error> {
        let Site::Vertex(at) = self.site(pid)? else {
            return Err(Error(format!("entity {pid} is not a vertex")));
        };
        let bytes: Vec<u8> = point_m
            .iter()
            .flat_map(|x| (x / M_PER_INCH).to_le_bytes())
            .collect();
        self.put(at, &bytes)
    }

    /// Replace an instance's 13-value transform (§7.3; translation in
    /// inches, as `Instance::transform` carries it).
    pub fn set_transform(&mut self, pid: u32, transform: [f64; 13]) -> Result<(), Error> {
        let Site::Instance { transform: at, .. } = self.site(pid)? else {
            return Err(Error(format!("entity {pid} is not an instance")));
        };
        let bytes: Vec<u8> = transform.iter().flat_map(|x| x.to_le_bytes()).collect();
        self.put(at, &bytes)
    }

    /// Hide or show an edge, face, group or component instance.
    pub fn set_hidden(&mut self, pid: u32, hidden: bool) -> Result<(), Error> {
        let at = match self.site(pid)? {
            Site::Drawing(at) | Site::Instance { drawbase: at, .. } => at,
            Site::Vertex(_) => return Err(Error(format!("entity {pid} is a vertex"))),
        };
        self.put(at + 2, &[hidden as u8])
    }

    /// Set a solid material's colour and opacity (0–1) by name (§8.1):
    /// the RGBA bytes, the opacity value and its use flag.
    pub fn set_material_color(
        &mut self,
        name: &str,
        rgb: [u8; 3],
        opacity: f64,
    ) -> Result<(), Error> {
        if !opacity.is_finite() {
            return Err(Error(format!("opacity {opacity} is not a number")));
        }
        let at = *self
            .materials
            .get(name)
            .ok_or_else(|| Error(format!("no solid material {name:?} in the document")))?;
        let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        self.put(at, &[rgb[0], rgb[1], rgb[2], alpha])?;
        self.put(at + 16, &opacity.clamp(0.0, 1.0).to_le_bytes())?;
        self.put(at + 24, &[(opacity < 1.0) as u8])
    }
}

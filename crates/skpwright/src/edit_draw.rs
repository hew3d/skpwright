//! Adding and changing what a container holds beside its mesh and its
//! placements: construction lines and points, section planes, images and
//! polylines.

use crate::edit::{check_size, gone, image_extension};
use crate::handles::Container;
use crate::tables::Elem;
use crate::twin::Length;
use crate::{
    DefinitionId, DefinitionKind, Entities, EntityId, Error, GeometryRun, Guide, GuideData,
    GuideId, GuidePoint, GuidePointId, HatchPatternId, ImageId, ImagePlacement, LayerId,
    MaterialId, MeshEdge, MeshFace, Model, Owner, OwnerId, Polyline, PolylineId, SectionPlane,
    SectionPlaneId, Transform, METERS_PER_INCH,
};

/// The setters of what every drawn thing has, over `held` and `raw`.
macro_rules! drawn_mut {
    ($view:ident) => {
        impl $view<'_> {
            /// Hide or show it.
            pub fn set_hidden(&mut self, hidden: bool) -> Result<(), Error> {
                if self.held().hidden != hidden {
                    self.raw().hidden = hidden;
                }
                Ok(())
            }

            /// Set whether it casts shadows.
            pub fn set_casts_shadows(&mut self, casts: bool) -> Result<(), Error> {
                if self.held().casts_shadows != casts {
                    self.raw().casts_shadows = casts;
                }
                Ok(())
            }

            /// Set whether it receives shadows.
            pub fn set_receives_shadows(&mut self, receives: bool) -> Result<(), Error> {
                if self.held().receives_shadows != receives {
                    self.raw().receives_shadows = receives;
                }
                Ok(())
            }

            /// Set the layer (tag).
            pub fn set_layer(&mut self, layer: crate::LayerId) -> Result<(), Error> {
                self.model
                    .layer(layer)
                    .ok_or_else(|| crate::edit::gone("layer"))?;
                let was = self.held().layer;
                if self.model.layer_of_slot(was) != layer {
                    let slot = self.model.layer_slot(layer)?;
                    self.raw().layer = slot;
                }
                Ok(())
            }
        }
    };
}
pub(crate) use drawn_mut;

/// `set_material` of a drawn thing whose raw material is a slot, or none.
macro_rules! painted_mut {
    ($view:ident) => {
        impl $view<'_> {
            /// Set the material, or take it off.
            pub fn set_material(
                &mut self,
                material: Option<crate::MaterialId>,
            ) -> Result<(), Error> {
                if let Some(m) = material {
                    self.model
                        .material(m)
                        .ok_or_else(|| crate::edit::gone("material"))?;
                }
                let was = self.held().material.unwrap_or(0);
                if self.model.material_of_slot(was) != material {
                    let slot = material.map(|m| self.model.material_slot(m)).transpose()?;
                    self.raw().material = slot;
                }
                Ok(())
            }
        }
    };
}
pub(crate) use painted_mut;

/// A `…Mut` of an entry of a container's list.
macro_rules! in_run {
    ($(#[$doc:meta])* $view:ident, $id:ident, $get:ident, $get_mut:ident, $data:ty,
     $owner:ident, $($list:ident).+) => {
        $(#[$doc])*
        #[derive(Debug)]
        pub struct $view<'a> {
            model: &'a mut Model,
            run: usize,
            at: usize,
        }

        impl Model {
            #[doc = concat!("The `", stringify!($data), "` of a handle, to change it.")]
            pub fn $get_mut(&mut self, id: $id) -> Option<$view<'_>> {
                self.$get(id)?;
                match self.raw_owner(OwnerId::from(EntityId::from(id)))? {
                    Owner::$owner(run, at) => Some($view {
                        model: self,
                        run,
                        at,
                    }),
                    _ => None,
                }
            }
        }

        impl $view<'_> {
            fn held(&self) -> &$data {
                &self.model.raw.geometry[self.run].$($list).+[self.at]
            }

            fn raw(&mut self) -> &mut $data {
                self.model.changed = true;
                &mut self.model.raw.geometry[self.run].$($list).+[self.at]
            }
        }
    };
}
pub(crate) use in_run;

in_run!(
    /// A guide point, to change it.
    GuidePointMut,
    GuidePointId,
    guide_point,
    guide_point_mut,
    GuidePoint,
    GuidePoint,
    guide_points
);
in_run!(
    /// A section plane, to change it.
    SectionPlaneMut,
    SectionPlaneId,
    section_plane,
    section_plane_mut,
    SectionPlane,
    SectionPlane,
    sections
);
in_run!(
    /// A polyline, to change it.
    PolylineMut,
    PolylineId,
    polyline,
    polyline_mut,
    Polyline,
    Polyline,
    polylines
);
in_run!(
    /// A placed image, to change it.
    ImageMut,
    ImageId,
    image,
    image_mut,
    ImagePlacement,
    Image,
    images
);

drawn_mut!(GuidePointMut);
drawn_mut!(SectionPlaneMut);
drawn_mut!(PolylineMut);
drawn_mut!(ImageMut);
painted_mut!(GuidePointMut);
painted_mut!(SectionPlaneMut);
painted_mut!(PolylineMut);

/// A construction line, to change it.
#[derive(Debug)]
pub struct GuideMut<'a> {
    model: &'a mut Model,
    at: usize,
}

impl Model {
    /// The construction line of a handle, to change it.
    pub fn guide_mut(&mut self, id: GuideId) -> Option<GuideMut<'_>> {
        let at = self.tables.guides.position(id.0)?;
        (at < self.raw.guides.len()).then_some(GuideMut { model: self, at })
    }
}

impl GuideMut<'_> {
    fn held(&self) -> &Guide {
        &self.model.raw.guides[self.at]
    }

    fn raw(&mut self) -> &mut Guide {
        self.model.changed = true;
        &mut self.model.raw.guides[self.at]
    }

    /// Set the point the line runs through, in inches.
    pub fn set_point(&mut self, point: [f64; 3]) -> Result<(), Error> {
        if !self.held().point_in().same_bits(&point) {
            self.raw().set_point_in(point);
        }
        Ok(())
    }

    /// Set the direction.
    pub fn set_direction(&mut self, direction: [f64; 3]) -> Result<(), Error> {
        if !self.held().direction.same_bits(&direction) {
            self.raw().direction = direction;
        }
        Ok(())
    }

    /// Set where the line starts and ends, in inches along its direction.
    pub fn set_bounds(&mut self, bounds: [f64; 2]) -> Result<(), Error> {
        if self.held().bounds.map(f64::to_bits) != bounds.map(f64::to_bits) {
            self.raw().bounds = bounds;
        }
        Ok(())
    }

    /// Set the dash pattern.
    pub fn set_stipple(&mut self, stipple: u16) -> Result<(), Error> {
        if self.held().stipple != stipple {
            self.raw().stipple = stipple;
        }
        Ok(())
    }
}

drawn_mut!(GuideMut);
painted_mut!(GuideMut);

impl GuidePointMut<'_> {
    /// Move the point, in inches; its anchor stays.
    pub fn set_point(&mut self, point: [f64; 3]) -> Result<(), Error> {
        if !self.held().point_in().same_bits(&point) {
            self.raw().set_point_in(point);
        }
        Ok(())
    }

    /// Set where the point was measured from, in inches.
    pub fn set_anchor(&mut self, anchor: [f64; 3]) -> Result<(), Error> {
        if !self.held().anchor_in().same_bits(&anchor) {
            self.raw().set_anchor_in(anchor);
        }
        Ok(())
    }
}

impl SectionPlaneMut<'_> {
    /// Set the plane `[a, b, c, d]`: a unit normal and the offset in
    /// inches.
    pub fn set_plane(&mut self, plane: [f64; 4]) -> Result<(), Error> {
        if self.held().plane.map(f64::to_bits) != plane.map(f64::to_bits) {
            self.raw().plane = plane;
        }
        Ok(())
    }

    /// Set the name, stored as given.
    pub fn set_name(&mut self, name: &str) -> Result<(), Error> {
        if self.held().name != name {
            self.raw().name = name.into();
        }
        Ok(())
    }

    /// Set the symbol shown on the plane.
    pub fn set_symbol(&mut self, symbol: &str) -> Result<(), Error> {
        if self.held().symbol != symbol {
            self.raw().symbol = symbol.into();
        }
        Ok(())
    }

    /// Set or remove the hatch pattern of the cut.
    pub fn set_hatch(&mut self, hatch: Option<HatchPatternId>) -> Result<(), Error> {
        let pattern = self.model.hatch_position(hatch)?;
        let was = self.held().hatch;
        let held = was.and_then(|i| self.model.tables.hatch_patterns.id(i));
        if held.map(HatchPatternId) != hatch {
            self.raw().hatch = pattern;
        }
        Ok(())
    }
}

impl PolylineMut<'_> {
    /// Set the points of the chain, in inches.
    pub fn set_points(&mut self, points: &[[f64; 3]]) -> Result<(), Error> {
        let held = self.held().points_in();
        let same =
            held.len() == points.len() && held.iter().zip(points).all(|(a, b)| a.same_bits(b));
        if !same {
            self.raw().set_points_in(points.to_vec());
        }
        Ok(())
    }
}

impl ImageMut<'_> {
    /// Set where the image is put in the container.
    pub fn set_transform(&mut self, transform: Transform) -> Result<(), Error> {
        if self.held().transform.map(f64::to_bits) != transform.0.map(f64::to_bits) {
            self.raw().transform = transform.0;
        }
        Ok(())
    }
}

impl Model {
    /// The position of a hatch pattern handle, or none.
    pub(crate) fn hatch_position(
        &self,
        hatch: Option<HatchPatternId>,
    ) -> Result<Option<usize>, Error> {
        hatch
            .map(|h| {
                (self.tables.hatch_patterns.position(h.0)).ok_or_else(|| gone("hatch pattern"))
            })
            .transpose()
    }

    /// Refuse the handles of what is not in the model.
    pub(crate) fn check_refs(
        &self,
        layer: Option<LayerId>,
        material: Option<MaterialId>,
    ) -> Result<(), Error> {
        if let Some(l) = layer {
            self.layer(l).ok_or_else(|| gone("layer"))?;
        }
        if let Some(m) = material {
            self.material(m).ok_or_else(|| gone("material"))?;
        }
        Ok(())
    }

    /// The raw slots of a layer and a material that were checked: 0 for
    /// the default layer, `None` for no material.
    pub(crate) fn slots(
        &mut self,
        layer: Option<LayerId>,
        material: Option<MaterialId>,
    ) -> Result<(u16, Option<u16>), Error> {
        let layer = layer.map(|l| self.layer_slot(l)).transpose()?.unwrap_or(0);
        let material = material.map(|m| self.material_slot(m)).transpose()?;
        Ok((layer, material))
    }

    /// The position of the run of a container that exists, made if absent.
    pub(crate) fn run_of_container(&mut self, within: Entities) -> Result<usize, Error> {
        self.check_container(within)?;
        self.ensure_run(within)
    }

    /// Append an entry to a list of a container's run; its handle's parts.
    pub(crate) fn push_element<T>(
        &mut self,
        within: Entities,
        kind: Elem,
        run: usize,
        list: impl FnOnce(&mut GeometryRun) -> &mut Vec<T>,
        entry: T,
    ) -> (Container, u32) {
        let len = self.carry(|m| {
            let list = list(&mut m.raw.geometry[run]);
            list.push(entry);
            list.len() - 1
        });
        self.changed = true;
        let c = Container::of(within);
        (c, self.tables.elements.push(c, kind, len))
    }

    /// Add a construction line through `point` (inches) along `direction`.
    pub fn add_guide(
        &mut self,
        within: Entities,
        point: [f64; 3],
        direction: [f64; 3],
        data: GuideData,
    ) -> Result<GuideId, Error> {
        self.check_refs(data.layer, data.material)?;
        let run = self.run_of_container(within)?;
        let def_index = self.raw.geometry[run].def_index;
        let (layer, material) = self.slots(data.layer, data.material)?;
        let pid = self.next_pid()?;
        let mut guide = Guide {
            def_index,
            direction,
            pid,
            bounds: data.bounds,
            layer,
            material,
            hidden: data.hidden,
            casts_shadows: data.casts_shadows,
            receives_shadows: data.receives_shadows,
            stipple: data.stipple,
            ..Default::default()
        };
        guide.set_point_in(point);
        let at = self.raw.guides.len();
        self.carry(|m| m.raw.guides.push(guide));
        self.changed = true;
        Ok(GuideId(self.tables.guides.insert(at)))
    }

    /// Add a construction point, measured from itself.
    pub fn add_guide_point(
        &mut self,
        within: Entities,
        point: [f64; 3],
    ) -> Result<GuidePointId, Error> {
        let run = self.run_of_container(within)?;
        let mut held = GuidePoint {
            pid: self.next_pid()?,
            ..Default::default()
        };
        held.set_point_in(point);
        held.set_anchor_in(point);
        let (within, n) =
            self.push_element(within, Elem::GuidePoint, run, |r| &mut r.guide_points, held);
        Ok(GuidePointId { within, n })
    }

    /// Add a section plane, a unit normal and an offset in inches, named
    /// `Section n` with the first free `n`.
    pub fn add_section_plane(
        &mut self,
        within: Entities,
        plane: [f64; 4],
    ) -> Result<SectionPlaneId, Error> {
        let run = self.run_of_container(within)?;
        let taken: std::collections::HashSet<&str> = (self.raw.geometry.iter())
            .flat_map(|r| &r.sections)
            .map(|s| s.name.as_str())
            .collect();
        let mut n = 1u64;
        while taken.contains(format!("Section {n}").as_str()) {
            n += 1;
        }
        let name = format!("Section {n}");
        let held = SectionPlane {
            pid: self.next_pid()?,
            plane,
            name,
            ..Default::default()
        };
        let (within, n) =
            self.push_element(within, Elem::SectionPlane, run, |r| &mut r.sections, held);
        Ok(SectionPlaneId { within, n })
    }

    /// Set which section plane of a container cuts its entities.
    pub fn set_active_section_plane(
        &mut self,
        within: Entities,
        plane: Option<SectionPlaneId>,
    ) -> Result<(), Error> {
        if let Entities::Definition(d) = within {
            self.definition(d).ok_or_else(|| gone("definition"))?;
        }
        if let Some(p) = plane {
            self.section_plane(p).ok_or_else(|| gone("section plane"))?;
            if self.entities_of(EntityId::SectionPlane(p)) != Some(within) {
                return Err(Error::invalid_input(
                    "the section plane is in another container".into(),
                ));
            }
        }
        if self.active_section_plane(within) == plane {
            return Ok(());
        }
        let pid = plane
            .map(|p| self.ensure_own_pid(EntityId::SectionPlane(p)))
            .transpose()?;
        if let Some(run) = self.tables.run(within) {
            self.raw.geometry[run].active_section = pid;
            self.changed = true;
        }
        Ok(())
    }

    /// Add a 3D polyline of these points (inches), its own and no
    /// vertices of the mesh.
    pub fn add_polyline(
        &mut self,
        within: Entities,
        points: &[[f64; 3]],
    ) -> Result<PolylineId, Error> {
        let run = self.run_of_container(within)?;
        let mut held = Polyline {
            pid: self.next_pid()?,
            ..Default::default()
        };
        held.set_points_in(points.to_vec());
        let (within, n) =
            self.push_element(within, Elem::Polyline, run, |r| &mut r.polylines, held);
        Ok(PolylineId { within, n })
    }

    /// Place an image of `size` inches: an image definition holding one
    /// face of that size from the origin, painted with a textured material
    /// that holds the image (PNG, JPEG, BMP or TIFF), and one placement of
    /// it. A width or a height that is not finite and above zero is
    /// [`ErrorKind::InvalidInput`](crate::ErrorKind).
    pub fn add_image(
        &mut self,
        within: Entities,
        image: Vec<u8>,
        size: [f64; 2],
        transform: Transform,
    ) -> Result<(DefinitionId, ImageId), Error> {
        image_extension(&image)?;
        check_size(size)?;
        let run = self.run_of_container(within)?;
        // Nothing fails for want of a slot or an id after the definition is
        // made: four vertices, four edges, the face and the placement.
        self.check_material_slot()?;
        self.check_pids(10)?;
        let definition = self.push_definition("", DefinitionKind::Image)?;
        let name = self
            .definition(definition)
            .map_or_else(String::new, |d| d.name().to_owned());
        let material = self.add_textured_material(&name, image, size)?;
        let slot = self.material_slot(material)?;
        let face_run = self.ensure_run(Entities::Definition(definition))?;
        let [w, h] = size;
        let corners = [[0.0, 0.0, 0.0], [w, 0.0, 0.0], [w, h, 0.0], [0.0, h, 0.0]];
        let mut vertex_pids = Vec::new();
        for _ in corners {
            vertex_pids.push(self.next_pid()?);
        }
        let mut edges = Vec::new();
        for k in 0..4 {
            edges.push(MeshEdge {
                pid: self.next_pid()?,
                v0: k,
                v1: (k + 1) % 4,
                ..Default::default()
            });
        }
        let face = MeshFace {
            pid: self.next_pid()?,
            outer: vec![0, 1, 2, 3],
            front_material: Some(slot),
            back_material: Some(slot),
            ..Default::default()
        };
        let mesh = &mut self.raw.geometry[face_run].mesh;
        mesh.vertices = corners.map(|p| p.map(|x| x * METERS_PER_INCH)).to_vec();
        mesh.vertices_in = corners.to_vec();
        mesh.vertex_pids = vertex_pids;
        mesh.edges = edges;
        mesh.faces = vec![face];
        let placement = ImagePlacement {
            pid: self.next_pid()?,
            defref: self.defref_of(definition)?,
            transform: transform.0,
            hidden: false,
            layer: 0,
            casts_shadows: false,
            receives_shadows: true,
        };
        let (within, n) = self.push_element(within, Elem::Image, run, |r| &mut r.images, placement);
        Ok((definition, ImageId { within, n }))
    }
}

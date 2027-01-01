//! Clean-room reader and writer for the SketchUp `.skp` format: releases
//! 3 to 8 and 2013 to 2020 (`{3.x}` to `{20.x}`, the stream container:
//! one MFC `CArchive` object stream) and the container SketchUp 2026 and
//! 2027 save (`{26.x}`, `{27.x}`: a ZIP archive of tagged records; releases
//! 2021 to 2025 use it too). Both containers yield the same [`Model`].
//! Derived solely from observed `.skp` files and
//! their COLLADA exports — no Trimble SDK. It writes both containers:
//! [`Model::to_bytes`] and [`Model::write`] author a file of any release
//! from a model, 2027 by default; the document types edit a file of either
//! container in place. See `docs/SKP_FORMAT.md` for
//! the format and `docs/SDK.md` for how to use this crate.

#![doc(
    html_logo_url = "https://raw.githubusercontent.com/hew3d/skpwright/main/brand/icon.png",
    html_favicon_url = "https://raw.githubusercontent.com/hew3d/skpwright/main/brand/icon-small.png"
)]
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented,
        clippy::unwrap_in_result
    )
)]
// Without the `unstable` feature the tier's items are crate-private and
// some have no caller.
#![cfg_attr(not(feature = "unstable"), allow(dead_code))]

#[macro_use]
mod macros;

mod annotations;
mod archive_build;
mod archive_build_features;
mod archive_catalogue;
mod archive_doc;
mod archive_edit;
mod archive_owners;
mod archive_read;
mod archive_read_features;
mod archive_settings;
mod archive_tree;
mod archive_xml;
mod below;
mod budget;
mod builds;
mod capability;
mod carchive;
mod carried;
mod census;
mod coherent;
mod constants;
mod ctx;
mod deflate;
mod detach;
mod document;
mod edit;
mod edit_annot;
mod edit_attrs;
mod edit_draw;
mod edit_mesh;
mod edit_model;
mod edit_place;
mod edit_scene;
mod entity;
mod entity_order;
mod env;
mod extract;
mod features;
#[doc(hidden)]
pub mod glue;
#[cfg(test)]
mod growth;
mod handle_text;
mod handles;
mod header;
mod history;
mod ids;
mod index;
mod json;
mod json_read;
mod json_refs;
mod json_section;
mod json_shape;
mod json_tables;
mod json_write;
mod matdict;
mod matwalk;
mod mesh;
mod model;
mod nesting;
mod note;
mod pack;
mod patch;
mod placement;
mod public_model;
mod raw_types;
mod release;
mod remove;
mod repeats;
mod resolve;
mod revision;
mod rows;
mod settings;
mod sip;
mod skipped_classes;
mod stream_ar;
mod stream_build;
mod stream_constants;
mod stream_defaults;
mod stream_doc;
mod stream_file;
mod stream_read;
mod stream_settings;
mod tables;
mod twin;
mod undecoded;
mod validate;
mod values;
mod views;
mod views_doc;
mod views_mesh;
mod walk;
mod walk2;
mod weld;
mod write;
mod zip;

// The items below belong to the `unstable` tier: they are reachable inside
// the crate and, with the feature, through [`unstable`].
pub use annotations::{
    Anchor, DimensionData, DimensionRef, GuideData, GuideRef, OtherAnchor, RadialDimensionData,
    RadialDimensionRef, TextData, TextRef,
};
#[allow(unused_imports)]
pub(crate) use archive_doc::ArchiveDocument;
#[allow(unused_imports)]
pub(crate) use archive_tree::{Body, Record};
pub use budget::ReadOptions;
#[allow(unused_imports)]
pub(crate) use builds::Build;
pub use capability::Capability;
#[allow(unused_imports)]
pub(crate) use carchive::{mfc_strlen, Stall};
#[allow(unused_imports)]
pub(crate) use carried::Carried;
#[allow(unused_imports)]
pub(crate) use ctx::Ctx;
pub use ctx::{detect_container, Container};
pub use document::{header_version, inspect, inspect_with, Document, FileInfo};
pub use edit::{LayerFolderMut, LayerMut, MaterialMut};
pub use edit_annot::{DimensionMut, FontMut, RadialDimensionMut, TextMut};
pub use edit_draw::{GuideMut, GuidePointMut, ImageMut, PolylineMut, SectionPlaneMut};
pub use edit_mesh::{EdgeMut, FaceMut};
pub use edit_model::{
    ClassificationMut, EnvironmentMut, HatchPatternMut, ProcedureMut, SnapMut, WatermarkMut,
};
pub use edit_place::{DefinitionMut, InstanceMut};
pub use edit_scene::{SceneMut, StyleMut};
pub use env::WriteEnv;
pub use features::{
    Crs, CurrentStyle, Environment, EnvironmentImage, Feature, HatchLine, HatchPattern,
    HatchTexture, PbrMaterial, PbrTexture, ProcedureKind, RenderHatch,
};
#[allow(unused_imports)]
pub(crate) use features::{Features, LayerFolder, PageEnvironment, Procedure, Snap};
pub use handles::{
    ClassificationId, CurveId, DefinitionId, DimensionId, EdgeId, Entities, EntityId,
    EnvironmentId, FaceId, FontId, GuideId, GuidePointId, HatchPatternId, ImageId, InstanceId,
    LayerFolderId, LayerId, MaterialId, OwnerId, PolylineId, ProcedureId, RadialDimensionId,
    SceneId, SectionPlaneId, SnapId, StyleId, TextId, VertexId, WatermarkId,
};
pub(crate) use ids::ObjectIds;
pub use json::{JsonOptions, Loaded};
pub use mesh::{FaceTexture, Side};
#[allow(unused_imports)]
pub(crate) use mesh::{Mesh, MeshEdge, MeshFace, UvXform};
pub use model::{Error, ErrorKind};
#[allow(unused_imports)]
pub(crate) use model::{Node, RawModel};
pub use note::{CarriedFamily, Note, NoteKind};
pub use placement::{Visit, Walk};
pub use public_model::Model;
#[allow(unused_imports)]
pub(crate) use raw_types::{
    Arc, AttrValue, Attribute, Attributes, Curve, Definition, GeometryRun, Guide, GuidePoint,
    Image, ImageOwn, ImagePlacement, Instance, Layer, Material, PlacedInstance, Polyline,
    SectionPlane, Topology,
};
pub use release::Release;
pub use revision::SaveEntry;
#[allow(unused_imports)]
pub(crate) use revision::{ArchiveTarget, Revision};
pub(crate) use settings::WorkingStyle;
pub use settings::{
    Animation, Behavior, Leader, MatchPhoto, RenderingOptions, SceneProperties, ShadowInfo,
    Strokes, StyleItem, StyleValue, Units, Watermark,
};
#[allow(unused_imports)]
pub(crate) use settings::{Dimension, Font, RadialDimension, Scene, Style, Text};
#[allow(unused_imports)]
pub(crate) use stream_doc::StreamDocument;
pub use validate::{Effect, Finding, FindingKind, Subject};
pub use values::{
    dashed_guid, short_guid, Axes, Camera, Color, CurveArc, DimensionDefaults, TextDefaults,
    Transform, INCHES_PER_METER, METERS_PER_INCH,
};
pub use views::{
    DefinitionRef, ImageRef, InstanceRef, LayerFolderRef, LayerRef, MaterialRef, TextureRef,
};
pub use views_doc::{
    ClassificationRef, EnvironmentRef, FontData, FontRef, GeoLocation, HatchPatternRef, PageExtras,
    ProcedureData, ProcedureRef, ProcedureResult, SceneRef, SnapData, SnapRef, StyleRef,
    WatermarkRef,
};
pub use views_mesh::{
    CurveRef, EdgeRef, FaceRef, GuidePointRef, Loop, PolylineRef, SectionPlaneRef, UvMap, VertexRef,
};
pub use write::{WriteOptions, Written};

#[cfg(feature = "unstable")]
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
pub mod unstable {
    //! Items exempt from the stability promise: they may change or go in
    //! any release. This module exists only with the `unstable` feature.

    pub use crate::archive_doc::ArchiveDocument;
    pub use crate::archive_tree::{Body, Record};
    #[cfg(feature = "mutation")]
    pub use crate::builds::mutation as build_mutation;
    pub use crate::builds::Build;
    pub use crate::carchive::{mfc_strlen, Stall};
    pub use crate::ctx::Ctx;
    pub use crate::json_read::document_with_section;
    pub use crate::json_section::{section_with_other_build_print, section_with_other_format};
    pub use crate::json_tables::json_schema;

    /// The JSON that `tools/skpparse.py` and `tests/oracle.json` are compared
    /// with: the raw model, field by field. It does not load;
    /// [`Model::to_json`](crate::Model::to_json) is the JSON that does.
    pub fn oracle_json(model: &crate::Model) -> String {
        model.oracle_json()
    }
    #[doc(hidden)]
    pub use crate::patch::{patch_constant, read_constant};
    #[cfg(feature = "mutation")]
    pub use crate::release::mutation;
    pub use crate::revision::{ArchiveTarget, Revision};
    pub use crate::stream_doc::StreamDocument;

    pub mod raw {
        //! The structure of a file as the readers give it and the writers
        //! take it: [`RawModel`] and every struct it is made of, with their
        //! public fields, mixed units and file-shaped linkage.

        pub use crate::carried::{Carried, HeldLoops};
        pub use crate::features::{
            Features, LayerFolder, PageEnvironment, PageExtras, Procedure, ProcedureResult, Snap,
        };
        pub use crate::ids::ObjectIds;
        pub use crate::mesh::{Mesh, MeshEdge, MeshFace, UvXform};
        pub use crate::model::{Node, RawModel};
        pub use crate::raw_types::{
            Arc, AttrValue, Attribute, Attributes, Curve, Definition, GeometryRun, Guide,
            GuidePoint, Image, ImageOwn, ImagePlacement, Instance, Layer, Material, PlacedInstance,
            Polyline, SectionPlane, Topology,
        };
        pub use crate::settings::{
            Anchor, Axes, Camera, Dimension, DimensionDefaults, Font, RadialDimension, Scene,
            Style, Text, TextDefaults,
        };
        pub use crate::twin::{ArcTwins, CameraTwins, FogTwins, GuidePointTwins, PointTwins, Twin};
    }

    pub mod undecoded {
        //! The values a file holds that are carried or dropped without
        //! being understood.

        pub use crate::undecoded::Ledger;
    }

    pub mod census {
        //! A file as typed leaves, for comparing what a write kept.

        pub use crate::census::{
            catalogue, leaves, leaves_into, occurrences, parse_with_occurrences, per_occurrence,
            per_occurrence_written, IdMap, Leaf, LeafValue, Occurrence, Replaced, WriteIds, LOCAL,
            SYNTHETIC,
        };
    }

    /// 1 meter in inches: the readers divide most lengths by this. The
    /// stable constants are [`INCHES_PER_METER`](crate::INCHES_PER_METER)
    /// and [`METERS_PER_INCH`](crate::METERS_PER_INCH).
    pub const INCH: f64 = crate::INCH;

    /// Header-only identification: `(version, model_guid)`. Works even
    /// when the container is unreadable past the fixed header. The model
    /// GUID is a per-model identifier the stream container's header
    /// carries (SKP_FORMAT §2); it is `None` for any other container.
    pub fn header_info(d: &[u8]) -> Option<(String, Option<String>)> {
        crate::header_info(d)
    }

    /// The records of a file of either container as text.
    pub fn records(d: &[u8]) -> Result<String, crate::Error> {
        crate::records(d)
    }

    /// [`records`] within the limits of `options`.
    pub fn records_with(d: &[u8], options: &crate::ReadOptions) -> Result<String, crate::Error> {
        crate::records_with(d, options)
    }

    /// The class inventory a stream-container file states up front.
    pub fn inventory(d: &[u8]) -> Result<Vec<(String, u32)>, Stall> {
        crate::inventory(d, &crate::budget::Budget::unlimited())
    }

    /// [`inventory`] within the limits of `options`. A passed limit is a
    /// stall whose `class` is the message naming it.
    pub fn inventory_with(
        d: &[u8],
        options: &crate::ReadOptions,
    ) -> Result<Vec<(String, u32)>, Stall> {
        let budget = options.budget();
        let classes = crate::inventory(d, &budget);
        match budget.check() {
            Ok(()) => classes,
            Err(e) => Err(crate::Stall_new(e.message())),
        }
    }

    /// Whether a stream-container file is in the 8-bit string form
    /// (SKP_FORMAT §2).
    pub fn is_8bit_form(d: &[u8]) -> bool {
        crate::is_8bit_form(d)
    }

    /// What a file costs, for choosing the limits of
    /// [`ReadOptions`](crate::ReadOptions).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[non_exhaustive]
    pub struct Costs {
        /// The work and the memory of reading the file as a model.
        pub read: (u64, u64),
        /// The work of the model's [`validate`](crate::Model::validate).
        pub validate: u64,
        /// The work and the memory of the model's
        /// [`mesh_json`](crate::Model::mesh_json).
        pub mesh: (u64, u64),
    }

    /// Read a file, validate the model and expand its meshes, each with no
    /// limit, and give what each used. For files known to be sound: nothing stops a hostile one.
    pub fn costs(bytes: &[u8]) -> Result<Costs, crate::Error> {
        let budget = crate::budget::Budget::unlimited();
        let raw = crate::RawModel::parse_within(bytes, &budget)?;
        let model = crate::Model::from_read(raw, &crate::ReadOptions::new(), &budget)?;
        let validate = crate::budget::Budget::unlimited();
        model.validate_within(&validate);
        let mesh = crate::budget::Budget::unlimited();
        model.mesh_json_within(&mesh)?;
        Ok(Costs {
            read: budget.used(),
            validate: validate.used().0,
            mesh: mesh.used(),
        })
    }

    /// The candidate geometry runs of a stream-container file.
    pub fn geometry_runs(d: &[u8]) -> Vec<crate::GeometryRun> {
        crate::geometry_runs(d)
    }

    /// [`geometry_runs`] plus every recorded [`crate::Diagnostic`].
    pub fn geometry_runs_with_diagnostics(
        d: &[u8],
    ) -> (Vec<crate::GeometryRun>, Vec<crate::Diagnostic>) {
        crate::geometry_runs_with_diagnostics(d)
    }
}

/// Check a file of either container against everything known of its
/// format: an archive-container file is checked as [`Document::verify`]
/// checks it, a stream-container file of any release from 3 to 2020 by
/// the whole grammar. A file that passes is understood completely. A
/// stream-container file is held to the grammar alone, so one that
/// [`Document::parse`] refuses for its in-place setters can still pass.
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
pub fn verify(d: &[u8]) -> Result<(), Error> {
    verify_with(d, &ReadOptions::new())
}

/// [`verify`] within the limits of `options`. A check that would pass one
/// is an [`ErrorKind::Limit`].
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
pub fn verify_with(d: &[u8], options: &ReadOptions) -> Result<(), Error> {
    let budget = options.budget();
    match detect_container(d) {
        Container::Archive => ArchiveDocument::open_within(d, &budget)?.verify_within(d, &budget),
        Container::Stream => {
            budget.charge(d.len())?;
            stream_doc::verify(d, &budget)
        }
        Container::Unknown => Err(Error::not_sketchup("not a SketchUp .skp file".into())),
    }
}

/// The records of a file of either container as text:
/// [`Document::records`] or [`StreamDocument::records`].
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
pub(crate) fn records(d: &[u8]) -> Result<String, Error> {
    records_with(d, &ReadOptions::new())
}

/// [`records`] within the limits of `options`.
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
pub(crate) fn records_with(d: &[u8], options: &ReadOptions) -> Result<String, Error> {
    let budget = options.budget();
    match detect_container(d) {
        Container::Archive => ArchiveDocument::open_within(d, &budget)?.records_within(&budget),
        Container::Stream => {
            budget.charge(d.len())?;
            stream_doc::records(d, &budget)
        }
        Container::Unknown => Err(Error::not_sketchup("not a SketchUp .skp file".into())),
    }
}

/// A file of either container written anew from its content: every
/// archive entry of an archive-container file encoded again, a stream-container file
/// written from its records. The bytes are the file's own for a file
/// SketchUp saved.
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
pub fn repack(d: &[u8]) -> Result<Vec<u8>, Error> {
    repack_with(d, &ReadOptions::new())
}

/// [`repack`] within the limits of `options`, which the read of the file
/// is charged to. A read that would pass one is an [`ErrorKind::Limit`].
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
pub fn repack_with(d: &[u8], options: &ReadOptions) -> Result<Vec<u8>, Error> {
    let budget = options.budget();
    match detect_container(d) {
        Container::Archive => {
            let mut doc = ArchiveDocument::open_within(d, &budget)?;
            budget.check()?;
            doc.repack();
            doc.write()
        }
        Container::Stream => {
            budget.charge(d.len())?;
            stream_doc::repacked(d, &budget)
        }
        Container::Unknown => Err(Error::not_sketchup("not a SketchUp .skp file".into())),
    }
}

/// Header-only identification: `(version, model_guid)` — works even when the
/// container is unreadable past the fixed header, so tooling can always
/// say WHAT a file is before refusing it. The model GUID is a per-model
/// identifier the stream container's header carries (SKP_FORMAT §2);
/// it is `None` for any other container, whose header has no such field.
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
pub(crate) fn header_info(d: &[u8]) -> Option<(String, Option<String>)> {
    let d = d.get(ctx::last_copy(d)..)?;
    let h = header::parse_header(d)?;
    let guid = (detect_container(d) == Container::Stream).then_some(h.model_guid);
    Some((h.version, guid))
}

/// 1 meter in inches; `.skp` stores coordinates as f64 inches.
pub(crate) const INCH: f64 = 39.37007874015748;

/// What a definition is (§16.5 `0x1583`): a component, a group's
/// anonymous definition, or an imported image's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum DefinitionKind {
    #[default]
    /// A component.
    Component,
    /// A group's anonymous definition.
    Group,
    /// An imported image's definition.
    Image,
}

/// A value of an attribute dictionary (§10.5, §16.8).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(not(feature = "unstable"), non_exhaustive)]
pub enum Value {
    #[default]
    /// No value.
    Nil,
    /// A 32-bit integer.
    Int(i32),
    /// A 32-bit float. No archive record is known for it.
    Float(f32),
    /// A 64-bit float.
    Double(f64),
    /// A boolean.
    Bool(bool),
    /// Seconds since 1970-01-01 UTC (2017 type `0x09`): the time of a
    /// shadow study (`ShadowTime`), its sunrise and its sunset.
    Time(u32),
    /// A string.
    Text(String),
    /// A list of values, which may hold lists. A write refuses a model with
    /// a list nested more than 64 levels below another. Cloning, comparing
    /// or dropping lists built in code and nested thousands of levels deep
    /// can overflow the stack, depending on the size of the thread's stack.
    Array(Vec<Value>),
    /// Eight bytes of a type that is not decoded (2017 type `0x0c`).
    Bytes8([u8; 8]),
    /// A point or a vector (2017 type `0x11`).
    Vector([f64; 3]),
    /// A direction (2017 type `0x12`): the shadow study's `SunDirection`.
    Direction([f64; 3]),
    /// A transform (stream type `0x14`, read from any stream release and
    /// written from release 8; the key
    /// `Transform` of a dictionary `Paste`): 13 doubles in the order
    /// stored, nine row-major matrix values, three of translation and one
    /// scalar. Candidate: seen in one file, whose instance holds an
    /// identity matrix, so the order of the nine and the meaning of the
    /// thirteenth are unverified.
    ///
    /// `unstable::raw::Instance::transform` is another 13-number transform with the
    /// same order (row-major 3x3, translation in inches, then `w`); that
    /// this value is the same transform in the same units is not shown.
    /// The archive container has no known record for it: a write to it, and
    /// a stream write below release 8, leave the transform out (the rest
    /// of an array holding it stays) and count it in the notes. The
    /// 2026 reader gives `Nil` for a record it does not know.
    Transform([f64; 13]),
}

/// The deepest level of [`Dictionary::children`] read and written, counted
/// in dictionaries below those of the owner.
pub(crate) const MAX_NESTING: usize = 16;

/// The deepest nesting of [`Value::Array`] a model is written with, counted
/// in arrays around the innermost one, as [`MAX_NESTING`] counts
/// dictionaries. The readers stop at 8 such levels in a stream file and 32
/// in an archive file, so only a model built in code passes it.
pub(crate) const MAX_ARRAYS: usize = 64;

/// Whether `value` nests arrays in more than `limit` levels, an array of
/// scalars being one level. The stack it needs does not grow with their
/// depth: what recurses over a value is called after this has bounded it.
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
pub(crate) fn arrays_deeper_than(value: &Value, limit: usize) -> bool {
    let Value::Array(items) = value else {
        return false;
    };
    // The elements not yet looked at of each open array.
    let mut open = vec![items.iter()];
    while open.len() <= limit {
        let Some(rest) = open.last_mut() else {
            return false;
        };
        match rest.next() {
            Some(Value::Array(items)) => open.push(items.iter()),
            Some(_) => {}
            None => {
                open.pop();
            }
        }
    }
    true
}

/// How many dictionaries `set` holds, those below them included.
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
pub(crate) fn count_dictionaries(set: &[Dictionary]) -> usize {
    let mut open: Vec<&Dictionary> = set.iter().collect();
    let mut count = 0_usize;
    while let Some(d) = open.pop() {
        count = count.saturating_add(1);
        open.extend(&d.children);
    }
    count
}

/// What a copy cut at [`MAX_NESTING`] leaves out.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Cut {
    /// The dictionaries past the limit.
    pub(crate) dictionaries: usize,
    /// Those of them with a flag other than 0.
    pub(crate) flags: usize,
}

/// A copy of `set` and of the dictionaries below it down to
/// [`MAX_NESTING`], and what lies deeper. The stack it needs does not
/// grow with the depth of `set`, unlike that of `Clone`: the writers take
/// dictionaries through here.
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
pub(crate) fn bounded_dictionaries<'a>(
    set: impl IntoIterator<Item = &'a Dictionary>,
) -> (Vec<Dictionary>, Cut) {
    let shallow = |d: &Dictionary| Dictionary {
        name: d.name.clone(),
        entries: d.entries.clone(),
        flag: d.flag,
        children: Vec::new(),
    };
    let mut cut = Cut::default();
    let mut out = Vec::new();
    for top in set {
        // Each open dictionary: its copy and the children not yet copied.
        let mut open = vec![(shallow(top), top.children.iter())];
        while let Some((_, rest)) = open.last_mut() {
            if let Some(d) = rest.next() {
                // `open` holds one dictionary for each level above `d`.
                if open.len() <= MAX_NESTING {
                    open.push((shallow(d), d.children.iter()));
                } else {
                    let held = count_dictionaries(std::slice::from_ref(d));
                    cut.dictionaries = cut.dictionaries.saturating_add(held);
                    let flags = matdict::flagged(std::iter::once(d));
                    cut.flags = cut.flags.saturating_add(flags);
                }
            } else if let Some((done, _)) = open.pop() {
                match open.last_mut() {
                    Some((up, _)) => up.children.push(done),
                    None => out.push(done),
                }
            }
        }
    }
    (out, cut)
}

/// The note of a writer about dictionaries deeper than [`MAX_NESTING`].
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
pub(crate) fn deep_note(count: usize) -> Note {
    Note::counted(
        NoteKind::NestedDictionariesTooDeep,
        count,
        format!("{count} nested dictionaries more than {MAX_NESTING} levels deep are left out"),
    )
}

/// An attribute dictionary: a named set of keys and values that an
/// object carries, as SketchUp's extensions and dynamic components store
/// their data.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(not(feature = "unstable"), non_exhaustive)]
pub struct Dictionary {
    /// The dictionary's name.
    pub name: String,
    /// The entries in the order the file holds them.
    pub entries: Vec<(String, Value)>,
    /// A 2017 field after the entries, 0 or 1, not decoded; kept for a
    /// round trip.
    pub flag: u32,
    /// The dictionaries this one holds of its own, in stored order.
    ///
    /// The readers and writers stop at 16 levels below an owner's
    /// dictionaries. Cloning, comparing or dropping a tree built in code
    /// and nested thousands of levels deep can overflow the stack,
    /// depending on the size of the thread's stack.
    pub children: Vec<Dictionary>,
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
impl Dictionary {
    /// A dictionary named `name` with no entries and no children.
    pub fn new(name: impl Into<String>) -> Self {
        Dictionary {
            name: name.into(),
            ..Dictionary::default()
        }
    }
}

/// What owns a set of dictionaries: the model or an object of it, named
/// by its place in the model's lists: a position in the file as read, not
/// a handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Owner {
    /// The model itself.
    Model,
    /// Index into `RawModel::definitions`.
    Definition(usize),
    /// Index into `RawModel::materials`.
    Material(usize),
    /// Index into `RawModel::layers`.
    Layer(usize),
    /// Index into `RawModel::geometry`, then into the run's `mesh.faces`.
    Face(usize, usize),
    /// Into the run's `mesh.vertices` (a vertex carries dictionaries when
    /// an extension attaches data to it, as anchors on a surface do).
    Vertex(usize, usize),
    /// Into the run's `mesh.edges`.
    Edge(usize, usize),
    /// Into the run's `curves`.
    Curve(usize, usize),
    /// Into the run's `placed`.
    Instance(usize, usize),
    /// Into the run's `images`.
    Image(usize, usize),
    /// Into the run's `sections`.
    SectionPlane(usize, usize),
    /// Into the run's `guide_points`.
    GuidePoint(usize, usize),
    /// Into the run's `polylines`.
    Polyline(usize, usize),
    /// Index into `RawModel::guides`.
    Guide(usize),
    /// Index into `RawModel::texts`.
    Text(usize),
    /// Index into `RawModel::dimensions`.
    Dimension(usize),
    /// Index into `RawModel::radial_dimensions`.
    RadialDimension(usize),
    /// The document's display settings, `RawModel::rendering` (§10.7): a
    /// renderer keeps its own settings there.
    RenderingOptions,
    /// The document's current style settings (§16.10), kept apart from
    /// the style list.
    CurrentStyle,
    /// The model's axes, `RawModel::axes` (§16.10).
    Axes,
    /// The model's shadow settings, `RawModel::shadows` (§16.10).
    ShadowInfo,
    /// Index into the line styles of the file (§16.10): the twelve stock
    /// styles a written file holds, in their order.
    LineStyle(usize),
    /// Index into `RawModel::scenes`: the scene's own record (§16.10).
    Scene(usize),
    /// Index into `RawModel::scenes`: the scene's copy of the display
    /// settings (§16.10).
    SceneRendering(usize),
    /// A layer folder of `RawModel::features.layer_folders`, by its place
    /// in pre-order (§16.10): a folder before its own folders, the first
    /// top folder being 0.
    LayerFolder(usize),
    /// Index into `RawModel::features.hatch_patterns` (§16.10).
    HatchPattern(usize),
    /// Index into `RawModel::styles`: a style of the list, apart from the
    /// current settings (§16.8).
    Style(usize),
    /// Index into `RawModel::scenes`: the scene's copy of the shadow
    /// settings (§16.8).
    SceneShadowInfo(usize),
    /// Index into `RawModel::scenes`: the scene's copy of the axes (§16.8).
    SceneAxes(usize),
    /// The material list itself (§16.8).
    Materials,
    /// The layer list itself (§16.8).
    Layers,
    /// The definition list itself; the stream container does not hold
    /// its dictionaries (§16.8).
    Definitions,
    /// The scene list itself (§16.8).
    Scenes,
    /// The style list itself (§16.8).
    Styles,
    /// The line-style list itself (§16.8).
    LineStyles,
    /// The hatch-pattern list itself; archive container only (§16.8).
    HatchPatterns,
    /// The environment list itself; archive container only (§16.8).
    Environments,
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
impl Owner {
    /// A settings or list owner: the model's settings and lists rather
    /// than an object of its drawing. The archive container holds all of
    /// them; the stream container holds those its release has a record
    /// for (`Definitions`, `HatchPatterns`, `Environments` and
    /// `HatchPattern` in none).
    pub(crate) fn is_settings(self) -> bool {
        matches!(
            self,
            Owner::CurrentStyle
                | Owner::Axes
                | Owner::ShadowInfo
                | Owner::LineStyle(_)
                | Owner::Scene(_)
                | Owner::SceneRendering(_)
                | Owner::LayerFolder(_)
                | Owner::HatchPattern(_)
                | Owner::Style(_)
                | Owner::SceneShadowInfo(_)
                | Owner::SceneAxes(_)
                | Owner::Materials
                | Owner::Layers
                | Owner::Definitions
                | Owner::Scenes
                | Owner::Styles
                | Owner::LineStyles
                | Owner::HatchPatterns
                | Owner::Environments
        )
    }
}

/// A classification schema stored with the model (§4, §16.1): the
/// SKC archive SketchUp loaded from `source_path`, as the file holds
/// it.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(not(feature = "unstable"), non_exhaustive)]
pub struct Classification {
    /// The classification's name.
    pub name: String,
    /// The path the archive was loaded from, as stored.
    pub source_path: String,
    /// The `.skc` file, a ZIP archive.
    pub data: Vec<u8>,
}

/// A recorded parse anomaly (Phase 0.4). Clean files of releases 2013 to
/// 2020 parse with **zero desync diagnostics** on the continuous walk (every
/// release from 3 is read by the grammar first; `Resync`/`Truncated`/
/// `Skipped` — a standing regression test); `RunFiltered` is also recorded
/// but fires by design on
/// some clean files (thumbnail false-positive runs, dynamic-component
/// fragments), so it is informational, not a desync signal.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Diagnostic {
    /// The walk stalled mid-run and recovered at a later entity header.
    Resync {
        /// Offset where the walk stalled.
        at: usize,
        /// Offset of the entity header it resumed at.
        resumed_at: usize,
        /// The class name recorded with the stall.
        class: String,
    },
    /// The stream ended while a run was still being walked.
    Truncated {
        /// Offset the walk had reached.
        at: usize,
    },
    /// An undecodable-but-delimited class body was skipped (Phase 0.3 rule).
    Skipped {
        /// The class of the skipped body.
        class: String,
        /// Offset of the body.
        at: usize,
        /// Its length in bytes.
        bytes: usize,
    },
    /// A 2026-container attribute value that is, or holds, a value of a type
    /// the reader does not take (`bytes` bytes from `at`) reads as nil; a
    /// 2026 write rebuilt from the model holds nil there.
    /// Informational: the rest of the file is read in place.
    UnreadValue {
        /// Offset of the value's record.
        at: usize,
        /// Its length in bytes.
        bytes: usize,
    },
    /// Attribute dictionaries past the nesting limit, or a stored one
    /// reached a second time, are left out; `level` counts dictionary
    /// levels below those of the owner.
    DictionaryNesting {
        /// What owns the dictionaries.
        owner: Owner,
        /// The level at which reading stopped.
        level: usize,
    },
    /// A candidate run was dropped by the reference filters — recorded, never
    /// silent (Phase 0.4).
    RunFiltered {
        /// Offset where the run starts.
        start: usize,
        /// Why it was dropped.
        reason: RunFilterReason,
    },
    /// No plausible entity-list count u32 preceded this run (Phase 1.1) —
    /// the walk fell back to the gap/stall heuristics for its framing.
    /// Informational: junk candidate runs lack frames by nature.
    HeuristicFraming {
        /// Offset of the run.
        at: usize,
    },
    /// No structural entity-list candidate was found (Phase 1.3: the
    /// definition-list prelude and root-list "IEND" signatures both
    /// missing), so the walk anchored on the densest-cluster heuristic at
    /// this offset. Informational: the fallback is the long-validated
    /// pre-1.3 behavior.
    HeuristicAnchor {
        /// The offset the walk anchored at.
        at: usize,
    },
    /// Instance→definition linkage could not be established structurally
    /// (declared map indexes + name-record bracketing, Phase 1.2) and fell
    /// back to the sorted-defref ↔ file-order zip. Informational: the
    /// fallback is the previously validated behavior, but it is positional,
    /// not structural.
    HeuristicLinkage {
        /// How many definitions were linked by position.
        definitions: usize,
    },
    /// The file was read whole by its grammar (SKP_FORMAT §2–§10): every
    /// record from the header to the last byte, each in the place the
    /// format gives it. Nothing of the model was searched for.
    /// Informational — the path marker of the release 17 reader; a
    /// `ContinuousWalk` with the count of the slots before the model
    /// comes with it.
    WholeFile,
    /// The grammar did not read this release 17 file, for the reason
    /// given — a structure that is not decoded (§15) among them — and
    /// the walk served it. Informational.
    WholeFileRefused {
        /// The reason, as text.
        detail: String,
    },
    /// The CONTINUOUS single-archive walk (SKP_FORMAT §4s) parsed this file:
    /// `base` pre-model slots were calibrated, and the model section walked
    /// with zero desyncs (a continuous attempt either completes exactly or
    /// is abandoned). Informational — the path marker.
    ContinuousWalk {
        /// The number of slots before the model.
        base: usize,
    },
    /// The continuous walk was attempted and died at `at` during `stage`
    /// (anchor/calibration/layer-list/definitions/trailing-defs/root-list/
    /// validation); the byte-scan fallback served the file instead.
    /// Informational: the fallback IS the long-validated behavior.
    ContinuousFallback {
        /// The stage that failed.
        stage: String,
        /// Offset where it failed.
        at: usize,
        /// The reason, as text.
        detail: String,
    },
    /// A pre-model pad slot was bound to a class by its read-site
    /// expectation during the continuous walk (§4s context-directed slot
    /// binding: thumbnail children → CCamera/CDib, entity attribute
    /// pointers → CAttributeContainer, container children →
    /// CAttributeNamed). Informational: calibration evidence, never silent.
    PadSlotBound {
        /// The slot.
        slot: usize,
        /// The class it was bound to.
        class: String,
    },
    /// The §4s material slot arithmetic (first slot = base − (M + D) + 1,
    /// dibs interleaved after their material) disagreed with the observed
    /// face matrefs or the manager's declared count, so face→material
    /// linkage fell back to the documented §4n suffix alignment.
    MaterialLinkFallback {
        /// The manager's declared count of materials, 0 when it was not read.
        declared: usize,
        /// How many materials were read.
        extracted: usize,
    },
    /// `count` shared-texture materials' back-refs (§8.1) could not be
    /// resolved to their owning material's image bytes and keep
    /// `image_bytes: None` — the anchor an owner lookup needs was missing
    /// (the §4n suffix fallback placed no slots, or the file took the
    /// byte-scan fallback, which never establishes the §4s global
    /// anchor) or a specific owner lookup came up empty. Informational: the
    /// loss is recorded on [`Model::diagnostics`], like every other fallback
    /// here, rather than left silent.
    UnresolvedSharedTexture {
        /// How many materials were left without image bytes.
        count: usize,
    },
    /// A 2026-container file whose header revision byte (§16.27) is not
    /// the revision `meta/meta.dat` holds; the model takes the latter.
    /// SketchUp 2027 opens such a file (`corpus/2027/rev-hdr-99.skp`).
    /// Informational.
    RevisionMismatch {
        /// The revision `meta/meta.dat` holds.
        meta: u16,
        /// The header's revision byte.
        header: u8,
    },
    /// A 2026-container file of a revision newer than any this crate
    /// knows (§16.27): read as `read_as`, the newest known. The record
    /// tree describes itself, so the records of the newer revision that
    /// the reader does not know are skipped: `unknown_records` of them,
    /// counted where the reader checks for unknown tags. Informational.
    NewerRevision {
        /// The file's revision.
        revision: u16,
        /// The revision it was read as.
        read_as: u16,
        /// How many records were skipped.
        unknown_records: usize,
    },
    /// `meta/meta.dat` of a 2026-container file is absent, damaged or
    /// lacks a record the reader takes the revision or the save history
    /// from (the revision then falls back to the header byte, the history
    /// to what could be read). One diagnostic per problem. Informational:
    /// the model's content is not affected.
    MalformedMeta {
        /// The problem, as text.
        detail: String,
    },
    /// A stream-container file holds `len` bytes after its last record,
    /// from offset `at`, and ends on a 4096-byte boundary: the remnant of
    /// a longer earlier save (candidate, §2). They are not part of the
    /// model; the file writes back with them. Informational.
    SlackAfterLastRecord {
        /// Offset of the first byte after the last record.
        at: usize,
        /// How many bytes follow it.
        len: usize,
    },
    /// A file in the 8-bit string form (§2) holds `bytes` bytes of 0x80
    /// and above in its strings, the first at `at`: their code page is
    /// unknown. They are kept as read and written back as they are.
    /// Informational.
    UnknownCodePage {
        /// Offset of the first such byte.
        at: usize,
        /// How many such bytes the strings hold.
        bytes: usize,
    },
    /// `count` values of the class `class` differ from what SketchUp is
    /// seen to write and no setting holds them; they are kept, and a write
    /// gives them back while their owner is as read. `class` is the ledger's
    /// row name; `at` is the offset of the first in `model.dat` or the
    /// stream, 0 for one of `meta.dat` or an XML document. Informational.
    UnusualValue {
        /// The ledger's row name.
        class: String,
        /// Offset of the first occurrence.
        at: usize,
        /// How many values.
        count: usize,
    },
    /// A 2026-container file is two whole files back to back: the last is
    /// read, and the `len` bytes of the earlier one are ignored (candidate).
    /// Writing the model, or copying the file, gives the last one alone.
    /// Informational.
    EarlierCopy {
        /// The length of the earlier copy, in bytes.
        len: usize,
    },
}

/// What a writer says of a file that held [`Diagnostic::EarlierCopy`].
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
pub(crate) fn earlier_copy_note(len: usize) -> Note {
    Note::new(
        NoteKind::EarlierCopy,
        format!(
            "the file holds an earlier copy of itself ({len} bytes), which is ignored; \
             only the last copy is written, not the input byte for byte"
        ),
    )
}

/// Why a candidate run was filtered out of `geometry_runs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunFilterReason {
    /// No vertices and no edges — a thumbnail/scan false positive.
    Degenerate,
    /// Back-reference resolution below the 75% confidence floor.
    LowConfidence {
        /// Back-references that resolved.
        satisfied: usize,
        /// Back-references checked.
        constraints: usize,
    },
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
impl Diagnostic {
    /// Desync diagnostics indicate the walker lost and re-found (or lost and
    /// gave up on) the stream — never expected on a clean file of releases
    /// 2013 to 2020.
    pub fn is_desync(&self) -> bool {
        !matches!(
            self,
            Diagnostic::RunFiltered { .. }
                | Diagnostic::HeuristicFraming { .. }
                | Diagnostic::HeuristicLinkage { .. }
                | Diagnostic::HeuristicAnchor { .. }
                | Diagnostic::WholeFile
                | Diagnostic::WholeFileRefused { .. }
                | Diagnostic::ContinuousWalk { .. }
                | Diagnostic::ContinuousFallback { .. }
                | Diagnostic::PadSlotBound { .. }
                | Diagnostic::MaterialLinkFallback { .. }
                | Diagnostic::UnresolvedSharedTexture { .. }
                | Diagnostic::RevisionMismatch { .. }
                | Diagnostic::NewerRevision { .. }
                | Diagnostic::MalformedMeta { .. }
                | Diagnostic::SlackAfterLastRecord { .. }
                | Diagnostic::UnknownCodePage { .. }
                | Diagnostic::UnreadValue { .. }
                | Diagnostic::EarlierCopy { .. }
                | Diagnostic::UnusualValue { .. }
        )
    }
}

/// A stream face at the offset `at` that is left out: it has no loop, or one
/// of fewer than three uses that do not close (§6.3). Its length is not known.
pub(crate) fn skipped_face(at: usize) -> Diagnostic {
    Diagnostic::Skipped {
        class: "face".into(),
        at,
        bytes: 0,
    }
}

/// Whether the file is in the 8-bit string form (§2).
#[doc(hidden)]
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
pub(crate) fn is_8bit_form(d: &[u8]) -> bool {
    header::is_8bit(d)
}

/// Walk and resolve every user-geometry run, applying the reference parser's
/// filters (drop degenerate + low-confidence runs). The byte scan knows
/// only the UTF-16 string form: a file in the 8-bit form (§2) gives no
/// runs (see [`geometry_runs_with_diagnostics`]).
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
pub(crate) fn geometry_runs(d: &[u8]) -> Vec<GeometryRun> {
    geometry_runs_with_diagnostics(d).0
}

/// [`geometry_runs`] plus every recorded [`Diagnostic`] (Phase 0.4): per-run
/// resync/truncation/skip events and the run-filter decisions.
///
/// A file in the 8-bit string form (§2) is not scanned, since the scan
/// knows only the UTF-16 form: the result is empty, with one
/// [`Diagnostic::WholeFileRefused`] that says so.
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
pub(crate) fn geometry_runs_with_diagnostics(d: &[u8]) -> (Vec<GeometryRun>, Vec<Diagnostic>) {
    geometry_runs_within(d, &budget::Budget::unlimited())
}

/// [`geometry_runs_with_diagnostics`], charged to `budget`: the runs read
/// so far where it is spent.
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
pub(crate) fn geometry_runs_within(
    d: &[u8],
    budget: &budget::Budget,
) -> (Vec<GeometryRun>, Vec<Diagnostic>) {
    let mut out = Vec::new();
    let mut diagnostics = Vec::new();
    if header::is_8bit(d) {
        diagnostics.push(Diagnostic::WholeFileRefused {
            detail: "a file in the 8-bit string form (§2) is read by the grammar only; \
                     the byte scan finds no runs in it"
                .into(),
        });
        return (out, diagnostics);
    }
    for mut run in walk::walk_definitions(d, budget) {
        // The slots are counted by class and looked through for instances;
        // a run gives one row, or one note that it was left out.
        let placed = |s: &&carchive::Slot| {
            matches!(
                s,
                carchive::Slot::Object(entity::Entity::InstancePlaced { .. })
            )
        };
        let row = size_of::<GeometryRun>().saturating_add(size_of::<Diagnostic>());
        let paid = budget
            .charge(run.map.len().saturating_mul(2))
            .and_then(|()| budget.reserve(row))
            .and_then(|()| {
                // The row of an instance and the digits of its GUID.
                let n = run.map.iter().filter(placed).count();
                budget.reserve(n.saturating_mul(size_of::<PlacedInstance>().saturating_add(32)))
            })
            .and_then(|()| budget.reserve_of::<Diagnostic>(run.diagnostics.len()));
        if paid.is_err() {
            break;
        }
        // A run the filters DROP was a false-positive candidate (the scan
        // over-generates by design — thumbnails, dynamic-component
        // fragments); its internal stall/resync churn is noise about
        // non-geometry bytes, so only the RunFiltered record survives.
        // Desync diagnostics are surfaced from runs that pass the filters —
        // there they describe real geometry the walk lost and re-found.
        let (vertices, edges) = (run.count("CVertex"), run.count("CEdge"));
        if vertices == 0 && edges == 0 {
            diagnostics.push(Diagnostic::RunFiltered {
                start: run.start,
                reason: RunFilterReason::Degenerate,
            });
            continue;
        }
        let res = resolve::resolve(&run.map, &run.objs, budget);
        let (sat, con) = (res.satisfied, res.constraints);
        // Phase 0.6: with the template-pid filter gone, thumbnail-PNG bytes
        // can fake a list prelude and yield a tiny UNFRAMED run whose
        // handful of "objects" carry zero back-ref constraints — nothing
        // vouches for it. Real runs are framed (or, like attributes.skp's
        // fragments, carry constraints).
        let held = vertices
            .saturating_add(edges)
            .saturating_add(run.count("CFace"));
        if run.frame.is_none() && con == 0 && held < 4 {
            diagnostics.push(Diagnostic::RunFiltered {
                start: run.start,
                reason: RunFilterReason::Degenerate,
            });
            continue;
        }
        if con > 0 && (sat as f64) < 0.75 * con as f64 {
            diagnostics.push(Diagnostic::RunFiltered {
                start: run.start,
                reason: RunFilterReason::LowConfidence {
                    satisfied: sat,
                    constraints: con,
                },
            });
            continue;
        }
        diagnostics.append(&mut run.diagnostics);
        let (mesh, slots) = mesh::build(&run.map, res.base, budget);
        diagnostics.extend(slots.skipped_faces.into_iter().map(skipped_face));
        out.push(GeometryRun {
            start: run.start,
            end: run.end,
            top_level: run.objs.len(),
            frame: run.frame,
            def_index: run.def_index,
            topology: Topology {
                vertices,
                edges,
                faces: run.count("CFace"),
                loops: run.count("CLoop"),
                edge_uses: run.count("CEdgeUse"),
                curves: run.count("CCurve").saturating_add(run.count("CArcCurve")),
                dimensions: run.count("CDimensionLinear"),
                texts: run.count("CText"),
                section_planes: run.count("CSectionPlane"),
                images_placed: run.count("CImage"),
                construction_points: run.count("CConstructionPoint"),
                radial_dimensions: run.count("CDimensionRadial"),
                polylines: run.count("CPolyline3d"),
            },
            resolved: (sat, con),
            mesh,
            placed: run
                .map
                .iter()
                .filter_map(|s| match s {
                    carchive::Slot::Object(entity::Entity::InstancePlaced {
                        pid,
                        defref,
                        transform,
                        material,
                        hidden,
                        layer,
                        is_group,
                        more,
                        ..
                    }) => Some(PlacedInstance {
                        pid: *pid,
                        slot: None,
                        defref: *defref,
                        transform: **transform,
                        material: *material,
                        hidden: *hidden,
                        layer: *layer,
                        is_group: *is_group,
                        guid: more.guid.iter().map(|x| format!("{x:02x}")).collect(),
                        casts_shadows: more.casts_shadows,
                        receives_shadows: more.receives_shadows,
                        locked: more.locked,
                    }),
                    _ => None,
                })
                .collect(),
            curve_members: Vec::new(), // byte-scan fallback never decodes CCurve
            sections: Vec::new(),
            curves: Vec::new(),
            guide_points: Vec::new(),
            polylines: Vec::new(),
            images: Vec::new(),
            active_section: None,
            relationships: vec![],
            container_flags: None,
        });
    }
    (out, diagnostics)
}

/// Enumerate every class in a file via its `CVersionMap`: `(classname, schema)`.
/// Works on any file (the version map is written up front).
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
pub(crate) fn inventory(d: &[u8], budget: &budget::Budget) -> Result<Vec<(String, u32)>, Stall> {
    let start = header::object_stream_start(d).ok_or_else(|| Stall_new("<no header>"))?;
    let mut ar = carchive::CArchive::new(d, start, budget);
    let vm = ar.read_object()?;
    if let carchive::Child::Obj(idx) = vm {
        if let Some(carchive::Slot::Object(entity::Entity::VersionMap { entries })) =
            ar.map.get_mut(idx)
        {
            return Ok(std::mem::take(entries));
        }
    }
    Err(Stall_new("<no version map>"))
}

#[allow(non_snake_case)]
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
fn Stall_new(msg: &str) -> Stall {
    Stall {
        class: msg.to_string(),
        pos: 0,
        mapindex: 0,
        expected: None,
    }
}

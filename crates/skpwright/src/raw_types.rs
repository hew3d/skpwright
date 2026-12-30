//! The structs of the file as read, which [`RawModel`](crate::RawModel)
//! is made of: public under `unstable::raw` only.

use crate::settings::Camera;
use crate::stream_build::{inch, inch_v};
use crate::twin::{ArcTwins, GuidePointTwins, Length, PointTwins, Twin};
use crate::{Behavior, DefinitionKind, Dictionary, Mesh, Owner, INCH, METERS_PER_INCH};

/// A component or group definition: `{ name, guid }`.
#[derive(Debug, Clone, PartialEq)]
pub struct Definition {
    pub name: String,
    pub guid: String,
    pub kind: DefinitionKind,
    pub description: String,
    /// The library path the definition was loaded from (empty when none).
    pub source_path: String,
    /// Component behavior (§7.1, §16.5).
    pub behavior: Behavior,
    /// UNIX time of the definition's last edit; 0 when the reader could
    /// not see it.
    pub timestamp: u32,
    /// The key instance def-refs carry: on the stream container's
    /// continuous walk the definition object's GLOBAL archive map slot
    /// (SKP_FORMAT §4s); on the 2026 path the definition's entity-container
    /// persistent id (§16.5). `None` on the byte-scan fallback (which links
    /// positionally through `RawModel::definition_links` instead).
    pub map_index: Option<usize>,
    /// The definition's preview image, a PNG or a JPEG, as the file
    /// holds it; a group's definition has none.
    pub thumbnail: Option<Vec<u8>>,
    /// The camera the preview was rendered with.
    pub thumbnail_camera: Option<Camera>,
    /// A point a stream-container file stores with a definition (§7.1), meters:
    /// zero in most files, and not the component's axes origin (Change
    /// Axes leaves it); its meaning is not decoded. An archive-container file has no
    /// place for it.
    pub point_m: [f64; 3],
    /// The inches of `point_m` as read, or as a caller set them.
    pub twin: Twin<[f64; 3]>,
    /// A flag both containers store with a definition (§7.1, `0x1582`),
    /// set on some definitions and clear on others; its meaning is not
    /// decoded, and a new definition takes it set.
    pub flag: bool,
}

impl Default for Definition {
    /// A new definition: a component with the flag set, as the writers
    /// wrote every definition before the flag was carried.
    fn default() -> Definition {
        Definition {
            name: String::new(),
            guid: String::new(),
            kind: DefinitionKind::Component,
            description: String::new(),
            source_path: String::new(),
            behavior: Behavior::default(),
            timestamp: 0,
            map_index: None,
            thumbnail: None,
            thumbnail_camera: None,
            flag: true,
            point_m: [0.0; 3],
            twin: Twin::default(),
        }
    }
}

impl Definition {
    /// The stored point in inches: as set, else converted from the meters.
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
    pub(crate) fn point_in(&self) -> [f64; 3] {
        self.twin.inches_of(self.point_m, inch)
    }

    unstable_pub! {
        /// Set the point in inches; a writer stores exactly these.
        fn set_point_in(&mut self, inches: [f64; 3]) {
            self.point_m = inches.convert(|x| x / INCH);
            self.twin = Twin::new(inches, self.point_m);
        }
    }
}

/// A placed component/group instance.
#[derive(Debug, Clone, PartialEq)]
pub struct Instance {
    /// Persistent id of the placing object — the identity a scene's
    /// `hidden_entities` names; 0 on the byte-scan fallback.
    pub pid: u32,
    /// Name of the definition this instance places (if resolvable).
    pub definition: Option<String>,
    /// The referenced definition's declared map index (§4h; on the
    /// continuous path the definition object's GLOBAL map slot, §4s —
    /// u32: big maps pass 0x7FFF slots via the MFC big-tag escape, §4t).
    pub defref: u32,
    /// File offset of the instance's transform block — used to tell
    /// top-level instances (scene roots) from in-definition children.
    pub offset: usize,
    /// Translation in meters (row 9..11 of the transform, ÷ INCH).
    pub translation_m: [f64; 3],
    /// Full 13-f64 transform: 3×3 row-major rotation/scale + translation + w.
    pub transform: [f64; 13],
    /// Drawbase matref (§4q) — material painted on the instance, inherited
    /// by default-material faces below it. `None` on the byte-scan path
    /// (the byte-scan fallback's transform-anchored scan never sees the
    /// drawbase).
    pub material: Option<u16>,
    /// The instance's own name ("Slab", "Front Wall", …). `None` on the
    /// byte-scan fallback, which cannot see it.
    pub name: Option<String>,
    /// `Some(true)` = a `CGroup`, `Some(false)` = a `CComponentInstance`
    /// (§4s: identical layouts, distinct classes). `None` on the
    /// byte-scan fallback, which cannot tell them apart.
    pub is_group: Option<bool>,
    /// §4q drawbase hidden flag; `None` on the byte-scan fallback.
    pub hidden: Option<bool>,
    /// §4q drawbase layer slot; `None` on the byte-scan fallback.
    pub layer: Option<u16>,
    /// The placing object's GLOBAL map slot (§4s) on the stream container's
    /// continuous walk; `None` on the byte-scan fallback and on archive-container files,
    /// which have no store map.
    pub slot: Option<usize>,
    /// The placement's own 16-byte GUID, hex; empty when unknown.
    pub guid: String,
    /// Whether the placement casts and receives shadows, and whether it
    /// is locked (§5.2, §16.4); `None` on the byte-scan fallback.
    pub casts_shadows: Option<bool>,
    pub receives_shadows: Option<bool>,
    pub locked: Option<bool>,
}

/// A material. `.skp` distinguishes solid from textured by on-disk shape.
#[derive(Debug, Clone, PartialEq)]
pub enum Material {
    Solid {
        name: String,
        rgba: [u8; 4],
        /// Effective opacity 0..1 (§8.1): one minus the stored
        /// transparency when its flag is set, else 1.0.
        opacity: f64,
        /// The colorize type (§8.1, `colorizeType`): 0 on every authored
        /// material, 1 on some library glass.
        colorize_type: u32,
    },
    Textured {
        name: String,
        texture: Option<String>,
        applied_size_in: Option<(f64, f64)>,
        /// JPEG quality setting, 0–100 (§8.1, §16.6); `None` on PNG
        /// textures and when the container does not carry it.
        jpeg_quality: Option<u32>,
        /// The material's embedded image, byte-for-byte (Phase 3.5): the
        /// inline CDib payload (PNG or JPEG).
        image_bytes: Option<Vec<u8>>,
        /// The image's average color, or the tint of a colorized texture:
        /// the RGBA right after the texture filename in a stream file
        /// (§8.1); in a 2021+ file `avgColor`, or for a colorized texture
        /// `colorRed/Green/Blue`. API-level only, like `image_bytes` (the
        /// frozen-oracle JSON predates it).
        avg_rgba: Option<[u8; 4]>,
        /// The texture is colorized (material type 2, §8.1): it is drawn
        /// tinted with `avg_rgba`, which then differs from the image's
        /// own average.
        colorized: bool,
        /// The second color of the material. For a texture that is not
        /// colorized it is `colorRed/Green/Blue` of a 2021+ file, which can
        /// differ from the image's average by rounding; SketchUp reports
        /// the average as the material's color, and so does
        /// [`MaterialRef::color`](crate::MaterialRef::color). For a colorized one it is the average color of the
        /// image itself (`avgColor`); a release-2017 file has no place for
        /// that beside a tint: it holds the tint in both of its colors
        /// (§8.1) and reads back with the tint here. A 2021+ document
        /// without the color attributes states no color: the material's
        /// color reads `None` here, and the tint of a colorized one reads
        /// `None` in `avg_rgba`.
        texture_avg_rgba: Option<[u8; 4]>,
        /// The colorize type (§8.1, `colorizeType`).
        colorize_type: u32,
        /// Effective opacity 0..1, as for solids: one minus the stored
        /// transparency when the use-transparency flag byte is set, else
        /// 1.0 (house.skp's "[Translucent Glass Tinted]" stores 0.52
        /// flag-on and reads 0.48). API-level only, like `image_bytes`.
        opacity: f64,
    },
}

/// A model layer: name, visibility, and display color.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub rgba: [u8; 4],
}

/// A section plane (`CSectionPlane`, §10.3) as placed in its owning
/// entity list, in that list's LOCAL frame (the model's for the root run,
/// the definition's for a definition run): the stored `[A, B, C, D]` with
/// the unit normal `(A, B, C)` and the offset `D` in inches, so a point
/// `p` (inches) lies on the plane when `A·x + B·y + C·z + D = 0`.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionPlane {
    /// Persistent id — the identity a scene's `active_section_planes`
    /// names.
    pub pid: u32,
    pub plane: [f64; 4],
    pub hidden: bool,
    /// Name and symbol (§16.4; stream releases 2018 and later, §14); empty
    /// for an earlier stream release and on the continuous walk, which does
    /// not decode them.
    pub name: String,
    pub symbol: String,
    /// The layer's archive slot (0 = the default layer); link via
    /// `RawModel::layer_of`.
    pub layer: u16,
    /// The material's archive slot; link via `RawModel::material_of`.
    pub material: Option<u16>,
    /// Whether it casts and receives shadows (§5.2, §16.4).
    pub casts_shadows: bool,
    pub receives_shadows: bool,
    /// The plane's hatch pattern (`0x4460`): an index into
    /// `RawModel::features.hatch_patterns`; `None` on the stream container
    /// and for a plane without one.
    pub hatch: Option<usize>,
}

impl Default for SectionPlane {
    /// A visible section plane that casts and receives shadows, as
    /// SketchUp draws one; the rest zero and empty.
    fn default() -> SectionPlane {
        SectionPlane {
            pid: 0,
            plane: [0.0; 4],
            hidden: false,
            name: String::new(),
            symbol: String::new(),
            layer: 0,
            material: None,
            casts_shadows: true,
            receives_shadows: true,
            hatch: None,
        }
    }
}

/// A curve (`CCurve` / `CArcCurve`, §6.4; §16.4 `0x1396` / `0x1397`): a
/// welded run of edges, with the arc's geometry when it is an arc. Edges
/// name their curve through [`MeshEdge::curve`](crate::unstable::raw::MeshEdge::curve).
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    pub pid: u32,
    /// Declared member-edge count.
    pub members: u32,
    pub arc: Option<Arc>,
}

/// An arc's geometry, in meters and radians: center, unit normal, the
/// radius-scaled x and y axes of its plane (`y = normal × x`), the radius,
/// and the start and end angles from the x axis.
#[derive(Debug, Clone, PartialEq)]
pub struct Arc {
    pub center_m: [f64; 3],
    pub normal: [f64; 3],
    pub x_axis_m: [f64; 3],
    pub y_axis_m: [f64; 3],
    pub radius_m: f64,
    /// The inches of the lengths above as read, or as a caller set them.
    pub twins: ArcTwins,
    pub start_rad: f64,
    pub end_rad: f64,
}

impl Default for Arc {
    /// No arc yet: every length zero, about +Z.
    fn default() -> Arc {
        Arc {
            center_m: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            x_axis_m: [0.0; 3],
            y_axis_m: [0.0; 3],
            radius_m: 0.0,
            twins: ArcTwins::default(),
            start_rad: 0.0,
            end_rad: 0.0,
        }
    }
}

impl Arc {
    /// The center in inches: as set, else converted from the meters.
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
    pub(crate) fn center_in(&self) -> [f64; 3] {
        self.twins.center.inches_of(self.center_m, inch_v)
    }

    unstable_pub! {
        /// Set the center in inches; a writer stores exactly these.
        fn set_center_in(&mut self, inches: [f64; 3]) {
            self.center_m = inches.convert(|x| x * METERS_PER_INCH);
            self.twins.center = Twin::new(inches, self.center_m);
        }
    }

    /// The x axis in inches: as set, else converted from the meters.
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
    pub(crate) fn x_axis_in(&self) -> [f64; 3] {
        self.twins.x_axis.inches_of(self.x_axis_m, inch_v)
    }

    unstable_pub! {
        /// Set the x axis in inches; a writer stores exactly these.
        fn set_x_axis_in(&mut self, inches: [f64; 3]) {
            self.x_axis_m = inches.convert(|x| x * METERS_PER_INCH);
            self.twins.x_axis = Twin::new(inches, self.x_axis_m);
        }
    }

    /// The y axis in inches: as set, else converted from the meters.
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
    pub(crate) fn y_axis_in(&self) -> [f64; 3] {
        self.twins.y_axis.inches_of(self.y_axis_m, inch_v)
    }

    unstable_pub! {
        /// Set the y axis in inches; a writer stores exactly these.
        fn set_y_axis_in(&mut self, inches: [f64; 3]) {
            self.y_axis_m = inches.convert(|x| x * METERS_PER_INCH);
            self.twins.y_axis = Twin::new(inches, self.y_axis_m);
        }
    }

    /// The radius in inches: as set, else converted from the meters.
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
    pub(crate) fn radius_in(&self) -> f64 {
        self.twins.radius.inches_of(self.radius_m, inch_v)
    }

    unstable_pub! {
        /// Set the radius in inches; a writer stores exactly these.
        fn set_radius_in(&mut self, inches: f64) {
            self.radius_m = inches.convert(|x| x * METERS_PER_INCH);
            self.twins.radius = Twin::new(inches, self.radius_m);
        }
    }
}

/// A tape-measure guide point (`CConstructionPoint`, §10.3; §16.4
/// `0x1392`): the point and the anchor it was measured from, meters, in
/// the owning run's local frame.
#[derive(Debug, Clone, PartialEq)]
pub struct GuidePoint {
    pub pid: u32,
    pub point_m: [f64; 3],
    pub anchor_m: [f64; 3],
    /// The inches of the lengths above as read, or as a caller set them.
    pub twins: GuidePointTwins,
    /// The layer's archive slot (0 = the default layer); link via
    /// `RawModel::layer_of`.
    pub layer: u16,
    /// The material's archive slot; link via `RawModel::material_of`.
    pub material: Option<u16>,
    pub hidden: bool,
    /// Whether it casts and receives shadows (§5.2, §16.4).
    pub casts_shadows: bool,
    pub receives_shadows: bool,
    /// The byte after the points (§10.3, §16.4 `0x426f`): 1 for a
    /// point from the Tape Measure, 0 in some third-party components;
    /// not decoded.
    pub flag: u8,
}

impl Default for GuidePoint {
    /// A visible guide point that casts and receives shadows, as
    /// SketchUp draws one; the rest zero.
    fn default() -> GuidePoint {
        GuidePoint {
            pid: 0,
            point_m: [0.0; 3],
            anchor_m: [0.0; 3],
            twins: GuidePointTwins::default(),
            layer: 0,
            material: None,
            hidden: false,
            casts_shadows: true,
            receives_shadows: true,
            flag: 1,
        }
    }
}

impl GuidePoint {
    /// The point in inches: as set, else converted from the meters.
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
    pub(crate) fn point_in(&self) -> [f64; 3] {
        self.twins.point.inches_of(self.point_m, inch_v)
    }

    unstable_pub! {
        /// Set the point in inches; a writer stores exactly these.
        fn set_point_in(&mut self, inches: [f64; 3]) {
            self.point_m = inches.convert(|x| x * METERS_PER_INCH);
            self.twins.point = Twin::new(inches, self.point_m);
        }
    }

    /// The anchor in inches: as set, else converted from the meters.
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
    pub(crate) fn anchor_in(&self) -> [f64; 3] {
        self.twins.anchor.inches_of(self.anchor_m, inch_v)
    }

    unstable_pub! {
        /// Set the anchor in inches; a writer stores exactly these.
        fn set_anchor_in(&mut self, inches: [f64; 3]) {
            self.anchor_m = inches.convert(|x| x * METERS_PER_INCH);
            self.twins.anchor = Twin::new(inches, self.anchor_m);
        }
    }
}

/// A 3D polyline (`CPolyline3d`, §10.13; §16.4 `0x1395`): a chain of
/// points, meters, in the owning run's local frame. Neither SketchUp nor
/// its web app draws one with a standard tool; the Freehand tool with
/// Shift held does in SketchUp Make 2017.
#[derive(Debug, Clone, PartialEq)]
pub struct Polyline {
    pub pid: u32,
    pub points_m: Vec<[f64; 3]>,
    /// The inches given for `points_m`, when a caller set them.
    pub twin: PointTwins,
    /// The layer's archive slot (0 = the default layer); link via
    /// `RawModel::layer_of`.
    pub layer: u16,
    /// The material's archive slot; link via `RawModel::material_of`.
    pub material: Option<u16>,
    pub hidden: bool,
    /// Whether it casts and receives shadows (§5.2, §16.4).
    pub casts_shadows: bool,
    pub receives_shadows: bool,
}

impl Default for Polyline {
    /// A visible polyline that casts and receives shadows; the rest
    /// zero.
    fn default() -> Polyline {
        Polyline {
            pid: 0,
            points_m: Vec::new(),
            twin: PointTwins::default(),
            layer: 0,
            material: None,
            hidden: false,
            casts_shadows: true,
            receives_shadows: true,
        }
    }
}

impl Polyline {
    /// The points in inches: each as set, else converted from the meters.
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
    pub(crate) fn points_in(&self) -> Vec<[f64; 3]> {
        self.twin.inches_of(&self.points_m, inch)
    }

    unstable_pub! {
        /// Set the points in inches; a writer stores exactly these.
        fn set_points_in(&mut self, inches: Vec<[f64; 3]>) {
            self.points_m = inches.iter().map(|p| p.map(|x| x / INCH)).collect();
            self.twin = PointTwins::new(&inches, &self.points_m);
        }
    }
}

/// A placed image (§16.4 `0x1390`): an instance of an image definition
/// ([`DefinitionKind::Image`]), read from both containers (a stream-container
/// `CImage` carries an instance's layout, §10.4).
#[derive(Debug, Clone, PartialEq)]
pub struct ImagePlacement {
    pub pid: u32,
    /// The image definition's `Definition::map_index`.
    pub defref: u32,
    pub transform: [f64; 13],
    pub hidden: bool,
    pub layer: u16,
    /// Whether it casts and receives shadows (§5.2, §16.4): a placed
    /// image receives shadows and casts none.
    pub casts_shadows: bool,
    pub receives_shadows: bool,
}

/// What a placed image holds beside its [`ImagePlacement`], with the
/// meanings [`PlacedInstance`] gives them: the image's own name, GUID,
/// painted material and lock (§7.2, §10.4; §16.4 `0x1965`, `0x1968`,
/// `0x07d3`). Both readers fill it and both writers keep it; not API.
#[doc(hidden)]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImageOwn {
    pub name: String,
    /// 16 bytes, hex; empty when unknown, and a writer then makes one.
    pub guid: String,
    /// The material's archive slot (0 = none).
    pub material: u16,
    pub locked: bool,
}

impl ImageOwn {
    /// The values of an image that holds none.
    pub(crate) const NONE: &'static ImageOwn = &ImageOwn {
        name: String::new(),
        guid: String::new(),
        material: 0,
        locked: false,
    };
}

/// A construction line (guide): a point + unit direction, point in meters.
#[derive(Debug, Clone, PartialEq)]
pub struct Guide {
    /// The owning definition's `Definition::map_index`; `None` for a guide
    /// among the model's own entities. Coordinates are in the owner's
    /// local frame. `None` on the byte-scan fallback, which only finds
    /// guides by class name.
    pub def_index: Option<usize>,
    pub point_m: [f64; 3],
    /// The inches of `point_m` as read, or as a caller set them.
    pub twin: Twin<[f64; 3]>,
    pub direction: [f64; 3],
    /// Persistent id; 0 on the byte-scan fallback.
    pub pid: u32,
    /// Line-parameter bounds along `direction`, inches; ±1e30 = infinite.
    pub bounds: [f64; 2],
    /// The layer's archive slot (0 = the default layer); link via
    /// `RawModel::layer_of`.
    pub layer: u16,
    /// The material's archive slot; link via `RawModel::material_of`.
    pub material: Option<u16>,
    pub hidden: bool,
    /// Whether it casts and receives shadows (§5.2, §16.4).
    pub casts_shadows: bool,
    pub receives_shadows: bool,
    /// The dash pattern as a 16-bit mask: `0xFFFF` solid, `0x3333` dashed,
    /// `0x8888` dotted, `0xF0F0` long dashes, `0x1C47` dash-dot-dash (the
    /// four values SketchUp's patterns store; any mask round-trips).
    pub stipple: u16,
}

impl Default for Guide {
    /// A visible, solid guide through the origin along x, without ends,
    /// that casts and receives shadows; the rest zero.
    fn default() -> Guide {
        Guide {
            def_index: None,
            point_m: [0.0; 3],
            twin: Twin::default(),
            direction: [1.0, 0.0, 0.0],
            pid: 0,
            bounds: [-1e30, 1e30],
            layer: 0,
            material: None,
            hidden: false,
            casts_shadows: true,
            receives_shadows: true,
            stipple: 0xFFFF,
        }
    }
}

impl Guide {
    /// The point in inches: as set, else converted from the meters.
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
    pub(crate) fn point_in(&self) -> [f64; 3] {
        self.twin.inches_of(self.point_m, inch)
    }

    unstable_pub! {
        /// Set the point in inches; a writer stores exactly these.
        fn set_point_in(&mut self, inches: [f64; 3]) {
            self.point_m = inches.convert(|x| x / INCH);
            self.twin = Twin::new(inches, self.point_m);
        }
    }
}

/// A typed value of an option-set entry.
#[derive(Debug, Clone, PartialEq)]
pub enum AttrValue {
    Int(i32),
    F64(f64),
    Bool(bool),
}

/// The dictionaries of one owner.
#[derive(Debug, Clone, PartialEq)]
pub struct Attributes {
    pub owner: Owner,
    pub dictionaries: Vec<Dictionary>,
}

/// One entry of an option set of the model: the units, animation and
/// similar settings. The entries of attribute dictionaries are in
/// [`RawModel::dictionaries`](crate::unstable::raw::RawModel::dictionaries).
#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    pub key: String,
    pub value: AttrValue,
}

/// An embedded image (`CDib`): thumbnail or material texture.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    /// "png" or "jpg".
    pub kind: String,
    /// Declared image length in bytes.
    pub bytes: usize,
}

/// An in-list component/group instance placement (Phase 3.3): which
/// definition it places (by declared map index — match against
/// `GeometryRun::def_index`) and its 13-f64 transform.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedInstance {
    /// Persistent id of the placing object — the identity a scene's
    /// `hidden_entities` names; 0 on the byte-scan fallback.
    pub pid: u32,
    pub defref: u32,
    pub transform: [f64; 13],
    /// `true` = a `CGroup` placement, `false` = a `CComponentInstance`
    /// (§4s: identical layouts, distinct classes — the class carries the
    /// group-vs-component identity, exactly as on [`Instance`]).
    pub is_group: bool,
    /// Drawbase matref (§4q): material painted on the instance itself,
    /// inherited by default-material faces in its subtree (0 = none).
    pub material: u16,
    /// §4q drawbase hidden flag — a hidden instance hides its subtree
    /// (exports are WYSIWYG: hidden subtrees are dropped).
    pub hidden: bool,
    /// §4q drawbase layer slot (0 = default layer); an instance on a
    /// hidden layer is not displayed/exported.
    pub layer: u16,
    /// The placing object's GLOBAL map slot (§4s) on the stream container's
    /// continuous walk; `None` on the byte-scan fallback and on archive-container files,
    /// which have no store map.
    pub slot: Option<usize>,
    /// The placement's own 16-byte GUID, hex; empty when unknown, and a
    /// writer then makes one.
    pub guid: String,
    /// Whether the placement casts and receives shadows (§5.2, §16.4).
    pub casts_shadows: bool,
    pub receives_shadows: bool,
    /// Locked against editing.
    pub locked: bool,
}

impl Default for PlacedInstance {
    /// A placement that casts and receives shadows and is not locked,
    /// as SketchUp makes one; the rest zero and empty.
    fn default() -> PlacedInstance {
        PlacedInstance {
            pid: 0,
            defref: 0,
            transform: [0.0; 13],
            is_group: false,
            material: 0,
            hidden: false,
            layer: 0,
            slot: None,
            guid: String::new(),
            casts_shadows: true,
            receives_shadows: true,
            locked: false,
        }
    }
}

/// Resolved concrete topology of one geometry run (a box → 8/12/6).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Topology {
    pub vertices: usize,
    pub edges: usize,
    pub faces: usize,
    pub loops: usize,
    pub edge_uses: usize,
    /// Plain and arc curves.
    pub curves: usize,
    /// Non-mesh annotation entities in the run (Phase 6.2: house-plus's
    /// extras surface as counts, never as geometry): linear dimensions,
    /// texts, section planes, placed images, construction points,
    /// radial dimensions, 3D polylines.
    pub dimensions: usize,
    pub texts: usize,
    pub section_planes: usize,
    pub images_placed: usize,
    pub construction_points: usize,
    pub radial_dimensions: usize,
    pub polylines: usize,
}

/// One user-geometry run (a top-level drawing, or one component definition).
#[derive(Debug, Clone, Default)]
pub struct GeometryRun {
    /// File offset where the run's entity stream begins.
    pub start: usize,
    /// File offset just past the last byte the walk consumed.
    pub end: usize,
    /// Top-level entity-list elements read (edges/faces/instances — inline
    /// children like a CEdge's vertices are pool objects, not list elements).
    pub top_level: usize,
    /// The list's declared element count (`u32` immediately before the list,
    /// Phase 1.1), when plausible. `top_level == frame` means the walk
    /// consumed the list EXACTLY as framed.
    pub frame: Option<usize>,
    /// The owning object's archive map index as DECLARED by the pre-list
    /// prelude (Phase 1.2). For a component definition's run this equals the
    /// def-ref u16 its instances carry — the structural instance→definition
    /// link.
    pub def_index: Option<usize>,
    /// Resolved concrete counts (from the object pool).
    pub topology: Topology,
    /// (satisfied, total) back-reference constraints.
    pub resolved: (usize, usize),
    /// The materialized mesh (Phase 3.1): vertices in meters, faces as
    /// oriented rings, edges with flags.
    pub mesh: Mesh,
    /// In-list child instances (Phase 3.3): the run's definition places
    /// these children — the hierarchy's edges.
    pub placed: Vec<PlacedInstance>,
    /// Welded/freehand `CCurve` records in the run (§4t): the declared
    /// member-edge count of each, serialization order. Continuous-path
    /// only (the byte-scan fallback never decodes CCurve bodies).
    pub curve_members: Vec<u32>,
    /// Section planes placed in the run, serialization order (§10.3), in
    /// the run's local frame. Continuous-path only.
    pub sections: Vec<SectionPlane>,
    /// The run's curves (plain and arc), serialization order; edges point
    /// at them through [`MeshEdge::curve`](crate::unstable::raw::MeshEdge::curve).
    /// Continuous-path and 2026 only.
    pub curves: Vec<Curve>,
    /// Tape-measure guide points placed in the run, local frame.
    pub guide_points: Vec<GuidePoint>,
    /// 3D polylines drawn in the run, local frame.
    pub polylines: Vec<Polyline>,
    /// Placed images (2026 only; a stream-container file's are counted in
    /// `Topology::images_placed` but not decoded).
    pub images: Vec<ImagePlacement>,
    /// Persistent id of the run's ACTIVE section plane — the one cutting
    /// its entity list — when one is active. 2026: every container records
    /// it (§16.4, `0x1394`, present only while a plane is active). 2017:
    /// the root tail's first pointer names the ROOT list's active plane
    /// (§4l), so it is read for the root run; a definition's own active
    /// plane is not decoded there (definition tails have another shape)
    /// and reads `None`. `None` on the byte-scan fallback.
    pub active_section: Option<u32>,
    /// The run's relationships (`CRelationship`, §7.1; §16.4 `0x639c`):
    /// pairs of related entities by persistent id, in file order. The
    /// observed ones link two group placements of a dynamic component;
    /// what the relationship means is not decoded.
    pub relationships: Vec<[u32; 2]>,
    /// The archive container's flag byte (§16.4 `0x139f`): bit 0 says the
    /// container holds entities and is placed from the root (or is the
    /// root), which is when SketchUp caches its bounds; a writer derives
    /// it. Bits 1 (2) and 2 (4) were seen set after a text and a section
    /// plane were first created, recording history rather than content,
    /// and are written as carried. `None` from a stream-container file.
    pub container_flags: Option<u8>,
}

//! The values the writers emit where the model has no field and nothing is
//! carried, one table per encoding: records of the 2021+ container, the XML
//! documents of its entries, and fields of the stream container.
//!
//! A row is named by its `class`, the name a diagnostic and the ledger give
//! it. Rows of one class differ by the path or the document that holds the
//! value, and may differ by owner. To add a site, add one row.
//! The corpus files that hold each value are those of its ledger row.
//!
//! A [`Handling::Carry`] value that differs from its row is kept while its
//! owner is as read and written back; a [`Handling::ReportOnly`] value is a
//! reference, is derived from other content, or is not reproduced by the
//! writer, and a differing one is reported as lost.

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

use crate::builds;
use crate::release::Release;

/// The class of the dictionary block of a layer color's material.
pub(crate) const LAYER_DICTIONARIES: &str = "layer material dictionaries";

/// What a reader does with a value that differs from the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Handling {
    Carry,
    ReportOnly,
}

/// The part of a 2021+ file that holds a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    ModelDat,
    MetaDat,
}

/// The kind of entity a value belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum EntityKind {
    Edge,
    Face,
    Curve,
    Instance,
    Image,
    SectionPlane,
    Guide,
    GuidePoint,
    Polyline,
    Text,
    Dimension,
    RadialDimension,
    Snap,
    /// The kind of the drawing element that holds the field.
    Drawn,
    /// The kind of the annotation whose anchor holds the field.
    Anchored,
}

/// Whose value it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnerKind {
    File,
    Scene,
    Definition,
    Material,
    Layer,
    Style,
    Camera,
    Entities(EntityKind),
}

/// What the writer emits at a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Written {
    /// These bytes.
    Bytes(&'static [u8]),
    /// One value per position in its list.
    PerOrdinal(&'static [&'static [u8]]),
    /// The default hatch block with the section fill colour of its
    /// rendering record at [`HATCH_COLOUR`].
    HatchBlock(&'static [u8]),
    /// The `0x07d3` byte is built from the modelled booleans: the bits of
    /// `modelled` are theirs, every other bit is written clear.
    FlagBits { modelled: u8 },
    /// No record.
    Absent,
    /// Worked out from other content.
    Derived,
}

/// Where the hatch block holds its fill colour.
pub(crate) const HATCH_COLOUR: std::ops::Range<usize> = 12..16;

/// A record of the 2021+ container.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ArchiveConstant {
    pub class: &'static str,
    /// The tags from the top record to the record itself. A `0x07d3` row of
    /// [`Written::FlagBits`] names the flag record, which may be absent.
    pub path: &'static [u16],
    pub section: Section,
    pub written: Written,
    pub owner: OwnerKind,
    /// A rule bit of `builds::GATED_RECORDS`, where the record is row-gated.
    pub gate: Option<u32>,
    pub handling: Handling,
}

/// An XML document of the 2021+ container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum XmlDocument {
    /// `styles/*/style.xml` of the current-settings style.
    CurrentStyle,
    /// `styles/*/style.xml` of a style of the list.
    ListStyle,
    /// `materials/*/material.xml` of a material.
    Material,
    /// `materials/Layer_*/material.xml`.
    LayerMaterial,
}

/// A value in an XML document.
#[derive(Debug, Clone, Copy)]
pub(crate) struct XmlConstant {
    pub class: &'static str,
    pub document: XmlDocument,
    /// The element, without its namespace prefix.
    pub element: &'static str,
    /// The attribute; empty where the row is the whole element.
    pub attribute: &'static str,
    /// The literal; `None` where the writer works the text out from other
    /// content or from the row, or writes a whole element.
    pub value: Option<&'static str>,
    #[allow(dead_code)] // the reader is given the owner with the document
    pub owner: OwnerKind,
    pub handling: Handling,
}

/// A field of the stream container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StreamField {
    MaterialSolidB,
    MaterialEmpty,
    TextureB,
    TextureAttrs,
    TextureC,
    LayerZero,
    LayerTwo,
    LayerEmpty,
    LayerKind,
    LayerColorize,
    LayerInternal,
    LineStyleZero,
    LineStyleScales,
    LineStyleName,
    LineStylePattern,
    LineStylePid2,
    /// The styles past the stock ones.
    LineStyleCount,
    /// The order of the stock styles.
    LineStyleOrder,
    CurveB,
    ArcCurveHead0,
    /// `ArcCurve17.head[1..5]`, the member count.
    ArcCurveCount,
    AnchorFour,
    TextOne,
    TextA,
    TextB,
    /// `Text17.tail` bytes 0, 2, 3 and 4.
    TextTail,
    /// `Text17.tail[1]`.
    TextTailHidden,
    FtcZero,
    /// `Loop17.c[0]`, set on the outer loop.
    LoopOuter,
    SceneOne,
    SceneThumbKind,
    /// `Scene17.thumb_flags[1]` of a scene without a thumbnail.
    SceneThumbFlag,
    StyleThree,
    StyleEmpty,
    WatermarkZero,
    /// `Watermark17.background`, which the writer takes from the
    /// watermark's side of the list.
    WatermarkBackground,
    PhotoZero,
    PhotoZero2,
    PhotoOne,
    PhotoTail,
    /// `Shadow17.tail[13]`, stored by scenes only.
    ShadowTail,
    CameraOne,
    /// `Camera17.body[105..129]`.
    CameraBody,
    /// `Drawbase.locked` of anything but an instance or an image.
    DrawbaseLocked,
    /// `Drawbase.soft` of anything but an edge.
    DrawbaseSoft,
    /// `Drawbase.smooth` of anything but an edge.
    DrawbaseSmooth,
    /// `Space.groups` up to its last two bytes, but its list: the three
    /// bytes before the name, the name, and the count after the list.
    SpaceGroups,
    /// The last two bytes of `Space.groups`; a file stores the second from
    /// `CLayerGroup` 3.
    SpaceGroupsTail,
    /// The six bytes of a space's drawing base, its material and its layer
    /// left out.
    SpaceDrawbase,
    AttrNamedFour,
    /// The quality of a JPEG no material holds. The owner is that of the
    /// image: the file (its thumbnail and preview, the view's photo and the
    /// current settings' watermarks), a definition (its thumbnail), a scene
    /// (its photo) or a style (its watermarks and stroke images).
    DibQuality,
    /// The quality of a material's JPEG that the material itself does not
    /// hold: one another material's record holds too, or one above 100.
    DibQualityMaterial,
    /// An image's subtype where its first bytes tell another or none. The
    /// owner is that of the image, as of [`Self::DibQuality`], or a material.
    DibSubtype,
    AxesShownModel,
    AxesDrawbaseModel,
    AxesDrawbaseScene,
    AxesShownScene,
    DocType,
    B15,
    OptionsName,
    Root0,
    Root1,
    Root4,
    Z70,
    FontsPre,
    Zero,
    /// The bytes of `dimension_defaults` no setting holds.
    DimensionDefaults,
    /// The bytes of `text_defaults` no setting holds.
    TextDefaults,
    /// A null pointer where the selected scene has a photo; another object is
    /// reported.
    ViewPhoto,
    /// The word that ends a file of releases 2018 to 2020.
    TailCount,
    /// The field of the view's rendering block at this offset of the 2017
    /// block, the tail after it counting from the block's length.
    RenderingView(usize),
    /// The same field of a scene's rendering block.
    RenderingScene(usize),
}

/// The literal of a stream field: the stored bytes of a number or array,
/// the UTF-8 text of a string.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Literal {
    /// `None` where the release does not store the field.
    At(fn(Release) -> Option<&'static [u8]>),
    /// One value per position in its list.
    PerOrdinal(&'static [&'static [u8]]),
    /// Worked out from other content.
    Derived,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StreamConstant {
    pub class: &'static str,
    pub field: StreamField,
    pub literal: Literal,
    pub owner: OwnerKind,
    pub handling: Handling,
}

// ------------------------------------------------------------- the values

const ONE_F64: &[u8] = &1.0f64.to_le_bytes();
const ONE_F32: &[u8] = &1.0f32.to_le_bytes();

/// The stock line styles' names, in order (`0x4077`,
/// `corpus/2027/*.skp`, `corpus/2019/*.skp`).
const STOCK_NAMES: &[&[u8]] = &[
    b"Solid Basic",
    b"Short dash",
    b"Dash",
    b"Dot",
    b"Dash dot",
    b"Dash double-dot",
    b"Dash triple-dot",
    b"Double-dash dot",
    b"Double-dash double-dot",
    b"Double-dash triple-dot",
    b"Long-dash dash",
    b"Long-dash double-dash",
];

/// The stock line styles' patterns (`0x4078`).
const STOCK_PATTERNS: &[&[u8]] = &[
    b"16.0",
    b"6.0, -6.0",
    b"12.0, -6.0",
    b"1.0, -6.0",
    b"12.0, -6.0, 1.0, -6.0",
    b"12.0, -6.0, 1.0, -6.0, 1.0, -6.0",
    b"12.0, -6.0, 1.0, -6.0, 1.0, -6.0, 1.0, -6.0",
    b"12.0, -6.0, 12.0, -6.0, 1.0, -6.0",
    b"12.0, -6.0, 12.0, -6.0, 1.0, -6.0, 1.0, -6.0",
    b"12.0, -6.0, 12.0, -6.0, 1.0, -6.0, 1.0, -6.0, 1.0, -6.0",
    b"36.0, -10.0, 12.0, -10.0",
    b"36.0, -10.0, 12.0, -10.0, 12.0, -10.0",
];

/// The hatch block of a scene, the fill colour black
/// (`corpus/2027/g-page-elemvis.skp`).
const DEFAULT_HATCH: &[u8] = &[
    0x0a, 0x7d, 0x3a, 0x00, 0x00, 0x00, 0x0c, 0x7d, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff,
    0x0d, 0x7d, 0x00, 0x00, 0x00, 0x00, 0x12, 0x7d, 0x00, 0x00, 0x00, 0x00, 0x0e, 0x7d, 0x04, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x80, 0x3f, 0x0f, 0x7d, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x3f,
    0x14, 0x7d, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x13, 0x7d, 0x00, 0x00, 0x00, 0x00,
];

/// The hatch item of a list style (item 7019), as `archive_xml` writes it
/// for a default hatch.
pub(crate) const DEFAULT_HATCH_ITEM: &str = "    <sty:item id=\"7019\">\n      <t:variant type=\"13\" xmlns:n1=\"http://sketchup.com/schemas/sketchup/1.0/hatchpattern\">\n        <n1:hatch_pattern_settings colorRed=\"0\" colorGreen=\"0\" colorBlue=\"0\" hasTexture=\"0\" xScale=\"1\" yScale=\"1\" rotationAngle=\"0\" hasPat=\"0\"/>\n      </t:variant>\n    </sty:item>\n";

// ------------------------------------------------------- the record table

/// The path of a record: under the top record, under the model's own
/// entities, under a definition's, or under a procedure's result.
macro_rules! at {
    (top; $($t:literal),+) => { &[0x01F4, $($t),+] };
    (root; $($t:literal),+) => { &[0x01F4, 0x01F6, 0x1388, $($t),+] };
    (def; $($t:literal),+) => {
        &[0x01F4, 0x01F9, 0x1770, 0x1771, 0x157C, 0x1388, $($t),+]
    };
    (proc; $($t:literal),+) => {
        &[0x01F4, 0x01F9, 0x1770, 0x1771, 0x157C, 0x1388, 0x13A4, 0x13EC, 0x1388, $($t),+]
    };
    (meta; $($t:literal),+) => { &[0x0064, $($t),+] };
}

const fn row(
    class: &'static str,
    path: &'static [u16],
    written: Written,
    owner: OwnerKind,
) -> ArchiveConstant {
    ArchiveConstant {
        class,
        path,
        section: Section::ModelDat,
        written,
        owner,
        gate: None,
        handling: Handling::Carry,
    }
}

const fn bytes(
    class: &'static str,
    path: &'static [u16],
    b: &'static [u8],
    owner: OwnerKind,
) -> ArchiveConstant {
    row(class, path, Written::Bytes(b), owner)
}

const fn meta(class: &'static str, path: &'static [u16], b: &'static [u8]) -> ArchiveConstant {
    ArchiveConstant {
        section: Section::MetaDat,
        ..bytes(class, path, b, OwnerKind::File)
    }
}

const fn gated(mut c: ArchiveConstant, rule: u32) -> ArchiveConstant {
    c.gate = Some(rule);
    c
}

const fn report(mut c: ArchiveConstant) -> ArchiveConstant {
    c.handling = Handling::ReportOnly;
    c
}

const fn flags(
    class: &'static str,
    path: &'static [u16],
    modelled: u8,
    kind: EntityKind,
) -> ArchiveConstant {
    row(
        class,
        path,
        Written::FlagBits { modelled },
        OwnerKind::Entities(kind),
    )
}

use EntityKind as E;
use OwnerKind::{Camera, Definition, Entities, File, Layer, Material, Scene, Style};

/// Edges: hidden, casts, receives, soft, smooth.
pub(crate) const EDGE_BITS: u8 = 0x1F;
/// Instances and images: hidden, casts, receives, locked.
pub(crate) const INSTANCE_BITS: u8 = 0x27;
/// Every other drawn element: hidden, casts, receives.
pub(crate) const DRAWN_BITS: u8 = 0x07;

pub(crate) const ARCHIVE: &[ArchiveConstant] = &[
    // The top record and the definition lists.
    gated(
        bytes("constant 0x01f4/0x0063", at!(top; 0x0063), &[0; 4], File),
        builds::ZERO_63,
    ),
    bytes(
        "constant 0x01f4/0x020a",
        at!(top; 0x020A),
        b"meta/meta.dat",
        File,
    ),
    bytes("constant 0x01f4/0x020f", at!(top; 0x020F), &[0; 4], File),
    gated(
        bytes("constant 0x01f4/0x0214", at!(top; 0x0214), &[0], File),
        builds::SECTION_214,
    ),
    gated(
        bytes(
            "constant 0x01f9/0x0063",
            at!(top; 0x01F9, 0x0063),
            &[0; 4],
            File,
        ),
        builds::ZERO_63,
    ),
    gated(
        bytes(
            "constant 0x1770/0x0063",
            at!(top; 0x01F9, 0x1770, 0x0063),
            &[0; 4],
            File,
        ),
        builds::ZERO_63,
    ),
    gated(
        bytes(
            "constant 0x1771/0x0063",
            at!(top; 0x01F9, 0x1770, 0x1771, 0x0063),
            &[0; 4],
            File,
        ),
        builds::ZERO_63,
    ),
    // Entity containers and procedure results.
    gated(
        bytes("constant 0x1388/0x139e", at!(root; 0x139E), &[], File),
        builds::CHILD_MARKER,
    ),
    gated(
        bytes("constant 0x1388/0x139e", at!(def; 0x139E), &[], Definition),
        builds::CHILD_MARKER,
    ),
    gated(
        bytes("constant 0x1388/0x139e", at!(proc; 0x139E), &[], Definition),
        builds::CHILD_MARKER,
    ),
    gated(
        bytes(
            "constant 0x13ec/0x1388/0x139f",
            at!(proc; 0x139F),
            &[1],
            Definition,
        ),
        builds::CONTAINER_FLAG,
    ),
    bytes(
        "constant 0x01f6/0x1388/0x07d0/0x07d3",
        at!(root; 0x07D0, 0x07D3),
        &[0x06],
        File,
    ),
    bytes(
        "constant 0x157c/0x1388/0x07d0/0x07d3",
        at!(def; 0x07D0, 0x07D3),
        &[0x06],
        Definition,
    ),
    bytes(
        "constant 0x13ec/0x1388/0x07d0/0x07d3",
        at!(proc; 0x07D0, 0x07D3),
        &[0x06],
        Definition,
    ),
    bytes(
        "constant 0x4650/0x07d0/0x07d3",
        at!(top; 0x01FC, 0x4650, 0x07D0, 0x07D3),
        &[0x06],
        File,
    ),
    bytes(
        "constant 0x4650/0x07d0/0x07d3",
        at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x714F, 0x4650, 0x07D0, 0x07D3),
        &[0x06],
        Scene,
    ),
    bytes(
        "constant 0x7530/0x07d0/0x07d3",
        at!(root; 0x139D, 0x7530, 0x07D0, 0x07D3),
        &[0x06],
        Entities(E::Snap),
    ),
    bytes(
        "constant 0x7530/0x07d0/0x07d3",
        at!(def; 0x139D, 0x7530, 0x07D0, 0x07D3),
        &[0x06],
        Entities(E::Snap),
    ),
    // Cameras: the view's, a scene's, a definition's thumbnail.
    bytes(
        "constant 0x34bc/0x34c6",
        at!(top; 0x01FA, 0x34BC, 0x34C6),
        &[1],
        Camera,
    ),
    bytes(
        "constant 0x34bc/0x34c6",
        at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x714A, 0x34BC, 0x34C6),
        &[1],
        Camera,
    ),
    bytes(
        "constant 0x34bc/0x34c6",
        at!(top; 0x01F9, 0x1770, 0x1771, 0x157C, 0x1585, 0x251C, 0x251D, 0x34BC, 0x34C6),
        &[1],
        Camera,
    ),
    bytes(
        "constant 0x34bc/0x34c7",
        at!(top; 0x01FA, 0x34BC, 0x34C7),
        &[0],
        Camera,
    ),
    bytes(
        "constant 0x34bc/0x34c7",
        at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x714A, 0x34BC, 0x34C7),
        &[0],
        Camera,
    ),
    bytes(
        "constant 0x34bc/0x34c7",
        at!(top; 0x01F9, 0x1770, 0x1771, 0x157C, 0x1585, 0x251C, 0x251D, 0x34BC, 0x34C7),
        &[0],
        Camera,
    ),
    bytes(
        "constant 0x34bc/0x34c8",
        at!(top; 0x01FA, 0x34BC, 0x34C8),
        &[],
        Camera,
    ),
    bytes(
        "constant 0x34bc/0x34c8",
        at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x714A, 0x34BC, 0x34C8),
        &[],
        Camera,
    ),
    bytes(
        "constant 0x34bc/0x34c8",
        at!(top; 0x01F9, 0x1770, 0x1771, 0x157C, 0x1585, 0x251C, 0x251D, 0x34BC, 0x34C8),
        &[],
        Camera,
    ),
    // Texts.
    bytes(
        "constant 0x55f0/0x55f6",
        at!(root; 0x1398, 0x55F0, 0x55F6),
        &[1],
        Entities(E::Text),
    ),
    bytes(
        "constant 0x55f0/0x55f6",
        at!(def; 0x1398, 0x55F0, 0x55F6),
        &[1],
        Entities(E::Text),
    ),
    bytes(
        "constant 0x55f0/0x55f8",
        at!(root; 0x1398, 0x55F0, 0x55F8),
        &[0],
        Entities(E::Text),
    ),
    bytes(
        "constant 0x55f0/0x55f8",
        at!(def; 0x1398, 0x55F0, 0x55F8),
        &[0],
        Entities(E::Text),
    ),
    bytes(
        "constant 0x55f0/0x55fb",
        at!(root; 0x1398, 0x55F0, 0x55FB),
        &[1, 0, 0, 0],
        Entities(E::Text),
    ),
    bytes(
        "constant 0x55f0/0x55fb",
        at!(def; 0x1398, 0x55F0, 0x55FB),
        &[1, 0, 0, 0],
        Entities(E::Text),
    ),
    report(bytes(
        "constant 0x55f0/0x55ff",
        at!(root; 0x1398, 0x55F0, 0x55FF),
        &[],
        Entities(E::Text),
    )),
    report(bytes(
        "constant 0x55f0/0x55ff",
        at!(def; 0x1398, 0x55F0, 0x55FF),
        &[],
        Entities(E::Text),
    )),
    // Curves and arcs.
    bytes(
        "constant 0x4a38/0x4a3a",
        at!(root; 0x1396, 0x4A38, 0x4A3A),
        &[0],
        Entities(E::Curve),
    ),
    bytes(
        "constant 0x4a38/0x4a3a",
        at!(def; 0x1396, 0x4A38, 0x4A3A),
        &[0],
        Entities(E::Curve),
    ),
    bytes(
        "constant 0x4a38/0x4a3a",
        at!(root; 0x1397, 0x4C2C, 0x4A38, 0x4A3A),
        &[0],
        Entities(E::Curve),
    ),
    bytes(
        "constant 0x4a38/0x4a3a",
        at!(def; 0x1397, 0x4C2C, 0x4A38, 0x4A3A),
        &[0],
        Entities(E::Curve),
    ),
    // Line styles, by position.
    row(
        "constant 0x4076/0x4077",
        at!(top; 0x0208, 0x4074, 0x4075, 0x4076, 0x4077),
        Written::PerOrdinal(STOCK_NAMES),
        File,
    ),
    row(
        "constant 0x4076/0x4078",
        at!(top; 0x0208, 0x4074, 0x4075, 0x4076, 0x4078),
        Written::PerOrdinal(STOCK_PATTERNS),
        File,
    ),
    bytes(
        "constant 0x4076/0x4079",
        at!(top; 0x0208, 0x4074, 0x4075, 0x4076, 0x4079),
        ONE_F64,
        File,
    ),
    bytes(
        "constant 0x4076/0x407a",
        at!(top; 0x0208, 0x4074, 0x4075, 0x4076, 0x407A),
        ONE_F64,
        File,
    ),
    bytes(
        "constant 0x4076/0x407c",
        at!(top; 0x0208, 0x4074, 0x4075, 0x4076, 0x407C),
        &[0],
        File,
    ),
    report(row(
        "constant line style list length",
        at!(top; 0x0208, 0x4074, 0x4075, 0x4076),
        Written::Derived,
        File,
    )),
    report(row(
        "constant line style list order",
        at!(top; 0x0208, 0x4074, 0x4075, 0x4076),
        Written::Derived,
        File,
    )),
    // Layers, materials and the root layer folder.
    bytes(
        "constant 0x3c8f/0x32c8/0x32ca",
        at!(top; 0x01F8, 0x3A98, 0x3A99, 0x3C8C, 0x3C8F, 0x32C8, 0x32CA),
        &[1],
        Layer,
    ),
    bytes(
        "constant 0x32c8/0x32cb",
        at!(top; 0x01F8, 0x3A98, 0x3A99, 0x3C8C, 0x3C8F, 0x32C8, 0x32CB),
        &[],
        Layer,
    ),
    // 1 where the material is a placed image's own.
    row(
        "constant 0x32c8/0x32ca",
        at!(top; 0x01F7, 0x30D4, 0x30D5, 0x32C8, 0x32CA),
        Written::Derived,
        Material,
    ),
    bytes(
        "constant 0x32c8/0x32cb",
        at!(top; 0x01F7, 0x30D4, 0x30D5, 0x32C8, 0x32CB),
        &[],
        Material,
    ),
    report(row(
        "constant 0x3c8f/0x32c8/0x05dc/0x05dd",
        at!(top; 0x01F8, 0x3A98, 0x3A99, 0x3C8C, 0x3C8F, 0x32C8, 0x05DC, 0x05DD),
        Written::Absent,
        Layer,
    )),
    report(row(
        "constant 0x3c8f/0x32c8/0x32cd",
        at!(top; 0x01F8, 0x3A98, 0x3A99, 0x3C8C, 0x3C8F, 0x32C8, 0x32CD),
        Written::Absent,
        Layer,
    )),
    report(row(
        "constant 0x3c8f/0x32c8/0x32cf",
        at!(top; 0x01F8, 0x3A98, 0x3A99, 0x3C8C, 0x3C8F, 0x32C8, 0x32CF),
        Written::Absent,
        Layer,
    )),
    bytes(
        "constant 0x3a9b/0x3e80/0x3e81",
        at!(top; 0x01F8, 0x3A98, 0x3A9B, 0x3E80, 0x3E81),
        &[],
        File,
    ),
    bytes(
        "constant 0x3a9b/0x3e80/0x3e82",
        at!(top; 0x01F8, 0x3A98, 0x3A9B, 0x3E80, 0x3E82),
        &[0],
        File,
    ),
    // An id list: the layers directly in the folder (§16.18).
    report(bytes(
        "constant 0x3a9b/0x3e80/0x3e84",
        at!(top; 0x01F8, 0x3A98, 0x3A9B, 0x3E80, 0x3E84),
        &[],
        File,
    )),
    bytes(
        "constant 0x3a9b/0x3e80/0x3e85",
        at!(top; 0x01F8, 0x3A98, 0x3A9B, 0x3E80, 0x3E85),
        &[0],
        File,
    ),
    // Text and dimension defaults.
    bytes(
        "constant 0x57e4/0x57e8",
        at!(top; 0x01FE, 0x57E4, 0x57E8),
        &[1, 0, 0, 0],
        File,
    ),
    bytes(
        "constant 0x57e4/0x57e9",
        at!(top; 0x01FE, 0x57E4, 0x57E9),
        &[0],
        File,
    ),
    bytes(
        "constant 0x57e4/0x57eb",
        at!(top; 0x01FE, 0x57E4, 0x57EB),
        &[1],
        File,
    ),
    bytes(
        "constant 0x5fb4/0x5fb7",
        at!(top; 0x01FF, 0x5FB4, 0x5FB7),
        &[1],
        File,
    ),
    bytes(
        "constant 0x5fb4/0x5fb8",
        at!(top; 0x01FF, 0x5FB4, 0x5FB8),
        &[5, 0, 0, 0],
        File,
    ),
    bytes(
        "constant 0x5fb4/0x5fb9",
        at!(top; 0x01FF, 0x5FB4, 0x5FB9),
        &[10, 0, 0, 0],
        File,
    ),
    bytes(
        "constant 0x5fb4/0x5fba",
        at!(top; 0x01FF, 0x5FB4, 0x5FBA),
        &[1, 0, 0, 0],
        File,
    ),
    bytes(
        "constant 0x5fb4/0x5fbc",
        at!(top; 0x01FF, 0x5FB4, 0x5FBC),
        &[10, 0, 0, 0],
        File,
    ),
    bytes(
        "constant 0x5fb4/0x5fbe",
        at!(top; 0x01FF, 0x5FB4, 0x5FBE),
        &[0xFF, 0, 0, 0xFF],
        File,
    ),
    bytes(
        "constant 0x5fb4/0x5fc1",
        at!(top; 0x01FF, 0x5FB4, 0x5FC1),
        &0.6f64.to_le_bytes(),
        File,
    ),
    bytes(
        "constant 0x5fb4/0x5fc3",
        at!(top; 0x01FF, 0x5FB4, 0x5FC3),
        &10.0f64.to_le_bytes(),
        File,
    ),
    // Watermarks and matched photos (no committed file holds a photo).
    bytes(
        "constant 0x2ee0/0x2ee2",
        at!(top; 0x0203, 0x2CEC, 0x2CED, 0x2EE0, 0x2EE2),
        &[0],
        Style,
    ),
    bytes(
        "constant 0x2af8/0x2afa",
        at!(top; 0x0201, 0x2904, 0x2905, 0x2AF8, 0x2AFA),
        &[0; 4],
        Scene,
    ),
    bytes(
        "constant 0x2af8/0x2afe",
        at!(top; 0x0201, 0x2904, 0x2905, 0x2AF8, 0x2AFE),
        &[0; 4],
        Scene,
    ),
    bytes(
        "constant 0x2904/0x2906",
        at!(top; 0x0201, 0x2904, 0x2906),
        &[1],
        Scene,
    ),
    bytes(
        "constant 0x2904/0x2909",
        at!(top; 0x0201, 0x2904, 0x2909),
        &[0; 24],
        Scene,
    ),
    bytes(
        "constant 0x2904/0x290a",
        at!(top; 0x0201, 0x2904, 0x290A),
        &[0; 8],
        Scene,
    ),
    bytes(
        "constant 0x2904/0x290b",
        at!(top; 0x0201, 0x2904, 0x290B),
        &[0; 4],
        Scene,
    ),
    // Scenes.
    gated(
        bytes(
            "constant 0x715b/0x7b11",
            at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x715B, 0x7B11),
            &[0; 4],
            Scene,
        ),
        builds::PAGE_715B,
    ),
    gated(
        bytes(
            "constant 0x715b/0x7b12",
            at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x715B, 0x7B12),
            ONE_F32,
            Scene,
        ),
        builds::PAGE_715B,
    ),
    gated(
        bytes(
            "constant 0x715b/0x7b13",
            at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x715B, 0x7B13),
            ONE_F32,
            Scene,
        ),
        builds::PAGE_715B,
    ),
    gated(
        bytes(
            "constant 0x715b/0x7b14",
            at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x715B, 0x7B14),
            &[0],
            Scene,
        ),
        builds::PAGE_715B,
    ),
    gated(
        bytes(
            "constant 0x715b/0x7b15",
            at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x715B, 0x7B15),
            &[0; 4],
            Scene,
        ),
        builds::PAGE_715B,
    ),
    gated(
        bytes(
            "constant 0x715b/0x7b16",
            at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x715B, 0x7B16),
            &[0; 4],
            Scene,
        ),
        builds::PAGE_715B,
    ),
    gated(
        bytes(
            "constant 0x7148/0x715c",
            at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x715C),
            &[],
            Scene,
        ),
        builds::PAGE_715C,
    ),
    // The list behind `0x0213`, and the model's behavior under `0x020e`.
    gated(
        bytes(
            "constant 0x7d64/0x7d65",
            at!(top; 0x0213, 0x7D64, 0x7D65),
            &[],
            File,
        ),
        builds::SECTION_213,
    ),
    bytes(
        "constant 0x020e/0x1b58/0x1b59",
        at!(top; 0x020E, 0x1B58, 0x1B59),
        &[0; 4],
        File,
    ),
    bytes(
        "constant 0x020e/0x1b58/0x1b5a",
        at!(top; 0x020E, 0x1B58, 0x1B5A),
        &[0; 4],
        File,
    ),
    bytes(
        "constant 0x020e/0x1b58/0x1b5b",
        at!(top; 0x020E, 0x1B58, 0x1B5B),
        &[0],
        File,
    ),
    bytes(
        "constant 0x020e/0x1b58/0x1b5c",
        at!(top; 0x020E, 0x1B58, 0x1B5C),
        &[0],
        File,
    ),
    bytes(
        "constant 0x020e/0x1b58/0x1b5d",
        at!(top; 0x020E, 0x1B58, 0x1B5D),
        &[0],
        File,
    ),
    bytes(
        "constant 0x020e/0x1b58/0x1b5e",
        at!(top; 0x020E, 0x1B58, 0x1B5E),
        &[0],
        File,
    ),
    // The rendering record, the view's and a scene's.
    bytes(
        "constant 0x733c/0x7364",
        at!(top; 0x01FB, 0x733C, 0x7364),
        &[1, 0, 0, 0],
        File,
    ),
    bytes(
        "constant 0x733c/0x7364",
        at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x714D, 0x733C, 0x7364),
        &[1, 0, 0, 0],
        Scene,
    ),
    bytes(
        "constant 0x733c/0x7379",
        at!(top; 0x01FB, 0x733C, 0x7379),
        &[1],
        File,
    ),
    bytes(
        "constant 0x733c/0x7379",
        at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x714D, 0x733C, 0x7379),
        &[1],
        Scene,
    ),
    // 20 degrees as SketchUp stores it.
    bytes(
        "constant 0x733c/0x737a",
        at!(top; 0x01FB, 0x733C, 0x737A),
        &0x3FD6_5718_4AE7_4488u64.to_le_bytes(),
        File,
    ),
    bytes(
        "constant 0x733c/0x737a",
        at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x714D, 0x733C, 0x737A),
        &0x3FD6_5718_4AE7_4488u64.to_le_bytes(),
        Scene,
    ),
    bytes(
        "constant 0x733c/0x737b",
        at!(top; 0x01FB, 0x733C, 0x737B),
        &[1],
        File,
    ),
    bytes(
        "constant 0x733c/0x737b",
        at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x714D, 0x733C, 0x737B),
        &[1],
        Scene,
    ),
    gated(
        row(
            "constant 0x733c/0x7388",
            at!(top; 0x0207, 0x6D60, 0x6D61, 0x7148, 0x714D, 0x733C, 0x7388),
            Written::HatchBlock(DEFAULT_HATCH),
            Scene,
        ),
        builds::RECORDS_27,
    ),
    // A definition's thumbnail quality, and the empty marker of a face's
    // texture placement.
    bytes(
        "constant 0x251c/0x251e/0x2328/0x232c",
        at!(top; 0x01F9, 0x1770, 0x1771, 0x157C, 0x1585, 0x251C, 0x251E, 0x2328, 0x232C),
        &[70, 0, 0, 0],
        Definition,
    ),
    bytes(
        "constant 0x2710/0x36b0",
        at!(root; 0x138B, 0x0DAC, 0x07D0, 0x05DC, 0x05DD, 0x36B1, 0x36B2, 0x2710, 0x36B0),
        &[],
        Entities(E::Face),
    ),
    bytes(
        "constant 0x2710/0x36b0",
        at!(def; 0x138B, 0x0DAC, 0x07D0, 0x05DC, 0x05DD, 0x36B1, 0x36B2, 0x2710, 0x36B0),
        &[],
        Entities(E::Face),
    ),
    // `meta/meta.dat`.
    meta("constant 0x0064/0x0069", at!(meta; 0x0069), &[1]),
    meta("constant 0x0064/0x0071", at!(meta; 0x0071), &[0]),
    meta("constant 0x0064/0x0072", at!(meta; 0x0072), &[0]),
    meta("constant 0x0064/0x0073", at!(meta; 0x0073), &[1, 0]),
    gated(
        meta("constant 0x0064/0x0079", at!(meta; 0x0079), &[0]),
        builds::META_79,
    ),
    meta(
        "constant 0x0067/0x2328/0x232c",
        at!(meta; 0x0067, 0x2328, 0x232C),
        &[90, 0, 0, 0],
    ),
    meta(
        "constant 0x0068/0x2328/0x232c",
        at!(meta; 0x0068, 0x2328, 0x232C),
        &[90, 0, 0, 0],
    ),
    // The bits of `0x07d3` the model does not name (faces keep theirs).
    flags(
        "flag bits on edge",
        at!(root; 0x138A, 0x0BB8, 0x07D0, 0x07D3),
        EDGE_BITS,
        E::Edge,
    ),
    flags(
        "flag bits on edge",
        at!(def; 0x138A, 0x0BB8, 0x07D0, 0x07D3),
        EDGE_BITS,
        E::Edge,
    ),
    flags(
        "flag bits on instance",
        at!(root; 0x138C, 0x1964, 0x07D0, 0x07D3),
        INSTANCE_BITS,
        E::Instance,
    ),
    flags(
        "flag bits on instance",
        at!(def; 0x138C, 0x1964, 0x07D0, 0x07D3),
        INSTANCE_BITS,
        E::Instance,
    ),
    flags(
        "flag bits on instance",
        at!(proc; 0x138C, 0x1964, 0x07D0, 0x07D3),
        INSTANCE_BITS,
        E::Instance,
    ),
    flags(
        "flag bits on instance",
        at!(root; 0x138D, 0x1D4C, 0x1964, 0x07D0, 0x07D3),
        INSTANCE_BITS,
        E::Instance,
    ),
    flags(
        "flag bits on instance",
        at!(def; 0x138D, 0x1D4C, 0x1964, 0x07D0, 0x07D3),
        INSTANCE_BITS,
        E::Instance,
    ),
    flags(
        "flag bits on instance",
        at!(proc; 0x138D, 0x1D4C, 0x1964, 0x07D0, 0x07D3),
        INSTANCE_BITS,
        E::Instance,
    ),
    flags(
        "flag bits on image",
        at!(root; 0x1390, 0x1F40, 0x1964, 0x07D0, 0x07D3),
        INSTANCE_BITS,
        E::Image,
    ),
    flags(
        "flag bits on image",
        at!(def; 0x1390, 0x1F40, 0x1964, 0x07D0, 0x07D3),
        INSTANCE_BITS,
        E::Image,
    ),
    flags(
        "flag bits on guide",
        at!(root; 0x1391, 0x4269, 0x4268, 0x07D0, 0x07D3),
        DRAWN_BITS,
        E::Guide,
    ),
    flags(
        "flag bits on guide",
        at!(def; 0x1391, 0x4269, 0x4268, 0x07D0, 0x07D3),
        DRAWN_BITS,
        E::Guide,
    ),
    flags(
        "flag bits on guide point",
        at!(root; 0x1392, 0x426C, 0x4268, 0x07D0, 0x07D3),
        DRAWN_BITS,
        E::GuidePoint,
    ),
    flags(
        "flag bits on guide point",
        at!(def; 0x1392, 0x426C, 0x4268, 0x07D0, 0x07D3),
        DRAWN_BITS,
        E::GuidePoint,
    ),
    flags(
        "flag bits on polyline",
        at!(root; 0x1395, 0x4844, 0x07D0, 0x07D3),
        DRAWN_BITS,
        E::Polyline,
    ),
    flags(
        "flag bits on polyline",
        at!(def; 0x1395, 0x4844, 0x07D0, 0x07D3),
        DRAWN_BITS,
        E::Polyline,
    ),
    flags(
        "flag bits on section plane",
        at!(root; 0x1393, 0x445C, 0x07D0, 0x07D3),
        DRAWN_BITS,
        E::SectionPlane,
    ),
    flags(
        "flag bits on section plane",
        at!(def; 0x1393, 0x445C, 0x07D0, 0x07D3),
        DRAWN_BITS,
        E::SectionPlane,
    ),
    flags(
        "flag bits on text",
        at!(root; 0x1398, 0x55F0, 0x07D0, 0x07D3),
        DRAWN_BITS,
        E::Text,
    ),
    flags(
        "flag bits on text",
        at!(def; 0x1398, 0x55F0, 0x07D0, 0x07D3),
        DRAWN_BITS,
        E::Text,
    ),
    flags(
        "flag bits on dimension",
        at!(root; 0x1399, 0x5BCC, 0x59D8, 0x07D0, 0x07D3),
        DRAWN_BITS,
        E::Dimension,
    ),
    flags(
        "flag bits on dimension",
        at!(def; 0x1399, 0x5BCC, 0x59D8, 0x07D0, 0x07D3),
        DRAWN_BITS,
        E::Dimension,
    ),
    flags(
        "flag bits on radial dimension",
        at!(root; 0x139A, 0x5DC0, 0x59D8, 0x07D0, 0x07D3),
        DRAWN_BITS,
        E::RadialDimension,
    ),
    flags(
        "flag bits on radial dimension",
        at!(def; 0x139A, 0x5DC0, 0x59D8, 0x07D0, 0x07D3),
        DRAWN_BITS,
        E::RadialDimension,
    ),
];

// ---------------------------------------------------------- the XML table

const fn xml(
    class: &'static str,
    document: XmlDocument,
    element: &'static str,
    attribute: &'static str,
    value: Option<&'static str>,
    owner: OwnerKind,
    handling: Handling,
) -> XmlConstant {
    XmlConstant {
        class,
        document,
        element,
        attribute,
        value,
        owner,
        handling,
    }
}

use Handling::{Carry, ReportOnly};
use XmlDocument::{CurrentStyle, LayerMaterial, ListStyle};

pub(crate) const XML: &[XmlConstant] = &[
    // Watermarks of the current settings are the file's, of a style its own.
    xml(
        "constant screenimage@info_found",
        CurrentStyle,
        "screenimage",
        "info_found",
        Some("0"),
        File,
        Carry,
    ),
    xml(
        "constant screenimage@info_found",
        ListStyle,
        "screenimage",
        "info_found",
        Some("0"),
        Style,
        Carry,
    ),
    xml(
        "constant hatch_pattern_settings@hasTexture",
        CurrentStyle,
        "hatch_pattern_settings",
        "hasTexture",
        Some("0"),
        File,
        Carry,
    ),
    xml(
        "constant style item 7019",
        ListStyle,
        "item[7019]",
        "",
        Some(DEFAULT_HATCH_ITEM),
        Style,
        Carry,
    ),
    xml(
        "constant nprEdge image@id",
        CurrentStyle,
        "image",
        "id",
        None,
        File,
        ReportOnly,
    ),
    xml(
        "constant nprEdge image@id",
        ListStyle,
        "image",
        "id",
        None,
        Style,
        ReportOnly,
    ),
    // The base texture's number among the images of its material (§16.20).
    xml(
        "constant image@id",
        XmlDocument::Material,
        "image",
        "id",
        Some("1"),
        Material,
        ReportOnly,
    ),
    xml(
        "constant material@type",
        XmlDocument::Material,
        "material",
        "type",
        Some("0"),
        Material,
        Carry,
    ),
    xml(
        "constant layer material@type",
        LayerMaterial,
        "material",
        "type",
        Some("0"),
        Layer,
        Carry,
    ),
    xml(
        "constant layer material@hasTexture",
        LayerMaterial,
        "material",
        "hasTexture",
        Some("0"),
        Layer,
        Carry,
    ),
    xml(
        "constant layer material@colorizeType",
        LayerMaterial,
        "material",
        "colorizeType",
        Some("0"),
        Layer,
        Carry,
    ),
    xml(
        "constant layer material@workflow",
        LayerMaterial,
        "material",
        "workflow",
        None,
        Layer,
        ReportOnly,
    ),
    xml(
        "constant layer material pbrMR",
        LayerMaterial,
        "pbrMR",
        "",
        None,
        Layer,
        ReportOnly,
    ),
    xml(
        LAYER_DICTIONARIES,
        LayerMaterial,
        "AttributeDictionaries",
        "",
        None,
        Layer,
        Carry,
    ),
];

// ------------------------------------------------------- the stream table

const Z1: &[u8] = &[0];
const Z2: &[u8] = &[0, 0];
const Z4: &[u8] = &[0; 4];
const Z24: &[u8] = &[0; 24];

/// The bytes of `dimension_defaults` no setting holds, from release 4: the
/// offsets 1 to 13, 18 to 21, 23 to 26, 29 to 36, 38 to 45, 50 to 53 and 58
/// to 60 of the default block.
const DIMENSION_UNMODELLED: &[u8] = &[
    1, 5, 0, 0, 0, 10, 0, 0, 0, 1, 0, 0, 0, 10, 0, 0, 0, 255, 0, 0, 255, 51, 51, 51, 51, 51, 51,
    227, 63, 0, 0, 0, 0, 0, 0, 36, 64, 0, 0, 0, 255, 0, 0, 0,
];

const RENDERING_20_DEGREES: &[u8] = &0x3FD6_5718_4AE7_4488u64.to_le_bytes();

macro_rules! always {
    ($v:expr) => {
        Literal::At(|_| Some($v))
    };
}

/// A literal the release holds where `$when` says so.
macro_rules! when {
    ($when:ident, $v:expr) => {
        Literal::At(|r| r.$when().then_some($v))
    };
}

const fn stream(
    class: &'static str,
    field: StreamField,
    literal: Literal,
    owner: OwnerKind,
    handling: Handling,
) -> StreamConstant {
    StreamConstant {
        class,
        field,
        literal,
        owner,
        handling,
    }
}

/// One rendering field, in the view's block and in a scene's.
macro_rules! rendering {
    ($class:literal, $off:literal, $v:expr) => {{
        const V: &[u8] = $v;
        const L: Literal = Literal::At(|r| in_block(r, $off, V.len()).then_some(V));
        [
            stream($class, StreamField::RenderingView($off), L, File, Carry),
            stream($class, StreamField::RenderingScene($off), L, Scene, Carry),
        ]
    }};
}

/// Whether the release's display settings block holds the `len` bytes at
/// `off` of the 2017 one.
fn in_block(r: Release, off: usize, len: usize) -> bool {
    (r.rendering_parts().iter()).any(|&(a, b)| a <= off && off.saturating_add(len) <= b)
}

/// The first `n` bytes of a constant.
// bound: `n` is the length of a field in a release, which the table's
// rows keep within the constant that fills it, outside the `mutation`
// feature.
#[allow(clippy::indexing_slicing)]
fn first(bytes: &'static [u8], n: usize) -> &'static [u8] {
    &bytes[..n]
}

/// The drawing base of an axes record: hidden, casts, receives, soft,
/// smooth and, where the release holds it, locked.
fn axes_drawbase(r: Release) -> Option<&'static [u8]> {
    let n = if r.drawbase_has_locked() { 6 } else { 5 };
    Some(first(&[0, 1, 1, 0, 0, 0], n))
}

const R55: [StreamConstant; 2] = rendering!("constant stream rendering +55", 55, Z1);
const R57: [StreamConstant; 2] = rendering!("constant stream rendering +57", 57, Z4);
const R109: [StreamConstant; 2] = rendering!("constant stream rendering +109", 109, &[1, 0, 0, 0]);
const R164: [StreamConstant; 2] = rendering!("constant stream rendering +164", 164, &[1]);
const R165: [StreamConstant; 2] =
    rendering!("constant stream rendering +165", 165, RENDERING_20_DEGREES);
const R173: [StreamConstant; 2] = rendering!("constant stream rendering +173", 173, &[1]);

use StreamField as F;

pub(crate) const STREAM: &[StreamConstant] = &[
    stream(
        "constant Material17.solid_b",
        F::MaterialSolidB,
        always!(Z1),
        Material,
        Carry,
    ),
    stream(
        "constant Material17.empty",
        F::MaterialEmpty,
        always!(b""),
        Material,
        Carry,
    ),
    stream(
        "constant Texture17.b",
        F::TextureB,
        when!(texture_has_byte, Z1),
        Material,
        Carry,
    ),
    stream(
        "constant Texture17.attrs",
        F::TextureAttrs,
        Literal::Derived,
        Material,
        ReportOnly,
    ),
    stream(
        "constant Texture17.c",
        F::TextureC,
        Literal::Derived,
        Material,
        Carry,
    ),
    // The place of an attribute pointer: a second id follows (§8.3). A
    // back-reference to the layer's own container is expected too.
    stream(
        "constant Layer17.zero",
        F::LayerZero,
        when!(layer_has_words, Z2),
        Layer,
        ReportOnly,
    ),
    stream(
        "constant Layer17.two",
        F::LayerTwo,
        always!(&[0, 1]),
        Layer,
        Carry,
    ),
    stream(
        "constant Layer17.empty",
        F::LayerEmpty,
        always!(b""),
        Layer,
        Carry,
    ),
    stream(
        "constant Layer17.kind",
        F::LayerKind,
        always!(Z4),
        Layer,
        Carry,
    ),
    stream(
        "constant Layer17.colorize",
        F::LayerColorize,
        always!(Z4),
        Layer,
        Carry,
    ),
    stream(
        "constant Layer17.internal",
        F::LayerInternal,
        Literal::Derived,
        Layer,
        Carry,
    ),
    // A back-reference to the style's own attribute container is expected
    // too (§16.8); the writer writes 0 for it.
    stream(
        "constant LineStyle17.zero",
        F::LineStyleZero,
        Literal::At(|r| (r.has_line_styles() && r.line_style_has_second_id()).then_some(Z2)),
        File,
        ReportOnly,
    ),
    stream(
        "constant LineStyle17.scales",
        F::LineStyleScales,
        when!(
            has_line_styles,
            &[
                0, 0, 0, 0, 0, 0, 0xf0, 0x3f, 0, 0, 0, 0, 0, 0, 0xf0, 0x3f, 0, 0, 0, 0, 0, 0, 0xf0,
                0x3f
            ]
        ),
        File,
        Carry,
    ),
    stream(
        "constant LineStyle17.name",
        F::LineStyleName,
        Literal::PerOrdinal(STOCK_NAMES),
        File,
        Carry,
    ),
    stream(
        "constant LineStyle17.pattern",
        F::LineStylePattern,
        Literal::PerOrdinal(STOCK_PATTERNS),
        File,
        Carry,
    ),
    stream(
        "constant LineStyle17.pid2",
        F::LineStylePid2,
        Literal::Derived,
        File,
        ReportOnly,
    ),
    stream(
        "constant line style list length",
        F::LineStyleCount,
        Literal::Derived,
        File,
        ReportOnly,
    ),
    stream(
        "constant line style list order",
        F::LineStyleOrder,
        Literal::Derived,
        File,
        ReportOnly,
    ),
    stream(
        "constant Curve17.b",
        F::CurveB,
        always!(Z1),
        Entities(E::Curve),
        Carry,
    ),
    stream(
        "constant ArcCurve17.head[0]",
        F::ArcCurveHead0,
        always!(Z1),
        Entities(E::Curve),
        Carry,
    ),
    stream(
        "constant ArcCurve17.head[1..5]",
        F::ArcCurveCount,
        Literal::Derived,
        Entities(E::Curve),
        ReportOnly,
    ),
    stream(
        "constant Anchor17.four",
        F::AnchorFour,
        always!(&[4, 0, 0, 0]),
        Entities(E::Anchored),
        Carry,
    ),
    stream(
        "constant Text17.one",
        F::TextOne,
        always!(&[1, 0, 0, 0]),
        Entities(E::Text),
        Carry,
    ),
    stream(
        "constant Text17.a",
        F::TextA,
        always!(&[1]),
        Entities(E::Text),
        Carry,
    ),
    stream(
        "constant Text17.b",
        F::TextB,
        always!(Z1),
        Entities(E::Text),
        Carry,
    ),
    stream(
        "constant Text17.tail",
        F::TextTail,
        always!(Z4),
        Entities(E::Text),
        Carry,
    ),
    stream(
        "constant Text17.tail[1]",
        F::TextTailHidden,
        Literal::Derived,
        Entities(E::Text),
        Carry,
    ),
    stream(
        "constant Ftc17.zero",
        F::FtcZero,
        always!(Z4),
        Entities(E::Face),
        Carry,
    ),
    stream(
        "constant Loop17.c[0]",
        F::LoopOuter,
        Literal::Derived,
        Entities(E::Face),
        ReportOnly,
    ),
    stream(
        "constant Scene17.one",
        F::SceneOne,
        Literal::At(|r| (!r.scene_has_photo()).then_some(&[1])),
        Scene,
        Carry,
    ),
    stream(
        "constant Scene17.thumb_kind",
        F::SceneThumbKind,
        Literal::Derived,
        Scene,
        ReportOnly,
    ),
    stream(
        "constant Scene17.thumb_flags[1]",
        F::SceneThumbFlag,
        Literal::Derived,
        Scene,
        ReportOnly,
    ),
    stream(
        "constant Style17.three",
        F::StyleThree,
        when!(has_styles, &[3, 0, 0, 0]),
        Style,
        Carry,
    ),
    stream(
        "constant Style17.empty",
        F::StyleEmpty,
        when!(has_styles, b""),
        Style,
        Carry,
    ),
    stream(
        "constant Watermark17.zero",
        F::WatermarkZero,
        when!(has_styles, Z1),
        Style,
        Carry,
    ),
    stream(
        "watermark background byte",
        F::WatermarkBackground,
        Literal::Derived,
        Style,
        Carry,
    ),
    stream(
        "constant BackgroundImage17.zero",
        F::PhotoZero,
        when!(photo_has_size, Z4),
        Scene,
        Carry,
    ),
    stream(
        "constant BackgroundImage17.zero2",
        F::PhotoZero2,
        when!(photo_has_size, Z4),
        Scene,
        Carry,
    ),
    stream(
        "constant BackgroundImage17.one",
        F::PhotoOne,
        always!(&[1]),
        Scene,
        Carry,
    ),
    stream(
        "constant BackgroundImage17.tail",
        F::PhotoTail,
        Literal::At(|r| {
            r.photo_has_size()
                .then(|| first(&[0u8; 36], r.photo_tail_len()))
        }),
        Scene,
        Carry,
    ),
    stream(
        "constant Shadow17.tail[13]",
        F::ShadowTail,
        always!(Z1),
        Scene,
        Carry,
    ),
    stream(
        "constant Camera17.one",
        F::CameraOne,
        when!(camera_is_object, &[1, 0]),
        Camera,
        Carry,
    ),
    stream(
        "constant Camera17.body[105..129]",
        F::CameraBody,
        always!(Z24),
        Camera,
        Carry,
    ),
    stream(
        "constant Drawbase.locked",
        F::DrawbaseLocked,
        when!(drawbase_has_locked, Z1),
        Entities(E::Drawn),
        Carry,
    ),
    stream(
        "constant Drawbase.soft",
        F::DrawbaseSoft,
        always!(Z1),
        Entities(E::Drawn),
        Carry,
    ),
    stream(
        "constant Drawbase.smooth",
        F::DrawbaseSmooth,
        always!(Z1),
        Entities(E::Drawn),
        Carry,
    ),
    // The block has the layout of a `CLayerGroup` (§14.5): the preamble's
    // attribute pointer and id mask before the name, and the count of the
    // layers after the folder list.
    stream(
        "constant Space.groups",
        F::SpaceGroups,
        when!(space_has_groups, &[0; 7]),
        Definition,
        ReportOnly,
    ),
    stream(
        "constant Space.groups",
        F::SpaceGroups,
        when!(space_has_groups, &[0; 7]),
        File,
        ReportOnly,
    ),
    stream(
        "constant Space.groups.3[4..6]",
        F::SpaceGroupsTail,
        when!(space_has_groups, Z2),
        Definition,
        Carry,
    ),
    stream(
        "constant Space.groups.3[4..6]",
        F::SpaceGroupsTail,
        when!(space_has_groups, Z2),
        File,
        Carry,
    ),
    stream(
        "constant Space.drawbase",
        F::SpaceDrawbase,
        Literal::Derived,
        Definition,
        Carry,
    ),
    stream(
        "constant Space.drawbase",
        F::SpaceDrawbase,
        Literal::Derived,
        File,
        Carry,
    ),
    stream(
        "constant AttrNamed.four",
        F::AttrNamedFour,
        when!(has_attributes, Z4),
        File,
        ReportOnly,
    ),
    stream(
        "constant Dib.quality",
        F::DibQuality,
        when!(dib_has_quality, &[70, 0, 0, 0]),
        File,
        Carry,
    ),
    stream(
        "constant Dib.quality",
        F::DibQuality,
        when!(dib_has_quality, &[70, 0, 0, 0]),
        Definition,
        Carry,
    ),
    stream(
        "constant Dib.quality",
        F::DibQuality,
        when!(dib_has_quality, &[70, 0, 0, 0]),
        Scene,
        Carry,
    ),
    stream(
        "constant Dib.quality",
        F::DibQuality,
        when!(dib_has_quality, &[70, 0, 0, 0]),
        Style,
        Carry,
    ),
    stream(
        "constant Dib.subtype",
        F::DibSubtype,
        Literal::Derived,
        File,
        Carry,
    ),
    stream(
        "constant Dib.subtype",
        F::DibSubtype,
        Literal::Derived,
        Definition,
        Carry,
    ),
    stream(
        "constant Dib.subtype",
        F::DibSubtype,
        Literal::Derived,
        Scene,
        Carry,
    ),
    stream(
        "constant Dib.subtype",
        F::DibSubtype,
        Literal::Derived,
        Style,
        Carry,
    ),
    stream(
        "constant Dib.subtype",
        F::DibSubtype,
        Literal::Derived,
        Material,
        Carry,
    ),
    stream(
        "constant material Dib.quality",
        F::DibQualityMaterial,
        Literal::Derived,
        Material,
        Carry,
    ),
    stream(
        "constant Axes17.shown",
        F::AxesShownModel,
        always!(Z1),
        File,
        Carry,
    ),
    stream(
        "constant Axes17.drawbase",
        F::AxesDrawbaseModel,
        Literal::At(axes_drawbase),
        File,
        Carry,
    ),
    stream(
        "constant Axes17.drawbase",
        F::AxesDrawbaseScene,
        Literal::At(axes_drawbase),
        Scene,
        Carry,
    ),
    stream(
        "constant scene Axes17.shown",
        F::AxesShownScene,
        Literal::Derived,
        Scene,
        ReportOnly,
    ),
    stream(
        "constant File17.doc_type",
        F::DocType,
        always!(b"SketchUp Model"),
        File,
        Carry,
    ),
    stream(
        "constant File17.b15",
        F::B15,
        Literal::At(|r| {
            const B15: [u8; 15] = [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            Some(first(&B15, r.thumbnail_run_len()))
        }),
        File,
        Carry,
    ),
    stream(
        "constant File17.options_name",
        F::OptionsName,
        always!(b""),
        File,
        Carry,
    ),
    stream(
        "constant File17.root[0]",
        F::Root0,
        always!(&[2, 0, 0, 0]),
        File,
        Carry,
    ),
    stream(
        "constant File17.root[1]",
        F::Root1,
        always!(&[0xb0, 0x04, 0, 0]),
        File,
        Carry,
    ),
    stream(
        "constant File17.root[4]",
        F::Root4,
        Literal::At(|r| (r.root_words() >= 5).then_some(Z4)),
        File,
        Carry,
    ),
    stream(
        "constant File17.z70",
        F::Z70,
        Literal::At(|r| {
            let n = if r.option_sets_after_axes() {
                63usize.saturating_add(r.options_tail_len())
            } else {
                r.run_len(70)
            };
            Some(first(&[0u8; 70], n))
        }),
        File,
        Carry,
    ),
    // The place and the length of a list's entity preamble (§4), whose
    // first word is an attribute pointer.
    stream(
        "constant File17.fonts_pre",
        F::FontsPre,
        Literal::At(|r| (r.space_run_len() > 0).then(|| first(&[0u8; 3], r.run_len(3)))),
        File,
        ReportOnly,
    ),
    stream(
        "constant File17.zero",
        F::Zero,
        when!(has_styles, Z4),
        File,
        Carry,
    ),
    stream(
        "constant File17.dimension_defaults",
        F::DimensionDefaults,
        Literal::At(|r| {
            let end = r.dimension_defaults_range().1;
            let n = dimension_offsets().filter(|&o| o < end).count();
            Some(first(DIMENSION_UNMODELLED, n))
        }),
        File,
        Carry,
    ),
    stream(
        "constant File17.text_defaults",
        F::TextDefaults,
        always!(&[1, 0, 0, 0, 0, 1]),
        File,
        Carry,
    ),
    stream(
        "constant File17.view_photo",
        F::ViewPhoto,
        Literal::Derived,
        File,
        Carry,
    ),
    stream(
        "constant File17.tail_count",
        F::TailCount,
        Literal::Derived,
        File,
        Carry,
    ),
    R55[0],
    R55[1],
    R57[0],
    R57[1],
    R109[0],
    R109[1],
    R164[0],
    R164[1],
    R165[0],
    R165[1],
    R173[0],
    R173[1],
    stream(
        "constant stream rendering +206",
        F::RenderingView(206),
        Literal::At(|r| Some(first(&RENDERING_TAIL, r.rendering_tail_len()))),
        File,
        Carry,
    ),
];

// ------------------------------------------------------------- the lookups

/// The bytes the archive writer emits for the row named `class`.
// bound: the callers name rows of the table, so a missing row is a table edit.
#[allow(clippy::panic)]
pub(crate) fn archive_bytes(class: &str) -> &'static [u8] {
    ARCHIVE
        .iter()
        .find_map(|r| match r.written {
            Written::Bytes(b) if r.class == class => Some(b),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no byte row named {class}"))
}

/// The values the archive writer emits per position of the row `class`.
// bound: the callers name rows of the table, so a missing row is a table edit.
#[allow(clippy::panic)]
pub(crate) fn archive_per_ordinal(class: &str) -> &'static [&'static [u8]] {
    ARCHIVE
        .iter()
        .find_map(|r| match r.written {
            Written::PerOrdinal(v) if r.class == class => Some(v),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no per-ordinal row named {class}"))
}

/// The literal of the XML row at `document`, `element` and `attribute`.
// bound: the callers name rows of the table, so a missing row is a table edit.
#[allow(clippy::panic)]
pub(crate) fn xml_value(document: XmlDocument, element: &str, attribute: &str) -> &'static str {
    XML.iter()
        .find(|r| r.document == document && r.element == element && r.attribute == attribute)
        .and_then(|r| r.value)
        .unwrap_or_else(|| panic!("no XML literal for {element}@{attribute}"))
}

/// The literal of a stream field in `release`; `None` where the release
/// does not store the field.
// bound: the callers name fields of the table, so a missing field is a table edit.
#[allow(clippy::panic)]
pub(crate) fn stream_literal(field: StreamField, release: Release) -> Option<&'static [u8]> {
    match STREAM.iter().find(|r| r.field == field).map(|r| r.literal) {
        Some(Literal::At(f)) => f(release),
        _ => panic!("no stream literal for {field:?}"),
    }
}

/// The values of a stream field that is one per position, in order.
// bound: the callers name fields of the table, so a missing field is a table edit.
#[allow(clippy::panic)]
pub(crate) fn stream_per_ordinal(field: StreamField) -> &'static [&'static [u8]] {
    match STREAM.iter().find(|r| r.field == field).map(|r| r.literal) {
        Some(Literal::PerOrdinal(v)) => v,
        _ => panic!("no per-ordinal stream literal for {field:?}"),
    }
}

/// The stored bytes of a stream field in `release`, zeros where the release
/// lacks the field.
// bound: every stored literal of a N-byte field is N bytes long, by the table.
#[allow(clippy::panic)]
pub(crate) fn stream_bytes<const N: usize>(field: StreamField, release: Release) -> [u8; N] {
    stream_literal(field, release).map_or([0; N], |b| {
        b.try_into()
            .unwrap_or_else(|_| panic!("{field:?} holds {} bytes, not {N}", b.len()))
    })
}

/// The bytes after the view's display settings block (§4), from release 6;
/// before it the first four. They count as offset `RENDERING_LEN` on.
pub(crate) const RENDERING_TAIL: [u8; 8] = [0, 0, 0, 0, 1, 0, 0, 0];

/// The view's display settings fields the table holds: the offset of each in
/// the 2017 block and its length.
pub(crate) fn rendering_fields() -> Vec<(usize, usize)> {
    STREAM
        .iter()
        .filter_map(|r| match (r.field, r.literal) {
            (StreamField::RenderingView(off), Literal::At(f))
                if off < crate::stream_file::RENDERING_LEN =>
            {
                f(Release::R6).map(|b| (off, b.len()))
            }
            _ => None,
        })
        .collect()
}

/// Writes the table's view fields into a display settings block.
// bound: the guard keeps a row's offset below `RENDERING_LEN`, the size of
// the block, and no row's field crosses its end.
#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
pub(crate) fn rendering_overlay(block: &mut [u8]) {
    for r in STREAM {
        if let (StreamField::RenderingView(off), Literal::At(f)) = (r.field, r.literal) {
            if let (true, Some(b)) = (off < crate::stream_file::RENDERING_LEN, f(Release::R6)) {
                block[off..off + b.len()].copy_from_slice(b);
            }
        }
    }
}

/// The offsets of `dimension_defaults` no setting holds.
fn dimension_offsets() -> impl Iterator<Item = usize> {
    (1..14)
        .chain(18..22)
        .chain(23..27)
        .chain(29..37)
        .chain(38..46)
        .chain(50..54)
        .chain(58..61)
}

/// The bytes of `dimension_defaults` no setting holds, those a release
/// stores first.
// bound: every offset is below 61.
#[allow(clippy::indexing_slicing)]
pub(crate) fn dimension_unmodelled(block: &[u8; 61]) -> Vec<u8> {
    dimension_offsets().map(|o| block[o]).collect()
}

/// Writes `held` in their places.
// bound: every offset is below 61.
#[allow(clippy::indexing_slicing)]
pub(crate) fn put_dimension_unmodelled(block: &mut [u8; 61], held: &[u8]) {
    for (o, &b) in dimension_offsets().zip(held) {
        block[o] = b;
    }
}

/// The offsets of `text_defaults` no setting holds.
const TEXT_OFFSETS: [usize; 6] = [4, 5, 6, 7, 8, 13];

/// The bytes of `text_defaults` no setting holds.
// bound: every offset is below 22.
#[allow(clippy::indexing_slicing)]
pub(crate) fn text_unmodelled(block: &[u8; 22]) -> [u8; 6] {
    TEXT_OFFSETS.map(|o| block[o])
}

/// Writes `held` in their places.
// bound: every offset is below 22.
#[allow(clippy::indexing_slicing)]
pub(crate) fn put_text_unmodelled(block: &mut [u8; 22], held: &[u8; 6]) {
    for (o, &b) in TEXT_OFFSETS.iter().zip(held) {
        block[*o] = b;
    }
}

/// The archive record a stream rendering field pairs with, by its offset in
/// the 2017 block.
pub(crate) fn rendering_pair(off17: usize) -> Option<u16> {
    match off17 {
        109 => Some(0x7364),
        164 => Some(0x7379),
        165 => Some(0x737A),
        173 => Some(0x737B),
        _ => None,
    }
}

#[cfg(test)]
mod gates {
    //! Which release stores which stream field, typed apart from the table
    //! and held against it and against the committed files.
    use super::*;
    use crate::patch::{patch_constant, read_constant};

    /// The stored length of the field at release `n` (20xx as xx), `None`
    /// where the release has no such field; `usual` where it does not vary.
    fn stored(class: &str, n: u8, usual: usize) -> Option<usize> {
        let from = |first: u8| (n >= first).then_some(usual);
        match class {
            "constant Drawbase.locked" => from(5),
            "constant Layer17.zero" | "constant Camera17.one" | "constant AttrNamed.four" => {
                from(4)
            }
            "constant Style17.three"
            | "constant Style17.empty"
            | "constant Watermark17.zero"
            | "constant Dib.quality"
            | "constant File17.zero" => from(6),
            "constant stream rendering +55" => from(5),
            "constant stream rendering +109" => from(6),
            "constant BackgroundImage17.zero" | "constant BackgroundImage17.zero2" => from(7),
            "constant BackgroundImage17.tail" => (n >= 7).then_some(if n >= 8 { 36 } else { 32 }),
            "constant Texture17.b" | "constant File17.root[4]" => from(17),
            "constant LineStyle17.scales" => from(19),
            "constant LineStyle17.zero" => (n == 19).then_some(usual),
            "constant Space.groups" | "constant Space.groups.3[4..6]" => from(20),
            "constant Scene17.one" => (n < 6).then_some(usual),
            "constant stream rendering +206" => Some(if n >= 6 { 8 } else { 4 }),
            "constant File17.b15" => Some(match n {
                3 => 7,
                4..=6 => 10,
                7..=16 => 14,
                _ => 15,
            }),
            "constant File17.z70" => Some(match n {
                3 => 67,
                4..=16 => 69,
                _ => 70,
            }),
            "constant File17.fonts_pre" => (n >= 4).then_some(if n >= 17 { 3 } else { 2 }),
            "constant File17.dimension_defaults" => Some(match n {
                3 => 41,
                4..=16 => 43,
                _ => 44,
            }),
            "constant Axes17.drawbase" => Some(if n >= 5 { 6 } else { 5 }),
            _ => Some(usual),
        }
    }

    const RELEASES: [(&str, u8, Release); 14] = [
        ("3", 3, Release::R3),
        ("4", 4, Release::R4),
        ("5", 5, Release::R5),
        ("6", 6, Release::R6),
        ("7", 7, Release::R7),
        ("8", 8, Release::R8),
        ("2013", 13, Release::R2013),
        ("2014", 14, Release::R2014),
        ("2015", 15, Release::R2015),
        ("2016", 16, Release::R2016),
        ("2017", 17, Release::R2017),
        ("2018", 18, Release::R2018),
        ("2019", 19, Release::R2019),
        ("2020", 20, Release::R2020),
    ];

    /// The row's literal is there exactly where the release stores the
    /// field, with the stored length.
    #[test]
    fn a_literal_is_absent_where_the_release_lacks_the_field() {
        let mut wrong = Vec::new();
        for (dir, n, release) in RELEASES {
            for row in STREAM {
                let Literal::At(f) = row.literal else {
                    continue;
                };
                let usual = f(Release::R2020).or(f(Release::R2019)).or(f(Release::R5));
                let usual = usual.expect("a release holding the field").len();
                let held = f(release).map(<[u8]>::len);
                if held != stored(row.class, n, usual) {
                    wrong.push(format!("{dir} {}: {held:?}", row.class));
                }
            }
        }
        wrong.dedup();
        assert_eq!(wrong, Vec::<String>::new());
    }

    /// The instrument finds a field only where the release stores it, and
    /// what it patches there is in the file it writes.
    #[test]
    fn a_stored_field_reads_back_patched() {
        let mut wrong = Vec::new();
        let mut reached = std::collections::BTreeSet::new();
        for (dir, n, _) in RELEASES {
            let root = format!("{}/../../corpus/{dir}", env!("CARGO_MANIFEST_DIR"));
            for name in ["box.skp", "match-photo.skp", "layer-linestyle.skp"] {
                let Ok(bytes) = std::fs::read(format!("{root}/{name}")) else {
                    continue;
                };
                for row in STREAM {
                    if !matches!(row.literal, Literal::At(_)) {
                        continue;
                    }
                    let Ok(mut value) = read_constant(&bytes, row.class, 0) else {
                        continue;
                    };
                    reached.insert(row.class);
                    // The group block's last byte is by class version.
                    let len = (row.field != StreamField::SpaceGroupsTail).then_some(value.len());
                    if len.is_some_and(|l| stored(row.class, n, l) != Some(l)) {
                        wrong.push(format!("{dir}/{name} {}: {} bytes", row.class, value.len()));
                    }
                    match value.first_mut() {
                        Some(b) => *b ^= 1,
                        None => value.push(b'x'),
                    }
                    let back = patch_constant(&bytes, row.class, 0, &value)
                        .and_then(|out| read_constant(&out, row.class, 0));
                    if back.ok().as_ref() != Some(&value) {
                        wrong.push(format!("{dir}/{name} {}: not read back", row.class));
                    }
                }
            }
        }
        wrong.dedup();
        assert_eq!(wrong, Vec::<String>::new());
        assert!(reached.len() > 40, "{reached:?}");
    }
}

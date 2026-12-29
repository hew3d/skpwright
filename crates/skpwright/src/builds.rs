//! The build table of the 2026-container writer. A file of releases 2021
//! to 2027 differs from another by the build that wrote it: which records
//! it holds, a few values of `meta/meta.dat` and the history entry. Each
//! row is one build, on one line (desktop or web), measured from saves of
//! that build; a row of fewer than three saves is marked candidate, and so
//! is the empty `0x6f` of a row of 2021 to 2025 no save of which holds it
//! empty.

use crate::ctx::Container;
use crate::model::RawModel;
use crate::release::Release;

/// The option set (`0x61aa`) that some builds do not write.
pub(crate) const PRINT_OPTIONS: &str = "PrintOptions";

// The rules a row can have, one bit each. A rule that is off means the
// records of `GATED_RECORDS` with that bit, or the value named, are left
// out.

/// `meta/meta.dat` holds `0x79`.
pub(crate) const META_79: u32 = 1 << 0;
/// The `ModelProperties` dictionary holds `IsLive`.
pub(crate) const IS_LIVE: u32 = 1 << 1;
pub(crate) const PAINT_FLAG: u32 = 1 << 2;
pub(crate) const CHILD_MARKER: u32 = 1 << 3;
pub(crate) const ZERO_63: u32 = 1 << 4;
pub(crate) const BOX_FLAG: u32 = 1 << 5;
/// Ambient occlusion on, its distance and intensity (the other three
/// settings come with [`SECTION_214`]).
pub(crate) const AMBIENT_OCCLUSION: u32 = 1 << 6;
pub(crate) const CONTAINER_FLAG: u32 = 1 << 7;
/// The environment section.
pub(crate) const SECTION_210: u32 = 1 << 8;
/// Every history entry holds a build word (`0xcd`).
pub(crate) const HISTORY_BUILD: u32 = 1 << 9;
/// A page that saves the environment property holds `0x715b`.
pub(crate) const PAGE_715B: u32 = 1 << 10;
pub(crate) const SECTION_214: u32 = 1 << 11;
pub(crate) const SECTION_213: u32 = 1 << 12;
/// A page holds `0x715c`.
pub(crate) const PAGE_715C: u32 = 1 << 13;
/// The records only rows of 27 hold: the hatch list, the procedure
/// registry, the coordinate reference system and, in every rendering
/// record, the hatch settings and the default section fill style.
pub(crate) const RECORDS_27: u32 = 1 << 14;
/// A material may hold a preview: record `0x32ce` and the member
/// `thumbnail.jpg` it names (§16.6).
pub(crate) const MATERIAL_THUMBNAIL: u32 = 1 << 15;
/// A layer's color material may hold a preview too, at a row that also has
/// [`MATERIAL_THUMBNAIL`]: the rows of which a save holds one.
pub(crate) const LAYER_PREVIEW: u32 = 1 << 16;
/// A face may hold bit `0x40` of its flags `0x07d3` (undecoded): the rows of
/// which a save holds one. A face read with it keeps it; a new face is
/// written with it clear.
pub(crate) const FACE_BITS: u32 = 1 << 17;

/// The records of `model.dat` a rule gates: (rule, parent tag, tag).
pub(crate) const GATED_RECORDS: &[(u32, u16, u16)] = &[
    (PAINT_FLAG, 0x733C, 0x7382),
    (CHILD_MARKER, 0x1388, 0x139E),
    (ZERO_63, 0x01F4, 0x0063),
    (ZERO_63, 0x01F9, 0x0063),
    (ZERO_63, 0x1770, 0x0063),
    (ZERO_63, 0x1771, 0x0063),
    (BOX_FLAG, 0x34BC, 0x34CE),
    (AMBIENT_OCCLUSION, 0x733C, 0x7383),
    (AMBIENT_OCCLUSION, 0x733C, 0x7385),
    (AMBIENT_OCCLUSION, 0x733C, 0x7386),
    (CONTAINER_FLAG, 0x1388, 0x139F),
    (SECTION_210, 0x01F4, 0x0210),
    (PAGE_715B, 0x7148, 0x715B),
    (SECTION_214, 0x01F4, 0x0214),
    (SECTION_214, 0x733C, 0x7389),
    (SECTION_214, 0x733C, 0x738A),
    (SECTION_214, 0x733C, 0x738B),
    (SECTION_213, 0x01F4, 0x0213),
    (PAGE_715C, 0x7148, 0x715C),
    (RECORDS_27, 0x01F4, 0x0211),
    (RECORDS_27, 0x01F4, 0x0215),
    (RECORDS_27, 0x0215, 0x7D82),
    (RECORDS_27, 0x01F4, 0x0218),
    (RECORDS_27, 0x733C, 0x7388),
    (RECORDS_27, 0x733C, 0x738C),
];

// The sets of rules that occur, each adding to the one before.
const R8: u32 = 0;
const R11: u32 = META_79 | IS_LIVE | PAINT_FLAG;
const R11_CHILD: u32 = R11 | CHILD_MARKER;
const R12: u32 = R11_CHILD | ZERO_63;
const R13: u32 = R12 | BOX_FLAG;
const R14: u32 = R13 | AMBIENT_OCCLUSION | MATERIAL_THUMBNAIL;
const R14_CONTAINER: u32 = R14 | CONTAINER_FLAG;
const R17: u32 = R14_CONTAINER | SECTION_210 | HISTORY_BUILD | PAGE_715B;
const R26: u32 = R17 | SECTION_214 | SECTION_213 | PAGE_715C;
const R27: u32 = R26 | RECORDS_27 | FACE_BITS;

/// How a row holds a style item id (decision 14): every confirmed save of
/// the build, some of them, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Held {
    Required,
    Optional,
    No,
}

/// The style items a 2026 document gives a value of its own, beyond those a
/// rendering-options record holds: (id, variant type, text). Every row of 26
/// and later writes [`crate::archive_xml::STYLE_CONSTANTS`]; an earlier row writes
/// these too where every save of it holds them.
/// The section fill (7015, 7016) is the constant here for a model that says
/// nothing of it; at rows of 26 and later a document without its own takes
/// the view's (`archive_xml::style_xml`), so the constant applies before 26.
pub(crate) const STYLE_CONSTANTS_BEFORE_26: [(u32, u32, &str); 4] = [
    (7015, 1, "0"),
    (7016, 4, "-16777216"),
    (8101, 1, "1"),
    (8104, 3, "32"),
];

/// Whether the model was last saved by the web app, by the last entry of
/// its save history.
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
pub(crate) fn saved_on_web(model: &RawModel) -> bool {
    model
        .save_history()
        .last()
        .is_some_and(|e| e.app == "SketchUp Web")
}

/// One build.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Row {
    /// The version label without its braces, also meta `0x75`.
    pub(crate) label: &'static str,
    /// Meta `0x74` and the header's revision byte.
    pub(crate) revision: u16,
    /// A save of the web app.
    pub(crate) web: bool,
    pub(crate) m76: u16,
    pub(crate) m77: u16,
    /// Meta `0x70`.
    pub(crate) m70: u8,
    /// The build word of the history entry a write appends.
    pub(crate) build_word: Option<u64>,
    rules: u32,
}

impl Row {
    pub(crate) fn has(&self, rule: u32) -> bool {
        self.rules & rule != 0
    }

    /// Whether only a model read from this build is written as it: the
    /// desktop builds of 26, whose release is written as the web's.
    pub(crate) fn read_only(&self) -> bool {
        self.major_minor().0 == 26 && !self.web
    }

    /// Whether this build holds the feature.
    pub(crate) fn holds(&self, what: crate::Feature) -> bool {
        what.first() <= self.major_minor()
    }

    /// How this build holds style item `id`. Rows of 26 and later keep
    /// every item the model carries.
    pub(crate) fn style_item(&self, id: u32) -> Held {
        use Held::{No, Optional, Required};
        let (major, _) = self.major_minor();
        // The default section fill style: in every style document of
        // `corpus/2027/n-base.skp`, in none of `corpus/2026`.
        if matches!(id, 7019 | 7020) {
            return if major >= 27 { Optional } else { No };
        }
        // Every confirmed save of these holds them in every style; of 26.0
        // one save each, a candidate.
        if (id == 8101 && matches!(self.label, "26.0.248" | "26.0.428" | "26.1.185"))
            || (id == 8104 && self.label == "26.1.185")
        {
            return Required;
        }
        if major >= 26 {
            let constant = crate::archive_xml::STYLE_CONSTANTS
                .iter()
                .any(|c| c.0 == id);
            return if constant { Required } else { Optional };
        }
        let required = |on: bool| if on { Required } else { No };
        let is = |labels: &[&str]| labels.contains(&self.label);
        match id {
            // The sketchy-edge strokes follow content at every row.
            crate::stream_file::ITEM_STROKES => Optional,
            1000..=1002 | 1004..=1012 | 1014..=1016 | 2001..=2008 | 4000..=4006 => Required,
            5000 | 5001 | 7000..=7005 | 7008 | 7010..=7018 | 8000..=8003 => Required,
            6000..=6004 | 7006 | 7007 if is(&["21.0.339"]) => Optional,
            4007 => required(major >= 23),
            8100 | 8102 | 8103 => required(major >= 24),
            // A style that carries 8101 or 8104 keeps it at every row of 24
            // and later (`corpus/2024/OVHD_PANEL_SUPPORT.skp` holds both).
            // Every confirmed save of `{25.0.634}` holds 8101; 1 of 7 lacks it
            // in some of its styles, which a style as read keeps.
            8101 if major >= 24 && (is(&["24.0.594"]) || (self.label == "24.0.0" && self.web)) => {
                Optional
            }
            8101 => required(major >= 24),
            8104 if is(&["24.0.595", "25.0.575"]) || (self.label == "24.0.0" && !self.web) => {
                Required
            }
            8104 if major >= 24 => Optional,
            8105..=8107 => required(is(&["24.0.483"])),
            _ => No,
        }
    }

    /// The option sets (`0x61aa`) a write holds, in order, for a model that
    /// carries none as read at this row: those most saves
    /// of the build hold, and for a desktop build of 21 to 25 with fewer
    /// than three saves those most saves of the line hold. A desktop build
    /// of 21 to 24 with one or two saves, all holding the same form, writes
    /// that form: the four sets of its own saves, without `PrintOptions`
    /// (`22.0.315`, `23.0.366`, `24.0.483`, `24.0.595`). `PrintOptions` is
    /// otherwise written empty (`corpus/2021/Clip2040_v1.skp`,
    /// `corpus/2025/SU_File.skp`, `corpus/2027/n-base.skp`).
    pub(crate) fn option_sets(&self) -> &'static [&'static str] {
        const UNITS: &str = "UnitsOptions";
        const PAGE: &str = "PageOptions";
        const SLIDESHOW: &str = "SlideshowOptions";
        const NAMED: &str = "NamedOptions";
        if self.web || self.major_minor().0 == 26 {
            &[PAGE, NAMED, SLIDESHOW, UNITS]
        } else if self.major_minor().0 >= 27 {
            &[NAMED, PAGE, PRINT_OPTIONS, SLIDESHOW, UNITS]
        } else if matches!(
            self.label,
            "21.0.392"
                | "21.1.298"
                | "21.1.331"
                | "22.0.315"
                | "22.0.353"
                | "23.0.366"
                | "24.0.483"
                | "24.0.595"
        ) {
            &[NAMED, PAGE, SLIDESHOW, UNITS]
        } else {
            &[UNITS, PAGE, SLIDESHOW, NAMED, PRINT_OPTIONS]
        }
    }

    /// Whether the label is `version` (major, minor, patch) or later.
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
    pub(crate) fn since(&self, version: (u32, u32, u32)) -> bool {
        numbers(self.label) >= version
    }

    /// The version label as the header holds it.
    pub(crate) fn version(&self) -> String {
        format!("{{{}}}", self.label)
    }

    /// The label's major and minor numbers.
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
    pub(crate) fn major_minor(&self) -> (u8, u8) {
        let mut n = self.label.split('.').map(|x| x.parse().unwrap_or(0));
        (n.next().unwrap_or(0), n.next().unwrap_or(0))
    }

    /// The application string of a build of this row's line labelled
    /// `label`.
    pub(crate) fn app_of(&self, label: &str) -> String {
        if self.web {
            "SketchUp Web".to_string()
        } else if self.label == "27.0.267" {
            // The one row whose saves are by the Qt application on macOS.
            format!("SketchUp Client (MacQt) {label}")
        } else if matches!(self.label, "26.0.428" | "26.1.188" | "26.2.242") {
            // Every confirmed save is by the application on macOS.
            format!("SketchUp Client (Mac) {label}")
        } else {
            format!("SketchUp Client (Windows) {label}")
        }
    }
}

/// The major, minor and patch numbers of a version label.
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
fn numbers(label: &str) -> (u32, u32, u32) {
    let mut n = label.split('.').map(|x| x.parse().unwrap_or(0));
    let mut next = || n.next().unwrap_or(0);
    (next(), next(), next())
}

const DESKTOP: bool = false;
const WEB: bool = true;

#[allow(clippy::too_many_arguments)]
const fn row(
    label: &'static str,
    revision: u16,
    web: bool,
    m76: u16,
    m77: u16,
    m70: u8,
    build_word: Option<u64>,
    rules: u32,
) -> Row {
    Row {
        label,
        revision,
        web,
        m76,
        m77,
        m70,
        build_word,
        rules,
    }
}

static ROWS: &[Row] = &[
    row("21.0.339", 8, DESKTOP, 21, 0, 1, None, R8),
    row("21.0.391", 8, DESKTOP, 21, 0, 1, None, R8),
    row("21.0.392", 8, DESKTOP, 21, 0, 1, None, R8), // 0x6f candidate
    row("21.1.0", 11, WEB, 21, 1, 1, None, R11_CHILD), // 0x6f candidate
    row("21.1.298", 11, DESKTOP, 21, 1, 1, None, R11), // 0x6f candidate
    row("21.1.299", 11, DESKTOP, 21, 1, 1, None, R11),
    row("21.1.331", 11, DESKTOP, 21, 1, 1, None, R11_CHILD), // 0x6f candidate
    row("21.1.332", 11, DESKTOP, 21, 1, 1, None, R11_CHILD), // 0x6f candidate
    row("22.0.0", 12, WEB, 22, 0, 1, None, R12),             // 0x6f candidate
    row("22.0.315", 12, DESKTOP, 22, 0, 1, None, R12),       // candidate, 0x6f candidate
    row("22.0.316", 12, DESKTOP, 22, 0, 1, None, R12),       // candidate, 0x6f candidate
    row("22.0.353", 13, DESKTOP, 22, 0, 1, None, R13),       // 0x6f candidate
    row("22.0.354", 13, DESKTOP, 22, 0, 1, None, R13),
    row("22.1.0", 13, WEB, 22, 2, 1, None, R13), // 0x6f candidate
    row("23.0.0", 13, WEB, 22, 5, 1, None, R13), // candidate, 0x6f candidate
    row("23.0.366", 13, DESKTOP, 22, 5, 1, None, R13), // candidate, 0x6f candidate
    row("23.0.397", 13, DESKTOP, 22, 5, 1, None, R13), // candidate
    row("23.0.419", 13, DESKTOP, 22, 5, 1, None, R13), // 0x6f candidate
    row("23.1.0", 13, WEB, 23, 2, 1, None, R13), // 0x6f candidate
    row("23.1.315", 13, DESKTOP, 23, 2, 1, None, R13),
    row("23.1.340", 13, DESKTOP, 23, 2, 1, None, R13), // candidate
    row("23.2.0", 13, WEB, 23, 3, 1, None, R13),       // 0x6f candidate
    row("24.0.0", 14, DESKTOP, 24, 1, 1, None, R14),   // candidate, 0x6f candidate
    row("24.0.0", 14, WEB, 24, 1, 1, None, R14 | LAYER_PREVIEW), // 0x6f candidate
    row("24.0.483", 14, DESKTOP, 24, 1, 1, None, R14), // candidate, 0x6f candidate
    row("24.0.484", 14, DESKTOP, 24, 1, 1, None, R14), // 0x6f candidate
    row("24.0.553", 14, DESKTOP, 24, 1, 1, None, R14), // candidate
    row("24.0.594", 14, DESKTOP, 24, 1, 1, None, R14_CONTAINER),
    row("24.0.595", 14, DESKTOP, 24, 1, 1, None, R14_CONTAINER), // candidate, 0x6f candidate
    row(
        "25.0.571",
        17,
        DESKTOP,
        24,
        2,
        1,
        Some(0x778b43b4c931b848),
        R17,
    ), // 0x6f candidate
    row(
        "25.0.575",
        17,
        DESKTOP,
        24,
        2,
        1,
        Some(0x7798dbb4c93d44ec),
        R17,
    ), // candidate, 0x6f candidate
    row(
        "25.0.634",
        17,
        DESKTOP,
        24,
        2,
        1,
        Some(0x20a8516f5cae893a),
        R17,
    ),
    row(
        "25.0.660",
        17,
        DESKTOP,
        24,
        2,
        1,
        Some(0x013d4d45ae09cc2a),
        R17,
    ), // candidate, 0x6f candidate
    // The desktop builds of 26 are read, never chosen ([`Row::read_only`]).
    // `PAGE_715B` and `PAGE_715C` are candidates at 26.0 and 26.1, no save
    // of which holds a page.
    // 1 of 1 confirmed saves outside the corpus: every value a candidate,
    // `SECTION_213` left out among them.
    row(
        "26.0.248",
        17,
        DESKTOP,
        25,
        3,
        1,
        Some(0x28af443e0ccc89ef),
        (R26 & !SECTION_213) | FACE_BITS,
    ),
    // 1 of 1 confirmed saves outside the corpus: every value a candidate,
    // `SECTION_213` left out among them.
    row(
        "26.0.428",
        17,
        DESKTOP,
        25,
        3,
        1,
        Some(0xaeb3918985f4947f),
        (R26 & !SECTION_213) | FACE_BITS,
    ),
    // 13 of 13 confirmed saves outside the corpus.
    row(
        "26.1.185",
        17,
        DESKTOP,
        25,
        4,
        1,
        Some(0xe440c081aeb76785),
        R26 | FACE_BITS,
    ),
    // 25 of 25 confirmed saves outside the corpus; a face bit in 10 of the
    // 24 that hold faces, a layer preview in 20.
    row(
        "26.1.188",
        17,
        DESKTOP,
        25,
        4,
        1,
        Some(0x579a1e1c9759d556),
        R26 | FACE_BITS | LAYER_PREVIEW,
    ),
    // Candidate: 2 of 2 confirmed saves outside the corpus, a layer preview
    // in 1.
    row(
        "26.1.189",
        17,
        DESKTOP,
        25,
        4,
        1,
        Some(0xe44e5881aec2f428),
        R26 | FACE_BITS | LAYER_PREVIEW,
    ),
    row(
        "26.2.0",
        17,
        WEB,
        26,
        1,
        1,
        Some(0x0000000006ac60d8),
        R26 | LAYER_PREVIEW,
    ),
    // 11 of 11 confirmed saves outside the corpus; a face bit in 10, a layer
    // preview in 4.
    row(
        "26.2.242",
        17,
        DESKTOP,
        26,
        1,
        1,
        Some(0xbb2d79ec27afde0e),
        R26 | FACE_BITS | LAYER_PREVIEW,
    ),
    // 11 of 11 confirmed saves outside the corpus; `0x70` is 0 in 9, a face
    // bit in none, a layer preview in 4.
    row(
        "26.2.243",
        17,
        DESKTOP,
        26,
        1,
        0,
        Some(0x006aa49a40f3e38e),
        R26 | LAYER_PREVIEW,
    ),
    // Candidate: the two saves `corpus/2027/attr-nested.skp` and
    // `corpus/pairs/webapp/box-from-2013.skp`.
    row("27.0.0", 18, WEB, 26, 4, 1, Some(0x0000000006ac60d8), R27),
    row(
        "27.0.267",
        18,
        DESKTOP,
        26,
        3,
        1,
        Some(0xb46a5c8db7a41a4f),
        R27,
    ),
];

const COUNT: usize = 43;

static BUILDS: [Build; COUNT] = {
    let mut all = [Build(0); COUNT];
    let mut i = 0;
    while i < COUNT {
        all[i] = Build(i as u8);
        i += 1;
    }
    all
};

/// One row of the build table: the build a 2026-container file is written
/// as ([`ArchiveTarget::Build`](crate::ArchiveTarget)). Public for the
/// tests and the examples that rebuild a file at its own row.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Build(u8);

impl Build {
    /// Every row, oldest first.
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
    pub fn rows() -> &'static [Build] {
        &BUILDS
    }

    /// The row a release is written as: `None` for a stream release.
    pub fn of_release(release: Release) -> Option<Build> {
        if release.container() != Container::Archive {
            return None;
        }
        // 2026 is the one year whose row is a web build.
        Build::find(release.version_string(), None, release == Release::R2026)
    }

    /// The row a model was read from: its label, revision and line, the
    /// last entry of its save history. A label the table lists at that
    /// revision on one line only takes that row, whatever line the entry
    /// suggests. `None` when they name no row.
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
    pub fn of_model(model: &RawModel) -> Option<Build> {
        if model.container != Container::Archive {
            return None;
        }
        let revision = Some(model.revision()?);
        let web = saved_on_web(model);
        Build::find(&model.version, revision, web)
            .or_else(|| Build::find(&model.version, revision, !web))
    }

    /// The row whose layout a model of a build the table does not list is
    /// written with at its own release. Among the rows of its release that
    /// have its model revision and stand on its side of every label gate:
    /// those of its line where there are any, and of them the one with the
    /// highest label not above the file's, else the lowest. A row that is
    /// [`Row::read_only`] stands for its own build alone. `None` when its
    /// build is listed ([`Build::of_model`]), it is of no release, or no row
    /// qualifies, as for a label its revision contradicts
    /// (`corpus/2027/rev-ver-25.skp`).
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
    pub(crate) fn of_unlisted(model: &RawModel) -> Option<Build> {
        use crate::archive_xml::{FITTING_SINCE, PBR_SINCE, WORKFLOW_SINCE};
        if Build::of_model(model).is_some() {
            return None;
        }
        let release = model
            .release()
            .filter(|r| r.container() == Container::Archive)?;
        let revision = model.revision()?;
        let web = saved_on_web(model);
        let label = numbers(model.version.strip_prefix('{')?.strip_suffix('}')?);
        let gates = [WORKFLOW_SINCE, FITTING_SINCE, PBR_SINCE];
        // The rows stand oldest first.
        let rows: Vec<(usize, &Row)> = (ROWS.iter().enumerate())
            .filter(|(_, r)| {
                !r.read_only()
                    && r.major_minor().0 == release.number()
                    && r.revision == revision
                    && gates.iter().all(|&g| r.since(g) == (label >= g))
            })
            .collect();
        let line = rows.iter().any(|(_, r)| r.web == web);
        let of_line = || rows.iter().filter(|(_, r)| !line || r.web == web);
        of_line()
            .rfind(|(_, r)| numbers(r.label) <= label)
            .or_else(|| of_line().next())
            .and_then(|&(i, _)| u8::try_from(i).ok().map(Build))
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
    fn find(version: &str, revision: Option<u16>, web: bool) -> Option<Build> {
        let label = version.strip_prefix('{')?.strip_suffix('}')?;
        ROWS.iter()
            .position(|r| {
                r.label == label && r.web == web && revision.is_none_or(|n| n == r.revision)
            })
            .and_then(|i| u8::try_from(i).ok().map(Build))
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
    pub(crate) fn row(self) -> &'static Row {
        // bound: a `Build` is made only from a position in `ROWS`.
        #[allow(clippy::indexing_slicing)]
        &ROWS[usize::from(self.0)]
    }

    /// The row `ArchiveTarget::ByContent` and `ArchiveTarget::Revision`
    /// write at revision 17 or 18.
    // bound: the build table holds the 2026 and 2027 rows.
    #[allow(clippy::expect_used)]
    pub(crate) fn of_revision(revision: crate::Revision) -> Build {
        let release = if revision >= crate::Revision::R18 {
            Release::R2027
        } else {
            Release::R2026
        };
        Build::of_release(release).expect("the 2026 and 2027 rows are in the table")
    }
}

/// The build mutation test's hook (`tests/mutation_builds.rs`): one value of
/// one row made wrong while the thread writes that row. The cell is the
/// thread's, so tests that set one may run beside others.
#[cfg(feature = "mutation")]
pub mod mutation {
    use std::cell::RefCell;

    use super::*;

    /// The boolean rules of the table, by name.
    pub const FLAGS: [(&str, u32); 18] = [
        ("meta-79", META_79),
        ("is-live", IS_LIVE),
        ("paint-flag", PAINT_FLAG),
        ("child-marker", CHILD_MARKER),
        ("zero-63", ZERO_63),
        ("box-flag", BOX_FLAG),
        ("ambient-occlusion", AMBIENT_OCCLUSION),
        ("container-flag", CONTAINER_FLAG),
        ("section-210", SECTION_210),
        ("history-build", HISTORY_BUILD),
        ("page-715b", PAGE_715B),
        ("section-213-0214", SECTION_214),
        ("section-213-0213", SECTION_213),
        ("page-715c", PAGE_715C),
        ("records-27", RECORDS_27),
        ("material-thumbnail", MATERIAL_THUMBNAIL),
        ("layer-preview", LAYER_PREVIEW),
        ("face-bits", FACE_BITS),
    ];

    /// The XML document a set-valued rule is about.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Xml {
        Material,
        Style,
    }

    /// One wrong value. Element and attribute names are local names.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Change {
        /// A rule of [`FLAGS`], the other way round.
        Flag(&'static str),
        Label,
        Revision,
        /// The desktop line for the web one, or the reverse.
        Line,
        M76,
        M77,
        M70,
        BuildWord,
        /// A style item left out of every `style.xml`.
        DropItem(u32),
        /// A style item added to every `style.xml`.
        AddItem(u32),
        /// An element's tags left out, its content kept.
        DropElement(Xml, String),
        /// An attribute left out of every element of a name.
        DropAttribute(Xml, String, String),
        /// An element no save holds, added under the root.
        AddElement(Xml),
    }

    thread_local! {
        static CELL: RefCell<Option<(Build, Change)>> = const { RefCell::new(None) };
    }

    /// Make one value of `build`'s row wrong for this thread's writes;
    /// `None` makes every row right again.
    pub fn set_mutation(cell: Option<(Build, Change)>) {
        CELL.with(|c| *c.borrow_mut() = cell);
    }

    fn change(build: Build) -> Option<Change> {
        CELL.with(|c| match &*c.borrow() {
            Some((b, change)) if *b == build => Some(change.clone()),
            _ => None,
        })
    }

    /// The row of `build` as it is written.
    // bound: the mutation test names only rules of FLAGS, which the table holds.
    #[allow(clippy::expect_used)]
    pub(crate) fn row(build: Build) -> Row {
        let mut row = *build.row();
        match change(build) {
            Some(Change::Flag(name)) => {
                let flag = FLAGS.iter().find(|f| f.0 == name);
                row.rules ^= flag.expect("a rule of FLAGS").1;
            }
            // A patch number no build has, so that nothing told by the
            // version changes with it.
            Some(Change::Label) => row.label = format!("{}9", row.label).leak(),
            Some(Change::Revision) => row.revision += 1,
            Some(Change::Line) => row.web = !row.web,
            Some(Change::M76) => row.m76 += 100,
            Some(Change::M77) => row.m77 += 100,
            Some(Change::M70) => row.m70 ^= 2,
            // Not the low bit: saves of one build hold words that differ
            // there.
            Some(Change::BuildWord) => row.build_word = row.build_word.map(|w| w ^ 1 << 32),
            _ => {}
        }
        row
    }

    /// Apply a change to a set of names or ids to the written XML.
    pub(crate) fn rewrite(build: Build, doc: &mut crate::ArchiveDocument) {
        let Some(change) = change(build) else { return };
        let file = match &change {
            Change::DropItem(_) | Change::AddItem(_) => "/style.xml",
            Change::DropElement(x, _) | Change::DropAttribute(x, ..) | Change::AddElement(x) => {
                match x {
                    Xml::Material => "/material.xml",
                    Xml::Style => "/style.xml",
                }
            }
            _ => return,
        };
        let names: Vec<String> = doc
            .entry_names()
            .iter()
            .filter(|n| n.ends_with(file))
            .map(|n| n.to_string())
            .collect();
        for name in names {
            let xml = String::from_utf8_lossy(doc.entry(&name).unwrap_or_default()).into_owned();
            doc.set_entry(&name, rewritten(&xml, &change).into_bytes());
        }
    }

    fn local(name: &str) -> &str {
        name.rsplit(':').next().unwrap_or(name)
    }

    fn rewritten(xml: &str, change: &Change) -> String {
        match change {
            Change::DropItem(id) => match xml.find(&format!("<sty:item id=\"{id}\">")) {
                Some(at) => {
                    let close = "</sty:item>";
                    let end = xml[at..].find(close).map_or(xml.len(), |e| at + e + close.len());
                    format!("{}{}", &xml[..at], &xml[end..])
                }
                None => xml.to_string(),
            },
            Change::AddItem(id) => xml.replacen(
                "</sty:style>",
                &format!(
                    "<sty:item id=\"{id}\"><t:variant type=\"4\">0</t:variant></sty:item></sty:style>"
                ),
                1,
            ),
            Change::AddElement(_) => match xml.rfind("</") {
                Some(at) => format!("{}<mutant/>{}", &xml[..at], &xml[at..]),
                None => xml.to_string(),
            },
            Change::DropElement(_, element) => each_tag(xml, |tag| {
                (tag_name(tag) == element).then(String::new)
            }),
            Change::DropAttribute(_, element, attribute) => each_tag(xml, |tag| {
                (tag_name(tag) == element && !tag.starts_with('/'))
                    .then(|| format!("<{}>", without(tag, attribute)))
            }),
            _ => xml.to_string(),
        }
    }

    /// `xml` with each tag `f` gives a replacement for replaced; `f` sees
    /// what stands between the angle brackets. The written XML escapes
    /// `>` in every value.
    fn each_tag(xml: &str, f: impl Fn(&str) -> Option<String>) -> String {
        let mut out = String::new();
        let mut rest = xml;
        while let Some(at) = rest.find('<') {
            out.push_str(&rest[..at]);
            let Some(end) = rest[at..].find('>') else {
                rest = &rest[at..];
                break;
            };
            let tag = &rest[at + 1..at + end];
            match f(tag) {
                Some(new) => out.push_str(&new),
                None => out.push_str(&rest[at..=at + end]),
            }
            rest = &rest[at + end + 1..];
        }
        out.push_str(rest);
        out
    }

    fn tag_name(tag: &str) -> &str {
        let tag = tag.trim_start_matches('/').trim_end_matches('/');
        local(tag.split(char::is_whitespace).next().unwrap_or(""))
    }

    /// A start tag without the attribute of a local name.
    fn without(tag: &str, attribute: &str) -> String {
        let mut at = 0;
        while let Some(eq) = tag[at..].find("=\"").map(|i| at + i) {
            let start = tag[..eq].rfind(char::is_whitespace).unwrap_or(0);
            let end = tag[eq + 2..].find('"').map_or(tag.len(), |i| eq + 3 + i);
            let key = tag[start..eq].trim();
            if !key.starts_with("xmlns") && local(key) == attribute {
                return format!("{}{}", &tag[..start], &tag[end..]);
            }
            at = end;
        }
        tag.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_distinct_and_the_releases_name_them() {
        for (i, a) in ROWS.iter().enumerate() {
            assert!(
                !ROWS[..i]
                    .iter()
                    .any(|b| (b.label, b.revision, b.web) == (a.label, a.revision, a.web)),
                "{}",
                a.label
            );
        }
        for r in Release::ARCHIVE {
            let row = Build::of_release(r).unwrap().row();
            assert_eq!(row.version(), r.version_string());
            assert_eq!(row.major_minor().0, r.number());
        }
    }

    /// The write chooses between a file's own row and its release's public
    /// row by what each leaves out (`row_holds_more`), which sees only some
    /// ways two rows differ. A difference not named here needs a decision
    /// on whether that comparison sees it.
    #[test]
    fn rows_of_one_release_differ_only_in_the_named_ways() {
        use crate::archive_xml::{FITTING_SINCE, PBR_SINCE, WORKFLOW_SINCE};
        const RULES: u32 = META_79
            | IS_LIVE
            | PAINT_FLAG
            | CHILD_MARKER
            | BOX_FLAG
            | CONTAINER_FLAG
            | LAYER_PREVIEW
            // It holds a constant alone, so no content is lost with it.
            | SECTION_213
            // The write counts the face bits a row leaves out.
            | FACE_BITS;
        let items = |id: u32| matches!(id, 6000..=6004 | 7006 | 7007 | 8101 | 8104..=8107);
        for a in ROWS {
            for b in ROWS
                .iter()
                .filter(|b| b.major_minor().0 == a.major_minor().0)
            {
                let what = format!("{} and {}", a.label, b.label);
                assert_eq!((a.rules ^ b.rules) & !RULES, 0, "{what}: rules");
                for id in (1000..10000).filter(|&id| !items(id)) {
                    assert_eq!(a.style_item(id), b.style_item(id), "{what}: item {id}");
                }
                // Each label gate, and whether it may split a release.
                for (gate, splits) in [
                    (WORKFLOW_SINCE, true),
                    (FITTING_SINCE, true),
                    (PBR_SINCE, false),
                ] {
                    let same = a.since(gate) == b.since(gate);
                    assert!(splits || same, "{what}: {gate:?}");
                }
            }
        }
    }
}

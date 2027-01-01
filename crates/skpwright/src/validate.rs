//! What SketchUp does with what a model holds: [`Model::validate`] and the
//! findings it gives.
//!
//! An [`Effect`] is what SketchUp was seen to do with a probe file holding
//! the condition; `examples/probes.rs` writes those files.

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

use std::cell::OnceCell;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

use crate::budget::Budget;
use crate::carried::loop_uses::LoopsNow;
use crate::edit_mesh::{edges_to_first, newell, EdgesAt, NO_AREA};
use crate::handles::Container as Within;
use crate::mesh::{arc_parameter, dot};
use crate::tables::Elem;
use crate::{
    CurveArc, DefinitionId, Entities, EntityId, Error, GeometryRun, Material, Model, Note,
    NoteKind, OwnerId, Release, WriteOptions,
};

/// An arc is off its chain when its start or end angle differs from the
/// parameter of the end of its chain by more than this, radians (see
/// `off_chain`). Make 2017 rewrote the angles of `p17-offset`, the
/// smallest probe either SketchUp changed, which measures 1e-2; a
/// committed file holds 7.95e-4 (`2021/tool_holder_4.skp`, curve pid
/// 120573), rounded up here.
const ARC_OFF_RAD: f64 = 8e-4;
/// The relative tolerance of an arc's shape: axes square and equal in
/// length, and a radius that is the x axis's length.
pub(crate) const ARC_SHAPE: f64 = 1e-9;
/// A transform is singular when its determinant is at most this times the
/// product of the lengths of its axes.
const SINGULAR: f64 = 1e-12;
/// A face is not planar when a vertex of it lies further than this from the
/// plane through its outer loop's first vertex with that loop's normal
/// (the stored normal when the loop bounds no area), inches. Make 2017 and
/// the web app kept a corner lifted by 1e-3, which measures 5e-4, and split
/// one lifted by 1e-2, which measures 5e-3 (P01); a committed file holds
/// 1.94e-3 (`third-party/theater-2017.skp` run 645, face pid 21201), rounded
/// up here.
const PLANE_OFF: f64 = 2e-3;
/// An edge is short below this length, inches: the shortest edge of a
/// committed stream file (`third-party/theater-2017.skp` run 578, edge pid
/// 54837). Make 2017 merged an edge of 1e-3 (probe `p05-1e-3`) and kept one
/// of 1e-2 (`p05-1e-2`); the web app kept both.
const SHORT_EDGE: f64 = 0.0010056294272696973;
/// How far under [`SHORT_EDGE`] an edge must be to be short, inches, so
/// that rounding in a stored length does not make a finding.
const SHORT_EDGE_SLACK: f64 = 1e-9;
/// A face's normal disagrees with its outer loop when it leans further than
/// this from the outer loop's across the face, inches. Make 2017 and the web
/// app kept a normal 0.001 degrees off on the probe square, which measures
/// 6.9e-4, and recomputed one 0.1 degrees off, which measures 0.069, and
/// every greater angle probed (P09); a committed file holds 1.25e-3
/// (`third-party/theater-2017.skp` run 645, face pid 20134), rounded up
/// here.
const NORMAL_OFF: f64 = 2e-3;
/// Two edges cross when each one's ends lie on either side of the other's
/// line and further than this from it, inches.
const CROSS_DEPTH: f64 = 1e-6;
/// The work of one vertex of a face's loops, in units: the passes over the
/// loops and the sorts, all but the search for crossings.
const LOOP_VERTEX: usize = 16;
/// The work of one set of display settings, in units: about its values.
const DISPLAY_SETTINGS: usize = 64;

/// One condition a model holds that SketchUp refuses, changes or keeps.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Finding {
    /// What the condition is.
    pub kind: FindingKind,
    /// What holds it.
    pub subject: Subject,
    /// What SketchUp Make 2017 did with it in a file of release 2017.
    pub in_stream: Effect,
    /// What SketchUp for Web did with it in a file of the latest release.
    pub in_archive: Effect,
    /// One sentence that says what was found, with its measure.
    pub message: String,
}

impl Finding {
    /// The effect for a file of `release`:
    /// [`in_stream`](Self::in_stream) for a release of the stream
    /// container, [`in_archive`](Self::in_archive) for one of the archive
    /// container.
    ///
    /// Each was observed at one release of its container, Make 2017 and the
    /// web app; taking it for the other releases of the container is an
    /// extrapolation.
    pub fn effect(&self, release: Release) -> Effect {
        if release.container() == crate::Container::Stream {
            self.in_stream
        } else {
            self.in_archive
        }
    }
}

/// What SketchUp does with a condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Effect {
    /// It opens the file, and its own save still holds the condition.
    Kept,
    /// It opens the file, and changes or drops what holds the condition, or
    /// shows a dialog.
    Altered,
    /// It does not open the file, or crashes.
    Refused,
    /// Not seen: no probe reached that SketchUp.
    NotObserved,
}

/// What a finding is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Subject {
    /// A value of the model itself, such as its camera.
    Model,
    /// A thing [`OwnerId`] names.
    Owner(OwnerId),
    /// Any other entity of an entity list: an instance, an image, a guide,
    /// a section plane and so on.
    Entity {
        /// The entity list's owner.
        within: Entities,
        /// The entity.
        id: EntityId,
    },
}

/// The conditions [`Model::validate`] reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FindingKind {
    /// A face whose vertices are not in one plane.
    NonPlanarFace,
    /// A face loop that crosses itself.
    SelfCrossingLoop,
    /// A hole that is not inside its face.
    HoleOutsideFace,
    /// A face on the vertices of another.
    DuplicateFace,
    /// A very short edge.
    ShortEdge,
    /// An edge from a vertex to itself.
    ZeroLengthEdge,
    /// Two vertices at one point.
    CoincidentVertices,
    /// A face that bounds no area.
    FaceWithoutArea,
    /// A face whose stored normal is not that of its outer loop.
    NormalDisagrees,
    /// A face loop whose edge uses do not close.
    OpenLoop,
    /// A number that is infinite or not a number.
    NonFiniteValue,
    /// A placement whose transform flattens what it places.
    SingularTransform,
    /// A definition that places itself.
    SelfPlacement,
    /// A name holding a control character.
    NameCharacters,
    /// A name another thing of its kind has.
    DuplicateName,
    /// A texture whose applied size is not above zero.
    TextureWithoutSize,
    /// A guide or section plane whose direction is zero.
    ZeroDirection,
    /// An arc whose start is not where its edges start.
    ArcOffChain,
    /// An arc whose axes are not square and equal in length.
    ArcNotCircular,
    /// An arc whose radius is not the length of its x axis.
    ArcRadiusMismatch,
    /// A model that fails the check both writers make before they write.
    Unwritable,
    /// A model whose check stopped at the work limit of its
    /// [`limits`](Model::limits): what was left has no findings.
    Unchecked,
}

impl FindingKind {
    /// Every kind.
    pub const ALL: &'static [FindingKind] = &[
        FindingKind::NonPlanarFace,
        FindingKind::SelfCrossingLoop,
        FindingKind::HoleOutsideFace,
        FindingKind::DuplicateFace,
        FindingKind::ShortEdge,
        FindingKind::ZeroLengthEdge,
        FindingKind::CoincidentVertices,
        FindingKind::FaceWithoutArea,
        FindingKind::NormalDisagrees,
        FindingKind::OpenLoop,
        FindingKind::NonFiniteValue,
        FindingKind::SingularTransform,
        FindingKind::SelfPlacement,
        FindingKind::NameCharacters,
        FindingKind::DuplicateName,
        FindingKind::TextureWithoutSize,
        FindingKind::ZeroDirection,
        FindingKind::ArcOffChain,
        FindingKind::ArcNotCircular,
        FindingKind::ArcRadiusMismatch,
        FindingKind::Unwritable,
        FindingKind::Unchecked,
    ];

    /// The kind in the plural, to read after a count.
    pub fn describe(self) -> &'static str {
        match self {
            FindingKind::NonPlanarFace => "faces that are not planar",
            FindingKind::SelfCrossingLoop => "loops that cross themselves",
            FindingKind::HoleOutsideFace => "holes that are not inside their faces",
            FindingKind::DuplicateFace => "faces that repeat another face",
            FindingKind::ShortEdge => "very short edges",
            FindingKind::ZeroLengthEdge => "edges of no length",
            FindingKind::CoincidentVertices => "vertices at the point of another",
            FindingKind::FaceWithoutArea => "faces that bound no area",
            FindingKind::NormalDisagrees => "face normals that disagree with their loops",
            FindingKind::OpenLoop => "loops that do not close",
            FindingKind::NonFiniteValue => "values that are not finite",
            FindingKind::SingularTransform => "placements with a singular transform",
            FindingKind::SelfPlacement => "definitions that place themselves",
            FindingKind::NameCharacters => "names with control characters",
            FindingKind::DuplicateName => "names that another of its kind has",
            FindingKind::TextureWithoutSize => "textures without a size",
            FindingKind::ZeroDirection => "directions that are zero",
            FindingKind::ArcOffChain => "arcs that start off their edges",
            FindingKind::ArcNotCircular => "arcs that are not circular",
            FindingKind::ArcRadiusMismatch => "arcs whose radius is not that of their axes",
            FindingKind::Unwritable => "faults that stop the model from being written",
            FindingKind::Unchecked => "checks that stopped at the work limit",
        }
    }
}

/// Which of a kind's effects a finding takes: a kind probed on several
/// things takes the effects of the one the finding is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Case {
    /// A kind with one case.
    Only,
    Vertex,
    Instance,
    Guide,
    CameraEye,
    /// A texture's applied size.
    AppliedSize,
    /// The point of a dimension or a text.
    AnnotationPoint,
    SectionPlane,
    Definition,
    Material,
    Layer,
    /// What no probe covered.
    Other,
}

/// The effects by kind and case, stream then archive, with the probes each
/// row was seen with. A kind and case with no row is `NotObserved` in both.
const EFFECTS: &[(FindingKind, Case, Effect, Effect)] = {
    use Effect::{Altered, Kept, NotObserved, Refused};
    use FindingKind as K;
    &[
        // p01-1e-6, p01-1e-4, p01-1e-3, p01-1e-2, p01-0.1, p01-1,
        // p01-1e-3-far
        (K::NonPlanarFace, Case::Only, Altered, Altered),
        // p02-bowtie
        (K::SelfCrossingLoop, Case::Only, Kept, Kept),
        // p03-beside, p03-across
        (K::HoleOutsideFace, Case::Only, Kept, Kept),
        // p04-same, p04-reversed
        (K::DuplicateFace, Case::Only, Kept, Kept),
        // p05-1e-9, p05-1e-6, p05-1e-4, p05-1e-3, p05-1e-2
        (K::ShortEdge, Case::Only, Altered, Kept),
        // p06-edge
        (K::ZeroLengthEdge, Case::Only, Altered, Altered),
        // p07-vertices
        (K::CoincidentVertices, Case::Only, Kept, Kept),
        // p08-collinear
        (K::FaceWithoutArea, Case::Only, Altered, Kept),
        // p09-0.001deg kept by both; p09-0.1deg, p09-1deg, p09-5deg,
        // p09-30deg recomputed by both
        (K::NormalDisagrees, Case::Only, Altered, Altered),
        // A loop that does not close has no row: no probe holds one.
        // p10-vertex (NaN)
        (K::NonFiniteValue, Case::Vertex, Refused, Refused),
        // p10-instance (NaN)
        (K::NonFiniteValue, Case::Instance, Altered, Altered),
        // p10-guide (NaN)
        (K::NonFiniteValue, Case::Guide, Altered, Altered),
        // p10-camera (infinite eye). The web app kept the value, and drew
        // no model.
        (K::NonFiniteValue, Case::CameraEye, Altered, Kept),
        // p10-texture-size (NaN): Make 2017 kept it; the web app made the
        // size 1 by 1, as it does a size of zero (P15).
        (K::NonFiniteValue, Case::AppliedSize, Kept, Altered),
        // p10-dimension, p10-text (NaN start point, NaN anchor): both kept
        // the value and drew neither.
        (K::NonFiniteValue, Case::AnnotationPoint, Kept, Kept),
        // A camera's up vector has no row: both writers replace one that is
        // not finite, and say so in a note, so no SketchUp has seen one.
        // p11-one-axis, p11-all-axes
        (K::SingularTransform, Case::Instance, Kept, Kept),
        // p12-self-2017: Make 2017 crashed 2 of 2, in the Outliner's tree,
        // with the Outliner palette open; with it closed was not tried.
        // p12-self-latest: the web app crashed 2 of 2.
        (K::SelfPlacement, Case::Only, Refused, Refused),
        // p13-control-chars
        (K::NameCharacters, Case::Definition, Kept, Kept),
        (K::NameCharacters, Case::Material, Kept, Kept),
        (K::NameCharacters, Case::Layer, Kept, Kept),
        // p14-duplicate
        (K::DuplicateName, Case::Definition, Altered, Altered),
        (K::DuplicateName, Case::Material, Kept, Altered),
        (K::DuplicateName, Case::Layer, Altered, Kept),
        // p15-zero-size
        (K::TextureWithoutSize, Case::Only, Kept, Altered),
        // p16-guide
        (K::ZeroDirection, Case::Guide, Altered, Altered),
        // p16-section
        (K::ZeroDirection, Case::SectionPlane, Kept, Kept),
        // p17-offset, p17-far-end, p17-inside. Make 2017 kept the center,
        // axes and edges of all three and took the start and end angles
        // again from the ends of the chain. The web app dropped the curve
        // of p17-offset and p17-far-end, keeping the edges, and kept
        // p17-inside as written; the worst of the three is the row's.
        (K::ArcOffChain, Case::Only, Altered, Altered),
        // p18-elliptical, p18-sheared: kept by both.
        (K::ArcNotCircular, Case::Only, Kept, Kept),
        // p19-radius, archive only: the web app dropped the curve and kept
        // the edges. A stream file stores no radius.
        (K::ArcRadiusMismatch, Case::Only, NotObserved, Altered),
        // Nothing SketchUp was seen to do: what was not checked is unknown.
        (K::Unchecked, Case::Only, NotObserved, NotObserved),
    ]
};

fn finding(kind: FindingKind, case: Case, subject: Subject, message: String) -> Finding {
    let (in_stream, in_archive) = EFFECTS
        .iter()
        .find(|row| row.0 == kind && row.1 == case)
        .map_or((Effect::NotObserved, Effect::NotObserved), |row| {
            (row.2, row.3)
        });
    Finding {
        kind,
        subject,
        in_stream,
        in_archive,
        message,
    }
}

/// What a checked write of `model` under `options` does with its findings:
/// the error that stops it, or the notes it adds to the writer's.
pub(crate) fn gate(model: &Model, options: &WriteOptions) -> Result<Vec<Note>, Error> {
    // The check is not run for an unchecked write.
    if options.is_unchecked() {
        return Ok(Vec::new());
    }
    gate_findings(&model.validate(), options.target(), false)
}

/// [`gate`] on given findings. A finding the target's SketchUp refuses is
/// an error; each kind it changes gives one note with their count. A model
/// that cannot be written is left to the writer, which says why. A check
/// that stopped at its limit is an error whatever it found before that.
pub(crate) fn gate_findings(
    findings: &[Finding],
    release: Release,
    unchecked: bool,
) -> Result<Vec<Note>, Error> {
    if unchecked {
        return Ok(Vec::new());
    }
    if let Some(stopped) = findings.iter().find(|f| f.kind == FindingKind::Unchecked) {
        return Err(Error::limit(stopped.message.clone()));
    }
    let mut refused = findings
        .iter()
        .filter(|f| f.kind != FindingKind::Unwritable && f.effect(release) == Effect::Refused);
    if let Some(first) = refused.next() {
        let mut message = format!("SketchUp does not open a file with this: {}", first.message);
        let more = refused.count();
        if more > 0 {
            message.push_str(&format!(" (and {more} more)"));
        }
        return Err(Error::invalid_model(message));
    }
    Ok(FindingKind::ALL
        .iter()
        .filter(|&&kind| !matches!(kind, FindingKind::Unwritable | FindingKind::Unchecked))
        .filter_map(|&kind| {
            let count = findings
                .iter()
                .filter(|f| f.kind == kind && f.effect(release) == Effect::Altered)
                .count();
            (count > 0).then(|| {
                Note::counted(
                    NoteKind::SketchUpAlters(kind),
                    count,
                    format!(
                        "{count} {}: SketchUp changes or drops these when it opens the file",
                        kind.describe()
                    ),
                )
            })
        })
        .collect())
}

fn finite(values: &[f64]) -> bool {
    values.iter().all(|x| x.is_finite())
}

/// The names seen of one kind of thing.
#[derive(Default)]
struct Names<'a>(HashSet<&'a str>);

impl<'a> Names<'a> {
    /// The findings of one name: a control character, and a name that an
    /// earlier thing of the kind has.
    fn check(
        &mut self,
        budget: &Budget,
        out: &mut Vec<Finding>,
        case: Case,
        subject: Subject,
        what: &str,
        name: &'a str,
    ) -> Result<(), Error> {
        budget.charge(name.len().saturating_add(1))?;
        control_characters(out, case, subject, what, name);
        if !self.0.insert(name) {
            out.push(finding(
                FindingKind::DuplicateName,
                case,
                subject,
                format!("more than one {what} is named {name:?}"),
            ));
        }
        Ok(())
    }
}

fn control_characters(
    out: &mut Vec<Finding>,
    case: Case,
    subject: Subject,
    what: &str,
    name: &str,
) {
    if name.chars().any(|c| c < ' ') {
        out.push(finding(
            FindingKind::NameCharacters,
            case,
            subject,
            format!("the name {name:?} of a {what} holds a control character"),
        ));
    }
}

/// The uses read for the loops of a model.
struct Loops {
    now: LoopsNow,
    /// The faces whose outer loop is stored against the normal
    /// ([`Model::loops_against`]).
    against: HashSet<(usize, usize)>,
}

fn non_finite(out: &mut Vec<Finding>, case: Case, subject: Subject, what: &str) {
    out.push(finding(
        FindingKind::NonFiniteValue,
        case,
        subject,
        format!("{what} is not finite"),
    ));
}

/// The determinant of a transform's matrix in units of the product of its
/// axis lengths, 0 for an axis of no length.
fn flatness(t: &[f64; 13]) -> f64 {
    let [xx, yx, zx, xy, yy, zy, xz, yz, zz, ..] = *t;
    let mut axes = [[xx, xy, xz], [yx, yy, yz], [zx, zy, zz]];
    for axis in &mut axes {
        match unit_of(*axis) {
            Some(u) => *axis = u,
            None => return 0.0,
        }
    }
    let [a, b, c] = axes;
    let cross = [
        b[1] * c[2] - b[2] * c[1],
        b[2] * c[0] - b[0] * c[2],
        b[0] * c[1] - b[1] * c[0],
    ];
    dot(a, cross).abs()
}

impl Model {
    /// Every condition the model holds that SketchUp refuses or changes, or
    /// that is unusual and kept, each naming what holds it: the model's own
    /// entity list first, then each definition's in the order of
    /// [`definitions`](Self::definitions), then what belongs to no entity
    /// list. Nothing is changed or repaired.
    ///
    /// A model that fails the check both writers make before they write
    /// has the one finding [`FindingKind::Unwritable`], and nothing else
    /// is checked. A refusal a writer makes later, while it writes, is
    /// not reported: definitions that place each other through another
    /// definition, for one. A model read in part from a file of release
    /// 2017 or later fails that check; one of an earlier release is
    /// checked on what was read.
    ///
    /// The check is held to the work limit of the model's
    /// [`limits`](Self::limits). Past it the findings so far are given,
    /// and one [`FindingKind::Unchecked`] after them.
    pub fn validate(&self) -> Vec<Finding> {
        self.validate_within(&self.limits().budget())
    }

    /// [`validate`](Self::validate) charged to `budget`. The check both
    /// writers make is charged nothing, as in a write.
    pub(crate) fn validate_within(&self, budget: &Budget) -> Vec<Finding> {
        if let Err(e) = crate::archive_build::validate_followed(&self.raw) {
            return vec![Finding {
                kind: FindingKind::Unwritable,
                subject: Subject::Model,
                in_stream: Effect::Refused,
                in_archive: Effect::Refused,
                message: e.to_string(),
            }];
        }
        let mut out = Vec::new();
        if self.check_content(&mut out, budget).is_err() {
            out.push(finding(
                FindingKind::Unchecked,
                Case::Only,
                Subject::Model,
                format!(
                    "validation stopped at the work limit of {} units",
                    budget.work_limit()
                ),
            ));
        }
        out
    }

    /// Every check but the one both writers make, up to the one that spends
    /// the budget.
    fn check_content(&self, out: &mut Vec<Finding>, budget: &Budget) -> Result<(), Error> {
        let loops = self.raw.carried.loops_now(&self.raw);
        let read = Loops {
            against: self.loops_against(&loops),
            now: loops,
        };
        self.check_entities(out, budget, Entities::Root, &read)?;
        for d in self.definitions() {
            self.check_entities(out, budget, Entities::Definition(d), &read)?;
        }
        self.check_owners(out, budget)?;
        self.check_settings(out, budget)
    }

    /// The faces, by run and place, whose outer loop is written with uses read
    /// from a file that run against the face's normal. The ring alone does not
    /// tell: one made in code is turned to the normal when it is written.
    fn loops_against(&self, held: &LoopsNow) -> HashSet<(usize, usize)> {
        let mut out = HashSet::new();
        if held.is_empty() {
            return out;
        }
        for (r, run) in self.raw.geometry.iter().enumerate() {
            let mesh = &run.mesh;
            for (i, face) in mesh.faces.iter().enumerate() {
                let Some(uses) = held.uses((r, i), 0) else {
                    continue;
                };
                let ends = uses.iter().map(|&(e, way)| {
                    let e = mesh.edges.get(e as usize)?;
                    Some(([e.v0, e.v1], way))
                });
                let ends: Option<Vec<_>> = ends.collect();
                let ring = ends.and_then(|ends| crate::mesh::ring_of_uses(&ends));
                if ring.is_some_and(|ring| {
                    crate::archive_build::wound_against(&ring, false, face.normal, &mesh.vertices)
                }) {
                    out.insert((r, i));
                }
            }
        }
        out
    }

    /// The findings of one entity list, list by list.
    fn check_entities(
        &self,
        out: &mut Vec<Finding>,
        budget: &Budget,
        within: Entities,
        read: &Loops,
    ) -> Result<(), Error> {
        budget.charge(1)?;
        let run = self
            .tables
            .run(within)
            .and_then(|at| Some((at, self.raw.geometry.get(at)?)));
        if let Some((at, run)) = run {
            // The list of points and the check of each.
            budget.charge(run.mesh.vertices.len().saturating_mul(2))?;
            let points: Vec<[f64; 3]> = (0..run.mesh.vertices.len())
                .map(|i| run.mesh.inches_of(i, crate::stream_build::inch_v))
                .collect();
            // Twice for the vertices that edges use.
            budget.charge(run.mesh.edges.len().saturating_mul(2))?;
            self.check_vertices(out, within, run, &points);
            self.check_edges(out, within, run, &points);
            self.check_faces(out, budget, within, (at, run), &points, read)?;
            self.check_curves(out, budget, within, at, run)?;
        }
        self.check_guides(out, budget, within)?;
        if let Some((at, run)) = run {
            self.check_run_lists(out, budget, within, at, run)?;
            self.check_instances(out, budget, within, at, run)?;
        }
        self.check_annotations(out, budget, within)
    }

    fn element(&self, within: Entities, kind: Elem, position: usize) -> (Within, u32) {
        let within = Within::of(within);
        (within, self.tables.elements.id(within, kind, position))
    }

    /// The findings of a mesh's vertices; `points` are their inches.
    fn check_vertices(
        &self,
        out: &mut Vec<Finding>,
        within: Entities,
        run: &GeometryRun,
        points: &[[f64; 3]],
    ) {
        let mut seen: HashMap<[u64; 3], usize> = HashMap::with_capacity(points.len());
        // The vertices an edge uses, worked out for the first one that is
        // not finite: the probe's was on edges, and the stream writer writes
        // a vertex only through its edges.
        let mut on_edges: Option<Vec<bool>> = None;
        for (position, (point, meters)) in points.iter().zip(&run.mesh.vertices).enumerate() {
            let id = self.vertex_at(Within::of(within), position);
            let subject = Subject::Owner(OwnerId::Vertex(id));
            if !finite(meters) || !finite(point) {
                let used = on_edges.get_or_insert_with(|| {
                    let mut used = vec![false; points.len()];
                    for e in &run.mesh.edges {
                        for v in [e.v0, e.v1] {
                            if let Some(u) = used.get_mut(v as usize) {
                                *u = true;
                            }
                        }
                    }
                    used
                });
                let Some(&on_edge) = used.get(position) else {
                    continue;
                };
                let case = if on_edge { Case::Vertex } else { Case::Other };
                non_finite(out, case, subject, "a vertex's point");
                continue;
            }
            // `+ 0.0` makes a negative zero positive.
            let bits = point.map(|x| (x + 0.0).to_bits());
            if let Some(&first) = seen.get(&bits) {
                out.push(finding(
                    FindingKind::CoincidentVertices,
                    Case::Only,
                    subject,
                    format!("a vertex is at {point:?}, the point of vertex {first} of its mesh"),
                ));
            } else {
                seen.insert(bits, position);
            }
        }
    }

    /// The findings of a mesh's edges.
    fn check_edges(
        &self,
        out: &mut Vec<Finding>,
        within: Entities,
        run: &GeometryRun,
        points: &[[f64; 3]],
    ) {
        // An edge's placements are in a table of the model, by the run.
        let placed = Some(&self.raw.edge_textures).filter(|held| !held.is_empty());
        let placed = placed.and_then(|held| Some((held, self.tables.run(within)?)));
        for (position, edge) in run.mesh.edges.iter().enumerate() {
            let subject =
                || Subject::Owner(OwnerId::Edge(self.edge_at(Within::of(within), position)));
            let held = placed.and_then(|(held, r)| held.get(&crate::Owner::Edge(r, position)));
            if held.is_some_and(|held| !held.iter().all(texture_finite)) {
                let what = "an edge's texture placement";
                non_finite(out, Case::Other, subject(), what);
            }
            if edge.v0 == edge.v1 {
                out.push(finding(
                    FindingKind::ZeroLengthEdge,
                    Case::Only,
                    subject(),
                    format!("an edge runs from vertex {} to itself", edge.v0),
                ));
                continue;
            }
            let (Some(&a), Some(&b)) = (points.get(edge.v0 as usize), points.get(edge.v1 as usize))
            else {
                continue;
            };
            let length = norm(sub(b, a));
            if length < SHORT_EDGE - SHORT_EDGE_SLACK {
                out.push(finding(
                    FindingKind::ShortEdge,
                    Case::Only,
                    subject(),
                    format!("an edge is {length} inches long"),
                ));
            }
        }
    }

    /// The findings of a mesh's faces, face by face.
    fn check_faces(
        &self,
        out: &mut Vec<Finding>,
        budget: &Budget,
        within: Entities,
        (run_at, run): (usize, &GeometryRun),
        points: &[[f64; 3]],
        read: &Loops,
    ) -> Result<(), Error> {
        let mut seen: HashMap<Vec<u32>, usize> = HashMap::with_capacity(run.mesh.faces.len());
        for (position, face) in run.mesh.faces.iter().enumerate() {
            let vertices = (std::iter::once(&face.outer).chain(&face.holes))
                .fold(1, |n: usize, l| n.saturating_add(l.len()));
            budget.charge(vertices.saturating_mul(LOOP_VERTEX))?;
            let (c, n) = self.element(within, Elem::Face, position);
            let subject = Subject::Owner(OwnerId::Face(crate::FaceId { within: c, n }));
            if !finite(&face.normal) {
                non_finite(out, Case::Other, subject, "a face's normal");
            }
            if !face.textures.iter().all(texture_finite) {
                non_finite(out, Case::Other, subject, "a face's texture placement");
            }
            for at in 0..=face.holes.len() {
                if read.now.is_open((run_at, position), at) {
                    let which = match at {
                        0 => "outer loop".to_string(),
                        k => format!("hole {k}"),
                    };
                    out.push(finding(
                        FindingKind::OpenLoop,
                        Case::Only,
                        subject,
                        format!("the edge uses of a face's {which} do not close"),
                    ));
                }
            }
            let ring = |r: &[u32]| -> Option<Vec<[f64; 3]>> {
                r.iter().map(|&i| points.get(i as usize).copied()).collect()
            };
            let (Some(outer), Some(holes)) = (
                ring(&face.outer),
                face.holes
                    .iter()
                    .map(|h| ring(h))
                    .collect::<Option<Vec<_>>>(),
            ) else {
                continue;
            };
            let loops = || std::iter::once(&outer).chain(&holes);
            if !loops().flatten().all(|p| finite(p)) || !finite(&face.normal) {
                continue;
            }
            let push = |out: &mut Vec<Finding>, kind, message| {
                out.push(finding(kind, Case::Only, subject, message));
            };
            let unit = |v: [f64; 3]| {
                let length = norm(v);
                (length > NO_AREA && length.is_finite()).then(|| v.map(|x| x / length))
            };
            let normals: Vec<Option<[f64; 3]>> = loops().map(|l| unit(newell(l))).collect();
            if normals.iter().any(Option::is_none) {
                push(
                    out,
                    FindingKind::FaceWithoutArea,
                    "a loop of a face bounds no area".into(),
                );
            }
            let plane = plane_measures(
                &outer,
                &holes,
                normals.first().copied().flatten(),
                unit(face.normal),
            );
            if plane.off > PLANE_OFF {
                push(
                    out,
                    FindingKind::NonPlanarFace,
                    format!(
                        "a vertex of a face lies {} inches from its plane",
                        plane.off
                    ),
                );
            }
            // A normal opposite the loop's leans nowhere across a flat face.
            if read.against.contains(&(run_at, position)) {
                push(
                    out,
                    FindingKind::NormalDisagrees,
                    "a face's outer loop is stored running against the face's normal".into(),
                );
            } else if let Some((lean, angle)) = plane.lean {
                if lean > NORMAL_OFF {
                    push(
                        out,
                        FindingKind::NormalDisagrees,
                        format!(
                            "a face's normal leans {lean} inches across the face from that of \
                             its outer loop, {angle} degrees"
                        ),
                    );
                }
            }
            // Each loop projected along the outer loop's normal, or the
            // stored one where the outer loop's sum is zero, as it is for a
            // loop whose lobes cancel. A triangle cannot cross itself.
            let along = normals
                .first()
                .copied()
                .flatten()
                .or_else(|| unit(face.normal));
            if let Some(n) = along {
                let flat = Flat::along(n);
                let mut crossed = None;
                for l in loops().filter(|l| l.len() > 3) {
                    crossed = crossing(&[flat.ring(l)], false, budget)?;
                    if crossed.is_some() {
                        break;
                    }
                }
                if let Some(depth) = crossed {
                    push(
                        out,
                        FindingKind::SelfCrossingLoop,
                        format!("two edges of a face's loop cross, {depth} inches deep"),
                    );
                }
            }
            if let Some(Some(loop_normal)) = normals.first() {
                let flat = Flat::along(*loop_normal);
                // The loops that bound an area, projected, for the tests of
                // the holes against the outer loop.
                let rings: Vec<Vec<[f64; 2]>> = loops()
                    .zip(&normals)
                    .filter(|(_, n)| n.is_some())
                    .map(|(l, _)| flat.ring(l))
                    .collect();
                let hole_off = if holes.is_empty() {
                    None
                } else if let Some(depth) = crossing(&rings, true, budget)? {
                    Some(format!(
                        "an edge of a hole crosses its face's outer loop, {depth} inches deep"
                    ))
                } else {
                    let mut off = None;
                    if let Some((face, holes)) = rings.split_first() {
                        for hole in holes {
                            off = outside(face, hole, budget)?;
                            if off.is_some() {
                                break;
                            }
                        }
                    }
                    off.map(|off| format!("a vertex of a hole lies {off} inches outside its face"))
                };
                if let Some(message) = hole_off {
                    push(out, FindingKind::HoleOutsideFace, message);
                }
            }
            let mut key = face.outer.clone();
            key.sort_unstable();
            key.dedup();
            if let Some(&first) = seen.get(&key) {
                push(
                    out,
                    FindingKind::DuplicateFace,
                    format!("a face is on the vertices of face {first} of its mesh"),
                );
            } else {
                seen.insert(key, position);
            }
        }
        Ok(())
    }

    fn check_curves(
        &self,
        out: &mut Vec<Finding>,
        budget: &Budget,
        within: Entities,
        at: usize,
        run: &GeometryRun,
    ) -> Result<(), Error> {
        budget.charge(run.curves.len())?;
        for (position, curve) in run.curves.iter().enumerate() {
            let Some(raw) = &curve.arc else { continue };
            let (c, n) = self.element(within, Elem::Curve, position);
            let subject = Subject::Owner(OwnerId::Curve(crate::CurveId { within: c, n }));
            let arc = CurveArc::of(raw);
            let values = [
                &arc.center[..],
                &arc.normal,
                &arc.x_axis,
                &arc.y_axis,
                &[arc.radius, arc.start_rad, arc.end_rad],
            ];
            if !values.iter().all(|v| finite(v)) {
                non_finite(out, Case::Other, subject, "a value of an arc");
                continue;
            }
            let (x, y) = (arc.x_axis, arc.y_axis);
            let (lx, ly) = (length(x), length(y));
            // The cosine of the angle between the axes, 0 for an axis of no
            // length.
            let skew = unit_of(x)
                .zip(unit_of(y))
                .map_or(0.0, |(ux, uy)| dot(ux, uy).abs());
            if (lx - ly).abs() > ARC_SHAPE * lx.max(ly) || skew > ARC_SHAPE {
                out.push(finding(
                    FindingKind::ArcNotCircular,
                    Case::Only,
                    subject,
                    format!(
                        "an arc's axes are {lx} and {ly} inches long with a dot product of {}",
                        dot(x, y)
                    ),
                ));
            }
            if (arc.radius - lx).abs() > ARC_SHAPE * lx {
                out.push(finding(
                    FindingKind::ArcRadiusMismatch,
                    Case::Only,
                    subject,
                    format!(
                        "an arc's radius is {} inches and its x axis {lx} inches long",
                        arc.radius
                    ),
                ));
            }
            if let Some((angle, distance)) = self.off_chain(budget, at, position, run, &arc)? {
                if angle > ARC_OFF_RAD {
                    out.push(finding(
                        FindingKind::ArcOffChain,
                        Case::Only,
                        subject,
                        format!(
                            "an arc's angles are {angle} rad from the ends of its edges, \
                             its start point {distance} inches from the start of its edges"
                        ),
                    ));
                }
            }
        }
        Ok(())
    }

    /// How far an arc's angles are from the ends of its chain, radians,
    /// and how far the point at its start angle is from the start of the
    /// chain, inches. The start is the vertex `add_curve` starts the chain
    /// at (D8): the free end of an open chain whose parameter is nearer the
    /// start angle, the shorter way round, on a tie the one nearer the
    /// first edge; the nearest vertex of a closed chain. The angle is the
    /// difference of the start angle from the start's parameter and, for an
    /// open chain, the greater of that and the difference of the end angle
    /// from the parameter of the other free end nearest it. The edges of a
    /// curve are not held in chain order.
    fn off_chain(
        &self,
        budget: &Budget,
        run_at: usize,
        curve: usize,
        run: &GeometryRun,
        arc: &CurveArc,
    ) -> Result<Option<(f64, f64)>, Error> {
        let members = self.raw.curve_edges(run_at, curve);
        // The ends, the vertices and their parameters.
        budget.charge(members.len().saturating_mul(8))?;
        let ends: Vec<[u32; 2]> = members
            .iter()
            .filter_map(|&e| run.mesh.edges.get(e))
            .map(|e| [e.v0, e.v1])
            .collect();
        let point = |v: u32| run.mesh.inches_of(v as usize, crate::stream_build::inch_v);
        let turned = |v: u32, angle: f64| {
            let t = arc_parameter(arc.center, arc.x_axis, arc.y_axis, point(v));
            let d = (t - angle).rem_euclid(TAU);
            d.min(TAU - d)
        };
        let mut uses: HashMap<u32, usize> = HashMap::new();
        for &v in ends.iter().flatten() {
            let n = uses.entry(v).or_default();
            *n = n.saturating_add(1);
        }
        let mut free: Vec<u32> = (uses.iter())
            .filter(|(_, &n)| n == 1)
            .map(|(&v, _)| v)
            .collect();
        free.sort_unstable();
        let open = !free.is_empty();
        let mut candidates: Vec<u32> = if open {
            free.clone()
        } else {
            uses.keys().copied().collect()
        };
        candidates.sort_unstable();
        let edges_at = OnceCell::new();
        let to_first =
            |v: u32| edges_to_first(&ends, edges_at.get_or_init(|| EdgesAt::of(&ends)), v);
        let start = candidates.into_iter().min_by(|&a, &b| {
            let by_parameter = turned(a, arc.start_rad).total_cmp(&turned(b, arc.start_rad));
            by_parameter.then_with(|| {
                // Each of the two walks passes every edge at most.
                if open && budget.charge(ends.len().saturating_mul(2)).is_ok() {
                    to_first(a).cmp(&to_first(b))
                } else {
                    Ordering::Equal
                }
            })
        });
        budget.check()?;
        let Some(start) = start else {
            return Ok(None);
        };
        let mut angle = turned(start, arc.start_rad);
        if open {
            let end = (free.iter().copied())
                .filter(|&v| v != start)
                .map(|v| turned(v, arc.end_rad))
                .min_by(f64::total_cmp);
            if let Some(end) = end {
                angle = angle.max(end);
            }
        }
        let (s, c) = arc.start_rad.rem_euclid(TAU).sin_cos();
        let [cx, cy, cz] = arc.center;
        let [xx, xy, xz] = arc.x_axis;
        let [yx, yy, yz] = arc.y_axis;
        let at = [
            cx + xx * c + yx * s,
            cy + xy * c + yy * s,
            cz + xz * c + yz * s,
        ];
        Ok(Some((angle, norm(sub(point(start), at)))))
    }

    fn check_guides(
        &self,
        out: &mut Vec<Finding>,
        budget: &Budget,
        within: Entities,
    ) -> Result<(), Error> {
        for id in self.guides(within) {
            budget.charge(1)?;
            let at = self.tables.guides.position(id.0);
            let Some(guide) = at.and_then(|at| self.raw.guides.get(at)) else {
                continue;
            };
            let subject = Subject::Entity {
                within,
                id: EntityId::Guide(id),
            };
            if !finite(&guide.point_m) || !finite(&guide.point_in()) {
                non_finite(out, Case::Guide, subject, "a guide's point");
            } else if !finite(&guide.direction) {
                non_finite(out, Case::Other, subject, "a guide's direction");
            } else if !finite(&guide.bounds) {
                non_finite(out, Case::Other, subject, "a guide's bounds");
            }
            if guide.direction == [0.0; 3] {
                out.push(finding(
                    FindingKind::ZeroDirection,
                    Case::Guide,
                    subject,
                    "a guide's direction is zero".into(),
                ));
            }
        }
        Ok(())
    }

    /// The findings of the guide points, polylines, section planes and
    /// images of a run.
    fn check_run_lists(
        &self,
        out: &mut Vec<Finding>,
        budget: &Budget,
        within: Entities,
        at: usize,
        run: &GeometryRun,
    ) -> Result<(), Error> {
        budget.charge(run.guide_points.len())?;
        budget.charge(run.sections.len())?;
        budget.charge(run.images.len())?;
        let entity = |id| Subject::Entity { within, id };
        for (position, g) in run.guide_points.iter().enumerate() {
            if !finite(&g.point_m) || !finite(&g.anchor_m) {
                let (c, n) = self.element(within, Elem::GuidePoint, position);
                let id = EntityId::GuidePoint(crate::GuidePointId { within: c, n });
                non_finite(out, Case::Other, entity(id), "a guide point");
            }
        }
        for (position, line) in run.polylines.iter().enumerate() {
            budget.charge(line.points_m.len().saturating_add(1))?;
            if !line.points_m.iter().all(|p| finite(p)) {
                let (c, n) = self.element(within, Elem::Polyline, position);
                let id = EntityId::Polyline(crate::PolylineId { within: c, n });
                non_finite(out, Case::Other, entity(id), "a point of a polyline");
            }
        }
        for (position, s) in run.sections.iter().enumerate() {
            let (c, n) = self.element(within, Elem::SectionPlane, position);
            let id = EntityId::SectionPlane(crate::SectionPlaneId { within: c, n });
            if !finite(&s.plane) {
                non_finite(out, Case::Other, entity(id), "a section plane");
            } else if s.plane[..3] == [0.0; 3] {
                out.push(finding(
                    FindingKind::ZeroDirection,
                    Case::SectionPlane,
                    entity(id),
                    "a section plane's normal is zero".into(),
                ));
            }
        }
        for (position, image) in run.images.iter().enumerate() {
            let id = EntityId::Image(self.tables.image_at(at, position));
            check_transform(out, Case::Other, entity(id), "an image", &image.transform);
        }
        Ok(())
    }

    fn check_instances(
        &self,
        out: &mut Vec<Finding>,
        budget: &Budget,
        within: Entities,
        at: usize,
        run: &GeometryRun,
    ) -> Result<(), Error> {
        for (position, placed) in run.placed.iter().enumerate() {
            budget.charge(1)?;
            let id = self.tables.instance_at(at, position);
            let subject = Subject::Entity {
                within,
                id: EntityId::Instance(id),
            };
            check_transform(
                out,
                Case::Instance,
                subject,
                "an instance",
                &placed.transform,
            );
            if let Entities::Definition(d) = within {
                if self.definition_of_ref(placed.defref) == Some(d) {
                    out.push(finding(
                        FindingKind::SelfPlacement,
                        Case::Only,
                        subject,
                        "a definition places itself".into(),
                    ));
                }
            }
            if let Some(instance) = self.instance(id) {
                budget.charge(instance.name().len())?;
                control_characters(out, Case::Other, subject, "instance", instance.name());
            }
        }
        Ok(())
    }

    /// The findings of the texts and dimensions of an entity list.
    fn check_annotations(
        &self,
        out: &mut Vec<Finding>,
        budget: &Budget,
        within: Entities,
    ) -> Result<(), Error> {
        let entity = |id| Subject::Entity { within, id };
        for id in self.texts(within) {
            budget.charge(1)?;
            let at = self.tables.texts.position(id.0);
            let Some(t) = at.and_then(|at| self.raw.texts.get(at)) else {
                continue;
            };
            let id = entity(EntityId::Text(id));
            if !finite(&t.anchor.point_m) {
                non_finite(out, Case::AnnotationPoint, id, "a text's point");
            }
            let values = [&t.screen_position[..], &t.leader_offset, &t.view_direction];
            if !values.iter().all(|v| finite(v)) {
                non_finite(out, Case::Other, id, "a value of a text");
            }
        }
        for id in self.dimensions(within) {
            budget.charge(1)?;
            let at = self.tables.dimensions.position(id.0);
            let Some(d) = at.and_then(|at| self.raw.dimensions.get(at)) else {
                continue;
            };
            let id = entity(EntityId::Dimension(id));
            if !finite(&d.start.point_m) || !finite(&d.end.point_m) {
                non_finite(out, Case::AnnotationPoint, id, "a dimension's point");
            }
            let values = [&d.normal[..], &d.x_axis, &[d.offset_m, d.undecoded]];
            if !values.iter().all(|v| finite(v)) {
                non_finite(out, Case::Other, id, "a value of a dimension");
            }
        }
        for id in self.radial_dimensions(within) {
            budget.charge(1)?;
            let at = self.tables.radial_dimensions.position(id.0);
            let Some(d) = at.and_then(|at| self.raw.radial_dimensions.get(at)) else {
                continue;
            };
            let arc_finite = d.arc.as_ref().is_none_or(|a| {
                finite(&a.center_m)
                    && finite(&a.normal)
                    && finite(&a.x_axis_m)
                    && finite(&a.y_axis_m)
                    && finite(&[a.radius_m, a.start_rad, a.end_rad])
            });
            if !finite(&d.leader) || !arc_finite {
                let id = entity(EntityId::RadialDimension(id));
                non_finite(out, Case::Other, id, "a value of a radial dimension");
            }
        }
        Ok(())
    }

    /// The findings of the definitions, materials, layers, scenes, styles
    /// and hatch patterns.
    fn check_owners(&self, out: &mut Vec<Finding>, budget: &Budget) -> Result<(), Error> {
        let mut names = Names::default();
        for id in self.definitions() {
            let DefinitionId(n) = id;
            let at = self.tables.definitions.position(n);
            let Some(d) = at.and_then(|at| self.raw.definitions.get(at)) else {
                continue;
            };
            let subject = Subject::Owner(OwnerId::Definition(id));
            names.check(
                budget,
                out,
                Case::Definition,
                subject,
                "definition",
                &d.name,
            )?;
            if !finite(&d.point_m) {
                non_finite(out, Case::Other, subject, "a definition's point");
            }
            if !d.thumbnail_camera.as_ref().is_none_or(camera_finite) {
                non_finite(out, Case::Other, subject, "a definition's thumbnail camera");
            }
        }
        let mut names = Names::default();
        for id in self.materials() {
            let at = self.tables.materials.position(id.0);
            let Some(material) = at.and_then(|at| self.raw.materials.get(at)) else {
                continue;
            };
            let subject = Subject::Owner(OwnerId::Material(id));
            let (name, opacity, size) = match material {
                Material::Solid { name, opacity, .. } => (name, *opacity, None),
                Material::Textured {
                    name,
                    opacity,
                    applied_size_in,
                    ..
                } => (name, *opacity, *applied_size_in),
            };
            names.check(budget, out, Case::Material, subject, "material", name)?;
            let size = size.map(|(w, h)| [w, h]);
            if !opacity.is_finite() {
                non_finite(out, Case::Other, subject, "a material's opacity");
            }
            if size.is_some_and(|s| !finite(&s)) {
                non_finite(out, Case::AppliedSize, subject, "a texture's applied size");
            } else if size.is_some_and(|s| s.iter().any(|&x| x <= 0.0)) {
                out.push(finding(
                    FindingKind::TextureWithoutSize,
                    Case::Only,
                    subject,
                    format!("the texture of the material {name:?} has no size above zero"),
                ));
            }
        }
        budget.charge(self.raw.features.material_pbr.len())?;
        for (at, pbr) in &self.raw.features.material_pbr {
            let numbers = f32s_finite(&[
                pbr.metallic_factor,
                pbr.roughness_factor,
                pbr.normal_scale,
                pbr.occlusion_strength,
            ]) && pbr.trans_unused.is_none_or(f64::is_finite)
                && pbr.scale.is_none_or(|s| finite(&s));
            if !numbers {
                let subject = (self.tables.materials.id(*at)).map_or(Subject::Model, |n| {
                    Subject::Owner(OwnerId::Material(crate::MaterialId(n)))
                });
                non_finite(out, Case::Other, subject, "a value of a material's maps");
            }
        }
        let mut names = Names::default();
        for id in self.layers() {
            if let Some(layer) = self.layer(id) {
                let subject = Subject::Owner(OwnerId::Layer(id));
                names.check(budget, out, Case::Layer, subject, "layer", layer.name())?;
            }
        }
        let mut names = Names::default();
        for id in self.scenes() {
            let at = self.tables.scenes.position(id.0);
            let Some(scene) = at.and_then(|at| self.raw.scenes.get(at)) else {
                continue;
            };
            let subject = Subject::Owner(OwnerId::Scene(id));
            names.check(budget, out, Case::Other, subject, "scene", &scene.name)?;
            let points = scene.match_photo.as_ref().map_or(0, |p| p.points.len());
            budget.charge(points.saturating_add(DISPLAY_SETTINGS))?;
            let camera = scene.camera.as_ref().is_none_or(camera_finite);
            let axes = scene.axes.as_ref().is_none_or(axes_finite);
            if !camera || !axes {
                non_finite(out, Case::Other, subject, "a scene's camera or axes");
            }
            if !scene.shadows.as_ref().is_none_or(shadows_finite) {
                non_finite(out, Case::Other, subject, "a scene's shadow setting");
            }
            if !scene.rendering.as_ref().is_none_or(rendering_finite) {
                non_finite(out, Case::Other, subject, "a scene's display setting");
            }
            let photo = scene
                .match_photo
                .as_ref()
                .is_none_or(|p| p.scale.is_finite() && p.points.iter().all(|x| finite(x)));
            if !photo {
                non_finite(out, Case::Other, subject, "a scene's matched photo");
            }
        }
        budget.charge(self.raw.features.scene_pages.len())?;
        for (at, extras) in &self.raw.features.scene_pages {
            let times = [extras.transition_s, extras.delay_s];
            if !times.iter().flatten().all(|x| x.is_finite()) {
                let subject = (self.tables.scenes.id(*at)).map_or(Subject::Model, |n| {
                    Subject::Owner(OwnerId::Scene(crate::SceneId(n)))
                });
                non_finite(out, Case::Other, subject, "a scene's transition time");
            }
        }
        let mut names = Names::default();
        for id in self.styles() {
            let at = self.tables.styles.position(id.0);
            if let Some(style) = at.and_then(|at| self.raw.styles.get(at)) {
                let subject = Subject::Owner(OwnerId::Style(id));
                names.check(budget, out, Case::Other, subject, "style", &style.name)?;
                let lists = style.watermarks.len().saturating_add(style.items.len());
                budget.charge(lists.saturating_add(DISPLAY_SETTINGS))?;
                let numbers = rendering_finite(&style.settings)
                    && style.watermarks.iter().all(watermark_finite)
                    && (style.strokes.as_ref())
                        .is_none_or(|s| finite(&[s.dropout_length, s.fade_factor]))
                    && style.items.iter().all(|i| match i.value {
                        crate::StyleValue::Double(x) => x.is_finite(),
                        _ => true,
                    });
                if !numbers {
                    non_finite(out, Case::Other, subject, "a value of a style");
                }
            }
        }
        let mut names = Names::default();
        for id in self.hatch_patterns() {
            if let Some(pattern) = self.hatch_pattern(id) {
                let subject = Subject::Owner(OwnerId::HatchPattern(id));
                names.check(
                    budget,
                    out,
                    Case::Other,
                    subject,
                    "hatch pattern",
                    pattern.name(),
                )?;
            }
            let at = self.tables.hatch_patterns.position(id.0);
            if let Some(p) = at.and_then(|at| self.raw.features.hatch_patterns.get(at)) {
                budget.charge(hatch_line_values(&p.lines))?;
                if !finite(&[p.x_scale, p.y_scale, p.rotation]) || !hatch_lines_finite(&p.lines) {
                    let subject = Subject::Owner(OwnerId::HatchPattern(id));
                    non_finite(out, Case::Other, subject, "a value of a hatch pattern");
                }
            }
        }
        Ok(())
    }

    /// The findings of the model's own values.
    fn check_settings(&self, out: &mut Vec<Finding>, budget: &Budget) -> Result<(), Error> {
        budget.charge(DISPLAY_SETTINGS)?;
        if let Some(camera) = &self.raw.camera {
            if !finite(&camera.eye_m) {
                non_finite(out, Case::CameraEye, Subject::Model, "the camera's eye");
            } else if !camera_finite(camera) {
                non_finite(out, Case::Other, Subject::Model, "a value of the camera");
            }
        }
        if !self.raw.axes.as_ref().is_none_or(axes_finite) {
            non_finite(out, Case::Other, Subject::Model, "a drawing axis");
        }
        if let Some(s) = &self.raw.shadows {
            if !shadows_finite(s) {
                non_finite(out, Case::Other, Subject::Model, "a shadow setting");
            }
        }
        let model = Subject::Model;
        let raw = &self.raw;
        let features = &raw.features;
        let hatch = features.render_hatch.as_ref();
        for turns in [
            hatch.map_or(0, |h| hatch_line_values(&h.lines)),
            raw.watermarks.len(),
            raw.fonts.len(),
            features.environments.len(),
            features.snaps.len(),
            raw.attributes.len(),
        ] {
            budget.charge(turns)?;
        }
        if !raw.rendering.as_ref().is_none_or(rendering_finite) {
            let subject = Subject::Owner(OwnerId::RenderingOptions);
            non_finite(out, Case::Other, subject, "a display setting");
        }
        if !features.render_hatch.as_ref().is_none_or(|h| {
            f32s_finite(&[h.x_scale, h.y_scale, h.rotation]) && hatch_lines_finite(&h.lines)
        }) {
            let subject = Subject::Owner(OwnerId::RenderingOptions);
            non_finite(out, Case::Other, subject, "a value of the section fill");
        }
        if !finite(&[raw.units.length_snap_length, raw.units.snap_angle]) {
            non_finite(out, Case::Other, model, "a snapping setting of the units");
        }
        if !finite(&[raw.animation.transition_s, raw.animation.delay_s]) {
            non_finite(out, Case::Other, model, "a time of the animation");
        }
        if !raw.watermarks.iter().all(watermark_finite) {
            non_finite(out, Case::Other, model, "a value of a watermark");
        }
        if !raw.fonts.iter().all(|f| f.height_m.is_finite()) {
            non_finite(out, Case::Other, model, "a font's height");
        }
        if !features.environments.iter().all(|e| {
            f32s_finite(&[e.rotation_angle, e.skybox_gain, e.reflection_gain])
                && f32s_finite(&e.shadow_light_position)
        }) {
            non_finite(out, Case::Other, model, "a value of an environment");
        }
        if let Some(c) = &features.crs {
            let numbers = [c.eastings, c.northings, c.height, c.scale];
            if !finite(&numbers)
                || !finite(&c.x_axis)
                || !c.map_unit_meters.is_none_or(f64::is_finite)
            {
                non_finite(
                    out,
                    Case::Other,
                    model,
                    "a value of the coordinate reference system",
                );
            }
        }
        let definition = |at: usize| {
            (self.tables.definitions.id(at)).map_or(Subject::Model, |n| {
                Subject::Owner(OwnerId::Definition(DefinitionId(n)))
            })
        };
        for snap in &features.snaps {
            let numbers = [snap.position_m, snap.normal, snap.third_axis, snap.x_axis];
            if !numbers.iter().all(|v| finite(v)) {
                let subject = snap.definition.map_or(Subject::Model, definition);
                non_finite(out, Case::Other, subject, "a value of a snap");
            }
        }
        for procedure in &features.procedures {
            budget.charge(procedure.results.len().saturating_add(1))?;
            if !procedure.results.iter().all(|r| finite(&r.transform)) {
                let subject = definition(procedure.definition);
                non_finite(
                    out,
                    Case::Other,
                    subject,
                    "the transform of a procedure's result",
                );
            }
        }
        let attribute = |a: &crate::raw_types::Attribute| match a.value {
            crate::raw_types::AttrValue::F64(x) => x.is_finite(),
            _ => true,
        };
        if !raw.attributes.iter().all(attribute) {
            non_finite(out, Case::Other, model, "a value of the model's attributes");
        }
        for set in &raw.dictionaries {
            if !dictionaries_finite(&set.dictionaries, budget)? {
                let subject = self.subject_of(set.owner);
                non_finite(out, Case::Other, subject, "a value of a dictionary");
            }
        }
        Ok(())
    }

    /// What a finding about something [`Owner`](crate::Owner) names is
    /// about; the model for what has no handle of its own.
    pub(crate) fn subject_of(&self, owner: crate::Owner) -> Subject {
        use crate::Owner as O;
        let t = &self.tables;
        let id = |table: &crate::tables::Table, at: usize| table.id(at);
        // An element of a run's mesh or lists.
        let element = |run: usize, kind: Elem, at: usize| {
            let within = Within::of(t.owner(run)?);
            Some((within, t.elements.id(within, kind, at)))
        };
        let owned = match owner {
            O::Model => Some(OwnerId::Model),
            O::Definition(at) => {
                id(&t.definitions, at).map(|n| OwnerId::Definition(DefinitionId(n)))
            }
            O::Material(at) => {
                id(&t.materials, at).map(|n| OwnerId::Material(crate::MaterialId(n)))
            }
            O::Layer(at) => id(&t.layers, at).map(|n| OwnerId::Layer(crate::LayerId(n))),
            O::Face(run, at) => element(run, Elem::Face, at)
                .map(|(within, n)| OwnerId::Face(crate::FaceId { within, n })),
            O::Vertex(run, at) => element(run, Elem::Vertex, at)
                .map(|(within, n)| OwnerId::Vertex(crate::VertexId { within, n })),
            O::Edge(run, at) => element(run, Elem::Edge, at)
                .map(|(within, n)| OwnerId::Edge(crate::EdgeId { within, n })),
            O::Curve(run, at) => element(run, Elem::Curve, at)
                .map(|(within, n)| OwnerId::Curve(crate::CurveId { within, n })),
            O::Instance(run, at) => Some(OwnerId::Instance(t.instance_at(run, at))),
            O::Image(run, at) => {
                let held = self.raw.geometry.get(run);
                let held = held.is_some_and(|r| at < r.images.len());
                (held && t.owner(run).is_some()).then(|| OwnerId::Image(t.image_at(run, at)))
            }
            O::SectionPlane(run, at) => element(run, Elem::SectionPlane, at)
                .map(|(within, n)| OwnerId::SectionPlane(crate::SectionPlaneId { within, n })),
            O::GuidePoint(run, at) => element(run, Elem::GuidePoint, at)
                .map(|(within, n)| OwnerId::GuidePoint(crate::GuidePointId { within, n })),
            O::Polyline(run, at) => element(run, Elem::Polyline, at)
                .map(|(within, n)| OwnerId::Polyline(crate::PolylineId { within, n })),
            O::Guide(at) => id(&t.guides, at).map(|n| OwnerId::Guide(crate::GuideId(n))),
            O::LayerFolder(at) => {
                id(&t.folders, at).map(|n| OwnerId::LayerFolder(crate::LayerFolderId(n)))
            }
            O::Text(at) => id(&t.texts, at).map(|n| OwnerId::Text(crate::TextId(n))),
            O::Dimension(at) => {
                id(&t.dimensions, at).map(|n| OwnerId::Dimension(crate::DimensionId(n)))
            }
            O::RadialDimension(at) => id(&t.radial_dimensions, at)
                .map(|n| OwnerId::RadialDimension(crate::RadialDimensionId(n))),
            O::RenderingOptions => Some(OwnerId::RenderingOptions),
            O::Scene(at) => id(&t.scenes, at).map(|n| OwnerId::Scene(crate::SceneId(n))),
            O::Style(at) => id(&t.styles, at).map(|n| OwnerId::Style(crate::StyleId(n))),
            O::HatchPattern(at) => {
                id(&t.hatch_patterns, at).map(|n| OwnerId::HatchPattern(crate::HatchPatternId(n)))
            }
            _ => None,
        };
        owned.map_or(Subject::Model, Subject::Owner)
    }
}

fn camera_finite(c: &crate::settings::Camera) -> bool {
    finite(&c.eye_m)
        && finite(&c.target_m)
        && finite(&c.up)
        && finite(&[c.fov_deg, c.parallel_height_m, c.aspect_ratio])
        && finite(&[c.scale_2d, c.image_width])
        && finite(&c.offset_2d)
        && finite(&c.undecoded)
}

fn shadows_finite(s: &crate::ShadowInfo) -> bool {
    finite(&[s.longitude, s.latitude, s.tz_offset_h]) && finite(&s.north)
}

fn rendering_finite(r: &crate::RenderingOptions) -> bool {
    use crate::settings::RoValue;
    r.values().into_iter().all(|(_, v)| match v {
        Some(RoValue::F64(x)) => x.is_finite(),
        Some(RoValue::F32(x)) => x.is_finite(),
        _ => true,
    })
}

fn texture_finite(t: &crate::FaceTexture) -> bool {
    finite(&t.front)
        && finite(&t.back)
        && finite(&t.front_extra)
        && finite(&t.back_extra)
        && t.front_pins.iter().chain(&t.back_pins).all(|p| finite(p))
}

fn watermark_finite(w: &crate::Watermark) -> bool {
    finite(&[w.blend, w.scale])
}

fn f32s_finite(values: &[f32]) -> bool {
    values.iter().all(|x| x.is_finite())
}

/// The turns [`hatch_lines_finite`] takes over `lines`.
fn hatch_line_values(lines: &[crate::features::HatchLine]) -> usize {
    lines.iter().fold(0, |n: usize, l| {
        n.saturating_add(l.dashes.len()).saturating_add(1)
    })
}

fn hatch_lines_finite(lines: &[crate::features::HatchLine]) -> bool {
    lines.iter().all(|l| {
        f32s_finite(&[l.angle, l.shift, l.offset])
            && f32s_finite(&l.origin)
            && l.dashes.iter().all(|&(a, b)| f32s_finite(&[a, b]))
    })
}

/// Whether every number a dictionary value holds is finite.
fn value_finite(value: &crate::Value, budget: &Budget) -> Result<bool, Error> {
    use crate::Value;
    let mut open = vec![value];
    while let Some(v) = open.pop() {
        budget.charge(1)?;
        let fine = match v {
            Value::Float(x) => x.is_finite(),
            Value::Double(x) => x.is_finite(),
            Value::Vector(x) | Value::Direction(x) => finite(x),
            Value::Transform(x) => finite(x),
            Value::Array(items) => {
                open.extend(items);
                true
            }
            _ => true,
        };
        if !fine {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether every number the dictionaries hold, to the depth the writers
/// write, is finite.
fn dictionaries_finite(set: &[crate::Dictionary], budget: &Budget) -> Result<bool, Error> {
    let mut open: Vec<(&crate::Dictionary, usize)> = set.iter().map(|d| (d, 1)).collect();
    while let Some((d, depth)) = open.pop() {
        budget.charge(1)?;
        for (_, v) in &d.entries {
            if !value_finite(v, budget)? {
                return Ok(false);
            }
        }
        if depth <= crate::MAX_NESTING {
            open.extend(d.children.iter().map(|c| (c, depth.saturating_add(1))));
        }
    }
    Ok(true)
}

fn axes_finite(a: &crate::settings::Axes) -> bool {
    finite(&a.origin_m) && finite(&a.x) && finite(&a.y) && finite(&a.z)
}

fn check_transform(
    out: &mut Vec<Finding>,
    case: Case,
    subject: Subject,
    what: &str,
    t: &[f64; 13],
) {
    if !finite(t) {
        non_finite(out, case, subject, &format!("the transform of {what}"));
        return;
    }
    let flatness = flatness(t);
    if flatness <= SINGULAR {
        out.push(finding(
            FindingKind::SingularTransform,
            case,
            subject,
            format!("the transform of {what} has a determinant of {flatness} for unit axes"),
        ));
    }
}

/// The measures of a face's plane, inches.
struct PlaneMeasures {
    /// The greatest distance of a vertex of the face's loops from its plane:
    /// the plane through the outer loop's first vertex with the outer loop's
    /// normal, or with the stored normal when the outer loop bounds no area.
    off: f64,
    /// How far the stored normal leans from the outer loop's across the face
    /// (the greatest `|(v - v0) . (s - m)|` over the outer loop's vertices),
    /// and the angle between them in degrees. `None` when the outer loop
    /// bounds no area.
    lean: Option<(f64, f64)>,
}

/// The [`PlaneMeasures`] of a face's loops, with the outer loop's unit
/// normal `loop_normal` and the unit stored normal `stored`.
fn plane_measures(
    outer: &[[f64; 3]],
    holes: &[Vec<[f64; 3]>],
    loop_normal: Option<[f64; 3]>,
    stored: Option<[f64; 3]>,
) -> PlaneMeasures {
    let Some(&o) = outer.first() else {
        return PlaneMeasures {
            off: 0.0,
            lean: None,
        };
    };
    let greatest = |points: &mut dyn Iterator<Item = &[f64; 3]>, n: [f64; 3]| {
        points.map(|&p| dot(sub(p, o), n).abs()).fold(0.0, f64::max)
    };
    let off = loop_normal.or(stored).map_or(0.0, |n| {
        greatest(&mut outer.iter().chain(holes.iter().flatten()), n)
    });
    let lean = loop_normal.zip(stored).map(|(m, s)| {
        let angle = norm(cross(s, m)).atan2(dot(s, m)).to_degrees();
        (greatest(&mut outer.iter(), sub(s, m)), angle)
    });
    PlaneMeasures { off, lean }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// The largest magnitude of a component of `a`.
fn largest(a: [f64; 3]) -> f64 {
    a.iter().fold(0.0, |m, x| m.max(x.abs()))
}

/// The length of `a`, scaled before squaring so that a long finite vector
/// does not overflow.
fn length(a: [f64; 3]) -> f64 {
    let m = largest(a);
    if m == 0.0 {
        return 0.0;
    }
    m * norm(a.map(|x| x / m))
}

/// `a` made unit, scaled before squaring; `None` for a zero vector.
fn unit_of(a: [f64; 3]) -> Option<[f64; 3]> {
    let m = largest(a);
    if m == 0.0 {
        return None;
    }
    let a = a.map(|x| x / m);
    let n = norm(a);
    Some(a.map(|x| x / n))
}

/// A projection of a face's plane onto the coordinate plane its normal is
/// most nearly square to.
enum Flat {
    Xy,
    Zx,
    Yz,
}

impl Flat {
    fn along(normal: [f64; 3]) -> Flat {
        let [x, y, z] = normal.map(f64::abs);
        if z >= x && z >= y {
            Flat::Xy
        } else if y >= x {
            Flat::Zx
        } else {
            Flat::Yz
        }
    }

    fn ring(&self, points: &[[f64; 3]]) -> Vec<[f64; 2]> {
        match self {
            Flat::Xy => points.iter().map(|&[x, y, _]| [x, y]).collect(),
            Flat::Zx => points.iter().map(|&[x, _, z]| [z, x]).collect(),
            Flat::Yz => points.iter().map(|&[_, y, z]| [y, z]).collect(),
        }
    }
}

/// An axis of a [`Flat`] projection.
#[derive(Clone, Copy)]
enum Axis {
    First,
    Second,
}

impl Axis {
    fn of(self, [first, second]: [f64; 2]) -> f64 {
        match self {
            Axis::First => first,
            Axis::Second => second,
        }
    }
}

/// The edges of the closed ring through `points`, as their two ends.
fn closed_edges(points: &[[f64; 2]]) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
    let next = points.iter().cycle().skip(1);
    points.iter().zip(next).map(|(&a, &b)| (a, b))
}

/// The signed distance of `p` from the line through `a` and `b`, 0 when
/// they are one point.
fn side(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let length = d[0].hypot(d[1]);
    if length == 0.0 {
        return 0.0;
    }
    (d[0] * (p[1] - a[1]) - d[1] * (p[0] - a[0])) / length
}

/// How deep two segments cross: the least distance of an end from the
/// other segment's line when the ends of each lie on either side of the
/// other's line, else 0.
fn depth(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> f64 {
    let (c1, d1) = (side(a, b, c), side(a, b, d));
    let (a1, b1) = (side(c, d, a), side(c, d, b));
    if c1 * d1 < 0.0 && a1 * b1 < 0.0 {
        [c1, d1, a1, b1]
            .map(f64::abs)
            .into_iter()
            .fold(f64::INFINITY, f64::min)
    } else {
        0.0
    }
}

/// The depth of the first crossing past [`CROSS_DEPTH`] of two edges of
/// the closed rings: of two edges of the one ring that do not meet when
/// not `between`, else of an edge of the first ring with one of another.
/// A sweep along one axis keeps the pairs tried to those that overlap
/// there; rings whose edges all overlap on both axes still try every pair,
/// so each turn over the open edges is charged.
fn crossing(rings: &[Vec<[f64; 2]>], between: bool, budget: &Budget) -> Result<Option<f64>, Error> {
    struct Segment {
        ring: usize,
        /// The number of edges of the ring.
        of: usize,
        k: usize,
        a: [f64; 2],
        b: [f64; 2],
    }
    let shortest = if between { 1 } else { 4 };
    let least = if between { 2 } else { 1 };
    if rings.len() < least || rings.iter().all(|r| r.len() < shortest) {
        return Ok(None);
    }
    let lo = |s: &Segment, i: Axis| i.of(s.a).min(i.of(s.b));
    let hi = |s: &Segment, i: Axis| i.of(s.a).max(i.of(s.b));
    let mut segments: Vec<Segment> = Vec::new();
    for (ring, points) in rings.iter().enumerate() {
        for (k, (a, b)) in closed_edges(points).enumerate() {
            let of = points.len();
            segments.push(Segment { ring, of, k, a, b });
        }
    }
    // The sweep runs along the axis on which the segments overlap least:
    // the sum of their spans over the span of all of them, which is the
    // average number of segments open at a point of the sweep.
    let crowding = |i: Axis| {
        let spans: f64 = segments.iter().map(|s| hi(s, i) - lo(s, i)).sum();
        let all = segments.iter().map(|s| hi(s, i)).fold(f64::MIN, f64::max)
            - segments.iter().map(|s| lo(s, i)).fold(f64::MAX, f64::min);
        if all > 0.0 {
            spans / all
        } else {
            f64::INFINITY
        }
    };
    let (x, y) = if crowding(Axis::Second) < crowding(Axis::First) {
        (Axis::Second, Axis::First)
    } else {
        (Axis::First, Axis::Second)
    };
    segments.sort_by(|s, t| lo(s, x).total_cmp(&lo(t, x)));
    let mut active: Vec<&Segment> = Vec::new();
    for s in &segments {
        budget.charge(active.len().saturating_add(1))?;
        active.retain(|t| hi(t, x) >= lo(s, x));
        for &t in &active {
            let skip = if between {
                (s.ring == 0) == (t.ring == 0)
            } else {
                let apart = s.k.abs_diff(t.k);
                s.ring != t.ring || apart == 1 || apart.saturating_add(1) == s.of
            };
            if skip || lo(s, y) > hi(t, y) || lo(t, y) > hi(s, y) {
                continue;
            }
            let d = depth(s.a, s.b, t.a, t.b);
            if d > CROSS_DEPTH {
                return Ok(Some(d));
            }
        }
        active.push(s);
    }
    Ok(None)
}

/// How far the first vertex of `hole` that lies outside `outer`, farther
/// than [`CROSS_DEPTH`] from it, does so; `None` when there is none. Every
/// vertex is tried: a hole that meets the outer loop at its own vertices
/// can pass outside there without an edge crossing it. Each is held to
/// every edge of `outer`, and each such turn is charged.
fn outside(outer: &[[f64; 2]], hole: &[[f64; 2]], budget: &Budget) -> Result<Option<f64>, Error> {
    for &p in hole {
        budget.charge(outer.len())?;
        let mut inside = false;
        let mut near = f64::INFINITY;
        for (a, b) in closed_edges(outer) {
            near = near.min(segment_distance(p, a, b));
            if (a[1] > p[1]) != (b[1] > p[1]) {
                let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                if p[0] < x {
                    inside = !inside;
                }
            }
        }
        if near > CROSS_DEPTH && !inside {
            return Ok(Some(near));
        }
    }
    Ok(None)
}

fn segment_distance(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let e = [p[0] - a[0], p[1] - a[1]];
    let length = d[0] * d[0] + d[1] * d[1];
    let t = if length > 0.0 {
        ((e[0] * d[0] + e[1] * d[1]) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (e[0] - t * d[0]).hypot(e[1] - t * d[1])
}

#[cfg(test)]
#[path = "validate_tests.rs"]
mod tests;

//! Text, dimensions, section planes, guides, guide points and polylines.
//!
//! The entities of a kind are paired under a coarse key (a text's content, a
//! guide's point and direction, nothing at all for dimensions and polylines),
//! then greedily by the fewest differing properties.

use std::f64::consts::TAU;

use serde_json::Value;
use skpwright::{
    Anchor, CurveArc, DimensionId, EdgeId, Entities, EntityId, GuideId, GuidePointId, InstanceId,
    Leader, MaterialId, PolylineId, RadialDimensionId, SectionPlaneId, TextId,
};

use crate::check::{
    edge_key, k6, key, pair, point, points, reference, text, Check, Diff, List, Module,
};
use crate::geometry::{ARC_NORMAL, END_RAD, END_RAD_CONVERTED};
use crate::load::num;
use crate::table::{agrees, compare, row, Class, Row, Table, Val};

pub const MODULE: Module = Module {
    keys,
    index,
    ref_key,
    compare: run,
};

/// The in-scope files whose README entry says a dimension's text was
/// overridden, where the override must read as non-empty. There is none.
const OVERRIDDEN: &[&str] = &[];

/// Keys checked by hand-written code.
const BY_HAND: &[&str] = &[
    "text.kind",
    "dimension.kind",
    "radial_dimension.kind",
    "section_plane.kind",
    "guide.kind",
    "guide_point.kind",
    "polyline.kind",
    "vertex.point",
    "text.leader_offset",
    "text_anchor.point",
    "anchor.point",
    "anchor.attached",
    "dimension.plane",
    "dimension.offset_vector",
    "radial_dimension.arc_edges",
    "radial_dimension.arc",
    "radial_dimension.leader_points",
    "section_plane.active",
    "guide.start",
    "guide.end",
];

fn material_ref(c: &Check, id: Option<MaterialId>) -> Val {
    Val::Ref(id.map(|id| c.materials.of(id)))
}

/// The layer, visibility, material, shadow and id rows every kind here has.
macro_rules! drawn_rows {
    ($view:ident) => {
        [
            row("layer", Class::Ref, |c, id| {
                let layer = c.model.$view(id)?.layer();
                Some(Val::Ref(Some(c.layers.of(layer))))
            }),
            row("hidden", Class::Exact, |c, id| {
                Some(Val::Bool(c.model.$view(id)?.hidden()))
            }),
            row("material", Class::Ref, |c, id| {
                Some(material_ref(c, c.model.$view(id)?.material()))
            }),
            row("casts_shadows", Class::Exact, |c, id| {
                Some(Val::Bool(c.model.$view(id)?.casts_shadows()))
            }),
            row("receives_shadows", Class::Exact, |c, id| {
                Some(Val::Bool(c.model.$view(id)?.receives_shadows()))
            }),
            row("persistent_id", Class::Pid, |c, id| {
                Some(Val::Int(c.model.$view(id)?.persistent_id().into()))
            }),
        ]
    };
}

const TEXT_DRAWN: &[Row<TextId>] = &drawn_rows!(text);
const DIMENSION_DRAWN: &[Row<DimensionId>] = &drawn_rows!(dimension);
const RADIAL_DRAWN: &[Row<RadialDimensionId>] = &drawn_rows!(radial_dimension);
const SECTION_ROWS: &[Row<SectionPlaneId>] = &drawn_rows!(section_plane);
const GUIDE_ROWS: &[Row<GuideId>] = &drawn_rows!(guide);
const GUIDE_POINT_ROWS: &[Row<GuidePointId>] = &drawn_rows!(guide_point);
const POLYLINE_ROWS: &[Row<PolylineId>] = &drawn_rows!(polyline);

const TEXT_SHARED: Table<TextId> = Table {
    kinds: &["text"],
    rows: TEXT_DRAWN,
};
const DIMENSION_SHARED: Table<DimensionId> = Table {
    kinds: &["dimension"],
    rows: DIMENSION_DRAWN,
};
const RADIAL_SHARED: Table<RadialDimensionId> = Table {
    kinds: &["radial_dimension"],
    rows: RADIAL_DRAWN,
};
const SECTION_SHARED: Table<SectionPlaneId> = Table {
    kinds: &["section_plane"],
    rows: SECTION_ROWS,
};
const GUIDE_SHARED: Table<GuideId> = Table {
    kinds: &["guide"],
    rows: GUIDE_ROWS,
};
const GUIDE_POINT_SHARED: Table<GuidePointId> = Table {
    kinds: &["guide_point"],
    rows: GUIDE_POINT_ROWS,
};
const POLYLINE_SHARED: Table<PolylineId> = Table {
    kinds: &["polyline"],
    rows: POLYLINE_ROWS,
};

const TEXT: Table<TextId> = Table {
    kinds: &["text"],
    rows: &[
        row("content", Class::Exact, |c, id| {
            Some(Val::Str(c.model.text(id)?.content().into()))
        }),
        row("leader", Class::Exact, |c, id| {
            let leader = match c.model.text(id)?.leader() {
                Leader::None => 0,
                Leader::ViewBased => 1,
                Leader::Pushpin => 2,
                // `Leader` is exhaustive under `unstable` only.
                #[allow(unreachable_patterns)]
                _ => -1,
            };
            Some(Val::Int(leader))
        }),
        row("arrow", Class::Exact, |c, id| {
            Some(Val::Int(c.model.text(id)?.arrow().into()))
        }),
        row("leader_hidden", Class::Exact, |c, id| {
            Some(Val::Bool(c.model.text(id)?.leader_hidden()))
        }),
    ],
};

const DIMENSION: Table<DimensionId> = Table {
    kinds: &["dimension"],
    rows: &[
        // The getter is the text's place against the line, which the console
        // calls the aligned text position. No value of the getter is given
        // as the dump's: only the pair stored 3, reported 2, has been seen,
        // and a candidate entry holds it.
        row("aligned_text_position", Class::Exact, |c, id| {
            let stored = c.model.dimension(id)?.text_position();
            Some(Val::Str(format!("stored {stored}")))
        }),
        row("aligned", Class::Exact, |c, id| {
            Some(Val::Bool(c.model.dimension(id)?.aligned()))
        }),
        row("arrow", Class::Exact, |c, id| {
            Some(Val::Int(c.model.dimension(id)?.arrow().into()))
        }),
    ],
};

const RADIAL: Table<RadialDimensionId> = Table {
    kinds: &["radial_dimension"],
    rows: &[
        row("aligned", Class::Exact, |c, id| {
            Some(Val::Bool(c.model.radial_dimension(id)?.aligned()))
        }),
        row("arrow", Class::Exact, |c, id| {
            Some(Val::Int(c.model.radial_dimension(id)?.arrow().into()))
        }),
    ],
};

const SECTION: Table<SectionPlaneId> = Table {
    kinds: &["section_plane"],
    rows: &[
        // A unit normal SketchUp normalizes, and the offset that goes with it.
        row("plane", Class::Ulp(4), |c, id| {
            Some(Val::Nums(c.model.section_plane(id)?.plane().to_vec()))
        }),
    ],
};

const GUIDE: Table<GuideId> = Table {
    kinds: &["guide"],
    rows: &[
        row("point", Class::Exact, |c, id| {
            Some(Val::Nums(c.model.guide(id)?.point().to_vec()))
        }),
        // A unit vector SketchUp normalizes.
        row("direction", Class::Ulp(4), |c, id| {
            Some(Val::Nums(c.model.guide(id)?.direction().to_vec()))
        }),
    ],
};

const GUIDE_POINT: Table<GuidePointId> = Table {
    kinds: &["guide_point"],
    rows: &[row("point", Class::Exact, |c, id| {
        Some(Val::Nums(c.model.guide_point(id)?.point().to_vec()))
    })],
};

fn keys() -> Vec<String> {
    TEXT.keys()
        .chain(TEXT_SHARED.keys())
        .chain(DIMENSION.keys())
        .chain(DIMENSION_SHARED.keys())
        .chain(RADIAL.keys())
        .chain(RADIAL_SHARED.keys())
        .chain(SECTION.keys())
        .chain(SECTION_SHARED.keys())
        .chain(GUIDE.keys())
        .chain(GUIDE_SHARED.keys())
        .chain(GUIDE_POINT.keys())
        .chain(GUIDE_POINT_SHARED.keys())
        .chain(POLYLINE_SHARED.keys())
        .chain(BY_HAND.iter().map(|k| k.to_string()))
        .collect()
}

/// What an anchor is, in the terms of the dump.
struct Resolved {
    /// The entity it names and the placements leading to it.
    entity: Option<(EntityId, Vec<InstanceId>)>,
    /// The point in the entity's own container, where the variant has one.
    local: Option<[f64; 3]>,
}

fn edge_ends(c: &Check, id: EntityId) -> Option<[[f64; 3]; 2]> {
    let EntityId::Edge(id) = id else {
        return None;
    };
    let ends = c.model.edge(id)?.ends();
    Some([c.model.point(ends[0])?, c.model.point(ends[1])?])
}

fn resolve(c: &Check, anchor: &Anchor) -> Resolved {
    let (entity, path, local) = match anchor {
        Anchor::Point(p) => {
            return Resolved {
                entity: None,
                local: Some(*p),
            }
        }
        Anchor::Vertex { entity, path } => {
            let local = match entity {
                EntityId::Vertex(v) => c.model.point(*v),
                _ => None,
            };
            (*entity, path, local)
        }
        Anchor::EdgeMidpoint { entity, path } => {
            let local =
                edge_ends(c, *entity).map(|[a, b]| std::array::from_fn(|i| (a[i] + b[i]) / 2.0));
            (*entity, path, local)
        }
        Anchor::OnEdge {
            entity,
            path,
            parameter,
        } => {
            let local = edge_ends(c, *entity)
                .map(|[a, b]| std::array::from_fn(|i| a[i] + parameter * (b[i] - a[i])));
            (*entity, path, local)
        }
        Anchor::ArcCenter { entity, path } => {
            let curve = match entity {
                EntityId::Edge(e) => c.model.edge(*e).and_then(|e| e.curve()),
                EntityId::Curve(id) => Some(*id),
                _ => None,
            };
            let arc = curve.and_then(|id| c.model.curve(id)?.arc());
            (*entity, path, arc.map(|a| a.center))
        }
        Anchor::OnFace { entity, path, .. } => (*entity, path, None),
        Anchor::EdgesMeet {
            first, first_path, ..
        } => (*first, first_path, None),
        _ => {
            return Resolved {
                entity: None,
                local: None,
            }
        }
    };
    Resolved {
        entity: Some((entity, path.clone())),
        local,
    }
}

/// A point carried out of the placements of a path, the innermost first.
fn carried(c: &Check, path: &[InstanceId], p: [f64; 3]) -> [f64; 3] {
    path.iter().rev().fold(p, |p, &i| {
        let m = c.model.instance(i).unwrap().transform().to_matrix();
        let at = |r: usize| m[r][0] * p[0] + m[r][1] * p[1] + m[r][2] * p[2] + m[r][3];
        let w = at(3);
        std::array::from_fn(|r| at(r) / w)
    })
}

/// The point of an anchor in the annotation's own container.
fn in_container(c: &Check, anchor: &Anchor) -> Option<[f64; 3]> {
    let found = resolve(c, anchor);
    let path = found.entity.as_ref().map_or(&[][..], |e| &e.1);
    found.local.map(|p| carried(c, path, p))
}

fn diff(property: &str, dump: impl ToString, got: impl ToString) -> Diff {
    Diff {
        property: property.into(),
        dump: dump.to_string(),
        got: got.to_string(),
    }
}

/// The anchor's point in the annotation's own container against the one the
/// dump gives.
fn anchor_point(c: &Check, property: &str, value: &Value, anchor: &Anchor) -> Option<Diff> {
    let want = value.get("point")?;
    // Their points are not in a decoded frame.
    if matches!(
        anchor,
        Anchor::OnFace { .. } | Anchor::EdgesMeet { .. } | Anchor::Other(_)
    ) {
        return None;
    }
    c.note(property, want);
    let got = in_container(c, anchor);
    let through_path = resolve(c, anchor).entity.is_some_and(|e| !e.1.is_empty());
    // Carried through a path, the point is computed here.
    let class = if through_path {
        Class::Tol(1e-9)
    } else {
        Class::Exact
    };
    let held = got.map_or(Val::Null, |p| Val::Nums(p.to_vec()));
    (!agrees(c, class, want, &held)).then(|| diff(property, want, format!("{got:?} {anchor:?}")))
}

/// What the anchor is attached to: the reference, the local point exactly,
/// and as much of the path as the dump's definition tells.
fn attached(c: &Check, within: Option<&str>, value: &Value, anchor: &Anchor) -> Option<Diff> {
    let want = value.get("attached")?;
    let wrong = |why: &str| Some(diff("anchor.attached", want, format!("{why}: {anchor:?}")));
    c.note("anchor.attached", want);
    let kind = text(&want["kind"]);
    match anchor {
        // Of these only the kind is compared.
        Anchor::OnFace { .. } if kind == "face" => return None,
        Anchor::EdgesMeet { .. } if kind == "edge" => return None,
        Anchor::OnFace { .. } | Anchor::EdgesMeet { .. } => return wrong("kind"),
        Anchor::Other(_) => return wrong("other"),
        _ => {}
    }
    let Some((entity, path)) = resolve(c, anchor).entity else {
        return if want.is_null() {
            None
        } else {
            wrong("unattached")
        };
    };
    if c.refs.get(&entity) != c.dump_ref(want).as_ref() {
        return wrong(c.refs.get(&entity).map_or("unindexed", String::as_str));
    }
    let exact = |p: [f64; 3], q: [f64; 3]| (0..3).all(|i| p[i] == q[i]);
    let local = match entity {
        EntityId::Vertex(v) => {
            c.note("vertex.point", &want["point"]);
            let p = c.model.point(v);
            p.is_some_and(|p| exact(p, point(&want["point"])))
        }
        EntityId::Edge(_) => edge_ends(c, entity).is_some_and(|[a, b]| {
            let (s, e) = (point(&want["start"]), point(&want["end"]));
            exact(a, s) && exact(b, e) || exact(a, e) && exact(b, s)
        }),
        _ => true,
    };
    if !local {
        return wrong("local point differs");
    }
    let held = want["within"].as_str();
    let consistent = if held == within {
        path.is_empty()
    } else {
        let placed = path.last().and_then(|&i| c.model.instance(i)?.definition());
        placed.is_some_and(|d| held == Some(c.definitions.of(d).as_str()))
    };
    if consistent {
        None
    } else {
        wrong("path")
    }
}

fn text_diffs(c: &Check, value: &Value, id: TextId) -> Vec<Diff> {
    let mut out = compare(c, &TEXT, "text", value, id);
    out.extend(compare(c, &TEXT_SHARED, "text", value, id));
    let view = c.model.text(id).unwrap();
    out.extend(anchor_point(
        c,
        "text_anchor.point",
        &value["anchor"],
        &view.anchor(),
    ));
    // Null for a screen text, whose getter's numbers are no stored value.
    let want = &value["leader_offset"];
    c.note("text.leader_offset", want);
    if want.is_array() {
        let got = Val::Nums(view.leader_offset().to_vec());
        if !agrees(c, Class::Exact, want, &got) {
            out.push(diff("text.leader_offset", want, format!("{got:?}")));
        }
    }
    out
}

/// The inches a default text shows, in the one format the dumps hold: feet,
/// whole inches and a fraction, after "DIA " or "R" for an arc.
fn shown_inches(text: &str) -> Option<f64> {
    let text = text.strip_suffix('"')?;
    let text = text.strip_prefix("DIA ").unwrap_or(text);
    let text = text.strip_prefix('R').unwrap_or(text);
    let whole = |s: &str| s.parse::<u32>().ok().map(f64::from);
    let (feet, inches) = match text.split_once("' ") {
        Some((feet, inches)) => (whole(feet)?, inches),
        None => (0.0, text),
    };
    let part = |s: &str| match s.split_once('/') {
        Some((n, d)) => Some(whole(n)? / whole(d)?),
        None => whole(s),
    };
    let inches = inches
        .split(' ')
        .try_fold(0.0, |sum, s| Some(sum + part(s)?))?;
    Some(feet * 12.0 + inches)
}

/// What a dimension measures, from the dump alone: the diameter or radius of
/// its arc, or the distance of its points along the axis of the plane that
/// is square to the offset.
fn measured(value: &Value) -> Option<f64> {
    if value["arc"].is_object() {
        let radius = num(&value["arc"]["radius"])?;
        let diameter = value["text"].as_str()?.starts_with("DIA ");
        return Some(if diameter { 2.0 * radius } else { radius });
    }
    let start = point(&value["start"]["point"]);
    let end = point(&value["end"]["point"]);
    let along: [f64; 3] = std::array::from_fn(|i| end[i] - start[i]);
    let offset = point(&value["offset_vector"]);
    let plane = value["plane"].as_array()?;
    let n: Vec<f64> = plane.iter().filter_map(num).collect();
    let axis = cross([*n.first()?, *n.get(1)?, *n.get(2)?], offset);
    let length = dot(axis, axis).sqrt();
    Some(if length > 0.0 {
        dot(along, axis).abs() / length
    } else {
        dot(along, along).sqrt()
    })
}

/// A default text shows what is measured, to 1/16 inch, so an empty override
/// with a dump text that is no such text is a misread. The default text
/// itself has no getter, so only a non-empty override is compared.
fn shown_text(c: &Check, property: &str, value: &Value, got: &str) -> Option<Diff> {
    let want = value.get("text")?.as_str()?;
    let wrong = if got.is_empty() {
        let shown = shown_inches(want).zip(measured(value));
        !shown.is_some_and(|(shown, real)| (shown - real).abs() <= 1.0 / 32.0)
            || OVERRIDDEN.contains(&c.file.as_str())
    } else {
        want != got
    };
    wrong.then(|| diff(property, want, format!("override {got:?}")))
}

fn dimension_diffs(c: &Check, within: Option<&str>, value: &Value, id: DimensionId) -> Vec<Diff> {
    let mut out = compare(c, &DIMENSION, "dimension", value, id);
    out.extend(compare(c, &DIMENSION_SHARED, "dimension", value, id));
    let view = c.model.dimension(id).unwrap();
    for (end, anchor) in [("start", view.start()), ("end", view.end())] {
        let value = &value[end];
        out.extend(anchor_point(c, "anchor.point", value, &anchor));
        out.extend(attached(c, within, value, &anchor));
    }
    out.extend(shown_text(c, "dimension.text", value, view.text_override()));
    c.note("dimension.plane", &value["plane"]);
    c.note("dimension.offset_vector", &value["offset_vector"]);
    if let Some(plane) = value["plane"].as_array() {
        // The getter has the normal only.
        let want = Value::from(plane[..3].to_vec());
        let got = Val::Nums(view.normal().to_vec());
        if !agrees(c, Class::Ulp(4), &want, &got) {
            out.push(diff("dimension.plane", want, format!("{got:?}")));
        }
    }
    if value["offset_vector"].is_array() {
        // The getter has one signed length. On every dump the vector is that
        // length along the y axis of the dimension's basis, the normal
        // crossed with the x axis, or against the x axis where the y axis is
        // the one measured along.
        let v = point(&value["offset_vector"]);
        let x = view.x_axis();
        let (on_x, on_y) = (dot(v, x), dot(v, cross(view.normal(), x)));
        let want = if on_y.abs() >= on_x.abs() {
            on_y
        } else {
            -on_x
        };
        let length = dot(v, v).sqrt();
        // Computed here from the vector.
        if (want - view.offset()).abs() > 1e-9 || (length - view.offset().abs()).abs() > 1e-9 {
            out.push(diff("dimension.offset_vector", want, view.offset()));
        }
    }
    out
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

/// The leader as the getter gives it, from the dump's arc and leader points:
/// the angle of the point on the curve from the x axis, and the radius less
/// the distance of the leader's end from the center.
fn leader_of(value: &Value) -> Option<[f64; 2]> {
    let arc = &value["arc"];
    let ends = points(&value["leader_points"]);
    if !arc.is_object() || ends.len() < 2 {
        return None;
    }
    let center = point(&arc["center"]);
    let (x, n) = (point(&arc["x_axis"]), point(&arc["normal"]));
    let y = cross(n, x);
    let from = |p: [f64; 3]| -> [f64; 3] { std::array::from_fn(|i| p[i] - center[i]) };
    let on = from(ends[1]);
    let out = from(ends[0]);
    let angle = dot(on, y).atan2(dot(on, x));
    Some([angle, num(&arc["radius"])? - dot(out, out).sqrt()])
}

/// The dump names the measured arc and Skpwright an edge of it, so the
/// curves are compared by their content keys. The arc's own properties are
/// checked on the curve where it sits in its entity list. A dimension that
/// holds the arc itself has no curve, and is compared by the arc's values.
fn radial_arc(
    c: &Check,
    value: &Value,
    edge: Option<EdgeId>,
    arc: Option<CurveArc>,
) -> Option<Diff> {
    let property = "radial_dimension.arc";
    if !value.is_object() {
        let held = edge.is_some() || arc.is_some();
        return held.then(|| diff(property, value, "an edge or an arc"));
    }
    c.note(property, value);
    if let Some(a) = arc {
        // The classes of the curve rows.
        let rows = [
            ("center", Class::Tol(1e-11), a.center.to_vec()),
            ("normal", ARC_NORMAL, a.normal.to_vec()),
            ("x_axis", Class::Tol(2.8e-13), a.x_axis.to_vec()),
            ("y_axis", Class::Tol(2.8e-13), a.y_axis.to_vec()),
            ("radius", Class::Tol(7e-14), vec![a.radius]),
            ("start_rad", Class::Exact, vec![a.start_rad]),
            (
                "end_rad",
                if c.converted {
                    END_RAD_CONVERTED
                } else {
                    END_RAD
                },
                vec![a.end_rad],
            ),
        ];
        let wrong = rows.into_iter().any(|(name, class, got)| {
            let got = match got[..] {
                [x] => Val::Num(x),
                _ => Val::Nums(got),
            };
            !agrees(c, class, &value[name], &got)
        });
        return wrong.then(|| diff(property, value, format!("{a:?}")));
    }
    let curve = edge.and_then(|e| c.model.edge(e)?.curve());
    let got = curve.map(|id| c.curve_keys[&id].clone());
    let want = c.dump_ref(value);
    (got.is_none() || want != got).then(|| diff(property, value, format!("{got:?}")))
}

fn radial_diffs(c: &Check, value: &Value, id: RadialDimensionId) -> Vec<Diff> {
    let mut out = compare(c, &RADIAL, "radial_dimension", value, id);
    out.extend(compare(c, &RADIAL_SHARED, "radial_dimension", value, id));
    let view = c.model.radial_dimension(id).unwrap();
    let property = "radial_dimension.text";
    out.extend(shown_text(c, property, value, view.text_override()));
    let (edge, arc) = (view.edge(), view.arc());
    if let Some(want) = value["arc_edges"].as_array() {
        // The getter names one of the measured arc's edges.
        let property = "radial_dimension.arc_edges";
        if edge.is_some() || arc.is_none() {
            c.note(property, &value["arc_edges"]);
        }
        match edge {
            Some(edge) => {
                let got = c.refs.get(&edge.into());
                if !want.iter().any(|w| c.dump_ref(w).as_ref() == got) {
                    let got = format!("{got:?}");
                    out.push(diff(property, &value["arc_edges"], got));
                }
            }
            None if arc.is_none() => {
                out.push(diff(property, &value["arc_edges"], "neither edge nor arc"));
            }
            None => {}
        }
    }
    out.extend(radial_arc(c, &value["arc"], edge, arc));
    if let Some(want) = leader_of(value) {
        c.note("radial_dimension.leader_points", &value["leader_points"]);
        let got = view.leader();
        let turn = (got[0] - want[0]).rem_euclid(TAU);
        // Computed here from three points of the dump.
        if turn.min(TAU - turn) > 1e-9 || (got[1] - want[1]).abs() > 1e-9 {
            out.push(diff(
                "radial_dimension.leader_points",
                format!("{want:?}"),
                format!("{got:?}"),
            ));
        }
    }
    out
}

fn section_diffs(c: &Check, entities: Entities, value: &Value, id: SectionPlaneId) -> Vec<Diff> {
    let mut out = compare(c, &SECTION, "section_plane", value, id);
    out.extend(compare(c, &SECTION_SHARED, "section_plane", value, id));
    if let Some(want) = value["active"].as_bool() {
        let got = c.model.active_section_plane(entities) == Some(id);
        c.note("section_plane.active", &value["active"]);
        if want != got {
            out.push(diff("section_plane.active", want, got));
        }
    }
    out
}

fn guide_diffs(c: &Check, value: &Value, id: GuideId) -> Vec<Diff> {
    let mut out = compare(c, &GUIDE, "guide", value, id);
    out.extend(compare(c, &GUIDE_SHARED, "guide", value, id));
    let view = c.model.guide(id).unwrap();
    // Up to 2017 the dash pattern is not stored: SketchUp reports 0 and the
    // getter its documented solid pattern. Every dump is of such a file.
    if let Some(want) = value.get("stipple") {
        let got = view.stipple();
        if want.as_u64() != Some(0) || got != 0xFFFF {
            out.push(diff("guide.stipple", want, got));
        }
    }
    let (p, d, bounds) = (view.point(), view.direction(), view.bounds());
    for (end, property, t) in [
        ("start", "guide.start", bounds[0]),
        ("end", "guide.end", bounds[1]),
    ] {
        let Some(want) = value.get(end) else {
            continue;
        };
        let got: Option<[f64; 3]> =
            (t.abs() < 1e30).then(|| std::array::from_fn(|i| p[i] + d[i] * t));
        let held = got.map_or(Val::Null, |p| Val::Nums(p.to_vec()));
        c.note(property, want);
        // Computed here from the point, the direction and the parameter.
        if !agrees(c, Class::Tol(1e-9), want, &held) {
            out.push(diff(property, want, format!("{got:?}")));
        }
    }
    out
}

fn plane_key(plane: [f64; 4]) -> String {
    format!("{:?}", plane.map(k6))
}

fn dump_plane_key(value: &Value) -> String {
    plane_key(std::array::from_fn(|i| {
        num(&value["plane"][i]).unwrap_or(f64::NAN)
    }))
}

fn point_key(p: [f64; 3]) -> String {
    format!("{:?}", key(p))
}

/// The anchor points of a text or a dimension, quantized.
fn anchor_key(c: &Check, anchors: &[Anchor]) -> String {
    let at = anchors.iter().map(|a| in_container(c, a).map(key));
    format!("{:?}", at.collect::<Vec<_>>())
}

fn dump_anchor_key(values: &[&Value]) -> String {
    let at = values.iter().map(|v| v.is_array().then(|| key(point(v))));
    format!("{:?}", at.collect::<Vec<_>>())
}

fn index(c: &mut Check) {
    let containers: Vec<(Option<String>, Entities)> = std::iter::once((None, Entities::Root))
        .chain(c.model.definitions().map(|id| {
            let name = c.definitions.of(id);
            (Some(name), Entities::Definition(id))
        }))
        .collect();
    let mut refs: Vec<(EntityId, String)> = Vec::new();
    for (within, entities) in containers {
        let within = within.as_deref();
        let model = c.model;
        for id in model.section_planes(entities) {
            let at = plane_key(model.section_plane(id).unwrap().plane());
            refs.push((id.into(), reference("section_plane", within, &at)));
        }
        for id in model.guides(entities) {
            let g = model.guide(id).unwrap();
            let at = edge_key(g.point(), g.direction());
            refs.push((id.into(), reference("guide", within, &at)));
        }
        for id in model.guide_points(entities) {
            let at = point_key(model.guide_point(id).unwrap().point());
            refs.push((id.into(), reference("guide_point", within, &at)));
        }
        for id in model.texts(entities) {
            let t = model.text(id).unwrap();
            let at = format!("{:?}{}", t.content(), anchor_key(c, &[t.anchor()]));
            refs.push((id.into(), reference("text", within, &at)));
        }
        for id in model.dimensions(entities) {
            let d = model.dimension(id).unwrap();
            let at = anchor_key(c, &[d.start(), d.end()]);
            refs.push((id.into(), reference("dimension", within, &at)));
        }
    }
    c.refs.extend(refs);
}

fn ref_key(_: &Check, kind: &str, value: &Value) -> Option<String> {
    Some(match kind {
        "section_plane" => dump_plane_key(value),
        "guide" => edge_key(point(&value["point"]), point(&value["direction"])),
        "guide_point" => point_key(point(&value["point"])),
        "text" => format!(
            "{:?}{}",
            text(&value["content"]),
            dump_anchor_key(&[&value["point"]])
        ),
        "dimension" => dump_anchor_key(&[&value["start"], &value["end"]]),
        _ => return None,
    })
}

/// Pair one kind of a list and report it.
fn settle<I: Copy>(
    c: &mut Check,
    list: &List,
    kind: &str,
    dump_key: impl Fn(&Value) -> String,
    skp: Vec<(String, I)>,
    diffs: impl Fn(&Check, &Value, I) -> Vec<Diff>,
) {
    let dump = list.of(kind).map(|e| (dump_key(e), e)).collect();
    let paired = pair(dump, skp, |d, id| diffs(c, d, id));
    c.settle(list.within, kind, paired);
}

fn run(c: &mut Check) {
    for list in c.lists() {
        let (model, within, entities) = (c.model, list.within, list.entities);
        let none = |_: &Value| String::new();

        let skp = model
            .texts(entities)
            .map(|id| (model.text(id).unwrap().content().to_string(), id))
            .collect();
        let content = |d: &Value| text(&d["content"]).to_string();
        settle(c, &list, "text", content, skp, text_diffs);

        let skp = model
            .dimensions(entities)
            .map(|id| (String::new(), id))
            .collect();
        settle(c, &list, "dimension", none, skp, |c, d, id| {
            dimension_diffs(c, within, d, id)
        });

        let skp = model
            .radial_dimensions(entities)
            .map(|id| (String::new(), id))
            .collect();
        settle(c, &list, "radial_dimension", none, skp, radial_diffs);

        let skp = model
            .section_planes(entities)
            .map(|id| (plane_key(model.section_plane(id).unwrap().plane()), id))
            .collect();
        settle(
            c,
            &list,
            "section_plane",
            dump_plane_key,
            skp,
            |c, d, id| section_diffs(c, entities, d, id),
        );

        let skp = model
            .guides(entities)
            .map(|id| {
                let g = model.guide(id).unwrap();
                (edge_key(g.point(), g.direction()), id)
            })
            .collect();
        let line = |d: &Value| edge_key(point(&d["point"]), point(&d["direction"]));
        settle(c, &list, "guide", line, skp, guide_diffs);

        let skp = model
            .guide_points(entities)
            .map(|id| (point_key(model.guide_point(id).unwrap().point()), id))
            .collect();
        let at = |d: &Value| point_key(point(&d["point"]));
        settle(c, &list, "guide_point", at, skp, |c, d, id| {
            let mut out = compare(c, &GUIDE_POINT, "guide_point", d, id);
            out.extend(compare(c, &GUIDE_POINT_SHARED, "guide_point", d, id));
            out
        });

        let skp = model
            .polylines(entities)
            .map(|id| (String::new(), id))
            .collect();
        settle(c, &list, "polyline", none, skp, |c, d, id| {
            compare(c, &POLYLINE_SHARED, "polyline", d, id)
        });
    }
}

//! The geometry of every entity list: edges, curves, faces and their loops,
//! placements, images and the definitions that hold them.

use std::collections::BTreeMap;

use serde_json::Value;
use skpwright::{
    CurveId, DefinitionId, DefinitionKind, EdgeId, Entities, FaceId, ImageId, InstanceId, LayerId,
    MaterialId, Side,
};

use crate::check::{
    curve_key, dashed_guid, dump_numbers, edge_key, face_key, items, key, loop_key, matrix, pair,
    placement_key, point, points, reference, short_guid, text, Check, Diff, List, Module,
};
use crate::table::{compare, row, Class, Table, Val};

pub const MODULE: Module = Module {
    keys,
    index,
    ref_key,
    compare: run,
};

/// Keys checked by the pairing and by the loop alignment below.
const BY_HAND: &[&str] = &[
    "edge.kind",
    "face.kind",
    "image.kind",
    "face.outer",
    "face.holes",
    "definition.entities",
];

fn material_ref(c: &Check, id: Option<MaterialId>) -> Val {
    Val::Ref(id.map(|id| c.materials.of(id)))
}

fn layer_ref(c: &Check, id: LayerId) -> Val {
    Val::Ref(Some(c.layers.of(id)))
}

fn nums<const N: usize>(n: [f64; N]) -> Val {
    Val::Nums(n.to_vec())
}

fn ends(c: &Check, id: EdgeId) -> [[f64; 3]; 2] {
    let ends = c.model.edge(id).unwrap().ends();
    ends.map(|v| c.model.point(v).unwrap())
}

fn members_key(c: &Check, id: CurveId) -> String {
    let edges = c.model.curve(id).unwrap().edges();
    let members = edges.into_iter().map(|e| {
        let [a, b] = ends(c, e);
        edge_key(a, b)
    });
    curve_key(members.collect())
}

fn definition_name(c: &Check, id: Option<DefinitionId>) -> Option<String> {
    id.map(|id| c.definitions.of(id))
}

/// The layer, visibility, shadow and id rows that the drawn kinds share.
macro_rules! drawn_rows {
    ($view:ident) => {
        [
            row("layer", Class::Ref, |c, id| {
                Some(layer_ref(c, c.model.$view(id)?.layer()))
            }),
            row("hidden", Class::Exact, |c, id| {
                Some(Val::Bool(c.model.$view(id)?.hidden()))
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

const EDGE_DRAWN: &[crate::table::Row<EdgeId>] = &drawn_rows!(edge);
const FACE_DRAWN: &[crate::table::Row<FaceId>] = &drawn_rows!(face);
const PLACED_DRAWN: &[crate::table::Row<InstanceId>] = &drawn_rows!(instance);
const IMAGE_DRAWN: &[crate::table::Row<ImageId>] = &drawn_rows!(image);

const EDGE_SHARED: Table<EdgeId> = Table {
    kinds: &["edge"],
    rows: EDGE_DRAWN,
};

const EDGE: Table<EdgeId> = Table {
    kinds: &["edge"],
    rows: &[
        row("start", Class::Exact, |c, id| Some(nums(ends(c, id)[0]))),
        row("end", Class::Exact, |c, id| Some(nums(ends(c, id)[1]))),
        row("soft", Class::Exact, |c, id| {
            Some(Val::Bool(c.model.edge(id)?.soft()))
        }),
        row("smooth", Class::Exact, |c, id| {
            Some(Val::Bool(c.model.edge(id)?.smooth()))
        }),
        row("curve", Class::Ref, |c, id| {
            let curve = c.model.edge(id)?.curve();
            Some(Val::Ref(curve.map(|curve| c.curve_keys[&curve].clone())))
        }),
        row("material", Class::Ref, |c, id| {
            Some(material_ref(c, c.model.edge(id)?.material()))
        }),
        row("vertex_persistent_ids", Class::Pid, |c, id| {
            let ids = c.model.edge(id)?.ends().map(|v| {
                let vertex = c.model.vertex(v).unwrap();
                f64::from(vertex.persistent_id())
            });
            Some(nums(ids))
        }),
    ],
};

/// An arc's value, or null for a curve that is no arc.
fn arc(c: &Check, id: CurveId, get: fn(skpwright::CurveArc) -> Val) -> Option<Val> {
    Some(c.model.curve(id)?.arc().map_or(Val::Null, get))
}

pub const ARC_NORMAL: Class = Class::UlpOr(4, 1e-15);
pub const END_RAD: Class = Class::Ulp(2);
/// A conversion takes the angles again and stores them; the largest
/// difference measured is 4.5e-16.
pub const END_RAD_CONVERTED: Class = Class::Tol(4.5e-15);

const CURVE: Table<CurveId> = Table {
    kinds: &["curve"],
    rows: &[
        row("kind", Class::Exact, |c, id| {
            let arc = c.model.curve(id)?.arc().is_some();
            Some(Val::Str(if arc { "arc" } else { "curve" }.into()))
        }),
        row("first_edge", Class::Exact, |c, id| {
            let &first = c.model.curve(id)?.edges().first()?;
            let [a, b] = ends(c, first);
            Some(Val::Nums([a, b].concat()))
        }),
        row("member_count", Class::Exact, |c, id| {
            Some(Val::Int(c.model.curve(id)?.edges().len() as i64))
        }),
        // Computed; the largest difference measured is 9.1e-13.
        row("center", Class::Tol(1e-11), |c, id| {
            arc(c, id, |a| nums(a.center))
        }),
        // Components near zero differ by up to 3e-30.
        row("normal", ARC_NORMAL, |c, id| arc(c, id, |a| nums(a.normal))),
        // Computed; the largest difference measured is 2.8e-14.
        row("x_axis", Class::Tol(2.8e-13), |c, id| {
            arc(c, id, |a| nums(a.x_axis))
        }),
        // Computed; the largest difference measured is 2.8e-14.
        row("y_axis", Class::Tol(2.8e-13), |c, id| {
            arc(c, id, |a| nums(a.y_axis))
        }),
        // Computed; the largest difference measured is 7.1e-15.
        row("radius", Class::Tol(7e-14), |c, id| {
            arc(c, id, |a| Val::Num(a.radius))
        }),
        row("start_rad", Class::Exact, |c, id| {
            arc(c, id, |a| Val::Num(a.start_rad))
        }),
        // SketchUp takes the angle again; the largest difference measured
        // is 2 units.
        row("end_rad", END_RAD, |c, id| {
            arc(c, id, |a| Val::Num(a.end_rad))
        })
        .in_converted(END_RAD_CONVERTED),
        row("persistent_id", Class::Pid, |c, id| {
            Some(Val::Int(c.model.curve(id)?.persistent_id().into()))
        }),
    ],
};

const FACE_SHARED: Table<FaceId> = Table {
    kinds: &["face"],
    rows: FACE_DRAWN,
};

const FACE: Table<FaceId> = Table {
    kinds: &["face"],
    rows: &[
        // Computed by SketchUp from the loop it holds.
        row("normal", Class::Tol(1e-9), |c, id| {
            Some(nums(c.model.face(id)?.normal()))
        }),
        row("front_material", Class::Ref, |c, id| {
            Some(material_ref(c, c.model.face(id)?.front_material()))
        }),
        row("back_material", Class::Ref, |c, id| {
            Some(material_ref(c, c.model.face(id)?.back_material()))
        }),
    ],
};

/// A loop of a face, with Skpwright's points in the dump's order.
#[derive(Clone, Copy)]
struct Ring<'a> {
    face: FaceId,
    points: &'a [[f64; 3]],
}

fn uvs(c: &Check, ring: Ring, side: Side) -> Val {
    let face = c.model.face(ring.face).unwrap();
    let material = match side {
        Side::Front => face.front_material(),
        Side::Back => face.back_material(),
    };
    let map = material.and_then(|m| c.model.uv_map(ring.face, side, m));
    map.map_or(Val::Null, |map| {
        Val::Nums(ring.points.iter().flat_map(|&p| map.apply(p)).collect())
    })
}

/// The loop rows are apart from `Table`, whose subjects are handles.
struct LoopRow {
    key: &'static str,
    class: Class,
    get: fn(&Check, Ring) -> Val,
}

const LOOP: &[LoopRow] = &[
    LoopRow {
        key: "points",
        class: Class::Exact,
        get: |_, ring| Val::Nums(ring.points.concat()),
    },
    // Texture coordinates, computed on both sides from a projective map. The
    // largest difference measured is 4.9e-9, in third-party/theater-2017;
    // every other file is within 1.5e-14.
    LoopRow {
        key: "uv_front",
        class: Class::Tol(1e-8),
        get: |c, ring| uvs(c, ring, Side::Front),
    },
    LoopRow {
        key: "uv_back",
        class: Class::Tol(1e-8),
        get: |c, ring| uvs(c, ring, Side::Back),
    },
];

const PLACED: Table<InstanceId> = Table {
    kinds: &["group", "instance"],
    rows: &[
        row("kind", Class::Exact, |c, id| {
            let group = c.model.instance(id)?.is_group();
            Some(Val::Str(if group { "group" } else { "instance" }.into()))
        }),
        row("definition", Class::Ref, |c, id| {
            let definition = c.model.instance(id)?.definition();
            Some(Val::Ref(definition_name(c, definition)))
        }),
        row("name", Class::Exact, |c, id| {
            Some(Val::Str(c.model.instance(id)?.name().into()))
        }),
        // The largest difference measured is 2.2e-16.
        row("transform", Class::Tol(2e-15), |c, id| {
            Some(Val::Nums(matrix(c.model.instance(id)?.transform())))
        }),
        row("locked", Class::Exact, |c, id| {
            Some(Val::Bool(c.model.instance(id)?.locked()))
        }),
        // Stored from release 2014 (spec §14); SketchUp makes one below it.
        row("guid", Class::Exact, |c, id| {
            let guid = c.model.instance(id)?.guid();
            (!guid.is_empty()).then(|| Val::Str(short_guid(guid)))
        })
        .stored_from(14),
        row("material", Class::Ref, |c, id| {
            Some(material_ref(c, c.model.instance(id)?.material()))
        }),
        // A placement reports its definition's description; every dump agrees.
        row("description", Class::Exact, |c, id| {
            let definition = c.model.instance(id)?.definition()?;
            Some(Val::Str(
                c.model.definition(definition)?.description().into(),
            ))
        }),
    ],
};

const PLACED_SHARED: Table<InstanceId> = Table {
    kinds: &["group", "instance"],
    rows: PLACED_DRAWN,
};

const IMAGE: Table<ImageId> = Table {
    kinds: &["image"],
    rows: &[
        row("definition", Class::Ref, |c, id| {
            let definition = c.model.image(id)?.definition();
            Some(Val::Ref(definition_name(c, definition)))
        }),
        // The dump's is the size in the model: the getter's is before the
        // transform, so it is computed here.
        row("size", Class::Exact, |c, id| {
            let image = c.model.image(id)?;
            let m = matrix(image.transform());
            let size = image.size();
            let axis = |at: usize| {
                let squares: f64 = (at..at + 3).map(|i| m[i] * m[i]).sum();
                squares.sqrt() / m[15].abs()
            };
            Some(nums([size[0] * axis(0), size[1] * axis(4)]))
        }),
        row("transform", Class::Exact, |c, id| {
            Some(Val::Nums(matrix(c.model.image(id)?.transform())))
        }),
        row("material", Class::Ref, |c, id| {
            Some(material_ref(c, c.model.image(id)?.material()))
        }),
    ],
};

const IMAGE_SHARED: Table<ImageId> = Table {
    kinds: &["image"],
    rows: IMAGE_DRAWN,
};

const DEFINITION: Table<DefinitionId> = Table {
    kinds: &["definition"],
    rows: &[
        row("name", Class::Exact, |c, id| {
            let definition = c.model.definition(id)?;
            // SketchUp names groups and images itself.
            (definition.kind() == DefinitionKind::Component)
                .then(|| Val::Str(definition.name().into()))
        })
        .not_stored(),
        row("guid", Class::Exact, |c, id| {
            Some(Val::Str(dashed_guid(c.model.definition(id)?.guid())))
        }),
        row("description", Class::Exact, |c, id| {
            Some(Val::Str(c.model.definition(id)?.description().into()))
        }),
        row("kind", Class::Exact, |c, id| {
            let kind = match c.model.definition(id)?.kind() {
                DefinitionKind::Component => "component",
                DefinitionKind::Group => "group",
                DefinitionKind::Image => "image",
            };
            Some(Val::Str(kind.into()))
        }),
        row("behavior", Class::Exact, |c, id| {
            c.model.definition(id)?;
            Some(Val::Present(true))
        }),
        row("source_path", Class::BaseName, |c, id| {
            Some(Val::Str(c.model.definition(id)?.source_path().into()))
        }),
    ],
};

const BEHAVIOR: Table<DefinitionId> = Table {
    kinds: &["behavior"],
    rows: &[
        row("glues_to_surface", Class::Exact, |c, id| {
            let behavior = c.model.definition(id)?.behavior();
            Some(Val::Bool(behavior.glues_to_surface))
        }),
        row("cuts_opening", Class::Exact, |c, id| {
            let behavior = c.model.definition(id)?.behavior();
            Some(Val::Bool(behavior.cuts_opening))
        }),
        row("always_faces_camera", Class::Exact, |c, id| {
            let behavior = c.model.definition(id)?.behavior();
            Some(Val::Bool(behavior.always_faces_camera))
        }),
        row("snap", Class::Exact, |c, id| {
            let behavior = c.model.definition(id)?.behavior();
            Some(Val::Int(behavior.glue_plane.into()))
        }),
        row("shadows_face_sun", Class::Exact, |c, id| {
            let behavior = c.model.definition(id)?.behavior();
            Some(Val::Bool(behavior.shadows_face_sun))
        }),
        // The stored no-scale mask: 0 in most rows, 0x7a and 0x7f in the rest.
        row("no_scale_mask", Class::Exact, |c, id| {
            let behavior = c.model.definition(id)?.behavior();
            Some(Val::Int(behavior.extra.into()))
        }),
    ],
};

fn keys() -> Vec<String> {
    let tables = EDGE
        .keys()
        .chain(EDGE_SHARED.keys())
        .chain(CURVE.keys())
        .chain(FACE.keys())
        .chain(FACE_SHARED.keys())
        .chain(PLACED.keys())
        .chain(PLACED_SHARED.keys())
        .chain(IMAGE.keys())
        .chain(IMAGE_SHARED.keys())
        .chain(DEFINITION.keys())
        .chain(BEHAVIOR.keys());
    tables
        .chain(LOOP.iter().map(|r| format!("loop.{}", r.key)))
        .chain(BY_HAND.iter().map(|k| k.to_string()))
        .collect()
}

fn face_points(c: &Check, id: FaceId) -> (Vec<[f64; 3]>, Vec<Vec<[f64; 3]>>) {
    let face = c.model.face(id).unwrap();
    let holes = face.holes().map(|h| h.points().collect()).collect();
    (face.outer().points().collect(), holes)
}

fn index(c: &mut Check) {
    let containers: Vec<(Option<String>, Entities)> = std::iter::once((None, Entities::Root))
        .chain(c.model.definitions().map(|id| {
            let name = c.definitions.of(id);
            (Some(name), Entities::Definition(id))
        }))
        .collect();
    let mut refs = Vec::new();
    let mut curve_keys = Vec::new();
    for (within, entities) in containers {
        let within = within.as_deref();
        let model = c.model;
        for id in model.vertices(entities) {
            let at = format!("{:?}", key(model.point(id).unwrap()));
            refs.push((id.into(), reference("vertex", within, &at)));
        }
        for id in model.edges(entities) {
            let [a, b] = ends(c, id);
            refs.push((id.into(), reference("edge", within, &edge_key(a, b))));
        }
        for id in model.faces(entities) {
            let at = format!("{:?}", loop_key(&face_points(c, id).0));
            refs.push((id.into(), reference("face", within, &at)));
        }
        for id in model.curves(entities) {
            curve_keys.push((id, members_key(c, id)));
            if let Some(&first) = model.curve(id).unwrap().edges().first() {
                let [a, b] = ends(c, first);
                refs.push((id.into(), reference("curve", within, &edge_key(a, b))));
            }
        }
        for id in model.instances(entities) {
            let i = model.instance(id).unwrap();
            let definition = definition_name(c, i.definition()).unwrap_or_default();
            let at = placement_key(&definition, &matrix(i.transform()));
            let kind = if i.is_group() { "group" } else { "instance" };
            refs.push((id.into(), reference(kind, within, &at)));
        }
        for id in model.images(entities) {
            let t = model.image(id).unwrap().transform();
            let at = format!("{:?}", key([t.0[9], t.0[10], t.0[11]]));
            refs.push((id.into(), reference("image", within, &at)));
        }
    }
    c.refs.extend(refs);
    c.curve_keys.extend(curve_keys);
}

fn ref_key(_: &Check, kind: &str, value: &Value) -> Option<String> {
    Some(match kind {
        "vertex" => format!("{:?}", key(point(&value["point"]))),
        "edge" => edge_key(point(&value["start"]), point(&value["end"])),
        "face" => format!("{:?}", loop_key(&points(&value["outer"]))),
        "curve" => edge_key(
            point(&value["first_edge"][0]),
            point(&value["first_edge"][1]),
        ),
        "group" | "instance" => placement_key(
            text(&value["definition"]),
            &dump_numbers(&value["transform"]),
        ),
        "image" => format!("{:?}", key(point(&value["origin"]))),
        _ => return None,
    })
}

/// The order of Skpwright's points that agrees with the dump's: the forward
/// rotation with the smallest difference. A loop with no forward one is
/// turned by a backward one, so that its other rows are still compared, and
/// the flag says so.
fn align(want: &[[f64; 3]], got: &[[f64; 3]]) -> (Vec<[f64; 3]>, bool) {
    let n = got.len();
    let mut best: Option<(f64, Vec<[f64; 3]>)> = None;
    let mut only_backward = false;
    if want.len() == n {
        for backward in [false, true] {
            if best.is_some() {
                break;
            }
            for start in 0..n {
                let at = |i: usize| {
                    let i = if backward { n - i } else { i };
                    got[(start + i) % n]
                };
                if (0..n).any(|i| key(at(i)) != key(want[i])) {
                    continue;
                }
                only_backward = backward;
                let turned: Vec<_> = (0..n).map(at).collect();
                let apart: f64 = turned
                    .iter()
                    .zip(want)
                    .map(|(a, b)| (0..3).map(|k| (a[k] - b[k]).abs()).sum::<f64>())
                    .sum();
                if best.as_ref().is_none_or(|b| apart < b.0) {
                    best = Some((apart, turned));
                }
            }
        }
    }
    (best.map_or_else(|| got.to_vec(), |b| b.1), only_backward)
}

/// The sign of a loop's own normal, the summed cross products of its
/// points, against the face's.
fn turn(ring: &[[f64; 3]], normal: [f64; 3]) -> char {
    let Some(&base) = ring.first() else {
        return '0';
    };
    let from = |p: [f64; 3]| -> [f64; 3] { std::array::from_fn(|i| p[i] - base[i]) };
    let mut sum = 0.0;
    for (i, &p) in ring.iter().enumerate() {
        let (a, b) = (from(p), from(ring[(i + 1) % ring.len()]));
        sum += normal[0] * (a[1] * b[2] - a[2] * b[1])
            + normal[1] * (a[2] * b[0] - a[0] * b[2])
            + normal[2] * (a[0] * b[1] - a[1] * b[0]);
    }
    match sum {
        s if s > 0.0 => '+',
        s if s < 0.0 => '-',
        _ => '0',
    }
}

/// One loop of a face; `face_value` is the dump's face and `side` says
/// whether the loop is its outline or a hole.
fn loop_diffs(
    c: &Check,
    face_value: &Value,
    value: &Value,
    side: &str,
    face: FaceId,
    got: &[[f64; 3]],
) -> Vec<Diff> {
    let want = points(&value["points"]);
    let (aligned, backward) = align(&want, got);
    let (all, turned) = c.loops.get();
    c.loops.set((all + 1, turned + usize::from(backward)));
    let ring = Ring {
        face,
        points: &aligned,
    };
    let mut out = Vec::new();
    if backward {
        let normal = c.model.face(face).unwrap().normal();
        out.push(Diff {
            property: "loop.direction".into(),
            dump: format!(
                "{side}, {} about its normal",
                turn(&want, point(&face_value["normal"]))
            ),
            got: format!("backward, {} about its normal", turn(got, normal)),
        });
    }
    for row in LOOP {
        let Some(want) = value.get(row.key) else {
            continue;
        };
        let property = format!("loop.{}", row.key);
        if crate::PENDING_RERUN.contains(&property.as_str()) {
            continue;
        }
        let got = (row.get)(c, ring);
        c.note(&property, want);
        if !crate::table::agrees(c, row.class, want, &got) {
            out.push(Diff {
                property,
                dump: want.to_string(),
                got: format!("{got:?}"),
            });
        }
    }
    out
}

fn face_diffs(c: &Check, value: &Value, id: FaceId) -> Vec<Diff> {
    let mut out = compare(c, &FACE, "face", value, id);
    out.extend(compare(c, &FACE_SHARED, "face", value, id));
    let (outer, holes) = face_points(c, id);
    c.note("face.outer", &value["outer"]);
    c.note("face.holes", &value["holes"]);
    out.extend(loop_diffs(c, value, &value["outer"], "outer", id, &outer));
    // The face key holds the holes, so each has its partner by key.
    let dump = items(&value["holes"])
        .iter()
        .map(|h| (format!("{:?}", loop_key(&points(&h["points"]))), h))
        .collect();
    let skp = holes
        .iter()
        .map(|h| (format!("{:?}", loop_key(h)), h.as_slice()))
        .collect();
    let paired = pair(dump, skp, |d, s| loop_diffs(c, value, d, "hole", id, s));
    for (_, _, _, diffs) in paired.matched {
        out.extend(diffs);
    }
    let left = (paired.dump_only.len(), paired.skp_only.len());
    if left != (0, 0) {
        out.push(Diff {
            property: "face.holes".into(),
            dump: format!("{} unpaired", left.0),
            got: format!("{} unpaired", left.1),
        });
    }
    out
}

fn edges(c: &mut Check, list: &List) {
    let dump = list
        .of("edge")
        .map(|e| (edge_key(point(&e["start"]), point(&e["end"])), e))
        .collect();
    let skp = c
        .model
        .edges(list.entities)
        .map(|id| {
            let [a, b] = ends(c, id);
            (edge_key(a, b), id)
        })
        .collect();
    let paired = pair(dump, skp, |d, id| {
        let mut out = compare(c, &EDGE, "edge", d, id);
        out.extend(compare(c, &EDGE_SHARED, "edge", d, id));
        out
    });
    c.settle(list.within, "edge", paired);
}

fn faces(c: &mut Check, list: &List) {
    let dump = list
        .of("face")
        .map(|f| {
            let holes: Vec<_> = items(&f["holes"])
                .iter()
                .map(|h| points(&h["points"]))
                .collect();
            (face_key(&points(&f["outer"]["points"]), &holes), f)
        })
        .collect();
    let skp = c
        .model
        .faces(list.entities)
        .map(|id| {
            let (outer, holes) = face_points(c, id);
            (face_key(&outer, &holes), id)
        })
        .collect();
    let paired = pair(dump, skp, |d, id| face_diffs(c, d, id));
    c.settle(list.within, "face", paired);
}

/// What ends the Skpwright value of a mismatch on a closed curve.
pub const CLOSED: &str = ", closed";

/// Whether every end of a member edge is the end of exactly one other.
fn closed(c: &Check, id: CurveId) -> bool {
    let mut uses: BTreeMap<[i64; 3], usize> = BTreeMap::new();
    for edge in c.model.curve(id).unwrap().edges() {
        for end in ends(c, edge) {
            *uses.entry(key(end)).or_default() += 1;
        }
    }
    uses.values().all(|&n| n == 2)
}

/// The curves of a list: a dump writes one out on each of its edges.
fn dump_curves<'a>(list: &List<'a>) -> BTreeMap<String, (&'a Value, String)> {
    let mut held: BTreeMap<String, (&Value, Vec<String>)> = BTreeMap::new();
    for e in list.dump.iter().filter(|e| e["kind"] == "edge") {
        if e["curve"].is_object() {
            let entry = held.entry(e["curve"].to_string());
            let members = &mut entry.or_insert((&e["curve"], Vec::new())).1;
            members.push(edge_key(point(&e["start"]), point(&e["end"])));
        }
    }
    held.into_iter()
        .map(|(written, (curve, members))| (written, (curve, curve_key(members))))
        .collect()
}

fn curves(c: &mut Check, list: &List, held: BTreeMap<String, (&Value, String)>) {
    let dump = held.into_values().map(|(v, key)| (key, v)).collect();
    let skp = c
        .model
        .curves(list.entities)
        .map(|id| (c.curve_keys[&id].clone(), id))
        .collect();
    let paired = pair(dump, skp, |d, id| {
        let mut out = compare(c, &CURVE, "curve", d, id);
        // A closed arc's angle is told apart, for its candidate entry.
        if closed(c, id) {
            for diff in out.iter_mut().filter(|d| d.property == "curve.end_rad") {
                diff.got.push_str(CLOSED);
            }
        }
        out
    });
    c.settle(list.within, "curve", paired);
}

fn placements(c: &mut Check, list: &List) {
    let dump = list
        .dump
        .iter()
        .filter(|e| e["kind"] == "group" || e["kind"] == "instance")
        .map(|e| {
            let at = placement_key(text(&e["definition"]), &dump_numbers(&e["transform"]));
            (at, e)
        })
        .collect();
    let skp = c
        .model
        .instances(list.entities)
        .map(|id| {
            let i = c.model.instance(id).unwrap();
            let definition = definition_name(c, i.definition()).unwrap_or_default();
            (placement_key(&definition, &matrix(i.transform())), id)
        })
        .collect();
    let paired = pair(dump, skp, |d: &Value, id| {
        let kind = text(&d["kind"]);
        let mut out = compare(c, &PLACED, kind, d, id);
        out.extend(compare(c, &PLACED_SHARED, kind, d, id));
        out
    });
    c.settle(list.within, "instance", paired);
}

fn images(c: &mut Check, list: &List) {
    let dump = list
        .of("image")
        .map(|e| {
            let at = placement_key(text(&e["definition"]), &dump_numbers(&e["transform"]));
            (at, e)
        })
        .collect();
    let skp = c
        .model
        .images(list.entities)
        .map(|id| {
            let i = c.model.image(id).unwrap();
            let definition = definition_name(c, i.definition()).unwrap_or_default();
            (placement_key(&definition, &matrix(i.transform())), id)
        })
        .collect();
    let paired = pair(dump, skp, |d, id| {
        let mut out = compare(c, &IMAGE, "image", d, id);
        out.extend(compare(c, &IMAGE_SHARED, "image", d, id));
        out
    });
    c.settle(list.within, "image", paired);
}

fn run(c: &mut Check) {
    let dump: &Value = c.dump;
    for (at, id) in c.definitions.pairs.clone() {
        let value = &dump["definitions"][at];
        let mut diffs = compare(c, &DEFINITION, "definition", value, id);
        diffs.extend(compare(c, &BEHAVIOR, "behavior", &value["behavior"], id));
        c.note("definition.entities", &value["entities"]);
        let name = c.definitions.of(id);
        c.report(None, &name, diffs);
    }
    for list in c.lists() {
        let held = dump_curves(&list);
        // Kept from list to list: a later module resolves against any.
        c.dump_curves.extend(
            held.iter()
                .map(|(written, (_, key))| (written.clone(), key.clone())),
        );
        edges(c, &list);
        faces(c, &list);
        curves(c, &list, held);
        placements(c, &list);
        images(c, &list);
    }
}

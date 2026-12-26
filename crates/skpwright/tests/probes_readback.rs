//! Every probe the `probes` example writes holds its condition when
//! Skpwright reads it back. The predicates are written here, apart from the
//! generator's own, so that each checks the other. The probes of unrecognized
//! content (design D8), which exist for the latest release only, are checked
//! against the manifest and the committed saves.
#![cfg(feature = "unstable")]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use common::sha256;
use skpwright::unstable::raw::{Arc, GeometryRun, Material, MeshFace, RawModel};
use skpwright::unstable::ArchiveDocument;
use skpwright::INCHES_PER_METER;

/// The edge of the square and the box, inches.
const L: f64 = 39.37;

type P = [f64; 3];

fn sub(a: P, b: P) -> P {
    std::array::from_fn(|i| a[i] - b[i])
}

fn dot(a: P, b: P) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

fn cross(a: P, b: P) -> P {
    std::array::from_fn(|i| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        a[j] * b[k] - a[k] * b[j]
    })
}

fn len(a: P) -> f64 {
    dot(a, a).sqrt()
}

fn angle_deg(a: P, b: P) -> f64 {
    len(cross(a, b)).atan2(dot(a, b)).to_degrees()
}

/// The vertices of a run, in inches.
fn points(run: &GeometryRun) -> Vec<P> {
    if run.mesh.vertices_in.len() == run.mesh.vertices.len() {
        run.mesh.vertices_in.clone()
    } else {
        let scaled = |p: &P| p.map(|c| c * INCHES_PER_METER);
        run.mesh.vertices.iter().map(scaled).collect()
    }
}

/// Every face of the model with its run.
fn faces(m: &RawModel) -> Vec<(&GeometryRun, &MeshFace)> {
    m.geometry
        .iter()
        .flat_map(|g| g.mesh.faces.iter().map(move |f| (g, f)))
        .collect()
}

fn ring(run: &GeometryRun, indices: &[u32]) -> Vec<P> {
    let p = points(run);
    indices.iter().map(|&i| p[i as usize]).collect()
}

/// The area vector of a loop.
fn newell(ring: &[P]) -> P {
    let mut n = [0.0; 3];
    for (i, &a) in ring.iter().enumerate() {
        let c = cross(sub(a, ring[0]), sub(ring[(i + 1) % ring.len()], ring[0]));
        n = std::array::from_fn(|k| n[k] + c[k] / 2.0);
    }
    n
}

/// Whether two segments in the xy plane cross at a point inside both.
fn crosses(a: P, b: P, c: P, d: P) -> bool {
    let side = |p: P, q: P, r: P| cross(sub(q, p), sub(r, p))[2];
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// Whether a point is inside a loop in the xy plane.
fn inside(p: P, ring: &[P]) -> bool {
    let mut odd = false;
    for (i, &a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
        {
            odd = !odd;
        }
    }
    odd
}

fn edge_lengths(run: &GeometryRun) -> Vec<([u32; 2], f64)> {
    let p = points(run);
    run.mesh
        .edges
        .iter()
        .map(|e| ([e.v0, e.v1], len(sub(p[e.v0 as usize], p[e.v1 as usize]))))
        .collect()
}

/// The one arc of the model, on a curve of twelve edges.
fn arc(m: &RawModel) -> Option<(&GeometryRun, &Arc)> {
    let mut found = m
        .geometry
        .iter()
        .flat_map(|g| g.curves.iter().map(move |c| (g, c)));
    let (run, curve) = found.next()?;
    (curve.members == 12 && found.next().is_none()).then_some((run, curve.arc.as_ref()?))
}

/// Whether the one arc's four members, in the order the run holds them,
/// run through the points at these multiples of 45 degrees.
fn half_circle(m: &RawModel, order: [u8; 5]) -> bool {
    let at = |k: u8| {
        let (s, c) = (f64::from(k) * 45.0).to_radians().sin_cos();
        [L * c, L * s, 0.0]
    };
    m.geometry.iter().any(|g| {
        let p = points(g);
        let members: Vec<_> = g.mesh.edges.iter().filter(|e| e.curve == Some(0)).collect();
        g.curves.len() == 1
            && g.curves[0].arc.is_some()
            && members.len() == 4
            && members.iter().zip(order.windows(2)).all(|(e, w)| {
                let ends = [p[e.v0 as usize], p[e.v1 as usize]];
                [at(w[0]), at(w[1])]
                    .iter()
                    .all(|&q| ends.iter().any(|&v| len(sub(v, q)) <= 1e-6))
            })
    })
}

/// The center of the circle through the two free ends of the arc's edges
/// and one vertex between them, inches.
fn chain_center(run: &GeometryRun) -> P {
    let p = points(run);
    let mut uses = vec![0; p.len()];
    for e in &run.mesh.edges {
        uses[e.v0 as usize] += 1;
        uses[e.v1 as usize] += 1;
    }
    let ends: Vec<P> = (0..p.len())
        .filter(|&i| uses[i] == 1)
        .map(|i| p[i])
        .collect();
    let mid = (0..p.len()).find(|&i| uses[i] == 2).expect("a chain");
    let (a, b, c) = (ends[0], ends[1], p[mid]);
    let (u, v) = (sub(a, c), sub(b, c));
    let w = cross(u, v);
    let t: P = std::array::from_fn(|i| dot(u, u) * v[i] - dot(v, v) * u[i]);
    let o = cross(t, w);
    std::array::from_fn(|i| c[i] + o[i] / (2.0 * dot(w, w)))
}

/// The columns of a transform's linear part.
fn axes(t: &[f64; 13]) -> [P; 3] {
    std::array::from_fn(|k| [t[k], t[3 + k], t[6 + k]])
}

fn zero_axes(t: &[f64; 13]) -> usize {
    axes(t).iter().filter(|a| len(**a) == 0.0).count()
}

fn material_name(m: &Material) -> &str {
    match m {
        Material::Solid { name, .. } | Material::Textured { name, .. } => name,
    }
}

fn shared<'a>(names: impl Iterator<Item = &'a str>) -> bool {
    let mut all: Vec<&str> = names.collect();
    all.sort_unstable();
    all.windows(2).any(|w| w[0] == w[1])
}

/// Section 5's "Present when" for the probe `variant`, read from a file of
/// the latest release (`latest`) or of release 2017.
fn present(variant: &str, latest: bool, m: &RawModel) -> bool {
    let faces = faces(m);
    // The one face of a probe that holds no other.
    let only = || (faces.len() == 1).then(|| faces[0]);
    let outer = || only().map(|(g, f)| ring(g, &f.outer));
    let lifted = |by: f64, x: f64| {
        outer().is_some_and(|r| {
            let at = |p: &P, q: P| len(sub(*p, q)) <= 1e-9;
            let corners = [[x, 0.0], [x + L, 0.0], [x + L, L], [x, L]];
            r.len() == 4
                && corners.iter().all(|c| {
                    r.iter()
                        .any(|p| at(p, [c[0], c[1], 0.0]) || at(p, [c[0], c[1], by]))
                })
                && r.iter().filter(|p| (p[2] - by).abs() <= 1e-9).count() == 1
                && r.iter().filter(|p| p[2].abs() <= 1e-9).count() == 3
        })
    };
    let hole = |across: bool| {
        only().is_some_and(|(g, f)| {
            let (o, holes) = (ring(g, &f.outer), &f.holes);
            holes.len() == 1 && {
                let h = ring(g, &holes[0]);
                let n = h.iter().filter(|&&p| inside(p, &o)).count();
                h.len() >= 3 && if across { n > 0 && n < h.len() } else { n == 0 }
            }
        })
    };
    let duplicate = |reversed: bool| {
        faces.len() == 2 && {
            let (a, b) = (
                ring(faces[0].0, &faces[0].1.outer),
                ring(faces[1].0, &faces[1].1.outer),
            );
            a.len() == b.len()
                && a.iter().all(|p| b.contains(p))
                && (dot(newell(&a), newell(&b)) < 0.0) == reversed
        }
    };
    let short = |length: f64| {
        m.geometry.iter().any(|g| {
            let edges = edge_lengths(g);
            edges.iter().any(|(ends, l)| {
                (l - length).abs() <= 1e-12
                    && edges.iter().any(|(other, long)| {
                        (long - L).abs() <= 1e-9 && ends.iter().any(|v| other.contains(v))
                    })
            })
        })
    };
    let off_normal = |degrees: f64| {
        only().is_some_and(|(g, f)| {
            (len(f.normal) - 1.0).abs() <= 1e-12
                && (angle_deg(f.normal, newell(&ring(g, &f.outer))) - degrees).abs() <= 1e-9
        })
    };
    let infinite = |p: &[f64]| p.iter().any(|c| !c.is_finite());

    match variant {
        "p01-1e-6" => lifted(1e-6, 0.0),
        "p01-1e-4" => lifted(1e-4, 0.0),
        "p01-1e-3" => lifted(1e-3, 0.0),
        "p01-1e-2" => lifted(1e-2, 0.0),
        "p01-0.1" => lifted(0.1, 0.0),
        "p01-1" => lifted(1.0, 0.0),
        "p01-1e-3-far" => lifted(1e-3, 1e6),
        "p02-bowtie" => outer().is_some_and(|r| {
            r.len() == 4
                && (0..2).any(|i| {
                    let (a, b, c, d) = (r[i], r[i + 1], r[i + 2], r[(i + 3) % 4]);
                    // Unequal lobes leave a net area.
                    crosses(a, b, c, d) && len(newell(&r)) > 1.0
                })
        }),
        "p03-beside" => hole(false),
        "p03-across" => hole(true),
        "p04-same" => duplicate(false),
        "p04-reversed" => duplicate(true),
        "p05-1e-9" => short(1e-9),
        "p05-1e-6" => short(1e-6),
        "p05-1e-4" => short(1e-4),
        "p05-1e-3" => short(1e-3),
        "p05-1e-2" => short(1e-2),
        "p06-edge" => m
            .geometry
            .iter()
            .any(|g| g.mesh.edges.iter().any(|e| e.v0 == e.v1)),
        "p07-vertices" => m.geometry.iter().any(|g| {
            let p = points(g);
            let used = |i: usize| {
                g.mesh
                    .edges
                    .iter()
                    .any(|e| e.v0 as usize == i || e.v1 as usize == i)
            };
            (0..p.len()).any(|i| {
                (0..i)
                    .any(|j| p[i].map(f64::to_bits) == p[j].map(f64::to_bits) && used(i) && used(j))
            })
        }),
        "p08-collinear" => faces.iter().any(|(g, f)| {
            let r = ring(g, &f.outer);
            r.len() == 3 && len(newell(&r)) <= 1e-9 && (len(f.normal) - 1.0).abs() <= 1e-12
        }),
        "p09-1deg" => off_normal(1.0),
        "p09-5deg" => off_normal(5.0),
        "p09-30deg" => off_normal(30.0),
        "p09-0.1deg" => off_normal(0.1),
        "p09-0.001deg" => off_normal(0.001),
        "p10-instance" => m
            .instances
            .iter()
            .any(|i| i.transform.iter().any(|c| c.is_nan())),
        "p10-guide" => m
            .guides
            .iter()
            .any(|g| g.point_m.iter().any(|c| c.is_nan())),
        "p10-camera" => m
            .camera
            .as_ref()
            .is_some_and(|c| c.eye_m.iter().any(|v| v.is_infinite())),
        "p10-texture-size" => m.materials.iter().any(|x| {
            matches!(x, Material::Textured { applied_size_in: Some((w, h)), .. }
                if w.is_nan() && h.is_nan())
        }),
        "p10-dimension" => m
            .dimensions
            .iter()
            .any(|d| d.start.kind == 1 && infinite(&d.start.point_m)),
        "p10-text" => m
            .texts
            .iter()
            .any(|t| t.anchor.kind == 1 && infinite(&t.anchor.point_m)),
        "p10-vertex" => m
            .geometry
            .iter()
            .any(|g| points(g).iter().any(|p| infinite(p))),
        "p11-one-axis" => m.instances.iter().any(|i| zero_axes(&i.transform) == 1),
        "p11-all-axes" => m.instances.iter().any(|i| zero_axes(&i.transform) == 3),
        "p12-self" => m.geometry.iter().any(|g| {
            // A run and its placements name a definition the same way.
            g.def_index
                .is_some_and(|own| g.placed.iter().any(|p| p.defref as usize == own))
        }),
        "p13-control-chars" => {
            let all = |n: &str| ['\t', '\n', '\u{1}'].iter().all(|&c| n.contains(c));
            // XML 1.0 cannot carry U+0001, so the latest release's material
            // name is written without it.
            m.definitions.iter().any(|d| all(&d.name))
                && m.layers.iter().any(|l| all(&l.name))
                && m.materials.iter().any(|x| {
                    let n = material_name(x);
                    if latest {
                        n.contains('\t') && n.contains('\n')
                    } else {
                        all(n)
                    }
                })
        }
        "p14-duplicate" => {
            shared(m.definitions.iter().map(|d| d.name.as_str()))
                && shared(m.layers.iter().map(|l| l.name.as_str()))
                && shared(m.materials.iter().map(material_name))
        }
        "p15-zero-size" => m.materials.iter().any(|x| {
            matches!(x, Material::Textured { applied_size_in, .. }
                if *applied_size_in == Some((0.0, 0.0)))
        }),
        "p16-guide" => m.guides.iter().any(|g| g.direction == [0.0; 3]),
        "p16-section" => m
            .geometry
            .iter()
            .any(|g| g.sections.iter().any(|s| s.plane[..3] == [0.0; 3])),
        "p17-offset" => arc(m).is_some_and(|(g, a)| {
            let center = a.center_m.map(|c| c * INCHES_PER_METER);
            let radius = a.radius_m * INCHES_PER_METER;
            (len(sub(center, chain_center(g))) - 0.01 * radius).abs() <= 1e-6 * radius
        }),
        "p18-elliptical" => arc(m).is_some_and(|(_, a)| {
            (len(a.y_axis_m) / len(a.x_axis_m) - 0.6).abs() <= 1e-9
                && (angle_deg(a.x_axis_m, a.y_axis_m) - 90.0).abs() <= 1e-9
        }),
        "p18-sheared" => {
            arc(m).is_some_and(|(_, a)| (angle_deg(a.x_axis_m, a.y_axis_m) - 60.0).abs() <= 1e-9)
        }
        "p19-radius" => {
            arc(m).is_some_and(|(_, a)| (a.radius_m / len(a.x_axis_m) - 1.1).abs() <= 1e-9)
        }
        "p17-far-end" => half_circle(m, [4, 3, 2, 1, 0]),
        "p17-inside" => half_circle(m, [0, 1, 2, 3, 4]),
        "c3-down" => only().is_some_and(|(_, f)| len(sub(f.normal, [0.0, 0.0, -1.0])) <= 1e-12),
        "c1-square" => counts(m) == (4, 4, 1),
        "c1-box" => counts(m) == (8, 12, 6),
        "c2-mirrored" => m.instances.iter().any(|i| {
            let [x, y, z] = axes(&i.transform);
            dot(x, cross(y, z)) < 0.0
        }),
        other => panic!("no predicate for {other}"),
    }
}

/// Vertices, edges and faces over all runs.
fn counts(m: &RawModel) -> (usize, usize, usize) {
    m.geometry.iter().fold((0, 0, 0), |(v, e, f), g| {
        (
            v + g.mesh.vertices.len(),
            e + g.mesh.edges.len(),
            f + g.mesh.faces.len(),
        )
    })
}

/// The probes of section 5's table and those added for round 2, without
/// `p10-camera-up` and `p09-opposite`, which are not written.
const VARIANTS: &str = "p01-1e-6 p01-1e-4 p01-1e-3 p01-1e-2 p01-0.1 p01-1 p01-1e-3-far \
    p02-bowtie p03-beside p03-across p04-same p04-reversed \
    p05-1e-9 p05-1e-6 p05-1e-4 p05-1e-3 p05-1e-2 p06-edge p07-vertices p08-collinear \
    p09-1deg p09-5deg p09-30deg p09-0.1deg p09-0.001deg p10-instance p10-guide p10-camera p10-vertex \
    p11-one-axis p11-all-axes p12-self p13-control-chars p14-duplicate p15-zero-size \
    p16-guide p16-section p17-offset p18-elliptical p18-sheared p19-radius \
    p17-far-end p17-inside p10-texture-size p10-dimension p10-text \
    c1-square c1-box c2-mirrored c3-down";

/// Build the `probes` example, once per process, and return the binary.
/// The tests run it directly: `cargo run` in each would replace the binary
/// while the other test executes it, which kills that run.
fn probes_binary() -> &'static Path {
    static BINARY: OnceLock<PathBuf> = OnceLock::new();
    BINARY.get_or_init(|| {
        let out = Command::new(env!("CARGO"))
            .args(["build", "--release", "-p", "skpwright", "--features"])
            .args(["unstable", "--example", "probes", "--message-format"])
            .arg("json-render-diagnostics")
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("run cargo");
        assert!(
            out.status.success(),
            "building probes failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        // Cargo names the binary; the target directory can be anywhere.
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .filter(|m| m["target"]["name"] == "probes")
            .find_map(|m| m["executable"].as_str().map(PathBuf::from))
            .expect("the probes binary")
    })
}

/// A directory of this process's own under the target's scratch directory,
/// so that two concurrent runs do not remove each other's files.
fn scratch_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()))
}

/// Run the `probes` example with `args` and return what it printed.
fn probes_example(args: &[&std::ffi::OsStr]) -> String {
    let out = Command::new(probes_binary())
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run probes");
    assert!(
        out.status.success(),
        "probes {args:?} failed ({}): {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("text")
}

#[test]
fn every_written_probe_holds_its_condition() {
    let dir = scratch_dir("probes_readback");
    let _ = std::fs::remove_dir_all(&dir);
    probes_example(&["write".as_ref(), dir.as_os_str()]);

    let mut failed = Vec::new();
    let mut read = 0;
    for variant in VARIANTS.split_whitespace() {
        for release in ["2017", "latest"] {
            // The stream container stores no arc radius.
            if release == "2017" && variant == "p19-radius" {
                continue;
            }
            let name = format!("{variant}-{release}");
            let bytes = match std::fs::read(dir.join(format!("{name}.skp"))) {
                Ok(bytes) => bytes,
                Err(e) => {
                    failed.push(format!("{name}: {e}"));
                    continue;
                }
            };
            match RawModel::parse(&bytes) {
                Ok(m) if present(variant, release == "latest", &m) => read += 1,
                Ok(_) => failed.push(format!("{name}: absent")),
                Err(e) => failed.push(format!("{name}: unreadable: {e}")),
            }
        }
    }
    assert!(failed.is_empty(), "{read} present; {}", failed.join("\n"));
    let written = std::fs::read_dir(&dir)
        .expect("the probe directory")
        .filter(|f| {
            let path = f.as_ref().expect("an entry").path();
            // The D8 probes have a test of their own.
            let d8 = path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("d8-"));
            !d8 && path.extension().is_some_and(|x| x == "skp")
        })
        .count();
    assert_eq!(written, read, "a written probe has no predicate here");
}

/// `probes write` over the committed manifest makes the D8 probes again and
/// keeps their entries, and `probes check` finds each addition in the probe
/// file and not in the web app's save of it.
#[test]
fn the_d8_probes_are_regenerated_and_checked() {
    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../probes");
    let dir = scratch_dir("probes_d8");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the directory");
    std::fs::copy(committed.join("manifest.json"), dir.join("manifest.json"))
        .expect("the committed manifest");
    let listed = |path: &Path, name: &str| -> serde_json::Value {
        let text = std::fs::read_to_string(path).expect("a manifest");
        let m: serde_json::Value = serde_json::from_str(&text).expect("json");
        let all = m["probes"].as_array().expect("a list");
        let found = all.iter().find(|p| p["name"] == name);
        found
            .unwrap_or_else(|| panic!("no probe {name} in {}", path.display()))
            .clone()
    };
    probes_example(&["write".as_ref(), dir.as_os_str()]);

    for (name, kind, save) in [
        ("d8-control-latest", "Control", None),
        ("d8-entry-latest", "Unrecognized", Some("d8-entry-web.skp")),
        (
            "d8-record-latest",
            "Unrecognized",
            Some("d8-record-web.skp"),
        ),
    ] {
        let before = listed(&committed.join("manifest.json"), name);
        let after = listed(&dir.join("manifest.json"), name);
        assert_eq!(after["kind"], kind, "{name}");
        assert_eq!(after["written"], true, "{name}");
        assert_eq!(after["observations"], before["observations"], "{name}");
        let file = dir.join(format!("{name}.skp"));
        let bytes = std::fs::read(&file).expect("the probe file");
        assert_eq!(before["sha256"], sha256(&bytes).as_str(), "{name}");
        assert_eq!(after["sha256"], before["sha256"], "{name}");

        let check = |file: &Path| {
            let manifest = committed.join("manifest.json");
            let out = probes_example(&[
                "check".as_ref(),
                manifest.as_os_str(),
                name.as_ref(),
                file.as_os_str(),
            ]);
            out.lines().last().expect("a verdict").to_string()
        };
        assert_eq!(check(&file), "present", "{name}: the probe file");
        let Some(save) = save else { continue };
        assert_eq!(check(&committed.join(save)), "absent", "{name}: {save}");
        // The same, read here.
        let addition = |path: &Path| {
            let mut d = ArchiveDocument::read(path).expect("an archive file");
            let entry = d.entry("extra/unknown.bin").is_some();
            let top = d.tree().expect("the record tree");
            entry || top.children().iter().any(|r| r.tag == 0x7fff)
        };
        assert!(addition(&file), "{name}: not in the probe file");
        assert!(!addition(&committed.join(save)), "{name}: in {save}");
    }
}

/// The probe of an unknown record in `meta/meta.dat` (rulings R22.1) is made
/// again by `probes write`, which keeps its entry, and `probes check` finds
/// the record in the probe file and not in the web app's save of it.
#[test]
fn the_d8_meta_probe_is_regenerated_and_checked() {
    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../probes");
    let dir = scratch_dir("probes_d8_meta");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the directory");
    std::fs::copy(committed.join("manifest.json"), dir.join("manifest.json"))
        .expect("the committed manifest");
    let name = "d8-meta-latest";
    let listed = |path: &Path| -> serde_json::Value {
        let text = std::fs::read_to_string(path).expect("a manifest");
        let m: serde_json::Value = serde_json::from_str(&text).expect("json");
        let all = m["probes"].as_array().expect("a list");
        let found = all.iter().find(|p| p["name"] == name);
        found
            .unwrap_or_else(|| panic!("no probe {name} in {}", path.display()))
            .clone()
    };
    probes_example(&["write".as_ref(), dir.as_os_str()]);

    let before = listed(&committed.join("manifest.json"));
    let after = listed(&dir.join("manifest.json"));
    assert_eq!(after["kind"], "Unrecognized");
    assert_eq!(after["written"], true);
    assert_eq!(after["observations"], before["observations"]);
    let file = dir.join(format!("{name}.skp"));
    let bytes = std::fs::read(&file).expect("the probe file");
    assert_eq!(before["sha256"], sha256(&bytes).as_str());
    assert_eq!(after["sha256"], before["sha256"]);
    let check = |file: &Path| {
        let manifest = committed.join("manifest.json");
        let out = probes_example(&[
            "check".as_ref(),
            manifest.as_os_str(),
            name.as_ref(),
            file.as_os_str(),
        ]);
        out.lines().last().expect("a verdict").to_string()
    };
    assert_eq!(check(&file), "present", "the probe file");
    assert_eq!(check(&committed.join("d8-meta-web.skp")), "absent");
}

/// The row recorded from the acceptance model outlasts `probes write`, and
/// `probes check` finds no classification schema in Make 2017's save.
#[test]
fn the_acceptance_row_is_kept_and_checked() {
    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../probes");
    let dir = scratch_dir("probes_acceptance");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the directory");
    std::fs::copy(committed.join("manifest.json"), dir.join("manifest.json"))
        .expect("the committed manifest");
    let row = |path: &Path| -> serde_json::Value {
        let text = std::fs::read_to_string(path).expect("a manifest");
        let m: serde_json::Value = serde_json::from_str(&text).expect("json");
        let all = m["probes"].as_array().expect("a list");
        let found = all.iter().find(|p| p["name"] == "built-every-kind-2017");
        found.expect("the row").clone()
    };
    probes_example(&["write".as_ref(), dir.as_os_str()]);
    let before = row(&committed.join("manifest.json"));
    assert_eq!(row(&dir.join("manifest.json")), before);

    let save = committed.join("built-every-kind-make2017.skp");
    let bytes = std::fs::read(&save).expect("the save");
    assert_eq!(
        before["observations"]["make2017"]["save_sha256"],
        sha256(&bytes).as_str()
    );
    let out = probes_example(&[
        "check".as_ref(),
        committed.join("manifest.json").as_os_str(),
        "built-every-kind-2017".as_ref(),
        save.as_os_str(),
    ]);
    assert_eq!(out.lines().last(), Some("absent"));
}

//! A face's outer loop runs counter-clockwise about its normal and each hole
//! clockwise, as the file stores them (spec §6.3) and SketchUp gives them:
//! read from either container, and drawn with `Model::add_face`. The rings
//! as given triangulate, with no turn, to triangles that face the front.

use std::path::{Path, PathBuf};

use skpwright::{Entities, Model, Release, WriteEnv, WriteOptions};

type P = [f64; 3];

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

fn containers(m: &Model) -> Vec<Entities> {
    std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .collect()
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The Newell sum of a ring: twice its area vector.
fn newell(ring: &[P]) -> P {
    let mut n = [0.0; 3];
    for (k, a) in ring.iter().enumerate() {
        let b = ring[(k + 1) % ring.len()];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

/// A face's normal and its rings, the outer one first, in inches.
struct Rings {
    normal: P,
    outer: Vec<P>,
    holes: Vec<Vec<P>>,
}

fn faces(m: &Model) -> Vec<Rings> {
    let mut out = Vec::new();
    for c in containers(m) {
        for f in m.faces(c) {
            let r = m.face(f).unwrap();
            out.push(Rings {
                normal: r.normal(),
                outer: r.outer().points().collect(),
                holes: r.holes().map(|h| h.points().collect()).collect(),
            });
        }
    }
    out
}

/// Every outer loop runs counter-clockwise about its face's normal and every
/// hole clockwise. The number of holes.
#[track_caller]
fn wound(what: &str, m: &Model) -> usize {
    let mut holes = 0;
    for f in faces(m) {
        assert!(
            dot(newell(&f.outer), f.normal) > 0.0,
            "{what}: an outer loop"
        );
        for h in &f.holes {
            assert!(dot(newell(h), f.normal) < 0.0, "{what}: a hole");
            holes += 1;
        }
    }
    holes
}

/// Two axes of the face's plane with `u × v` along `n`, so that a ring
/// counter-clockwise about `n` is counter-clockwise in `(u, v)`.
fn flat(n: P) -> impl Fn(P) -> [f64; 2] {
    let a = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = cross(a, n);
    let l = dot(u, u).sqrt();
    let u = u.map(|x| x / l);
    let v = cross(n, u);
    move |p| [dot(p, u), dot(p, v)]
}

fn cross2(o: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Whether segments `ab` and `cd` cross or touch, other than at a shared end.
fn meet(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    if a == c || a == d || b == c || b == d {
        return false;
    }
    let (d1, d2) = (cross2(a, b, c), cross2(a, b, d));
    let (d3, d4) = (cross2(c, d, a), cross2(c, d, b));
    (d1 * d2 <= 0.0) && (d3 * d4 <= 0.0)
}

/// Triangulate the outer ring and the holes exactly as given: each hole is
/// spliced into the outline at a bridge in the direction it runs, and the
/// outline is cut into ears, each a corner that turns left. Holes that ran
/// the same way as the outline would leave no ear or cover the wrong area.
fn triangulate(f: &Rings) -> Vec<[P; 3]> {
    let to2 = flat(f.normal);
    let mut points: Vec<P> = f.outer.clone();
    let mut outline: Vec<usize> = (0..points.len()).collect();
    let mut holes: Vec<Vec<usize>> = Vec::new();
    for h in &f.holes {
        let at = points.len();
        points.extend_from_slice(h);
        holes.push((at..points.len()).collect());
    }
    let p2: Vec<[f64; 2]> = points.iter().map(|&p| to2(p)).collect();
    // The hole reaching farthest along u is bridged first.
    let reach = |h: &Vec<usize>| h.iter().map(|&i| p2[i][0]).fold(f64::MIN, f64::max);
    holes.sort_by(|a, b| reach(b).total_cmp(&reach(a)));
    for k in 0..holes.len() {
        let hole = &holes[k];
        let m = (0..hole.len())
            .max_by(|&a, &b| p2[hole[a]][0].total_cmp(&p2[hole[b]][0]))
            .unwrap();
        let from = hole[m];
        let sides = |ring: &[usize]| -> Vec<(usize, usize)> {
            (0..ring.len())
                .map(|j| (ring[j], ring[(j + 1) % ring.len()]))
                .collect()
        };
        let mut blocking = sides(&outline);
        for h in &holes[k..] {
            blocking.extend(sides(h));
        }
        let to = (0..outline.len())
            .filter(|&j| {
                let c = outline[j];
                blocking
                    .iter()
                    .all(|&(a, b)| !meet(p2[from], p2[c], p2[a], p2[b]))
            })
            .min_by(|&a, &b| {
                let d = |j: usize| {
                    let q = p2[outline[j]];
                    (q[0] - p2[from][0]).powi(2) + (q[1] - p2[from][1]).powi(2)
                };
                d(a).total_cmp(&d(b))
            })
            .expect("a bridge to the hole");
        let mut spliced = outline[..=to].to_vec();
        spliced.extend((0..=hole.len()).map(|j| hole[(m + j) % hole.len()]));
        spliced.extend_from_slice(&outline[to..]);
        outline = spliced;
    }
    let mut triangles = Vec::new();
    while outline.len() > 3 {
        let n = outline.len();
        let ear = (0..n).find(|&j| {
            let (a, b, c) = (outline[(j + n - 1) % n], outline[j], outline[(j + 1) % n]);
            let (pa, pb, pc) = (p2[a], p2[b], p2[c]);
            cross2(pa, pb, pc) > 0.0
                && outline.iter().all(|&o| {
                    let q = p2[o];
                    q == pa
                        || q == pb
                        || q == pc
                        || !(cross2(pa, pb, q) >= 0.0
                            && cross2(pb, pc, q) >= 0.0
                            && cross2(pc, pa, q) >= 0.0)
                })
        });
        let j = ear.expect("an ear: the holes run the way of the outline");
        let (a, b, c) = (outline[(j + n - 1) % n], outline[j], outline[(j + 1) % n]);
        triangles.push([points[a], points[b], points[c]]);
        outline.remove(j);
    }
    triangles.push([points[outline[0]], points[outline[1]], points[outline[2]]]);
    triangles
}

/// The triangles of every holed face of `m` face the front and cover the
/// outline less the holes. The number of faces triangulated.
#[track_caller]
fn front_facing(what: &str, m: &Model) -> usize {
    let mut count = 0;
    for f in faces(m).iter().filter(|f| !f.holes.is_empty()) {
        let area = |r: &[P]| dot(newell(r), f.normal).abs() / 2.0;
        let want = area(&f.outer) - f.holes.iter().map(|h| area(h)).sum::<f64>();
        let mut got = 0.0;
        for [a, b, c] in triangulate(f) {
            let along = dot(cross(sub(b, a), sub(c, a)), f.normal);
            assert!(along > 0.0, "{what}: a triangle faces the back");
            got += along / 2.0;
        }
        assert!(
            (got - want).abs() <= 1e-9 * want,
            "{what}: the triangles cover {got}, the face {want}"
        );
        count += 1;
    }
    count
}

fn release_dirs() -> Vec<String> {
    let mut dirs: Vec<String> = ["3", "4", "5", "6", "7", "8"]
        .into_iter()
        .map(String::from)
        .collect();
    dirs.extend((2013..=2020).map(|y| y.to_string()));
    dirs.push("2026".into());
    dirs
}

#[test]
fn a_hole_is_read_clockwise_about_its_normal() {
    let mut holes = 0;
    for dir in release_dirs() {
        let path = corpus().join(&dir).join("face-with-hole.skp");
        let m = Model::read(&path).unwrap();
        let what = format!("{dir}/face-with-hole");
        let n = wound(&what, &m);
        assert!(n > 0, "{what}: no hole");
        assert!(front_facing(&what, &m) > 0, "{what}");
        holes += n;
    }
    for name in ["theater-2017", "theater-2026"] {
        let m = Model::read(corpus().join("third-party").join(format!("{name}.skp"))).unwrap();
        holes += wound(name, &m);
    }
    // The saves of releases 2021 to 2025, made by SketchUp itself.
    for year in 2021..=2025 {
        let dir = corpus().join(year.to_string());
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|x| x == "skp") {
                let m = Model::read(&path).unwrap();
                holes += wound(&path.display().to_string(), &m);
            }
        }
    }
    assert!(holes > 300, "{holes} holes");
}

#[test]
fn a_drawn_hole_is_clockwise_and_stays_so_through_both_containers() {
    let outer: [P; 4] = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    let ccw: [P; 4] = [
        [2.0, 2.0, 0.0],
        [4.0, 2.0, 0.0],
        [4.0, 4.0, 0.0],
        [2.0, 4.0, 0.0],
    ];
    let second: [P; 3] = [[6.0, 6.0, 0.0], [8.0, 6.0, 0.0], [7.0, 8.0, 0.0]];
    let mut cw = ccw;
    cw.reverse();
    for hole in [ccw, cw] {
        let mut m = Model::new();
        m.add_face(Entities::Root, &outer, &[&hole, &second])
            .unwrap();
        assert_eq!(wound("drawn", &m), 2);
        assert_eq!(front_facing("drawn", &m), 1);
        for release in [Release::R2017, Release::LATEST] {
            let options = WriteOptions::new()
                .release(release)
                .env(WriteEnv::new(0, 0));
            let bytes = m.to_bytes(&options).unwrap().bytes;
            let back = Model::parse(&bytes).unwrap();
            let what = format!("drawn, written as {release:?}");
            assert_eq!(wound(&what, &back), 2);
            assert_eq!(front_facing(&what, &back), 1);
        }
    }
}

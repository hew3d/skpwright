//! A length held in meters is given, and written back, as the inches the file
//! stores: camera eye, target and parallel height, axes origin, a pushpin
//! leader's offset, a definition's point, guides and guide points, text and
//! dimension anchors, dimension offsets, polyline points and font heights.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use skpwright::{Anchor, Camera, Entities, Leader, Model, Release, WriteEnv, WriteOptions};

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

fn files() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(corpus().join("2017"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "skp"))
        .collect();
    out.push(corpus().join("third-party/theater-2017.skp"));
    out.sort();
    out
}

/// Each length under its name, the components of a point together, in the
/// order the model gives them.
type Lengths = Vec<(&'static str, Vec<f64>)>;

/// The lengths both containers hold, and apart from them the definition
/// points, which the 2021+ container does not.
fn lengths(m: &Model) -> (Lengths, Lengths) {
    let mut out = Vec::new();
    let camera = |out: &mut Lengths, c: Camera| {
        out.push(("eye", c.eye.to_vec()));
        out.push(("target", c.target.to_vec()));
        out.push(("parallel height", vec![c.parallel_height]));
    };
    let axes = |out: &mut Lengths, a: skpwright::Axes| {
        out.push(("axes origin", a.origin.to_vec()));
    };
    if let Some(c) = m.camera() {
        camera(&mut out, c);
    }
    if let Some(a) = m.axes() {
        axes(&mut out, a);
    }
    for s in m.scenes() {
        if let Some(c) = m.scene(s).unwrap().camera() {
            camera(&mut out, c);
        }
        if let Some(a) = m.scene(s).unwrap().axes() {
            axes(&mut out, a);
        }
    }
    for f in m.fonts() {
        out.push(("font height", vec![m.font(f).unwrap().height()]));
    }
    // An anchor that is a point, in inches.
    let point_anchor = |out: &mut Lengths, what: &'static str, a: Anchor| {
        if let Anchor::Point(p) = a {
            out.push((what, p.to_vec()));
        }
    };
    let containers =
        std::iter::once(Entities::Root).chain(m.definitions().map(Entities::Definition));
    for c in containers {
        for g in m.guides(c) {
            out.push(("guide", m.guide(g).unwrap().point().to_vec()));
        }
        for g in m.guide_points(c) {
            let g = m.guide_point(g).unwrap();
            out.push(("guide point", g.point().to_vec()));
            out.push(("guide point anchor", g.anchor().to_vec()));
        }
        for t in m.texts(c) {
            let t = m.text(t).unwrap();
            if t.leader() == Leader::Pushpin {
                out.push(("leader offset", t.leader_offset().to_vec()));
            }
            point_anchor(&mut out, "text anchor", t.anchor());
        }
        for d in m.dimensions(c) {
            let d = m.dimension(d).unwrap();
            out.push(("dimension offset", vec![d.offset()]));
            point_anchor(&mut out, "dimension start", d.start());
            point_anchor(&mut out, "dimension end", d.end());
        }
        for p in m.polylines(c) {
            for x in m.polyline(p).unwrap().points() {
                out.push(("polyline point", x.to_vec()));
            }
        }
    }
    let points = m
        .definitions()
        .map(|d| {
            let point = m.definition(d).unwrap().point();
            ("definition point", point.to_vec())
        })
        .collect();
    (out, points)
}

fn bits(v: &Lengths) -> Vec<(&'static str, Vec<u64>)> {
    v.iter()
        .map(|(k, x)| (*k, x.iter().map(|x| x.to_bits()).collect()))
        .collect()
}

/// The lengths of the files whose doubles are all zero bits. Almost any run
/// of bytes holds those, so the search below cannot witness them; their
/// number is fixed, so that a getter that gives zero for another is told.
const ALL_ZERO: usize = 1458;

#[test]
fn the_stored_inches_are_given_and_written_back() {
    let mut wrong = Vec::new();
    let mut zero = 0;
    for path in files() {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let data = std::fs::read(&path).unwrap();
        let m = Model::read(&path).unwrap();
        let (held, points) = lengths(&m);
        // A stream file holds its numbers as they are, the components of a
        // point one after the other.
        let mut stored: [HashSet<&[u8]>; 3] = Default::default();
        for (n, set) in (1..).zip(&mut stored) {
            set.extend(data.windows(8 * n));
        }
        for (what, x) in held.iter().chain(&points) {
            if x.is_empty() {
                continue;
            }
            if x.iter().all(|x| x.to_bits() == 0) {
                zero += 1;
                continue;
            }
            let bytes: Vec<u8> = x.iter().flat_map(|x| x.to_le_bytes()).collect();
            if !stored[x.len() - 1].contains(&bytes[..]) {
                wrong.push(format!("{name}: {what} {x:?} is not in the file"));
            }
        }
        for release in [Release::R2017, Release::LATEST] {
            let options = WriteOptions::new()
                .release(release)
                .env(WriteEnv::new(0, 0));
            let written = m.to_bytes(&options).unwrap();
            let (back, back_points) = lengths(&Model::parse(&written.bytes).unwrap());
            if bits(&back) != bits(&held) {
                wrong.push(format!("{name}: written as {release:?}, other lengths"));
            }
            if release == Release::R2017 && bits(&back_points) != bits(&points) {
                wrong.push(format!("{name}: written as {release:?}, other points"));
            }
        }
    }
    if zero != ALL_ZERO {
        wrong.push(format!("{zero} lengths are all zero, {ALL_ZERO} listed"));
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// A pushpin offset keeps its inches through a change of leader and back.
#[test]
fn a_leader_changed_back_keeps_the_offset_inches() {
    // Does not come back from its meters.
    let x = 1.27199999999997_f64;
    let mut m = Model::new();
    let t = m
        .add_text(
            Entities::Root,
            "note",
            Anchor::Point([0.0; 3]),
            Default::default(),
        )
        .unwrap();
    let mut text = m.text_mut(t).unwrap();
    text.set_leader(Leader::Pushpin).unwrap();
    text.set_leader_offset([x, 0.0, 0.0]).unwrap();
    text.set_leader(Leader::ViewBased).unwrap();
    text.set_leader(Leader::Pushpin).unwrap();
    let got = m.text(t).unwrap().leader_offset();
    assert_eq!(got.map(f64::to_bits), [x, 0.0, 0.0].map(f64::to_bits));
}

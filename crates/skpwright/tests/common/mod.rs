//! Shared model-equivalence checks for the integration tests.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use skpwright::{Material, Model};

/// Set by `compare --list`: a failed check is recorded and the comparison
/// goes on. Unset, as in every test, the first failed check panics.
pub static LISTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The differences recorded while [`LISTING`] is set.
pub static DIFFERENCES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn listing() -> bool {
    LISTING.load(std::sync::atomic::Ordering::Relaxed)
}

/// One difference: a panic, or with [`LISTING`] set an entry of
/// [`DIFFERENCES`].
pub fn report(difference: String) {
    if listing() {
        DIFFERENCES.lock().unwrap().push(difference);
    } else {
        panic!("{difference}");
    }
}

macro_rules! differ {
    ($($m:tt)+) => {
        report(format!($($m)+))
    };
}

/// `assert!`, recorded instead while listing.
macro_rules! check {
    ($c:expr, $($m:tt)+) => {{
        let held: bool = $c;
        if !held && listing() {
            differ!($($m)+);
        } else {
            assert!(held, $($m)+);
        }
    }};
}

/// `assert_eq!`, recorded instead while listing.
macro_rules! check_eq {
    ($a:expr, $b:expr, $($m:tt)+) => {{
        let (left, right) = (&$a, &$b);
        if *left != *right && listing() {
            let short = |s: String| s.chars().take(300).collect::<String>();
            differ!(
                "{}: {} vs {}",
                format!($($m)+),
                short(format!("{left:?}")),
                short(format!("{right:?}"))
            );
        } else {
            assert_eq!(*left, *right, $($m)+);
        }
    }};
}

/// The `name: value` parts at the top level of a struct's `Debug` text.
pub fn fields(debug: &str) -> Vec<String> {
    let inner = match (debug.find(['{', '(']), debug.rfind(['}', ')'])) {
        (Some(a), Some(b)) if a < b => &debug[a + 1..b],
        _ => debug,
    };
    let (mut out, mut part, mut depth) = (Vec::new(), String::new(), 0i32);
    let (mut quoted, mut escaped) = (false, false);
    for c in inner.chars() {
        if quoted {
            quoted = escaped || c != '"';
            escaped = !escaped && c == '\\';
        } else {
            match c {
                '"' => quoted = true,
                '{' | '[' | '(' => depth += 1,
                '}' | ']' | ')' => depth -= 1,
                ',' if depth == 0 => {
                    out.push(part.trim().to_string());
                    part.clear();
                    continue;
                }
                _ => {}
            }
        }
        part.push(c);
    }
    if !part.trim().is_empty() {
        out.push(part.trim().to_string());
    }
    out
}

/// Set by `compare` between two files of the 2026 container, whose
/// thumbnails and previews it does not compare: the application renders
/// them anew, and a writer makes its own where the content holds none.
pub static NO_PREVIEWS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Set by `compare` between two files whose display settings must agree in
/// full (two of the 2026 container, or a file and SketchUp's save of it):
/// [`same_rendering`] then leaves no field out.
pub static EVERY_SETTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn model(rel: &str) -> Model {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel);
    Model::read(&p).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The bytes of a corpus file.
pub fn corpus_bytes(rel: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// SHA-256 of `data` (FIPS 180-4), for pinning the external evidence.
pub fn sha256(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, c) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for (a, b) in h.iter_mut().zip(v) {
            *a = a.wrapping_add(b);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

/// A stream-container file with its header's version string replaced
/// (`{9.0.1}`, `{2018.0.0}`): the second string record, a UTF-16 string
/// behind `ff fe ff` and a one-byte length. The body is untouched.
pub fn relabel(d: &[u8], version: &str) -> Vec<u8> {
    let record = |at: usize| -> usize {
        assert_eq!(d[at..at + 3], [0xff, 0xfe, 0xff], "a string record at {at}");
        at + 4 + 2 * d[at + 3] as usize
    };
    let at = record(0);
    let end = record(at);
    let units: Vec<u16> = version.encode_utf16().collect();
    assert!(units.len() < 255);
    let mut out = d[..at].to_vec();
    out.extend_from_slice(&[0xff, 0xfe, 0xff, units.len() as u8]);
    out.extend(units.iter().flat_map(|u| u.to_le_bytes()));
    out.extend_from_slice(&d[end..]);
    out
}

/// Every 2026 corpus file next to its 2017 original, plus the third-party
/// benchmark pair.
pub fn pairs() -> Vec<(String, String)> {
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    dir.push("../../corpus");
    let mut names: Vec<String> = std::fs::read_dir(dir.join("2026"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".skp") && dir.join("2017").join(n).exists())
        .collect();
    names.sort();
    let mut out: Vec<(String, String)> = names
        .into_iter()
        .map(|n| (format!("2017/{n}"), format!("2026/{n}")))
        .collect();
    out.push((
        "third-party/theater-2017.skp".into(),
        "third-party/theater-2026.skp".into(),
    ));
    out
}

pub type P = [i64; 3];

pub fn key(p: [f64; 3]) -> P {
    p.map(|c| (c * 1e6).round() as i64)
}

pub fn k6(x: f64) -> i64 {
    (x * 1e6).round() as i64
}

/// Rotation-invariant ring key (winding kept).
pub fn ring(pts: Vec<P>) -> Vec<P> {
    let i = (0..pts.len()).min_by_key(|&i| pts[i]).unwrap_or(0);
    pts[i..].iter().chain(&pts[..i]).copied().collect()
}

pub fn multiset<T: Ord>(it: impl IntoIterator<Item = T>) -> BTreeMap<T, usize> {
    let mut m = BTreeMap::new();
    for x in it {
        *m.entry(x).or_insert(0) += 1;
    }
    m
}

pub fn mat_name(m: &Model, slot: Option<u16>) -> Option<String> {
    slot.and_then(|s| m.material_of(s)).map(|x| match x {
        Material::Solid { name, .. } | Material::Textured { name, .. } => name.clone(),
    })
}

/// The layer, the material and the hidden flag of a drawing element, by
/// name.
pub fn drawn(
    m: &Model,
    layer: u16,
    material: Option<u16>,
    hidden: bool,
    shadows: (bool, bool),
) -> (String, Option<String>, bool, (bool, bool)) {
    (layer_name(m, layer), mat_name(m, material), hidden, shadows)
}

pub fn layer_name(m: &Model, slot: u16) -> String {
    m.layer_of(slot).map(|l| l.name.clone()).unwrap_or_default()
}

/// Per-definition content: faces (outer ring, holes, hidden, shadow
/// flags) and edges (endpoints, soft, smooth, hidden, shadow flags).
pub type RunSig = (
    Vec<(Vec<P>, Vec<Vec<P>>, bool, (bool, bool))>,
    Vec<([P; 2], bool, bool, bool, (bool, bool))>,
);

pub fn run_sig(r: &skpwright::GeometryRun) -> RunSig {
    let v = |i: u32| key(r.mesh.vertices[i as usize]);
    let mut faces: Vec<_> = r
        .mesh
        .faces
        .iter()
        .map(|f| {
            let mut holes: Vec<_> = f
                .holes
                .iter()
                .map(|h| ring(h.iter().map(|&i| v(i)).collect()))
                .collect();
            holes.sort();
            (
                ring(f.outer.iter().map(|&i| v(i)).collect()),
                holes,
                f.hidden,
                (f.casts_shadows, f.receives_shadows),
            )
        })
        .collect();
    faces.sort();
    let mut edges: Vec<_> = r
        .mesh
        .edges
        .iter()
        .map(|e| {
            let mut ends = [v(e.v0), v(e.v1)];
            ends.sort();
            (
                ends,
                e.soft,
                e.smooth,
                e.hidden,
                (e.casts_shadows, e.receives_shadows),
            )
        })
        .collect();
    edges.sort();
    (faces, edges)
}

pub fn font_of(m: &Model, i: Option<usize>) -> Option<skpwright::Font> {
    i.map(|i| m.fonts[i].clone())
}

/// Anchored-entity ids match when the file's ids survived the conversion;
/// otherwise only their presence can be compared.
pub fn same_anchor_entity(x: Option<u32>, y: Option<u32>, same_ids: bool, what: &str) {
    if same_ids {
        check_eq!(x, y, "{what}: anchor entity");
    } else {
        check_eq!(x.is_some(), y.is_some(), "{what}: anchor entity");
    }
}

pub fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

pub fn close3(a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
    (0..3).all(|i| close(a[i], b[i], tol))
}

pub fn same_camera(a: &skpwright::Camera, b: &skpwright::Camera, what: &str) {
    check!(
        close3(a.eye_m, b.eye_m, 1e-6),
        "{what}: eye {:?} vs {:?}",
        a.eye_m,
        b.eye_m
    );
    check!(close3(a.target_m, b.target_m, 1e-6), "{what}: target");
    check!(close3(a.up, b.up, 1e-9), "{what}: up");
    check_eq!(a.perspective, b.perspective, "{what}: perspective");
    check!(close(a.fov_deg, b.fov_deg, 1e-9), "{what}: fov");
    check!(
        close(a.parallel_height_m, b.parallel_height_m, 1e-6),
        "{what}: height"
    );
    check_eq!(
        a.two_point_perspective,
        b.two_point_perspective,
        "{what}: two-point"
    );
    check_eq!(a.aspect_ratio, b.aspect_ratio, "{what}: aspect ratio");
    check_eq!(a.scale_2d, b.scale_2d, "{what}: 2D scale");
    check_eq!(a.offset_2d, b.offset_2d, "{what}: 2D offset");
}

/// Every rendering-option field the 2017 block carries.
pub fn same_rendering(
    a: &skpwright::RenderingOptions,
    b: &skpwright::RenderingOptions,
    what: &str,
) {
    let mut a = a.clone();
    let mut b = b.clone();
    // Post-2017-only fields: a stream-container file holds none of them.
    let every = EVERY_SETTING.load(std::sync::atomic::Ordering::Relaxed);
    for ro in [&mut a, &mut b].into_iter().filter(|_| !every) {
        ro.section_fill = None;
        ro.section_fill_color = None;
        ro.horizon_color = None;
        ro.default_section_fill_style = None;
        ro.ambient_occlusion = None;
        ro.ambient_occlusion_distance = None;
        ro.ambient_occlusion_intensity = None;
        ro.ambient_occlusion_color_enabled = None;
        ro.ambient_occlusion_color = None;
        ro.ambient_occlusion_multiplier = None;
        ro.edges_mode = None;
        ro.edge_type = None;
        ro.profiles_only = None;
        ro.dashes = None;
    }
    if a != b {
        let diff: Vec<String> = fields(&format!("{a:?}"))
            .iter()
            .zip(fields(&format!("{b:?}")).iter())
            .filter(|(x, y)| x != y)
            .map(|(x, y)| format!("{x} vs {y}"))
            .collect();
        if listing() {
            for d in diff {
                differ!("{what}: rendering options differ: {d}");
            }
        } else {
            differ!("{what}: rendering options differ: {diff:?}");
        }
    }
}

pub fn same_shadows(a: &skpwright::ShadowInfo, b: &skpwright::ShadowInfo, what: &str) {
    check_eq!(a, b, "{what}: shadow info");
}

/// The web app adds its own "SketchUp" watermark to every file it saves.
pub fn own_watermarks(w: &[skpwright::Watermark]) -> Vec<skpwright::Watermark> {
    w.iter().filter(|w| w.name != "SketchUp").cloned().collect()
}

/// Whether `version` is a label of the 2026 container: `{21.x.y}` to
/// `{27.x.y}`.
pub fn is_archive_label(version: &str) -> bool {
    let Some(v) = version.strip_prefix('{').and_then(|v| v.strip_suffix('}')) else {
        return false;
    };
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| p.parse::<u32>().is_ok())
        && (21..=27).contains(&parts[0].parse().unwrap_or(0))
}

/// Set by a comparison of two files that may hold one model GUID (a file and
/// a later save of it), where the check that a write makes a fresh one does
/// not apply.
pub static SAME_GUID_ALLOWED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Geometry, scene, appearance, materials, layers and document lists of `b`
/// equal those of `a`. `a_is_2017`: `a` is a 2017 file and `b` its 2026
/// conversion.
pub fn assert_equivalent_geometry(a: &Model, b: &Model, what: &str, a_is_2017: bool) {
    // Every geometry check applies to both containers.
    let _ = a_is_2017;
    if b.container == skpwright::Container::Zip {
        check!(is_archive_label(&b.version), "{what}: {}", b.version);
        // The conversion writes a fresh model GUID into meta/meta.dat.
        let guid = b.model_guid.as_deref().expect("2026 model GUID");
        check!(
            guid.len() == 32 && guid.chars().all(|c| c.is_ascii_hexdigit()),
            "{what}"
        );
        if !SAME_GUID_ALLOWED.load(std::sync::atomic::Ordering::Relaxed) {
            check!(b.model_guid != a.model_guid, "{what}");
        }
        check_eq!(b.diagnostics, Vec::new(), "{what}");
    } else {
        check!(b.diagnostics.iter().all(|d| !d.is_desync()), "{what}");
    }

    // 1. Every definition's (and the root's) geometry, by content.
    let sigs = |m: &Model| {
        multiset(
            m.geometry
                .iter()
                .filter(|r| !r.mesh.faces.is_empty() || !r.mesh.edges.is_empty())
                .map(run_sig),
        )
    };
    check!(sigs(a) == sigs(b), "{what}: definition geometry differs");

    // 2. Topology counts per run, and curve member counts.
    let topo = |m: &Model| multiset(m.geometry.iter().map(|r| format!("{:?}", r.topology)));
    let (ta, tb) = (topo(a), topo(b));
    if ta != tb {
        let only_a: Vec<_> = ta.iter().filter(|(k, n)| tb.get(*k) != Some(n)).collect();
        let only_b: Vec<_> = tb.iter().filter(|(k, n)| ta.get(*k) != Some(n)).collect();
        differ!("{what}: topology counts differ:\n  a-only {only_a:#?}\n  b-only {only_b:#?}");
    }
    let curves = |m: &Model| {
        multiset(
            m.geometry
                .iter()
                .flat_map(|r| r.curve_members.iter().copied()),
        )
    };
    check_eq!(curves(a), curves(b), "{what}: curve member counts");

    // 3. The composed scene: every placed leaf's definition, world
    //    matrix, inherited material, layer and hidden flag.
    fn leaves(m: &Model, n: &skpwright::Node, out: &mut Vec<String>) {
        let turns = SAVED_BY_SKETCHUP.load(std::sync::atomic::Ordering::Relaxed)
            && m.definitions
                .iter()
                .any(|d| Some(&d.name) == n.definition.as_ref() && d.behaviour.always_faces_camera);
        let mut world = n.world;
        if turns {
            // The place alone: the last column of the first three rows.
            for (i, x) in world.iter_mut().enumerate() {
                if i < 12 && i % 4 != 3 {
                    *x = 0.0;
                }
            }
        }
        out.push(format!(
            "{:?} {:?} {:?} {} {} {:?}",
            n.definition,
            world.map(k6),
            mat_name(m, Some(n.material)),
            layer_name(m, n.layer),
            n.hidden,
            n.is_group
        ));
        for c in &n.children {
            leaves(m, c, out);
        }
    }
    let scene = |m: &Model| {
        let mut out = Vec::new();
        for n in m.scene() {
            leaves(m, &n, &mut out);
        }
        multiset(out)
    };
    let (sa, sb) = (scene(a), scene(b));
    check!(
        sa == sb,
        "{what}: scene differs ({} vs {} nodes)",
        sa.values().sum::<usize>(),
        sb.values().sum::<usize>()
    );

    // 4. Face and edge appearance: materials by name, layers by name,
    //    and the texture placement (matrices, pins, flags).
    let appearance = |m: &Model| {
        let mut out = Vec::new();
        for r in &m.geometry {
            let v = |i: u32| key(r.mesh.vertices[i as usize]);
            for f in &r.mesh.faces {
                out.push(format!(
                    "F {:?} {:?} {:?} {} {:?}",
                    ring(f.outer.iter().map(|&i| v(i)).collect()),
                    mat_name(m, f.front_material),
                    mat_name(m, f.back_material),
                    layer_name(m, f.layer),
                    f.texture.as_ref().map(|t| (
                        t.front.map(k6),
                        t.back.map(k6),
                        t.front_extra.map(k6),
                        t.back_extra.map(k6),
                        t.front_pins.iter().map(|p| p.map(k6)).collect::<Vec<_>>(),
                        t.back_pins.iter().map(|p| p.map(k6)).collect::<Vec<_>>(),
                        t.flags,
                    )),
                ));
            }
            for e in &r.mesh.edges {
                let mut ends = [v(e.v0), v(e.v1)];
                ends.sort();
                out.push(format!(
                    "E {:?} {} {:?}",
                    ends,
                    layer_name(m, e.layer),
                    mat_name(m, e.material)
                ));
            }
        }
        multiset(out)
    };
    check!(
        appearance(a) == appearance(b),
        "{what}: face/edge appearance differs"
    );

    // 5. Material and layer tables. A solid's colour is compared as RGB
    //    plus opacity: the 2026 container keeps no separate colour alpha
    //    (2017 files can store a stale one — feature-pack's "*4" holds
    //    255 at opacity 0.5, house-plus's "*14" 127), so the reader
    //    derives alpha from opacity, as the COLLADA export does.
    let mats = |m: &Model| {
        multiset(m.materials.iter().map(|x| {
            match x {
                Material::Solid {
                    name,
                    rgba,
                    opacity,
                    colorize_type,
                } => format!("S {name} {:?} {} {colorize_type}", &rgba[..3], k6(*opacity)),
                Material::Textured {
                    name,
                    applied_size_in,
                    image_bytes,
                    avg_rgba,
                    colorized,
                    opacity,
                    colorize_type,
                    ..
                } => format!(
                    "T {name} {colorized} {:?} {:?} {avg_rgba:?} {} {colorize_type}",
                    // The 2017 path rounds applied sizes to 3 decimals.
                    applied_size_in
                        .map(|(w, h)| ((w * 1e3).round() as i64, (h * 1e3).round() as i64)),
                    image_bytes.as_ref().map(|b| b.len()),
                    k6(*opacity) / 1000,
                ),
            }
        }))
    };
    check_eq!(mats(a), mats(b), "{what}: materials");
    let layers = |m: &Model| {
        multiset(
            m.layers
                .iter()
                .map(|l| format!("{} {} {:?}", l.name, l.visible, l.rgba)),
        )
    };
    check_eq!(layers(a), layers(b), "{what}: layers");
    // The active layer, by name; a reader that does not know it
    // stands for the default layer.
    let active = |m: &Model| {
        m.layers
            .get(m.active_layer.unwrap_or(0))
            .map(|l| l.name.clone())
    };
    check_eq!(active(a), active(b), "{what}: active layer");
    // The current paint material, by name.
    let current = |m: &Model| {
        m.current_material
            .and_then(|i| m.materials.get(i))
            .map(|x| match x {
                skpwright::Material::Solid { name, .. }
                | skpwright::Material::Textured { name, .. } => name.clone(),
            })
    };
    check_eq!(current(a), current(b), "{what}: current material");

    // 6. Document-level lists.
    let scene_names =
        |m: &skpwright::Model| -> Vec<String> { m.scenes.iter().map(|s| s.name.clone()).collect() };
    check_eq!(scene_names(a), scene_names(b), "{what}: scenes");
    let guides = |m: &Model| {
        multiset(m.guides.iter().map(|g| {
            (
                g.point_m.map(|x| (x * 1e4).round() as i64),
                g.direction.map(k6),
            )
        }))
    };
    check_eq!(guides(a), guides(b), "{what}: guides");
    // The definition flag is SketchUp's own state: its conversion
    // keeps it in one file and sets it in another.
    let same_container = a.container == b.container;
    let defs = |m: &Model| {
        multiset(
            m.definitions
                .iter()
                .map(|d| (d.name.clone(), d.flag && same_container)),
        )
    };
    check_eq!(defs(a), defs(b), "{what}: definition names and flags");
    // Every placement's GUID and flags, by the definition it places.
    let placements = |m: &Model| {
        multiset(m.geometry.iter().flat_map(|r| {
            r.placed.iter().map(|p| {
                let def = m
                    .definition_links
                    .iter()
                    .find(|(dr, _)| *dr == p.defref)
                    .map(|(_, k)| m.definitions[*k].name.clone());
                (
                    def,
                    p.guid.clone(),
                    p.casts_shadows,
                    p.receives_shadows,
                    p.locked,
                )
            })
        }))
    };
    check_eq!(
        placements(a),
        placements(b),
        "{what}: placement GUIDs and flags"
    );
    // Relationships, by the definitions of the placements they link
    // (ids change on a write) and the definition that holds them.
    let relationships = |m: &Model| {
        let def_name = |defref: u32| {
            m.definition_links
                .iter()
                .find(|(dr, _)| *dr == defref)
                .map(|(_, k)| m.definitions[*k].name.clone())
        };
        multiset(m.geometry.iter().flat_map(|r| {
            let owner = r.def_index.and_then(|d| def_name(d as u32));
            r.relationships.iter().map(move |pair| {
                let end = |pid: u32| {
                    r.placed
                        .iter()
                        .find(|p| p.pid == pid)
                        .and_then(|p| def_name(p.defref))
                };
                (owner.clone(), end(pair[0]), end(pair[1]))
            })
        }))
    };
    check_eq!(relationships(a), relationships(b), "{what}: relationships");
    // Classification schemas: the same archives, in order.
    let schemas = |m: &Model| -> Vec<(String, usize)> {
        m.classifications
            .iter()
            .map(|c| (c.name.clone(), c.data.len()))
            .collect()
    };
    check_eq!(schemas(a), schemas(b), "{what}: classifications");
    // Previews: SketchUp renders them anew whenever it saves, so they
    // are held byte for byte only between files it did not write in
    // the same container.
    if a.container == b.container
        && !SAVED_BY_SKETCHUP.load(std::sync::atomic::Ordering::Relaxed)
        && !NO_PREVIEWS.load(std::sync::atomic::Ordering::Relaxed)
    {
        let previews = |m: &Model| -> Vec<(String, Option<usize>, bool)> {
            let mut v: Vec<_> = m
                .definitions
                .iter()
                .map(|d| {
                    (
                        d.name.clone(),
                        d.thumbnail.as_ref().map(|b| b.len()),
                        d.thumbnail_camera.is_some(),
                    )
                })
                .collect();
            v.sort();
            v
        };
        check_eq!(previews(a), previews(b), "{what}: definition previews");
        check_eq!(a.thumbnail, b.thumbnail, "{what}: model thumbnail");
        check_eq!(a.preview, b.preview, "{what}: model preview");
        let scene_previews = |m: &Model| -> Vec<Option<usize>> {
            m.scenes
                .iter()
                .map(|s| s.thumbnail.as_ref().map(|b| b.len()))
                .collect()
        };
        check_eq!(
            scene_previews(a),
            scene_previews(b),
            "{what}: scene previews"
        );
    }
    // Attribute dictionaries, by the kind of owner. SketchUp's 2026
    // conversion drops an entry whose value is nil, adds `IsLive` to
    // the model's properties and the `SU_DefinitionSet` and
    // `SU_InstanceSet` dictionaries of its own, so those are compared
    // only between files of one container.
    // One line per dictionary and per child at any depth, with the path
    // of names above it (a top-level dictionary's line is unchanged).
    // A material's dictionaries in the 2026 container are XML, which has
    // no form for the flag.
    fn dictionary_lines(
        kind: &str,
        path: &str,
        d: &skpwright::Dictionary,
        same_container: bool,
        flags: bool,
        out: &mut Vec<String>,
    ) {
        if !same_container && d.name.starts_with("SU_") && d.name.ends_with("Set") {
            return;
        }
        let entries: Vec<String> = d
            .entries
            .iter()
            .filter(|(k, _v)| {
                !(SAVED_BY_2027.load(std::sync::atomic::Ordering::Relaxed)
                    && d.name == "GSU_ContributorsInfo"
                    && k == "LastModifiedByKey")
            })
            .filter(|(k, v)| {
                same_container
                    || !(matches!(v, skpwright::Value::Nil)
                        || (d.name == "ModelProperties" && k == "IsLive"))
            })
            .map(|(k, v)| format!("{k}={v:?}"))
            .collect();
        // SketchUp keeps a dictionary's entries in key order when it saves.
        let mut entries = entries;
        if SAVED_BY_SKETCHUP.load(std::sync::atomic::Ordering::Relaxed) {
            entries.sort();
        }
        let flag = if flags {
            format!(" flag={}", d.flag)
        } else {
            String::new()
        };
        out.push(format!("{kind} {path}{flag} {}", entries.join("; ")));
        for c in &d.children {
            dictionary_lines(
                kind,
                &format!("{path} > {:?}", c.name),
                c,
                same_container,
                flags,
                out,
            );
        }
    }
    let dictionaries = |m: &Model| {
        multiset(m.dictionaries.iter().flat_map(|x| {
            let kind = match x.owner {
                skpwright::Owner::Model => "model",
                skpwright::Owner::Definition(_) => "definition",
                skpwright::Owner::Material(_) => "material",
                skpwright::Owner::Layer(_) => "layer",
                skpwright::Owner::Face(..) => "face",
                skpwright::Owner::Edge(..) => "edge",
                skpwright::Owner::Vertex(..) => "vertex",
                skpwright::Owner::Curve(..) => "curve",
                skpwright::Owner::Instance(..) => "instance",
                skpwright::Owner::Image(..) => "image",
                skpwright::Owner::SectionPlane(..) => "section plane",
                skpwright::Owner::GuidePoint(..) => "guide point",
                skpwright::Owner::Polyline(..) => "polyline",
                skpwright::Owner::Guide(_) => "guide",
                skpwright::Owner::Text(_) => "text",
                skpwright::Owner::Dimension(_) => "dimension",
                skpwright::Owner::RadialDimension(_) => "radial dimension",
                skpwright::Owner::RenderingOptions => "rendering options",
                // The settings and lists: compared between files of one
                // container (no 2017 file of the corpus holds any).
                skpwright::Owner::CurrentStyle
                | skpwright::Owner::Axes
                | skpwright::Owner::ShadowInfo
                | skpwright::Owner::LineStyle(_)
                | skpwright::Owner::Scene(_)
                | skpwright::Owner::SceneRendering(_)
                | skpwright::Owner::LayerFolder(_)
                | skpwright::Owner::HatchPattern(_)
                | skpwright::Owner::Style(_)
                | skpwright::Owner::SceneShadowInfo(_)
                | skpwright::Owner::SceneAxes(_)
                | skpwright::Owner::Materials
                | skpwright::Owner::Layers
                | skpwright::Owner::Definitions
                | skpwright::Owner::Scenes
                | skpwright::Owner::Styles
                | skpwright::Owner::LineStyles
                | skpwright::Owner::HatchPatterns
                | skpwright::Owner::Environments => {
                    if same_container {
                        "settings"
                    } else {
                        ""
                    }
                }
            };
            let mut out = Vec::new();
            if !kind.is_empty() {
                let flags = !(kind == "material"
                    && [a.container, b.container].contains(&skpwright::Container::Zip));
                for d in &x.dictionaries {
                    let path = format!("{:?}", d.name);
                    dictionary_lines(kind, &path, d, same_container, flags, &mut out);
                }
            }
            out
        }))
    };
    let (da, db) = (dictionaries(a), dictionaries(b));
    if da != db {
        let only = |x: &BTreeMap<String, usize>, y: &BTreeMap<String, usize>| -> Vec<String> {
            x.iter()
                .filter(|(k, n)| y.get(*k) != Some(n))
                .map(|(k, n)| format!("{n}x {}", k.chars().take(160).collect::<String>()))
                .take(5)
                .collect()
        };
        differ!(
            "{what}: dictionaries differ\n  a only: {:#?}\n  b only: {:#?}",
            only(&da, &db),
            only(&db, &da)
        );
    }
    // The flat list of the option sets, between a stream file and one of
    // the 2026 container. Their order differs, and is not compared.
    if !same_container {
        let (x, y) = option_entries(a, b, what);
        if x != y {
            let only = |x: &BTreeMap<String, usize>, y: &BTreeMap<String, usize>| -> Vec<String> {
                x.iter()
                    .filter(|(k, n)| y.get(*k) != Some(n))
                    .map(|(k, n)| format!("{n}x {k}"))
                    .take(8)
                    .collect()
            };
            differ!(
                "{what}: attributes differ\n  a only: {:?}\n  b only: {:?}",
                only(&x, &y),
                only(&y, &x)
            );
        }
    }
    let insts = |m: &Model| {
        multiset(m.instances.iter().map(|i| {
            (
                i.definition.clone(),
                i.name.clone(),
                i.is_group,
                i.translation_m.map(k6),
            )
        }))
    };
    check_eq!(
        insts(a),
        insts(b),
        "{what}: instances (definition, name, group, translation)"
    );
    check!(b.instances.iter().all(|i| i.is_group.is_some()), "{what}");
}

/// The flat lists of a stream file and a file of the 2026 container, each
/// entry with how often it stands, less what SketchUp's conversion changes:
/// it adds the area and volume keys, and in `units-engineering.skp` turns the
/// engineering length format into another with another unit. `what` names the
/// files compared.
fn option_entries(
    a: &Model,
    b: &Model,
    what: &str,
) -> (BTreeMap<String, usize>, BTreeMap<String, usize>) {
    let stream = if a.container == skpwright::Container::Stream {
        a
    } else {
        b
    };
    let holds = |m: &Model, key: &str| m.attributes.iter().any(|x| x.key == key);
    let mut skip: Vec<&str> = ["AreaUnit", "VolumeUnit", "AreaPrecision", "VolumePrecision"]
        .into_iter()
        .filter(|k| !holds(stream, k))
        .collect();
    if what.contains("units-engineering") {
        skip.extend(["LengthFormat", "LengthUnit"]);
    }
    let counted = |m: &Model| {
        multiset(
            m.attributes
                .iter()
                .filter(|x| !skip.contains(&x.key.as_str()))
                .map(|x| match x.value {
                    skpwright::AttrValue::F64(v) => format!("{} f64 {v:.6}", x.key),
                    ref v => format!("{} {v:?}", x.key),
                }),
        )
    };
    (counted(a), counted(b))
}

/// Set by a test of files SketchUp saved. SketchUp writes the styles of
/// a document in an order of its own (its save of a file it wrote
/// itself moves them), so the styles of such a pair are matched by name;
/// and it turns an instance of a component that always faces the camera
/// towards the camera as it saves, so such an instance is compared by
/// where it stands.
#[allow(dead_code)]
/// Set by a test of files SketchUp 2027 saved: it records its own
/// installation key as the last modifier of a model, so that entry is
/// left out of the comparison.
pub static SAVED_BY_2027: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static SAVED_BY_SKETCHUP: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// For each style of `a`, the index of the style of `b` it is compared
/// with: the same index, or by name (the nth of a name with the nth).
fn style_order(a: &Model, b: &Model, what: &str) -> Vec<usize> {
    let names = |m: &Model| -> Vec<String> { m.styles.iter().map(|s| s.name.clone()).collect() };
    if !SAVED_BY_SKETCHUP.load(std::sync::atomic::Ordering::Relaxed) {
        check_eq!(names(a), names(b), "{what}: style names");
        return (0..a.styles.len()).collect();
    }
    let (mut x, mut y) = (names(a), names(b));
    x.sort();
    y.sort();
    check_eq!(x, y, "{what}: style names");
    let mut taken = vec![false; b.styles.len()];
    a.styles
        .iter()
        .map(|s| {
            let i = (0..b.styles.len())
                .find(|&i| !taken[i] && b.styles[i].name == s.name)
                .expect("a style of the name");
            taken[i] = true;
            i
        })
        .collect()
}

/// Settings, styles, scenes, annotations and definitions of `b` equal those
/// of `a`.
pub fn assert_equivalent_settings(a: &Model, b: &Model, what: &str, a_is_2017: bool) {
    if a_is_2017 {
        check_eq!(a.container, skpwright::Container::Stream, "{what}");
    }
    same_camera(
        a.camera.as_ref().expect("2017 camera"),
        b.camera.as_ref().expect("2026 camera"),
        what,
    );
    same_rendering(
        a.rendering.as_ref().expect("2017 rendering"),
        b.rendering.as_ref().expect("2026 rendering"),
        what,
    );
    same_shadows(
        a.shadows.as_ref().expect("2017 shadows"),
        b.shadows.as_ref().expect("2026 shadows"),
        what,
    );

    // Units: a 2026 file always holds area and volume keys, a 2017
    // file only when a later SketchUp saved it, and SketchUp 2017
    // drops them on save (§16.12). So a source without them is not
    // compared on them, nor is a SketchUp 2017 re-save; everywhere
    // else they must match. The 2017 engineering format (2)
    // converts to decimal feet.
    let mut ua = a.units.clone();
    let mut ub = b.units.clone();
    let sketchup_2017_resave = b.container == skpwright::Container::Stream
        && SAVED_BY_SKETCHUP.load(std::sync::atomic::Ordering::Relaxed);
    if ua.area_unit.is_none() || sketchup_2017_resave {
        (ua.area_unit, ub.area_unit) = (None, None);
        (ua.area_precision, ub.area_precision) = (None, None);
    }
    if ua.volume_unit.is_none() || sketchup_2017_resave {
        (ua.volume_unit, ub.volume_unit) = (None, None);
        (ua.volume_precision, ub.volume_precision) = (None, None);
    }
    if a_is_2017 {
        // Only a 2026 conversion turns the format; a 2017 file
        // written from the model keeps it.
        if ua.length_format == 2 && b.container == skpwright::Container::Zip {
            ua.length_format = 0;
            ua.length_unit = 1;
        }
    }
    // The conversion recomputes the snap length in the display unit
    // (0.003937 m stored by 2017 versus 1/254 exactly).
    check!(
        close(ua.length_snap_length, ub.length_snap_length, 1e-6),
        "{what}: snap length {} vs {}",
        ua.length_snap_length,
        ub.length_snap_length
    );
    ub.length_snap_length = ua.length_snap_length;
    check_eq!(ua, ub, "{what}: units");

    // Document tail (§10.11): axes, annotation defaults, and the
    // settings kept in option sets. A 2017 file without texts holds
    // null text-default font references; the conversion assigns a font.
    check_eq!(a.axes, b.axes, "{what}: axes");
    check_eq!(
        a.anti_aliased_textures,
        b.anti_aliased_textures,
        "{what}: anti-aliased textures"
    );
    check_eq!(a.animation, b.animation, "{what}: animation");
    check_eq!(a.geo_located, b.geo_located, "{what}: geo-located");
    let (ta, tb) = (
        a.text_defaults.as_ref().expect("2017 text defaults"),
        b.text_defaults.as_ref().expect("2026 text defaults"),
    );
    check_eq!(ta.arrow, tb.arrow, "{what}: text default arrow");
    check_eq!(ta.leader, tb.leader, "{what}: text default leader");
    check_eq!(
        ta.leader_text_color,
        tb.leader_text_color,
        "{what}: leader text colour"
    );
    check_eq!(
        ta.screen_text_color,
        tb.screen_text_color,
        "{what}: screen text colour"
    );
    for (x, y) in [(ta.font, tb.font), (ta.screen_font, tb.screen_font)] {
        if x.is_some() {
            check_eq!(font_of(a, x), font_of(b, y), "{what}: text default font");
        }
    }
    let (da, db) = (
        a.dimension_defaults
            .as_ref()
            .expect("2017 dimension defaults"),
        b.dimension_defaults
            .as_ref()
            .expect("2026 dimension defaults"),
    );
    check_eq!(da.aligned, db.aligned, "{what}: dimension default aligned");
    check_eq!(da.arrow, db.arrow, "{what}: dimension default arrow");
    check_eq!(
        da.text_position,
        db.text_position,
        "{what}: dimension default text position"
    );
    check_eq!(da.color, db.color, "{what}: dimension default colour");
    check_eq!(
        (
            da.highlight_non_associated,
            da.radius_prefix,
            da.hide_foreshortened,
            da.hide_small
        ),
        (
            db.highlight_non_associated,
            db.radius_prefix,
            db.hide_foreshortened,
            db.hide_small
        ),
        "{what}: expert dimension settings"
    );
    check_eq!(
        font_of(a, da.font),
        font_of(b, db.font),
        "{what}: dimension default font"
    );

    // Styles: same names; the conversion writes the current settings
    // into the active style, so that style of a converted file reads as
    // the 2017 document settings; the current watermarks match apart from the added one.
    let order = style_order(a, b, what);
    check_eq!(
        a.active_style.map(|i| order[i]),
        b.active_style,
        "{what}: active style"
    );
    // A file of a release without styles (before 6) holds none.
    let active = match b.active_style {
        Some(i) => i,
        None => {
            check!(
                a.styles.is_empty() && b.styles.is_empty(),
                "{what}: active style"
            );
            0
        }
    };
    if b.styles.is_empty() {
    } else if a.container != skpwright::Container::Zip && b.container == skpwright::Container::Zip {
        same_rendering(
            &a.rendering.as_ref().unwrap().style_view(),
            &b.styles[active].settings.style_view(),
            &format!("{what}: active style"),
        );
    } else {
        // A 2017 file keeps the saved style apart from the current
        // settings, and so does a 2026 file written anew from one.
        for (x, y) in a.styles.iter().zip(order.iter().map(|&i| &b.styles[i])) {
            same_rendering(
                &x.settings.style_view(),
                &y.settings.style_view(),
                &format!("{what}: style {:?}", x.name),
            );
            check_eq!(
                own_watermarks(&x.watermarks),
                own_watermarks(&y.watermarks),
                "{what}: watermarks of style {:?}",
                x.name
            );
        }
    }
    for (x, y) in a.styles.iter().zip(order.iter().map(|&i| &b.styles[i])) {
        check_eq!(
            x.strokes,
            y.strokes,
            "{what}: strokes of style {:?}",
            x.name
        );
    }
    check_eq!(
        own_watermarks(&a.watermarks),
        own_watermarks(&b.watermarks),
        "{what}: watermarks"
    );

    // Scenes: the conversion maps the 2017 property bits 1–64 onto the
    // same bits; every saved part reads the same.
    check_eq!(a.scenes.len(), b.scenes.len(), "{what}: scene count");
    for (sa, sb) in a.scenes.iter().zip(&b.scenes) {
        let what = format!("{what}: scene {:?}", sa.name);
        check_eq!(sa.name, sb.name, "{what}");
        check_eq!(sa.description, sb.description, "{what}: description");
        if a_is_2017 {
            check_eq!(sa.saved.0 & 0x7F, sb.saved.0 & 0x7F, "{what}: saved");
        } else {
            check_eq!(sa.saved, sb.saved, "{what}: saved");
        }
        check_eq!(sa.in_animation, sb.in_animation, "{what}: animation");
        check_eq!(sa.style, sb.style, "{what}: style");
        let layer_names = |m: &Model, idx: &[usize]| -> Vec<String> {
            idx.iter().map(|&i| m.layers[i].name.clone()).collect()
        };
        check_eq!(
            layer_names(a, &sa.hidden_layers),
            layer_names(b, &sb.hidden_layers),
            "{what}: hidden layers"
        );
        match (&sa.camera, &sb.camera) {
            (Some(x), Some(y)) => same_camera(x, y, &what),
            (None, None) => {}
            _ => differ!("{what}: camera presence"),
        }
        match (&sa.rendering, &sb.rendering) {
            (Some(x), Some(y)) => same_rendering(x, y, &what),
            (None, None) => {}
            _ => differ!("{what}: rendering presence"),
        }
        match (&sa.shadows, &sb.shadows) {
            (Some(x), Some(y)) => same_shadows(x, y, &what),
            (None, None) => {}
            _ => differ!("{what}: shadow presence"),
        }
        match (&sa.axes, &sb.axes) {
            (Some(x), Some(y)) => check_eq!(x, y, "{what}: axes"),
            (None, None) => {}
            _ => differ!("{what}: axes presence"),
        }
        check_eq!(sa.match_photo, sb.match_photo, "{what}: matched photo");
        // house-plus's hidden entities are among the ids the conversion
        // renumbers, so only the count is compared there.
        check_eq!(
            sa.hidden_entities.len(),
            sb.hidden_entities.len(),
            "{what}: hidden entities"
        );
        check_eq!(
            sa.active_section_planes.len(),
            sb.active_section_planes.len(),
            "{what}: section planes"
        );
    }

    // Annotations, matched by content (house-plus's ids are renumbered).
    // Persistent ids survive the conversion unless the 2017 file held
    // duplicates, in which case the converter renumbers (house-plus).
    let instance_pids = |m: &Model| -> std::collections::BTreeSet<u32> {
        m.instances.iter().map(|i| i.pid).collect()
    };
    // A release without persistent ids (§14) gives its entities the ids
    // of their places in the file, which no other file shares. The ZIP
    // container always stores them, and no stream layout is asked of it.
    let stored = |m: &Model| {
        m.container == skpwright::Container::Zip
            || skpwright::Release::of_version(&m.version).is_none_or(|r| r.has_pids())
    };
    let same_ids = instance_pids(a) == instance_pids(b) && stored(a) && stored(b);
    let texts = |m: &Model| -> BTreeMap<String, skpwright::Text> {
        m.texts
            .iter()
            .map(|t| (t.content.clone(), t.clone()))
            .collect()
    };
    let (ta, tb) = (texts(a), texts(b));
    check_eq!(
        ta.keys().collect::<Vec<_>>(),
        tb.keys().collect::<Vec<_>>(),
        "{what}: texts"
    );
    for (key, x) in &ta {
        let Some(y) = tb.get(key) else { continue };
        let what = format!("{what}: text {key:?}");
        check_eq!(x.content, y.content, "{what}");
        check!(
            close(x.screen_position[0], y.screen_position[0], 1e-9),
            "{what}: screen x"
        );
        check!(
            close(x.screen_position[1], y.screen_position[1], 1e-9),
            "{what}: screen y"
        );
        check_eq!(x.anchor.kind, y.anchor.kind, "{what}: anchor kind");
        same_anchor_entity(x.anchor.entity, y.anchor.entity, same_ids, &what);
        check!(
            close3(x.anchor.point_m, y.anchor.point_m, 1e-6),
            "{what}: anchor point"
        );
        check!(
            close3(x.leader_offset, y.leader_offset, 1e-6),
            "{what}: leader offset"
        );
        check_eq!(x.leader, y.leader, "{what}: leader");
        check_eq!(x.leader_hidden, y.leader_hidden, "{what}: leader hidden");
        check_eq!(x.arrow, y.arrow, "{what}: arrow");
        check!(
            close3(x.view_direction, y.view_direction, 1e-9),
            "{what}: view direction"
        );
        check_eq!(font_of(a, x.font), font_of(b, y.font), "{what}: font");
        check_eq!(
            drawn(
                a,
                x.layer,
                x.material,
                x.hidden,
                (x.casts_shadows, x.receives_shadows)
            ),
            drawn(
                b,
                y.layer,
                y.material,
                y.hidden,
                (y.casts_shadows, y.receives_shadows)
            ),
            "{what}: layer, material, hidden"
        );
    }
    // Radial dimensions, as a multiset of what each one holds.
    let radials = |m: &Model| {
        multiset(m.radial_dimensions.iter().map(|d| {
            (
                d.diameter,
                d.leader.map(|x| (x * 1e9).round() as i64),
                d.text_override.clone(),
                d.aligned,
                d.arrow,
                format!("{:?}", font_of(m, d.font)),
                d.edge.is_some(),
                drawn(
                    m,
                    d.layer,
                    d.material,
                    d.hidden,
                    (d.casts_shadows, d.receives_shadows),
                ),
            )
        }))
    };
    check_eq!(radials(a), radials(b), "{what}: radial dimensions");
    if same_ids {
        let edges = |m: &Model| multiset(m.radial_dimensions.iter().map(|d| d.edge));
        check_eq!(edges(a), edges(b), "{what}: radial dimension edges");
    }
    let dims = |m: &Model| -> BTreeMap<i64, skpwright::Dimension> {
        m.dimensions
            .iter()
            .map(|d| ((d.offset_m * 1e6).round() as i64, d.clone()))
            .collect()
    };
    let (da, db) = (dims(a), dims(b));
    check_eq!(
        da.keys().collect::<Vec<_>>(),
        db.keys().collect::<Vec<_>>(),
        "{what}: dimensions"
    );
    for (key, x) in &da {
        let Some(y) = db.get(key) else { continue };
        let what = format!("{what}: dimension at {key}");
        check_eq!(x.text_override, y.text_override, "{what}");
        for (p, q) in [(&x.start, &y.start), (&x.end, &y.end)] {
            check_eq!(p.kind, q.kind, "{what}: anchor kind");
            same_anchor_entity(p.entity, q.entity, same_ids, &what);
            check!(close3(p.point_m, q.point_m, 1e-6), "{what}: anchor point");
        }
        check!(close3(x.normal, y.normal, 1e-9), "{what}: normal");
        check!(close3(x.x_axis, y.x_axis, 1e-9), "{what}: x axis");
        check!(close(x.offset_m, y.offset_m, 1e-6), "{what}: offset");
        check_eq!(x.text_position, y.text_position, "{what}: text position");
        check_eq!(x.aligned, y.aligned, "{what}: aligned");
        check_eq!(font_of(a, x.font), font_of(b, y.font), "{what}: font");
        check_eq!(x.arrow, y.arrow, "{what}: arrow");
        check_eq!(x.variant, y.variant, "{what}: variant");
        check_eq!(
            drawn(
                a,
                x.layer,
                x.material,
                x.hidden,
                (x.casts_shadows, x.receives_shadows)
            ),
            drawn(
                b,
                y.layer,
                y.material,
                y.hidden,
                (y.casts_shadows, y.receives_shadows)
            ),
            "{what}: layer, material, hidden"
        );
    }

    // Section planes: the same planes, in the same local frames.
    let planes = |m: &Model| {
        let mut v: Vec<_> = m
            .geometry
            .iter()
            .flat_map(|r| r.sections.iter())
            .map(|s| {
                (
                    s.plane.map(|x| (x * 1e6).round() as i64),
                    drawn(
                        m,
                        s.layer,
                        s.material,
                        s.hidden,
                        (s.casts_shadows, s.receives_shadows),
                    ),
                )
            })
            .collect();
        v.sort();
        v
    };
    check_eq!(planes(a), planes(b), "{what}: section planes");

    // Definitions: behaviour and timestamp, by name.
    let defs = |m: &Model| -> BTreeMap<String, (skpwright::Behaviour, u32)> {
        m.definitions
            .iter()
            .map(|d| (d.name.clone(), (d.behaviour.clone(), d.timestamp)))
            .collect()
    };
    let (fa, fb) = (defs(a), defs(b));
    let mut checked = 0;
    for (name, x) in &fa {
        if let Some(y) = fb.get(name) {
            check_eq!(x, y, "{what}: definition {name:?}");
            checked += 1;
        }
    }
    check!(
        checked >= fa.len().min(fb.len()) / 2,
        "{what}: definitions compared {checked}"
    );
}

/// Curves, guide points, guides and definition kinds of `b` equal those of
/// `a`.
pub fn assert_equivalent_curves(a: &Model, b: &Model, what: &str, a_is_2017: bool) {
    let arcs = |m: &Model| {
        multiset(m.geometry.iter().flat_map(|r| {
            r.curves.iter().filter_map(|c| {
                // Rounded to 1e-3: the two containers store the axes
                // with last-place differences that flip finer rounding.
                let k5 = |v: f64| (v * 1e3).round() as i64;
                c.arc.as_ref().map(|x| {
                    (
                        x.center_m.map(k5),
                        x.normal.map(k5),
                        x.x_axis_m.map(k5),
                        x.y_axis_m.map(k5),
                        k5(x.radius_m),
                        k5(x.start_rad),
                        k5(x.end_rad),
                        c.members,
                    )
                })
            })
        }))
    };
    let (aa, ab) = (arcs(a), arcs(b));
    if aa != ab {
        let only_a: Vec<_> = aa.iter().filter(|(k, n)| ab.get(k) != Some(n)).collect();
        let only_b: Vec<_> = ab.iter().filter(|(k, n)| aa.get(k) != Some(n)).collect();
        differ!("{what}: arc curves differ:\n2017-only {only_a:?}\n2026-only {only_b:?}");
    }
    let plain = |m: &Model| {
        multiset(m.geometry.iter().flat_map(|r| {
            r.curves
                .iter()
                .filter(|c| c.arc.is_none())
                .map(|c| c.members)
        }))
    };
    check_eq!(plain(a), plain(b), "{what}: plain curve member counts");
    // Edge → curve membership, by the edge's endpoints and the curve's
    // member count and kind.
    let membership = |m: &Model| {
        multiset(m.geometry.iter().flat_map(|r| {
            let v = |i: u32| key(r.mesh.vertices[i as usize]);
            r.mesh.edges.iter().map(move |e| {
                let mut ends = [v(e.v0), v(e.v1)];
                ends.sort();
                let c = e.curve.map(|i| &r.curves[i as usize]);
                (ends, c.map(|c| (c.members, c.arc.is_some())))
            })
        }))
    };
    check!(
        membership(a) == membership(b),
        "{what}: edge curve membership differs"
    );
    let points = |m: &Model| {
        multiset(m.geometry.iter().flat_map(|r| {
            r.guide_points.iter().map(|p| {
                (
                    p.point_m.map(k6),
                    p.anchor_m.map(k6),
                    drawn(
                        m,
                        p.layer,
                        p.material,
                        p.hidden,
                        (p.casts_shadows, p.receives_shadows),
                    ),
                    p.flag,
                )
            })
        }))
    };
    check_eq!(points(a), points(b), "{what}: guide points");
    let polylines = |m: &Model| {
        multiset(m.geometry.iter().flat_map(|r| {
            r.polylines.iter().map(|p| {
                (
                    p.points_m.iter().map(|q| q.map(k6)).collect::<Vec<_>>(),
                    drawn(
                        m,
                        p.layer,
                        p.material,
                        p.hidden,
                        (p.casts_shadows, p.receives_shadows),
                    ),
                )
            })
        }))
    };
    check_eq!(polylines(a), polylines(b), "{what}: polylines");
    let guides = |m: &Model| {
        multiset(m.guides.iter().map(|g| {
            (
                g.point_m.map(|x| (x * 1e4).round() as i64),
                g.direction.map(k6),
                g.bounds.map(|x| x.clamp(-1e30, 1e30) as i64),
                drawn(
                    m,
                    g.layer,
                    g.material,
                    g.hidden,
                    (g.casts_shadows, g.receives_shadows),
                ),
            )
        }))
    };
    check_eq!(guides(a), guides(b), "{what}: guide bounds");
    // Kinds by definition name: both readers tell components, groups
    // and image definitions apart.
    let _ = a_is_2017;
    let kinds = |m: &Model| -> BTreeMap<String, Vec<skpwright::DefinitionKind>> {
        let mut out: BTreeMap<String, Vec<skpwright::DefinitionKind>> = BTreeMap::new();
        for d in &m.definitions {
            out.entry(d.name.clone()).or_default().push(d.kind);
        }
        for v in out.values_mut() {
            v.sort();
        }
        out
    };
    check_eq!(kinds(a), kinds(b), "{what}: definition kinds by name");
}

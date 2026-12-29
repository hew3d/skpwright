//! Shared model-equivalence checks for the integration tests.
#![allow(dead_code)]

use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use skpwright::unstable::raw::{
    Anchor, Attribute, Features, Layer, LayerFolder, Material, RawModel as Model,
};
use skpwright::unstable::ArchiveDocument;
use skpwright::{Container, SaveEntry};

mod pinned;
#[allow(unused_imports)]
pub use pinned::{locate, pinned_file, read_manifest, sha256};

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
    slot.and_then(|s| m.material_of(s))
        .map(|x| material_label(m, x))
}

fn material_name(x: &Material) -> &str {
    match x {
        Material::Solid { name, .. } | Material::Textured { name, .. } => name,
    }
}

/// What the comparison holds of a material. A solid's colour is compared as
/// RGB plus opacity: the 2026 container keeps no separate colour alpha
/// (2017 files can store a stale one — feature-pack's "*4" holds 255 at
/// opacity 0.5, house-plus's "*14" 127), so the reader derives alpha from
/// opacity, as the COLLADA export does.
fn material_content(x: &Material) -> String {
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
            texture_avg_rgba,
            ..
        } => format!(
            "T {name} {colorized} {:?} {:?} {avg_rgba:?} {:?} {} {colorize_type}",
            // The 2017 path rounds applied sizes to 3 decimals.
            applied_size_in.map(|(w, h)| ((w * 1e3).round() as i64, (h * 1e3).round() as i64)),
            image_bytes.as_ref().map(|b| b.len()),
            // The second color, as RGB like a solid's. Of a colorized
            // material it is not compared: a stream file holds the tint in
            // both places (§8.1) and has no place for the average of the
            // image, which an archive file holds as `avgColor` and
            // SketchUp's conversion works out from the image. The `*1`
            // materials of annotation-order, attributes and feature-pack
            // differ that way between 2017 and 2026.
            texture_avg_rgba
                .filter(|_| !colorized)
                .map(|c| [c[0], c[1], c[2]]),
            k6(*opacity) / 1000,
        ),
    }
}

/// A material as something that names it is compared: by name, and where
/// another material of that name differs from it, by its content too.
fn material_label(m: &Model, x: &Material) -> String {
    let name = material_name(x);
    if !m
        .materials
        .iter()
        .any(|y| !std::ptr::eq(x, y) && material_name(y) == name && y != x)
    {
        return name.to_string();
    }
    let image = match x {
        Material::Textured { image_bytes, .. } => image_bytes.as_ref().map(|b| {
            let mut h = DefaultHasher::new();
            b.hash(&mut h);
            h.finish()
        }),
        Material::Solid { .. } => None,
    };
    format!("{name} <{} {image:?}>", material_content(x))
}

fn layer_content(l: &Layer) -> String {
    format!("{} {} {:?}", l.name, l.visible, l.rgba)
}

/// As [`material_label`], of a layer.
fn layer_label(m: &Model, x: &Layer) -> String {
    if m.layers
        .iter()
        .any(|y| !std::ptr::eq(x, y) && y.name == x.name && y != x)
    {
        format!("{} <{}>", x.name, layer_content(x))
    } else {
        x.name.clone()
    }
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
    m.layer_of(slot)
        .map(|l| layer_label(m, l))
        .unwrap_or_default()
}

/// Per-definition content: faces (outer ring, holes, hidden, shadow
/// flags) and edges (endpoints, soft, smooth, hidden, shadow flags).
pub type RunSig = (
    Vec<(Vec<P>, Vec<Vec<P>>, bool, (bool, bool))>,
    Vec<([P; 2], bool, bool, bool, (bool, bool))>,
);

pub fn run_sig(r: &skpwright::unstable::raw::GeometryRun) -> RunSig {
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

pub fn font_of(m: &Model, i: Option<usize>) -> Option<skpwright::unstable::raw::Font> {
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

/// Within `tol` of each other, or one value that is not finite with the
/// same bits in both.
pub fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol || (!a.is_finite() && a.to_bits() == b.to_bits())
}

pub fn close3(a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
    (0..3).all(|i| close(a[i], b[i], tol))
}

pub fn same_camera(
    a: &skpwright::unstable::raw::Camera,
    b: &skpwright::unstable::raw::Camera,
    what: &str,
) {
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

/// Set by the rebuild test, where the second model was made anew through
/// the API from the first: identity values are not compared, vertices are
/// compared as a multiset of points, references by the entity they name,
/// and face normals by their tilt too. What else two such models may
/// differ in is blanked beforehand by [`leave_out`].
pub static REBUILT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn rebuilt() -> bool {
    REBUILT.load(std::sync::atomic::Ordering::Relaxed)
}

/// The threshold of `NormalDisagrees` (P09) in inches: how far the stored
/// normals of a matched face of a model and its rebuild may lean apart
/// across the face, the greatest `|(v - v0) . (s1 - s2)|` over its outer
/// loop. It is `NORMAL_OFF` of `validate.rs`, and follows it.
pub const NORMAL_TILT_TOLERANCE_IN: f64 = 2e-3;

/// Set by a comparison of two files that may hold one model GUID (a file and
/// a later save of it), where the check that a write makes a fresh one does
/// not apply.
pub static SAME_GUID_ALLOWED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Set by a comparison of files whose read may report a value it does not
/// know (`examples/compare.rs`): only a diagnostic that says the read lost
/// its place is then refused.
pub static UNUSUAL_VALUES_ALLOWED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Geometry, scene, appearance, materials, layers and document lists of `b`
/// equal those of `a`. `a_is_2017`: `a` is a 2017 file and `b` its 2026
/// conversion.
pub fn assert_equivalent_geometry(a: &Model, b: &Model, what: &str, a_is_2017: bool) {
    // Every geometry check applies to both containers.
    let _ = a_is_2017;
    if b.container == skpwright::Container::Archive {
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
        if UNUSUAL_VALUES_ALLOWED.load(std::sync::atomic::Ordering::Relaxed) {
            check!(b.diagnostics.iter().all(|d| !d.is_desync()), "{what}");
        } else {
            check_eq!(b.diagnostics, Vec::new(), "{what}");
        }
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
    face_normals(a, b, what);
    if rebuilt() {
        let points = |m: &Model| {
            multiset(m.geometry.iter().flat_map(|r| {
                let owner = definition_of_map(m, r.def_index);
                r.mesh
                    .vertices
                    .iter()
                    .map(move |&p| (owner.clone(), key(p)))
            }))
        };
        check!(points(a) == points(b), "{what}: vertices differ");
    }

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
    fn leaves(m: &Model, n: &skpwright::unstable::raw::Node, out: &mut Vec<String>) {
        let turns = SAVED_BY_SKETCHUP.load(std::sync::atomic::Ordering::Relaxed)
            && m.definitions
                .iter()
                .any(|d| Some(&d.name) == n.definition.as_ref() && d.behavior.always_faces_camera);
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
        for n in m.scene().unwrap() {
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
    //    and every texture placement, in order (matrices, pins, flags).
    let placed = |held: &[skpwright::FaceTexture]| -> Vec<String> {
        let of = |t: &skpwright::FaceTexture| {
            format!(
                "{:?}",
                (
                    t.front.map(k6),
                    t.back.map(k6),
                    t.front_extra.map(k6),
                    t.back_extra.map(k6),
                    t.front_pins.iter().map(|p| p.map(k6)).collect::<Vec<_>>(),
                    t.back_pins.iter().map(|p| p.map(k6)).collect::<Vec<_>>(),
                    t.flags,
                )
            )
        };
        held.iter().map(of).collect()
    };
    let appearance = |m: &Model| {
        let mut out = Vec::new();
        for (ri, r) in m.geometry.iter().enumerate() {
            let v = |i: u32| key(r.mesh.vertices[i as usize]);
            for f in &r.mesh.faces {
                out.push(format!(
                    "F {:?} {:?} {:?} {} {:?}",
                    ring(f.outer.iter().map(|&i| v(i)).collect()),
                    mat_name(m, f.front_material),
                    mat_name(m, f.back_material),
                    layer_name(m, f.layer),
                    placed(&f.textures),
                ));
            }
            for (k, e) in r.mesh.edges.iter().enumerate() {
                let mut ends = [v(e.v0), v(e.v1)];
                ends.sort();
                let held = m.edge_textures.get(&skpwright::Owner::Edge(ri, k));
                out.push(format!(
                    "E {:?} {} {:?} {:?}",
                    ends,
                    layer_name(m, e.layer),
                    mat_name(m, e.material),
                    placed(held.map_or(&[], Vec::as_slice))
                ));
            }
        }
        multiset(out)
    };
    check!(
        appearance(a) == appearance(b),
        "{what}: face/edge appearance differs"
    );

    // 5. Material and layer tables.
    let mats = |m: &Model| multiset(m.materials.iter().map(material_content));
    check_eq!(mats(a), mats(b), "{what}: materials");
    // A layer's alpha is stored by the stream container only (§16.6).
    let alpha =
        a.container == skpwright::Container::Stream && b.container == skpwright::Container::Stream;
    let layers = |m: &Model| {
        multiset(m.layers.iter().map(|l| {
            let n = if alpha { 4 } else { 3 };
            format!("{} {} {:?}", l.name, l.visible, &l.rgba[..n])
        }))
    };
    check_eq!(layers(a), layers(b), "{what}: layers");
    // The active layer, as a user of it is compared; a reader that does not know it
    // stands for the default layer.
    let active = |m: &Model| {
        m.layers
            .get(m.active_layer.unwrap_or(0))
            .map(|l| layer_label(m, l))
    };
    check_eq!(active(a), active(b), "{what}: active layer");
    // The current paint material, likewise.
    let current = |m: &Model| {
        m.current_material
            .and_then(|i| m.materials.get(i))
            .map(|x| material_label(m, x))
    };
    check_eq!(current(a), current(b), "{what}: current material");

    // 6. Document-level lists.
    let scene_names = |m: &skpwright::unstable::raw::RawModel| -> Vec<String> {
        m.scenes.iter().map(|s| s.name.clone()).collect()
    };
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
        // A writer makes its own where the source holds none.
        if a.thumbnail.is_some() {
            check_eq!(a.thumbnail, b.thumbnail, "{what}: model thumbnail");
        }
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
                    && [a.container, b.container].contains(&skpwright::Container::Archive));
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
    let archive = if a.container == skpwright::Container::Stream {
        b
    } else {
        a
    };
    // The print settings are not written across containers.
    let dropped = |key: &str| key.starts_with("Print.") && !holds(archive, key);
    let counted = |m: &Model| {
        multiset(
            m.attributes
                .iter()
                .filter(|x| !skip.contains(&x.key.as_str()) && !dropped(&x.key))
                .map(|x| match x.value {
                    skpwright::unstable::raw::AttrValue::F64(v) => format!("{} f64 {v:.6}", x.key),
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

/// Set by a test that compares a 2017 file with SketchUp's own conversion
/// of it, which writes the current settings into the active style.
pub static CONVERTED_BY_SKETCHUP: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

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
        if ua.length_format == 2 && b.container == skpwright::Container::Archive {
            ua.length_format = 0;
            ua.length_unit = 1;
        }
    }
    // The conversion recomputes the snap length, in inches: the
    // engineering file's moves by one unit in the last place.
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

    // Styles: same names. SketchUp's own conversion of a 2017 file writes
    // the current settings into the active style, so that style of such a
    // file reads as the 2017 document settings; the current watermarks match
    // apart from the added one.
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
    } else if a.container != skpwright::Container::Archive
        && b.container == skpwright::Container::Archive
        && CONVERTED_BY_SKETCHUP.load(std::sync::atomic::Ordering::Relaxed)
    {
        same_rendering(
            &a.rendering.as_ref().unwrap().style_view(),
            &b.styles[active].settings.style_view(),
            &format!("{what}: active style"),
        );
    } else {
        // A 2017 file keeps the saved style apart from the current
        // settings, and so does a 2026 file written from one, from either
        // container.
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
    // A file of a release without styles (before 6) holds none.
    if !b.styles.is_empty() {
        for (x, y) in a.styles.iter().zip(order.iter().map(|&i| &b.styles[i])) {
            check_eq!(
                x.strokes,
                y.strokes,
                "{what}: strokes of style {:?}",
                x.name
            );
        }
    }
    check_eq!(
        own_watermarks(&a.watermarks),
        own_watermarks(&b.watermarks),
        "{what}: watermarks"
    );

    // Scenes: the conversion maps the 2017 property bits 1–64 onto the
    // same bits; every saved part reads the same.
    check_eq!(a.scenes.len(), b.scenes.len(), "{what}: scene count");
    for (i, (sa, sb)) in a.scenes.iter().zip(&b.scenes).enumerate() {
        let what = format!("{what}: scene {:?}", sa.name);
        check_eq!(sa.name, sb.name, "{what}");
        check_eq!(sa.description, sb.description, "{what}: description");
        if rebuilt() {
            // The page's environment entry says whether it saves that
            // property.
            check_eq!(sa.saved.0, sb.saved.0, "{what}: saved");
            let saves = |m: &Model| {
                let mut entries = m.features.scene_environment.iter();
                entries.find(|p| p.0 == i).is_none_or(|p| p.1.saved)
            };
            check_eq!(saves(a), saves(b), "{what}: saves environment");
        } else if a_is_2017 {
            check_eq!(sa.saved.0 & 0x7F, sb.saved.0 & 0x7F, "{what}: saved");
        } else {
            check_eq!(sa.saved, sb.saved, "{what}: saved");
        }
        check_eq!(sa.in_animation, sb.in_animation, "{what}: animation");
        check_eq!(sa.style, sb.style, "{what}: style");
        let layer_names = |m: &Model, idx: &[usize]| -> Vec<String> {
            idx.iter().map(|&i| layer_label(m, &m.layers[i])).collect()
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
        if rebuilt() {
            // Every entity with each id, by content: a source whose ids
            // are not unique lists one id for several.
            check_eq!(
                listed_names(a, &sa.hidden_entities),
                listed_names(b, &sb.hidden_entities),
                "{what}: hidden entities"
            );
            check_eq!(
                listed_names(a, &sa.active_section_planes),
                listed_names(b, &sb.active_section_planes),
                "{what}: section planes"
            );
        } else {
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
        m.container == skpwright::Container::Archive
            || skpwright::Release::of_version(&m.version).is_none_or(|r| r.has_pids())
    };
    let same_ids = !rebuilt() && instance_pids(a) == instance_pids(b) && stored(a) && stored(b);
    let texts = |m: &Model| -> BTreeMap<String, skpwright::unstable::raw::Text> {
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
        if rebuilt() {
            check_eq!(
                anchor_names(a, x.def_index, &x.anchor),
                anchor_names(b, y.def_index, &y.anchor),
                "{what}: anchored entity"
            );
        }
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
    if rebuilt() {
        let edges = |m: &Model| {
            multiset(m.radial_dimensions.iter().map(|d| {
                d.edge
                    .map(|pid| named(m, d.def_index, pid, &[], false))
                    .unwrap_or_default()
            }))
        };
        check_eq!(edges(a), edges(b), "{what}: radial dimension edges");
    }
    let dims = |m: &Model| -> BTreeMap<i64, skpwright::unstable::raw::Dimension> {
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
            if rebuilt() {
                check_eq!(
                    anchor_names(a, x.def_index, p),
                    anchor_names(b, y.def_index, q),
                    "{what}: anchored entity"
                );
            }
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

    // Definitions: behavior and timestamp, by name.
    let defs = |m: &Model| -> BTreeMap<String, (skpwright::Behavior, u32)> {
        m.definitions
            .iter()
            .map(|d| (d.name.clone(), (d.behavior.clone(), d.timestamp)))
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

/// The thirteen numbers of every `["transform", [..]]` value in the JSON
/// of a model.
pub fn json_transforms(json: &str) -> Vec<Vec<f64>> {
    let json: serde_json::Value = serde_json::from_str(json).unwrap();
    let mut found = Vec::new();
    let mut open = vec![&json];
    while let Some(v) = open.pop() {
        match v {
            serde_json::Value::Array(a) => {
                if a.len() == 2 && a[0] == "transform" {
                    found.push(
                        a[1].as_array()
                            .unwrap()
                            .iter()
                            .map(|n| n.as_f64().unwrap())
                            .collect(),
                    );
                }
                open.extend(a);
            }
            serde_json::Value::Object(o) => open.extend(o.values()),
            _ => {}
        }
    }
    found
}

/// The name of the definition with a map index, empty for the model's own
/// entities.
fn definition_of_map(m: &Model, map: Option<usize>) -> String {
    map.and_then(|_| m.definitions.iter().find(|d| d.map_index == map))
        .map(|d| d.name.clone())
        .unwrap_or_default()
}

/// The definition a def-ref places.
fn definition_of_ref(m: &Model, defref: u32) -> Option<&skpwright::unstable::raw::Definition> {
    m.definition_links
        .iter()
        .find(|l| l.0 == defref)
        .and_then(|l| m.definitions.get(l.1))
}

fn placed_name(m: &Model, defref: u32, transform: [f64; 13]) -> String {
    let name = definition_of_ref(m, defref).map(|d| d.name.as_str());
    format!("instance {name:?} {:?}", transform.map(k6))
}

/// Every entity of the container with map index `map` that has the id
/// `pid`, by its content; vertices are marked.
fn entities_with(m: &Model, map: Option<usize>, pid: u32) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    if pid == 0 {
        return out;
    }
    for r in m.geometry.iter().filter(|r| r.def_index == map) {
        let v = |i: u32| r.mesh.vertices.get(i as usize).map(|&p| key(p));
        let ends = |e: &skpwright::unstable::raw::MeshEdge| {
            let mut ends = [v(e.v0), v(e.v1)];
            ends.sort();
            ends
        };
        for (&p, _) in r
            .mesh
            .vertices
            .iter()
            .zip(&r.mesh.vertex_pids)
            .filter(|x| *x.1 == pid)
        {
            out.push((true, format!("vertex {:?}", key(p))));
        }
        for e in r.mesh.edges.iter().filter(|e| e.pid == pid) {
            out.push((false, format!("edge {:?}", ends(e))));
        }
        for f in r.mesh.faces.iter().filter(|f| f.pid == pid) {
            let mut outer: Vec<_> = f.outer.iter().map(|&i| v(i)).collect();
            outer.sort();
            out.push((false, format!("face {outer:?}")));
        }
        for p in r.placed.iter().filter(|p| p.pid == pid) {
            out.push((false, placed_name(m, p.defref, p.transform)));
        }
        for i in r.images.iter().filter(|i| i.pid == pid) {
            out.push((false, format!("image {:?}", i.transform.map(k6))));
        }
        for s in r.sections.iter().filter(|s| s.pid == pid) {
            out.push((false, format!("section plane {:?}", s.plane.map(k6))));
        }
        for g in r.guide_points.iter().filter(|g| g.pid == pid) {
            out.push((false, format!("guide point {:?}", key(g.point_m))));
        }
        for p in r.polylines.iter().filter(|p| p.pid == pid) {
            let points: Vec<_> = p.points_m.iter().map(|&q| key(q)).collect();
            out.push((false, format!("polyline {points:?}")));
        }
        for (at, _) in r.curves.iter().enumerate().filter(|c| c.1.pid == pid) {
            let mut members: Vec<_> = r
                .mesh
                .edges
                .iter()
                .filter(|e| e.curve.map(|c| c as usize) == Some(at))
                .map(ends)
                .collect();
            members.sort();
            out.push((false, format!("curve {members:?}")));
        }
    }
    for g in m
        .guides
        .iter()
        .filter(|g| g.pid == pid && g.def_index == map)
    {
        out.push((false, format!("guide {:?}", g.point_m.map(k6))));
    }
    for t in m
        .texts
        .iter()
        .filter(|t| t.pid == pid && t.def_index == map)
    {
        out.push((false, format!("text {:?}", t.content)));
    }
    for d in m
        .dimensions
        .iter()
        .filter(|d| d.pid == pid && d.def_index == map)
    {
        out.push((false, format!("dimension {}", k6(d.offset_m))));
    }
    for d in m
        .radial_dimensions
        .iter()
        .filter(|d| d.pid == pid && d.def_index == map)
    {
        out.push((false, format!("radial dimension {:?}", d.leader.map(k6))));
    }
    out
}

/// What the id `pid` names from the container `from` at the end of `path`,
/// by content; `vertex`: a vertex comes before another entity of the id.
pub fn named(m: &Model, from: Option<usize>, pid: u32, path: &[u32], vertex: bool) -> String {
    let mut map = from;
    let mut steps = Vec::new();
    for &step in path {
        let found = m
            .geometry
            .iter()
            .filter(|r| r.def_index == map)
            .flat_map(|r| &r.placed)
            .find(|p| p.pid == step);
        let Some(p) = found else {
            return format!("{steps:?}: a step that is not found");
        };
        steps.push(placed_name(m, p.defref, p.transform));
        map = definition_of_ref(m, p.defref).and_then(|d| d.map_index);
    }
    let mut found = entities_with(m, map, pid);
    found.sort_by_key(|e| e.0 != vertex);
    let entity = found.into_iter().next().map(|e| e.1);
    format!("{steps:?}: {entity:?}")
}

/// The entities an anchor of an annotation of the container `from` names.
fn anchor_names(m: &Model, from: Option<usize>, a: &Anchor) -> [Option<String>; 2] {
    [
        a.entity
            .map(|pid| named(m, from, pid, &a.path, a.kind == 2)),
        a.second
            .map(|pid| named(m, from, pid, &a.second_path, false)),
    ]
}

/// What a scene's list of ids names, as a multiset: for each id, one entity
/// but a vertex with it, whatever its kind, which is what the writers and
/// the views resolve it to: the last of the model's own by kind and then
/// position, else the first of the definitions' by written order, kind and
/// position.
fn listed_names(m: &Model, pids: &[u32]) -> BTreeMap<String, usize> {
    let mut containers: Vec<Option<usize>> = vec![None];
    containers.extend(
        written_order(m)
            .into_iter()
            .map(|i| m.definitions[i].map_index)
            .filter(Option::is_some),
    );
    let mut out = Vec::new();
    for &pid in pids {
        for &map in &containers {
            let mut held: Vec<String> = entities_with(m, map, pid)
                .into_iter()
                .filter(|e| !e.0)
                .map(|e| e.1)
                .collect();
            held.sort_by_key(|name| kind_rank(name));
            // The model's own container is the first.
            let pick = if map.is_none() {
                held.pop()
            } else {
                held.into_iter().next()
            };
            if let Some(name) = pick {
                out.push(format!("{:?} {name}", definition_of_map(m, map)));
                break;
            }
        }
    }
    multiset(out)
}

/// The place of an entity's kind, named as `entities_with` names it, in the
/// order the views and the writers rank the kinds.
fn kind_rank(name: &str) -> usize {
    const KINDS: [&str; 12] = [
        "curve ",
        "edge ",
        "face ",
        "instance ",
        "image ",
        "guide ",
        "guide point ",
        "polyline ",
        "section plane ",
        "text ",
        "dimension ",
        "radial dimension ",
    ];
    // The longest prefix: "guide point " before "guide ".
    (0..KINDS.len())
        .filter(|&k| name.starts_with(KINDS[k]))
        .max_by_key(|&k| KINDS[k].len())
        .unwrap_or(KINDS.len())
}

/// The definitions in the order the writers write them: each after the
/// definitions it places, depth first in list order.
fn written_order(m: &Model) -> Vec<usize> {
    let n = m.definitions.len();
    let index_of_ref = |defref: u32| {
        m.definition_links
            .iter()
            .find(|l| l.0 == defref)
            .map(|l| l.1)
    };
    let mut needs: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, d) in m.definitions.iter().enumerate() {
        let Some(run) = d
            .map_index
            .and_then(|map| m.geometry.iter().find(|r| r.def_index == Some(map)))
        else {
            continue;
        };
        let refs = run.placed.iter().map(|p| p.defref);
        for j in refs
            .chain(run.images.iter().map(|im| im.defref))
            .filter_map(index_of_ref)
        {
            if j != i {
                needs[i].push(j);
            }
        }
    }
    for p in &m.features.procedures {
        for r in &p.results {
            if p.definition < n && r.definition < n && r.definition != p.definition {
                needs[p.definition].push(r.definition);
            }
        }
    }
    let mut state = vec![0u8; n];
    let mut order = Vec::with_capacity(n);
    for root in 0..n {
        if state[root] != 0 {
            continue;
        }
        let mut stack = vec![(root, 0usize)];
        state[root] = 1;
        while let Some((i, k)) = stack.pop() {
            match needs[i].get(k) {
                Some(&j) => {
                    stack.push((i, k + 1));
                    if state[j] == 0 {
                        state[j] = 1;
                        stack.push((j, 0));
                    }
                }
                None => {
                    state[i] = 2;
                    order.push(i);
                }
            }
        }
    }
    order
}

/// The faces of a model: each one's stored normal and outer loop, meters,
/// by the definition and the points of the loops, whichever way they run.
type Normals = BTreeMap<(String, Vec<Vec<P>>), Vec<([f64; 3], Vec<[f64; 3]>)>>;

fn normals_by_face(m: &Model) -> Normals {
    let mut out = Normals::new();
    for r in &m.geometry {
        let owner = definition_of_map(m, r.def_index);
        let points = |ring: &[u32]| -> Vec<[f64; 3]> {
            ring.iter()
                .filter_map(|&i| r.mesh.vertices.get(i as usize).copied())
                .collect()
        };
        let sorted = |ring: &[u32]| {
            let mut keys: Vec<P> = points(ring).into_iter().map(key).collect();
            keys.sort();
            keys
        };
        for f in &r.mesh.faces {
            let mut holes: Vec<Vec<P>> = f.holes.iter().map(|h| sorted(h)).collect();
            holes.sort();
            let mut loops = vec![sorted(&f.outer)];
            loops.extend(holes);
            out.entry((owner.clone(), loops))
                .or_default()
                .push((f.normal, points(&f.outer)));
        }
    }
    for faces in out.values_mut() {
        faces.sort_by(|a, b| {
            (0..3)
                .map(|k| a.0[k].total_cmp(&b.0[k]))
                .find(|o| o.is_ne())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    out
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let length = dot(a, a).sqrt();
    if length > 0.0 {
        a.map(|x| x / length)
    } else {
        a
    }
}

/// The front of each matched face is on the same side and, between a model
/// and its rebuild, the normals lean apart across the face by no more than
/// [`NORMAL_TILT_TOLERANCE_IN`]. A file SketchUp saved is not held to the
/// tilt: it computes the normal anew. A face that only one model holds is
/// the geometry check's to report.
fn face_normals(a: &Model, b: &Model, what: &str) {
    let other = normals_by_face(b);
    let (mut turned, mut tilted) = (0, 0);
    for (face, x) in normals_by_face(a) {
        let Some(y) = other.get(&face) else { continue };
        for ((p, outer), (q, _)) in x.iter().zip(y) {
            if p.map(f64::to_bits) == q.map(f64::to_bits) {
                continue;
            }
            let side = dot(*p, *q);
            if side.is_nan() || side <= 0.0 {
                turned += 1;
                continue;
            }
            if !rebuilt() {
                continue;
            }
            let (s, t) = (unit(*p), unit(*q));
            let apart = [s[0] - t[0], s[1] - t[1], s[2] - t[2]];
            let Some(&v0) = outer.first() else { continue };
            let lean = outer
                .iter()
                .map(|v| dot([v[0] - v0[0], v[1] - v0[1], v[2] - v0[2]], apart).abs())
                .fold(0.0, f64::max);
            // The points are meters.
            if lean * skpwright::INCHES_PER_METER > NORMAL_TILT_TOLERANCE_IN {
                tilted += 1;
            }
        }
    }
    check!(turned == 0, "{what}: {turned} faces turned over");
    check!(tilted == 0, "{what}: {tilted} face normals tilted");
}

/// Blank in both models what each name of `fields` stands for. A name this
/// does not know panics: every entry of a list must have its effect here.
pub fn leave_out(a: &mut Model, b: &mut Model, fields: &[&str]) {
    for &field in fields {
        for m in [&mut *a, &mut *b] {
            blank(m, field);
        }
    }
}

fn blank(m: &mut Model, field: &str) {
    let mark = |b: &mut Option<Vec<u8>>| {
        if let Some(b) = b {
            *b = vec![0];
        }
    };
    let runs = m.geometry.iter_mut();
    match field {
        // Compared by the entity they name, or not at all, under
        // `REBUILT` and `SAME_GUID_ALLOWED`.
        "persistent ids" | "entity ids" | "RawModel::model_guid" => {}
        "Definition::guid" => m.definitions.iter_mut().for_each(|d| d.guid.clear()),
        "PlacedInstance::guid" => runs
            .flat_map(|r| &mut r.placed)
            .for_each(|p| p.guid.clear()),
        "Instance::guid" => m.instances.iter_mut().for_each(|i| i.guid.clear()),
        "Style::guid" => m.styles.iter_mut().for_each(|s| s.guid.clear()),
        "ProcedureResult::guid" => m
            .features
            .procedures
            .iter_mut()
            .flat_map(|p| &mut p.results)
            .for_each(|r| r.guid.clear()),
        "ProcedureResult::pid" => m
            .features
            .procedures
            .iter_mut()
            .flat_map(|p| &mut p.results)
            .for_each(|r| r.pid = 0),
        "Snap::pid" => m.features.snaps.iter_mut().for_each(|s| s.pid = 0),
        "RawModel::save_history" => m.save_history.clear(),
        "RawModel::app_session_count" => m.app_session_count = None,
        "RawModel::revision" => m.revision = None,
        "thumbnails and previews" => {
            mark(&mut m.thumbnail);
            mark(&mut m.preview);
            m.definitions
                .iter_mut()
                .for_each(|d| mark(&mut d.thumbnail));
            m.scenes.iter_mut().for_each(|s| mark(&mut s.thumbnail));
        }
        "Definition::flag" => m.definitions.iter_mut().for_each(|d| d.flag = false),
        // The API reads the average of such a texture as its color, and a
        // color set or an average set holds that in both places.
        "the second color of an uncolorized texture" => {
            for material in &mut m.materials {
                if let skpwright::unstable::raw::Material::Textured {
                    colorized: false,
                    avg_rgba: Some(first),
                    texture_avg_rgba,
                    ..
                } = material
                {
                    *texture_avg_rgba = Some(*first);
                }
            }
        }
        "GuidePoint::flag" => runs
            .flat_map(|r| &mut r.guide_points)
            .for_each(|g| g.flag = 1),
        "Dimension::undecoded" => m.dimensions.iter_mut().for_each(|d| d.undecoded = 0.0),
        "PageEnvironment::flags" => m.features.scene_environment.iter_mut().for_each(|p| {
            p.1.flag_a = false;
            p.1.flag_b = false;
        }),
        _ => panic!("leave_out does not know {field:?}"),
    }
}

/// Report the elements of two lists that differ, a struct's by field.
pub fn list<T: PartialEq + std::fmt::Debug>(what: &str, name: &str, a: &[T], b: &[T]) {
    if a.len() != b.len() {
        report(format!(
            "{what}: {name}: {} vs {} entries",
            a.len(),
            b.len()
        ));
    }
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        if x != y {
            item(what, &format!("{name}[{i}]"), x, y);
        }
    }
}

/// Report two unequal values, a struct's by field.
pub fn item<T: std::fmt::Debug>(what: &str, name: &str, x: &T, y: &T) {
    let short = |s: &str| s.chars().take(200).collect::<String>();
    let (x, y) = (format!("{x:?}"), format!("{y:?}"));
    let (fx, fy) = (fields(&x), fields(&y));
    if fx.len() != fy.len() {
        report(format!("{what}: {name}: {} vs {}", short(&x), short(&y)));
        return;
    }
    for (p, q) in fx.iter().zip(&fy).filter(|(p, q)| p != q) {
        report(format!("{what}: {name}: {} vs {}", short(p), short(q)));
    }
}

/// Features with each image reduced to its length, and no thumbnail.
fn by_length(f: &Features) -> Features {
    let length = |b: &mut Vec<u8>| *b = b.len().to_string().into_bytes();
    let mut f = f.clone();
    for (_, p) in &mut f.material_pbr {
        for t in [
            &mut p.metallic,
            &mut p.roughness,
            &mut p.normal,
            &mut p.occlusion,
        ]
        .into_iter()
        .flatten()
        {
            length(&mut t.png);
        }
    }
    for e in &mut f.environments {
        length(&mut e.hdr);
        e.thumbnail = None;
    }
    for h in &mut f.hatch_patterns {
        if let Some(t) = &mut h.texture {
            length(&mut t.png);
        }
        h.thumbnail = None;
    }
    f
}

fn features(a: &Features, b: &Features, what: &str) {
    // Destructured so that a new field is compared or the build fails.
    let Features {
        hatch_patterns,
        material_hatch,
        instance_hatch,
        render_hatch,
        layer_folders,
        current_style,
        layer_line_styles,
        layer_page_behavior,
        crs,
        material_pbr,
        environments,
        current_environment,
        scene_environment,
        scene_pages,
        snaps,
        procedures,
        procedure_kinds,
    } = by_length(a);
    let b = by_length(b);
    macro_rules! lists {
        ($($f:ident),*) => {
            $(list(what, concat!("features.", stringify!($f)), &$f, &b.$f);)*
        };
    }
    lists!(
        hatch_patterns,
        material_hatch,
        instance_hatch,
        layer_folders,
        layer_line_styles,
        layer_page_behavior,
        material_pbr,
        environments,
        scene_environment,
        scene_pages,
        snaps,
        procedures,
        procedure_kinds
    );
    macro_rules! values {
        ($($f:ident),*) => {
            $(if $f != b.$f {
                item(what, concat!("features.", stringify!($f)), &$f, &b.$f);
            })*
        };
    }
    values!(render_hatch, current_style, crs, current_environment);
}

/// The features of a model with every position, slot and row in them
/// replaced by the name or content of what it stands for.
fn features_by_name(m: &Model) -> Vec<(&'static str, Vec<String>)> {
    // Destructured so that a new field is compared or the build fails.
    let Features {
        hatch_patterns,
        material_hatch,
        instance_hatch,
        render_hatch,
        layer_folders,
        current_style,
        layer_line_styles,
        layer_page_behavior,
        crs,
        material_pbr,
        environments,
        current_environment,
        scene_environment,
        scene_pages,
        snaps,
        procedures,
        procedure_kinds,
    } = by_length(&m.features);
    let material = |i: usize| match m.materials.get(i) {
        Some(x) => material_label(m, x),
        None => format!("no material {i}"),
    };
    let layer = |i: usize| m.layers.get(i).map(|l| layer_label(m, l));
    let hatch = |i: usize| hatch_patterns.get(i).map(|h| h.name.clone());
    let definition = |i: usize| m.definitions.get(i).map(|d| d.name.clone());
    let environment =
        |i: Option<usize>| i.and_then(|i| environments.get(i)).map(|e| e.name.clone());
    let sorted = |mut v: Vec<String>| {
        v.sort();
        v
    };
    fn folder(f: &LayerFolder, layer: &dyn Fn(usize) -> Option<String>) -> String {
        let layers: Vec<_> = f.layers.iter().map(|&i| layer(i)).collect();
        let inner: Vec<_> = f.folders.iter().map(|f| folder(f, layer)).collect();
        format!(
            "{:?} {} {} {layers:?} {inner:?}",
            f.name, f.hidden, f.hidden_on_new_pages
        )
    }
    vec![
        (
            "hatch_patterns",
            hatch_patterns.iter().map(|x| format!("{x:?}")).collect(),
        ),
        (
            "material_hatch",
            sorted(
                material_hatch
                    .iter()
                    .map(|&(x, h)| format!("{} {:?}", material(x), hatch(h)))
                    .collect(),
            ),
        ),
        (
            "instance_hatch",
            sorted(
                instance_hatch
                    .iter()
                    .map(|&(row, h)| {
                        let at = m
                            .instances
                            .get(row)
                            .map(|i| placed_name(m, i.defref, i.transform));
                        format!("{at:?} {:?}", hatch(h))
                    })
                    .collect(),
            ),
        ),
        (
            "layer_folders",
            layer_folders.iter().map(|f| folder(f, &layer)).collect(),
        ),
        (
            "layer_line_styles",
            sorted(
                layer_line_styles
                    .iter()
                    .map(|&(l, s)| format!("{:?} {s}", layer(l)))
                    .collect(),
            ),
        ),
        (
            "layer_page_behavior",
            sorted(
                layer_page_behavior
                    .iter()
                    .map(|&(l, s)| format!("{:?} {s}", layer(l)))
                    .collect(),
            ),
        ),
        (
            "material_pbr",
            sorted(
                material_pbr
                    .iter()
                    .map(|(x, p)| format!("{} {p:?}", material(*x)))
                    .collect(),
            ),
        ),
        (
            "environments",
            environments.iter().map(|x| format!("{x:?}")).collect(),
        ),
        (
            "current_environment",
            vec![format!("{:?}", environment(current_environment))],
        ),
        (
            "scene_environment",
            sorted(
                scene_environment
                    .iter()
                    // A page with no entry saves the property and names
                    // none, as does an entry that says only that.
                    .filter(|(_, p)| !(p.saved && p.environment.is_none()))
                    .map(|(s, p)| {
                        format!(
                            "{s} {} {:?} {} {}",
                            p.saved,
                            environment(p.environment),
                            p.flag_a,
                            p.flag_b
                        )
                    })
                    .collect(),
            ),
        ),
        (
            "scene_pages",
            sorted(scene_pages.iter().map(|x| format!("{x:?}")).collect()),
        ),
        (
            "snaps",
            sorted(
                snaps
                    .iter()
                    .map(|s| {
                        format!(
                            "{:?} {:?} {:?} {:?} {:?} {}",
                            s.definition.and_then(definition),
                            s.position_m.map(k6),
                            s.normal.map(k6),
                            s.third_axis.map(k6),
                            s.x_axis.map(k6),
                            s.kind
                        )
                    })
                    .collect(),
            ),
        ),
        (
            "procedures",
            sorted(
                procedures
                    .iter()
                    .map(|p| {
                        let results: Vec<_> = p
                            .results
                            .iter()
                            .map(|r| {
                                format!(
                                    "{:?} {:?} {} {:?} {:?} {} {} {} {}",
                                    definition(r.definition),
                                    r.transform.map(k6),
                                    r.is_group,
                                    mat_name(m, Some(r.material)),
                                    layer_name(m, r.layer),
                                    r.hidden,
                                    r.casts_shadows,
                                    r.receives_shadows,
                                    r.locked
                                )
                            })
                            .collect();
                        format!(
                            "{:?} {:?} {} {} {:?} {results:?}",
                            definition(p.definition),
                            p.name,
                            p.version,
                            p.flags,
                            p.parameters
                        )
                    })
                    .collect(),
            ),
        ),
        (
            "procedure_kinds",
            procedure_kinds.iter().map(|x| format!("{x:?}")).collect(),
        ),
        ("render_hatch", vec![format!("{render_hatch:?}")]),
        ("current_style", vec![format!("{current_style:?}")]),
        ("crs", vec![format!("{crs:?}")]),
    ]
}

/// The image members of an archive and their sizes, thumbnails and previews
/// left out.
pub fn images(doc: &ArchiveDocument) -> Vec<(String, usize)> {
    let mut out: Vec<_> = doc
        .entry_names()
        .into_iter()
        .filter(|n| {
            let n = n.to_ascii_lowercase();
            (n.ends_with(".png") || n.ends_with(".jpg") || n.ends_with(".jpeg"))
                && !n.contains("thumbnail")
        })
        .map(|n| (n.to_string(), doc.entry(n).map_or(0, <[u8]>::len)))
        .collect();
    out.sort();
    out
}

/// Every entry but the last by application and time, the last by
/// application. With `saved`, first the last entry of each is dropped, the
/// one SketchUp appends among them, and then the last of a list that is
/// longer than the other by one.
fn history(a: &[SaveEntry], b: &[SaveEntry], what: &str, saved: bool) {
    let (mut a, mut b) = (a, b);
    if saved {
        a = &a[..a.len().saturating_sub(1)];
        b = &b[..b.len().saturating_sub(1)];
        if a.len() == b.len() + 1 {
            a = &a[..b.len()];
        } else if b.len() == a.len() + 1 {
            b = &b[..a.len()];
        }
    }
    // The final entry both hold.
    let last = a.len().min(b.len()).saturating_sub(1);
    let entries = |h: &[SaveEntry]| -> Vec<(String, Option<u32>)> {
        h.iter()
            .enumerate()
            .map(|(i, e)| (e.app.clone(), (i != last).then_some(e.time)))
            .collect()
    };
    list(what, "save_history", &entries(a), &entries(b));
}

/// The entries of `a` that `b` lacks, counting repeats.
fn only<T: std::fmt::Debug>(a: &[T], b: &[T]) -> Vec<String> {
    let mut b: Vec<String> = b.iter().map(|x| format!("{x:?}")).collect();
    a.iter()
        .map(|x| format!("{x:?}"))
        .filter(|x| match b.iter().position(|y| y == x) {
            Some(i) => {
                b.swap_remove(i);
                false
            }
            None => true,
        })
        .collect()
}

/// What the checks above do not look at. `archives` holds the images of
/// each file, empty for a file of the stream container.
pub fn everything_else(
    x: &Model,
    y: &Model,
    archives: [Vec<(String, usize)>; 2],
    what: &str,
    saved: bool,
) {
    if rebuilt() {
        for ((name, a), (_, b)) in features_by_name(x).iter().zip(&features_by_name(y)) {
            list(what, &format!("features.{name}"), a, b);
        }
    } else {
        features(&x.features, &y.features, what);
    }
    if x.selected_scene != y.selected_scene {
        report(format!(
            "{what}: selected scene: {:?} vs {:?}",
            x.selected_scene, y.selected_scene
        ));
    }
    // The entries of the option sets: by content.
    let attributes = |m: &Model| -> Vec<Attribute> {
        m.attributes
            .iter()
            .filter(|a| !saved || a.key != "LengthSnapLength")
            .cloned()
            .collect()
    };
    let (ax, ay) = (attributes(x), attributes(y));
    for a in only(&ax, &ay) {
        report(format!("{what}: attributes: only in the first: {a}"));
    }
    for a in only(&ay, &ax) {
        report(format!("{what}: attributes: only in the second: {a}"));
    }
    list(what, "fonts", &x.fonts, &y.fonts);
    if x.container == Container::Archive {
        let [mut a, mut b] = archives;
        for v in [&mut a, &mut b] {
            v.retain(|(name, _)| !saved || name != "watermarks/SketchUp.png");
        }
        for i in only(&a, &b) {
            report(format!("{what}: images: only in the first: {i}"));
        }
        for i in only(&b, &a) {
            report(format!("{what}: images: only in the second: {i}"));
        }
    }
    // Links and a history a rebuild cannot give: what names a layer or a
    // material is compared by what it resolves to above.
    if !rebuilt() {
        list(what, "layer_links", &layer_targets(x), &layer_targets(y));
        let (mx, my) = (material_targets(x), material_targets(y));
        list(what, "material_links", &mx, &my);
        history(&x.save_history, &y.save_history, what, saved);
    }
}

/// What a link points to: an index into its list, and the label there; no
/// label where the list ends before the index.
type Target = (usize, Option<String>);

/// The targets of the layer links, in index order. The slot of a link is a
/// number of the file's own store map and is left out.
fn layer_targets(m: &Model) -> Vec<Target> {
    let label = |i: usize| m.layers.get(i).map(|l| layer_label(m, l));
    let mut targets: Vec<Target> = m.layer_links.iter().map(|&(_, i)| (i, label(i))).collect();
    targets.sort();
    targets
}

/// As [`layer_targets`], of the material links.
fn material_targets(m: &Model) -> Vec<Target> {
    let label = |i: usize| m.materials.get(i).map(|x| material_label(m, x));
    let mut targets: Vec<Target> = m
        .material_links
        .iter()
        .map(|&(_, i)| (i, label(i)))
        .collect();
    targets.sort();
    targets
}

/// Run one group of checks. While listing, a check that cannot go on past a
/// difference ends its group and is listed too.
pub fn group(name: &str, check: impl FnOnce()) {
    if !listing() {
        return check();
    }
    if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(check)) {
        let text = e
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default();
        report(format!("{name}: stopped early: {text}"));
    }
}

/// Every check the `compare` example makes of two models, `archives` as in
/// [`everything_else`]. `saved`: `y` is SketchUp's own save of `x`.
pub fn compare_models(
    x: &Model,
    y: &Model,
    what: &str,
    saved: bool,
    archives: [Vec<(String, usize)>; 2],
) {
    use std::sync::atomic::Ordering::Relaxed;
    let every = x.container == y.container && (x.container == Container::Archive || saved);
    EVERY_SETTING.store(every, Relaxed);
    let both = x.container == Container::Archive && y.container == Container::Archive;
    NO_PREVIEWS.store(both, Relaxed);
    let stream = x.container == Container::Stream;
    group("geometry", || {
        assert_equivalent_geometry(x, y, what, stream)
    });
    group("settings", || {
        assert_equivalent_settings(x, y, what, stream)
    });
    group("curves", || assert_equivalent_curves(x, y, what, stream));
    if x.features_used() != y.features_used() {
        report(format!(
            "{what}: features: {:?} vs {:?}",
            x.features_used(),
            y.features_used()
        ));
    }
    if every {
        group("everything else", || {
            everything_else(x, y, archives, what, saved)
        });
    }
}

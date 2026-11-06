//! Releases other than 2017 that the grammar holds (SKP_FORMAT §14), 3
//! to 2016 and 2018 to 2020: each file reads to the model of its 2017
//! save, persistent ids aside, and a model writes as a file of each such
//! release that verifies and reads back to the same model.
//!
//! The checkpoint sets (`corpus/<release>`) are always read, against
//! `corpus/2017`. With `SKPWRIGHT_YEARS_DIR` naming the directory of
//! same-session saves (`saves/<release>/<name>.skp`, the 2017 baselines
//! in `saves/2017` and `saves/2017b`, and a `v8run` directory of
//! releases 3 to 8 saved beside a 2013 baseline), every file there is
//! read too, against the baseline of its own session. The directory
//! must match `corpus/years-run.sha256` (`tools/years_manifest.py`),
//! which pins the external evidence without committing its bytes: every
//! listed file present with its hash, no other `.skp` under `saves` or
//! `v8run`.
//!
//! `SKPWRIGHT_POST2017_DIR` names a directory with a `2018`, `2019` and
//! `2020` subdirectory of files SketchUp 2027 saved from the `corpus/2017`
//! models of the same names; each is read against that original. It is
//! not pinned. A checkpoint file of a post-2017 feature (layer folders,
//! line styles) has no 2017 original and is read against `box.skp`.
//!
//! What a release cannot hold (§14) is taken out of the newer model
//! before the comparison (`as_held_by`), with what SketchUp leaves out
//! of a file of the release though its layouts could hold it
//! (`as_saved_by`); a model that holds something a release cannot is
//! written to it with a note for each such thing (`downgrade_notes`).

mod common;

use std::path::{Path, PathBuf};

use skpwright::{Container, Diagnostic, Model, Release, StreamDocument};

fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

/// The directory a release's files are kept in: `2016` for 2016, `8`
/// for 8.
fn release_dir(r: Release) -> String {
    if r.number() >= 13 {
        format!("20{}", r.number())
    } else {
        r.number().to_string()
    }
}

/// The releases other than 2017 that the grammar holds: those before
/// 2017 and 2018 to 2020.
fn older() -> Vec<Release> {
    Release::ALL
        .into_iter()
        .filter(|r| r.grammar() && *r != Release::R2017)
        .collect()
}

/// The names a release's checkpoint set holds: the common set, with the
/// models of the features a release adds (`corpus/README.md`).
fn checkpoint_set(r: Release) -> Vec<&'static str> {
    let mut v = CHECKPOINT_SET.to_vec();
    if r >= Release::R2018 {
        v.extend([
            "section-plane.skp",
            "guide-stipple.skp",
            "layer-pagebehavior.skp",
            "page-times.skp",
            "camera-width.skp",
        ]);
    }
    if r >= Release::R2019 {
        v.extend([
            "layer-linestyle.skp",
            "settings-dictionaries.skp",
            "edge-dashes-off.skp",
            "annotation-defaults.skp",
        ]);
    }
    if r >= Release::R2020 {
        v.extend([
            "layer-folder-hidden.skp",
            "layer-folder.skp",
            "layer-folders-nested.skp",
            "layer-folders-two.skp",
        ]);
    }
    v.sort_unstable();
    v
}

/// The directory `SKPWRIGHT_POST2017_DIR` names, holding a `2018`, `2019`
/// and `2020` subdirectory of files SketchUp saved from the `corpus/2017`
/// models of the same names; these sit outside the `years-run` pinning.
fn post2017_dir() -> Option<PathBuf> {
    let d = PathBuf::from(std::env::var_os("SKPWRIGHT_POST2017_DIR")?);
    for r in [Release::R2018, Release::R2019, Release::R2020] {
        assert!(
            d.join(release_dir(r)).is_dir(),
            "SKPWRIGHT_POST2017_DIR: {} has no `{}` directory",
            d.display(),
            release_dir(r)
        );
    }
    Some(d)
}

/// The names every release's checkpoint set holds (`corpus/README.md`).
const CHECKPOINT_SET: [&str; 10] = [
    "annotation-order.skp",
    "box.skp",
    "face-with-hole.skp",
    "geo-located.skp",
    "instance-scaled.skp",
    "layers.skp",
    "long-name.skp",
    "match-photo.skp",
    "render-aa-off.skp",
    "single-line.skp",
];

/// The `.skp` files of a directory, sorted; a directory that cannot be
/// listed is an error, never an empty set.
fn skp_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| {
            e.unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
                .path()
        })
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("skp"))
        .collect();
    v.sort();
    v
}

/// The evidence roots `SKPWRIGHT_YEARS_DIR` names (a list, separated as
/// `PATH` is): each entry is a directory holding `saves` and `v8run`,
/// or one of those two, whose parent is the root. Both directories must
/// exist.
fn session_roots() -> Vec<PathBuf> {
    let Some(var) = std::env::var_os("SKPWRIGHT_YEARS_DIR") else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = Vec::new();
    for d in std::env::split_paths(&var) {
        let inside = d.file_name().is_some_and(|n| n == "saves" || n == "v8run");
        let root = match d.parent() {
            Some(p) if inside => p.to_path_buf(),
            _ => d.clone(),
        };
        for sub in ["saves", "v8run"] {
            assert!(
                root.join(sub).is_dir(),
                "SKPWRIGHT_YEARS_DIR: {} has no `{sub}` directory",
                root.display()
            );
        }
        if !out.contains(&root) {
            out.push(root);
        }
    }
    out
}

/// The directories of same-session saves under the evidence roots.
fn session_dirs(roots: &[PathBuf]) -> Vec<PathBuf> {
    roots
        .iter()
        .flat_map(|r| [r.join("saves"), r.join("v8run")])
        .collect()
}

/// The baselines of a directory of saves, with their release: its 2017
/// saves (`2017`, `2017b`), or, where it holds none, the saves of its
/// newest release (`2013` in a set of releases 3 to 8 and 2013).
fn baselines(dir: &Path) -> (Release, Vec<PathBuf>) {
    let b17: Vec<PathBuf> = ["2017", "2017b"]
        .iter()
        .map(|b| dir.join(b))
        .filter(|b| b.is_dir())
        .collect();
    if !b17.is_empty() {
        return (Release::R2017, b17);
    }
    let r = Release::ALL
        .into_iter()
        .rev()
        .find(|r| dir.join(release_dir(*r)).is_dir())
        .unwrap_or_else(|| panic!("{}: no baseline", dir.display()));
    (r, vec![dir.join(release_dir(r))])
}

/// Every file of an older grammar release with the file of a newer
/// release it was saved beside: the checkpoint sets against
/// `corpus/2017`, and the same-session saves under `SKPWRIGHT_YEARS_DIR`
/// against their baseline.
fn twins() -> Vec<(Release, PathBuf, PathBuf)> {
    let mut sets = vec![(corpus(), Release::R2017, vec![corpus().join("2017")])];
    let roots = session_roots();
    pin_sessions(&roots);
    for dir in session_dirs(&roots) {
        let (base, bases) = baselines(&dir);
        sets.push((dir, base, bases));
    }
    let mut out = Vec::new();
    for (root, base, bases) in sets {
        let checkpoints = root == corpus();
        for r in older()
            .into_iter()
            .filter(|r| *r < base || (checkpoints && *r > base))
        {
            let dir = root.join(release_dir(r));
            // A session holds the releases it saved; the checkpoint sets
            // hold exactly the checkpoint files.
            if !checkpoints && !dir.is_dir() {
                continue;
            }
            let files = skp_files(&dir);
            if checkpoints {
                let names: Vec<_> = files
                    .iter()
                    .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                    .collect();
                assert_eq!(
                    names,
                    checkpoint_set(r),
                    "{} is the checkpoint set",
                    dir.display()
                );
            }
            for p in files {
                let twins: Vec<PathBuf> = bases
                    .iter()
                    .map(|b| b.join(p.file_name().unwrap()))
                    .filter(|t| t.exists())
                    .collect();
                // A checkpoint file of a post-2017 feature has no 2017
                // original; it was made from the box model, which serves
                // as its twin (as in `tests/mutation.rs`).
                let twin = if twins.is_empty() && checkpoints && r > base {
                    corpus().join("2017/box.skp")
                } else {
                    assert!(!twins.is_empty(), "{}: no newer save", p.display());
                    same_session(&p, &twins)
                };
                out.push((r, p, twin));
            }
        }
    }
    // SketchUp saves of the 2017 models for releases 2018 to 2020: the
    // baseline of each is the `corpus/2017` original of the same name.
    if let Some(dir) = post2017_dir() {
        for r in [Release::R2018, Release::R2019, Release::R2020] {
            let files = skp_files(&dir.join(release_dir(r)));
            assert!(!files.is_empty(), "{}: no files", dir.display());
            for p in files {
                // `<name>~.skp` is the backup SketchUp keeps of a file it
                // saved over; it is not a save.
                if p.to_string_lossy().ends_with("~.skp") {
                    continue;
                }
                let twin = corpus().join("2017").join(p.file_name().unwrap());
                assert!(twin.exists(), "{}: no 2017 original", p.display());
                out.push((r, p, twin));
            }
        }
    }
    out
}

/// SHA-256 of `data` (FIPS 180-4), for pinning the external evidence.
fn sha256(data: &[u8]) -> String {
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

/// Every `.skp` (any case of the extension) under the `saves` and
/// `v8run` directories of `root` with its manifest path; symbolic links
/// are neither followed nor listed.
fn manifest_keys(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut stack: Vec<(PathBuf, String)> = ["saves", "v8run"]
        .iter()
        .map(|s| (root.join(s), s.to_string()))
        .collect();
    while let Some((d, key)) = stack.pop() {
        for e in std::fs::read_dir(&d)
            .unwrap_or_else(|e| panic!("{}: {e}", d.display()))
            .flatten()
        {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            let k = format!("{key}/{name}");
            let kind = std::fs::symlink_metadata(&p)
                .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
                .file_type();
            if kind.is_dir() {
                stack.push((p, k));
            } else if kind.is_file() && name.to_ascii_lowercase().ends_with(".skp") {
                out.push((k, p));
            }
        }
    }
    out.sort();
    out
}

/// Checks the evidence roots against `corpus/years-run.sha256` (once per
/// run): every manifest entry must be on disk under each root with its
/// hash, and no `.skp` may be there that the manifest does not list;
/// each failure names the file.
fn pin_sessions(roots: &[PathBuf]) {
    static PINNED: std::sync::Once = std::sync::Once::new();
    PINNED.call_once(|| {
        if roots.is_empty() {
            return;
        }
        let path = corpus().join("years-run.sha256");
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut want = std::collections::BTreeMap::new();
        for line in text.lines() {
            let (h, rel) = line
                .split_once("  ")
                .unwrap_or_else(|| panic!("{}: malformed line {line:?}", path.display()));
            want.insert(rel.to_string(), h.to_string());
        }
        let mut problems = Vec::new();
        for root in roots {
            let keys = manifest_keys(root);
            let present: std::collections::BTreeSet<&String> =
                keys.iter().map(|(k, _)| k).collect();
            for (k, p) in &keys {
                match want.get(k) {
                    None => problems.push(format!("{}: not in the manifest", p.display())),
                    Some(h) => {
                        let data =
                            std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
                        if &sha256(&data) != h {
                            problems
                                .push(format!("{}: hash differs from the manifest", p.display()));
                        }
                    }
                }
            }
            for k in want.keys() {
                if !present.contains(k) {
                    problems.push(format!("{k}: in the manifest, not in {}", root.display()));
                }
            }
        }
        assert!(
            problems.is_empty(),
            "SKPWRIGHT_YEARS_DIR does not match corpus/years-run.sha256:\n{}",
            problems.join("\n")
        );
    });
}

/// Of the 2017 saves of a file's original, the one SketchUp wrote in the
/// same session as the file: the one whose styles carry the file's
/// style identifiers, as a session gives each style it loads a new one;
/// the first when none does.
fn same_session(p: &Path, twins: &[PathBuf]) -> PathBuf {
    let styles = |q: &Path| -> Vec<String> {
        Model::read(q)
            .map(|m| m.styles.iter().map(|s| s.guid.clone()).collect())
            .unwrap_or_default()
    };
    if twins.len() < 2 {
        return twins[0].clone();
    }
    let own = styles(p);
    twins
        .iter()
        .find(|t| styles(t) == own)
        .unwrap_or(&twins[0])
        .clone()
}

fn name(p: &Path) -> String {
    p.strip_prefix(corpus())
        .map(|q| q.display().to_string())
        .unwrap_or_else(|_| p.display().to_string())
}

/// The model of a file the grammar reads whole.
fn read_whole(p: &Path) -> Model {
    let m = Model::read(p).unwrap_or_else(|e| panic!("{}: {e}", name(p)));
    assert!(
        matches!(m.diagnostics.first(), Some(Diagnostic::WholeFile)),
        "{}: not read whole by the grammar: {:?}",
        name(p),
        m.diagnostics
    );
    assert!(m.diagnostics.iter().all(|d| !d.is_desync()), "{}", name(p));
    m
}

/// The display settings with what a release's block has no byte for set
/// to the default document's, as a file of the release reads (§14).
fn rendering_as_held_by(ro: &mut skpwright::RenderingOptions, release: Release) {
    let d = skpwright::RenderingOptions::sketchup_default();
    if release.rendering_len() <= 187 {
        ro.back_edges = d.back_edges;
        ro.background_photo = d.background_photo;
        ro.background_photo_opacity = d.background_photo_opacity;
        ro.foreground_photo = d.foreground_photo;
        ro.foreground_photo_opacity = d.foreground_photo_opacity;
    }
    if release < Release::R2019 {
        ro.dashes = None;
    }
    if release.rendering_len() <= 179 {
        ro.xray_opacity = d.xray_opacity;
    }
    if release < Release::R6 {
        ro.watermarks = d.watermarks;
        ro.model_axes = d.model_axes;
        ro.guides_hidden = d.guides_hidden;
        ro.fog = d.fog;
        ro.fog_color = d.fog_color;
        ro.fog_uses_background = d.fog_uses_background;
        ro.fog_start_m = d.fog_start_m;
        ro.fog_end_m = d.fog_end_m;
    }
    if release < Release::R5 {
        ro.depth_cue = d.depth_cue;
        ro.depth_cue_width = d.depth_cue_width;
        ro.endpoints = d.endpoints;
        ro.endpoints_length = d.endpoints_length;
        ro.locked_color = d.locked_color;
    }
}

/// A camera as a file of `release` holds it: no two-point perspective,
/// 2D zoom or pan before release 6 (§14).
fn camera_as_held_by(c: &mut skpwright::Camera, release: Release) {
    if release.camera_tail_len() < 33 {
        c.two_point_perspective = false;
        c.scale_2d = 1.0;
        c.offset_2d = [0.0; 2];
    }
}

/// The display settings `release` cannot hold that `ro` sets otherwise
/// than the default document.
fn rendering_lost(ro: &skpwright::RenderingOptions, release: Release) -> bool {
    let mut held = ro.clone();
    rendering_as_held_by(&mut held, release);
    held != *ro
}

/// The model with what `release` cannot hold taken out, one release
/// predicate at a time (§14): instance identifiers and classification
/// schemas before 2014, scene thumbnails before 8, and from 7 down what
/// each boundary's layouts lose.
fn as_held_by(mut m: Model, release: Release) -> Model {
    if !release.scene_has_thumbnail() {
        for s in &mut m.scenes {
            s.thumbnail = None;
        }
    }
    for ro in m
        .rendering
        .iter_mut()
        .chain(m.scenes.iter_mut().filter_map(|s| s.rendering.as_mut()))
    {
        rendering_as_held_by(ro, release);
    }
    if !release.instance_has_guid() {
        for p in m.geometry.iter_mut().flat_map(|g| g.placed.iter_mut()) {
            p.guid.clear();
        }
    }
    if !release.has_schema_list() {
        m.classifications.clear();
    }
    if !release.has_option_sets() {
        m.preview = None;
        for a in m
            .dictionaries
            .iter_mut()
            .filter(|a| a.owner == skpwright::Owner::Model)
        {
            a.dictionaries.retain(|d| d.name != "ModelProperties");
        }
        m.dictionaries.retain(|a| !a.dictionaries.is_empty());
    }
    if !release.has_view_watermarks() {
        m.anti_aliased_textures = None;
    }
    if !release.attribute_has_tail() {
        for d in m
            .dictionaries
            .iter_mut()
            .flat_map(|a| a.dictionaries.iter_mut())
        {
            d.flag = 0;
        }
    }
    if !release.definition_has_extra() {
        for d in &mut m.definitions {
            d.behaviour.extra = 0;
        }
    }
    if !release.photo_has_size() {
        for p in m.scenes.iter_mut().filter_map(|s| s.match_photo.as_mut()) {
            (p.width, p.height, p.time) = (0, 0, 0);
        }
    }
    if !release.scene_has_photo() {
        for s in &mut m.scenes {
            s.match_photo = None;
        }
    }
    if !release.has_styles() {
        m.styles.clear();
        m.active_style = None;
        m.watermarks.clear();
        for s in &mut m.scenes {
            s.style = None;
        }
    }
    if !release.dimension_has_font() {
        for d in &mut m.dimensions {
            (d.font, d.aligned, d.arrow, d.text_position) = (None, false, 0, 0);
        }
        for d in &mut m.radial_dimensions {
            (d.font, d.aligned, d.arrow) = (None, false, 0);
        }
    }
    if !release.has_screen_text() {
        if let Some(t) = m.text_defaults.as_mut() {
            (t.screen_font, t.screen_text_color) = (None, [63, 63, 63, 255]);
        }
    }
    if release.font_tail_len() < 15 {
        for f in &mut m.fonts {
            (f.model_height, f.height_m) = (false, skpwright::Font::DEFAULT_HEIGHT_M);
        }
    }
    for c in m
        .camera
        .iter_mut()
        .chain(m.scenes.iter_mut().filter_map(|s| s.camera.as_mut()))
    {
        camera_as_held_by(c, release);
    }
    if !release.instance_has_name() {
        for i in &mut m.instances {
            if let Some(n) = i.name.as_mut() {
                n.clear();
            }
        }
    }
    if !release.drawbase_has_locked() {
        for p in m.geometry.iter_mut().flat_map(|g| g.placed.iter_mut()) {
            p.locked = false;
        }
    }
    if !release.has_attributes() {
        m.dictionaries.clear();
        // The location is a dictionary's (`GeoReference`).
        m.geo_located = false;
        for r in &mut m.geometry {
            for f in &mut r.mesh.faces {
                f.texture = None;
            }
        }
    }
    if !release.definition_has_bits() {
        for d in &mut m.definitions {
            d.behaviour.always_faces_camera = false;
            d.behaviour.shadows_face_sun = false;
        }
    }
    if !release.guide_has_tail() {
        for g in &mut m.guides {
            g.bounds = [-1e30, 1e30];
        }
    }
    if !release.camera_is_object() {
        for c in m
            .camera
            .iter_mut()
            .chain(m.scenes.iter_mut().filter_map(|s| s.camera.as_mut()))
        {
            let d: Vec<f64> = (0..3).map(|k| c.target_m[k] - c.eye_m[k]).collect();
            let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            if n > 0.0 {
                for (t, (e, x)) in c.target_m.iter_mut().zip(c.eye_m.iter().zip(&d)) {
                    *t = e + x / n * 0.0254;
                }
            }
            c.aspect_ratio = 0.0;
        }
    }
    if !release.dib_has_quality() {
        for mat in &mut m.materials {
            if let skpwright::Material::Textured { jpeg_quality, .. } = mat {
                *jpeg_quality = None;
            }
        }
    }
    m
}

/// The model of a file SketchUp saved as `release` from the document
/// `m` is the model of: what the release holds (`as_held_by`), less what
/// SketchUp leaves out of such a file though the layouts could hold it:
/// the dynamic-component dictionaries before release 7 (§14, 6 → 7).
/// For a save of 2018 to 2020, the comparison also drops what SketchUp
/// 2027 changes in every save (`without_2027_additions`,
/// `without_contributor_key`, `previews_held_only`,
/// `stroke_images_held_only`, `definition_flags_only_gain`).
fn as_saved_by(m: Model, release: Release) -> Model {
    let mut m = as_held_by(m, release);
    if release < Release::R7 {
        for a in &mut m.dictionaries {
            a.dictionaries.retain(|d| d.name != "dynamic_attributes");
        }
        m.dictionaries.retain(|a| !a.dictionaries.is_empty());
    }
    // SketchUp writes 0.5 as the x-ray opacity of a file of releases 7 to
    // 2016 where its 2017 save of the same document holds 0.65 (§14); a
    // release before 7 has no byte, and reads as the default 0.65.
    if release >= Release::R7 && release < Release::R2017 {
        for ro in m
            .rendering
            .iter_mut()
            .chain(m.scenes.iter_mut().filter_map(|s| s.rendering.as_mut()))
        {
            ro.xray_opacity = 0.5;
        }
    }
    // SketchUp writes no scene's hidden layers into a file of release 3
    // (§14, 3 → 4: `two-scenes.skp`, whose first scene hides a layer in
    // release 4 and none in 3).
    if release < Release::R4 {
        for s in &mut m.scenes {
            s.hidden_layers.clear();
        }
    }
    // SketchUp writes a camera's aspect ratio as 0 into a file of a
    // release before 6 (§14, 5 → 6).
    if release < Release::R6 {
        for c in m
            .camera
            .iter_mut()
            .chain(m.scenes.iter_mut().filter_map(|s| s.camera.as_mut()))
        {
            c.aspect_ratio = 0.0;
        }
    }
    m
}

/// The model of a file SketchUp 2027 saved for a release after 2017,
/// less what it adds to every such save and the 2017 original has no
/// counterpart of: the `SU_DefinitionSet` and `SU_InstanceSet`
/// dictionaries and the `IsLive` entry of the model's properties, as in
/// its 2026 conversion.
fn without_2027_additions(mut m: Model) -> Model {
    for a in &mut m.dictionaries {
        a.dictionaries
            .retain(|d| !(d.name.starts_with("SU_") && d.name.ends_with("Set")));
        for d in a
            .dictionaries
            .iter_mut()
            .filter(|d| d.name == "ModelProperties")
        {
            d.entries.retain(|(k, _)| k != "IsLive");
        }
    }
    m.dictionaries.retain(|a| !a.dictionaries.is_empty());
    m
}

/// The model without the contributor key of its `GSU_ContributorsInfo`
/// dictionary: SketchUp 2027 sets it to the key of the installation that
/// saves, so a save differs from the original in it alone.
fn without_contributor_key(mut m: Model) -> Model {
    for x in &mut m.dictionaries {
        for d in x
            .dictionaries
            .iter_mut()
            .filter(|d| d.name == "GSU_ContributorsInfo")
        {
            d.entries.retain(|(k, _)| k != "LastModifiedByKey");
        }
    }
    m
}

/// The model with the images of every style's strokes reduced to their
/// count: SketchUp 2027 writes the built-in sketchy styles with its own
/// stroke images (one image per length, repeated for each variant) where
/// the original holds the 2017 set, though the parameters are the same
/// (`style-sketchy.skp`, `[Marker Thin]`).
fn stroke_images_held_only(mut m: Model) -> Model {
    for st in &mut m.styles {
        if let Some(sk) = &mut st.strokes {
            for i in &mut sk.images {
                *i = vec![0];
            }
        }
    }
    m
}

/// SketchUp 2027 recomputes the undecoded definition flag (§7.1,
/// `0x1582`) when it saves: it stays set on every definition that has it
/// set in the original and is set on more (`house.skp`: 26 of 48 set in
/// the original, 41 in the 2018, 2019 and 2020 saves). The flags are
/// checked to only gain, then set on both sides.
fn definition_flags_only_gain(twin: &mut Model, new: &mut Model, what: &str) {
    for d in &twin.definitions {
        if d.flag {
            let n = new.definitions.iter().find(|e| e.name == d.name);
            assert!(n.is_some_and(|e| e.flag), "{what}: flag of {:?}", d.name);
        }
    }
    for d in twin.definitions.iter_mut().chain(&mut new.definitions) {
        d.flag = true;
    }
}

/// The model with every preview image reduced to whether it is held:
/// SketchUp 2027 renders them anew when it saves, so their bytes differ
/// from the original's though the model they show is the same.
fn previews_held_only(mut m: Model) -> Model {
    let mark = |b: &mut Option<Vec<u8>>| {
        if let Some(b) = b {
            *b = vec![0];
        }
    };
    mark(&mut m.thumbnail);
    mark(&mut m.preview);
    for d in &mut m.definitions {
        mark(&mut d.thumbnail);
    }
    for s in &mut m.scenes {
        mark(&mut s.thumbnail);
    }
    m
}

/// The notes a model written as `release` must carry: one for each
/// thing the model holds that the release cannot (§14).
fn downgrade_notes(m: &Model, release: Release) -> Vec<&'static str> {
    let mut v = Vec::new();
    let guids = m
        .geometry
        .iter()
        .flat_map(|g| &g.placed)
        .any(|p| !p.guid.is_empty());
    if guids && !release.instance_has_guid() {
        v.push("instance identifiers are not stored");
    }
    if !m.classifications.is_empty() && !release.has_schema_list() {
        v.push("classification schemas are not stored");
    }
    if !release.has_option_sets() {
        if m.preview.is_some() {
            v.push("the document preview image is not stored");
        }
        if m.dictionaries
            .iter()
            .filter(|a| a.owner == skpwright::Owner::Model)
            .flat_map(|a| &a.dictionaries)
            .any(|d| d.name == "ModelProperties")
        {
            v.push("the ModelProperties dictionary is not stored");
        }
    }
    if !release.has_view_watermarks() && m.anti_aliased_textures == Some(false) {
        v.push("the anti-aliased textures setting is not stored");
    }
    if release.has_attributes()
        && !release.attribute_has_tail()
        && m.dictionaries
            .iter()
            .flat_map(|a| &a.dictionaries)
            .any(|d| d.flag != 0)
    {
        v.push("dictionary flags are not stored");
    }
    if !release.definition_has_extra() && m.definitions.iter().any(|d| d.behaviour.extra != 0) {
        v.push("the behaviour word after a definition's bits is not stored");
    }
    if !release.definition_has_bits()
        && m.definitions
            .iter()
            .any(|d| d.behaviour.always_faces_camera || d.behaviour.shadows_face_sun)
    {
        v.push("the behaviour bits of definitions");
    }
    if !release.guide_has_tail() && m.guides.iter().any(|g| g.bounds != [-1e30, 1e30]) {
        v.push("guide-line bounds are not stored");
    }
    let far = m
        .camera
        .iter()
        .chain(m.scenes.iter().filter_map(|s| s.camera.as_ref()))
        .any(|c| {
            let d = (0..3)
                .map(|k| (c.target_m[k] - c.eye_m[k]).powi(2))
                .sum::<f64>()
                .sqrt();
            d > 0.0 && (d - 0.0254).abs() > 1e-7
        });
    if far && !release.camera_is_object() {
        v.push("the distance from a camera to its target is not stored");
    }
    if m.selected_scene.is_some() && !release.has_selected_scene() {
        v.push("the selected scene is not stored");
    }
    if !release.photo_has_size()
        && release.scene_has_photo()
        && m.scenes
            .iter()
            .filter_map(|s| s.match_photo.as_ref())
            .any(|p| p.width != 0 || p.height != 0 || p.time != 0)
    {
        v.push("matched-photo sizes and times are not stored");
    }
    if !release.has_attributes() {
        if m.dictionaries
            .iter()
            .flat_map(|a| a.dictionaries.iter().map(move |d| (a.owner, d)))
            .any(|(o, d)| o != skpwright::Owner::Model || d.name != "ModelProperties")
        {
            v.push("attribute dictionaries are not stored");
        }
        if m.geometry
            .iter()
            .flat_map(|r| &r.mesh.faces)
            .any(|f| f.texture.is_some())
        {
            v.push("texture placements are not stored");
        }
    }
    let named = m
        .instances
        .iter()
        .any(|i| i.pid != 0 && i.name.as_ref().is_some_and(|n| !n.is_empty()));
    if named && !release.instance_has_name() {
        v.push("instance names are not stored");
    }
    let locked = m.geometry.iter().flat_map(|g| &g.placed).any(|p| p.locked);
    if locked && !release.drawbase_has_locked() {
        v.push("locks are not stored");
    }
    if m.scenes.iter().any(|s| s.match_photo.is_some()) && !release.scene_has_photo() {
        v.push("matched photos are not stored");
    }
    if !m.styles.is_empty() && !release.has_styles() {
        v.push("styles are not stored");
    }
    let dimension_style = m
        .dimensions
        .iter()
        .any(|d| d.font.is_some() || d.aligned || d.arrow != 0 || d.text_position != 0)
        || m.radial_dimensions
            .iter()
            .any(|d| d.font.is_some() || d.aligned || d.arrow != 0);
    if dimension_style && !release.dimension_has_font() {
        v.push("dimension fonts, alignment, arrows and text positions are not stored");
    }
    let screen_text = m.text_defaults.as_ref().is_some_and(|t| {
        t.screen_font.is_some() || ![[0; 4], [63, 63, 63, 255]].contains(&t.screen_text_color)
    });
    if screen_text && !release.has_screen_text() {
        v.push("the screen-text font and colour are not stored");
    }
    if release.font_tail_len() < 15
        && m.fonts.iter().any(|f| {
            f.model_height || ![0.0, skpwright::Font::DEFAULT_HEIGHT_M].contains(&f.height_m)
        })
    {
        v.push("font heights are not stored");
    }
    let mut cams = m
        .camera
        .iter()
        .chain(m.scenes.iter().filter_map(|s| s.camera.as_ref()));
    if release.camera_tail_len() < 33
        && cams.any(|c| c.two_point_perspective || c.scale_2d != 1.0 || c.offset_2d != [0.0; 2])
    {
        v.push("two-point perspective and the 2D zoom and pan are not stored");
    }
    if !release.dib_has_quality()
        && m.materials.iter().any(|x| {
            matches!(
                x,
                skpwright::Material::Textured {
                    jpeg_quality: Some(_),
                    ..
                }
            )
        })
    {
        v.push("JPEG qualities are not stored");
    }
    if m.scenes.iter().any(|s| s.thumbnail.is_some()) && !release.scene_has_thumbnail() {
        v.push("scene thumbnails are not stored");
    }
    if m.rendering
        .iter()
        .chain(m.scenes.iter().filter_map(|s| s.rendering.as_ref()))
        .any(|ro| rendering_lost(ro, release))
    {
        v.push("display settings are not stored");
    }
    v
}

fn assert_notes(notes: &[String], expected: &[&str], what: &str) {
    assert_eq!(notes.len(), expected.len(), "{what}: notes {notes:?}");
    for e in expected {
        assert!(
            notes.iter().any(|n| n.starts_with(e)),
            "{what}: no note \"{e}\" in {notes:?}"
        );
    }
}

fn assert_equivalent(a: &Model, b: &Model, what: &str) {
    common::assert_equivalent_geometry(a, b, what, true);
    common::assert_equivalent_settings(a, b, what, true);
    common::assert_equivalent_curves(a, b, what, true);
}

/// The ids a file of a release without persistent ids gives its
/// entities: unique within the file, never 0 (§14).
fn assert_slot_ids(m: &Model, what: &str) {
    let mut ids = Vec::new();
    for r in &m.geometry {
        ids.extend(r.mesh.vertex_pids.iter().copied());
        ids.extend(r.mesh.edges.iter().map(|e| e.pid));
        ids.extend(r.mesh.faces.iter().map(|f| f.pid));
        ids.extend(r.placed.iter().map(|p| p.pid));
    }
    assert!(!ids.is_empty(), "{what}: no entity");
    assert!(
        ids.iter().all(|&i| i != 0),
        "{what}: an entity without an id"
    );
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), n, "{what}: an id names two entities");

    // What refers to an entity by id names one the model holds: a
    // scene's hidden entities, annotation anchors, a radial dimension's
    // edge.
    for r in &m.geometry {
        ids.extend(r.sections.iter().map(|s| s.pid));
        ids.extend(r.curves.iter().map(|c| c.pid));
        ids.extend(r.guide_points.iter().map(|g| g.pid));
        ids.extend(r.polylines.iter().map(|p| p.pid));
        ids.extend(r.images.iter().map(|i| i.pid));
    }
    ids.extend(m.texts.iter().map(|t| t.pid));
    ids.extend(m.dimensions.iter().map(|d| d.pid));
    ids.extend(m.radial_dimensions.iter().map(|d| d.pid));
    ids.extend(m.guides.iter().map(|g| g.pid));
    let ids: std::collections::HashSet<u32> = ids.into_iter().collect();
    let mut refs: Vec<u32> = m
        .scenes
        .iter()
        .flat_map(|s| s.hidden_entities.iter().copied())
        .collect();
    refs.extend(m.texts.iter().filter_map(|t| t.anchor.entity));
    refs.extend(
        m.dimensions
            .iter()
            .flat_map(|d| [d.start.entity, d.end.entity])
            .flatten(),
    );
    refs.extend(m.radial_dimensions.iter().filter_map(|d| d.edge));
    for id in refs {
        assert!(
            ids.contains(&id),
            "{what}: a reference to id {id}, which no entity has"
        );
    }
}

/// Every file of an older release reads whole, to the model of its 2017
/// save: the same geometry, scene, materials, layers, settings, styles,
/// scenes, annotations and curves; only the ids differ.
#[test]
fn every_older_file_reads_as_its_2017_save() {
    let twins = twins();
    let floor = CHECKPOINT_SET.len() * older().len();
    assert!(twins.len() >= floor, "{} files, not {floor}", twins.len());
    for (r, p, twin) in &twins {
        let what = name(p);
        let a = read_whole(p);
        assert_eq!(Release::of_version(&a.version), Some(*r), "{what}");
        assert_eq!(a.container, Container::Stream, "{what}");
        assert_slot_ids(&a, &what);
        if !r.instance_has_guid() {
            assert!(
                a.geometry
                    .iter()
                    .flat_map(|g| &g.placed)
                    .all(|p| p.guid.is_empty()),
                "{what}: an instance identifier in a release without them"
            );
            assert!(a.instances.iter().all(|i| i.guid.is_empty()), "{what}");
        }
        if !r.has_schema_list() {
            assert!(a.classifications.is_empty(), "{what}");
        }
        let b = read_whole(twin);
        assert!(
            Release::of_version(&b.version).is_some_and(|t| t != *r),
            "{what}"
        );
        // A model of a post-2017 feature has no 2017 original; its twin is
        // the box it was made from (`twins`), so the layers it adds are
        // taken out of it before the comparison.
        let a = if twin.file_name() != p.file_name() {
            let mut a = a;
            a.layers
                .retain(|l| b.layers.iter().any(|t| t.name == l.name));
            if b.guides.is_empty() {
                a.guides.clear();
            }
            if b.scenes.is_empty() {
                a.scenes.clear();
            }
            // ... and the dictionaries, annotation defaults and dashes
            // switch it sets on the box's settings.
            a.dictionaries
                .retain(|x| b.dictionaries.iter().any(|y| y.owner == x.owner));
            if let (Some(t), Some(u)) = (a.text_defaults.as_mut(), b.text_defaults.as_ref()) {
                t.leader = u.leader;
            }
            if let (Some(d), Some(e)) =
                (a.dimension_defaults.as_mut(), b.dimension_defaults.as_ref())
            {
                d.radius_prefix = e.radius_prefix;
                d.hide_foreshortened = e.hide_foreshortened;
                d.hide_small = e.hide_small;
            }
            if let Some(r) = a.rendering.as_mut() {
                r.dashes = None;
            }
            a
        } else {
            a
        };
        let (b, a) = if *r > Release::R2017 {
            let mut b = previews_held_only(stroke_images_held_only(without_contributor_key(
                as_saved_by(b, *r),
            )));
            let mut a = previews_held_only(stroke_images_held_only(without_contributor_key(
                without_2027_additions(a),
            )));
            definition_flags_only_gain(&mut b, &mut a, &what);
            (b, a)
        } else {
            (as_saved_by(b, *r), a)
        };
        assert_equivalent(&b, &a, &what);
    }
    eprintln!("{} files read as their 2017 saves", twins.len());
}

/// A file of an older release written from the model it was read to
/// verifies, is of that release, and reads back to the same model; one
/// written as 2017 reads back to it too. Where the 2017 writer
/// reproduces the 2017 save byte for byte, the older release's writer
/// must reproduce its file.
#[test]
fn every_older_file_writes_back_as_its_release() {
    let env = skpwright::WriteEnv {
        unix_time: 1_500_000_000,
        seed: 7,
    };
    let (mut n, mut reproduced) = (0, 0);
    for (r, p, twin) in twins() {
        let what = name(&p);
        let a = read_whole(&p);
        for target in [r, Release::R2017] {
            let what = format!("{what} as {}", target.number());
            let doc = StreamDocument::from_model_with(&a, target, env)
                .unwrap_or_else(|e| panic!("{what}: {e}"));
            doc.verify().unwrap_or_else(|e| panic!("{what}: {e}"));
            if target < r {
                // What 2018 to 2020 add, a 2017 file leaves out (§14).
                for n in doc.notes() {
                    assert!(
                        ["layer folders", "layer line styles", "guide dash patterns"]
                            .iter()
                            .any(|k| n.starts_with(k))
                            || n.ends_with("dashes are written as the default document's")
                            || n.contains("dictionary sets of lists or settings"),
                        "{what}: note {n:?}"
                    );
                }
            } else {
                assert_eq!(doc.notes(), Vec::<String>::new(), "{what}: notes");
            }
            let bytes = doc.write();
            let b = Model::parse(&bytes).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert!(
                matches!(b.diagnostics.first(), Some(Diagnostic::WholeFile)),
                "{what}: {:?}",
                b.diagnostics
            );
            assert_eq!(b.version, target.version_string(), "{what}");
            // Written to a release that holds instance identifiers, a
            // model without them gets new ones. The dictionaries of line
            // styles and layer folders stay out of an earlier release.
            let mut a = a.clone();
            if target < r {
                a.dictionaries.retain(|x| {
                    !matches!(
                        x.owner,
                        skpwright::Owner::LineStyles
                            | skpwright::Owner::LineStyle(_)
                            | skpwright::Owner::LayerFolder(_)
                    )
                });
            }
            assert_equivalent(&a, &as_held_by(b, r), &what);
        }
        let d17 = std::fs::read(&twin).unwrap();
        let m17 = Model::parse(&d17).unwrap();
        let base = m17.release().unwrap();
        let same17 = StreamDocument::from_model_with(&m17, base, env)
            .map(|doc| doc.write() == d17)
            .unwrap_or(false);
        if same17 {
            let d = std::fs::read(&p).unwrap();
            let doc = StreamDocument::from_model_with(&a, r, env).unwrap();
            assert!(doc.write() == d, "{what}: not reproduced byte for byte");
            reproduced += 1;
        }
        n += 1;
    }
    eprintln!("{n} files written back, {reproduced} reproduced byte for byte");
}

/// Every 2017 corpus model writes as a file of each older release the
/// grammar holds: the file verifies, names its release and reads back
/// to the model.
#[test]
fn every_2017_model_writes_as_each_older_release() {
    let env = skpwright::WriteEnv {
        unix_time: 1_500_000_000,
        seed: 11,
    };
    let mut files = skp_files(&corpus().join("2017"));
    files.push(corpus().join("third-party/theater-2017.skp"));
    assert!(files.len() >= 90, "{} files", files.len());
    let mut noted = 0;
    let mut seen = std::collections::HashSet::new();
    for p in &files {
        let a = Model::read(p).unwrap_or_else(|e| panic!("{}: {e}", name(p)));
        for r in older() {
            let what = format!("{} as {}", name(p), r.number());
            let doc = StreamDocument::from_model_with(&a, r, env)
                .unwrap_or_else(|e| panic!("{what}: {e}"));
            doc.verify().unwrap_or_else(|e| panic!("{what}: {e}"));
            let expected = downgrade_notes(&a, r);
            noted += expected.len();
            seen.extend(expected.iter().copied());
            assert_notes(doc.notes(), &expected, &what);
            let b = Model::parse(&doc.write()).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert!(
                matches!(b.diagnostics.first(), Some(Diagnostic::WholeFile)),
                "{what}: {:?}",
                b.diagnostics
            );
            assert_eq!(Release::of_version(&b.version), Some(r), "{what}");
            assert_equivalent(&as_held_by(a.clone(), r), &b, &what);
        }
    }
    assert!(
        noted >= files.len(),
        "{noted} notes expected over {} models",
        files.len()
    );
    for what in [
        "instance identifiers are not stored",
        "the behaviour bits of definitions",
        "the distance from a camera to its target is not stored",
        "the selected scene is not stored",
        "display settings are not stored",
    ] {
        assert!(seen.contains(what), "no corpus model is noted \"{what}\"");
    }
}

/// The in-place setters of a file without persistent ids address its
/// entities by the ids the model gives them.
#[test]
fn an_older_file_is_edited_by_its_model_ids() {
    for r in older() {
        let p = corpus().join(release_dir(r)).join("box.skp");
        let d = std::fs::read(&p).unwrap();
        let m = read_whole(&p);
        let root = m.geometry.iter().find(|g| g.def_index.is_none()).unwrap();
        let (i, &pid) = root
            .mesh
            .vertex_pids
            .iter()
            .enumerate()
            .find(|(_, &pid)| pid != 0)
            .unwrap();
        let before = root.mesh.vertices[i];
        let moved = [before[0] + 0.25, before[1], before[2]];
        let mut doc = StreamDocument::open(&d).unwrap();
        doc.set_vertex(pid, moved)
            .unwrap_or_else(|e| panic!("{}: {e}", name(&p)));
        doc.verify().unwrap();
        let b = Model::parse(&doc.write()).unwrap();
        let root_b = b.geometry.iter().find(|g| g.def_index.is_none()).unwrap();
        let at = root_b
            .mesh
            .vertex_pids
            .iter()
            .position(|&x| x == pid)
            .unwrap();
        assert!(
            common::close3(root_b.mesh.vertices[at], moved, 1e-9),
            "{}: vertex not moved",
            name(&p)
        );
    }
}

/// A guide line with bounds is written to release 3 unbounded, and the
/// note says so; a release that holds them keeps them.
#[test]
fn a_bounded_guide_is_noted_before_release_4() {
    let mut m = Model::read(corpus().join("2017/guide.skp")).unwrap();
    assert!(!m.guides.is_empty());
    m.guides[0].bounds = [0.0, 10.0];
    let (bytes, notes) = m.to_release(Release::R3).unwrap();
    assert!(
        notes
            .iter()
            .any(|n| n.starts_with("guide-line bounds are not stored")),
        "{notes:?}"
    );
    let b = Model::parse(&bytes).unwrap();
    assert_eq!(b.guides[0].bounds, [-1e30, 1e30]);
    let (bytes, notes) = m.to_release(Release::R4).unwrap();
    assert!(notes.iter().all(|n| !n.contains("guide-line")), "{notes:?}");
    assert_eq!(Model::parse(&bytes).unwrap().guides[0].bounds, [0.0, 10.0]);
}

/// A camera whose target is its eye has no direction: it reads back
/// as it was written, not displaced, and nothing is noted.
#[test]
fn a_camera_at_its_target_survives_release_3() {
    let mut m = Model::read(corpus().join("2017/box.skp")).unwrap();
    let c = m.camera.as_mut().unwrap();
    c.target_m = c.eye_m;
    let eye = c.eye_m;
    let (bytes, notes) = m.to_release(Release::R3).unwrap();
    assert!(
        notes.iter().all(|n| !n.contains("distance from a camera")),
        "{notes:?}"
    );
    let b = Model::parse(&bytes).unwrap();
    let c = b.camera.unwrap();
    for (t, e) in c.target_m.iter().zip(eye) {
        assert!((t - e).abs() < 1e-9, "{:?}", c.target_m);
    }
}

/// A model with nothing in it loses nothing, ids included.
#[test]
fn an_empty_model_is_written_to_every_older_release_without_notes() {
    let none = Model::default();
    for r in older() {
        let (_, notes) = none.to_release(r).unwrap();
        assert!(notes.is_empty(), "{}: {notes:?}", r.number());
    }
}

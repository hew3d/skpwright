//! The settings of a stream file that the grammar refuses, so that the
//! fallback reads it (SKP_FORMAT §14.4). Every file is a corpus file, or a
//! written one, with bytes after its last record, which the grammar refuses
//! and the fallback passes over.
//!
//! The fallback is held to the grammar, not to values recorded from itself:
//! over every corpus file of the stream container, and over files written for
//! every stream release, its display settings, shadow settings, document
//! camera and scenes equal the grammar's. A value it cannot read is absent,
//! never different, and `EXEMPT` names the file, the value and the reason.
//!
//! The written files hold what no corpus file of these releases does: shadows
//! shown, in the document or in a scene, and a scene whose display settings
//! and shadows are not the document's.
//!
//! A release 3 file holds the camera in place, with no class name to find it
//! by. The fallback gives it all the same, and reports it unread only where
//! it cannot decode one.

#![cfg(feature = "unstable")]

use std::path::PathBuf;

use skpwright::unstable::raw::{RawModel, Scene};
use skpwright::{Diagnostic, Model, ReadOptions, Release, WriteEnv, WriteOptions};

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The `.skp` files of a corpus directory, by name.
fn files(release: &str) -> Vec<(String, Vec<u8>)> {
    let dir = manifest().join("../../corpus").join(release);
    let mut out: Vec<(String, Vec<u8>)> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{release}: {e}"))
        .map(|e| e.expect("a directory entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "skp"))
        .map(|p| {
            let name = p.file_name().expect("a name").to_string_lossy();
            let bytes = std::fs::read(&p).expect("reading");
            (format!("{release}/{name}"), bytes)
        })
        .collect();
    out.sort();
    assert!(!out.is_empty(), "{release}: no files");
    out
}

/// Read `bytes` by the fallback.
fn forced(name: &str, mut bytes: Vec<u8>) -> RawModel {
    bytes.extend([0; 2048]);
    let m = RawModel::parse(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(
        m.diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::WholeFileRefused { .. })),
        "{name}: the grammar did not refuse the file: {:?}",
        m.diagnostics
    );
    m
}

/// Whether a diagnostic says the value of `field` (a [`Mismatch::field`]) is
/// unread: its name ends in `Unread` and names the kind of value. The markers
/// of the path a file was read by (`WholeFileRefused`, `ContinuousWalk`,
/// `ContinuousFallback`) say nothing of a value.
fn says_unread(m: &RawModel, field: &str) -> bool {
    let word = [
        ("display settings", "displaysettings"),
        ("shadows", "shadow"),
        ("camera", "camera"),
    ]
    .into_iter()
    .find(|(end, _)| field.ends_with(end))
    .map_or("scene", |(_, word)| word);
    m.diagnostics.iter().any(|d| {
        let text = format!("{d:?}");
        let name: String = text
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_lowercase();
        name.ends_with("unread") && name.contains(word)
    })
}

/// The corpus directories of the stream container.
const RELEASES: [&str; 14] = [
    "3", "4", "5", "6", "7", "8", "2013", "2014", "2015", "2016", "2017", "2018", "2019", "2020",
];

/// The files of releases 3 to 2016, and of all of `RELEASES`, that the corpus
/// holds at least.
const FILES_TO_2016: usize = 101;
const FILES: usize = 254;

/// The stream releases, as `RELEASES` names them.
const WRITTEN: [(&str, Release); 14] = [
    ("3", Release::R3),
    ("4", Release::R4),
    ("5", Release::R5),
    ("6", Release::R6),
    ("7", Release::R7),
    ("8", Release::R8),
    ("2013", Release::R2013),
    ("2014", Release::R2014),
    ("2015", Release::R2015),
    ("2016", Release::R2016),
    ("2017", Release::R2017),
    ("2018", Release::R2018),
    ("2019", Release::R2019),
    ("2020", Release::R2020),
];

/// The names of the written files start with this.
const WRITTEN_NAME: &str = "written-";

/// The values the fallback cannot read, by release, file name, field and
/// reason. The field is one a mismatch names: `display settings`, `shadows`,
/// `camera`, or of a scene `scene "name"` (the whole scene),
/// `scene "name" camera`, `scene "name" display settings` or
/// `scene "name" shadows`. Such a value may be absent from the fallback where
/// the grammar has it, given a diagnostic that says it is unread. A value
/// that differs is never excused.
const EXEMPT: &[(&str, &str, &str, &str)] = &[];

/// One value the fallback gives differently from the grammar.
struct Mismatch {
    field: String,
    /// The fallback has no value at all.
    absent: bool,
    detail: String,
}

/// The fields of a value's pretty `Debug` text, each with its own lines.
fn fields(value: &impl std::fmt::Debug) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in format!("{value:#?}").lines() {
        let top = line
            .strip_prefix("    ")
            .filter(|l| l.starts_with(|c: char| c.is_alphabetic()))
            .and_then(|l| l.split_once(':'));
        if let Some((name, _)) = top {
            out.push((name.to_string(), line.trim().to_string()));
        } else if let Some((_, text)) = out.last_mut() {
            if line.starts_with("     ") || line.starts_with("    ]") {
                text.push_str(line.trim());
            }
        }
    }
    out
}

/// Add a mismatch of `field` where the two values differ.
fn compare<T: PartialEq + std::fmt::Debug>(
    out: &mut Vec<Mismatch>,
    field: String,
    fallback: Option<&T>,
    grammar: Option<&T>,
) {
    let detail = match (fallback, grammar) {
        (f, g) if f == g => return,
        (None, Some(_)) => "absent from the fallback".to_string(),
        (Some(_), None) => "given by the fallback alone".to_string(),
        (Some(f), Some(g)) => {
            let grammar = fields(g);
            let differ: Vec<String> = fields(f)
                .into_iter()
                .zip(grammar)
                .filter(|(a, b)| a != b)
                .map(|((name, _), _)| name)
                .collect();
            format!("differs in {}", differ.join(", "))
        }
        (None, None) => return,
    };
    out.push(Mismatch {
        field,
        absent: fallback.is_none(),
        detail,
    });
}

/// Add a mismatch of `field` where the two values differ, or are equal but
/// for the inches `twins` shows, which equality passes over and a write
/// stores.
fn compare_inches<T: PartialEq + std::fmt::Debug>(
    out: &mut Vec<Mismatch>,
    field: String,
    fallback: Option<&T>,
    grammar: Option<&T>,
    twins: impl Fn(&T) -> String,
) {
    let before = out.len();
    compare(out, field.clone(), fallback, grammar);
    let (Some(f), Some(g)) = (fallback, grammar) else {
        return;
    };
    // The view direction of a release 3 camera is left to the writer.
    let (f, g) = (twins(f), twins(g));
    if out.len() == before && f != g && !g.contains("Direction { held: Some") {
        out.push(Mismatch {
            field,
            absent: false,
            detail: format!("inches differ: {f}, grammar {g}"),
        });
    }
}

/// The display settings, shadow settings, document camera and scenes of the
/// fallback's read that are not the grammar's. Scenes are matched by name,
/// and scenes of one name in their order.
fn settings_differences(f: &RawModel, g: &RawModel) -> Vec<Mismatch> {
    let mut out = Vec::new();
    compare_inches(
        &mut out,
        "display settings".into(),
        f.rendering.as_ref(),
        g.rendering.as_ref(),
        |r| format!("{:?}", r.fog_twins),
    );
    compare(
        &mut out,
        "shadows".into(),
        f.shadows.as_ref(),
        g.shadows.as_ref(),
    );
    compare_inches(
        &mut out,
        "camera".into(),
        f.camera.as_ref(),
        g.camera.as_ref(),
        |c| format!("{:?}", c.twins),
    );
    let mut all_display_settings = f.rendering.is_some();
    let mut unmatched: Vec<_> = f.scenes.iter().collect();
    for of_grammar in &g.scenes {
        let name = &of_grammar.name;
        let Some(at) = unmatched.iter().position(|s| &s.name == name) else {
            all_display_settings &= of_grammar.rendering.is_none();
            out.push(Mismatch {
                field: format!("scene {name:?}"),
                absent: true,
                detail: "absent from the fallback".into(),
            });
            continue;
        };
        let scene = unmatched.remove(at);
        all_display_settings &= scene.rendering.is_some() || of_grammar.rendering.is_none();
        compare_inches(
            &mut out,
            format!("scene {name:?} camera"),
            scene.camera.as_ref(),
            of_grammar.camera.as_ref(),
            |c| format!("{:?}", c.twins),
        );
        compare_inches(
            &mut out,
            format!("scene {name:?} display settings"),
            scene.rendering.as_ref(),
            of_grammar.rendering.as_ref(),
            |r| format!("{:?}", r.fog_twins),
        );
        compare(
            &mut out,
            format!("scene {name:?} shadows"),
            scene.shadows.as_ref(),
            of_grammar.shadows.as_ref(),
        );
    }
    for scene in unmatched {
        out.push(Mismatch {
            field: format!("scene {:?}", scene.name),
            absent: false,
            detail: "given by the fallback alone".into(),
        });
    }
    // With a display setting absent, the diagnostic is the one to give.
    if all_display_settings && says_unread(f, "display settings") {
        out.push(Mismatch {
            field: "diagnostic".into(),
            absent: false,
            detail: format!(
                "display settings are read and reported unread: {:?}",
                f.diagnostics
            ),
        });
    }
    out
}

/// The differences found over a set of files, and the `EXEMPT` rows used.
#[derive(Default)]
struct Found {
    wrong: Vec<String>,
    used: [bool; EXEMPT.len()],
    files: usize,
    scenes: usize,
}

impl Found {
    /// Hold the fallback's read of `bytes`, the file `release/name`, to the
    /// grammar's.
    fn hold(&mut self, path: &str, bytes: Vec<u8>) {
        self.files += 1;
        let g = RawModel::parse(&bytes).unwrap_or_else(|e| panic!("{path}: {e}"));
        if g.diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::WholeFileRefused { .. }))
        {
            self.wrong
                .push(format!("{path}: the grammar refuses the file as it is"));
            return;
        }
        self.scenes += g.scenes.len();
        let f = forced(path, bytes);
        for m in settings_differences(&f, &g) {
            let exempt = EXEMPT
                .iter()
                .position(|(r, n, field, _)| path == format!("{r}/{n}") && *field == m.field);
            match exempt {
                Some(k) if m.absent && says_unread(&f, &m.field) => self.used[k] = true,
                _ => self
                    .wrong
                    .push(format!("{path}: {}: {}", m.field, m.detail)),
            }
        }
    }

    /// Fail on any difference, and on a row of `EXEMPT` for the written
    /// files (`written`) or the corpus that excused nothing.
    fn finish(mut self, written: bool) {
        for ((release, name, field, reason), used) in EXEMPT.iter().zip(self.used) {
            if name.starts_with(WRITTEN_NAME) != written {
                continue;
            }
            println!("exempt: {release}/{name}: {field}: {reason}");
            if !used {
                self.wrong.push(format!(
                    "{release}/{name}: {field}: exempt, and nothing is excused"
                ));
            }
        }
        assert!(
            self.wrong.is_empty(),
            "{} mismatches in {} files:\n{}",
            self.wrong.len(),
            self.files,
            self.wrong.join("\n")
        );
    }
}

#[test]
fn the_fallback_reads_the_settings_as_the_grammar() {
    let mut found = Found::default();
    let mut to_2016 = 0;
    for (at, release) in RELEASES.iter().enumerate() {
        for (path, bytes) in files(release) {
            // The first ten releases are 3 to 2016.
            to_2016 += usize::from(at < 10);
            found.hold(&path, bytes);
        }
    }
    assert!(to_2016 >= FILES_TO_2016, "{to_2016} files of 3 to 2016");
    assert!(found.files >= FILES, "{} files", found.files);
    assert!(found.scenes > 0, "no scene compared");
    found.finish(false);
}

/// The time the written files' second scene adds to the document's.
const LATER: u32 = 90 * 86_400 + 3_600;

/// `two-scenes.skp` with shadows shown in the document or, with `in_scene`,
/// in its first scene alone, and with a second scene whose display settings
/// and shadows are not the document's.
fn shadows_shown(source: &[u8], in_scene: bool) -> RawModel {
    let mut raw = RawModel::parse(source).expect("parsing");
    let mut view = raw.rendering.clone().expect("display settings");
    // Fog distances that are not whole in inches.
    view.fog = true;
    view.fog_start_m = 1.234_567;
    view.fog_end_m = 45.678_9;
    let mut own = view.clone();
    // Held by every release.
    own.background = [1, 2, 3, 255];
    own.sky_color = [4, 5, 6, 255];
    own.profiles_width = view.profiles_width + 4;
    own.model_axes = !view.model_axes;
    // Each in a part some early releases lack.
    own.depth_cue_width = view.depth_cue_width + 3;
    own.fog_color = [7, 8, 9, 255];
    own.fog_start_m = 2.345_678;
    own.locked_color = [10, 11, 12, 255];
    own.background_photo_opacity = 0.25;
    let mut sun = raw.shadows.clone().expect("shadow settings");
    sun.displayed = !in_scene;
    let mut first = sun.clone();
    first.displayed = in_scene;
    let mut second = sun.clone();
    second.displayed = false;
    second.time += LATER;
    second.light = 61;
    second.dark = 17;
    raw.rendering = Some(view.clone());
    raw.shadows = Some(sun);
    assert_eq!(raw.scenes.len(), 2, "two-scenes.skp");
    raw.scenes[0].rendering = Some(view);
    raw.scenes[0].shadows = Some(first);
    raw.scenes[1].rendering = Some(own);
    raw.scenes[1].shadows = Some(second);
    raw
}

/// The grammar reads back from a written file what `shadows_shown` set,
/// as far as the release holds it: so that the comparison with the fallback
/// is of values that differ.
fn check_written(path: &str, release: Release, set: &RawModel, g: &RawModel) {
    assert_eq!(g.scenes.len(), 2, "{path}");
    let sun = |m: &RawModel, scene: Option<usize>| {
        let s = match scene {
            Some(k) => m.scenes[k].shadows.as_ref(),
            None => m.shadows.as_ref(),
        };
        let s = s.unwrap_or_else(|| panic!("{path}: no shadows, scene {scene:?}"));
        (s.displayed, s.time, s.light, s.dark)
    };
    for scene in [None, Some(0), Some(1)] {
        assert_eq!(sun(g, scene), sun(set, scene), "{path}: scene {scene:?}");
    }
    let view = g.rendering.as_ref().expect("display settings");
    let own = g.scenes[1].rendering.as_ref().expect("display settings");
    let of = set.scenes[1].rendering.as_ref().expect("display settings");
    assert_eq!(own.background, of.background, "{path}");
    assert_eq!(own.sky_color, of.sky_color, "{path}");
    assert_eq!(own.profiles_width, of.profiles_width, "{path}");
    assert_ne!(own, view, "{path}");
    // The rest, by the parts of the release's block (§14.4).
    let holds = |at: usize| {
        release
            .rendering_parts()
            .iter()
            .any(|&(a, b)| (a..b).contains(&at))
    };
    for (name, at, kept) in [
        (
            "depth_cue_width",
            46,
            own.depth_cue_width == of.depth_cue_width,
        ),
        ("fog_color", 88, own.fog_color == of.fog_color),
        ("model_axes", 117, own.model_axes == of.model_axes),
        (
            "fog_start_m",
            93,
            (own.fog_start_m - of.fog_start_m).abs() < 1e-9,
        ),
        ("locked_color", 174, own.locked_color == of.locked_color),
        (
            "background_photo_opacity",
            189,
            own.background_photo_opacity == of.background_photo_opacity,
        ),
    ] {
        assert_eq!(kept, holds(at), "{path}: {name}");
        if !kept {
            println!("{path}: the release does not hold {name}");
        }
    }
}

#[test]
fn the_fallback_reads_written_shadows_and_scene_settings_as_the_grammar() {
    let source =
        std::fs::read(manifest().join("../../corpus/2017/two-scenes.skp")).expect("reading");
    let mut found = Found::default();
    for (in_scene, place) in [(false, "document"), (true, "scene")] {
        let set = shadows_shown(&source, in_scene);
        let model = Model::from_raw(set.clone());
        for (dir, release) in WRITTEN {
            let options = WriteOptions::new()
                .release(release)
                .env(WriteEnv::new(1_700_000_000, 7))
                .unchecked();
            let bytes = model.to_bytes(&options).expect("writing").bytes;
            let path = format!("{dir}/{WRITTEN_NAME}{place}-shadows.skp");
            let g = RawModel::parse(&bytes).unwrap_or_else(|e| panic!("{path}: {e}"));
            check_written(&path, release, &set, &g);
            found.hold(&path, bytes);
        }
    }
    found.finish(true);
}

/// The scene values a fallback read can leave absent, by the class of the
/// diagnostic that says so.
const SCENE_CLASSES: [&str; 4] = [
    "scene hidden entities",
    "scene active section planes",
    "scene style",
    "scene hidden layers",
];

/// How many of each of `SCENE_CLASSES` a scene holds.
fn scene_holds(s: &Scene) -> [usize; 4] {
    [
        s.hidden_entities.len(),
        s.active_section_planes.len(),
        usize::from(s.style.is_some()),
        s.hidden_layers.len(),
    ]
}

/// Which of `SCENE_CLASSES` the fallback's scene holds less of than the
/// grammar's scene of the same name.
fn absent_scene_kinds(f: &RawModel, g: &RawModel) -> [bool; 4] {
    let mut absent = [false; 4];
    for of_grammar in &g.scenes {
        let name = &of_grammar.name;
        let scene = f
            .scenes
            .iter()
            .find(|s| &s.name == name)
            .unwrap_or_else(|| panic!("scene {name:?} absent from the fallback"));
        let (have, want) = (scene_holds(scene), scene_holds(of_grammar));
        for (k, (h, w)) in have.iter().zip(want).enumerate() {
            absent[k] |= *h < w;
        }
    }
    absent
}

/// Whether `m` carries a [`Diagnostic::Skipped`] of `class`.
fn skipped(m: &RawModel, class: &str) -> bool {
    m.diagnostics
        .iter()
        .any(|d| matches!(d, Diagnostic::Skipped { class: c, .. } if c == class))
}

/// The bytes of the corpus file `path`.
fn corpus(path: &str) -> Vec<u8> {
    std::fs::read(manifest().join("../../corpus").join(path)).expect("reading")
}

/// The model written as a file of `release`.
fn written(model: RawModel, release: Release) -> Vec<u8> {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7))
        .unchecked();
    Model::from_raw(model)
        .to_bytes(&options)
        .expect("writing")
        .bytes
}

/// `two-scenes.skp` with a layer hidden in its first scene.
fn layer_hidden() -> RawModel {
    let mut raw = RawModel::parse(&corpus("2017/two-scenes.skp")).expect("parsing");
    raw.scenes[0].hidden_layers = vec![0];
    raw
}

#[test]
fn a_scene_value_the_fallback_leaves_absent_is_diagnosed() {
    // Per file, the kinds of `SCENE_CLASSES` the fallback leaves absent.
    let mut cases: Vec<(String, Vec<u8>, [bool; 4])> = [
        ("4", [true, true, false, false]),
        ("2015", [true, true, true, false]),
        ("2018", [true, true, false, false]),
        // The fallback of release 2017 leaves none of them absent.
        ("2017", [false; 4]),
    ]
    .into_iter()
    .map(|(release, expected)| {
        let path = format!("{release}/annotation-order.skp");
        let bytes = corpus(&path);
        (path, bytes, expected)
    })
    .collect();
    // No corpus file but of release 17 hides a layer in a scene.
    for (dir, release, expected) in [
        ("4", Release::R4, [false, false, false, true]),
        ("2015", Release::R2015, [false, false, true, true]),
        ("2018", Release::R2018, [false, false, false, true]),
    ] {
        let path = format!("{dir}/{WRITTEN_NAME}hidden-layer.skp");
        cases.push((path, written(layer_hidden(), release), expected));
    }
    let mut wrong = Vec::new();
    for (path, bytes, expected) in cases {
        let g = RawModel::parse(&bytes).unwrap_or_else(|e| panic!("{path}: {e}"));
        let f = forced(&path, bytes);
        let absent = absent_scene_kinds(&f, &g);
        assert_eq!(
            absent, expected,
            "{path}: the kinds the fallback leaves absent"
        );
        for (k, class) in SCENE_CLASSES.iter().enumerate() {
            match (absent[k], skipped(&f, class)) {
                (true, false) => wrong.push(format!("{path}: no diagnostic of class {class:?}")),
                (false, true) => wrong.push(format!(
                    "{path}: a diagnostic of class {class:?} for a value nothing lacks"
                )),
                _ => {}
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `box.skp` of `release` with each style record made to look, from its empty
/// string on, like the start of a scene: the last byte of the record's GUID
/// at 0x80, which reads as the object tag before a scene's preamble, and an
/// item count of 48, which reads as a scene that stores its hidden entities
/// and layers.
fn styles_like_scenes(release: &str) -> (String, Vec<u8>) {
    // The empty string, the u32 3 and the marker of the name.
    const RECORD: &[u8] = b"\xff\xfe\xff\x00\x03\x00\x00\x00\xff\xfe\xff";
    let path = format!("{release}/box.skp");
    let mut d = corpus(&path);
    let records: Vec<usize> = d
        .windows(RECORD.len())
        .enumerate()
        .filter_map(|(i, w)| (w == RECORD).then_some(i))
        .collect();
    assert!(!records.is_empty(), "{path}: no style record");
    let past = |d: &[u8], at: usize| at + 4 + 2 * usize::from(d[at + 3]);
    for at in records {
        d[at - 1] = 0x80;
        // The name, then the description.
        let count = past(&d, past(&d, at + 8));
        assert_eq!(d[count..count + 4], [47, 0, 0, 0], "{path}: the item count");
        d[count] = 48;
    }
    (path, d)
}

#[test]
fn a_style_record_is_no_scene() {
    let mut wrong = Vec::new();
    for release in ["6", "8"] {
        let (path, bytes) = styles_like_scenes(release);
        let g = RawModel::parse(&corpus(&path)).expect("parsing");
        assert!(g.scenes.is_empty(), "{path}: the corpus file holds a scene");
        let f = forced(&path, bytes);
        if !f.scenes.is_empty() {
            let names: Vec<_> = f.scenes.iter().map(|s| (&s.name, s.saved.0)).collect();
            wrong.push(format!("{path}: scenes (name, saved) {names:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "styles given as scenes:\n{}",
        wrong.join("\n")
    );
}

/// The work limit for `house.skp` with 128 KiB of bytes in place of its last
/// image. The reads of these bytes that do not walk a long preamble at every
/// other offset take about 35 million units.
const WORK: u64 = 100_000_000;

#[test]
fn the_fallback_scans_for_scenes_within_the_work_of_the_file() {
    // Every other offset follows a word with its high bit set, and starts a
    // run of references that only the end of these bytes stops.
    const UNIT: [u8; 8] = [0x01, 0x80, 0x01, 0x80, 0x01, 0x01, 0x00, 0x01];
    const LEN: usize = 128 * 1024;
    let source = corpus("2017/house.skp");
    let image = source
        .windows(3)
        .rposition(|w| w == [0xff, 0xd8, 0xff])
        .expect("an image");
    let len = u32::from_le_bytes(source[image - 4..image].try_into().unwrap()) as usize;
    let mut bytes = source[..image - 4].to_vec();
    bytes.extend(u32::try_from(LEN).unwrap().to_le_bytes());
    bytes.extend(UNIT.iter().cycle().take(LEN));
    bytes.extend(&source[image + len..]);
    bytes.extend([0; 2048]);
    let model = Model::parse_with(&bytes, &ReadOptions::new().work(WORK))
        .unwrap_or_else(|e| panic!("within {WORK} units: {e}"));
    assert!(model
        .diagnostics()
        .iter()
        .any(|d| matches!(d, Diagnostic::WholeFileRefused { .. })));
}

/// The releases before 2017 that have styles.
const STYLED_BEFORE_2017: [(&str, Release); 6] = [
    ("6", Release::R6),
    ("7", Release::R7),
    ("8", Release::R8),
    ("2013", Release::R2013),
    ("2015", Release::R2015),
    ("2016", Release::R2016),
];

#[test]
fn the_fallback_reads_a_scene_whose_style_holds_a_watermark() {
    // Two scenes, each with its own style, holding one watermark each.
    let marked = RawModel::parse(&corpus("2017/watermark-times.skp")).expect("parsing");
    let mut bare = marked.clone();
    for style in &mut bare.styles {
        style.watermarks.clear();
    }
    bare.watermarks.clear();
    let mut found = Found::default();
    for (dir, release) in STYLED_BEFORE_2017 {
        // Without the watermarks both scenes are read.
        let control = written(bare.clone(), release);
        let path = format!("{dir}/{WRITTEN_NAME}no-watermark.skp");
        assert_eq!(forced(&path, control).scenes.len(), 2, "{path}");
        let path = format!("{dir}/{WRITTEN_NAME}watermark.skp");
        found.hold(&path, written(marked.clone(), release));
    }
    assert_eq!(found.scenes, 2 * STYLED_BEFORE_2017.len());
    found.finish(true);
}

#[test]
fn the_fallback_reads_the_current_styles_section_fill() {
    let mut set = RawModel::parse(&corpus("2017/two-scenes.skp")).expect("parsing");
    let view = set.rendering.as_mut().expect("display settings");
    view.section_fill = Some(true);
    view.section_fill_color = Some([11, 22, 33, 255]);
    let mut found = Found::default();
    for (dir, release) in STYLED_BEFORE_2017 {
        let path = format!("{dir}/{WRITTEN_NAME}section-fill.skp");
        let bytes = written(set.clone(), release);
        // The release holds the two in the current style alone.
        let g = RawModel::parse(&bytes).unwrap_or_else(|e| panic!("{path}: {e}"));
        let view = g.rendering.expect("display settings");
        assert_eq!(view.section_fill_color, Some([11, 22, 33, 255]), "{path}");
        found.hold(&path, bytes);
    }
    found.finish(true);
}

/// Where the document camera of `d` ends, whose tail is `tail_len` long.
fn after_document_camera(path: &str, d: &[u8], tail_len: usize) -> usize {
    let class = d
        .windows(7)
        .position(|w| w == b"CCamera")
        .unwrap_or_else(|| panic!("{path}: no camera"));
    // The body, then the description and the tail.
    let description = class + 7 + 137 + 2;
    description + 4 + 2 * usize::from(d[description + 3]) + tail_len
}

/// `box.skp` of `release` with the preamble of the document's display
/// settings broken: it follows the document camera.
fn settings_preamble_broken(release: &str, tail_len: usize) -> (String, Vec<u8>) {
    let path = format!("{release}/box.skp");
    let mut d = corpus(&path);
    let at = after_document_camera(&path, &d, tail_len);
    assert_eq!(d[at..at + 3], [0, 0, 0], "{path}: the preamble");
    // No persistent id starts with this mask.
    d[at + 2] = 0xff;
    (path, d)
}

#[test]
fn an_absent_document_camera_or_display_settings_is_diagnosed() {
    let mut wrong = Vec::new();
    let mut hold =
        |path: &str, absent: bool, m: &RawModel, class: &str| match (absent, skipped(m, class)) {
            (true, false) => wrong.push(format!("{path}: no diagnostic of class {class:?}")),
            (false, true) => wrong.push(format!(
                "{path}: a diagnostic of class {class:?} for a value that is read"
            )),
            _ => {}
        };
    for release in ["3", "4", "8", "2015"] {
        let path = format!("{release}/box.skp");
        let f = forced(&path, corpus(&path));
        assert!(f.camera.is_some(), "{path}: the camera");
        assert!(f.rendering.is_some(), "{path}: display settings");
        hold(&path, false, &f, "document camera");
        hold(&path, false, &f, "display settings");
    }
    // From release 17 a preamble ends in a persistent id, whose first byte
    // can say the bytes are not one.
    for release in ["2017", "2018"] {
        let tail = Release::R2017.camera_tail_len();
        let (path, bytes) = settings_preamble_broken(release, tail);
        let f = forced(&path, bytes);
        assert!(f.camera.is_some(), "{path}: the camera");
        assert!(f.rendering.is_none(), "{path}: display settings are read");
        hold(&path, true, &f, "display settings");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_release_3_camera_the_fallback_cannot_decode_is_diagnosed() {
    let path = "3/box.skp";
    let mut d = corpus(path);
    // The camera is held in place, after an empty string: the eye, the
    // direction and up, of which the last two are unit vectors (§14.4).
    let unit = |at: usize| {
        let squares: f64 = d[at..at + 24]
            .as_chunks::<8>()
            .0
            .iter()
            .map(|v| f64::from_le_bytes(*v).powi(2))
            .sum();
        (squares.sqrt() - 1.0).abs() < 1e-6
    };
    let found: Vec<usize> = (0..d.len() - 76)
        .filter(|&i| d[i..i + 4] == [0xff, 0xfe, 0xff, 0x00] && unit(i + 28) && unit(i + 52))
        .map(|i| i + 4)
        .collect();
    assert_eq!(found.len(), 1, "{path}: the camera");
    // Up is no unit vector.
    let up = found[0] + 48;
    d[up..up + 8].copy_from_slice(&2.0_f64.to_le_bytes());
    let f = forced(path, d);
    assert!(f.camera.is_none(), "{path}: a camera is given");
    assert!(
        skipped(&f, "document camera"),
        "{path}: {:?}",
        f.diagnostics
    );
}

/// The time of the shadow records of `two-scenes.skp`: the document's and
/// that of each of its two scenes.
const SHADOW_TIME: u32 = 1_794_144_600;

/// `two-scenes.skp` and where the time of each of its shadow records is, in
/// file order: the document's, the first scene's and the second's.
fn two_scenes_shadow_records() -> (Vec<u8>, [usize; 3]) {
    let d = corpus("2017/two-scenes.skp");
    // The time, a byte, then the marker of the city.
    let found: Vec<usize> = d
        .windows(8)
        .enumerate()
        .filter_map(|(i, w)| {
            (w[..4] == SHADOW_TIME.to_le_bytes() && w[5..] == [0xff, 0xfe, 0xff]).then_some(i)
        })
        .collect();
    let found = found.try_into().expect("three shadow records");
    (d, found)
}

/// Set the latitude of the shadow record whose time is at `time` to one that
/// is out of range: it follows the city, the country and the longitude.
fn set_latitude_out_of_range(d: &mut [u8], time: usize) {
    let past = |d: &[u8], at: usize| {
        assert_eq!(d[at..at + 3], [0xff, 0xfe, 0xff], "a string");
        at + 4 + 2 * usize::from(d[at + 3])
    };
    let latitude = past(d, past(d, time + 5)) + 8;
    d[latitude..latitude + 8].copy_from_slice(&200.0_f64.to_le_bytes());
}

#[test]
fn scenes_with_no_document_shadow_record_are_diagnosed() {
    let (mut d, records) = two_scenes_shadow_records();
    for time in records {
        set_latitude_out_of_range(&mut d, time);
    }
    let g = RawModel::parse(&d).expect("parsing");
    assert_eq!(g.scenes.len(), 2, "the grammar's scenes");
    let latitude = g.shadows.as_ref().map(|s| s.latitude);
    assert_eq!(latitude, Some(200.0), "the grammar's latitude");
    let f = forced("two-scenes.skp", d);
    assert!(f.shadows.is_none(), "a document shadow record is found");
    assert!(f.scenes.is_empty(), "scenes are read with no anchor");
    assert!(
        skipped(&f, "scenes"),
        "2 scenes lost with no diagnostic of class \"scenes\": {:?}",
        f.diagnostics
    );
}

#[test]
fn a_scene_the_fallback_cannot_parse_is_diagnosed() {
    let (mut d, records) = two_scenes_shadow_records();
    set_latitude_out_of_range(&mut d, records[2]);
    let g = RawModel::parse(&d).expect("parsing");
    assert_eq!(g.scenes.len(), 2, "the grammar's scenes");
    let latitude = g.scenes[1].shadows.as_ref().map(|s| s.latitude);
    assert_eq!(latitude, Some(200.0), "the second scene's latitude");
    let f = forced("two-scenes.skp", d);
    assert_eq!(f.shadows, g.shadows, "the document's shadows");
    assert_eq!(f.scenes.len(), 1, "the second scene is not parsed");
    assert!(
        skipped(&f, "scenes"),
        "a scene lost with no diagnostic of class \"scenes\": {:?}",
        f.diagnostics
    );
}

#[test]
fn a_document_time_before_2001_gives_no_other_shadows_and_loses_no_scene_silently() {
    const TIME: u32 = 946_000_000;
    let (mut d, [document, ..]) = two_scenes_shadow_records();
    d[document..document + 4].copy_from_slice(&TIME.to_le_bytes());
    let g = RawModel::parse(&d).expect("parsing");
    assert_eq!(g.scenes.len(), 2, "the grammar's scenes");
    assert_eq!(g.shadows.as_ref().map(|s| s.time), Some(TIME));
    for scene in &g.scenes {
        let time = scene.shadows.as_ref().map(|s| s.time);
        assert_eq!(time, Some(SHADOW_TIME), "a scene's time is unchanged");
    }
    let f = forced("two-scenes.skp", d);
    let mut wrong = Vec::new();
    let diagnosed = f
        .diagnostics
        .iter()
        .any(|d| matches!(d, Diagnostic::Skipped { class, .. } if class.contains("shadow")));
    if f.shadows != g.shadows && !(f.shadows.is_none() && diagnosed) {
        wrong.push(format!(
            "shadows of time {:?}, the file's is {TIME}",
            f.shadows.as_ref().map(|s| s.time)
        ));
    }
    let scenes_differ = settings_differences(&f, &g)
        .iter()
        .any(|m| m.field.starts_with("scene "));
    if scenes_differ && !skipped(&f, "scenes") {
        wrong.push(format!(
            "{} of 2 scenes and no diagnostic of class \"scenes\": {:?}",
            f.scenes.len(),
            f.diagnostics
        ));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn style_items_the_fallback_does_not_read_are_diagnosed_once() {
    let mut wrong = Vec::new();
    // One saved style, then two.
    for (path, styles) in [("2018/box.skp", 1), ("2017/watermark-times.skp", 2)] {
        let bytes = corpus(path);
        let g = RawModel::parse(&bytes).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(g.styles.len(), styles, "{path}: the styles");
        assert!(
            g.styles.iter().all(|s| !s.items.is_empty()),
            "{path}: a style with no items"
        );
        let f = forced(path, bytes);
        assert_eq!(f.styles.len(), styles, "{path}: the fallback's styles");
        let count = f
            .diagnostics
            .iter()
            .filter(|d| matches!(d, Diagnostic::Skipped { class, .. } if class == "style settings"))
            .count();
        if count != 1 {
            wrong.push(format!(
                "{path}: {count} diagnostics of class \"style settings\", not 1"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `watermark-times.skp`, its two scenes each with a style of its own, and a
/// third scene that has the second's style, written as a file of `release`.
fn three_scenes_two_styles(release: Release) -> Vec<u8> {
    let mut raw = RawModel::parse(&corpus("2017/watermark-times.skp")).expect("parsing");
    let mut third = raw.scenes[1].clone();
    third.name = "Scene 3".into();
    raw.scenes.push(third);
    written(raw, release)
}

/// Give the first item of the current style's record, the last style record
/// of the file, a value type that no reader knows.
fn break_current_style(path: &str, d: &mut [u8]) {
    // The empty string, the u32 3 and the marker of the name.
    const RECORD: &[u8] = b"\xff\xfe\xff\x00\x03\x00\x00\x00\xff\xfe\xff";
    let record = d
        .windows(RECORD.len())
        .rposition(|w| w == RECORD)
        .expect("a style record");
    let past = |d: &[u8], at: usize| at + 4 + 2 * usize::from(d[at + 3]);
    // The name, the description, the item count, then the first item's id and
    // value count.
    let value_type = past(d, past(d, record + 8)) + 12;
    assert_eq!(
        d[value_type..value_type + 4],
        [4, 0, 0, 0],
        "{path}: the first item's value type"
    );
    d[value_type] = 2;
}

#[test]
fn a_scene_is_given_no_other_style_than_its_own() {
    let mut wrong = Vec::new();
    for (dir, release) in [("2017", Release::R2017), ("2018", Release::R2018)] {
        let path = format!("{dir}/{WRITTEN_NAME}current-style-broken.skp");
        let mut bytes = three_scenes_two_styles(release);
        // The whole-file read of the file as written: it refuses the broken
        // one.
        let g = RawModel::parse(&bytes).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(g.styles.len(), 2, "{path}: the styles");
        assert_ne!(g.styles[0].name, g.styles[1].name, "{path}: the names");
        let styles: Vec<_> = g.scenes.iter().map(|s| s.style.as_ref()).collect();
        let (first, second) = (&g.styles[0].name, &g.styles[1].name);
        assert_eq!(
            styles,
            [Some(first), Some(second), Some(second)],
            "{path}: the scenes' styles"
        );
        break_current_style(&path, &mut bytes);
        let f = forced(&path, bytes);
        assert_eq!(f.scenes.len(), 3, "{path}: the fallback's scenes");
        for (scene, of_grammar) in f.scenes.iter().zip(&g.scenes) {
            assert_eq!(scene.name, of_grammar.name, "{path}");
            let diagnosed = scene.style.is_none() && skipped(&f, "scene style");
            if scene.style != of_grammar.style && !diagnosed {
                wrong.push(format!(
                    "{path}: {}: style {:?}, the file's is {:?}; diagnostics {:?}",
                    scene.name, scene.style, of_grammar.style, f.diagnostics
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn an_unreadable_current_style_loses_no_saved_style_and_gives_no_other_watermarks() {
    // The name and time of each of the current view's watermarks.
    let marks = |m: &RawModel| {
        m.watermarks
            .iter()
            .map(|w| (w.name.clone(), w.time))
            .collect::<Vec<_>>()
    };
    let mut wrong = Vec::new();
    for (dir, release) in [("2017", Release::R2017), ("2018", Release::R2018)] {
        let path = format!("{dir}/{WRITTEN_NAME}current-style-unread.skp");
        let raw = RawModel::parse(&corpus("2017/watermark-times.skp")).expect("parsing");
        let mut bytes = written(raw, release);
        let g = RawModel::parse(&bytes).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(g.styles.len(), 2, "{path}: the styles");
        // The current view's are the first style's, not the last saved one's.
        let last: Vec<_> = g.styles[1]
            .watermarks
            .iter()
            .map(|w| (w.name.clone(), w.time))
            .collect();
        assert!(!marks(&g).is_empty(), "{path}: no watermark");
        assert_ne!(marks(&g), last, "{path}: the current view's watermarks");
        break_current_style(&path, &mut bytes);
        let f = forced(&path, bytes);
        // Both saved records are as they were.
        for style in &g.styles {
            let found = f.styles.iter().find(|s| s.guid == style.guid);
            if found.map(|s| (&s.name, &s.watermarks)) != Some((&style.name, &style.watermarks)) {
                wrong.push(format!(
                    "{path}: the saved style {:?} is missing or differs",
                    style.name
                ));
            }
        }
        // "style settings" speaks of the items of the saved styles.
        let diagnosed = f.diagnostics.iter().any(|d| {
            matches!(d, Diagnostic::Skipped { class, .. }
                if class != "style settings"
                    && (class.contains("watermark") || class.contains("style")))
        });
        if marks(&f) != marks(&g) && !(f.watermarks.is_empty() && diagnosed) {
            wrong.push(format!(
                "{path}: the current view's watermarks are {:?}, the file's {:?}; \
                 diagnostics {:?}",
                marks(&f),
                marks(&g),
                f.diagnostics
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn shadows_shown_are_not_given_as_hidden_where_the_display_settings_are_unread() {
    let source = corpus("2017/two-scenes.skp");
    let mut wrong = Vec::new();
    for (dir, release) in [("2017", Release::R2017), ("2018", Release::R2018)] {
        let path = format!("{dir}/{WRITTEN_NAME}shadows-shown.skp");
        let mut bytes = written(shadows_shown(&source, false), release);
        let g = RawModel::parse(&bytes).unwrap_or_else(|e| panic!("{path}: {e}"));
        let shown = g.shadows.as_ref().map(|s| s.displayed);
        assert_eq!(shown, Some(true), "{path}: the shadows are shown");
        // The preamble of the display settings follows the document camera.
        let at = after_document_camera(&path, &bytes, Release::R2017.camera_tail_len());
        assert_eq!(bytes[at..at + 3], [0, 0, 0], "{path}: the preamble");
        // No persistent id starts with this mask.
        bytes[at + 2] = 0xff;
        let f = forced(&path, bytes);
        assert!(f.rendering.is_none(), "{path}: display settings are read");
        let as_hidden = f.shadows.as_ref().is_some_and(|s| !s.displayed);
        if as_hidden && !skipped(&f, "shadow settings") {
            wrong.push(format!(
                "{path}: shadows are given as not shown, with no diagnostic of class \
                 \"shadow settings\": {:?}",
                f.diagnostics
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_document_shadow_record_left_out_is_reported_at_its_place() {
    let (mut d, [record, ..]) = two_scenes_shadow_records();
    // The preamble of the display settings follows the document camera.
    let at = after_document_camera("two-scenes.skp", &d, Release::R2017.camera_tail_len());
    assert_eq!(d[at..at + 3], [0, 0, 0], "the preamble");
    // No persistent id starts with this mask.
    d[at + 2] = 0xff;
    let len = d.len();
    let f = forced("two-scenes.skp", d);
    assert!(f.rendering.is_none(), "display settings are read");
    assert!(f.shadows.is_none(), "shadows are read");
    // The document's record is found: the scenes are read after it.
    assert_eq!(f.scenes.len(), 2, "the scenes");
    let places: Vec<(usize, usize)> = f
        .diagnostics
        .iter()
        .filter_map(|d| match d {
            Diagnostic::Skipped { class, at, bytes } if class == "shadow settings" => {
                Some((*at, *bytes))
            }
            _ => None,
        })
        .collect();
    let [(at, bytes)] = places[..] else {
        panic!("one diagnostic of class \"shadow settings\": {places:?}");
    };
    assert!(
        bytes > 0 && at <= record && at + bytes >= record + 4 && at + bytes <= len,
        "\"shadow settings\" at {at}, {bytes} bytes, does not cover the time of the record \
         at {record} in a file of {len} bytes"
    );
}

#[test]
fn a_file_with_no_scenes_and_no_document_shadow_record_loses_no_scene() {
    let mut d = corpus("3/box.skp");
    let g = RawModel::parse(&d).expect("parsing");
    let time = g.shadows.as_ref().expect("shadow settings").time;
    let records: Vec<usize> = d
        .windows(8)
        .enumerate()
        .filter_map(|(i, w)| {
            (w[..4] == time.to_le_bytes() && w[5..] == [0xff, 0xfe, 0xff]).then_some(i)
        })
        .collect();
    let [record] = records[..] else {
        panic!("one shadow record: {records:?}");
    };
    let control = forced("3/box.skp", d.clone());
    assert!(control.shadows.is_some(), "no shadows before the patch");
    set_latitude_out_of_range(&mut d, record);
    let g = RawModel::parse(&d).expect("parsing");
    assert!(g.scenes.is_empty(), "the file holds a scene");
    let latitude = g.shadows.as_ref().map(|s| s.latitude);
    assert_eq!(latitude, Some(200.0), "the grammar's latitude");
    let f = forced("3/box.skp", d);
    assert!(f.shadows.is_none(), "a document shadow record is found");
    assert!(skipped(&f, "shadow settings"), "{:?}", f.diagnostics);
    assert!(
        !skipped(&f, "scenes"),
        "a diagnostic of class \"scenes\" in a file with no scene: {:?}",
        f.diagnostics
    );
}

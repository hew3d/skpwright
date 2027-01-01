//! Values a written file has no place for are noted, both writers give a
//! textured material without an applied size the same one, and a model with
//! no persistent id left to give is refused.

mod common;

use skpwright::unstable::raw::{Material, RawModel};
use skpwright::{
    Capability, Container, DefinitionKind, Diagnostic, Entities, Environment, Model, Note,
    NoteKind, OwnerId, Release, RenderingOptions, Subject, WriteEnv, WriteOptions,
};

fn options(release: Release) -> WriteOptions {
    WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7))
        .unchecked()
}

/// The notes of one kind a write gives, and the file read back.
fn noted(m: &Model, release: Release, kind: NoteKind) -> (Vec<Note>, RawModel) {
    let written = m
        .to_bytes(&options(release))
        .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    let notes = written.notes.into_iter().filter(|n| n.kind() == kind);
    (notes.collect(), RawModel::parse(&written.bytes).unwrap())
}

#[track_caller]
fn one(notes: &[Note], count: Option<usize>, release: Release) {
    assert_eq!(notes.len(), 1, "{release:?}: {notes:?}");
    assert_eq!(notes[0].count(), count, "{release:?}: {notes:?}");
}

fn releases(keep: impl Fn(Release) -> bool) -> Vec<Release> {
    Release::ALL.into_iter().filter(|&r| keep(r)).collect()
}

fn archive() -> Vec<Release> {
    releases(|r| r.container() == Container::Archive)
}

fn stream() -> Vec<Release> {
    releases(|r| r.container() == Container::Stream)
}

// ------------------------------------------------------ scene section fill

/// A model whose section fill is off, and one scene for each of `own`.
fn scenes(own: &[bool]) -> Model {
    let mut m = Model::new();
    for i in 0..own.len() {
        m.add_scene(&format!("s{i}")).unwrap();
    }
    let mut raw = m.as_raw().clone();
    let mut settings = RenderingOptions::sketchup_default();
    settings.section_fill = Some(false);
    raw.rendering = Some(settings.clone());
    for (scene, &fill) in raw.scenes.iter_mut().zip(own) {
        settings.section_fill = Some(fill);
        scene.rendering = Some(settings.clone());
    }
    Model::from_raw(raw)
}

#[test]
fn a_scene_section_fill_is_noted_where_a_file_has_no_place_for_it() {
    let m = scenes(&[true, false, true]);
    for release in releases(|r| r >= Release::R6 && r < Release::R2018) {
        let (notes, _) = noted(&m, release, NoteKind::SceneSectionFill);
        one(&notes, Some(2), release);
    }
    for release in releases(|r| r >= Release::R2018) {
        let (notes, _) = noted(&m, release, NoteKind::SceneSectionFill);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
    }
}

#[test]
fn a_scene_with_the_model_section_fill_gives_no_note() {
    let m = scenes(&[false, false]);
    for release in releases(|_| true) {
        let (notes, _) = noted(&m, release, NoteKind::SceneSectionFill);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
    }
}

// ------------------------------------------------------ definition points

fn pointed(points: &[[f64; 3]]) -> Model {
    let mut m = Model::new();
    for (i, &point) in points.iter().enumerate() {
        let d = m
            .add_definition(&format!("d{i}"), DefinitionKind::Component)
            .unwrap();
        m.add_edge(Entities::Definition(d), [0.0; 3], [1.0, 0.0, 0.0])
            .unwrap();
        m.definition_mut(d).unwrap().set_point(point).unwrap();
    }
    m
}

#[test]
fn a_definition_point_is_noted_by_the_archive_writer() {
    let m = pointed(&[[1.0, 0.0, 0.0], [0.0; 3], [0.0, 0.0, 2.0]]);
    for release in archive() {
        let (notes, _) = noted(&m, release, NoteKind::DefinitionPoint);
        one(&notes, Some(2), release);
    }
    for release in stream() {
        let (notes, _) = noted(&m, release, NoteKind::DefinitionPoint);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
    }
    let zero = pointed(&[[0.0; 3]]);
    for release in archive() {
        let (notes, _) = noted(&zero, release, NoteKind::DefinitionPoint);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
    }
}

// ------------------------------------------------- textures' second color

/// The textured material of a committed file, with these two colors.
fn textured(name: &str, colorized: bool, second: [u8; 4]) -> Material {
    let file = common::model("2017/png-texture.skp");
    let mut material = file
        .materials
        .into_iter()
        .find(|m| matches!(m, Material::Textured { .. }))
        .unwrap();
    let Material::Textured {
        name: n,
        avg_rgba,
        texture_avg_rgba,
        colorized: c,
        applied_size_in,
        ..
    } = &mut material
    else {
        unreachable!()
    };
    *n = name.into();
    *avg_rgba = Some([10, 20, 30, 255]);
    *texture_avg_rgba = Some(second);
    *c = colorized;
    *applied_size_in = Some((4.0, 4.0));
    material
}

fn with_materials(materials: Vec<Material>) -> Model {
    let mut raw = Model::new().as_raw().clone();
    raw.materials = materials;
    Model::from_raw(raw)
}

/// Each textured material's second color, by name.
fn second_colors(m: &RawModel) -> Vec<(String, Option<[u8; 4]>)> {
    let mut colors: Vec<_> = m
        .materials
        .iter()
        .filter_map(|m| match m {
            Material::Textured {
                name,
                texture_avg_rgba,
                ..
            } => Some((name.clone(), *texture_avg_rgba)),
            Material::Solid { .. } => None,
        })
        .collect();
    colors.sort();
    colors
}

#[test]
fn a_second_average_color_is_held_by_the_archive_writer() {
    let m = with_materials(vec![
        textured("differs", false, [200, 100, 50, 255]),
        textured("also", false, [10, 20, 31, 255]),
        textured("equal", false, [10, 20, 30, 255]),
        textured("tinted", true, [200, 100, 50, 255]),
    ]);
    for release in archive().into_iter().chain(stream()) {
        let (notes, back) = noted(&m, release, NoteKind::TextureAverageColor);
        // A stream write drops the image average of `tinted`.
        if archive().contains(&release) {
            assert!(notes.is_empty(), "{release:?}: {notes:?}");
        } else {
            one(&notes, Some(1), release);
        }
        // A stream file holds a colorized texture's tint in both places.
        let tinted = if archive().contains(&release) {
            [200, 100, 50, 255]
        } else {
            [10, 20, 30, 255]
        };
        assert_eq!(
            second_colors(&back),
            [
                ("also".to_string(), Some([10, 20, 31, 255])),
                ("differs".to_string(), Some([200, 100, 50, 255])),
                ("equal".to_string(), Some([10, 20, 30, 255])),
                ("tinted".to_string(), Some(tinted)),
            ],
            "{release:?}"
        );
    }
}

// ----------------------------------------------- images without their path

fn environment(name: &str, path: &str, image: &[u8]) -> Environment {
    let mut e = Environment {
        name: name.into(),
        hdr: image.to_vec(),
        ..Default::default()
    };
    e.image.path = path.into();
    e
}

fn with_environments(environments: Vec<Environment>) -> Model {
    let mut raw = Model::new().as_raw().clone();
    raw.features.environments = environments;
    Model::from_raw(raw)
}

#[test]
fn an_environment_image_without_a_path_is_noted() {
    let m = with_environments(vec![
        environment("a", "", b"image a"),
        environment("b", "./b.hdr", b"image b"),
        environment("c", "", b"image c"),
        environment("none", "", b""),
    ]);
    let (notes, _) = noted(&m, Release::LATEST, NoteKind::ImageWithoutPath);
    one(&notes, Some(2), Release::LATEST);
    let held = with_environments(vec![
        environment("b", "./b.hdr", b"image b"),
        environment("none", "", b""),
    ]);
    let (notes, _) = noted(&held, Release::LATEST, NoteKind::ImageWithoutPath);
    assert!(notes.is_empty(), "{notes:?}");
}

// ----------------------------------------------- engineering length format

fn length_format(format: u32) -> Model {
    let mut raw = Model::new().as_raw().clone();
    raw.units.length_format = format;
    Model::from_raw(raw)
}

#[test]
fn the_engineering_length_format_is_noted_by_the_archive_writer() {
    let m = length_format(2);
    for release in archive() {
        let (notes, _) = noted(&m, release, NoteKind::EngineeringLengthFormat);
        one(&notes, None, release);
    }
    for release in stream() {
        let (notes, read) = noted(&m, release, NoteKind::EngineeringLengthFormat);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
        assert_eq!(read.units.length_format, 2, "{release:?}");
    }
    for format in [0, 1, 3] {
        let m = length_format(format);
        for release in archive() {
            let (notes, _) = noted(&m, release, NoteKind::EngineeringLengthFormat);
            assert!(notes.is_empty(), "{format} {release:?}: {notes:?}");
        }
    }
}

// ------------------------------------------------------------ applied size

#[test]
fn a_texture_without_an_applied_size_is_written_one_inch_by_one() {
    let mut material = textured("unsized", false, [10, 20, 30, 255]);
    if let Material::Textured {
        applied_size_in, ..
    } = &mut material
    {
        *applied_size_in = None;
    }
    let m = with_materials(vec![material]);
    for release in releases(|_| true) {
        let written = m.to_bytes(&options(release)).unwrap();
        let read = RawModel::parse(&written.bytes).unwrap();
        let size = read.materials.iter().find_map(|m| match m {
            Material::Textured {
                applied_size_in, ..
            } => Some(*applied_size_in),
            _ => None,
        });
        assert_eq!(size, Some(Some((1.0, 1.0))), "{release:?}");
    }
}

// --------------------------------------------------------- no id left over

/// Two edges: one holds `greatest`, the other no id, so a write has to give
/// it one.
fn holding_id(greatest: u32) -> Model {
    let mut m = Model::new();
    m.add_edge(Entities::Root, [0.0; 3], [1.0, 0.0, 0.0])
        .unwrap();
    m.add_edge(Entities::Root, [0.0; 3], [0.0, 1.0, 0.0])
        .unwrap();
    let mut raw = m.as_raw().clone();
    let run = raw
        .geometry
        .iter_mut()
        .find(|r| r.def_index.is_none())
        .unwrap();
    run.mesh.edges[0].pid = greatest;
    run.mesh.edges[1].pid = 0;
    Model::from_raw(raw)
}

/// A model that holds the largest persistent id is written at every release.
/// Where the file stores ids, the entity that holds it is written with
/// another id and a note says so, and the file reads back with no skipped
/// record; the model in memory keeps its id.
#[test]
fn a_model_holding_the_greatest_id_is_written() {
    let m = holding_id(u32::MAX);
    for release in Release::ALL {
        let (notes, read) = noted(&m, release, NoteKind::RenumberedPersistentId);
        assert!(notes.len() <= 1, "{release:?}: {notes:?}");
        let run = read
            .geometry
            .iter()
            .find(|r| r.def_index.is_none())
            .unwrap();
        let pids: Vec<u32> = run.mesh.edges.iter().map(|e| e.pid).collect();
        assert!(!pids.contains(&u32::MAX), "{release:?}: {pids:?}");
        assert_ne!(pids[0], pids[1], "{release:?}: {pids:?}");
        let skipped = |d: &Diagnostic| matches!(d, Diagnostic::Skipped { .. });
        assert!(!read.diagnostics.iter().any(skipped), "{release:?}");
        if release.has_pids() {
            one(&notes, None, release);
            let subject = notes[0].subject();
            assert!(
                matches!(subject, Some(Subject::Owner(_))),
                "{release:?}: {subject:?}"
            );
        } else {
            assert!(notes.is_empty(), "{release:?}: {notes:?}");
        }
    }
    // Room for the ids a write needs.
    let m = holding_id(u32::MAX - 10_000);
    for release in [Release::R2013, Release::R2017, Release::LATEST] {
        m.to_bytes(&options(release))
            .unwrap_or_else(|e| panic!("{release:?}: {e}"));
    }
}

// ---------------- display settings on a saved style (rulings R22.2)

/// A committed file with one saved style.
const STYLED: &str = "2027/n-style-edge-colour-restored.skp";

type Edit = fn(&mut RenderingOptions);

/// The fields of `RenderingOptions` that no style item holds in either
/// container, each with an edit of it that a note reports.
///
/// The tenth, `fog_uses_background`, is left out: a read gives `false` and
/// `sketchup_default()` gives `true`, and neither is noted, so the boolean
/// has no value that would be.
const DISPLAY_ONLY: [(&str, Edit); 9] = [
    ("fog", |r| r.fog = !r.fog),
    ("fog_color", |r| r.fog_color = [1, 2, 3, 255]),
    ("fog_start_m", |r| r.fog_start_m = 5.0),
    ("fog_end_m", |r| r.fog_end_m = 9.0),
    ("hide_rest_of_model", |r| {
        r.hide_rest_of_model = !r.hide_rest_of_model
    }),
    ("hide_similar_components", |r| {
        r.hide_similar_components = !r.hide_similar_components
    }),
    ("component_axes", |r| r.component_axes = !r.component_axes),
    ("fade_rest_of_model", |r| r.fade_rest_of_model = 0.75),
    ("fade_similar_components", |r| {
        r.fade_similar_components = 0.75
    }),
];

fn styled() -> Model {
    Model::parse(&common::corpus_bytes(STYLED)).expect("the file reads")
}

/// `model` with `edit` made to the settings of each of its saved styles.
fn edit_styles(model: &mut Model, edit: Edit) {
    let ids: Vec<_> = model.styles().collect();
    for id in ids {
        let mut settings = model.style(id).expect("a style").settings().clone();
        edit(&mut settings);
        model
            .style_mut(id)
            .expect("a style")
            .set_settings(settings)
            .expect("an edit");
    }
}

/// The `StyleSettings` notes about display settings the writer does not
/// write to a saved style (the kind also names items a release has no place for).
fn display_notes(m: &Model, release: Release) -> (Vec<Note>, RawModel) {
    let (mut notes, back) = noted(m, release, NoteKind::StyleSettings);
    notes.retain(|n| n.message().contains("display settings"));
    (notes, back)
}

/// Each field of `DISPLAY_ONLY`, edited on a saved style: one note with the style as its
/// subject, and the style reads back as from the unedited model.
#[test]
fn a_display_setting_on_a_saved_style_is_noted() {
    for release in [Release::R2027, Release::R2017] {
        let (none, control) = display_notes(&styled(), release);
        assert!(none.is_empty(), "{release:?}: {none:?}");
        for (field, edit) in DISPLAY_ONLY {
            let what = format!("{field} at {release:?}");
            let mut m = styled();
            assert_eq!(m.styles().count(), 1, "the premise");
            let id = m.styles().next().expect("a style");
            edit_styles(&mut m, edit);
            let (notes, back) = display_notes(&m, release);
            assert_eq!(notes.len(), 1, "{what}: {notes:?}");
            assert_eq!(notes[0].count(), Some(1), "{what}");
            assert_eq!(
                notes[0].subject(),
                Some(Subject::Owner(OwnerId::Style(id))),
                "{what}"
            );
            assert!(
                notes[0].message().contains("saved style"),
                "{what}: {}",
                notes[0].message()
            );
            assert_eq!(
                back.styles[0].settings, control.styles[0].settings,
                "{what}: the read value"
            );
        }
    }
}

/// One note counting the styles, not the fields, and no subject for more
/// than one.
#[test]
fn display_settings_on_saved_styles_are_counted_by_style() {
    let mut m = styled();
    m.add_style("Second", RenderingOptions::default())
        .expect("a style");
    edit_styles(&mut m, |r| {
        r.fog_start_m = 5.0;
        r.fog_end_m = 9.0;
    });
    for release in [Release::R2027, Release::R2017] {
        let (notes, _) = display_notes(&m, release);
        assert_eq!(notes.len(), 1, "{release:?}: {notes:?}");
        assert_eq!(notes[0].count(), Some(2), "{release:?}");
        assert_eq!(notes[0].subject(), None, "{release:?}");
    }
}

/// The defaults the library hands out are not reported: a style added from
/// `sketchup_default()` gives no note at any release.
#[test]
fn a_style_added_from_the_sketchup_default_gives_no_note() {
    let mut m = Model::new();
    m.add_style("Added", RenderingOptions::sketchup_default())
        .expect("a style");
    for release in Release::ALL {
        let (notes, _) = display_notes(&m, release);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
    }
}

/// A value that is neither what a read gives nor the value of
/// `sketchup_default()` is reported.
#[test]
fn a_third_value_on_an_added_style_is_noted() {
    const THIRD: f64 = 5.0;
    let mut settings = RenderingOptions::sketchup_default();
    assert_ne!(settings.fog_start_m, THIRD, "the premise");
    assert_ne!(
        RenderingOptions::default().fog_start_m,
        THIRD,
        "the premise"
    );
    settings.fog_start_m = THIRD;
    let mut m = Model::new();
    m.add_style("Added", settings).expect("a style");
    for release in [Release::R2027, Release::R2017] {
        let (notes, _) = display_notes(&m, release);
        one(&notes, Some(1), release);
    }
}

/// The model's display settings have a place for all ten, and the style a
/// writer makes for a model with none is not a saved style of the model.
#[test]
fn a_display_setting_of_the_model_gives_no_style_note() {
    let mut m = styled();
    let mut settings = m.rendering().expect("display settings").clone();
    settings.fog_start_m = 5.0;
    m.set_rendering(Some(settings)).expect("an edit");
    let mut built = Model::new();
    built
        .set_rendering(Some(RenderingOptions::sketchup_default()))
        .expect("an edit");
    for release in [Release::R2027, Release::R2017] {
        let (notes, back) = display_notes(&m, release);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
        let fog = back.rendering.expect("display settings").fog_start_m;
        assert!((fog - 5.0).abs() < 1e-9, "{release:?}: {fog}");
        let (notes, _) = display_notes(&built, release);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
    }
}

/// A read gives a saved style the default for each of the ten, in both
/// containers, so an unedited file has nothing to note.
#[test]
fn a_saved_style_as_read_holds_no_display_setting() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut stack = vec![root];
    let default = RenderingOptions::default();
    let mut styles = 0;
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("a directory").flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().is_none_or(|x| x != "skp") {
                continue;
            }
            let bytes = std::fs::read(&path).expect("a corpus file");
            let m = RawModel::parse(&bytes).expect("reads");
            for s in &m.styles {
                styles += 1;
                let mut reset = s.settings.clone();
                reset.fog = default.fog;
                reset.fog_color = default.fog_color;
                reset.fog_uses_background = default.fog_uses_background;
                reset.fog_start_m = default.fog_start_m;
                reset.fog_end_m = default.fog_end_m;
                reset.hide_rest_of_model = default.hide_rest_of_model;
                reset.hide_similar_components = default.hide_similar_components;
                reset.component_axes = default.component_axes;
                reset.fade_rest_of_model = default.fade_rest_of_model;
                reset.fade_similar_components = default.fade_similar_components;
                assert_eq!(reset, s.settings, "{}: {}", path.display(), s.name);
            }
        }
    }
    assert!(styles > 500, "{styles} saved styles");
}

// --------- the item-less `Option` fields of a saved style (rulings R22.5)

/// The `Option` fields that no style item holds, each with an edit to a value
/// that is neither what a read gives a saved style (`None` for all five) nor
/// the value of `sketchup_default()`.
const DISPLAY_OPTIONS: [(&str, Edit); 5] = [
    // Read `None`; `sketchup_default()` `Some(0)`.
    ("edge_type", |r| r.edge_type = Some(1)),
    // Read `None`; `sketchup_default()` `Some(true)`.
    ("display_text", |r| r.display_text = Some(false)),
    // Read `None`; `sketchup_default()` `Some(true)`.
    ("display_dimensions", |r| r.display_dimensions = Some(false)),
    // Read `None`; `sketchup_default()` `None`.
    ("profiles_only", |r| r.profiles_only = Some(true)),
    // Read `None`; `sketchup_default()` `None` (the block `sketchup_default()`
    // decodes has no byte for it), so `Some(false)` is a third value.
    ("dashes", |r| r.dashes = Some(false)),
];

/// The premise of the baselines above, and of the reread style.
#[test]
fn the_baselines_of_the_option_display_settings() {
    let read = RenderingOptions::default();
    let style = styled();
    let id = style.styles().next().expect("a style");
    let settings = style.style(id).expect("a style").settings();
    for r in [&read, settings] {
        assert_eq!(
            (r.edge_type, r.display_text, r.display_dimensions),
            (None, None, None)
        );
        assert_eq!((r.profiles_only, r.dashes), (None, None));
    }
    let given = RenderingOptions::sketchup_default();
    assert_eq!(
        (
            given.edge_type,
            given.display_text,
            given.display_dimensions
        ),
        (Some(0), Some(true), Some(true))
    );
    assert_eq!((given.profiles_only, given.dashes), (None, None));
}

/// Each, edited on a saved style: one note with the style as its subject,
/// naming the field, and the style reads back as from the unedited model.
#[test]
fn an_option_display_setting_on_a_saved_style_is_noted() {
    for release in [Release::R2027, Release::R2017] {
        let (none, control) = display_notes(&styled(), release);
        assert!(none.is_empty(), "{release:?}: {none:?}");
        for (field, edit) in DISPLAY_OPTIONS {
            let what = format!("{field} at {release:?}");
            let mut m = styled();
            let id = m.styles().next().expect("a style");
            edit_styles(&mut m, edit);
            let (notes, back) = display_notes(&m, release);
            assert_eq!(notes.len(), 1, "{what}: {notes:?}");
            assert_eq!(notes[0].count(), Some(1), "{what}");
            assert_eq!(
                notes[0].subject(),
                Some(Subject::Owner(OwnerId::Style(id))),
                "{what}"
            );
            let message = notes[0].message();
            assert!(message.contains("saved style"), "{what}: {message}");
            assert!(message.contains(field), "{what}: {message}");
            assert_eq!(
                back.styles[0].settings, control.styles[0].settings,
                "{what}: the read value"
            );
        }
    }
}

/// One style counts once, however many of its item-less fields differ.
#[test]
fn a_saved_style_with_both_kinds_of_field_counts_once() {
    let mut m = styled();
    edit_styles(&mut m, |r| {
        r.fog_start_m = 5.0;
        r.display_text = Some(false);
        r.dashes = Some(false);
    });
    for release in [Release::R2027, Release::R2017] {
        let (notes, _) = display_notes(&m, release);
        one(&notes, Some(1), release);
    }
}

/// The values `sketchup_default()` hands out for the five give no note on a
/// saved style.
#[test]
fn the_default_option_display_settings_give_no_note() {
    let mut m = styled();
    edit_styles(&mut m, |r| {
        r.edge_type = Some(0);
        r.display_text = Some(true);
        r.display_dimensions = Some(true);
    });
    for release in [Release::R2027, Release::R2017] {
        let (notes, _) = display_notes(&m, release);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
    }
}

/// The edges mode is the value of style item 1000, which both writers keep
/// on a saved style: it is written and gets no note.
#[test]
fn the_edges_mode_of_a_saved_style_is_written_without_a_note() {
    let witness = Model::parse(&common::corpus_bytes("2027/j-ro-edge-mode-2.skp"));
    let witness = witness.expect("the file reads");
    let mode = witness.rendering().expect("settings").edges_mode;
    assert_eq!(mode, Some(2), "the premise");
    for release in [Release::R2027, Release::R2017] {
        let mut m = styled();
        edit_styles(&mut m, |r| {
            r.edges = true;
            r.edges_mode = Some(2);
        });
        let (notes, _) = display_notes(&m, release);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");

        let written = m.to_bytes(&options(release)).expect("a write");
        let read = Model::parse(&written.bytes).expect("the file reads");
        let held = |m: &Model| {
            let id = m.styles().next().expect("a style");
            m.style(id).expect("a style").settings().edges_mode
        };
        assert_eq!(held(&read), Some(2), "{release:?}: written");
        let (notes, _) = display_notes(&read, release);
        assert!(notes.is_empty(), "{release:?} unedited: {notes:?}");
    }
}

// ------------------------- a release without styles (rulings R22.6)

/// At releases 3 to 5 the style is left out whole: one note says so, and its
/// display settings are not reported again.
#[test]
fn a_style_left_out_of_a_release_is_noted_once() {
    let mut settings = RenderingOptions::sketchup_default();
    settings.fog_start_m = 5.0;
    let mut m = Model::new();
    m.add_style("A", settings).expect("a style");
    for release in [Release::R3, Release::R4, Release::R5] {
        let (lacks, _) = noted(&m, release, NoteKind::ReleaseLacks(Capability::Styles));
        one(&lacks, Some(1), release);
        let (notes, _) = noted(&m, release, NoteKind::StyleSettings);
        assert!(notes.is_empty(), "{release:?}: {notes:?}");
    }
    // The first release with styles reports the display setting.
    let (lacks, _) = noted(&m, Release::R6, NoteKind::ReleaseLacks(Capability::Styles));
    assert!(lacks.is_empty(), "{lacks:?}");
    let (notes, _) = display_notes(&m, Release::R6);
    one(&notes, Some(1), Release::R6);
}

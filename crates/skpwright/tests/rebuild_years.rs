//! Writing to a row of the build table (design decisions 14 to 21): every
//! committed save of 2021 to 2025 rebuilt from its model at its own row and
//! at every row with identical rule values, the seven release targets from
//! the 2017 corpus, and the features a row drops.

#[path = "common/build_table.rs"]
mod build_table;
mod common;
#[path = "common/conformance.rs"]
mod conformance;

use std::path::PathBuf;

use conformance::{
    assert_rebuilt, assert_written, identical, is_web, row, row_of, rule_values, Row, ROWS,
};
use skpwright::unstable::raw::{PageEnvironment, RawModel as Model};
use skpwright::unstable::{ArchiveDocument as Document, ArchiveTarget, Build, StreamDocument};
use skpwright::Note;
use skpwright::{Feature, Owner, PbrMaterial, Release, Value, WriteEnv};

fn env() -> WriteEnv {
    WriteEnv::new(1_800_000_000, 11)
}

fn corpus(dir: &str) -> Vec<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(dir);
    let mut out: Vec<String> = std::fs::read_dir(path)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".skp") && !n.contains('~'))
        .map(|n| format!("{dir}/{n}"))
        .collect();
    out.sort();
    out
}

fn saves() -> Vec<String> {
    (2021..=2025).flat_map(|y| corpus(&y.to_string())).collect()
}

/// The row of the table a `Build` writes, told from the file it writes:
/// `Build` names a row and nothing else.
fn row_written(probe: &Model, b: Build) -> &'static Row {
    let (bytes, _) = probe
        .to_archive_with(ArchiveTarget::Build(b), env())
        .unwrap();
    let m = Model::parse(&bytes).unwrap();
    let rev = m.revision().expect("revision");
    row(&m.version, rev, is_web(&m)).unwrap_or_else(|| {
        panic!(
            "the writer has a row no save shows: {} r{rev} web={}",
            m.version,
            is_web(&m)
        )
    })
}

/// Every row of the writer, with the row of the table it is.
fn writer_rows() -> Vec<(Build, &'static Row)> {
    let probe = common::model("2017/box.skp");
    let out: Vec<_> = Build::rows()
        .iter()
        .map(|&b| (b, row_written(&probe, b)))
        .collect();
    for (i, (_, r)) in out.iter().enumerate() {
        assert!(
            !out[..i].iter().any(|(_, q)| std::ptr::eq(*q, *r)),
            "two rows write {} web={}",
            r.label,
            r.web
        );
    }
    out
}

/// Decision 14's public targets.
const TARGETS: [(Release, &str, u16, bool); 7] = [
    (Release::R2021, "21.1.332", 11, false),
    (Release::R2022, "22.0.354", 13, false),
    (Release::R2023, "23.1.315", 13, false),
    (Release::R2024, "24.0.594", 14, false),
    (Release::R2025, "25.0.634", 17, false),
    (Release::R2026, "26.2.0", 17, true),
    (Release::R2027, "27.0.267", 18, false),
];

#[test]
fn each_release_names_the_row_of_the_table() {
    let probe = common::model("2017/box.skp");
    for (release, label, revision, web) in TARGETS {
        let b = Build::of_release(release).unwrap();
        assert!(std::ptr::eq(
            row_written(&probe, b),
            row(label, revision, web).unwrap()
        ));
        assert!(Build::rows().contains(&b), "{label}");
    }
    for release in Release::STREAM {
        assert!(Build::of_release(release).is_none());
        let err = probe
            .to_archive_with(ArchiveTarget::Release(release), env())
            .unwrap_err()
            .to_string();
        assert!(err.contains("2021"), "{err}");
    }
}

#[test]
fn a_model_names_its_own_row() {
    let probe = common::model("2017/box.skp");
    let rows = writer_rows();
    for f in saves() {
        let m = common::model(&f);
        let own = row_of(&m).unwrap();
        let b = Build::of_model(&m).unwrap_or_else(|| panic!("{f}: no row"));
        assert!(std::ptr::eq(row_written(&probe, b), own), "{f}");
        assert!(rows.iter().any(|(x, _)| *x == b), "{f}");
    }
    // A label and revision that no save shows name no row, nor does a
    // stream model.
    for f in [
        "2027/rev-ver-25.skp",
        "2027/rev-r74-0-box.skp",
        "2017/box.skp",
    ] {
        assert!(Build::of_model(&common::model(f)).is_none(), "{f}");
    }
}

#[test]
fn every_committed_save_rebuilds_at_its_row_and_the_identical_ones() {
    let rows = writer_rows();
    let mut n = 0;
    for f in saves() {
        let original = common::corpus_bytes(&f);
        let m = common::model(&f);
        let own = row_of(&m).unwrap();
        assert!(
            rows.iter().any(|(_, r)| std::ptr::eq(*r, own)),
            "{f}: no writer row"
        );
        let before = rule_values(&original);
        for &(b, r) in &rows {
            if !identical(own, r) {
                continue;
            }
            let what = format!("{f} at {} web={}", r.label, r.web);
            let (bytes, _) = m
                .to_archive_with(ArchiveTarget::Build(b), env())
                .unwrap_or_else(|e| panic!("{what}: {e}"));
            let back = assert_rebuilt(&m, &original, &bytes, r, &what);
            assert_eq!(back.features_used(), m.features_used(), "{what}");
            let after = rule_values(&bytes);
            for (rule, value) in &before {
                if let Some(x) = value {
                    assert_eq!(after.get(rule), Some(&Some(*x)), "{what}: {rule}");
                }
            }
            n += 1;
        }
    }
    assert!(n >= saves().len(), "{n}");
}

/// Defect 3: a revision 8 model keeps its properties without `IsLive`.
#[test]
fn a_revision_8_save_is_rebuilt_without_is_live() {
    let m = common::model("2021/battery_door.skp");
    assert_eq!(conformance::is_live(&m), Some(false));
    let b = Build::of_model(&m).unwrap();
    let (bytes, _) = m.to_archive_with(ArchiveTarget::Build(b), env()).unwrap();
    assert_eq!(
        conformance::is_live(&Model::parse(&bytes).unwrap()),
        Some(false)
    );
}

fn stream_models() -> Vec<String> {
    let mut out = corpus("2017");
    out.push("third-party/theater-2017.skp".into());
    out
}

/// Each release from each 2017 model: the library's two entry points give
/// the bytes of the release target (decision 16), which conform.
#[test]
fn every_2017_model_writes_as_each_release() {
    for f in stream_models() {
        let m = common::model(&f);
        for (release, label, revision, web) in TARGETS {
            let what = format!("{f} to {label}");
            let (bytes, _) = m
                .to_archive_with(ArchiveTarget::Release(release), env())
                .unwrap_or_else(|e| panic!("{what}: {e}"));
            let again = m
                .to_bytes(&skpwright::WriteOptions::new().release(release).env(env()))
                .unwrap_or_else(|e| panic!("{what}: {e}"))
                .bytes;
            assert!(bytes == again, "{what}: to_bytes differs");
            assert_written(&m, &bytes, row(label, revision, web).unwrap(), &what);
        }
    }
}

#[test]
fn write_writes_the_release() {
    let m = common::model("2017/box.skp");
    let dir = std::env::temp_dir().join(format!("skpwright-write-as-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("box.skp");
    m.write(
        &path,
        &skpwright::WriteOptions::new()
            .release(Release::R2023)
            .env(env()),
    )
    .unwrap();
    let back = Model::read(&path).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(back.version, "{23.1.315}");
    assert_eq!(back.release(), Some(Release::R2023));
}

/// Decision 18: what a row does not hold is dropped with a note; a gated
/// record is not.
#[test]
fn a_row_drops_what_it_does_not_hold_with_a_note() {
    let m = common::model("2027/f-hatch-pattern.skp");
    for (release, label, revision, web) in TARGETS {
        let (bytes, notes) = m
            .to_archive_with(ArchiveTarget::Release(release), env())
            .unwrap();
        let back = Model::parse(&bytes).unwrap();
        let noted = notes
            .iter()
            .any(|n| n.message().to_lowercase().contains("hatch"));
        if release == Release::R2027 {
            assert!(!noted, "{notes:?}");
            assert_eq!(back.features_used(), m.features_used());
        } else {
            assert!(noted, "{label}: {notes:?}");
            assert!(back.features_used().is_empty(), "{label}");
        }
        let v = conformance::violations(
            &bytes,
            row(label, revision, web).unwrap(),
            conformance::Mode::Written { input: &m },
        );
        assert!(v.is_empty(), "{label}: {v:?}");
    }
    // A model with nothing to drop is written without notes of a drop.
    let plain = common::model("2017/box.skp");
    for (release, ..) in TARGETS {
        let (_, notes) = plain
            .to_archive_with(ArchiveTarget::Release(release), env())
            .unwrap();
        assert!(
            !notes.iter().any(|n| n.message().contains("hatch")),
            "{release:?}: {notes:?}"
        );
    }
}

/// The hatch list's own dictionaries go where hatch patterns do: the list
/// is a record of 2027.
#[test]
fn a_row_without_hatch_patterns_drops_the_dictionaries_of_their_list() {
    let m = common::model("2027/n-attr-hatchpatterns.skp");
    assert!(m.features.hatch_patterns.is_empty());
    for (release, label, ..) in TARGETS {
        let (bytes, notes) = m
            .to_archive_with(ArchiveTarget::Release(release), env())
            .unwrap();
        let back = Model::parse(&bytes).unwrap();
        let held = release == Release::R2027;
        let listed = |m: &Model| {
            m.dictionaries
                .iter()
                .any(|a| a.owner == Owner::HatchPatterns)
        };
        assert_eq!(listed(&back), held, "{label}");
        assert_eq!(
            notes.iter().any(|n| n.message().contains("hatch patterns")),
            !held,
            "{label}: {notes:?}"
        );
    }
}

/// The notes of a write of `m` as `target`.
fn notes_of(m: &Model, target: ArchiveTarget) -> Vec<Note> {
    m.to_archive_with(target, env()).unwrap().1
}

/// The default section fill style (style setting 7020) is noted once, as the
/// feature, when it is on, and never when it is off: `Some(false)` is the
/// value a style without the setting takes.
#[test]
fn default_section_fill_style_is_noted_once_and_only_when_on() {
    let off = common::model("2027/f-hatch-pattern.skp");
    for (release, label, ..) in TARGETS {
        let notes = notes_of(&off, ArchiveTarget::Release(release));
        assert!(
            !notes.iter().any(|n| n.message().contains("7020")),
            "{label}: {notes:?}"
        );
        assert!(
            !notes
                .iter()
                .any(|n| n.message().contains("default section fill style")),
            "{label}: {notes:?}"
        );
    }
    let on = common::model("2027/j-sec-defaultfill.skp");
    for (release, label, ..) in TARGETS {
        let notes = notes_of(&on, ArchiveTarget::Release(release));
        assert!(
            !notes.iter().any(|n| n.message().contains("7020")),
            "{label}: {notes:?}"
        );
        let feature = notes
            .iter()
            .filter(|n| n.message().contains("default section fill style"))
            .count();
        assert_eq!(
            feature,
            usize::from(release != Release::R2027),
            "{label}: {notes:?}"
        );
    }
}

/// The horizon color (style setting 4007) is held by the current view's
/// `0x733c` record from 2021, so a row of 2021 and 2022 that drops it from
/// the style document does not drop the view's value and notes nothing for
/// the view. A style's own horizon color is still noted.
#[test]
fn horizon_colour_of_the_view_is_not_noted_where_its_record_holds_it() {
    let full = common::model("2027/j-horizon.skp");
    let mut view_only = full.clone();
    for s in &mut view_only.styles {
        s.settings.horizon_color = None;
        s.items.retain(|x| x.id != 4007);
    }
    for release in [Release::R2021, Release::R2022] {
        let notes = notes_of(&view_only, ArchiveTarget::Release(release));
        assert!(
            !notes.iter().any(|n| n.message().contains("4007")),
            "{release:?}: {notes:?}"
        );
    }
}

/// The attribute dictionaries of the environment list are dropped before
/// 2027 with a note, as the dictionaries of hatch patterns are; 2027 holds
/// them and notes nothing.
#[test]
fn environment_list_dictionaries_are_noted_before_2027() {
    let m = common::model("2027/n-attr-environments.skp");
    let owned = |m: &Model| {
        m.dictionaries
            .iter()
            .filter(|a| a.owner == Owner::Environments)
            .count()
    };
    assert!(
        owned(&m) > 0,
        "the corpus file holds environment dictionaries"
    );
    for (release, label, ..) in TARGETS {
        let (bytes, notes) = m
            .to_archive_with(ArchiveTarget::Release(release), env())
            .unwrap();
        let back = Model::parse(&bytes).unwrap();
        let noted = notes.iter().any(|n| n.message().contains("dictionaries"));
        if release == Release::R2027 {
            assert!(!noted, "{label}: {notes:?}");
            assert_eq!(owned(&back), owned(&m), "{label}");
        } else {
            assert!(noted, "{label}: {notes:?}");
            assert_eq!(owned(&back), 0, "{label}");
        }
    }
}

/// Decision 18: an ambient occlusion setting a row lacks is noted when it
/// is not the default.
#[test]
fn a_row_without_an_ambient_occlusion_setting_notes_it() {
    let noted = |m: &Model, release| {
        notes_of(m, ArchiveTarget::Release(release))
            .iter()
            .any(|n| n.message().contains("ambient occlusion"))
    };
    let full = common::model("2027/g-render-ao.skp");
    for (release, ..) in TARGETS {
        let lacks = !matches!(release, Release::R2026 | Release::R2027);
        assert_eq!(noted(&full, release), lacks, "{release:?}");
    }
    // On, distance and intensity alone are held from 2024.
    let mut first = full.clone();
    for ro in first
        .rendering
        .iter_mut()
        .chain(first.styles.iter_mut().map(|s| &mut s.settings))
        .chain(first.scenes.iter_mut().filter_map(|s| s.rendering.as_mut()))
    {
        ro.ambient_occlusion_color_enabled = None;
        ro.ambient_occlusion_color = None;
        ro.ambient_occlusion_multiplier = None;
    }
    let plain = common::model("2017/box.skp");
    for (release, ..) in TARGETS {
        let lacks = matches!(release, Release::R2021 | Release::R2022 | Release::R2023);
        assert_eq!(noted(&first, release), lacks, "{release:?}");
        assert!(!noted(&plain, release), "{release:?}");
    }
}

/// Decision 18: a row before revision 11 holds no `IsLive`; a model that
/// says it is live is told so.
#[test]
fn a_row_without_is_live_notes_a_live_model() {
    let mut m = common::model("2017/box.skp");
    let properties = m
        .dictionaries
        .iter_mut()
        .filter(|a| a.owner == Owner::Model)
        .flat_map(|a| &mut a.dictionaries)
        .find(|d| d.name == "ModelProperties")
        .expect("box holds the model properties");
    properties.entries.retain(|(k, _)| k != "IsLive");
    properties
        .entries
        .push(("IsLive".into(), Value::Bool(false)));
    let mut live = m.clone();
    for d in live
        .dictionaries
        .iter_mut()
        .flat_map(|a| &mut a.dictionaries)
    {
        for (k, v) in &mut d.entries {
            if k == "IsLive" {
                *v = Value::Bool(true);
            }
        }
    }
    let mut without = 0;
    for (b, row) in writer_rows() {
        let target = ArchiveTarget::Build(b);
        let noted = |m| {
            notes_of(m, target)
                .iter()
                .any(|n| n.message().contains("IsLive"))
        };
        assert_eq!(noted(&live), row.revision == 8, "{}", row.label);
        assert!(!noted(&m), "{}", row.label);
        without += usize::from(row.revision == 8);
    }
    assert!(without > 0);
}

#[test]
fn the_table_has_the_target_rows() {
    for (_, label, revision, web) in TARGETS {
        assert!(row(label, revision, web).unwrap().saves >= 3, "{label}");
    }
    assert!(ROWS.len() >= 7);
}

/// A named style is written with the default section fill style off by every
/// row, those of 2027 too, and that is noted once, also when the view has it
/// on. The view alone on is held by 2027 without a note.
#[test]
fn default_section_fill_style_of_a_style_is_noted_once() {
    let on = common::model("2027/j-sec-defaultfill.skp");
    let mut style_only = on.clone();
    for r in style_only.rendering.iter_mut().chain(
        style_only
            .scenes
            .iter_mut()
            .filter_map(|s| s.rendering.as_mut()),
    ) {
        r.default_section_fill_style = Some(false);
    }
    let mut other = style_only.styles[0].clone();
    other.name = "Other".into();
    other.settings.default_section_fill_style = Some(true);
    style_only.styles.push(other);
    let mut both = on.clone();
    both.styles.push(style_only.styles.last().unwrap().clone());
    let noted = |m: &Model, release| {
        notes_of(m, ArchiveTarget::Release(release))
            .iter()
            .filter(|n| n.message().contains("default section fill style"))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert!(noted(&on, Release::R2027).is_empty());
    for (release, label, ..) in TARGETS {
        let notes = noted(&style_only, release);
        assert_eq!(notes.len(), 1, "{label}: {notes:?}");
        assert!(
            notes.iter().all(|n| n.message().contains("1 left out")),
            "{notes:?}"
        );
        let notes = noted(&both, release);
        assert_eq!(notes.len(), 1, "{label}: {notes:?}");
    }
}

/// The 2025 row drops the occlusion texture and leaves no map in use
/// without it.
#[test]
fn a_dropped_occlusion_texture_is_not_left_in_use() {
    let m = common::model("2027/g-pbr-full.skp");
    let p = &m.features.material_pbr[0].1;
    assert!(p.enable_occlusion && p.occlusion.is_some());
    let (bytes, notes) = m
        .to_archive_with(ArchiveTarget::Release(Release::R2025), env())
        .unwrap();
    let back = Model::parse(&bytes).unwrap();
    let p = &back.features.material_pbr[0].1;
    assert_eq!(p.occlusion, None);
    assert!(!p.enable_occlusion);
    assert!(
        notes
            .iter()
            .any(|n| n.message().contains("physically based material attributes")),
        "{notes:?}"
    );
}

/// A page that does not save the environment property, in a model with no
/// environments, uses none: the model stays at revision 17, nothing is
/// noted, and the saved-properties mask stays as read.
#[test]
fn an_unchecked_page_environment_without_environments_is_no_feature() {
    let mut m = common::model("2025/genuine_scenes_2025.skp");
    assert!(m.features.environments.is_empty());
    m.scenes[0].saved.0 &= !0x200;
    let unchecked = PageEnvironment {
        saved: false,
        ..PageEnvironment::default()
    };
    m.features.scene_environment = vec![(0, unchecked)];
    assert!(!m.features_used().contains(&Feature::PageEnvironments));
    assert_eq!(m.min_revision(), 17);
    for target in TARGETS
        .iter()
        .map(|t| ArchiveTarget::Release(t.0))
        .chain([ArchiveTarget::ByContent])
    {
        let (bytes, notes) = m.to_archive_with(target, env()).unwrap();
        assert!(
            !notes
                .iter()
                .any(|n| n.message().contains("page environments")),
            "{target:?}: {notes:?}"
        );
        let back = Model::parse(&bytes).unwrap();
        assert_eq!(back.scenes[0].saved.0 & 0x200, 0, "{target:?}");
        assert!(back.diagnostics.is_empty(), "{:?}", back.diagnostics);
    }
    // The stream writer takes the same predicate: no page-environment note.
    let doc = StreamDocument::from_model_with(&m, Release::R2017, env()).unwrap();
    assert!(
        !doc.notes()
            .iter()
            .any(|n| n.message().contains("page environments")),
        "R2017: {:?}",
        doc.notes()
    );
    // With an environment in the model the page's choice is a feature.
    let m = common::model("2027/k-page-env-use-off.skp");
    assert!(m.features_used().contains(&Feature::PageEnvironments));
}

/// An attribute of `mat:material` the reader does not know does not make a
/// material physically based; content of `mat:pbrMR` does. The attribute
/// is kept where it was, and noted where it is dropped.
#[test]
fn an_unknown_material_attribute_is_not_physically_based() {
    let mut m = common::model("2027/m-plain.skp");
    let attrs = vec![("future".to_string(), "1".to_string())];
    m.features.material_pbr = vec![(
        0,
        PbrMaterial {
            other_material_attrs: attrs.clone(),
            ..PbrMaterial::default()
        },
    )];
    assert!(!m.features_used().contains(&Feature::PbrMaterials));
    for (release, label, ..) in TARGETS {
        let (bytes, notes) = m
            .to_archive_with(ArchiveTarget::Release(release), env())
            .unwrap();
        let held = matches!(release, Release::R2026 | Release::R2027);
        assert_eq!(
            notes.iter().any(|n| n
                .message()
                .contains("physically based material attributes; 1 ")),
            !held,
            "{label}: {notes:?}"
        );
        let back = Model::parse(&bytes).unwrap();
        let kept = back
            .features
            .material_pbr
            .iter()
            .any(|(_, p)| p.other_material_attrs == attrs);
        assert_eq!(kept, held, "{label}");
        let doc = skpwright::unstable::ArchiveDocument::open(&bytes).unwrap();
        let written = doc.entry_names().into_iter().any(|n| {
            n.ends_with("material.xml")
                && String::from_utf8_lossy(doc.entry(n).unwrap()).contains("future=")
        });
        assert_eq!(written, held, "{label}");
    }
    m.features.material_pbr[0].1.other_pbr_attrs = attrs;
    assert!(m.features_used().contains(&Feature::PbrMaterials));
}

/// The entry names of `bytes` and whether any material definition of it
/// names an occlusion map.
fn occlusion_in(bytes: &[u8], image: &str) -> (bool, bool) {
    let doc = skpwright::unstable::ArchiveDocument::open(bytes).unwrap();
    let names = doc.entry_names();
    let xml = names.iter().any(|n| {
        n.ends_with("material.xml") && {
            let t = String::from_utf8_lossy(doc.entry(n).unwrap());
            t.contains("occlusion_texture") || t.contains("<mat:enable_occlusion>1<")
        }
    });
    let entry = names.iter().any(|n| n.ends_with(image));
    (xml, entry)
}

/// An occlusion map is in the 2027 files alone: the 2026 row leaves it and
/// its image out with a note, 2027 keeps it, and a write by content of a
/// model read at revision 17 chooses revision 18 for it.
#[test]
fn an_occlusion_map_is_held_from_2027_alone() {
    let m = common::model("2027/g-pbr-full.skp");
    let p = &m.features.material_pbr[0].1;
    assert!(p.enable_occlusion && p.occlusion.is_some());
    let image = p
        .occlusion
        .as_ref()
        .unwrap()
        .path
        .trim_start_matches("./")
        .to_string();
    assert!(m.features_used().contains(&Feature::OcclusionMaps));
    assert_eq!(m.min_revision(), 18);

    let target = |t| m.to_archive_with(t, env()).unwrap();
    let (bytes, notes) = target(ArchiveTarget::Release(Release::R2027));
    assert_eq!(occlusion_in(&bytes, &image), (true, true));
    assert!(
        !notes.iter().any(|n| n.message().contains("occlusion map")),
        "{notes:?}"
    );

    for release in [Release::R2025, Release::R2026] {
        let (bytes, notes) = target(ArchiveTarget::Release(release));
        let (xml, entry) = occlusion_in(&bytes, &image);
        assert!(!xml && !entry, "{release:?}");
        let note = if release == Release::R2026 {
            "release 2026 does not hold occlusion maps; 1 left out"
        } else {
            "release 2025 does not hold some physically based material attributes; 1 materials written without them"
        };
        assert_eq!(
            notes.iter().filter(|n| n.message() == note).count(),
            1,
            "{notes:?}"
        );
        if release == Release::R2025 {
            assert!(
                !notes.iter().any(|n| n.message().contains("occlusion maps")),
                "{notes:?}"
            );
        }
        let back = Model::parse(&bytes).unwrap();
        assert!(back.features.material_pbr[0].1.occlusion.is_none());
        assert!(!back.features.material_pbr[0].1.enable_occlusion);
    }

    // By content, a model read at revision 17 is written at 18 for it.
    let mut old = m.clone();
    old.revision = Some(17);
    let (bytes, notes) = target_of(&old, ArchiveTarget::ByContent);
    assert_eq!(Model::parse(&bytes).unwrap().revision(), Some(18));
    assert_eq!(occlusion_in(&bytes, &image), (true, true));
    assert!(notes.is_empty(), "{notes:?}");
}

fn target_of(m: &Model, t: ArchiveTarget) -> (Vec<u8>, Vec<Note>) {
    m.to_archive_with(t, env()).unwrap()
}

/// A JPEG model preview: the leading bytes are what the writer looks at.
const JPEG: &[u8] = &[
    0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01,
    0x00, 0x01, 0x00, 0x00, 0xFF, 0xD9,
];

/// A model preview of a kind no row holds.
const BMP: &[u8] = b"BM\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00";

fn with_thumbnail(bytes: &[u8]) -> Model {
    let mut m = common::model("2017/box.skp");
    m.thumbnail = Some(bytes.to_vec());
    m
}

/// The model preview entry the write stores at `b`, and the write's notes.
fn preview_at(model: &Model, b: Build) -> (Option<Vec<u8>>, Vec<Note>) {
    let (bytes, notes) = model
        .to_archive_with(ArchiveTarget::Build(b), env())
        .unwrap();
    let doc = Document::open(&bytes).unwrap();
    (
        doc.entry("meta/model_thumbnail.png").map(<[u8]>::to_vec),
        notes,
    )
}

#[test]
fn a_png_model_preview_is_written_unchanged_at_every_row() {
    let png = b"\x89PNG\r\n\x1a\n-png-preview".to_vec();
    let m = with_thumbnail(&png);
    for (b, row) in writer_rows() {
        let (preview, _) = preview_at(&m, b);
        assert_eq!(preview.as_deref(), Some(png.as_slice()), "{}", row.label);
    }
}

/// Decision: a JPEG preview is written unchanged at every row of 25, the
/// desktop build that holds one; it is recognized by its leading bytes.
#[test]
fn a_jpeg_model_preview_is_written_unchanged_at_the_rows_of_25() {
    let m = with_thumbnail(JPEG);
    let mut seen = 0;
    for (b, row) in writer_rows() {
        if !row.label.starts_with("25.") {
            continue;
        }
        seen += 1;
        let (preview, notes) = preview_at(&m, b);
        assert_eq!(preview.as_deref(), Some(JPEG), "{}", row.label);
        assert!(
            !notes.iter().any(|n| n.message().contains("JPEG")),
            "{}: {notes:?}",
            row.label
        );
    }
    assert!(seen > 0, "the writer has no row of 25");
}

/// The records of a tagged record list: `u16 tag | u32 len | payload`.
fn records(mut b: &[u8]) -> Vec<(u16, &[u8])> {
    let mut out = Vec::new();
    while b.len() >= 6 {
        let tag = u16::from_le_bytes([b[0], b[1]]);
        let len = u32::from_le_bytes([b[2], b[3], b[4], b[5]]) as usize;
        out.push((tag, &b[6..6 + len]));
        b = &b[6 + len..];
    }
    out
}

/// What `meta.dat` declares of the image under `tag`: its type, and its
/// JPEG quality where it has one.
fn declared(file: &[u8], tag: u16) -> (Vec<u8>, Option<Vec<u8>>) {
    let doc = Document::open(file).unwrap();
    let meta = records(doc.entry("meta/meta.dat").unwrap())[0].1;
    let image = records(meta).into_iter().find(|r| r.0 == tag).unwrap().1;
    let fields = records(records(image)[0].1);
    let field = |t: u16| fields.iter().find(|r| r.0 == t).map(|r| r.1.to_vec());
    (field(0x2329).unwrap(), field(0x232C))
}

/// §16: the confirmed `25.0.634` saves with a JPEG preview declare it as
/// type 1 at quality 90, and every PNG preview as type 4 with no quality.
#[test]
fn a_model_preview_is_declared_by_the_kind_of_its_bytes() {
    let jpeg = (
        1u32.to_le_bytes().to_vec(),
        Some(90u32.to_le_bytes().to_vec()),
    );
    let png = (4u32.to_le_bytes().to_vec(), None);
    let mut m = common::model("2017/box.skp");
    let png_bytes = b"\x89PNG\r\n\x1a\n-png-preview".to_vec();
    for (b, row) in writer_rows() {
        let at_25 = row.label.starts_with("25.");
        for (thumbnail, preview) in [(JPEG, png_bytes.as_slice()), (&png_bytes, JPEG)] {
            m.thumbnail = Some(thumbnail.to_vec());
            m.preview = Some(preview.to_vec());
            let file = m.to_archive_with(ArchiveTarget::Build(b), env()).unwrap().0;
            for (tag, bytes) in [(0x0067, thumbnail), (0x0068, preview)] {
                let expected = if bytes == JPEG && at_25 { &jpeg } else { &png };
                assert_eq!(&declared(&file, tag), expected, "{} {tag:x}", row.label);
            }
        }
    }
}

/// A JPEG preview at a row that holds none is left out, with a note that
/// says so and does not claim the format is PNG-only.
#[test]
fn a_jpeg_model_preview_is_left_out_with_a_note_at_the_other_rows() {
    let m = with_thumbnail(JPEG);
    let mut seen = 0;
    for (b, row) in writer_rows() {
        if row.label.starts_with("25.") {
            continue;
        }
        seen += 1;
        let (preview, notes) = preview_at(&m, b);
        let preview = preview.unwrap_or_else(|| panic!("{}: no entry", row.label));
        assert!(preview.starts_with(b"\x89PNG"), "{}", row.label);
        assert_ne!(preview, JPEG, "{}", row.label);
        let note = notes
            .iter()
            .find(|n| n.message().contains("JPEG"))
            .unwrap_or_else(|| panic!("{}: {notes:?}", row.label));
        assert!(note.message().contains("left out"), "{}: {note}", row.label);
        assert!(
            note.message()
                .contains("no confirmed save of this row holds a JPEG preview"),
            "{}: {note}",
            row.label
        );
        assert!(!note.message().contains("PNG"), "{}: {note}", row.label);
    }
    assert!(seen > 0);
}

/// A preview of any other kind is left out at every row, with a note.
#[test]
fn a_model_preview_of_another_kind_is_left_out_at_every_row() {
    let m = with_thumbnail(BMP);
    for (b, row) in writer_rows() {
        let (preview, notes) = preview_at(&m, b);
        let preview = preview.unwrap_or_else(|| panic!("{}: no entry", row.label));
        assert!(preview.starts_with(b"\x89PNG"), "{}", row.label);
        assert!(
            notes.iter().any(|n| n.message().contains("left out")),
            "{}: {notes:?}",
            row.label
        );
    }
}

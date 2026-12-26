//! The writer and reader defects of design §1.5 that show through the
//! content-selected write (`ArchiveTarget::ByContent`): features promoted to
//! revision 18, physically based materials reported without a block, and
//! the unit name. `IsLive` on a rebuild is in `rebuild_years.rs`.

#[path = "common/build_table.rs"]
mod build_table;
mod common;
#[path = "common/conformance.rs"]
mod conformance;

use std::path::PathBuf;

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument as Document, ArchiveTarget};
use skpwright::Note;
use skpwright::{Feature, Release, WriteEnv};

fn env() -> WriteEnv {
    WriteEnv::new(1_800_000_000, 11)
}

fn saves() -> Vec<String> {
    let mut out = Vec::new();
    for year in 2021..=2025 {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../corpus/{year}"));
        for e in std::fs::read_dir(&dir).unwrap() {
            let name = e.unwrap().file_name().into_string().unwrap();
            if name.ends_with(".skp") {
                out.push(format!("{year}/{name}"));
            }
        }
    }
    out.sort();
    out
}

/// What a `pbrMR` block holds when nothing was set on it: each element's
/// text in the blocks SketchUp writes for every material from 25 on.
const PBR_DEFAULTS: &[(&str, &str)] = &[
    ("enable_metalness", "0"),
    ("enable_roughness", "0"),
    ("roughness_texture_invert", "0"),
    ("enable_normal", "0"),
    ("enable_occlusion", "0"),
    ("metallicFactor", "1"),
    ("roughnessFactor", "1"),
    ("normalMapStyle", "1"),
    ("normalScale", "1"),
    ("occlusionStrength", "1"),
    ("baseColorFactor", "4294967295"),
];

/// Whether a `material.xml` is physically based (decision 13): its `pbrMR`
/// block holds a value other than the default, or a texture.
fn is_pbr(xml: &str) -> bool {
    let Some(start) = xml.find("<mat:pbrMR") else {
        return false;
    };
    let block = &xml[start..];
    let block = &block[..block.find("</mat:pbrMR>").unwrap_or(0)];
    block.split("<mat:").skip(2).any(|element| {
        let name_end = element
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .unwrap_or(element.len());
        let name = &element[..name_end];
        if name.ends_with("_texture") {
            return true;
        }
        let text = element
            .split_once('>')
            .and_then(|(_, rest)| rest.split_once('<'))
            .map(|(text, _)| text);
        !PBR_DEFAULTS
            .iter()
            .any(|&(n, v)| n == name && Some(v) == text)
    })
}

/// The number of physically based materials of a file, by its XML.
fn pbr_materials(bytes: &[u8]) -> usize {
    let doc = Document::open(bytes).unwrap();
    doc.entry_names()
        .iter()
        .filter(|n| n.ends_with("/material.xml"))
        .filter(|n| is_pbr(&String::from_utf8_lossy(doc.entry(n).unwrap())))
        .count()
}

#[test]
fn only_a_material_with_a_set_pbr_block_is_physically_based() {
    let mut wrong = Vec::new();
    let authored = ["2027/f-material-pbr.skp", "2027/g-pbr-full.skp"];
    for f in saves()
        .into_iter()
        .chain(authored.iter().map(|f| f.to_string()))
    {
        let expected = pbr_materials(&common::corpus_bytes(&f));
        assert_eq!(expected > 0, authored.contains(&f.as_str()), "{f}");
        // A default block may be listed; it is not counted as the feature,
        // nor in the note of a release that lacks the feature.
        let m = common::model(&f);
        let used = m.features_used().contains(&Feature::PbrMaterials);
        let env = WriteEnv::new(1_800_000_000, 11);
        let (_, notes) = m
            .to_archive_with(ArchiveTarget::Release(Release::R2024), env)
            .unwrap();
        let noted: Vec<&Note> = notes
            .iter()
            .filter(|n| n.message().contains("physically based"))
            .collect();
        let count = format!("; {expected} left out");
        let right = match noted[..] {
            [] => expected == 0,
            [n] => expected > 0 && n.message().ends_with(&count),
            _ => false,
        };
        if used != (expected > 0) || !right {
            wrong.push(format!("{f}: {expected} set, used {used}, notes {noted:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn an_old_save_is_not_promoted_to_revision_18() {
    let mut promoted = Vec::new();
    for f in saves() {
        let m = common::model(&f);
        let (bytes, _) = m.to_archive_with(ArchiveTarget::ByContent, env()).unwrap();
        let back = Model::parse(&bytes).unwrap();
        if m.min_revision() != 17 || back.version != "{26.2.0}" {
            promoted.push(format!(
                "{f}: {:?} as {} ({:?})",
                m.min_revision(),
                back.version,
                m.features_used()
            ));
        }
    }
    assert!(promoted.is_empty(), "{}", promoted.join("\n"));
}

#[test]
fn each_unit_is_spelled_as_saves_spell_it() {
    let base = common::model("2017/box.skp");
    for unit in 0..5 {
        let mut m = base.clone();
        m.units.length_unit = unit;
        let (bytes, _) = m.to_archive_with(ArchiveTarget::ByContent, env()).unwrap();
        let doc = Document::open(&bytes).unwrap();
        let meta = conformance::meta_dat(&doc).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&meta.fields[&0x6D]),
            conformance::unit_name(unit)
        );
        // Read back: the unit survives.
        let back = Model::parse(&bytes).unwrap();
        assert_eq!(back.units.length_unit, unit);
    }
}

//! The package's logic as plain functions, with no JavaScript types, so it
//! also compiles and is tested natively.

use skpwright::{Container, Document, Model, Release, WriteEnv};

/// The message for bytes that are neither container.
pub const NOT_SKETCHUP: &str = "not a SketchUp file";

/// What a file says about itself, without its model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    /// `"stream"` or `"archive"`.
    pub container: &'static str,
    /// The name of the release the file's version string names.
    pub target: Option<&'static str>,
    /// The file's version string.
    pub version: String,
    /// The model revision; the archive container only.
    pub revision: Option<u16>,
}

fn info(container: Container, version: String, revision: Option<u16>) -> Info {
    Info {
        container: match container {
            Container::Zip => "archive",
            _ => "stream",
        },
        target: of_file(container, &version),
        version,
        revision,
    }
}

/// Identify a file. No model is built: a stream file is read by its header
/// alone, an archive is opened as a [`Document`].
pub fn inspect(bytes: &[u8]) -> Result<Info, String> {
    match skpwright::detect_container(bytes) {
        Container::Stream => {
            let (version, _) = skpwright::header_info(bytes).ok_or(NOT_SKETCHUP)?;
            Ok(info(Container::Stream, version, None))
        }
        Container::Zip => {
            let doc = Document::open(bytes).map_err(|e| e.to_string())?;
            Ok(info(
                Container::Zip,
                doc.version().to_string(),
                doc.revision().map(|r| r.number()),
            ))
        }
        Container::Unknown => Err(NOT_SKETCHUP.into()),
    }
}

/// Read a file as [`Model::parse`] does: its model, and what [`inspect`]
/// says of it. Only the entries of an archive that the model takes are
/// read, so a damaged one it can do without does not refuse the file.
pub fn open(bytes: &[u8]) -> Result<(Info, Model), String> {
    if skpwright::detect_container(bytes) == Container::Unknown {
        return Err(NOT_SKETCHUP.into());
    }
    let model = Model::parse(bytes).map_err(|e| e.to_string())?;
    // A model of a revision newer than the library knows is read as the
    // newest known; the diagnostic keeps the file's own number.
    let newer = model.diagnostics.iter().find_map(|d| match d {
        skpwright::Diagnostic::NewerRevision { revision, .. } => Some(*revision),
        _ => None,
    });
    let info = info(
        model.container,
        model.version.clone(),
        newer.or_else(|| model.revision.map(|r| r.number())),
    );
    Ok((info, model))
}

/// The names of the releases a file can be written for, oldest first: 3 to
/// 8, then 2013 to 2027.
const NAMES: [&str; 21] = [
    "3", "4", "5", "6", "7", "8", "2013", "2014", "2015", "2016", "2017", "2018", "2019", "2020",
    "2021", "2022", "2023", "2024", "2025", "2026", "2027",
];

/// The releases of [`NAMES`], in its order.
fn releases() -> impl Iterator<Item = Release> {
    Release::ALL.into_iter().chain(Release::ARCHIVE)
}

/// The name of a release: `"3"` to `"8"`, or `"2013"` to `"2027"`.
pub fn name(release: Release) -> &'static str {
    releases()
        .position(|r| r == release)
        .map_or("", |i| NAMES[i])
}

/// The name of the release a file's version string names, when it is a
/// release of the file's container.
fn of_file(container: Container, version: &str) -> Option<&'static str> {
    Release::of_version(version)
        .filter(|r| r.container() == container)
        .map(name)
}

/// The name of the release a model is written for when none is named:
/// the latest, whatever the model.
pub const DEFAULT_TARGET: &str = "2027";

/// The names of every release, oldest first.
pub fn targets() -> Vec<String> {
    NAMES.iter().map(|n| n.to_string()).collect()
}

/// The release a name picks out: one of [`NAMES`], and nothing else.
pub fn target(name: &str) -> Result<Release, String> {
    if !NAMES.contains(&name) {
        return Err(unknown_target(name));
    }
    name.parse::<u32>()
        .ok()
        .and_then(Release::of_name)
        .ok_or_else(|| unknown_target(name))
}

/// The message for a name that is no target.
pub fn unknown_target(name: &str) -> String {
    format!("unknown target \"{name}\"")
}

/// A save time from a JavaScript number: whole seconds that fit a `u32`.
pub fn unix_time(seconds: f64) -> Result<u32, String> {
    if seconds.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&seconds) {
        Ok(seconds as u32)
    } else {
        Err(format!(
            "unixTime must be a whole number of seconds from 0 to {}, not {seconds}",
            u32::MAX
        ))
    }
}

/// The stored thumbnail, else the preview; the bytes as the file holds them.
pub fn thumbnail(model: &Model) -> Option<&[u8]> {
    model.thumbnail.as_deref().or(model.preview.as_deref())
}

/// Write `model` for `release`: the bytes and the notes.
pub fn convert(
    model: &Model,
    release: Release,
    env: WriteEnv,
) -> Result<(Vec<u8>, Vec<String>), String> {
    model
        .to_release_with(release, env)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corpus(name: &str) -> Vec<u8> {
        let path = format!("{}/../../corpus/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    #[test]
    fn a_stream_file_is_identified_by_its_header() {
        let info = inspect(&corpus("2017/box.skp")).unwrap();
        assert_eq!(info.container, "stream");
        assert_eq!(info.target, Some("2017"));
        assert!(info.version.starts_with("{17."));
        assert_eq!(info.revision, None);
    }

    #[test]
    fn an_archive_is_identified_with_its_revision() {
        let info = inspect(&corpus("2026/box.skp")).unwrap();
        assert_eq!(info.container, "archive");
        assert_eq!(info.target, Some("2026"));
        assert_eq!(info.revision, Some(17));
    }

    #[test]
    fn open_and_inspect_agree() {
        for name in ["2017/box.skp", "2026/box.skp", "2027/f-hatch-pattern.skp"] {
            let bytes = corpus(name);
            assert_eq!(open(&bytes).unwrap().0, inspect(&bytes).unwrap(), "{name}");
        }
    }

    /// `bytes` with the first byte of the data of the entry `name` flipped.
    fn damage_entry(mut bytes: Vec<u8>, name: &str) -> Vec<u8> {
        let header = (0..bytes.len() - 30)
            .find(|&i| {
                bytes[i..].starts_with(b"PK\x03\x04")
                    && bytes[i + 30..].starts_with(name.as_bytes())
            })
            .unwrap_or_else(|| panic!("no entry {name}"));
        let extra = u16::from_le_bytes([bytes[header + 28], bytes[header + 29]]);
        let data = header + 30 + name.len() + usize::from(extra);
        bytes[data] ^= 0xFF;
        bytes
    }

    #[test]
    fn open_reads_an_archive_with_a_damaged_thumbnail_as_model_parse_does() {
        let intact = corpus("2026/box.skp");
        let damaged = damage_entry(intact.clone(), "meta/model_thumbnail.png");
        assert!(Document::open(&damaged).is_err());
        assert!(inspect(&damaged).is_err());
        let parsed = Model::parse(&damaged).unwrap();
        let (info, model) = open(&damaged).unwrap();
        assert_eq!(model.to_json(), parsed.to_json());
        assert_eq!(info, inspect(&intact).unwrap());
    }

    #[test]
    fn info_keeps_a_revision_newer_than_the_newest_known() {
        let bytes = corpus("2027/rev-r74-19-refused.skp");
        let info = inspect(&bytes).unwrap();
        assert_eq!(info.revision, Some(19));
        assert_eq!(open(&bytes).unwrap().0, info);
    }

    #[test]
    fn open_and_inspect_agree_on_every_corpus_file() {
        fn walk(dir: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, files);
                } else if path.extension().is_some_and(|e| e == "skp") {
                    files.push(path);
                }
            }
        }
        let mut files = Vec::new();
        let root = format!("{}/../../corpus", env!("CARGO_MANIFEST_DIR"));
        walk(std::path::Path::new(&root), &mut files);
        assert!(!files.is_empty());
        for path in files {
            let bytes = std::fs::read(&path).unwrap();
            let (info, _) = open(&bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"));
            assert_eq!(info, inspect(&bytes).unwrap(), "{path:?}");
        }
    }

    #[test]
    fn other_bytes_are_not_a_sketchup_file() {
        for bytes in [&b""[..], b"This is a text file, not a model.\n"] {
            assert_eq!(inspect(bytes).unwrap_err(), NOT_SKETCHUP);
            assert_eq!(open(bytes).err().unwrap(), NOT_SKETCHUP);
        }
    }

    #[test]
    fn a_damaged_archive_gives_the_error_of_document_open() {
        let bytes = corpus("2026/box.skp");
        let half = &bytes[..bytes.len() / 2];
        let expected = Document::open(half).err().unwrap().to_string();
        assert_eq!(inspect(half).unwrap_err(), expected);
        assert_eq!(open(half).err().unwrap(), expected);
    }

    #[test]
    fn targets_are_the_librarys_in_order() {
        let names = targets();
        assert_eq!(names.len(), 21);
        assert_eq!(names.first().map(String::as_str), Some("3"));
        assert_eq!(names.last().map(String::as_str), Some("2027"));
        for name in &names {
            assert_eq!(super::name(target(name).unwrap()), name);
        }
    }

    #[test]
    fn an_unknown_target_is_named_in_the_message() {
        assert_eq!(target("2099").unwrap_err(), "unknown target \"2099\"");
        assert_eq!(target("").unwrap_err(), "unknown target \"\"");
    }

    #[test]
    fn only_the_21_names_are_targets() {
        for short in (13..=20).chain(21..=27).map(|n| n.to_string()) {
            assert_eq!(
                target(&short).unwrap_err(),
                format!("unknown target \"{short}\"")
            );
        }
        for odd in ["02017", " 2017", "+2017", "2017 "] {
            assert!(target(odd).is_err(), "{odd}");
        }
    }

    #[test]
    fn the_default_target_is_the_latest_release() {
        assert_eq!(DEFAULT_TARGET, "2027");
        assert_eq!(target(DEFAULT_TARGET).ok(), Some(Release::R2027));
    }

    #[test]
    fn unix_time_is_a_whole_u32() {
        assert_eq!(unix_time(0.0), Ok(0));
        assert_eq!(unix_time(4_294_967_295.0), Ok(u32::MAX));
        for bad in [4_294_967_296.0, -1.0, 1.5, f64::NAN, f64::INFINITY] {
            assert!(unix_time(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_thumbnail_comes_before_the_preview() {
        let (_, mut model) = open(&corpus("2017/box.skp")).unwrap();
        model.thumbnail = Some(vec![1]);
        model.preview = Some(vec![2]);
        assert_eq!(thumbnail(&model), Some(&[1][..]));
        model.thumbnail = None;
        assert_eq!(thumbnail(&model), Some(&[2][..]));
        model.preview = None;
        assert_eq!(thumbnail(&model), None);
    }

    #[test]
    fn a_conversion_is_reproducible_and_reads_as_its_target() {
        let (_, model) = open(&corpus("2017/box.skp")).unwrap();
        let env = WriteEnv {
            unix_time: 1_700_000_000,
            seed: u64::MAX,
        };
        let t = target("2027").unwrap();
        let (bytes, _) = convert(&model, t, env).unwrap();
        assert_eq!(convert(&model, t, env).unwrap().0, bytes);
        assert_eq!(inspect(&bytes).unwrap().target, Some("2027"));
    }
}

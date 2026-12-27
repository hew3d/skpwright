//! The converted files against the dump of the file each was made from:
//! `crate::check_model` with the differences a conversion is known to make
//! taken out.
//!
//! `SKPWRIGHT_TRUTH_CONVERTED_REPORT=<path>` writes every mismatch to a
//! file, in the shape of `SKPWRIGHT_TRUTH_REPORT`, with the converted file
//! first. `SKPWRIGHT_TRUTH_ONLY` restricts the run to the conversions of the
//! dumps it names.
//!
//! Persistent ids are not compared: `Class::Pid` rows apply to the dumped
//! files of `2017` and `pairs/make2017` only, and a file is checked here
//! under its own name.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use skpwright::Model;

use crate::check::Mismatch;
use crate::load;

/// A converted file and the dump it is compared with, each `<dir>/<name>`.
struct Converted {
    file: String,
    dump: String,
}

/// The names of the `.skp` files of a corpus directory, without extension.
fn names(dir: &str) -> Vec<String> {
    let path = load::corpus().join(dir);
    let listed = std::fs::read_dir(path).unwrap_or_else(|e| panic!("{dir}: {e}"));
    let mut out: Vec<String> = listed
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| !n.ends_with("~.skp"))
        .filter_map(|n| n.strip_suffix(".skp").map(String::from))
        .collect();
    out.sort();
    out
}

fn files() -> Vec<Converted> {
    let originals: BTreeSet<String> = names("2017").into_iter().collect();
    let mut out = Vec::new();
    let mut add = |file: String, dump: String| out.push(Converted { file, dump });
    for dir in ["2026", "2018", "2019", "2020"] {
        for name in names(dir).iter().filter(|n| originals.contains(*n)) {
            add(format!("{dir}/{name}"), format!("2017/{name}"));
        }
    }
    add(
        "third-party/theater-2026".into(),
        crate::THEATER.to_string(),
    );
    // `corpus/pairs/README.md`: `d17-<change>` is the web app's save of
    // `make2017/style-<change>`.
    for name in names("pairs/make2017-web") {
        let change = name
            .strip_prefix("d17-")
            .unwrap_or_else(|| panic!("{name}: no d17- prefix"));
        add(
            format!("pairs/make2017-web/{name}"),
            format!("pairs/make2017/style-{change}"),
        );
    }
    add("2027/attr-nested".into(), "2017/attr-nested".into());
    out
}

/// A difference a conversion is known to make.
struct Difference {
    /// The files it is made in.
    files: fn(&str) -> bool,
    /// The property of the mismatch.
    property: &'static str,
    /// Which mismatches of that property it is, by the dump's value and
    /// Skpwright's.
    values: fn(&Mismatch) -> bool,
    reason: &'static str,
}

/// Every entry has to take something out in a full run.
///
/// Each entry is narrowed to the files and the values the conversion was
/// seen to change, so that a wrong read of the same property still shows.
const CONVERTED: &[Difference] = &[
    // 2017/box.skp holds c5777fc7ec484b2d920f2d386586e98a at 0x38;
    // meta/meta.dat of 2026/box.skp holds 2634f77433f742719e1ff2b323cf35c9
    // at 0x38 (tag 0x66).
    Difference {
        files: any,
        property: "model.guid",
        values: other_guid,
        reason: "a save in another format gives the model a new GUID, which \
                 is held to the converted file's own bytes",
    },
    Difference {
        files: |f| {
            matches!(
                f,
                "2026/house" | "2026/house-plus" | "third-party/theater-2026"
            )
        },
        property: "definition.guid",
        values: other_guid,
        reason: "the conversion gives some definitions a new GUID; the \
                 converted file holds no byte of the old one",
    },
    Difference {
        files: any,
        property: "dictionary.name",
        values: |m| {
            m.dump == "absent"
                && (m.key.ends_with("/\"SU_DefinitionSet\"")
                    || m.key.ends_with("/\"SU_InstanceSet\""))
        },
        reason: "SketchUp adds the SU_DefinitionSet and SU_InstanceSet \
                 dictionaries of its own",
    },
    Difference {
        files: any,
        property: "dictionary.entries",
        values: |m| {
            m.dump == "absent"
                && m.got == "[Bool(false)]"
                && m.key.ends_with("\"ModelProperties\"[\"IsLive\"]")
        },
        reason: "SketchUp adds IsLive to the model's properties",
    },
    // annotation-order, attributes and feature-pack of 2017 hold the tint,
    // cc a5 a5 ff, in both color places (0x12751, 0x81c7 and 0x120c3, the
    // second 5 bytes on); each 2026 twin holds avgColor="4290822336"
    // (c0 c0 c0) at 0x1f8 of materials/_1/material.xml.
    Difference {
        files: |f| {
            matches!(
                f,
                "2026/annotation-order" | "2026/attributes" | "2026/feature-pack"
            )
        },
        property: "texture.texture_average",
        values: |m| {
            m.key == "Material1"
                && m.dump == "[204,165,165,255]"
                && m.got == "Color([192, 192, 192, 255])"
        },
        reason: "of a colorized texture a stream file holds the tint in both \
                 places, a 2026 file the average of the image (spec §8.1)",
    },
    // The 2026 container has no place for the alpha byte of a solid
    // material: trans="0.5" useTrans="1" and the three color attributes
    // stand for an original that stores 255 (feature-pack *4, at 0x101 of
    // materials/_4/material.xml) and for one that stores 127 (house-plus
    // *14, at 0x102 of materials/_14/material.xml). The stream files hold
    // the alpha 255 at 0xc889 of 2017/annotation-order.skp, 0x22ff of
    // 2017/attributes.skp, 0xc1fb of 2017/feature-pack.skp and 0x270a0 of
    // third-party/theater-2017.skp, and 127 at 0xc561 of
    // 2017/house-plus.skp. The reader derives the alpha from the opacity,
    // which gives the second.
    Difference {
        files: |f| {
            matches!(
                f,
                "2026/annotation-order"
                    | "2026/attributes"
                    | "2026/feature-pack"
                    | "third-party/theater-2026"
            )
        },
        property: "material.color",
        values: |m| {
            matches!(m.key.as_str(), "Material4" | "[Translucent_Glass_Gray]")
                && m.dump.strip_suffix(",255]").is_some_and(|rgb| {
                    let got = m.got.replace(' ', "");
                    got == format!("Color({rgb},127])")
                })
        },
        reason: "the 2026 container keeps no color alpha (spec §16.6): \
                 the conversion drops the stored byte",
    },
    Difference {
        files: |f| f == "2026/units-engineering",
        property: "units.LengthFormat",
        values: |m| m.dump == "2" && m.got == "Int(0)",
        reason: "the conversion turns the engineering length format into \
                 decimal (spec §16.12)",
    },
    Difference {
        files: |f| f == "2026/units-engineering",
        property: "units.LengthUnit",
        values: |m| m.dump == "0" && m.got == "Int(1)",
        reason: "with the engineering format, into feet (spec §16.12)",
    },
    Difference {
        files: |f| f == "2026/units-engineering",
        property: "units.LengthSnapLength",
        values: |m| apart(m) <= 2.2e-18,
        reason: "the conversion works the snap length out in the new unit; \
                 the difference measured is 2.2e-19",
    },
];

/// The new definition GUIDs: how many, and a digest of the file, definition
/// and value of each. Each one stands once in the `model.dat` of its file.
const NEW_DEFINITION_GUIDS: (usize, u64) = (93, 0x5a01_3a83_fc66_00bf);

/// FNV-1a of the lines, in their order.
fn digest(lines: &BTreeSet<String>) -> u64 {
    let bytes = lines.iter().flat_map(|l| l.bytes().chain(*b"\n"));
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The content of one entry of the ZIP a 2021+ file holds after its header.
fn zip_entry(data: &[u8], name: &str) -> Option<Vec<u8>> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let end = data.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let size = u32_at(end + 12)? as usize;
    let offset = u32_at(end + 16)? as usize;
    let start = end.checked_sub(size)?.checked_sub(offset)?;
    let mut at = start + offset;
    while at < end {
        let length = usize::from(u16_at(at + 28)?);
        let next = at + 46 + length + usize::from(u16_at(at + 30)?) + usize::from(u16_at(at + 32)?);
        if data.get(at + 46..at + 46 + length)? != name.as_bytes() {
            at = next;
            continue;
        }
        let local = start + u32_at(at + 42)? as usize;
        let skip = usize::from(u16_at(local + 26)?) + usize::from(u16_at(local + 28)?);
        let from = local + 30 + skip;
        let body = data.get(from..from + u32_at(at + 20)? as usize)?;
        return match u16_at(at + 10)? {
            0 => Some(body.to_vec()),
            8 => miniz_oxide::inflate::decompress_to_vec(body).ok(),
            _ => None,
        };
    }
    None
}

/// The model GUID a file holds, as hex. A 2021+ file has it in the record of
/// tag 0x66 of `meta/meta.dat`; a stream file has its 16 bytes after the
/// header's version string, the first to end in "}".
fn stored_guid(data: &[u8]) -> Option<String> {
    let meta = zip_entry(data, "meta/meta.dat");
    let (bytes, mark): (&[u8], &[u8]) = match &meta {
        Some(meta) => (meta, b"f\0\x10\0\0\0"),
        None => (data, b"}\0"),
    };
    let at = bytes.windows(mark.len()).position(|w| w == mark)? + mark.len();
    let guid = bytes.get(at..at + 16)?;
    Some(guid.iter().map(|b| format!("{b:02x}")).collect())
}

fn any(_: &str) -> bool {
    true
}

/// Two different GUIDs, both as a dump writes a model's or a definition's.
fn other_guid(m: &Mismatch) -> bool {
    let got = m.got.strip_prefix("Str(\"");
    let got = got.and_then(|g| g.strip_suffix("\")"));
    let dump = m.dump.trim_matches('"');
    let dashed = |g: &str| g.len() == 36 && g.matches('-').count() == 4;
    got.is_some_and(|got| dashed(got) && dashed(dump) && got != dump)
}

/// How far the two numbers of a mismatch are apart; NaN where either is not
/// a number, which no bound admits.
fn apart(m: &Mismatch) -> f64 {
    let got = m.got.strip_prefix("Num(").and_then(|g| g.strip_suffix(')'));
    match (m.dump.parse::<f64>(), got.map(str::parse::<f64>)) {
        (Ok(a), Some(Ok(b))) => (a - b).abs(),
        _ => f64::NAN,
    }
}

#[test]
fn a_converted_file_holds_what_sketchup_holds_of_its_original() {
    let only: Option<BTreeSet<String>> = std::env::var("SKPWRIGHT_TRUTH_ONLY").ok().map(|v| {
        v.split(',')
            .map(|n| n.trim().trim_end_matches(".skp").to_string())
            .collect()
    });
    let scope = load::scope_of(None);
    let originals: BTreeMap<&str, &load::Entry> =
        scope.entries.iter().map(|e| (e.name.as_str(), e)).collect();
    let mut problems = Vec::new();
    let mut found = Vec::new();
    let mut used = vec![0usize; CONVERTED.len()];
    let mut compared = 0;
    let mut definition_guids = BTreeSet::new();
    let mut candidates = [0; crate::CANDIDATES.len()];
    let mut full = only.is_none();
    for Converted { file, dump: from } in files() {
        if only.as_ref().is_some_and(|o| !o.contains(&from)) {
            continue;
        }
        let Some(entry) = originals.get(from.as_str()) else {
            problems.push(format!("{file}: no dump of {from}"));
            continue;
        };
        let dump = match load::dump(entry) {
            Ok(Some(dump)) => dump,
            Ok(None) => {
                println!("{file}: pinned dump not read, skipped");
                full = false;
                continue;
            }
            Err(why) => {
                problems.push(format!("{file}: {why}"));
                continue;
            }
        };
        let path = load::corpus().join(format!("{file}.skp"));
        let model = match Model::read(&path) {
            Ok(model) => model,
            Err(why) => {
                problems.push(format!("{file}: not read: {why}"));
                continue;
            }
        };
        compared += 1;
        let data = std::fs::read(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
        let stored = stored_guid(&data);
        if stored.is_none() || model.guid() != stored.as_deref() {
            let got = model.guid();
            problems.push(format!(
                "{file}: model GUID {got:?}, the file holds {stored:?}"
            ));
        }
        let outcome = crate::check_model(&file, &model, &dump);
        for (sum, n) in candidates.iter_mut().zip(outcome.candidates) {
            *sum += n;
        }
        for m in outcome.found {
            let entry = CONVERTED
                .iter()
                .position(|d| d.property == m.property && (d.files)(&m.file) && (d.values)(&m));
            match entry {
                Some(at) => {
                    used[at] += 1;
                    if m.property == "definition.guid" {
                        definition_guids.insert(format!("{}\t{}\t{}", m.file, m.key, m.got));
                    }
                }
                None => found.push(m),
            }
        }
    }
    println!("{compared} converted files compared");
    crate::candidates(&candidates, full, true, &mut problems);
    for (entry, &n) in CONVERTED.iter().zip(&used) {
        println!("{n} {} taken out: {}", entry.property, entry.reason);
        if full && n == 0 {
            problems.push(format!("{}: takes nothing out", entry.property));
        }
    }
    let new = (definition_guids.len(), digest(&definition_guids));
    if full && new != NEW_DEFINITION_GUIDS {
        problems.push(format!(
            "new definition GUIDs {new:#x?}, {NEW_DEFINITION_GUIDS:#x?} listed"
        ));
    }
    if let Ok(path) = std::env::var("SKPWRIGHT_TRUTH_CONVERTED_REPORT") {
        let mut report = String::new();
        for m in &found {
            report.push_str(&m.line());
        }
        for problem in &problems {
            let _ = writeln!(report, "\t\t\tPROBLEM\t{problem}\t\t");
        }
        std::fs::write(&path, report).unwrap_or_else(|e| panic!("{path}: {e}"));
    }
    assert!(
        problems.is_empty() && found.is_empty(),
        "\n{} problems:\n{}\n{} mismatches:\n{}",
        problems.len(),
        problems.join("\n"),
        found.len(),
        crate::summary(&found),
    );
}

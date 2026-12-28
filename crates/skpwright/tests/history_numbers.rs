//! The number (`0xcd`) a write gives each save-history entry it carries
//! (spec §16.27), read from written bytes. The web row writes the hash of
//! the application with the first byte of a carried number. A desktop row
//! writes the value desktop saves of its platform hold for that
//! application with the first byte of a carried number, and a carried
//! number as read where no such save holds one. An entry that had no number
//! takes the value of its application. An entry without the record and one
//! holding 0 are different sources.

#[path = "common/census.rs"]
mod census;
mod common;
mod written;

use census::{build_table, evidence as history};
use common::{corpus_bytes, model};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument as Document, ArchiveTarget, Build};
use skpwright::Release;
use written::*;

/// The desktop rows that write numbers.
const DESKTOP_ROWS: [&str; 5] = ["25.0.571", "25.0.575", "25.0.634", "25.0.660", "27.0.267"];

type Entry = (String, Option<u64>);

/// `u16 tag | u32 length | payload` records.
fn split(mut d: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let mut out = Vec::new();
    while d.len() >= 6 {
        let tag = u16::from_le_bytes([d[0], d[1]]);
        let n = u32::from_le_bytes([d[2], d[3], d[4], d[5]]) as usize;
        out.push((tag, d[6..6 + n].to_vec()));
        d = &d[6 + n..];
    }
    out
}

fn join(records: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (tag, data) in records {
        out.extend(tag.to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
    }
    out
}

/// The history entries of `bytes`: application and number.
fn history(bytes: &[u8]) -> Vec<Entry> {
    let find = |records: &[u8], tag| split(records).into_iter().find(|r| r.0 == tag).unwrap().1;
    let list = find(&find(&meta_field(bytes, 0x78), 0xC8), 0xC9);
    split(&list)
        .into_iter()
        .map(|(_, entry)| {
            let f = split(&entry);
            let get = |t| f.iter().find(|r| r.0 == t).map(|r| r.1.clone());
            (
                String::from_utf8(get(0xCB).unwrap()).unwrap(),
                get(0xCD).map(|b| u64::from_le_bytes(b.try_into().unwrap())),
            )
        })
        .collect()
}

/// `2026/box.skp` with `entries` as its save history.
fn fixture(entries: &[Entry]) -> Vec<u8> {
    with_entries("2026/box.skp", entries)
}

/// The corpus file `rel` with `entries` as its save history.
fn with_entries(rel: &str, entries: &[Entry]) -> Vec<u8> {
    let mut list = Vec::new();
    for (app, number) in entries {
        let mut fields = vec![
            (0xCB, app.as_bytes().to_vec()),
            (0xCC, 1_700_000_000u32.to_le_bytes().to_vec()),
        ];
        if let Some(n) = number {
            fields.push((0xCD, n.to_le_bytes().to_vec()));
        }
        list.push((0xCA, join(&fields)));
    }
    let mut d = Document::open(&corpus_bytes(rel)).unwrap();
    let mut top = split(d.entry("meta/meta.dat").unwrap());
    let mut fields = split(&top[0].1);
    let at = fields.iter().position(|r| r.0 == 0x78).unwrap();
    fields[at].1 = join(&[(0xC8, join(&[(0xC9, join(&list))]))]);
    top[0].1 = join(&fields);
    d.set_entry("meta/meta.dat", join(&top));
    let file = d.write().unwrap();
    assert_eq!(history(&file), entries);
    file
}

fn release(m: &Model, r: Release) -> Vec<u8> {
    m.to_archive_with(ArchiveTarget::Release(r), env())
        .unwrap_or_else(|e| panic!("{r:?}: {e}"))
        .0
}

/// `m` written as the desktop build `label`.
fn written_at(m: &Model, label: &str) -> Vec<u8> {
    let version = format!("{{{label}}}");
    Build::rows()
        .iter()
        .find_map(|&b| {
            let (bytes, _) = m.to_archive_with(ArchiveTarget::Build(b), env()).ok()?;
            let back = Model::parse(&bytes).ok()?;
            let web = back.save_history().last()?.app == "SketchUp Web";
            (!web && back.version == version).then_some(bytes)
        })
        .unwrap_or_else(|| panic!("a desktop row {label}"))
}

fn major(label: &str) -> u32 {
    label.split('.').next().unwrap().parse().unwrap()
}

/// Every application of the two tables, then one that is no row's, so that
/// each write appends its own entry.
fn apps() -> Vec<&'static str> {
    history::DESKTOP
        .iter()
        .map(|r| r.0)
        .chain(history::NO_DESKTOP)
        .filter(|&a| a != "SketchUp")
        .chain(["SketchUp"])
        .collect()
}

/// Check the carried entries of `bytes` against `want`, and that one entry
/// is appended.
fn carried(bytes: &[u8], want: &[(String, u64)], what: &str) {
    let got = history(bytes);
    assert_eq!(got.len(), want.len() + 1, "{what}");
    let wrong: Vec<String> = got
        .iter()
        .zip(want)
        .filter(|(g, w)| g.0 != w.0 || g.1 != Some(w.1))
        .map(|(g, w)| format!("{}: {:x?}, want {:#018x}", g.0, g.1, w.1))
        .collect();
    assert!(wrong.is_empty(), "{what}:\n{}", wrong.join("\n"));
}

#[test]
fn the_web_row_gives_an_entry_without_a_number_the_hash_of_its_application() {
    let entries: Vec<Entry> = apps().iter().map(|a| (a.to_string(), None)).collect();
    let m = Model::parse(&fixture(&entries)).unwrap();
    let want: Vec<(String, u64)> = entries
        .iter()
        .map(|e| (e.0.clone(), history::hash(&e.0)))
        .collect();
    let bytes = release(&m, Release::R2026);
    carried(&bytes, &want, "26.2.0");
    // The stored bytes of two measured values.
    assert_eq!(
        history::hash("Pre SU 2021").to_le_bytes(),
        [0xe6, 0x0a, 0xef, 0x6b, 0, 0, 0, 0]
    );
    assert_eq!(
        history(&bytes).last().unwrap(),
        &("SketchUp Web".to_string(), Some(0x06ac_60d8))
    );
}

#[test]
fn the_web_row_keeps_only_the_first_byte_of_a_carried_number() {
    // Desktop values, whose upper bytes are not the web app's, and a number
    // of 0.
    let mut entries: Vec<Entry> = history::DESKTOP
        .iter()
        .map(|r| (r.0.to_string(), Some(r.1)))
        .collect();
    entries.push(("Pre SU 2021".into(), Some(0)));
    entries.push(("SketchUp".into(), Some(0x1122_3344_5566_7788)));
    let m = Model::parse(&fixture(&entries)).unwrap();
    let want: Vec<(String, u64)> = entries
        .iter()
        .map(|e| (e.0.clone(), history::web(&e.0, e.1)))
        .collect();
    carried(&release(&m, Release::R2026), &want, "26.2.0");
}

#[test]
fn desktop_rows_give_an_entry_without_a_number_the_value_of_desktop_saves() {
    let entries: Vec<Entry> = apps().iter().map(|a| (a.to_string(), None)).collect();
    desktop_rows_write(&entries);
}

#[test]
fn desktop_rows_keep_the_first_byte_of_a_carried_number_of_their_platform() {
    // Every application with a number whose upper bytes no save holds: the
    // value of the application replaces them where a save of the row's
    // platform holds one. The last entry is no row's.
    let entries: Vec<Entry> = apps()
        .iter()
        .enumerate()
        .map(|(i, a)| (a.to_string(), Some(0x1122_3344_5566_7700 + i as u64)))
        .collect();
    // Both kinds of application are among them, at either row.
    for other in [
        &history::OTHER_PLATFORM_25[..],
        &history::OTHER_PLATFORM_27[..],
    ] {
        assert!(other.iter().all(|a| entries.iter().any(|e| e.0 == *a)));
    }
    desktop_rows_write(&entries);
}

/// Write a model with `entries` as its history at every desktop row that
/// writes numbers and check what it holds.
fn desktop_rows_write(entries: &[Entry]) {
    let m = Model::parse(&fixture(entries)).unwrap();
    for label in DESKTOP_ROWS {
        let want: Vec<(String, u64)> = entries
            .iter()
            .map(|e| (e.0.clone(), history::desktop(&e.0, e.1, major(label))))
            .collect();
        let bytes = written_at(&m, label);
        carried(&bytes, &want, label);
        // The row's own entry keeps the number of its build.
        let own = history(&bytes).pop().unwrap().1.unwrap();
        let row = build_table::ROWS
            .iter()
            .find(|r| r.label == label && !r.web)
            .unwrap();
        assert!(row.new_cd.contains(&own), "{label}: {own:#018x}");
    }
}

/// `2027/rev-resave-box.skp` is `2026/box.skp`, a web save, saved again by
/// SketchUp `{27.0.267}`: the two entries it carried hold the numbers a
/// write at that row gives them.
#[test]
fn a_web_save_written_at_27_holds_the_numbers_a_27_resave_gives_it() {
    let resaved = history(&corpus_bytes("2027/rev-resave-box.skp"));
    let source = history(&corpus_bytes("2026/box.skp"));
    assert_eq!(source.len(), 2);
    assert_ne!(resaved[..2], source[..], "the resave changes the numbers");
    let out = written_at(&model("2026/box.skp"), "27.0.267");
    assert_eq!(history(&out)[..2], resaved[..2]);
}

/// A committed save of SketchUp `{27.0.267}` rebuilt at its own row keeps
/// every entry's application and number.
#[test]
fn a_27_desktop_save_rebuilt_at_its_row_keeps_every_number() {
    const APP: &str = "SketchUp Client (MacQt) 27.0.267";
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/2027");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".skp") && !n.contains('~'))
        .collect();
    names.sort();
    let mut checked = 0;
    let mut wrong = Vec::new();
    for name in names {
        let bytes = corpus_bytes(&format!("2027/{name}"));
        let Ok(m) = Model::parse(&bytes) else {
            continue;
        };
        if m.version != "{27.0.267}"
            || m.save_history().last().is_none_or(|e| e.app != APP)
            || m.diagnostics.iter().any(|d| d.is_desync())
        {
            continue;
        }
        let got = history(&written_at(&m, "27.0.267"));
        if got != history(&bytes) {
            wrong.push(format!("{name}: {got:x?}, not {:x?}", history(&bytes)));
        }
        checked += 1;
    }
    assert!(checked > 50, "{checked} saves");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn an_entry_without_a_number_is_not_an_entry_holding_0() {
    let entries: Vec<Entry> = vec![
        ("Pre SU 2021".into(), None),
        ("Pre SU 2021".into(), Some(0)),
        ("SketchUp".into(), None),
    ];
    let m = Model::parse(&fixture(&entries)).unwrap();
    let numbers =
        |bytes: &[u8]| -> Vec<u64> { history(bytes)[..2].iter().map(|e| e.1.unwrap()).collect() };
    let h = history::hash("Pre SU 2021");
    assert_eq!(numbers(&release(&m, Release::R2026)), [h, h & !0xff]);
    assert_eq!(
        numbers(&release(&m, Release::R2025)),
        [0x7cba_9863_93ac_86e6, 0x7cba_9863_93ac_8600]
    );
    assert_eq!(
        numbers(&release(&m, Release::R2027)),
        [0x235e_c0de_4405_8c27, 0x235e_c0de_4405_8c00]
    );
}

/// The `Pre SU 2021` entry of a model converted from a stream file is a new
/// entry: it takes the value of its application at the row.
#[test]
fn the_first_entry_of_a_converted_model_takes_the_value_of_the_row() {
    let m = model("2017/box.skp");
    let first = |bytes: &[u8]| history(bytes).swap_remove(0);
    let want = |n| ("Pre SU 2021".to_string(), Some(n));
    assert_eq!(
        first(&release(&m, Release::R2026)),
        want(history::hash("Pre SU 2021"))
    );
    for label in DESKTOP_ROWS {
        assert_eq!(
            first(&written_at(&m, label)),
            want(history::desktop("Pre SU 2021", None, major(label))),
            "{label}"
        );
    }
}

#[test]
fn rows_before_25_0_571_write_no_number() {
    let entries: Vec<Entry> = vec![
        ("Pre SU 2021".into(), None),
        ("SketchUp Web".into(), Some(0x06ac_60d8)),
    ];
    let m = Model::parse(&fixture(&entries)).unwrap();
    for r in [
        Release::R2021,
        Release::R2022,
        Release::R2023,
        Release::R2024,
    ] {
        assert!(
            history(&release(&m, r)).iter().all(|e| e.1.is_none()),
            "{r:?}"
        );
    }
}

/// A save of `{27.0.267}` on Windows. Its label and revision are those of
/// the row, which is a macOS build; its numbers are the ones saves on
/// Windows hold.
#[test]
fn a_windows_save_of_27_keeps_its_history_numbers_at_its_own_row() {
    let entries: Vec<Entry> = [
        "SketchUp Client (Windows) 21.0.332",
        "SketchUp Client (Windows) 26.0.248",
        "SketchUp Client (Windows) 27.0.267",
    ]
    .iter()
    .map(|app| {
        let row = (history::DESKTOP.iter()).find(|r| r.0 == *app).expect(app);
        (app.to_string(), Some(row.1))
    })
    .collect();
    let bytes = with_entries("2027/rev-resave-box.skp", &entries);
    let m = Model::parse(&bytes).expect("reads");
    assert_eq!(m.version, "{27.0.267}");
    let census = census::census(&bytes, false, "a Windows save")
        .unwrap_or_else(|skip| panic!("not compared: {skip:?}"));
    let lost: Vec<_> = (census.diffs.iter())
        .filter(|d| d.class == census::Class::Loss)
        .filter(|d| {
            d.path
                .starts_with("meta/meta.dat/0064/0078/00c8/00c9/00ca/00cd")
        })
        .collect();
    assert!(lost.is_empty(), "{lost:#x?}");
}

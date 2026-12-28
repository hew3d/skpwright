//! The confirmed saves of 2026 behind the counts of the rows of release 26
//! (§16.27), pinned but not committed. With `SKPWRIGHT_SAVES21_DIR` naming
//! the collection that holds them, every hash `corpus/saves-2026.sha256`
//! lists (one bare SHA-256 per line) is found in the collection's
//! `MANIFEST.tsv`, read, and counted by build, and the counts are compared
//! with [`COUNTS`]. Unset, the test passes without running.
#![cfg(feature = "unstable")]

mod common;
mod written;

use std::collections::BTreeMap;
use std::path::PathBuf;

use common::{locate, read_manifest};
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveDocument, Record};

/// What the saves of one build hold. `bit` and `faced` are the saves with
/// the bit `0x40` on some face, and those with a face at all.
#[derive(Debug, Default, PartialEq)]
struct Counts {
    saves: usize,
    bit: usize,
    faced: usize,
    meta_76: BTreeMap<u8, usize>,
    meta_77: BTreeMap<u8, usize>,
    meta_70: BTreeMap<u8, usize>,
    section_213: usize,
    item_8101: usize,
    item_8104: usize,
    /// The option sets in file order, one letter each.
    option_sets: BTreeMap<String, usize>,
}

/// Label, saves, saves with the bit and with faces, meta `0x76` and `0x77`,
/// saves with `0x70` at 0 (the rest hold 1), with section `0x0213`, with
/// item 8101 and with item 8104 in some style, and the option sets.
type Expected = (
    &'static str,
    usize,
    (usize, usize),
    (u8, u8),
    usize,
    usize,
    (usize, usize),
    &'static str,
);

/// `{26.2.0}` is the web build; the others are desktop builds.
#[rustfmt::skip]
const COUNTS: [Expected; 8] = [
    ("{26.0.248}", 1, (1, 1), (25, 3), 0, 0, (1, 0), "PUSN+"),
    ("{26.0.428}", 1, (1, 1), (25, 3), 0, 0, (1, 0), "NPSU"),
    ("{26.1.185}", 13, (13, 13), (25, 4), 0, 13, (13, 13), "PUSN+"),
    ("{26.1.188}", 25, (10, 24), (25, 4), 0, 25, (6, 0), "NPSU"),
    ("{26.1.189}", 2, (2, 2), (25, 4), 0, 2, (1, 0), "PUSN+"),
    ("{26.2.0}", 28, (0, 27), (26, 1), 0, 28, (0, 0), "PNSU"),
    ("{26.2.242}", 11, (10, 11), (26, 1), 0, 11, (10, 4), "NPSU"),
    ("{26.2.243}", 11, (0, 11), (26, 1), 9, 11, (10, 0), "PUSN+"),
];

fn kids_of<'a>(tree: &'a Record, path: &[u16]) -> &'a [Record] {
    let at = path.iter().try_fold(tree, |r, &tag| {
        written::kids(r).iter().find(|k| k.tag == tag)
    });
    at.map_or(&[], written::kids)
}

/// One letter per option set: `P` page, `N` named, `S` slideshow, `U`
/// units, `+` print.
fn option_sets(tree: &Record) -> String {
    kids_of(tree, &[0x0200, 0x61A8, 0x61A9])
        .iter()
        .filter(|s| s.tag == 0x61AA)
        .map(|s| {
            let name = written::only(s, 0x61AB, "an option set").text();
            match name.as_str() {
                "PageOptions" => 'P',
                "NamedOptions" => 'N',
                "SlideshowOptions" => 'S',
                "UnitsOptions" => 'U',
                "PrintOptions" => '+',
                other => panic!("option set {other}"),
            }
        })
        .collect()
}

fn count(into: &mut Counts, bytes: &[u8]) {
    let tree = ArchiveDocument::open(bytes)
        .and_then(|mut d| d.tree())
        .expect("a tree");
    into.saves += 1;
    let flags: Vec<u64> = written::all_below(&tree, 0x0DAC)
        .into_iter()
        .filter_map(|f| f.path(&[0x07D0, 0x07D3]).and_then(Record::uint))
        .collect();
    into.faced += usize::from(!flags.is_empty());
    into.bit += usize::from(flags.iter().any(|f| f & 0x40 != 0));
    for (tag, field) in [
        (0x76, &mut into.meta_76),
        (0x77, &mut into.meta_77),
        (0x70, &mut into.meta_70),
    ] {
        *field.entry(written::meta_field(bytes, tag)[0]).or_default() += 1;
    }
    into.section_213 += usize::from(tree.path(&[0x0213]).is_some());
    let styles = written::styles(bytes);
    let holds = |id| styles.iter().any(|(_, x)| written::item(x, id).is_some());
    into.item_8101 += usize::from(holds(8101));
    into.item_8104 += usize::from(holds(8104));
    *into.option_sets.entry(option_sets(&tree)).or_default() += 1;
}

fn expected(e: &Expected) -> (String, Counts) {
    let &(label, saves, (bit, faced), (m76, m77), zero_70, section, items, sets) = e;
    let all = |v: u8| BTreeMap::from([(v, saves)]);
    let mut meta_70 = BTreeMap::from([(1, saves - zero_70)]);
    if zero_70 > 0 {
        meta_70.insert(0, zero_70);
    }
    let counts = Counts {
        saves,
        bit,
        faced,
        meta_76: all(m76),
        meta_77: all(m77),
        meta_70,
        section_213: section,
        item_8101: items.0,
        item_8104: items.1,
        option_sets: BTreeMap::from([(sets.to_string(), saves)]),
    };
    (label.to_string(), counts)
}

#[test]
fn the_pinned_saves_of_2026_hold_the_counts_of_the_rows() {
    let list = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/saves-2026.sha256");
    let text = std::fs::read_to_string(&list).unwrap_or_else(|e| panic!("{}: {e}", list.display()));
    let hashes: Vec<&str> = text.lines().collect();
    assert!(hashes
        .iter()
        .all(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())));
    assert_eq!(hashes.len(), COUNTS.iter().map(|e| e.1).sum::<usize>());
    let Some(root) = std::env::var_os("SKPWRIGHT_SAVES21_DIR").map(PathBuf::from) else {
        return;
    };
    let manifest = read_manifest(&root).unwrap_or_else(|e| panic!("{e}"));
    let mut got: BTreeMap<String, Counts> = BTreeMap::new();
    for hash in hashes {
        let path = locate(&manifest, hash)
            .unwrap_or_else(|| panic!("{hash}: no file of that hash in the manifest"));
        let bytes = std::fs::read(root.join(path)).unwrap_or_else(|e| panic!("{hash}: {e}"));
        assert_eq!(common::sha256(&bytes), hash, "the file's hash differs");
        let model = RawModel::parse(&bytes).unwrap_or_else(|e| panic!("{hash}: {e}"));
        count(got.entry(model.version.clone()).or_default(), &bytes);
    }
    for (label, c) in &got {
        println!("{label}: {c:?}");
    }
    assert_eq!(got, COUNTS.iter().map(expected).collect());
}

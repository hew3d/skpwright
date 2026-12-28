//! The census comparison and its four constants (`docs/design` D2), and the
//! census of one file. Included by `#[path]` from the census tests and the
//! census example.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

/// The tests' own table of the builds, for the application each writes.
#[path = "build_table.rs"]
pub mod build_table;

/// The tests' own copy of the numbers (`0xcd`) of save-history entries.
#[path = "../history/mod.rs"]
pub mod evidence;

use skpwright::unstable::census::{
    leaves_into, occurrences, parse_with_occurrences, per_occurrence, per_occurrence_written,
    IdMap, Leaf, LeafValue, WriteIds, LOCAL, SYNTHETIC,
};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveTarget, Build};
use skpwright::{
    Container, Diagnostic, ErrorKind, Note, NoteKind, Release, WriteEnv, WriteOptions,
};

// A path pattern in the constants below is a whole leaf path, in which `*`
// matches any run of characters, none included.

/// A path whose value the library assigns anew, or that carries no content.
pub struct Identity {
    pub path: &'static str,
    pub reason: &'static str,
    /// Covers a difference only where the written value is, through the id
    /// map, the leaf's own owner, and that owner is one the map pairs per
    /// occurrence ([`SYNTHETIC`] and above): the entity's own id, which the
    /// writer replaced because it was zero or held by another entity too.
    pub replaced_id: bool,
}

/// How far two floats on a length path may differ.
pub struct Rounding {
    /// Units in the last place, this many included.
    pub ulps: u64,
    pub paths: &'static [&'static str],
}

/// A difference allowed by name: in one file, on a path.
pub struct Allowed {
    /// The file, as the end of its path (`2027/rev-ver-25.skp`).
    pub file: &'static str,
    pub paths: &'static [&'static str],
    /// The kind of difference ([`Difference::kind`]), or `None` for any.
    pub kind: Option<&'static str>,
    pub reason: &'static str,
    /// The ruling that put it here.
    pub ruling: &'static str,
}

/// Never covers an id reference that differs without an id map entry for it
/// (R2.3): an id the writer renumbered is matched through the map.
pub const IDENTITY: &[Identity] = &[
    Identity {
        path: "File17.version",
        reason: "the version string of the writing build (design D15; recon section 10)",
        replaced_id: false,
    },
    Identity {
        path: "File17.root[2]",
        reason: "a root word the writing build sets, several values per build (design D15; recon section 10)",
        replaced_id: false,
    },
    Identity {
        path: "File17.declared[*]",
        reason: "the class schemas the writing build declares (design D15; recon section 10)",
        replaced_id: false,
    },
    Identity {
        path: "File17.options_version",
        reason: "the options version of the writing build (design D15; recon section 10)",
        replaced_id: false,
    },
    Identity {
        path: "CVersionMap.entries[*]",
        reason: "the class version map of the writing build (design D15; recon section 10)",
        replaced_id: false,
    },
    Identity {
        path: "meta/meta.dat/0064/0066",
        reason: "the model GUID, new on every save (spec §16.2, meta.dat; \
                 D2: GUIDs the library assigns anew)",
        replaced_id: false,
    },
    Identity {
        path: "File17.seed",
        reason: "the header's save seed, per-save noise (spec §2, 0x4C; D2: \
                 values the library assigns anew)",
        replaced_id: false,
    },
    Identity {
        path: "model.dat/01f4/01f5/03e8/03e9",
        reason: "the next persistent id to give out, above every id written \
                 (spec §16.3): it follows the ids, which the census compares \
                 through the id map (D2: persistent ids)",
        replaced_id: false,
    },
    Identity {
        path: "File17.root[3]",
        reason: "the next persistent id to give out (spec §3, the root words), \
                 as model.dat 0x03e9",
        replaced_id: false,
    },
    Identity {
        path: "header/version",
        reason: "the version label, the writer's build row's (spec §16.27: \
                 labels are ignored on open; D2: the version label). Identity \
                 only for a file whose label names no row, which is written at \
                 another row: where Build::of_model finds the file's row it \
                 compares equal, and the corpus test asserts it",
        replaced_id: false,
    },
    Identity {
        path: "meta/meta.dat/0064/0075",
        reason: "the version string, the build row's (spec §16.2, §16.27; D2: \
                 the version label). Identity only for a file written at \
                 another row than its own, as header/version",
        replaced_id: false,
    },
    Identity {
        path: "meta/meta.dat/0064/0076",
        reason: "the release number beside the version string, the build \
                 row's and ignored on open (spec §16.27; D2: the version label). \
                 Identity only for a file written at another row than its own, \
                 as header/version",
        replaced_id: false,
    },
    Identity {
        path: "File17.doc_name",
        reason: "the path the file was saved to (I1). SketchUp sets it from \
                 where it saves (spec §16.2): a desktop save holds a local path, \
                 a web-app save one under /files/offline/ or /tmp/, and the web \
                 app's save of an uploaded desktop file replaces it \
                 (corpus/2017/box.skp holds none, its web-app twin \
                 corpus/2026/box.skp one under /tmp/). A write to \
                 bytes has no path, and a third party's path is not copied into \
                 a new file: it is written empty, as real saves also hold it \
                 (corpus/2023/openskptestcube_1_2023.skp)",
        replaced_id: false,
    },
    Identity {
        path: "meta/meta.dat/0064/006f",
        reason: "the path the file was saved to, as File17.doc_name (I1)",
        replaced_id: false,
    },
    Identity {
        path: "*.pre.pid",
        reason: "a persistent id the writer replaced because the model held \
                 none or another entity held it too, matched per occurrence \
                 (I2, X1). SketchUp does the same: corpus/2017/house.skp \
                 holds 357 ids on more than one entity (816 in all) and none \
                 that is zero, and the web app's conversion \
                 corpus/2026/house.skp holds each of the 357 once",
        replaced_id: true,
    },
    Identity {
        path: "model.dat/*/05dc/05de",
        reason: "a persistent id the writer replaced, as *.pre.pid (I2)",
        replaced_id: true,
    },
    Identity {
        path: "*@xmlns*",
        reason: "a namespace declaration (X4): an XML element or attribute is \
                 its namespace URI and local name, which the leaves name; the \
                 prefix a declaration binds is encoding an XML reader cannot \
                 tell apart (Namespaces in XML 1.0, section 3), so a \
                 declaration that changes a URI shows on every name it binds",
        replaced_id: false,
    },
];

/// The paths on which a written float may miss the source's by its last
/// bits: none. Every length the model holds in meters keeps the inches the
/// file stores beside it, so what a rewrite converts was edited. A path is
/// added only by a design ruling: a rounding seen here is a conversion to
/// mend, not a difference to excuse.
pub const ROUNDING: Rounding = Rounding {
    ulps: 8,
    paths: &[],
};

impl Rounding {
    /// Whether `a` and `b` at `path` differ by no more than the rounding of
    /// a listed path. A denormal is within a few units of normal values of
    /// another magnitude: it passes only against zero or another denormal.
    pub fn covers(&self, path: &str, a: f64, b: f64) -> bool {
        let near = if a.is_subnormal() || b.is_subnormal() {
            [a, b].iter().all(|x| *x == 0.0 || x.is_subnormal())
        } else {
            ulps(a, b) <= self.ulps as u128
        };
        near && self.paths.iter().any(|p| matches(p, path))
    }
}

/// A leaf the written file has and the source did not: identity. One the
/// source held that is lost or changed is not covered.
pub struct AddedOnly {
    pub path: &'static str,
    /// Only an added record with no bytes.
    pub empty_only: bool,
    pub reason: &'static str,
}

pub const ADDED_ONLY: &[AddedOnly] = &[
    AddedOnly {
        path: "thumbnails/*",
        empty_only: false,
        reason: "a placeholder thumbnail where a definition held none",
    },
    AddedOnly {
        path: "meta/model_thumbnail.png",
        empty_only: false,
        reason: "a placeholder where the file held no model thumbnail",
    },
    AddedOnly {
        path: "meta/preview_thumbnail.png",
        empty_only: false,
        reason: "a placeholder where the file held no preview",
    },
    AddedOnly {
        path: "meta/meta.dat/0064/0067/2328",
        empty_only: false,
        reason: "the record of an added model thumbnail",
    },
    AddedOnly {
        path: "meta/meta.dat/0064/0068/2328",
        empty_only: false,
        reason: "the record of an added preview",
    },
    AddedOnly {
        path: "model.dat/01f4/01f6/1388/07d0/05dc",
        empty_only: true,
        reason: "an empty record the writer puts in the root container",
    },
];

/// The leaf of a record with no bytes (FNV-1a of nothing).
fn hash_of_nothing() -> LeafValue {
    LeafValue::Bytes {
        len: 0,
        hash: 0xcbf2_9ce4_8422_2325,
    }
}

/// The builds with no row and no confirmed save (design "After W1", D), each
/// with the records the writer's row adds to its files. A build is a label
/// and, where the label alone also names a build with a row, a revision.
const UNLISTED_BUILDS: &[(&str, Option<u16>, &[&str])] = &[
    (
        "{21.0.0}",
        None,
        &[
            ROOT_139E,
            DEFINITION_139E,
            "model.dat/01f4/01fb/733c/7382",
            "model.dat/01f4/0203/2cec/2ced/2ee0/2eee",
            "model.dat/01f4/0203/2cec/2ced/2ee0/2eef",
            "model.dat/01f4/0209/36b1/36b2/36b3/36b5/36b6",
            "model.dat/01f4/0209/36b1/36b2/36b3/36b5/38a4/38aa",
        ],
    ),
    (
        "{21.0.394}",
        None,
        &[
            ROOT_139E,
            DEFINITION_139E,
            "model.dat/01f4/01fb/733c/7382",
            "model.dat/01f4/0209/36b1/36b2/36b3/36b5/36b6",
            "model.dat/01f4/0209/36b1/36b2/36b3/36b5/38a4/38aa",
        ],
    ),
    // Desktop saves at revision 10; the label's row is a web build at 11.
    ("{21.1.0}", Some(10), &[ROOT_139E, DEFINITION_139E]),
    ("{24.0.598}", None, &[]),
    ("{26.0.433}", None, &["model.dat/01f4/0213/7d64/7d65"]),
    ("{26.1.0}", None, &[]),
    ("{27.0.277}", None, &[]),
];

const ROOT_139E: &str = "model.dat/01f4/01f6/1388/139e";
const DEFINITION_139E: &str = "model.dat/01f4/01f9/1770/1771/157c/1388/139e";

/// The meta values the writer sets from the row it chose.
const ROW_VALUES: [&str; 3] = [
    "meta/meta.dat/0064/0074",
    "meta/meta.dat/0064/0077",
    "meta/meta.dat/0064/0079",
];

/// Class `Identity` the losses that a build `label` with no row explains: the
/// row's meta values changed or added, and the records listed for the label,
/// added only.
pub fn unlisted_build(label: &str, diffs: &mut [Difference]) {
    unlisted_build_at(label, None, diffs);
}

/// [`unlisted_build`] of a file of `revision`.
pub fn unlisted_build_at(label: &str, revision: Option<u16>, diffs: &mut [Difference]) {
    let found = (UNLISTED_BUILDS.iter())
        .find(|(l, r, _)| *l == label && r.is_none_or(|r| revision == Some(r)));
    let Some((_, _, records)) = found else {
        return;
    };
    // A record added among others of its path shows, leaf by leaf in order,
    // as a changed value and an added one that holds the old value: nothing
    // is lost there.
    let mut added: Vec<(String, Option<u32>, LeafValue)> = diffs
        .iter()
        .filter(|d| d.source.is_none() && records.contains(&d.path.as_str()))
        .filter_map(|d| Some((d.path.clone(), d.owner, d.written.clone()?)))
        .collect();
    for d in diffs.iter_mut().filter(|d| d.class == Class::Loss) {
        let (Some(was), Some(_)) = (&d.source, &d.written) else {
            continue;
        };
        if let Some(i) = added
            .iter()
            .position(|(p, o, v)| *p == d.path && *o == d.owner && v == was)
        {
            added.swap_remove(i);
            d.class = Class::Identity;
        }
    }
    for d in diffs.iter_mut().filter(|d| d.class == Class::Loss) {
        let value = d.written.is_some() && ROW_VALUES.contains(&d.path.as_str());
        let record = d.source.is_none() && records.contains(&d.path.as_str());
        if value || record {
            d.class = Class::Identity;
        }
    }
}

/// A difference on the path is noted when the write returned a note of the
/// kind.
///
/// The own-release writes of the corpus return two kinds. A style item
/// whose value type the release has no form for is left out, its value and
/// its stroke flag both (`stream_build`, the 2017 style; first run:
/// `corpus/pairs/probe/style-f32-8.skp`, items 8102 and 8103). The other,
/// a release without hatch patterns (`corpus/2027/rev-ver-25.skp`, written
/// at its 2025 row), changes no leaf: that file holds none.
pub const NOTED_PATHS: &[(NoteKind, &str)] = &[
    (NoteKind::StyleItemValueType, "Style17.items[*].f32"),
    (NoteKind::StyleItemValueType, "Style17.items[*].strokes?"),
];

/// A1: probes of the open gate made by editing bytes, not saves
/// (`corpus/2027/README.md`, the `rev-*` table). They are no evidence for
/// the release their label names.
const PROBE: &str = "an edited probe; SketchUp 2027 opens it by its content and saves revision 18";

const SWAPPED_STYLES: &str = "an edited probe; its styles, which hold no id and differ \
                              by the items the writer notes and leaves out, pair the \
                              other way round";

/// The version label and the meta values that go with it: identity only
/// for a file written at another row than its own.
pub const LABEL_PATHS: [&str; 3] = [
    "header/version",
    "meta/meta.dat/0064/0075",
    "meta/meta.dat/0064/0076",
];

/// Two grounds: an edited probe (A1), and a SketchUp save that SketchUp
/// refuses, where the writer differs so that its file opens (R13.1).
pub const ALLOWED: &[Allowed] = &[
    Allowed {
        file: "2019/settings-dictionaries.skp",
        paths: &["LineStyle17.zero"],
        kind: None,
        reason: "attribute pointer SketchUp 2027 refuses (§16.8); the writer writes 0",
        ruling: "R13.1",
    },
    // The label edited to {25.0.000}: written at the 2025 row, whose
    // records, style items and material values it lacks.
    Allowed {
        file: "2027/rev-ver-25.skp",
        paths: &[
            "hatchpatterns/*",
            "styles/*/item[7019]*",
            "styles/*/item[7020]*",
            "styles/*/item[8105]*",
            "styles/*/item[8106]*",
            "styles/*/item[8107]*",
            "model.dat/*/733c/7388*",
            "model.dat/*/733c/7389*",
            "model.dat/*/733c/738a*",
            "model.dat/*/733c/738b*",
            "model.dat/*/733c/738c*",
            "model.dat/01f4/0211*",
            "model.dat/01f4/0213*",
            "model.dat/01f4/0214*",
            "model.dat/01f4/0215*",
            "model.dat/01f4/0218*",
            "materials/*/roughness_texture_invert*",
        ],
        kind: Some("removed"),
        reason: PROBE,
        ruling: "A1",
    },
    Allowed {
        file: "2027/rev-ver-25.skp",
        paths: &["styles/*/item[8101]*"],
        kind: Some("added"),
        reason: PROBE,
        ruling: "A1",
    },
    Allowed {
        file: "2027/rev-r74-0-box.skp",
        paths: &["meta/meta.dat/0064/0074"],
        kind: None,
        reason: PROBE,
        ruling: "A1",
    },
    Allowed {
        file: "2027/rev-r74-17-hatch.skp",
        paths: &["meta/meta.dat/0064/0074"],
        kind: None,
        reason: PROBE,
        ruling: "A1",
    },
    Allowed {
        file: "2027/rev-ver-25.skp",
        paths: &["meta/meta.dat/0064/0077"],
        kind: None,
        reason: PROBE,
        ruling: "A1",
    },
    Allowed {
        file: "2027/rev-ver-25.skp",
        paths: &["meta/meta.dat/0064/0074"],
        kind: None,
        reason: PROBE,
        ruling: "A1",
    },
    Allowed {
        file: "2027/rev-r76-99.skp",
        paths: &["meta/meta.dat/0064/0076"],
        kind: None,
        reason: PROBE,
        ruling: "A1",
    },
    // Two style items added by editing the bytes of `8/box.skp`
    // (`corpus/pairs/README.md`): the writer leaves them out with a note,
    // and its two styles, which hold no id at release 8, then pair the
    // other way round.
    Allowed {
        file: "pairs/probe/style-f32-8.skp",
        paths: &["File17.active_style"],
        kind: None,
        reason: SWAPPED_STYLES,
        ruling: "rulings 4, 4",
    },
    Allowed {
        file: "pairs/probe/style-f32-8.skp",
        paths: &["File17.current_style"],
        kind: None,
        reason: SWAPPED_STYLES,
        ruling: "rulings 4, 4",
    },
    Allowed {
        file: "pairs/probe/style-f32-8.skp",
        paths: &["File17.styles"],
        kind: None,
        reason: SWAPPED_STYLES,
        ruling: "rulings 4, 4",
    },
];

/// The class of a difference. Where more than one applies, the first of
/// this order is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    Identity,
    Rounding,
    Noted,
    Allowed,
    Loss,
}

/// A leaf in one file and not the other, or with another value.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    pub path: String,
    /// The owner as the source numbers it, or as written for a leaf the
    /// source does not have.
    pub owner: Option<u32>,
    /// `None` for a leaf only the written file has.
    pub source: Option<LeafValue>,
    /// `None` for a leaf only the source has. Ids in a list are in the
    /// source's numbering where the id map or the pairing of renumbered
    /// owners takes them there.
    pub written: Option<LeafValue>,
    pub class: Class,
}

impl Difference {
    /// What kind of difference: a leaf the write left out, one it added, a
    /// list of the same ids in another order, or another value.
    pub fn kind(&self) -> &'static str {
        match (&self.source, &self.written) {
            (Some(_), None) => "removed",
            (None, Some(_)) => "added",
            (Some(LeafValue::Ids(a)), Some(LeafValue::Ids(b))) if a.len() > 1 => {
                let (mut a, mut b) = (a.clone(), b.clone());
                a.sort_unstable();
                b.sort_unstable();
                if a == b {
                    "reordered"
                } else {
                    "changed"
                }
            }
            _ => "changed",
        }
    }

    /// How many of its ids the written list lacks, where it is the source's
    /// with some left out; 0 for any other difference.
    fn left_out(&self) -> usize {
        let (Some(LeafValue::Ids(a)), Some(LeafValue::Ids(b))) = (&self.source, &self.written)
        else {
            return 0;
        };
        let mut left = a.iter();
        if b.iter().all(|x| left.any(|y| y == x)) {
            a.len() - b.len()
        } else {
            0
        }
    }
}

/// Whether `path` matches `pattern`, in which `*` matches any run of
/// characters.
pub fn matches(pattern: &str, path: &str) -> bool {
    glob(pattern, path, false)
}

/// [`matches`] for a path of `census_differences.txt`, which holds no name
/// stored in the file it lists: a `*` there stands for one name, so it does
/// not cross a `/`, except among the records of `model.dat`.
fn matches_named(pattern: &str, path: &str) -> bool {
    glob(pattern, path, !pattern.starts_with("model.dat/"))
}

fn glob(pattern: &str, path: &str, one_name: bool) -> bool {
    let (p, s) = (pattern.as_bytes(), path.as_bytes());
    let (mut i, mut j) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while j < s.len() {
        if i < p.len() && p[i] == b'*' {
            star = Some((i, j));
            i += 1;
        } else if i < p.len() && p[i] == s[j] {
            i += 1;
            j += 1;
        } else if let Some((si, sj)) = star.filter(|&(_, sj)| !one_name || s[sj] != b'/') {
            i = si + 1;
            j = sj + 1;
            star = Some((si, sj + 1));
        } else {
            return false;
        }
    }
    p[i..].iter().all(|&c| c == b'*')
}

/// Units in the last place between two floats.
fn ulps(a: f64, b: f64) -> u128 {
    let ord = |x: f64| {
        let bits = x.to_bits() as i64;
        (if bits < 0 { i64::MIN - bits } else { bits }) as i128
    };
    (ord(a) - ord(b)).unsigned_abs()
}

fn same(a: &LeafValue, b: &LeafValue) -> bool {
    match (a, b) {
        (LeafValue::Float(x), LeafValue::Float(y)) => x.to_bits() == y.to_bits(),
        _ => a == b,
    }
}

fn classify(
    path: &str,
    owner: Option<u32>,
    source: Option<&LeafValue>,
    written: Option<&LeafValue>,
    notes: &[NoteKind],
) -> Class {
    let replaced = |o: Option<u32>| {
        o.is_some_and(|o| {
            o >= SYNTHETIC && source.is_some() && written == Some(&LeafValue::Ids(vec![o]))
        })
    };
    if IDENTITY
        .iter()
        .any(|e| matches(e.path, path) && (!e.replaced_id || replaced(owner)))
    {
        return Class::Identity;
    }
    // A line style with id 0 is given one, and its second id follows it.
    if path == "LineStyle17.pid2" && source == Some(&LeafValue::Ids(vec![0])) && replaced(owner) {
        return Class::Identity;
    }
    if let (Some(LeafValue::Float(a)), Some(LeafValue::Float(b))) = (source, written) {
        if ROUNDING.covers(path, *a, *b) {
            return Class::Rounding;
        }
    }
    let empty = hash_of_nothing();
    if source.is_none()
        && ADDED_ONLY
            .iter()
            .any(|e| matches(e.path, path) && (!e.empty_only || written == Some(&empty)))
    {
        return Class::Identity;
    }
    if NOTED_PATHS
        .iter()
        .any(|(k, p)| notes.contains(k) && matches(p, path))
    {
        return Class::Noted;
    }
    Class::Loss
}

/// One line of `census_differences.txt`: a difference of a listed file.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedDifference {
    /// The kind of difference: [`Difference::kind`], or `shortened` for a
    /// list of ids that lost some and kept the order of the rest.
    pub kind: String,
    /// The number of leaves of that kind the path covers in the file; of
    /// `shortened`, the number of ids they lost.
    pub count: usize,
    /// A leaf path, or a pattern for several ([`matches_named`]).
    pub path: String,
}

/// The section of one file in `census_differences.txt`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NamedFile {
    /// The file is read in part.
    pub in_part: bool,
    pub differences: Vec<NamedDifference>,
}

/// The text of `census_differences.txt`, by the SHA-256 of the file: a
/// section starts with `<64 hex digits> <whole|in-part>`, and holds one
/// indented line `<kind> <count> <path>` per difference. Lines starting with
/// `#` and blank lines are skipped. Anything else is an error, as is a hash
/// given twice or a section without a difference.
pub fn parse_named(text: &str) -> Result<BTreeMap<String, NamedFile>, String> {
    const KINDS: [&str; 5] = ["removed", "added", "changed", "reordered", "shortened"];
    let mut out: BTreeMap<String, NamedFile> = BTreeMap::new();
    let mut now: Option<String> = None;
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = |why: &str| format!("differences line {}: {why}: {line}", n + 1);
        if line.starts_with(' ') {
            let hash = now.as_ref().ok_or_else(|| bad("no file above it"))?;
            let mut words = line.trim().splitn(2, char::is_whitespace);
            let kind = words.next().unwrap_or_default();
            let rest = words.next().unwrap_or_default().trim_start();
            let (count, path) = rest
                .split_once(char::is_whitespace)
                .ok_or_else(|| bad("not `<kind> <count> <path>`"))?;
            let count = count.parse().map_err(|_| bad("no count"))?;
            let path = path.trim_start().to_string();
            if !KINDS.contains(&kind) || count == 0 || path.is_empty() {
                return Err(bad("not `<kind> <count> <path>`"));
            }
            let kind = kind.to_string();
            let file = out.get_mut(hash).expect("a section");
            (file.differences).push(NamedDifference { kind, count, path });
        } else {
            let (hash, state) = line
                .split_once(char::is_whitespace)
                .ok_or_else(|| bad("not `<sha256> <whole|in-part>`"))?;
            let in_part = match state.trim() {
                "whole" => false,
                "in-part" => true,
                _ => return Err(bad("not `<sha256> <whole|in-part>`")),
            };
            if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(bad("not a SHA-256"));
            }
            let hash = hash.to_ascii_lowercase();
            let file = NamedFile {
                in_part,
                ..Default::default()
            };
            if out.insert(hash.clone(), file).is_some() {
                return Err(bad("given twice"));
            }
            now = Some(hash);
        }
    }
    match out.iter().find(|(_, f)| f.differences.is_empty()) {
        Some((hash, _)) => Err(format!("{hash}: no difference")),
        None => Ok(out),
    }
}

/// The committed `census_differences.txt`.
pub fn named_files() -> &'static BTreeMap<String, NamedFile> {
    static FILES: std::sync::OnceLock<BTreeMap<String, NamedFile>> = std::sync::OnceLock::new();
    FILES.get_or_init(|| {
        parse_named(include_str!("../census_differences.txt")).unwrap_or_else(|e| panic!("{e}"))
    })
}

/// Class `Allowed` the losses `file` names, and give what the file's
/// section says that is no longer so: how it is read, and each line that
/// covers another number of differences, or for `shortened` of lost ids, than
/// it states. A line with more than its number excuses none of them.
pub fn excuse_named(file: &NamedFile, in_part: bool, diffs: &mut [Difference]) -> Vec<String> {
    let mut stale = Vec::new();
    if in_part != file.in_part {
        let state = |p: bool| if p { "in part" } else { "whole" };
        stale.push(format!(
            "listed as read {}, now read {}",
            state(file.in_part),
            state(in_part)
        ));
    }
    for e in &file.differences {
        // What a difference takes of the line's number, 0 for one it does
        // not cover.
        let covered = |d: &Difference| {
            if d.class != Class::Loss || !matches_named(&e.path, &d.path) {
                0
            } else if e.kind == "shortened" {
                d.left_out()
            } else {
                usize::from(d.kind() == e.kind)
            }
        };
        let found: usize = diffs.iter().map(covered).sum();
        if found <= e.count {
            (diffs.iter_mut().filter(|d| covered(d) > 0)).for_each(|d| d.class = Class::Allowed);
        }
        if found != e.count {
            stale.push(format!(
                "listed as {} {}, now {found}: {}",
                e.kind, e.count, e.path
            ));
        }
    }
    stale
}

/// [`excuse_named`] of the file of `hash` by the committed list; nothing for
/// a file it does not hold.
pub fn excuse_listed(hash: &str, in_part: bool, diffs: &mut [Difference]) -> Vec<String> {
    named_files()
        .get(hash)
        .map_or_else(Vec::new, |file| excuse_named(file, in_part, diffs))
}

/// The losses of `file` that [`ALLOWED`] names, as allowed.
pub fn allow(file: &str, diffs: &mut [Difference]) {
    for d in diffs.iter_mut().filter(|d| d.class == Class::Loss) {
        let kind = d.kind();
        if ALLOWED.iter().any(|e| {
            file.ends_with(e.file)
                && e.paths.iter().any(|p| matches(p, &d.path))
                && e.kind.is_none_or(|k| k == kind)
        }) {
            d.class = Class::Allowed;
        }
    }
}

/// The differences between the source and the written file.
///
/// Leaves are matched by path and owner, and by order among those that share
/// both. `ids` maps source ids to written ids; the comparison takes the
/// written file's ids back to the source's through it, owners and
/// [`LeafValue::Ids`] alike, so that an id one source entity kept and
/// another, holding the same id, lost is told apart. Equal values after it
/// are no difference. `notes` are the kinds of the notes the write
/// returned. Floats with the same bits are no difference; floats within
/// [`ROUNDING`] on one of its paths are a difference of class
/// [`Class::Rounding`]. Before that the two spellings of one content are
/// made one ([`Spellings`]), and the lists of [`ORDER_FREE`] are compared as
/// multisets.
///
/// An owner that only one file holds after the map is an entity the writer
/// gave another id without saying so (R2.3), or one that has no id in the
/// file (a stand-in, [`SYNTHETIC`], or a slot of a release without ids,
/// [`LOCAL`], which is the same in two files only through the map). Such
/// owners are paired, source with written: first by equal content (the
/// leaves that hold no ids), then by the leaf that refers to them first
/// (its path, its owner as paired, the position in its list), else in the
/// order they first appear among owners whose first leaf has the same
/// path. A pair whose source owner is an id gives one
/// difference on the id itself, at the owner's leaf that holds its own id
/// (`…/05de`, `….pre.pid`) or else its first; so does a stand-in paired
/// with an owner that has an id, but not one paired with a stand-in, nor a
/// slot. The pair's leaves and the references to it are then compared as one
/// owner's.
pub fn compare(
    source: &[Leaf],
    written: &[Leaf],
    ids: &IdMap,
    notes: &[NoteKind],
) -> Vec<Difference> {
    let mut work = Work::memory();
    let a = Stored::Memory(source);
    let b = Stored::Memory(written);
    compare_stored(&a, &b, ids, notes, &mut work)
}

/// The leaves of one file: in memory, or on disk.
enum Stored<'a> {
    Memory(&'a [Leaf]),
    Disk(&'a LeafFile),
}

impl Stored<'_> {
    fn each(&self, f: &mut dyn FnMut(&Leaf)) {
        match self {
            Stored::Memory(l) => l.iter().for_each(f),
            Stored::Disk(d) => read_records(&d.path, &d.paths, f),
        }
    }
    fn len(&self) -> usize {
        match self {
            Stored::Memory(l) => l.len(),
            Stored::Disk(d) => d.len,
        }
    }
}

/// The leaves of one file on disk.
pub struct LeafFile {
    path: PathBuf,
    paths: Vec<String>,
    len: usize,
}

/// Writes leaves to a file, their paths interned.
struct LeafWriter {
    out: std::io::BufWriter<std::fs::File>,
    path: PathBuf,
    index: HashMap<String, u32>,
    paths: Vec<String>,
    len: usize,
}

impl LeafWriter {
    fn new(path: PathBuf) -> LeafWriter {
        let file = std::fs::File::create(&path)
            .unwrap_or_else(|e| panic!("census scratch {}: {e}", path.display()));
        LeafWriter {
            out: std::io::BufWriter::with_capacity(1 << 20, file),
            path,
            index: HashMap::new(),
            paths: Vec::new(),
            len: 0,
        }
    }

    fn put(&mut self, leaf: &Leaf) {
        let path = match self.index.get(&leaf.path) {
            Some(&i) => i,
            None => {
                let i = self.paths.len() as u32;
                self.index.insert(leaf.path.clone(), i);
                self.paths.push(leaf.path.clone());
                i
            }
        };
        self.len += 1;
        write_record(&mut self.out, path, leaf.owner, &leaf.value)
            .unwrap_or_else(|e| panic!("census scratch {}: {e}", self.path.display()));
    }

    fn finish(mut self) -> LeafFile {
        use std::io::Write;
        self.out
            .flush()
            .unwrap_or_else(|e| panic!("census scratch {}: {e}", self.path.display()));
        LeafFile {
            path: self.path,
            paths: self.paths,
            len: self.len,
        }
    }
}

fn write_record(
    w: &mut impl std::io::Write,
    path: u32,
    owner: Option<u32>,
    value: &LeafValue,
) -> std::io::Result<()> {
    w.write_all(&path.to_le_bytes())?;
    w.write_all(&[u8::from(owner.is_some())])?;
    w.write_all(&owner.unwrap_or(0).to_le_bytes())?;
    match value {
        LeafValue::Int(i) => {
            w.write_all(&[0])?;
            w.write_all(&i.to_le_bytes())
        }
        LeafValue::Float(x) => {
            w.write_all(&[1])?;
            w.write_all(&x.to_bits().to_le_bytes())
        }
        LeafValue::Str(s) => {
            w.write_all(&[2])?;
            w.write_all(&(s.len() as u32).to_le_bytes())?;
            w.write_all(s.as_bytes())
        }
        LeafValue::Ids(v) => {
            w.write_all(&[3])?;
            w.write_all(&(v.len() as u32).to_le_bytes())?;
            v.iter().try_for_each(|i| w.write_all(&i.to_le_bytes()))
        }
        LeafValue::Bytes { len, hash } => {
            w.write_all(&[4])?;
            w.write_all(&(*len as u64).to_le_bytes())?;
            w.write_all(&hash.to_le_bytes())
        }
    }
}

fn take<const N: usize>(r: &mut impl std::io::Read) -> [u8; N] {
    let mut b = [0; N];
    r.read_exact(&mut b).expect("a whole record");
    b
}

/// Every record of a file [`write_record`] wrote, in order.
fn read_records(path: &Path, paths: &[String], f: &mut dyn FnMut(&Leaf)) {
    use std::io::{BufRead, Read};
    let file = std::fs::File::open(path)
        .unwrap_or_else(|e| panic!("census scratch {}: {e}", path.display()));
    let mut r = std::io::BufReader::with_capacity(1 << 20, file);
    let mut leaf = Leaf {
        path: String::new(),
        owner: None,
        value: LeafValue::Int(0),
    };
    while !r.fill_buf().expect("read census scratch").is_empty() {
        let p = u32::from_le_bytes(take(&mut r)) as usize;
        let has = take::<1>(&mut r)[0] != 0;
        let owner = u32::from_le_bytes(take(&mut r));
        leaf.path.clear();
        leaf.path.push_str(&paths[p]);
        leaf.owner = has.then_some(owner);
        leaf.value = match take::<1>(&mut r)[0] {
            0 => LeafValue::Int(i128::from_le_bytes(take(&mut r))),
            1 => LeafValue::Float(f64::from_bits(u64::from_le_bytes(take(&mut r)))),
            2 => {
                let n = u32::from_le_bytes(take(&mut r)) as usize;
                let mut s = vec![0; n];
                r.read_exact(&mut s).expect("a whole record");
                LeafValue::Str(String::from_utf8(s).expect("utf-8"))
            }
            3 => {
                let n = u32::from_le_bytes(take(&mut r)) as usize;
                LeafValue::Ids((0..n).map(|_| u32::from_le_bytes(take(&mut r))).collect())
            }
            _ => LeafValue::Bytes {
                len: u64::from_le_bytes(take(&mut r)) as usize,
                hash: u64::from_le_bytes(take(&mut r)),
            },
        };
        f(&leaf);
    }
}

/// Where a comparison keeps what does not fit in memory.
pub struct Work {
    /// The directory of this run, removed when it ends; `None` keeps
    /// everything in memory.
    dir: Option<PathBuf>,
}

/// The leaves one partition of a comparison holds at most, about.
const PARTITION: usize = 3_000_000;

impl Work {
    fn memory() -> Work {
        Work { dir: None }
    }

    /// A directory of its own under `SKPWRIGHT_CENSUS_SCRATCH`, else the
    /// system's temporary directory.
    fn disk() -> Work {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let root = std::env::var_os("SKPWRIGHT_CENSUS_SCRATCH")
            .map_or_else(std::env::temp_dir, PathBuf::from);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = root.join(format!("skp-census-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir)
            .unwrap_or_else(|e| panic!("census scratch {}: {e}", dir.display()));
        Work { dir: Some(dir) }
    }

    fn writer(&self, name: &str) -> LeafWriter {
        LeafWriter::new(self.dir.as_ref().expect("a disk run").join(name))
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        if let Some(d) = &self.dir {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

// ------------------------------------------------- D15: spelling and order

/// Lists whose order carries no content (design D15): compared as multisets.
pub const ORDER_FREE: &[(&str, &str)] = &[
    (
        "AttrContainer.dictionaries",
        "a container's dictionaries are picked by name (recon section 11); \
         its placements keep their order among themselves",
    ),
    (
        "File17.fonts",
        "the fonts are referred to, not placed (recon section 11)",
    ),
    (
        "File17.styles",
        "the styles are referred to, not placed (recon section 11)",
    ),
    (
        "File17.space.definitions",
        "the definitions are referred to, not placed (recon section 11)",
    ),
];

/// Where an arc's end angle 0 and 2 pi say one thing, when its start is 0:
/// (end path, start path).
const FULL_CIRCLES: &[(&str, &str)] = &[
    ("ArcCurve17.params[10]", "ArcCurve17.params[9]"),
    ("RadialDimension17.arc[10]", "RadialDimension17.arc[9]"),
    ("model.dat/*/4c2c/4c2d[15]", "model.dat/*/4c2c/4c2d[14]"),
];

/// The fields of the save history's entries (spec §16.27), each a leaf below
/// this path: the application, the time and the build's number.
const HISTORY: &str = "meta/meta.dat/0064/0078/00c8/00c9/00ca/";
const APP: &str = "00cb";
const TIME: &str = "00cc";
const NUMBER: &str = "00cd";

/// One entry of the save history, by field.
type SaveFields = BTreeMap<String, LeafValue>;

const WATERMARKS: &str = "Style17.items[5001].ptr";
const SET_NAME: &str = "model.dat/*/61a8/61a9/61aa/61ab";
const SET_ENTRY: &str = "model.dat/*/61a8/61a9/61aa/61ac/*";

/// What one file says that the spellings of its content depend on.
#[derive(Default)]
pub struct Spellings {
    /// The first layer of the list: a null layer is this one.
    first_layer: Option<u32>,
    /// Attribute containers with no children: a null pointer is one.
    empty: HashSet<u32>,
    /// The start angle of an arc that starts at 0 (or -0), by the start
    /// path and owner.
    from_zero: HashMap<(&'static str, Option<u32>), f64>,
    /// The watermarks each style lists: how many, and whether one is null.
    marks: HashMap<Option<u32>, (usize, bool)>,
    /// Owners of an archive `PrintOptions` set, and of any set with entries.
    print_sets: HashSet<u32>,
    filled_sets: HashSet<u32>,
    /// Style documents' watermark items (by path up to the item) that hold a
    /// list, and those that list more than the model-space marker.
    lists: HashSet<String>,
    watermarked: HashSet<String>,
    /// A hash of each image object's leaves.
    images: BTreeMap<u32, u64>,
    /// Each image object's id by content, and the objects whose content
    /// another one already stands for.
    canon: HashMap<u32, u32>,
    copies: HashSet<u32>,
    /// The version label, and the save history, which is compared entry by
    /// entry ([`history_differences`]).
    label: String,
    history: Vec<SaveFields>,
    /// The model revision (meta `0x74`).
    revision: Option<i128>,
}

/// Where the ids of image objects by content start: below [`SYNTHETIC`].
const IMAGES: u32 = 0x5800_0000;

const WATERMARK_ITEM: &str = "/item[5001]";

/// The path of a style document's watermark item, for a leaf inside it.
fn watermark_item(path: &str) -> Option<&str> {
    let at = path.find(WATERMARK_ITEM)?;
    path.starts_with("styles/")
        .then(|| &path[..at + WATERMARK_ITEM.len()])
}

impl Spellings {
    fn learn(&mut self, l: &Leaf) {
        if let Some(field) = l.path.strip_prefix(HISTORY) {
            // An entry starts with its application, and holds a field once.
            let last = self.history.last();
            if field == APP || last.is_none_or(|e| e.contains_key(field)) {
                self.history.push(SaveFields::new());
            }
            if let Some(e) = self.history.last_mut() {
                e.insert(field.to_string(), l.value.clone());
            }
        }
        if let ("header/version", LeafValue::Str(v)) = (l.path.as_str(), &l.value) {
            self.label.clone_from(v);
        }
        if let ("meta/meta.dat/0064/0074", LeafValue::Int(v)) = (l.path.as_str(), &l.value) {
            self.revision = Some(*v);
        }
        if let Some(item) = watermark_item(&l.path) {
            if l.path.ends_with("wmlist@count") {
                self.lists.insert(item.to_string());
            }
            if l.path.ends_with("screenimage@name")
                && !matches!(&l.value, LeafValue::Str(s)
                    if s == "<MODEL SPACE>" || s == "&lt;MODEL SPACE&gt;")
            {
                self.watermarked.insert(item.to_string());
            }
        }
        if let (true, Some(o)) = (l.path.starts_with("Dib."), l.owner) {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (&l.path, format!("{:?}", l.value)).hash(&mut h);
            let sum = self.images.entry(o).or_default();
            *sum = sum.wrapping_add(h.finish());
        }
        match (l.path.as_str(), &l.value) {
            ("File17.space.layers", LeafValue::Ids(v)) => self.first_layer = v.first().copied(),
            ("AttrContainer.dictionaries", LeafValue::Ids(v)) if v.is_empty() => {
                self.empty.extend(l.owner);
            }
            (WATERMARKS, LeafValue::Ids(v)) => {
                let e = self.marks.entry(l.owner).or_default();
                e.0 += 1;
                e.1 |= v.as_slice() == [0];
            }
            (p, LeafValue::Str(s)) if s == "PrintOptions" && matches(SET_NAME, p) => {
                self.print_sets.extend(l.owner);
            }
            (p, _) if matches(SET_ENTRY, p) => self.filled_sets.extend(l.owner),
            (p, LeafValue::Float(x)) if *x == 0.0 => {
                for (_, start) in FULL_CIRCLES {
                    if matches(start, p) {
                        self.from_zero.insert((start, l.owner), *x);
                    }
                }
            }
            _ => {}
        }
    }

    /// Identical image bytes are one content whether one object is shared
    /// or each holder has its own: such objects get one id, of the content.
    fn finish(&mut self) {
        let mut seen = HashSet::new();
        for (&o, &h) in &self.images {
            self.canon.insert(o, IMAGES + (h % (1 << 23)) as u32);
            if !seen.insert(h) {
                self.copies.insert(o);
            }
        }
    }

    /// The leaf as the comparison reads it, `None` where it says nothing.
    fn spell<'l>(&self, l: &'l Leaf) -> Option<std::borrow::Cow<'l, Leaf>> {
        if l.owner.is_some_and(|o| self.copies.contains(&o))
            || l.path.starts_with(HISTORY)
            || watermark_item(&l.path)
                .is_some_and(|i| self.lists.contains(i) && !self.watermarked.contains(i))
        {
            return None;
        }
        let mut l = self.spell_value(l)?;
        if let Some(&c) = l.owner.and_then(|o| self.canon.get(&o)) {
            l.to_mut().owner = Some(c);
        }
        if let LeafValue::Ids(v) = &l.value {
            if v.iter().any(|i| self.canon.contains_key(i)) {
                let v = v.iter().map(|i| *self.canon.get(i).unwrap_or(i)).collect();
                l.to_mut().value = LeafValue::Ids(v);
            }
        }
        Some(l)
    }

    fn spell_value<'l>(&self, l: &'l Leaf) -> Option<std::borrow::Cow<'l, Leaf>> {
        use std::borrow::Cow;
        if let Some(o) = l.owner {
            if self.empty.contains(&o)
                || (self.print_sets.contains(&o) && !self.filled_sets.contains(&o))
            {
                return None;
            }
        }
        match &l.value {
            LeafValue::Ids(v) => {
                if l.path == WATERMARKS && self.marks.get(&l.owner) == Some(&(1, true)) {
                    return None;
                }
                // The file's list of a null watermark only says what an
                // empty one says.
                if l.path == "File17.watermarks" && v.as_slice() == [0] {
                    let mut n = l.clone();
                    n.value = LeafValue::Ids(Vec::new());
                    return Some(Cow::Owned(n));
                }
                let null = (l.path.ends_with(".attrs") && v.iter().any(|i| self.empty.contains(i)))
                    || (l.path.ends_with(".drawbase.layer")
                        && self.first_layer.is_some_and(|f| v.as_slice() == [f]));
                if null {
                    let mut n = l.clone();
                    n.value = LeafValue::Ids(vec![0]);
                    return Some(Cow::Owned(n));
                }
            }
            LeafValue::Float(x) if *x == std::f64::consts::TAU => {
                // The end equal to the start by its bits: 0.0 is not -0.0.
                let start = FULL_CIRCLES
                    .iter()
                    .filter(|(end, _)| matches(end, &l.path))
                    .find_map(|(_, start)| self.from_zero.get(&(*start, l.owner)));
                if let Some(&start) = start {
                    let mut n = l.clone();
                    n.value = LeafValue::Float(start);
                    return Some(Cow::Owned(n));
                }
            }
            _ => {}
        }
        Some(Cow::Borrowed(l))
    }
}

// -------------------------------------------------------------- pairing

/// Ids of a written file in the source's numbering: a written slot that the
/// map does not take back to a source slot is put past every u32, where it
/// matches nothing in the source. Owners paired after that are then renamed.
struct Numbering {
    back: HashMap<u32, u32>,
    paired: HashMap<u64, u64>,
}

impl Numbering {
    fn id(&self, id: u32) -> u64 {
        match self.back.get(&id) {
            Some(&s) => u64::from(s),
            None if id >= LOCAL => u64::from(id) | 1 << 32,
            None => u64::from(id),
        }
    }
    fn renamed(&self, id: u32) -> u64 {
        let id = self.id(id);
        self.paired.get(&id).copied().unwrap_or(id)
    }
}

/// Interned paths.
#[derive(Default)]
struct Paths {
    index: HashMap<String, u32>,
    names: Vec<String>,
}

impl Paths {
    fn id(&mut self, p: &str) -> u32 {
        if let Some(&i) = self.index.get(p) {
            return i;
        }
        let i = self.names.len() as u32;
        self.index.insert(p.to_string(), i);
        self.names.push(p.to_string());
        i
    }
}

/// The first leaf that refers to an owner from elsewhere: its path, its
/// owner, its rank among the leaves of that path and owner, and the position
/// in its list.
type Place = (u32, Option<u64>, u32, u32);

/// What a file says about one owner, packed: a large file has millions.
#[derive(Clone, Copy)]
struct Owner {
    /// The path of its first leaf, [`NONE`] for an owner that is only
    /// referred to.
    kind: u32,
    /// Whether `content`, `names` hold anything.
    has: u8,
    /// A hash of its leaves that hold no ids, and of its string leaves: its
    /// names, which a write changes less often than its numbers.
    content: u64,
    names: u64,
    /// The [`Place`] of its first referrer; the path is [`NONE`] without
    /// one.
    r_path: u32,
    r_rank: u32,
    r_pos: u32,
    /// The referrer's owner, [`NO_OWNER`] for none.
    r_owner: u64,
}

const NONE: u32 = u32::MAX;
const NO_OWNER: u64 = u64::MAX;
const CONTENT: u8 = 1;
const NAMES: u8 = 2;

impl Owner {
    fn content(&self) -> Option<u64> {
        (self.has & CONTENT != 0).then_some(self.content)
    }
    fn names(&self) -> Option<u64> {
        (self.has & NAMES != 0).then_some(self.names)
    }
    fn kind(&self) -> Option<u32> {
        (self.kind != NONE).then_some(self.kind)
    }
    fn referrer(&self) -> Option<Place> {
        (self.r_path != NONE).then(|| {
            let owner = (self.r_owner != NO_OWNER).then_some(self.r_owner);
            (self.r_path, owner, self.r_rank, self.r_pos)
        })
    }
}

#[derive(Default)]
struct Owners {
    order: Vec<u64>,
    index: HashMap<u64, u32>,
    records: Vec<Owner>,
    /// The (path, owner) of the leaves that hold ids, by hash: the ones
    /// seen, and for those seen again how many there have been.
    seen: HashSet<u64>,
    again: HashMap<u64, u32>,
}

impl Owners {
    fn owner(&mut self, id: u64) -> &mut Owner {
        let next = self.records.len() as u32;
        let i = *self.index.entry(id).or_insert(next);
        if i == next {
            self.records.push(Owner {
                kind: NONE,
                has: 0,
                content: 0,
                names: 0,
                r_path: NONE,
                r_rank: 0,
                r_pos: 0,
                r_owner: NO_OWNER,
            });
        }
        &mut self.records[i as usize]
    }

    fn get(&self, id: u64) -> Option<&Owner> {
        self.index.get(&id).map(|&i| &self.records[i as usize])
    }

    /// The number of leaves of this path and owner before this one.
    fn rank(&mut self, path: u32, owner: Option<u64>) -> u32 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (path, owner).hash(&mut h);
        let key = h.finish();
        if self.seen.insert(key) {
            return 0;
        }
        let n = self.again.entry(key).or_insert(0);
        *n += 1;
        *n
    }

    fn add(&mut self, path: u32, owner: Option<u64>, ids: Option<&[u64]>, value: &LeafValue) {
        if let Some(id) = owner {
            let o = self.owner(id);
            if o.kind == NONE {
                o.kind = path;
                self.order.push(id);
            }
            if ids.is_none() {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                path.hash(&mut h);
                match value {
                    LeafValue::Int(i) => (0u8, *i).hash(&mut h),
                    LeafValue::Float(x) => (1u8, x.to_bits()).hash(&mut h),
                    LeafValue::Str(s) => (2u8, s).hash(&mut h),
                    LeafValue::Bytes { len, hash } => (3u8, *len, *hash).hash(&mut h),
                    LeafValue::Ids(_) => unreachable!("ids are given"),
                }
                let h = h.finish();
                let o = self.owner(id);
                o.content = o.content.rotate_left(5) ^ h;
                o.has |= CONTENT;
                if matches!(value, LeafValue::Str(_)) {
                    o.names = o.names.rotate_left(5) ^ h;
                    o.has |= NAMES;
                }
            }
        }
        let Some(ids) = ids else { return };
        let rank = self.rank(path, owner);
        for (pos, &id) in ids.iter().enumerate() {
            if owner != Some(id) {
                let o = self.owner(id);
                if o.r_path == NONE {
                    o.r_path = path;
                    o.r_owner = owner.unwrap_or(NO_OWNER);
                    o.r_rank = rank;
                    o.r_pos = pos as u32;
                }
            }
        }
    }

    /// The ranks are needed while the table is built only.
    fn built(&mut self) {
        self.seen = HashSet::new();
        self.again = HashMap::new();
    }

    fn kind(&self, id: u64) -> Option<u32> {
        self.get(id).and_then(Owner::kind)
    }
}

/// Whether an owner's id says nothing of which object it is in the other
/// file: a stand-in, which is a hash cut to a small range, so that two
/// objects can be given one number.
fn stand_in_owner(id: u64) -> bool {
    (u64::from(SYNTHETIC)..u64::from(LOCAL)).contains(&id)
}

/// The whole content of one file's owners, for those whose ids are not their
/// identity: its own leaves, what it holds (by first referrer, in any
/// order), and what refers to it, up to an owner with an id of the file's.
struct Signatures<'a> {
    owners: &'a Owners,
    held: HashMap<u64, u64>,
}

/// How far the holders and the held are followed.
const DEPTH: usize = 6;

fn hash_all(x: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

impl<'a> Signatures<'a> {
    fn new(owners: &'a Owners) -> Signatures<'a> {
        let mut held: HashMap<u64, u64> = HashMap::new();
        for _ in 0..3 {
            let mut next: HashMap<u64, u64> = HashMap::new();
            for &id in &owners.order {
                let Some(r) = owners.get(id) else { continue };
                if r.r_owner != NO_OWNER {
                    let h = hash_all((
                        r.r_path,
                        r.kind,
                        r.content(),
                        held.get(&id).copied().unwrap_or(0),
                    ));
                    let sum = next.entry(r.r_owner).or_default();
                    *sum = sum.wrapping_add(h);
                }
            }
            held = next;
        }
        Signatures { owners, held }
    }

    /// Whether anything besides what it holds says which object it is.
    fn placed(&self, id: u64) -> bool {
        (self.owners.get(id)).is_some_and(|r| r.content().is_some() || r.r_path != NONE)
    }

    fn of(&self, id: u64) -> u64 {
        self.up(id, DEPTH)
    }

    fn up(&self, id: u64, depth: usize) -> u64 {
        let Some(r) = self.owners.get(id) else {
            return 0;
        };
        let holder = match r.r_owner {
            NO_OWNER => 0,
            h if h < u64::from(SYNTHETIC) => h,
            h if depth > 0 => self.up(h, depth - 1),
            _ => 0,
        };
        let held = self.held.get(&id).copied().unwrap_or(0);
        hash_all((r.kind, r.content(), r.names(), held, r.r_path, holder))
    }
}

/// Pair the owners left on both sides whose whole content is unique to them
/// on both sides.
fn unique_whole(
    sa: &Signatures,
    sb: &Signatures,
    lone_a: &[u64],
    lone_b: &[u64],
    used: &mut (HashSet<u64>, HashSet<u64>),
    pairs: &mut Vec<(u64, u64)>,
) {
    let count = |s: &Signatures, ids: &[u64]| {
        let mut m: HashMap<u64, (usize, u64)> = HashMap::new();
        for &id in ids.iter().filter(|&&i| stand_in_owner(i) && s.placed(i)) {
            m.entry(s.of(id)).or_insert((0, id)).0 += 1;
        }
        m
    };
    let (ca, cb) = (count(sa, lone_a), count(sb, lone_b));
    for (k, &(n, o)) in &ca {
        if let (1, Some(&(1, w))) = (n, cb.get(k)) {
            pairs.push((o, w));
            used.0.insert(o);
            used.1.insert(w);
        }
    }
}

/// Pair the owners left on both sides whose content (or, with `names`, whose
/// string leaves) is unique to them in their kind on both sides.
fn unique(
    a: &Owners,
    b: &Owners,
    lone_a: &[u64],
    lone_b: &[u64],
    names: bool,
    used: &mut (HashSet<u64>, HashSet<u64>),
    pairs: &mut Vec<(u64, u64)>,
) {
    let key = |o: &Owners, id: u64| {
        let r = o.get(id)?;
        Some((r.kind()?, if names { r.names()? } else { r.content()? }))
    };
    let count = |o: &Owners, ids: &[u64], skip: &HashSet<u64>| {
        let mut m: HashMap<(u32, u64), (usize, u64)> = HashMap::new();
        for &id in ids.iter().filter(|i| !skip.contains(i)) {
            if let Some(k) = key(o, id) {
                m.entry(k).or_insert((0, id)).0 += 1;
            }
        }
        m
    };
    let (ca, cb) = (count(a, lone_a, &used.0), count(b, lone_b, &used.1));
    for &o in lone_a {
        if used.0.contains(&o) {
            continue;
        }
        let Some(k) = key(a, o) else { continue };
        if let (Some(&(1, _)), Some(&(1, w))) = (ca.get(&k), cb.get(&k)) {
            pairs.push((o, w));
            used.0.insert(o);
            used.1.insert(w);
        }
    }
}

/// The owners whose leaves differ, paired: (source owner, written owner).
///
/// An id both files hold for the same kind of entity with the same content
/// is settled; a stand-in, which two objects can share, only with the same
/// whole content ([`Signatures`]). Of the rest, stand-ins of one whole
/// content pair first. An owner whose content is unique to it in its
/// kind on both sides pairs with the one that has that content (an id the
/// writer moved from one entity to another), then one whose names (its
/// string leaves) are unique in that way (an entity the writer gave a fresh
/// id that another entity of the source holds); an id left on both sides
/// pairs with itself (a changed field), a stand-in only after the pairing by
/// referrer and only under the same holder; the rest pair by the place that
/// refers to them first, to the end, then by order. A written owner still left over,
/// such as a fresh id the writer gave the second of two entities that held
/// one id, pairs with the id the source holds at the place that refers to
/// it first.
fn pair_owners(
    a: &Owners,
    b: &Owners,
    source: &Stored,
    spell: &Spellings,
    paths: &mut Paths,
) -> Vec<(u64, u64)> {
    let same_kind = |id: u64| a.kind(id).is_some() && a.kind(id) == b.kind(id);
    let (sa, sb) = (Signatures::new(a), Signatures::new(b));
    let settled = |id: u64| {
        same_kind(id)
            && a.get(id).and_then(Owner::content) == b.get(id).and_then(Owner::content)
            && (!stand_in_owner(id) || sa.of(id) == sb.of(id))
    };
    let lone_a: Vec<u64> = a.order.iter().copied().filter(|&o| !settled(o)).collect();
    let lone_b: Vec<u64> = b.order.iter().copied().filter(|&w| !settled(w)).collect();
    if lone_a.is_empty() || lone_b.is_empty() {
        return Vec::new();
    }
    let mut pairs: Vec<(u64, u64)> = Vec::new();

    // Unique whole content of stand-ins, then unique content, then unique
    // names: a pair whose ids differ still shows as a difference on the id.
    let mut used = (HashSet::new(), HashSet::new());
    unique_whole(&sa, &sb, &lone_a, &lone_b, &mut used, &mut pairs);
    unique(a, b, &lone_a, &lone_b, false, &mut used, &mut pairs);
    unique(a, b, &lone_a, &lone_b, true, &mut used, &mut pairs);
    // The same id.
    let in_b: HashSet<u64> = lone_b.iter().copied().collect();
    for &o in &lone_a {
        let free = !used.0.contains(&o) && !used.1.contains(&o);
        if !stand_in_owner(o) && free && in_b.contains(&o) && same_kind(o) {
            pairs.push((o, o));
            used.0.insert(o);
            used.1.insert(o);
        }
    }
    let (mut used_a, mut used_b) = used;
    // The place that refers to them, then order.
    let mut by_ref: HashMap<Place, u64> = HashMap::new();
    let mut by_kind: HashMap<u32, VecDeque<u64>> = HashMap::new();
    for &w in lone_b.iter().filter(|w| !used_b.contains(w)) {
        if let Some(r) = b.get(w).and_then(Owner::referrer) {
            by_ref.entry(r).or_insert(w);
        }
        if let Some(k) = b.kind(w) {
            by_kind.entry(k).or_default().push_back(w);
        }
    }
    let mut written_of: HashMap<u64, u64> = pairs.iter().copied().collect();
    // The written number of a source holder, where it is known.
    let holder = |written_of: &HashMap<u64, u64>, r: u64| {
        written_of
            .get(&r)
            .copied()
            .or_else(|| (r < u64::from(SYNTHETIC) || settled(r)).then_some(r))
    };
    let referred = |written_of: &HashMap<u64, u64>, used_b: &HashSet<u64>, o: u64| {
        let kind = a.kind(o)?;
        let (path, owner, rank, pos) = a.get(o).and_then(Owner::referrer)?;
        let owner = match owner {
            Some(r) => Some(holder(written_of, r)?),
            None => None,
        };
        by_ref
            .get(&(path, owner, rank, pos))
            .copied()
            .filter(|&w| !used_b.contains(&w) && b.kind(w) == Some(kind))
    };
    // To the end: a holder paired late still settles whom it holds, which
    // waits for it.
    let by_referrer = |queue: Vec<u64>,
                       written_of: &mut HashMap<u64, u64>,
                       used_a: &mut HashSet<u64>,
                       used_b: &mut HashSet<u64>,
                       waiting: &mut HashMap<u64, Vec<u64>>,
                       pairs: &mut Vec<(u64, u64)>| {
        let mut queue = VecDeque::from(queue);
        while let Some(o) = queue.pop_front() {
            if used_a.contains(&o) {
                continue;
            }
            if let Some(w) = referred(written_of, used_b, o) {
                used_a.insert(o);
                used_b.insert(w);
                written_of.insert(o, w);
                pairs.push((o, w));
                queue.extend(waiting.remove(&o).into_iter().flatten());
            } else if let Some(r) = a.get(o).map(|r| r.r_owner) {
                if r != NO_OWNER && holder(written_of, r).is_none() {
                    waiting.entry(r).or_default().push(o);
                }
            }
        }
    };
    let mut waiting: HashMap<u64, Vec<u64>> = HashMap::new();
    by_referrer(
        lone_a.clone(),
        &mut written_of,
        &mut used_a,
        &mut used_b,
        &mut waiting,
        &mut pairs,
    );
    // A stand-in's number again, under the same holder.
    for &o in &lone_a {
        if !stand_in_owner(o) || used_a.contains(&o) || used_b.contains(&o) || !in_b.contains(&o) {
            continue;
        }
        let holds = match (a.get(o), b.get(o)) {
            (Some(x), Some(y)) if x.r_owner == NO_OWNER => y.r_owner == NO_OWNER,
            (Some(x), Some(y)) => holder(&written_of, x.r_owner) == Some(y.r_owner),
            _ => false,
        };
        if holds && same_kind(o) {
            used_a.insert(o);
            used_b.insert(o);
            written_of.insert(o, o);
            pairs.push((o, o));
            let held = waiting.remove(&o).unwrap_or_default();
            by_referrer(
                held,
                &mut written_of,
                &mut used_a,
                &mut used_b,
                &mut waiting,
                &mut pairs,
            );
        }
    }
    for &o in &lone_a {
        if used_a.contains(&o) {
            continue;
        }
        let Some(kind) = a.kind(o) else { continue };
        let w = referred(&written_of, &used_b, o).or_else(|| {
            let q = by_kind.get_mut(&kind)?;
            while let Some(w) = q.pop_front() {
                if !used_b.contains(&w) {
                    return Some(w);
                }
            }
            None
        });
        if let Some(w) = w {
            used_a.insert(o);
            used_b.insert(w);
            written_of.insert(o, w);
            pairs.push((o, w));
        }
    }
    // Written owners still alone: the source's id at their first referrer.
    let source_of: HashMap<u64, u64> = pairs.iter().map(|&(o, w)| (w, o)).collect();
    let mut asked: Vec<(u64, Place)> = Vec::new();
    for &w in &lone_b {
        if used_b.contains(&w) {
            continue;
        }
        let Some((path, owner, rank, pos)) = b.get(w).and_then(Owner::referrer) else {
            continue;
        };
        let owner = owner.map(|r| source_of.get(&r).copied().unwrap_or(r));
        asked.push((w, (path, owner, rank, pos)));
    }
    if !asked.is_empty() {
        let wanted: HashSet<(u32, Option<u64>)> = asked.iter().map(|(_, p)| (p.0, p.1)).collect();
        let mut held: HashMap<(u32, Option<u64>), Vec<Vec<u64>>> = HashMap::new();
        source.each(&mut |l| {
            let LeafValue::Ids(_) = l.value else { return };
            let Some(l) = spell.spell(l) else { return };
            let key = (paths.id(&l.path), l.owner.map(u64::from));
            if let (true, LeafValue::Ids(v)) = (wanted.contains(&key), &l.value) {
                held.entry(key)
                    .or_default()
                    .push(v.iter().map(|&i| u64::from(i)).collect());
            }
        });
        for (w, (path, owner, rank, pos)) in asked {
            let x = held
                .get(&(path, owner))
                .and_then(|g| g.get(rank as usize))
                .and_then(|v| v.get(pos as usize).copied());
            let free = |x: &u64| !settled(*x) && !used_a.contains(x) && a.kind(*x) == b.kind(w);
            if let Some(x) = x.filter(free) {
                used_a.insert(x);
                used_b.insert(w);
                pairs.push((x, w));
            }
        }
    }
    // A written stand-in left over whose number a pair takes for another
    // object is moved past every id, so that the two are not merged.
    let taken: HashSet<u64> = pairs.iter().map(|&(o, _)| o).collect();
    for &w in &lone_b {
        if stand_in_owner(w) && !used_b.contains(&w) && taken.contains(&w) {
            pairs.push((w | 1 << 32, w));
        }
    }
    pairs.retain(|&(o, w)| o != w);
    pairs
}

// -------------------------------------------------------------- comparing

/// The comparison, in four passes over the two files (design D13): what the
/// spellings depend on, the owner tables, the pairing, then the leaves by
/// partition.
fn compare_stored(
    source: &Stored,
    written: &Stored,
    ids: &IdMap,
    notes: &[NoteKind],
    work: &mut Work,
) -> Vec<Difference> {
    let mut spell = (Spellings::default(), Spellings::default());
    source.each(&mut |l| spell.0.learn(l));
    written.each(&mut |l| spell.1.learn(l));
    spell.0.finish();
    spell.1.finish();
    between_passes("facts");

    let mut numbering = Numbering {
        back: ids.iter().map(|(&s, &w)| (w, s)).collect(),
        paired: HashMap::new(),
    };
    let mut paths = Paths::default();
    let mut a = Owners::default();
    let mut scratch: Vec<u64> = Vec::new();
    source.each(&mut |l| {
        let Some(l) = spell.0.spell(l) else { return };
        let path = paths.id(&l.path);
        let held = match &l.value {
            LeafValue::Ids(v) => {
                scratch.clear();
                scratch.extend(v.iter().map(|&i| u64::from(i)));
                Some(scratch.as_slice())
            }
            _ => None,
        };
        a.add(path, l.owner.map(u64::from), held, &l.value);
    });
    a.built();
    let mut b = Owners::default();
    written.each(&mut |l| {
        let Some(l) = spell.1.spell(l) else { return };
        let path = paths.id(&l.path);
        let held = match &l.value {
            LeafValue::Ids(v) => {
                scratch.clear();
                scratch.extend(v.iter().map(|&i| numbering.id(i)));
                Some(scratch.as_slice())
            }
            _ => None,
        };
        b.add(path, l.owner.map(|o| numbering.id(o)), held, &l.value);
    });
    b.built();
    between_passes("owner tables");

    let pairs = pair_owners(&a, &b, source, &spell.0, &mut paths);
    numbering.paired = pairs.iter().map(|&(o, w)| (w, o)).collect();
    // The placements, in the source's numbering: their order is content.
    let placement = |o: &Owners, id: u64| {
        o.kind(id)
            .is_some_and(|p| paths.names[p as usize].starts_with("Ftc17."))
    };
    let mut placements: HashSet<u64> = HashSet::new();
    placements.extend(a.order.iter().copied().filter(|&i| placement(&a, i)));
    placements.extend(
        b.order
            .iter()
            .filter(|&&i| placement(&b, i))
            .map(|i| numbering.paired.get(i).copied().unwrap_or(*i)),
    );
    drop((a, b));
    between_passes("pairing");

    let mut diffs = id_differences(source, &spell.0, &pairs, notes);
    diffs.extend(history_differences(&spell.0, &spell.1));

    // Partitions of (path, owner), the key the leaves are matched by.
    let k = (source.len() + written.len()) / PARTITION + 1;
    let part = |path: &str, owner: Option<u64>| {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (path, owner).hash(&mut h);
        (h.finish() % k as u64) as usize
    };
    if k == 1 || work.dir.is_none() {
        let (mut x, mut y) = (Vec::new(), Vec::new());
        source.each(&mut |l| x.extend(spell.0.spell(l).map(|l| l.into_owned())));
        written.each(&mut |l| y.extend(spell.1.spell(l).map(|l| l.into_owned())));
        compare_partition(&x, &y, &numbering, &placements, notes, &mut diffs);
        named_differences(&mut diffs);
        return diffs;
    }
    let split = |side: &Stored, spell: &Spellings, name: &str, map: &dyn Fn(u32) -> u64| {
        let mut out: Vec<LeafWriter> = (0..k).map(|i| work.writer(&format!("{name}{i}"))).collect();
        side.each(&mut |l| {
            if let Some(l) = spell.spell(l) {
                out[part(&l.path, l.owner.map(map))].put(&l);
            }
        });
        out.into_iter().map(LeafWriter::finish).collect::<Vec<_>>()
    };
    let x = split(source, &spell.0, "source", &u64::from);
    let y = split(written, &spell.1, "written", &|o| numbering.renamed(o));
    between_passes("partitioned");
    for (x, y) in x.iter().zip(&y) {
        let load = |f: &LeafFile| {
            let mut v = Vec::with_capacity(f.len);
            Stored::Disk(f).each(&mut |l| v.push(l.clone()));
            v
        };
        compare_partition(
            &load(x),
            &load(y),
            &numbering,
            &placements,
            notes,
            &mut diffs,
        );
    }
    between_passes("compared");
    named_differences(&mut diffs);
    diffs
}

// ------------------------------------------------------- the save history

/// The differences of the save history, entry by entry in order. What the
/// write sets in it is identity, decided from the source's last entry (spec
/// §16.27): where that names the writing application, the write updates its
/// time and nothing else; where it names another, the write appends one
/// entry of the application's own. A build with no row records no save. A
/// file written at another row than its own holds that row's numbers in the
/// entries it carries ([`row_number`]). Any other difference is a loss.
fn history_differences(source: &Spellings, written: &Spellings) -> Vec<Difference> {
    fn bare(label: &str) -> &str {
        label.trim_start_matches('{').trim_end_matches('}')
    }
    fn app(e: Option<&SaveFields>) -> Option<&str> {
        match e?.get(APP)? {
            LeafValue::Str(app) => Some(app),
            _ => None,
        }
    }
    // A label with a row on both lines names two applications.
    let writer = |e: Option<&SaveFields>| {
        let (label, app) = (bare(&written.label), app(e)?);
        (build_table::ROWS.iter()).find(|r| r.label == label && r.app == app)
    };
    // A file has a row of its own where its label stands at its revision, on
    // either line.
    let own_row = build_table::ROWS
        .iter()
        .any(|r| r.label == bare(&source.label) && source.revision == Some(i128::from(r.revision)));
    let (a, b) = (&source.history, &written.history);
    let row = writer(b.last());
    let own = writer(a.last()).is_some();
    let updated = own && b.len() == a.len();
    let appended = !own && !a.is_empty() && b.len() == a.len() + 1 && row.is_some();
    let none = SaveFields::new();
    let mut out = Vec::new();
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).unwrap_or(&none), b.get(i).unwrap_or(&none));
        let fields: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
        for field in fields {
            let (was, is) = (x.get(field), y.get(field));
            let equal = matches!((was, is), (Some(a), Some(b)) if same(a, b));
            // The number of a carried entry, where the row is not the
            // file's own.
            let ruled = row
                .filter(|_| !own_row && i < a.len() && field == NUMBER)
                .and_then(|r| Some((r, app(a.get(i))?)));
            let set = match ruled {
                Some((row, app)) => {
                    let kept = is == Some(&row_number(row, app, was));
                    if kept && equal {
                        continue;
                    }
                    kept
                }
                None if equal => continue,
                None => {
                    (updated && i + 1 == a.len() && field == TIME && is.is_some())
                        || (appended
                            && i == a.len()
                            && [APP, TIME, NUMBER].contains(&field.as_str()))
                }
            };
            out.push(Difference {
                path: format!("{HISTORY}{field}"),
                owner: None,
                source: was.cloned(),
                written: is.cloned(),
                class: if set { Class::Identity } else { Class::Loss },
            });
        }
    }
    out
}

/// The number `row` gives a carried entry of `app` that holds `stored`
/// (spec §16.27): its first byte, and the rest what the row has for the
/// application. A desktop row keeps a number of the other platform as read.
fn row_number(row: &build_table::Row, app: &str, stored: Option<&LeafValue>) -> LeafValue {
    let stored = stored.and_then(|v| match v {
        LeafValue::Int(v) => u64::try_from(*v).ok(),
        _ => None,
    });
    let number = if row.web {
        evidence::web(app, stored)
    } else {
        let major = row.label.split('.').next().and_then(|m| m.parse().ok());
        evidence::desktop(app, stored, major.expect("a row's label is numbers"))
    };
    LeafValue::Int(i128::from(number))
}

// ------------------------------------- named differences across leaves

/// The named differences that no single leaf shows.
fn named_differences(diffs: &mut [Difference]) {
    added_thumbnails(diffs);
    renamed_entries(diffs);
    nested_definitions(diffs);
}

fn one_id(v: &Option<LeafValue>) -> Option<u32> {
    match v {
        Some(LeafValue::Ids(v)) if v.len() == 1 => Some(v[0]),
        _ => None,
    }
}

/// A thumbnail or preview object added where a stream file held none, with
/// what it is made of, or a 2021+ definition's reference that found no entry
/// and finds one now. One the file held that is lost or changed stays.
fn added_thumbnails(diffs: &mut [Difference]) {
    // A reference that finds an entry is read as the entry's content.
    for d in diffs.iter_mut() {
        if let (Some(LeafValue::Str(a)), Some(LeafValue::Str(b))) = (&d.source, &d.written) {
            if a.starts_with("thumbnails/") && b.starts_with("@entry ") {
                d.class = Class::Identity;
            }
        }
    }
    let mut added: HashSet<u32> = HashSet::new();
    for d in diffs.iter_mut() {
        let holds = matches!(
            d.path.as_str(),
            "File17.thumbnail" | "File17.preview" | "Def17.thumbnail"
        );
        if holds && one_id(&d.source) == Some(0) {
            if let Some(id) = one_id(&d.written).filter(|&id| id != 0) {
                added.insert(id);
                d.class = Class::Identity;
            }
        }
    }
    if added.is_empty() {
        return;
    }
    loop {
        let parts: Vec<u32> = diffs
            .iter()
            .filter(|d| d.source.is_none() && d.owner.is_some_and(|o| added.contains(&o)))
            .filter(|d| {
                matches!(d.path.as_str(), "Thumbnail.camera" | "Thumbnail.image")
                    || d.path.ends_with(".pre.attrs")
            })
            .filter_map(|d| one_id(&d.written))
            .filter(|&id| id != 0 && !added.contains(&id))
            .collect();
        if parts.is_empty() {
            break;
        }
        added.extend(parts);
    }
    for d in diffs.iter_mut() {
        if d.source.is_none() && d.owner.is_some_and(|o| added.contains(&o)) {
            d.class = Class::Identity;
        }
    }
}

/// A binary archive entry under another name in the same folder with the
/// same bytes. The references to it are compared by the content they find,
/// and the names a getter returns as they are.
fn renamed_entries(diffs: &mut [Difference]) {
    let key = |d: &Difference, v: &Option<LeafValue>| {
        let dir = d.path.rsplit_once('/')?.0;
        let entry = ["thumbnails", "materials/*", "classifications"].contains(&dir);
        match v {
            Some(LeafValue::Bytes { len, hash }) if entry => {
                Some((dir.to_string(), d.owner, *len, *hash))
            }
            _ => None,
        }
    };
    let mut added: HashMap<_, Vec<usize>> = HashMap::new();
    for (i, d) in diffs.iter().enumerate() {
        if d.source.is_none() {
            if let Some(k) = key(d, &d.written) {
                added.entry(k).or_default().push(i);
            }
        }
    }
    for i in 0..diffs.len() {
        if diffs[i].written.is_some() {
            continue;
        }
        let Some(k) = key(&diffs[i], &diffs[i].source) else {
            continue;
        };
        if let Some(j) = added.get_mut(&k).and_then(Vec::pop) {
            diffs[i].class = Class::Identity;
            diffs[j].class = Class::Identity;
        }
    }
}

/// Definitions a definition's own list held that are written in the root
/// list instead: an order difference, where the two lists account for each
/// other exactly.
fn nested_definitions(diffs: &mut [Difference]) {
    // The ids of `a` that are not in `b`.
    let without = |a: &[u32], b: &[u32]| {
        let mut b = b.to_vec();
        let mut out = Vec::new();
        for &x in a {
            match b.iter().position(|&y| y == x) {
                Some(i) => {
                    b.swap_remove(i);
                }
                None => out.push(x),
            }
        }
        out
    };
    let mut lists = Vec::new();
    let (mut left, mut gained) = (Vec::new(), Vec::new());
    for (i, d) in diffs.iter().enumerate() {
        let (Some(LeafValue::Ids(a)), Some(LeafValue::Ids(b))) = (&d.source, &d.written) else {
            continue;
        };
        let (gone, new) = (without(a, b), without(b, a));
        // Only the order differs: no part of a move.
        if gone.is_empty() && new.is_empty() {
            continue;
        }
        match d.path.as_str() {
            "Def17.space.definitions" if new.is_empty() => left.extend(gone),
            "File17.space.definitions" if gone.is_empty() => gained.extend(new),
            _ => continue,
        }
        lists.push(i);
    }
    left.sort_unstable();
    gained.sort_unstable();
    if !left.is_empty() && left == gained {
        for i in lists {
            diffs[i].class = Class::Identity;
        }
    }
}

/// One difference on the id of each paired owner that has one.
fn id_differences(
    source: &Stored,
    spell: &Spellings,
    pairs: &[(u64, u64)],
    notes: &[NoteKind],
) -> Vec<Difference> {
    // An image's id by content is a stand-in too.
    let stand_in = |id: u64| (u64::from(IMAGES)..u64::from(LOCAL)).contains(&id);
    let wanted: HashMap<u32, u64> = pairs
        .iter()
        .filter_map(|&(o, w)| {
            let o32 = u32::try_from(o).ok()?;
            // Two stand-ins of one class say nothing by their difference.
            let both = stand_in(o) && stand_in(w) && o >> 23 == w >> 23;
            (o32 < LOCAL && !both).then_some((o32, w))
        })
        .collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    // The owner's leaf that holds its own id, else its first; and the owners
    // that hold none in their preamble, whose own leaf shows the new one.
    let mut own: HashMap<u32, String> = HashMap::new();
    let mut first: HashMap<u32, String> = HashMap::new();
    let mut none: HashSet<u32> = HashSet::new();
    source.each(&mut |l| {
        let Some(l) = spell.spell(l) else { return };
        let Some(o) = l.owner.filter(|o| wanted.contains_key(o)) else {
            return;
        };
        first.entry(o).or_insert_with(|| l.path.clone());
        match &l.value {
            LeafValue::Ids(v) if v.as_slice() == [o] => {
                own.entry(o).or_insert_with(|| l.path.clone());
            }
            LeafValue::Ids(v) if v.as_slice() == [0] && l.path.ends_with(".pre.pid") => {
                none.insert(o);
            }
            _ => {}
        }
    });
    let mut wanted: Vec<(u32, u64)> = wanted.into_iter().collect();
    wanted.sort_unstable();
    let mut diffs = Vec::new();
    for (o, w) in wanted {
        if stand_in(u64::from(o)) && none.contains(&o) {
            continue;
        }
        let Some(path) = own.remove(&o).or_else(|| first.remove(&o)) else {
            continue;
        };
        let (was, is) = (LeafValue::Ids(vec![o]), LeafValue::Ids(vec![w as u32]));
        // The leaf only says where: what makes a value identity says
        // nothing of the owner's id.
        let mut class = classify(&path, Some(o), Some(&was), Some(&is), notes);
        if class == Class::Identity
            && !IDENTITY
                .iter()
                .any(|e| e.replaced_id && matches(e.path, &path))
        {
            class = Class::Loss;
        }
        diffs.push(Difference {
            class,
            path,
            owner: Some(o),
            source: Some(was),
            written: Some(is),
        });
    }
    diffs
}

/// The differences of one partition: the leaves of both files that share a
/// path and an owner, matched in order.
fn compare_partition(
    source: &[Leaf],
    written: &[Leaf],
    numbering: &Numbering,
    placements: &HashSet<u64>,
    notes: &[NoteKind],
    diffs: &mut Vec<Difference>,
) {
    let src: Vec<N> = source
        .iter()
        .map(|l| N::of(l, &|i| u64::from(i), &|i| u64::from(i)))
        .collect();
    let out: Vec<N> = written
        .iter()
        .map(|l| N::of(l, &|i| numbering.renamed(i), &|i| numbering.renamed(i)))
        .collect();
    type Key<'a> = (&'a str, Option<u64>);
    let mut order: Vec<Key> = Vec::new();
    let mut seen: HashSet<Key> = HashSet::new();
    let mut a_of: HashMap<Key, Vec<usize>> = HashMap::new();
    for (i, n) in src.iter().enumerate() {
        let k = (n.path, n.owner);
        if seen.insert(k) {
            order.push(k);
        }
        a_of.entry(k).or_default().push(i);
    }
    let mut b_of: HashMap<Key, Vec<usize>> = HashMap::new();
    for (i, n) in out.iter().enumerate() {
        let k = (n.path, n.owner);
        if seen.insert(k) {
            order.push(k);
        }
        b_of.entry(k).or_default().push(i);
    }
    for k in order {
        let a = a_of.get(&k).map(Vec::as_slice).unwrap_or(&[]);
        let b = b_of.get(&k).map(Vec::as_slice).unwrap_or(&[]);
        // Only a container's list holds placements.
        let free = ORDER_FREE
            .iter()
            .any(|(p, _)| *p == k.0)
            .then_some(placements);
        for i in 0..a.len().max(b.len()) {
            let (s, w) = (a.get(i).map(|&j| &src[j]), b.get(i).map(|&j| &out[j]));
            if let (Some(x), Some(y)) = (s, w) {
                // An entity's own id that several entities held: the one
                // whose entity kept it holds it as written, but its owner is
                // its occurrence (X1), which the written id maps back to.
                let kept = k.1.is_some_and(|o| o >= u64::from(SYNTHETIC))
                    && (k.0.ends_with(".pre.pid") || k.0.ends_with("/05de"))
                    && x.value == y.value;
                if x.same(y, free) || kept {
                    continue;
                }
            }
            let owner = match a.get(i) {
                Some(&j) => source[j].owner,
                None => written[b[i]].owner,
            };
            let sv = a.get(i).map(|&j| source[j].value.clone());
            // An id list in the source's numbering, where the map or the
            // pairing takes an id there; an id it does not, as written.
            let wv = b.get(i).map(|&j| match &out[j].ids {
                Some(v) => LeafValue::Ids(
                    v.iter()
                        .zip(match &written[j].value {
                            LeafValue::Ids(raw) => raw.as_slice(),
                            _ => &[],
                        })
                        .map(|(&m, &raw)| u32::try_from(m).unwrap_or(raw))
                        .collect(),
                ),
                None => written[j].value.clone(),
            });
            diffs.push(Difference {
                path: k.0.to_string(),
                owner,
                class: classify(k.0, owner, sv.as_ref(), wv.as_ref(), notes),
                source: sv,
                written: wv,
            });
        }
    }
}

/// A leaf with its ids as the comparison numbers them.
struct N<'a> {
    path: &'a str,
    owner: Option<u64>,
    ids: Option<Vec<u64>>,
    value: &'a LeafValue,
}

impl<'a> N<'a> {
    fn of(l: &'a Leaf, owner: &dyn Fn(u32) -> u64, id: &dyn Fn(u32) -> u64) -> N<'a> {
        N {
            path: &l.path,
            owner: l.owner.map(owner),
            ids: match &l.value {
                LeafValue::Ids(v) => Some(v.iter().map(|&i| id(i)).collect()),
                _ => None,
            },
            value: &l.value,
        }
    }
    /// With `any_order` (the ids that keep their order among themselves),
    /// two lists are compared as multisets apart from those.
    fn same(&self, other: &N, any_order: Option<&HashSet<u64>>) -> bool {
        match (&self.ids, &other.ids) {
            (Some(a), Some(b)) if any_order.is_some() => {
                let split = |v: &[u64]| {
                    let (kept, mut free): (Vec<u64>, Vec<u64>) = v
                        .iter()
                        .partition(|i| any_order.is_some_and(|k| k.contains(i)));
                    free.sort_unstable();
                    (kept, free)
                };
                split(a) == split(b)
            }
            (Some(a), Some(b)) => a == b,
            (None, None) => same(self.value, other.value),
            _ => false,
        }
    }
}

/// Give the memory freed back to the system: the model and the writes of a
/// large file are gigabytes of small allocations the allocator would keep,
/// while the passes after them make large ones of their own.
fn release_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        extern "C" {
            fn malloc_trim(pad: usize) -> std::ffi::c_int;
        }
        // SAFETY: the C library's own call, with no pointer.
        unsafe {
            malloc_trim(0);
        }
    }
}

/// The end of a pass: the memory it freed is given back, and the resident
/// memory printed where `SKPWRIGHT_CENSUS_TRACE` is set.
fn between_passes(what: &str) {
    release_memory();
    if std::env::var_os("SKPWRIGHT_CENSUS_TRACE").is_none() {
        return;
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let kb = |key: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(key))
            .map_or("?", str::trim)
            .to_string()
    };
    eprintln!("census: {what}: rss {} peak {}", kb("VmRSS:"), kb("VmHWM:"));
}

// ---------------------------------------------------------------- one file

/// Why a file was not compared.
#[derive(Debug)]
pub enum Skip {
    /// The reader refused it.
    Refused(String),
    /// The writer refused the model.
    NotWritten(String, Reported),
    /// A file has no leaves: the grammar refuses it.
    NoLeaves(String, Reported),
}

/// What the read of a file says of its constants, by class. It is kept for
/// a file that is skipped too.
#[derive(Debug, Default, Clone)]
pub struct Reported {
    /// The values of each [`Diagnostic::UnusualValue`].
    pub unusual: BTreeMap<String, usize>,
    /// The [`Diagnostic::Skipped`] records whose class starts `constant`.
    pub lost: BTreeMap<String, usize>,
    /// `read_in_part`: the reader reported a value it could not hold.
    pub in_part: bool,
}

impl Reported {
    fn of(m: &Model) -> Reported {
        let mut out = Reported {
            in_part: m.read_in_part(),
            ..Default::default()
        };
        for d in &m.diagnostics {
            match d {
                Diagnostic::UnusualValue { class, count, .. } => {
                    *out.unusual.entry(class.clone()).or_insert(0) += count;
                }
                Diagnostic::Skipped { class, .. } if class.starts_with("constant") => {
                    *out.lost.entry(class.clone()).or_insert(0) += 1;
                }
                _ => {}
            }
        }
        out
    }
}

/// Why a file was refused, `not SketchUp` for one that is not a model.
fn refusal(e: &skpwright::Error) -> String {
    match e.kind() {
        ErrorKind::NotSketchUp => NOT_SKETCHUP.to_string(),
        _ => e.to_string(),
    }
}

pub const NOT_SKETCHUP: &str = "not SketchUp";

/// The leaf paths of the constant a diagnostic of class `constant ...`
/// names.
fn constant_paths(class: &str) -> Vec<String> {
    let rest = class.strip_prefix("constant ").unwrap_or(class);
    let rest = rest.strip_suffix(" holds another value").unwrap_or(rest);
    if rest.starts_with("0x") {
        let tags: Vec<&str> = rest
            .split('/')
            .map(|t| t.trim_start_matches("0x"))
            .collect();
        let file = if tags[0] == "0064" || tags[0] == "0067" || tags[0] == "0068" {
            "meta/meta.dat"
        } else {
            "model.dat"
        };
        return vec![
            format!("{file}/*/{}*", tags.join("/")),
            format!("{file}/{}*", tags.join("/")),
        ];
    }
    let path = match rest {
        "Dib.quality" => "*.quality",
        // An image of its own class from release 6 on, before it a part of
        // the texture.
        "material Dib.quality" => {
            return vec!["*embedded.quality".to_string(), "Dib.quality".to_string()]
        }
        "Space.drawbase" => "*space.drawbase.*",
        "Space.groups" => "*space.groups.*",
        "Space.groups.3[4..6]" => "*space.groups.3[*]",
        "Drawbase.locked" => "*.drawbase.locked",
        "Drawbase.smooth" => "*.drawbase.smooth",
        "Drawbase.soft" => "*.drawbase.soft",
        "Texture17.b" => "*texture.b",
        "Texture17.c" => "*texture.c",
        "Texture17.attrs" => "*texture.attrs",
        "Axes17.drawbase" => "*axes.drawbase.*",
        "Axes17.shown" | "scene Axes17.shown" => "*axes.shown",
        "Shadow17.tail[13]" => "*shadow.tail.b13",
        "Anchor17.four" => "*.four",
        "File17.view_photo" => "File17.view_photo*",
        "File17.text_defaults" => "File17.text_defaults*",
        "File17.dimension_defaults" => "File17.dimension_defaults*",
        other => return vec![other.to_string(), format!("{other}[*]")],
    };
    vec![path.to_string()]
}

/// The paths [`constant_paths`] matches that the constant of `class` does not
/// reach: owners the model holds the value of, and another constant's leaves.
fn outside_paths(class: &str) -> &'static [&'static str] {
    let rest = class.strip_prefix("constant ").unwrap_or(class);
    match rest.strip_suffix(" holds another value").unwrap_or(rest) {
        "Drawbase.locked" => &["Edge17.drawbase.locked", "Instance17.drawbase.locked"],
        "Drawbase.smooth" => &["Edge17.drawbase.smooth"],
        "Drawbase.soft" => &["Edge17.drawbase.soft"],
        // The layer-folder list.
        "Space.groups" => &["*space.groups.2", "*space.groups.2[*]"],
        "Dib.quality" => &["Material17.*"],
        _ => &[],
    }
}

/// Class `Noted` the losses the `constant ...` classes of `lost` (class to
/// the number of diagnostics the read gave) explain: of each class at most
/// that number, only a changed value (not one removed or added), only where
/// the constant applies.
pub fn note_constants(diffs: &mut [Difference], lost: &BTreeMap<String, usize>) {
    for (class, &count) in lost {
        let paths = constant_paths(class);
        let outside = outside_paths(class);
        diffs
            .iter_mut()
            .filter(|d| {
                d.class == Class::Loss
                    && d.source.is_some()
                    && d.written.is_some()
                    && paths.iter().any(|p| matches(p, &d.path))
                    && !outside.iter().any(|p| matches(p, &d.path))
            })
            .take(count)
            .for_each(|d| d.class = Class::Noted);
    }
}

/// A census of one file.
pub struct Census {
    pub diffs: Vec<Difference>,
    pub notes: Vec<NoteKind>,
    /// What the read of the source says of its constants.
    pub reported: Reported,
    /// `read_in_part`: the reader reported a value it could not hold. The
    /// file is compared all the same; it fails unless an exceptions line
    /// lists it. [`excuse_listed`] excuses the losses named for the file.
    pub in_part: bool,
    /// An archive file written at its own build row (`Build::of_model`
    /// found it): its version label compares equal.
    pub own_row: bool,
}

/// The save time of the census writes. It is one no file holds, and not 0,
/// which files do hold: a stored value the writer replaced with the clock
/// must show.
pub const CLOCK: u32 = 0x7357_C10C;

fn env() -> WriteEnv {
    WriteEnv::new(CLOCK, 0)
}

type Written = (Vec<u8>, Vec<Note>, WriteIds);

/// `m` written as the file `like` was read from: at its own release, an
/// archive file at its build row (as `examples/rebuild.rs` does).
fn write_own(m: &Model, like: &Model) -> Result<Written, Skip> {
    let refused = |e: skpwright::Error| Skip::NotWritten(e.to_string(), Reported::default());
    if like.container == Container::Archive {
        match Build::of_model(like) {
            Some(b) => m
                .to_archive_with_ids(ArchiveTarget::Build(b), env())
                .map_err(refused),
            None => write_unlisted(m, like),
        }
    } else {
        let release = like.release().ok_or_else(|| {
            Skip::NotWritten(
                format!("no release for {}", like.version),
                Reported::default(),
            )
        })?;
        m.to_stream_with_ids(release, env()).map_err(refused)
    }
}

/// `m` written at the release of `like`, a build with no row, as the public
/// write does it: at the row that write picks. The public call gives no ids,
/// so the row is the one whose write is the same bytes.
fn write_unlisted(m: &Model, like: &Model) -> Result<Written, Skip> {
    let refused = |e: skpwright::Error| Skip::NotWritten(e.to_string(), Reported::default());
    let release = like.release().ok_or_else(|| {
        Skip::NotWritten(format!("no row for {}", like.version), Reported::default())
    })?;
    let options = WriteOptions::new().release(release).env(env()).unchecked();
    let public = m.to_bytes(&options).map_err(refused)?.bytes;
    let first = m
        .to_archive_with_ids(ArchiveTarget::Release(release), env())
        .map_err(refused)?;
    if first.0 == public {
        return Ok(first);
    }
    (Build::rows().iter())
        .filter_map(|&b| m.to_archive_with_ids(ArchiveTarget::Build(b), env()).ok())
        .find(|w| w.0 == public)
        .ok_or_else(|| {
            Skip::NotWritten(
                format!("no row writes {} as the public write does", like.version),
                Reported::default(),
            )
        })
}

/// `first` then `second`: each id of the source to the id the second write
/// gave it.
fn chain(first: &IdMap, second: &IdMap) -> IdMap {
    let mut out: IdMap = first
        .iter()
        .map(|(&s, &w)| (s, second.get(&w).copied().unwrap_or(w)))
        .collect();
    let through: HashSet<u32> = first.values().copied().collect();
    for (&s, &w) in second {
        if !through.contains(&s) {
            out.entry(s).or_insert(w);
        }
    }
    out
}

/// The census of one file, `name` its path (for [`ALLOWED`]). Own-release
/// mode: the model written at the file's own release (archive: its build
/// row). `via`: first through the other container (a stream file at
/// [`Release::LATEST`], an archive file at 2017), read, then at the file's
/// own release; the notes of both writes count. Ids the first write
/// replaced are matched per occurrence (X1).
pub fn census(bytes: &[u8], via: bool, name: &str) -> Result<Census, Skip> {
    let (m, occ) = parse_with_occurrences(bytes).map_err(|e| Skip::Refused(refusal(&e)))?;
    between_passes("read");
    let reported = Reported::of(&m);
    let label = m.version.clone();
    let revision = m.revision();
    let in_part = m.read_in_part();
    let no_leaves = |e: skpwright::Error| Skip::NoLeaves(e.to_string(), reported.clone());
    let (bytes_w, notes, ids) = if via {
        let refused = |e: skpwright::Error| Skip::NotWritten(e.to_string(), reported.clone());
        let (b1, n1, i1) = if m.container == Container::Archive {
            m.to_stream_with_ids(Release::R2017, env())
                .map_err(refused)?
        } else {
            m.to_archive_with_ids(ArchiveTarget::Release(Release::LATEST), env())
                .map_err(refused)?
        };
        let m1 = Model::parse(&b1)
            .map_err(|e| Skip::NotWritten(format!("read back: {e}"), reported.clone()))?;
        let (b2, n2, i2) = write_own(&m1, &m).map_err(|s| s.with(&reported))?;
        let notes = n1.into_iter().chain(n2).collect::<Vec<_>>();
        (b2, notes, chain(&per_occurrence(&i1, &occ), &i2.map))
    } else {
        let (b, n, i) = write_own(&m, &m).map_err(|s| s.with(&reported))?;
        // Objects that keep a shared id are matched by their entity.
        let ids = if occ.is_empty() {
            i.map
        } else {
            let written = occurrences(&b)
                .map_err(|e| Skip::NoLeaves(format!("written: {e}"), reported.clone()))?;
            per_occurrence_written(&i, &occ, &written)
        };
        (b, n, ids)
    };
    let own_row = !via && m.container == Container::Archive && Build::of_model(&m).is_some();
    drop((m, occ));
    between_passes("written");
    let notes: Vec<NoteKind> = notes.iter().map(Note::kind).collect();

    let mut work = Work::disk();
    let side = |work: &Work, name: &str, bytes: &[u8], numbering: &IdMap| {
        let mut w = work.writer(name);
        leaves_into(bytes, numbering, &mut |l| w.put(&l)).map(|()| w.finish())
    };
    let source = side(&work, "source", bytes, &IdMap::new()).map_err(no_leaves)?;
    between_passes("source leaves");
    let back: IdMap = ids.iter().map(|(&s, &w)| (w, s)).collect();
    let written = side(&work, "written", &bytes_w, &back)
        .map_err(|e| Skip::NoLeaves(format!("written: {e}"), reported.clone()))?;
    drop(bytes_w);
    between_passes("written leaves");
    let mut diffs = compare_stored(
        &Stored::Disk(&source),
        &Stored::Disk(&written),
        &ids,
        &notes,
        &mut work,
    );
    // Through the other container the constants the read reported are the
    // writer's own on the way out. A write at the file's own release is to
    // keep them: one that differs is a loss.
    if via {
        note_constants(&mut diffs, &reported.lost);
    }
    unlisted_build_at(&label, revision, &mut diffs);
    if own_row {
        // The label and the meta values beside it are identity only for a
        // file written at another row (IDENTITY); at its own row a
        // difference on them is a loss.
        for d in diffs
            .iter_mut()
            .filter(|d| LABEL_PATHS.contains(&d.path.as_str()))
        {
            if d.class == Class::Identity {
                d.class = Class::Loss;
            }
        }
    }
    allow(name, &mut diffs);
    Ok(Census {
        diffs,
        notes,
        reported,
        in_part,
        own_row,
    })
}

impl Skip {
    /// The skip with what the read of the source says.
    fn with(self, reported: &Reported) -> Skip {
        match self {
            Skip::NotWritten(why, _) => Skip::NotWritten(why, reported.clone()),
            other => other,
        }
    }

    pub fn reported(&self) -> Option<&Reported> {
        match self {
            Skip::Refused(_) => None,
            Skip::NotWritten(_, r) | Skip::NoLeaves(_, r) => Some(r),
        }
    }
}

// ---------------------------------------------------------------- the corpus

pub fn corpus_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

/// Every `.skp` under `dir`, sorted by path.
pub fn skp_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("skp")) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// A path with the names an archive entry takes from the model (a
/// material's, a style's, an image's) replaced by `*`, so that the leaves of
/// every material add up under one path.
pub fn generic(path: &str) -> String {
    for dir in [
        "materials/",
        "styles/",
        "thumbnails/",
        "watermarks/",
        "environments/",
        "hatchpatterns/",
        "images/",
    ] {
        if let Some(rest) = path.strip_prefix(dir) {
            return match rest.find('/') {
                Some(i) => format!("{dir}*{}", &rest[i..]),
                None => format!("{dir}*"),
            };
        }
    }
    path.to_string()
}

/// A value as the tables print it.
pub fn show(v: &Option<LeafValue>) -> String {
    match v {
        None => "-".to_string(),
        Some(LeafValue::Int(i)) => i.to_string(),
        Some(LeafValue::Float(x)) => format!("{x:?}"),
        Some(LeafValue::Str(s)) => format!("{:?}", s.chars().take(40).collect::<String>()),
        Some(LeafValue::Ids(v)) if v.len() <= 4 => format!("{v:x?}"),
        Some(LeafValue::Ids(v)) => format!("[{} ids]", v.len()),
        Some(LeafValue::Bytes { len, hash }) => format!("<{len} bytes {:04x}>", hash & 0xffff),
    }
}

/// The differences of many files by (class, generic path, kind).
#[derive(Default)]
pub struct Tally {
    pub rows: BTreeMap<(Class, String, &'static str), Row>,
}

#[derive(Default)]
pub struct Row {
    pub files: usize,
    pub occurrences: usize,
    pub examples: Vec<String>,
    /// The first difference's values, source then written.
    pub sample: (String, String),
}

impl Tally {
    pub fn add(&mut self, file: &str, diffs: &[Difference]) {
        let mut in_file: HashSet<(Class, String, &'static str)> = HashSet::new();
        for d in diffs {
            let key = (d.class, generic(&d.path), d.kind());
            let row = self.rows.entry(key.clone()).or_default();
            row.occurrences += 1;
            if row.occurrences == 1 {
                row.sample = (show(&d.source), show(&d.written));
            }
            if in_file.insert(key) {
                row.files += 1;
                if row.examples.len() < 2 {
                    row.examples.push(file.to_string());
                }
            }
        }
    }

    /// One line per row: class, files, occurrences, kind, path, sample,
    /// examples; tab-separated.
    pub fn lines(&self) -> Vec<String> {
        self.rows
            .iter()
            .map(|((class, path, kind), r)| {
                format!(
                    "{class:?}\t{}\t{}\t{kind}\t{path}\t{} -> {}\t{}",
                    r.files,
                    r.occurrences,
                    r.sample.0,
                    r.sample.1,
                    r.examples.join(" ")
                )
            })
            .collect()
    }
}

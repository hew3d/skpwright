//! The census comparison and its four constants (`docs/design` D2), and the
//! census of one file. Included by `#[path]` from the census tests and the
//! census example.
#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use skpwright::unstable::census::{
    leaves, occurrences, per_occurrence, IdMap, Leaf, LeafValue, WriteIds, LOCAL, SYNTHETIC,
};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveTarget, Build};
use skpwright::{Container, Diagnostic, Note, NoteKind, Release, WriteEnv};

// A path pattern in the constants below is a whole leaf path, in which `*`
// matches any run of characters, none included.

/// A path whose value the library assigns anew, or that carries no content.
pub struct Identity {
    pub path: &'static str,
    pub reason: &'static str,
    /// The value may differ, but a leaf on one side only is not covered
    /// (thumbnails and previews).
    pub presence_only: bool,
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
        path: "meta/model_thumbnail.png",
        reason: "the model thumbnail: SketchUp renders it anew on every save \
                 (D2, D9: thumbnails and previews are compared by presence)",
        presence_only: true,
        replaced_id: false,
    },
    Identity {
        path: "meta/preview_thumbnail.png",
        reason: "the model preview: rendered anew on every save (D2, D9)",
        presence_only: true,
        replaced_id: false,
    },
    Identity {
        path: "meta/meta.dat/0064/0066",
        reason: "the model GUID, new on every save (spec §16.2, meta.dat; \
                 D2: GUIDs the library assigns anew)",
        presence_only: false,
        replaced_id: false,
    },
    Identity {
        path: "meta/meta.dat/0064/0078/*",
        reason: "the save history, one entry per save with its build and time \
                 (spec §16.2, §16.27; D2: history, the save time)",
        presence_only: false,
        replaced_id: false,
    },
    Identity {
        path: "File17.seed",
        reason: "the header's save seed, per-save noise (spec §2, 0x4C; D2: \
                 values the library assigns anew)",
        presence_only: false,
        replaced_id: false,
    },
    Identity {
        path: "model.dat/01f4/01f5/03e8/03e9",
        reason: "the next persistent id to give out, above every id written \
                 (spec §16.3): it follows the ids, which the census compares \
                 through the id map (D2: persistent ids)",
        presence_only: false,
        replaced_id: false,
    },
    Identity {
        path: "File17.root[3]",
        reason: "the next persistent id to give out (spec §3, the root words), \
                 as model.dat 0x03e9",
        presence_only: false,
        replaced_id: false,
    },
    Identity {
        path: "header/version",
        reason: "the version label, the writer's build row's (spec §16.27: \
                 labels are ignored on open; D2: the version label). Identity \
                 only for a file whose label names no row, which is written at \
                 another row: where Build::of_model finds the file's row it \
                 compares equal, and the corpus test asserts it",
        presence_only: false,
        replaced_id: false,
    },
    Identity {
        path: "meta/meta.dat/0064/0075",
        reason: "the version string, the build row's (spec §16.2, §16.27; D2: \
                 the version label). Identity only for a file written at \
                 another row than its own, as header/version",
        presence_only: false,
        replaced_id: false,
    },
    Identity {
        path: "meta/meta.dat/0064/0076",
        reason: "the release number beside the version string, the build \
                 row's and ignored on open (spec §16.27; D2: the version label). \
                 Identity only for a file written at another row than its own, \
                 as header/version",
        presence_only: false,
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
        presence_only: false,
        replaced_id: false,
    },
    Identity {
        path: "meta/meta.dat/0064/006f",
        reason: "the path the file was saved to, as File17.doc_name (I1)",
        presence_only: false,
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
        presence_only: false,
        replaced_id: true,
    },
    Identity {
        path: "model.dat/*/05dc/05de",
        reason: "a persistent id the writer replaced, as *.pre.pid (I2)",
        presence_only: false,
        replaced_id: true,
    },
    Identity {
        path: "*@xmlns*",
        reason: "a namespace declaration (X4): an XML element or attribute is \
                 its namespace URI and local name, which the leaves name; the \
                 prefix a declaration binds is encoding an XML reader cannot \
                 tell apart (Namespaces in XML 1.0, section 3), so a \
                 declaration that changes a URI shows on every name it binds",
        presence_only: false,
        replaced_id: false,
    },
    Identity {
        path: "model.dat/*/2ee0/2ee3",
        reason: "the time an image was loaded (spec §16, info_time 0x2ee3; D2: \
                 an image's load time)",
        presence_only: false,
        replaced_id: false,
    },
];

/// The lengths the model holds in meters, read from inches and written back
/// (spec: coordinates are f64 inches; `stream_build::inch` and
/// `archive_build` divide by 0.0254 and search the neighbouring bits for the
/// value that reads back). Where two inch values read as one meter value the
/// one written may differ from the source in the last bits; the first run
/// saw at most 8 units in the last place on these paths. Vertices are not
/// listed: their search reproduces every corpus value. Bounding boxes
/// (`0x13a0`) are not listed: the writer computes them, it does not convert
/// a read value.
pub const ROUNDING: Rounding = Rounding {
    ulps: 8,
    paths: &[
        // Cameras: eye, target, parallel-projection height (spec §7,
        // §16.12: inches).
        "Camera17.body.eye[*]",
        "Camera17.body.target[*]",
        "Camera17.body.height",
        "model.dat/*/34bc/34bd[*]",
        "model.dat/*/34bc/34be[*]",
        "model.dat/*/34bc/34c3[*]",
        // Arc curves. Stream (spec §6.4, `model::arc_of`): center 0-2, the
        // normal 3-5, the radius-scaled x axis 6-8, the angles 9-10, the
        // y axis 11-13; center and axes are read through meters, the
        // normal and the angles are not lengths. Archive `0x4c2d` (spec
        // §16.4, `archive_read` ARC_FRAME): center 0-2, normal 3-5, the
        // plane offset 6, x axis 7-9, y axis 10-12, radius 13, angles
        // 14-15. The plane offset is not listed: the reader does not read
        // it, the writer works it out.
        "ArcCurve17.params[0]",
        "ArcCurve17.params[1]",
        "ArcCurve17.params[2]",
        "ArcCurve17.params[6]",
        "ArcCurve17.params[7]",
        "ArcCurve17.params[8]",
        "ArcCurve17.params[11]",
        "ArcCurve17.params[12]",
        "ArcCurve17.params[13]",
        "model.dat/*/4c2c/4c2d[0]",
        "model.dat/*/4c2c/4c2d[1]",
        "model.dat/*/4c2c/4c2d[2]",
        "model.dat/*/4c2c/4c2d[7]",
        "model.dat/*/4c2c/4c2d[8]",
        "model.dat/*/4c2c/4c2d[9]",
        "model.dat/*/4c2c/4c2d[10]",
        "model.dat/*/4c2c/4c2d[11]",
        "model.dat/*/4c2c/4c2d[12]",
        "model.dat/*/4c2c/4c2d[13]",
        // 3D polylines' points (spec §10, §16.4 `0x1395 > 0x4844 >
        // 0x4845`), and a snap's position (`0x7530 > 0x7531`, §16.19).
        "Polyline17.points[*]",
        "model.dat/*/4844/4845[*]",
        "model.dat/*/7530/7531[*]",
        // Texts: the anchor point and the leader offset (spec §10.11,
        // §16.13 `0x520a`, `0x55f5`); a font's height in inches (`0x501a`).
        "Text17.anchor.point[*]",
        "Text17.leader_offset[*]",
        "model.dat/*/5208/520a[*]",
        "model.dat/*/55f0/55f5[*]",
        "Font17.tail.height",
        "model.dat/*/5014/501a[*]",
        // Guides: a guide line's point, a guide point and its tape anchor
        // (spec §16.4 `0x426a`, `0x426d`, `0x426e`).
        "model.dat/*/4269/426a[0]",
        "model.dat/*/4269/426a[1]",
        "model.dat/*/4269/426a[2]",
        "model.dat/*/426c/426d[*]",
        "model.dat/*/426c/426e[*]",
        // The fog's start, held in meters (`settings.rs`, read from inches).
        "File17.rendering.fog_start_m",
    ],
};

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
}

/// Whether `path` matches `pattern`, in which `*` matches any run of
/// characters.
pub fn matches(pattern: &str, path: &str) -> bool {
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
        } else if let Some((si, sj)) = star {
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
    let both = source.is_some() && written.is_some();
    let replaced = |o: Option<u32>| {
        o.is_some_and(|o| {
            o >= SYNTHETIC && source.is_some() && written == Some(&LeafValue::Ids(vec![o]))
        })
    };
    if IDENTITY.iter().any(|e| {
        matches(e.path, path) && (both || !e.presence_only) && (!e.replaced_id || replaced(owner))
    }) {
        return Class::Identity;
    }
    if let (Some(LeafValue::Float(a)), Some(LeafValue::Float(b))) = (source, written) {
        if ROUNDING.paths.iter().any(|p| matches(p, path)) && ulps(*a, *b) <= ROUNDING.ulps as u128
        {
            return Class::Rounding;
        }
    }
    if NOTED_PATHS
        .iter()
        .any(|(k, p)| notes.contains(k) && matches(p, path))
    {
        return Class::Noted;
    }
    Class::Loss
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
/// [`Class::Rounding`].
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
/// with an owner of another class, but not one paired with a stand-in of
/// its class, nor a slot. The pair's leaves and the references to it are
/// then compared as one owner's.
pub fn compare(
    source: &[Leaf],
    written: &[Leaf],
    ids: &IdMap,
    notes: &[NoteKind],
) -> Vec<Difference> {
    // Ids as u64: a written slot that the map does not take back to a source
    // slot is put past every u32, where it matches nothing in the source.
    let back: HashMap<u32, u32> = ids.iter().map(|(&s, &w)| (w, s)).collect();
    let wid = |id: u32| -> u64 {
        match back.get(&id) {
            Some(&s) => s as u64,
            None if id >= LOCAL => id as u64 | 1 << 32,
            None => id as u64,
        }
    };
    let src: Vec<N> = source.iter().map(|l| N::of(l, &|i| i as u64)).collect();
    let mut out: Vec<N> = written.iter().map(|l| N::of(l, &wid)).collect();

    let pairs = pair_owners(&src, &out);
    if !pairs.is_empty() {
        let to_source: HashMap<u64, u64> = pairs.iter().map(|&(o, w)| (w, o)).collect();
        let f = |i: u64| to_source.get(&i).copied().unwrap_or(i);
        for n in &mut out {
            n.owner = n.owner.map(f);
            if let Some(v) = &mut n.ids {
                v.iter_mut().for_each(|i| *i = f(*i));
            }
        }
    }

    let mut diffs = Vec::new();
    for &(o, w) in &pairs {
        let Ok(o32) = u32::try_from(o) else { continue };
        // A stand-in is named by its class and its place among the objects
        // of that class: another place is no difference, another class is.
        let stand_in = |id: u64| (SYNTHETIC as u64..LOCAL as u64).contains(&id);
        if o32 >= LOCAL || (stand_in(o) && stand_in(w) && o >> 20 == w >> 20) {
            continue;
        }
        let own = LeafValue::Ids(vec![o32]);
        // The owner's leaf that holds its own id, else its first.
        let Some(at) = source
            .iter()
            .find(|l| l.owner == Some(o32) && l.value == own)
            .or_else(|| source.iter().find(|l| l.owner == Some(o32)))
        else {
            continue;
        };
        let x = LeafValue::Ids(vec![w as u32]);
        diffs.push(Difference {
            path: at.path.clone(),
            owner: Some(o32),
            class: classify(&at.path, Some(o32), Some(&own), Some(&x), notes),
            source: Some(own),
            written: Some(x),
        });
    }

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
        for i in 0..a.len().max(b.len()) {
            let (s, w) = (a.get(i).map(|&j| &src[j]), b.get(i).map(|&j| &out[j]));
            if let (Some(x), Some(y)) = (s, w) {
                // An entity's own id that several entities held: the one
                // whose entity kept it holds it as written, but its owner is
                // its occurrence (X1), which the written id maps back to.
                let kept = k.1.is_some_and(|o| o >= SYNTHETIC as u64)
                    && (k.0.ends_with(".pre.pid") || k.0.ends_with("/05de"))
                    && x.value == y.value;
                if x.same(y) || kept {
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
    diffs
}

/// A leaf with its ids as the comparison numbers them.
struct N<'a> {
    path: &'a str,
    owner: Option<u64>,
    ids: Option<Vec<u64>>,
    value: &'a LeafValue,
}

impl<'a> N<'a> {
    fn of(l: &'a Leaf, f: &dyn Fn(u32) -> u64) -> N<'a> {
        N {
            path: &l.path,
            owner: l.owner.map(f),
            ids: match &l.value {
                LeafValue::Ids(v) => Some(v.iter().map(|&i| f(i)).collect()),
                _ => None,
            },
            value: &l.value,
        }
    }
    fn same(&self, other: &N) -> bool {
        match (&self.ids, &other.ids) {
            (Some(a), Some(b)) => a == b,
            (None, None) => same(self.value, other.value),
            _ => false,
        }
    }
}

/// What a file says about each owner: the order owners first appear in,
/// the path of each one's first leaf, and the first leaf that refers to it
/// from elsewhere (path, owner, rank among the leaves of that path and
/// owner, position in the list).
struct Owners<'a> {
    order: Vec<u64>,
    kind: HashMap<u64, &'a str>,
    /// A hash of each owner's leaves that hold no ids.
    content: HashMap<u64, u64>,
    /// A hash of each owner's string leaves: its names, which a write
    /// changes less often than its numbers.
    names: HashMap<u64, u64>,
    referrer: HashMap<u64, Place<'a>>,
    /// The leaves of each path and owner, in order.
    at: HashMap<(&'a str, Option<u64>), Vec<usize>>,
}

type Place<'a> = (&'a str, Option<u64>, usize, usize);

fn owners<'a>(leaves: &[N<'a>]) -> Owners<'a> {
    let mut o = Owners {
        order: Vec::new(),
        kind: HashMap::new(),
        content: HashMap::new(),
        names: HashMap::new(),
        referrer: HashMap::new(),
        at: HashMap::new(),
    };
    for (i, n) in leaves.iter().enumerate() {
        if let Some(id) = n.owner {
            if let std::collections::hash_map::Entry::Vacant(e) = o.kind.entry(id) {
                e.insert(n.path);
                o.order.push(id);
            }
            if n.ids.is_none() {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                n.path.hash(&mut h);
                format!("{:?}", n.value).hash(&mut h);
                let c = o.content.entry(id).or_insert(0);
                *c = c.rotate_left(5) ^ h.finish();
                if matches!(n.value, LeafValue::Str(_)) {
                    let c = o.names.entry(id).or_insert(0);
                    *c = c.rotate_left(5) ^ h.finish();
                }
            }
        }
        let group = o.at.entry((n.path, n.owner)).or_default();
        let rank = group.len();
        group.push(i);
        for (pos, &id) in n.ids.iter().flatten().enumerate() {
            if n.owner != Some(id) {
                o.referrer.entry(id).or_insert((n.path, n.owner, rank, pos));
            }
        }
    }
    o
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
    let of = |o: &Owners, id: &u64| {
        if names {
            o.names.get(id).copied()
        } else {
            o.content.get(id).copied()
        }
    };
    let count = |o: &Owners, ids: &[u64], skip: &HashSet<u64>| {
        let mut m: HashMap<(String, u64), (usize, u64)> = HashMap::new();
        for id in ids.iter().filter(|i| !skip.contains(i)) {
            if let Some(c) = of(o, id) {
                let e = m.entry((o.kind[id].to_string(), c)).or_insert((0, *id));
                e.0 += 1;
            }
        }
        m
    };
    let (ca, cb) = (count(a, lone_a, &used.0), count(b, lone_b, &used.1));
    for &o in lone_a {
        if used.0.contains(&o) {
            continue;
        }
        let Some(c) = of(a, &o) else {
            continue;
        };
        let key = (a.kind[&o].to_string(), c);
        if let (Some(&(1, _)), Some(&(1, w))) = (ca.get(&key), cb.get(&key)) {
            pairs.push((o, w));
            used.0.insert(o);
            used.1.insert(w);
        }
    }
}

/// The owners whose leaves differ, paired: (source owner, written owner).
///
/// An id both files hold for the same kind of entity with the same content
/// is settled. Of the rest, an owner whose content is unique to it in its
/// kind on both sides pairs with the one that has that content (an id the
/// writer moved from one entity to another), then one whose names (its
/// string leaves) are unique in that way (an entity the writer gave a fresh
/// id that another entity of the source holds); an id left on both sides
/// pairs with itself (a changed field); the rest pair by the place that
/// refers to them first, then by order. A written owner still left over,
/// such as a fresh id the writer gave the second of two entities that held
/// one id, pairs with the id the source holds at the place that refers to
/// it first.
fn pair_owners(src: &[N], out: &[N]) -> Vec<(u64, u64)> {
    let (a, b) = (owners(src), owners(out));
    let same_kind = |id: &u64| a.kind.get(id).is_some_and(|k| b.kind.get(id) == Some(k));
    let settled = |id: &u64| same_kind(id) && a.content.get(id) == b.content.get(id);
    let lone_a: Vec<u64> = a.order.iter().copied().filter(|o| !settled(o)).collect();
    let lone_b: Vec<u64> = b.order.iter().copied().filter(|w| !settled(w)).collect();
    if lone_a.is_empty() || lone_b.is_empty() {
        return Vec::new();
    }
    let mut pairs: Vec<(u64, u64)> = Vec::new();
    let used_a: HashSet<u64> = HashSet::new();
    let used_b: HashSet<u64> = HashSet::new();

    // Unique content, then unique names: a pair whose ids differ still
    // shows as a difference on the id.
    let mut used = (used_a, used_b);
    unique(&a, &b, &lone_a, &lone_b, false, &mut used, &mut pairs);
    unique(&a, &b, &lone_a, &lone_b, true, &mut used, &mut pairs);
    // The same id.
    let in_b: HashSet<u64> = lone_b.iter().copied().collect();
    for &o in &lone_a {
        if !used.0.contains(&o) && in_b.contains(&o) && !used.1.contains(&o) && same_kind(&o) {
            pairs.push((o, o));
            used.0.insert(o);
            used.1.insert(o);
        }
    }
    let (mut used_a, mut used_b) = used;
    // The place that refers to them, then order.
    let mut by_ref: HashMap<Place, u64> = HashMap::new();
    let mut by_kind: HashMap<&str, VecDeque<u64>> = HashMap::new();
    for &w in lone_b.iter().filter(|w| !used_b.contains(w)) {
        if let Some(&r) = b.referrer.get(&w) {
            by_ref.entry(r).or_insert(w);
        }
        by_kind.entry(b.kind[&w]).or_default().push_back(w);
    }
    let mut written_of: HashMap<u64, u64> = pairs.iter().copied().collect();
    for &o in &lone_a {
        if used_a.contains(&o) {
            continue;
        }
        let kind = a.kind[&o];
        let by_referrer = a.referrer.get(&o).and_then(|&(path, owner, rank, pos)| {
            let owner = owner.map(|r| written_of.get(&r).copied().unwrap_or(r));
            by_ref
                .get(&(path, owner, rank, pos))
                .copied()
                .filter(|w| !used_b.contains(w) && b.kind[w] == kind)
        });
        let w = by_referrer.or_else(|| {
            let q = by_kind.get_mut(kind)?;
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
    for &w in &lone_b {
        if used_b.contains(&w) {
            continue;
        }
        let Some(&(path, owner, rank, pos)) = b.referrer.get(&w) else {
            continue;
        };
        let owner = owner.map(|r| source_of.get(&r).copied().unwrap_or(r));
        let x =
            a.at.get(&(path, owner))
                .and_then(|g| g.get(rank))
                .and_then(|&i| src[i].ids.as_ref()?.get(pos).copied());
        let free =
            |x: &u64| !settled(x) && !used_a.contains(x) && a.kind.get(x) == Some(&b.kind[&w]);
        if let Some(x) = x.filter(free) {
            used_a.insert(x);
            used_b.insert(w);
            pairs.push((x, w));
        }
    }
    pairs.retain(|&(o, w)| o != w);
    pairs
}

// ---------------------------------------------------------------- one file

/// Why a file was not compared.
#[derive(Debug)]
pub enum Skip {
    /// The reader refused it.
    Refused(String),
    /// `read_in_part`: the write cannot hold what the read left out.
    InPart(Reported),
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
}

impl Reported {
    fn of(m: &Model) -> Reported {
        let mut out = Reported::default();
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

/// A census of one file.
pub struct Census {
    pub diffs: Vec<Difference>,
    pub notes: Vec<NoteKind>,
    /// What the read of the source says of its constants.
    pub reported: Reported,
    /// An archive file written at its own build row (`Build::of_model`
    /// found it): its version label compares equal.
    pub own_row: bool,
}

fn env() -> WriteEnv {
    WriteEnv::new(0, 0)
}

type Written = (Vec<u8>, Vec<Note>, WriteIds);

/// `m` written as the file `like` was read from: at its own release, an
/// archive file at its build row (as `examples/rebuild.rs` does).
fn write_own(m: &Model, like: &Model) -> Result<Written, Skip> {
    let refused = |e: skpwright::Error| Skip::NotWritten(e.to_string(), Reported::default());
    if like.container == Container::Archive {
        let target = match Build::of_model(like) {
            Some(b) => ArchiveTarget::Build(b),
            None => ArchiveTarget::Release(like.release().ok_or_else(|| {
                Skip::NotWritten(format!("no row for {}", like.version), Reported::default())
            })?),
        };
        m.to_archive_with_ids(target, env()).map_err(refused)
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
    let m = Model::parse(bytes).map_err(|e| Skip::Refused(e.to_string()))?;
    let reported = Reported::of(&m);
    if m.read_in_part() {
        return Err(Skip::InPart(reported));
    }
    let no_leaves = |e: skpwright::Error| Skip::NoLeaves(e.to_string(), reported.clone());
    let source = leaves(bytes).map_err(no_leaves)?;
    let occ = occurrences(bytes).map_err(no_leaves)?;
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
        (b, n, per_occurrence(&i, &occ))
    };
    let written =
        leaves(&bytes_w).map_err(|e| Skip::NoLeaves(format!("written: {e}"), reported.clone()))?;
    let notes: Vec<NoteKind> = notes.iter().map(Note::kind).collect();
    let mut diffs = compare(&source, &written, &ids, &notes);
    let own_row = !via && m.container == Container::Archive && Build::of_model(&m).is_some();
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
            Skip::InPart(r) | Skip::NotWritten(_, r) | Skip::NoLeaves(_, r) => Some(r),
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

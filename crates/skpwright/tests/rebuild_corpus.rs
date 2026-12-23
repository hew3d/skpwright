//! Every committed file rebuilt through the stable API alone (D9): no call
//! refuses anything, and the rebuilt model written in either container
//! holds what the source written there holds.
//!
//! Run with `--nocapture` for the counts, and the table of trips when
//! there is one.

mod common;

#[path = "../../skpwright-api-tests/tests/support/rebuild.rs"]
mod rebuild;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

use skpwright::unstable::raw::RawModel;
use skpwright::unstable::ArchiveDocument;
use skpwright::{Container, Model, Release, WriteEnv, WriteOptions};

/// What two models of one content may differ in: identity values the
/// library assigns, and fields with no public accessor that the
/// specification marks undecoded. The names are those of
/// `common::leave_out`.
const EXCLUDED: &[(&str, &str)] = &[
    ("persistent ids", "assigned by the library"),
    ("entity ids", "made from the persistent ids"),
    ("RawModel::model_guid", "a write makes its own"),
    ("Definition::guid", "assigned at a write"),
    ("PlacedInstance::guid", "assigned at a write"),
    ("Instance::guid", "assigned at a write"),
    ("Style::guid", "assigned at a write"),
    ("ProcedureResult::guid", "assigned at a write"),
    ("ProcedureResult::pid", "a persistent id"),
    ("Snap::pid", "a persistent id"),
    (
        "RawModel::save_history",
        "the history of the source's saves",
    ),
    ("RawModel::app_session_count", "a count of sessions"),
    ("RawModel::revision", "the target's, not the content's"),
    ("thumbnails and previews", "compared by presence"),
    ("Definition::flag", "undecoded, no public accessor"),
    ("GuidePoint::flag", "undecoded, no public accessor"),
    ("Dimension::undecoded", "undecoded, no public accessor"),
    ("PageEnvironment::flags", "undecoded, no public accessor"),
];

/// The one deferred name that holds for some comparisons alone: a stream
/// source written at an archive release.
const ACTIVE_STYLE: &str = "the active style and the current-settings record";

/// Content differences left to a later effort (D10, ruling 4): the raw
/// field, the reason, the count of files and the effort that takes it.
/// Never a refusal. A name here needs its arm in `common::leave_out`.
const DEFERRED: &[(&str, &str, usize, &str)] = &[
    (
        "GeometryRun::relationships",
        "43 pairs; the specification does not say what a relationship means, \
         and no public call makes one",
        22,
        "the silent-loss effort",
    ),
    (
        ACTIVE_STYLE,
        "the active style's settings, the current-settings record and its \
         modified flag (`Features::current_style`, the features `CurrentStyle` \
         and `ModifiedStyle`), of a stream source written at an archive \
         release, only. The source's write follows SketchUp's conversion: the \
         current settings go into the active style and the flag is 0. The \
         rebuilt model's write stores the style as held and raises the flag. \
         141 lines",
        126,
        "the silent-loss effort",
    ),
    (
        "Scene::saved bits past 0x7F",
        "of a page's saved word in a stream-container file, for a model not read \
         from a stream file. The stream writer writes `saved & 0x7F` for such a \
         model; stream saves hold more (0xDFF in \
         `pairs/make2017/style-scene-add.skp`, bit 512 in saves of 2018 to \
         2020), and a file written from it lacks those bits. 18 lines, those where \
         bit 512 alone differs included",
        15,
        "the effort that next works on the per-release rules of the stream \
         writer",
    ),
];

/// Set when the whole run takes more than ten minutes in release mode
/// (D9): the default is then one file of each corpus directory and both
/// theater files, and `SKPWRIGHT_REBUILD_ALL`, which `scripts/ci.sh` sets,
/// runs every file.
const SAMPLE_BY_DEFAULT: bool = false;

fn skp_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            skp_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "skp") {
            out.push(path);
        }
    }
}

fn files(root: &Path) -> Vec<PathBuf> {
    let mut all = Vec::new();
    skp_files(root, &mut all);
    all.sort();
    if SAMPLE_BY_DEFAULT && std::env::var_os("SKPWRIGHT_REBUILD_ALL").is_none() {
        let mut seen = std::collections::BTreeSet::new();
        all.retain(|p| {
            let theater = p
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("theater"));
            let first = seen.insert(p.parent().map(Path::to_path_buf));
            first || theater
        });
    }
    all
}

/// How many times each thing was found, in how many files, and one file.
#[derive(Default)]
struct Table(BTreeMap<String, (usize, std::collections::BTreeSet<String>)>);

impl Table {
    fn add(&mut self, key: String, file: &str) {
        let entry = self.0.entry(key).or_default();
        entry.0 += 1;
        entry.1.insert(file.to_string());
    }

    fn print(&self, title: &str) {
        if self.0.is_empty() {
            return;
        }
        println!("{title}: count | files | what | a file");
        for (key, (count, files)) in &self.0 {
            let file = files.iter().next().map_or("", String::as_str);
            println!("{count} | {} | {key} | {file}", files.len());
        }
    }
}

/// The part of a difference that names what differs.
fn what_differs(difference: &str, what: &str) -> String {
    let rest = difference.strip_prefix(what).unwrap_or(difference);
    let rest = rest.trim_start_matches([':', ' ']);
    let mut parts = rest.split(':');
    let head = parts.next().unwrap_or_default();
    let next = parts.next().unwrap_or_default();
    format!("{head}:{next}")
        .replace('\n', " ")
        .chars()
        .take(100)
        .collect()
}

fn images(model: &RawModel, bytes: &[u8]) -> Vec<(String, usize)> {
    if model.container != Container::Archive {
        return Vec::new();
    }
    common::images(&ArchiveDocument::open(bytes).expect("an archive just read"))
}

#[test]
fn every_committed_file_rebuilds_through_the_api_to_the_same_content() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let (mut trips, mut differences) = (Table::default(), Table::default());
    let (mut rebuilt_files, mut skipped) = (0, 0);
    common::REBUILT.store(true, Relaxed);
    common::LISTING.store(true, Relaxed);
    common::SAME_GUID_ALLOWED.store(true, Relaxed);
    let left_out: Vec<&str> = EXCLUDED
        .iter()
        .map(|e| e.0)
        .chain(DEFERRED.iter().map(|e| e.0))
        .collect();
    for path in files(&root) {
        let name = path
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let source = Model::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        if source.read_in_part() {
            skipped += 1;
            continue;
        }
        rebuilt_files += 1;
        let (rebuilt, found) = rebuild::rebuild_reporting(&source);
        for trip in found {
            println!("{name}: {}: {}", trip.call, trip.error);
            trips.add(format!("{}: {}", trip.call, trip.error), &name);
        }
        for release in [Release::R2017, Release::LATEST] {
            let options = WriteOptions::new()
                .release(release)
                .env(WriteEnv::new(0, 0))
                .unchecked();
            let a = source
                .to_bytes(&options)
                .unwrap_or_else(|e| panic!("{name}: the source to {release:?}: {e}"));
            let b = match rebuilt.to_bytes(&options) {
                Ok(written) => written,
                Err(e) => {
                    trips.add(format!("to_bytes {release:?}: {}", e), &name);
                    continue;
                }
            };
            let mut x = RawModel::parse(&a.bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
            let mut y = RawModel::parse(&b.bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
            let archives = (images(&x, &a.bytes), images(&y, &b.bytes));
            let converted =
                source.container() == Container::Stream && x.container == Container::Archive;
            let left_out: Vec<&str> = left_out
                .iter()
                .copied()
                .filter(|&f| converted || f != ACTIVE_STYLE)
                .collect();
            common::leave_out(&mut x, &mut y, &left_out);
            let what = format!("{name} at {release:?}");
            let hook = std::panic::take_hook();
            std::panic::set_hook(Box::new(|_| {}));
            common::compare_models(&x, &y, &what, false, [archives.0, archives.1]);
            std::panic::set_hook(hook);
            for d in std::mem::take(&mut *common::DIFFERENCES.lock().unwrap()) {
                println!("{}", d.replace('\n', " "));
                differences.add(what_differs(&d, &what), &name);
            }
        }
    }
    trips.print("refusals");
    differences.print("differences");
    println!(
        "{rebuilt_files} files rebuilt, {skipped} skipped as read in part, {} refusals, \
         EXCLUDED {}, DEFERRED {}",
        trips.0.values().map(|v| v.0).sum::<usize>(),
        EXCLUDED.len(),
        DEFERRED.len(),
    );
    assert!(rebuilt_files > 0);
    assert!(trips.0.is_empty(), "the API refused something");
    assert!(differences.0.is_empty(), "the content differs");
}

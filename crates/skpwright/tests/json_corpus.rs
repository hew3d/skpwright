//! What "complete" means for the JSON (design D4). Every committed file that
//! reads whole:
//!
//! 1. the model loaded from its JSON writes the bytes and notes the model
//!    read from it writes, at its own release (and build row), at 2017 and
//!    at the latest release;
//! 2. the loaded model gives the JSON it was loaded from, and every iterator
//!    of it gives the order of the model the JSON came from, under the same
//!    handles, which are the labels;
//! 3. without the carried values it loads and writes;
//! 4. without the byte values it does not load;
//!
//! and the files of `probes/` that are read hold 1 and 2.
#![cfg(feature = "unstable")]

#[path = "json_support/getters.rs"]
mod getters;
mod json_support;
#[path = "json_support/order.rs"]
mod order;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use getters::{differences, getters};
use json_support::Node;
use order::order;
use serde_json::Value;
use skpwright::unstable::{ArchiveTarget, Build};
use skpwright::{
    Container, ErrorKind, JsonOptions, Loaded, Model, Note, Release, WriteEnv, WriteOptions,
};

/// Files that may differ, each with its reason. An entry needs a ruling.
const JSON_ALLOWED: &[(&str, &str)] = &[];

fn files(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, into);
        } else if path.extension().is_some_and(|x| x == "skp") {
            into.push(path);
        }
    }
}

type Written = Result<(Vec<u8>, Vec<Note>), String>;

/// The model written to each target of D4 line 1, for a model read from
/// `source`.
fn writes(model: &Model, source: &Model) -> Vec<(String, Written)> {
    let env = || WriteEnv::new(0, 0);
    let mut releases = vec![Release::R2017, Release::LATEST];
    releases.extend(source.release());
    let mut out: Vec<(String, Written)> = releases
        .into_iter()
        .map(|r| {
            let options = WriteOptions::new().release(r).env(env()).unchecked();
            let written = model
                .to_bytes(&options)
                .map(|w| (w.bytes, w.notes))
                .map_err(|e| format!("{:?}: {e}", e.kind()));
            (format!("{r:?}"), written)
        })
        .collect();
    if source.container() == Container::Archive {
        if let Some(build) = Build::of_model(source.as_raw()) {
            let written = model
                .as_raw()
                .to_archive_with(ArchiveTarget::Build(build), env())
                .map(|(bytes, notes)| (bytes, notes.to_vec()))
                .map_err(|e| format!("{:?}: {e}", e.kind()));
            out.push(("own build row".into(), written));
        }
    }
    out
}

/// The first difference of two lists of writes, without the bytes.
fn differ(want: &[(String, Written)], got: &[(String, Written)]) -> Option<String> {
    want.iter().zip(got).find(|(a, b)| a != b).map(|(a, b)| {
        let short = |w: &Written| match w {
            Ok((bytes, notes)) => format!("{} bytes, notes {notes:?}", bytes.len()),
            Err(e) => e.clone(),
        };
        format!("{}: {} became {}", a.0, short(&a.1), short(&b.1))
    })
}

fn load(json: &str) -> Result<Loaded, String> {
    Model::from_json(json).map_err(|e| format!("not loaded: {e}"))
}

/// Lines 1 and 2.
fn round_trip(model: &Model) -> Result<String, String> {
    let json = model.to_json();
    let loaded = load(&json)?;
    if !loaded.notes.is_empty() {
        return Err(format!("load notes: {:?}", loaded.notes));
    }
    if let Some(d) = differ(&writes(model, model), &writes(&loaded.model, model)) {
        return Err(format!("line 1: {d}"));
    }
    if loaded.model.to_json() != json {
        return Err("line 2: the loaded model's JSON differs".into());
    }
    // A key the writer forgets is absent from both texts; a getter shows it.
    let (want, got) = (getters(model), getters(&loaded.model));
    if want != got {
        let found = differences(&want, &got);
        let first: Vec<&String> = found.iter().take(6).collect();
        return Err(format!("getters: {} lines differ: {first:#?}", found.len()));
    }
    let (want, handles) = order(model);
    let (got, _) = order(&loaded.model);
    if let Some((a, b)) = want.iter().zip(&got).find(|(a, b)| a != b) {
        return Err(format!("order: {a} became {b}"));
    }
    if want.len() != got.len() {
        return Err(format!(
            "order: {} entities became {}",
            want.len(),
            got.len()
        ));
    }
    if let Some(h) = handles.iter().find(|h| loaded.handle(h) != Some(h)) {
        return Err(format!("label {h} gives handle {:?}", loaded.handle(h)));
    }
    Ok(json)
}

/// Lines 3 and 4. Returns whether the model has a byte value to omit.
fn without_parts(model: &Model, json: &str) -> Result<bool, String> {
    let mut options = JsonOptions::default();
    options.carried = false;
    let bare = load(&model.to_json_with(&options)).map_err(|e| format!("line 3: {e}"))?;
    for ((target, want), (_, got)) in writes(model, model).iter().zip(writes(&bare.model, model)) {
        if let (Ok(_), Err(e)) = (want, got) {
            return Err(format!("line 3: {target}: {e}"));
        }
    }

    let mut options = JsonOptions::default();
    options.binary = false;
    let text = model.to_json_with(&options);
    let omitted = Node::parse(&text).holds_key("omitted");
    let value = |t: &str| serde_json::from_str::<Value>(t).map_err(|e| format!("line 4: {e}"));
    left_out(&value(json)?, &value(&text)?, "").map_err(|e| format!("line 4: {e}"))?;
    if !omitted {
        // Nothing to omit: the two texts are one, and it loads.
        if model.thumbnail().is_some() || model.preview().is_some() || text != json {
            return Err("line 4: a byte value is not omitted".into());
        }
        return Ok(false);
    }
    match Model::from_json(&text) {
        Ok(_) => Err("line 4: loaded with byte values omitted".into()),
        Err(e) if e.kind() != ErrorKind::InvalidInput => Err(format!("line 4: {e}")),
        Err(e) if !e.to_string().starts_with('/') => Err(format!("line 4: no path: {e}")),
        Err(_) => Ok(true),
    }
}

/// The documents with and without byte values differ only where a base64
/// text of `full` is `{"omitted": <its bytes>}` in `bare`, and no image is
/// left in.
fn left_out(full: &Value, bare: &Value, at: &str) -> Result<(), String> {
    if let Some(length) = bare.as_object().and_then(|o| o.get("omitted")) {
        let text = full.as_str().ok_or_else(|| format!("{at}: not bytes"))?;
        let padding = text.bytes().rev().take_while(|&b| b == b'=').count();
        let held = (text.len() / 4 * 3 - padding) as u64;
        return match length.as_u64() == Some(held) {
            true => Ok(()),
            false => Err(format!("{at}: {length} bytes omitted of {held}")),
        };
    }
    match (full, bare) {
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            let mut pairs = a.iter().zip(b).enumerate();
            pairs.try_for_each(|(i, (a, b))| left_out(a, b, &format!("{at}/{i}")))
        }
        (Value::Object(a), Value::Object(b)) if a.keys().eq(b.keys()) => {
            let mut pairs = a.iter().zip(b);
            pairs.try_for_each(|((k, a), (_, b))| left_out(a, b, &format!("{at}/{k}")))
        }
        // The signatures of PNG and JPEG in base64.
        (Value::String(a), Value::String(b)) if a == b => {
            match a.starts_with("iVBORw0KGgo") || a.starts_with("/9j/") {
                true => Err(format!("{at}: an image is left in")),
                false => Ok(()),
            }
        }
        _ if full == bare => Ok(()),
        _ => Err(format!("{at}: differs")),
    }
}

/// Run `check` on every file under `dir`, on as many threads as there are.
fn each_file(dir: &str, check: impl Fn(&str, &[u8]) + Sync) -> usize {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(dir);
    let mut all = Vec::new();
    files(&root, &mut all);
    all.sort();
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(path) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let name = path.strip_prefix(&root).unwrap().display().to_string();
                    check(&format!("{dir}/{name}"), &std::fs::read(path).unwrap());
                }
            });
        }
    });
    all.len()
}

fn allowed(name: &str) -> bool {
    JSON_ALLOWED.iter().any(|(f, _)| *f == name)
}

#[allow(clippy::explicit_write)]
fn report(what: &str, compared: usize, failed: Vec<String>) {
    // Written to the stream itself, which the test harness does not capture.
    use std::io::Write;
    writeln!(
        std::io::stderr(),
        "{what}: {compared} files compared, JSON_ALLOWED {}",
        JSON_ALLOWED.len()
    )
    .unwrap();
    let mut failed = failed;
    failed.sort();
    let first: Vec<&String> = failed.iter().take(40).collect();
    assert!(failed.is_empty(), "{} files fail: {first:#?}", failed.len());
}

#[test]
fn every_corpus_file_comes_back_from_its_json() {
    let failed = Mutex::new(Vec::new());
    let (compared, no_bytes) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let found = each_file("corpus", |name, bytes| {
        let model = Model::parse(bytes).unwrap_or_else(|e| panic!("{name}: not read: {e}"));
        if model.read_in_part() || allowed(name) {
            return;
        }
        compared.fetch_add(1, Ordering::Relaxed);
        match round_trip(&model).and_then(|json| without_parts(&model, &json)) {
            Ok(true) => {}
            Ok(false) => {
                no_bytes.fetch_add(1, Ordering::Relaxed);
            }
            Err(e) => failed.lock().unwrap().push(format!("{name}: {e}")),
        }
    });
    let compared = compared.into_inner();
    println!("files without a byte value: {}", no_bytes.into_inner());
    assert!(found > 700, "the corpus is found: {found} files");
    assert!(compared >= 801, "{compared} read whole");
    report("json corpus", compared, failed.into_inner().unwrap());
}

#[test]
fn every_probe_that_reads_comes_back_from_its_json() {
    let failed = Mutex::new(Vec::new());
    let compared = AtomicUsize::new(0);
    each_file("probes", |name, bytes| {
        let Ok(model) = Model::parse(bytes) else {
            return;
        };
        if allowed(name) {
            return;
        }
        compared.fetch_add(1, Ordering::Relaxed);
        if let Err(e) = round_trip(&model) {
            failed.lock().unwrap().push(format!("{name}: {e}"));
        }
    });
    let compared = compared.into_inner();
    assert!(compared >= 43, "{compared} probes read");
    report("json probes", compared, failed.into_inner().unwrap());
}

/// Ruling B7.2: an entity without an id in a document gets the id an `add_*`
/// call gives it, whichever value of the file holds the greatest one.
#[test]
fn an_id_a_document_leaves_out_is_the_one_an_add_call_gives() {
    let failed = Mutex::new(Vec::new());
    let compared = AtomicUsize::new(0);
    each_file("corpus", |name, bytes| {
        let mut options = JsonOptions::default();
        options.carried = false;
        let json = Model::parse(bytes).unwrap().to_json_with(&options);
        let point = r#"{"id":"new","point":[1,2,3]}"#;
        let mut doc = Node::parse(&json);
        let root = Node::string("root");
        let mut runs = doc.get_mut("geometry").into_iter();
        let mut runs = runs.by_ref().flat_map(|g| g.array_mut());
        let Some(run) = runs.find(|r| r.get("within") == Some(&root)) else {
            return;
        };
        match run.get_mut("guide_points") {
            Some(list) => list.array_mut().push(Node::parse(point)),
            None => {
                let Node::Object(members) = run else { return };
                let list = Node::Array(vec![Node::parse(point)]);
                members.push(("\"guide_points\"".into(), list));
            }
        }
        compared.fetch_add(1, Ordering::Relaxed);
        let mut model = load(&json).unwrap().model;
        let added = model
            .add_guide_point(skpwright::Entities::Root, [1.0, 2.0, 3.0])
            .unwrap();
        let want = model.guide_point(added).unwrap().persistent_id();
        let loaded = load(&doc.print()).unwrap_or_else(|e| panic!("{name}: {e}"));
        let new = (loaded.model.guide_points(skpwright::Entities::Root))
            .find(|p| loaded.handle("new") == Some(p.to_string().as_str()))
            .unwrap();
        let got = loaded.model.guide_point(new).unwrap().persistent_id();
        if got != want {
            failed
                .lock()
                .unwrap()
                .push(format!("{name}: {got}, not {want}"));
        }
    });
    let compared = compared.into_inner();
    assert!(compared > 700, "{compared} files with a root run");
    report("json ids", compared, failed.into_inner().unwrap());
}

//! SketchUp saved every file of `corpus/`, so `validate` finds nothing in
//! one that SketchUp would refuse or change.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use skpwright::{Effect, Model};

/// Files with an `Altered` finding that SketchUp was seen to change when
/// opened again, each with that observation. Paths under `corpus/`.
const ALTERED: &[(&str, &str)] = &[];

fn walk(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            walk(&path, into);
        } else if path.extension().is_some_and(|x| x == "skp") {
            into.push(path);
        }
    }
}

#[test]
fn no_corpus_file_holds_what_sketchup_refuses_or_changes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut files = Vec::new();
    walk(&root, &mut files);
    files.sort();
    assert!(files.len() > 100, "{} corpus files", files.len());

    let mut wrong = Vec::new();
    let mut kept: BTreeMap<String, BTreeSet<&Path>> = BTreeMap::new();
    for path in &files {
        let name = path.strip_prefix(&root).unwrap();
        let model = match Model::read(path) {
            Ok(m) => m,
            Err(e) => {
                wrong.push(format!("{}: not read: {e}", name.display()));
                continue;
            }
        };
        let listed = ALTERED.iter().any(|x| Path::new(x.0) == name);
        for f in model.validate() {
            let effects = [f.in_stream, f.in_archive];
            if effects.contains(&Effect::Refused) || (effects.contains(&Effect::Altered) && !listed)
            {
                wrong.push(format!(
                    "{}: {:?} {:?} stream={:?} archive={:?}: {}",
                    name.display(),
                    f.kind,
                    f.subject,
                    f.in_stream,
                    f.in_archive,
                    f.message
                ));
            }
            if effects.contains(&Effect::Kept) {
                kept.entry(format!("{:?}", f.kind))
                    .or_default()
                    .insert(path);
            }
        }
    }

    println!("kept findings, over {} files:", files.len());
    for (kind, in_files) in &kept {
        println!("{:>6}  {kind}", in_files.len());
    }
    assert!(
        wrong.is_empty(),
        "{} findings or files:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

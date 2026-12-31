//! The contract of `skpwright-apigen extract`, `generate` and `check`.
//!
//! `[--root DIR]` names the repository root (default: the current
//! directory). Both commands document `DIR/crates/skpwright` with its
//! default features and honour `CARGO_TARGET_DIR`. `extract` writes
//! `DIR/api/surface.json`; `generate` writes the packages' files from that
//! table; `check` writes nothing under `DIR`, and covers both. Exit status:
//! 0 clean, 1 findings (each on standard error, naming the item), 2 any
//! other failure.
//!
//! An item is named `Type`, `Type::method` or `function`. The overlay,
//! `DIR/api/overlay.toml`, keys its entries the same way:
//! `[items."Type::method"]`, with `exclude = "<reason>"` or, for a type,
//! `constructor = "<associated function>"`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

const TABLE: &str = "api/surface.json";
const OVERLAY: &str = "api/overlay.toml";
const LIB: &str = "crates/skpwright/src/lib.rs";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .to_path_buf()
}

fn tmp(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Writes only a changed file, so that cargo rebuilds only for a change.
fn put(path: &Path, bytes: &[u8]) {
    if fs::read(path).ok().as_deref() != Some(bytes) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }
}

/// Adds the relative path of every file under `from/rel` to `out`.
fn collect(from: &Path, rel: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(from.join(rel)).unwrap() {
        let entry = entry.unwrap();
        let child = rel.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            collect(from, &child, out);
        } else {
            out.push(child);
        }
    }
}

/// Removes from `root/rel` everything that is not in `files` or in `dirs`,
/// so that a copy holds exactly the files it was given and no others.
fn prune(root: &Path, rel: &Path, files: &HashSet<PathBuf>, dirs: &HashSet<PathBuf>) {
    for entry in fs::read_dir(root.join(rel)).unwrap() {
        let entry = entry.unwrap();
        let child = rel.join(entry.file_name());
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            if dirs.contains(&child) {
                prune(root, &child, files, dirs);
            } else {
                fs::remove_dir_all(&path).unwrap();
            }
        } else if !files.contains(&child) {
            fs::remove_file(&path).unwrap();
        }
    }
}

fn run(command: &str, root: Option<&Path>, cwd: &Path, target: &str) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_skpwright-apigen"));
    c.arg(command).current_dir(cwd);
    if let Some(root) = root {
        c.arg("--root").arg(root);
    }
    c.env("CARGO_TARGET_DIR", tmp(target))
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .unwrap()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn assert_clean(o: &Output) {
    assert_eq!(o.status.code(), Some(0), "stderr:\n{}", stderr(o));
}

#[track_caller]
fn assert_finding(o: &Output, name: &str) {
    let text = stderr(o);
    assert_eq!(o.status.code(), Some(1), "stderr:\n{text}");
    assert!(text.contains(name), "`{name}` is not named:\n{text}");
}

/// A new directory under the system's temporary one, removed with its
/// contents when dropped, by a panic too. It is outside the repository
/// because `cargo semver-checks` reads every manifest under the root.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let n = MADE.fetch_add(1, Ordering::Relaxed);
        let name = format!("skpwright-apigen-{}-{n}", std::process::id());
        let path = std::env::temp_dir().join(name);
        // Left by a killed process that had the same id.
        let _ = fs::remove_dir_all(&path);
        fs::create_dir(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        // canonicalize: a \\?\ path on Windows, but /var is a symlink on macOS.
        #[cfg(windows)]
        let scratch = Scratch(path);
        #[cfg(not(windows))]
        let scratch = Scratch(path.canonicalize().unwrap());
        scratch
    }

    /// The one every owner alive now shares. A static is never dropped, so
    /// it holds only a weak reference and the last owner removes the
    /// directory.
    fn shared() -> Arc<Self> {
        static SHARED: Mutex<Weak<Scratch>> = Mutex::new(Weak::new());
        let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
        shared.upgrade().unwrap_or_else(|| {
            let new = Arc::new(Scratch::new());
            *shared = Arc::downgrade(&new);
            new
        })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A copy of the workspace, one scenario at a time.
struct Workspace {
    root: PathBuf,
    scratch: Arc<Scratch>,
    _lock: MutexGuard<'static, ()>,
}

impl Workspace {
    /// The copy, exactly as the repository holds the files it copies: every
    /// file an earlier scenario added or changed is removed or restored, so
    /// no scenario sees what another left behind. Only the files that
    /// differ are written, so that cargo rebuilds only for a change.
    fn new() -> Self {
        static LOCK: Mutex<()> = Mutex::new(());
        // Taken before the wait, so that the copy, and what cargo built from
        // it, lasts while any scenario is still to run.
        let scratch = Scratch::shared();
        let lock = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let root = scratch.0.clone();
        let from = repo();
        // The packages' generated files and hand-written tests.
        let directories = [
            "crates",
            "bindings/wasm/src/generated",
            "bindings/wasm/types",
            "bindings/wasm/test",
            "bindings/python/src",
            "bindings/python/python",
            "bindings/python/tests",
        ];
        let mut files: Vec<PathBuf> = ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml"]
            .into_iter()
            .map(PathBuf::from)
            .collect();
        for directory in directories {
            collect(&from, Path::new(directory), &mut files);
        }
        // The schema is copied into the Python package.
        files.extend([TABLE, OVERLAY, "api/skpwright.schema.json"].map(PathBuf::from));
        let file_set: HashSet<PathBuf> = files.iter().cloned().collect();
        let mut dir_set: HashSet<PathBuf> = HashSet::new();
        for file in &file_set {
            dir_set.extend(
                file.ancestors()
                    .skip(1)
                    .filter(|a| !a.as_os_str().is_empty())
                    .map(Path::to_path_buf),
            );
        }
        prune(&root, Path::new(""), &file_set, &dir_set);
        for file in &file_set {
            put(&root.join(file), &fs::read(from.join(file)).unwrap());
        }
        Workspace {
            root,
            scratch,
            _lock: lock,
        }
    }

    fn check(&self) -> Output {
        run("check", Some(&self.root), &self.root, "apigen-target")
    }

    /// The table and the files generated from it.
    fn extract(&self) {
        for command in ["extract", "generate"] {
            assert_clean(&run(command, Some(&self.root), &self.root, "apigen-target"));
        }
    }

    fn append(&self, file: &str, text: &str) {
        let path = self.root.join(file);
        let new = format!("{}\n{text}\n", read(&path));
        fs::write(path, new).unwrap();
    }

    /// An overlay entry for an item that has none.
    fn entry(&self, item: &str, line: &str) {
        self.append(OVERLAY, &format!("[items.\"{item}\"]\n{line}"));
    }

    fn table(&self) -> serde_json::Value {
        serde_json::from_str(&read(&self.root.join(TABLE))).expect("the table is JSON")
    }
}

/// Whether `word` is a key or a whole string value anywhere in `v`.
fn holds(v: &serde_json::Value, word: &str) -> bool {
    use serde_json::Value;
    match v {
        Value::String(s) => s == word,
        Value::Array(a) => a.iter().any(|v| holds(v, word)),
        Value::Object(o) => o.iter().any(|(k, v)| k == word || holds(v, word)),
        _ => false,
    }
}

/// Whether some string in `v` contains `part`.
fn mentions(v: &serde_json::Value, part: &str) -> bool {
    use serde_json::Value;
    match v {
        Value::String(s) => s.contains(part),
        Value::Array(a) => a.iter().any(|v| mentions(v, part)),
        Value::Object(o) => o.values().any(|v| mentions(v, part)),
        _ => false,
    }
}

/// A method that fits D5: a number in, a number out.
const ADDED: &str = "
impl Model {
    /// Zz first paragraph.
    ///
    /// Zz second paragraph.
    pub fn zz_added(&self, n: u32) -> u32 {
        n
    }
}";

/// A method that fits no D5 row.
const NO_RULE: &str = "
impl Model {
    /// A raw pointer.
    pub fn zz_raw(&self) -> *const u8 {
        std::ptr::null()
    }
}";

/// A `non_exhaustive` struct taken as an argument.
fn argument_struct(derive: &str) -> String {
    format!(
        "
/// Options.
{derive}
#[non_exhaustive]
pub struct ZzOptions {{
    /// A number.
    pub n: u32,
}}

impl ZzOptions {{
    /// The usual options.
    pub fn usual() -> Self {{
        ZzOptions {{ n: 1 }}
    }}
}}

impl Model {{
    /// Takes options.
    pub fn zz_take(&self, options: &[ZzOptions]) -> usize {{
        options.len()
    }}
}}"
    )
}

#[test]
fn the_checked_in_tree_passes_and_is_not_written() {
    let root = repo();
    let before = [read(&root.join(TABLE)), read(&root.join(OVERLAY))];
    // No `--root`: the current directory, as `scripts/ci.sh` runs it.
    assert_clean(&run("check", None, &root, "apigen-target-repo"));
    let after = [read(&root.join(TABLE)), read(&root.join(OVERLAY))];
    assert!(before == after, "`check` changed a file under api/");
}

#[test]
fn the_overlay_holds_the_exclusions_of_d8() {
    let overlay = read(&repo().join(OVERLAY));
    for item in ["Document", "UvMap", "repack", "repack_with"] {
        let header = format!("[items.\"{item}\"]");
        assert!(overlay.contains(&header), "no {header}");
    }
}

#[test]
fn ci_runs_check() {
    let ci = read(&repo().join("scripts/ci.sh"));
    assert!(
        ci.lines()
            .any(|l| l.contains("-p skpwright-apigen") && l.contains("-- check")),
        "scripts/ci.sh has no `cargo run -p skpwright-apigen -- check` step"
    );
}

#[test]
fn extract_reproduces_the_checked_in_table() {
    let w = Workspace::new();
    let checked_in = read(&w.root.join(TABLE));
    fs::remove_file(w.root.join(TABLE)).unwrap();
    w.extract();
    assert!(
        read(&w.root.join(TABLE)) == checked_in,
        "`extract` does not write the checked-in table"
    );
}

#[test]
fn a_missing_table_fails() {
    let w = Workspace::new();
    fs::remove_file(w.root.join(TABLE)).unwrap();
    assert_finding(&w.check(), "surface.json");
    assert!(!w.root.join(TABLE).exists(), "`check` wrote the table");
}

#[test]
fn a_stale_table_fails() {
    let w = Workspace::new();
    let table = read(&w.root.join(TABLE));
    let stale = table.replace("\"add_edge\"", "\"add_edgf\"");
    assert!(stale != table, "the table has no string \"add_edge\"");
    fs::write(w.root.join(TABLE), &stale).unwrap();
    assert_finding(&w.check(), "surface.json");
    assert!(
        read(&w.root.join(TABLE)) == stale,
        "`check` wrote the table"
    );
}

#[test]
fn a_method_added_to_the_crate_fails_until_the_table_has_it() {
    let w = Workspace::new();
    assert_clean(&w.check());
    w.append(LIB, ADDED);
    assert_finding(&w.check(), "Model::zz_added");

    w.extract();
    let table = w.table();
    assert!(holds(&table, "zz_added"));
    assert!(mentions(&table, "Zz first paragraph."));
    assert!(!mentions(&table, "Zz second paragraph."));
    assert_clean(&w.check());
}

#[test]
fn a_method_with_no_rule_fails_until_it_is_excluded_with_a_reason() {
    let w = Workspace::new();
    w.append(LIB, NO_RULE);
    // With the table up to date, only the missing rule is left to report.
    w.extract();
    assert!(holds(&w.table(), "zz_raw"));
    assert_finding(&w.check(), "Model::zz_raw");

    w.entry("Model::zz_raw", "exclude = \"a pointer does not cross\"");
    w.extract();
    assert_clean(&w.check());
}

#[test]
fn an_exclusion_without_a_reason_fails() {
    for line in ["exclude = \"\"", "exclude = \"  \""] {
        let w = Workspace::new();
        w.append(LIB, NO_RULE);
        w.entry("Model::zz_raw", line);
        w.extract();
        assert_finding(&w.check(), "Model::zz_raw");
    }
    // A reason that is no string is refused too, as a finding or as a
    // malformed overlay.
    let w = Workspace::new();
    w.append(LIB, NO_RULE);
    w.extract();
    w.entry("Model::zz_raw", "exclude = true");
    let o = w.check();
    assert!(
        matches!(o.status.code(), Some(1 | 2)),
        "stderr:\n{}",
        stderr(&o)
    );
    assert!(stderr(&o).contains("zz_raw"), "stderr:\n{}", stderr(&o));
}

#[test]
fn an_overlay_entry_for_no_item_fails() {
    let w = Workspace::new();
    w.entry("Model::zz_no_such_method", "exclude = \"gone\"");
    assert_finding(&w.check(), "Model::zz_no_such_method");
}

#[test]
fn an_argument_struct_that_cannot_be_built_fails() {
    let w = Workspace::new();
    w.append(LIB, &argument_struct(""));
    w.extract();
    assert_finding(&w.check(), "ZzOptions");
}

#[test]
fn an_argument_struct_with_default_passes() {
    let w = Workspace::new();
    w.append(LIB, &argument_struct("#[derive(Default)]"));
    w.extract();
    assert_clean(&w.check());
}

#[test]
fn an_argument_struct_with_a_named_constructor_passes() {
    let w = Workspace::new();
    w.append(LIB, &argument_struct(""));
    w.entry("ZzOptions", "constructor = \"usual\"");
    w.extract();
    assert_clean(&w.check());
}

#[test]
fn a_named_constructor_that_does_not_exist_fails() {
    let w = Workspace::new();
    w.append(LIB, &argument_struct(""));
    w.entry("ZzOptions", "constructor = \"zz_absent\"");
    w.extract();
    assert_finding(&w.check(), "ZzOptions");
}

#[test]
fn a_generated_file_that_is_stale_is_named() {
    let w = Workspace::new();
    w.extract();
    assert_clean(&w.check());
    let header = "crates/skpwright-capi/include/skpwright_api.h";
    w.append(header, "/* by hand */");
    assert_finding(&w.check(), header);
    fs::remove_file(w.root.join(header)).unwrap();
    assert_finding(&w.check(), header);
    // One that nothing generates any more.
    w.extract();
    let left = "crates/skpwright-capi/src/generated/left.rs";
    let calls = "crates/skpwright-capi/src/generated/calls.rs";
    fs::copy(w.root.join(calls), w.root.join(left)).unwrap();
    assert_finding(&w.check(), left);
    w.extract();
    assert!(!w.root.join(left).exists());
    assert_clean(&w.check());
}

#[test]
fn a_new_workspace_holds_nothing_from_the_one_before() {
    let left = "bindings/python/python/skpwright/zz_left.py";
    let w = Workspace::new();
    fs::write(w.root.join(left), "# left by a scenario\n").unwrap();
    // Held so that the next one is given the same directory.
    let (scratch, root) = (w.scratch.clone(), w.root.clone());
    drop(w);
    let w = Workspace::new();
    assert_eq!(w.root, root);
    drop(scratch);
    assert!(!w.root.join(left).exists(), "{left} outlived its scenario");
}

/// `cargo semver-checks` reads every manifest under the root, so a copy left
/// inside the repository makes `skpwright` ambiguous.
#[test]
fn a_workspace_lies_outside_the_repository() {
    let w = Workspace::new();
    let root = w.root.canonicalize().unwrap();
    let repo = repo().canonicalize().unwrap();
    assert!(!root.starts_with(&repo), "{} is inside it", root.display());
}

#[test]
fn a_scratch_directory_is_removed_when_its_owner_panics() {
    let mut path = PathBuf::new();
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let scratch = Scratch::new();
        path.clone_from(&scratch.0);
        put(&scratch.0.join("crates/x/Cargo.toml"), b"");
        panic!("a scenario failed");
    }));
    assert!(unwound.is_err() && path.is_absolute());
    assert!(!path.exists(), "{} is left", path.display());
}

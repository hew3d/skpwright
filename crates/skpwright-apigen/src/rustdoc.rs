//! Builds and reads the rustdoc JSON of the crate.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use rustdoc_types::{Crate, FORMAT_VERSION};

/// The stable tier of `skpwright` as rustdoc describes it: default
/// features, public items, nothing marked `doc(hidden)`.
pub fn document(root: &Path) -> Result<Crate, String> {
    let root = fs::canonicalize(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let target = match std::env::var_os("CARGO_TARGET_DIR") {
        Some(dir) => std::path::absolute(PathBuf::from(dir)).map_err(|e| e.to_string())?,
        None => root.join("target"),
    };
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo)
        .current_dir(&root)
        .args(["rustdoc", "--quiet", "--locked", "-p", "skpwright", "--lib"])
        .arg("--target-dir")
        .arg(&target)
        .args(["--", "-Z", "unstable-options", "--output-format", "json"])
        // The JSON output is unstable; the toolchain is pinned.
        .env("RUSTC_BOOTSTRAP", "1")
        // A build target would move the output.
        .env_remove("CARGO_BUILD_TARGET")
        .status()
        .map_err(|e| format!("cargo rustdoc: {e}"))?;
    if !status.success() {
        return Err(format!("cargo rustdoc failed: {status}"));
    }
    let path = target.join("doc/skpwright.json");
    let text = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;

    // The version first: another one may not parse at all.
    #[derive(serde::Deserialize)]
    struct Version {
        format_version: u32,
    }
    let version: Version =
        serde_json::from_slice(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if version.format_version != FORMAT_VERSION {
        return Err(format!(
            "rustdoc writes JSON format {}, and the rustdoc-types dependency reads {FORMAT_VERSION}; \
             they change together with the toolchain",
            version.format_version
        ));
    }
    serde_json::from_slice(&text).map_err(|e| format!("{}: {e}", path.display()))
}

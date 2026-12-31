//! Describes the stable tier of `skpwright` as a table, `api/surface.json`,
//! and checks it, and generates the packages' code from that table.
//!
//! What a signature cannot say comes from `api/overlay.toml`. The table
//! holds both, so nothing downstream reads the crate or the overlay.

mod diff;
mod generate;
mod names;
mod overlay;
mod rustdoc;
mod shape;
mod surface;
mod validate;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: skpwright-apigen <extract|generate|check> [--root DIR]
       skpwright-apigen validate [--root DIR] PATH...

  extract   write DIR/api/surface.json from the crate and DIR/api/overlay.toml
  generate  write the packages' generated files from DIR/api/surface.json
  check     fail when the table or a generated file is stale, or an item has
            no rule
  validate  check JSON files, or those of a directory, against
            DIR/api/skpwright.schema.json

DIR is the repository root, by default the current directory.
Exit status: 0 clean, 1 findings, 2 any other failure.";

const TABLE: &str = "api/surface.json";
const SCHEMA: &str = "api/skpwright.schema.json";
const OVERLAY: &str = "api/overlay.toml";

/// A line of a report: the item it is about and what is wrong with it.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub item: String,
    pub text: String,
}

impl Finding {
    pub fn new(item: impl Into<String>, text: impl Into<String>) -> Self {
        Finding {
            item: item.into(),
            text: text.into(),
        }
    }
}

enum Command {
    Extract,
    Generate,
    Check,
    Validate(Vec<PathBuf>),
}

fn arguments() -> Result<(Command, PathBuf), String> {
    let mut command = None;
    let mut root = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("extract") if command.is_none() => command = Some(Command::Extract),
            Some("generate") if command.is_none() => command = Some(Command::Generate),
            Some("check") if command.is_none() => command = Some(Command::Check),
            Some("validate") if command.is_none() => command = Some(Command::Validate(Vec::new())),
            Some("--root") if root.is_none() => {
                root = Some(PathBuf::from(
                    args.next().ok_or("--root needs a directory")?,
                ));
            }
            _ => match &mut command {
                Some(Command::Validate(paths)) => paths.push(PathBuf::from(arg)),
                _ => return Err(format!("unexpected argument {arg:?}\n\n{USAGE}")),
            },
        }
    }
    let command = command.ok_or(USAGE)?;
    Ok((command, root.unwrap_or_else(|| PathBuf::from("."))))
}

fn describe(root: &Path) -> Result<(surface::Surface, String, Vec<Finding>), String> {
    let path = root.join(OVERLAY);
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let overlay = overlay::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let krate = rustdoc::document(root)?;
    let (surface, mut findings) = surface::build(&krate, overlay)?;
    findings.sort();
    findings.dedup();
    let value = serde_json::to_value(&surface).map_err(|e| e.to_string())?;
    Ok((surface, diff::print(&value), findings))
}

fn run() -> Result<bool, String> {
    let (command, root) = arguments()?;
    if let Command::Validate(paths) = &command {
        let (count, findings) = validate::run(&root.join(SCHEMA), paths)?;
        for f in &findings {
            eprintln!("{}: {}", f.item, f.text);
        }
        println!(
            "{count} documents, {} do not hold to the schema",
            findings.len()
        );
        return Ok(findings.is_empty());
    }
    let path = root.join(TABLE);
    if matches!(command, Command::Generate) {
        // From the table alone: the crate need not build.
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let surface = serde_json::from_str(&text)
            .map_err(|e| format!("{}: {e}; run `extract`", path.display()))?;
        let findings = generate::write(&surface, &root)?;
        for f in &findings {
            eprintln!("{}: {}", f.item, f.text);
        }
        return Ok(findings.is_empty());
    }
    let (surface, table, mut findings) = describe(&root)?;
    match command {
        Command::Extract => {
            fs::write(&path, table).map_err(|e| format!("{}: {e}", path.display()))?;
            // The table is written whatever it holds; `check` is what fails.
            for f in &findings {
                eprintln!("note: {}: {}", f.item, f.text);
            }
            Ok(true)
        }
        // Done above.
        Command::Validate(_) | Command::Generate => Ok(true),
        Command::Check => {
            let held = match fs::read_to_string(&path) {
                Ok(text) => Some(text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(format!("{}: {e}", path.display())),
            };
            // Code for an item with no rule cannot be right.
            if findings.is_empty() {
                findings = generate::check(&surface, &root)?;
            }
            findings.extend(diff::compare(held.as_deref(), &table));
            for f in &findings {
                eprintln!("{}: {}", f.item, f.text);
            }
            Ok(findings.is_empty())
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(message) => {
            eprintln!("skpwright-apigen: {message}");
            ExitCode::from(2)
        }
    }
}

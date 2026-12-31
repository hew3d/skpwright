//! `json_documents DIR OUT`: write `Model::to_json` of every `.skp` file
//! under DIR to OUT, one `.json` file each, for `skpwright-apigen validate`.

use std::fs;
use std::path::{Path, PathBuf};

fn files(dir: &Path, into: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            files(&path, into)?;
        } else if path.extension().is_some_and(|x| x == "skp") {
            into.push(path);
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [dir, out] = args.as_slice() else {
        return Err("usage: json_documents DIR OUT".into());
    };
    // A document of an earlier run would be checked again.
    if out.exists() {
        return Err(format!("{} exists: remove it first", out.display()).into());
    }
    let mut all = Vec::new();
    files(dir, &mut all)?;
    let mut written = 0;
    for path in &all {
        let Ok(model) = skpwright::Model::parse(&fs::read(path)?) else {
            continue;
        };
        let to = out.join(path.strip_prefix(dir)?).with_extension("json");
        fs::create_dir_all(to.parent().unwrap_or(out))?;
        fs::write(&to, model.to_json())?;
        written += 1;
    }
    println!("{written} of {} files written", all.len());
    Ok(())
}

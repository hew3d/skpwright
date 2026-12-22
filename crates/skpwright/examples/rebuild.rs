//! Write a file of the 2026 container anew from its model, at the row of the
//! build table it names (its label, revision and line), and print the
//! write's notes.
//!
//! ```text
//! cargo run --release -p skpwright --features unstable --example rebuild -- IN OUT
//! ```

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveTarget, Build};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output] = &args[..] else {
        eprintln!("usage: rebuild IN OUT");
        std::process::exit(2);
    };
    let fail = |e: String| -> ! {
        eprintln!("{input}: {e}");
        std::process::exit(1);
    };
    let m = Model::read(input).unwrap_or_else(|e| fail(e.to_string()));
    let Some(build) = Build::of_model(&m) else {
        fail(format!("{} names no row of the build table", m.version));
    };
    let (bytes, notes) = m
        .to_archive(ArchiveTarget::Build(build))
        .unwrap_or_else(|e| fail(e.to_string()));
    for n in notes {
        println!("note: {n}");
    }
    std::fs::write(output, bytes).unwrap_or_else(|e| fail(e.to_string()));
}

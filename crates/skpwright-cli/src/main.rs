//! `skpwright`: read, convert and write SketchUp `.skp` files. This binary
//! is the argv shell; the commands live in the `skpwright_cli` library so
//! that `tests/cli.rs` can run them directly.

fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let code = skpwright_cli::run(&args, &mut std::io::stdout(), &mut std::io::stderr());
    std::process::exit(code);
}

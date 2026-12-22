//! Write a file as the npm package does, from a native build, so the
//! package's test can compare the two byte for byte.
//!
//! `reference <input.skp> <target> <unix-time> <seed> <output.skp>`, the
//! seed a decimal u64.

use skpwright::WriteEnv;
use skpwright_wasm::api;

fn run(args: &[String]) -> Result<(), String> {
    let [input, target, unix_time, seed, output] = args else {
        return Err("usage: reference <input.skp> <target> <unix-time> <seed> <output.skp>".into());
    };
    let bytes = std::fs::read(input).map_err(|e| format!("{input}: {e}"))?;
    let (_, model) = api::open(&bytes)?;
    let env = WriteEnv::new(
        unix_time
            .parse()
            .map_err(|e| format!("unix-time {unix_time}: {e}"))?,
        seed.parse().map_err(|e| format!("seed {seed}: {e}"))?,
    );
    let (out, _) = api::convert(&model, api::target(target)?, env)?;
    std::fs::write(output, out).map_err(|e| format!("{output}: {e}"))
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            std::process::ExitCode::FAILURE
        }
    }
}

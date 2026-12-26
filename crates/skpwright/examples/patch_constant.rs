//! Set one tabled constant of a file, or print what it holds.
//!
//! `patch_constant IN OUT CLASS ORDINAL [HEX]`: with `HEX`, the file with
//! the `ORDINAL`-th occurrence of `CLASS` set to those bytes is written to
//! `OUT`; without it, the current value is printed in hex and nothing is
//! written. A string value is the hex of its UTF-8 text.

use std::process::ExitCode;

fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

fn run(args: &[String]) -> Result<(), String> {
    let [input, output, class, ordinal, rest @ ..] = args else {
        return Err("usage: patch_constant IN OUT CLASS ORDINAL [HEX]".into());
    };
    let bytes = std::fs::read(input).map_err(|e| format!("{input}: {e}"))?;
    let ordinal: usize = ordinal.parse().map_err(|e| format!("ORDINAL: {e}"))?;
    match rest {
        [] => {
            let held = skpwright::unstable::read_constant(&bytes, class, ordinal)
                .map_err(|e| e.to_string())?;
            let hex: String = held.iter().map(|b| format!("{b:02x}")).collect();
            println!("{hex}");
        }
        [hex] => {
            let value = from_hex(hex).ok_or("HEX: not hex bytes")?;
            let file = skpwright::unstable::patch_constant(&bytes, class, ordinal, &value)
                .map_err(|e| e.to_string())?;
            std::fs::write(output, file).map_err(|e| format!("{output}: {e}"))?;
        }
        _ => return Err("too many arguments".into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#![no_main]
//! Parse, write, parse again.

use libfuzzer_sys::fuzz_target;

#[path = "../../crates/skpwright/tests/hostile/mod.rs"]
mod hostile;

fuzz_target!(|data: &[u8]| {
    let artifacts = concat!(env!("CARGO_MANIFEST_DIR"), "/artifacts/roundtrip");
    hostile::fuzz_one(artifacts, data, hostile::roundtrip);
});

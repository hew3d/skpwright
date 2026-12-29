#![no_main]
//! Every bytes entry point.

use libfuzzer_sys::fuzz_target;

#[path = "../../crates/skpwright/tests/hostile/mod.rs"]
mod hostile;

fuzz_target!(|data: &[u8]| {
    let artifacts = concat!(env!("CARGO_MANIFEST_DIR"), "/artifacts/parse");
    hostile::fuzz_one(artifacts, data, hostile::parse);
});

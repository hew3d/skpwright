#![no_main]
//! Edit a model as the input says, then write and read it.

use libfuzzer_sys::fuzz_target;

#[path = "../../crates/skpwright/tests/hostile/mod.rs"]
mod hostile;

fuzz_target!(|data: &[u8]| {
    let artifacts = concat!(env!("CARGO_MANIFEST_DIR"), "/artifacts/edit");
    hostile::fuzz_one(artifacts, data, hostile::edit);
});

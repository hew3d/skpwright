#![no_main]
//! Load a JSON document, then every read-side call.

use libfuzzer_sys::fuzz_target;

#[path = "../../crates/skpwright/tests/hostile/mod.rs"]
mod hostile;

fuzz_target!(|data: &[u8]| {
    let artifacts = concat!(env!("CARGO_MANIFEST_DIR"), "/artifacts/json");
    hostile::fuzz_one(artifacts, data, hostile::json);
});

#![no_main]
//! Every public bytes entry point must return Ok or Err, never panic.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(m) = openskp::Model::parse(data) {
        let _ = m.to_json();
        let _ = m.mesh_json();
    }
    let _ = openskp::verify(data);
    let _ = openskp::header_info(data);
    let _ = openskp::records(data);
    if let Ok(doc) = openskp::StreamDocument::open(data) {
        let _ = doc.verify();
        let _ = doc.model();
    }
    if let Ok(mut doc) = openskp::Document::open(data) {
        let _ = doc.verify(data);
        let _ = doc.model();
        let _ = doc.tree();
    }
});

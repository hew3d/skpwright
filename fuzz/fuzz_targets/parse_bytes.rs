#![no_main]
//! Every public bytes entry point must return Ok or Err, never panic.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(m) = skpwright::unstable::raw::RawModel::parse(data) {
        let _ = m.to_json();
        let _ = m.mesh_json();
    }
    let _ = skpwright::verify(data);
    let _ = skpwright::unstable::header_info(data);
    let _ = skpwright::unstable::records(data);
    if let Ok(doc) = skpwright::unstable::StreamDocument::open(data) {
        let _ = doc.verify();
        let _ = doc.model();
    }
    if let Ok(mut doc) = skpwright::unstable::ArchiveDocument::open(data) {
        let _ = doc.verify(data);
        let _ = doc.model();
        let _ = doc.tree();
    }
});

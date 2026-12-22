#![no_main]
//! Parse, convert to the same release, parse the result again: no panic.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(model) = skpwright::unstable::raw::RawModel::parse(data) else {
        return;
    };
    let written = match model.release() {
        Some(release) => model
            .to_bytes(&skpwright::WriteOptions::new().release(release))
            .map(|written| written.bytes),
        None => skpwright::unstable::ArchiveDocument::from_model(&model).and_then(|doc| doc.write()),
    };
    if let Ok(bytes) = written {
        let _ = skpwright::unstable::raw::RawModel::parse(&bytes);
    }
});

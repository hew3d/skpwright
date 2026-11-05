#![no_main]
//! Parse, convert to the same release, parse the result again: no panic.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(model) = skpwright::Model::parse(data) else {
        return;
    };
    let written = match model.release() {
        Some(release) => model.to_release(release).map(|(bytes, _notes)| bytes),
        None => skpwright::Document::from_model(&model).and_then(|doc| doc.write()),
    };
    if let Ok(bytes) = written {
        let _ = skpwright::Model::parse(&bytes);
    }
});

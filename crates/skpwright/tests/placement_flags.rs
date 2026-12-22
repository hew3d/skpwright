//! The three flags of a placement (§5.2, §16.4): one-change variants of
//! `box-component.skp` pin which drawbase byte is "casts shadows", which
//! is "receives shadows" and which is "locked"; their 2026 twins, saved
//! by SketchUp 2026, pin the flag bits; and the flags reach both public
//! surfaces and both writers.

use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{ArchiveDocument as Document, StreamDocument};
use skpwright::Container;

fn corpus(name: &str) -> Vec<u8> {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(name);
    std::fs::read(p).unwrap()
}

/// (file, casts, receives, locked)
const CASES: [(&str, bool, bool, bool); 4] = [
    ("box-component.skp", true, true, false),
    ("box-component-no-cast.skp", false, true, false),
    ("box-component-no-receive-shadows.skp", true, false, false),
    ("box-component-locked.skp", true, true, true),
];

fn flags(m: &Model, what: &str) -> (bool, bool, bool) {
    assert_eq!(m.instances.len(), 1, "{what}: one placed instance");
    let i = &m.instances[0];
    let placed: Vec<_> = m.geometry.iter().flat_map(|r| r.placed.iter()).collect();
    assert_eq!(placed.len(), 1, "{what}: one placement");
    let p = placed[0];
    assert_eq!(
        (i.casts_shadows, i.receives_shadows, i.locked),
        (
            Some(p.casts_shadows),
            Some(p.receives_shadows),
            Some(p.locked)
        ),
        "{what}: Instance and PlacedInstance agree"
    );
    (p.casts_shadows, p.receives_shadows, p.locked)
}

#[test]
fn the_variants_pin_the_drawbase_bytes() {
    for (file, casts, receives, locked) in CASES {
        let m = Model::parse(&corpus(&format!("2017/{file}"))).unwrap();
        assert_eq!(flags(&m, file), (casts, receives, locked), "{file}");
        let j: serde_json::Value = serde_json::from_str(&m.to_json()).unwrap();
        let inst = &j["instances"][0];
        assert_eq!(
            (
                inst["casts_shadows"].as_bool(),
                inst["receives_shadows"].as_bool(),
                inst["locked"].as_bool()
            ),
            (Some(casts), Some(receives), Some(locked)),
            "{file}: to_json"
        );
    }
}

/// The same four models as SketchUp 2026 saved them (§16.4): bit 0x02
/// casts shadows, 0x04 receives shadows, 0x20 locked.
#[test]
fn the_twins_pin_the_2026_flag_bits() {
    for (file, casts, receives, locked) in CASES {
        let m = Model::parse(&corpus(&format!("2026/{file}"))).unwrap();
        assert_eq!(flags(&m, file), (casts, receives, locked), "{file}");
    }
}

#[test]
fn the_flags_survive_both_writers() {
    for (file, casts, receives, locked) in CASES {
        let m = Model::parse(&corpus(&format!("2017/{file}"))).unwrap();
        let b = Model::parse(
            &StreamDocument::from_model(&m, skpwright::Release::R2017)
                .unwrap()
                .write(),
        )
        .unwrap();
        assert_eq!(b.container, Container::Stream);
        assert_eq!(
            flags(&b, file),
            (casts, receives, locked),
            "{file}: 2017 write"
        );
        let b = Model::parse(&Document::from_model(&m).unwrap().write().unwrap()).unwrap();
        assert_eq!(b.container, Container::Archive);
        assert_eq!(
            flags(&b, file),
            (casts, receives, locked),
            "{file}: 2026 write"
        );
    }
}

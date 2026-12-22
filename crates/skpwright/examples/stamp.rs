//! Evidence instrument for the model revision of the 2026 container
//! (`docs/SKP_FORMAT.md` §16.27): rewrite the version fields of a file in
//! place, every other byte of every entry kept, and write it with the
//! integrity word recomputed (`Document::write`), so that SketchUp opens
//! it without the integrity warning and answers only to the fields
//! changed. The `rev-` files of `corpus/2027` were made with it.
//!
//! ```text
//! cargo run --release -p skpwright --features unstable --example stamp -- IN OUT [FIELD=VALUE ...]
//!   ver=X     meta/meta.dat 0x75, the version string (same length only)
//!   r73=N r74=N r76=N r77=N
//!             the u16 meta/meta.dat record of that hexadecimal tag
//!             (0x74 is the revision)
//!   hdr=N     the header's revision byte, before the archive
//! ```
//!
//! The header's version string is not a field here: it is a string
//! record before the archive, outside every entry and the integrity word,
//! so a same-length rewrite of its UTF-16 text in place keeps the file
//! valid (`corpus/2027/rev-ver-25.skp`).
use skpwright::unstable::ArchiveDocument as Document;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 3 {
        eprintln!("usage: stamp IN OUT [ver=X] [r73=N] [r74=N] [r76=N] [r77=N] [hdr=N]");
        std::process::exit(2);
    }
    let mut doc = Document::read(&a[1]).expect("open");
    let mut meta = doc.entry("meta/meta.dat").expect("meta").to_vec();
    let mut hdr = None;
    for kv in &a[3..] {
        let (k, v) = kv.split_once('=').expect("FIELD=VALUE");
        match k {
            "ver" => {
                let p = meta.windows(2).position(|w| w == [0x75, 0]).expect("0x75");
                let len = u32::from_le_bytes(meta[p + 2..p + 6].try_into().unwrap()) as usize;
                assert_eq!(v.len(), len, "same length only");
                meta[p + 6..p + 6 + len].copy_from_slice(v.as_bytes());
            }
            "hdr" => hdr = Some(v.parse::<u8>().expect("a byte")),
            k => {
                let tag = k
                    .strip_prefix('r')
                    .and_then(|t| u8::from_str_radix(t, 16).ok())
                    .expect("r73, r74, r76 or r77");
                let pat = [tag, 0, 2, 0, 0, 0];
                let at = meta
                    .windows(6)
                    .position(|w| w == pat)
                    .expect("a u16 record of that tag")
                    + 6;
                meta[at..at + 2].copy_from_slice(&v.parse::<u16>().expect("a u16").to_le_bytes());
            }
        }
    }
    doc.set_entry("meta/meta.dat", meta);
    let mut out = doc.write().expect("write");
    if let Some(h) = hdr {
        // The header byte is outside every entry, so the word stays.
        let start = out
            .windows(4)
            .position(|w| w == b"PK\x03\x04")
            .expect("archive");
        out[start - 6] = h;
    }
    std::fs::write(&a[2], out).expect("write OUT");
}

//! The numbers (`0xcd`) of save-history entries, as measured from files
//! (spec §16.27): the hash the web app writes and the values desktop saves
//! hold. The test's own copy of the evidence.
#![allow(dead_code)]

/// MurmurHash2, 32 bits, seed 0, over the UTF-16LE bytes of `app`.
pub fn hash(app: &str) -> u64 {
    const M: u32 = 0x5bd1_e995;
    let data: Vec<u8> = app.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut h = data.len() as u32;
    let (words, rest) = data.as_chunks::<4>();
    for w in words {
        let mut k = u32::from_le_bytes(*w).wrapping_mul(M);
        k ^= k >> 24;
        h = h.wrapping_mul(M) ^ k.wrapping_mul(M);
    }
    // UTF-16 leaves a remainder of 0 or 2 bytes.
    if let [a, b] = rest {
        h ^= u32::from(*b) << 8;
        h ^= u32::from(*a);
        h = h.wrapping_mul(M);
    }
    h ^= h >> 13;
    h = h.wrapping_mul(M);
    u64::from(h ^ (h >> 15))
}

/// (application, value at the desktop rows of 25, value at `{27.0.267}`)
/// for an entry read without a number.
pub const DESKTOP: [(&str, u64, u64); 36] = [
    ("Pre SU 2021", 0x7cba986393ac86e6, 0x235ec0de44058c27),
    (
        "SketchUp Client (Mac) 21.0.312",
        0x732ca27eb65e2f9e,
        0x77889347cd0f049e,
    ),
    (
        "SketchUp Client (Mac) 21.1.331",
        0x2f1c847e803b74e2,
        0x2f1c847e803b74e2,
    ),
    (
        "SketchUp Client (Mac) 22.0.101",
        0x7cc38571a56f8d6d,
        0x7cc38571a56f8d6d,
    ),
    (
        "SketchUp Client (Mac) 22.0.353",
        0x569d30b3b7eec568,
        0x0589e0e79a791868,
    ),
    (
        "SketchUp Client (Mac) 23.0.418",
        0xe4a96db7e47f8c55,
        0xe4a96db7e47f8c55,
    ),
    (
        "SketchUp Client (Mac) 26.0.428",
        0xaeb3918985f4947f,
        0xaeb3918985f4947f,
    ),
    (
        "SketchUp Client (Mac) 26.1.188",
        0x579a1e1c9759d556,
        0x579a1e1c9759d556,
    ),
    (
        "SketchUp Client (Mac) 26.2.242",
        0xbb2d79ec27afde0e,
        0xbb2d79ec27afde0e,
    ),
    (
        "SketchUp Client (MacQt) 27.0.148",
        0x434343edb5bef4ee,
        0x1dac6d94f8edfcee,
    ),
    (
        "SketchUp Client (MacQt) 27.0.267",
        0xb46a5c8db7a41a4f,
        0xb46a5c8db7a41a4f,
    ),
    (
        "SketchUp Client (MacQt) 27.0.300",
        0xed02413512e7afe5,
        0xed02413512e7afe5,
    ),
    (
        "SketchUp Client (Windows) 21.0.332",
        0x8f130dfc2243d484,
        0x786c687d6bb9df84,
    ),
    (
        "SketchUp Client (Windows) 22.0.403",
        0x633b164ec351980a,
        0x2d31fdc1a0a8120a,
    ),
    (
        "SketchUp Client (Windows) 23.0.657",
        0x89030ca81b96a170,
        0x5b24bcb312b62e70,
    ),
    (
        "SketchUp Client (Windows) 24.0.0",
        0x98840a65c48bc923,
        0x81b34faf58a60b23,
    ),
    (
        "SketchUp Client (Windows) 25.0.0",
        0xb49cc612715b91da,
        0xee2cc2e8201ba8da,
    ),
    (
        "SketchUp Client (Windows) 25.0.351",
        0x8c0d61cbcc8c795d,
        0xcd5b35a36bd6ee5d,
    ),
    (
        "SketchUp Client (Windows) 25.0.571",
        0x778b43b4c931b848,
        0x778b43b4c931b848,
    ),
    (
        "SketchUp Client (Windows) 25.0.575",
        0x7798dbb4c93d44ec,
        0x7798dbb4c93d44ec,
    ),
    (
        "SketchUp Client (Windows) 25.0.634",
        0x20a8516f5cae893a,
        0x20a8516f5cae893a,
    ),
    (
        "SketchUp Client (Windows) 25.0.660",
        0x013d4d45ae09cc2a,
        0x013d4d45ae09cc2a,
    ),
    (
        "SketchUp Client (Windows) 25.1.519",
        0x28ccecb6f082640e,
        0xf84f517908caa20e,
    ),
    (
        "SketchUp Client (Windows) 26.0.0",
        0xa488721ed4ff3291,
        0xf1c9fc29c4b97891,
    ),
    (
        "SketchUp Client (Windows) 26.0.248",
        0x28af443e0ccc89ef,
        0x3be1ac60f30730ef,
    ),
    (
        "SketchUp Client (Windows) 26.1.185",
        0xe440c081aeb76785,
        0xe440c081aeb76785,
    ),
    (
        "SketchUp Client (Windows) 26.1.189",
        0xe44e5881aec2f428,
        0xe44e5881aec2f428,
    ),
    (
        "SketchUp Client (Windows) 26.2.243",
        0x006aa49a40f3e38e,
        0x006aa49a40f3e38e,
    ),
    (
        "SketchUp Client (Windows) 27.0.1076",
        0xa1c72859197dc338,
        0xb59479106a3add38,
    ),
    (
        "SketchUp Client (Windows) 27.0.112",
        0x1c6c50cdde746c82,
        0xa452de636df4db82,
    ),
    (
        "SketchUp Client (Windows) 27.0.122",
        0xfb087ce6dff4e631,
        0x5ea17d1d4fa2af31,
    ),
    (
        "SketchUp Client (Windows) 27.0.157",
        0x9b734eef3689eb0b,
        0xa23eba9ed5965e0b,
    ),
    (
        "SketchUp Client (Windows) 27.0.264",
        0xd789572f5c6539b8,
        0xd789572f5c6539b8,
    ),
    (
        "SketchUp Client (Windows) 27.0.267",
        0xd793892f5c6de333,
        0xd793892f5c6de333,
    ),
    (
        "SketchUp Client (Windows) 27.0.331",
        0x925a9e4360fb23a9,
        0x92010c133eeea0a9,
    ),
    ("SketchUp Web", 0x87f9ad12d7e496d8, 0xd4011a64e46081d8),
];

/// Applications no desktop save holds a value for: [`hash`] at every row.
pub const NO_DESKTOP: [&str; 25] = [
    "SketchUp",
    "SketchUp Client (Mac) 21.0.338",
    "SketchUp Client (Mac) 21.0.392",
    "SketchUp Client (Mac) 21.1.298",
    "SketchUp Client (Mac) 22.0.315",
    "SketchUp Client (Mac) 23.0.366",
    "SketchUp Client (Mac) 24.0.483",
    "SketchUp Client (Mac) 24.0.595",
    "SketchUp Client (Windows) 21.0.339",
    "SketchUp Client (Windows) 21.0.391",
    "SketchUp Client (Windows) 21.0.408",
    "SketchUp Client (Windows) 21.1.299",
    "SketchUp Client (Windows) 21.1.332",
    "SketchUp Client (Windows) 22.0.138",
    "SketchUp Client (Windows) 22.0.316",
    "SketchUp Client (Windows) 22.0.354",
    "SketchUp Client (Windows) 23.0.367",
    "SketchUp Client (Windows) 23.0.397",
    "SketchUp Client (Windows) 23.0.419",
    "SketchUp Client (Windows) 23.1.315",
    "SketchUp Client (Windows) 23.1.340",
    "SketchUp Client (Windows) 24.0.1831",
    "SketchUp Client (Windows) 24.0.484",
    "SketchUp Client (Windows) 24.0.553",
    "SketchUp Client (Windows) 24.0.594",
];

/// The web app's number for an entry whose source holds `number`.
pub fn web(app: &str, number: Option<u64>) -> u64 {
    match number {
        None => hash(app),
        Some(v) => (hash(app) & 0xffff_ff00) | (v & 0xff),
    }
}

/// Applications whose [`DESKTOP`] value for the rows of 25 (Windows) no
/// Windows save holds: it is taken from macOS saves.
pub const OTHER_PLATFORM_25: [&str; 7] = [
    "SketchUp Client (Mac) 21.1.331",
    "SketchUp Client (Mac) 23.0.418",
    "SketchUp Client (Mac) 26.0.428",
    "SketchUp Client (Mac) 26.1.188",
    "SketchUp Client (Mac) 26.2.242",
    "SketchUp Client (MacQt) 27.0.267",
    "SketchUp Client (MacQt) 27.0.300",
];

/// Applications whose [`DESKTOP`] value for `{27.0.267}` (macOS) no macOS
/// save holds: it is taken from Windows saves.
pub const OTHER_PLATFORM_27: [&str; 10] = [
    "SketchUp Client (Mac) 22.0.101",
    "SketchUp Client (Windows) 25.0.571",
    "SketchUp Client (Windows) 25.0.575",
    "SketchUp Client (Windows) 25.0.634",
    "SketchUp Client (Windows) 25.0.660",
    "SketchUp Client (Windows) 26.1.185",
    "SketchUp Client (Windows) 26.1.189",
    "SketchUp Client (Windows) 26.2.243",
    "SketchUp Client (Windows) 27.0.264",
    "SketchUp Client (Windows) 27.0.267",
];

/// The number a desktop row of major release `major` (25 or 27) writes for
/// an entry whose source holds `number`. A carried number keeps its first
/// byte and takes the other seven from the value of its application, where
/// a save of the row's platform holds one; otherwise it stays as read. An
/// entry without a number takes the value of its application, or the hash.
pub fn desktop(app: &str, number: Option<u64>, major: u32) -> u64 {
    let value = DESKTOP
        .iter()
        .find(|r| r.0 == app)
        .map(|r| if major < 27 { r.1 } else { r.2 });
    let other: &[&str] = if major < 27 {
        &OTHER_PLATFORM_25
    } else {
        &OTHER_PLATFORM_27
    };
    match number {
        None => value.unwrap_or_else(|| hash(app)),
        Some(v) => value
            .filter(|_| !other.contains(&app))
            .map_or(v, |d| (d & !0xff) | (v & 0xff)),
    }
}

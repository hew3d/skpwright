//! SipHash-1-3 with a zero key, the hash of the fingerprints carried values
//! are kept by. The standard library's hasher gives the same numbers today
//! but does not promise them, and a JSON document stores these.

#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]

/// The hasher. What it gives depends on the bytes alone, not on how they
/// were cut into writes.
#[derive(Debug, Clone)]
pub(crate) struct Sip13 {
    v: [u64; 4],
    /// The bytes not yet mixed in, the first lowest.
    tail: u64,
    held: u32,
    length: u8,
}

impl Sip13 {
    pub(crate) fn new() -> Sip13 {
        Sip13 {
            v: [
                0x736f_6d65_7073_6575,
                0x646f_7261_6e64_6f6d,
                0x6c79_6765_6e65_7261,
                0x7465_6462_7974_6573,
            ],
            tail: 0,
            held: 0,
            length: 0,
        }
    }

    fn round(&mut self) {
        let [mut a, mut b, mut c, mut d] = self.v;
        a = a.wrapping_add(b);
        b = b.rotate_left(13) ^ a;
        a = a.rotate_left(32);
        c = c.wrapping_add(d);
        d = d.rotate_left(16) ^ c;
        a = a.wrapping_add(d);
        d = d.rotate_left(21) ^ a;
        c = c.wrapping_add(b);
        b = b.rotate_left(17) ^ c;
        c = c.rotate_left(32);
        self.v = [a, b, c, d];
    }

    fn mix(&mut self, word: u64) {
        let [_, _, _, d] = &mut self.v;
        *d ^= word;
        self.round();
        let [a, ..] = &mut self.v;
        *a ^= word;
    }

    pub(crate) fn write(&mut self, bytes: &[u8]) {
        let mut rest = bytes;
        while self.held != 0 {
            let Some((&b, after)) = rest.split_first() else {
                return;
            };
            self.byte(b);
            rest = after;
        }
        let (words, last) = rest.as_chunks::<8>();
        for word in words {
            self.mix(u64::from_le_bytes(*word));
        }
        let [count, ..] = words.len().to_le_bytes();
        self.length = self.length.wrapping_add(count.wrapping_mul(8));
        last.iter().for_each(|&b| self.byte(b));
    }

    fn byte(&mut self, b: u8) {
        self.length = self.length.wrapping_add(1);
        self.tail |= u64::from(b).wrapping_shl(self.held.wrapping_mul(8));
        self.held = self.held.wrapping_add(1);
        if self.held == 8 {
            self.mix(self.tail);
            (self.tail, self.held) = (0, 0);
        }
    }

    pub(crate) fn write_u32(&mut self, v: u32) {
        self.write(&v.to_le_bytes());
    }

    pub(crate) fn write_u64(&mut self, v: u64) {
        self.write(&v.to_le_bytes());
    }

    pub(crate) fn finish(&self) -> u64 {
        let mut end = self.clone();
        end.mix(self.tail | (u64::from(self.length) << 56));
        let [_, _, c, _] = &mut end.v;
        *c ^= 0xff;
        (0..3).for_each(|_| end.round());
        end.v.iter().fold(0, |all, v| all ^ v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::Hasher;

    #[test]
    fn it_gives_what_the_standard_hasher_gives() {
        let bytes: Vec<u8> = (0..600u32).map(|i| (i * 7 + 3) as u8).collect();
        for n in (0..40).chain([255, 256, 257, 600]) {
            for cut in [0, 1, 3, 8, 13] {
                let cut = cut.min(n);
                let mut ours = Sip13::new();
                ours.write(&bytes[..cut]);
                ours.write(&bytes[cut..n]);
                let mut std = std::hash::DefaultHasher::new();
                std.write(&bytes[..n]);
                assert_eq!(ours.finish(), std.finish(), "{n} {cut}");
            }
        }
        // The numbers, whatever the standard library does.
        assert_eq!(Sip13::new().finish(), 0xd1fb_a762_150c_532c);
    }
}

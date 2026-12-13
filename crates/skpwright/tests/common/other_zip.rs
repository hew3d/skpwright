//! A file's ZIP archive laid out again the way other writers lay one out,
//! around the compressed streams of a saved file. Nothing here comes from
//! the crate's own writer.

/// The fixed time of every entry: 13:25:54.
const TIME: u16 = 0x6B3B;
/// 4 March 2025.
const DATE: u16 = 0x5A64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// A writer that cannot seek: flag bit 3, a local header with no CRC
    /// and no sizes, and a data descriptor after each stream. An extended
    /// timestamp is the extra field.
    Streaming,
    /// A writer that seeks back to fill the local header: no descriptor,
    /// and a central directory with a Unix maker and file mode.
    Seeking,
    /// A writer that cannot seek and reserves ZIP64 sizes: flag bit 3, a
    /// ZIP64 local extra field, all-ones local sizes and a 24-byte data
    /// descriptor with 8-byte sizes. The central directory holds the plain
    /// 4-byte sizes.
    Zip64Streaming,
}

fn u16_at(d: &[u8], o: usize) -> u16 {
    u16::from_le_bytes(d[o..o + 2].try_into().unwrap())
}

fn u32_at(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(d[o..o + 4].try_into().unwrap())
}

fn put16(z: &mut Vec<u8>, v: &[u16]) {
    v.iter().for_each(|v| z.extend(v.to_le_bytes()));
}

fn put32(z: &mut Vec<u8>, v: &[u32]) {
    v.iter().for_each(|v| z.extend(v.to_le_bytes()));
}

/// `file`, a `.skp` whose archive has no comment, with the archive laid out
/// as `layout`: the same header, entries, order and compressed streams.
pub fn relaid(file: &[u8], layout: Layout) -> Vec<u8> {
    lay_out(file, layout, None)
}

/// `relaid`, with the entry `name` stored (method 0) as `content`, the
/// decoded content of its stream.
pub fn relaid_storing(file: &[u8], layout: Layout, name: &str, content: &[u8]) -> Vec<u8> {
    lay_out(file, layout, Some((name, content)))
}

fn lay_out(file: &[u8], layout: Layout, stored: Option<(&str, &[u8])>) -> Vec<u8> {
    let start = file.windows(4).position(|w| w == b"PK\x03\x04").unwrap();
    let zip = &file[start..];
    let end = zip.len() - 22;
    assert_eq!(u32_at(zip, end), 0x0605_4b50, "no comment");
    let count = u16_at(zip, end + 10);
    let mut at = u32_at(zip, end + 16) as usize;

    let zip64 = layout == Layout::Zip64Streaming;
    let streaming = layout == Layout::Streaming || zip64;
    let flags: u16 = if streaming { 0x0808 } else { 0 };
    let extra: &[u8] = if layout == Layout::Streaming {
        &[0x55, 0x54, 5, 0, 1, 0x00, 0x5E, 0xC6, 0x67]
    } else {
        &[]
    };
    // The header ID, the length and two 8-byte sizes left at zero.
    let mut local_extra = extra.to_vec();
    if zip64 {
        local_extra = [&[1, 0, 16, 0][..], &[0; 16]].concat();
    }
    let needed: u16 = if zip64 { 45 } else { 20 };
    let mut found_stored = false;
    let (made_by, mode): (u16, u32) = if streaming {
        (20, 0)
    } else {
        (0x0314, 0o100_600 << 16)
    };

    let (mut body, mut directory) = (Vec::new(), Vec::new());
    for _ in 0..count {
        let mut method = u16_at(zip, at + 10);
        let mut sums = [
            u32_at(zip, at + 16),
            u32_at(zip, at + 20),
            u32_at(zip, at + 24),
        ];
        let lengths = [28, 30, 32].map(|o| u16_at(zip, at + o) as usize);
        let name = &zip[at + 46..at + 46 + lengths[0]];
        let local = u32_at(zip, at + 42) as usize;
        let data = local + 30 + u16_at(zip, local + 26) as usize + u16_at(zip, local + 28) as usize;
        let mut stream = &zip[data..data + sums[1] as usize];
        if let Some((_, content)) = stored.filter(|(n, _)| n.as_bytes() == name) {
            assert_eq!(content.len(), sums[2] as usize, "the decoded content");
            (method, stream, sums[1]) = (0, content, sums[2]);
            found_stored = true;
        }
        at += 46 + lengths.iter().sum::<usize>();

        let offset = body.len() as u32;
        let lens = [name.len() as u16, extra.len() as u16];
        put32(&mut body, &[0x0403_4b50]);
        put16(&mut body, &[needed, flags, method, TIME, DATE]);
        let local_sums = match (streaming, zip64) {
            (_, true) => [0, u32::MAX, u32::MAX],
            (true, false) => [0; 3],
            (false, false) => sums,
        };
        put32(&mut body, &local_sums);
        put16(&mut body, &[lens[0], local_extra.len() as u16]);
        body.extend([name, &local_extra, stream].concat());
        if zip64 {
            put32(&mut body, &[0x0807_4b50, sums[0]]);
            put32(&mut body, &[sums[1], 0, sums[2], 0]);
        } else if streaming {
            put32(&mut body, &[0x0807_4b50]);
            put32(&mut body, &sums);
        }

        put32(&mut directory, &[0x0201_4b50]);
        put16(
            &mut directory,
            &[made_by, needed, flags, method, TIME, DATE],
        );
        put32(&mut directory, &sums);
        put16(&mut directory, &[lens[0], lens[1], 0, 0, 0]);
        put32(&mut directory, &[mode, offset]);
        directory.extend([name, extra].concat());
    }

    assert_eq!(found_stored, stored.is_some(), "the entry to store");
    let mut out = file[..start].to_vec();
    let offset = body.len() as u32;
    let size = directory.len() as u32;
    out.extend(body);
    out.extend(directory);
    put32(&mut out, &[0x0605_4b50]);
    put16(&mut out, &[0, 0, count, count]);
    put32(&mut out, &[size, offset]);
    put16(&mut out, &[0]);
    out
}

/// `file`, a `relaid` archive, with `comment` as its end-of-central-directory
/// comment. The record already ends the file with a zero comment length.
pub fn with_comment(file: &[u8], comment: &[u8]) -> Vec<u8> {
    let mut out = file.to_vec();
    let n = out.len();
    out[n - 2..].copy_from_slice(&(comment.len() as u16).to_le_bytes());
    out.extend(comment);
    out
}

/// `file`, a `relaid` archive, with its local entries stored in the reverse
/// of the central directory's order. Each local offset is rewritten; the
/// directory and the end record keep their places.
pub fn locals_reversed(file: &[u8]) -> Vec<u8> {
    let start = file.windows(4).position(|w| w == b"PK\x03\x04").unwrap();
    let mut zip = file[start..].to_vec();
    let end = zip.len() - 22;
    let count = u16_at(&zip, end + 10) as usize;
    let cd = u32_at(&zip, end + 16) as usize;

    // (local header offset, local record length, central record offset)
    let mut spans = Vec::new();
    let mut at = cd;
    for _ in 0..count {
        let local = u32_at(&zip, at + 42) as usize;
        let compressed = u32_at(&zip, at + 20) as usize;
        let local_extra = u16_at(&zip, local + 28) as usize;
        let len = 30 + u16_at(&zip, local + 26) as usize + local_extra + compressed;
        spans.push((local, len, at));
        at += 46
            + [28, 30, 32]
                .map(|o| u16_at(&zip, at + o) as usize)
                .iter()
                .sum::<usize>();
    }

    let mut body = Vec::new();
    for &(local, len, record) in spans.iter().rev() {
        let offset = body.len() as u32;
        body.extend(&zip[local..local + len]);
        zip[record + 42..record + 46].copy_from_slice(&offset.to_le_bytes());
    }
    assert_eq!(
        body.len(),
        cd,
        "the local records fill the archive up to its directory"
    );
    zip[..cd].copy_from_slice(&body);

    let mut out = file[..start].to_vec();
    out.extend(zip);
    out
}

/// `file`, a `relaid` archive with data descriptors, with the CRC-32 in the
/// first entry's descriptor changed, so that it disagrees with the central
/// directory and with the content.
pub fn with_wrong_descriptor(file: &[u8]) -> Vec<u8> {
    let start = file.windows(4).position(|w| w == b"PK\x03\x04").unwrap();
    let zip = &file[start..];
    let cd = u32_at(zip, zip.len() - 6) as usize;
    let local = u32_at(zip, cd + 42) as usize;
    let data = local + 30 + u16_at(zip, local + 26) as usize + u16_at(zip, local + 28) as usize;
    let at = start + data + u32_at(zip, cd + 20) as usize;
    assert_eq!(u32_at(file, at), 0x0807_4b50, "a descriptor");
    let mut out = file.to_vec();
    out[at + 4] ^= 0xFF;
    out
}

/// An entry of an archive as its bytes hold it.
#[derive(Debug, PartialEq, Eq)]
pub struct Stored {
    pub name: String,
    /// The local file header, name and extra field included.
    pub local: Vec<u8>,
    /// The compressed stream.
    pub stream: Vec<u8>,
    /// What lies between the stream and the next local header or the
    /// central directory: the data descriptor.
    pub after: Vec<u8>,
    /// The central-directory record, its local-header offset zeroed.
    pub central: Vec<u8>,
}

/// The entries of `file`'s archive in the central directory's order. Panics
/// unless the local records fill the archive up to the directory, the two
/// headers of an entry agree on its flags, and a descriptor of a known
/// length follows exactly the streams whose flags announce one.
pub fn entries(file: &[u8]) -> Vec<Stored> {
    let start = file.windows(4).position(|w| w == b"PK\x03\x04").unwrap();
    let zip = &file[start..];
    let end = (0..=zip.len() - 22)
        .rev()
        .find(|&o| u32_at(zip, o) == 0x0605_4b50)
        .expect("an end record");
    let cd = u32_at(zip, end + 16) as usize;
    let mut at = cd;
    let mut records = Vec::new();
    for _ in 0..u16_at(zip, end + 10) {
        assert_eq!(u32_at(zip, at), 0x0201_4b50, "central record at {at:#x}");
        let len = 46
            + [28, 30, 32]
                .map(|o| u16_at(zip, at + o) as usize)
                .iter()
                .sum::<usize>();
        records.push((u32_at(zip, at + 42) as usize, at, len));
        at += len;
    }
    assert_eq!(at, end, "the directory ends at the end record");
    let mut offsets: Vec<usize> = records.iter().map(|r| r.0).collect();
    offsets.sort_unstable();
    assert_eq!(offsets.first(), Some(&0), "the first local header");
    records
        .into_iter()
        .map(|(local, at, len)| {
            assert_eq!(
                u32_at(zip, local),
                0x0403_4b50,
                "local header at {local:#x}"
            );
            let name_len = u16_at(zip, local + 26) as usize;
            let name = String::from_utf8(zip[local + 30..local + 30 + name_len].to_vec()).unwrap();
            let data = local + 30 + name_len + u16_at(zip, local + 28) as usize;
            let stream_end = data + u32_at(zip, at + 20) as usize;
            let next = offsets.iter().find(|&&o| o > local).copied().unwrap_or(cd);
            let flags = u16_at(zip, local + 6);
            assert_eq!(flags, u16_at(zip, at + 8), "{name}: flags");
            let gap = next.checked_sub(stream_end).expect("the stream fits");
            if flags & 8 == 0 {
                assert_eq!(gap, 0, "{name}: bytes after the stream");
            } else {
                assert!(
                    [12, 16, 20, 24].contains(&gap),
                    "{name}: flags announce a descriptor, {gap} bytes follow"
                );
            }
            let mut central = zip[at..at + len].to_vec();
            central[42..46].fill(0);
            Stored {
                name,
                local: zip[local..data].to_vec(),
                stream: zip[data..stream_end].to_vec(),
                after: zip[stream_end..next].to_vec(),
                central,
            }
        })
        .collect()
}

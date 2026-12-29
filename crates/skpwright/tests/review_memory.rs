//! What opening a small hostile file may hold in memory. The measure is the
//! most bytes live at once above what was live before, counted in the
//! allocator; the tests take a lock, so that one measures at a time.

#![cfg(feature = "unstable")]

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use common::corpus_bytes;
use skpwright::unstable::census::leaves;
use skpwright::unstable::raw::RawModel;
use skpwright::unstable::{ArchiveDocument, Body, Record};
use skpwright::{Model, Watermark};

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static ONE: Mutex<()> = Mutex::new(());

struct Counting;

fn grew(by: usize) {
    let now = LIVE.fetch_add(by, Ordering::Relaxed) + by;
    PEAK.fetch_max(now, Ordering::Relaxed);
}

// SAFETY: every call goes to the system allocator as it was made.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        grew(layout.size());
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        System.dealloc(ptr, layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if new_size >= layout.size() {
            grew(new_size - layout.size());
        } else {
            LIVE.fetch_sub(layout.size() - new_size, Ordering::Relaxed);
        }
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn peak(f: impl FnOnce()) -> usize {
    let before = LIVE.load(Ordering::Relaxed);
    PEAK.store(before, Ordering::Relaxed);
    f();
    PEAK.load(Ordering::Relaxed).saturating_sub(before)
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

const IMAGE: usize = 4 << 20;

// ---------------------------------------------------- F2: watermark records

/// The entry of the first string record of `tag` below `r`.
fn text_below(r: &Record, tag: u16) -> Option<String> {
    let Body::Kids(kids) = &r.body else {
        return None;
    };
    kids.iter().find_map(|k| match &k.body {
        Body::Leaf(b) if k.tag == tag && !b.is_empty() => String::from_utf8(b.clone()).ok(),
        _ => text_below(k, tag),
    })
}

/// A file with a watermark whose image is 4 MiB, its record `copies` times.
fn watermarked(copies: usize) -> Vec<u8> {
    let source = corpus_bytes("2021/tool_holder_4.skp");
    let mut doc = ArchiveDocument::open(&source).expect("opens");
    let mut top = doc.tree().expect("the record tree");
    let list = top
        .path_mut(&[0x0203, 0x2CEC, 0x2CED])
        .expect("the watermarks");
    let records = list.children_mut().expect("a list");
    let record = records
        .iter()
        .find(|r| r.tag == 0x2EE0)
        .expect("a watermark")
        .clone();
    let path = text_below(&record, 0x232A)
        .or_else(|| text_below(&record, 0x232D))
        .expect("its image");
    records.extend(std::iter::repeat_n(record, copies - 1));
    doc.set_tree(&top);
    let mut image = doc.entry(&path).expect("the image entry").to_vec();
    image.resize(IMAGE, 0);
    doc.set_entry(&path, image);
    doc.write().expect("written")
}

#[test]
fn repeated_watermark_records_do_not_repeat_the_image() {
    let _one = lock();
    let (one, many) = (watermarked(1), watermarked(48));
    let open = |file: &[u8]| peak(|| drop(Model::parse(file).expect("reads")));
    let (a, b) = (open(&one), open(&many));
    assert!(
        b < a + 8 * IMAGE,
        "47 further records of {} bytes of file hold {} more bytes",
        many.len() - one.len(),
        b - a
    );
}

// ------------------------------------- repeated watermarks of a style document

/// `xml` with its watermark that names an image `copies` times, and the
/// list's count to match.
fn repeat_screenimage(xml: &str, copies: usize) -> String {
    let image = xml.find(":image id=").expect("an image");
    let at = xml[..image].rfind(":screenimage ").expect("its watermark");
    let start = xml[..at].rfind('<').expect("its start");
    let close = ":screenimage>";
    let end = image + xml[image..].find(close).expect("its end") + close.len();
    let element = &xml[start..end];
    let mut out = xml[..start].to_string();
    out.extend(std::iter::repeat_n(element, copies));
    out.push_str(&xml[end..]);
    out.replace(
        "wmlist count=\"2\"",
        &format!("wmlist count=\"{}\"", copies + 1),
    )
}

/// A file whose style documents name a 4 MiB watermark image, each by one
/// `<screenimage>` element repeated `copies` times.
fn repeated_screenimages(copies: usize) -> Vec<u8> {
    let source = corpus_bytes("2021/tool_holder_4.skp");
    let mut doc = ArchiveDocument::open(&source).expect("opens");
    let styles: Vec<String> = (doc.entry_names().into_iter())
        .filter(|n| n.starts_with("styles/") && n.ends_with("/style.xml"))
        .map(str::to_string)
        .collect();
    assert!(!styles.is_empty(), "premise");
    for name in styles {
        let xml = String::from_utf8(doc.entry(&name).expect("a style").to_vec()).expect("UTF-8");
        doc.set_entry(&name, repeat_screenimage(&xml, copies).into_bytes());
    }
    let path = "watermarks/SketchUp.png";
    let mut image = doc.entry(path).expect("the image entry").to_vec();
    image.resize(IMAGE, 0);
    doc.set_entry(path, image);
    doc.write().expect("written")
}

/// The different watermarks of the view and of each style, in order.
fn watermarks_read(file: &[u8]) -> Vec<Vec<Watermark>> {
    let raw = RawModel::parse(file).expect("reads");
    std::iter::once(&raw.watermarks)
        .chain(raw.styles.iter().map(|s| &s.watermarks))
        .map(|list| {
            let mut distinct: Vec<Watermark> = Vec::new();
            for w in list {
                if !distinct.contains(w) {
                    distinct.push(w.clone());
                }
            }
            distinct
        })
        .collect()
}

#[test]
fn repeated_screenimage_elements_do_not_repeat_the_image() {
    let _one = lock();
    let (one, many) = (repeated_screenimages(1), repeated_screenimages(48));
    let read = watermarks_read(&one);
    assert!(
        read[0]
            .iter()
            .any(|w| w.image_bytes.as_ref().map(Vec::len) == Some(IMAGE)),
        "premise"
    );
    assert!(watermarks_read(&many) == read, "the watermarks differ");
    let open = |file: &[u8]| peak(|| drop(Model::parse(file).expect("reads")));
    let (a, b) = (open(&one), open(&many));
    assert!(
        b < a + 8 * IMAGE,
        "47 further elements of {} bytes of file hold {} more bytes",
        many.len().saturating_sub(one.len()),
        b - a
    );
}

// ------------------------------------------------ F3: uncatalogued entries

fn u16_at(d: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([d[o], d[o + 1]])
}

fn u32_at(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(d[o..o + 4].try_into().unwrap())
}

/// A file with one uncatalogued entry of 4 MiB of zeros, listed `names`
/// times in the central directory, each time over the same stored bytes.
fn aliased(names: usize) -> Vec<u8> {
    let mut doc = ArchiveDocument::open(&corpus_bytes("2026/box.skp")).expect("opens");
    doc.set_entry("plugin/b00.bin", vec![0; IMAGE]);
    let mut file = doc.write().expect("written");
    let end = file.len() - 22;
    assert_eq!(u32_at(&file, end), 0x0605_4b50, "no comment");
    let count = u16_at(&file, end + 10);
    let size = u32_at(&file, end + 12);
    let at = file
        .windows(14)
        .rposition(|w| w == b"plugin/b00.bin")
        .expect("the name")
        - 46;
    assert_eq!(u32_at(&file, at), 0x0201_4b50, "a directory record");
    let len = 46 + 14 + usize::from(u16_at(&file, at + 30)) + usize::from(u16_at(&file, at + 32));
    let record = file[at..at + len].to_vec();
    let tail = file.split_off(end);
    for i in 1..names {
        let mut alias = record.clone();
        alias[46..60].copy_from_slice(format!("plugin/b{i:02}.bin").as_bytes());
        file.extend(alias);
    }
    let count = count + names as u16 - 1;
    let size = size + ((names - 1) * len) as u32;
    let at = file.len();
    file.extend(tail);
    file[at + 8..at + 10].copy_from_slice(&count.to_le_bytes());
    file[at + 10..at + 12].copy_from_slice(&count.to_le_bytes());
    file[at + 12..at + 16].copy_from_slice(&size.to_le_bytes());
    file
}

#[test]
fn entries_over_the_same_bytes_do_not_multiply_the_memory() {
    let _one = lock();
    let (one, many) = (aliased(1), aliased(64));
    let open = |file: &[u8]| peak(|| drop(Model::parse(file).expect("reads")));
    let (a, b) = (open(&one), open(&many));
    assert!(
        b < a + 16 * IMAGE,
        "63 further names of {} bytes of file hold {} more bytes",
        many.len() - one.len(),
        b - a
    );
}

// ------------------------------------------------- F4: nested records

#[test]
fn the_census_of_nested_matched_photos_holds_memory_in_proportion() {
    let _one = lock();
    const DEPTH: usize = 3_000;
    let source = corpus_bytes("2026/box.skp");
    let mut doc = ArchiveDocument::open(&source).expect("opens");
    let mut top = doc.tree().expect("the record tree");
    let mut inner = Vec::with_capacity(6 * DEPTH);
    for k in 0..DEPTH {
        inner.extend(0x0201u16.to_le_bytes());
        inner.extend((6 * (DEPTH - 1 - k) as u32).to_le_bytes());
    }
    top.children_mut()
        .expect("a container")
        .push(Record::leaf(0x0201, inner));
    doc.set_tree(&top);
    let file = doc.write().expect("written");
    // A stack wide enough that the walk finishes either way.
    let (a, b) = std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || {
            let walk = |f: &[u8]| peak(|| drop(leaves(f)));
            (walk(&source), walk(&file))
        })
        .expect("a thread")
        .join()
        .expect("returns");
    let added = 6 * DEPTH;
    assert!(
        b < a + 200 * added,
        "{added} bytes of records hold {} more bytes",
        b - a
    );
}

// ------------------------------------- a layer many definitions name

#[path = "hostile/generate.rs"]
mod gen;

/// The measure is of a run whose cost, were each definition to hold a copy
/// of the layer, would be 1 GB.
#[test]
fn a_layer_many_definitions_name_is_held_once() {
    let _one = lock();
    let file = gen::shared_layer(1_000, 500_000);
    let most = peak(|| {
        let m = Model::parse(&file).expect("reads");
        assert_eq!(m.definitions().count(), 1_001);
        drop(m.clone());
    });
    assert!(most < 32 << 20, "{most} bytes for {}", file.len());
}

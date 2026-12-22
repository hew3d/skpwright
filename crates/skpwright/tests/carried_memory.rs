//! What reading and writing carried values costs. A value record of an
//! undecoded type is kept by its dictionary and key (§16.8); the cost of
//! keeping it must not grow with the length of the dictionary's name.
//!
//! The cost is counted in bytes asked of the allocator, over a file with
//! such records less the same file without them, so the measure is the
//! same on every run. One test only: the counter is the process's.

mod common;
mod written;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use common::model;
use skpwright::unstable::raw::{Attributes, RawModel as Model};
use skpwright::unstable::Record;
use skpwright::{Dictionary, Owner, Release, Value};
use written::*;

static ASKED: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: every call goes to the system allocator as it was made.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ASKED.fetch_add(layout.size(), Ordering::Relaxed);
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ASKED.fetch_add(new_size.saturating_sub(layout.size()), Ordering::Relaxed);
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn asked<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = ASKED.load(Ordering::Relaxed);
    let out = f();
    (out, ASKED.load(Ordering::Relaxed) - before)
}

const ENTRIES: usize = 500;
const NAME_LEN: usize = 1 << 20;

fn replace_nils(r: &mut Record, filled: &mut usize) {
    if r.tag == 0x36B5 && r.children_mut().is_some_and(|k| k.len() == 2 * ENTRIES) {
        for k in r.children_mut().unwrap() {
            if k.tag == 0x38A4 {
                let time = Record::leaf(0x38AC, 1_700_000_000u32.to_le_bytes().to_vec());
                *k = Record::kids(0x38A4, vec![time]);
                *filled += 1;
            }
        }
        return;
    }
    if let Some(children) = r.children_mut() {
        children.iter_mut().for_each(|k| replace_nils(k, filled));
    }
}

/// `2026/box.skp` with a model dictionary of a long name and many nil
/// entries, and the same file with each of them a time.
fn files() -> (Vec<u8>, Vec<u8>) {
    let mut m = model("2026/box.skp");
    let dictionary = Dictionary {
        name: "n".repeat(NAME_LEN),
        entries: (0..ENTRIES)
            .map(|i| (format!("k{i}"), Value::Nil))
            .collect(),
        flag: 0,
        children: Vec::new(),
    };
    match m.dictionaries.iter_mut().find(|a| a.owner == Owner::Model) {
        Some(a) => a.dictionaries.push(dictionary),
        None => m.dictionaries.push(Attributes {
            owner: Owner::Model,
            dictionaries: vec![dictionary],
        }),
    }
    let plain = write(&m, Release::R2027).0;
    let mut d = doc(&plain);
    let mut tree = d.tree().expect("model.dat");
    let mut filled = 0;
    replace_nils(&mut tree, &mut filled);
    assert_eq!(filled, ENTRIES);
    d.set_tree(&tree);
    (plain, d.write().unwrap())
}

fn times(bytes: &[u8]) -> usize {
    all_below(&root(bytes), 0x38AC).len()
}

#[test]
fn carried_values_do_not_cost_entries_times_name_length() {
    let (plain, timed) = files();
    let parse = |f: &[u8]| Model::parse(f).unwrap();
    let (a, read_plain) = asked(|| parse(&plain));
    let (b, read_timed) = asked(|| parse(&timed));
    let (out_plain, write_plain) = asked(|| write(&a, Release::R2027).0);
    let (out_timed, write_timed) = asked(|| write(&b, Release::R2027).0);
    // The values are written all the same.
    assert_eq!(times(&out_plain), 0);
    assert_eq!(times(&out_timed), ENTRIES);

    // Far above what 500 four-byte records and their keys need, far below
    // one copy of the name for each.
    let bound = 32 * NAME_LEN;
    let read = read_timed.saturating_sub(read_plain);
    let written = write_timed.saturating_sub(write_plain);
    assert!(
        read < bound && written < bound,
        "the records ask for {read} bytes more on read and {written} on write"
    );
}

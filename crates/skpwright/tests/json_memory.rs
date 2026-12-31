//! What a load of JSON allocates, counted by this binary's own allocator:
//! no more than the memory limit (ruling C4, design "After robustness",
//! duty 1), and no copy per row of what the rows share.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use skpwright::{ErrorKind, Model, ReadOptions};

/// A document of schema 1 with these members.
fn doc(members: &str) -> String {
    format!(r#"{{"skpwright":{{"schema":1}},{members}}}"#)
}

struct Counting;

/// Bytes held now, the most held at once and all bytes asked for, of one
/// thread.
#[derive(Clone, Copy)]
struct Count {
    held: i64,
    peak: i64,
    total: i64,
}

const NONE: Count = Count {
    held: 0,
    peak: 0,
    total: 0,
};

thread_local! {
    static COUNT: Cell<Count> = const { Cell::new(NONE) };
}

fn count(by: i64) {
    // A thread that ends frees after its count is gone.
    let _ = COUNT.try_with(|c| {
        let mut now = c.get();
        now.held += by;
        now.peak = now.peak.max(now.held);
        now.total += by.max(0);
        c.set(now);
    });
}

// SAFETY: every call goes to the system allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as i64);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        count(-(layout.size() as i64));
        unsafe { System.dealloc(at, layout) }
    }
    // `realloc` stays the default: a new block, a copy, and the old one
    // freed, which is the most a growth holds.
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The most bytes `f` held at once, and all it asked for.
fn counted<T>(f: impl FnOnce() -> T) -> (T, i64, i64) {
    COUNT.with(|c| c.set(NONE));
    let out = f();
    let now = COUNT.with(Cell::get);
    (out, now.peak, now.total)
}

fn repeated(item: &str, n: usize) -> String {
    vec![item; n].join(",")
}

fn numbered(n: usize, item: impl Fn(usize) -> String) -> String {
    (0..n).map(item).collect::<Vec<_>>().join(",")
}

/// Whether a document loads or not, and whatever it is made of, the load
/// holds no more than the limit it was given.
#[test]
fn a_load_holds_no_more_than_its_memory_limit() {
    const N: usize = 60_000;
    let placement = r#""definitions":[{"id":"d","name":"D","kind":"component"}],
        "geometry":[{"within":"root","instances":[
            {"id":"i","definition":"d","transform":[1,0,0,0,1,0,0,0,1,0,0,0,1]}]}]"#;
    let keys = |n: usize| numbered(n, |k| format!(r#""k{k}":0"#));
    let shapes = [
        (
            "objects of one key",
            doc(&format!(
                r#""instance_rows":[{}]"#,
                repeated(r#"{"a":0}"#, N)
            )),
        ),
        (
            "objects of twelve keys",
            doc(&format!(
                r#""instance_rows":[{}]"#,
                repeated(&format!("{{{}}}", keys(12)), N / 12)
            )),
        ),
        (
            "an object of many keys",
            doc(&format!(r#""instance_rows":[{{{}}}]"#, keys(N))),
        ),
        (
            "arrays of one value",
            doc(&format!(r#""instance_rows":[{}]"#, repeated("[0]", N))),
        ),
        (
            "arrays of five values",
            doc(&format!(
                r#""instance_rows":[{}]"#,
                repeated("[0,0,0,0,0]", N / 5)
            )),
        ),
        (
            "an array of many values",
            doc(&format!(r#""instance_rows":[{}]"#, repeated("0", N))),
        ),
        (
            "empty objects",
            doc(&format!(r#""instance_rows":[{}]"#, repeated("{}", N))),
        ),
        (
            "short strings",
            doc(&format!(r#""instance_rows":[{}]"#, repeated(r#""a""#, N))),
        ),
        (
            "one long escaped string",
            doc(&format!(r#""instance_rows":["{}"]"#, r"\n".repeat(N * 40))),
        ),
        (
            "a document cut in an array",
            format!(r#"{{"materials":[{}"#, repeated("0", N)),
        ),
        (
            "a document cut in an object",
            format!(r#"{{"materials":{{{}"#, keys(N)),
        ),
        (
            "materials",
            doc(&format!(
                r#""materials":[{}]"#,
                numbered(N, |k| format!(
                    r#"{{"id":"m{k}","name":"","color":{{"r":1,"g":2,"b":3,"a":255}}}}"#
                ))
            )),
        ),
        (
            "scenes",
            doc(&format!(
                r#""scenes":[{}]"#,
                numbered(N / 4, |k| format!(r#"{{"id":"s{k}","name":""}}"#))
            )),
        ),
        (
            "styles",
            doc(&format!(
                r#""styles":[{}]"#,
                numbered(N / 4, |k| format!(r#"{{"id":"s{k}","name":""}}"#))
            )),
        ),
        (
            "definitions",
            doc(&format!(
                r#""definitions":[{}]"#,
                numbered(N / 4, |k| format!(
                    r#"{{"id":"d{k}","name":"","kind":"component"}}"#
                ))
            )),
        ),
        (
            "vertices",
            doc(&format!(
                r#""geometry":[{{"within":"root","vertices":[{}]}}]"#,
                numbered(N, |k| format!(r#"{{"id":"v{k}","point":[0,0,0]}}"#))
            )),
        ),
        (
            "geometry elements",
            doc(&format!(
                r#""geometry":[{}]"#,
                repeated(r#"{"within":"root"}"#, N)
            )),
        ),
        (
            "rows of one placement",
            doc(&format!(
                r#"{placement},"instance_rows":[{}]"#,
                repeated(r#""i""#, N)
            )),
        ),
        (
            "owners",
            doc(&format!(
                r#""attributes":[{}]"#,
                repeated(r#"{"owner":"model","dictionaries":[]}"#, N)
            )),
        ),
        (
            "dictionaries",
            doc(&format!(
                r#""attributes":[{{"owner":"model","dictionaries":[{}]}}]"#,
                repeated(r#"{"name":""}"#, N)
            )),
        ),
    ];
    let mut over = Vec::new();
    for (what, text) in &shapes {
        // The least limit, to a sixteenth, that stops no part of the load.
        let mut limit = 1u64 << 16;
        loop {
            let options = ReadOptions::new().memory(limit);
            let (out, peak, _) = counted(|| Model::from_json_with(text, &options).map(drop));
            if peak as u64 > limit + (64 << 10) {
                over.push(format!(
                    "{what}: {peak} bytes held under a limit of {limit}"
                ));
                break;
            }
            match out {
                Err(e) if e.kind() == ErrorKind::Limit => limit += limit / 16,
                _ => break,
            }
        }
    }
    assert!(over.is_empty(), "{}", over.join("\n"));
}

/// The document of the review: rows that give their own definition, beside a
/// link to a definition of a long name.
fn rows_beside_a_long_name(rows: usize, name: usize) -> String {
    let row = r#"{"definition_ref":"d","transform":[1,0,0,0,1,0,0,0,1,0,0,0,1],"definition":null}"#;
    doc(&format!(
        r#""definitions":[{{"id":"d","name":"{}","kind":"component"}}],"instance_rows":[{}]"#,
        "n".repeat(name),
        repeated(row, rows)
    ))
}

#[test]
fn a_row_with_its_own_definition_copies_no_name() {
    const ROWS: usize = 2_000;
    const NAME: usize = 500_000;
    let text = rows_beside_a_long_name(ROWS, NAME);
    let (loaded, _, total) = counted(|| Model::from_json(&text).expect("a model"));
    let bound = 60 * text.len() as i64;
    assert!(
        total < bound,
        "the load asked for {total} bytes, over {bound}"
    );
    let (json, _, total) = counted(|| loaded.model.to_json());
    assert!(json.contains(r#""definition":null"#));
    assert!(
        total < bound,
        "the write asked for {total} bytes, over {bound}"
    );
}

/// The same for the rows that are compared with their placements.
#[test]
fn a_placement_is_compared_with_its_row_without_copies() {
    const ROWS: usize = 2_000;
    const NAME: usize = 500_000;
    let transform = "[1,0,0,0,1,0,0,0,1,0,0,0,1]";
    let placed = numbered(ROWS, |k| {
        format!(
            r#"{{"id":"i{k}","persistent_id":{},"definition":"d","transform":{transform}}}"#,
            k + 1
        )
    });
    let rows = numbered(ROWS, |k| {
        format!(
            r#"{{"persistent_id":{},"definition_ref":"d","transform":{transform},"definition":null}}"#,
            k + 1
        )
    });
    let text = doc(&format!(
        r#""definitions":[{{"id":"d","name":"{}","kind":"component"}}],
           "geometry":[{{"within":"root","instances":[{placed}]}}],"instance_rows":[{rows}]"#,
        "n".repeat(NAME),
    ));
    let m = Model::from_json(&text).expect("a model").model;
    let (_, _, total) = counted(|| m.to_json());
    let bound = 60 * text.len() as i64;
    assert!(
        total < bound,
        "the write asked for {total} bytes, over {bound}"
    );
}

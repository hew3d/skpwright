//! `from_json_with` under limits (design "After robustness", duty 1): the
//! reader charges a unit of work per byte and per value and the memory of
//! what it grows, and a spent budget is a limit, never damage.

mod json_support;

use json_support::corpus_bytes;
use skpwright::{ErrorKind, Model, ReadOptions};

fn unlimited() -> ReadOptions {
    ReadOptions::new().work(u64::MAX).memory(u64::MAX)
}

fn json_of(file: &str) -> String {
    Model::parse(&corpus_bytes(file)).unwrap().to_json()
}

fn limit(text: &str, options: &ReadOptions) -> String {
    let e = Model::from_json_with(text, options)
        .map(drop)
        .expect_err("over the limit");
    assert_eq!(e.kind(), ErrorKind::Limit, "{e}");
    e.to_string()
}

#[test]
fn a_limit_of_zero_is_a_limit_and_u64_max_is_none() {
    let text = json_of("2017/box.skp");
    assert!(limit(&text, &ReadOptions::new().work(0)).contains("work limit of 0"));
    assert!(limit(&text, &ReadOptions::new().memory(0)).contains("memory limit of 0"));
    for options in [unlimited(), ReadOptions::new()] {
        let loaded = Model::from_json_with(&text, &options).unwrap();
        assert_eq!(loaded.model.limits(), &options);
        assert_eq!(loaded.notes, []);
    }
}

#[test]
fn every_byte_of_the_text_costs_work() {
    let text = json_of("2017/box.skp");
    let len = text.len() as u64;
    limit(&text, &unlimited().work(len - 1));
}

/// Every limit under the cost of a load is a limit; at the cost the model is
/// the whole one, its carried section restored.
fn the_budget_is_never_taken_for_damage(file: &str, of: fn(u64) -> ReadOptions) {
    let text = json_of(file);
    let whole = Model::from_json_with(&text, &unlimited()).unwrap();
    let ok = |n| Model::from_json_with(&text, &of(n)).is_ok();
    let (mut fails, mut loads) = (0_u64, 1_u64);
    while !ok(loads) {
        fails = loads;
        loads *= 2;
        assert!(loads < 1 << 40, "{file}: never loads");
    }
    while loads - fails > 1 {
        let mid = fails + (loads - fails) / 2;
        if ok(mid) {
            loads = mid;
        } else {
            fails = mid;
        }
    }
    let mut limits = vec![loads - 1, loads / 2];
    limits.extend((1..64).map(|k| loads / 64 * k));
    for n in limits.into_iter().filter(|&n| n < loads) {
        match Model::from_json_with(&text, &of(n)) {
            Ok(x) => panic!("{file}: a model at {n} of {loads}, notes {:?}", x.notes),
            Err(e) => assert_eq!(e.kind(), ErrorKind::Limit, "{file} {n}: {e}"),
        }
    }
    let at = Model::from_json_with(&text, &of(loads)).unwrap();
    assert_eq!(at.notes, []);
    assert_eq!(at.model.to_json(), whole.model.to_json());
}

#[test]
fn work_under_the_cost_is_a_limit() {
    for file in ["2017/box.skp", "2027/n-base.skp"] {
        the_budget_is_never_taken_for_damage(file, |n| unlimited().work(n));
    }
}

#[test]
fn memory_under_the_cost_is_a_limit() {
    for file in ["2017/box.skp", "2027/n-base.skp"] {
        the_budget_is_never_taken_for_damage(file, |n| unlimited().memory(n));
    }
}

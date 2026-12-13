//! JSON has no number that is infinite or not a number: `Model::to_json`
//! writes `null` for one.

mod common;

use common::model;

#[test]
fn a_number_that_is_not_finite_is_json_null() {
    let mut m = model("2017/text.skp");
    let odd = [f64::INFINITY, f64::NEG_INFINITY, f64::NAN];
    m.texts[0].anchor.point_m = odd;
    let json = m.to_json();
    let parsed: serde_json::Value =
        serde_json::from_str(&json).unwrap_or_else(|e| panic!("not JSON: {e}"));
    let anchor = &parsed["texts"][0]["anchor"]["point_m"];
    assert_eq!(anchor, &serde_json::json!([null, null, null]));
}

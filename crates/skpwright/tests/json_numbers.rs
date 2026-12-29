//! JSON has no number that is infinite or not a number: `Model::to_json`
//! writes `null` for one.

mod common;

use common::model;
use skpwright::unstable::raw::RawModel;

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

/// The first face of `to_json` that has UVs on its front.
fn textured_face(m: &RawModel) -> serde_json::Value {
    let parsed: serde_json::Value = serde_json::from_str(&m.to_json()).expect("JSON");
    parsed["geometry_runs"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|r| r["textured_faces"].as_array().into_iter().flatten())
        .find(|f| f["uv_front"].is_array())
        .expect("a textured face")
        .clone()
}

#[test]
fn a_ring_corner_without_a_vertex_is_a_null_uv_pair() {
    let mut m = model("2017/png-texture.skp");
    let before = textured_face(&m);
    let pid = before["pid"].as_u64().expect("a pid");
    let face = m
        .geometry
        .iter_mut()
        .flat_map(|r| &mut r.mesh.faces)
        .find(|f| u64::from(f.pid) == pid)
        .expect("the face");
    face.outer[0] = u32::MAX;
    let after = textured_face(&m);
    let mut expected = before["uv_front"].clone();
    expected[0] = serde_json::Value::Null;
    assert_eq!(after["uv_front"], expected);
}

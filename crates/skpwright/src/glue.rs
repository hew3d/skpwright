//! What the C, JavaScript and Python packages need and the public API does
//! not show: the parts of a handle, and the state of a value whose fields
//! are private. It is no part of the API and can change in any release.
//!
//! A value is given as the JSON text of its shape in the document that
//! [`Model::to_json`](crate::Model::to_json) writes.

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

use serde_json::Value;

use crate::handles::Container;
use crate::json_read::{Path, Reader};
use crate::json_refs::OtherAnchorJson;
use crate::json_shape::{read_members, Fields, Scalar};
use crate::json_tables::RenderingJson;
use crate::json_write::Writer;
use crate::{
    ClassificationId, CurveId, DefinitionId, DimensionId, EdgeId, Entities, EnvironmentId, Error,
    FaceId, FontId, GuideId, GuidePointId, HatchPatternId, ImageId, InstanceId, LayerFolderId,
    LayerId, Loaded, MaterialId, OtherAnchor, PolylineId, ProcedureId, RadialDimensionId,
    ReadOptions, RenderingOptions, SceneId, SectionPlaneId, SnapId, StyleId, TextId, VertexId,
    WatermarkId, WriteEnv,
};

/// The number of the container of a handle that is in the root, or that names
/// no container.
pub const ROOT: u32 = u32::MAX;

/// A handle as its numbers.
pub trait Parts: Sized {
    /// The definition's number, or [`ROOT`], and the handle's own.
    fn parts(self) -> (u32, u32);
    /// The handle of these numbers. A kind that names no container ignores
    /// the first.
    fn from_parts(within: u32, n: u32) -> Self;
}

macro_rules! model_wide {
    ($($type:ident),+ $(,)?) => {$(
        impl Parts for $type {
            fn parts(self) -> (u32, u32) {
                (ROOT, self.0)
            }
            fn from_parts(_: u32, n: u32) -> $type {
                $type(n)
            }
        }
    )+};
}

model_wide!(
    ClassificationId,
    DefinitionId,
    DimensionId,
    EnvironmentId,
    FontId,
    GuideId,
    HatchPatternId,
    ImageId,
    InstanceId,
    LayerFolderId,
    LayerId,
    MaterialId,
    ProcedureId,
    RadialDimensionId,
    SceneId,
    SnapId,
    StyleId,
    TextId,
    WatermarkId,
);

macro_rules! contained {
    ($($type:ident),+ $(,)?) => {$(
        impl Parts for $type {
            fn parts(self) -> (u32, u32) {
                let within = match self.within.entities() {
                    Entities::Root => ROOT,
                    Entities::Definition(d) => d.0,
                };
                (within, self.n)
            }
            fn from_parts(within: u32, n: u32) -> $type {
                let within = match within {
                    ROOT => Entities::Root,
                    d => Entities::Definition(DefinitionId(d)),
                };
                $type { within: Container::of(within), n }
            }
        }
    )+};
}

contained!(
    CurveId,
    EdgeId,
    FaceId,
    GuidePointId,
    PolylineId,
    SectionPlaneId,
    VertexId
);

/// The JSON value of `text`, for the reader of a part of it.
fn parsed(text: &str) -> Result<Value, Error> {
    serde_json::from_str(text).map_err(|e| Error::invalid_input(e.to_string()))
}

/// An anchor that is no other variant, as `{"type": "other", ...}`.
pub fn other_anchor_json(v: &OtherAnchor) -> String {
    let mut w = Writer::bare();
    w.open('{');
    w.key("type");
    w.string("other");
    OtherAnchorJson::write_members(&v.0, &mut w);
    w.close('}');
    w.out
}

/// The anchor [`other_anchor_json`] gave.
pub fn other_anchor_from_json(text: &str) -> Result<OtherAnchor, Error> {
    let mut out = OtherAnchorJson::blank();
    let budget = ReadOptions::new().budget();
    let reader = Reader::bare(&budget);
    let mut tag = |key: &str, _: &Value, _: &Path<'_>| Ok(key == "type");
    let x = parsed(text)?;
    read_members::<OtherAnchorJson>(&mut out, &x, &reader, &Path::Root, &mut tag)?;
    Ok(OtherAnchor(out))
}

/// The exact values behind the fog's distances, as the `stored` object of the
/// options; `None` without them.
pub fn rendering_options_stored(v: &RenderingOptions) -> Option<String> {
    let twins = [
        ("fog_start_m", v.fog_twins.start.held()),
        ("fog_end_m", v.fog_twins.end.held()),
    ];
    if twins.iter().all(|t| t.1.is_none()) {
        return None;
    }
    let mut w = Writer::bare();
    w.open('{');
    for (key, held) in twins {
        if held.is_some() {
            w.key(key);
            w.open('{');
            w.key("twin");
            held.put(&mut w);
            w.close('}');
        }
    }
    w.close('}');
    Some(w.out)
}

/// Give the options what [`rendering_options_stored`] gave.
pub fn set_rendering_options_stored(v: &mut RenderingOptions, text: &str) -> Result<(), Error> {
    let budget = ReadOptions::new().budget();
    let reader = Reader::bare(&budget);
    let x = parsed(text)?;
    for (key, x) in crate::json_shape::object(&x, &Path::Root)? {
        let at = &Path::Key(&Path::Root, key);
        if !RenderingJson::read_stored(v, key, x, &reader, at)? {
            return Err(at.unknown());
        }
    }
    Ok(())
}

/// Each label of the document a model was loaded from, and the text of the
/// handle made for it, by label.
pub fn labels(loaded: &Loaded) -> Vec<(&str, &str)> {
    loaded.labels()
}

/// The save time and the seed.
pub fn write_env_parts(env: &WriteEnv) -> (u32, u64) {
    env.parts()
}

/// Bytes as the base64 the document holds.
pub fn base64(bytes: &[u8]) -> String {
    crate::features::base64(bytes)
}

/// The bytes of such a text; `None` for a text that is none.
pub fn unbase64(text: &str) -> Option<Vec<u8>> {
    crate::features::unbase64(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handle_comes_back_from_its_parts() {
        for text in ["edge:root/12", "edge:4/3", "edge:0/0"] {
            let id: EdgeId = text.parse().unwrap();
            let (within, n) = id.parts();
            assert_eq!(EdgeId::from_parts(within, n), id);
            assert_eq!(within == ROOT, text.contains("root"));
        }
        let id: MaterialId = "material:7".parse().unwrap();
        assert_eq!(id.parts(), (ROOT, 7));
        assert_eq!(MaterialId::from_parts(0, 7), id);
    }

    #[test]
    fn an_other_anchor_comes_back_from_its_json() {
        let text = r#"{"type":"other","kind":3,"entity":5,"path":[6,7],"point":[1,2.5,0]}"#;
        let v = other_anchor_from_json(text).unwrap();
        let again = other_anchor_json(&v);
        assert_eq!(parsed(&again).unwrap(), parsed(text).unwrap());
        assert_eq!(other_anchor_from_json(&again).unwrap(), v);
        for refused in ["{", "[]", r#"{"kind":1,"zz":2}"#] {
            assert!(other_anchor_from_json(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn the_fog_keeps_its_exact_values() {
        let text = r#"{"fog_start_m":{"twin":[1.1,0.02794]},"fog_end_m":{"twin":[3,0.0762]}}"#;
        let mut v = RenderingOptions::default();
        assert_eq!(rendering_options_stored(&v), None);
        set_rendering_options_stored(&mut v, text).unwrap();
        let again = rendering_options_stored(&v).unwrap();
        assert_eq!(parsed(&again).unwrap(), parsed(text).unwrap());
        assert!(set_rendering_options_stored(&mut v, r#"{"zz":{}}"#).is_err());
    }
}

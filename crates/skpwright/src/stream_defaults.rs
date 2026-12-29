//! What the committed files of a stream release hold where the writer has
//! no value of the model to write.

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

use crate::constants::{self, StreamField as F};
use crate::stream_ar::S16;
use crate::stream_file::{Layer17, Pre, Ptr};
use crate::{Definition, DefinitionKind, RawModel, Release};

/// The third word of the root block: 1 in every file of releases 2018 to
/// 2020, 6 in the others.
pub(crate) fn third_root_word(release: Release) -> u32 {
    match release {
        Release::R2018 | Release::R2019 | Release::R2020 => 1,
        _ => 6,
    }
}

/// Whether the files of `release` hold the option set `PrintOptions`,
/// empty in every one of releases 2018 to 2020, and no earlier one (§10.5).
pub(crate) fn has_print_options(release: Release) -> bool {
    matches!(release, Release::R2018 | Release::R2019 | Release::R2020)
}

/// The option sets the writer gives a file of `release`, in order (§10.5).
pub(crate) fn option_set_names(release: Release) -> Vec<&'static str> {
    let print = has_print_options(release).then_some("PrintOptions");
    (["NamedOptions", "PageOptions"].into_iter())
        .chain(print)
        .chain(["SlideshowOptions", "UnitsOptions"])
        .collect()
}

/// The version of the option sets (§10.5).
pub(crate) fn option_sets_version(release: Release) -> u32 {
    if has_print_options(release) {
        3
    } else {
        2
    }
}

/// The classes the files of `release` declare with another number than
/// their version map lists (§3.3), and that number. Every committed file
/// of the release that holds such a class declares the same one.
pub(crate) fn declared_schemas(release: Release) -> &'static [(&'static str, u16)] {
    match release {
        Release::R3 => &[
            ("CArcCurve", 3),
            ("CComponentInstance", 5),
            ("CConstructionLine", 1),
            ("CCurve", 4),
            ("CDib", 3),
            ("CDimensionLinear", 6),
            ("CLayer", 2),
            ("CSkFont", 1),
            ("CThumbnail", 1),
            ("CViewPage", 12),
        ],
        Release::R4 | Release::R5 => &[
            ("CArcCurve", 3),
            ("CAttributeNamed", 1),
            ("CCamera", 5),
            ("CComponentInstance", 5),
            ("CDib", 3),
            ("CDimensionLinear", 6),
            ("CSkFont", 1),
            ("CViewPage", 12),
        ],
        Release::R6 => &[
            ("CArcCurve", 3),
            ("CAttributeNamed", 1),
            ("CBackgroundImage", 10),
            ("CComponentInstance", 5),
            ("CViewPage", 12),
        ],
        Release::R7 => &[
            ("CArcCurve", 3),
            ("CBackgroundImage", 10),
            ("CComponentInstance", 5),
            ("CViewPage", 12),
        ],
        Release::R8 | Release::R2013 => &[("CArcCurve", 3), ("CComponentInstance", 5)],
        Release::R2014 => &[("CArcCurve", 3)],
        Release::R2018 => &[("CLayer", 3), ("CSkpStyle", 2), ("CViewPage", 15)],
        Release::R2019 => &[("CCustomLineStyle", 4), ("CSkpStyle", 2), ("CViewPage", 15)],
        Release::R2020 => &[
            ("CCustomLineStyle", 4),
            ("CLayerGroup", 3),
            ("CViewPage", 15),
        ],
        _ => &[],
    }
}

// ---- the undecoded fields (D7)
//
// What the writer writes for each `OpaqueField` (`carried.rs`) when nothing
// is carried for it. The stream reader compares the file's value with the
// same function, of the model as read, and keeps the value only where the
// two differ; the writer calls it where nothing matching is carried.

/// The opacity of the color material of the layer `name` where none is
/// stored, in both containers. It is unused while the flag is clear;
/// SketchUp stores 0.5 on the layers a user adds.
pub(crate) fn layer_opacity(name: &str) -> f64 {
    if name == "Layer0" {
        0.0
    } else {
        0.5
    }
}

/// The second name of the record of the layer `name`.
pub(crate) fn layer_internal(name: &S16) -> S16 {
    let mut out = S16::new("Layer_");
    out.0.extend(&name.0);
    out
}

/// The layer record the writer makes of `l`, without the ids, attribute
/// container, page behavior and line style it fills in where it writes a
/// layer of the list.
pub(crate) fn layer(l: &crate::Layer, release: Release) -> Layer17 {
    Layer17 {
        pre: Pre::default(),
        name: S16::new(&l.name),
        hidden: (!l.visible) as u8,
        zero: u16::from_le_bytes(constants::stream_bytes(F::LayerZero, release)),
        pid2: 0,
        internal: layer_internal(&S16::new(&l.name)),
        two: constants::stream_bytes(F::LayerTwo, release),
        rgba: l.rgba,
        empty: S16::new(
            constants::stream_literal(F::LayerEmpty, release)
                .and_then(|b| std::str::from_utf8(b).ok())
                .unwrap_or_default(),
        ),
        kind: u32::from_le_bytes(constants::stream_bytes(F::LayerKind, release)),
        colorize: u32::from_le_bytes(constants::stream_bytes(F::LayerColorize, release)),
        opacity: layer_opacity(&l.name),
        use_opacity: 0,
        tail: 0,
        style: Ptr::Null,
    }
}

/// The layer a model without layers is written with.
pub(crate) fn default_layer() -> crate::Layer {
    crate::Layer {
        name: "Layer0".into(),
        visible: true,
        rgba: [255, 84, 84, 255],
    }
}

/// [`OpaqueField::DefinitionLayer`](crate::carried::OpaqueField): a
/// definition's own copy of `Layer0` (§7.1), the record of the model's
/// first layer.
pub(crate) fn definition_layer(model: &RawModel, release: Option<Release>) -> Layer17 {
    // The table's layer fields are zero or fixed in every release that
    // stores them, so a release the file does not name reads the same.
    let mut copy = layer(
        model.layers.first().unwrap_or(&default_layer()),
        release.unwrap_or(Release::R6),
    );
    // Every definition record of the committed files of releases 2018 to
    // 2020 holds 0.5 with the flag clear; those of 2017 are mixed.
    if matches!(
        release,
        Some(Release::R2018 | Release::R2019 | Release::R2020)
    ) {
        copy.opacity = 0.5;
    }
    copy
}

/// [`OpaqueField::DefinitionMiddle`](crate::carried::OpaqueField): the 43
/// bytes of a definition between its timestamp and its thumbnail (§7.1),
/// from the model's flag, point, behavior and kind; the rest are zero.
pub(crate) fn definition_middle(d: &Definition) -> [u8; 43] {
    let mut mid = [0u8; 43];
    mid[0] = d.flag as u8;
    for (held, v) in mid[1..25]
        .as_chunks_mut::<8>()
        .0
        .iter_mut()
        .zip(d.point_in().iter())
    {
        held.copy_from_slice(&v.to_le_bytes());
    }
    let b = &d.behavior;
    mid[28] = b.glues_to_surface as u8;
    mid[29] = b.cuts_opening as u8;
    mid[30..34].copy_from_slice(&b.glue_plane.to_le_bytes());
    mid[34] = (b.always_faces_camera as u8) | ((b.shadows_face_sun as u8) << 1);
    mid[35..39].copy_from_slice(&b.extra.to_le_bytes());
    let kind: u32 = match d.kind {
        DefinitionKind::Component => 0,
        DefinitionKind::Group => 1,
        DefinitionKind::Image => 2,
    };
    mid[39..43].copy_from_slice(&kind.to_le_bytes());
    mid
}

/// [`OpaqueField::GuideTail`](crate::carried::OpaqueField): the four bytes
/// after a guide line's bounds (§10.3), its dash pattern from 2018 and zero
/// before.
pub(crate) fn guide_tail(stipple: u16, release: Release) -> [u8; 4] {
    if release >= Release::R2018 {
        let [a, b] = stipple.to_le_bytes();
        [a, b, 0, 0]
    } else {
        [0; 4]
    }
}

/// [`OpaqueField::LoopConvex`](crate::carried::OpaqueField): the second byte
/// of a face's loop (§6.3), 1 on a convex one. `ring` may run either way.
pub(crate) fn loop_convex(ring: &[u32], vertices: &[[f64; 3]], normal: [f64; 3]) -> u8 {
    crate::stream_build::convex(ring, vertices, normal) as u8
}

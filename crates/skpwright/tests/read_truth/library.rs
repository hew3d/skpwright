//! Materials and layers.

use serde_json::Value;
use skpwright::{Color, LayerId, MaterialId};

use crate::check::{shown_name, Check, Module};
use crate::table::{compare, row, Class, Table, Val};

pub const MODULE: Module = Module {
    keys,
    index: |_| {},
    ref_key: |_, _, _| None,
    compare: run,
};

fn color(c: Color) -> Val {
    Val::Color([c.r, c.g, c.b, c.a])
}

fn material<'a>(c: &Check<'a>, id: MaterialId) -> skpwright::MaterialRef<'a> {
    c.model.material(id).unwrap()
}

const MATERIAL: Table<MaterialId> = Table {
    kinds: &["material"],
    rows: &[
        row("name", Class::Exact, |c, id| {
            Some(Val::Str(shown_name(material(c, id).name())))
        }),
        row("color", Class::Byte, |c, id| {
            Some(color(material(c, id).color()))
        }),
        // An f32 on one side; the largest difference measured is 1.07e-8.
        row("opacity", Class::Tol(1.1e-7), |c, id| {
            Some(Val::Num(material(c, id).opacity()))
        }),
        row("colorize_type", Class::Exact, |c, id| {
            Some(Val::Int(material(c, id).colorize_type().into()))
        }),
        row("colorized", Class::Exact, |c, id| {
            Some(Val::Bool(material(c, id).colorized()))
        }),
        row("texture", Class::Exact, |c, id| {
            Some(Val::Present(material(c, id).texture().is_some()))
        }),
    ],
};

/// Compared only for a material that has a texture on both sides.
const TEXTURE: Table<MaterialId> = Table {
    kinds: &["texture"],
    rows: &[
        row("file_name", Class::BaseName, |c, id| {
            Some(Val::Str(material(c, id).texture()?.file_name().into()))
        }),
        row("size", Class::Exact, |c, id| {
            Some(Val::Nums(material(c, id).texture()?.size().to_vec()))
        }),
        row("texture_average", Class::Byte, |c, id| {
            Some(material(c, id).texture_average().map_or(Val::Null, color))
        }),
    ],
};

const LAYER: Table<LayerId> = Table {
    kinds: &["layer"],
    rows: &[
        row("name", Class::Exact, |c, id| {
            Some(Val::Str(c.model.layer(id)?.name().into()))
        }),
        row("visible", Class::Exact, |c, id| {
            Some(Val::Bool(c.model.layer(id)?.visible()))
        }),
        row("color", Class::Byte, |c, id| {
            Some(color(c.model.layer(id)?.color()))
        }),
        row("page_behavior", Class::Exact, |c, id| {
            Some(Val::Int(c.model.layer(id)?.page_behavior().into()))
        }),
    ],
};

fn keys() -> Vec<String> {
    MATERIAL
        .keys()
        .chain(TEXTURE.keys())
        .chain(LAYER.keys())
        .collect()
}

fn run(c: &mut Check) {
    let dump: &Value = c.dump;
    for (at, id) in c.materials.pairs.clone() {
        let value = &dump["materials"][at];
        let mut diffs = compare(c, &MATERIAL, "material", value, id);
        if value["texture"].is_object() {
            diffs.extend(compare(c, &TEXTURE, "texture", &value["texture"], id));
        }
        let name = c.materials.of(id);
        c.report(None, &name, diffs);
    }
    for (at, id) in c.layers.pairs.clone() {
        let diffs = compare(c, &LAYER, "layer", &dump["layers"][at], id);
        let name = c.layers.of(id);
        c.report(None, &name, diffs);
    }
}

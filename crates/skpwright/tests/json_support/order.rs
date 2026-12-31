//! What every iterator of a model gives, in order (the order promise of
//! `file_order.rs`), with enough of each entity to tell them apart.

use skpwright::{Entities, Model};

/// One line per entity, and the handle text of each.
pub fn order(model: &Model) -> (Vec<String>, Vec<String>) {
    let mut lines = Vec::new();
    let mut handles = Vec::new();
    macro_rules! each {
        ($ids:expr, $view:ident, |$v:ident| $data:expr) => {
            for id in $ids {
                let $v = model.$view(id).unwrap();
                lines.push(format!("{} {id:?} {:?}", stringify!($view), $data));
                handles.push(id.to_string());
            }
        };
    }
    each!(model.materials(), material, |v| v.name());
    each!(model.layers(), layer, |v| v.name());
    each!(model.definitions(), definition, |v| (v.name(), v.guid()));
    each!(model.scenes(), scene, |v| v.name());
    each!(model.styles(), style, |v| v.name());
    each!(model.fonts(), font, |v| (v.family(), v.size_pt()));
    each!(model.watermarks(), watermark, |v| v.data());
    each!(model.classifications(), classification, |v| v.data());
    each!(model.hatch_patterns(), hatch_pattern, |v| v.data());
    each!(model.environments(), environment, |v| v.data());
    each!(model.snaps(), snap, |v| (v.persistent_id(), v.position()));
    each!(model.procedures(), procedure, |v| (
        v.name(),
        v.parameters()
    ));
    each!(model.layer_folders(), layer_folder, |v| (
        v.name(),
        v.layers()
    ));

    let definitions = model.definitions().map(Entities::Definition);
    for within in std::iter::once(Entities::Root).chain(definitions) {
        lines.push(format!("in {within:?}"));
        lines.push(format!("relationships {:?}", model.relationships(within)));
        each!(model.vertices(within), vertex, |v| v.point());
        each!(model.edges(within), edge, |v| (
            v.ends(),
            v.curve(),
            v.textures()
        ));
        each!(model.faces(within), face, |v| (
            v.outer().vertices().collect::<Vec<_>>(),
            v.holes()
                .map(|h| h.vertices().collect::<Vec<_>>())
                .collect::<Vec<_>>(),
            v.textures()
        ));
        each!(model.curves(within), curve, |v| v.edges());
        each!(model.guide_points(within), guide_point, |v| v.point());
        each!(model.section_planes(within), section_plane, |v| v.plane());
        each!(model.polylines(within), polyline, |v| v.points());
        each!(model.instances(within), instance, |v| (
            v.definition(),
            v.transform()
        ));
        each!(model.images(within), image, |v| (
            v.definition(),
            v.transform()
        ));
        each!(model.guides(within), guide, |v| (
            v.persistent_id(),
            v.point()
        ));
        each!(model.texts(within), text, |v| (
            v.persistent_id(),
            v.content()
        ));
        each!(model.dimensions(within), dimension, |v| (
            v.persistent_id(),
            v.text_override()
        ));
        each!(model.radial_dimensions(within), radial_dimension, |v| (
            v.persistent_id(),
            v.text_override()
        ));
    }
    (lines, handles)
}

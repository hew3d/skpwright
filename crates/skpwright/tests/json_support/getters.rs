//! Every public getter of a model and of each of its entities, one line each.

use std::fmt::Debug;

use skpwright::{Entities, EntityId, Model, OwnerId};

pub fn getters(m: &Model) -> Vec<String> {
    let mut out = Vec::new();
    macro_rules! put {
        ($owner:expr, $value:expr, [$($g:ident),+]) => {{
            $( out.push(format!("{}.{} = {:?}", $owner, stringify!($g), $value.$g())); )+
        }};
    }
    put!(
        "model",
        m,
        [
            container,
            version,
            is_cut_short,
            release,
            revision,
            min_revision,
            guid,
            diagnostics,
            read_in_part,
            save_history,
            features_used,
            thumbnail,
            preview,
            definition_count,
            default_layer,
            active_layer,
            procedure_kinds,
            camera,
            rendering,
            shadows,
            units,
            axes,
            animation,
            selected_scene,
            active_style,
            current_material,
            current_environment,
            coordinate_reference,
            render_hatch,
            style_modified,
            current_style,
            geo_location,
            anti_aliased_textures,
            text_defaults,
            dimension_defaults
        ]
    );
    let owner = |out: &mut Vec<String>, name: &str, id: OwnerId| {
        out.push(format!("{name}.attributes = {:?}", m.attributes(id)));
    };
    owner(&mut out, "model", OwnerId::Model);

    macro_rules! each {
        ($ids:expr, $view:ident, $getters:tt) => {
            for id in $ids {
                let v = m.$view(id).unwrap();
                put!(id, v, $getters);
            }
        };
    }
    macro_rules! entity {
        ($kind:ident, $ids:expr, $view:ident, $getters:tt) => {
            for id in $ids {
                let v = m.$view(id).unwrap();
                put!(id, v, $getters);
                owner(
                    &mut out,
                    &id.to_string(),
                    OwnerId::from(EntityId::$kind(id)),
                );
            }
        };
    }
    for id in m.materials() {
        let v = m.material(id).unwrap();
        put!(
            id,
            v,
            [
                name,
                color,
                opacity,
                colorize_type,
                jpeg_quality,
                colorized,
                is_image_material,
                texture_second_color,
                texture_average,
                pbr,
                hatch
            ]
        );
        out.push(format!(
            "{id}.texture = {:?}",
            v.texture()
                .map(|t| (t.file_name(), t.size(), t.image().to_vec()))
        ));
    }
    each!(
        m.layers(),
        layer,
        [name, visible, color, line_style, page_behavior, folder]
    );
    each!(
        m.layer_folders(),
        layer_folder,
        [name, hidden, hidden_on_new_pages, parent, folders, layers]
    );
    each!(
        m.definitions(),
        definition,
        [
            name,
            guid,
            kind,
            description,
            source_path,
            behavior,
            timestamp,
            thumbnail,
            thumbnail_camera,
            point,
            entities,
            instances
        ]
    );
    each!(
        m.scenes(),
        scene,
        [
            name,
            description,
            stream_flags,
            saved,
            camera,
            rendering,
            shadows,
            axes,
            style,
            style_name,
            hidden_entities,
            active_section_planes,
            hidden_layers,
            in_animation,
            thumbnail,
            match_photo,
            page_extras,
            environment,
            saves_environment
        ]
    );
    each!(
        m.styles(),
        style,
        [
            name,
            description,
            guid,
            settings,
            watermarks,
            strokes,
            items
        ]
    );
    each!(
        m.fonts(),
        font,
        [family, bold, italic, size_pt, model_height, height]
    );
    each!(m.watermarks(), watermark, [data]);
    each!(m.classifications(), classification, [data]);
    each!(m.hatch_patterns(), hatch_pattern, [data]);
    each!(m.environments(), environment, [data]);
    each!(
        m.snaps(),
        snap,
        [
            definition,
            persistent_id,
            position,
            normal,
            third_axis,
            x_axis,
            kind
        ]
    );
    each!(
        m.procedures(),
        procedure,
        [definition, name, version, flags, parameters, results]
    );

    let definitions = m.definitions().map(Entities::Definition);
    for within in std::iter::once(Entities::Root).chain(definitions) {
        out.push(format!(
            "{within:?}.relationships = {:?}",
            m.relationships(within)
        ));
        entity!(Vertex, m.vertices(within), vertex, [persistent_id, point]);
        entity!(
            Edge,
            m.edges(within),
            edge,
            [
                persistent_id,
                ends,
                curve,
                soft,
                smooth,
                hidden,
                casts_shadows,
                receives_shadows,
                layer,
                material,
                textures
            ]
        );
        for id in m.faces(within) {
            let v = m.face(id).unwrap();
            put!(
                id,
                v,
                [
                    persistent_id,
                    normal,
                    front_material,
                    back_material,
                    hidden,
                    casts_shadows,
                    receives_shadows,
                    layer,
                    textures
                ]
            );
            let ring = |l: skpwright::Loop<'_>| l.vertices().collect::<Vec<_>>();
            out.push(format!("{id}.outer = {:?}", ring(v.outer())));
            out.push(format!(
                "{id}.holes = {:?}",
                v.holes().map(ring).collect::<Vec<_>>()
            ));
            owner(&mut out, &id.to_string(), OwnerId::from(EntityId::Face(id)));
        }
        entity!(Curve, m.curves(within), curve, [persistent_id, edges, arc]);
        entity!(
            GuidePoint,
            m.guide_points(within),
            guide_point,
            [
                persistent_id,
                point,
                anchor,
                material,
                hidden,
                casts_shadows,
                receives_shadows,
                layer
            ]
        );
        entity!(
            SectionPlane,
            m.section_planes(within),
            section_plane,
            [
                persistent_id,
                plane,
                name,
                symbol,
                material,
                hatch,
                hidden,
                casts_shadows,
                receives_shadows,
                layer
            ]
        );
        entity!(
            Polyline,
            m.polylines(within),
            polyline,
            [
                persistent_id,
                points,
                material,
                hidden,
                casts_shadows,
                receives_shadows,
                layer
            ]
        );
        entity!(
            Instance,
            m.instances(within),
            instance,
            [
                persistent_id,
                name,
                definition,
                is_group,
                transform,
                material,
                layer,
                hidden,
                casts_shadows,
                receives_shadows,
                locked,
                guid,
                hatch
            ]
        );
        entity!(
            Image,
            m.images(within),
            image,
            [
                persistent_id,
                definition,
                image,
                size,
                transform,
                layer,
                hidden,
                casts_shadows,
                receives_shadows,
                name,
                material,
                locked,
                guid
            ]
        );
        entity!(
            Guide,
            m.guides(within),
            guide,
            [persistent_id, data, point, direction]
        );
        entity!(
            Text,
            m.texts(within),
            text,
            [persistent_id, content, anchor, data]
        );
        entity!(
            Dimension,
            m.dimensions(within),
            dimension,
            [persistent_id, start, end, data]
        );
        entity!(
            RadialDimension,
            m.radial_dimensions(within),
            radial_dimension,
            [persistent_id, edge, arc, data]
        );
    }
    out
}

/// The lines only one of the two has, `want` marked `-` and `got` `+`, each
/// cut short.
pub fn differences<A: AsRef<str> + PartialEq + Debug>(want: &[A], got: &[A]) -> Vec<String> {
    let short = |s: &A| s.as_ref().chars().take(200).collect::<String>();
    let gone = want.iter().filter(|w| !got.contains(w));
    let new = got.iter().filter(|g| !want.contains(g));
    gone.map(|w| format!("- {}", short(w)))
        .chain(new.map(|g| format!("+ {}", short(g))))
        .collect()
}

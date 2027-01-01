//! D7: the `add_` calls and setters of every kind but faces, edges and
//! curves, and the name, slot, id, instance-row, scene and style rules,
//! with the rulings R4 and R6. Final place: `tests/wp6_add.rs`.
//!
//! Names assumed beyond the design: every `KMut` setter returns
//! `Result<(), Error>`, as do the model-level setters; a data struct and
//! each new value struct has `Default`; `set_units` and `set_animation`
//! take the struct by value; `set_anti_aliased_textures` takes an
//! `Option<bool>`; `MaterialRef::opacity` and `set_opacity` are `f64`.

mod common;

use skpwright::unstable::raw::{
    Definition, GeometryRun, Instance, Material, PlacedInstance, RawModel,
};
use skpwright::{
    Anchor, Camera, Color, DefinitionKind, Dictionary, DimensionData, DimensionDefaults, Entities,
    EntityId, ErrorKind, FontData, GeoLocation, GuideData, InstanceId, Model, OwnerId,
    ProcedureData, ProcedureResult, Release, RenderingOptions, SceneProperties, SnapData, TextData,
    TextDefaults, Transform, Value, WriteEnv, WriteOptions,
};

/// The rule every mutator obeys.
#[track_caller]
fn coherent(m: &Model) {
    assert_eq!(m.as_raw().check_coherent(), Ok(()));
}

macro_rules! step {
    ($m:ident, $call:expr) => {{
        let out = $call.unwrap();
        coherent(&$m);
        out
    }};
}

fn write(m: &Model, release: Release) -> RawModel {
    let options = WriteOptions::new()
        .release(release)
        .env(WriteEnv::new(1_700_000_000, 7));
    RawModel::parse(&m.to_bytes(&options).unwrap().bytes).unwrap()
}

/// Takes the placement identifiers out of a model read back, after
/// checking them: an empty one is filled by each write (C5, F2), so the
/// two containers differ there and two writes of one do not.
fn without_guids(m: &Model, release: Release) -> RawModel {
    fn guids(m: &RawModel) -> Vec<String> {
        let placed = m.geometry.iter().flat_map(|r| &r.placed);
        let results = m.features.procedures.iter().flat_map(|p| &p.results);
        placed
            .map(|p| p.guid.clone())
            .chain(m.instances.iter().map(|r| r.guid.clone()))
            .chain(results.map(|r| r.guid.clone()))
            .collect()
    }
    let mut read = write(m, release);
    let held = guids(&read);
    for g in &held {
        assert!(
            g.len() == 32 && g.chars().all(|c| c.is_ascii_hexdigit()),
            "{release:?}: {g:?}"
        );
    }
    assert_eq!(held, guids(&write(m, release)), "{release:?}");
    for run in &mut read.geometry {
        run.placed.iter_mut().for_each(|p| p.guid.clear());
    }
    read.instances.iter_mut().for_each(|r| r.guid.clear());
    for p in &mut read.features.procedures {
        p.results.iter_mut().for_each(|r| r.guid.clear());
    }
    read
}

/// A PNG of one pixel.
fn png() -> Vec<u8> {
    let file = common::model("2017/png-texture.skp");
    file.materials
        .iter()
        .find_map(|m| match m {
            Material::Textured { image_bytes, .. } => image_bytes.clone(),
            _ => None,
        })
        .unwrap()
}

fn color(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color { r, g, b, a }
}

fn name_of(m: &RawModel, i: usize) -> &str {
    match &m.materials[i] {
        Material::Solid { name, .. } | Material::Textured { name, .. } => name,
    }
}

#[test]
fn a_new_definition_has_a_run_a_link_and_the_next_map_index() {
    let mut m = Model::new();
    let a = step!(m, m.add_definition("A", DefinitionKind::Component));
    let b = step!(m, m.add_definition("B", DefinitionKind::Component));
    let raw = m.as_raw();
    let maps: Vec<_> = raw
        .definitions
        .iter()
        .map(|d| d.map_index.unwrap())
        .collect();
    assert_eq!(maps[1], maps[0] + 1);
    assert_eq!(
        raw.geometry
            .iter()
            .filter(|r| r.def_index.is_some())
            .count(),
        2
    );
    assert!(raw.definitions.iter().all(|d| d.guid.is_empty()));
    assert_ne!(a, b);
}

#[test]
fn instances_and_rows_stay_together() {
    let mut m = Model::new();
    let part = step!(m, m.add_definition("Part", DefinitionKind::Component));
    let (group, instance) = step!(
        m,
        m.add_group(
            Entities::Root,
            "Box",
            Transform::translation([1.0, 2.0, 3.0])
        )
    );
    assert_eq!(m.definition(group).unwrap().name(), "Group#1");
    assert!(m.instance(instance).unwrap().is_group());
    assert_eq!(m.instance(instance).unwrap().name(), "Box");
    let inner = step!(
        m,
        m.add_instance(Entities::Definition(group), part, Transform::IDENTITY)
    );
    assert!(!m.instance(inner).unwrap().is_group());
    assert_eq!(m.as_raw().instances.len(), 2);

    let layer = step!(m, m.add_layer("Walls"));
    let paint = step!(m, m.add_material("Red", color(200, 0, 0, 255)));
    let mut x = m.instance_mut(instance).unwrap();
    x.set_layer(layer).unwrap();
    x.set_material(Some(paint)).unwrap();
    x.set_hidden(true).unwrap();
    x.set_locked(true).unwrap();
    x.set_transform(Transform::translation([4.0, 0.0, 0.0]))
        .unwrap();
    coherent(&m);
    step!(m, m.instance_mut(inner).unwrap().set_name("Leaf"));
    step!(m, m.instance_mut(instance).unwrap().set_definition(part));
    assert!(!m.instance(instance).unwrap().is_group());
    step!(m, m.definition_mut(part).unwrap().set_name("Renamed"));
    assert!(m
        .as_raw()
        .instances
        .iter()
        .all(|r| r.definition.as_deref() != Some("Part")));

    // Ids: one more than the greatest, never shared, never zero.
    let mut ids: Vec<u32> = m
        .as_raw()
        .geometry
        .iter()
        .flat_map(|r| &r.placed)
        .map(|p| p.pid)
        .collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 2);
    assert!(!ids.contains(&0));
}

#[test]
fn a_new_section_plane_is_refused_past_the_largest_section_number() {
    let plane = [0.0, 0.0, 1.0, -1.0];
    let mut m = Model::new();
    let first = m.add_section_plane(Entities::Root, plane).unwrap();
    let mut held = m.section_plane_mut(first).unwrap();
    held.set_name("Section 18446744073709551615").unwrap();
    // The next number is past u64::MAX: no name is left, so nothing is added.
    let refused = m.add_section_plane(Entities::Root, plane).unwrap_err();
    assert_eq!(refused.kind(), ErrorKind::Limit);
    assert_eq!(m.section_planes(Entities::Root).count(), 1);
}

#[test]
fn a_new_section_plane_is_numbered_past_the_renamed_ones() {
    let plane = [0.0, 0.0, 1.0, -1.0];
    for (renamed, next) in [("Section 50", "51"), ("Section 2", "3"), ("Front", "2")] {
        let mut m = Model::new();
        let first = m.add_section_plane(Entities::Root, plane).unwrap();
        let mut held = m.section_plane_mut(first).unwrap();
        held.set_name(renamed).unwrap();
        let second = m.add_section_plane(Entities::Root, plane).unwrap();
        let second = m.section_plane(second).unwrap();
        assert_eq!(second.name(), format!("Section {next}"));
        assert_eq!(second.symbol(), next);
    }
    // The highest number goes with the plane that is renamed from it.
    let mut m = Model::new();
    let first = m.add_section_plane(Entities::Root, plane).unwrap();
    for name in ["Section 50", "Front"] {
        let mut held = m.section_plane_mut(first).unwrap();
        held.set_name(name).unwrap();
        m.add_section_plane(Entities::Root, plane).unwrap();
    }
    let names: Vec<_> = (m.section_planes(Entities::Root))
        .map(|p| m.section_plane(p).unwrap().name().to_string())
        .collect();
    assert_eq!(names, ["Front", "Section 51", "Section 52"]);
}

#[test]
fn a_definition_may_not_contain_itself_through_another() {
    let mut m = Model::new();
    let a = step!(m, m.add_definition("A", DefinitionKind::Component));
    let b = step!(m, m.add_definition("B", DefinitionKind::Component));
    step!(
        m,
        m.add_instance(Entities::Definition(a), b, Transform::IDENTITY)
    );
    let refused = m.add_instance(Entities::Definition(b), a, Transform::IDENTITY);
    assert_eq!(refused.unwrap_err().kind(), ErrorKind::InvalidModel);
    coherent(&m);
    // Directly in itself is accepted, as the writers accept it.
    let own = step!(
        m,
        m.add_instance(Entities::Definition(b), b, Transform::IDENTITY)
    );
    assert_eq!(
        m.instance_mut(own)
            .unwrap()
            .set_definition(a)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidModel
    );
}

#[test]
fn a_model_with_one_of_every_kind_reads_back_equivalent() {
    let mut m = Model::new();
    let layer = step!(m, m.add_layer("Walls"));
    let solid = step!(m, m.add_material("Red", color(200, 0, 0, 255)));
    step!(m, m.add_textured_material("Brick", png(), [10.0, 10.0]));
    let part = step!(m, m.add_definition("Part", DefinitionKind::Component));
    step!(
        m,
        m.add_guide_point(Entities::Definition(part), [1.0, 1.0, 1.0])
    );
    let (_, instance) = step!(m, m.add_group(Entities::Root, "Box", Transform::IDENTITY));
    step!(
        m,
        m.add_instance(
            Entities::Root,
            part,
            Transform::translation([5.0, 0.0, 0.0])
        )
    );
    step!(
        m,
        m.add_image(
            Entities::Root,
            png(),
            [4.0, 3.0],
            Transform::translation([0.0, 9.0, 0.0])
        )
    );
    let mut guide = GuideData::default();
    guide.layer = Some(layer);
    step!(
        m,
        m.add_guide(Entities::Root, [0.0, 0.0, 2.0], [1.0, 0.0, 0.0], guide)
    );
    step!(m, m.add_guide_point(Entities::Root, [3.0, 3.0, 0.0]));
    let plane = step!(
        m,
        m.add_section_plane(Entities::Root, [0.0, 0.0, 1.0, -2.0])
    );
    assert_eq!(m.section_plane(plane).unwrap().name(), "Section 1");
    step!(m, m.set_active_section_plane(Entities::Root, Some(plane)));
    step!(
        m,
        m.add_polyline(
            Entities::Root,
            &[[0.0; 3], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0]]
        )
    );
    let mut font = FontData::default();
    font.family = "Arial".into();
    let font = step!(m, m.add_font(font));
    let mut text = TextData::default();
    text.font = Some(font);
    text.material = Some(solid);
    step!(
        m,
        m.add_text(Entities::Root, "note", Anchor::Point([1.0, 2.0, 3.0]), text)
    );
    let mut dimension = DimensionData::default();
    dimension.font = Some(font);
    dimension.offset = 5.0;
    step!(
        m,
        m.add_dimension(
            Entities::Root,
            Anchor::Point([0.0; 3]),
            Anchor::Point([10.0, 0.0, 0.0]),
            dimension
        )
    );
    // Settings left unset are written as each container's own default.
    step!(m, m.set_shadows(Some(Default::default())));
    let style = step!(
        m,
        m.add_style("Plain", RenderingOptions::sketchup_default())
    );
    step!(m, m.set_active_style(Some(style)));
    let scene = step!(m, m.add_scene("Scene 1"));
    let mut camera = Camera::default();
    camera.eye = [100.0, 100.0, 100.0];
    camera.target = [0.0; 3];
    camera.up = [0.0, 0.0, 1.0];
    camera.perspective = true;
    camera.fov_deg = 35.0;
    step!(
        m,
        m.scene_mut(scene).unwrap().set_camera(Some(camera.clone()))
    );
    step!(
        m,
        m.scene_mut(scene)
            .unwrap()
            .set_hidden_layers(Some(&[layer]))
    );
    step!(
        m,
        m.scene_mut(scene)
            .unwrap()
            .set_hidden_entities(Some(&[EntityId::Instance(instance)]))
    );
    step!(m, m.set_selected_scene(Some(scene)));
    step!(m, m.set_camera(Some(camera)));
    step!(m, m.set_active_layer(layer));
    step!(m, m.set_current_material(Some(solid)));
    let mut text_defaults = TextDefaults::default();
    text_defaults.font = Some(font);
    text_defaults.screen_font = Some(font);
    step!(m, m.set_text_defaults(Some(text_defaults)));
    let mut dimension_defaults = DimensionDefaults::default();
    dimension_defaults.font = Some(font);
    step!(m, m.set_dimension_defaults(Some(dimension_defaults)));
    step!(
        m,
        m.set_attributes(
            OwnerId::Instance(instance),
            vec![Dictionary {
                name: "d".into(),
                entries: vec![("k".into(), Value::Int(3))],
                ..Default::default()
            }]
        )
    );

    let stream = without_guids(&m, Release::R2017);
    let archive = without_guids(&m, Release::LATEST);
    common::assert_equivalent_geometry(&stream, &archive, "one of every kind", true);
    common::assert_equivalent_settings(&stream, &archive, "one of every kind", true);
    for read in [&stream, &archive] {
        let names: Vec<_> = read.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Layer0", "Walls"]);
        assert_eq!(
            (0..read.materials.len())
                .filter(|&i| ["Red", "Brick"].contains(&name_of(read, i)))
                .count(),
            2
        );
        assert_eq!(read.scenes.len(), 1);
        assert_eq!(read.scenes[0].hidden_layers.len(), 1);
        assert_eq!(read.scenes[0].hidden_entities.len(), 1);
        assert_eq!(read.texts.len(), 1);
        assert_eq!(read.dimensions.len(), 1);
        assert_eq!(read.guides.len(), 1);
        assert_eq!(
            read.instances
                .iter()
                .filter(|r| r.name.as_deref() == Some("Box"))
                .count(),
            1
        );
    }
}

/// The style "Zero" of a model written with `settings`, as read back.
fn zero_style(settings: &RenderingOptions, release: Release) -> RenderingOptions {
    let mut m = Model::new();
    let style = step!(m, m.add_style("Zero", settings.clone()));
    step!(m, m.set_active_style(Some(style)));
    let read = write(&m, release);
    let style = read.styles.iter().find(|s| s.name == "Zero").unwrap();
    style.settings.clone()
}

/// C1 and F3: an option left unset is written as the container's default.
#[test]
fn an_all_zero_style_reads_back_equivalent() {
    let unset = |mut o: RenderingOptions| {
        o.section_fill = None;
        o.section_fill_color = None;
        o.horizon_color = None;
        o.default_section_fill_style = None;
        o.ambient_occlusion = None;
        o.ambient_occlusion_distance = None;
        o.ambient_occlusion_intensity = None;
        o.ambient_occlusion_color_enabled = None;
        o.ambient_occlusion_color = None;
        o.ambient_occlusion_multiplier = None;
        o
    };
    let zero = RenderingOptions::default();
    assert_eq!(
        unset(zero_style(&zero, Release::R2017)),
        unset(zero_style(&zero, Release::LATEST))
    );

    let mut set = zero;
    set.section_fill = Some(true);
    set.section_fill_color = Some([1, 2, 3, 255]);
    set.horizon_color = Some([4, 5, 6, 255]);
    set.ambient_occlusion = Some(true);
    set.ambient_occlusion_distance = Some(2.0);
    set.ambient_occlusion_intensity = Some(0.5);
    set.ambient_occlusion_color_enabled = Some(true);
    set.ambient_occlusion_color = Some([7, 8, 9, 255]);
    set.ambient_occlusion_multiplier = Some(1.5);
    let archive = zero_style(&set, Release::LATEST);
    let stream = zero_style(&set, Release::R2017);
    macro_rules! each {
        ($($field:ident),*) => {$(
            assert_eq!(archive.$field, set.$field, stringify!($field));
            // The stream container has no place for some of them.
            assert!(
                stream.$field.is_none() || stream.$field == set.$field,
                stringify!($field)
            );
        )*};
    }
    each!(
        section_fill,
        section_fill_color,
        horizon_color,
        ambient_occlusion,
        ambient_occlusion_distance,
        ambient_occlusion_intensity,
        ambient_occlusion_color_enabled,
        ambient_occlusion_color,
        ambient_occlusion_multiplier
    );
    // A 2027 file holds it off on a named style (spec §16.22).
    assert_eq!(archive.default_section_fill_style, Some(false));
    // This one the stream container of 2017 holds.
    assert_eq!(stream.section_fill, set.section_fill);

    // The model's display settings hold the option on.
    let mut shown = RenderingOptions::sketchup_default();
    shown.default_section_fill_style = Some(true);
    let mut m = Model::new();
    step!(m, m.set_rendering(Some(shown)));
    let read = write(&m, Release::LATEST).rendering.unwrap();
    assert_eq!(read.default_section_fill_style, Some(true));
}

/// B5 through the getters, before and after a write and a read.
#[test]
fn a_scene_saves_the_environment_it_was_given_or_not_at_all() {
    #[track_caller]
    fn saves(m: &Model, want: bool) {
        for m in [m.clone(), Model::from_raw(write(m, Release::LATEST))] {
            let r = m.scene(m.scenes().next().unwrap()).unwrap();
            assert_eq!(r.saved().has(SceneProperties::ENVIRONMENT), want);
            assert_eq!(r.saves_environment(), want);
        }
    }
    let mut m = Model::new();
    let scene = step!(m, m.add_scene("S"));
    assert!(!m
        .features_used()
        .contains(&skpwright::Feature::PageEnvironments));
    let entry = &m.as_raw().features.scene_environment[0].1;
    assert!(!entry.saved && !entry.flag_a && !entry.flag_b);
    let environment = step!(m, m.add_environment(Default::default()));
    saves(&m, false);
    step!(
        m,
        m.scene_mut(scene)
            .unwrap()
            .set_environment(Some(environment))
    );
    saves(&m, true);
    step!(m, m.scene_mut(scene).unwrap().set_environment(None));
    saves(&m, false);
}

/// What an entity a scene hides is, apart from its id.
fn content(m: &Model, e: EntityId) -> String {
    let round = |p: [f64; 3]| p.map(|c| (c * 1e4).round() as i64);
    let within = match m.entities_of(e).unwrap() {
        Entities::Definition(d) => m.definition(d).unwrap().name().to_string(),
        _ => String::new(),
    };
    let what = match e {
        EntityId::Edge(id) => {
            let mut ends = m
                .edge(id)
                .unwrap()
                .ends()
                .map(|v| round(m.point(v).unwrap()));
            ends.sort();
            format!("edge {ends:?}")
        }
        EntityId::Face(id) => {
            let mut ring: Vec<_> = m.face(id).unwrap().outer().points().map(round).collect();
            ring.sort();
            format!("face {ring:?}")
        }
        EntityId::Instance(id) => {
            let x = m.instance(id).unwrap();
            let definition = m.definition(x.definition().unwrap()).unwrap();
            let at = x.transform().0.map(|c| (c * 1e4).round() as i64);
            format!("instance of {} {at:?}", definition.name())
        }
        EntityId::Image(id) => {
            let at = m.image(id).unwrap().transform().0;
            format!("image {:?}", at.map(|c| (c * 1e4).round() as i64))
        }
        other => panic!("{other:?}"),
    };
    format!("{within}: {what}")
}

/// B3, B4 and C3: a scene hides every entity listed, so of two that share
/// an id one gets a fresh one. A vertex shares no id with what is hidden.
#[test]
fn hiding_one_more_entity_hides_them_all() {
    let file = common::corpus_bytes("2017/house-plus.skp");
    let mut m = Model::parse(&file).unwrap();
    let scene = m
        .scenes()
        .find(|&s| !m.scene(s).unwrap().hidden_entities().is_empty())
        .unwrap();
    let mut hidden = m.scene(scene).unwrap().hidden_entities();
    let pid = |m: &Model, e: EntityId| match e {
        EntityId::Edge(id) => m.edge(id).unwrap().persistent_id(),
        EntityId::Face(id) => m.face(id).unwrap().persistent_id(),
        EntityId::Instance(id) => m.instance(id).unwrap().persistent_id(),
        EntityId::Image(id) => m.image(id).unwrap().persistent_id(),
        other => panic!("{other:?}"),
    };
    let containers: Vec<_> = std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .collect();

    let unchanged = format!("{:?}", m.as_raw());
    step!(
        m,
        m.scene_mut(scene)
            .unwrap()
            .set_hidden_entities(Some(&hidden))
    );
    assert_eq!(format!("{:?}", m.as_raw()), unchanged);

    let vertex = containers
        .iter()
        .find_map(|&c| m.vertices(c).next())
        .unwrap();
    let mut with_vertex = hidden.clone();
    with_vertex.push(EntityId::Vertex(vertex));
    let refused = m
        .scene_mut(scene)
        .unwrap()
        .set_hidden_entities(Some(&with_vertex));
    assert_eq!(refused.unwrap_err().kind(), ErrorKind::InvalidInput);
    assert_eq!(format!("{:?}", m.as_raw()), unchanged);

    // The face listed under 5209 has a twin id on an edge of a definition.
    let edge = containers
        .iter()
        .flat_map(|&c| m.edges(c))
        .map(EntityId::Edge)
        .find(|&e| pid(&m, e) == 5209)
        .unwrap();
    assert!(!hidden.contains(&edge));
    hidden.push(edge);
    let was: Vec<_> = hidden.iter().map(|&e| pid(&m, e)).collect();
    assert_eq!(was.iter().filter(|&&p| p == 5209).count(), 2, "{was:?}");
    let more = containers
        .iter()
        .flat_map(|&c| m.faces(c))
        .map(EntityId::Face)
        .find(|&e| !was.contains(&pid(&m, e)))
        .unwrap();
    hidden.push(more);
    assert_eq!(hidden.len(), 4, "{was:?}");
    step!(
        m,
        m.scene_mut(scene)
            .unwrap()
            .set_hidden_entities(Some(&hidden))
    );
    let mut shared = Vec::new();
    for (&e, &old) in hidden.iter().zip(&was) {
        if old == 5209 {
            shared.push(pid(&m, e));
        } else {
            assert_eq!(pid(&m, e), old);
        }
    }
    assert_ne!(shared[0], shared[1]);
    assert!(shared.contains(&5209), "{shared:?}");

    let contents = |m: &Model, list: &[EntityId]| {
        let mut out: Vec<_> = list.iter().map(|&e| content(m, e)).collect();
        out.sort();
        out
    };
    let want = contents(&m, &hidden);
    for release in [Release::R2017, Release::LATEST] {
        let read = Model::from_raw(write(&m, release));
        let scene = read
            .scenes()
            .find(|&s| !read.scene(s).unwrap().hidden_entities().is_empty())
            .unwrap();
        let got = read.scene(scene).unwrap().hidden_entities();
        assert_eq!(contents(&read, &got), want, "{release:?}");
    }
}

/// Setting the value a getter returns changes no byte (G6).
#[test]
fn a_setter_given_the_current_value_changes_nothing() {
    let file = common::corpus_bytes("2017/feature-pack.skp");
    let mut m = Model::parse(&file).unwrap();
    let before = format!("{:?}", m.as_raw());
    let layers: Vec<_> = m.layers().collect();
    for id in layers {
        let r = m.layer(id).unwrap();
        let (name, visible, c) = (r.name().to_string(), r.visible(), r.color());
        let mut x = m.layer_mut(id).unwrap();
        x.set_name(&name).unwrap();
        x.set_visible(visible).unwrap();
        x.set_color(c).unwrap();
    }
    let scenes: Vec<_> = m.scenes().collect();
    for id in scenes {
        let camera = m.scene(id).unwrap().camera();
        if camera.is_some() {
            m.scene_mut(id).unwrap().set_camera(camera).unwrap();
        }
    }
    let camera = m.camera();
    m.set_camera(camera).unwrap();
    m.set_units(m.units().clone()).unwrap();
    assert_eq!(format!("{:?}", m.as_raw()), before);
}

/// R6.1.
#[test]
fn a_geo_location_survives_dictionaries_on_other_owners() {
    let mut place = GeoLocation::default();
    place.latitude = 33.5;
    place.longitude = -112.0;
    place.north_angle = 10.0;
    place.model_translation = [1.0, 2.0];
    place.uses_georeferencing = true;
    let mut m = Model::new();
    step!(m, m.set_geo_location(Some(place.clone())));
    assert!(m.as_raw().dictionaries.is_empty());
    assert_eq!(m.geo_location(), Some(place.clone()));
    let part = step!(m, m.add_definition("P", DefinitionKind::Component));
    let instance = step!(m, m.add_instance(Entities::Root, part, Transform::IDENTITY));
    step!(
        m,
        m.set_attributes(
            OwnerId::Instance(instance),
            vec![Dictionary {
                name: "d".into(),
                ..Default::default()
            }]
        )
    );
    assert_eq!(m.geo_location(), Some(place.clone()));
    for release in [Release::R2017, Release::LATEST] {
        let read = Model::from_raw(write(&m, release));
        assert_eq!(read.geo_location(), Some(place.clone()), "{release:?}");
        assert!(read.as_raw().geo_located);
    }
    // Setting the model's own dictionaries keeps the one it holds.
    step!(m, m.set_attributes(OwnerId::Model, vec![]));
    step!(
        m,
        m.set_attributes(
            OwnerId::Model,
            vec![Dictionary {
                name: "mine".into(),
                ..Default::default()
            }]
        )
    );
    step!(m, m.set_geo_location(None));
    assert_eq!(m.geo_location(), None);
    assert!(!m.as_raw().geo_located);
}

/// D7: before an entity is named by id, a zero or shared id is replaced,
/// and every list that named the old id and thereby the entity gains the
/// new one.
#[test]
fn an_entity_named_by_a_shared_id_gets_its_own_first() {
    let mut m = Model::new();
    let part = step!(m, m.add_definition("P", DefinitionKind::Component));
    step!(m, m.add_instance(Entities::Root, part, Transform::IDENTITY));
    step!(m, m.add_instance(Entities::Root, part, Transform::IDENTITY));
    let scene = step!(m, m.add_scene("S"));
    let mut raw = m.into_raw();
    let root = raw
        .geometry
        .iter()
        .position(|r| r.def_index.is_none())
        .unwrap();
    for p in &mut raw.geometry[root].placed {
        p.pid = 500;
    }
    for row in &mut raw.instances {
        row.pid = 500;
    }
    raw.scenes[0].hidden_entities = vec![500];
    let mut m = Model::from_raw(raw);
    let scene_id = m.scenes().next().unwrap();
    let _ = scene;
    let ids: Vec<_> = m.instances(Entities::Root).collect();
    step!(m, m.instance_mut(ids[1]).unwrap().set_name("second"));
    let new = m.instance(ids[1]).unwrap().persistent_id();
    assert_ne!(new, 500);
    assert_eq!(m.instance(ids[0]).unwrap().persistent_id(), 500);
    let hidden = &m.as_raw().scenes[0].hidden_entities;
    assert!(hidden.contains(&500) && hidden.contains(&new));
    assert_eq!(m.scene(scene_id).unwrap().hidden_entities().len(), 2);
}

/// C4: a zero id is replaced before anything refers to it.
#[test]
fn an_entity_with_no_id_gets_one_when_referred_to() {
    let mut m = Model::new();
    let part = step!(m, m.add_definition("P", DefinitionKind::Component));
    step!(m, m.add_instance(Entities::Root, part, Transform::IDENTITY));
    step!(m, m.add_scene("S"));
    let mut raw = m.into_raw();
    for run in &mut raw.geometry {
        for p in &mut run.placed {
            p.pid = 0;
        }
    }
    for row in &mut raw.instances {
        row.pid = 0;
    }
    assert_eq!(raw.check_coherent(), Ok(()));
    let mut m = Model::from_raw(raw);
    let scene = m.scenes().next().unwrap();
    let instance = m.instances(Entities::Root).next().unwrap();
    step!(
        m,
        m.scene_mut(scene)
            .unwrap()
            .set_hidden_entities(Some(&[EntityId::Instance(instance)]))
    );
    let pid = m.instance(instance).unwrap().persistent_id();
    assert_ne!(pid, 0);
    assert_eq!(m.as_raw().scenes[0].hidden_entities, [pid]);
}

/// C6: a setter does nothing only when the part, its bit and its style
/// name are already as the call would leave them. A file's scene can
/// disagree with itself.
#[test]
fn a_scene_setter_mends_a_bit_or_a_name_that_disagrees() {
    use SceneProperties as P;
    let mut m = Model::new();
    step!(m, m.add_style("A", RenderingOptions::sketchup_default()));
    let scene = step!(m, m.add_scene("S"));
    let mut x = m.scene_mut(scene).unwrap();
    x.set_camera(Some(Camera::default())).unwrap();
    x.set_shadows(Some(Default::default())).unwrap();
    x.set_axes(Some(Default::default())).unwrap();
    x.set_rendering(Some(RenderingOptions::sketchup_default()))
        .unwrap();
    let full = m.into_raw();
    let parts = P::CAMERA | P::SHADOWS | P::AXES | P::STYLE_AND_FOG;
    // The parts held with their bits clear.
    let mut clear = full.clone();
    clear.scenes[0].saved.0 &= !parts;
    // The bits set with no parts.
    let mut bare = full.clone();
    bare.scenes[0].camera = None;
    bare.scenes[0].shadows = None;
    bare.scenes[0].axes = None;
    bare.scenes[0].rendering = None;

    let mut m = Model::from_raw(clear);
    let scene = m.scenes().next().unwrap();
    let r = m.scene(scene).unwrap();
    let (camera, shadows) = (r.camera(), r.shadows().cloned());
    let (axes, rendering) = (r.axes(), r.rendering().cloned());
    let mut x = m.scene_mut(scene).unwrap();
    x.set_camera(camera).unwrap();
    x.set_shadows(shadows).unwrap();
    x.set_axes(axes).unwrap();
    x.set_rendering(rendering).unwrap();
    coherent(&m);
    assert_eq!(m.as_raw().scenes[0].saved.0 & parts, parts);

    let mut m = Model::from_raw(bare.clone());
    let scene = m.scenes().next().unwrap();
    let mut x = m.scene_mut(scene).unwrap();
    x.set_camera(None).unwrap();
    x.set_shadows(None).unwrap();
    x.set_axes(None).unwrap();
    x.set_rendering(None).unwrap();
    coherent(&m);
    assert_eq!(m.as_raw().scenes[0].saved.0 & parts, 0);

    // A name with no settings: `set_rendering(None)` clears it.
    let mut named = bare;
    named.scenes[0].style = Some("A".into());
    named.scenes[0].saved.0 &= !P::STYLE_AND_FOG;
    let mut m = Model::from_raw(named.clone());
    let scene = m.scenes().next().unwrap();
    step!(m, m.scene_mut(scene).unwrap().set_rendering(None));
    assert_eq!(m.as_raw().scenes[0].style, None);

    // The style the scene names, with no settings of its own yet.
    let mut m = Model::from_raw(named.clone());
    let scene = m.scenes().next().unwrap();
    let held = m.styles().next().unwrap();
    step!(m, m.scene_mut(scene).unwrap().set_style(Some(held)));
    let s = &m.as_raw().scenes[0];
    assert!(s.rendering.is_some() && s.saved.0 & P::STYLE_AND_FOG != 0);

    // A name that no style has.
    named.scenes[0].style = Some("gone".into());
    let mut m = Model::from_raw(named);
    let scene = m.scenes().next().unwrap();
    step!(m, m.scene_mut(scene).unwrap().set_style(None));
    assert_eq!(m.as_raw().scenes[0].style, None);

    // A page with no entry saves the environment, with none; asked to
    // save none, it no longer saves the property.
    let mut raw = full;
    raw.features.scene_environment.clear();
    let mut m = Model::from_raw(raw);
    let scene = m.scenes().next().unwrap();
    assert!(m.scene(scene).unwrap().saves_environment());
    step!(m, m.scene_mut(scene).unwrap().set_environment(None));
    assert!(!m.scene(scene).unwrap().saves_environment());
}

/// D1: a placement that no longer leads to an anchored entity leaves a
/// point where the entity was.
#[test]
fn an_anchor_through_a_redefined_instance_is_detached() {
    let mut m = Model::new();
    let a = step!(m, m.add_definition("A", DefinitionKind::Component));
    let b = step!(m, m.add_definition("B", DefinitionKind::Component));
    let edge = step!(
        m,
        m.add_edge(Entities::Definition(a), [1.0, 2.0, 3.0], [4.0, 2.0, 3.0])
    );
    let vertex = m.edge(edge).unwrap().ends()[0];
    let i = step!(
        m,
        m.add_instance(Entities::Root, a, Transform::translation([5.0, 0.0, 0.0]))
    );
    let anchor = Anchor::Vertex {
        entity: EntityId::Vertex(vertex),
        path: vec![i],
    };
    let text = step!(
        m,
        m.add_text(Entities::Root, "x", anchor, TextData::default())
    );
    step!(m, m.instance_mut(i).unwrap().set_definition(b));
    let Anchor::Point(p) = m.text(text).unwrap().anchor() else {
        panic!("{:?}", m.text(text).unwrap().anchor());
    };
    for (got, want) in p.iter().zip([6.0, 2.0, 3.0]) {
        assert!((got - want).abs() < 1e-9, "{p:?}");
    }
}

/// The variant, path lengths and points of an anchor, apart from handles.
fn described(m: &Model, anchor: Anchor) -> String {
    let round = |p: [f64; 3]| p.map(|c| (c * 1e4).round() as i64);
    let ends = |e: EntityId| match e {
        EntityId::Edge(id) => m
            .edge(id)
            .unwrap()
            .ends()
            .map(|v| round(m.point(v).unwrap())),
        other => panic!("{other:?}"),
    };
    match anchor {
        Anchor::Vertex {
            entity: EntityId::Vertex(v),
            path,
        } => format!("vertex {:?} {}", round(m.point(v).unwrap()), path.len()),
        Anchor::EdgeMidpoint { entity, path } => {
            format!("midpoint {:?} {}", ends(entity), path.len())
        }
        Anchor::EdgesMeet {
            first,
            first_path,
            second,
            second_path,
            point,
        } => format!(
            "meet {:?} {} {:?} {} {:?}",
            ends(first),
            first_path.len(),
            ends(second),
            second_path.len(),
            round(point)
        ),
        other => panic!("{other:?}"),
    }
}

/// What the accessors give of the anchors of the annotations in `D`.
fn anchors_in_d(m: &Model) -> Vec<String> {
    let d = m
        .definitions()
        .find(|&d| m.definition(d).unwrap().name() == "D")
        .unwrap();
    let within = Entities::Definition(d);
    let mut out = Vec::new();
    for id in m.texts(within) {
        out.push(described(m, m.text(id).unwrap().anchor()));
    }
    for id in m.dimensions(within) {
        let x = m.dimension(id).unwrap();
        out.push(described(m, x.start()));
        out.push(described(m, x.end()));
    }
    out
}

/// A definition `D` with annotations on its own entities, placed
/// `placements` times.
fn annotated_definition(placements: u32) -> Model {
    let mut m = Model::new();
    let d = step!(m, m.add_definition("D", DefinitionKind::Component));
    let within = Entities::Definition(d);
    let first = step!(m, m.add_edge(within, [0.0; 3], [10.0, 0.0, 0.0]));
    let second = step!(m, m.add_edge(within, [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]));
    for n in 0..placements {
        let at = Transform::translation([20.0 * f64::from(n), 5.0, 0.0]);
        step!(m, m.add_instance(Entities::Root, d, at));
    }
    let [v0, v1] = m.edge(first).unwrap().ends();
    let vertex = |v| Anchor::Vertex {
        entity: EntityId::Vertex(v),
        path: vec![],
    };
    let midpoint = Anchor::EdgeMidpoint {
        entity: EntityId::Edge(first),
        path: vec![],
    };
    step!(
        m,
        m.add_text(within, "middle", midpoint, TextData::default())
    );
    let meet = Anchor::EdgesMeet {
        first: EntityId::Edge(first),
        first_path: vec![],
        second: EntityId::Edge(second),
        second_path: vec![],
        point: [10.0, 0.0, 0.0],
    };
    step!(
        m,
        m.add_text(within, "corner", meet.clone(), TextData::default())
    );
    step!(
        m,
        m.add_dimension(within, vertex(v0), vertex(v1), DimensionData::default())
    );
    step!(
        m,
        m.add_dimension(within, meet, vertex(v0), DimensionData::default())
    );
    m
}

/// D2: both containers read such an anchor back from the definition.
#[test]
fn an_anchor_inside_a_placed_definition_reads_back_from_both_containers() {
    for placements in [1, 2] {
        let m = annotated_definition(placements);
        for release in [Release::R2017, Release::LATEST] {
            let want = anchors_in_d(&m);
            assert_eq!(want.len(), 6);
            let read = write(&m, release);
            assert_eq!(read.check_coherent(), Ok(()), "{release:?} {placements}");
            let got = anchors_in_d(&Model::from_raw(read));
            assert_eq!(got, want, "{release:?} {placements}");
        }
    }
}

/// F6: redefining the placement a stored path runs through on its way to
/// the definition detaches nothing: the entity is still in it.
#[test]
fn an_anchor_stored_from_the_root_stays_when_that_placement_is_redefined() {
    // SketchUp's archive files may store the path from the root.
    let mut raw = write(&annotated_definition(1), Release::LATEST);
    let step = raw
        .geometry
        .iter()
        .find(|r| r.def_index.is_none())
        .unwrap()
        .placed[0]
        .pid;
    let anchors = raw.texts.iter_mut().map(|t| &mut t.anchor).chain(
        raw.dimensions
            .iter_mut()
            .flat_map(|d| [&mut d.start, &mut d.end]),
    );
    for a in anchors {
        if a.entity.is_some() {
            a.path = vec![step];
        }
        if a.second.is_some() {
            a.second_path = vec![step];
        }
    }
    let mut m = Model::from_raw(raw);
    let want = anchors_in_d(&m);
    let other = step!(m, m.add_definition("B", DefinitionKind::Component));
    let placement = m.instances(Entities::Root).next().unwrap();
    step!(m, m.instance_mut(placement).unwrap().set_definition(other));
    // Variants and empty paths are part of what is compared.
    assert_eq!(anchors_in_d(&m), want);
}

#[test]
fn anchors_on_instances_take_a_placement_path() {
    let mut m = Model::new();
    let part = step!(m, m.add_definition("P", DefinitionKind::Component));
    let instance = step!(m, m.add_instance(Entities::Root, part, Transform::IDENTITY));
    let inside = step!(
        m,
        m.add_guide_point(Entities::Definition(part), [1.0, 0.0, 0.0])
    );
    let anchor = |path: Vec<_>| Anchor::Vertex {
        entity: EntityId::GuidePoint(inside),
        path,
    };
    let wrong = m.add_text(Entities::Root, "t", anchor(vec![]), TextData::default());
    assert_eq!(wrong.unwrap_err().kind(), ErrorKind::NoSuchEntity);
    coherent(&m);
    let text = step!(
        m,
        m.add_text(
            Entities::Root,
            "t",
            anchor(vec![instance]),
            TextData::default()
        )
    );
    assert_eq!(m.text(text).unwrap().anchor(), anchor(vec![instance]));
    let raw = &m.as_raw().texts[0].anchor;
    assert_eq!(raw.kind, 2);
    assert_eq!(raw.path.len(), 1);
}

#[test]
fn snaps_are_written_to_the_archive_container() {
    let mut m = Model::new();
    let mut data = SnapData::default();
    data.position = [1.0, 2.0, 3.0];
    let part = step!(m, m.add_definition("P", DefinitionKind::Component));
    step!(m, m.add_instance(Entities::Root, part, Transform::IDENTITY));
    let snap = step!(m, m.add_snap(Some(part), data.clone()));
    assert_eq!(m.snap(snap).unwrap().definition(), Some(part));
    step!(m, m.add_snap(None, data));
    let read = write(&m, Release::LATEST);
    assert_eq!(read.features.snaps.len(), 2);
}

// A1: the rows stay in run order, so an insertion before other
// placements leaves each name and hatch where it was.

/// Every placement, the model's own first, then each definition's.
fn placements(m: &Model) -> Vec<InstanceId> {
    std::iter::once(Entities::Root)
        .chain(m.definitions().map(Entities::Definition))
        .flat_map(|w| m.instances(w))
        .collect()
}

fn names_of(m: &Model) -> Vec<String> {
    placements(m)
        .into_iter()
        .map(|i| m.instance(i).unwrap().name().to_string())
        .collect()
}

fn corpus_files(dirs: &[&str]) -> Vec<String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut out = Vec::new();
    for dir in dirs {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            if name.ends_with(".skp") {
                out.push(format!("{dir}/{name}"));
            }
        }
    }
    out.sort();
    out
}

/// Adds a placement of a new definition into the first definition that
/// holds one, in every file of `dirs` with named placements, and checks
/// that every earlier name stays.
fn names_survive_an_insertion(dirs: &[&str]) {
    let (mut tried, mut in_several_runs) = (0, 0);
    for name in corpus_files(dirs) {
        let mut m = Model::parse(&common::corpus_bytes(&name)).unwrap();
        let before: Vec<_> = placements(&m)
            .into_iter()
            .map(|i| (i, m.instance(i).unwrap().name().to_string()))
            .collect();
        let holder = m
            .definitions()
            .find(|&d| m.instances(Entities::Definition(d)).next().is_some());
        let (Some(holder), true) = (holder, before.iter().any(|x| !x.1.is_empty())) else {
            continue;
        };
        tried += 1;
        let runs = std::iter::once(Entities::Root)
            .chain(m.definitions().map(Entities::Definition))
            .filter(|&w| {
                m.instances(w)
                    .any(|i| !m.instance(i).unwrap().name().is_empty())
            })
            .count();
        in_several_runs += usize::from(runs > 1);

        let new = step!(m, m.add_definition("New", DefinitionKind::Component));
        step!(
            m,
            m.add_instance(Entities::Definition(holder), new, Transform::IDENTITY)
        );
        for (id, was) in &before {
            assert_eq!(m.instance(*id).unwrap().name(), was, "{name}");
        }
        let again = Model::from_raw(m.clone().into_raw());
        assert_eq!(names_of(&again), names_of(&m), "{name}");
    }
    assert!(
        tried > 0 && in_several_runs > 0,
        "{tried} {in_several_runs}"
    );
}

#[test]
fn an_insertion_keeps_the_names_of_an_archive_file() {
    names_survive_an_insertion(&["2021", "2022", "2023", "2024", "2025", "2026", "2027"]);
}

#[test]
fn an_insertion_keeps_the_names_of_a_stream_file() {
    names_survive_an_insertion(&["2017"]);
}

/// Each hatched placement's persistent id and pattern name.
fn hatched(m: &RawModel) -> Vec<(u32, String)> {
    let mut out: Vec<_> = m
        .features
        .instance_hatch
        .iter()
        .map(|&(row, pattern)| {
            let name = m.features.hatch_patterns[pattern].name.clone();
            (m.instances[row].pid, name)
        })
        .collect();
    out.sort();
    out
}

#[test]
fn an_insertion_keeps_instance_hatches() {
    for name in ["2027/g-group-hatch.skp", "2027/i-group-hatch2.skp"] {
        let mut m = Model::parse(&common::corpus_bytes(name)).unwrap();
        let before: Vec<_> = placements(&m)
            .into_iter()
            .map(|i| (i, m.instance(i).unwrap().hatch()))
            .collect();
        let want = hatched(m.as_raw());
        let &(target, _) = before.iter().find(|x| x.1.is_some()).unwrap();
        // Into the hatched placement's own definition: where that run
        // comes before the model's own, the hatched row moves.
        let group = m.instance(target).unwrap().definition().unwrap();
        let new = step!(m, m.add_definition("New", DefinitionKind::Component));
        step!(
            m,
            m.add_instance(Entities::Definition(group), new, Transform::IDENTITY)
        );
        for &(id, was) in &before {
            assert_eq!(m.instance(id).unwrap().hatch(), was, "{name}");
        }
        assert_eq!(hatched(m.as_raw()), want, "{name}");
        assert_eq!(hatched(&write(&m, Release::LATEST)), want, "{name}");
    }
}

#[test]
fn a_shared_id_keeps_the_name_on_its_placement() {
    let place = |defref: u32, pid: u32, x: f64| PlacedInstance {
        pid,
        defref,
        transform: Transform::translation([x, 0.0, 0.0]).0,
        ..Default::default()
    };
    let mut raw = RawModel::default();
    for map in 1..=2u32 {
        raw.definitions.push(Definition {
            name: format!("D{map}"),
            map_index: Some(map as usize),
            ..Default::default()
        });
        raw.definition_links.push((map, map as usize - 1));
    }
    // D1 places D2; the model places D2 twice under one id.
    raw.geometry.push(GeometryRun {
        def_index: Some(1),
        placed: vec![place(2, 101, 0.0)],
        ..Default::default()
    });
    raw.geometry.push(GeometryRun {
        def_index: Some(2),
        ..Default::default()
    });
    raw.geometry.push(GeometryRun {
        placed: vec![place(2, 7, 1.0), place(2, 7, 2.0)],
        ..Default::default()
    });
    let row = |p: &PlacedInstance, name: Option<&str>| Instance {
        pid: p.pid,
        definition: Some("D2".into()),
        defref: p.defref,
        offset: 0,
        translation_m: [p.transform[9] / 39.37007874015748, 0.0, 0.0],
        transform: p.transform,
        material: Some(p.material),
        name: name.map(str::to_string),
        is_group: Some(p.is_group),
        hidden: Some(p.hidden),
        layer: Some(p.layer),
        slot: None,
        guid: p.guid.clone(),
        casts_shadows: Some(p.casts_shadows),
        receives_shadows: Some(p.receives_shadows),
        locked: Some(p.locked),
    };
    let rows = vec![
        row(&raw.geometry[0].placed[0], None),
        row(&raw.geometry[2].placed[0], None),
        row(&raw.geometry[2].placed[1], Some("b")),
    ];
    raw.instances = rows;
    assert_eq!(raw.check_coherent(), Ok(()));

    let mut m = Model::from_raw(raw);
    let holder = m.definitions().next().unwrap();
    let new = step!(m, m.add_definition("New", DefinitionKind::Component));
    step!(
        m,
        m.add_instance(Entities::Definition(holder), new, Transform::IDENTITY)
    );
    let named: Vec<_> = m
        .instances(Entities::Root)
        .map(|i| {
            let x = m.instance(i).unwrap();
            (x.transform().0[9], x.name().to_string())
        })
        .collect();
    assert_eq!(named, [(1.0, String::new()), (2.0, "b".to_string())]);
}

#[test]
fn names_are_made_unique_and_slots_are_the_lowest_free() {
    let mut m = Model::new();
    let a = step!(m, m.add_material("Red", color(200, 0, 0, 255)));
    let b = step!(m, m.add_material("Red", color(0, 200, 0, 128)));
    let c = step!(m, m.add_material("", color(0, 0, 0, 255)));
    let d = step!(m, m.add_material("", color(0, 0, 0, 255)));
    let names: Vec<_> = [a, b, c, d]
        .map(|i| m.material(i).unwrap().name().to_string())
        .into();
    assert_eq!(names, ["Red", "Red#1", "Material", "Material#1"]);
    assert_eq!(m.material(b).unwrap().opacity(), 128.0 / 255.0);
    let slots = |m: &Model| {
        let links = &m.as_raw().material_links;
        links.iter().map(|l| l.0).collect::<Vec<_>>()
    };
    assert_eq!(slots(&m), [1, 2, 3, 4]);
    step!(m, m.remove_material(b));
    let e = step!(m, m.add_material("Red", color(1, 2, 3, 255)));
    assert_eq!(m.material(e).unwrap().name(), "Red#1");
    assert_eq!(slots(&m).iter().filter(|&&s| s == 2).count(), 1);

    let layer = step!(m, m.add_layer("Layer0"));
    assert_eq!(m.layer(layer).unwrap().name(), "Layer0#1");
    let tag = step!(m, m.add_layer(""));
    assert_eq!(m.layer(tag).unwrap().name(), "Tag");
    assert!(m.layer(tag).unwrap().visible());
    step!(m, m.layer_mut(tag).unwrap().set_name("Layer0"));
    assert_eq!(m.layer(tag).unwrap().name(), "Layer0#2");

    let group = step!(m, m.add_definition("", DefinitionKind::Group));
    let part = step!(m, m.add_definition("", DefinitionKind::Component));
    assert_eq!(m.definition(group).unwrap().name(), "Group");
    assert_eq!(m.definition(part).unwrap().name(), "Component");
    let scene = step!(m, m.add_scene(""));
    assert_eq!(m.scene(scene).unwrap().name(), "Scene");
    let style = step!(m, m.add_style("", RenderingOptions::sketchup_default()));
    assert_eq!(m.style(style).unwrap().name(), "Style");
    assert_eq!(
        m.add_definition("x", DefinitionKind::Image)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidInput
    );
}

#[test]
fn a_removed_handle_is_refused_and_never_issued_again() {
    let mut m = Model::new();
    let a = step!(m, m.add_material("A", color(1, 1, 1, 255)));
    step!(m, m.remove_material(a));
    let b = step!(m, m.add_material("A", color(1, 1, 1, 255)));
    assert_ne!(a, b);
    assert!(m.material(a).is_none());
    assert!(m.material_mut(a).is_none());
    assert_eq!(
        m.remove_material(a).unwrap_err().kind(),
        ErrorKind::NoSuchEntity
    );
    assert_eq!(
        m.set_current_material(Some(a)).unwrap_err().kind(),
        ErrorKind::NoSuchEntity
    );
    assert_eq!(
        m.remove_layer(m.default_layer()).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
}

#[test]
fn each_row_of_the_scene_table() {
    let mut m = Model::new();
    let scene = step!(m, m.add_scene("S"));
    let layer = step!(m, m.add_layer("L"));
    let part = step!(m, m.add_definition("P", DefinitionKind::Component));
    let instance = step!(m, m.add_instance(Entities::Root, part, Transform::IDENTITY));
    let plane = step!(m, m.add_section_plane(Entities::Root, [0.0, 0.0, 1.0, 0.0]));
    let style = step!(m, m.add_style("Y", RenderingOptions::sketchup_default()));
    let raw = |m: &Model| m.as_raw().scenes[0].clone();
    let bits = |m: &Model| raw(m).saved.0;
    assert_eq!(bits(&m), 0, "add_scene saves nothing");
    assert!(raw(&m).in_animation);
    let x = |m: &mut Model, f: &dyn Fn(&mut Model)| {
        f(m);
        coherent(m);
        (m.as_raw().scenes[0].clone(), m.as_raw().features.clone())
    };
    let id = scene;
    macro_rules! on {
        ($call:ident($($arg:expr),*)) => {
            x(&mut m, &|m| m.scene_mut(id).unwrap().$call($($arg),*).unwrap())
        };
    }
    let has = |s: &skpwright::unstable::raw::Scene, bit: u32| s.saved.0 & bit != 0;
    use SceneProperties as P;

    let (s, _) = on!(set_camera(Some(Camera::default())));
    assert!(s.camera.is_some() && has(&s, P::CAMERA));
    let (s, _) = on!(set_camera(None));
    assert!(s.camera.is_none() && !has(&s, P::CAMERA));
    let (s, _) = on!(set_shadows(Some(Default::default())));
    assert!(s.shadows.is_some() && has(&s, P::SHADOWS));
    let (s, _) = on!(set_shadows(None));
    assert!(s.shadows.is_none() && !has(&s, P::SHADOWS));
    let (s, _) = on!(set_axes(Some(Default::default())));
    assert!(s.axes.is_some() && has(&s, P::AXES));
    let (s, _) = on!(set_axes(None));
    assert!(s.axes.is_none() && !has(&s, P::AXES));

    // A style alone brings its settings as the rendering part.
    let (s, _) = on!(set_style(Some(style)));
    assert_eq!(s.style.as_deref(), Some("Y"));
    assert!(s.rendering.is_some() && has(&s, P::STYLE_AND_FOG));
    let (s, _) = on!(set_style(None));
    assert!(s.style.is_none() && s.rendering.is_some() && has(&s, P::STYLE_AND_FOG));
    let (s, _) = on!(set_style(Some(style)));
    assert!(s.style.is_some());
    let (s, _) = on!(set_rendering(None));
    assert!(s.rendering.is_none() && s.style.is_none() && !has(&s, P::STYLE_AND_FOG));
    let (s, _) = on!(set_rendering(Some(RenderingOptions::sketchup_default())));
    assert!(s.rendering.is_some() && has(&s, P::STYLE_AND_FOG));

    let hidden = P::HIDDEN_GEOMETRY | P::HIDDEN_GEOMETRY_2 | P::HIDDEN_OBJECTS;
    let (s, _) = on!(set_hidden_entities(Some(&[EntityId::Instance(instance)])));
    assert_eq!((s.hidden_entities.len(), s.saved.0 & hidden), (1, hidden));
    let (s, _) = on!(set_hidden_entities(Some(&[])));
    assert_eq!((s.hidden_entities.len(), s.saved.0 & hidden), (0, hidden));
    let (s, _) = on!(set_hidden_entities(None));
    assert_eq!(s.saved.0 & hidden, 0);

    let folder = m.add_layer_folder("F", None).unwrap();
    let refused = m.scene_mut(id).unwrap().set_hidden_folders(&[folder]);
    assert_eq!(refused.unwrap_err().kind(), ErrorKind::InvalidInput);
    let (s, _) = on!(set_hidden_layers(Some(&[layer])));
    assert_eq!(s.hidden_layers, [1]);
    assert!(has(&s, P::VISIBLE_LAYERS));
    let (_, f) = on!(set_hidden_folders(&[folder]));
    assert_eq!(f.scene_pages[0].1.hidden_layer_folders, [0]);
    let (s, f) = on!(set_hidden_layers(None));
    assert!(s.hidden_layers.is_empty() && !has(&s, P::VISIBLE_LAYERS));
    assert!(f
        .scene_pages
        .iter()
        .all(|p| p.1.hidden_layer_folders.is_empty()));

    let (s, _) = on!(set_active_section_planes(Some(&[plane])));
    assert_eq!(s.active_section_planes.len(), 1);
    assert!(has(&s, P::ACTIVE_SECTION_PLANES));
    let (s, _) = on!(set_active_section_planes(None));
    assert!(s.active_section_planes.is_empty() && !has(&s, P::ACTIVE_SECTION_PLANES));

    let environment = m.add_environment(Default::default()).unwrap();
    let (s, f) = on!(set_environment(Some(environment)));
    assert!(has(&s, P::ENVIRONMENT));
    let entry = &f.scene_environment[0].1;
    assert_eq!(entry.environment, Some(0));
    assert!(entry.saved && entry.flag_a && entry.flag_b);
    let (s, f) = on!(set_environment(None));
    assert!(!has(&s, P::ENVIRONMENT));
    // B5: the entry is kept and says the page does not save it.
    let not_saved = |f: &skpwright::unstable::raw::Features| {
        let entry = &f.scene_environment[0].1;
        assert_eq!(entry.environment, None);
        assert!(!entry.saved && !entry.flag_a && !entry.flag_b);
    };
    not_saved(&f);

    // Removing the environment a page names leaves the same form.
    on!(set_environment(Some(environment)));
    m.remove_environment(environment).unwrap();
    coherent(&m);
    not_saved(&m.as_raw().features);
    assert!(!has(&raw(&m), P::ENVIRONMENT));

    // C6: a page with no entry saves the environment, with none; asked
    // to save none, it no longer saves the property.
    let mut held = m.into_raw();
    held.features.scene_environment.clear();
    let mut m = Model::from_raw(held);
    let id = m.scenes().next().unwrap();
    assert!(m.scene(id).unwrap().saves_environment());
    step!(m, m.scene_mut(id).unwrap().set_environment(None));
    assert!(!m.scene(id).unwrap().saves_environment());
}

/// R6.4: the current-style record follows a rename and a change of the
/// active style.
#[test]
fn a_style_rename_is_followed_by_scenes_and_the_current_style() {
    let mut m = Model::new();
    let a = step!(m, m.add_style("A", RenderingOptions::sketchup_default()));
    step!(m, m.add_style("B", RenderingOptions::sketchup_default()));
    step!(m, m.set_active_style(Some(a)));
    let scene = step!(m, m.add_scene("S"));
    step!(m, m.scene_mut(scene).unwrap().set_style(Some(a)));
    let mut raw = m.into_raw();
    raw.features.current_style = Some(skpwright::CurrentStyle {
        name: "A_1".into(),
        ..Default::default()
    });
    let mut m = Model::from_raw(raw);
    let (a, b) = {
        let ids: Vec<_> = m.styles().collect();
        (ids[0], ids[1])
    };
    let _ = b;
    step!(m, m.style_mut(a).unwrap().set_name("C"));
    assert_eq!(m.as_raw().scenes[0].style.as_deref(), Some("C"));
    assert_eq!(m.current_style().unwrap().name, "C_1");
    step!(m, m.set_active_style(Some(b)));
    assert_eq!(m.current_style().unwrap().name, "B_1");
    step!(m, m.remove_style(b));
    assert_eq!(m.current_style().unwrap().name, "C_1");
    step!(m, m.remove_style(a));
    assert!(m.current_style().is_none());
}

/// The persistent ids a model holds, of its entities and of the lists they
/// are in, with the annotations.
fn pids_held(m: &Model) -> Vec<u32> {
    let r = m.as_raw();
    let mut out = Vec::new();
    for g in &r.geometry {
        out.extend(g.mesh.vertex_pids.iter().copied());
        out.extend(g.mesh.faces.iter().map(|x| x.pid));
        out.extend(g.mesh.edges.iter().map(|x| x.pid));
        out.extend(g.curves.iter().map(|x| x.pid));
        out.extend(g.placed.iter().map(|x| x.pid));
        out.extend(g.images.iter().map(|x| x.pid));
        out.extend(g.sections.iter().map(|x| x.pid));
        out.extend(g.guide_points.iter().map(|x| x.pid));
        out.extend(g.polylines.iter().map(|x| x.pid));
    }
    out.extend(r.guides.iter().map(|x| x.pid));
    out.extend(r.texts.iter().map(|x| x.pid));
    out.extend(r.dimensions.iter().map(|x| x.pid));
    out
}

/// The values of `a` that `b` does not hold, one for each.
fn not_in(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut left = b.to_vec();
    let mut out = Vec::new();
    for &x in a {
        match left.iter().position(|&y| y == x) {
            Some(i) => {
                left.swap_remove(i);
            }
            None => out.push(x),
        }
    }
    out
}

/// After an add past the greatest id: the model is coherent, what it held
/// is still held, and no new id is `u32::MAX`.
#[track_caller]
fn fresh(m: &Model, before: &[u32], what: &str) {
    coherent(m);
    let now = pids_held(m);
    assert!(not_in(before, &now).is_empty(), "{what}: an id changed");
    let new = not_in(&now, before);
    assert!(!new.contains(&u32::MAX), "{what}: {new:?}");
}

/// H3: once the greatest persistent id is taken, whatever needs a new one
/// takes a free id below it, never `u32::MAX`, and what is held keeps its id.
#[test]
fn an_add_past_the_greatest_id_takes_a_gap() {
    let root = Entities::Root;
    for left in [0, 1, 5] {
        let mut m = Model::new();
        m.add_definition("D", DefinitionKind::Component).unwrap();
        m.add_definition("E", DefinitionKind::Component).unwrap();
        m.add_edge(root, [0.0; 3], [10.0, 0.0, 0.0]).unwrap();
        let mut raw = m.into_raw();
        for run in &mut raw.geometry {
            for edge in &mut run.mesh.edges {
                edge.pid = u32::MAX - left;
            }
        }
        let mut m = Model::from_raw(raw);
        let [d, e] = ["D", "E"].map(|n| {
            let mut all = m.definitions();
            all.find(|&x| m.definition(x).unwrap().name() == n).unwrap()
        });
        let t = Transform::IDENTITY;
        let before = pids_held(&m);
        m.add_image(root, png(), [1.0, 1.0], t).unwrap();
        fresh(&m, &before, "image");
        let edge = m.edges(root).next().unwrap();
        let p = Anchor::Point([0.0; 3]);
        let before = pids_held(&m);
        m.add_edge(root, [0.0; 3], [0.0, 5.0, 0.0]).unwrap();
        fresh(&m, &before, "edge");
        let ring = [[0.0; 3], [10.0, 0.0, 0.0], [10.0, 9.0, 0.0]];
        let before = pids_held(&m);
        m.add_face(root, &ring, &[]).unwrap();
        fresh(&m, &before, "face");
        let before = pids_held(&m);
        m.add_curve(root, &[edge], None).unwrap();
        fresh(&m, &before, "curve");
        let before = pids_held(&m);
        m.add_guide(root, [0.0; 3], [1.0, 0.0, 0.0], GuideData::default())
            .unwrap();
        fresh(&m, &before, "guide");
        let before = pids_held(&m);
        m.add_guide_point(root, [0.0; 3]).unwrap();
        fresh(&m, &before, "guide point");
        let before = pids_held(&m);
        m.add_section_plane(root, [0.0, 0.0, 1.0, 0.0]).unwrap();
        fresh(&m, &before, "section plane");
        let before = pids_held(&m);
        m.add_polyline(root, &ring).unwrap();
        fresh(&m, &before, "polyline");
        let before = pids_held(&m);
        m.add_instance(root, d, t).unwrap();
        fresh(&m, &before, "instance");
        let before = pids_held(&m);
        m.add_group(root, "g", t).unwrap();
        fresh(&m, &before, "group");
        let before = pids_held(&m);
        m.add_text(root, "t", p.clone(), TextData::default())
            .unwrap();
        fresh(&m, &before, "text");
        let before = pids_held(&m);
        m.add_dimension(root, p.clone(), p, DimensionData::default())
            .unwrap();
        fresh(&m, &before, "dimension");
        let before = pids_held(&m);
        m.add_snap(None, SnapData::default()).unwrap();
        fresh(&m, &before, "snap");
        let mut data = ProcedureData::default();
        data.results = vec![ProcedureResult::default()];
        data.results[0].definition = Some(e);
        let before = pids_held(&m);
        m.add_procedure(d, data).unwrap();
        fresh(&m, &before, "procedure");
        // One that needs no id is still made, and one that is there given.
        assert_eq!(m.add_edge(root, [0.0; 3], [10.0, 0.0, 0.0]).unwrap(), edge);
        m.add_definition("F", DefinitionKind::Component).unwrap();
        m.make_persistent_ids_unique();
        coherent(&m);
    }
}

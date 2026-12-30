//! The bodies of the hostile-input checks, shared by the fuzz targets and
//! the robustness test. Uses only `skpwright` (feature `unstable`) and
//! `std`.
//!
//! A body takes the fuzzer's bytes and calls the library. A panic, a stack
//! overflow, a failed assertion, a timeout or running out of memory is a
//! find; a typed error is not.
//!
//! The input of [`json`] is the text of a JSON document. After a 0 byte,
//! which no JSON text holds, may come the packed values of its carried
//! section, which are then sealed and put into the document: a section that
//! is changed in the text fails its checksum, so what reads the values is
//! never reached that way.
//!
//! The first byte of the input of [`parse`], [`roundtrip`] and [`use_model`]
//! selects a framing:
//!
//! - 0: the rest is the file;
//! - 1: the rest is `model.dat` in an archive beside the other entries of a
//!   template file;
//! - 2: the next byte chooses an entry of a template, and the rest replaces
//!   its content. Below [`EXTRA`] it counts the entries of the first
//!   template but `model.dat`; from [`EXTRA`] on, the hatch pattern and
//!   environment entries of two further templates;
//! - anything else is read as 0.
//!
//! Wrapping is needed because a mutated archive almost always fails its
//! CRC, so the archive reader's record code is never reached.

// Each includer uses some of the bodies.
#![allow(dead_code)]

use std::borrow::Cow;
use std::sync::OnceLock;

use skpwright::unstable::undecoded::Ledger;
use skpwright::unstable::{ArchiveDocument, StreamDocument};
use skpwright::*;

/// The stack each body runs on.
pub const STACK: usize = 512 << 10;

/// The limits of every read in a body: at these no input may take long or
/// much memory.
pub fn fuzz_limits() -> ReadOptions {
    ReadOptions::new().work(1 << 24).memory(256 << 20)
}

/// Run `body` on a thread with a [`STACK`]-byte stack.
pub fn on_small_stack(data: &[u8], body: fn(&[u8])) {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, || body(data))
            .expect("spawning the body's thread");
        if let Err(panic) = thread.join() {
            std::panic::resume_unwind(panic);
        }
    });
}

/// [`on_small_stack`] for a fuzz target, keeping the input in
/// `<artifacts>/running-<process id>` until the body returns.
///
/// A stack overflow kills the process before the fuzzer can write an
/// artifact, so this file is then the only copy of the input.
pub fn fuzz_one(artifacts: &str, data: &[u8], body: fn(&[u8])) {
    let kept = std::path::Path::new(artifacts).join(format!("running-{}", std::process::id()));
    std::fs::create_dir_all(artifacts).expect("creating the artifact directory");
    std::fs::write(&kept, data).expect("keeping the input");
    on_small_stack(data, body);
    std::fs::remove_file(&kept).expect("removing the kept input");
}

// ---------------------------------------------------------------- framing

const TEMPLATE: &[u8] = include_bytes!("../../../../corpus/2027/n-style-edge-colour-restored.skp");

/// The templates whose entries under the prefix framing byte 2 offers from
/// [`EXTRA`] on: no committed file holds both a hatch pattern and an
/// environment.
const EXTRA_TEMPLATES: [(&[u8], &str); 2] = [
    (
        include_bytes!("../../../../corpus/2027/i-hatch-texture.skp"),
        "hatchpatterns/",
    ),
    (
        include_bytes!("../../../../corpus/2027/g-env.skp"),
        "environments/",
    ),
];

/// The first byte 2 value that names an entry of [`EXTRA_TEMPLATES`].
pub const EXTRA: u8 = 0xE0;

struct Template {
    /// Everything before the ZIP archive.
    header: Vec<u8>,
    entries: Vec<(String, Vec<u8>)>,
}

fn template() -> &'static Template {
    static TEMPLATE_PARTS: OnceLock<Template> = OnceLock::new();
    TEMPLATE_PARTS.get_or_init(|| open_template(TEMPLATE))
}

fn open_template(file: &[u8]) -> Template {
    let start = file
        .windows(4)
        .position(|w| w == b"PK\x03\x04")
        .expect("the template is an archive");
    let doc = ArchiveDocument::open(file).expect("the template opens");
    let entries = doc
        .entry_names()
        .into_iter()
        .map(|name| {
            let content = doc.entry(name).expect("a listed entry");
            (name.to_string(), content.to_vec())
        })
        .collect();
    Template {
        header: file[..start].to_vec(),
        entries,
    }
}

/// The entries framing byte 2 offers from [`EXTRA`] on, each with its
/// template, in the order of [`EXTRA_TEMPLATES`] and of each directory.
fn extras() -> &'static [(Template, String)] {
    static EXTRAS: OnceLock<Vec<(Template, String)>> = OnceLock::new();
    EXTRAS.get_or_init(|| {
        let mut out = Vec::new();
        for (file, prefix) in EXTRA_TEMPLATES {
            let names: Vec<String> = open_template(file)
                .entries
                .into_iter()
                .map(|(name, _)| name)
                .filter(|name| name.starts_with(prefix))
                .collect();
            out.extend(names.into_iter().map(|name| (open_template(file), name)));
        }
        out
    })
}

/// CRC-32 (IEEE 802.3), as ZIP stores it.
fn crc32(data: &[u8]) -> u32 {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *slot = c;
        }
        t
    });
    !data.iter().fold(!0u32, |c, &b| {
        table[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8)
    })
}

/// The template's header followed by a ZIP of stored entries: the
/// template's, with the content of `replaced` swapped for `content`.
fn wrap(t: &Template, replaced: &str, content: &[u8]) -> Vec<u8> {
    let mut out = t.header.clone();
    let base = out.len();
    let mut directory = Vec::new();
    for (name, own) in &t.entries {
        let data: &[u8] = if name == replaced { content } else { own };
        let local = (out.len() - base) as u32;
        let crc = crc32(data).to_le_bytes();
        let len = (data.len() as u32).to_le_bytes();
        let name_len = (name.len() as u16).to_le_bytes();

        out.extend(b"PK\x03\x04");
        out.extend([20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        out.extend(crc);
        out.extend(len);
        out.extend(len);
        out.extend(name_len);
        out.extend([0, 0]);
        out.extend(name.as_bytes());
        out.extend(data);

        directory.extend(b"PK\x01\x02");
        directory.extend([20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        directory.extend(crc);
        directory.extend(len);
        directory.extend(len);
        directory.extend(name_len);
        directory.extend([0; 12]);
        directory.extend(local.to_le_bytes());
        directory.extend(name.as_bytes());
    }
    let offset = (out.len() - base) as u32;
    let count = (t.entries.len() as u16).to_le_bytes();
    out.extend(&directory);
    out.extend(b"PK\x05\x06");
    out.extend([0, 0, 0, 0]);
    out.extend(count);
    out.extend(count);
    out.extend((directory.len() as u32).to_le_bytes());
    out.extend(offset.to_le_bytes());
    out.extend([0, 0]);
    out
}

/// The file an input stands for.
pub fn framed(input: &[u8]) -> Cow<'_, [u8]> {
    let Some((&framing, rest)) = input.split_first() else {
        return Cow::Borrowed(input);
    };
    match framing {
        1 => Cow::Owned(wrap(template(), "model.dat", rest)),
        2 => {
            let Some((&which, rest)) = rest.split_first() else {
                return Cow::Borrowed(rest);
            };
            if which >= EXTRA {
                let extras = extras();
                let (t, name) = &extras[usize::from(which - EXTRA) % extras.len()];
                return Cow::Owned(wrap(t, name, rest));
            }
            let others: Vec<&str> = template()
                .entries
                .iter()
                .map(|(name, _)| name.as_str())
                .filter(|&name| name != "model.dat")
                .collect();
            let name = others[usize::from(which) % others.len()];
            Cow::Owned(wrap(template(), name, rest))
        }
        _ => Cow::Borrowed(rest),
    }
}

// ------------------------------------------------------------------ parse

/// Every bytes entry point, and the `unstable` calls the CLI makes.
pub fn parse(input: &[u8]) {
    let data = framed(input);
    let data: &[u8] = &data;
    let _ = detect_container(data);
    let limits = fuzz_limits();
    let _ = inspect_with(data, &limits);
    let _ = verify_with(data, &limits);
    let _ = repack_with(data, &limits);
    let model = Model::parse_with(data, &limits);
    let _ = Document::parse_with(data, &limits);
    // The ledger takes no limits and reads at the defaults, so it gets only
    // what reads within the limits here.
    if model.is_ok() {
        let _ = Ledger::default().add("input", data);
    }

    let _ = skpwright::unstable::header_info(data);
    let _ = skpwright::unstable::is_8bit_form(data);
    let _ = skpwright::unstable::inventory_with(data, &limits);
    let _ = skpwright::unstable::records_with(data, &limits);
    let _ = StreamDocument::open_with(data, &limits);
    if let Ok(mut doc) = ArchiveDocument::open_with(data, &limits) {
        let _ = doc.write();
        let _ = doc.notes();
        if let Ok(tree) = doc.tree() {
            let _ = tree.to_bytes();
            doc.set_tree(&tree);
            let _ = doc.write();
        }
    }
}

// -------------------------------------------------------------- roundtrip

/// Sixteen times [`fuzz_limits`], to read back what a body wrote.
fn reread_limits() -> ReadOptions {
    ReadOptions::new().work(16 << 24).memory(16 * (256 << 20))
}

/// Parse, write at the model's own release and at the latest, and parse
/// each result.
pub fn roundtrip(input: &[u8]) {
    let data = framed(input);
    let Ok(model) = Model::parse_with(&data, &fuzz_limits()) else {
        return;
    };
    let own = model.release();
    let latest = (own != Some(Release::LATEST)).then_some(Release::LATEST);
    for release in own.into_iter().chain(latest) {
        // A refusal to write is an answer.
        let Ok(written) = model.to_bytes(&WriteOptions::new().release(release)) else {
            continue;
        };
        if let Err(e) = Model::parse_with(&written.bytes, &reread_limits()) {
            assert!(
                e.kind() == ErrorKind::Limit,
                "written for {release}, not read back: {e}"
            );
        }
    }
}

// -------------------------------------------------------------------- use

/// How many placements `walk` and `placement_count` may visit.
const PLACEMENTS: u64 = 10_000;

/// Parse, then every read-side call on the model and the document.
pub fn use_model(input: &[u8]) {
    let data = framed(input);
    let data: &[u8] = &data;
    if let Ok(model) = Model::parse_with(data, &fuzz_limits()) {
        read_side(&model);
    }
    if let Ok(mut doc) = Document::parse_with(data, &fuzz_limits()) {
        let _ = doc.container();
        let _ = doc.version();
        let _ = doc.release();
        let _ = doc.revision();
        let _ = doc.notes();
        let model = doc.model();
        let _ = doc.verify(data);
        let _ = doc.repack();
        let _ = doc.to_bytes();
        edit_document(&mut doc, model.ok().as_ref());
    }
}

// ------------------------------------------------------------------- json

/// The JSON document an input of [`json`] stands for.
pub fn document(input: &[u8]) -> Option<Cow<'_, str>> {
    let mut parts = input.splitn(2, |&b| b == 0);
    let text = std::str::from_utf8(parts.next()?).ok()?;
    let sealed = parts.next().and_then(|packed| {
        skpwright::unstable::document_with_section(text, packed, &fuzz_limits())
    });
    // A text the section does not go into is loaded as it is.
    Some(sealed.map_or(Cow::Borrowed(text), Cow::Owned))
}

/// Load the input as a JSON document, then every read-side call on the
/// model.
pub fn json(input: &[u8]) {
    let Some(text) = document(input) else {
        return;
    };
    if let Ok(loaded) = Model::from_json_with(&text, &fuzz_limits()) {
        read_side(&loaded.model);
    }
}

/// Each `set_*` once, on an entity the document holds where it has one,
/// then write and read the edited document.
fn edit_document(doc: &mut Document, model: Option<&Model>) {
    let (mut vertex, mut edge, mut instance, mut material) = (None, None, None, None);
    if let Some(m) = model {
        let within =
            std::iter::once(Entities::Root).chain(m.definitions().map(Entities::Definition));
        for w in within {
            vertex = vertex.or_else(|| Some(m.vertex(m.vertices(w).next()?)?.persistent_id()));
            edge = edge.or_else(|| Some(m.edge(m.edges(w).next()?)?.persistent_id()));
            instance =
                instance.or_else(|| Some(m.instance(m.instances(w).next()?)?.persistent_id()));
            if vertex.is_some() && edge.is_some() && instance.is_some() {
                break;
            }
        }
        material = m
            .materials()
            .next()
            .and_then(|id| Some(m.material(id)?.name()));
    }
    // A refusal is an answer, so no result is asserted.
    let _ = doc.set_vertex(vertex.unwrap_or(1), [0.0, 1.0, 2.0]);
    let _ = doc.set_transform(instance.unwrap_or(1), Transform::IDENTITY.0);
    let _ = doc.set_hidden(edge.unwrap_or(1), true);
    let _ = doc.set_material_color(material.unwrap_or("Default"), [1, 2, 3], 0.5);
    let _ = doc.to_bytes();
    let _ = doc.model();
}

fn read_side(m: &Model) {
    let _ = m.container();
    let _ = m.version();
    let _ = m.release();
    let _ = m.revision();
    let _ = m.min_revision();
    let _ = m.guid();
    let _ = m.diagnostics();
    let _ = m.read_in_part();
    let _ = m.save_history();
    let _ = m.features_used();
    let _ = m.thumbnail();
    let _ = m.preview();
    let _ = m.definition_count();
    let _ = m.geometry_run_count();

    document_views(m);
    let definitions: Vec<DefinitionId> = m.definitions().collect();
    let within =
        std::iter::once(Entities::Root).chain(definitions.iter().map(|&d| Entities::Definition(d)));
    for within in within {
        entity_views(m, within);
    }
    for id in definitions {
        let _ = m.attributes(id.into());
        let Some(d) = m.definition(id) else { continue };
        let _ = (d.name(), d.guid(), d.kind(), d.description());
        let _ = (d.source_path(), d.behavior(), d.timestamp(), d.point());
        let _ = (d.thumbnail(), d.thumbnail_camera(), d.entities());
        let _ = d.instances();
        let _ = format!("{d:?}");
    }

    let mut walk = m.walk(PLACEMENTS);
    for visit in walk.by_ref() {
        let _ = (visit.instance(), visit.transform(), visit.recursive());
        if let Some(face) = visit
            .path()
            .last()
            .and_then(|&i| m.instance(i))
            .and_then(|i| i.definition())
            .and_then(|d| m.faces(Entities::Definition(d)).next())
        {
            let _ = m.effective_material(face, visit.path());
            let _ = m.layers_visible(face.into(), visit.path());
        }
    }
    let _ = walk.truncated();
    let _ = m.placement_count(PLACEMENTS);

    let _ = m.validate();
    let json = m.to_json();
    let _ = m.mesh_json();
    assert!(
        m.clone().to_json() == json,
        "a clone gives different JSON from its original"
    );
    let _ = format!("{m:?}");
    for release in Release::ALL {
        let _ = m.to_bytes(&WriteOptions::new().release(release));
    }
}

fn document_views(m: &Model) {
    for owner in [
        OwnerId::Model,
        OwnerId::RenderingOptions,
        OwnerId::CurrentStyle,
        OwnerId::Axes,
        OwnerId::ShadowInfo,
        OwnerId::Materials,
        OwnerId::Layers,
        OwnerId::Definitions,
        OwnerId::Scenes,
        OwnerId::Styles,
        OwnerId::LineStyles,
        OwnerId::HatchPatterns,
        OwnerId::Environments,
        OwnerId::LineStyle(0),
    ] {
        let _ = m.attributes(owner);
    }
    let _ = (m.camera(), m.rendering(), m.shadows(), m.units(), m.axes());
    let _ = (m.animation(), m.selected_scene(), m.active_style());
    let _ = (m.current_material(), m.current_environment());
    let _ = (
        m.coordinate_reference(),
        m.render_hatch(),
        m.current_style(),
    );
    let _ = (m.geo_location(), m.anti_aliased_textures());
    let _ = (m.text_defaults(), m.dimension_defaults());
    let _ = (m.default_layer(), m.active_layer(), m.procedure_kinds());

    for id in m.materials() {
        let _ = m.attributes(id.into());
        let Some(x) = m.material(id) else { continue };
        let _ = (x.name(), x.color(), x.opacity(), x.colorize_type());
        if let Some(t) = x.texture() {
            let _ = (t.image(), t.file_name(), t.size());
        }
        let _ = (x.jpeg_quality(), x.colorized(), x.texture_average());
        let _ = (x.pbr(), x.hatch());
        let _ = format!("{x:?}");
    }
    for id in m.layers() {
        let _ = m.attributes(id.into());
        let Some(x) = m.layer(id) else { continue };
        let _ = (x.name(), x.visible(), x.color(), x.line_style());
        let _ = (x.page_behavior(), x.folder());
        let _ = format!("{x:?}");
    }
    for id in m.layer_folders() {
        let _ = m.attributes(id.into());
        let Some(x) = m.layer_folder(id) else {
            continue;
        };
        let _ = (x.name(), x.hidden(), x.hidden_on_new_pages());
        let _ = (x.parent(), x.folders(), x.layers());
        let _ = format!("{x:?}");
    }
    for id in m.scenes() {
        let _ = m.attributes(id.into());
        let _ = m.attributes(OwnerId::SceneRendering(id));
        let _ = m.attributes(OwnerId::SceneShadowInfo(id));
        let _ = m.attributes(OwnerId::SceneAxes(id));
        let Some(x) = m.scene(id) else { continue };
        let _ = (x.name(), x.description(), x.saved(), x.camera());
        let _ = (x.rendering(), x.shadows(), x.axes(), x.style());
        let _ = (x.style_name(), x.hidden_entities(), x.hidden_layers());
        let _ = (x.active_section_planes(), x.in_animation(), x.thumbnail());
        let _ = (x.match_photo(), x.page_extras(), x.environment());
        let _ = x.saves_environment();
        let _ = format!("{x:?}");
    }
    for id in m.styles() {
        let _ = m.attributes(id.into());
        let Some(x) = m.style(id) else { continue };
        let _ = (x.name(), x.description(), x.guid(), x.settings());
        let _ = (x.watermarks(), x.strokes(), x.items());
        let _ = format!("{x:?}");
    }
    for id in m.fonts() {
        let Some(x) = m.font(id) else { continue };
        let _ = (x.family(), x.bold(), x.italic(), x.size_pt());
        let _ = (x.model_height(), x.height(), x.data());
        let _ = format!("{x:?}");
    }
    for id in m.watermarks() {
        if let Some(x) = m.watermark(id) {
            let _ = (x.name(), x.data());
            let _ = format!("{x:?}");
        }
    }
    for id in m.classifications() {
        if let Some(x) = m.classification(id) {
            let _ = (x.name(), x.data());
            let _ = format!("{x:?}");
        }
    }
    for id in m.hatch_patterns() {
        let _ = m.attributes(id.into());
        if let Some(x) = m.hatch_pattern(id) {
            let _ = (x.name(), x.data());
            let _ = format!("{x:?}");
        }
    }
    for id in m.environments() {
        if let Some(x) = m.environment(id) {
            let _ = (x.name(), x.data());
            let _ = format!("{x:?}");
        }
    }
    for id in m.snaps() {
        let Some(x) = m.snap(id) else { continue };
        let _ = (x.definition(), x.persistent_id(), x.position(), x.normal());
        let _ = (x.third_axis(), x.x_axis(), x.kind(), x.data());
        let _ = format!("{x:?}");
    }
    for id in m.procedures() {
        let Some(x) = m.procedure(id) else { continue };
        let _ = (x.definition(), x.name(), x.version(), x.flags());
        let _ = (x.parameters(), x.results(), x.data());
        let _ = format!("{x:?}");
    }
}

macro_rules! drawn {
    ($x:ident) => {
        let _ = ($x.persistent_id(), $x.hidden(), $x.casts_shadows());
        let _ = ($x.receives_shadows(), $x.layer());
        let _ = format!("{:?}", $x);
    };
}

fn entity_views(m: &Model, within: Entities) {
    let owned = |id: EntityId| {
        let _ = m.attributes(id.into());
        let _ = m.entities_of(id);
    };
    for id in m.vertices(within) {
        owned(id.into());
        let _ = m.point(id);
        if let Some(x) = m.vertex(id) {
            let _ = (x.point(), x.persistent_id());
        }
    }
    for id in m.edges(within) {
        owned(id.into());
        if let Some(x) = m.edge(id) {
            drawn!(x);
            let _ = (x.ends(), x.curve(), x.soft(), x.smooth(), x.material());
        }
    }
    for id in m.faces(within) {
        owned(id.into());
        let Some(x) = m.face(id) else { continue };
        drawn!(x);
        for ring in std::iter::once(x.outer()).chain(x.holes()) {
            let _ = (ring.len(), ring.is_empty());
            let _ = (ring.vertices().count(), ring.points().count());
        }
        let _ = (x.normal(), x.front_material(), x.back_material());
        let _ = x.texture();
        for (side, material) in [
            (Side::Front, x.front_material()),
            (Side::Back, x.back_material()),
        ] {
            if let Some(map) = material.and_then(|mat| m.uv_map(id, side, mat)) {
                let _ = map.apply([0.0, 0.0, 0.0]);
            }
        }
    }
    for id in m.curves(within) {
        owned(id.into());
        if let Some(x) = m.curve(id) {
            let _ = (x.persistent_id(), x.edges(), x.arc());
        }
    }
    let _ = m.active_section_plane(within);
    for id in m.section_planes(within) {
        owned(id.into());
        if let Some(x) = m.section_plane(id) {
            drawn!(x);
            let _ = (x.plane(), x.name(), x.symbol(), x.material(), x.hatch());
        }
    }
    for id in m.guide_points(within) {
        owned(id.into());
        if let Some(x) = m.guide_point(id) {
            drawn!(x);
            let _ = (x.point(), x.anchor(), x.material());
        }
    }
    for id in m.polylines(within) {
        owned(id.into());
        if let Some(x) = m.polyline(id) {
            drawn!(x);
            let _ = (x.points(), x.material());
        }
    }
    for id in m.instances(within) {
        owned(id.into());
        if let Some(x) = m.instance(id) {
            drawn!(x);
            let _ = (x.name(), x.definition(), x.is_group(), x.transform());
            let _ = (x.material(), x.locked(), x.guid(), x.hatch());
        }
    }
    for id in m.images(within) {
        owned(id.into());
        if let Some(x) = m.image(id) {
            drawn!(x);
            let _ = (x.definition(), x.image(), x.size(), x.transform());
        }
    }
    for id in m.guides(within) {
        owned(id.into());
        if let Some(x) = m.guide(id) {
            drawn!(x);
            let _ = (x.point(), x.direction(), x.bounds(), x.stipple());
            let _ = (x.material(), x.data());
        }
    }
    for id in m.texts(within) {
        owned(id.into());
        if let Some(x) = m.text(id) {
            drawn!(x);
            let _ = (x.content(), x.screen_position(), x.anchor(), x.leader());
            let _ = (x.leader_offset(), x.arrow(), x.font(), x.view_direction());
            let _ = (x.leader_hidden(), x.material(), x.data());
        }
    }
    for id in m.dimensions(within) {
        owned(id.into());
        if let Some(x) = m.dimension(id) {
            drawn!(x);
            let _ = (x.text_override(), x.start(), x.end(), x.normal());
            let _ = (x.x_axis(), x.offset(), x.text_position(), x.aligned());
            let _ = (x.font(), x.arrow(), x.variant(), x.material(), x.data());
        }
    }
    for id in m.radial_dimensions(within) {
        owned(id.into());
        if let Some(x) = m.radial_dimension(id) {
            drawn!(x);
            let _ = (x.edge(), x.arc(), x.diameter(), x.leader());
            let _ = (x.text_override(), x.font(), x.aligned(), x.arrow());
            let _ = (x.material(), x.data());
        }
    }
}

// ------------------------------------------------------------------- edit

/// The most steps one input drives; a step is at most eight edit calls.
const MAX_STEPS: usize = 4096;
/// The deepest array or dictionary nesting the interpreter builds.
const MAX_NEST: usize = 256;
/// The nesting levels one input may build in all, so that what it makes
/// the model hold stays far under the memory limit.
const NEST_BUDGET: usize = 8192;

/// The models an input may start from, besides an empty one.
const SEEDS: [&[u8]; 3] = [
    include_bytes!("../../../../corpus/2017/house.skp"),
    include_bytes!("../../../../corpus/2027/n-style-edge-colour-restored.skp"),
    include_bytes!("../../../../corpus/2027/attr-nested.skp"),
];

/// The input as a source of choices and values. Past its end every byte
/// is zero.
struct Input<'a> {
    data: &'a [u8],
    /// What is left of [`NEST_BUDGET`].
    nest: usize,
}

impl Input<'_> {
    fn byte(&mut self) -> u8 {
        match self.data.split_first() {
            Some((&b, rest)) => {
                self.data = rest;
                b
            }
            None => 0,
        }
    }
    fn bytes<const N: usize>(&mut self) -> [u8; N] {
        std::array::from_fn(|_| self.byte())
    }
    fn flag(&mut self) -> bool {
        self.byte() & 1 != 0
    }
    fn below(&mut self, n: usize) -> usize {
        usize::from(u16::from_le_bytes(self.bytes())) % n.max(1)
    }
    /// How many levels to nest, taken from the input's budget.
    fn depth(&mut self) -> usize {
        let depth = self.below(MAX_NEST).min(self.nest);
        self.nest -= depth;
        depth
    }
    fn u32(&mut self) -> u32 {
        match self.byte() {
            b @ 0..=223 => u32::from(b) % 8,
            _ => u32::from_le_bytes(self.bytes()),
        }
    }
    /// Mostly a small number, so that calls succeed; else any bit pattern.
    fn f64(&mut self) -> f64 {
        match self.byte() {
            b @ 0..=191 => f64::from(b) / 4.0 - 24.0,
            _ => f64::from_bits(u64::from_le_bytes(self.bytes())),
        }
    }
    fn f32(&mut self) -> f32 {
        match self.byte() {
            b @ 0..=191 => f32::from(b) / 4.0 - 24.0,
            _ => f32::from_bits(u32::from_le_bytes(self.bytes())),
        }
    }
    fn array<const N: usize>(&mut self) -> [f64; N] {
        std::array::from_fn(|_| self.f64())
    }
    fn opt<T>(&mut self, make: impl FnOnce(&mut Self) -> T) -> Option<T> {
        (self.byte() & 3 != 0).then(|| make(self))
    }
    fn list<T>(&mut self, most: usize, mut make: impl FnMut(&mut Self) -> T) -> Vec<T> {
        let n = usize::from(self.byte()) % (most + 1);
        (0..n).map(|_| make(self)).collect()
    }
    fn pick<T: Copy>(&mut self, pool: &[T]) -> Option<T> {
        if pool.is_empty() {
            None
        } else {
            Some(pool[self.below(pool.len())])
        }
    }
    fn text(&mut self) -> String {
        match self.byte() % 8 {
            0 => String::new(),
            1 => "Layer0".into(),
            2 => "a".repeat(usize::from(self.byte()) * 2),
            3 => "<a b=\"&\u{0}\u{1}\u{FFFF}\u{10000}'>/\\".into(),
            4 => self
                .list(12, |i| {
                    char::from_u32(u32::from_le_bytes(i.bytes()) % 0x11_0000)
                })
                .into_iter()
                .flatten()
                .collect(),
            _ => format!("n{}", self.byte() % 6),
        }
    }
    fn blob(&mut self) -> Vec<u8> {
        match self.byte() % 4 {
            0 => Vec::new(),
            1 => self.list(64, Self::byte),
            2 => {
                let mut png = png();
                png.truncate(self.below(png.len() + 1));
                png
            }
            _ => png(),
        }
    }
    fn color(&mut self) -> Color {
        let [r, g, b, a] = self.bytes();
        Color { r, g, b, a }
    }
    fn transform(&mut self) -> Transform {
        if self.byte() < 160 {
            let mut t = Transform::IDENTITY;
            t.0[9] = self.f64();
            t.0[10] = self.f64();
            t.0[11] = self.f64();
            t
        } else {
            Transform(self.array())
        }
    }
}

fn png() -> Vec<u8> {
    template()
        .entries
        .iter()
        .find(|(name, _)| name == "meta/model_thumbnail.png")
        .map(|(_, content)| content.clone())
        .unwrap_or_default()
}

/// Every id seen or made, stale ones included: a removed id is a case too.
#[derive(Default)]
struct Ids {
    definitions: Vec<DefinitionId>,
    materials: Vec<MaterialId>,
    layers: Vec<LayerId>,
    folders: Vec<LayerFolderId>,
    scenes: Vec<SceneId>,
    styles: Vec<StyleId>,
    fonts: Vec<FontId>,
    watermarks: Vec<WatermarkId>,
    classifications: Vec<ClassificationId>,
    hatches: Vec<HatchPatternId>,
    environments: Vec<EnvironmentId>,
    snaps: Vec<SnapId>,
    procedures: Vec<ProcedureId>,
    vertices: Vec<VertexId>,
    edges: Vec<EdgeId>,
    faces: Vec<FaceId>,
    curves: Vec<CurveId>,
    instances: Vec<InstanceId>,
    images: Vec<ImageId>,
    sections: Vec<SectionPlaneId>,
    guide_points: Vec<GuidePointId>,
    polylines: Vec<PolylineId>,
    guides: Vec<GuideId>,
    texts: Vec<TextId>,
    dimensions: Vec<DimensionId>,
    radials: Vec<RadialDimensionId>,
}

impl Ids {
    fn of(m: &Model) -> Ids {
        const MOST: usize = 64;
        let mut ids = Ids::default();
        ids.definitions.extend(m.definitions().take(MOST));
        ids.materials.extend(m.materials().take(MOST));
        ids.layers.extend(m.layers().take(MOST));
        ids.folders.extend(m.layer_folders().take(MOST));
        ids.scenes.extend(m.scenes().take(MOST));
        ids.styles.extend(m.styles().take(MOST));
        ids.fonts.extend(m.fonts().take(MOST));
        ids.watermarks.extend(m.watermarks().take(MOST));
        ids.classifications.extend(m.classifications().take(MOST));
        ids.hatches.extend(m.hatch_patterns().take(MOST));
        ids.environments.extend(m.environments().take(MOST));
        ids.snaps.extend(m.snaps().take(MOST));
        ids.procedures.extend(m.procedures().take(MOST));
        let within: Vec<Entities> = std::iter::once(Entities::Root)
            .chain(ids.definitions.iter().map(|&d| Entities::Definition(d)))
            .collect();
        for w in within {
            ids.vertices.extend(m.vertices(w).take(MOST));
            ids.edges.extend(m.edges(w).take(MOST));
            ids.faces.extend(m.faces(w).take(MOST));
            ids.curves.extend(m.curves(w).take(MOST));
            ids.instances.extend(m.instances(w).take(MOST));
            ids.images.extend(m.images(w).take(MOST));
            ids.sections.extend(m.section_planes(w).take(MOST));
            ids.guide_points.extend(m.guide_points(w).take(MOST));
            ids.polylines.extend(m.polylines(w).take(MOST));
            ids.guides.extend(m.guides(w).take(MOST));
            ids.texts.extend(m.texts(w).take(MOST));
            ids.dimensions.extend(m.dimensions(w).take(MOST));
            ids.radials.extend(m.radial_dimensions(w).take(MOST));
        }
        ids
    }

    fn within(&self, i: &mut Input) -> Entities {
        match i.byte() % 3 {
            0 => i
                .pick(&self.definitions)
                .map_or(Entities::Root, Entities::Definition),
            _ => Entities::Root,
        }
    }

    fn entity(&self, i: &mut Input) -> Option<EntityId> {
        match i.byte() % 13 {
            0 => i.pick(&self.vertices).map(EntityId::from),
            1 => i.pick(&self.edges).map(EntityId::from),
            2 => i.pick(&self.faces).map(EntityId::from),
            3 => i.pick(&self.curves).map(EntityId::from),
            4 => i.pick(&self.instances).map(EntityId::from),
            5 => i.pick(&self.images).map(EntityId::from),
            6 => i.pick(&self.sections).map(EntityId::from),
            7 => i.pick(&self.guide_points).map(EntityId::from),
            8 => i.pick(&self.polylines).map(EntityId::from),
            9 => i.pick(&self.guides).map(EntityId::from),
            10 => i.pick(&self.texts).map(EntityId::from),
            11 => i.pick(&self.dimensions).map(EntityId::from),
            _ => i.pick(&self.radials).map(EntityId::from),
        }
    }

    fn owner(&self, i: &mut Input) -> Option<OwnerId> {
        Some(match i.byte() % 24 {
            0 => OwnerId::Model,
            1 => OwnerId::Definition(i.pick(&self.definitions)?),
            2 => OwnerId::Material(i.pick(&self.materials)?),
            3 => OwnerId::Layer(i.pick(&self.layers)?),
            4 => OwnerId::RenderingOptions,
            5 => OwnerId::CurrentStyle,
            6 => OwnerId::Axes,
            7 => OwnerId::ShadowInfo,
            8 => OwnerId::LineStyle(i.below(16)),
            9 => OwnerId::Scene(i.pick(&self.scenes)?),
            10 => OwnerId::SceneRendering(i.pick(&self.scenes)?),
            11 => OwnerId::SceneShadowInfo(i.pick(&self.scenes)?),
            12 => OwnerId::SceneAxes(i.pick(&self.scenes)?),
            13 => OwnerId::LayerFolder(i.pick(&self.folders)?),
            14 => OwnerId::HatchPattern(i.pick(&self.hatches)?),
            15 => OwnerId::Style(i.pick(&self.styles)?),
            16 => OwnerId::Materials,
            17 => OwnerId::Layers,
            18 => OwnerId::Definitions,
            19 => OwnerId::Scenes,
            20 => OwnerId::Styles,
            21 => OwnerId::LineStyles,
            22 => OwnerId::Environments,
            _ => self.entity(i)?.into(),
        })
    }

    fn path(&self, i: &mut Input) -> Vec<InstanceId> {
        i.list(4, |i| i.pick(&self.instances))
            .into_iter()
            .flatten()
            .collect()
    }

    fn anchor(&self, i: &mut Input) -> Anchor {
        let kind = i.byte() % 8;
        let point = i.array();
        if kind == 0 {
            return Anchor::None;
        }
        let (Some(entity), path) = (self.entity(i), self.path(i)) else {
            return Anchor::Point(point);
        };
        match kind {
            1 => Anchor::Vertex { entity, path },
            2 => Anchor::EdgeMidpoint { entity, path },
            3 => Anchor::OnEdge {
                entity,
                path,
                parameter: i.f64(),
            },
            4 => Anchor::OnFace {
                entity,
                path,
                point,
            },
            5 => Anchor::EdgesMeet {
                first: entity,
                first_path: path,
                second: self.entity(i).unwrap_or(entity),
                second_path: self.path(i),
                point,
            },
            6 => Anchor::ArcCenter { entity, path },
            _ => Anchor::Point(point),
        }
    }

    fn value(&self, i: &mut Input) -> Value {
        match i.byte() % 12 {
            0 => Value::Nil,
            1 => Value::Int(i.u32() as i32),
            2 => Value::Float(i.f32()),
            3 => Value::Double(i.f64()),
            4 => Value::Bool(i.flag()),
            5 => Value::Time(i.u32()),
            6 => Value::Text(i.text()),
            7 => {
                let depth = i.depth();
                let mut v = Value::Int(1);
                for _ in 0..depth {
                    v = Value::Array(vec![v]);
                }
                Value::Array(vec![v])
            }
            8 => Value::Bytes8(i.bytes()),
            9 => Value::Vector(i.array()),
            10 => Value::Direction(i.array()),
            _ => Value::Transform(i.array()),
        }
    }

    fn dictionary(&self, i: &mut Input) -> Dictionary {
        let mut d = Dictionary::new(i.text());
        d.entries = i.list(4, |i| (i.text(), self.value(i)));
        d.flag = i.u32();
        // A chain below the top one; `MAX_NEST` levels in all at most.
        let depth = if i.flag() { i.depth() } else { 0 };
        let mut child: Option<Dictionary> = None;
        for _ in 0..depth {
            let mut next = Dictionary::new("c");
            next.children = child.take().into_iter().collect();
            child = Some(next);
        }
        d.children = child.into_iter().collect();
        d
    }

    fn text_data(&self, i: &mut Input) -> TextData {
        let mut d = TextData::default();
        d.screen_position = i.array();
        d.leader_offset = i.array();
        d.leader = leader(i);
        d.arrow = i.u32();
        d.font = i.pick(&self.fonts).filter(|_| i.flag());
        d.view_direction = i.array();
        d.leader_hidden = i.flag();
        d.hidden = i.flag();
        d.layer = i.pick(&self.layers).filter(|_| i.flag());
        d.material = i.pick(&self.materials).filter(|_| i.flag());
        d.casts_shadows = i.flag();
        d.receives_shadows = i.flag();
        d
    }

    fn dimension_data(&self, i: &mut Input) -> DimensionData {
        let mut d = DimensionData::default();
        d.text_override = i.text();
        d.normal = i.array();
        d.x_axis = i.array();
        d.offset = i.f64();
        d.text_position = i.u32();
        d.aligned = i.flag();
        d.font = i.pick(&self.fonts).filter(|_| i.flag());
        d.arrow = i.u32();
        d.variant = i.u32();
        d.hidden = i.flag();
        d.layer = i.pick(&self.layers).filter(|_| i.flag());
        d.material = i.pick(&self.materials).filter(|_| i.flag());
        d.casts_shadows = i.flag();
        d.receives_shadows = i.flag();
        d
    }

    fn radial_data(&self, i: &mut Input) -> RadialDimensionData {
        let mut d = RadialDimensionData::default();
        d.diameter = i.flag();
        d.leader = i.array();
        d.text_override = i.text();
        d.font = i.pick(&self.fonts).filter(|_| i.flag());
        d.aligned = i.flag();
        d.arrow = i.u32();
        d.hidden = i.flag();
        d.layer = i.pick(&self.layers).filter(|_| i.flag());
        d.material = i.pick(&self.materials).filter(|_| i.flag());
        d.casts_shadows = i.flag();
        d.receives_shadows = i.flag();
        d
    }

    fn guide_data(&self, i: &mut Input) -> GuideData {
        let mut d = GuideData::default();
        d.bounds = i.array();
        d.stipple = i.u32() as u16;
        d.hidden = i.flag();
        d.layer = i.pick(&self.layers).filter(|_| i.flag());
        d.material = i.pick(&self.materials).filter(|_| i.flag());
        d.casts_shadows = i.flag();
        d.receives_shadows = i.flag();
        d
    }

    fn texture_defaults(&self, i: &mut Input) -> TextDefaults {
        let mut d = TextDefaults::default();
        d.font = i.pick(&self.fonts).filter(|_| i.flag());
        d.screen_font = i.pick(&self.fonts).filter(|_| i.flag());
        d.arrow = i.u32();
        d.leader_text_color = i.color();
        d.screen_text_color = i.color();
        d.leader = i.u32();
        d
    }

    fn dimension_defaults(&self, i: &mut Input) -> DimensionDefaults {
        let mut d = DimensionDefaults::default();
        d.font = i.pick(&self.fonts).filter(|_| i.flag());
        d.aligned = i.flag();
        d.arrow = i.u32();
        d.text_position = i.u32();
        d.color = i.color();
        d.highlight_non_associated = i.flag();
        d.radius_prefix = i.flag();
        d.hide_foreshortened = i.flag();
        d.hide_small = i.flag();
        d
    }

    fn procedure_result(&self, i: &mut Input) -> ProcedureResult {
        let mut r = ProcedureResult::default();
        r.definition = i.pick(&self.definitions);
        r.transform = i.transform();
        r.material = i.pick(&self.materials).filter(|_| i.flag());
        r.layer = i.pick(&self.layers).filter(|_| i.flag());
        r.is_group = i.flag();
        r.hidden = i.flag();
        r.casts_shadows = i.flag();
        r.receives_shadows = i.flag();
        r.locked = i.flag();
        r.guid = i.text();
        r
    }

    fn procedure_data(&self, i: &mut Input) -> ProcedureData {
        let mut d = ProcedureData::default();
        d.name = i.text();
        d.version = i.u32();
        d.flags = i.u32();
        d.parameters = i.text();
        d.results = i.list(3, |i| self.procedure_result(i));
        d
    }
}

fn leader(i: &mut Input) -> Leader {
    match i.byte() % 3 {
        0 => Leader::None,
        1 => Leader::ViewBased,
        _ => Leader::Pushpin,
    }
}

fn camera(i: &mut Input) -> Camera {
    let mut c = Camera::default();
    if i.flag() {
        c.eye = i.array();
        c.target = i.array();
        c.up = i.array();
    }
    c.perspective = i.flag();
    c.fov_deg = i.f64();
    c.parallel_height = i.f64();
    c.two_point_perspective = i.flag();
    c.description = i.text();
    c.aspect_ratio = i.f64();
    c.scale_2d = i.f64();
    c.offset_2d = i.array();
    c.image_width = i.f64();
    c
}

fn axes(i: &mut Input) -> Axes {
    let mut a = Axes::default();
    a.origin = i.array();
    if i.flag() {
        a.x = i.array();
        a.y = i.array();
        a.z = i.array();
    }
    a
}

/// One of the two defaults, or every field from the input.
fn rendering(i: &mut Input) -> RenderingOptions {
    let kind = i.byte() % 4;
    let mut r = if kind & 1 != 0 {
        RenderingOptions::sketchup_default()
    } else {
        RenderingOptions::default()
    };
    if kind < 2 {
        return r;
    }
    r.face_style = i.u32();
    r.xray = i.flag();
    r.material_transparency = i.flag();
    r.textures = i.flag();
    r.edges = i.flag();
    r.back_edges = i.flag();
    r.edges_mode = i.opt(Input::u32);
    r.edge_type = i.opt(Input::u32);
    r.display_text = i.opt(Input::flag);
    r.display_dimensions = i.opt(Input::flag);
    r.profiles_only = i.opt(Input::flag);
    r.edge_color_mode = i.u32();
    r.edge_color = i.bytes();
    r.profiles = i.flag();
    r.profiles_width = i.u32();
    r.depth_cue = i.flag();
    r.depth_cue_width = i.u32();
    r.extension = i.flag();
    r.extension_length = i.u32();
    r.endpoints = i.flag();
    r.endpoints_length = i.u32();
    r.jitter = i.flag();
    r.dashes = i.opt(Input::flag);
    r.front_color = i.bytes();
    r.back_color = i.bytes();
    r.transparency_quality = i.u32();
    r.xray_opacity = i.f64();
    r.background = i.bytes();
    r.sky = i.flag();
    r.sky_color = i.bytes();
    r.ground = i.flag();
    r.ground_color = i.bytes();
    r.ground_transparency = i.u32();
    r.ground_from_below = i.flag();
    r.watermarks = i.flag();
    r.selected_color = i.bytes();
    r.locked_color = i.bytes();
    r.guides_color = i.bytes();
    r.guides_hidden = i.flag();
    r.model_axes = i.flag();
    r.color_by_layer = i.flag();
    r.hidden_geometry = i.flag();
    r.hidden_objects = i.flag();
    r.active_section_color = i.bytes();
    r.inactive_section_color = i.bytes();
    r.section_cut_color = i.bytes();
    r.section_cut_width = i.u32();
    r.section_display = i.u32();
    r.section_fill = i.opt(Input::flag);
    r.section_fill_color = i.opt(Input::bytes);
    r.horizon_color = i.opt(Input::bytes);
    r.default_section_fill_style = i.opt(Input::flag);
    r.ambient_occlusion = i.opt(Input::flag);
    r.ambient_occlusion_distance = i.opt(Input::f32);
    r.ambient_occlusion_intensity = i.opt(Input::f32);
    r.ambient_occlusion_color_enabled = i.opt(Input::flag);
    r.ambient_occlusion_color = i.opt(Input::bytes);
    r.ambient_occlusion_multiplier = i.opt(Input::f32);
    r.fog = i.flag();
    r.fog_color = i.bytes();
    r.fog_uses_background = i.flag();
    r.fog_start_m = i.f64();
    r.fog_end_m = i.f64();
    r.hide_rest_of_model = i.flag();
    r.hide_similar_components = i.flag();
    r.component_axes = i.flag();
    r.fade_rest_of_model = i.f64();
    r.fade_similar_components = i.f64();
    r.background_photo = i.flag();
    r.background_photo_opacity = i.f64();
    r.foreground_photo = i.flag();
    r.foreground_photo_opacity = i.f64();
    r
}

fn shadows(i: &mut Input) -> ShadowInfo {
    let mut s = ShadowInfo::default();
    s.time = i.u32();
    s.city = i.text();
    s.country = i.text();
    s.longitude = i.f64();
    s.latitude = i.f64();
    s.tz_offset_h = i.f64();
    s.displayed = i.flag();
    s.on_faces = i.flag();
    s.on_ground = i.flag();
    s.from_edges = i.flag();
    s.light = i.u32();
    s.dark = i.u32();
    s.use_sun_for_shading = i.flag();
    s.daylight_saving = i.flag();
    s.north = i.array();
    s.north_displayed = i.flag();
    s
}

fn units(i: &mut Input) -> Units {
    let mut u = if i.flag() {
        Units::sketchup_default()
    } else {
        Units::default()
    };
    u.length_format = i.u32();
    u.length_unit = i.u32();
    u.length_precision = i.u32();
    u.angle_precision = i.u32();
    u.length_snap = i.flag();
    u.length_snap_length = i.f64();
    u.angle_snap = i.flag();
    u.snap_angle = i.f64();
    u.suppress_units_display = i.flag();
    u.force_inch_display = i.flag();
    u.area_unit = i.opt(Input::u32);
    u.volume_unit = i.opt(Input::u32);
    u.area_precision = i.opt(Input::u32);
    u.volume_precision = i.opt(Input::u32);
    u
}

fn animation(i: &mut Input) -> Animation {
    let mut a = Animation::default();
    a.transitions = i.flag();
    a.transition_s = i.f64();
    a.delay_s = i.f64();
    a.loop_slideshow = i.flag();
    a
}

fn crs(i: &mut Input) -> Crs {
    let mut c = Crs::default();
    c.eastings = i.f64();
    c.northings = i.f64();
    c.height = i.f64();
    c.x_axis = i.array();
    c.scale = i.f64();
    c.name = i.text();
    c.description = i.text();
    c.map_zone = i.text();
    c.geodetic_datum = i.text();
    c.vertical_datum = i.text();
    c.map_projection = i.text();
    c.map_unit = i.text();
    c.map_unit_meters = i.opt(Input::f64);
    c.tgl_id = i.text();
    c.calibration_file_name = i.text();
    c
}

fn hatch_line(i: &mut Input) -> HatchLine {
    let mut l = HatchLine::default();
    l.angle = i.f32();
    l.origin = [i.f32(), i.f32()];
    l.shift = i.f32();
    l.offset = i.f32();
    l.dashes = i.list(4, |i| (i.f32(), i.f32()));
    l
}

fn render_hatch(i: &mut Input) -> RenderHatch {
    let mut h = RenderHatch::default();
    h.color = i.bytes();
    h.x_scale = i.f32();
    h.y_scale = i.f32();
    h.rotation = i.f32();
    h.pat_name = i.text();
    h.lines = i.list(3, hatch_line);
    h.texture_slots = [i.blob(), i.blob()];
    h
}

fn hatch_pattern(i: &mut Input) -> HatchPattern {
    let mut h = HatchPattern::default();
    h.name = i.text();
    h.color = i.bytes();
    h.x_scale = i.f64();
    h.y_scale = i.f64();
    h.rotation = i.f64();
    h.pat_name = i.opt(Input::text);
    h.lines = i.list(3, hatch_line);
    h.texture = i.opt(|i| {
        let mut t = HatchTexture::default();
        t.id = i.u32();
        t.path = i.text();
        t.file_name = i.text();
        t.png = i.blob();
        t
    });
    h.thumbnail = i.opt(Input::blob);
    h
}

fn environment(i: &mut Input) -> Environment {
    let mut e = Environment::default();
    e.name = i.text();
    e.description = i.text();
    e.ibl_enabled = i.flag();
    e.rotation_angle = i.f32();
    e.skybox_enabled = i.flag();
    e.skybox_gain = i.f32();
    e.reflection_gain = i.f32();
    e.shadow_light_enabled = i.flag();
    e.shadow_light_position = [i.f32(), i.f32()];
    e.ibl_filename = i.text();
    let mut image = EnvironmentImage::default();
    image.id = i.u32();
    image.path = i.text();
    image.file_name = i.text();
    e.image = image;
    e.hdr = i.blob();
    e.thumbnail = i.opt(Input::blob);
    e.other_attrs = i.list(2, |i| (i.text(), i.text()));
    e
}

fn pbr_texture(i: &mut Input) -> PbrTexture {
    let mut t = PbrTexture::default();
    t.id = i.u32();
    t.path = i.text();
    t.file_name = i.text();
    t.png = i.blob();
    t.other_attrs = i.list(2, |i| (i.text(), i.text()));
    t
}

fn pbr(i: &mut Input) -> PbrMaterial {
    let mut p = PbrMaterial::default();
    p.workflow = i.u32();
    p.promo_state = i.u32();
    p.trans_unused = i.opt(Input::f64);
    p.enable_metalness = i.flag();
    p.enable_roughness = i.flag();
    p.enable_normal = i.flag();
    p.enable_occlusion = i.flag();
    p.roughness_texture_invert = i.flag();
    p.metallic_factor = i.f32();
    p.roughness_factor = i.f32();
    p.normal_map_style = i.u32();
    p.normal_scale = i.f32();
    p.occlusion_strength = i.f32();
    p.base_color_factor = i.u32();
    p.scale = i.opt(Input::array);
    p.metallic = i.opt(pbr_texture);
    p.roughness = i.opt(pbr_texture);
    p.normal = i.opt(pbr_texture);
    p.occlusion = i.opt(pbr_texture);
    p
}

fn behavior(i: &mut Input) -> Behavior {
    let mut b = Behavior::default();
    b.glues_to_surface = i.flag();
    b.glue_plane = i.u32();
    b.cuts_opening = i.flag();
    b.always_faces_camera = i.flag();
    b.shadows_face_sun = i.flag();
    b.extra = i.u32();
    b
}

fn watermark(i: &mut Input) -> Watermark {
    let mut w = Watermark::default();
    w.name = i.text();
    w.source_file = i.text();
    w.background = i.flag();
    w.tiled = i.flag();
    w.stretched = i.flag();
    w.keep_aspect_ratio = i.flag();
    w.position = i.u32();
    w.mask = i.flag();
    w.blend = i.f64();
    w.scale = i.f64();
    w.image_bytes = i.opt(Input::blob);
    w.time = i.u32();
    w
}

fn classification(i: &mut Input) -> Classification {
    let mut c = Classification::default();
    c.name = i.text();
    c.source_path = i.text();
    c.data = i.blob();
    c
}

fn strokes(i: &mut Input) -> Strokes {
    let mut s = Strokes::default();
    s.dropout_length = i.f64();
    s.fade_factor = i.f64();
    s.width = i.u32();
    s.halo = i.flag();
    s.halo_length = i.u32();
    s.variants = i.u32();
    s.lengths = i.list(4, Input::u32);
    s.images = i.list(3, Input::blob);
    s
}

fn style_item(i: &mut Input) -> StyleItem {
    let mut item = StyleItem::default();
    item.id = u32::from_le_bytes(i.bytes()) % 0x1_0000;
    item.value = match i.byte() % 5 {
        0 => StyleValue::Bool(i.flag()),
        1 => StyleValue::Int(i.u32() as i32),
        2 => StyleValue::Double(i.f64()),
        3 => StyleValue::Color(i.bytes()),
        _ => StyleValue::Other {
            kind: i.u32(),
            text: i.text(),
        },
    };
    item
}

fn match_photo(i: &mut Input) -> MatchPhoto {
    let mut p = MatchPhoto::default();
    p.path = i.text();
    p.image = i.blob();
    p.width = i.u32();
    p.height = i.u32();
    p.time = i.u32();
    p.scale = i.f64();
    p.points = i.list(8, Input::array);
    p
}

fn font_data(i: &mut Input) -> FontData {
    let mut f = FontData::default();
    f.family = i.text();
    f.bold = i.flag();
    f.italic = i.flag();
    f.size_pt = i.u32();
    f.model_height = i.flag();
    f.height = i.f64();
    f
}

fn snap_data(i: &mut Input) -> SnapData {
    let mut s = SnapData::default();
    s.position = i.array();
    s.normal = i.array();
    s.third_axis = i.array();
    s.x_axis = i.array();
    s.kind = i.u32();
    s
}

fn face_texture(i: &mut Input) -> FaceTexture {
    let mut t = FaceTexture::identity();
    if i.flag() {
        t.front = i.array();
        t.back = i.array();
    }
    t.front_extra = i.array();
    t.back_extra = i.array();
    t.front_pins = i.list(4, Input::array);
    t.back_pins = i.list(4, Input::array);
    t.flags = [i.u32(), i.u32()];
    t
}

fn arc(i: &mut Input) -> CurveArc {
    let mut a = CurveArc::default();
    a.center = i.array();
    a.normal = i.array();
    a.x_axis = i.array();
    a.y_axis = i.array();
    a.radius = i.f64();
    a.start_rad = i.f64();
    a.end_rad = i.f64();
    a
}

/// A square in a plane normal to z, so that most faces are accepted; else
/// any ring.
fn ring(i: &mut Input) -> Vec<[f64; 3]> {
    if i.byte() < 200 {
        let [x, y, z] = i.array();
        let s = f64::from(i.byte() % 16) + 0.5;
        vec![[x, y, z], [x + s, y, z], [x + s, y + s, z], [x, y + s, z]]
    } else {
        i.list(24, Input::array)
    }
}

/// The seed `which` names, or an empty model past the seeds. A seed is
/// parsed once and only ever cloned.
fn seed(which: usize) -> Model {
    static PARSED: [OnceLock<Model>; SEEDS.len()] = [const { OnceLock::new() }; SEEDS.len()];
    let (Some(bytes), Some(parsed)) = (SEEDS.get(which), PARSED.get(which)) else {
        let mut empty = Model::new();
        empty.set_limits(&fuzz_limits());
        return empty;
    };
    parsed
        .get_or_init(|| match Model::parse_with(bytes, &fuzz_limits()) {
            Ok(model) => model,
            Err(e) => panic!("seed {which} does not parse: {e}"),
        })
        .clone()
}

/// Start from a model, make the calls the input spells out, then validate,
/// serialize, write and read the result.
pub fn edit(input: &[u8]) {
    let mut i = Input {
        data: input,
        nest: NEST_BUDGET,
    };
    let which = usize::from(i.byte()) % (SEEDS.len() + 1);
    // Read before the steps, which may use up the input.
    let release = Release::ALL[i.below(Release::ALL.len())];
    let mut m = seed(which);
    let mut ids = Ids::of(&m);
    for _ in 0..MAX_STEPS {
        if i.data.is_empty() {
            break;
        }
        step(&mut m, &mut ids, &mut i);
    }

    let _ = m.validate();
    let _ = m.to_json();
    let _ = m.mesh_json();
    for release in [release, Release::LATEST] {
        if let Ok(written) = m.to_bytes(&WriteOptions::new().release(release)) {
            if let Err(e) = Model::parse_with(&written.bytes, &reread_limits()) {
                assert!(
                    e.kind() == ErrorKind::Limit,
                    "written for {release}, not read back: {e}"
                );
            }
        }
    }
}

/// Pool a new face's vertices and the edges between them.
fn pool_face(m: &Model, ids: &mut Ids, within: Entities, face: FaceId) {
    let Some(f) = m.face(face) else { return };
    let corners: std::collections::HashSet<VertexId> = std::iter::once(f.outer())
        .chain(f.holes())
        .flat_map(|ring| ring.vertices())
        .collect();
    ids.vertices.extend(corners.iter().copied());
    // The set's order varies between runs; the pool's must not.
    let added = ids.vertices.len() - corners.len();
    if let Some(tail) = ids.vertices.get_mut(added..) {
        tail.sort_unstable();
    }
    let edges = m.edges(within).filter(|&id| {
        m.edge(id)
            .is_some_and(|e| e.ends().iter().all(|end| corners.contains(end)))
    });
    ids.edges.extend(edges.take(32));
}

/// Draw a quarter circle of two edges about the origin, and give the first.
fn quarter_arc(m: &mut Model, ids: &mut Ids, within: Entities) -> Option<EdgeId> {
    let h = std::f64::consts::FRAC_1_SQRT_2;
    let chain = [
        m.add_edge(within, [1.0, 0.0, 0.0], [h, h, 0.0]).ok()?,
        m.add_edge(within, [h, h, 0.0], [0.0, 1.0, 0.0]).ok()?,
    ];
    ids.edges.extend(chain);
    let mut arc = CurveArc::default();
    arc.normal = [0.0, 0.0, 1.0];
    arc.x_axis = [1.0, 0.0, 0.0];
    arc.y_axis = [0.0, 1.0, 0.0];
    arc.radius = 1.0;
    arc.end_rad = std::f64::consts::FRAC_PI_2;
    keep(&mut ids.curves, m.add_curve(within, &chain, Some(arc)));
    Some(chain[0])
}

/// Keep what an add returned.
fn keep<T>(pool: &mut Vec<T>, made: Result<T, Error>) {
    pool.extend(made.ok());
}

/// One call. A missing id skips it.
fn step(m: &mut Model, ids: &mut Ids, i: &mut Input) -> Option<()> {
    match i.byte() % 8 {
        0 | 1 => add(m, ids, i),
        2 => change_drawn(m, ids, i),
        3 => change_annotation(m, ids, i),
        4 => change_listed(m, ids, i),
        5 => change_scene(m, ids, i),
        6 => change_model(m, ids, i),
        _ => remove(m, ids, i),
    }
}

fn add(m: &mut Model, ids: &mut Ids, i: &mut Input) -> Option<()> {
    let within = ids.within(i);
    match i.byte() % 28 {
        0 => keep(&mut ids.materials, m.add_material(&i.text(), i.color())),
        1 => keep(
            &mut ids.materials,
            m.add_textured_material(&i.text(), i.blob(), i.array()),
        ),
        2 => keep(&mut ids.layers, m.add_layer(&i.text())),
        3 => {
            let parent = i.pick(&ids.folders).filter(|_| i.flag());
            keep(&mut ids.folders, m.add_layer_folder(&i.text(), parent));
        }
        4 => {
            let kind = [
                DefinitionKind::Component,
                DefinitionKind::Group,
                DefinitionKind::Image,
            ][i.below(3)];
            keep(&mut ids.definitions, m.add_definition(&i.text(), kind));
        }
        5 => {
            let definition = i.pick(&ids.definitions)?;
            let made = m.add_instance(within, definition, i.transform());
            keep(&mut ids.instances, made);
        }
        6 => {
            if let Ok((definition, instance)) = m.add_group(within, &i.text(), i.transform()) {
                ids.definitions.push(definition);
                ids.instances.push(instance);
            }
        }
        7 => {
            if let Ok(edge) = m.add_edge(within, i.array(), i.array()) {
                ids.edges.push(edge);
                if let Some(e) = m.edge(edge) {
                    ids.vertices.extend(e.ends());
                }
            }
        }
        8 => {
            let outer = ring(i);
            let holes = i.list(2, ring);
            let holes: Vec<&[[f64; 3]]> = holes.iter().map(Vec::as_slice).collect();
            if let Ok(face) = m.add_face(within, &outer, &holes) {
                ids.faces.push(face);
                pool_face(m, ids, within, face);
            }
        }
        9 => {
            // A chain of edges, then a curve over it.
            let mut from: [f64; 3] = i.array();
            let mut chain = Vec::new();
            for _ in 0..2 + i.below(6) {
                let to = [from[0] + 1.0, from[1] + f64::from(i.byte() % 4), from[2]];
                chain.extend(m.add_edge(within, from, to).ok());
                from = to;
            }
            ids.edges.extend(&chain);
            let arc = i.opt(arc);
            keep(&mut ids.curves, m.add_curve(within, &chain, arc));
        }
        10 => {
            let edges: Vec<EdgeId> = i
                .list(6, |i| i.pick(&ids.edges))
                .into_iter()
                .flatten()
                .collect();
            let arc = i.opt(arc);
            keep(&mut ids.curves, m.add_curve(within, &edges, arc));
        }
        11 => {
            let data = ids.guide_data(i);
            let made = m.add_guide(within, i.array(), i.array(), data);
            keep(&mut ids.guides, made);
        }
        12 => keep(&mut ids.guide_points, m.add_guide_point(within, i.array())),
        13 => keep(&mut ids.sections, m.add_section_plane(within, i.array())),
        14 => {
            let points = i.list(16, Input::array);
            keep(&mut ids.polylines, m.add_polyline(within, &points));
        }
        15 => {
            // Half the time an image and a size that are accepted, so that
            // the calls on a held image are reached.
            let (blob, size) = if i.flag() {
                (png(), [1.0, 1.0])
            } else {
                (i.blob(), i.array())
            };
            if let Ok((definition, image)) = m.add_image(within, blob, size, i.transform()) {
                ids.definitions.push(definition);
                ids.images.push(image);
            }
        }
        16 => {
            let (text, anchor, data) = (i.text(), ids.anchor(i), ids.text_data(i));
            keep(&mut ids.texts, m.add_text(within, &text, anchor, data));
        }
        17 => {
            let (from, to, data) = (ids.anchor(i), ids.anchor(i), ids.dimension_data(i));
            keep(&mut ids.dimensions, m.add_dimension(within, from, to, data));
        }
        18 => {
            // Only an arc's edge is measured, and an arc made from the
            // input's numbers seldom fits its edges: half the time one is
            // drawn first.
            let edge = if i.flag() {
                quarter_arc(m, ids, within)?
            } else {
                i.pick(&ids.edges)?
            };
            let data = ids.radial_data(i);
            keep(&mut ids.radials, m.add_radial_dimension(within, edge, data));
        }
        19 => keep(&mut ids.fonts, m.add_font(font_data(i))),
        20 => keep(&mut ids.scenes, m.add_scene(&i.text())),
        21 => keep(&mut ids.styles, m.add_style(&i.text(), rendering(i))),
        22 => keep(&mut ids.watermarks, m.add_watermark(watermark(i))),
        23 => keep(
            &mut ids.classifications,
            m.add_classification(classification(i)),
        ),
        24 => keep(&mut ids.hatches, m.add_hatch_pattern(hatch_pattern(i))),
        25 => keep(&mut ids.environments, m.add_environment(environment(i))),
        26 => {
            let definition = i.pick(&ids.definitions).filter(|_| i.flag());
            keep(&mut ids.snaps, m.add_snap(definition, snap_data(i)));
        }
        _ => {
            let definition = i.pick(&ids.definitions)?;
            let data = ids.procedure_data(i);
            keep(&mut ids.procedures, m.add_procedure(definition, data));
        }
    }
    Some(())
}

/// The setters every drawn entity has.
macro_rules! drawn_set {
    ($x:expr, $ids:ident, $i:ident) => {
        match $i.byte() % 4 {
            0 => drop($x.set_hidden($i.flag())),
            1 => drop($x.set_casts_shadows($i.flag())),
            2 => drop($x.set_receives_shadows($i.flag())),
            _ => drop($x.set_layer($i.pick(&$ids.layers)?)),
        }
    };
}

fn change_drawn(m: &mut Model, ids: &mut Ids, i: &mut Input) -> Option<()> {
    let material = i.pick(&ids.materials).filter(|_| i.flag());
    match i.byte() % 9 {
        0 => {
            let mut x = m.edge_mut(i.pick(&ids.edges)?)?;
            match i.byte() % 5 {
                0 => drop(x.set_soft(i.flag())),
                1 => drop(x.set_smooth(i.flag())),
                2 => drop(x.set_material(material)),
                3 => drop(x.set_textures(i.list(3, face_texture))),
                _ => drawn_set!(x, ids, i),
            }
        }
        1 => {
            let mut x = m.face_mut(i.pick(&ids.faces)?)?;
            match i.byte() % 7 {
                0 => drop(x.set_front_material(material)),
                1 => drop(x.set_back_material(material)),
                2 => drop(x.set_texture(i.opt(face_texture))),
                3 => drop(x.reverse()),
                4 => drop(x.recompute_normal()),
                5 => drop(x.set_textures(i.list(3, face_texture))),
                _ => drawn_set!(x, ids, i),
            }
        }
        2 => {
            let mut x = m.instance_mut(i.pick(&ids.instances)?)?;
            match i.byte() % 10 {
                0 => drop(x.set_name(&i.text())),
                1 => drop(x.set_definition(i.pick(&ids.definitions)?)),
                2 => drop(x.set_transform(i.transform())),
                3 => drop(x.set_material(material)),
                4 => drop(x.set_layer(i.pick(&ids.layers)?)),
                5 => drop(x.set_hidden(i.flag())),
                6 => drop(x.set_casts_shadows(i.flag())),
                7 => drop(x.set_receives_shadows(i.flag())),
                8 => drop(x.set_locked(i.flag())),
                _ => drop(x.set_hatch(i.pick(&ids.hatches).filter(|_| i.flag()))),
            }
        }
        3 => {
            let mut x = m.guide_mut(i.pick(&ids.guides)?)?;
            match i.byte() % 6 {
                0 => drop(x.set_point(i.array())),
                1 => drop(x.set_direction(i.array())),
                2 => drop(x.set_bounds(i.array())),
                3 => drop(x.set_stipple(i.u32() as u16)),
                4 => drop(x.set_material(material)),
                _ => drawn_set!(x, ids, i),
            }
        }
        4 => {
            let mut x = m.guide_point_mut(i.pick(&ids.guide_points)?)?;
            match i.byte() % 4 {
                0 => drop(x.set_point(i.array())),
                1 => drop(x.set_anchor(i.array())),
                2 => drop(x.set_material(material)),
                _ => drawn_set!(x, ids, i),
            }
        }
        5 => {
            let mut x = m.section_plane_mut(i.pick(&ids.sections)?)?;
            match i.byte() % 6 {
                0 => drop(x.set_plane(i.array())),
                1 => drop(x.set_name(&i.text())),
                2 => drop(x.set_symbol(&i.text())),
                3 => drop(x.set_hatch(i.pick(&ids.hatches).filter(|_| i.flag()))),
                4 => drop(x.set_material(material)),
                _ => drawn_set!(x, ids, i),
            }
        }
        6 => {
            let mut x = m.polyline_mut(i.pick(&ids.polylines)?)?;
            match i.byte() % 3 {
                0 => drop(x.set_points(&i.list(16, Input::array))),
                1 => drop(x.set_material(material)),
                _ => drawn_set!(x, ids, i),
            }
        }
        7 => {
            let id = i.pick(&ids.images)?;
            if i.byte() % 4 == 0 {
                drop(m.move_image(id, ids.within(i)));
                return Some(());
            }
            let mut x = m.image_mut(id)?;
            match i.byte() % 5 {
                0 => drop(x.set_transform(i.transform())),
                1 => drop(x.set_name(&i.text())),
                2 => drop(x.set_material(material)),
                3 => drop(x.set_locked(i.flag())),
                _ => drawn_set!(x, ids, i),
            }
        }
        _ => match i.byte() % 2 {
            0 => drop(m.set_point(i.pick(&ids.vertices)?, i.array())),
            _ => drop(m.recompute_normal(i.pick(&ids.faces)?)),
        },
    }
    Some(())
}

fn change_annotation(m: &mut Model, ids: &mut Ids, i: &mut Input) -> Option<()> {
    let material = i.pick(&ids.materials).filter(|_| i.flag());
    let font = i.pick(&ids.fonts).filter(|_| i.flag());
    match i.byte() % 4 {
        0 => {
            let id = i.pick(&ids.texts)?;
            let anchor = ids.anchor(i);
            let mut x = m.text_mut(id)?;
            match i.byte() % 11 {
                0 => drop(x.set_screen_position(i.array())),
                1 => drop(x.set_arrow(i.u32())),
                2 => drop(x.set_view_direction(i.array())),
                3 => drop(x.set_leader_hidden(i.flag())),
                4 => drop(x.set_font(font)),
                5 => drop(x.set_content(&i.text())),
                6 => drop(x.set_anchor(anchor)),
                7 => drop(x.set_leader(leader(i))),
                8 => drop(x.set_leader_offset(i.array())),
                9 => drop(x.set_material(material)),
                _ => drawn_set!(x, ids, i),
            }
        }
        1 => {
            let id = i.pick(&ids.dimensions)?;
            let anchor = ids.anchor(i);
            let mut x = m.dimension_mut(id)?;
            match i.byte() % 14 {
                0 => drop(x.set_normal(i.array())),
                1 => drop(x.set_x_axis(i.array())),
                2 => drop(x.set_text_position(i.u32())),
                3 => drop(x.set_aligned(i.flag())),
                4 => drop(x.set_arrow(i.u32())),
                5 => drop(x.set_variant(i.u32())),
                6 => drop(x.set_font(font)),
                7 => drop(x.set_text_override(&i.text())),
                8 => drop(x.set_offset(i.f64())),
                9 => drop(x.set_start(anchor)),
                10 => drop(x.set_end(anchor)),
                11 => drop(x.set_material(material)),
                _ => drawn_set!(x, ids, i),
            }
        }
        2 => {
            let mut x = m.radial_dimension_mut(i.pick(&ids.radials)?)?;
            match i.byte() % 10 {
                0 => drop(x.set_diameter(i.flag())),
                1 => drop(x.set_leader(i.array())),
                2 => drop(x.set_aligned(i.flag())),
                3 => drop(x.set_arrow(i.u32())),
                4 => drop(x.set_font(font)),
                5 => drop(x.set_text_override(&i.text())),
                6 => drop(x.set_edge(i.pick(&ids.edges)?)),
                7 => drop(x.set_material(material)),
                8 => drop(x.set_layer(i.pick(&ids.layers)?)),
                _ => drawn_set!(x, ids, i),
            }
        }
        _ => {
            let mut x = m.font_mut(i.pick(&ids.fonts)?)?;
            match i.byte() % 6 {
                0 => drop(x.set_bold(i.flag())),
                1 => drop(x.set_italic(i.flag())),
                2 => drop(x.set_size_pt(i.u32())),
                3 => drop(x.set_model_height(i.flag())),
                4 => drop(x.set_family(&i.text())),
                _ => drop(x.set_height(i.f64())),
            }
        }
    }
    Some(())
}

fn change_listed(m: &mut Model, ids: &mut Ids, i: &mut Input) -> Option<()> {
    match i.byte() % 11 {
        0 => {
            let mut x = m.material_mut(i.pick(&ids.materials)?)?;
            match i.byte() % 12 {
                0 => drop(x.set_name(&i.text())),
                1 => drop(x.set_color(i.color())),
                2 => drop(x.set_color_alpha(i.byte())),
                3 => drop(x.set_opacity(i.f64())),
                4 => drop(x.set_colorize_type(i.u32())),
                5 => drop(x.set_texture(i.opt(|i| (i.blob(), i.array())))),
                6 => drop(x.set_size(i.array())),
                7 => drop(x.set_file_name(&i.text())),
                8 => drop(x.set_colorized(i.flag())),
                9 => drop(x.set_texture_average(i.color())),
                10 => drop(x.set_pbr(i.opt(pbr))),
                _ => drop(x.set_hatch(i.pick(&ids.hatches).filter(|_| i.flag()))),
            }
        }
        1 => {
            let mut x = m.layer_mut(i.pick(&ids.layers)?)?;
            match i.byte() % 6 {
                0 => drop(x.set_name(&i.text())),
                1 => drop(x.set_visible(i.flag())),
                2 => drop(x.set_color(i.color())),
                3 => drop(x.set_line_style(i.opt(Input::u32))),
                4 => drop(x.set_page_behavior(i.u32())),
                _ => drop(x.set_folder(i.pick(&ids.folders).filter(|_| i.flag()))),
            }
        }
        2 => {
            let mut x = m.layer_folder_mut(i.pick(&ids.folders)?)?;
            match i.byte() % 3 {
                0 => drop(x.set_name(&i.text())),
                1 => drop(x.set_hidden(i.flag())),
                _ => drop(x.set_hidden_on_new_pages(i.flag())),
            }
        }
        3 => {
            let mut x = m.definition_mut(i.pick(&ids.definitions)?)?;
            match i.byte() % 8 {
                0 => drop(x.set_name(&i.text())),
                1 => drop(x.set_description(&i.text())),
                2 => drop(x.set_source_path(&i.text())),
                3 => drop(x.set_point(i.array())),
                4 => drop(x.set_behavior(behavior(i))),
                5 => drop(x.set_timestamp(i.u32())),
                6 => drop(x.set_thumbnail(i.opt(Input::blob))),
                _ => drop(x.set_thumbnail_camera(i.opt(camera))),
            }
        }
        4 => {
            let mut x = m.watermark_mut(i.pick(&ids.watermarks)?)?;
            match i.byte() % 2 {
                0 => drop(x.set_name(&i.text())),
                _ => drop(x.set_data(watermark(i))),
            }
        }
        5 => {
            let mut x = m.classification_mut(i.pick(&ids.classifications)?)?;
            match i.byte() % 2 {
                0 => drop(x.set_name(&i.text())),
                _ => drop(x.set_data(classification(i))),
            }
        }
        6 => {
            let mut x = m.hatch_pattern_mut(i.pick(&ids.hatches)?)?;
            match i.byte() % 2 {
                0 => drop(x.set_name(&i.text())),
                _ => drop(x.set_data(hatch_pattern(i))),
            }
        }
        7 => {
            let mut x = m.environment_mut(i.pick(&ids.environments)?)?;
            match i.byte() % 2 {
                0 => drop(x.set_name(&i.text())),
                _ => drop(x.set_data(environment(i))),
            }
        }
        8 => {
            let mut x = m.snap_mut(i.pick(&ids.snaps)?)?;
            match i.byte() % 5 {
                0 => drop(x.set_position(i.array())),
                1 => drop(x.set_normal(i.array())),
                2 => drop(x.set_third_axis(i.array())),
                3 => drop(x.set_x_axis(i.array())),
                _ => drop(x.set_kind(i.u32())),
            }
        }
        9 => {
            let id = i.pick(&ids.procedures)?;
            let results = i.list(3, |i| ids.procedure_result(i));
            let mut x = m.procedure_mut(id)?;
            match i.byte() % 5 {
                0 => drop(x.set_name(&i.text())),
                1 => drop(x.set_version(i.u32())),
                2 => drop(x.set_flags(i.u32())),
                3 => drop(x.set_parameters(&i.text())),
                _ => drop(x.set_results(results)),
            }
        }
        _ => drop(m.set_procedure_kind_description(&i.text(), &i.text())),
    }
    Some(())
}

fn change_scene(m: &mut Model, ids: &mut Ids, i: &mut Input) -> Option<()> {
    if i.byte() % 4 == 0 {
        let mut x = m.style_mut(i.pick(&ids.styles)?)?;
        match i.byte() % 6 {
            0 => drop(x.set_name(&i.text())),
            1 => drop(x.set_description(&i.text())),
            2 => drop(x.set_settings(rendering(i))),
            3 => drop(x.set_watermarks(i.list(3, watermark))),
            4 => drop(x.set_strokes(i.opt(strokes))),
            _ => drop(x.set_items(i.list(8, style_item))),
        }
        return Some(());
    }
    let id = i.pick(&ids.scenes)?;
    let entities: Vec<EntityId> = i.list(4, |i| ids.entity(i)).into_iter().flatten().collect();
    let mut x = m.scene_mut(id)?;
    match i.byte() % 20 {
        0 => drop(x.set_name(&i.text())),
        1 => drop(x.set_description(&i.text())),
        2 => drop(x.set_saved(SceneProperties(u32::from_le_bytes(i.bytes())))),
        3 => drop(x.set_camera(i.opt(camera))),
        4 => drop(x.set_shadows(i.opt(shadows))),
        5 => drop(x.set_axes(i.opt(axes))),
        6 => drop(x.set_rendering(i.opt(rendering))),
        7 => drop(x.set_style(i.pick(&ids.styles).filter(|_| i.flag()))),
        8 => {
            let entities = i.flag().then_some(entities.as_slice());
            drop(x.set_hidden_entities(entities));
        }
        9 => {
            let layers: Vec<LayerId> = i
                .list(4, |i| i.pick(&ids.layers))
                .into_iter()
                .flatten()
                .collect();
            let layers = i.flag().then_some(layers.as_slice());
            drop(x.set_hidden_layers(layers));
        }
        10 => {
            let folders: Vec<LayerFolderId> = i
                .list(4, |i| i.pick(&ids.folders))
                .into_iter()
                .flatten()
                .collect();
            drop(x.set_hidden_folders(&folders));
        }
        11 => {
            let planes: Vec<SectionPlaneId> = i
                .list(4, |i| i.pick(&ids.sections))
                .into_iter()
                .flatten()
                .collect();
            let planes = i.flag().then_some(planes.as_slice());
            drop(x.set_active_section_planes(planes));
        }
        12 => drop(x.set_environment(i.pick(&ids.environments).filter(|_| i.flag()))),
        13 => drop(x.set_in_animation(i.flag())),
        14 => drop(x.set_thumbnail(i.opt(Input::blob))),
        15 => drop(x.set_match_photo(i.opt(match_photo))),
        16 => drop(x.set_display_name(i.opt(Input::text).as_deref())),
        17 => drop(x.set_transition_s(i.opt(Input::f64))),
        18 => drop(x.set_stream_flags(i.u32() << 7)),
        _ => drop(x.set_delay_s(i.opt(Input::f64))),
    }
    Some(())
}

fn change_model(m: &mut Model, ids: &mut Ids, i: &mut Input) -> Option<()> {
    match i.byte() % 25 {
        0 => drop(m.set_camera(i.opt(camera))),
        1 => drop(m.set_axes(i.opt(axes))),
        2 => drop(m.set_rendering(i.opt(rendering))),
        3 => drop(m.set_shadows(i.opt(shadows))),
        4 => drop(m.set_units(units(i))),
        5 => drop(m.set_animation(animation(i))),
        6 => drop(m.set_selected_scene(i.pick(&ids.scenes).filter(|_| i.flag()))),
        7 => drop(m.set_active_style(i.pick(&ids.styles).filter(|_| i.flag()))),
        8 => drop(m.set_active_layer(i.pick(&ids.layers)?)),
        9 => drop(m.set_current_material(i.pick(&ids.materials).filter(|_| i.flag()))),
        10 => {
            let environment = i.pick(&ids.environments).filter(|_| i.flag());
            drop(m.set_current_environment(environment));
        }
        11 => drop(m.set_coordinate_reference(i.opt(crs))),
        12 => drop(m.set_render_hatch(i.opt(render_hatch))),
        13 => drop(m.set_current_style(i.opt(|i| {
            let mut s = CurrentStyle::default();
            s.name = i.text();
            s.description = i.text();
            s.modified = i.flag();
            s
        }))),
        14 => drop(m.set_anti_aliased_textures(i.opt(Input::flag))),
        15 => {
            let defaults = i.flag().then(|| ids.texture_defaults(i));
            drop(m.set_text_defaults(defaults));
        }
        16 => {
            let defaults = i.flag().then(|| ids.dimension_defaults(i));
            drop(m.set_dimension_defaults(defaults));
        }
        17 => drop(m.set_geo_location(i.opt(|i| {
            let mut g = GeoLocation::default();
            g.latitude = i.f64();
            g.longitude = i.f64();
            g.north_angle = i.f64();
            g.model_translation = i.array();
            g.uses_georeferencing = i.flag();
            g
        }))),
        18 => {
            let owner = ids.owner(i)?;
            let dictionaries = i.list(3, |i| ids.dictionary(i));
            drop(m.set_attributes(owner, dictionaries));
        }
        19 => drop(m.set_thumbnail(i.opt(Input::blob))),
        20 => drop(m.set_preview(i.opt(Input::blob))),
        21 => {
            let within = ids.within(i);
            let plane = i.pick(&ids.sections).filter(|_| i.flag());
            drop(m.set_active_section_plane(within, plane));
        }
        22 => m.set_style_modified(i.flag()),
        23 => {
            let within = ids.within(i);
            // Two edges of the container are a pair it can hold; two ids
            // from the pools are mostly refused.
            let (a, b) = if i.flag() {
                let edges: Vec<EdgeId> = m.edges(within).take(64).collect();
                if edges.len() < 2 {
                    return None;
                }
                let first = i.below(edges.len());
                let second = (first + 1 + i.below(edges.len() - 1)) % edges.len();
                (EntityId::from(edges[first]), EntityId::from(edges[second]))
            } else {
                (ids.entity(i)?, ids.entity(i)?)
            };
            drop(m.add_relationship(within, a, b));
            drop(m.relationships(within));
        }
        _ => {
            m.make_persistent_ids_unique();
        }
    }
    Some(())
}

fn remove(m: &mut Model, ids: &mut Ids, i: &mut Input) -> Option<()> {
    match i.byte() % 30 {
        0 => drop(m.remove_instance(i.pick(&ids.instances)?)),
        1 => drop(m.remove_image(i.pick(&ids.images)?)),
        2 => drop(m.remove_face(i.pick(&ids.faces)?)),
        3 => drop(m.remove_curve(i.pick(&ids.curves)?)),
        4 => drop(m.remove_section_plane(i.pick(&ids.sections)?)),
        5 => drop(m.remove_guide_point(i.pick(&ids.guide_points)?)),
        6 => drop(m.remove_polyline(i.pick(&ids.polylines)?)),
        7 => drop(m.remove_material(i.pick(&ids.materials)?)),
        8 => drop(m.remove_layer_folder(i.pick(&ids.folders)?)),
        9 => drop(m.remove_guide(i.pick(&ids.guides)?)),
        10 => drop(m.remove_text(i.pick(&ids.texts)?)),
        11 => drop(m.remove_dimension(i.pick(&ids.dimensions)?)),
        12 => drop(m.remove_radial_dimension(i.pick(&ids.radials)?)),
        13 => drop(m.remove_scene(i.pick(&ids.scenes)?)),
        14 => drop(m.remove_font(i.pick(&ids.fonts)?)),
        15 => drop(m.remove_watermark(i.pick(&ids.watermarks)?)),
        16 => drop(m.remove_classification(i.pick(&ids.classifications)?)),
        17 => drop(m.remove_hatch_pattern(i.pick(&ids.hatches)?)),
        18 => drop(m.remove_environment(i.pick(&ids.environments)?)),
        19 => drop(m.remove_snap(i.pick(&ids.snaps)?)),
        20 => drop(m.remove_procedure(i.pick(&ids.procedures)?)),
        21 => drop(m.remove_layer(i.pick(&ids.layers)?)),
        22 => drop(m.remove_definition(i.pick(&ids.definitions)?)),
        23 => drop(m.remove_style(i.pick(&ids.styles)?)),
        24 => drop(m.remove_edge(i.pick(&ids.edges)?)),
        25 => {
            let (within, mask) = (ids.within(i), i.byte());
            let mut n = 0u32;
            let mut keep = || {
                n = n.wrapping_add(1);
                mask >> (n % 8) & 1 != 0
            };
            if i.flag() {
                drop(m.retain_faces(within, |_| keep()));
            } else {
                drop(m.retain_edges(within, |_| keep()));
            }
        }
        26 => drop(m.clear(ids.within(i))),
        27 => {
            let id = i.pick(&ids.instances)?;
            drop(m.move_instance(id, ids.within(i)));
        }
        28 => drop(m.remove_unused_materials()),
        _ => {
            if i.flag() {
                drop(m.remove_unused_layers());
            } else {
                drop(m.remove_unplaced_groups());
            }
        }
    }
    Some(())
}

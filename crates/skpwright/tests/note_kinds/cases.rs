//! Every [`NoteKind`] the writers make, produced by a write with the kind,
//! count and subject it must report. The message text picks the note out;
//! no text changes.
//!
//! A child of `wp10_capabilities`, whose content builders it uses.

use skpwright::unstable::raw::{
    Arc, Attributes, Curve, GeometryRun, Guide, Material, RadialDimension, RawModel, Style, Text,
};
use skpwright::unstable::{ArchiveDocument, ArchiveTarget, Build, Record, StreamDocument};
use skpwright::{
    Capability, CarriedFamily, Container, Diagnostic, Dictionary, Document, Entities, Feature,
    FindingKind, Model, Note, NoteKind, Owner, OwnerId, Release, RenderingOptions, Subject, Value,
    WriteOptions,
};

use super::common::{corpus_bytes, model as corpus};
use super::{arc, base, case, dictionary, linear_dimension, root, scene, use_feature};

fn env() -> skpwright::WriteEnv {
    skpwright::WriteEnv::new(1_700_000_000, 7)
}

fn options(release: Release) -> WriteOptions {
    WriteOptions::new().release(release).env(env())
}

// -------------------------------------------------------------- the cases

#[derive(Clone, Copy, Debug)]
enum Count {
    /// No count.
    No,
    Is(usize),
    /// The number the message starts with.
    Leading,
}

/// What the notes of one container must report.
#[derive(Clone, Copy, Debug)]
struct Expect {
    count: Count,
    subject: Option<Subject>,
}

fn none() -> Expect {
    Expect {
        count: Count::No,
        subject: None,
    }
}

fn n(count: usize) -> Expect {
    Expect {
        count: Count::Is(count),
        subject: None,
    }
}

fn about(subject: Subject) -> Expect {
    Expect {
        count: Count::No,
        subject: Some(subject),
    }
}

/// The notes of each write of a case, with what wrote them.
type Writes = Vec<(String, Container, Result<Vec<Note>, String>)>;

struct Case {
    name: String,
    kind: NoteKind,
    is: Box<dyn Fn(&str) -> bool>,
    /// `None`: no write to that container makes the note.
    stream: Option<Expect>,
    archive: Option<Expect>,
    writes: Box<dyn Fn() -> Writes>,
}

/// A write of `m` as every release, unchecked by `validate`.
fn every_release(m: &RawModel) -> Writes {
    Release::ALL
        .into_iter()
        .map(|r| {
            let notes = m
                .to_bytes(&options(r))
                .map(|w| w.notes)
                .map_err(|e| e.to_string());
            (format!("{r:?}"), r.container(), notes)
        })
        .collect()
}

fn case_of(
    kind: NoteKind,
    fragment: &str,
    m: RawModel,
    stream: Option<Expect>,
    archive: Option<Expect>,
) -> Case {
    let fragment = fragment.to_string();
    Case {
        name: format!("{kind:?} ({fragment})"),
        kind,
        is: Box::new(move |t: &str| t.contains(&fragment)),
        stream,
        archive,
        writes: Box::new(move || every_release(&m)),
    }
}

/// [`base`] changed by `put`.
fn with(put: impl FnOnce(&mut RawModel)) -> RawModel {
    let mut m = base();
    put(&mut m);
    m
}

fn styled(name: &str) -> Style {
    Style {
        name: name.into(),
        description: String::new(),
        guid: String::new(),
        settings: RenderingOptions::default(),
        watermarks: Vec::new(),
        strokes: None,
        items: Vec::new(),
    }
}

fn unheld_item() -> skpwright::StyleItem {
    let mut item = skpwright::StyleItem::default();
    item.id = 9999;
    item.value = skpwright::StyleValue::Other {
        kind: 99,
        text: "x".into(),
    };
    item
}

fn entry_dictionary(owner: Owner, key: &str, value: Value) -> Attributes {
    Attributes {
        owner,
        dictionaries: vec![Dictionary {
            name: "probe".into(),
            entries: vec![(key.into(), value)],
            ..Default::default()
        }],
    }
}

fn radial(edge: Option<u32>, arc: Option<Arc>) -> RadialDimension {
    RadialDimension {
        pid: 64,
        edge,
        arc,
        ..Default::default()
    }
}

fn anchor(kind: u32, entity: u32) -> skpwright::unstable::raw::Anchor {
    skpwright::unstable::raw::Anchor {
        kind: kind as _,
        entity: Some(entity),
        ..Default::default()
    }
}

/// A dictionary `top` above `levels` nested ones.
fn nested(levels: usize) -> Dictionary {
    let mut d = Dictionary::new("deep");
    for _ in 1..levels {
        let mut up = Dictionary::new("deep");
        up.children.push(d);
        d = up;
    }
    let mut top = Dictionary::new("top");
    top.children.push(d);
    top
}

fn two_layers(styles: Vec<(usize, usize)>) -> RawModel {
    with(|m| {
        let mut wide = m.layers[0].clone();
        wide.name = "Wide".into();
        m.layers.push(wide);
        m.layer_links.push((2, 1));
        m.features.layer_line_styles = styles;
    })
}

fn handles(m: &RawModel) -> Model {
    Model::from_raw(m.clone())
}

fn layer_subject(m: &RawModel, i: usize) -> Subject {
    Subject::Owner(OwnerId::Layer(handles(m).layers().nth(i).expect("layer")))
}

fn material_subject(m: &RawModel, i: usize) -> Subject {
    Subject::Owner(OwnerId::Material(
        handles(m).materials().nth(i).expect("material"),
    ))
}

fn scene_subject(m: &RawModel, i: usize) -> Subject {
    Subject::Owner(OwnerId::Scene(handles(m).scenes().nth(i).expect("scene")))
}

fn style_subject(m: &RawModel, i: usize) -> Subject {
    Subject::Owner(OwnerId::Style(handles(m).styles().nth(i).expect("style")))
}

/// `ReleaseLacks`: the content `wp10_capabilities` gives each capability.
fn capability_cases() -> Vec<Case> {
    use Capability as C;
    let lacks = |what: C, fragment: &str, expect: Expect| {
        let mut m = base();
        (case(what).0)(&mut m);
        case_of(
            NoteKind::ReleaseLacks(what),
            fragment,
            m,
            Some(expect),
            None,
        )
    };
    let mut out = vec![
        lacks(
            C::InstanceGuids,
            "instance identifiers are not stored",
            n(1),
        ),
        lacks(C::SceneThumbnails, "scene thumbnails are not stored", n(1)),
        lacks(
            C::Preview,
            "the document preview image is not stored",
            none(),
        ),
        lacks(C::AntiAliasedTextures, "anti-aliased textures", none()),
        lacks(C::DefinitionBehavior, "the behavior bits of", none()),
        lacks(C::GuideBounds, "guide-line bounds are not stored", n(1)),
        lacks(
            C::CameraTargetDistance,
            "the distance from a camera to its target",
            n(1),
        ),
        lacks(C::SelectedScene, "the selected scene is not stored", none()),
        lacks(C::InstanceNames, "instance names are not stored", n(1)),
        lacks(C::Locking, "locks are not stored", n(1)),
        lacks(C::ScenePhotos, "matched photos are not stored", n(1)),
        lacks(C::Styles, "styles are not stored by release", n(1)),
        lacks(C::DimensionFonts, "dimension fonts, alignment", none()),
        lacks(C::ScreenTextDefaults, "the screen-text font", none()),
        lacks(C::FontHeights, "font heights are not stored", none()),
        lacks(C::CameraView, "two-point perspective", none()),
        lacks(C::ScenePhotoSize, "matched-photo sizes and times", n(1)),
        lacks(
            C::PersistentIds,
            "persistent ids are not stored by release",
            none(),
        ),
        lacks(
            C::TexturePosition,
            "placements on faces and edges are left out",
            n(1),
        ),
    ];
    // Two dictionaries, so that the count is told from a count of owners.
    let attributes = with(|m| {
        let mut a = dictionary(Owner::Definition(0), "probe");
        a.dictionaries.push(
            dictionary(Owner::Definition(0), "other")
                .dictionaries
                .remove(0),
        );
        m.dictionaries = vec![a];
    });
    out.push(case_of(
        NoteKind::ReleaseLacks(C::Attributes),
        "attribute dictionaries are not stored by release",
        attributes,
        Some(n(2)),
        None,
    ));
    out.push(case_of(
        NoteKind::ReleaseLacks(C::Preview),
        "the ModelProperties dictionary is not stored",
        with(|m| m.dictionaries = vec![dictionary(Owner::Model, "ModelProperties")]),
        Some(none()),
        None,
    ));
    out
}

/// `ReleaseLacksFeature`: the stream writer's words for a feature, pinned
/// here, and the archive writer's.
fn feature_cases() -> Vec<Case> {
    use Feature as F;
    // Feature, its words, made by a stream write, made by an archive write.
    let table: &[(F, &str, bool, bool)] = &[
        (F::HatchPatterns, "hatch patterns", true, true),
        (F::MaterialHatch, "material hatch patterns", true, true),
        (F::InstanceHatch, "instance hatch patterns", true, true),
        (F::SectionHatch, "section plane hatch patterns", true, true),
        (
            F::RenderHatch,
            "the section hatch of the display settings",
            true,
            true,
        ),
        (F::LayerFolders, "layer folders", true, true),
        (F::CurrentStyle, "current style records", true, false),
        (F::LayerLineStyles, "layer line styles", true, false),
        (F::LayerPageBehavior, "layer page behaviors", true, true),
        (F::Crs, "the coordinate reference system", true, true),
        (F::PbrMaterials, "physically based materials", true, true),
        (F::OcclusionMaps, "occlusion maps", false, true),
        (F::Environments, "environments", true, true),
        (F::PageEnvironments, "page environments", true, true),
        (F::PageExtras, "page extras", true, true),
        (F::Snaps, "snaps", true, true),
        (F::Procedures, "procedures", true, true),
        (F::ProcedureKinds, "procedure kinds", true, true),
        (
            F::DefaultSectionFillStyle,
            "the default section fill style",
            false,
            true,
        ),
    ];
    table
        .iter()
        .map(|&(feature, words, stream, archive)| {
            assert_eq!(feature.describe(), words, "{feature:?}");
            let mut m = base();
            use_feature(feature, &mut m);
            let mut c = case_of(
                NoteKind::ReleaseLacksFeature(feature),
                words,
                m,
                stream.then(|| n(1)),
                archive.then(|| n(1)),
            );
            let in_stream = format!("{words} are not stored by release ");
            let in_archive = format!(" does not hold {words}; ");
            c.is = Box::new(move |t: &str| {
                t.starts_with(&in_stream)
                    || (t.starts_with("release 20") && t.contains(&in_archive))
            });
            c
        })
        .collect()
}

/// The kinds with no payload that a write of a built model makes.
fn plain_cases() -> Vec<Case> {
    use NoteKind as K;
    const BAD: u32 = u32::MAX - 7;
    let mut out = Vec::new();
    let mut add =
        |kind: K, fragment: &str, m: RawModel, stream: Option<Expect>, archive: Option<Expect>| {
            out.push(case_of(kind, fragment, m, stream, archive));
        };

    add(
        K::DictionaryEntriesLeftOut,
        "dictionary entries with an empty key",
        with(|m| m.dictionaries = vec![entry_dictionary(Owner::Definition(0), "", Value::Int(1))]),
        Some(n(1)),
        None,
    );
    let m = with(|m| {
        if let Material::Textured { image_bytes, .. } = &mut m.materials[0] {
            *image_bytes = None;
        }
    });
    let s = material_subject(&m, 0);
    add(
        K::MaterialWithoutImage,
        "has no image and is written as its",
        m,
        Some(about(s)),
        None,
    );
    let m = two_layers(vec![(1, 40)]);
    let s = layer_subject(&m, 1);
    add(
        K::CustomLayerLineStyle,
        "the line style of layer(s)",
        m,
        Some(about(s)),
        Some(about(s)),
    );
    add(
        K::CustomLayerLineStyle,
        "the line style of layer(s)",
        two_layers(vec![(0, 40), (1, 41)]),
        Some(none()),
        Some(none()),
    );
    add(
        K::DanglingRelationship,
        "relationship",
        with(|m| root(m).relationships = vec![[50, BAD]]),
        Some(none()),
        Some(n(1)),
    );
    add(
        K::DanglingTextAnchor,
        "is anchored to an entity the file does not hold",
        with(|m| {
            m.texts = vec![Text {
                content: "words".into(),
                anchor: anchor(2, BAD),
                ..Default::default()
            }]
        }),
        Some(none()),
        None,
    );
    add(
        K::DanglingDimensionAnchor,
        "is anchored to an entity the file does not hold",
        with(|m| {
            let mut d = linear_dimension(None);
            d.start = anchor(2, BAD);
            m.dimensions = vec![d];
        }),
        Some(none()),
        None,
    );
    add(
        K::EdgelessRadialDimension,
        "names no edge and holds no arc",
        with(|m| m.radial_dimensions = vec![radial(None, None)]),
        Some(none()),
        None,
    );
    add(
        K::EdgelessRadialDimension,
        "radial dimensions name no edge",
        with(|m| m.radial_dimensions = vec![radial(None, Some(arc()))]),
        None,
        Some(n(1)),
    );
    add(
        K::RadialDimensionEdgeMissing,
        "an edge ",
        with(|m| m.radial_dimensions = vec![radial(Some(BAD), None)]),
        Some(none()),
        Some(n(1)),
    );
    let m = with(|m| {
        let mut other = styled("Other");
        other.items = vec![unheld_item()];
        m.styles = vec![styled("First"), other];
        m.active_style = Some(0);
    });
    let s = style_subject(&m, 1);
    add(
        K::StyleItemValueType,
        "item 9999 is left out: its value type has no 2017 form",
        m,
        Some(about(s)),
        None,
    );
    // The current settings alone hold the value: the note is about the
    // active style.
    let m = with(|m| {
        m.styles = vec![styled("First"), styled("Other")];
        m.active_style = Some(1);
        let mut ro = RenderingOptions::default();
        ro.ambient_occlusion_distance = Some(12.0);
        m.rendering = Some(ro);
    });
    let s = style_subject(&m, 1);
    add(
        K::StyleItemValueType,
        "item 8102 is left out: its value type has no 2017 form",
        m,
        Some(about(s)),
        None,
    );
    // No style in the model: the default style a stream file is written
    // with names no style of the model, so the note has no subject.
    let m = with(|m| {
        m.styles = Vec::new();
        m.active_style = None;
        let mut ro = RenderingOptions::default();
        ro.ambient_occlusion_distance = Some(12.0);
        m.rendering = Some(ro);
    });
    add(
        K::StyleItemValueType,
        "item 8102 is left out: its value type has no 2017 form",
        m,
        Some(none()),
        None,
    );
    // Styles, but no active one: the current settings name no style.
    let m = with(|m| {
        m.styles = vec![styled("First"), styled("Other")];
        m.active_style = None;
        let mut ro = RenderingOptions::default();
        ro.ambient_occlusion_distance = Some(12.0);
        m.rendering = Some(ro);
    });
    add(
        K::StyleItemValueType,
        "item 8102 is left out: its value type has no 2017 form",
        m,
        Some(none()),
        None,
    );
    add(
        K::WatermarkWithoutImage,
        "has no image and is left out",
        with(|m| {
            m.watermarks = vec![skpwright::Watermark {
                name: "mark".into(),
                image_bytes: None,
                blend: 1.0,
                scale: 1.0,
                ..Default::default()
            }]
        }),
        Some(none()),
        Some(none()),
    );
    let m = with(|m| {
        let mut second = scene("b");
        second.hidden_entities = vec![BAD];
        m.scenes = vec![scene("a"), second];
    });
    let s = scene_subject(&m, 1);
    add(
        K::DanglingSceneReference,
        "which the file does not hold",
        m,
        Some(about(s)),
        None,
    );
    add(
        K::ArcRadius,
        "arcs have a radius",
        with(|m| {
            let mut a = arc();
            a.radius_m = 2.0;
            let r = root(m);
            r.curves = vec![Curve {
                pid: 8,
                members: 1,
                arc: Some(a),
            }];
            r.curve_members = vec![1];
            r.mesh.edges[0].curve = Some(0);
        }),
        Some(n(1)),
        None,
    );
    add(
        K::TexturePins,
        "texture pins are left out",
        with(|m| {
            let mut t = skpwright::FaceTexture {
                front: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
                back: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
                front_extra: [0.0; 3],
                back_extra: [0.0; 3],
                front_pins: vec![[0.0; 4]; 6],
                back_pins: vec![[0.0; 4]; 5],
                flags: [0; 2],
            };
            let two = vec![t.clone(), {
                t.back_pins.truncate(4);
                t
            }];
            m.edge_textures.insert(Owner::Edge(0, 0), two);
        }),
        Some(n(5)),
        None,
    );
    add(
        K::GuideDashPatterns,
        "guide dash patterns are not stored",
        with(|m| {
            m.guides = vec![Guide {
                pid: 63,
                stipple: 0x0F0F,
                bounds: [-1e30, 1e30],
                ..Default::default()
            }]
        }),
        Some(n(1)),
        None,
    );
    add(
        K::DisplaySettingsDefault,
        "display settings are not stored by release",
        with(case(Capability::SectionFill).0),
        Some(none()),
        None,
    );
    add(
        K::SettingsDictionarySets,
        "dictionary sets of lists or settings",
        with(|m| m.dictionaries = vec![dictionary(Owner::Definitions, "probe")]),
        Some(n(1)),
        None,
    );
    add(
        K::DictionaryFlags,
        "dictionary flags are not stored",
        with(|m| {
            let mut a = dictionary(Owner::Definition(0), "probe");
            a.dictionaries[0].flag = 1;
            m.dictionaries = vec![a];
        }),
        Some(none()),
        None,
    );
    add(
        K::DefinitionBehaviorWord,
        "the behavior word after a definition's bits",
        with(|m| m.definitions[0].behavior.extra = 5),
        Some(none()),
        None,
    );
    add(
        K::JpegQualities,
        "JPEG qualities are not stored",
        with(|m| {
            if let Material::Textured { jpeg_quality, .. } = &mut m.materials[0] {
                *jpeg_quality = Some(80);
            }
        }),
        Some(none()),
        None,
    );
    let unknown = with(|m| {
        if let Material::Textured {
            jpeg_quality,
            image_bytes,
            ..
        } = &mut m.materials[0]
        {
            *jpeg_quality = None;
            *image_bytes = Some(vec![1; 30]);
        }
    });
    add(
        K::UnknownImageFormat,
        "whose first bytes tell no known format",
        unknown,
        Some(n(1)),
        Some(n(1)),
    );
    let m = with(|m| m.geometry[0].mesh.faces[0].pid = u32::MAX);
    let model = handles(&m);
    let lists = (model.definitions().map(Entities::Definition)).chain([Entities::Root]);
    let face = (lists.flat_map(|l| model.faces(l)))
        .find(|&f| model.face(f).expect("face").persistent_id() == u32::MAX)
        .expect("the face");
    let s = Subject::Owner(OwnerId::Face(face));
    add(
        K::RenumberedPersistentId,
        "no persistent id can follow",
        m,
        Some(about(s)),
        Some(about(s)),
    );
    add(
        K::ClassificationSchemas,
        "classification schemas are not stored",
        with(|m| {
            m.classifications = ["a", "b"]
                .map(|name| skpwright::Classification {
                    name: name.into(),
                    source_path: format!("{name}.skc"),
                    data: vec![1, 2, 3],
                })
                .to_vec()
        }),
        Some(n(2)),
        None,
    );
    add(
        K::RunWithoutDefinition,
        "which no definition has",
        with(|m| {
            let run = GeometryRun {
                def_index: Some(77),
                mesh: m.geometry[0].mesh.clone(),
                ..Default::default()
            };
            m.geometry.push(run);
        }),
        Some(none()),
        None,
    );
    add(
        K::RenewedStyleIdentifier,
        "styles shared an identifier",
        with(|m| {
            let mut a = styled("a");
            a.guid = "0123456789abcdef0123456789abcdef".into();
            let mut b = a.clone();
            b.name = "b".into();
            m.styles = vec![a, b];
        }),
        Some(n(1)),
        None,
    );
    add(
        K::NestedDictionariesTooDeep,
        "levels deep are left out",
        with(|m| {
            m.dictionaries = vec![Attributes {
                owner: Owner::Definition(0),
                dictionaries: vec![nested(19)],
            }]
        }),
        Some(n(3)),
        Some(n(3)),
    );
    add(
        K::SceneUnsavedSettings,
        "the scene does not save that property",
        with(|m| {
            let mut s = scene("a");
            s.saved = skpwright::SceneProperties(0);
            m.scenes = vec![s];
            m.dictionaries = vec![dictionary(Owner::SceneShadowInfo(0), "probe")];
        }),
        Some(n(1)),
        None,
    );
    add(
        K::XmlCharactersLeftOut,
        "characters XML 1.0 cannot carry are left out of the file's XML",
        with(|m| {
            let mut s = styled("a");
            s.description = "q\u{1}w".into();
            m.styles = vec![s];
        }),
        None,
        Some(Expect {
            count: Count::Leading,
            subject: None,
        }),
    );
    add(
        K::SectionHatchColor,
        "the section hatch of the display settings names a color",
        {
            let mut m = corpus("2027/g-render-hatch.skp");
            m.rendering.as_mut().expect("rendering").section_fill_color = Some([11, 22, 33, 255]);
            m
        },
        None,
        Some(none()),
    );
    add(
        K::CurrentSettingsRenamed,
        "the current-settings record is written as",
        with(|m| {
            m.features.current_style = Some(skpwright::CurrentStyle {
                name: "a/b".into(),
                ..Default::default()
            })
        }),
        None,
        Some(none()),
    );
    add(
        K::JpegPreview,
        "previews are JPEGs",
        with(|m| m.thumbnail = Some(vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 0])),
        None,
        Some(n(1)),
    );
    add(
        K::PreviewKind,
        "previews are of a kind this row does not hold",
        with(|m| m.thumbnail = Some(b"GIF89a".to_vec())),
        None,
        Some(n(1)),
    );
    add(
        K::SceneDefaultSectionFillStyle,
        "does not hold the default section fill style of a scene",
        with(|m| {
            let mut s = scene("a");
            let mut ro = RenderingOptions::default();
            ro.default_section_fill_style = Some(true);
            s.rendering = Some(ro);
            m.scenes = vec![s];
        }),
        None,
        Some(n(1)),
    );
    add(
        K::CrossingAnchor,
        "anchored where two edges meet",
        with(|m| {
            root(m).mesh.edges[0].pid = 70;
            let mut d = linear_dimension(None);
            d.start = anchor(9, 70);
            d.start.second = Some(BAD);
            m.dimensions = vec![d];
        }),
        None,
        Some(n(1)),
    );
    add(
        K::DictionarySettingsWithoutRecord,
        "settings or lists with dictionaries have no record",
        with(|m| m.dictionaries = vec![dictionary(Owner::HatchPattern(99), "probe")]),
        None,
        Some(n(1)),
    );
    add(
        K::MaterialDictionaryValueType,
        "of types material.xml is not known to hold",
        with(|m| m.dictionaries = vec![entry_dictionary(Owner::Material(0), "k", Value::Nil)]),
        None,
        Some(n(1)),
    );
    add(
        K::MaterialXmlCharacters,
        "are left out of material dictionaries",
        with(|m| {
            let text = Value::Text("a\u{fffe}b".into());
            m.dictionaries = vec![entry_dictionary(Owner::Material(0), "k", text)];
        }),
        None,
        Some(n(1)),
    );
    let m = with(|m| {
        if let Material::Textured {
            colorized,
            avg_rgba,
            ..
        } = &mut m.materials[0]
        {
            *colorized = true;
            *avg_rgba = Some([10, 20, 30, 128]);
        }
    });
    let s = material_subject(&m, 0);
    add(
        K::MaterialColorAlpha,
        "materials have a color alpha",
        m,
        None,
        Some(Expect {
            count: Count::Is(1),
            subject: Some(s),
        }),
    );
    add(
        K::TextureAverageColor,
        "average colors of textures",
        with(|m| {
            if let Material::Textured {
                colorized,
                avg_rgba,
                texture_avg_rgba,
                ..
            } = &mut m.materials[0]
            {
                *colorized = true;
                *avg_rgba = Some([10, 20, 30, 255]);
                *texture_avg_rgba = Some([200, 100, 50, 255]);
            }
        }),
        Some(n(1)),
        None,
    );
    add(
        K::MaterialDictionaryFlag,
        "dictionaries of materials have a flag",
        with(|m| {
            let mut a = dictionary(Owner::Material(0), "probe");
            a.dictionaries[0].flag = 1;
            m.dictionaries = vec![a];
        }),
        None,
        Some(n(1)),
    );
    add(
        K::DictionaryValueType,
        "dictionary values are of types the 2026 container",
        with(|m| {
            let value = Value::Float(1.0);
            m.dictionaries = vec![entry_dictionary(Owner::Definition(0), "k", value)];
        }),
        None,
        Some(n(1)),
    );
    add(
        K::StyleDefaultSectionFillStyle,
        "a named style does not hold",
        with(|m| {
            let mut s = styled("a");
            s.settings.default_section_fill_style = Some(true);
            m.styles = vec![s];
        }),
        None,
        Some(n(1)),
    );
    add(
        K::FeatureDictionaries,
        "does not hold the dictionaries of hatch patterns, layer folders and environments",
        with(|m| m.dictionaries = vec![dictionary(Owner::HatchPatterns, "probe")]),
        None,
        Some(n(1)),
    );
    add(
        K::StyleSettings,
        "does not hold style settings",
        {
            // A horizon color of a style's own, which rows before 23
            // have no item for.
            let mut m = corpus("2027/j-horizon.skp");
            for s in &mut m.styles {
                s.settings.horizon_color = Some([1, 2, 3, 255]);
            }
            m
        },
        None,
        Some(none()),
    );
    add(
        K::AmbientOcclusionSettings,
        "does not hold some ambient occlusion settings",
        corpus("2027/g-render-ao.skp"),
        None,
        Some(none()),
    );
    add(
        K::PbrAttributes,
        "does not hold some physically based material attributes",
        corpus("2027/g-pbr-full.skp"),
        None,
        Some(n(1)),
    );
    // What the read left in the model, noted by both writers.
    add(
        K::DictionaryNestingCut,
        "the file read held dictionaries nested past",
        with(|m| {
            m.diagnostics = vec![Diagnostic::DictionaryNesting {
                owner: Owner::Model,
                level: 17,
            }]
        }),
        Some(n(1)),
        Some(n(1)),
    );
    add(
        K::CameraUpVector,
        "cameras have an up vector that is not finite",
        with(|m| {
            (case(Capability::CameraView).0)(m);
            m.camera.as_mut().expect("camera").up = [f64::NAN, 0.0, 1.0];
        }),
        Some(n(1)),
        Some(n(1)),
    );
    add(
        K::EarlierCopy,
        "the file holds an earlier copy of itself",
        with(|m| m.diagnostics = vec![Diagnostic::EarlierCopy { len: 10 }]),
        Some(none()),
        Some(none()),
    );
    out
}

/// A row without `IsLive` is no release's own, so every build is written.
fn live_case() -> Case {
    let mut m = corpus("2017/box.skp");
    let properties = m
        .dictionaries
        .iter_mut()
        .filter(|a| a.owner == Owner::Model)
        .flat_map(|a| &mut a.dictionaries)
        .find(|d| d.name == "ModelProperties")
        .expect("box holds the model properties");
    properties.entries.retain(|(k, _)| k != "IsLive");
    properties
        .entries
        .push(("IsLive".into(), Value::Bool(true)));
    let mut c = case_of(
        NoteKind::LiveSetting,
        "does not hold the live setting",
        base(),
        None,
        Some(none()),
    );
    c.writes = Box::new(move || {
        Build::rows()
            .iter()
            .map(|&b| {
                let notes = m
                    .to_archive_with(ArchiveTarget::Build(b), env())
                    .map(|(_, notes)| notes.to_vec())
                    .map_err(|e| e.to_string());
                ("a build".to_string(), Container::Archive, notes)
            })
            .collect()
    });
    c
}

/// Write the tree of an archive file anew with `edit` applied.
fn edited_tree(edit: impl FnOnce(&mut Record)) -> Vec<u8> {
    let mut d = ArchiveDocument::open(&corpus_bytes("2027/n-base.skp")).unwrap();
    let mut tree = d.tree().unwrap();
    edit(&mut tree);
    d.set_tree(&tree);
    d.write().unwrap()
}

/// The procedure registry (`0x0215`), a top-level container, replaced.
fn with_registry(new: Record) -> Vec<u8> {
    edited_tree(|tree| {
        let kids = tree.children_mut().expect("kids");
        let at = kids.iter().position(|r| r.tag == 0x0215).expect("0x0215");
        kids[at] = new;
    })
}

/// The notes of the parse of the records of `file`.
fn parsed_records(file: Vec<u8>) -> Writes {
    let mut d = ArchiveDocument::open(&file).unwrap();
    let notes = d
        .tree()
        .map(|_| d.notes().to_vec())
        .map_err(|e| e.to_string());
    vec![("parsed".to_string(), Container::Archive, notes)]
}

/// The kinds made where a file is parsed.
fn parse_cases() -> Vec<Case> {
    let parsed = |kind: NoteKind, fragment: &str, writes: Box<dyn Fn() -> Writes>| {
        let mut c = case_of(kind, fragment, base(), None, Some(none()));
        c.name = format!("{kind:?} at parse");
        c.writes = writes;
        c
    };
    vec![
        parsed(
            NoteKind::RecordNotTiled,
            "does not tile as records",
            Box::new(|| {
                parsed_records(with_registry(Record::leaf(
                    0x0215,
                    vec![0xDC, 0x05, 0xFF, 0xFF, 0, 0, 1, 2],
                )))
            }),
        ),
        parsed(
            NoteKind::RecordTooDeep,
            "nested deeper than 64",
            Box::new(|| {
                let mut r = Record::kids(0x0215, vec![Record::empty(0x7D82)]);
                for _ in 0..70 {
                    r = Record::kids(0x0215, vec![r]);
                }
                parsed_records(with_registry(r))
            }),
        ),
        parsed(
            NoteKind::EarlierCopy,
            "the file holds an earlier copy of itself",
            Box::new(|| {
                let one = corpus_bytes("2027/n-base.skp");
                let doc = Document::parse(&[one.as_slice(), &one].concat()).unwrap();
                vec![("opened".to_string(), Container::Archive, Ok(doc.notes()))]
            }),
        ),
    ]
}

fn cases() -> Vec<Case> {
    let mut out = capability_cases();
    out.extend(feature_cases());
    out.extend(plain_cases());
    out.push(live_case());
    out.extend(parse_cases());
    out
}

/// The faults of one case; empty when its notes are as expected.
fn faults(case: &Case) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = [false, false];
    let mut errors = Vec::new();
    for (what, container, notes) in (case.writes)() {
        let notes = match notes {
            Ok(n) => n,
            Err(e) => {
                errors.push(format!("{what}: {e}"));
                continue;
            }
        };
        let (at, expect) = match container {
            Container::Archive => (1, case.archive),
            _ => (0, case.stream),
        };
        for note in notes {
            let text = note.message();
            let ours = (case.is)(text);
            if !ours {
                if note.kind() == case.kind && expect.is_some() && out.len() < 3 {
                    // Another case of this kind may have other words.
                    if !matches!(
                        case.kind,
                        NoteKind::StyleItemValueType
                            | NoteKind::ReleaseLacks(Capability::Preview)
                            | NoteKind::EdgelessRadialDimension
                    ) {
                        out.push(format!("{what}: {:?} is also on {text:?}", case.kind));
                    }
                }
                continue;
            }
            let Some(expect) = expect else {
                // The other writer's note of the same words.
                if note.kind() == case.kind {
                    out.push(format!("{what}: not expected: {text:?}"));
                }
                continue;
            };
            seen[at] = true;
            let count = match expect.count {
                Count::No => None,
                Count::Is(n) => Some(n),
                Count::Leading => text.split(' ').next().and_then(|t| t.parse().ok()),
            };
            if (note.kind(), note.count(), note.subject()) != (case.kind, count, expect.subject) {
                out.push(format!(
                    "{what}: {text:?}: kind {:?} count {:?} subject {:?}, expected {:?} {count:?} {:?}",
                    note.kind(),
                    note.count(),
                    note.subject(),
                    case.kind,
                    expect.subject
                ));
                break;
            }
        }
    }
    for (at, expect, container) in [(0, case.stream, "stream"), (1, case.archive, "archive")] {
        if expect.is_some() && !seen[at] {
            out.push(format!(
                "no {container} write made the note (errors: {:?})",
                errors.first()
            ));
        }
    }
    out.truncate(4);
    out
}

#[test]
fn every_case_has_its_kind_count_and_subject() {
    let mut failed = Vec::new();
    for case in cases() {
        for fault in faults(&case) {
            failed.push(format!("{}: {fault}", case.name));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

// ------------------------------------------------------------- coverage

/// Members nothing makes (`Capability`s reported by feature or with no
/// note, the flag every archive row holds, and the kind the gate skips).
fn never_made(kind: NoteKind) -> bool {
    use Capability as C;
    matches!(
        kind,
        NoteKind::ReleaseLacks(
            C::Watermarks
                | C::DynamicAttributes
                | C::SectionPlaneNames
                | C::SectionFill
                | C::LayerFolders
                | C::LayerLineStyles
        ) | NoteKind::ReleaseLacksFeature(Feature::ModifiedStyle)
            // Every model that would reach the note is refused by the
            // check both writers make first.
            | NoteKind::InstanceWithoutDefinition
            | NoteKind::SketchUpAlters(FindingKind::Unwritable)
    )
}

/// Members a later work package makes.
fn made_later(kind: NoteKind) -> bool {
    use CarriedFamily as F;
    use NoteKind as K;
    match kind {
        K::StreamSceneFlags
        | K::SceneSectionFill
        | K::DefinitionPoint
        | K::ImageWithoutPath
        | K::EngineeringLengthFormat => true,
        K::CarriedValueReplaced(f) => !matches!(
            f,
            F::NestedBlock
                | F::OptionSet
                | F::MaterialBlock
                | F::FileLevelRecord
                | F::ArchiveEntry
                | F::Constant
        ),
        _ => false,
    }
}

/// Members a unit test elsewhere produces.
fn produced_elsewhere(kind: NoteKind) -> bool {
    use CarriedFamily as F;
    matches!(
        kind,
        // `validate_tests::every_finding_kind_has_its_note_kind`
        NoteKind::SketchUpAlters(_)
        // `nested_dictionaries::note_kind_of_a_lost_nested_block`
        | NoteKind::CarriedValueReplaced(F::NestedBlock)
        // `carried_option_sets::note_kind_of_a_dropped_option_set`
        | NoteKind::CarriedValueReplaced(F::OptionSet)
        // `material_dictionaries::note_kind_of_unread_material_values`
        | NoteKind::CarriedValueReplaced(F::MaterialBlock)
        // `note_kinds::cases::a_write_of_a_model_read_in_part_says_so_once`
        | NoteKind::ReadInPart
        // `unrecognized_content::an_unknown_record_inside_an_entity_is_skipped`
        | NoteKind::UnreadRecords
        // `unrecognized_content::a_write_at_a_stream_release_drops_the_additions_with_a_note`
        | NoteKind::CarriedValueReplaced(F::FileLevelRecord)
        | NoteKind::CarriedValueReplaced(F::ArchiveEntry)
        // `constants_kept`
        | NoteKind::CarriedValueReplaced(F::Constant)
        // Made by a load, not by a write: `json_state`
        | NoteKind::CarriedSectionIgnored
    )
}

#[test]
fn every_made_note_kind_is_produced() {
    let mut produced = Vec::new();
    for case in cases() {
        for (_, _, notes) in (case.writes)() {
            for note in notes.unwrap_or_default() {
                if note.kind() == case.kind && (case.is)(note.message()) {
                    produced.push(case.kind);
                }
            }
        }
    }
    let missing: Vec<String> = NoteKind::ALL
        .iter()
        .filter(|&&k| !never_made(k) && !made_later(k) && !produced_elsewhere(k))
        .filter(|k| !produced.contains(k))
        .map(|k| format!("{k:?}"))
        .collect();
    assert!(
        missing.is_empty(),
        "{} kinds are not produced:\n{}",
        missing.len(),
        missing.join("\n")
    );
}

// --------------------------------------------------- read in part, parsed

fn read_in_part_model() -> RawModel {
    with(|m| {
        m.diagnostics = vec![
            Diagnostic::Skipped {
                class: "probe".into(),
                at: 0,
                bytes: 1,
            },
            Diagnostic::DictionaryNesting {
                owner: Owner::Model,
                level: 17,
            },
            // Says nothing was lost.
            Diagnostic::EarlierCopy { len: 10 },
        ];
    })
}

/// Tells the files of tests that run together apart.
static FILES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The notes of every way to build a document from `m`.
fn every_path(m: &RawModel) -> Vec<(String, Vec<Note>)> {
    let public = Model::from_raw(m.clone());
    let mut out = Vec::new();
    for r in [
        Release::R3,
        Release::R2017,
        Release::R2020,
        Release::R2021,
        Release::LATEST,
    ] {
        let o = options(r).unchecked();
        out.push((format!("raw {r:?}"), m.to_bytes(&o).unwrap().notes));
        out.push((format!("public {r:?}"), public.to_bytes(&o).unwrap().notes));
        out.push((
            format!("document {r:?}"),
            Document::from_model(&public, &o).unwrap().notes(),
        ));
        let path = std::env::temp_dir().join(format!(
            "skpwright-note-kinds-{}-{}-{r:?}.skp",
            std::process::id(),
            FILES.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        out.push((format!("write {r:?}"), public.write(&path, &o).unwrap()));
        std::fs::remove_file(path).unwrap();
    }
    for r in [Release::R2017, Release::R2020] {
        let d = StreamDocument::from_model_with(m, r, env()).unwrap();
        out.push((format!("stream document {r:?}"), d.notes().to_vec()));
    }
    let d = ArchiveDocument::from_model_with(m, env()).unwrap();
    out.push(("archive document".to_string(), d.notes().to_vec()));
    let (_, notes) = m.to_archive_with(ArchiveTarget::ByContent, env()).unwrap();
    out.push(("to_archive".to_string(), notes.to_vec()));
    out
}

#[test]
fn a_write_of_a_model_read_in_part_says_so_once() {
    let want = "the file was read in part (2 diagnostics); \
                what the read skipped is not in the written file";
    let mut failed = Vec::new();
    for (what, notes) in every_path(&read_in_part_model()) {
        let found: Vec<&Note> = notes
            .iter()
            .filter(|n| n.kind() == NoteKind::ReadInPart)
            .collect();
        let got: Vec<_> = found
            .iter()
            .map(|n| (n.message(), n.count(), n.subject()))
            .collect();
        if got != [(want, Some(2), None)] {
            failed.push(format!("{what}: {got:?}"));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn a_write_of_a_whole_model_does_not_say_read_in_part() {
    let whole = with(|m| m.diagnostics = vec![Diagnostic::EarlierCopy { len: 10 }]);
    for (what, notes) in every_path(&whole) {
        assert!(
            !notes.iter().any(|n| n.message().contains("read in part")),
            "{what}: {notes:?}"
        );
    }
}

fn is_parse_time(n: &Note) -> bool {
    matches!(
        n.kind(),
        NoteKind::EarlierCopy | NoteKind::RecordTooDeep | NoteKind::RecordNotTiled
    ) && n.count().is_none()
        && n.subject().is_none()
}

/// A file with `meta/meta.dat`'s model revision (`0x74`) set to 19, which
/// reads as a model read in part.
fn newer_revision() -> Vec<u8> {
    let mut doc = ArchiveDocument::open(&corpus_bytes("2027/n-base.skp")).unwrap();
    let mut meta = doc.entry("meta/meta.dat").unwrap().to_vec();
    let at = meta
        .windows(6)
        .position(|w| w == [0x74, 0, 2, 0, 0, 0])
        .expect("0x74")
        + 6;
    meta[at..at + 2].copy_from_slice(&19u16.to_le_bytes());
    doc.set_entry("meta/meta.dat", meta);
    doc.write().unwrap()
}

/// R3.2: what `copy` and `repack` print. An opened document holds only what
/// its parse found.
#[test]
fn an_opened_archive_file_carries_only_parse_time_notes() {
    let one = newer_revision();
    let two = [one.as_slice(), &one].concat();
    let mut doc = Document::parse(&two).unwrap();
    assert!(doc.model().unwrap().read_in_part(), "the fixture");
    let opened = doc.notes();
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert!(opened.iter().all(is_parse_time), "{opened:?}");
    doc.repack().unwrap();
    assert!(doc.notes().iter().all(is_parse_time), "{:?}", doc.notes());
}

#[test]
fn an_opened_stream_file_carries_no_model_notes() {
    for file in ["2017/box.skp", "2017/png-texture.skp", "3/box.skp"] {
        let mut doc = Document::parse(&corpus_bytes(file)).unwrap();
        assert!(doc.notes().is_empty(), "{file}: {:?}", doc.notes());
        doc.repack().unwrap();
        assert!(doc.notes().is_empty(), "{file}: {:?}", doc.notes());
    }
}

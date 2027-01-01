//! What a write could not hold, as a typed [`Note`].

use crate::{Capability, Feature, FindingKind, Subject};

/// What a write could not hold or left out: a sentence, its
/// [kind](NoteKind), and where there is one the number of things lost and
/// the thing they belong to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    kind: NoteKind,
    count: Option<usize>,
    subject: Option<Subject>,
    message: String,
}

impl Note {
    /// A note with no count and no subject.
    #[cfg_attr(
        not(test),
        deny(
            clippy::indexing_slicing,
            clippy::arithmetic_side_effects,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::string_slice
        )
    )]
    pub(crate) fn new(kind: NoteKind, message: impl Into<String>) -> Note {
        Note {
            kind,
            count: None,
            subject: None,
            message: message.into(),
        }
    }

    /// A note whose message says `count` things are lost.
    pub(crate) fn counted(kind: NoteKind, count: usize, message: impl Into<String>) -> Note {
        Note {
            kind,
            count: Some(count),
            subject: None,
            message: message.into(),
        }
    }

    /// The note, about `subject`.
    #[cfg_attr(
        not(test),
        deny(
            clippy::indexing_slicing,
            clippy::arithmetic_side_effects,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::string_slice
        )
    )]
    pub(crate) fn about(mut self, subject: Subject) -> Note {
        self.subject = Some(subject);
        self
    }

    /// What was lost.
    pub fn kind(&self) -> NoteKind {
        self.kind
    }

    /// The number of things lost that the message gives, where it gives one.
    pub fn count(&self) -> Option<usize> {
        self.count
    }

    /// The one material, layer, scene, style or definition the note is
    /// about, where there is exactly one.
    pub fn subject(&self) -> Option<Subject> {
        self.subject
    }

    /// The note's text.
    #[cfg_attr(
        not(test),
        deny(
            clippy::indexing_slicing,
            clippy::arithmetic_side_effects,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::string_slice
        )
    )]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for Note {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

macro_rules! carried_families {
    ($($(#[$doc:meta])* $name:ident: $describe:literal,)*) => {
        /// A family of values that the model carries from the file it was
        /// read from, for [`NoteKind::CarriedValueReplaced`].
        #[non_exhaustive]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum CarriedFamily {
            $($(#[$doc])* $name,)*
        }

        impl CarriedFamily {
            /// Every family, each once.
            pub const ALL: &'static [CarriedFamily] = &[$(CarriedFamily::$name),*];

            /// What the family is, in the plural.
            pub fn describe(self) -> &'static str {
                match self {
                    $(CarriedFamily::$name => $describe,)*
                }
            }
        }
    };
}

carried_families! {
    /// Camera bytes.
    CameraByte: "camera bytes",
    /// Paint flags.
    PaintFlag: "paint flags",
    /// Meta strings.
    MetaString: "meta strings",
    /// Option sets.
    OptionSet: "option sets",
    /// Line style colors.
    LineColor: "line style colors",
    /// Save history entries.
    HistoryEntry: "save history entries",
    /// Material dictionary blocks.
    MaterialBlock: "material dictionary blocks",
    /// Watermark image names, and the absence of an image's fitting
    /// records.
    WatermarkImage: "watermark image records",
    /// Style colors in the older form.
    OldColor: "style colors in the older form",
    /// Style texts.
    StyleText: "style texts",
    /// Nested dictionary blocks.
    NestedBlock: "nested dictionary blocks",
    /// Material source values.
    MaterialSource: "material source values",
    /// Display records.
    DisplayRecord: "display records",
    /// Current-settings documents.
    WorkingStyle: "current-settings documents",
    /// Undecoded fields.
    UndecodedField: "undecoded fields",
    /// File-level records.
    FileLevelRecord: "file-level records",
    /// Archive entries.
    ArchiveEntry: "archive entries",
    /// Values SketchUp normally writes as a constant.
    Constant: "values SketchUp normally writes as a constant",
}

macro_rules! note_kinds {
    ($($(#[$doc:meta])* $name:ident: $describe:literal,)*) => {
        /// What a [`Note`] reports as lost or changed.
        #[non_exhaustive]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum NoteKind {
            /// The release does not hold this kind of content. Layer
            /// folders and layer line styles are reported as
            /// [`ReleaseLacksFeature`](Self::ReleaseLacksFeature) instead.
            ReleaseLacks(Capability),
            /// The release does not hold this feature.
            ReleaseLacksFeature(Feature),
            /// SketchUp changes or drops what holds this condition when it
            /// opens the file.
            SketchUpAlters(FindingKind),
            /// A value carried from the file read was not written as read.
            CarriedValueReplaced(CarriedFamily),
            $($(#[$doc])* $name,)*
        }

        /// The kinds with no payload.
        const PLAIN: &[NoteKind] = &[$(NoteKind::$name),*];

        impl NoteKind {
            /// What the kind is, as a noun phrase. A kind with a payload
            /// gives the payload's own.
            pub fn describe(self) -> &'static str {
                match self {
                    NoteKind::ReleaseLacks(what) => what.describe(),
                    NoteKind::ReleaseLacksFeature(what) => what.describe(),
                    NoteKind::SketchUpAlters(what) => what.describe(),
                    NoteKind::CarriedValueReplaced(what) => what.describe(),
                    $(NoteKind::$name => $describe,)*
                }
            }
        }
    };
}

note_kinds! {
    /// Dictionary entries left out: an empty key, arrays nested past eight,
    /// or a value or array element the release cannot hold.
    DictionaryEntriesLeftOut: "dictionary entries the release cannot hold, such as one with an empty key",
    /// A material without its image.
    MaterialWithoutImage: "a material without its image",
    /// Layer line styles that are not stock styles.
    CustomLayerLineStyle: "layer line styles that are not stock styles",
    /// A relationship names an entity the file does not hold.
    DanglingRelationship: "relationships that name missing entities",
    /// Instances of definitions that are not written.
    InstanceWithoutDefinition: "instances of definitions that are not written",
    /// Text anchors on missing entities.
    DanglingTextAnchor: "text anchors on missing entities",
    /// Dimension anchors on missing entities.
    DanglingDimensionAnchor: "dimension anchors on missing entities",
    /// Radial dimensions with no edge and no arc.
    EdgelessRadialDimension: "radial dimensions with no edge and no arc",
    /// Radial dimensions whose edge is missing from their list.
    RadialDimensionEdgeMissing: "radial dimensions whose edge is missing from their list",
    /// Style items whose value type the release cannot hold.
    StyleItemValueType: "style items whose value type the release cannot hold",
    /// A watermark without its image.
    WatermarkWithoutImage: "a watermark without its image",
    /// Scene references to missing things.
    DanglingSceneReference: "scene references to missing things",
    /// Arc radii that differ from their axes.
    ArcRadius: "arc radii that differ from their axes",
    /// Guide dash patterns.
    GuideDashPatterns: "guide dash patterns",
    /// Display settings written as the defaults.
    DisplaySettingsDefault: "display settings written as the defaults",
    /// Dictionaries of lists or settings.
    SettingsDictionarySets: "dictionaries of lists or settings",
    /// Dictionary flags.
    DictionaryFlags: "dictionary flags",
    /// The word after a definition's behavior bits.
    DefinitionBehaviorWord: "the word after a definition's behavior bits",
    /// JPEG qualities.
    JpegQualities: "JPEG qualities",
    /// Classification schemas.
    ClassificationSchemas: "classification schemas",
    /// Geometry of a definition that is not written.
    RunWithoutDefinition: "geometry of a definition that is not written",
    /// Style identifiers that were renewed.
    RenewedStyleIdentifier: "style identifiers that were renewed",
    /// Dictionaries nested too deeply.
    NestedDictionariesTooDeep: "dictionaries nested too deeply",
    /// Dictionaries of settings a scene does not save.
    SceneUnsavedSettings: "dictionaries of settings a scene does not save",
    /// Characters that XML cannot carry.
    XmlCharactersLeftOut: "characters that XML cannot carry",
    /// The color of the section hatch.
    SectionHatchColor: "the color of the section hatch",
    /// The name of the current-settings record.
    CurrentSettingsRenamed: "the name of the current-settings record",
    /// JPEG previews.
    JpegPreview: "JPEG previews",
    /// Default section fill styles of scenes.
    SceneDefaultSectionFillStyle: "default section fill styles of scenes",
    /// Previews of a kind the release does not hold.
    PreviewKind: "previews of a kind the release does not hold",
    /// Anchors where two edges meet.
    CrossingAnchor: "anchors where two edges meet",
    /// Dictionaries of settings or lists that have no record.
    DictionarySettingsWithoutRecord: "dictionaries of settings or lists that have no record",
    /// Material dictionary values of unknown types.
    MaterialDictionaryValueType: "material dictionary values of unknown types",
    /// Characters of material dictionaries that XML cannot carry.
    MaterialXmlCharacters: "characters of material dictionaries that XML cannot carry",
    /// Color alphas of materials.
    MaterialColorAlpha: "color alphas of materials",
    /// Flags of material dictionaries.
    MaterialDictionaryFlag: "flags of material dictionaries",
    /// Dictionary values of unknown types.
    DictionaryValueType: "dictionary values of unknown types",
    /// Default section fill styles of named styles.
    StyleDefaultSectionFillStyle: "default section fill styles of named styles",
    /// Dictionaries of hatch patterns, layer folders and environments.
    FeatureDictionaries: "dictionaries of hatch patterns, layer folders and environments",
    /// Style settings the release does not hold, and display settings that
    /// the writer does not write to a saved style.
    StyleSettings: "style settings the release does not hold",
    /// Ambient occlusion settings.
    AmbientOcclusionSettings: "ambient occlusion settings",
    /// The live setting of the model.
    LiveSetting: "the live setting of the model",
    /// Physically based material attributes.
    PbrAttributes: "physically based material attributes",
    /// Dictionaries cut from the file read for nesting too deeply.
    DictionaryNestingCut: "dictionaries cut from the file read for nesting too deeply",
    /// Camera up vectors that are not finite.
    CameraUpVector: "camera up vectors that are not finite",
    /// An earlier copy of the file inside itself.
    EarlierCopy: "an earlier copy of the file inside itself",
    /// Records nested too deeply to read.
    RecordTooDeep: "records nested too deeply to read",
    /// Container records that do not tile as records.
    RecordNotTiled: "container records that do not tile as records",
    /// Content that the read skipped.
    ReadInPart: "content that the read skipped",
    /// Scene flags of releases up to 2017 that a newer word does not hold.
    StreamSceneFlags: "scene flags of releases up to 2017",
    /// Section fills of scenes.
    SceneSectionFill: "section fills of scenes",
    /// Definition points.
    DefinitionPoint: "definition points",
    /// Average colors of textures: the image average of a colorized
    /// texture, which a stream-container file has no place for beside the
    /// tint.
    TextureAverageColor: "average colors of textures",
    /// Texture pins past the four that a stream-container file holds on each
    /// side of a placement.
    TexturePins: "texture pins past four a side",
    /// Images without a path.
    ImageWithoutPath: "images without a path",
    /// The engineering length format.
    EngineeringLengthFormat: "the engineering length format",
    /// The carried section of a JSON text, which the load ignored.
    CarriedSectionIgnored: "the carried section of the JSON",
    /// Records and archive entries that were not read.
    UnreadRecords: "records that were not read",
    /// Images whose first bytes tell no known format, written as JPEGs.
    UnknownImageFormat: "images of an unknown format, written as JPEGs",
    /// What holds the persistent id `u32::MAX`, written with another id:
    /// no file is written with `u32::MAX`, since no id can follow it. The
    /// model keeps its id.
    RenumberedPersistentId: "a persistent id written as another",
}

/// The kinds of [`NoteKind::ALL`].
const ALL_LEN: usize = Capability::ALL.len()
    + Feature::ALL.len()
    + FindingKind::ALL.len()
    + CarriedFamily::ALL.len()
    + PLAIN.len();

const fn all_kinds() -> [NoteKind; ALL_LEN] {
    let mut all = [NoteKind::ReadInPart; ALL_LEN];
    let mut at = 0;
    macro_rules! fill {
        ($list:expr, $kind:expr) => {
            let mut i = 0;
            while i < $list.len() {
                all[at] = $kind($list[i]);
                at += 1;
                i += 1;
            }
        };
    }
    fill!(Capability::ALL, NoteKind::ReleaseLacks);
    fill!(Feature::ALL, NoteKind::ReleaseLacksFeature);
    fill!(FindingKind::ALL, NoteKind::SketchUpAlters);
    fill!(CarriedFamily::ALL, NoteKind::CarriedValueReplaced);
    let mut i = 0;
    while i < PLAIN.len() {
        all[at] = PLAIN[i];
        at += 1;
        i += 1;
    }
    debug_assert!(at == ALL_LEN);
    all
}

impl NoteKind {
    /// Every kind, a kind with a payload once for each value of it. Some
    /// are never made.
    pub const ALL: &'static [NoteKind] = &all_kinds();
}

/// The note of a write that leaves out the watermark `name`, for which the
/// model holds no image.
pub(crate) fn watermark_without_image(name: &str) -> Note {
    Note::new(
        NoteKind::WatermarkWithoutImage,
        format!("watermark {name:?} has no image and is left out"),
    )
}

#[cfg(test)]
mod note_kind_tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_lists_every_kind_once() {
        for (i, feature) in Feature::ALL.iter().enumerate() {
            assert_eq!(*feature as usize, i);
        }
        assert_eq!(
            Feature::ALL.len(),
            Feature::DefaultSectionFillStyle as usize + 1
        );
        let distinct: HashSet<NoteKind> = NoteKind::ALL.iter().copied().collect();
        assert_eq!(distinct.len(), NoteKind::ALL.len());
        assert_eq!(PLAIN.len(), 60);
        for kind in NoteKind::ALL {
            assert!(!kind.describe().is_empty());
            assert!(!kind.describe().ends_with('.'));
        }
    }
}

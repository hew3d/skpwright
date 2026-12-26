//! What each release holds: [`Release::holds`] for content every release
//! of some range holds, [`Release::holds_feature`] for the post-2017
//! [`Feature`]s. Both ask what the writers ask: a predicate of the stream
//! layouts, or the build-table row of an archive release.

use crate::builds::Build;
use crate::{Feature, Release};

macro_rules! capabilities {
    ($($(#[$doc:meta])* $name:ident: $describe:literal,)*) => {
        /// A kind of content that some releases hold and others do not.
        /// A release holds it when a file written for that release reads
        /// back with it and the write gives no note about it. The releases
        /// that do are not always a range from a first one on.
        #[non_exhaustive]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Capability {
            $($(#[$doc])* $name,)*
        }

        impl Capability {
            /// Every capability, each once.
            pub const ALL: &'static [Capability] = &[$(Capability::$name),*];

            /// What the capability is, in the plural.
            pub fn describe(self) -> &'static str {
                match self {
                    $(Capability::$name => $describe,)*
                }
            }
        }
    };
}

capabilities! {
    /// Attribute dictionaries.
    Attributes: "attribute dictionaries",
    /// Textures positioned on a face.
    TexturePosition: "texture positions",
    /// The scene last selected.
    SelectedScene: "the selected scene",
    /// Names of groups and component instances.
    InstanceNames: "instance names",
    /// Locked groups and component instances.
    Locking: "locks",
    /// Named styles.
    Styles: "styles",
    /// The font and color of screen text in the text defaults. Screen text
    /// itself is in every release.
    ScreenTextDefaults: "screen-text settings",
    /// Matched photos of scenes.
    ScenePhotos: "matched photos",
    /// Fonts of dimensions, their alignment and arrows, and the text
    /// positions of linear ones.
    DimensionFonts: "dimension fonts, alignment, arrows and text positions",
    /// The model's preview image and its `ModelProperties` dictionary.
    Preview: "the model's preview image and its properties dictionary",
    /// Watermarks.
    Watermarks: "watermarks",
    /// The dictionaries of dynamic components.
    DynamicAttributes: "dynamic component attributes",
    /// Thumbnails of scenes.
    SceneThumbnails: "scene thumbnails",
    /// Identifiers of groups and component instances.
    InstanceGuids: "instance identifiers",
    /// Persistent ids of entities.
    PersistentIds: "persistent ids",
    /// Names of section planes.
    SectionPlaneNames: "section plane names",
    /// The fill of section cuts and its color, in the model's display
    /// settings and in a style's. A release from 6 to 2017 holds these but
    /// drops the fill in a scene's own settings, which a write notes as
    /// [`NoteKind::SceneSectionFill`](crate::NoteKind).
    SectionFill: "section fills",
    /// Line styles of layers.
    LayerLineStyles: "layer line styles",
    /// Layer folders.
    LayerFolders: "layer folders",
    /// The bounds of construction lines.
    GuideBounds: "guide-line bounds",
    /// The anti-aliased textures setting turned off.
    AntiAliasedTextures: "the anti-aliased textures setting",
    /// The definition behavior bits for always facing the camera and for
    /// shadows facing the sun.
    DefinitionBehavior: "the behavior bits of definitions",
    /// Two-point perspective, and the 2D zoom and pan, of cameras.
    CameraView: "two-point perspective and the 2D zoom and pan",
    /// The distance from a camera to its target.
    CameraTargetDistance: "distances from cameras to their targets",
    /// Heights of fonts, and whether a font's height is in model units.
    FontHeights: "font heights",
    /// The width, height and time of a matched photo.
    ScenePhotoSize: "matched-photo sizes and times",
}

impl Release {
    /// Whether a file written for this release holds `what`.
    pub fn holds(self, what: Capability) -> bool {
        use Capability as C;
        // Every row of the build table holds what has no rule in it.
        if Build::of_release(self).is_some() {
            return match what {
                C::LayerLineStyles => self.holds_feature(Feature::LayerLineStyles),
                C::LayerFolders => self.holds_feature(Feature::LayerFolders),
                C::Attributes
                | C::TexturePosition
                | C::SelectedScene
                | C::InstanceNames
                | C::Locking
                | C::Styles
                | C::ScreenTextDefaults
                | C::ScenePhotos
                | C::DimensionFonts
                | C::Preview
                | C::Watermarks
                | C::DynamicAttributes
                | C::SceneThumbnails
                | C::InstanceGuids
                | C::PersistentIds
                | C::SectionPlaneNames
                | C::SectionFill
                | C::GuideBounds
                | C::AntiAliasedTextures
                | C::DefinitionBehavior
                | C::CameraView
                | C::CameraTargetDistance
                | C::FontHeights
                | C::ScenePhotoSize => true,
            };
        }
        match what {
            // A texture position is held in the face's attribute container.
            C::Attributes | C::TexturePosition | C::DynamicAttributes => self.has_attributes(),
            C::SelectedScene => self.has_selected_scene(),
            C::InstanceNames => self.instance_has_name(),
            C::Locking => self.drawbase_has_locked(),
            C::Styles => self.has_styles(),
            C::ScreenTextDefaults => self.has_screen_text(),
            C::ScenePhotos => self.scene_has_photo(),
            C::DimensionFonts => self.dimension_has_font(),
            C::Preview => self.has_option_sets(),
            // The current style holds them where the view has no list.
            C::Watermarks => self.has_styles(),
            C::SceneThumbnails => self.scene_has_thumbnail(),
            C::InstanceGuids => self.instance_has_guid(),
            C::PersistentIds => self.has_pids(),
            C::SectionPlaneNames => self.section_has_names(),
            C::SectionFill => self.has_styles(),
            C::LayerLineStyles => self.holds_feature(Feature::LayerLineStyles),
            C::LayerFolders => self.holds_feature(Feature::LayerFolders),
            C::GuideBounds => self.guide_has_tail(),
            // Asked of the watermarks' rule, as the writer does.
            C::AntiAliasedTextures => self.has_view_watermarks(),
            C::DefinitionBehavior => self.definition_has_bits(),
            C::CameraView => self.camera_tail_len() >= 33,
            C::CameraTargetDistance => self.camera_is_object(),
            C::FontHeights => self.font_tail_len() >= 15,
            C::ScenePhotoSize => self.photo_has_size(),
        }
    }

    /// Whether a file written for this release holds the post-2017
    /// feature `what`. A feature is held when all of it is. A page's own
    /// transition and delay, which are part of [`Feature::PageExtras`], are
    /// kept by every release from 4, those that lack the rest included.
    pub fn holds_feature(self, what: Feature) -> bool {
        if let Some(build) = Build::of_release(self) {
            return build.row().holds(what);
        }
        match what {
            Feature::LayerFolders => self.space_has_groups(),
            Feature::LayerLineStyles => self.layer_has_style(),
            Feature::LayerPageBehavior => self.layer_has_words(),
            // The current style's items hold it (§10.7).
            Feature::DefaultSectionFillStyle => self.has_styles(),
            // The style list's word before the watermark list.
            Feature::ModifiedStyle => self.has_styles(),
            // A release with `scene_has_pair` holds a page's own times,
            // but no release holds the rest of the page extras.
            Feature::PageExtras
            | Feature::HatchPatterns
            | Feature::MaterialHatch
            | Feature::InstanceHatch
            | Feature::SectionHatch
            | Feature::RenderHatch
            | Feature::CurrentStyle
            | Feature::Crs
            | Feature::PbrMaterials
            | Feature::OcclusionMaps
            | Feature::Environments
            | Feature::PageEnvironments
            | Feature::Snaps
            | Feature::Procedures
            | Feature::ProcedureKinds => false,
        }
    }
}

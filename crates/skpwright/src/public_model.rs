//! The public [`Model`]: a [`RawModel`] behind accessors.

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

use std::path::Path;

use crate::budget::{read_file, Budget};
use crate::index::Held;
use crate::tables::Tables;
use crate::views::default_layer;
use crate::{
    Container, Diagnostic, Error, Feature, Note, RawModel, ReadOptions, Release, SaveEntry,
    WriteEnv, WriteOptions, Written,
};

/// The class of the [`Diagnostic::UnusualValue`] for a definition id that two
/// definitions of a file hold: placements of the second draw the first.
pub(crate) const REPEATED_DEFINITION_ID: &str = "definition id used twice";

/// A SketchUp model: what was read from a `.skp` file, or one built by a
/// program to be written.
#[derive(Debug, Clone)]
pub struct Model {
    pub(crate) raw: Held,
    /// The handles of what `raw` holds.
    pub(crate) tables: Tables,
    /// Changed through the API, or made by [`Model::new`]: the JSON is
    /// then taken from the model written and read back.
    pub(crate) changed: bool,
    /// The limits the model was read with, or the ones set since.
    limits: ReadOptions,
}

impl Default for Model {
    /// [`Model::new`].
    fn default() -> Model {
        Model::new()
    }
}

impl Model {
    /// An empty model with its default layer, `Layer0`, for a program to
    /// build one and write it. Every setting is left for the writer to fill
    /// with a default document's: that of the container written, so an
    /// unset setting can read back differently from the two containers.
    pub fn new() -> Model {
        let mut raw = RawModel::default();
        // The color both writers give a default layer they synthesize.
        raw.layers.push(default_layer());
        raw.layer_links.push((0, 0));
        Model::wrap(raw, true)
    }

    fn wrap(raw: RawModel, changed: bool) -> Model {
        let tables = Tables::of(&raw);
        Model {
            raw: Held::new(raw),
            tables,
            changed,
            limits: ReadOptions::new(),
        }
    }

    /// The model that holds `raw`, the end of a read charged to `budget`,
    /// which was made of `options`.
    pub(crate) fn from_raw_within(
        raw: RawModel,
        options: &ReadOptions,
        budget: &Budget,
    ) -> Result<Model, Error> {
        let rows = Tables::rows_of(&raw);
        budget.charge(rows)?;
        // A handle and its position.
        budget.reserve_of::<[u32; 2]>(rows)?;
        let mut model = Model::wrap(raw, false);
        model.limits = options.clone();
        budget.check()?;
        Ok(model)
    }

    unstable_pub! {
        /// The model that holds `raw`, which may be any: one that is not
        /// coherent is kept as it is.
        fn from_raw(raw: RawModel) -> Model {
            Model::wrap(raw, false)
        }
    }

    unstable_pub! {
        /// The structure the model holds.
        fn as_raw(&self) -> &RawModel {
            &self.raw
        }
    }

    unstable_pub! {
        /// The structure the model holds, taken out of it.
        fn into_raw(self) -> RawModel {
            self.raw.into_inner()
        }
    }

    /// The model of a `.skp` file's bytes, of either container.
    ///
    /// Each anomaly of the read is recorded in
    /// [`diagnostics`](Self::diagnostics).
    ///
    /// Bytes of neither container give the error [`inspect`](crate::inspect)
    /// gives for them.
    pub fn parse(bytes: &[u8]) -> Result<Model, Error> {
        Self::parse_with(bytes, &ReadOptions::new())
    }

    /// [`parse`](Self::parse) within the limits of `options`. A read that
    /// would pass one is an [`ErrorKind::Limit`](crate::ErrorKind::Limit).
    pub fn parse_with(bytes: &[u8], options: &ReadOptions) -> Result<Model, Error> {
        Self::parse_charged(bytes, options, &options.budget())
    }

    fn parse_charged(bytes: &[u8], options: &ReadOptions, budget: &Budget) -> Result<Model, Error> {
        let raw = RawModel::parse_within(bytes, budget)?;
        Model::from_read(raw, options, budget)
    }

    /// The model of a file, of which `raw` is what was read: what the byte
    /// scan found with no owner is placed first.
    pub(crate) fn from_read(
        mut raw: RawModel,
        options: &ReadOptions,
        budget: &Budget,
    ) -> Result<Model, Error> {
        let fell = |d: &Diagnostic| matches!(d, Diagnostic::ContinuousFallback { .. });
        if raw.diagnostics.iter().any(fell) {
            crate::tables::place_unowned(&mut raw, budget)?;
        }
        Model::from_raw_within(raw, options, budget)
    }

    /// [`parse`](Self::parse) the file at `path`.
    ///
    /// A read by the byte-scan fallback
    /// ([`Diagnostic::ContinuousFallback`]) gives the definitions it finds
    /// in the file no map index, so a file written from the model holds
    /// them empty. A definition the reader made for geometry with no owner
    /// is written with that geometry. A write is refused when the file is
    /// of release 2017 or later.
    pub fn read(path: impl AsRef<Path>) -> Result<Model, Error> {
        Self::read_with(path, &ReadOptions::new())
    }

    /// [`read`](Self::read) within the limits of `options`. The file's
    /// length counts against the memory limit, and a longer file is not
    /// read.
    pub fn read_with(path: impl AsRef<Path>, options: &ReadOptions) -> Result<Model, Error> {
        let budget = options.budget();
        let bytes = read_file(path.as_ref(), &budget)?;
        Self::parse_charged(&bytes, options, &budget)
    }

    /// The limits the model was read with; the default ones for a model
    /// made by [`new`](Self::new).
    pub fn limits(&self) -> &ReadOptions {
        &self.limits
    }

    /// Set the limits the model keeps, for the calls that follow. A
    /// [`Document`](crate::Document) made from the model takes them.
    pub fn set_limits(&mut self, options: &ReadOptions) {
        self.limits = options.clone();
    }

    /// The model as the bytes of a file of the release `options` name
    /// (2027 by default), with a note for each thing the release cannot
    /// hold. A release of 3 to 8 or 2013 to 2020 writes the stream
    /// container: persistent ids are lost before 2017, and so is whatever
    /// the writer leaves out; a release of 2021 to 2027 writes the archive
    /// container. The same model and options (an env set with
    /// [`WriteOptions::env`]) give the same bytes.
    ///
    /// The model is checked first, as [`validate`](Self::validate) checks
    /// it. A finding that the SketchUp of the release's container does not
    /// open is an [`ErrorKind::InvalidModel`](crate::ErrorKind::InvalidModel);
    /// one it changes is noted, one note per kind, after the writer's notes.
    /// A check that would pass the work limit of the model's
    /// [`limits`](Self::limits) is an
    /// [`ErrorKind::Limit`](crate::ErrorKind::Limit).
    /// [`WriteOptions::unchecked`] writes without the check.
    pub fn to_bytes(&self, options: &WriteOptions) -> Result<Written, Error> {
        let found = crate::validate::gate(self, options)?;
        let mut written = self.raw.to_bytes(options)?;
        if let Some(subject) = self.last_id_subject() {
            crate::ids::name_renumbered(&mut written.notes, subject);
        }
        written.notes.extend(found);
        Ok(written)
    }

    /// Write the model to `path` as [`to_bytes`](Self::to_bytes) gives it,
    /// and return the notes of what the release could not hold.
    pub fn write(
        &self,
        path: impl AsRef<Path>,
        options: &WriteOptions,
    ) -> Result<Vec<Note>, Error> {
        let written = self.to_bytes(options)?;
        std::fs::write(path, &written.bytes).map_err(|e| Error::io(&e))?;
        Ok(written.notes)
    }

    /// The JSON the frozen reference parser and the older tests compare: the
    /// raw model as its fields stand, a changed one written for
    /// [`Release::LATEST`] and read back.
    #[cfg(any(test, feature = "unstable"))]
    pub(crate) fn oracle_json(&self) -> String {
        let written = self.as_written(&self.limits.budget());
        let written = written.ok().flatten();
        written.as_ref().unwrap_or(&self.raw).to_json()
    }

    /// The meshes of the model and the placements that compose them, as
    /// JSON text. A changed model is written for [`Release::LATEST`] and read
    /// back, so the text shows what the file holds; a write or a read that
    /// fails is the error.
    ///
    /// The text grows with the placements, and a small file can make any
    /// number of them. Reading back, expanding the placements and the text
    /// are held together to the model's [`limits`](Self::limits); past one
    /// of them it is an [`ErrorKind::Limit`](crate::ErrorKind::Limit).
    pub fn mesh_json(&self) -> Result<String, Error> {
        self.mesh_json_within(&self.limits.budget())
    }

    /// [`mesh_json`](Self::mesh_json), charged to `budget`.
    pub(crate) fn mesh_json_within(&self, budget: &Budget) -> Result<String, Error> {
        let written = self.as_written(budget)?;
        written
            .as_ref()
            .unwrap_or(&self.raw)
            .mesh_json_within(budget)
    }

    /// A changed model as a file of the latest release reads, the read
    /// charged to `budget`; `None` for one that is not changed.
    fn as_written(&self, budget: &Budget) -> Result<Option<RawModel>, Error> {
        if !self.changed {
            return Ok(None);
        }
        let options = WriteOptions::new()
            .release(Release::LATEST)
            .env(WriteEnv::new(0, 0));
        let written = self.raw.to_bytes(&options)?;
        RawModel::parse_within(&written.bytes, budget).map(Some)
    }

    /// Which file layout the model was read from;
    /// [`Container::Unknown`] for a model not read from a file.
    pub fn container(&self) -> Container {
        self.raw.container
    }

    /// The version string of the file the model was read from, such as
    /// `{17.3.116}`; empty for a model not read from a file.
    pub fn version(&self) -> &str {
        &self.raw.version
    }

    /// Whether the whole-file read of a stream-container file ran out of
    /// data, which is what a file that ends before its records do gives.
    /// The model is then what the reader that followed could build.
    ///
    /// `true` is not proof of a cut: a whole file with a damaged count or
    /// string length that reaches past the end of the data gives it too.
    /// `false` is not proof of a complete file: a cut file that the
    /// whole-file read refuses for another reason before it reaches the
    /// cut, or whose version names no release it holds, gives `false`.
    ///
    /// Always `false` for a model read from the 2021+ container, since
    /// such a file with its end missing does not read and
    /// [`parse`](Self::parse) returns
    /// [`ErrorKind::Damaged`](crate::ErrorKind::Damaged), and for a model
    /// built in code.
    pub fn is_cut_short(&self) -> bool {
        self.raw.cut_short
    }

    /// The release of the file the model was read from, by the major
    /// number of its version string (`Release::R2016` for a `{16.0.1}`
    /// file, `Release::R2025` for a `{25.0.634}` one), or `None` for a
    /// model built in code and a version that is no release of the
    /// file's container.
    pub fn release(&self) -> Option<Release> {
        self.raw.release()
    }

    /// The model revision of the archive-container file the model was read
    /// from: 17 for SketchUp 2026 and the web app, 18 for SketchUp 2027;
    /// a newer revision reads as 18 with a
    /// [`Diagnostic::NewerRevision`]. `None` for a stream-container file
    /// and a model built in code.
    pub fn revision(&self) -> Option<u16> {
        self.raw.revision()
    }

    /// The lowest revision of the archive container that holds the model's
    /// content: 17 unless a feature in use needs 18
    /// ([`Feature::since`]).
    pub fn min_revision(&self) -> u16 {
        self.raw.min_revision()
    }

    /// The model's identifier from the header of a stream-container file:
    /// kept across re-saves of the same model, distinct between models.
    pub fn guid(&self) -> Option<&str> {
        self.raw.model_guid.as_deref()
    }

    /// Every anomaly recorded during the read, in order.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.raw.diagnostics
    }

    /// Whether part of the file was lost or could not be taken in the read:
    /// the diagnostics hold a resync, a truncation, a skipped record, a cut
    /// dictionary tree, an unread value, a newer revision or an unresolved
    /// shared texture.
    pub fn read_in_part(&self) -> bool {
        self.raw.read_in_part_diagnostics() > 0
    }

    /// Whether the read may have lost or misplaced part of what the model
    /// draws: entities, definitions and placements, or the materials, layers
    /// and texture placement they use. A write does not restore what a read
    /// skipped, so check this before overwriting the file the model was read
    /// from. [`read_in_part`](Self::read_in_part) does not include it: either
    /// can be `true` while the other is `false`.
    ///
    /// It is `true` for a file [cut short](Self::is_cut_short), and where the
    /// diagnostics hold a resync, a truncation, a fall back to the byte scan,
    /// a newer revision, an unresolved shared texture, materials linked by
    /// position, a definition id used twice, or a skipped record that stands
    /// for drawn content or whose class is not known.
    ///
    /// A loss in the document settings, styles, scenes or environments does
    /// not count here and does in `read_in_part`. A fall back to the byte
    /// scan counts here and not there.
    pub fn read_lost_content(&self) -> bool {
        self.is_cut_short()
            || self.raw.diagnostics.iter().any(|d| match d {
                Diagnostic::Resync { .. }
                | Diagnostic::Truncated { .. }
                | Diagnostic::ContinuousFallback { .. }
                | Diagnostic::NewerRevision { .. }
                | Diagnostic::UnresolvedSharedTexture { .. }
                | Diagnostic::MaterialLinkFallback { .. } => true,
                Diagnostic::UnusualValue { class, .. } => class == REPEATED_DEFINITION_ID,
                Diagnostic::Skipped { class, .. } => crate::skipped_classes::is_geometry(class),
                _ => false,
            })
    }

    /// The save history of an archive-container file, oldest first; empty
    /// for any other model.
    pub fn save_history(&self) -> &[SaveEntry] {
        self.raw.save_history()
    }

    /// The kinds of post-2017 content in use, in the order of [`Feature`].
    pub fn features_used(&self) -> Vec<Feature> {
        self.raw.features_used()
    }

    /// The model's preview image, a PNG, as the file holds it.
    pub fn thumbnail(&self) -> Option<&[u8]> {
        self.raw.thumbnail.as_deref()
    }

    /// The smaller preview image beside [`thumbnail`](Self::thumbnail).
    pub fn preview(&self) -> Option<&[u8]> {
        self.raw.preview.as_deref()
    }

    /// Set or remove the model's preview image.
    pub fn set_thumbnail(&mut self, thumbnail: Option<Vec<u8>>) -> Result<(), Error> {
        if self.raw.thumbnail != thumbnail {
            self.raw.thumbnail = thumbnail;
            self.changed = true;
        }
        Ok(())
    }

    /// Set or remove the smaller preview image.
    pub fn set_preview(&mut self, preview: Option<Vec<u8>>) -> Result<(), Error> {
        if self.raw.preview != preview {
            self.raw.preview = preview;
            self.changed = true;
        }
        Ok(())
    }

    /// How many component, group and image definitions the model holds.
    pub fn definition_count(&self) -> usize {
        self.raw.definitions.len()
    }

    /// How many geometry runs the model holds, one for the model's own
    /// entities and one for each definition: a statistic of the file.
    pub fn geometry_run_count(&self) -> usize {
        self.raw.geometry.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corpus(name: &str) -> Vec<u8> {
        std::fs::read(format!(
            "{}/../../corpus/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn a_new_model_holds_the_default_layer_and_is_written() {
        let m = Model::new();
        for release in [Release::R2017, Release::LATEST] {
            let options = WriteOptions::new()
                .release(release)
                .env(WriteEnv::new(1_700_000_000, 7));
            let written = m.to_bytes(&options).unwrap();
            let back = Model::parse(&written.bytes).unwrap();
            let names: Vec<_> = back.raw.layers.iter().map(|l| l.name.as_str()).collect();
            assert_eq!(names, ["Layer0"]);
            assert!(!back.read_in_part());
        }
        assert!(m.oracle_json().contains("\"version\":\"{27."));
    }

    #[test]
    fn the_json_of_an_unchanged_model_is_the_raw_json() {
        for name in ["2017/box.skp", "2026/box.skp"] {
            let mut m = Model::parse(&corpus(name)).unwrap();
            assert_eq!(m.oracle_json(), m.raw.to_json());
            assert_eq!(m.mesh_json().unwrap(), m.raw.mesh_json().unwrap());
            let same = m.thumbnail().map(<[u8]>::to_vec);
            m.set_thumbnail(same).unwrap();
            assert!(!m.changed, "{name}: the value given is the one held");
            m.set_preview(Some(vec![1])).unwrap();
            assert!(m.changed);
            assert!(m.oracle_json().contains("\"version\":\"{27."), "{name}");
        }
    }
}

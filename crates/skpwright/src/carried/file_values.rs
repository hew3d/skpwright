//! Values held once per file, list or owner that have no place in the public
//! model: an empty attribute container, `meta.dat`'s `0x77` and `0x70`, that
//! the model thumbnail or preview was a JPEG, the items a style document holds, the dimension
//! default `0x5fc5`, a procedure without `0x7ec6`, a style without
//! `0x6b70`, a watermark without `0x2eee` and `0x2eef`, the records of
//! [`Absent`], and that a stream file's strings are in the 8-bit form. Each
//! is used while its owner is as read. All but the containers and the string
//! form, which belong to the stream container, are written at the file's own
//! build row only, a JPEG preview at any row of the file's release.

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

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use super::absent::Absent;
use super::{image_print, Kept, OwnerPrints, Print};
use crate::builds::{Build, Held, Row};
use crate::features::Procedure;
use crate::model::RawModel;
use crate::pack::pack_struct;
use crate::settings::DimensionDefaults;
use crate::{Owner, Style, Watermark};

#[derive(Debug, Clone, Default)]
pub(crate) struct FileValues {
    /// The owners of an empty attribute container (§10.5), each beside what
    /// tells the owner from another.
    empty_containers: HashMap<Owner, Option<Print>>,
    /// Meta `0x77` as read.
    meta_77: Option<u16>,
    /// Meta `0x70` as read.
    meta_70: Option<u8>,
    /// The JPEG images read as the model thumbnail and preview.
    jpeg_previews: Vec<(usize, u32)>,
    /// What each saved style's document holds, by index; the fingerprint is
    /// [`style_items_print`](super::style_items_print).
    style_sets: BTreeMap<usize, (StyleSet, Option<Print>)>,
    /// What the current-settings document holds.
    current_set: Option<StyleSet>,
    /// The line the file was saved on (`true` for the web app), dropped at
    /// another row than the file's own: the option sets read keep their
    /// presence and order while the model is still of that line.
    option_sets_line: Option<bool>,
    /// The `0x5fc5` of the dimension defaults, where it is not the writer's;
    /// the fingerprint is of the defaults.
    dimension_word: Option<Kept<[u8; 4]>>,
    /// The procedures without `0x7ec6`, by their definition's index.
    bare_procedures: BTreeMap<usize, Print>,
    /// The saved styles without `0x6b70`, by index.
    pub(super) bare_styles: BTreeMap<usize, Option<Print>>,
    /// The watermarks whose `0x2ee0` record holds neither `0x2eee` nor
    /// `0x2eef`: the image beside every field.
    bare_watermarks: HashSet<WatermarkKey>,
    /// The watermarks read with them.
    fitted_watermarks: HashSet<WatermarkKey>,
    /// The records the file lacks where the writer gives one.
    pub(crate) absent: Arc<Absent>,
    /// The strings of the stream file are in the 8-bit form (§2).
    pub(crate) eight_bit: bool,
}

/// Which items a style document holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StyleSet {
    pub(crate) items: BTreeSet<u32>,
    /// Whether its watermarks hold `fittingType`; `None` without one.
    pub(crate) fitting: Option<bool>,
}

/// What a style document written at the file's own row takes from the one
/// read.
#[derive(Debug, Clone, Copy)]
pub(crate) enum OwnItems<'a> {
    /// Nothing: the row decides.
    Row,
    /// The items read, no more and no fewer: its style is as read.
    AsRead(&'a StyleSet),
    /// The items of the row and those read: its settings were edited.
    Beside(&'a StyleSet),
}

impl OwnItems<'_> {
    /// Whether the document holds item `id`, where the row says `by_row`.
    pub(crate) fn holds(self, id: u32, by_row: bool) -> bool {
        match self {
            OwnItems::Row => by_row,
            OwnItems::AsRead(set) => set.items.contains(&id),
            OwnItems::Beside(set) => by_row || set.items.contains(&id),
        }
    }

    /// Whether its watermarks hold `fittingType` and `stretchType`.
    pub(crate) fn fitting(self, by_row: bool) -> bool {
        match self {
            OwnItems::Row => by_row,
            OwnItems::AsRead(set) => set.fitting.unwrap_or(by_row),
            OwnItems::Beside(set) => by_row || set.fitting == Some(true),
        }
    }
}

/// A watermark's image beside every field.
type WatermarkKey = (Option<(usize, u32)>, Print);

/// Every id a row names a style item by.
const STYLE_ITEM_IDS: std::ops::RangeInclusive<u32> = 1000..=8200;

/// The writer's own `0x5fc5`.
pub(crate) const DIMENSION_WORD: [u8; 4] = [0, 0, 0, 0xFF];

fn image_of(watermark: &Watermark) -> Option<(usize, u32)> {
    watermark.image_bytes.as_deref().map(image_print)
}

pub(super) fn watermark_fields(w: &Watermark) -> Print {
    Print::of(&(
        &w.name,
        image_of(w),
        &w.source_file,
        w.position,
        (w.tiled, w.stretched, w.keep_aspect_ratio),
        (w.background, w.mask),
        (w.scale, w.blend),
    ))
}

fn watermark_key(w: &Watermark) -> WatermarkKey {
    (image_of(w), watermark_fields(w))
}

fn procedure_print(p: &Procedure) -> Print {
    Print::of(&(&p.name, p.version, p.flags, &p.parameters))
}

fn style_print(s: &Style) -> Print {
    Print::of(&(&s.name, &s.description, super::style_items_print(s)))
}

pub(super) fn thumbnail_print(model: &RawModel, index: usize) -> Option<Print> {
    let d = model.definitions.get(index)?;
    Some(Print::of(&(
        &d.name,
        d.thumbnail.as_deref().map(image_print),
    )))
}

pub(super) fn every_watermark(model: &RawModel) -> impl Iterator<Item = &Watermark> {
    (model.watermarks.iter()).chain(model.styles.iter().flat_map(|s| &s.watermarks))
}

/// The row whose values are the file's own.
pub(super) fn own_row(model: &RawModel) -> Option<&'static Row> {
    Build::of_model(model)
        .or_else(|| Build::of_unlisted(model))
        .map(Build::row)
}

// ---- reading
impl FileValues {
    /// `owner` holds an empty attribute container; its fingerprint is
    /// taken by [`settle_containers`](Self::settle_containers).
    pub(crate) fn read_empty_container(&mut self, owner: Owner) {
        self.empty_containers.insert(owner, None);
    }

    /// Take the fingerprints of those owners in the model read.
    pub(crate) fn settle_containers(&mut self, model: &RawModel) {
        let mut prints = OwnerPrints::default();
        for (&owner, print) in &mut self.empty_containers {
            *print = Some(Print::of(&prints.of(model, owner)));
        }
    }

    pub(crate) fn read_meta_values(&mut self, m77: Option<u16>, m70: Option<u8>, web: bool) {
        self.meta_77 = m77;
        self.meta_70 = m70;
        self.option_sets_line = Some(web);
    }

    /// Hold the absent records to the build of `model`, its label and
    /// revision read.
    pub(crate) fn settle_absent(&mut self, model: &RawModel) {
        if !self.absent.is_empty() {
            Arc::make_mut(&mut self.absent).settle(own_row(model));
        }
    }

    /// `previews` are the model thumbnail and preview read.
    pub(crate) fn read_previews(&mut self, previews: [&Option<Vec<u8>>; 2]) {
        self.jpeg_previews = (previews.into_iter().flatten())
            .filter(|b| crate::archive_xml::image_type(b) == 1)
            .map(|b| image_print(b))
            .collect();
    }

    /// What the document of the saved style at `index` holds, or of the
    /// current settings; the fingerprint is taken by
    /// [`settle_styles`](Self::settle_styles).
    pub(crate) fn read_style_set(&mut self, index: Option<usize>, set: StyleSet) {
        match index {
            Some(i) => {
                self.style_sets.insert(i, (set, None));
            }
            None => self.current_set = Some(set),
        }
    }

    pub(crate) fn read_dimension_word(
        &mut self,
        defaults: Option<&DimensionDefaults>,
        word: [u8; 4],
    ) {
        if let Some(defaults) = defaults.filter(|_| word != DIMENSION_WORD) {
            let print = Print::of(defaults);
            self.dimension_word = Some(Kept { print, value: word });
        }
    }

    pub(crate) fn read_bare_procedure(&mut self, procedure: &Procedure) {
        self.bare_procedures
            .insert(procedure.definition, procedure_print(procedure));
    }

    /// The saved style at `index` holds no list; its fingerprint is taken
    /// by [`settle_styles`](Self::settle_styles).
    pub(crate) fn read_bare_style(&mut self, index: usize) {
        self.bare_styles.insert(index, None);
    }

    /// Take the fingerprints of those styles in the model read.
    pub(crate) fn settle_styles(&mut self, model: &RawModel) {
        for (&i, print) in &mut self.bare_styles {
            *print = model.styles.get(i).map(style_print);
        }
        for (&i, (_, print)) in &mut self.style_sets {
            *print = model.styles.get(i).map(super::style_items_print);
        }
    }

    /// `bare` are the name and image of each watermark record that lacks the
    /// two fitting records.
    pub(crate) fn read_bare_watermarks(
        &mut self,
        model: &RawModel,
        bare: &[(String, Option<(usize, u32)>)],
    ) {
        let bare: HashSet<(&str, Option<(usize, u32)>)> =
            bare.iter().map(|r| (r.0.as_str(), r.1)).collect();
        for w in every_watermark(model) {
            let lacks = bare.contains(&(w.name.as_str(), image_of(w)));
            let set = if lacks {
                &mut self.bare_watermarks
            } else {
                &mut self.fitted_watermarks
            };
            set.insert(watermark_key(w));
        }
    }
}

// ---- following a change
impl FileValues {
    /// Keep what is still as read in `model`.
    pub(super) fn retain(&mut self, model: &RawModel) {
        let mut prints = OwnerPrints::default();
        self.empty_containers
            .retain(|&owner, print| Some(Print::of(&prints.of(model, owner))) == *print);
        let row = own_row(model);
        if self.meta_77 == row.map(|r| r.m77) || row.is_none() {
            self.meta_77 = None;
        }
        if self.meta_70 == row.map(|r| r.m70) || row.is_none() {
            self.meta_70 = None;
        }
        self.retain_style_sets(model);
        if !self.absent.is_empty() {
            Arc::make_mut(&mut self.absent).retain(model);
        }
        let dimension = model.dimension_defaults.as_ref().map(Print::of);
        if self
            .dimension_word
            .as_ref()
            .is_some_and(|k| Some(k.print) != dimension)
        {
            self.dimension_word = None;
        }
        // The first of each definition.
        let mut procedures: HashMap<usize, &Procedure> = HashMap::new();
        if !self.bare_procedures.is_empty() {
            for p in &model.features.procedures {
                procedures.entry(p.definition).or_insert(p);
            }
        }
        self.bare_procedures.retain(|i, print| {
            let held = procedures.get(i);
            held.is_some_and(|p| p.parameters.is_empty() && procedure_print(p) == *print)
        });
        self.bare_styles.retain(|&i, print| {
            model
                .styles
                .get(i)
                .is_some_and(|s| Some(style_print(s)) == *print)
        });
        // One record serves every watermark of a name and image, so an
        // edit of any of them gives the image up. One read with the fitting
        // records and still as read is no edit.
        if !self.bare_watermarks.is_empty() {
            let edited: HashSet<_> = every_watermark(model)
                .map(watermark_key)
                .filter(|k| {
                    !self.bare_watermarks.contains(k) && !self.fitted_watermarks.contains(k)
                })
                .map(|k| k.0)
                .collect();
            let now: HashSet<_> = every_watermark(model).map(watermark_fields).collect();
            self.bare_watermarks
                .retain(|(image, w)| now.contains(w) && !edited.contains(image));
        }
    }

    fn retain_style_sets(&mut self, model: &RawModel) {
        self.style_sets.retain(|&i, (_, print)| {
            let now = model.styles.get(i).map(super::style_items_print);
            now.is_some() && now == *print
        });
    }

    /// The style documents a write of `model` at `row` keeps the items of,
    /// alone: those of the styles as read, at the file's own row.
    pub(crate) fn style_sets_at(&self, model: &RawModel, row: &Row) -> FileValues {
        let mut kept = FileValues::default();
        if own_row(model).is_some_and(|own| std::ptr::eq(own, row)) {
            kept.style_sets.clone_from(&self.style_sets);
            kept.retain_style_sets(model);
        }
        kept
    }

    /// Drop what only the file's own row is known to take.
    pub(crate) fn take_own_row(&mut self) {
        self.bare_procedures.clear();
        self.take_unplaced();
    }

    /// Drop what a row other than the file's own does not write as read.
    pub(crate) fn take_unplaced(&mut self) {
        self.meta_77 = None;
        self.meta_70 = None;
        self.option_sets_line = None;
        self.style_sets.clear();
        self.current_set = None;
        self.dimension_word = None;
        self.bare_styles.clear();
        self.bare_watermarks.clear();
        self.absent = Default::default();
    }

    /// Give the empty containers the owners `to` says; `None` drops one.
    pub(super) fn move_owners(&mut self, to: impl Fn(Owner) -> Option<Owner>) {
        let held = std::mem::take(&mut self.empty_containers).into_iter();
        self.empty_containers = held.filter_map(|(o, p)| Some((to(o)?, p))).collect();
    }

    pub(super) fn cut(
        &mut self,
        definition: impl Fn(usize) -> Option<usize>,
        style: impl Fn(usize) -> Option<usize>,
    ) {
        super::rekey(&mut self.bare_procedures, &definition);
        if !self.absent.is_empty() {
            Arc::make_mut(&mut self.absent).cut(&definition);
        }
        super::rekey(&mut self.bare_styles, &style);
        super::rekey(&mut self.style_sets, style);
    }
}

// ---- writing
impl FileValues {
    /// The owners that hold an empty attribute container as read.
    pub(crate) fn empty_containers(&self) -> impl Iterator<Item = Owner> + '_ {
        self.empty_containers.keys().copied()
    }

    pub(crate) fn holds_empty_container(&self, owner: Owner) -> bool {
        self.empty_containers.contains_key(&owner)
    }

    pub(crate) fn meta_77(&self) -> Option<u16> {
        self.meta_77
    }

    pub(crate) fn meta_70(&self) -> Option<u8> {
        self.meta_70
    }

    /// The `0x70` read where the file's own row, if it has one, writes
    /// another.
    pub(crate) fn unusual_meta_70(&self, model: &RawModel) -> Option<u8> {
        let own = own_row(model).map(|r| r.m70);
        self.meta_70.filter(|v| Some(*v) != own)
    }

    /// Of each style document whose items are not those the file's own row
    /// says every save of its build holds, or may hold: the ids it lacks and
    /// those it holds beside them.
    pub(crate) fn unusual_style_sets(&self, model: &RawModel) -> Vec<String> {
        let Some(row) = own_row(model) else {
            return Vec::new();
        };
        let required: Vec<u32> = STYLE_ITEM_IDS
            .filter(|&id| row.style_item(id) == Held::Required)
            .collect();
        let saved = self.style_sets.values().map(|(set, _)| set);
        saved
            .chain(&self.current_set)
            .filter_map(|set| {
                let lacks = required.iter().filter(|id| !set.items.contains(id));
                let beside = (set.items.iter()).filter(|&&id| row.style_item(id) == Held::No);
                let odd: Vec<String> = (lacks.map(|id| format!("-{id}")))
                    .chain(beside.map(|id| format!("+{id}")))
                    .collect();
                (!odd.is_empty()).then(|| odd.join(" "))
            })
            .collect()
    }

    /// Whether `image` was read as the model thumbnail or preview and is a
    /// JPEG.
    pub(crate) fn read_jpeg_preview(&self, image: &[u8]) -> bool {
        !self.jpeg_previews.is_empty() && self.jpeg_previews.contains(&image_print(image))
    }

    /// Whether this is what a write at the file's own row takes.
    pub(crate) fn at_own_row(&self) -> bool {
        self.option_sets_line.is_some()
    }

    /// Whether a write of `model` keeps the presence and the order of the
    /// option sets read.
    pub(crate) fn keeps_option_sets(&self, model: &RawModel) -> bool {
        self.option_sets_line == Some(crate::builds::saved_on_web(model))
    }

    /// Whether the document of the saved style at `index` is written with
    /// item `id` because it was read with it.
    pub(crate) fn keeps_style_item(&self, index: usize, id: u32) -> bool {
        (self.style_sets.get(&index)).is_some_and(|(set, _)| set.items.contains(&id))
    }

    /// What the document of the saved style at `index` takes from the one
    /// read.
    pub(crate) fn own_items(&self, index: usize) -> OwnItems<'_> {
        (self.style_sets.get(&index)).map_or(OwnItems::Row, |(set, _)| OwnItems::AsRead(set))
    }

    /// What the current-settings document takes from the one read while it
    /// is `as_read`; an edited one takes the active style's items.
    pub(crate) fn current_items(&self, as_read: bool, active: usize) -> OwnItems<'_> {
        match (&self.current_set, self.style_sets.get(&active)) {
            (Some(set), _) if as_read => OwnItems::AsRead(set),
            (_, Some((set, _))) => OwnItems::Beside(set),
            _ => OwnItems::Row,
        }
    }

    pub(crate) fn dimension_word(&self) -> [u8; 4] {
        self.dimension_word
            .as_ref()
            .map_or(DIMENSION_WORD, |k| k.value)
    }

    /// The `0x5fc5` read where it is not the writer's.
    pub(crate) fn unwritten_dimension_word(&self) -> Option<[u8; 4]> {
        self.dimension_word.as_ref().map(|k| k.value)
    }

    pub(crate) fn bare_procedure(&self, definition: usize) -> bool {
        self.bare_procedures.contains_key(&definition)
    }

    pub(crate) fn bare_style(&self, index: usize) -> bool {
        self.bare_styles.contains_key(&index)
    }

    pub(crate) fn bare_watermark(&self, watermark: &Watermark) -> bool {
        !self.bare_watermarks.is_empty() && self.bare_watermarks.contains(&watermark_key(watermark))
    }

    /// Whether these, held to `model`, have a counted value that the row
    /// `public`, another than the file's own, would not write.
    pub(crate) fn needs_own_row(&self, model: &RawModel, public: &Row) -> bool {
        let mut held = self.clone();
        held.retain(model);
        held.meta_77.is_some_and(|v| v != public.m77)
            || held.meta_70.is_some_and(|v| v != public.m70)
            || held.dimension_word.is_some()
            || !held.bare_styles.is_empty()
            || !held.bare_watermarks.is_empty()
            || held.absent.needs_own_row(public)
    }

    /// Whether the `0x77` read, which differs from the file's own row or
    /// has no own row, is not the value of a write that takes `written`,
    /// what these are held to.
    pub(crate) fn loses_meta_77(
        &self,
        model: &RawModel,
        written: &FileValues,
        target: Option<u16>,
    ) -> bool {
        let own = own_row(model).map(|r| r.m77);
        self.meta_77
            .is_some_and(|v| Some(v) != own && written.meta_77 != Some(v) && target != Some(v))
    }

    /// The same for the `0x70` read.
    pub(crate) fn loses_meta_70(
        &self,
        model: &RawModel,
        written: &FileValues,
        target: Option<u8>,
    ) -> bool {
        let own = own_row(model).map(|r| r.m70);
        self.meta_70
            .is_some_and(|v| Some(v) != own && written.meta_70 != Some(v) && target != Some(v))
    }

    /// Whether a dimension word read is not in `written`.
    pub(crate) fn loses_dimension_word(&self, model: &RawModel, written: &FileValues) -> bool {
        model.dimension_defaults.is_some()
            && self.dimension_word.is_some()
            && written.dimension_word.is_none()
    }

    /// How many watermarks of `model` read without the fitting records get
    /// them.
    pub(crate) fn watermarks_given_fitting(&self, model: &RawModel, written: &FileValues) -> usize {
        let images: BTreeSet<_> = self.bare_watermarks.iter().map(|x| x.0).collect();
        if images.is_empty() {
            return 0;
        }
        let given: BTreeSet<_> = every_watermark(model)
            .map(watermark_key)
            .filter(|k| images.contains(&k.0))
            .filter(|k| !written.bare_watermarks.contains(k) && !self.fitted_watermarks.contains(k))
            .map(|k| k.0)
            .collect();
        given.len()
    }
}

pack_struct!(StyleSet { items, fitting });
pack_struct!(FileValues {
    empty_containers,
    meta_77,
    meta_70,
    jpeg_previews,
    style_sets,
    current_set,
    option_sets_line,
    dimension_word,
    bare_procedures,
    bare_styles,
    bare_watermarks,
    fitted_watermarks,
    absent,
    eight_bit,
});

#[cfg(test)]
mod tests {
    use super::*;

    /// Many watermarks, each of an image of its own and read without the
    /// fitting records.
    #[test]
    fn many_images_read_without_fitting_records_are_told_in_linear_time() {
        let make = |n: usize| {
            let watermarks = (0..n as u32)
                .map(|k| Watermark {
                    image_bytes: Some(k.to_le_bytes().to_vec()),
                    ..Default::default()
                })
                .collect();
            let mut m = RawModel {
                watermarks,
                ..Default::default()
            };
            let values = FileValues {
                bare_watermarks: m.watermarks.iter().map(watermark_key).collect(),
                ..Default::default()
            };
            // As if every one had been edited since.
            for w in &mut m.watermarks {
                w.blend = 0.25;
            }
            (m, values)
        };
        crate::growth::assert_near_linear(2_000, make, |(m, values)| {
            let given = values.watermarks_given_fitting(m, &FileValues::default());
            assert_eq!(given, m.watermarks.len());
        });
    }

    #[test]
    fn many_procedures_read_bare_are_kept_in_linear_time() {
        let make = |n: usize| {
            let mut m = crate::Model::new();
            let kind = crate::DefinitionKind::Component;
            let d = m.add_definition("D", kind).unwrap();
            m.add_procedure(d, crate::ProcedureData::default()).unwrap();
            let mut m = m.into_raw();
            m.features.procedures = vec![m.features.procedures[0].clone(); n];
            for (k, p) in m.features.procedures.iter_mut().enumerate() {
                p.definition = k;
            }
            let bare = m.features.procedures.iter();
            let values = FileValues {
                bare_procedures: bare.map(|p| (p.definition, procedure_print(p))).collect(),
                ..Default::default()
            };
            (m, values)
        };
        crate::growth::assert_near_linear(8_000, make, |(m, values)| {
            values.retain(m);
            assert_eq!(values.bare_procedures.len(), m.features.procedures.len());
        });
    }
}

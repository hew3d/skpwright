//! What a write does not write as read, family by family: each carried
//! value is compared with what the writer puts in its place. A value the
//! target has no place for counts only where it is not the one the writer
//! gives an owner that carries nothing, and the name of an archive entry is
//! no value.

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

use std::collections::{BTreeMap, BTreeSet};

use super::constants::Placed;
use super::{Carried, LayerColour};
use crate::{CarriedFamily, Note, NoteKind, RawModel};

/// Counts by family, in the order first counted.
pub(crate) type Counts = [(CarriedFamily, usize)];

/// The keys of `read` that `written` no longer holds.
fn gone<'a, K: Ord, V, W>(
    read: &'a BTreeMap<K, V>,
    written: &'a BTreeMap<K, W>,
) -> impl Iterator<Item = &'a K> {
    read.keys().filter(move |k| !written.contains_key(k))
}

/// Whether a line style color is one of the two the rows write for the
/// stock styles.
fn stock_line_colour(c: &[u8; 4]) -> bool {
    matches!(c, [0, 0, 0, 0 | 0xFF])
}

/// One note for each family of `notes`: the counts of a family noted more
/// than once are summed.
pub(crate) fn merge_notes(notes: &mut Vec<Note>) {
    let family = |n: &Note| match n.kind() {
        NoteKind::CarriedValueReplaced(f) => Some(f),
        _ => None,
    };
    let mut at = 0;
    while let Some(note) = notes.get(at) {
        if let Some(f) = family(note) {
            let mut sum = note.count().unwrap_or(0);
            let mut again = false;
            let mut next = at.saturating_add(1);
            while let Some(other) = notes.get(next) {
                if family(other) == Some(f) {
                    sum = sum.saturating_add(notes.remove(next).count().unwrap_or(0));
                    again = true;
                } else {
                    next = next.saturating_add(1);
                }
            }
            if let Some(first) = notes.get_mut(at).filter(|_| again) {
                *first = super::replaced_note(f, sum);
            }
        }
        at = at.saturating_add(1);
    }
}

/// The notes of `counts`.
pub(crate) fn notes_of(counts: &Counts) -> impl Iterator<Item = Note> + '_ {
    (counts.iter())
        .filter(|&&(_, n)| n > 0)
        .map(|&(family, n)| super::replaced_note(family, n))
}

impl Carried {
    /// What of this, the carried values of `model`, an archive write of a
    /// row does not write as read, `written` being what that write takes;
    /// `numbered` says whether the row numbers history entries, and `placed`
    /// are the constants in the file. The
    /// families counted where the values are written are not here: display
    /// records the current settings overrode, transparencies, documents,
    /// face bits, texts, undecoded fields and promo states.
    pub(crate) fn lost_at_archive(
        &self,
        model: &RawModel,
        written: &Carried,
        numbered: bool,
        placed: &Placed,
    ) -> Vec<(CarriedFamily, usize)> {
        let history = model.save_history.len();
        let unnumbered = gone(&self.unnumbered, &written.unnumbered)
            .filter(|&&i| numbered && i < history)
            .count();
        // A renamed scene takes the writer's flag and stores its name.
        let flags = gone(&self.scene_flags, &written.scene_flags).count();
        let blank = gone(&self.blank_page_names, &written.blank_page_names)
            .filter(|site| match site {
                super::Site::Scene(i) => model.scenes.get(*i).is_some_and(|s| !s.name.is_empty()),
                super::Site::View | super::Site::Definition(_) => false,
            })
            .count();
        // A style is one record, whatever of it is lost.
        let mut texts: BTreeSet<usize> = gone(&self.style_texts, &written.style_texts)
            .copied()
            .collect();
        texts.extend(
            (self.values.bare_styles.keys())
                .filter(|&&i| i < model.styles.len() && !written.values.bare_style(i)),
        );
        let current = self.current_text.is_some() && written.current_text.is_none();
        // A 2021+ file's current-settings record takes the active style's.
        let identity = usize::from(self.current_identity().is_some());
        // A layer color's values that are not the ones written for it: the
        // derived opacity with the flag clear. Its promo state is counted
        // with those of materials.
        let colours = gone(&self.layer_colours, &written.layer_colours)
            .filter(|&&i| {
                let held = model.layers.get(i).zip(self.layer_colours.get(&i));
                held.is_some_and(|(layer, kept)| {
                    let LayerColour { opacity, flag, .. } = kept.value;
                    let derived = crate::stream_defaults::layer_opacity(&layer.name);
                    flag != 0 || opacity.to_bits() != derived.to_bits()
                })
            })
            .count();
        vec![
            (
                CarriedFamily::CameraByte,
                gone(&self.cameras, &written.cameras).count(),
            ),
            (
                CarriedFamily::PaintFlag,
                gone(&self.paint_flags, &written.paint_flags).count(),
            ),
            (
                CarriedFamily::OldColor,
                gone(&self.old_colours, &written.old_colours).count(),
            ),
            (CarriedFamily::HistoryEntry, unnumbered),
            (CarriedFamily::UndecodedField, flags.saturating_add(blank)),
            (
                CarriedFamily::StyleText,
                texts.len().saturating_add(usize::from(current)),
            ),
            (CarriedFamily::MaterialSource, colours),
            (CarriedFamily::WorkingStyle, identity),
            (
                CarriedFamily::DisplayRecord,
                (self.own_row_display().len()).saturating_sub(written.own_row_display().len()),
            ),
            (CarriedFamily::Constant, self.constants_lost(model, placed)),
        ]
    }

    /// What of this, the carried values of `model`, a stream write has no
    /// place for or does not write as read, `written` being those whose
    /// owners are as read and `placed` the constants written.
    pub(crate) fn lost_at_stream(
        &self,
        model: &RawModel,
        written: &Carried,
        placed: &Placed,
    ) -> Vec<(CarriedFamily, usize)> {
        let strings = self.meta_strings.iter().filter(|s| !s.is_empty()).count();
        let lines = (self.line_colours.iter().flatten())
            .filter(|c| !stock_line_colour(c))
            .count();
        let display = (self.display_records().len()).saturating_add(self.own_row_display().len());
        // The bits of faces and the records of texts, held as read or not,
        // and what a stream scene has no place for or no longer takes.
        let entities = (self.as_read.faces_with_bits(model))
            .saturating_add(self.as_read.texts_held(model))
            .saturating_add(self.as_read.lost(model))
            .saturating_add(self.blank_page_names.len())
            .saturating_add(gone(&self.scene_flags, &written.scene_flags).count())
            // A stream scene with a thumbnail has the flag 1.
            .saturating_add(
                (written.scene_flags.keys())
                    .filter(|&&i| model.scenes.get(i).is_some_and(|s| s.thumbnail.is_some()))
                    .count(),
            );
        vec![
            (CarriedFamily::CameraByte, self.cameras.len()),
            (CarriedFamily::PaintFlag, self.paint_flags.len()),
            (CarriedFamily::MetaString, strings),
            (CarriedFamily::LineColor, lines),
            (CarriedFamily::OldColor, self.old_colours.len()),
            (
                CarriedFamily::StyleText,
                (self.style_texts.len()).saturating_add(usize::from(self.current_text.is_some())),
            ),
            (CarriedFamily::DisplayRecord, display),
            (CarriedFamily::UndecodedField, entities),
            (CarriedFamily::Constant, self.constants_lost(model, placed)),
        ]
    }
}

//! The records a 2021+ file lacks where the writer gives every owner one:
//! `0x139e` of an entity container, a definition's `0x1585` and a
//! dimension's font `0x59da`. The model does not tell such an owner from one
//! of its default, so its print is kept, and the record is left out at the
//! file's own build row while the owner is as read. At any other row the
//! row decides.

use std::collections::{BTreeMap, HashSet};

use super::constants::definition_print;
use super::Print;
use crate::builds::{Row, CHILD_MARKER};
use crate::model::RawModel;
use crate::pack::{pack_arc, pack_enum, pack_struct};
use crate::{Dimension, RadialDimension};

/// An entity container `0x1388` of a 2021+ file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum EntityContainer {
    /// The model's own.
    Model,
    /// Of the definition at that index.
    Definition(usize),
    /// Of the result of that definition's procedure.
    Result(usize),
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Absent {
    /// The containers without `0x139e`, of a file whose row writes it.
    containers: BTreeMap<EntityContainer, Print>,
    /// The definitions without `0x1585`, by index.
    previews: BTreeMap<usize, Print>,
    /// The prints of the dimensions without `0x59da`.
    fonts: HashSet<Print>,
}

fn container_print(model: &RawModel, container: EntityContainer) -> Option<Print> {
    match container {
        EntityContainer::Model => Some(Print::of(&())),
        EntityContainer::Definition(i) | EntityContainer::Result(i) => {
            model.definitions.get(i).map(definition_print)
        }
    }
}

/// Of what a dimension holds, its font included and what it shares with
/// other drawing elements left out.
pub(crate) fn dimension_print(d: &Dimension) -> Print {
    Print::of(&(
        ("linear", d.pid, d.def_index, &d.text_override, d.font),
        (&d.start, &d.end, d.normal, d.x_axis, d.offset_m),
        (d.arrow, d.text_position, d.variant, d.aligned),
    ))
}

/// The same of a radial dimension.
pub(crate) fn radial_dimension_print(d: &RadialDimension) -> Print {
    Print::of(&(
        ("radial", d.pid, d.def_index, &d.text_override, d.font),
        (d.edge, d.leader, d.diameter),
        (d.arrow, d.aligned),
    ))
}

impl Absent {
    pub(super) fn is_empty(&self) -> bool {
        self.containers.is_empty() && self.previews.is_empty() && self.fonts.is_empty()
    }

    /// `model`, just read, lacks `0x139e` in `containers` and `0x1585` in
    /// the definitions `previews`.
    pub(crate) fn read(
        &mut self,
        model: &RawModel,
        containers: &[EntityContainer],
        previews: &[usize],
    ) {
        let held = |&c: &EntityContainer| Some((c, container_print(model, c)?));
        self.containers = containers.iter().filter_map(held).collect();
        let held = |&i: &usize| Some((i, model.definitions.get(i).map(definition_print)?));
        self.previews = previews.iter().filter_map(held).collect();
    }

    /// The dimension of the print `print` has no font record.
    pub(crate) fn read_font(&mut self, print: Print) {
        self.fonts.insert(print);
    }

    /// Forget the containers of a file whose own build `row` writes no
    /// `0x139e`, or that has none: they are as every other.
    pub(super) fn settle(&mut self, row: Option<&Row>) {
        if !row.is_some_and(|r| r.has(CHILD_MARKER)) {
            self.containers.clear();
        }
    }

    /// Keep the owners still as read in `model`.
    pub(super) fn retain(&mut self, model: &RawModel) {
        (self.containers).retain(|&c, print| container_print(model, c) == Some(*print));
        (self.previews)
            .retain(|&i, print| model.definitions.get(i).map(definition_print) == Some(*print));
        if !self.fonts.is_empty() {
            let linear = model.dimensions.iter().map(dimension_print);
            let radial = model.radial_dimensions.iter().map(radial_dimension_print);
            let now: HashSet<Print> = linear.chain(radial).collect();
            self.fonts.retain(|print| now.contains(print));
        }
    }

    /// Give the owners the places they have once definitions are gone.
    pub(super) fn cut(&mut self, definition: impl Fn(usize) -> Option<usize>) {
        super::rekey(&mut self.previews, &definition);
        super::rekey(&mut self.containers, |c| {
            Some(match c {
                EntityContainer::Model => c,
                EntityContainer::Definition(i) => EntityContainer::Definition(definition(i)?),
                EntityContainer::Result(i) => EntityContainer::Result(definition(i)?),
            })
        });
    }

    pub(crate) fn lacks_marker(&self, container: EntityContainer) -> bool {
        self.containers.contains_key(&container)
    }

    pub(crate) fn lacks_preview(&self, definition: usize) -> bool {
        self.previews.contains_key(&definition)
    }

    /// Whether the dimension whose print `print` gives has no font record.
    pub(crate) fn lacks_font(&self, print: impl FnOnce() -> Print) -> bool {
        !self.fonts.is_empty() && self.fonts.contains(&print())
    }

    /// The ledger rows of these, each with how many owners it has.
    pub(super) fn undecoded(&self) -> [(&'static str, usize); 3] {
        [
            ("container without 0x139e", self.containers.len()),
            ("definition without 0x1585", self.previews.len()),
            ("dimension without 0x59da", self.fonts.len()),
        ]
    }

    /// Whether a write at the row `public`, another than the file's own,
    /// adds a record.
    pub(super) fn needs_own_row(&self, public: &Row) -> bool {
        !self.previews.is_empty()
            || !self.fonts.is_empty()
            || (!self.containers.is_empty() && public.has(CHILD_MARKER))
    }
}
pack_enum!(EntityContainer { 0 = Model, 1 = Definition(at), 2 = Result(at) });
pack_struct!(Absent {
    containers,
    previews,
    fonts
});
pack_arc!(Absent);

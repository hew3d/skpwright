//! The JSON container: the public calls. [`json_write`](crate::json_write)
//! prints a model and [`json_read`](crate::json_read) loads one;
//! [`json_tables`](crate::json_tables) says what each part looks like.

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

use std::collections::HashMap;

use crate::{Error, Model, Note, ReadOptions};

/// What [`Model::to_json_with`] writes.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonOptions {
    /// Write byte values; off, each is `{"omitted": <length>}` and the
    /// text does not load.
    pub binary: bool,
    /// Write the carried values.
    pub carried: bool,
}

impl Default for JsonOptions {
    fn default() -> JsonOptions {
        JsonOptions {
            binary: true,
            carried: true,
        }
    }
}

/// A model loaded from JSON.
#[non_exhaustive]
#[derive(Debug)]
pub struct Loaded {
    /// The model.
    pub model: Model,
    /// What the load ignored.
    pub notes: Vec<Note>,
    /// The handle text of the entity made for each label.
    labels: HashMap<String, String>,
}

impl Loaded {
    pub(crate) fn new(model: Model, notes: Vec<Note>, labels: HashMap<String, String>) -> Loaded {
        Loaded {
            model,
            notes,
            labels,
        }
    }

    /// Each label and the handle text of the entity made for it, by label.
    pub(crate) fn labels(&self) -> Vec<(&str, &str)> {
        let mut all: Vec<_> = (self.labels.iter())
            .map(|(label, handle)| (label.as_str(), handle.as_str()))
            .collect();
        all.sort_unstable();
        all
    }

    /// The handle text of the entity made for `label`.
    pub fn handle(&self, label: &str) -> Option<&str> {
        self.labels.get(label).map(String::as_str)
    }
}

impl Model {
    /// The model as JSON text, which [`from_json`](Self::from_json) loads:
    /// its state as it stands, no file written to make it.
    pub fn to_json(&self) -> String {
        self.to_json_with(&JsonOptions::default())
    }

    /// The model as JSON text, as `options` say.
    pub fn to_json_with(&self, options: &JsonOptions) -> String {
        crate::json_write::document(self, options)
    }

    /// The model of a JSON text, one [`to_json`](Self::to_json) wrote or one
    /// written by hand.
    ///
    /// The document's values are taken as they are; [`validate`](Self::validate)
    /// tells what of them is invalid. What is no document of the schema gives
    /// [`ErrorKind::InvalidInput`](crate::ErrorKind::InvalidInput), its
    /// message starting with the path of the value.
    pub fn from_json(text: &str) -> Result<Loaded, Error> {
        Self::from_json_with(text, &ReadOptions::new())
    }

    /// [`from_json`](Self::from_json) within the limits of `options`, past
    /// which it is an [`ErrorKind::Limit`](crate::ErrorKind::Limit).
    pub fn from_json_with(text: &str, options: &ReadOptions) -> Result<Loaded, Error> {
        crate::json_read::load(text, options)
    }
}
